//! Editing a tree: every function is one step in the change log (and one undo).
//!
//! Records are changed as GEDCOM nodes, so lines TreeCraft does not know stay where they are.
//! Links between persons and families are always written on both sides.

use crate::i18n::{t, tf};
use std::collections::HashSet;

use crate::gedcom::{self, Eol, Node};
use crate::model::{RecordType, Sex, Tree, fold};
use crate::tags;
use crate::store::{Change, Error, Result, Store};

/// Records being changed in one step.
struct Work<'a> {
    tree: &'a Tree,
    /// (xref, node, is new)
    nodes: Vec<(String, Node, bool)>,
    deleted: Vec<String>,
    /// Records that cannot be found by a cross reference (the header, a second record with
    /// the same reference), by their database id.
    others: Vec<(i64, Node)>,
}

impl<'a> Work<'a> {
    fn new(tree: &'a Tree) -> Work<'a> {
        Work { tree, nodes: Vec::new(), deleted: Vec::new(), others: Vec::new() }
    }

    fn eol(&self) -> Eol {
        self.tree.info.eol
    }

    /// The record to change (a copy of the tree's record on first use).
    fn node(&mut self, xref: &str) -> Result<&mut Node> {
        if self.deleted.iter().any(|d| d == xref) {
            return Err(Error(tf!("Der Datensatz {xref} wurde gelöscht.")));
        }
        if let Some(pos) = self.nodes.iter().position(|(x, _, _)| x == xref) {
            return Ok(&mut self.nodes[pos].1);
        }
        let node = self.tree.node(xref).ok_or_else(|| Error(tf!("Der Datensatz {xref} existiert nicht.")))?.clone();
        self.nodes.push((xref.to_string(), node, false));
        Ok(&mut self.nodes.last_mut().unwrap().1)
    }

    fn peek(&self, xref: &str) -> Option<&Node> {
        if self.deleted.iter().any(|d| d == xref) {
            return None;
        }
        self.nodes.iter().find(|(x, _, _)| x == xref).map(|(_, n, _)| n).or_else(|| self.tree.node(xref))
    }

    /// A new record of this type with a free cross reference.
    fn create(&mut self, rtype: RecordType) -> &mut Node {
        let taken: Vec<String> = self.nodes.iter().map(|(x, _, _)| x.clone()).collect();
        let xref = self.tree.new_xref(rtype, &taken);
        let tag = if rtype == RecordType::Note && self.tree.is_gedcom7() { "SNOTE" } else { rtype.tag() };
        let node = Node::record(&xref, tag).with_eol(self.eol());
        self.nodes.push((xref, node, true));
        &mut self.nodes.last_mut().unwrap().1
    }

    fn delete(&mut self, xref: &str) {
        self.nodes.retain(|(x, _, _)| x != xref);
        if !self.deleted.iter().any(|d| d == xref) {
            self.deleted.push(xref.to_string());
        }
    }

    /// Changes every record that points to `target`, wherever it stands.
    fn for_linked(&mut self, target: &str, change: &dyn Fn(&mut Node)) -> Result<()> {
        for xref in self.tree.backlinks(target) {
            if xref != target && self.peek(xref).is_some() {
                change(self.node(xref)?);
            }
        }
        for record in &self.tree.records {
            let hidden = self.tree.get(record.xref()).is_none_or(|r| r.id != record.id);
            if hidden && crate::model::links_of(&record.node).iter().any(|(_, t)| t == target) {
                let pos = self.others.iter().position(|(id, _)| *id == record.id).unwrap_or_else(|| {
                    self.others.push((record.id, record.node.clone()));
                    self.others.len() - 1
                });
                change(&mut self.others[pos].1);
            }
        }
        Ok(())
    }

    fn need(&self, xref: &str, rtype: RecordType) -> Result<()> {
        match self.peek(xref) {
            Some(n) if RecordType::from_tag(&n.tag) == rtype => Ok(()),
            Some(_) | None if rtype == RecordType::Family => Err(Error(tf!("@{xref}@ ist keine Familie."))),
            _ => Err(Error(tf!("@{xref}@ ist keine Person."))),
        }
    }

    fn name(&self, person: &str) -> String {
        let name = self.peek(person).map(|n| crate::model::parse_name(&n.child_text("NAME"), n.child("NAME")).full).unwrap_or_default();
        if name.is_empty() { crate::model::UNKNOWN_NAME.to_string() } else { name }
    }
}

/// The parents of a person as the records (changed or not) say. `at` reads a record.
fn parents_of<'n>(at: &dyn Fn(&str) -> Option<&'n Node>, person: &str) -> Vec<String> {
    let families = at(person).into_iter().flat_map(|n| n.children_of("FAMC")).filter_map(|c| c.pointer()).filter_map(at);
    families.flat_map(|f| f.children.iter().filter(|c| c.tag == "HUSB" || c.tag == "WIFE").filter_map(|c| c.pointer())).map(str::to_string).collect()
}

/// True if a person can be reached from itself by going up from parent to parent.
fn is_own_ancestor<'n>(at: &dyn Fn(&str) -> Option<&'n Node>, person: &str) -> bool {
    let mut seen: HashSet<String> = HashSet::new();
    let mut open = parents_of(at, person);
    while let Some(x) = open.pop() {
        if x == person {
            return true;
        }
        if seen.insert(x.clone()) {
            open.extend(parents_of(at, &x));
        }
    }
    false
}

/// Refuses a step that would make somebody their own ancestor. A loop that was in the tree
/// before does not count, so that it can still be repaired.
fn refuse_loops(work: &Work<'_>, persons: &[&str]) -> Result<()> {
    for person in persons {
        if is_own_ancestor(&|x| work.peek(x), person) && !is_own_ancestor(&|x| work.tree.node(x), person) {
            return Err(Error(tf!("Das geht nicht: {} wäre dann ein eigener Vorfahre.", work.name(person))));
        }
    }
    Ok(())
}

/// Adds a line below a record, in front of the change date.
fn push_line(record: &mut Node, tag: &str, value: &str, eol: Eol) {
    let mut line = Node::new(record.level + 1, tag, "").with_eol(eol);
    line.set_text(value, eol);
    let pos = if record.children.last().map(|c| c.tag == "CHAN").unwrap_or(false) { record.children.len() - 1 } else { record.children.len() };
    if record.eol == Eol::None {
        record.eol = eol;
    }
    record.children.insert(pos, line);
}

fn has_pointer(record: &Node, tag: &str, target: &str) -> bool {
    record.children_of(tag).any(|c| c.pointer() == Some(target))
}

/// Removes every line that points to `target` (with what hangs below it).
fn remove_links(node: &mut Node, target: &str) {
    node.children.retain(|c| c.pointer() != Some(target));
    for child in &mut node.children {
        remove_links(child, target);
    }
}

fn pointer_value(xref: &str) -> String {
    format!("@{xref}@")
}

/// What is needed to create a person.
#[derive(Clone, Debug, Default)]
pub struct NewPerson {
    pub given: String,
    pub surname: String,
    pub sex: Sex,
    pub birth_date: String,
    pub birth_place: String,
    pub death_date: String,
    pub death_place: String,
    /// A source to cite for what is entered (the "source for new entries" of the entry form).
    pub source: Option<String>,
}

impl NewPerson {
    pub fn display(&self) -> String {
        let name = format!("{} {}", self.given.trim(), self.surname.trim());
        if name.trim().is_empty() { crate::model::UNKNOWN_NAME.to_string() } else { name.trim().to_string() }
    }
}

