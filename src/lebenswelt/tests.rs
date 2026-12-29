//! Tests of the Lebenswelt with the invented family of `assets/beispiel.ged`: Karl
//! Baumgartner (I10, 23 August 1850 – 11 November 1921), his parents Franz (I3) and
//! Katharina (I6), his wife Rosalia (I13, married 1876) and their children.

use super::*;
use crate::chart::Item;
use crate::store::Store;

fn import(bytes: &[u8]) -> Tree {
    let store = Store::open_in_memory().unwrap();
    let id = store.import("d", "D", bytes, "").unwrap().tree_id;
    store.load(id).unwrap()
}

fn demo() -> Tree {
    import(include_bytes!("../../assets/beispiel.ged"))
}

fn view(tree: &Tree, root: &str, when: When) -> View {
    build(tree, root, &Options { when, ..Options::default() }).unwrap()
}

/// The cross references of everybody who is shown, sorted.
fn shown(view: &View) -> Vec<&str> {
    let mut ids: Vec<&str> = view.people.iter().filter(|p| !p.ghost).map(|p| p.xref.as_str()).collect();
    ids.sort();
    ids
}

fn who<'a>(view: &'a View, xref: &str) -> &'a Person {
    view.person(xref).unwrap_or_else(|| panic!("{xref} fehlt"))
}

fn ages(view: &View, expected: &[(&str, u32, bool)]) {
    for (xref, age, approx) in expected {
        let p = who(view, xref);
        assert_eq!((p.age, p.approx, p.state), (Some(*age), *approx, State::Alive), "{xref}");
        assert_eq!(p.mark, format!("{}{age}", if *approx { "~" } else { "" }), "{xref}");
    }
}

fn paragraphs(view: &View) -> Vec<String> {
    view.narrative.iter().flat_map(|s| s.paragraphs.iter().chain(&s.items).map(Paragraph::text)).collect()
}

#[test]
fn karl_at_ten() {
    let tree = demo();
    let v = view(&tree, "I10", When::Age(10));
    assert_eq!(v.title, "Karl Baumgartner mit 10 Jahren (1860)");
    assert_eq!((v.year, v.age, v.when, v.given.as_str()), (1860, Some(10), When::Age(10), "Karl"));
    assert_eq!(v.now, "1860 · Karl 10 Jahre");
    assert_eq!(v.notice, None);
    // Parents, brother and sister, all four grandparents (Václav died that year), the aunt
    // with her husband and their son. Not the later wife (five years old, a stranger), not
    // uncle Anton and the father's first wife, who both died before Karl was born.
    assert_eq!(shown(&v), ["I1", "I10", "I11", "I12", "I2", "I3", "I33", "I4", "I6", "I7", "I8", "I9"]);
    // On 23 August 1860: Franz *4 JUL 1822, Katharina *14 APR 1826, Anna *9 JAN 1853,
    // Leopold *16 MAY 1857, Johann *12 MAR 1795, Theresia *ABT 1799, Barbora *EST 1802,
    // Maria *30 SEP 1825 (birthday still to come), Josef *BET 1818 AND 1820, Paul *1852.
    ages(&v, &[("I10", 10, false), ("I3", 38, false), ("I6", 34, false), ("I11", 7, false), ("I12", 3, false), ("I1", 65, false), ("I2", 61, true), ("I9", 58, true), ("I4", 34, false), ("I7", 42, true), ("I33", 8, true)]);
    let vaclav = who(&v, "I8");
    assert!(vaclav.dead);
    assert_eq!((vaclav.state, vaclav.mark.as_str(), vaclav.age_text.as_str()), (State::Dead, "†", "† 1860"));
    assert_eq!(v.summary, "Lebende Verwandte: 10 · älteste Person: Opa Johann (65) · jüngste Person: Bruder Leopold (3) · kürzlich verstorben: Opa Václav († 1860)");
    assert_eq!(who(&v, "I10").situation(), "in Wien, Österreich (Geburt 1850)");
}

