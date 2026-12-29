//! Looking for mistakes: broken links, impossible dates and persons that may be in the tree
//! twice. Nothing is changed here; the findings are only listed.

use crate::i18n::{mark, t, tf, tr};
use std::collections::{HashMap, HashSet, VecDeque};

use crate::date::{GedDate, Kind};
use crate::gedcom::Node;
use crate::model::{Person, RecordType, Sex, Tree, events_of, fold, links_of};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Severity {
    Error,
    Warning,
    Hint,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Error => t!("Fehler"),
            Severity::Warning => t!("Warnung"),
            Severity::Hint => t!("Hinweis"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Finding {
    pub severity: Severity,
    /// Group of the finding ("Verknüpfung", "Datum", …).
    pub kind: &'static str,
    pub xref: String,
    pub text: String,
}

const DAYS_PER_YEAR: f64 = 365.25;

/// Earliest and latest day a date can mean; open ends for "before" and "after".
fn bounds(date: &GedDate) -> Option<(i32, i32)> {
    let (min, max) = date.jd_range()?;
    Some(match date.kind {
        Kind::Before | Kind::To => (i32::MIN, max),
        Kind::After | Kind::From => (min, i32::MAX),
        // "About" may be a few years off.
        Kind::About | Kind::Estimated | Kind::Calculated => (min - 3 * 366, max + 3 * 366),
        _ => (min, max),
    })
}

/// True if `a` is certainly more than `days` later than `b`.
fn later_by(a: Option<(i32, i32)>, b: Option<(i32, i32)>, days: i32) -> bool {
    match (a, b) {
        (Some(a), Some(b)) if b.1 != i32::MAX && a.0 != i32::MIN => a.0 as i64 > b.1 as i64 + days as i64,
        _ => false,
    }
}

fn event_bounds(person: &Person, death: bool) -> Option<(i32, i32)> {
    let event = if death { person.death.as_ref() } else { person.birth.as_ref() };
    event.and_then(|e| bounds(&e.date))
}

/// The persons a family names as partners, with the tag of the line (there can be more than
/// one HUSB or WIFE).
fn partners(family: &Node) -> impl Iterator<Item = (&str, &str)> {
    family.children.iter().filter(|c| c.tag == "HUSB" || c.tag == "WIFE").filter_map(|c| c.pointer().map(|p| (c.tag.as_str(), p)))
}

/// "eine Person", "ein Archiv" (or "keine Person", "kein Archiv").
fn with_article(rtype: RecordType, none: bool) -> &'static str {
    let (one, no) = match rtype {
        RecordType::Individual => (mark!("eine Person"), mark!("keine Person")),
        RecordType::Family => (mark!("eine Familie"), mark!("keine Familie")),
        RecordType::Source => (mark!("eine Quelle"), mark!("keine Quelle")),
        RecordType::Repository => (mark!("ein Archiv"), mark!("kein Archiv")),
        RecordType::Note => (mark!("eine Notiz"), mark!("keine Notiz")),
        RecordType::Media => (mark!("ein Medienobjekt"), mark!("kein Medienobjekt")),
        RecordType::Submitter => (mark!("ein Einsender"), mark!("kein Einsender")),
        _ => (mark!("ein anderer Datensatz"), mark!("kein anderer Datensatz")),
    };
    tr(if none { no } else { one })
}

/// The type of record a line with this tag has to point to.
fn target_type(tag: &str) -> Option<RecordType> {
    Some(match tag {
        "FAMC" | "FAMS" => RecordType::Family,
        "HUSB" | "WIFE" | "CHIL" => RecordType::Individual,
        "SOUR" => RecordType::Source,
        "REPO" => RecordType::Repository,
        "NOTE" | "SNOTE" => RecordType::Note,
        "OBJE" => RecordType::Media,
        "SUBM" => RecordType::Submitter,
        _ => return None,
    })
}

/// Chains of parents that lead back to where they start, each as the persons from child to
/// parent. Works without recursion, however many generations there are.
fn loops(tree: &Tree) -> Vec<Vec<String>> {
    let mut parents: HashMap<&str, HashSet<&str>> = HashMap::new();
    let mut children: HashMap<&str, HashSet<&str>> = HashMap::new();
    let mut link = |child: &str, fam: &str| {
        let (Some(child), Some(family)) = (tree.get(child), tree.get(fam)) else { return };
        for (_, parent) in partners(&family.node) {
            if parent != child.xref() {
                parents.entry(child.xref()).or_default().insert(parent);
            }
        }
    };
    for record in &tree.records {
        if let Some(p) = tree.person(record.xref()) {
            p.famc.iter().for_each(|f| link(record.xref(), f));
        } else if let Some(f) = tree.family(record.xref()) {
            f.children.iter().for_each(|c| link(c, record.xref()));
        }
    }
    for (child, list) in &parents {
        for parent in list {
            children.entry(parent).or_default().insert(child);
        }
    }
    // Persons without parents are in no loop; take them away generation by generation.
    let mut waiting: HashMap<&str, usize> = parents.iter().map(|(x, list)| (*x, list.len())).collect();
    let mut free: Vec<&str> = children.keys().filter(|x| !waiting.contains_key(*x)).copied().collect();
    while let Some(x) = free.pop() {
        for child in children.get(x).into_iter().flatten() {
            if let Some(n) = waiting.get_mut(child) {
                *n -= 1;
                if *n == 0 {
                    waiting.remove(child);
                    free.push(child);
                }
            }
        }
    }
    // The rest is in a loop or descends from one. Search the shortest way back to each person.
    let mut out = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    let mut searches = 0;
    for record in &tree.records {
        let start = record.xref();
        if !waiting.contains_key(start) || seen.contains(start) || searches >= 1000 {
            continue;
        }
        searches += 1;
        let mut from: HashMap<&str, &str> = HashMap::new();
        let mut queue = VecDeque::from([start]);
        while let Some(x) = queue.pop_front() {
            for parent in parents.get(x).into_iter().flatten().filter(|p| waiting.contains_key(*p)) {
                if !from.contains_key(parent) {
                    from.insert(parent, x);
                    queue.push_back(parent);
                }
            }
            if from.contains_key(start) {
                break;
            }
        }
        if from.contains_key(start) {
            let mut way = vec![start];
            let mut x = from[start];
            while x != start {
                way.push(x);
                x = from[x];
            }
            way.reverse();
            way.rotate_right(1);
            if !way.iter().any(|x| seen.contains(x)) {
                out.push(way.iter().map(|x| x.to_string()).collect());
            }
            seen.extend(way);
        }
    }
    out
}

pub fn check(tree: &Tree) -> Vec<Finding> {
    let today = crate::date::today().0;
    let mut out: Vec<Finding> = Vec::new();
    let mut add = |severity: Severity, kind: &'static str, xref: &str, text: String| out.push(Finding { severity, kind, xref: xref.to_string(), text });

    // Cross references used twice.
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for record in &tree.records {
        if !record.node.xref.is_empty() {
            *seen.entry(record.node.xref.as_str()).or_default() += 1;
        }
    }
    for record in &tree.records {
        // Taken out so that the finding comes once.
        if let Some(n) = seen.remove(record.xref()).filter(|n| *n > 1) {
            let xref = record.xref();
            add(Severity::Error, t!("Kennung"), xref, tf!("Die Kennung @{xref}@ kommt {n}-mal vor."));
        }
        if record.xref().is_empty() && RecordType::MAIN.contains(&record.rtype) {
            let name = ["NAME", "TITL"].iter().map(|t| record.node.child_text(t)).find(|t| !t.is_empty()).unwrap_or_default();
            let name = if name.is_empty() { String::new() } else { format!(" {}", tf!("„{}“", name.replace('/', "").trim())) };
            add(Severity::Error, t!("Kennung"), "", tf!("{}{name} steht ohne Kennung (@…@) in der Datei und lässt sich deshalb weder öffnen noch verknüpfen.", record.rtype.label()));
        }
    }

    for way in loops(tree) {
        let mut names: Vec<String> = way.iter().take(10).map(|x| tree.person_name(x)).collect();
        if way.len() > 10 {
            names.push(tf!("… ({} weitere)", way.len() - 10));
        }
        names.push(tree.person_name(&way[0]));
        add(Severity::Error, t!("Verknüpfung"), &way[0], tf!("Die Eltern führen im Kreis zurück: {}. So wäre jeder von ihnen sein eigener Vorfahre.", names.join(" → ")));
    }

    for record in &tree.records {
        let xref = record.node.xref.as_str();
        if xref.is_empty() {
            continue;
        }
        // Links to records that do not exist.
        for (tag, target) in links_of(&record.node) {
            match tree.get(&target) {
                None => add(Severity::Error, t!("Verknüpfung"), xref, tf!("{} verweist auf @{target}@, das es nicht gibt.", crate::tags::label(&tag, ""))),
                Some(found) => {
                    if let Some(wanted) = target_type(&tag).filter(|t| *t != found.rtype) {
                        add(Severity::Error, t!("Verknüpfung"), xref, tf!("{} verweist auf @{target}@, das ist {}, {}.", crate::tags::label(&tag, ""), with_article(found.rtype, false), with_article(wanted, true)));
                    }
                }
            }
        }
        // Values written like a link (`@Kirchenbuch Linz@`) that cannot be one: other programs
        // read them as plain text, so the source or note they mean is lost.
        let mut pseudo: Vec<(String, String)> = Vec::new();
        record.node.walk(&mut |n| {
            let v = n.value.trim();
            if n.level > 0 && v.len() > 2 && v.starts_with('@') && v.ends_with('@') && !v.starts_with("@#") && v != "@VOID@" && n.pointer().is_none() && crate::gedcom::pointer_of(v).is_none() && !v[1..v.len() - 1].contains('@') {
                pseudo.push((n.tag.clone(), v.to_string()));
            }
        });
        pseudo.dedup();
        for (tag, value) in pseudo {
            add(Severity::Warning, t!("Verknüpfung"), xref, tf!("{} „{value}“ ist wie ein Verweis geschrieben, aber kein gültiger; der Datensatz dazu fehlt.", crate::tags::label(&tag, "")));
        }
        // Dates that are no GEDCOM dates, and lines that are no GEDCOM lines.
        let mut bad_dates: Vec<String> = Vec::new();
        let mut junk: Vec<String> = Vec::new();
        record.node.walk(&mut |n| {
            if n.tag == "DATE" && n.level > 1 {
                let date = GedDate::parse(&n.value);
                if !date.is_valid() {
                    bad_dates.push(tf!("„{}“ ist kein gültiges GEDCOM-Datum.", n.value));
                } else if [date.first, date.second].into_iter().flatten().any(|p| !p.exists()) {
                    bad_dates.push(tf!("Den Tag „{}“ gibt es im Kalender nicht.", n.value));
                } else if date.is_reversed() {
                    bad_dates.push(tf!("Der Zeitraum „{}“ endet, bevor er beginnt.", n.value));
                }
            }
            if n.is_junk() {
                let line = crate::gedcom::write_record(n);
                let line = line.lines().next().unwrap_or("").trim();
                if !line.is_empty() {
                    junk.push(line.chars().take(60).collect());
                }
            }
        });
        for text in bad_dates {
            add(Severity::Warning, t!("Datum"), xref, text);
        }
        if let Some(first) = junk.first() {
            let more = if junk.len() > 1 { tf!(" (und {} weitere Zeilen)", junk.len() - 1) } else { String::new() };
            add(Severity::Warning, t!("Aufbau"), xref, tf!("Die Zeile „{first}“{more} ist keine GEDCOM-Zeile. Sie bleibt in der Datei, wird aber nicht angezeigt; vielleicht gehört sie zum Text davor."));
        }
    }

    for record in tree.of_type(RecordType::Individual) {
        let xref = record.xref();
        let Some(p) = tree.person(xref) else { continue };
        if p.names.is_empty() || p.names[0].full.is_empty() {
            add(Severity::Hint, t!("Name"), xref, t!("Die Person hat keinen Namen.").into());
        }
        if p.sex == Sex::Unknown {
            add(Severity::Hint, t!("Geschlecht"), xref, t!("Das Geschlecht ist nicht angegeben.").into());
        }
        // Links to families must exist on both sides.
        for fam in &p.famc {
            if let Some(f) = tree.family(fam) {
                if !f.children.iter().any(|c| c == xref) {
                    add(Severity::Error, t!("Verknüpfung"), xref, tf!("Ist Kind in Familie @{fam}@, die Familie nennt die Person aber nicht als Kind."));
                }
            }
        }
        for fam in &p.fams {
            if let Some(f) = tree.node(fam).filter(|_| tree.family(fam).is_some()) {
                if !partners(f).any(|(_, who)| who == xref) {
                    add(Severity::Error, t!("Verknüpfung"), xref, tf!("Ist Partner in Familie @{fam}@, die Familie nennt die Person aber nicht."));
                }
            }
        }
        let birth = event_bounds(p, false);
        let death = event_bounds(p, true);
        if later_by(birth, death, 0) {
            add(Severity::Error, t!("Datum"), xref, t!("Der Tod liegt vor der Geburt.").into());
        }
        if later_by(death, birth, (120.0 * DAYS_PER_YEAR) as i32) {
            add(Severity::Warning, t!("Datum"), xref, t!("Die Person wäre über 120 Jahre alt geworden.").into());
        }
        // Events before birth or after death.
        for event in events_of(&record.node) {
            // A research task or the date of a picture is no event in the life of the person.
            if !crate::tags::is_event(&event.tag) {
                continue;
            }
            let when = bounds(&event.date);
            let name = crate::tags::label(&event.tag, "INDI");
            if when.is_some_and(|w| w.0 > today) {
                add(Severity::Warning, t!("Datum"), xref, tf!("{name} ({}) liegt in der Zukunft.", event.date.display()));
            }
            if !matches!(event.tag.as_str(), "BIRT") && later_by(birth, when, 0) {
                add(Severity::Warning, t!("Datum"), xref, tf!("{name} ({}) liegt vor der Geburt.", event.date.display()));
            }
            if !matches!(event.tag.as_str(), "DEAT" | "BURI" | "CREM" | "PROB" | "WILL" | "EVEN" | "FACT") && later_by(when, death, 0) {
                add(Severity::Warning, t!("Datum"), xref, tf!("{name} ({}) liegt nach dem Tod.", event.date.display()));
            }
        }
        if p.famc.is_empty() && p.fams.is_empty() {
            add(Severity::Hint, t!("Verknüpfung"), xref, t!("Die Person ist mit keiner Familie verbunden.").into());
        }
    }

    for record in tree.of_type(RecordType::Family) {
        let xref = record.xref();
        let Some(f) = tree.family(xref) else { continue };
        if f.husband.is_none() && f.wife.is_none() && f.children.is_empty() {
            add(Severity::Warning, t!("Verknüpfung"), xref, t!("Die Familie hat keine Mitglieder.").into());
        }
        let couple: Vec<(&str, &str)> = partners(&record.node).collect();
        let mut persons: Vec<&str> = Vec::new();
        for (_, who) in &couple {
            if persons.contains(who) {
                add(Severity::Error, t!("Verknüpfung"), xref, tf!("{} steht in der Familie zweimal als Partner.", tree.person_name(who)));
            } else {
                persons.push(who);
            }
        }
        if persons.len() > 2 {
            add(Severity::Warning, t!("Verknüpfung"), xref, tf!("Die Familie hat {} Partner. Für jede Verbindung sollte es eine eigene Familie geben.", persons.len()));
        }
        let mut listed: HashSet<&str> = HashSet::new();
        for child in &f.children {
            if !listed.insert(child) {
                add(Severity::Error, t!("Verknüpfung"), xref, tf!("Kind {} ist zweimal eingetragen.", tree.person_name(child)));
            } else if persons.contains(&child.as_str()) {
                add(Severity::Error, t!("Verknüpfung"), xref, tf!("{} steht in derselben Familie als Partner und als Kind.", tree.person_name(child)));
            }
        }
        for (tag, who) in &couple {
            let role = if *tag == "HUSB" { t!("Ehemann") } else { t!("Ehefrau") };
            let Some(p) = tree.person(who) else { continue };
            if !p.fams.iter().any(|x| x == xref) {
                add(Severity::Error, t!("Verknüpfung"), xref, tf!("{role} {} nennt die Familie nicht als eigene Familie.", tree.person_name(who)));
            }
            let marriage = f.marriage.as_ref().and_then(|m| bounds(&m.date));
            let birth = event_bounds(p, false);
            let death = event_bounds(p, true);
            if later_by(birth, marriage, 0) {
                add(Severity::Error, t!("Datum"), xref, tf!("Die Heirat liegt vor der Geburt von {}.", tree.person_name(who)));
            } else if let (Some(m), Some(b)) = (marriage, birth) {
                if m.1 != i32::MAX && b.0 != i32::MIN && (m.1 as i64) < b.0 as i64 + (14.0 * DAYS_PER_YEAR) as i64 {
                    add(Severity::Warning, t!("Datum"), xref, tf!("{} war bei der Heirat jünger als 14 Jahre.", tree.person_name(who)));
                }
            }
            if later_by(marriage, death, 0) {
                add(Severity::Error, t!("Datum"), xref, tf!("Die Heirat liegt nach dem Tod von {}.", tree.person_name(who)));
            }
        }
        let mut births: Vec<(i32, i32, &str)> = Vec::new();
        for child in &f.children {
            let Some(c) = tree.person(child) else { continue };
            if !listed.remove(child.as_str()) {
                continue;
            }
            if !c.famc.iter().any(|x| x == xref) {
                add(Severity::Error, t!("Verknüpfung"), xref, tf!("Kind {} nennt die Familie nicht als Familie der Eltern.", tree.person_name(child)));
            }
            // The ages of parents say nothing about adopted and foster children.
            let taken_in = tree.node(child).is_some_and(|n| n.children_of("FAMC").any(|l| l.pointer() == Some(xref) && matches!(l.child_text("PEDI").trim().to_lowercase().as_str(), "adopted" | "foster" | "sealing")));
            if taken_in {
                continue;
            }
            let child_birth = event_bounds(c, false);
            if let Some(b) = c.birth.as_ref().and_then(|e| e.date.jd_range()) {
                births.push((b.0, b.1, child.as_str()));
            }
            // A baptism that stands for the birth can be some weeks later than it.
            let baptism = if c.birth.as_ref().is_some_and(|e| e.tag != "BIRT") { 90 } else { 0 };
            let name = tree.person_name(child);
            for (tag, parent) in &couple {
                let Some(parent) = tree.person(parent) else { continue };
                let mother = *tag == "WIFE";
                let (pb, pd) = (event_bounds(parent, false), event_bounds(parent, true));
                if mother && later_by(child_birth, pd, 1 + baptism) {
                    add(Severity::Error, t!("Datum"), xref, tf!("{name} wurde nach dem Tod der Mutter geboren."));
                }
                if !mother && later_by(child_birth, pd, 300 + baptism) {
                    add(Severity::Error, t!("Datum"), xref, tf!("{name} wurde mehr als neun Monate nach dem Tod des Vaters geboren."));
                }
                let (nominative, dative) = if mother { (t!("Die Mutter"), t!("der Mutter")) } else { (t!("Der Vater"), t!("dem Vater")) };
                if later_by(pb, child_birth, 0) {
                    add(Severity::Error, t!("Datum"), xref, tf!("{name} wurde vor {dative} geboren."));
                } else if let (Some(c), Some(p)) = (child_birth, pb) {
                    if c.1 != i32::MAX && p.0 != i32::MIN && (c.1 as i64) < p.0 as i64 + (13.0 * DAYS_PER_YEAR) as i64 {
                        add(Severity::Warning, t!("Datum"), xref, tf!("{nominative} war bei der Geburt von {name} jünger als 13 Jahre."));
                    }
                }
                let oldest = if mother { 55 } else { 80 };
                if later_by(child_birth, pb, (oldest as f64 * DAYS_PER_YEAR) as i32) {
                    add(Severity::Warning, t!("Datum"), xref, tf!("{nominative} war bei der Geburt von {name} älter als {oldest} Jahre."));
                }
            }
        }
        // Two children less than nine months apart (twins excepted). Only exact days count.
        births.retain(|b| b.0 == b.1);
        births.sort();
        for pair in births.windows(2) {
            let gap = pair[1].0 - pair[0].0;
            if gap > 2 && gap < 270 {
                add(Severity::Warning, t!("Datum"), xref, tf!("{} und {} wurden im Abstand von nur {gap} Tagen geboren.", tree.person_name(pair[0].2), tree.person_name(pair[1].2)));
            }
        }
    }
    out.sort_by(|a, b| a.severity.cmp(&b.severity).then(a.kind.cmp(b.kind)));
    out
}

/// Two persons that may be the same.
#[derive(Clone, Debug)]
pub struct Duplicate {
    pub a: String,
    pub b: String,
    /// Higher means more likely.
    pub score: u32,
    pub reasons: Vec<&'static str>,
}

fn year_of(person: &Person, death: bool) -> Option<i32> {
    let event = if death { person.death.as_ref() } else { person.birth.as_ref() };
    event.and_then(|e| e.date.year())
}

fn first_word(text: &str) -> String {
    fold(text).split_whitespace().next().unwrap_or("").to_string()
}

/// What is compared of a person, worked out once.
struct Candidate<'a> {
    xref: &'a str,
    sex: Sex,
    birth: Option<i32>,
    death: Option<i32>,
    given: Vec<String>,
    full: String,
    birth_place: String,
}

