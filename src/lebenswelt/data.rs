//! Reading the tree the way the original module reads it through webtrees: which date counts
//! as birth or death, ages, the order of facts, estimated births, "presumably dead".

use std::collections::HashSet;

use crate::date::{self, GedDate};
use crate::gedcom::Node;
use crate::model::Tree;

pub(super) const DAYS_PER_YEAR: f64 = 365.25;

/// webtrees: nobody is older than this (used for estimates only).
const MAX_ALIVE_AGE: i32 = 120;

const BIRTH_EVENTS: [&str; 3] = ["BIRT", "CHR", "BAPM"];
const DEATH_EVENTS: [&str; 3] = ["DEAT", "BURI", "CREM"];

/// How many parts of a place are shown ("Linz, Oberösterreich"), as webtrees does by default.
const PLACE_PARTS: usize = 2;

/// A usable date: the days it can mean, its Gregorian year and its German text.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Dt {
    /// Earliest and latest Julian day of the whole date.
    pub min: i32,
    pub max: i32,
    /// Days of the first and of the last date of a range (the same for a single date).
    first: (i32, i32),
    last: (i32, i32),
    /// The first / last date names a day.
    first_day: bool,
    last_day: bool,
    /// Gregorian year of the earliest day.
    pub year: i32,
    /// Gregorian month and day of the first date, 0 = not given.
    pub month: u32,
    pub day: u32,
    pub text: String,
}

impl Dt {
    pub fn from_ged(date: &GedDate) -> Option<Dt> {
        let first = date.first?;
        let a = first.jd_range();
        let (b, last_day) = match date.second {
            Some(second) => (second.jd_range(), second.day > 0),
            None => (a, first.day > 0),
        };
        let (year, m, d) = date::jd_to_gregorian(a.0);
        // A date of another calendar is placed by its first day.
        let gregorian = first.calendar == date::Calendar::Gregorian;
        let (month, day) = if gregorian { (first.month, first.day) } else { (m, d) };
        Some(Dt { min: a.0, max: b.1.max(a.0), first: a, last: b, first_day: first.day > 0, last_day, year, month, day, text: date.display() })
    }

    pub fn parse(value: &str) -> Option<Dt> {
        Dt::from_ged(&GedDate::parse(value))
    }

    /// The date of a fact (its DATE line), if it is a real date.
    pub fn of(fact: &Node) -> Option<Dt> {
        let date = fact.child("DATE")?;
        Dt::parse(&date.text())
    }

    /// The middle of the days the date can mean.
    pub fn mid(&self) -> i32 {
        (self.min + self.max).div_euclid(2)
    }

    /// False for a date given by year or month only, or for a range.
    pub fn is_exact(&self) -> bool {
        self.min == self.max
    }
}

/// The age between two dates as webtrees counts it: from the start of the first date to the
/// start of the (last) second date; nothing if the two overlap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Age {
    pub years: i32,
    months: i32,
    days: i32,
    exact: bool,
}

fn days_in_month(year: i32, month: u32) -> i32 {
    let next = if month >= 12 { date::gregorian_to_jd(year + 1, 1, 1) } else { date::gregorian_to_jd(year, month + 1, 1) };
    next - date::gregorian_to_jd(year, month, 1)
}

pub(super) fn age(from: &Dt, to: &Dt) -> Age {
    let (start, end) = (from.first, to.last);
    let exact = from.first_day && to.last_day;
    if start.1 >= end.0 && end.1 >= start.0 {
        return Age { years: 0, months: 0, days: 0, exact };
    }
    let (y1, m1, d1) = date::jd_to_gregorian(start.0);
    let (y2, m2, d2) = date::jd_to_gregorian(end.0);
    let mut years = y2 - y1;
    let mut months = m2 as i32 - m1 as i32;
    let mut days = d2 as i32 - d1 as i32;
    if days < 0 {
        days += days_in_month(y1, m1);
        months -= 1;
    }
    if months < 0 {
        months += 12;
        years -= 1;
    }
    Age { years, months, days, exact }
}

