//! Editing a tree: every function is one step in the change log (and one undo).
//!
//! Records are changed as GEDCOM nodes, so lines TreeCraft does not know stay where they are.
//! Links between persons and families are always written on both sides.

use crate::gedcom::{self, Eol, Node};
use crate::model::{RecordType, Sex, Tree};
use crate::store::{Change, Error, Result, Store};

/// Records being changed in one step.
struct Work<'a> {
    tree: &'a Tree,
    /// (xref, node, is new)
    nodes: Vec<(String, Node, bool)>,
    deleted: Vec<String>,
}

impl<'a> Work<'a> {
    fn new(tree: &'a Tree) -> Work<'a> {
        Work { tree, nodes: Vec::new(), deleted: Vec::new() }
    }

    fn eol(&self) -> Eol {
        self.tree.info.eol
    }

    /// The record to change (a copy of the tree's record on first use).
    fn node(&mut self, xref: &str) -> Result<&mut Node> {
        if self.deleted.iter().any(|d| d == xref) {
            return Err(Error(format!("Der Datensatz {xref} wurde gelöscht.")));
        }
        if let Some(pos) = self.nodes.iter().position(|(x, _, _)| x == xref) {
            return Ok(&mut self.nodes[pos].1);
        }
        let node = self.tree.node(xref).ok_or_else(|| Error(format!("Der Datensatz {xref} existiert nicht.")))?.clone();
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
        let node = Node::record(&xref, rtype.tag()).with_eol(self.eol());
        self.nodes.push((xref, node, true));
        &mut self.nodes.last_mut().unwrap().1
    }

    fn delete(&mut self, xref: &str) {
        self.nodes.retain(|(x, _, _)| x != xref);
        if !self.deleted.iter().any(|d| d == xref) {
            self.deleted.push(xref.to_string());
        }
    }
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
}

impl NewPerson {
    fn display(&self) -> String {
        let name = format!("{} {}", self.given.trim(), self.surname.trim());
        if name.trim().is_empty() { crate::model::UNKNOWN_NAME.to_string() } else { name.trim().to_string() }
    }
}

fn build_person(work: &mut Work<'_>, new: &NewPerson) -> String {
    let eol = work.eol();
    let node = work.create(RecordType::Individual);
    let (given, surname) = (new.given.trim(), new.surname.trim());
    let name = node.add("NAME", format!("{given} /{surname}/").trim(), eol);
    if !given.is_empty() {
        name.add("GIVN", given, eol);
    }
    if !surname.is_empty() {
        name.add("SURN", surname, eol);
    }
    let sex = match new.sex {
        Sex::Male => "M",
        Sex::Female => "F",
        Sex::Other => "X",
        Sex::Unknown => "U",
    };
    node.add("SEX", sex, eol);
    for (tag, date, place) in [("BIRT", &new.birth_date, &new.birth_place), ("DEAT", &new.death_date, &new.death_place)] {
        let date = crate::date::normalise_input(date);
        if date.is_empty() && place.trim().is_empty() {
            continue;
        }
        let event = node.add(tag, "", eol);
        if !date.is_empty() {
            event.add("DATE", &date, eol);
        }
        if !place.trim().is_empty() {
            event.add("PLAC", place.trim(), eol);
        }
    }
    node.xref.clone()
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

/// Adds a person as partner to a family (free HUSB or WIFE place, by sex).
fn join_as_partner(work: &mut Work<'_>, fam: &str, person: &str) -> Result<()> {
    let eol = work.eol();
    let sex = work.peek(person).map(|n| n.child_text("SEX").trim().to_uppercase()).unwrap_or_default();
    let family = work.node(fam)?;
    let (has_husband, has_wife) = (family.child("HUSB").is_some(), family.child("WIFE").is_some());
    let tag = match (has_husband, has_wife) {
        (true, true) => return Err(Error("Die Familie hat schon zwei Partner.".into())),
        (true, false) => "WIFE",
        (false, true) => "HUSB",
        (false, false) => {
            if sex == "F" { "WIFE" } else { "HUSB" }
        }
    };
    // HUSB first, WIFE behind it, both in front of the children.
    let pos = if tag == "HUSB" { 0 } else { family.children.iter().position(|c| c.tag == "HUSB").map(|p| p + 1).unwrap_or(0) };
    let mut line = Node::new(1, tag, "").with_eol(eol);
    line.set_text(&pointer_value(person), eol);
    family.children.insert(pos, line);
    if !has_pointer(work.node(person)?, "FAMS", fam) {
        push_line(work.node(person)?, "FAMS", &pointer_value(fam), eol);
    }
    Ok(())
}

fn join_as_child(work: &mut Work<'_>, fam: &str, child: &str) -> Result<()> {
    let eol = work.eol();
    let family = work.node(fam)?;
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
    }
    Ok(())
}

// ----- public operations -----

/// Saves an edited record (found by its database id, so the cross reference may change).
pub fn save_record(store: &Store, tree: &mut Tree, id: i64, node: Node, label: &str) -> Result<bool> {
    if let Some(other) = tree.records.iter().find(|r| r.id != id && !node.xref.is_empty() && r.node.xref == node.xref) {
        return Err(Error(format!("Die Kennung @{}@ gehört schon zu „{}“.", node.xref, tree.title(other.xref()))));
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
    store.commit(tree, &format!("Person angelegt: {}", new.display()), changes)?;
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
            Relation::Father => "Vater",
            Relation::Mother => "Mutter",
            Relation::Partner => "Partner",
            Relation::Child => "Kind",
            Relation::Sibling => "Geschwister",
        }
    }
}

