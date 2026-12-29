//! How two persons are related: the shortest way through the tree and its German name.

use std::collections::{HashMap, VecDeque};

use crate::model::{Sex, Tree};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// To a parent.
    Up,
    /// To a child.
    Down,
    /// To a partner.
    Partner,
}

/// A way from one person to another: the start and then each step with the person reached.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pub start: String,
    pub steps: Vec<(Step, String)>,
}

fn neighbours(tree: &Tree, xref: &str, with_partners: bool) -> Vec<(Step, String)> {
    let mut out = Vec::new();
    for (_, father, mother) in tree.parent_families(xref) {
        out.extend(father.map(|f| (Step::Up, f)));
        out.extend(mother.map(|m| (Step::Up, m)));
    }
    for child in tree.children(xref) {
        out.push((Step::Down, child));
    }
    if with_partners {
        for (_, partner) in tree.partner_families(xref) {
            out.extend(partner.map(|p| (Step::Partner, p)));
        }
    }
    out
}

/// All ancestors with their distance (the person itself at 0) and the child they were
/// reached from.
fn ancestors(tree: &Tree, xref: &str) -> HashMap<String, (usize, Option<String>)> {
    let mut found: HashMap<String, (usize, Option<String>)> = HashMap::new();
    found.insert(xref.to_string(), (0, None));
    let mut queue = VecDeque::from([xref.to_string()]);
    while let Some(current) = queue.pop_front() {
        let depth = found[&current].0;
        for (step, next) in neighbours(tree, &current, false) {
            if step == Step::Up && !found.contains_key(&next) {
                found.insert(next.clone(), (depth + 1, Some(current.clone())));
                queue.push_back(next);
            }
        }
    }
    found
}

/// The shortest way from `a` to `b`: by blood if there is one, else also across marriages.
pub fn find(tree: &Tree, a: &str, b: &str) -> Option<Path> {
    if tree.person(a).is_none() || tree.person(b).is_none() {
        return None;
    }
    if a == b {
        return Some(Path { start: a.to_string(), steps: Vec::new() });
    }
    // By blood: the nearest common ancestor.
    let (up_a, up_b) = (ancestors(tree, a), ancestors(tree, b));
    let common = up_a.iter().filter_map(|(x, (da, _))| up_b.get(x).map(|(db, _)| (da + db, *da, x.clone()))).min();
    if let Some((_, _, top)) = common {
        let mut steps = Vec::new();
        // a … top (walk the chain down from top and reverse it).
        let mut chain_a = Vec::new();
        let mut current = top.clone();
        while let Some((_, Some(child))) = up_a.get(&current) {
            chain_a.push(current.clone());
            current = child.clone();
        }
        for person in chain_a.into_iter().rev() {
            steps.push((Step::Up, person));
        }
        let mut current = top;
        while let Some((_, Some(child))) = up_b.get(&current) {
            steps.push((Step::Down, child.clone()));
            current = child.clone();
        }
        return Some(Path { start: a.to_string(), steps });
    }
    // Across marriages: breadth first over all links.
    let mut from: HashMap<String, (String, Step)> = HashMap::new();
    let mut queue = VecDeque::from([a.to_string()]);
    while let Some(current) = queue.pop_front() {
        if current == b {
            break;
        }
        for (step, next) in neighbours(tree, &current, true) {
            if next != a && !from.contains_key(&next) {
                from.insert(next.clone(), (current.clone(), step));
                queue.push_back(next);
            }
        }
    }
    let mut steps = Vec::new();
    let mut current = b.to_string();
    while current != a {
        let (previous, step) = from.get(&current)?.clone();
        steps.push((step, current));
        current = previous;
    }
    steps.reverse();
    Some(Path { start: a.to_string(), steps })
}

fn by_sex(sex: Sex, male: &str, female: &str, neutral: &str) -> String {
    match sex {
        Sex::Male => male,
        Sex::Female => female,
        _ => neutral,
    }
    .to_string()
}

/// German name of a blood relation `up` generations up and `down` generations down.
fn blood_name(up: usize, down: usize, sex: Sex) -> String {
    // "Ur", "Urur", "Ururur" …; a long row of them is counted: "12×Urgroßvater".
    let ur = |n: usize| match n {
        0 => String::new(),
        1..=5 => format!("Ur{}", "ur".repeat(n - 1)),
        n => format!("{n}×Ur"),
    };
    // Lower case after a prefix: "Urgroßvater".
    let great = |n: usize, male: &str, female: &str, neutral: &str| {
        let base = by_sex(sex, male, female, neutral);
        match n {
            0 => base,
            1 => format!("Groß{}", base.to_lowercase()),
            n => format!("{}groß{}", ur(n - 1), base.to_lowercase()),
        }
    };
    match (up, down) {
        (0, 0) => "dieselbe Person".to_string(),
        (0, 1) => by_sex(sex, "Sohn", "Tochter", "Kind"),
        (0, d) => format!("{}{}", ur(d - 2), if d > 2 { by_sex(sex, "enkel", "enkelin", "enkelkind") } else { by_sex(sex, "Enkel", "Enkelin", "Enkelkind") }),
        (u, 0) => great(u - 1, "Vater", "Mutter", "Elternteil"),
        (1, 1) => by_sex(sex, "Bruder", "Schwester", "Geschwister"),
        (u, 1) => great(u - 2, "Onkel", "Tante", "Onkel/Tante"),
        (1, d) => great(d - 2, "Neffe", "Nichte", "Neffe/Nichte"),
        (u, d) if u == d => format!("{} {}. Grades", by_sex(sex, "Cousin", "Cousine", "Cousin/Cousine"), u - 1),
        (u, d) if u > d => format!("{} {}. Grades", great(u - d - 1, "Onkel", "Tante", "Onkel/Tante"), d),
        (u, d) => format!("{} {}. Grades", great(d - u - 1, "Neffe", "Nichte", "Neffe/Nichte"), u),
    }
}

