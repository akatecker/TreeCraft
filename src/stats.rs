//! Statistics of a tree and the calendar of anniversaries.

use std::collections::HashMap;

use crate::date::{GedDate, years_between};
use crate::model::{RecordType, Sex, Tree, events_of};

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub persons: usize,
    pub males: usize,
    pub females: usize,
    pub unknown_sex: usize,
    pub living: usize,
    pub families: usize,
    pub sources: usize,
    pub repositories: usize,
    pub notes: usize,
    pub media: usize,
    pub events: usize,
    pub places: usize,
    /// Persons with at least one source citation.
    pub persons_with_source: usize,
    pub earliest_birth: Option<(i32, String)>,
    pub latest_birth: Option<(i32, String)>,
    /// (century start year, births, deaths)
    pub centuries: Vec<(i32, usize, usize)>,
    /// (age at death in decades: 0 = 0–9, …; count)
    pub ages: Vec<(u32, usize)>,
    pub average_age_male: Option<f64>,
    pub average_age_female: Option<f64>,
    pub average_marriage_age_male: Option<f64>,
    pub average_marriage_age_female: Option<f64>,
    pub average_children: Option<f64>,
    /// (children, families)
    pub children: Vec<(usize, usize)>,
    pub surnames: Vec<(String, usize)>,
    pub given_male: Vec<(String, usize)>,
    pub given_female: Vec<(String, usize)>,
    /// (age, person)
    pub oldest: Vec<(i32, String)>,
    /// Births per month (January first).
    pub birth_months: [usize; 12],
}

fn top(map: HashMap<String, usize>, n: usize) -> Vec<(String, usize)> {
    let mut list: Vec<(String, usize)> = map.into_iter().collect();
    list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    list.truncate(n);
    list
}

fn average(values: &[i32]) -> Option<f64> {
    if values.is_empty() { None } else { Some(values.iter().map(|v| *v as f64).sum::<f64>() / values.len() as f64) }
}

/// A person without a death entry counts as living if born less than 100 years ago (or
/// without any date).
pub fn is_living(tree: &Tree, xref: &str, this_year: i32) -> bool {
    let Some(p) = tree.person(xref) else { return false };
    if p.dead {
        return false;
    }
    match p.birth.as_ref().and_then(|b| b.date.year()) {
        Some(year) => this_year - year < 100,
        None => {
            // No birth: judge by the marriage, the children, the parents and the partners.
            let year_of = |x: &str| tree.person(x).and_then(|p| p.birth.as_ref().and_then(|b| b.date.year()));
            let families = tree.partner_families(xref);
            let married = families.iter().filter_map(|(f, _)| tree.family(f)).filter_map(|f| f.marriage.as_ref().and_then(|m| m.date.year())).min();
            let first_child = tree.children(xref).iter().filter_map(|c| year_of(c)).min();
            let parent = [tree.father(xref), tree.mother(xref)].into_iter().flatten().filter_map(|x| year_of(&x)).min();
            let partner = families.iter().filter_map(|(_, p)| p.as_deref()).filter_map(year_of).min();
            // Married at 15 or later, a child at 15 or later, born at most 60 years after a
            // parent and at most 30 years after a partner: older than 100 means not living.
            let too_old = married.is_some_and(|y| this_year - y >= 85)
                || first_child.is_some_and(|y| this_year - y >= 85)
                || parent.is_some_and(|y| this_year - y >= 160)
                || partner.is_some_and(|y| this_year - y >= 130);
            !too_old
        }
    }
}

