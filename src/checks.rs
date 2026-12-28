//! Looking for mistakes: broken links, impossible dates and persons that may be in the tree
//! twice. Nothing is changed here; the findings are only listed.

use std::collections::HashMap;

use crate::date::{GedDate, Kind};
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
            Severity::Error => "Fehler",
            Severity::Warning => "Warnung",
            Severity::Hint => "Hinweis",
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

pub fn check(tree: &Tree) -> Vec<Finding> {
    let mut out: Vec<Finding> = Vec::new();
    let mut add = |severity: Severity, kind: &'static str, xref: &str, text: String| out.push(Finding { severity, kind, xref: xref.to_string(), text });

    // Cross references used twice.
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for record in &tree.records {
        if !record.node.xref.is_empty() {
            *seen.entry(record.node.xref.as_str()).or_default() += 1;
        }
    }
    for (xref, n) in &seen {
        if *n > 1 {
            add(Severity::Error, "Kennung", xref, format!("Die Kennung @{xref}@ kommt {n}-mal vor."));
        }
    }

    for record in &tree.records {
        let xref = record.node.xref.as_str();
        if xref.is_empty() {
            continue;
        }
        // Links to records that do not exist.
        for (tag, target) in links_of(&record.node) {
            if tree.get(&target).is_none() {
                add(Severity::Error, "Verknüpfung", xref, format!("{} verweist auf @{target}@, das es nicht gibt.", crate::tags::label(&tag, "")));
            }
        }
        // Values written like a link (`@Kirchenbuch Linz@`) that cannot be one: other programs
        // read them as plain text, so the source or note they mean is lost.
        let mut pseudo: Vec<(String, String)> = Vec::new();
        record.node.walk(&mut |n| {
            let v = n.value.trim();
            if n.level > 0 && v.len() > 2 && v.starts_with('@') && v.ends_with('@') && !v.starts_with("@#") && crate::gedcom::pointer_of(v).is_none() && !v[1..v.len() - 1].contains('@') {
                pseudo.push((n.tag.clone(), v.to_string()));
            }
        });
        pseudo.dedup();
        for (tag, value) in pseudo {
            add(Severity::Warning, "Verknüpfung", xref, format!("{} „{value}“ ist wie ein Verweis geschrieben, aber kein gültiger; der Datensatz dazu fehlt.", crate::tags::label(&tag, "")));
        }
        // Dates that are no GEDCOM dates.
        let mut bad_dates: Vec<String> = Vec::new();
        record.node.walk(&mut |n| {
            if n.tag == "DATE" && n.level > 1 && !GedDate::parse(&n.value).is_valid() {
                bad_dates.push(n.value.clone());
            }
        });
        for date in bad_dates {
            add(Severity::Warning, "Datum", xref, format!("„{date}“ ist kein gültiges GEDCOM-Datum."));
        }
    }

    for record in tree.of_type(RecordType::Individual) {
        let xref = record.xref();
        let Some(p) = tree.person(xref) else { continue };
        if p.names.is_empty() || p.names[0].full.is_empty() {
            add(Severity::Hint, "Name", xref, "Die Person hat keinen Namen.".into());
        }
        if p.sex == Sex::Unknown {
            add(Severity::Hint, "Geschlecht", xref, "Das Geschlecht ist nicht angegeben.".into());
        }
        // Links to families must exist on both sides.
        for fam in &p.famc {
            if let Some(f) = tree.family(fam) {
                if !f.children.iter().any(|c| c == xref) {
                    add(Severity::Error, "Verknüpfung", xref, format!("Ist Kind in Familie @{fam}@, die Familie nennt die Person aber nicht als Kind."));
                }
            }
        }
        for fam in &p.fams {
            if let Some(f) = tree.family(fam) {
                if f.husband.as_deref() != Some(xref) && f.wife.as_deref() != Some(xref) {
                    add(Severity::Error, "Verknüpfung", xref, format!("Ist Partner in Familie @{fam}@, die Familie nennt die Person aber nicht."));
                }
            }
        }
        let birth = event_bounds(p, false);
        let death = event_bounds(p, true);
        if later_by(birth, death, 0) {
            add(Severity::Error, "Datum", xref, "Der Tod liegt vor der Geburt.".into());
        }
        if later_by(death, birth, (120.0 * DAYS_PER_YEAR) as i32) {
            add(Severity::Warning, "Datum", xref, "Die Person wäre über 120 Jahre alt geworden.".into());
        }
        // Events before birth or after death.
        for event in events_of(&record.node) {
            let when = bounds(&event.date);
            let name = crate::tags::label(&event.tag, "INDI");
            if !matches!(event.tag.as_str(), "BIRT") && later_by(birth, when, 0) {
                add(Severity::Warning, "Datum", xref, format!("{name} ({}) liegt vor der Geburt.", event.date.display()));
            }
            if !matches!(event.tag.as_str(), "DEAT" | "BURI" | "CREM" | "PROB" | "WILL" | "EVEN" | "FACT") && later_by(when, death, 0) {
                add(Severity::Warning, "Datum", xref, format!("{name} ({}) liegt nach dem Tod.", event.date.display()));
            }
        }
        if p.famc.is_empty() && p.fams.is_empty() {
            add(Severity::Hint, "Verknüpfung", xref, "Die Person ist mit keiner Familie verbunden.".into());
        }
    }

    for record in tree.of_type(RecordType::Family) {
        let xref = record.xref();
        let Some(f) = tree.family(xref) else { continue };
        if f.husband.is_none() && f.wife.is_none() && f.children.is_empty() {
            add(Severity::Warning, "Verknüpfung", xref, "Die Familie hat keine Mitglieder.".into());
        }
        for (role, who) in [("Ehemann", &f.husband), ("Ehefrau", &f.wife)] {
            let Some(who) = who else { continue };
            let Some(p) = tree.person(who) else { continue };
            if !p.fams.iter().any(|x| x == xref) {
                add(Severity::Error, "Verknüpfung", xref, format!("{role} {} nennt die Familie nicht als eigene Familie.", tree.person_name(who)));
            }
            let marriage = f.marriage.as_ref().and_then(|m| bounds(&m.date));
            let birth = event_bounds(p, false);
            let death = event_bounds(p, true);
            if later_by(birth, marriage, 0) {
                add(Severity::Error, "Datum", xref, format!("Die Heirat liegt vor der Geburt von {}.", tree.person_name(who)));
            } else if let (Some(m), Some(b)) = (marriage, birth) {
                if m.1 != i32::MAX && b.0 != i32::MIN && (m.1 as i64) < b.0 as i64 + (14.0 * DAYS_PER_YEAR) as i64 {
                    add(Severity::Warning, "Datum", xref, format!("{} war bei der Heirat jünger als 14 Jahre.", tree.person_name(who)));
                }
            }
            if later_by(marriage, death, 0) {
                add(Severity::Error, "Datum", xref, format!("Die Heirat liegt nach dem Tod von {}.", tree.person_name(who)));
            }
        }
        let mut births: Vec<(i32, i32, &str)> = Vec::new();
        for child in &f.children {
            let Some(c) = tree.person(child) else { continue };
            if !c.famc.iter().any(|x| x == xref) {
                add(Severity::Error, "Verknüpfung", xref, format!("Kind {} nennt die Familie nicht als Familie der Eltern.", tree.person_name(child)));
            }
            let child_birth = event_bounds(c, false);
            if let Some(b) = c.birth.as_ref().and_then(|e| e.date.jd_range()) {
                births.push((b.0, b.1, child.as_str()));
            }
            let name = tree.person_name(child);
            if let Some(mother) = f.wife.as_ref().and_then(|m| tree.person(m)) {
                let (mb, md) = (event_bounds(mother, false), event_bounds(mother, true));
                if later_by(child_birth, md, 1) {
                    add(Severity::Error, "Datum", xref, format!("{name} wurde nach dem Tod der Mutter geboren."));
                }
                if let (Some(c), Some(m)) = (child_birth, mb) {
                    if c.1 != i32::MAX && m.0 != i32::MIN && (c.1 as i64) < m.0 as i64 + (13.0 * DAYS_PER_YEAR) as i64 {
                        add(Severity::Warning, "Datum", xref, format!("Die Mutter war bei der Geburt von {name} jünger als 13 Jahre."));
                    }
                }
                if later_by(child_birth, mb, (55.0 * DAYS_PER_YEAR) as i32) {
                    add(Severity::Warning, "Datum", xref, format!("Die Mutter war bei der Geburt von {name} älter als 55 Jahre."));
                }
            }
            if let Some(father) = f.husband.as_ref().and_then(|m| tree.person(m)) {
                let (fb, fd) = (event_bounds(father, false), event_bounds(father, true));
                if later_by(child_birth, fd, 300) {
                    add(Severity::Error, "Datum", xref, format!("{name} wurde mehr als neun Monate nach dem Tod des Vaters geboren."));
                }
                if let (Some(c), Some(m)) = (child_birth, fb) {
                    if c.1 != i32::MAX && m.0 != i32::MIN && (c.1 as i64) < m.0 as i64 + (13.0 * DAYS_PER_YEAR) as i64 {
                        add(Severity::Warning, "Datum", xref, format!("Der Vater war bei der Geburt von {name} jünger als 13 Jahre."));
                    }
                }
                if later_by(child_birth, fb, (80.0 * DAYS_PER_YEAR) as i32) {
                    add(Severity::Warning, "Datum", xref, format!("Der Vater war bei der Geburt von {name} älter als 80 Jahre."));
                }
            }
        }
        // Two children less than nine months apart (twins excepted). Only exact days count.
        births.retain(|b| b.0 == b.1);
        births.sort();
        for pair in births.windows(2) {
            let gap = pair[1].0 - pair[0].0;
            if gap > 2 && gap < 270 {
                add(Severity::Warning, "Datum", xref, format!("{} und {} wurden im Abstand von nur {gap} Tagen geboren.", tree.person_name(pair[0].2), tree.person_name(pair[1].2)));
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
        if members.len() < 2 || members.len() > 200 {
            continue;
        }
        for (i, a) in members.iter().enumerate() {
            for b in &members[i + 1..] {
                if a == b {
                    continue;
                }
                let (Some(pa), Some(pb)) = (tree.person(a), tree.person(b)) else { continue };
                if pa.sex != pb.sex && pa.sex != Sex::Unknown && pb.sex != Sex::Unknown {
                    continue;
                }
                let mut score = 1;
                let mut reasons = vec!["gleicher Name"];
                let mut conflict = false;
                // Two years of slack only when the given names agree: "Johann Georg" 1850 and
                // "Johann Karl" 1852 are brothers, not one person entered twice.
                let given = |p: &Person| -> Vec<String> { p.names.first().map(|n| fold(&n.given).split_whitespace().map(str::to_string).collect()).unwrap_or_default() };
                let (ga, gb) = (given(pa), given(pb));
                let slack = if ga.iter().all(|w| gb.contains(w)) || gb.iter().all(|w| ga.contains(w)) { 2 } else { 0 };
                for death in [false, true] {
                    match (year_of(pa, death), year_of(pb, death)) {
                        (Some(x), Some(y)) if (x - y).abs() <= slack => {
                            score += if x == y { 3 } else { 2 };
                            reasons.push(if death { "Sterbejahr passt" } else { "Geburtsjahr passt" });
                        }
                        (Some(_), Some(_)) => conflict = true,
                        _ => {}
                    }
                }
                if conflict {
                    continue;
                }
                // Parent and child, or siblings born apart, are not the same person.
                if tree.father(a).as_deref() == Some(*b) || tree.father(b).as_deref() == Some(*a) || tree.mother(a).as_deref() == Some(*b) || tree.mother(b).as_deref() == Some(*a) {
                    continue;
                }
                let full = |p: &Person| p.names.first().map(|n| fold(&n.full)).unwrap_or_default();
                if full(pa) == full(pb) {
                    score += 2;
                }
                let place = |p: &Person| p.birth.as_ref().map(|e| fold(&e.place)).unwrap_or_default();
                if !place(pa).is_empty() && place(pa) == place(pb) {
                    score += 1;
                    reasons.push("gleicher Geburtsort");
                }
                let parents = |x: &str| (tree.father(x).map(|f| fold(&tree.person_name(&f))), tree.mother(x).map(|m| fold(&tree.person_name(&m))));
                let (fa, ma) = parents(a);
                let (fb, mb) = parents(b);
                if (fa.is_some() && fa == fb) || (ma.is_some() && ma == mb) {
                    score += 2;
                    reasons.push("Eltern heißen gleich");
                }
                let partners = |x: &str| -> Vec<String> { tree.partner_families(x).into_iter().filter_map(|(_, p)| p).map(|p| fold(&tree.person_name(&p))).collect() };
                let pa_partners = partners(a);
                if partners(b).iter().any(|n| pa_partners.contains(n)) {
                    score += 2;
                    reasons.push("Partner heißen gleich");
                }
                // The name alone is too little.
                if score < 3 {
                    continue;
                }
                let key = if a < b { (a.to_string(), b.to_string()) } else { (b.to_string(), a.to_string()) };
                found.entry(key.clone()).or_insert(Duplicate { a: key.0, b: key.1, score, reasons });
            }
        }
    }
    let mut list: Vec<Duplicate> = found.into_values().collect();
    list.sort_by(|x, y| y.score.cmp(&x.score).then(x.a.cmp(&y.a)).then(x.b.cmp(&y.b)));
    list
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