#[test]
fn karl_at_thirty() {
    let tree = demo();
    let v = view(&tree, "I10", When::Age(30));
    assert_eq!(v.title, "Karl Baumgartner mit 30 Jahren (1880)");
    // New: the wife (married 1876), their first son and her parents. Not yet: the children
    // of 1881 and 1885, the sister-in-law of 1884.
    assert_eq!(shown(&v), ["I1", "I10", "I11", "I12", "I13", "I15", "I16", "I17", "I2", "I3", "I33", "I4", "I6", "I7", "I8", "I9"]);
    ages(&v, &[("I10", 30, false), ("I3", 58, false), ("I6", 54, false), ("I11", 27, false), ("I12", 23, false), ("I13", 24, false), ("I17", 1, false), ("I4", 54, false), ("I33", 28, true), ("I15", 55, true), ("I16", 50, true)]);

    // Roles, kinship words, rings and sides.
    let expected: [(&str, Role, &str, u8, bool); 15] = [
        ("I3", Role::Parent, "Vater", 1, false),
        ("I6", Role::Parent, "Mutter", 1, false),
        ("I11", Role::Sibling, "Schwester", 1, false),
        ("I12", Role::Sibling, "Bruder", 1, false),
        ("I13", Role::Spouse, "Ehefrau", 1, true),
        ("I17", Role::Child, "Sohn", 1, false),
        ("I1", Role::Grandparent, "Opa", 2, false),
        ("I2", Role::Grandparent, "Oma", 2, false),
        ("I8", Role::Grandparent, "Opa", 2, false),
        ("I9", Role::Grandparent, "Oma", 2, false),
        ("I4", Role::Aunt, "Tante", 2, false),
        ("I7", Role::AuntSpouse, "Onkel", 2, true),
        ("I33", Role::Cousin, "Cousin", 3, false),
        ("I15", Role::Inlaw, "Schwiegervater", 2, true),
        ("I16", Role::Inlaw, "Schwiegermutter", 2, true),
    ];
    for (xref, role, word, ring, by_marriage) in expected {
        let p = who(&v, xref);
        assert_eq!((p.role, p.relation.as_str(), p.ring, p.by_marriage), (role, word, ring, by_marriage), "{xref}");
    }
    let karl = who(&v, "I10");
    assert_eq!((karl.role, karl.ring, karl.focus, karl.relation.as_str()), (Role::Focus, 0, true, LABEL_FOCUS));
    assert_eq!((who(&v, "I1").side, who(&v, "I4").side, who(&v, "I8").side), (Some(0), Some(0), Some(1)));
    assert_eq!(who(&v, "I15").via.as_deref(), Some("I13"));

    // The dead: all four grandparents and the uncle.
    let mut dead: Vec<&str> = v.people.iter().filter(|p| p.dead).map(|p| p.xref.as_str()).collect();
    dead.sort();
    assert_eq!(dead, ["I1", "I2", "I7", "I8", "I9"]);
    // Johann: 12 March 1795 – 3 November 1862.
    let johann = who(&v, "I1");
    assert_eq!((johann.mark.as_str(), johann.sub.as_str(), johann.age_text.as_str(), johann.detail.as_str()), ("†", "† vor 18 J., mit 67", "† 1862", "vor 18 Jahren mit 67 gestorben"));
    assert_eq!(johann.place, "in Linz, Oberösterreich");
    assert!(!johann.can_switch && who(&v, "I3").can_switch);

    // The life situation.
    assert_eq!((karl.marital.as_str(), karl.children.as_str(), karl.occupation.as_str(), karl.place.as_str()), ("verheiratet mit Rosalia Nagy seit 1876", "1 Kind (1)", "Beruf: Buchhalter", "in Wien, Österreich (Heirat 1876)"));
    assert_eq!(who(&v, "I3").situation(), "verheiratet mit Katharina Dvořák seit 1848 · 3 Kinder (23–30) · Beruf: Tischler · in Wien, Österreich (Wohnort 1850)");
    assert_eq!(who(&v, "I4").marital, "verwitwet seit 1880 (Josef Steiner)");
    assert_eq!(who(&v, "I12").marital, "ledig");

    // The table.
    let groups: Vec<(&str, Vec<&str>)> = v.table.iter().map(|g| (g.title.as_str(), g.rows.iter().map(|r| r.xref.as_str()).collect())).collect();
    assert_eq!(
        groups,
        [
            ("Innerer Kreis", vec!["I10", "I3", "I6", "I11", "I12", "I13", "I17"]),
            ("Zweiter Kreis", vec!["I1", "I2", "I8", "I9", "I4", "I7"]),
            ("Äußerer Kreis", vec!["I33"]),
            ("Familie von Rosalia", vec!["I15", "I16"]),
        ]
    );
    assert_eq!(v.summary, "Lebende Verwandte: 10 · älteste Person: Vater Franz (58) · jüngste Person: Sohn Friedrich (1) · kürzlich verstorben: Onkel Josef († 1880), Oma Theresia († 1871)");
}

#[test]
fn partner_appears_a_year_before_the_wedding() {
    let tree = demo();
    // The wedding is on 3 June 1876. On Karl's 24th birthday (23 August 1874) Rosalia is
    // a stranger, on his 25th she is his fiancee and brings her parents along.
    let v = view(&tree, "I10", When::Age(24));
    assert!(!shown(&v).contains(&"I13") && !shown(&v).contains(&"I15"));
    assert_eq!(who(&v, "I10").marital, "ledig");
    assert!(paragraphs(&v)[0].ends_with("Von Beruf bin ich Buchhalter. Ich bin ledig."));

    let v = view(&tree, "I10", When::Age(25));
    let rosalia = who(&v, "I13");
    assert_eq!((rosalia.role, rosalia.relation.as_str(), rosalia.relation_long.as_str(), rosalia.by_marriage), (Role::Spouse, "Verlobte", "", true));
    assert_eq!(rosalia.marital, "verlobt mit Karl Baumgartner, Hochzeit 1876");
    assert_eq!((who(&v, "I15").relation.as_str(), who(&v, "I16").relation.as_str()), ("Rosalias Vater", "Rosalias Mutter"));
    assert!(paragraphs(&v)[0].ends_with("Ich bin mit Rosalia (19) verlobt, 1876 wollen wir heiraten."));
    // The wedding is not known yet: no year at the line, no event.
    let texts: Vec<&str> = v.scene.items.iter().filter_map(|i| if let Item::Text { text, .. } = i { Some(text.as_str()) } else { None }).collect();
    assert!(!texts.iter().any(|t| t.contains("1876")));
    assert!(v.timeline.events.iter().all(|e| e.xref.as_deref() != Some("F5")));

    let v = view(&tree, "I10", When::Age(26));
    assert_eq!((who(&v, "I13").relation.as_str(), who(&v, "I15").relation.as_str()), ("Ehefrau", "Schwiegervater"));
    assert_eq!(who(&v, "I13").this_year, ["Heirat in Wien, Österreich – 3. Juni 1876"]);

    // The long kinship name only where it says more than the short word.
    let v = view(&tree, "I10", When::Age(30));
    assert_eq!((who(&v, "I1").relation_long.as_str(), who(&v, "I33").relation_long.as_str(), who(&v, "I3").relation_long.as_str(), who(&v, "I7").relation_long.as_str()), ("Großvater", "Cousin 1. Grades", "", ""));
    assert_eq!(who(&v, "I1").tip(), "Johann Baumgartner – Großvater – † 1862 vor 18 Jahren mit 67 gestorben");
}