pub fn compute(tree: &Tree) -> Stats {
    let this_year = crate::date::today().1.0;
    let mut s = Stats { persons: tree.count(RecordType::Individual), families: tree.count(RecordType::Family), sources: tree.count(RecordType::Source), ..Stats::default() };
    s.repositories = tree.count(RecordType::Repository);
    s.notes = tree.count(RecordType::Note);
    s.media = tree.count(RecordType::Media);
    s.places = crate::places::places(tree).len();
    let (mut surnames, mut given_m, mut given_f): (HashMap<String, usize>, HashMap<String, usize>, HashMap<String, usize>) = Default::default();
    let mut centuries: HashMap<i32, (usize, usize)> = HashMap::new();
    let mut ages: HashMap<u32, usize> = HashMap::new();
    let (mut ages_m, mut ages_f) = (Vec::new(), Vec::new());
    let mut oldest: Vec<(i32, String)> = Vec::new();
    for record in tree.of_type(RecordType::Individual) {
        let xref = record.xref();
        let Some(p) = tree.person(xref) else { continue };
        match p.sex {
            Sex::Male => s.males += 1,
            Sex::Female => s.females += 1,
            _ => s.unknown_sex += 1,
        }
        if is_living(tree, xref, this_year) {
            s.living += 1;
        }
        s.events += events_of(&record.node).len();
        let mut cited = false;
        record.node.walk(&mut |n| {
            if n.tag == "SOUR" && n.level > 0 && n.pointer().is_some() {
                cited = true;
            }
        });
        if cited {
            s.persons_with_source += 1;
        }
        if let Some(name) = p.names.first() {
            if !name.surname.is_empty() {
                *surnames.entry(name.surname.clone()).or_default() += 1;
            }
            if let Some(first) = name.given.split_whitespace().next() {
                match p.sex {
                    Sex::Male => *given_m.entry(first.to_string()).or_default() += 1,
                    Sex::Female => *given_f.entry(first.to_string()).or_default() += 1,
                    _ => {}
                }
            }
        }
        let birth = p.birth.as_ref().map(|e| &e.date);
        let death = p.death.as_ref().map(|e| &e.date);
        if let Some(year) = birth.and_then(|d| d.year()) {
            centuries.entry(year.div_euclid(100) * 100).or_default().0 += 1;
            if s.earliest_birth.as_ref().map(|e| year < e.0).unwrap_or(true) {
                s.earliest_birth = Some((year, xref.to_string()));
            }
            if s.latest_birth.as_ref().map(|e| year > e.0).unwrap_or(true) {
                s.latest_birth = Some((year, xref.to_string()));
            }
        }
        if let Some((_, month)) = birth.and_then(|d| d.first).and_then(|p| p.day_month()) {
            s.birth_months[(month - 1) as usize] += 1;
        }
        if let Some(year) = death.and_then(|d| d.year()) {
            centuries.entry(year.div_euclid(100) * 100).or_default().1 += 1;
        }
        if let (Some(b), Some(d)) = (birth, death) {
            if let Some(age) = years_between(b, d).filter(|a| (0..=125).contains(a)) {
                *ages.entry(age as u32 / 10).or_default() += 1;
                match p.sex {
                    Sex::Male => ages_m.push(age),
                    Sex::Female => ages_f.push(age),
                    _ => {}
                }
                oldest.push((age, xref.to_string()));
            }
        }
    }
    let (mut marr_m, mut marr_f) = (Vec::new(), Vec::new());
    let mut children: HashMap<usize, usize> = HashMap::new();
    let mut child_total = 0;
    for record in tree.of_type(RecordType::Family) {
        let Some(f) = tree.family(record.xref()) else { continue };
        s.events += events_of(&record.node).len();
        *children.entry(f.children.len()).or_default() += 1;
        child_total += f.children.len();
        let Some(marriage) = f.marriage.as_ref().map(|m| &m.date) else { continue };
        for (who, list) in [(&f.husband, &mut marr_m), (&f.wife, &mut marr_f)] {
            let birth = who.as_ref().and_then(|w| tree.person(w)).and_then(|p| p.birth.as_ref()).map(|e| &e.date);
            if let Some(age) = birth.and_then(|b| years_between(b, marriage)).filter(|a| (10..=100).contains(a)) {
                list.push(age);
            }
        }
    }
    s.centuries = centuries.into_iter().map(|(c, (b, d))| (c, b, d)).collect();
    s.centuries.sort();
    s.ages = ages.into_iter().collect();
    s.ages.sort();
    s.average_age_male = average(&ages_m);
    s.average_age_female = average(&ages_f);
    s.average_marriage_age_male = average(&marr_m);
    s.average_marriage_age_female = average(&marr_f);
    s.average_children = if s.families > 0 { Some(child_total as f64 / s.families as f64) } else { None };
    s.children = children.into_iter().collect();
    s.children.sort();
    s.surnames = top(surnames, 15);
    s.given_male = top(given_m, 10);
    s.given_female = top(given_f, 10);
    oldest.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    oldest.truncate(10);
    s.oldest = oldest;
    s
}