/// So many pairs of persons with the same name are compared at most (and kept a tenth of
/// it): in a tree with thousands of undated persons of one name a list of all pairs would
/// help nobody.
const MAX_PAIRS: usize = 1_000_000;

/// Persons with the same surname and first given name whose dates do not contradict.
pub fn duplicates(tree: &Tree) -> Vec<Duplicate> {
    let mut groups: HashMap<(String, String), Vec<&str>> = HashMap::new();
    for record in tree.of_type(RecordType::Individual) {
        let Some(p) = tree.person(record.xref()) else { continue };
        let mut keys: Vec<(String, String)> = Vec::new();
        for name in &p.names {
            let key = (fold(&name.surname), first_word(&name.given));
            if !key.0.is_empty() && !key.1.is_empty() && !keys.contains(&key) {
                keys.push(key);
            }
        }
        for key in keys {
            groups.entry(key).or_default().push(record.xref());
        }
    }
    let mut found: HashMap<(String, String), Duplicate> = HashMap::new();
    for members in groups.values() {
        if members.len() < 2 {
            continue;
        }
        let mut dated: Vec<Candidate> = Vec::new();
        let mut undated: Vec<Candidate> = Vec::new();
        for xref in members {
            let Some(p) = tree.person(xref) else { continue };
            let first = p.names.first();
            let candidate = Candidate {
                xref,
                sex: p.sex,
                birth: year_of(p, false),
                death: year_of(p, true),
                given: first.map(|n| fold(&n.given).split_whitespace().map(str::to_string).collect()).unwrap_or_default(),
                full: first.map(|n| fold(&n.full)).unwrap_or_default(),
                birth_place: p.birth.as_ref().map(|e| fold(&e.place)).unwrap_or_default(),
            };
            if candidate.birth.is_some() { dated.push(candidate) } else { undated.push(candidate) }
        }
        dated.sort_by_key(|c| (c.birth, c.xref));
        let (mut compared, mut kept) = (0, 0);
        // Years of birth more than two apart contradict, so only neighbours are compared.
        let near = dated.iter().enumerate().flat_map(|(i, a)| dated[i + 1..].iter().take_while(|b| b.birth.unwrap_or(0) - a.birth.unwrap_or(0) <= 2).map(move |b| (a, b)));
        let open = undated.iter().enumerate().flat_map(|(i, a)| undated[i + 1..].iter().chain(&dated).map(move |b| (a, b)));
        for (a, b) in near.chain(open) {
            compared += 1;
            if compared > MAX_PAIRS || kept > MAX_PAIRS / 10 {
                break;
            }
            let Some((score, reasons)) = same_person(tree, a, b) else { continue };
            kept += 1;
            let key = if a.xref < b.xref { (a.xref.to_string(), b.xref.to_string()) } else { (b.xref.to_string(), a.xref.to_string()) };
            found.entry(key.clone()).or_insert(Duplicate { a: key.0, b: key.1, score, reasons });
        }
    }
    let mut list: Vec<Duplicate> = found.into_values().collect();
    list.sort_by(|x, y| y.score.cmp(&x.score).then(x.a.cmp(&y.a)).then(x.b.cmp(&y.b)));
    list
}