#[test]
fn karl_in_1900() {
    let tree = demo();
    let v = view(&tree, "I10", When::Year(1900));
    assert_eq!(v.title, "Karl Baumgartner im Jahr 1900");
    // The middle of the year: Karl's birthday (23 August) is still to come.
    assert_eq!((v.year, v.age, v.when), (1900, Some(49), When::Year(1900)));
    assert_eq!(v.now, "1900 · Karl 49 Jahre");
    // Both parents have died (1890 and 1899) and stay as formative people; the grandparents
    // (dead for 30 years and more), uncle Josef (dead for 20 years) and the father-in-law
    // (dead for 12 years) are gone. New: two more children and Leopold's divorced wife.
    assert_eq!(shown(&v), ["I10", "I11", "I12", "I13", "I14", "I16", "I17", "I18", "I19", "I3", "I33", "I4", "I6"]);
    ages(&v, &[("I10", 49, false), ("I11", 47, false), ("I12", 43, false), ("I13", 44, false), ("I14", 39, true), ("I16", 70, true), ("I17", 21, false), ("I18", 19, false), ("I19", 14, false), ("I4", 74, false), ("I33", 48, true)]);
    let (franz, katharina) = (who(&v, "I3"), who(&v, "I6"));
    assert_eq!((franz.dead, franz.sub.as_str()), (true, "† vor 10 J., mit 67"));
    assert_eq!((katharina.dead, katharina.sub.as_str()), (true, "† vor 1 J., mit 73"));
    assert_eq!((who(&v, "I14").role, who(&v, "I14").relation.as_str()), (Role::SiblingSpouse, "Schwägerin"));
    assert_eq!(who(&v, "I12").marital, "von Emilie Hofer geschieden seit 1890");
    assert_eq!(who(&v, "I10").children, "3 Kinder (14–21)");
}

#[test]
fn before_birth_and_after_death() {
    let tree = demo();
    let v = view(&tree, "I10", When::Year(1930));
    assert_eq!(v.notice.as_deref(), Some("Karl Baumgartner ist 1921 gestorben."));
    assert_eq!(v.now, "1930");
    let karl = who(&v, "I10");
    assert_eq!((karl.state, karl.mark.as_str(), karl.sub.as_str()), (State::Dead, "†", "† vor 9 J., mit 71"));
    // Who lives in 1930 is shown, and the dead of the closest family; the wife died in April.
    assert_eq!(shown(&v), ["I10", "I11", "I12", "I13", "I14", "I17", "I18", "I19", "I20", "I21", "I22", "I3", "I33", "I6"]);
    assert_eq!((who(&v, "I13").dead, who(&v, "I13").sub.as_str()), (true, "† dieses Jahr, mit 74"));
    ages(&v, &[("I21", 23, false), ("I22", 19, false), ("I17", 51, false)]);
    // The dead do not tell.
    assert_eq!(paragraphs(&v), ["Wir schreiben das Jahr 1930. Ich lebe nicht mehr, ich bin 1921 gestorben."]);
    // No age after the death.
    let death = v.timeline.events.iter().find(|e| e.xref.as_deref() == Some("I10")).unwrap();
    assert_eq!((death.date.as_str(), death.age.as_str(), death.title.as_str()), ("11. November 1921", "mit 71", "† Tod von Karl mit 71 Jahren"));
    assert!(v.timeline.events.iter().filter(|e| e.year > 1921).all(|e| e.age.is_empty()));

    let v = view(&tree, "I10", When::Year(1840));
    assert_eq!(v.notice.as_deref(), Some("Karl Baumgartner ist 1840 noch nicht geboren."));
    assert_eq!(who(&v, "I10").state, State::Unborn);
    assert_eq!(v.now, "1840");
    // The parents marry in 1848 only; the father and his parents are there.
    assert!(shown(&v).contains(&"I3") && !shown(&v).contains(&"I11"));
}

#[test]
fn nobody_from_the_future() {
    let tree = demo();
    let roots: Vec<String> = tree.records.iter().map(|r| r.node.xref.clone()).filter(|x| tree.person(x).is_some()).collect();
    assert_eq!(roots.len(), 33);
    for root in &roots {
        for year in (1790..=2030).step_by(8) {
            let v = view(&tree, root, When::Year(year));
            // (A person who is not shown can be a dot on which shown relatives hang.)
            for p in v.people.iter().filter(|p| !p.focus && !p.ghost) {
                assert_ne!(p.state, State::Unborn, "{root} {year}: {}", p.xref);
                if let Some(birth) = data::birth(&tree, &p.xref) {
                    assert!(birth.year <= year, "{root} {year}: {} ist erst {} geboren", p.xref, birth.year);
                }
            }
            for age in v.people.iter().filter(|p| !p.dead).filter_map(|p| p.age) {
                assert!(age <= 125, "{root} {year}");
            }
        }
        for age in [0, 10, 40, 80] {
            let v = view(&tree, root, When::Age(age));
            assert_eq!(v.age, Some(age), "{root}");
            for p in v.people.iter().filter(|p| !p.focus && !p.ghost) {
                assert!(data::birth(&tree, &p.xref).is_none_or(|b| b.year <= v.year), "{root} mit {age}: {}", p.xref);
            }
        }
    }
}