/// An event that has its anniversary on a given day.
#[derive(Clone, Debug)]
pub struct Anniversary {
    pub day: u32,
    pub month: u32,
    pub year: i32,
    /// Years since the event (for the year asked for).
    pub years: i32,
    pub xref: String,
    pub tag: String,
    pub date: GedDate,
    /// The person (or one partner of the family) may still be alive.
    pub living: bool,
}

/// Births, baptisms, marriages, deaths and burials with a complete date in this month
/// (or on this day), ordered by day and year.
pub fn anniversaries(tree: &Tree, month: u32, day: Option<u32>, in_year: i32) -> Vec<Anniversary> {
    let this_year = crate::date::today().1.0;
    let mut out = Vec::new();
    for record in &tree.records {
        if !matches!(record.rtype, RecordType::Individual | RecordType::Family) {
            continue;
        }
        let xref = record.xref();
        for event in events_of(&record.node) {
            if !matches!(event.tag.as_str(), "BIRT" | "CHR" | "BAPM" | "DEAT" | "BURI" | "MARR") {
                continue;
            }
            let Some(part) = event.date.first else { continue };
            let Some((d, m)) = part.day_month() else { continue };
            if m != month || day.map(|x| x != d).unwrap_or(false) || event.date.second.is_some() {
                continue;
            }
            let living = match record.rtype {
                RecordType::Individual => is_living(tree, xref, this_year),
                _ => tree.family(xref).map(|f| [&f.husband, &f.wife].iter().any(|p| p.as_ref().map(|p| is_living(tree, p, this_year)).unwrap_or(false))).unwrap_or(false),
            };
            out.push(Anniversary { day: d, month: m, year: part.year, years: in_year - part.year, xref: xref.to_string(), tag: event.tag.clone(), date: event.date.clone(), living });
        }
    }
    out.sort_by(|a, b| a.day.cmp(&b.day).then(a.year.cmp(&b.year)).then(a.xref.cmp(&b.xref)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    fn demo() -> Tree {
        let store = Store::open_in_memory().unwrap();
        let id = store.import("d", "D", include_bytes!("../assets/beispiel.ged"), "").unwrap().tree_id;
        store.load(id).unwrap()
    }

    #[test]
    fn statistics_of_the_demo_tree() {
        let s = compute(&demo());
        assert_eq!((s.persons, s.families, s.sources, s.repositories, s.notes, s.media), (33, 12, 3, 2, 1, 2));
        assert_eq!(s.males + s.females + s.unknown_sex, 33);
        assert_eq!(s.surnames[0], ("Baumgartner".to_string(), 18));
        assert_eq!(s.earliest_birth.as_ref().unwrap().0, 1795);
        assert_eq!(s.latest_birth.as_ref().unwrap().0, 1998);
        assert_eq!(s.centuries.iter().map(|c| c.1).sum::<usize>(), 33);
        assert!(s.average_age_male.unwrap() > 40.0 && s.average_age_male.unwrap() < 90.0);
        assert_eq!(s.children.iter().map(|(n, f)| n * f).sum::<usize>(), 20);
        assert_eq!(s.oldest[0].0, 90);
        assert!(s.persons_with_source >= 3);
    }

    #[test]
    fn anniversaries_of_a_day_and_a_month() {
        let tree = demo();
        let march = anniversaries(&tree, 3, None, 2026);
        assert!(march.iter().any(|a| a.xref == "I1" && a.tag == "BIRT" && a.day == 12 && a.years == 231));
        assert!(march.windows(2).all(|w| w[0].day <= w[1].day));
        let day = anniversaries(&tree, 3, Some(12), 2026);
        assert!(day.iter().all(|a| a.day == 12));
        assert!(day.iter().any(|a| a.xref == "I22" && a.tag == "DEAT"));
        // Lukas (born 1995) is living, Johann is not.
        assert!(anniversaries(&tree, 3, Some(21), 2026).iter().any(|a| a.xref == "I30" && a.living));
        assert!(!march.iter().find(|a| a.xref == "I1").unwrap().living);
    }
}