/// Text for a line that has to stay one: line breaks, tabs and rows of blanks become one blank.
fn one_line(text: &str) -> String {
    let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Given names for a NAME line. A slash would start the surname.
fn given_line(text: &str) -> String {
    one_line(&text.replace('/', " "))
}

/// A surname for a NAME line; slashes at its ends are those of the line itself.
fn surname_line(text: &str) -> String {
    one_line(one_line(text).trim_matches('/'))
}

fn build_person(work: &mut Work<'_>, new: &NewPerson) -> String {
    let eol = work.eol();
    let node = work.create(RecordType::Individual);
    let (given, surname) = (&given_line(&new.given), &surname_line(&new.surname));
    let name = node.add("NAME", format!("{given} /{surname}/").trim(), eol);
    if !given.is_empty() {
        name.add("GIVN", given, eol);
    }
    if !surname.is_empty() {
        name.add("SURN", surname, eol);
    }
    node.add("SEX", sex_value(new.sex), eol);
    let mut cited = false;
    for (tag, date, place) in [("BIRT", &new.birth_date, &new.birth_place), ("DEAT", &new.death_date, &new.death_place)] {
        let (date, place) = (crate::date::normalise_input(&one_line(date)), one_line(place));
        if date.is_empty() && place.is_empty() {
            continue;
        }
        let event = node.add(tag, "", eol);
        if !date.is_empty() {
            event.add("DATE", &date, eol);
        }
        if !place.is_empty() {
            event.add("PLAC", &place, eol);
        }
        if let Some(source) = &new.source {
            event.add("SOUR", &pointer_value(source), eol);
            cited = true;
        }
    }
    // Without a birth or death to hang it on, the source stands for the person as a whole.
    if let (Some(source), false) = (&new.source, cited) {
        node.add("SOUR", &pointer_value(source), eol);
    }
    node.xref.clone()
}

fn sex_value(sex: Sex) -> &'static str {
    match sex {
        Sex::Male => "M",
        Sex::Female => "F",
        Sex::Other => "X",
        Sex::Unknown => "U",
    }
}

/// Creates a family record and links its members on both sides.
fn build_family(work: &mut Work<'_>, husband: Option<&str>, wife: Option<&str>, children: &[&str]) -> Result<String> {
    let eol = work.eol();
    let fam = work.create(RecordType::Family);
    let xref = fam.xref.clone();
    for (tag, who) in [("HUSB", husband), ("WIFE", wife)] {
        if let Some(who) = who {
            fam.add(tag, &pointer_value(who), eol);
        }
    }
    for child in children {
        fam.add("CHIL", &pointer_value(child), eol);
    }
    for who in [husband, wife].into_iter().flatten() {
        push_line(work.node(who)?, "FAMS", &pointer_value(&xref), eol);
    }
    for child in children {
        push_line(work.node(child)?, "FAMC", &pointer_value(&xref), eol);
    }
    Ok(xref)
}

/// Puts two partners into the HUSB and WIFE places by their sex.
fn partner_roles<'x>(work: &Work<'_>, a: &'x str, b: Option<&'x str>) -> (Option<&'x str>, Option<&'x str>) {
    let sex = |x: &str| work.peek(x).map(|n| n.child_text("SEX").trim().to_uppercase()).unwrap_or_default();
    match b {
        None => {
            if sex(a) == "F" { (None, Some(a)) } else { (Some(a), None) }
        }
        Some(b) => {
            if sex(a) == "F" || (sex(b) == "M" && sex(a) != "M") { (Some(b), Some(a)) } else { (Some(a), Some(b)) }
        }
    }
}

/// True if the family has a partner in this place (a line that points to nobody is free).
fn has_partner(family: &Node, tag: &str) -> bool {
    family.children_of(tag).any(|c| c.pointer().is_some())
}

/// Some programs write a couple as two HUSB or two WIFE lines.
fn is_couple(family: &Node) -> bool {
    family.children.iter().filter(|c| matches!(c.tag.as_str(), "HUSB" | "WIFE") && c.pointer().is_some()).count() > 1
}

/// Puts a person into the HUSB or WIFE place of a family and links it back. HUSB comes
/// first, WIFE behind it, both in front of the children.
fn place_partner(work: &mut Work<'_>, fam: &str, tag: &str, person: &str) -> Result<()> {
    let eol = work.eol();
    let family = work.node(fam)?;
    match family.children.iter().position(|c| c.tag == tag && c.pointer().is_none()) {
        Some(pos) => family.children[pos].set_text(&pointer_value(person), eol),
        None => {
            let pos = if tag == "HUSB" { 0 } else { family.children.iter().rposition(|c| c.tag == "HUSB").map(|p| p + 1).unwrap_or(0) };
            let mut line = Node::new(1, tag, "").with_eol(eol);
            line.set_text(&pointer_value(person), eol);
            if family.eol == Eol::None {
                family.eol = eol;
            }
            family.children.insert(pos, line);
        }
    }
    if !has_pointer(work.node(person)?, "FAMS", fam) {
        push_line(work.node(person)?, "FAMS", &pointer_value(fam), eol);
    }
    Ok(())
}

/// Adds a person as partner to a family (free HUSB or WIFE place, by sex).
fn join_as_partner(work: &mut Work<'_>, fam: &str, person: &str) -> Result<()> {
    work.need(fam, RecordType::Family)?;
    work.need(person, RecordType::Individual)?;
    let sex = work.peek(person).map(|n| n.child_text("SEX").trim().to_uppercase()).unwrap_or_default();
    let family = work.node(fam)?;
    if has_pointer(family, "HUSB", person) || has_pointer(family, "WIFE", person) {
        if has_pointer(work.node(person)?, "FAMS", fam) {
            return Err(Error(tf!("{} ist in dieser Familie schon Partner.", work.name(person))));
        }
        // Only the family named the person: complete the other side.
        let eol = work.eol();
        push_line(work.node(person)?, "FAMS", &pointer_value(fam), eol);
        return Ok(());
    }
    if is_couple(family) {
        return Err(Error(t!("Die Familie hat schon zwei Partner.").into()));
    }
    let tag = match (has_partner(family, "HUSB"), has_partner(family, "WIFE")) {
        (true, _) => "WIFE",
        (false, true) => "HUSB",
        (false, false) => {
            if sex == "F" { "WIFE" } else { "HUSB" }
        }
    };
    place_partner(work, fam, tag, person)
}

fn join_as_child(work: &mut Work<'_>, fam: &str, child: &str) -> Result<()> {
    work.need(fam, RecordType::Family)?;
    work.need(child, RecordType::Individual)?;
    let eol = work.eol();
    let family = work.node(fam)?;
    if family.eol == Eol::None {
        family.eol = eol;
    }
    if !has_pointer(family, "CHIL", child) {
        let pos = family.children.iter().rposition(|c| c.tag == "CHIL").map(|p| p + 1).or_else(|| family.children.iter().rposition(|c| c.tag == "HUSB" || c.tag == "WIFE").map(|p| p + 1));
        let mut line = Node::new(1, "CHIL", "").with_eol(eol);
        line.set_text(&pointer_value(child), eol);
        match pos {
            Some(pos) => family.children.insert(pos, line),
            None => family.children.insert(0, line),
        }
    }
    if !has_pointer(work.node(child)?, "FAMC", fam) {
        push_line(work.node(child)?, "FAMC", &pointer_value(fam), eol);
    } else if work.tree.node(fam).is_some_and(|n| has_pointer(n, "CHIL", child)) {
        return Err(Error(tf!("{} ist schon Kind dieser Familie.", work.name(child))));
    }
    Ok(())
}

// ----- single fields of a record (the entry form) -----
//
// These change one line and leave every other line of the record as it is.

/// Which part of a fact a field of the entry form stands for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Value,
    Date,
    Place,
    /// What kind of event it is (TYPE).
    Type,
}

/// Position of the `nth` line with this tag directly below a record.
pub fn fact_position(record: &Node, tag: &str, nth: usize) -> Option<usize> {
    record.children.iter().enumerate().filter(|(_, c)| c.tag == tag).nth(nth).map(|(i, _)| i)
}

/// The `nth` line with this tag of a record, or the record itself for an empty tag (sources
/// can be cited for a person as a whole).
pub fn fact<'a>(record: &'a Node, tag: &str, nth: usize) -> Option<&'a Node> {
    if tag.is_empty() { Some(record) } else { fact_position(record, tag, nth).map(|i| &record.children[i]) }
}