#[test]
fn narrative_of_karl_at_thirty() {
    let tree = demo();
    let v = view(&tree, "I10", When::Age(30));
    let titles: Vec<&str> = v.narrative.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles, ["Ich", "Eltern und Geschwister", "Großeltern und weitere Verwandte", "Die Familie von Rosalia", "Was in den letzten 10 Jahren in der Familie geschah", "Was in den letzten 10 Jahren in der Welt geschah"]);
    let text = |i: usize| -> Vec<String> { v.narrative[i].paragraphs.iter().map(Paragraph::text).collect() };
    assert_eq!(text(0), ["Wir schreiben das Jahr 1880. Ich bin Karl und 30 Jahre alt. Der letzte bekannte Ort in meinem Leben ist Wien, Österreich (Heirat 1876). Von Beruf bin ich Buchhalter. Seit 1876 bin ich mit Rosalia (24) verheiratet. Ich habe ein Kind: Friedrich (1)."]);
    assert_eq!(
        text(1),
        [
            "Mein Vater Franz ist 58 Jahre alt und von Beruf Tischler. Meine Mutter Katharina ist 54 Jahre alt. Meine Eltern sind seit 1848 verheiratet.",
            "Meine Geschwister: Schwester Anna (27) und Bruder Leopold (23). Anna: in Wien, Österreich (Geburt 1853). Leopold: ledig, in Wien, Österreich (Geburt 1857).",
        ]
    );
    // Johann died on 3 November 1862 (Karl was 12), Theresia on 21 January 1871 (20),
    // Václav before 1860 (9), Barbora in 1870 (19).
    assert_eq!(
        text(2),
        ["Meine Großeltern leben nicht mehr. Mein Opa Johann ist 1862 mit 67 Jahren gestorben, als ich 12 war. Meine Oma Theresia ist 1871 mit 72 Jahren gestorben, als ich 20 war. Mein Opa Václav ist 1860 mit 62 Jahren gestorben, als ich 9 war. Meine Oma Barbora ist 1870 mit 68 Jahren gestorben, als ich 19 war. Auf der Seite meines Vaters: Tante Maria (54), dazu Cousin Paul (28)."]
    );
    assert_eq!(text(3), ["Rosalias Eltern: István (55) und Erzsébet (50)."]);
    let family: Vec<String> = v.narrative[4].items.iter().map(Paragraph::text).collect();
    assert_eq!(
        family,
        [
            "1870 (ich war 19): Oma Barbora starb mit 68 Jahren.",
            "1870 (ich war 19): Militärdienst: Infanterieregiment Nr. 4.",
            "1871 (ich war 20): Oma Theresia starb mit 72 Jahren.",
            "1876 (ich war 25): Ich heiratete Rosalia.",
            "1878 (ich war 28): Sohn Friedrich kam zur Welt.",
            "1880 (ich war 29): Onkel Josef starb mit 62 Jahren.",
        ]
    );
    let world: Vec<String> = v.narrative[5].items.iter().map(Paragraph::text).collect();
    assert_eq!(world, ["1879 (ich war 28): Glühlampe – Thomas Edison entwickelt eine haltbare Glühlampe; elektrisches Licht verbreitet sich."]);
    // The names are links to the persons.
    let linked: Vec<(&str, &str)> = v.narrative[0].paragraphs[0].pieces.iter().filter_map(|p| Some((p.text.as_str(), p.xref.as_deref()?))).collect();
    assert_eq!(linked, [("Karl", "I10"), ("Rosalia", "I13"), ("Friedrich", "I17")]);
    for xref in v.narrative.iter().flat_map(|s| s.paragraphs.iter().chain(&s.items)).flat_map(|p| &p.pieces).filter_map(|p| p.xref.as_deref()) {
        assert!(v.person(xref).is_some(), "{xref}");
    }

    // A child tells less, and somebody with one living parent-in-law says so.
    let v = view(&tree, "I10", When::Age(10));
    assert_eq!(paragraphs(&v)[0], "Wir schreiben das Jahr 1860. Ich bin Karl und 10 Jahre alt. Geboren bin ich in Wien, Österreich.");
    assert!(paragraphs(&v).contains(&"Von meinen Großeltern leben noch Opa Johann (65), Oma Theresia (61) und Oma Barbora (58). Mein Opa Václav ist 1860 mit 62 Jahren gestorben, als ich 9 war. Auf der Seite meines Vaters: Tante Maria (34), dazu Cousin Paul (8).".to_string()));
    let v = view(&tree, "I3", When::Year(1860));
    assert!(paragraphs(&v).contains(&"Katharinas Mutter: Barbora (58). Mein Schwiegervater Václav ist 1860 mit 62 Jahren gestorben, als ich 37 war.".to_string()));
}

#[test]
fn timeline_stays_inside_the_window() {
    let tree = demo();
    for (root, when, window) in [("I10", When::Age(30), 10), ("I10", When::Age(30), 5), ("I17", When::Year(1920), 10), ("I21", When::Year(1950), 30), ("I10", When::Age(10), 20)] {
        let v = build(&tree, root, &Options { when, window, ..Options::default() }).unwrap();
        assert_eq!((v.timeline.from, v.timeline.to), (v.year - window as i32, v.year));
        assert!(!v.timeline.events.is_empty());
        for e in &v.timeline.events {
            assert!(e.year >= v.timeline.from && e.year <= v.year, "{}: {}", e.year, e.title);
            assert_eq!(e.family, e.category == Category::Family);
            assert_eq!(e.family, e.regions.is_empty());
            assert!(e.family || e.xref.is_none());
            assert!((1..=2).contains(&e.weight));
        }
        // Newest first; what happens later in the year stands above the line of the day.
        assert!(v.timeline.events.windows(2).all(|w| w[0].year >= w[1].year));
        let today = v.timeline.today_index();
        assert!(v.timeline.events[..today].iter().all(|e| e.tense == Tense::Later && e.year == v.year));
        assert!(v.timeline.events[today..].iter().all(|e| e.tense == Tense::Past));
    }

    // Karl at 30 (23 August 1880), ten years back.
    let v = view(&tree, "I10", When::Age(30));
    let world: Vec<(&str, &str)> = v.timeline.events.iter().filter(|e| !e.family).map(|e| (e.date.as_str(), e.title.as_str())).collect();
    assert_eq!(
        world,
        [
            ("1879", "Glühlampe"),
            ("10. März 1876", "Telefon"),
            ("9. Mai 1873", "Wiener Börsenkrach"),
            ("1. Mai 1873", "Weltausstellung in Wien"),
            ("18. Januar 1871", "Deutsches Kaiserreich"),
            ("19. Juli 1870", "Deutsch-Französischer Krieg"),
        ]
    );
    let wedding = v.timeline.events.iter().find(|e| e.xref.as_deref() == Some("F5")).unwrap();
    assert_eq!((wedding.date.as_str(), wedding.age.as_str(), wedding.title.as_str(), wedding.text.as_str()), ("3. Juni 1876", "mit 25", "∞ Hochzeit von Karl und Ehefrau Rosalia", "in Wien, Österreich"));
    assert_eq!(wedding.date_line(&v.given), "3. Juni 1876 · Karl mit 25");
    // Filtering as on the page: family events do not depend on the regions.
    assert!(wedding.shown(&[Category::Family], &[]) && !wedding.shown(&[Category::War], &Region::ALL));
    let war = v.timeline.events.iter().find(|e| e.title == "Deutsch-Französischer Krieg").unwrap();
    assert_eq!((war.category, war.tense), (Category::War, Tense::Past));
    assert!(war.shown(&Category::ALL, &war.regions) && !war.shown(&Category::ALL, &[]) && !war.shown(&[Category::Family], &Region::ALL));

    // Friedrich in the middle of 1920: the constitution of 1 October is still to come. It
    // is shown as "later this year" and is not part of what he tells.
    let v = view(&tree, "I17", When::Year(1920));
    let later: Vec<&str> = v.timeline.events.iter().filter(|e| e.tense == Tense::Later).map(|e| e.title.as_str()).collect();
    assert_eq!(later, ["Bundesverfassung"]);
    assert_eq!(v.timeline.events[0].date_line(&v.given), "1. Oktober 1920 · später in diesem Jahr");
    assert_eq!(v.timeline.today_index(), 1);
    assert!(paragraphs(&v).iter().all(|p| !p.contains("Bundesverfassung")));
    assert!(paragraphs(&v).iter().any(|p| p.starts_with("1918 (ich war 40): Ende des Ersten Weltkriegs")));
}