impl Age {
    /// "30 Jahre", "5 Monate", "12 Tage".
    pub fn text(&self) -> String {
        let plural = |n: i32, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        if self.years > 0 {
            plural(self.years, "Jahr", "Jahre")
        } else if self.months > 0 {
            plural(self.months, "Monat", "Monate")
        } else if self.exact || self.days > 0 {
            plural(self.days, "Tag", "Tage")
        } else {
            // webtrees shows nothing here (a birth known by its year only, in that year).
            "unter 1 Jahr".to_string()
        }
    }
}

/// Whole years, never negative.
pub(super) fn age_years(from: &Dt, to: &Dt) -> i32 {
    age(from, to).years.max(0)
}

// ----- facts -----

/// Order of fact types when dates do not decide (webtrees' `Fact::FACT_ORDER`).
const FACT_ORDER: &[&str] = &[
    "BIRT", "_HNM", "ALIA", "_AKA", "_AKAN", "ADOP", "_ADPF", "_ADPM", "_BRTM", "CHR", "BAPM", "FCOM", "CONF", "BARM", "BASM", "EDUC", "GRAD", "_DEG", "EMIG", "IMMI", "NATU", "_MILI",
    "_MILT", "ENGA", "MARB", "MARC", "MARL", "_MARI", "_MBON", "MARR", "_COML", "_STAT", "_SEPR", "DIVF", "MARS", "DIV", "ANUL", "CENS", "OCCU", "RESI", "PROP", "CHRA", "RETI", "FACT", "EVEN",
    "_NMR", "_NMAR", "NMR", "NCHI", "WILL", "_HOL", "_????_", "DEAT", "_FNRL", "CREM", "BURI", "_INTE", "_YART", "_NLIV", "PROB", "TITL", "COMM", "NATI", "CITN", "CAST", "RELI", "SSN", "IDNO",
    "TEMP", "SLGC", "BAPL", "CONL", "ENDL",
];

fn type_order(tag: &str) -> usize {
    let unknown = FACT_ORDER.iter().position(|t| *t == "_????_").unwrap_or(FACT_ORDER.len());
    FACT_ORDER.iter().position(|t| *t == tag).unwrap_or(unknown)
}

/// One line directly below a person or family, with its date if it has a real one.
#[derive(Clone, Debug)]
pub(super) struct Fact<'a> {
    pub node: &'a Node,
    pub date: Option<Dt>,
    /// Tag of the record the fact belongs to ("INDI" or "FAM").
    pub parent: &'static str,
}

impl Fact<'_> {
    pub fn tag(&self) -> &str {
        &self.node.tag
    }

    pub fn value(&self) -> String {
        self.node.text()
    }

    /// The place as written, or "".
    pub fn place(&self) -> String {
        self.node.child_text("PLAC").trim().to_string()
    }

    /// German name of the fact; a custom event is named by its TYPE.
    pub fn label(&self) -> String {
        if matches!(self.tag(), "EVEN" | "FACT") {
            let kind = self.node.child_text("TYPE");
            if !kind.trim().is_empty() {
                return kind.trim().to_string();
            }
        }
        crate::tags::label(self.tag(), self.parent)
    }
}