pub fn fact_mut<'a>(record: &'a mut Node, tag: &str, nth: usize) -> Option<&'a mut Node> {
    if tag.is_empty() { Some(record) } else { fact_position(record, tag, nth).map(|i| &mut record.children[i]) }
}

/// Where a new line with this tag belongs: birth and baptism after name and sex, a marriage
/// after the partners, notes at the end, everything else after the facts that are there.
fn new_fact_position(record: &Node, tag: &str) -> usize {
    let after_last = |wanted: &dyn Fn(&str) -> bool| record.children.iter().rposition(|c| wanted(&c.tag)).map(|p| p + 1);
    let head = after_last(&|t| matches!(t, "NAME" | "SEX")).unwrap_or(0);
    match tag {
        "BIRT" | "CHR" | "BAPM" => after_last(&|t| matches!(t, "NAME" | "SEX" | "BIRT" | "CHR" | "BAPM")).unwrap_or(0),
        "MARR" => after_last(&|t| matches!(t, "HUSB" | "WIFE" | "MARR")).unwrap_or(0),
        "NOTE" | "SOUR" | "OBJE" => record.children.iter().position(|c| c.tag == "CHAN").unwrap_or(record.children.len()),
        _ => after_last(&|t| tags::is_event(t)).unwrap_or(head).max(head),
    }
}

/// Adds an empty line with this tag where such a line belongs and returns its position.
pub fn insert_fact(record: &mut Node, tag: &str, eol: Eol) -> usize {
    let pos = new_fact_position(record, tag);
    record.children.insert(pos, Node::new(record.level + 1, tag, "").with_eol(eol));
    pos
}

/// Sets a line below a fact; a new line goes where a reader expects it (date, then place,
/// then the rest), an emptied line is removed.
fn set_sub(fact: &mut Node, tag: &str, text: &str, eol: Eol) {
    if fact.child(tag).is_some() || text.is_empty() {
        fact.set_child_text(tag, text, eol);
        return;
    }
    const ORDER: [&str; 3] = ["TYPE", "DATE", "PLAC"];
    let rank = |t: &str| ORDER.iter().position(|o| *o == t);
    let mine = rank(tag).unwrap_or(ORDER.len());
    let pos = fact.children.iter().rposition(|c| matches!(c.tag.as_str(), "CONT" | "CONC") || rank(&c.tag).is_some_and(|r| r < mine)).map(|p| p + 1).unwrap_or(0);
    let mut line = Node::new(fact.level + 1, tag, "").with_eol(eol);
    line.set_text(text, eol);
    fact.children.insert(pos, line);
}

/// Sets the value, date or place of a fact. A typed date ("12.3.1850") becomes a GEDCOM date.
pub fn set_part(fact: &mut Node, part: Part, text: &str, eol: Eol) {
    match part {
        Part::Value => fact.set_text(text.trim(), eol),
        Part::Date => set_sub(fact, "DATE", &crate::date::normalise_input(&one_line(text)), eol),
        Part::Place => set_sub(fact, "PLAC", &one_line(text), eol),
        Part::Type => set_sub(fact, "TYPE", &one_line(text), eol),
    }
}

/// True if the line says nothing: no value and nothing below it.
pub fn is_empty_fact(fact: &Node) -> bool {
    fact.value.is_empty() && fact.children.is_empty()
}

/// Cites a source below a fact unless it is cited there already.
pub fn cite(fact: &mut Node, source: &str, eol: Eol) -> bool {
    if fact.children.iter().any(|c| c.tag == "SOUR" && c.pointer() == Some(source)) {
        return false;
    }
    let pos = if fact.level == 0 { new_fact_position(fact, "SOUR") } else { fact.children.len() };
    fact.children.insert(pos, Node::new(fact.level + 1, "SOUR", &pointer_value(source)).with_eol(eol));
    true
}

/// Removes the `nth` citation below a fact (with everything that belongs to it).
pub fn remove_citation(fact: &mut Node, nth: usize) -> bool {
    let Some(pos) = fact_position(fact, "SOUR", nth) else { return false };
    fact.children.remove(pos);
    true
}

/// What a citation says about the source: where in it, how reliable, and its words.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct CitationText {
    pub page: String,
    /// "0" to "3", or empty.
    pub quality: String,
    pub text: String,
}

/// The words of a citation stand below `DATA` for a source record and directly below the
/// line for a source that is only described there.
fn quoted(citation: &Node) -> Option<&Node> {
    citation.child("DATA").and_then(|d| d.child("TEXT")).or_else(|| citation.child("TEXT"))
}

pub fn citation_text(citation: &Node) -> CitationText {
    CitationText { page: citation.child_text("PAGE"), quality: citation.child_text("QUAY"), text: quoted(citation).map(Node::text).unwrap_or_default() }
}

/// Changes what differs between `old` and `new` in a citation; other lines stay.
pub fn set_citation_text(citation: &mut Node, old: &CitationText, new: &CitationText, eol: Eol) {
    let level = citation.level + 1;
    if new.page != old.page {
        if citation.child("PAGE").is_some() || new.page.trim().is_empty() {
            citation.set_child_text("PAGE", new.page.trim(), eol);
        } else {
            let mut line = Node::new(level, "PAGE", "").with_eol(eol);
            line.set_text(new.page.trim(), eol);
            let pos = citation.children.iter().rposition(|c| matches!(c.tag.as_str(), "CONT" | "CONC")).map_or(0, |p| p + 1);
            citation.children.insert(pos, line);
        }
    }
    if new.quality != old.quality {
        citation.set_child_text("QUAY", &new.quality, eol);
    }
    if new.text != old.text {
        let text = new.text.trim_end();
        if citation.pointer().is_none() || (citation.child("TEXT").is_some() && citation.child("DATA").is_none_or(|d| d.child("TEXT").is_none())) {
            citation.set_child_text("TEXT", text, eol);
            return;
        }
        if citation.child("DATA").is_none() {
            if text.is_empty() {
                return;
            }
            let pos = citation.children.iter().rposition(|c| matches!(c.tag.as_str(), "CONT" | "CONC" | "PAGE" | "EVEN")).map_or(0, |p| p + 1);
            citation.children.insert(pos, Node::new(level, "DATA", "").with_eol(eol));
        }
        if let Some(data) = citation.child_mut("DATA") {
            data.set_child_text("TEXT", text, eol);
        }
        citation.children.retain(|c| !(c.tag == "DATA" && c.value.is_empty() && c.children.is_empty()));
    }
}

/// Removes the citation of a source below a fact (with page and quality).
pub fn uncite(fact: &mut Node, source: &str) -> bool {
    let before = fact.children.len();
    fact.children.retain(|c| !(c.tag == "SOUR" && c.pointer() == Some(source)));
    before != fact.children.len()
}

/// Sets given names and surname of the first name of a person. What stands after the surname
/// ("jun.") and all other lines of the name stay.
pub fn set_name(record: &mut Node, given: &str, surname: &str, eol: Eol) {
    let (given, surname) = (given_line(given), surname_line(surname));
    let (pos, is_new) = match record.children.iter().position(|c| c.tag == "NAME") {
        Some(pos) => (pos, false),
        None => {
            record.children.insert(0, Node::new(record.level + 1, "NAME", "").with_eol(eol));
            (0, true)
        }
    };
    let name = &mut record.children[pos];
    let old = name.value.clone();
    let suffix = match (old.find('/'), old.rfind('/')) {
        (Some(a), Some(b)) if a < b => old[b + 1..].trim().to_string(),
        _ => String::new(),
    };
    let value = if surname.is_empty() && !old.contains('/') && !is_new { given.clone() } else { format!("{given} /{surname}/ {suffix}").trim().to_string() };
    name.set_text(&value, eol);
    for (tag, text) in [("GIVN", &given), ("SURN", &surname)] {
        if is_new || name.child(tag).is_some() {
            name.set_child_text(tag, text, eol);
        }
    }
}