/// What the person at the end of the path is to the person at its start.
pub fn describe(tree: &Tree, path: &Path) -> String {
    let Some((_, last)) = path.steps.last() else { return "dieselbe Person".to_string() };
    let sex = tree.person(last).map(|p| p.sex).unwrap_or_default();
    let steps: Vec<Step> = path.steps.iter().map(|(s, _)| *s).collect();
    let ups = steps.iter().take_while(|s| **s == Step::Up).count();
    let downs = steps[ups..].iter().take_while(|s| **s == Step::Down).count();
    if ups + downs == steps.len() {
        let mut name = blood_name(ups, downs, sex);
        // Brother and sister with only one common parent.
        if ups == 1 && downs == 1 {
            let parents = |x: &str| (tree.father(x), tree.mother(x));
            let (a, b) = (parents(&path.start), parents(last));
            if !(a.0.is_some() && a.0 == b.0 && a.1.is_some() && a.1 == b.1) && (a.0.is_some() && a.1.is_some() || b.0.is_some() && b.1.is_some()) {
                name = format!("Halb{}", name.to_lowercase());
            }
        }
        return name;
    }
    match steps.as_slice() {
        [Step::Partner] => by_sex(sex, "Ehemann", "Ehefrau", "Partner"),
        [Step::Partner, Step::Up] => by_sex(sex, "Schwiegervater", "Schwiegermutter", "Schwiegerelternteil"),
        [Step::Down, Step::Partner] => by_sex(sex, "Schwiegersohn", "Schwiegertochter", "Schwiegerkind"),
        [Step::Up, Step::Partner] => by_sex(sex, "Stiefvater", "Stiefmutter", "Stiefelternteil"),
        [Step::Partner, Step::Down] => by_sex(sex, "Stiefsohn", "Stieftochter", "Stiefkind"),
        [Step::Partner, Step::Up, Step::Down] | [Step::Up, Step::Down, Step::Partner] => by_sex(sex, "Schwager", "Schwägerin", "Schwager/Schwägerin"),
        _ => {
            // No single word: name the way step by step.
            let mut parts = Vec::new();
            for (step, person) in &path.steps {
                let s = tree.person(person).map(|p| p.sex).unwrap_or_default();
                parts.push(match step {
                    Step::Up => by_sex(s, "Vater", "Mutter", "Elternteil"),
                    Step::Down => by_sex(s, "Sohn", "Tochter", "Kind"),
                    Step::Partner => by_sex(s, "Ehemann", "Ehefrau", "Partner"),
                });
            }
            parts.join(" → ")
        }
    }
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

    fn name(tree: &Tree, a: &str, b: &str) -> String {
        describe(tree, &find(tree, a, b).unwrap())
    }

    #[test]
    fn blood_relations() {
        let t = demo();
        assert_eq!(name(&t, "I3", "I1"), "Vater");
        assert_eq!(name(&t, "I1", "I3"), "Sohn");
        assert_eq!(name(&t, "I10", "I2"), "Großmutter");
        assert_eq!(name(&t, "I17", "I1"), "Urgroßvater");
        assert_eq!(name(&t, "I21", "I1"), "Ururgroßvater");
        assert_eq!(name(&t, "I1", "I21"), "Ururenkel");
        assert_eq!(name(&t, "I1", "I10"), "Enkel");
        assert_eq!(name(&t, "I3", "I4"), "Schwester");
        assert_eq!(name(&t, "I10", "I4"), "Tante");
        assert_eq!(name(&t, "I17", "I4"), "Großtante");
        assert_eq!(name(&t, "I4", "I10"), "Neffe");
        assert_eq!(name(&t, "I10", "I33"), "Cousin 1. Grades");
        assert_eq!(name(&t, "I17", "I33"), "Onkel 2. Grades");
        assert_eq!(name(&t, "I33", "I17"), "Neffe 2. Grades");
        assert_eq!(name(&t, "I1", "I1"), "dieselbe Person");
        let path = find(&t, "I10", "I33").unwrap();
        assert_eq!(path.steps.iter().map(|s| s.0).collect::<Vec<_>>(), vec![Step::Up, Step::Up, Step::Down, Step::Down]);
    }

    #[test]
    fn relations_by_marriage() {
        let t = demo();
        assert_eq!(name(&t, "I3", "I6"), "Ehefrau");
        assert_eq!(name(&t, "I6", "I1"), "Schwiegervater");
        assert_eq!(name(&t, "I1", "I6"), "Schwiegertochter");
        assert_eq!(name(&t, "I6", "I4"), "Schwägerin");
        assert_eq!(name(&t, "I10", "I32"), "Stiefmutter");
        // Katharina's father and Franz's father: no single word.
        assert_eq!(name(&t, "I8", "I1"), "Tochter → Ehemann → Vater");
        assert!(find(&t, "I1", "X").is_none());
    }
}