/// The person to link: someone new or someone who is already in the tree.
pub enum Who<'a> {
    New(&'a NewPerson),
    Existing(&'a str),
}

/// Links a person as father, mother, partner, child or sibling of `anchor`.
/// `family` names the family to use for a child (one of the anchor's partner families) or
/// for a parent/sibling (one of the anchor's parent families); `None` picks or creates one.
/// Returns the cross reference of the linked person.
pub fn add_relative(store: &Store, tree: &mut Tree, anchor: &str, relation: Relation, who: Who<'_>, family: Option<&str>) -> Result<String> {
    if tree.person(anchor).is_none() {
        return Err(Error("Die Person existiert nicht.".into()));
    }
    let anchor_name = tree.person_name(anchor);
    let mut work = Work::new(tree);
    let other = match who {
        Who::New(new) => build_person(&mut work, new),
        Who::Existing(x) => {
            if x == anchor {
                return Err(Error("Eine Person kann nicht mit sich selbst verknüpft werden.".into()));
            }
            if tree.person(x).is_none() {
                return Err(Error("Die gewählte Person existiert nicht.".into()));
            }
            x.to_string()
        }
    };
    match relation {
        Relation::Father | Relation::Mother => {
            let tag = if relation == Relation::Father { "HUSB" } else { "WIFE" };
            let candidates: Vec<String> = match family {
                Some(f) => vec![f.to_string()],
                None => tree.person(anchor).map(|p| p.famc.clone()).unwrap_or_default(),
            };
            let free = candidates.into_iter().find(|f| work.peek(f).map(|n| n.child(tag).is_none()).unwrap_or(false));
            match free {
                Some(fam) => {
                    let eol = work.eol();
                    let node = work.node(&fam)?;
                    let pos = if tag == "HUSB" { 0 } else { node.children.iter().position(|c| c.tag == "HUSB").map(|p| p + 1).unwrap_or(0) };
                    let mut line = Node::new(1, tag, "").with_eol(eol);
                    line.set_text(&pointer_value(&other), eol);
                    node.children.insert(pos, line);
                    push_line(work.node(&other)?, "FAMS", &pointer_value(&fam), eol);
                }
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
    let other_name = work.peek(&other).map(|n| crate::model::parse_name(&n.child_text("NAME"), n.child("NAME")).full).unwrap_or_default();
    let label = format!("{} von {anchor_name}: {other_name}", relation.label());
    let changes = work_changes(work);
    store.commit(tree, &label, changes)?;
    Ok(other)
}

/// Adds an existing person to a family as partner or child.
pub fn join_family(store: &Store, tree: &mut Tree, fam: &str, person: &str, as_child: bool) -> Result<bool> {
    let label = format!("{} in Familie {}: {}", if as_child { "Kind" } else { "Partner" }, tree.title(fam), tree.person_name(person));
    let mut work = Work::new(tree);
    if as_child { join_as_child(&mut work, fam, person)? } else { join_as_partner(&mut work, fam, person)? }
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
    let members: Vec<String> = node.children.iter().filter(|c| matches!(c.tag.as_str(), "HUSB" | "WIFE" | "CHIL")).filter_map(|c| c.pointer().map(str::to_string)).collect();
    for member in members {
        if work.peek(&member).is_some() {
            remove_links(work.node(&member)?, fam);
        }
    }
    work.delete(fam);
    Ok(())
}

/// Takes a person out of a family (both sides). A family left without sense is deleted.
pub fn unlink_from_family(store: &Store, tree: &mut Tree, fam: &str, person: &str) -> Result<bool> {
    let label = format!("Verknüpfung gelöst: {} – {}", tree.person_name(person), tree.title(fam));
    let mut work = Work::new(tree);
    work.node(fam)?.children.retain(|c| !(matches!(c.tag.as_str(), "HUSB" | "WIFE" | "CHIL") && c.pointer() == Some(person)));
    work.node(person)?.children.retain(|c| !(matches!(c.tag.as_str(), "FAMS" | "FAMC") && c.pointer() == Some(fam)));
    drop_empty_family(&mut work, fam)?;
    let changes = work_changes(work);
    store.commit(tree, &label, changes)
}

/// Deletes a record and every line in other records that points to it.
pub fn delete_record(store: &Store, tree: &mut Tree, xref: &str) -> Result<bool> {
    let Some(record) = tree.get(xref) else { return Err(Error("Der Datensatz existiert nicht.".into())) };
    let label = format!("{} gelöscht: {}", record.rtype.label(), tree.title(xref));
    let linked: Vec<String> = tree.backlinks(xref).to_vec();
    let mut work = Work::new(tree);
    for other in &linked {
        if other != xref {
            remove_links(work.node(other)?, xref);
        }
    }
    work.delete(xref);
    for other in &linked {
        drop_empty_family(&mut work, other)?;
    }
    let changes = work_changes(work);
    store.commit(tree, &label, changes)
}

/// Moves the child lines of a family into the order of birth (unknown births last).
pub fn sort_children(store: &Store, tree: &mut Tree, fam: &str) -> Result<bool> {
    let label = format!("Kinder nach Geburt sortiert: {}", tree.title(fam));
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
    let (Some(a), Some(b)) = (tree.get(keep), tree.get(drop)) else { return Err(Error("Der Datensatz existiert nicht.".into())) };
    if keep == drop || a.node.tag != b.node.tag {
        return Err(Error("Nur zwei verschiedene Datensätze derselben Art lassen sich zusammenführen.".into()));
    }
    let label = format!("Zusammengeführt: {} ← {}", tree.title(keep), tree.title(drop));
    let extra: Vec<Node> = b.node.children.iter().filter(|c| c.tag != "CHAN" && !c.is_junk()).cloned().collect();
    let linked: Vec<String> = tree.backlinks(drop).to_vec();
    let mut work = Work::new(tree);
    let eol = work.eol();
    let target = work.node(keep)?;
    for mut line in extra {
        line.fix_eol(eol);
        let text = gedcom::write_record(&line);
        if !target.children.iter().any(|c| gedcom::write_record(c) == text) {
            let pos = if target.children.last().map(|c| c.tag == "CHAN").unwrap_or(false) { target.children.len() - 1 } else { target.children.len() };
            target.children.insert(pos, line);
        }
    }
    let (from, to) = (pointer_value(drop), pointer_value(keep));
    for other in linked {
        if other == drop {
            continue;
        }
        let node = work.node(&other)?;
        node.walk_mut(&mut |n| {
            if n.value == from {
                n.set_text(&to, eol);
            }
        });
        dedupe_pointers(node);
    }
    // The kept record may now point to itself (e.g. two partners merged): drop such lines.
    remove_links(work.node(keep)?, keep);
    dedupe_pointers(work.node(keep)?);
    work.delete(drop);
    let changes = work_changes(work);
    store.commit(tree, &label, changes)
}

/// Removes a second identical pointer line below the same parent ("1 CHIL @I1@" twice).
fn dedupe_pointers(node: &mut Node) {
    let mut seen: Vec<(String, String)> = Vec::new();
    node.children.retain(|c| {
        if c.pointer().is_none() || !c.children.is_empty() {
            return true;
        }
        let key = (c.tag.clone(), c.value.clone());
        if seen.contains(&key) {
            false
        } else {
            seen.push(key);
            true
        }
    });
    for child in &mut node.children {
        dedupe_pointers(child);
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
}