pub fn set_sex(record: &mut Node, sex: Sex, eol: Eol) {
    match record.child_mut("SEX") {
        Some(line) => line.set_text(sex_value(sex), eol),
        None => {
            let pos = record.children.iter().rposition(|c| c.tag == "NAME").map(|p| p + 1).unwrap_or(0);
            record.children.insert(pos, Node::new(record.level + 1, "SEX", sex_value(sex)).with_eol(eol));
        }
    }
}

/// The sex nearly everybody with this first given name has in the tree; unknown for a name
/// that is new or used both ways.
pub fn guess_sex(tree: &Tree, given: &str) -> Sex {
    let first = |text: &str| fold(text.split_whitespace().next().unwrap_or(""));
    let wanted = first(given);
    if wanted.chars().count() < 2 {
        return Sex::Unknown;
    }
    let (mut male, mut female) = (0usize, 0usize);
    for record in tree.of_type(RecordType::Individual) {
        let Some(person) = tree.person(record.xref()) else { continue };
        if person.names.first().is_some_and(|n| first(&n.given) == wanted) {
            match person.sex {
                Sex::Male => male += 1,
                Sex::Female => female += 1,
                _ => {}
            }
        }
    }
    if male > female * 3 {
        Sex::Male
    } else if female > male * 3 {
        Sex::Female
    } else {
        Sex::Unknown
    }
}

// ----- public operations -----

/// Saves an edited record (found by its database id, so the cross reference may change; then
/// everything that points to the record follows).
pub fn save_record(store: &Store, tree: &mut Tree, id: i64, node: Node, label: &str) -> Result<bool> {
    if let Some(other) = tree.records.iter().find(|r| r.id != id && !node.xref.is_empty() && r.node.xref == node.xref) {
        return Err(Error(tf!("Die Kennung @{}@ gehört schon zu „{}“.", node.xref, tree.title(other.xref()))));
    }
    let old = tree.records.iter().find(|r| r.id == id).map(|r| r.xref().to_string()).unwrap_or_default();
    if old == node.xref || old.is_empty() || tree.get(&old).is_none_or(|r| r.id != id) {
        return store.commit(tree, label, vec![Change::Update { id, node }]);
    }
    if node.xref.is_empty() {
        return Err(Error(tf!("Dem Datensatz fehlt die Kennung (@{old}@).")));
    }
    let new = node.xref.clone();
    let mut work = Work::new(tree);
    let eol = work.eol();
    work.for_linked(&old, &|n| redirect(n, &old, &new, eol))?;
    // The record may point to itself.
    let mut node = node;
    redirect(&mut node, &old, &new, eol);
    let mut changes = vec![Change::Update { id, node }];
    changes.extend(work_changes(work));
    store.commit(tree, label, changes)
}

/// Turns every line that points to `from` so that it points to `to`.
fn redirect(node: &mut Node, from: &str, to: &str, eol: Eol) {
    node.walk_mut(&mut |n| {
        if n.pointer() == Some(from) {
            n.set_text(&pointer_value(to), eol);
        }
    });
}

/// Changes one record in place; `change` gets a copy of its lines. Returns false if the
/// record is the same afterwards.
pub fn update_record(store: &Store, tree: &mut Tree, xref: &str, label: &str, change: impl FnOnce(&mut Node, Eol)) -> Result<bool> {
    let record = tree.get(xref).ok_or_else(|| Error(tf!("Der Datensatz {xref} existiert nicht.")))?;
    let (id, mut node) = (record.id, record.node.clone());
    change(&mut node, tree.info.eol);
    if node == record.node {
        return Ok(false);
    }
    store.commit(tree, label, vec![Change::Update { id, node }])
}

/// Creates an empty record of a type; `fill` adds its first lines. Returns the new xref.
pub fn create_record(store: &Store, tree: &mut Tree, rtype: RecordType, label: &str, fill: impl FnOnce(&mut Node, Eol)) -> Result<String> {
    let mut work = Work::new(tree);
    let eol = work.eol();
    let node = work.create(rtype);
    fill(node, eol);
    let xref = node.xref.clone();
    let changes = vec![Change::Insert { node: work.nodes.pop().unwrap().1 }];
    store.commit(tree, label, changes)?;
    Ok(xref)
}

pub fn create_person(store: &Store, tree: &mut Tree, new: &NewPerson) -> Result<String> {
    let mut work = Work::new(tree);
    let xref = build_person(&mut work, new);
    let changes = work_changes(work);
    store.commit(tree, &tf!("Person angelegt: {}", new.display()), changes)?;
    Ok(xref)
}

fn work_changes(work: Work<'_>) -> Vec<Change> {
    let mut changes = Vec::new();
    for (xref, node, is_new) in work.nodes {
        if is_new {
            changes.push(Change::Insert { node });
        } else if let Some(record) = work.tree.get(&xref) {
            changes.push(Change::Update { id: record.id, node });
        }
    }
    changes.extend(work.others.into_iter().map(|(id, node)| Change::Update { id, node }));
    for xref in work.deleted {
        if let Some(record) = work.tree.get(&xref) {
            changes.push(Change::Delete { id: record.id });
        }
    }
    changes
}

/// Who a new or existing person is to someone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Relation {
    Father,
    Mother,
    Partner,
    Child,
    Sibling,
}

impl Relation {
    pub fn label(self) -> &'static str {
        match self {
            Relation::Father => t!("Vater"),
            Relation::Mother => t!("Mutter"),
            Relation::Partner => t!("Partner"),
            Relation::Child => t!("Kind"),
            Relation::Sibling => t!("Geschwister"),
        }
    }
}