#[test]
fn all_world_events_are_there() {
    assert_eq!(events::EVENTS.len(), 169);
    for (date, title, text, category, regions, weight) in events::EVENTS {
        assert!(matches!(date.len(), 4 | 7 | 10), "{date}");
        assert!(!title.is_empty() && !text.is_empty());
        assert!(Category::from_key(category).is_some_and(|c| c != Category::Family), "{category}");
        assert!(!regions.is_empty() && regions.split(',').all(|r| Region::from_key(r).is_some()), "{regions}");
        assert!((1..=2).contains(weight));
    }
    assert_eq!(Category::ALL.map(Category::label), ["Familie", "Politik", "Krieg", "Wissenschaft und Technik", "Gesellschaft und Kultur", "Katastrophen und Seuchen"]);
    assert_eq!(Region::ALL.map(Region::label), ["Welt", "Europa", "Österreich", "Böhmen und Mähren", "Deutschland"]);
}

#[test]
fn year_and_age_agree() {
    let tree = demo();
    // Anna (*9 January 1853) at 27 and in 1880: the same year, the same age.
    let (by_age, by_year) = (view(&tree, "I11", When::Age(27)), view(&tree, "I11", When::Year(1880)));
    assert_eq!((by_age.year, by_age.age), (1880, Some(27)));
    assert_eq!((by_year.year, by_year.age), (1880, Some(27)));
    assert_eq!(shown(&by_age), shown(&by_year));
    assert_eq!(by_age.title, "Anna Baumgartner mit 27 Jahren (1880)");
    assert_eq!(by_year.title, "Anna Baumgartner im Jahr 1880");

    // Karl (*23 August 1850) at 30 is the birthday in 1880; the year 1880 is the 1st of
    // July, when he is still 29. The same people are there, nobody is older than on the
    // birthday.
    let (by_age, by_year) = (view(&tree, "I10", When::Age(30)), view(&tree, "I10", When::Year(1880)));
    assert_eq!((by_age.year, by_year.year, by_age.age, by_year.age), (1880, 1880, Some(30), Some(29)));
    assert_eq!(shown(&by_age), shown(&by_year));
    for p in &by_age.people {
        let other = who(&by_year, &p.xref);
        assert_eq!((p.role, p.ring, p.dead), (other.role, other.ring, other.dead), "{}", p.xref);
        if let (Some(a), Some(b)) = (p.age, other.age) {
            assert!(b == a || b + 1 == a, "{}: {a} / {b}", p.xref);
        }
    }
    // Born on the 31st: the age is the chosen one (the original shortens the day to the 28th).
    let tree = import(b"0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Eva /Muster/\n1 SEX F\n1 BIRT\n2 DATE 31 JAN 1900\n0 @I2@ INDI\n1 NAME Ida /Muster/\n1 SEX F\n1 BIRT\n2 DATE 29 FEB 1904\n0 TRLR\n");
    assert_eq!(view(&tree, "I1", When::Age(20)).age, Some(20));
    assert_eq!(view(&tree, "I2", When::Age(7)).age, Some(7));
    assert_eq!(view(&tree, "I2", When::Age(8)).age, Some(8));
}

#[test]
fn steps_and_options() {
    let tree = demo();
    let options = Options::default();
    assert_eq!((options.when, options.window, options.show_dead, options.show_spouses), (When::Age(10), 10, true, true));
    assert!(WINDOWS.contains(&options.window));
    let v = build(&tree, "I10", &options).unwrap();
    let steps: Vec<(i32, &str, bool, When)> = v.steps.iter().map(|s| (s.delta, s.label.as_str(), s.possible, s.when)).collect();
    assert_eq!(steps, [(-10, "-10", true, When::Age(0)), (-1, "-1", true, When::Age(9)), (1, "+1", true, When::Age(11)), (10, "+10", true, When::Age(20))]);
    let v = view(&tree, "I10", When::Age(5));
    assert_eq!(v.steps.iter().map(|s| s.possible).collect::<Vec<_>>(), [false, true, true, true]);
    let v = view(&tree, "I10", When::Age(MAX_AGE));
    assert_eq!(v.steps.iter().map(|s| s.possible).collect::<Vec<_>>(), [true, true, false, false]);
    // More than the highest age is the highest age.
    assert_eq!(view(&tree, "I10", When::Age(500)).age, Some(MAX_AGE));
    let v = view(&tree, "I10", When::Year(1900));
    assert_eq!(v.steps.iter().map(|s| s.when).collect::<Vec<_>>(), [When::Year(1890), When::Year(1899), When::Year(1901), When::Year(1910)]);
    assert_eq!(window_label(20), "letzte 20 Jahre");
    assert_eq!(view_from("Anna"), "Aus der Sicht von Anna");
}

#[test]
fn errors_are_german() {
    let tree = demo();
    assert_eq!(build(&tree, "X99", &Options::default()).unwrap_err(), "Die Person „X99“ gibt es in diesem Baum nicht.");
    // A family is not a person.
    assert_eq!(build(&tree, "F2", &Options::default()).unwrap_err(), "Die Person „F2“ gibt es in diesem Baum nicht.");
    assert_eq!(build(&tree, "I10", &Options { when: When::Year(0), ..Options::default() }).unwrap_err(), "0 ist kein Jahr, das gezeigt werden kann.");
    assert!(build(&tree, "I10", &Options { when: When::Year(123_456), ..Options::default() }).is_err());
}