/// The facts of a record with the given tags (all if none are named), dated ones by date,
/// the others in their place by type – a close stand-in for webtrees' sorting.
pub(super) fn facts<'a>(record: &'a Node, tags: &[&str]) -> Vec<Fact<'a>> {
    let parent = if record.tag == "FAM" { "FAM" } else { "INDI" };
    let all: Vec<Fact> = record
        .children
        .iter()
        .filter(|c| !c.is_junk() && (tags.is_empty() || tags.contains(&c.tag.as_str())))
        .map(|node| Fact { node, date: Dt::of(node), parent })
        .collect();
    let (mut dated, mut undated): (Vec<(usize, Fact)>, Vec<(usize, Fact)>) = all.into_iter().enumerate().partition(|(_, f)| f.date.is_some());
    dated.sort_by_key(|(i, f)| (f.date.as_ref().map(|d| d.min).unwrap_or(0), type_order(f.tag()), *i));
    undated.sort_by_key(|(i, f)| (type_order(f.tag()), *i));
    // Merge: an undated fact goes before the first dated fact of a later type.
    let mut out = Vec::with_capacity(dated.len() + undated.len());
    let mut rest = undated.into_iter().peekable();
    for (_, fact) in dated {
        while let Some((_, next)) = rest.peek() {
            if type_order(fact.tag()) > type_order(next.tag()) {
                out.extend(rest.next().map(|(_, f)| f));
            } else {
                break;
            }
        }
        out.push(fact);
    }
    out.extend(rest.map(|(_, f)| f));
    out
}

/// Records that are no life events.
pub(super) const IGNORE: [&str; 5] = ["CHAN", "_TODO", "_UID", "RIN", "REFN"];

/// The dated life events of a person and of the person's marriages, oldest first.
pub(super) fn dated<'a>(tree: &'a Tree, xref: &str) -> Vec<(Fact<'a>, Dt)> {
    let mut out = Vec::new();
    let mut add = |record: &'a Node| {
        for fact in facts(record, &[]) {
            if let Some(date) = fact.date.clone() {
                if !IGNORE.contains(&fact.tag()) {
                    out.push((fact, date));
                }
            }
        }
    };
    if let Some(node) = tree.node(xref) {
        add(node);
    }
    for fam in spouse_families(tree, xref) {
        if let Some(node) = tree.node(&fam) {
            add(node);
        }
    }
    out.sort_by_key(|(_, date)| date.min);
    out
}

// ----- places -----

/// "Linz, Oberösterreich" from "Linz, Oberösterreich, Österreich".
pub(super) fn short_place(full: &str) -> String {
    full.split(',').map(str::trim).filter(|p| !p.is_empty()).take(PLACE_PARTS).collect::<Vec<_>>().join(", ")
}

fn event_place(tree: &Tree, xref: &str, tags: &[&str]) -> String {
    let Some(record) = tree.node(xref) else { return String::new() };
    for tag in tags {
        if let Some(place) = record.children_of(tag).map(|f| f.child_text("PLAC").trim().to_string()).find(|p| !p.is_empty()) {
            return place;
        }
    }
    String::new()
}

pub(super) fn birth_place(tree: &Tree, xref: &str) -> String {
    event_place(tree, xref, &BIRTH_EVENTS)
}

pub(super) fn death_place(tree: &Tree, xref: &str) -> String {
    event_place(tree, xref, &DEATH_EVENTS)
}

// ----- persons -----

/// The first real date of the first kind of event that has one (birth before baptism).
fn event_date(tree: &Tree, xref: &str, tags: &[&str]) -> Option<Dt> {
    let record = tree.node(xref)?;
    tags.iter().find_map(|tag| record.children_of(tag).find_map(Dt::of))
}

/// The recorded birth (or baptism).
pub(super) fn birth(tree: &Tree, xref: &str) -> Option<Dt> {
    event_date(tree, xref, &BIRTH_EVENTS)
}

/// The recorded death (or burial).
pub(super) fn death(tree: &Tree, xref: &str) -> Option<Dt> {
    event_date(tree, xref, &DEATH_EVENTS)
}

/// The recorded birth, else an estimate from the dates of the relatives.
pub(super) fn birth_or_estimate(tree: &Tree, xref: &str) -> Option<Dt> {
    birth(tree, xref).or_else(|| estimated_birth(tree, xref))
}

