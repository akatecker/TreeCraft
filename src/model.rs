//! The tree in memory: records as GEDCOM nodes plus what is derived from them
//! (names, key events, family links, back references).

use crate::i18n::{t, tf};
use std::collections::HashMap;

use unicode_normalization::UnicodeNormalization;

use crate::date::GedDate;
use crate::encoding::Encoding;
use crate::gedcom::{Eol, Node};

/// Lower case without accents, for searching and sorting ("Dvořák" matches "dvorak").
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.nfd() {
        match c {
            '\u{0300}'..='\u{036F}' => {}
            'ß' => out.push_str("ss"),
            'ø' | 'Ø' => out.push('o'),
            'ł' | 'Ł' => out.push('l'),
            'đ' | 'Đ' => out.push('d'),
            'æ' | 'Æ' => out.push_str("ae"),
            'œ' | 'Œ' => out.push_str("oe"),
            _ => out.extend(c.to_lowercase()),
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct TreeInfo {
    pub id: i64,
    pub name: String,
    pub title: String,
    pub created: String,
    /// Path of the imported file (information only).
    pub source_file: String,
    pub encoding: Encoding,
    pub bom: bool,
    pub eol: Eol,
    /// Folder the FILE paths of media objects refer to.
    pub media_dir: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum RecordType {
    Individual,
    Family,
    Source,
    Repository,
    Note,
    Media,
    Submitter,
    Header,
    Trailer,
    Other,
}

impl RecordType {
    pub const MAIN: [RecordType; 7] =
        [RecordType::Individual, RecordType::Family, RecordType::Source, RecordType::Repository, RecordType::Note, RecordType::Media, RecordType::Submitter];

    pub fn from_tag(tag: &str) -> RecordType {
        match tag {
            "INDI" => RecordType::Individual,
            "FAM" => RecordType::Family,
            "SOUR" => RecordType::Source,
            "REPO" => RecordType::Repository,
            "NOTE" | "SNOTE" => RecordType::Note,
            "OBJE" => RecordType::Media,
            "SUBM" => RecordType::Submitter,
            "HEAD" => RecordType::Header,
            "TRLR" => RecordType::Trailer,
            _ => RecordType::Other,
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            RecordType::Individual => "INDI",
            RecordType::Family => "FAM",
            RecordType::Source => "SOUR",
            RecordType::Repository => "REPO",
            RecordType::Note => "NOTE",
            RecordType::Media => "OBJE",
            RecordType::Submitter => "SUBM",
            RecordType::Header => "HEAD",
            RecordType::Trailer => "TRLR",
            RecordType::Other => "",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            RecordType::Individual => t!("Person"),
            RecordType::Family => t!("Familie"),
            RecordType::Source => t!("Quelle"),
            RecordType::Repository => t!("Archiv"),
            RecordType::Note => t!("Notiz"),
            RecordType::Media => t!("Medienobjekt"),
            RecordType::Submitter => t!("Einsender"),
            RecordType::Header => t!("Dateikopf"),
            RecordType::Trailer => t!("Dateiende"),
            RecordType::Other => t!("Sonstiger Datensatz"),
        }
    }

    pub fn plural(self) -> &'static str {
        match self {
            RecordType::Individual => t!("Personen"),
            RecordType::Family => t!("Familien"),
            RecordType::Source => t!("Quellen"),
            RecordType::Repository => t!("Archive"),
            RecordType::Note => t!("Notizen"),
            RecordType::Media => t!("Medien"),
            RecordType::Submitter => t!("Einsender"),
            RecordType::Header => t!("Dateikopf"),
            RecordType::Trailer => t!("Dateiende"),
            RecordType::Other => t!("Sonstige"),
        }
    }

    /// Letter new cross references of this type start with (if the tree has no own habit).
    fn default_prefix(self) -> &'static str {
        match self {
            RecordType::Individual => "I",
            RecordType::Family => "F",
            RecordType::Source => "S",
            RecordType::Repository => "R",
            RecordType::Note => "N",
            RecordType::Media => "M",
            _ => "X",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Sex {
    Male,
    Female,
    Other,
    #[default]
    Unknown,
}

impl Sex {
    pub fn label(self) -> &'static str {
        match self {
            Sex::Male => t!("männlich"),
            Sex::Female => t!("weiblich"),
            Sex::Other => t!("divers"),
            Sex::Unknown => t!("unbekannt"),
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Sex::Male => "♂",
            Sex::Female => "♀",
            Sex::Other => "⚧",
            Sex::Unknown => "?",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Name {
    /// "Given Surname Suffix" for display.
    pub full: String,
    pub given: String,
    pub surname: String,
    /// NAME TYPE or the tag of an alternative name (`_MARNM`, `_AKA`, …).
    pub kind: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Event {
    pub tag: String,
    /// Value of TYPE below the event.
    pub kind: String,
    pub date: GedDate,
    pub place: String,
}

#[derive(Clone, Debug, Default)]
pub struct Person {
    pub names: Vec<Name>,
    pub sex: Sex,
    /// Birth, or baptism if there is no birth.
    pub birth: Option<Event>,
    /// Death, or burial/cremation if there is no death.
    pub death: Option<Event>,
    /// The record has a death, burial or cremation line.
    pub dead: bool,
    /// Families in which the person is a child.
    pub famc: Vec<String>,
    /// Families in which the person is a partner.
    pub fams: Vec<String>,
    /// Folded "surname, given" for sorting.
    pub sort_key: String,
    /// All names folded, for searching.
    pub search: String,
}

#[derive(Clone, Debug, Default)]
pub struct Family {
    pub husband: Option<String>,
    pub wife: Option<String>,
    pub children: Vec<String>,
    pub marriage: Option<Event>,
    pub divorced: bool,
}

#[derive(Clone, Debug, Default)]
pub enum Summary {
    Person(Person),
    Family(Family),
    #[default]
    None,
}

#[derive(Clone, Debug)]
pub struct Record {
    /// Row id in the database.
    pub id: i64,
    /// Position in the file.
    pub seq: i64,
    pub rtype: RecordType,
    pub node: Node,
    pub summary: Summary,
}

impl Record {
    pub fn new(id: i64, seq: i64, node: Node) -> Record {
        let rtype = RecordType::from_tag(&node.tag);
        let summary = summarize(&node);
        Record { id, seq, rtype, node, summary }
    }

    pub fn xref(&self) -> &str {
        &self.node.xref
    }
}

pub const UNKNOWN_NAME: &str = "N. N.";

/// Events that stand for the birth / death if the real one is missing.
const BIRTH_TAGS: [&str; 3] = ["BIRT", "CHR", "BAPM"];
const DEATH_TAGS: [&str; 3] = ["DEAT", "BURI", "CREM"];

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Reads a NAME value like "Anna Maria /Huber/ jun.".
pub fn parse_name(value: &str, node: Option<&Node>) -> Name {
    let (mut given, mut surname);
    let full;
    if let (Some(a), Some(b)) = (value.find('/'), value.rfind('/')) {
        if a < b {
            given = collapse(&value[..a]);
            surname = collapse(value[a + 1..b].trim_matches(|c: char| c == '/' || c.is_whitespace()));
            full = collapse(&format!("{} {} {}", &value[..a], surname, &value[b + 1..]));
        } else {
            given = collapse(&value[..a]);
            surname = collapse(&value[a + 1..]);
            full = collapse(&value.replace('/', " "));
        }
    } else {
        full = collapse(value);
        given = full.clone();
        surname = String::new();
    }
    let mut kind = String::new();
    if let Some(node) = node {
        let givn = collapse(&node.child_text("GIVN"));
        let surn = collapse(&node.child_text("SURN"));
        if given.is_empty() {
            given = givn;
        }
        if surname.is_empty() && !value.contains('/') {
            surname = surn;
        }
        kind = node.child_text("TYPE");
    }
    let full = if full.is_empty() { collapse(&format!("{given} {surname}")) } else { full };
    Name { full, given, surname, kind }
}

fn event_of(node: &Node) -> Event {
    Event { tag: node.tag.clone(), kind: node.child_text("TYPE"), date: GedDate::parse(&node.child_text("DATE")), place: node.child_text("PLAC") }
}

/// The first of the given events that has a date or a place; else the first that exists.
fn key_event(node: &Node, tags: &[&str]) -> Option<Event> {
    let mut fallback = None;
    for tag in tags {
        for child in node.children_of(tag) {
            let event = event_of(child);
            if !event.date.is_empty() || !event.place.is_empty() {
                return Some(event);
            }
            fallback.get_or_insert(event);
        }
    }
    fallback
}

/// Every dated or placed line directly below a record (for the timeline, checks, statistics).
pub fn events_of(node: &Node) -> Vec<Event> {
    node.children.iter().filter(|c| c.child("DATE").is_some() || c.child("PLAC").is_some()).filter(|c| c.tag != "CHAN").map(event_of).collect()
}

/// Every cross reference in a record with the tag of the line that holds it.
pub fn links_of(node: &Node) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for child in &node.children {
        child.walk(&mut |n| {
            if let Some(target) = n.pointer() {
                out.push((n.tag.clone(), target.to_string()));
            }
        });
    }
    out
}

pub fn summarize(node: &Node) -> Summary {
    match node.tag.as_str() {
        "INDI" => {
            let mut p = Person::default();
            for name in node.children_of("NAME") {
                p.names.push(parse_name(&name.text(), Some(name)));
                for alt in &name.children {
                    if matches!(alt.tag.as_str(), "_MARNM" | "_AKA" | "_HEB" | "ROMN" | "FONE") && !alt.value.is_empty() {
                        let mut n = parse_name(&alt.text(), None);
                        n.kind = alt.tag.clone();
                        p.names.push(n);
                    }
                }
            }
            p.sex = match node.child_text("SEX").trim().to_uppercase().as_str() {
                "M" => Sex::Male,
                "F" => Sex::Female,
                "X" => Sex::Other,
                _ => Sex::Unknown,
            };
            p.birth = key_event(node, &BIRTH_TAGS);
            p.death = key_event(node, &DEATH_TAGS);
            p.dead = DEATH_TAGS.iter().any(|t| node.child(t).is_some());
            p.famc = node.children_of("FAMC").filter_map(|c| c.pointer().map(str::to_string)).collect();
            p.fams = node.children_of("FAMS").filter_map(|c| c.pointer().map(str::to_string)).collect();
            if let Some(first) = p.names.first() {
                p.sort_key = format!("{}, {}", fold(&first.surname), fold(&first.given));
            }
            p.search = p.names.iter().map(|n| fold(&n.full)).collect::<Vec<_>>().join(" | ");
            Summary::Person(p)
        }
        "FAM" => {
            let pointer = |tag: &str, nth: usize| node.children_of(tag).filter_map(|c| c.pointer()).nth(nth).map(str::to_string);
            // Some programs write two men or two women as two HUSB or two WIFE lines.
            Summary::Family(Family {
                husband: pointer("HUSB", 0).or_else(|| pointer("WIFE", 1)),
                wife: pointer("WIFE", 0).or_else(|| pointer("HUSB", 1)),
                children: node.children_of("CHIL").filter_map(|c| c.pointer().map(str::to_string)).collect(),
                marriage: key_event(node, &["MARR"]),
                divorced: node.child("DIV").is_some(),
            })
        }
        _ => Summary::None,
    }
}

pub struct Tree {
    pub info: TreeInfo,
    /// All records in file order (including header and trailer).
    pub records: Vec<Record>,
    index: HashMap<String, usize>,
    backlinks: HashMap<String, Vec<String>>,
    /// Counts up with every change; views use it to refresh what they cache.
    pub generation: u64,
    /// State of the database this tree was read at (kept by the store).
    pub revision: i64,
}

impl Tree {
    pub fn new(info: TreeInfo, records: Vec<Record>) -> Tree {
        let mut tree = Tree { info, records, index: HashMap::new(), backlinks: HashMap::new(), generation: 0, revision: 0 };
        tree.reindex();
        tree
    }

    /// Rebuilds everything derived from the records.
    pub fn reindex(&mut self) {
        self.index.clear();
        self.backlinks.clear();
        for (i, record) in self.records.iter().enumerate() {
            if !record.node.xref.is_empty() {
                // The first record wins if a cross reference occurs twice.
                self.index.entry(record.node.xref.clone()).or_insert(i);
            }
        }
        for record in &self.records {
            if record.node.xref.is_empty() {
                continue;
            }
            for (_, target) in links_of(&record.node) {
                let list = self.backlinks.entry(target).or_default();
                if list.last().map(String::as_str) != Some(record.node.xref.as_str()) {
                    list.push(record.node.xref.clone());
                }
            }
        }
        self.generation += 1;
    }

    pub fn get(&self, xref: &str) -> Option<&Record> {
        self.index.get(xref).map(|i| &self.records[*i])
    }

    pub fn position(&self, xref: &str) -> Option<usize> {
        self.index.get(xref).copied()
    }

    pub fn node(&self, xref: &str) -> Option<&Node> {
        self.get(xref).map(|r| &r.node)
    }

    pub fn person(&self, xref: &str) -> Option<&Person> {
        match self.get(xref).map(|r| &r.summary) {
            Some(Summary::Person(p)) => Some(p),
            _ => None,
        }
    }

    pub fn family(&self, xref: &str) -> Option<&Family> {
        match self.get(xref).map(|r| &r.summary) {
            Some(Summary::Family(f)) => Some(f),
            _ => None,
        }
    }

    pub fn of_type(&self, rtype: RecordType) -> impl Iterator<Item = &Record> {
        self.records.iter().filter(move |r| r.rtype == rtype)
    }

    pub fn count(&self, rtype: RecordType) -> usize {
        self.of_type(rtype).count()
    }

    pub fn header(&self) -> Option<&Record> {
        self.records.iter().find(|r| r.rtype == RecordType::Header)
    }

    /// True for files of GEDCOM 7 (always UTF-8, no CONC lines, other names for some records).
    pub fn is_gedcom7(&self) -> bool {
        self.header().is_some_and(|h| h.node.text_at(&["GEDC", "VERS"]).trim().starts_with('7'))
    }

    /// Records that point to this one.
    pub fn backlinks(&self, xref: &str) -> &[String] {
        self.backlinks.get(xref).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Name of a person for display.
    pub fn person_name(&self, xref: &str) -> String {
        match self.person(xref).and_then(|p| p.names.first()) {
            Some(name) if !name.full.is_empty() => name.full.clone(),
            _ => UNKNOWN_NAME.to_string(),
        }
    }

    /// "1850–1920", "* 1850", "† 1920" or "".
    pub fn lifespan(&self, xref: &str) -> String {
        let Some(p) = self.person(xref) else { return String::new() };
        let birth = p.birth.as_ref().map(|e| e.date.short()).unwrap_or_default();
        let death = p.death.as_ref().map(|e| e.date.short()).unwrap_or_default();
        match (birth.is_empty(), death.is_empty()) {
            (false, false) => format!("{birth}–{death}"),
            // Dead, but nobody knows when.
            (false, true) if p.death.is_some() => format!("{birth}–?"),
            (false, true) => format!("* {birth}"),
            (true, false) => format!("† {death}"),
            (true, true) => String::new(),
        }
    }

    /// What to call a record in lists and links.
    pub fn title(&self, xref: &str) -> String {
        let Some(record) = self.get(xref) else { return if xref.is_empty() { t!("Datensatz ohne Kennung").to_string() } else { tf!("@{xref}@ (fehlt)") } };
        let node = &record.node;
        let first_line = |text: String| text.lines().next().unwrap_or("").trim().to_string();
        let title = match record.rtype {
            RecordType::Individual => self.person_name(xref),
            RecordType::Family => {
                let f = self.family(xref).cloned().unwrap_or_default();
                let name = |x: &Option<String>| x.as_ref().map(|x| self.person_name(x)).unwrap_or_else(|| UNKNOWN_NAME.to_string());
                format!("{} + {}", name(&f.husband), name(&f.wife))
            }
            RecordType::Source => {
                let t = first_line(node.child_text("TITL"));
                if t.is_empty() { first_line(node.child_text("ABBR")) } else { t }
            }
            RecordType::Repository | RecordType::Submitter => first_line(node.child_text("NAME")),
            RecordType::Note => first_line(node.text()),
            RecordType::Media => {
                let t = first_line(node.child_text("TITL"));
                let t = if t.is_empty() { first_line(node.text_at(&["FILE", "TITL"])) } else { t };
                if t.is_empty() { first_line(node.child_text("FILE")) } else { t }
            }
            _ => String::new(),
        };
        if title.is_empty() { format!("{} {xref}", record.rtype.label()) } else { title }
    }

    /// Families in which the person is a child, with father and mother.
    pub fn parent_families(&self, xref: &str) -> Vec<(String, Option<String>, Option<String>)> {
        let Some(p) = self.person(xref) else { return Vec::new() };
        p.famc.iter().filter_map(|f| self.family(f).map(|fam| (f.clone(), fam.husband.clone(), fam.wife.clone()))).collect()
    }

    pub fn father(&self, xref: &str) -> Option<String> {
        self.parent_families(xref).into_iter().find_map(|(_, father, _)| father)
    }

    pub fn mother(&self, xref: &str) -> Option<String> {
        self.parent_families(xref).into_iter().find_map(|(_, _, mother)| mother)
    }

    /// Families in which the person is a partner, with the other partner.
    pub fn partner_families(&self, xref: &str) -> Vec<(String, Option<String>)> {
        let Some(p) = self.person(xref) else { return Vec::new() };
        p.fams
            .iter()
            .filter_map(|f| {
                self.family(f).map(|fam| {
                    let other = if fam.husband.as_deref() == Some(xref) { fam.wife.clone() } else { fam.husband.clone() };
                    (f.clone(), other)
                })
            })
            .collect()
    }

    pub fn children(&self, xref: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (fam, _) in self.partner_families(xref) {
            if let Some(f) = self.family(&fam) {
                for child in &f.children {
                    if !out.contains(child) {
                        out.push(child.clone());
                    }
                }
            }
        }
        out
    }

    /// A cross reference that is not used yet, in the style of the tree.
    pub fn new_xref(&self, rtype: RecordType, taken: &[String]) -> String {
        let mut prefixes: HashMap<String, usize> = HashMap::new();
        let mut highest: u64 = 0;
        let mut scan = |xref: &str, same_type: bool| {
            let digits = xref.chars().rev().take_while(|c| c.is_ascii_digit()).count();
            if digits == 0 || digits > 15 {
                return;
            }
            let (prefix, number) = xref.split_at(xref.len() - digits);
            highest = highest.max(number.parse().unwrap_or(0));
            if same_type {
                *prefixes.entry(prefix.to_string()).or_default() += 1;
            }
        };
        for record in &self.records {
            scan(&record.node.xref, record.rtype == rtype);
        }
        for xref in taken {
            scan(xref, false);
        }
        let prefix = prefixes.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0))).map(|p| p.0).unwrap_or_else(|| rtype.default_prefix().to_string());
        let mut number = highest + 1;
        loop {
            let xref = format!("{prefix}{number}");
            if !self.index.contains_key(&xref) && !taken.contains(&xref) {
                return xref;
            }
            number += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gedcom::{parse_record, split_records};

    pub fn tree_from(text: &str) -> Tree {
        let info = TreeInfo { id: 1, name: "t".into(), title: "T".into(), created: String::new(), source_file: String::new(), encoding: Encoding::Utf8, bom: false, eol: Eol::Lf, media_dir: String::new() };
        let records = split_records(text).into_iter().enumerate().map(|(i, r)| Record::new(i as i64 + 1, i as i64, parse_record(r))).collect();
        Tree::new(info, records)
    }

    const SMALL: &str = "0 HEAD\n0 @I1@ INDI\n1 NAME Hans /Müller/\n2 _MARNM Hans /Huber/\n1 SEX M\n1 BIRT\n2 DATE 12 MAR 1850\n2 PLAC Wien\n1 FAMS @F1@\n0 @I2@ INDI\n1 NAME Anna /Dvořák/ geb.\n1 SEX F\n1 CHR\n2 DATE 1855\n1 BURI\n2 DATE 1920\n1 FAMS @F1@\n0 @I3@ INDI\n1 NAME /Müller/\n1 FAMC @F1@\n0 @F1@ FAM\n1 HUSB @I1@\n1 WIFE @I2@\n1 CHIL @I3@\n1 MARR\n2 DATE 1875\n0 @S1@ SOUR\n1 TITL Taufbuch\n0 @X7@ _LOC\n1 NAME Ort\n0 TRLR\n";

    #[test]
    fn names_are_read() {
        assert_eq!(parse_name("Anna Maria /Huber/ jun.", None), Name { full: "Anna Maria Huber jun.".into(), given: "Anna Maria".into(), surname: "Huber".into(), kind: String::new() });
        assert_eq!(parse_name("/Huber/", None).full, "Huber");
        assert_eq!(parse_name("Ohne Schrägstrich", None).surname, "");
        assert_eq!(parse_name("Kaputt /Halb", None).surname, "Halb");
        assert_eq!(fold("Dvořák Straße ÄÖÜ"), "dvorak strasse aou");
    }

    #[test]
    fn summaries_and_links() {
        let tree = tree_from(SMALL);
        assert_eq!(tree.person_name("I1"), "Hans Müller");
        assert_eq!(tree.person("I1").unwrap().names.len(), 2);
        assert_eq!(tree.lifespan("I1"), "* 1850");
        assert_eq!(tree.lifespan("I2"), "1855–1920");
        assert!(tree.person("I2").unwrap().dead);
        assert_eq!(tree.title("F1"), "Hans Müller + Anna Dvořák geb.");
        assert_eq!(tree.title("S1"), "Taufbuch");
        assert_eq!(tree.title("X7"), "Sonstiger Datensatz X7");
        assert_eq!(tree.father("I3").as_deref(), Some("I1"));
        assert_eq!(tree.mother("I3").as_deref(), Some("I2"));
        assert_eq!(tree.children("I1"), vec!["I3".to_string()]);
        assert_eq!(tree.partner_families("I2"), vec![("F1".to_string(), Some("I1".to_string()))]);
        assert_eq!(tree.backlinks("I1"), ["F1".to_string()]);
        assert_eq!(tree.backlinks("F1"), ["I1".to_string(), "I2".to_string(), "I3".to_string()]);
    }

    #[test]
    fn new_cross_references_follow_the_tree() {
        let tree = tree_from(SMALL);
        assert_eq!(tree.new_xref(RecordType::Individual, &[]), "I8");
        assert_eq!(tree.new_xref(RecordType::Note, &[]), "N8");
        assert_eq!(tree.new_xref(RecordType::Family, &["F8".to_string()]), "F9");
        // webtrees style: one prefix for everything.
        let tree = tree_from("0 @X1@ INDI\n0 @X2@ INDI\n0 @X5@ FAM\n");
        assert_eq!(tree.new_xref(RecordType::Individual, &[]), "X6");
        assert_eq!(tree.new_xref(RecordType::Source, &[]), "S6");
    }
}