#[test]
fn without_birth_date() {
    // Nothing is known: like the original, the current year is shown instead of an age,
    // and the person has no age.
    let tree = import(b"0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Anna /Test/\n1 SEX F\n0 TRLR\n");
    let v = view(&tree, "I1", When::Age(10));
    let (_, (this_year, _, _)) = crate::date::today();
    assert_eq!((v.year, v.age, v.when), (this_year, None, When::Year(this_year)));
    assert_eq!(v.title, format!("Anna Test im Jahr {this_year}"));
    assert_eq!(v.now, this_year.to_string());
    assert_eq!(v.notice, None);
    assert_eq!(shown(&v), ["I1"]);
    let anna = who(&v, "I1");
    assert_eq!((anna.state, anna.age, anna.age_text.as_str(), anna.mark.as_str()), (State::Unknown, None, "Lebensdaten unbekannt", "?"));
    assert_eq!(v.steps[0].when, When::Year(this_year - 10));
    assert_eq!(view(&tree, "I1", When::Year(1900)).year, 1900);

    // No birth date, but a wife (*1850), a wedding (1875) and a child (*1880): the year
    // of birth is estimated as webtrees does. Limits: 45 years before the wedding at the
    // earliest (1830), 15 years before it at the latest (1860); the middle is 1845.
    let tree = import(
        b"0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Otto /Test/\n1 SEX M\n1 FAMS @F1@\n0 @I2@ INDI\n1 NAME Ida /Test/\n1 SEX F\n1 BIRT\n2 DATE 1 JAN 1850\n1 FAMS @F1@\n\
0 @I3@ INDI\n1 NAME Max /Test/\n1 SEX M\n1 BIRT\n2 DATE 1 JAN 1880\n1 FAMC @F1@\n0 @F1@ FAM\n1 HUSB @I1@\n1 WIFE @I2@\n1 CHIL @I3@\n1 MARR\n2 DATE 1 JAN 1875\n0 TRLR\n",
    );
    let v = view(&tree, "I1", When::Age(40));
    // The middle of the year 1885.
    assert_eq!((v.year, v.age, v.when), (1885, Some(40), When::Age(40)));
    assert_eq!(v.title, "Otto Test mit 40 Jahren (1885)");
    let otto = who(&v, "I1");
    assert_eq!((otto.state, otto.approx, otto.mark.as_str(), otto.age_text.as_str()), (State::Alive, true, "~40", "ca. 40 Jahre"));
    assert_eq!(shown(&v), ["I1", "I2", "I3"]);
    ages(&v, &[("I2", 35, false), ("I3", 5, false)]);
}

/// The circles of the persons: (xref, x, y, radius, dashed).
fn circles(view: &View) -> Vec<(String, f32, f32, f32, bool)> {
    view.scene
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Circle { cx, cy, r, dash, link: Some(link), .. } => Some((link.clone(), *cx, *cy, *r, dash.is_some())),
            _ => None,
        })
        .collect()
}

#[test]
fn diagram_follows_the_layout_rules() {
    let tree = demo();
    let v = view(&tree, "I10", When::Age(30));
    let circles = circles(&v);
    // Everybody has exactly one circle with the cross reference as link.
    let mut linked: Vec<&str> = circles.iter().map(|c| c.0.as_str()).collect();
    linked.sort();
    let mut everybody: Vec<&str> = v.people.iter().map(|p| p.xref.as_str()).collect();
    everybody.sort();
    assert_eq!(linked, everybody);
    assert_eq!(v.people[0].xref, "I10");
    assert_eq!(v.scene.title, v.title);

    let at = |xref: &str| circles.iter().find(|c| c.0 == xref).unwrap();
    let (_, cx, cy, focus_radius, _) = *at("I10");
    assert_eq!(focus_radius, 38.0);
    let polar = |xref: &str| {
        let (_, x, y, ..) = *at(xref);
        let (dx, dy) = ((x - cx) as f64, (y - cy) as f64);
        (dx.hypot(dy), dx.atan2(-dy).to_degrees().rem_euclid(360.0))
    };
    // Rings: the closest family on the first ring (160), each step outwards 125 more.
    for (xref, radius) in [("I3", 160.0), ("I6", 160.0), ("I11", 160.0), ("I12", 160.0), ("I13", 160.0), ("I17", 160.0), ("I1", 285.0), ("I2", 285.0), ("I8", 285.0), ("I9", 285.0), ("I4", 285.0), ("I7", 285.0), ("I15", 285.0), ("I16", 285.0), ("I33", 410.0)] {
        assert!((polar(xref).0 - radius).abs() < 0.5, "{xref}: {}", polar(xref).0);
        assert_eq!(at(xref).3, 21.0);
    }
    // Clockwise from the top: the mother's side on the right above, the partner on the
    // right below, the children at the bottom, brother and sister on the left below, the
    // father's side on the left above.
    let angle = |xref: &str| polar(xref).1;
    assert!((0.0..90.0).contains(&angle("I6")), "Mutter {}", angle("I6"));
    assert!((90.0..150.0).contains(&angle("I13")), "Ehefrau {}", angle("I13"));
    assert!((150.0..210.0).contains(&angle("I17")), "Sohn {}", angle("I17"));
    assert!((200.0..270.0).contains(&angle("I11")) && (200.0..270.0).contains(&angle("I12")));
    assert!((270.0..360.0).contains(&angle("I3")), "Vater {}", angle("I3"));
    for (xref, range) in [("I8", 0.0..90.0), ("I9", 0.0..90.0), ("I15", 90.0..180.0), ("I16", 90.0..180.0), ("I4", 250.0..360.0), ("I33", 250.0..360.0)] {
        assert!(range.contains(&angle(xref)), "{xref}: {}", angle(xref));
    }
    // The paternal grandparents stand above the father, at the top.
    assert!(angle("I1") > 300.0 || angle("I1") < 30.0);

    // Dashed: the dead and those related by marriage. Solid: living blood relatives.
    for p in &v.people {
        assert_eq!(at(&p.xref).4, !p.focus && (p.dead || p.by_marriage), "{}", p.xref);
    }

    // Couples stand next to each other on their ring: nobody between them.
    for (a, b) in [("I1", "I2"), ("I8", "I9"), ("I4", "I7"), ("I15", "I16")] {
        let (low, high) = (angle(a).min(angle(b)), angle(a).max(angle(b)));
        let wraps = high - low > 180.0;
        let between = circles.iter().filter(|c| c.0 != a && c.0 != b && (polar(&c.0).0 - polar(a).0).abs() < 1.0).filter(|c| {
            let t = angle(&c.0);
            if wraps { t > high || t < low } else { t > low && t < high }
        });
        assert_eq!(between.count(), 0, "{a} {b}");
        let gap = if wraps { 360.0 - high + low } else { high - low };
        assert!(gap < 40.0, "{a} {b}: {gap}");
    }
    // The marriage years stand at the couple lines.
    let texts: Vec<&str> = v.scene.items.iter().filter_map(|i| if let Item::Text { text, .. } = i { Some(text.as_str()) } else { None }).collect();
    for label in ["∞ 1876", "∞ 1820", "∞ 1824", "∞ 1849", "Karl", "Rosalia", "Ehefrau", "† vor 18 J., mit 67", "~28", "30"] {
        assert!(texts.contains(&label), "{label}");
    }
    assert!(!texts.iter().any(|t| t.contains("1848")), "the parents are no couple unit: no year");
}