/// How well two persons with the same name match, and why; `None` if they contradict each
/// other or nothing but the name speaks for it.
fn same_person(tree: &Tree, a: &Candidate, b: &Candidate) -> Option<(u32, Vec<&'static str>)> {
    if a.xref == b.xref || (a.sex != b.sex && a.sex != Sex::Unknown && b.sex != Sex::Unknown) {
        return None;
    }
    let mut score = 1;
    let mut reasons = vec![t!("gleicher Name")];
    // Two years of slack only when the given names agree: "Johann Georg" 1850 and "Johann
    // Karl" 1852 are brothers, not one person entered twice.
    let slack = if a.given.iter().all(|w| b.given.contains(w)) || b.given.iter().all(|w| a.given.contains(w)) { 2 } else { 0 };
    for (x, y, reason) in [(a.birth, b.birth, t!("Geburtsjahr passt")), (a.death, b.death, t!("Sterbejahr passt"))] {
        let (Some(x), Some(y)) = (x, y) else { continue };
        if (x - y).abs() > slack {
            return None;
        }
        score += if x == y { 3 } else { 2 };
        reasons.push(reason);
    }
    if a.full == b.full {
        score += 2;
    }
    if !a.birth_place.is_empty() && a.birth_place == b.birth_place {
        score += 1;
        reasons.push(t!("gleicher Geburtsort"));
    }
    // Parent and child, or siblings born apart, are not the same person.
    let (fa, ma) = (tree.father(a.xref), tree.mother(a.xref));
    let (fb, mb) = (tree.father(b.xref), tree.mother(b.xref));
    if [&fa, &ma].iter().any(|p| p.as_deref() == Some(b.xref)) || [&fb, &mb].iter().any(|p| p.as_deref() == Some(a.xref)) {
        return None;
    }
    // Two unknown persons are not the same one.
    let named = |x: &str| Some(tree.person_name(x)).filter(|n| n != crate::model::UNKNOWN_NAME).map(|n| fold(&n));
    let same = |x: &Option<String>, y: &Option<String>| match (x, y) {
        (Some(x), Some(y)) => x == y || (named(x).is_some() && named(x) == named(y)),
        _ => false,
    };
    if same(&fa, &fb) || same(&ma, &mb) {
        score += 2;
        reasons.push(t!("Eltern heißen gleich"));
    }
    let partners = |x: &str| -> Vec<String> { tree.partner_families(x).into_iter().filter_map(|(_, p)| p).filter_map(|p| named(&p)).collect() };
    let of_a = partners(a.xref);
    if !of_a.is_empty() && partners(b.xref).iter().any(|n| of_a.contains(n)) {
        score += 2;
        reasons.push(t!("Partner heißen gleich"));
    }
    // The name alone is too little.
    (score >= 3).then_some((score, reasons))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    fn tree(text: &str) -> Tree {
        let store = Store::open_in_memory().unwrap();
        let id = store.import("t", "T", text.as_bytes(), "").unwrap().tree_id;
        store.load(id).unwrap()
    }

    #[test]
    fn demo_tree_has_no_errors() {
        let t = tree(include_str!("../assets/beispiel.ged"));
        let findings = check(&t);
        let errors: Vec<_> = findings.iter().filter(|f| f.severity == Severity::Error).collect();
        assert!(errors.is_empty(), "{errors:?}");
        assert!(duplicates(&t).is_empty(), "{:?}", duplicates(&t));
    }

    #[test]
    fn finds_broken_links_and_impossible_dates() {
        let t = tree(
            "0 HEAD\n0 @I1@ INDI\n1 NAME Hans /Müller/\n1 SEX M\n1 BIRT\n2 DATE 1900\n1 DEAT\n2 DATE 1890\n1 FAMS @F1@\n1 FAMS @F9@\n1 OCCU x\n2 DATE irgendwann\n2 SOUR @Kirchenbuch Linz@\n\
             0 @I2@ INDI\n1 NAME Eva /Müller/\n1 SEX F\n1 BIRT\n2 DATE 1 JAN 1950\n1 FAMC @F1@\n\
             0 @I3@ INDI\n1 NAME Ida /Müller/\n1 SEX F\n1 BIRT\n2 DATE 1 MAY 1950\n1 FAMC @F1@\n\
             0 @I4@ INDI\n1 NAME Ohne /Familie/\n\
             0 @F1@ FAM\n1 HUSB @I1@\n1 CHIL @I2@\n1 CHIL @I3@\n1 CHIL @I4@\n1 MARR\n2 DATE 1880\n0 @F2@ FAM\n0 @I1@ INDI\n0 TRLR\n",
        );
        let texts: Vec<String> = check(&t).into_iter().map(|f| f.text).collect();
        for expected in [
            "Die Kennung @I1@ kommt 2-mal vor.",
            "Eigene Familie verweist auf @F9@, das es nicht gibt.",
            "Quelle „@Kirchenbuch Linz@“ ist wie ein Verweis geschrieben, aber kein gültiger; der Datensatz dazu fehlt.",
            "„irgendwann“ ist kein gültiges GEDCOM-Datum.",
            "Der Tod liegt vor der Geburt.",
            "Die Heirat liegt vor der Geburt von Hans Müller.",
            "Kind Ohne Familie nennt die Familie nicht als Familie der Eltern.",
            "Eva Müller wurde mehr als neun Monate nach dem Tod des Vaters geboren.",
            "Eva Müller und Ida Müller wurden im Abstand von nur 120 Tagen geboren.",
            "Die Familie hat keine Mitglieder.",
            "Das Geschlecht ist nicht angegeben.",
        ] {
            assert!(texts.iter().any(|t| t == expected), "missing: {expected}\n{texts:#?}");
        }
    }

    #[test]
    fn uncertain_dates_do_not_raise_errors() {
        let t = tree("0 HEAD\n0 @I1@ INDI\n1 NAME A /B/\n1 SEX M\n1 BIRT\n2 DATE ABT 1900\n1 DEAT\n2 DATE AFT 1899\n1 CHR\n2 DATE BEF 1950\n1 FAMS @F1@\n0 @F1@ FAM\n1 HUSB @I1@\n1 MARR\n2 DATE AFT 1890\n0 TRLR\n");
        let findings = check(&t);
        assert!(findings.iter().all(|f| f.kind != "Datum"), "{findings:#?}");
    }

    #[test]
    fn finds_duplicates_but_not_father_and_son() {
        let t = tree(
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johann Georg /Huber/\n1 SEX M\n1 BIRT\n2 DATE 12 MAR 1850\n2 PLAC Wien\n\
             0 @I2@ INDI\n1 NAME Johann /Huber/\n1 SEX M\n1 BIRT\n2 DATE 1851\n2 PLAC Wien\n\
             0 @I3@ INDI\n1 NAME Johann /Huber/\n1 SEX M\n1 BIRT\n2 DATE 1880\n1 FAMC @F1@\n\
             0 @I4@ INDI\n1 NAME Johanna /Huber/\n1 SEX F\n1 BIRT\n2 DATE 1850\n\
             0 @I5@ INDI\n1 NAME Johann Karl /Huber/\n1 SEX M\n1 BIRT\n2 DATE 1852\n2 PLAC Wien\n\
             0 @F1@ FAM\n1 HUSB @I1@\n1 CHIL @I3@\n0 TRLR\n",
        );
        let list = duplicates(&t);
        // Johann (1851) may be Johann Georg (1850) or Johann Karl (1852); those two are brothers.
        let mut pairs: Vec<(&str, &str)> = list.iter().map(|d| (d.a.as_str(), d.b.as_str())).collect();
        pairs.sort();
        assert_eq!(pairs, [("I1", "I2"), ("I2", "I5")], "{list:#?}");
        assert!(list.iter().all(|d| d.reasons.contains(&"gleicher Geburtsort")));
    }
}