/// An estimated year of birth like webtrees' `getEstimatedBirthDate`: every dated relative
/// narrows the years in which the person can have been born (a child is born 15 to 45 years
/// after its mother and 15 to 65 after its father, partners are at most 25 years apart, a
/// marriage happens at 15 to 45, nobody lives longer than 120 years …); the estimate is the
/// middle between the latest lower and the earliest upper limit.
pub(super) fn estimated_birth(tree: &Tree, xref: &str) -> Option<Dt> {
    let person = tree.person(xref)?;
    let (mut min, mut max): (Vec<i32>, Vec<i32>) = (Vec::new(), Vec::new());
    if let Some(d) = death(tree, xref) {
        min.push(d.min - 365 * MAX_ALIVE_AGE);
        max.push(d.max);
    }
    for fam in child_families(tree, xref) {
        if let Some(d) = marriage(tree, &fam) {
            min.push(d.max - 365);
            max.push(d.min + 365 * 30);
        }
        if let Some(d) = husband(tree, &fam).and_then(|h| birth(tree, &h)) {
            min.push(d.max + 365 * 15);
            max.push(d.min + 365 * 65);
        }
        if let Some(d) = wife(tree, &fam).and_then(|w| birth(tree, &w)) {
            min.push(d.max + 365 * 15);
            max.push(d.min + 365 * 45);
        }
        for child in children(tree, &fam) {
            if let Some(d) = birth(tree, &child) {
                min.push(d.max - 365 * 30);
                max.push(d.min + 365 * 30);
            }
        }
    }
    let female = person.sex == crate::model::Sex::Female;
    for fam in spouse_families(tree, xref) {
        if let Some(d) = marriage(tree, &fam) {
            max.push(d.max - 365 * 15);
            min.push(d.min - 365 * 45);
        }
        if let Some(d) = spouse(tree, &fam, xref).and_then(|s| birth(tree, &s)) {
            min.push(d.max - 365 * 25);
            max.push(d.min + 365 * 25);
        }
        for child in children(tree, &fam) {
            if let Some(d) = birth(tree, &child) {
                min.push(d.max - 365 * if female { 45 } else { 65 });
                max.push(d.min - 365 * 15);
            }
        }
    }
    let (low, high) = (min.into_iter().max()?, max.into_iter().min()?);
    let (year, _, _) = date::jd_to_gregorian((low + high).div_euclid(2));
    Dt::parse(&format!("EST {year}"))
}

fn any_date_before(record: &Node, limit: i32) -> bool {
    let mut found = false;
    for fact in &record.children {
        if let Some(d) = Dt::of(fact) {
            found |= d.max <= limit;
        }
    }
    found
}