/// No circle on another circle, no text on a circle or on another text.
fn assert_no_overlaps(view: &View, what: &str) {
    let circles = circles(view);
    for (i, a) in circles.iter().enumerate() {
        for b in &circles[i + 1..] {
            let distance = (a.1 - b.1).hypot(a.2 - b.2);
            assert!(distance >= a.3 + b.3 + 2.0, "{what}: {} und {} überlappen ({distance})", a.0, b.0);
        }
    }
    let boxes: Vec<(&str, [f32; 4])> = view
        .scene
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Text { x, y, text, size, bold, .. } => {
                let half = crate::chart::text_width(text, *size, *bold) / 2.0;
                Some((text.as_str(), [x - half, y - size * 0.45, x + half, y + size * 0.45]))
            }
            _ => None,
        })
        .collect();
    for (text, b) in &boxes {
        for c in &circles {
            // The age stands in its own circle.
            let inside = (b[0] + b[2]) / 2.0 > c.1 - c.3 && (b[0] + b[2]) / 2.0 < c.1 + c.3 && (b[1] + b[3]) / 2.0 > c.2 - c.3 && (b[1] + b[3]) / 2.0 < c.2 + c.3;
            if inside {
                continue;
            }
            let (dx, dy) = (c.1 - c.1.clamp(b[0], b[2]), c.2 - c.2.clamp(b[1], b[3]));
            assert!(dx.hypot(dy) >= c.3, "{what}: „{text}“ liegt auf dem Kreis von {}", c.0);
        }
    }
    for (i, (ta, a)) in boxes.iter().enumerate() {
        for (tb, b) in &boxes[i + 1..] {
            assert!(a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1], "{what}: „{ta}“ und „{tb}“ überlappen");
        }
    }
    // Everything lies inside the picture.
    for c in &circles {
        assert!(c.1 - c.3 >= 0.0 && c.2 - c.3 >= 0.0 && c.1 + c.3 <= view.scene.width && c.2 + c.3 <= view.scene.height, "{what}: {}", c.0);
    }
}

#[test]
fn diagram_has_no_overlaps() {
    let tree = demo();
    let roots: Vec<String> = tree.records.iter().map(|r| r.node.xref.clone()).filter(|x| tree.person(x).is_some()).collect();
    let mut checked = 0;
    for root in &roots {
        for age in [5, 30, 60] {
            let v = view(&tree, root, When::Age(age));
            assert_no_overlaps(&v, &format!("{root} mit {age}"));
            checked += 1;
        }
    }
    assert_eq!(checked, 99);
}

#[test]
fn toggles_hide_in_diagram_and_table() {
    let tree = demo();
    let all = view(&tree, "I10", When::Age(30));
    let v = build(&tree, "I10", &Options { when: When::Age(30), show_dead: false, ..Options::default() }).unwrap();
    // The dead become small dots (still linked) and leave the table; the rest stays.
    let hidden: Vec<&str> = v.people.iter().filter(|p| p.hidden).map(|p| p.xref.as_str()).collect();
    assert_eq!(hidden.len(), 5);
    assert!(v.people.iter().all(|p| p.hidden == p.dead));
    for c in circles(&v) {
        assert_eq!(c.3 < 10.0, hidden.contains(&c.0.as_str()), "{}", c.0);
    }
    assert_eq!(circles(&v).len(), circles(&all).len());
    let rows = |v: &View| -> Vec<String> { v.table.iter().flat_map(|g| g.rows.iter().map(|r| r.xref.clone())).collect() };
    assert_eq!(rows(&all).len(), 16);
    assert_eq!(rows(&v).len(), 11);
    assert!(rows(&v).iter().all(|x| !hidden.contains(&x.as_str())));
    let texts = |v: &View| -> Vec<String> { v.scene.items.iter().filter_map(|i| if let Item::Text { text, .. } = i { Some(text.clone()) } else { None }).collect() };
    assert!(texts(&all).contains(&"∞ 1820".to_string()) && !texts(&v).contains(&"∞ 1820".to_string()));
    assert!(!texts(&v).contains(&"Johann".to_string()) && texts(&v).contains(&"∞ 1876".to_string()));
    // Narrative, summary and timeline do not change.
    assert_eq!(paragraphs(&v), paragraphs(&all));
    assert_eq!(v.summary, all.summary);

    let v = build(&tree, "I10", &Options { when: When::Age(30), show_spouses: false, ..Options::default() }).unwrap();
    let mut hidden: Vec<&str> = v.people.iter().filter(|p| p.hidden).map(|p| p.xref.as_str()).collect();
    hidden.sort();
    assert_eq!(hidden, ["I13", "I15", "I16", "I7"]);
    assert!(!texts(&v).contains(&"∞ 1876".to_string()) && texts(&v).contains(&"∞ 1820".to_string()));
    // A group without rows disappears.
    assert_eq!(v.table.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(), ["Innerer Kreis", "Zweiter Kreis", "Äußerer Kreis"]);
    assert_eq!((LABEL_TOGGLES, LABEL_SHOW_DEAD, LABEL_SHOW_SPOUSES), ("Im Diagramm zeigen", "Verstorbene", "Angeheiratete"));
}