/// The person to link: someone new or someone who is already in the tree.
pub enum Who<'a> {
    New(&'a NewPerson),
    Existing(&'a str),
}

/// Refuses to link somebody as what they are already: it would make a second family of the
/// same persons.
fn refuse_known_relative(tree: &Tree, anchor: &str, relation: Relation, other: &str) -> Result<()> {
    let parents = |x: &str| tree.parent_families(x).into_iter().flat_map(|(_, a, b)| [a, b]).flatten().collect::<Vec<_>>();
    let has = |list: &[String], x: &str| list.iter().any(|y| y == x);
    let known = match relation {
        Relation::Father | Relation::Mother => has(&parents(anchor), other).then_some(t!("Elternteil")),
        Relation::Child => has(&parents(other), anchor).then_some(t!("Kind")),
        Relation::Partner => tree.partner_families(anchor).iter().any(|(_, p)| p.as_deref() == Some(other)).then_some(t!("Partner")),
        Relation::Sibling => None,
    };
    match known {
        Some(what) => Err(Error(tf!("{} ist schon als {what} von {} eingetragen.", tree.person_name(other), tree.person_name(anchor)))),
        None => Ok(()),
    }
}

/// Links a person as father, mother, partner, child or sibling of `anchor`.
/// `family` names the family to use for a child (one of the anchor's partner families) or
/// for a parent/sibling (one of the anchor's parent families); `None` picks or creates one.
/// Returns the cross reference of the linked person.
pub fn add_relative(store: &Store, tree: &mut Tree, anchor: &str, relation: Relation, who: Who<'_>, family: Option<&str>) -> Result<String> {
    if tree.person(anchor).is_none() {
        return Err(Error(t!("Die Person existiert nicht.").into()));
    }
    let anchor_name = tree.person_name(anchor);
    let mut work = Work::new(tree);
    let other = match who {
        Who::New(new) => build_person(&mut work, new),
        Who::Existing(x) => {
            if x == anchor {
                return Err(Error(t!("Eine Person kann nicht mit sich selbst verknüpft werden.").into()));
            }
            if tree.person(x).is_none() {
                return Err(Error(t!("Die gewählte Person existiert nicht.").into()));
            }
            refuse_known_relative(tree, anchor, relation, x)?;
            x.to_string()
        }
    };
    // An empty name asks for a new family even if there is one that has room.
    if let Some(family) = family.filter(|f| !f.is_empty()) {
        work.need(family, RecordType::Family)?;
    }
    match relation {
        Relation::Father | Relation::Mother => {
            let tag = if relation == Relation::Father { "HUSB" } else { "WIFE" };
            let candidates: Vec<String> = match family {
                Some(f) => vec![f.to_string()],
                None => tree.person(anchor).map(|p| p.famc.clone()).unwrap_or_default(),
            };
            let free = candidates.into_iter().find(|f| work.peek(f).is_some_and(|n| n.tag == "FAM" && !has_partner(n, tag) && !is_couple(n)));
            match free {
                Some(fam) => place_partner(&mut work, &fam, tag, &other)?,
                None => {
                    let (h, w) = if tag == "HUSB" { (Some(other.as_str()), None) } else { (None, Some(other.as_str())) };
                    build_family(&mut work, h, w, &[anchor])?;
                }
            }
        }
        Relation::Partner => {
            let (h, w) = partner_roles(&work, anchor, Some(&other));
            build_family(&mut work, h, w, &[])?;
        }
        Relation::Child => {
            let fam = match family {
                Some(f) => Some(f.to_string()),
                None => {
                    let fams = tree.person(anchor).map(|p| p.fams.clone()).unwrap_or_default();
                    if fams.len() == 1 { fams.into_iter().next() } else { None }
                }
            };
            match fam {
                Some(fam) => join_as_child(&mut work, &fam, &other)?,
                None => {
                    let (h, w) = partner_roles(&work, anchor, None);
                    build_family(&mut work, h, w, &[&other])?;
                }
            }
        }
        Relation::Sibling => {
            let fam = family.map(str::to_string).or_else(|| tree.person(anchor).and_then(|p| p.famc.first().cloned()));
            match fam {
                Some(fam) => join_as_child(&mut work, &fam, &other)?,
                None => {
                    build_family(&mut work, None, None, &[anchor, &other])?;
                }
            }
        }
    }
    refuse_loops(&work, &[anchor, &other])?;
    let label = tf!("{} von {anchor_name}: {}", relation.label(), work.name(&other));
    let changes = work_changes(work);
    store.commit(tree, &label, changes)?;
    Ok(other)
}

/// Adds an existing person to a family as partner or child.
pub fn join_family(store: &Store, tree: &mut Tree, fam: &str, person: &str, as_child: bool) -> Result<bool> {
    let label = tf!("{} in Familie {}: {}", if as_child { t!("Kind") } else { t!("Partner") }, tree.title(fam), tree.person_name(person));
    let mut work = Work::new(tree);
    if as_child { join_as_child(&mut work, fam, person)? } else { join_as_partner(&mut work, fam, person)? }
    let children = tree.family(fam).map(|f| f.children.clone()).unwrap_or_default();
    refuse_loops(&work, &children.iter().map(String::as_str).chain([person]).collect::<Vec<_>>())?;
    let changes = work_changes(work);
    store.commit(tree, &label, changes)
}

/// Family events that keep a family alive even with a single member.
fn has_family_facts(family: &Node) -> bool {
    family.children.iter().any(|c| !matches!(c.tag.as_str(), "HUSB" | "WIFE" | "CHIL" | "CHAN" | "RFN" | "RIN" | "_UID" | "REFN") && !c.is_junk())
}

fn member_count(family: &Node) -> usize {
    family.children.iter().filter(|c| matches!(c.tag.as_str(), "HUSB" | "WIFE" | "CHIL") && c.pointer().is_some()).count()
}

/// Deletes a family that has become pointless (at most one member, no events).
fn drop_empty_family(work: &mut Work<'_>, fam: &str) -> Result<()> {
    let Some(node) = work.peek(fam) else { return Ok(()) };
    if node.tag != "FAM" || member_count(node) > 1 || has_family_facts(node) {
        return Ok(());
    }
    work.for_linked(fam, &|n| remove_links(n, fam))?;
    work.delete(fam);
    Ok(())
}

/// Takes a person out of a family (both sides). A family left without sense is deleted.
pub fn unlink_from_family(store: &Store, tree: &mut Tree, fam: &str, person: &str) -> Result<bool> {
    let label = tf!("Verknüpfung gelöst: {} – {}", tree.person_name(person), tree.title(fam));
    let mut work = Work::new(tree);
    work.node(fam)?.children.retain(|c| !(matches!(c.tag.as_str(), "HUSB" | "WIFE" | "CHIL") && c.pointer() == Some(person)));
    // The family may name somebody who is not in the tree.
    if work.peek(person).is_some() {
        work.node(person)?.children.retain(|c| !(matches!(c.tag.as_str(), "FAMS" | "FAMC") && c.pointer() == Some(fam)));
    }
    drop_empty_family(&mut work, fam)?;
    let changes = work_changes(work);
    store.commit(tree, &label, changes)
}

/// Deletes a record and every line in other records that points to it.
pub fn delete_record(store: &Store, tree: &mut Tree, xref: &str) -> Result<bool> {
    let Some(record) = tree.get(xref) else { return Err(Error(t!("Der Datensatz existiert nicht.").into())) };
    let label = tf!("{} gelöscht: {}", record.rtype.label(), tree.title(xref));
    // With a second record of the same reference the links stay: they mean that one now.
    let doubled = tree.records.iter().any(|r| r.id != record.id && r.xref() == xref);
    if doubled {
        let id = record.id;
        return store.commit(tree, &label, vec![Change::Delete { id }]);
    }
    let linked: Vec<String> = tree.backlinks(xref).to_vec();
    let is_person = record.rtype == RecordType::Individual;
    let mut work = Work::new(tree);
    work.for_linked(xref, &|n| remove_links(n, xref))?;
    work.delete(xref);
    // A family does not lose its sense because a source or a picture is gone.
    for other in linked.iter().filter(|_| is_person) {
        drop_empty_family(&mut work, other)?;
    }
    let changes = work_changes(work);
    store.commit(tree, &label, changes)
}

/// Moves the child lines of a family into the order of birth (unknown births last).
pub fn sort_children(store: &Store, tree: &mut Tree, fam: &str) -> Result<bool> {
    let label = tf!("Kinder nach Geburt sortiert: {}", tree.title(fam));
    let key = |x: &str| tree.person(x).and_then(|p| p.birth.as_ref()).map(|e| e.date.sort_key()).unwrap_or(i32::MAX);
    let mut work = Work::new(tree);
    let node = work.node(fam)?;
    let positions: Vec<usize> = node.children.iter().enumerate().filter(|(_, c)| c.tag == "CHIL").map(|(i, _)| i).collect();
    let mut lines: Vec<Node> = positions.iter().map(|i| node.children[*i].clone()).collect();
    lines.sort_by_key(|c| key(c.pointer().unwrap_or("")));
    for (pos, line) in positions.into_iter().zip(lines) {
        node.children[pos] = line;
    }
    let changes = work_changes(work);
    store.commit(tree, &label, changes)
}

/// Merges `drop` into `keep`: lines that `keep` does not have yet are taken over, every
/// pointer to `drop` is turned to `keep`, then `drop` is deleted.
pub fn merge_records(store: &Store, tree: &mut Tree, keep: &str, drop: &str) -> Result<bool> {
    let (Some(a), Some(b)) = (tree.get(keep), tree.get(drop)) else { return Err(Error(t!("Der Datensatz existiert nicht.").into())) };
    if keep == drop || a.node.tag != b.node.tag {
        return Err(Error(t!("Nur zwei verschiedene Datensätze derselben Art lassen sich zusammenführen.").into()));
    }
    if a.rtype == RecordType::Individual && tree.partner_families(keep).iter().any(|(_, p)| p.as_deref() == Some(drop)) {
        return Err(Error(tf!("{} und {} sind ein Paar und können nicht dieselbe Person sein.", tree.person_name(keep), tree.person_name(drop))));
    }
    let label = tf!("Zusammengeführt: {} ← {}", tree.title(keep), tree.title(drop));
    let extra: Vec<Node> = b.node.children.iter().filter(|c| c.tag != "CHAN" && !c.is_junk()).cloned().collect();
    let is_family = a.rtype == RecordType::Family;
    let mut work = Work::new(tree);
    let eol = work.eol();
    let target = work.node(keep)?;
    target.fix_eol(eol);
    let is_partner = |line: &Node| matches!(line.tag.as_str(), "HUSB" | "WIFE");
    for mut line in extra {
        // The same person can be the husband in one record and the wife in the other.
        if is_family && is_partner(&line) && target.children.iter().any(|c| is_partner(c) && c.pointer().is_some() && c.pointer() == line.pointer()) {
            continue;
        }
        line.fix_eol(eol);
        let text = gedcom::write_record(&line);
        if !target.children.iter().any(|c| gedcom::write_record(c) == text) {
            let pos = if target.children.last().map(|c| c.tag == "CHAN").unwrap_or(false) { target.children.len() - 1 } else { target.children.len() };
            target.children.insert(pos, line);
        }
    }
    work.for_linked(drop, &|n| {
        redirect(n, drop, keep, eol);
        dedupe_pointers(n, keep);
    })?;
    // The kept record may now point to itself, also with lines it took over: drop those.
    let node = work.node(keep)?;
    redirect(node, drop, keep, eol);
    remove_links(node, keep);
    let targets: HashSet<String> = crate::model::links_of(node).into_iter().map(|(_, t)| t).collect();
    for target in targets {
        dedupe_pointers(node, &target);
    }
    work.delete(drop);
    if is_family {
        let node = work.peek(keep).ok_or_else(|| Error(t!("Der Datensatz existiert nicht.").into()))?;
        let members = |tags: &[&str]| -> Vec<String> { node.children.iter().filter(|c| tags.contains(&c.tag.as_str())).filter_map(|c| c.pointer().map(str::to_string)).collect() };
        let children = members(&["CHIL"]);
        refuse_loops(&work, &children.iter().map(String::as_str).collect::<Vec<_>>())?;
        let partners: HashSet<String> = members(&["HUSB", "WIFE"]).into_iter().collect();
        let before = |x: &str| tree.family(x).map(|f| [&f.husband, &f.wife].into_iter().flatten().count()).unwrap_or(0);
        if partners.len() > 2.max(before(keep)) {
            return Err(Error(t!("Die beiden Familien haben zusammen mehr als zwei Partner. Führe zuerst die Personen zusammen, die dieselben sind.").into()));
        }
    } else if tree.person(keep).is_some() {
        refuse_loops(&work, &[keep])?;
    }
    let changes = work_changes(work);
    store.commit(tree, &label, changes)
}

/// Removes a second pointer line to `target` below the same parent ("1 CHIL @I1@" twice).
/// A line with something below it wins over a bare one.
fn dedupe_pointers(node: &mut Node, target: &str) {
    let mut seen: HashSet<String> = node.children.iter().filter(|c| !c.children.is_empty() && c.pointer() == Some(target)).map(|c| c.tag.clone()).collect();
    node.children.retain(|c| c.pointer() != Some(target) || !c.children.is_empty() || seen.insert(c.tag.clone()));
    for child in &mut node.children {
        dedupe_pointers(child, target);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gedcom::write_record;

    const BASE: &str = "0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Hans /Müller/\n1 SEX M\n1 _XYZ bleibt\n0 @I2@ INDI\n1 NAME Anna /Huber/\n1 SEX F\n0 @S1@ SOUR\n1 TITL Buch\n0 TRLR\n";

    fn setup(text: &str) -> (Store, Tree) {
        let mut store = Store::open_in_memory().unwrap();
        store.update_chan = false;
        let id = store.import("t", "T", text.as_bytes(), "").unwrap().tree_id;
        let tree = store.load(id).unwrap();
        (store, tree)
    }

    fn text(tree: &Tree, xref: &str) -> String {
        write_record(tree.node(xref).unwrap())
    }

    fn export(store: &Store, tree: &Tree) -> String {
        String::from_utf8(store.export(tree.info.id, false).unwrap().bytes).unwrap()
    }

    #[test]
    fn partner_child_parent_sibling() {
        let (store, mut tree) = setup(BASE);
        add_relative(&store, &mut tree, "I1", Relation::Partner, Who::Existing("I2"), None).unwrap();
        assert_eq!(text(&tree, "F3"), "0 @F3@ FAM\n1 HUSB @I1@\n1 WIFE @I2@\n");
        assert_eq!(text(&tree, "I1"), "0 @I1@ INDI\n1 NAME Hans /Müller/\n1 SEX M\n1 _XYZ bleibt\n1 FAMS @F3@\n");
        let child = add_relative(&store, &mut tree, "I1", Relation::Child, Who::New(&NewPerson { given: "Karl".into(), surname: "Müller".into(), sex: Sex::Male, birth_date: "12.3.1880".into(), birth_place: "Wien".into(), ..Default::default() }), None).unwrap();
        assert_eq!(text(&tree, &child), "0 @I4@ INDI\n1 NAME Karl /Müller/\n2 GIVN Karl\n2 SURN Müller\n1 SEX M\n1 BIRT\n2 DATE 12 MAR 1880\n2 PLAC Wien\n1 FAMC @F3@\n");
        assert_eq!(tree.family("F3").unwrap().children, vec!["I4".to_string()]);
        let sibling = add_relative(&store, &mut tree, &child, Relation::Sibling, Who::New(&NewPerson { given: "Eva".into(), sex: Sex::Female, ..Default::default() }), None).unwrap();
        assert_eq!(tree.family("F3").unwrap().children, vec!["I4".to_string(), sibling.clone()]);
        // A mother for Anna: new family with Anna as child.
        let mother = add_relative(&store, &mut tree, "I2", Relation::Mother, Who::New(&NewPerson { given: "Rosa".into(), sex: Sex::Female, ..Default::default() }), None).unwrap();
        assert_eq!(tree.mother("I2").as_deref(), Some(mother.as_str()));
        let father = add_relative(&store, &mut tree, "I2", Relation::Father, Who::New(&NewPerson { given: "Paul".into(), sex: Sex::Male, ..Default::default() }), None).unwrap();
        assert_eq!(tree.father("I2").as_deref(), Some(father.as_str()));
        let fam = &tree.person("I2").unwrap().famc[0];
        assert!(text(&tree, fam).starts_with(&format!("0 @{fam}@ FAM\n1 HUSB @{father}@\n1 WIFE @{mother}@\n1 CHIL @I2@\n")));
        // New records stand behind the last record of their type, the trailer stays last.
        let out = export(&store, &tree);
        assert!(out.ends_with("0 TRLR\n"));
        assert!(out.find("0 @I4@ INDI").unwrap() < out.find("0 @S1@ SOUR").unwrap());
        assert!(out.find("0 @F3@ FAM").unwrap() > out.find("0 @S1@ SOUR").unwrap());
        assert!(add_relative(&store, &mut tree, "I1", Relation::Partner, Who::Existing("I1"), None).is_err());
    }

    #[test]
    fn unlink_and_delete_clean_up_both_sides() {
        let (store, mut tree) = setup(BASE);
        add_relative(&store, &mut tree, "I1", Relation::Partner, Who::Existing("I2"), None).unwrap();
        create_record(&store, &mut tree, RecordType::Note, "Notiz", |n, eol| n.set_text("Eine Notiz", eol)).unwrap();
        let mut hans = tree.node("I1").unwrap().clone();
        let birth = hans.add("BIRT", "", Eol::Lf);
        let cite = birth.add("SOUR", "@S1@", Eol::Lf);
        cite.add("PAGE", "5", Eol::Lf);
        let id = tree.get("I1").unwrap().id;
        save_record(&store, &mut tree, id, hans, "Geburt").unwrap();
        assert_eq!(tree.backlinks("S1"), ["I1".to_string()]);
        // Deleting the source removes the citation with its page.
        delete_record(&store, &mut tree, "S1").unwrap();
        assert!(tree.get("S1").is_none());
        assert!(text(&tree, "I1").contains("1 BIRT\n") && !text(&tree, "I1").contains("SOUR"));
        // Deleting Anna leaves a family with one member and no events: it goes too.
        delete_record(&store, &mut tree, "I2").unwrap();
        assert!(tree.get("F3").is_none());
        assert!(!text(&tree, "I1").contains("FAMS"));
        // Undo brings everything back step by step.
        let id = tree.info.id;
        while store.undo(id).unwrap().is_some() {}
        assert_eq!(String::from_utf8(store.export(id, false).unwrap().bytes).unwrap(), BASE);
        while store.redo(id).unwrap().is_some() {}
        let tree = store.load(id).unwrap();
        assert!(tree.get("I2").is_none() && tree.get("S1").is_none() && tree.get("N4").is_some());
    }

    #[test]
    fn unlink_keeps_family_with_events() {
        let (store, mut tree) = setup("0 HEAD\n0 @I1@ INDI\n1 FAMS @F1@\n0 @I2@ INDI\n1 FAMS @F1@\n0 @F1@ FAM\n1 HUSB @I1@\n1 WIFE @I2@\n1 MARR\n2 DATE 1900\n0 TRLR\n");
        unlink_from_family(&store, &mut tree, "F1", "I2").unwrap();
        assert_eq!(text(&tree, "F1"), "0 @F1@ FAM\n1 HUSB @I1@\n1 MARR\n2 DATE 1900\n");
        assert_eq!(text(&tree, "I2"), "0 @I2@ INDI\n");
        unlink_from_family(&store, &mut tree, "F1", "I1").unwrap();
        assert!(tree.get("F1").is_some(), "a family with a marriage stays");
    }

    #[test]
    fn merge_moves_lines_and_links() {
        let (store, mut tree) = setup(
            "0 HEAD\n0 @I1@ INDI\n1 NAME Hans /Müller/\n1 SEX M\n1 FAMC @F1@\n0 @I2@ INDI\n1 NAME Hans /Müller/\n1 SEX M\n1 BIRT\n2 DATE 1900\n1 FAMC @F1@\n1 FAMS @F2@\n0 @F1@ FAM\n1 CHIL @I1@\n1 CHIL @I2@\n0 @F2@ FAM\n1 HUSB @I2@\n1 MARR\n0 TRLR\n",
        );
        merge_records(&store, &mut tree, "I1", "I2").unwrap();
        assert!(tree.get("I2").is_none());
        assert_eq!(text(&tree, "I1"), "0 @I1@ INDI\n1 NAME Hans /Müller/\n1 SEX M\n1 FAMC @F1@\n1 BIRT\n2 DATE 1900\n1 FAMS @F2@\n");
        assert_eq!(text(&tree, "F1"), "0 @F1@ FAM\n1 CHIL @I1@\n");
        assert_eq!(text(&tree, "F2"), "0 @F2@ FAM\n1 HUSB @I1@\n1 MARR\n");
        assert!(merge_records(&store, &mut tree, "I1", "F1").is_err());
    }

    #[test]
    fn change_date_is_written_like_webtrees() {
        let (mut store, mut tree) = setup("0 HEAD\n0 @I1@ INDI\n1 NAME A /B/\n1 CHAN\n2 DATE 1 JAN 2020\n3 TIME 10:00:00\n2 _WT_USER alt\n0 TRLR\n");
        store.update_chan = true;
        let mut node = tree.node("I1").unwrap().clone();
        node.add("OCCU", "Bäcker", Eol::Lf);
        let id = tree.get("I1").unwrap().id;
        // Saving without a difference changes nothing.
        let same = tree.node("I1").unwrap().clone();
        assert!(!save_record(&store, &mut tree, id, same, "nichts").unwrap());
        assert!(save_record(&store, &mut tree, id, node, "Beruf").unwrap());
        let t = text(&tree, "I1");
        assert!(t.starts_with("0 @I1@ INDI\n1 NAME A /B/\n1 OCCU Bäcker\n1 CHAN\n2 DATE "), "{t}");
        assert!(!t.contains("_WT_USER") && !t.contains("2020") && t.contains("\n3 TIME "));
        assert_eq!(t.matches("1 CHAN").count(), 1);
    }

    #[test]
    fn sort_children_by_birth() {
        let (store, mut tree) = setup("0 HEAD\n0 @I1@ INDI\n1 BIRT\n2 DATE 1905\n0 @I2@ INDI\n1 BIRT\n2 DATE 1 JAN 1901\n0 @I3@ INDI\n0 @F1@ FAM\n1 CHIL @I3@\n1 CHIL @I1@\n1 MARR\n1 CHIL @I2@\n0 TRLR\n");
        sort_children(&store, &mut tree, "F1").unwrap();
        assert_eq!(text(&tree, "F1"), "0 @F1@ FAM\n1 CHIL @I2@\n1 CHIL @I1@\n1 MARR\n1 CHIL @I3@\n");
    }

    #[test]
    fn duplicate_cross_reference_is_refused() {
        let (store, mut tree) = setup(BASE);
        let mut node = tree.node("I2").unwrap().clone();
        node.xref = "I1".into();
        let id = tree.get("I2").unwrap().id;
        assert!(save_record(&store, &mut tree, id, node, "x").is_err());
    }

    #[test]
    fn single_fields_change_only_their_own_lines() {
        let source = "0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Hans Peter /Müller/ jun.\n2 GIVN Hans Peter\n2 SURN Müller\n2 _MARNM Hans /Huber/\n1 SEX M\n1 _XYZ bleibt\n1 DEAT Y\n1 OCCU Schmied\n2 SOUR @S1@\n3 PAGE 12\n1 FAMS @F9@\n1 NOTE Text\n1 CHAN\n2 DATE 1 JAN 2020\n0 @S1@ SOUR\n1 TITL Buch\n0 TRLR\n";
        let (store, mut tree) = setup(source);
        // Nothing changed: nothing written.
        assert!(!update_record(&store, &mut tree, "I1", "nichts", |_, _| {}).unwrap());
        assert!(update_record(&store, &mut tree, "I1", "Felder", |node, eol| {
            set_name(node, " Hans  Paul ", "Maier", eol);
            set_sex(node, Sex::Other, eol);
            // A birth that was not there: after name and sex, date before place.
            let birth = insert_fact(node, "BIRT", eol);
            set_part(&mut node.children[birth], Part::Place, " Wien ", eol);
            set_part(&mut node.children[birth], Part::Date, "12.3.1850", eol);
            assert!(cite(&mut node.children[birth], "S1", eol));
            assert!(!cite(&mut node.children[birth], "S1", eol));
            // The death gets a date; what was there stays.
            let death = fact_position(node, "DEAT", 0).unwrap();
            set_part(&mut node.children[death], Part::Date, "um 1920", eol);
            // A burial goes after the last fact, a second note to the end before the change date.
            let burial = insert_fact(node, "BURI", eol);
            set_part(&mut node.children[burial], Part::Place, "Linz", eol);
            let note = insert_fact(node, "NOTE", eol);
            set_part(&mut node.children[note], Part::Value, "Zweite Notiz", eol);
            let job = fact_position(node, "OCCU", 0).unwrap();
            set_part(&mut node.children[job], Part::Value, "Hufschmied", eol);
        })
        .unwrap());
        assert_eq!(
            text(&tree, "I1"),
            "0 @I1@ INDI\n1 NAME Hans Paul /Maier/ jun.\n2 GIVN Hans Paul\n2 SURN Maier\n2 _MARNM Hans /Huber/\n1 SEX X\n1 BIRT\n2 DATE 12 MAR 1850\n2 PLAC Wien\n2 SOUR @S1@\n1 _XYZ bleibt\n1 DEAT Y\n2 DATE ABT 1920\n1 OCCU Hufschmied\n2 SOUR @S1@\n3 PAGE 12\n1 BURI\n2 PLAC Linz\n1 FAMS @F9@\n1 NOTE Text\n1 NOTE Zweite Notiz\n1 CHAN\n2 DATE 1 JAN 2020\n"
        );
        // Emptying date and place leaves an empty line that can be dropped; a citation goes with its page.
        update_record(&store, &mut tree, "I1", "leeren", |node, eol| {
            let burial = fact_position(node, "BURI", 0).unwrap();
            set_part(&mut node.children[burial], Part::Place, "", eol);
            assert!(is_empty_fact(&node.children[burial]));
            node.children.remove(burial);
            let job = fact_position(node, "OCCU", 0).unwrap();
            assert!(uncite(&mut node.children[job], "S1"));
            assert!(!is_empty_fact(&node.children[job]));
        })
        .unwrap();
        assert!(!text(&tree, "I1").contains("BURI") && text(&tree, "I1").contains("1 OCCU Hufschmied\n1 FAMS"));
        // One step back per change.
        store.undo(tree.info.id).unwrap();
        store.undo(tree.info.id).unwrap();
        assert_eq!(export(&store, &tree), source);
    }

    #[test]
    fn names_without_slashes_and_missing_lines() {
        let (store, mut tree) = setup("0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Anna Maria\n0 @I2@ INDI\n1 FAMS @F1@\n0 @F1@ FAM\n1 HUSB @I2@\n1 CHIL @I1@\n0 TRLR\n");
        update_record(&store, &mut tree, "I1", "Name", |node, eol| set_name(node, "Anna", "", eol)).unwrap();
        assert_eq!(text(&tree, "I1"), "0 @I1@ INDI\n1 NAME Anna\n");
        update_record(&store, &mut tree, "I1", "Name", |node, eol| set_name(node, "Anna", "Huber", eol)).unwrap();
        assert_eq!(text(&tree, "I1"), "0 @I1@ INDI\n1 NAME Anna /Huber/\n");
        update_record(&store, &mut tree, "I2", "Name", |node, eol| {
            set_sex(node, Sex::Male, eol);
            set_name(node, "Josef", "Huber", eol);
        })
        .unwrap();
        assert_eq!(text(&tree, "I2"), "0 @I2@ INDI\n1 NAME Josef /Huber/\n2 GIVN Josef\n2 SURN Huber\n1 SEX M\n1 FAMS @F1@\n");
        update_record(&store, &mut tree, "F1", "Heirat", |node, eol| {
            let marriage = insert_fact(node, "MARR", eol);
            set_part(&mut node.children[marriage], Part::Date, "3.6.1876", eol);
        })
        .unwrap();
        assert_eq!(text(&tree, "F1"), "0 @F1@ FAM\n1 HUSB @I2@\n1 MARR\n2 DATE 3 JUN 1876\n1 CHIL @I1@\n");
    }

    #[test]
    fn a_new_person_cites_the_source_for_new_entries() {
        let (store, mut tree) = setup(BASE);
        let with_birth = create_person(&store, &mut tree, &NewPerson { given: "Eva".into(), birth_date: "1900".into(), death_place: "Graz".into(), source: Some("S1".into()), ..Default::default() }).unwrap();
        assert_eq!(text(&tree, &with_birth), "0 @I3@ INDI\n1 NAME Eva //\n2 GIVN Eva\n1 SEX U\n1 BIRT\n2 DATE 1900\n2 SOUR @S1@\n1 DEAT\n2 PLAC Graz\n2 SOUR @S1@\n");
        let bare = create_person(&store, &mut tree, &NewPerson { given: "Ida".into(), source: Some("S1".into()), ..Default::default() }).unwrap();
        assert!(text(&tree, &bare).ends_with("1 SEX U\n1 SOUR @S1@\n"));
        assert_eq!(tree.backlinks("S1").len(), 2);
    }

    #[test]
    fn the_sex_is_guessed_from_names_in_the_tree() {
        let (_, tree) = setup("0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Hans Peter /Müller/\n1 SEX M\n0 @I2@ INDI\n1 NAME Anna /Huber/\n1 SEX F\n0 @I3@ INDI\n1 NAME Kim /A/\n1 SEX F\n0 @I4@ INDI\n1 NAME Kim /B/\n1 SEX M\n0 TRLR\n");
        assert_eq!(guess_sex(&tree, "hans"), Sex::Male);
        assert_eq!(guess_sex(&tree, "Anna Maria"), Sex::Female);
        assert_eq!(guess_sex(&tree, "Kim"), Sex::Unknown);
        assert_eq!(guess_sex(&tree, "Peter"), Sex::Unknown);
        assert_eq!(guess_sex(&tree, ""), Sex::Unknown);
    }

    #[test]
    fn a_citation_is_changed_line_by_line() {
        let text = "0 @I1@ INDI\n1 NAME Eva /Muster/\n1 BIRT\n2 DATE 1850\n2 SOUR @S1@\n3 PAGE S. 4\n3 _X eigen\n2 SOUR Familienbibel\n1 CHAN\n2 DATE 1 JAN 2020\n";
        let mut node = crate::gedcom::parse_record(text);
        let birth = fact_mut(&mut node, "BIRT", 0).unwrap();
        let first = &mut birth.children[1];
        let old = citation_text(first);
        assert_eq!(old, CitationText { page: "S. 4".into(), ..CitationText::default() });
        // Nothing different: nothing is written.
        set_citation_text(first, &old, &old.clone(), Eol::Lf);
        assert_eq!(crate::gedcom::write_record(&node), text);
        let first = &mut fact_mut(&mut node, "BIRT", 0).unwrap().children[1];
        set_citation_text(first, &old, &CitationText { page: "S. 5".into(), quality: "3".into(), text: "getauft\nam Sonntag".into() }, Eol::Lf);
        // A source that is only described has its words directly below it.
        let second = &mut fact_mut(&mut node, "BIRT", 0).unwrap().children[2];
        set_citation_text(second, &CitationText::default(), &CitationText { page: "vorne".into(), text: "Eva".into(), ..CitationText::default() }, Eol::Lf);
        let expected = text
            .replace("3 PAGE S. 4\n", "3 PAGE S. 5\n3 DATA\n4 TEXT getauft\n5 CONT am Sonntag\n")
            .replace("3 _X eigen\n", "3 _X eigen\n3 QUAY 3\n")
            .replace("2 SOUR Familienbibel\n", "2 SOUR Familienbibel\n3 PAGE vorne\n3 TEXT Eva\n");
        assert_eq!(crate::gedcom::write_record(&node), expected);
        // Emptied again: the lines go, also the DATA that only held the words.
        let first = &mut fact_mut(&mut node, "BIRT", 0).unwrap().children[1];
        let now = citation_text(first);
        set_citation_text(first, &now, &CitationText { page: "S. 4".into(), ..CitationText::default() }, Eol::Lf);
        let second = &mut fact_mut(&mut node, "BIRT", 0).unwrap().children[2];
        let now = citation_text(second);
        set_citation_text(second, &now, &CitationText::default(), Eol::Lf);
        assert_eq!(crate::gedcom::write_record(&node), text);
        // The person as a whole: before the change date.
        assert!(cite(fact_mut(&mut node, "", 0).unwrap(), "S2", Eol::Lf));
        assert_eq!(crate::gedcom::write_record(&node), text.replace("1 CHAN\n", "1 SOUR @S2@\n1 CHAN\n"));
        assert!(remove_citation(fact_mut(&mut node, "", 0).unwrap(), 0) && !remove_citation(fact_mut(&mut node, "", 0).unwrap(), 0));
        assert_eq!(crate::gedcom::write_record(&node), text);
    }
}