/// webtrees' `isDead`: a death is recorded, or the dates of the person or of close relatives
/// are so old that the person cannot be alive today.
pub(super) fn is_dead(tree: &Tree, xref: &str, today_jd: i32) -> bool {
    let Some(record) = tree.node(xref) else { return false };
    for tag in DEATH_EVENTS {
        for fact in record.children_of(tag) {
            if fact.value.trim() == "Y" || fact.child("DATE").is_some() || fact.child("PLAC").is_some() {
                return true;
            }
        }
    }
    let years = |n: i32| today_jd - 365 * n;
    if any_date_before(record, years(MAX_ALIVE_AGE)) {
        return true;
    }
    // A dated birth that is not that old: alive.
    if record.children.iter().any(|f| Dt::of(f).is_some()) && record.children_of("BIRT").any(|f| f.child("DATE").is_some()) {
        return false;
    }
    // Parents are no more than 45 years older than their children.
    for fam in child_families(tree, xref) {
        for parent in [husband(tree, &fam), wife(tree, &fam)].into_iter().flatten() {
            if tree.node(&parent).is_some_and(|n| any_date_before(n, years(MAX_ALIVE_AGE + 45))) {
                return true;
            }
        }
    }
    for fam in spouse_families(tree, xref) {
        // A marriage happens after the age of 10.
        if tree.node(&fam).is_some_and(|n| any_date_before(n, years(MAX_ALIVE_AGE - 10))) {
            return true;
        }
        // Partners are at most 40 years apart.
        if spouse(tree, &fam, xref).and_then(|s| tree.node(&s)).is_some_and(|n| any_date_before(n, years(MAX_ALIVE_AGE + 40))) {
            return true;
        }
        for child in children(tree, &fam) {
            // Children are born after the age of 15, grandchildren after 30.
            if tree.node(&child).is_some_and(|n| any_date_before(n, years(MAX_ALIVE_AGE - 15))) {
                return true;
            }
            for child_fam in spouse_families(tree, &child) {
                for grandchild in children(tree, &child_fam) {
                    if tree.node(&grandchild).is_some_and(|n| any_date_before(n, years(MAX_ALIVE_AGE - 30))) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// The year of the last dated event of the person.
pub(super) fn last_event_year(tree: &Tree, xref: &str) -> Option<i32> {
    dated(tree, xref).iter().map(|(_, d)| d.year).max()
}

/// Preferred given name (marked with `*` in the NAME line), else the first given name.
pub(super) fn given_name(tree: &Tree, xref: &str) -> String {
    let Some(name) = tree.person(xref).and_then(|p| p.names.first()) else { return crate::model::UNKNOWN_NAME.to_string() };
    if let Some(starred) = name.given.split_whitespace().find(|w| w.ends_with('*') && w.len() > 1) {
        return starred.trim_end_matches('*').to_string();
    }
    let first = name.given.split_whitespace().next().or_else(|| name.full.split_whitespace().next());
    match first {
        Some(word) => word.replace('*', ""),
        None => crate::model::UNKNOWN_NAME.to_string(),
    }
}

/// The full name without the mark of the preferred given name.
pub(super) fn full_name(tree: &Tree, xref: &str) -> String {
    tree.person_name(xref).replace('*', "")
}

// ----- families -----

fn existing_person(tree: &Tree, xref: Option<&String>) -> Option<String> {
    xref.filter(|x| tree.person(x).is_some()).cloned()
}

pub(super) fn husband(tree: &Tree, fam: &str) -> Option<String> {
    existing_person(tree, tree.family(fam)?.husband.as_ref())
}

pub(super) fn wife(tree: &Tree, fam: &str) -> Option<String> {
    existing_person(tree, tree.family(fam)?.wife.as_ref())
}

/// The other partner of a family (webtrees: the husband for the wife, else the wife).
pub(super) fn spouse(tree: &Tree, fam: &str, xref: &str) -> Option<String> {
    let wife = wife(tree, fam);
    if wife.as_deref() == Some(xref) { husband(tree, fam) } else { wife }
}

pub(super) fn children(tree: &Tree, fam: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let children = tree.family(fam).map(|f| f.children.as_slice()).unwrap_or(&[]);
    children.iter().filter(|child| tree.person(child).is_some() && seen.insert(child.as_str())).cloned().collect()
}

/// Families in which the person is a partner, in the order of the record.
pub(super) fn spouse_families(tree: &Tree, xref: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for fam in tree.person(xref).map(|p| p.fams.as_slice()).unwrap_or(&[]) {
        if tree.family(fam).is_some() && !out.contains(fam) {
            out.push(fam.clone());
        }
    }
    out
}

/// Families in which the person is a child.
pub(super) fn child_families(tree: &Tree, xref: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for fam in tree.person(xref).map(|p| p.famc.as_slice()).unwrap_or(&[]) {
        if tree.family(fam).is_some() && !out.contains(fam) {
            out.push(fam.clone());
        }
    }
    out
}

/// The date of the first marriage entry, if it is a real date.
pub(super) fn marriage(tree: &Tree, fam: &str) -> Option<Dt> {
    tree.node(fam)?.child("MARR").and_then(Dt::of)
}

/// True if the family has a marriage entry at all (with or without a date).
pub(super) fn has_marriage(tree: &Tree, fam: &str) -> bool {
    tree.node(fam).is_some_and(|n| n.child("MARR").is_some())
}