/// The private family file of the author, if it is there: only technical properties are
/// checked, nothing of it is printed or written.
#[test]
fn real_data_is_robust() {
    let Some(path) = crate::testdata::real_files().into_iter().next() else { return };
    let Ok(bytes) = std::fs::read(path) else { return };
    let store = Store::open_in_memory().unwrap();
    let Ok(report) = store.import("r", "R", &bytes, "") else { panic!("Import fehlgeschlagen") };
    let tree = store.load(report.tree_id).unwrap();
    let persons: Vec<&str> = tree.records.iter().map(|r| r.node.xref.as_str()).filter(|x| tree.person(x).is_some()).collect();
    if persons.is_empty() {
        return;
    }
    let step = (persons.len() / 40).max(1);
    let mut built = 0;
    for (index, root) in persons.iter().enumerate().step_by(step) {
        for age in [0, 10, 40, 80] {
            // No names in the messages: only the position in the file.
            match build(&tree, root, &Options { when: When::Age(age), ..Options::default() }) {
                Ok(v) => {
                    built += 1;
                    assert!(v.people.first().is_some_and(|p| p.focus), "Person {index} mit {age}: Mitte fehlt");
                    assert!(!v.title.is_empty() && !v.summary.is_empty() && v.steps.len() == 4, "Person {index} mit {age}");
                    for (n, p) in v.people.iter().enumerate().skip(1).filter(|(_, p)| !p.ghost) {
                        assert!(p.state != State::Unborn, "Person {index} mit {age}: Nr. {n} ist noch nicht geboren");
                        assert!(data::birth(&tree, &p.xref).is_none_or(|b| b.year <= v.year), "Person {index} mit {age}: Nr. {n} wird erst später geboren");
                    }
                    let links = v.scene.items.iter().filter(|i| matches!(i, Item::Circle { link: Some(_), .. })).count();
                    assert_eq!(links, v.people.len(), "Person {index} mit {age}: Kreise");
                    assert!(v.scene.width.is_finite() && v.scene.height.is_finite() && v.scene.width > 0.0, "Person {index} mit {age}: Bild");
                    assert!(v.scene.items.iter().all(|i| match i {
                        Item::Circle { cx, cy, .. } => cx.is_finite() && cy.is_finite(),
                        Item::Text { x, y, .. } => x.is_finite() && y.is_finite(),
                        _ => true,
                    }));
                    assert!(v.timeline.events.iter().all(|e| e.year <= v.year && e.year >= v.timeline.from), "Person {index} mit {age}: Ereignisse");
                }
                Err(message) => assert!(message.ends_with("ist kein Jahr, das gezeigt werden kann."), "Person {index} mit {age}: unerwarteter Fehler"),
            }
        }
    }
    assert!(built > 0);
    // Only numbers: how much was checked.
    eprintln!("real_data_is_robust: {built} Ansichten aus {} Personen gebaut", persons.len().div_ceil(step));
}

/// With `TREECRAFT_TEST_OUT` set, the picture and the texts are written there to look at.
#[test]
fn writes_demo_output() {
    let tree = demo();
    let v = view(&tree, "I10", When::Age(30));
    assert!(v.text().starts_with("Karl Baumgartner mit 30 Jahren (1880)\n\nLebende Verwandte: 10"));
    assert!(v.text().contains("\n- Stichtag: 1880 · Karl 30 Jahre\n"));
    let png = crate::render::png(&v.scene, 2.0).unwrap();
    assert!(png.starts_with(b"\x89PNG"));
    if let Some(dir) = std::env::var_os("TREECRAFT_TEST_OUT").map(std::path::PathBuf::from) {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("lebenswelt.png"), png).unwrap();
        std::fs::write(dir.join("lebenswelt.txt"), v.text()).unwrap();
        // More cases of the invented family.
        for (name, root, when) in [("alter10", "I10", When::Age(10)), ("jahr1900", "I10", When::Year(1900)), ("jahr1930", "I10", When::Year(1930)), ("friedrich1920", "I17", When::Year(1920)), ("walter1950", "I21", When::Year(1950)), ("franz1860", "I3", When::Year(1860))] {
            let v = view(&tree, root, when);
            std::fs::write(dir.join(format!("lebenswelt-{name}.png")), crate::render::png(&v.scene, 2.0).unwrap()).unwrap();
            std::fs::write(dir.join(format!("lebenswelt-{name}.txt")), v.text()).unwrap();
        }
    }
}

#[test]
fn every_language_says_my_father_its_own_way() {
    use crate::i18n::{Lang, set_lang_here};
    let store = crate::store::Store::open_in_memory().unwrap();
    let id = store.import("t", "T", crate::ui::DEMO_GEDCOM, "").unwrap().tree_id;
    let tree = store.load(id).unwrap();
    for (lang, sentence) in [(Lang::De, "Mein Vater Franz"), (Lang::En, "My father Franz"), (Lang::Fr, "Mon père Franz"), (Lang::Es, "Mi padre Franz"), (Lang::It, "Mio padre Franz"), (Lang::Ro, "Tatăl meu Franz")] {
        set_lang_here(Some(lang));
        let text = build(&tree, "I10", &Options { when: When::Year(1860), ..Options::default() }).unwrap().text();
        assert!(text.contains(sentence), "{lang:?}: {text}");
    }
    set_lang_here(None);
}
