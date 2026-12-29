//! Every chart and every report on nasty, invented trees: loops, thousands of relatives,
//! endless and empty names, impossible dates, places at the poles. Nothing may panic, hang,
//! leave the sheet, write a number that is none or an SVG that no program can read.
//!
//! The table of trees is `trees()`, the drawings are made in `drawings()`; each pair is one
//! check. The really large trees are in `huge_trees_end` (run with `--ignored`).
//!
//! With `TREECRAFT_TEST_OUT=/folder` the drawings are also written as PNG for looking at them.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::time::{Duration, Instant};

use svg2pdf::usvg;
use treecraft::chart::{self, Item, Scene};
use treecraft::encoding::Encoding;
use treecraft::gedcom::{Eol, parse_record, split_records};
use treecraft::model::{Record, Tree, TreeInfo};
use treecraft::places::Locations;
use treecraft::store::Location;
use treecraft::{geomap, kupferstich, lebenswelt, oldmap, relation, render};

// ----- invented trees -----

/// Writes GEDCOM; the links back from the persons to the families come by themselves.
#[derive(Default)]
struct Ged {
    persons: Vec<(String, String)>,
    families: String,
    links: BTreeMap<String, String>,
}

impl Ged {
    fn person(&mut self, id: &str, name: &str, sex: &str, lines: &str) -> &mut Ged {
        let mut text = format!("0 @{id}@ INDI\n");
        if !name.is_empty() {
            let _ = writeln!(text, "1 NAME {name}");
        }
        if !sex.is_empty() {
            let _ = writeln!(text, "1 SEX {sex}");
        }
        text.push_str(lines);
        self.persons.push((id.to_string(), text));
        self
    }

    fn family(&mut self, id: &str, husband: &str, wife: &str, children: &[&str], lines: &str) -> &mut Ged {
        let _ = writeln!(self.families, "0 @{id}@ FAM");
        for (tag, who) in [("HUSB", husband), ("WIFE", wife)] {
            if !who.is_empty() {
                let _ = writeln!(self.families, "1 {tag} @{who}@");
                let _ = writeln!(self.links.entry(who.to_string()).or_default(), "1 FAMS @{id}@");
            }
        }
        for child in children {
            let _ = writeln!(self.families, "1 CHIL @{child}@");
            let _ = writeln!(self.links.entry(child.to_string()).or_default(), "1 FAMC @{id}@");
        }
        self.families.push_str(lines);
        self
    }

    fn text(&self) -> String {
        let mut out = String::from("0 HEAD\n1 CHAR UTF-8\n");
        for (id, text) in &self.persons {
            out.push_str(text);
            out.push_str(self.links.get(id).map(String::as_str).unwrap_or(""));
        }
        out.push_str(&self.families);
        out.push_str("0 TRLR\n");
        out
    }

    fn tree(&self) -> Tree {
        tree_from(&self.text())
    }
}

/// The tree as the program holds it in memory (without the way through the database).
fn tree_from(text: &str) -> Tree {
    let info = TreeInfo { id: 1, name: "t".into(), title: "Erfundene <Familie> & Co.".into(), created: String::new(), source_file: String::new(), encoding: Encoding::Utf8, bom: false, eol: Eol::Lf, media_dir: String::new() };
    let records = split_records(text).into_iter().enumerate().map(|(i, r)| Record::new(i as i64 + 1, i as i64, parse_record(r))).collect();
    Tree::new(info, records)
}

fn born(date: &str) -> String {
    format!("1 BIRT\n2 DATE {date}\n")
}

fn at(tag: &str, date: &str, place: &str, lat: &str, lon: &str) -> String {
    let place = if place.is_empty() { "2 PLAC\n".to_string() } else { format!("2 PLAC {place}\n") };
    let date = if date.is_empty() { String::new() } else { format!("2 DATE {date}\n") };
    let map = if lat.is_empty() && lon.is_empty() { String::new() } else { format!("3 MAP\n4 LATI {lat}\n4 LONG {lon}\n") };
    format!("1 {tag}\n{date}{place}{map}")
}

/// All ancestors of I1 over so many generations: the parents of In are I2n and I2n+1.
fn full_ancestors(generations: u32) -> Ged {
    let mut ged = Ged::default();
    let count = (1u32 << generations) - 1;
    for n in 1..=count {
        let year = 2000 - 27 * (31 - n.leading_zeros() as i32) - (n % 9) as i32;
        let life = format!("{}{}", at("BIRT", &format!("{} MAR {year}", n % 28 + 1), "Linz, Oberösterreich, Österreich", "N48.3", "E14.29"), at("DEAT", &format!("{}", year + 40 + (n % 50) as i32), "Wien, Österreich", "N48.2", "E16.37"));
        ged.person(&format!("I{n}"), &format!("Maximilian{n} /Baumgartner{}/", n % 13), if n % 2 == 0 { "M" } else { "F" }, &life);
    }
    for n in 1..=count / 2 {
        ged.family(&format!("F{n}"), &format!("I{}", 2 * n), &format!("I{}", 2 * n + 1), &[&format!("I{n}")], "1 MARR\n2 DATE 1900\n");
    }
    ged
}

/// Descendants of I1: `children` for everybody over `generations` generations.
fn full_descendants(children: usize, generations: u32) -> Ged {
    let mut ged = Ged::default();
    ged.person("I1", "Adam /Weit/", "M", &born("1700"));
    let mut level = vec!["I1".to_string()];
    let mut next = 2;
    for generation in 1..generations {
        let mut below = Vec::new();
        for parent in &level {
            let ids: Vec<String> = (0..children).map(|i| format!("I{}", next + i)).collect();
            next += children;
            for id in &ids {
                ged.person(id, &format!("Kind {id} /Weit/"), "M", &born(&format!("{}", 1700 + 25 * generation)));
            }
            ged.family(&format!("F{parent}"), parent, "", &ids.iter().map(String::as_str).collect::<Vec<_>>(), "");
            below.extend(ids);
        }
        level = below;
    }
    ged
}

/// One child in every generation, from C1 (the youngest) up to the oldest.
fn chain(length: usize) -> Ged {
    let mut ged = Ged::default();
    for n in 1..=length {
        ged.person(&format!("C{n}"), &format!("Glied{n} /Kette/"), "M", &if n < 60 { born(&format!("{}", 2000 - 30 * n as i32).replace('-', "")) } else { String::new() });
    }
    for n in 1..length {
        ged.family(&format!("F{n}"), &format!("C{}", n + 1), "", &[&format!("C{n}")], "");
    }
    ged
}

struct Case {
    name: &'static str,
    tree: Tree,
    /// The persons the charts start from.
    roots: Vec<&'static str>,
}

/// A nuclear family with grandparents whose names all look like this.
fn named(name: &str) -> Tree {
    let mut ged = Ged::default();
    let life = format!("{}{}", born("12 MAR 1850"), at("DEAT", "3 APR 1920", name.trim_matches('/'), "N48.3", "E14.3"));
    for (id, sex) in [("I1", "M"), ("I2", "M"), ("I3", "F"), ("I4", "M"), ("I5", "F"), ("I6", "F"), ("I7", "M")] {
        ged.person(id, name, sex, &life);
    }
    ged.family("F1", "I2", "I3", &["I1", "I7"], &at("MARR", "1849", name.trim_matches('/'), "", ""));
    ged.family("F2", "I4", "I5", &["I2"], "");
    ged.family("F3", "I1", "I6", &[], "1 MARR\n2 DATE 1875\n");
    ged.tree()
}

/// A family of three generations with these dates of birth and death everywhere.
fn dated(dates: &[(&str, &str)]) -> Tree {
    let mut ged = Ged::default();
    for n in 1..=9usize {
        let (birth, death) = dates[(n - 1) % dates.len()];
        let mut life = String::new();
        if !birth.is_empty() {
            life.push_str(&at("BIRT", birth, "Linz, Oberösterreich, Österreich", "N48.3", "E14.29"));
        }
        if !death.is_empty() {
            life.push_str(&at("DEAT", death, "Graz, Steiermark, Österreich", "N47.07", "E15.44"));
        }
        ged.person(&format!("I{n}"), &format!("Anna{n} /Zeit/"), if n % 2 == 0 { "M" } else { "F" }, &life);
    }
    let marriage = |n: usize| if dates[n % dates.len()].0.is_empty() { "1 MARR Y\n".to_string() } else { format!("1 MARR\n2 DATE {}\n", dates[n % dates.len()].0) };
    ged.family("F1", "I2", "I3", &["I1", "I9"], &marriage(1));
    ged.family("F2", "I4", "I5", &["I2"], &marriage(2));
    ged.family("F3", "I6", "I7", &["I3"], &marriage(3));
    ged.family("F4", "I8", "I1", &[], &marriage(4));
    ged.tree()
}

/// A person with parents and grandparents, each at one of these places (name, LATI, LONG).
fn placed(places: &[(&str, &str, &str)]) -> Tree {
    let mut ged = Ged::default();
    for n in 1..=7usize {
        let year = 1950 - 30 * (usize::BITS - 1 - n.leading_zeros()) as i32;
        let (a, b, c) = places[n % places.len()];
        let (d, e, f) = places[(n * 3 + 1) % places.len()];
        ged.person(&format!("I{n}"), &format!("Ort{n} /Platz/"), if n % 2 == 0 { "M" } else { "F" }, &format!("{}{}", at("BIRT", &year.to_string(), a, b, c), at("DEAT", &(year + 70).to_string(), d, e, f)));
    }
    for n in 1..=3 {
        ged.family(&format!("F{n}"), &format!("I{}", 2 * n), &format!("I{}", 2 * n + 1), &[&format!("I{n}")], "");
    }
    ged.tree()
}

fn trees() -> Vec<Case> {
    let mut out: Vec<Case> = Vec::new();
    let mut add = |name: &'static str, tree: Tree, roots: &[&'static str]| out.push(Case { name, tree, roots: roots.to_vec() });

    // Next to nothing.
    add("nothing known", tree_from("0 HEAD\n0 @I1@ INDI\n0 TRLR\n"), &["I1"]);
    add("empty lines only", tree_from("0 @I1@ INDI\n1 NAME\n1 SEX\n1 BIRT\n1 DEAT\n1 FAMC\n1 FAMS\n"), &["I1"]);
    add("nobody", tree_from("0 HEAD\n0 TRLR\n"), &["I1", "", "@"]);
    add("a family as root", tree_from("0 @F1@ FAM\n1 HUSB @F1@\n1 CHIL @F1@\n"), &["F1"]);

    // Loops and broken links.
    let mut ged = Ged::default();
    ged.person("I1", "Selbst /Kreis/", "M", &born("1900")).family("F1", "I1", "I1", &["I1"], "1 MARR\n2 DATE 1920\n");
    add("own parent, child and partner", ged.tree(), &["I1"]);
    let mut ged = Ged::default();
    ged.person("I1", "Eins /Kreis/", "M", &born("1900")).person("I2", "Zwei /Kreis/", "F", &born("1901"));
    ged.family("F1", "I1", "", &["I2"], "").family("F2", "", "I2", &["I1"], "");
    add("ancestor loop of two", ged.tree(), &["I1", "I2"]);
    let mut ged = Ged::default();
    for (id, name) in [("I1", "Eins"), ("I2", "Zwei"), ("I3", "Drei"), ("I4", "Außen")] {
        ged.person(id, &format!("{name} /Kreis/"), "M", "");
    }
    ged.family("F1", "I1", "I4", &["I2"], "").family("F2", "I2", "I4", &["I3"], "").family("F3", "I3", "I4", &["I1"], "");
    add("ancestor loop of three", ged.tree(), &["I1", "I4"]);
    let mut ged = Ged::default();
    for n in 1..=12 {
        ged.person(&format!("I{n}"), &format!("Vetter{n} /Eng/"), if n % 2 == 0 { "F" } else { "M" }, &born(&format!("{}", 1800 + n * 7)));
    }
    ged.family("F1", "I1", "I2", &["I3", "I4", "I5", "I6"], "").family("F2", "I3", "I4", &["I7", "I8"], "").family("F3", "I5", "I6", &["I9", "I10"], "").family("F4", "I7", "I10", &["I11"], "").family("F5", "I9", "I8", &["I12"], "").family("F6", "I11", "I12", &[], "");
    add("cousins and siblings married", ged.tree(), &["I1", "I11", "I7"]);
    let mut ged = Ged::default();
    ged.person("I1", "Vater /Doppelt/", "M", "").person("I2", "Kind /Doppelt/", "F", "").person("I3", "Mutter /Doppelt/", "F", "");
    ged.family("F1", "I1", "I3", &["I2", "I2", "I2"], "").family("F2", "I1", "I3", &["I2"], "").family("F3", "I1", "I2", &["I2"], "");
    add("the same child several times", ged.tree(), &["I1", "I2"]);
    add(
        "links to missing records",
        tree_from("0 @I1@ INDI\n1 NAME A /Lücke/\n1 FAMC @F1@\n1 FAMC @F9@\n1 FAMS @F2@\n1 FAMS @F8@\n0 @F1@ FAM\n1 HUSB @I77@\n1 WIFE @I78@\n1 CHIL @I1@\n1 CHIL @I79@\n0 @F2@ FAM\n1 HUSB @I1@\n1 WIFE @I80@\n1 CHIL @I81@\n1 CHIL @F1@\n"),
        &["I1", "I77"],
    );

    // Many.
    let mut ged = Ged::default();
    ged.person("I1", "Vater /Viele/", "M", &born("1800")).person("I2", "Mutter /Viele/", "F", &born("1810"));
    let ids: Vec<String> = (0..500).map(|n| format!("K{n}")).collect();
    for (n, id) in ids.iter().enumerate() {
        ged.person(id, &format!("Kind{n} /Viele/"), if n % 2 == 0 { "M" } else { "F" }, &born(&format!("{}", 1830 + n % 30)));
    }
    ged.family("F1", "I1", "I2", &ids.iter().map(String::as_str).collect::<Vec<_>>(), "1 MARR\n2 DATE 1829\n");
    add("500 children", ged.tree(), &["I1", "K7"]);
    let mut ged = Ged::default();
    ged.person("I1", "Blaubart /Oft/", "M", &born("1800"));
    for n in 0..60 {
        ged.person(&format!("W{n}"), &format!("Frau{n} /Oft/"), "F", &born(&format!("{}", 1801 + n)));
        ged.person(&format!("K{n}"), &format!("Kind{n} /Oft/"), "", &born(&format!("{}", 1825 + n)));
        ged.family(&format!("F{n}"), "I1", &format!("W{n}"), &[&format!("K{n}")], &format!("1 MARR\n2 DATE {}\n", 1822 + n));
    }
    add("60 partnerships", ged.tree(), &["I1", "W3", "K9"]);
    add("eight complete generations", full_ancestors(8).tree(), &["I1", "I255"]);
    add("a long chain", chain(10_000).tree(), &["C1", "C5000", "C10000"]);

    // Names and places.
    let long = "Maximiliane".repeat(28);
    let endless = "W".repeat(10_000);
    let words = "Anna Maria ".repeat(900);
    add("one letter", named("X"), &["I1", "I4"]);
    add("a name of blanks and slashes", named("   //   "), &["I1", "I4"]);
    add("300 letters", named(&format!("{long} /{long}/")), &["I1", "I4"]);
    add("10000 letters in one word", named(&format!("{endless} /{endless}/")), &["I1"]);
    add("10000 letters in many words", named(&format!("{words} /{words}/")), &["I1"]);
    add("emoji", named("👩‍👩‍👧‍👦 Zoë /🏳️‍🌈Müller🎄/"), &["I1", "I4"]);
    add("right to left", named("مُحَمَّد بن عبد الله /בֶּן־דָּוִד/"), &["I1", "I4"]);
    add("combining marks", named("Z\u{0351}\u{0343}\u{0342}\u{034a}a\u{0300}\u{0301}\u{0302}\u{0303}\u{0304}lgo /D\u{030c}vor\u{030c}a\u{0301}k/"), &["I1", "I4"]);
    add("Chinese", named("王小明王小明王小明王小明王小明王小明王小明 /歐陽歐陽歐陽歐陽歐陽歐陽歐陽歐陽/"), &["I1", "I4"]);
    add("markup", named("<b>Anna</b> & \"Co\" 'x' ]]> &amp; <!-- /<script>&\"'</"), &["I1", "I4"]);
    add("control characters", named("An\u{1}na\u{0}\u{8}\u{b}\u{c}\u{1b}[31m\u{7f}\u{85}\u{2028}\u{202e}\u{fffe}\u{ffff}\t /Hu\u{2}ber\u{3}/"), &["I1", "I4"]);
    let mut ged = Ged::default();
    ged.person("I1", "Zeile", "M", "2 CONT zwei\n2 CONT <drei>\n1 BIRT\n2 DATE 1850\n2 PLAC Linz\n3 CONT an der Donau\n3 CONT\n1 OCCU Bäcker\n2 CONT und Wirt\n");
    add("line breaks", ged.tree(), &["I1"]);

    // Dates.
    add("no dates", dated(&[("", "")]), &["I1", "I4"]);
    add("dead before born", dated(&[("1900", "1850"), ("1950", "1700"), ("1960", "3 MAR 1200")]), &["I1", "I4"]);
    add("children older than their parents", dated(&[("1500", "1600"), ("1800", "1850"), ("1799", ""), ("1990", ""), ("2020", "2021")]), &["I1", "I4"]);
    add("born in 9999", dated(&[("9999", ""), ("9998", "9999"), ("31 DEC 9999", "")]), &["I1", "I4"]);
    add("before Christ", dated(&[("44 B.C.", "1 B.C."), ("9999 B.C.", "9000 B.C."), ("15 MAR 100 B.C.", ""), ("1", "40")]), &["I1", "I4"]);
    add("year zero", dated(&[("0", "0"), ("0000", "0001"), ("1 JAN 0", "")]), &["I1", "I4"]);
    add("all in the same year", dated(&[("1900", "1900")]), &["I1", "I4"]);
    add("years only", dated(&[("1950", ""), ("1920", "1990"), ("1922", "1999"), ("1890", "1940")]), &["I1", "I4"]);
    add("phrases and nonsense", dated(&[("(um Ostern)", "bald"), ("INT 1850 (vielleicht)", "BET 1900 AND"), ("31 FEB 1850", "99 XYZ 18500"), ("30 FEB 1900", "@#DHEBREW@ 13 ELL 5650"), ("@#DFRENCH R@ 5 COMP 7", "@#DJULIAN@ 29 FEB 1700")]), &["I1", "I4"]);
    add("reversed ranges", dated(&[("BET 1950 AND 1850", "FROM 2000 TO 1700"), ("BET 1 JAN 9999 AND 9999 B.C.", ""), ("BET 9999 B.C. AND 9999", "AFT 1800")]), &["I1", "I4"]);

    // Places.
    add("places without coordinates", placed(&[("Linz", "", ""), ("", "", ""), (", , ,", "", "")]), &["I1"]);
    add("all at one spot", placed(&[("Linz, Oberösterreich, Österreich", "N48.3", "E14.29")]), &["I1"]);
    add("poles and date line", placed(&[("Nordpol", "N90", "E0"), ("Südpol", "S90", "E180"), ("Suva", "S18.1", "W180"), ("Taveuni", "S16.8", "E180"), ("Null", "0", "0")]), &["I1"]);
    add("north pole only", placed(&[("Nordpol", "N90", "E0")]), &["I1"]);
    add("either side of the date line", placed(&[("West", "N52", "W179.9"), ("Ost", "N52", "E179.9")]), &["I1"]);
    add("impossible coordinates", placed(&[("Weit", "N9999", "E9999"), ("Unendlich", "inf", "-inf"), ("Keine Zahl", "NNaN", "ENaN"), ("Riesig", "1e300", "1e308"), ("Leer", "N", "E")]), &["I1"]);
    add("coordinates without a name", placed(&[("", "N48.3", "E14.29"), ("", "N48.2", "E16.37")]), &["I1"]);
    add("all over the world", placed(&[("Wien", "N48.2", "E16.4"), ("Sydney", "S33.9", "E151.2"), ("Santiago", "S33.4", "W70.7"), ("Vancouver", "N49.3", "W123.1"), ("Kapstadt", "S33.9", "E18.4"), ("Tokio", "N35.7", "E139.7")]), &["I1"]);
    out
}

/// A table of locations that is a little mad as well.
fn locations() -> Locations {
    let row = |id, parent, name: &str, lat, lon| Location { id, parent, name: name.into(), lat, lon };
    Locations::new(&[
        row(1, None, "Österreich", Some(47.6), Some(14.1)),
        row(2, Some(1), "Oberösterreich", Some(48.1), Some(13.9)),
        row(3, Some(2), "Linz", Some(48.3), Some(14.29)),
        row(4, None, "Linz", Some(f64::NAN), Some(14.29)),
        row(5, Some(5), "Schleife", Some(1.0), Some(f64::INFINITY)),
    ])
}

// ----- checks -----

type Draw<'a> = Box<dyn Fn() -> Option<Scene> + 'a>;

/// All ways to draw a chart of one tree and root (boxes, wedges, circles).
fn drawings<'a>(tree: &'a Tree, root: &'a str) -> Vec<(String, Draw<'a>)> {
    let mut out: Vec<(String, Draw)> = Vec::new();
    for generations in [0, 1, 5, 12, usize::MAX] {
        out.push((format!("ancestors {generations}"), Box::new(move || Some(chart::ancestors(tree, root, generations)))));
        out.push((format!("descendants {generations}"), Box::new(move || Some(chart::descendants(tree, root, generations)))));
    }
    out.push(("compact".into(), Box::new(move || Some(chart::compact(tree, root)))));
    for (generations, spread) in [(0, 240.0), (5, 180.0), (9, 360.0), (usize::MAX, f32::NAN)] {
        out.push((format!("fan {generations} {spread}"), Box::new(move || Some(chart::fan(tree, root, generations, spread)))));
    }
    for (generations, spread, rings) in [(0, 210.0, true), (6, 210.0, true), (10, 360.0, true), (10, 90.0, false), (usize::MAX, f32::INFINITY, true)] {
        out.push((format!("time fan {generations} {spread}"), Box::new(move || Some(chart::time_fan(tree, root, generations, spread, rings)))));
    }
    // To the first and the last person of the tree, and to the root itself.
    let persons: Vec<&str> = tree.records.iter().filter(|r| r.node.tag == "INDI").map(|r| r.xref()).collect();
    for other in [Some(root), persons.first().copied(), persons.last().copied()].into_iter().flatten() {
        out.push((format!("relation to {other}"), Box::new(move || relation::find(tree, root, other).map(|path| chart::relationship(tree, &path)))));
    }
    for (when, window) in [(lebenswelt::When::Age(0), 10), (lebenswelt::When::Age(30), 30), (lebenswelt::When::Age(u32::MAX), u32::MAX), (lebenswelt::When::Year(1), 0), (lebenswelt::When::Year(1880), 10), (lebenswelt::When::Year(9999), 30), (lebenswelt::When::Year(i32::MIN), 10), (lebenswelt::When::Year(i32::MAX), 10)] {
        for show in [true, false] {
            out.push((
                format!("lebenswelt {when:?} {show}"),
                Box::new(move || {
                    let view = lebenswelt::build(tree, root, &lebenswelt::Options { when, window, show_dead: show, show_spouses: show }).ok()?;
                    let _ = view.text();
                    Some(view.scene)
                }),
            ));
        }
    }
    out
}

fn finite(item: &Item) -> bool {
    let points = |p: &[(f32, f32)]| p.iter().all(|p| p.0.is_finite() && p.1.is_finite());
    match item {
        Item::Rect { x, y, w, h, .. } => [x, y, w, h].into_iter().all(|v| v.is_finite()),
        Item::Line { points: p, width, .. } => points(p) && width.is_finite(),
        Item::Dashed { points: p, width, on, off, .. } => points(p) && [width, on, off].into_iter().all(|v| v.is_finite()),
        Item::Text { x, y, size, angle, .. } => [x, y, size, angle].into_iter().all(|v| v.is_finite()) && *size > 0.0,
        Item::Wedge { cx, cy, r0, r1, a0, a1, .. } => [cx, cy, r0, r1, a0, a1].into_iter().all(|v| v.is_finite()) && r1 >= r0 && *r0 >= 0.0,
        Item::Circle { cx, cy, r, width, .. } => [cx, cy, r, width].into_iter().all(|v| v.is_finite()),
    }
}

/// The boxes of all texts as they are really drawn, on the sheet: the four corners.
fn text_corners(group: &usvg::Group, out: &mut Vec<[(f32, f32); 4]>) {
    for node in group.children() {
        match node {
            // (On the old map the names of the countries are cut off by its frame on purpose.)
            usvg::Node::Group(g) if g.clip_path().is_some() => {}
            usvg::Node::Group(g) => text_corners(g, out),
            usvg::Node::Text(t) => {
                let (b, m) = (t.bounding_box(), t.abs_transform());
                out.push([(b.left(), b.top()), (b.right(), b.top()), (b.right(), b.bottom()), (b.left(), b.bottom())].map(|(x, y)| (m.sx * x + m.kx * y + m.tx, m.ky * x + m.sy * y + m.ty)));
            }
            _ => {}
        }
    }
}

/// What is wrong with a scene; empty if all is well.
fn problems(scene: &Scene) -> Vec<String> {
    let mut out = Vec::new();
    if !(scene.width.is_finite() && scene.height.is_finite() && scene.width > 0.0 && scene.height > 0.0) {
        return vec![format!("the sheet is {} × {}", scene.width, scene.height)];
    }
    if let Some(item) = scene.items.iter().find(|i| !finite(i)) {
        return vec![format!("not a number: {:.200}", format!("{item:?}"))];
    }
    let svg = render::svg(scene);
    if ["NaN", "inf"].iter().any(|w| svg.contains(&format!("\"{w}")) || svg.contains(&format!(" {w}"))) && !scene.items.iter().any(|i| matches!(i, Item::Text { text, .. } if text.contains("inf") || text.contains("NaN"))) {
        out.push("the SVG holds a number that is none".into());
    }
    let parsed = match render::parse(&svg) {
        Ok(parsed) => parsed,
        Err(e) => return vec![e],
    };
    let (w, h) = (parsed.size().width(), parsed.size().height());
    // The drawing starts at (0, 0) of the scene; the sheet has a margin and a title above.
    let view = svg.split("viewBox=\"").nth(1).unwrap().split('"').next().unwrap();
    let view: Vec<f32> = view.split(' ').map(|v| v.parse().unwrap()).collect();
    let (dx, dy) = (-view[0], -view[1]);
    let mut texts = Vec::new();
    text_corners(parsed.root(), &mut texts);
    let rects: Vec<[f32; 4]> = scene.items.iter().filter_map(|i| if let Item::Rect { x, y, w, h, .. } = i { Some([x + dx, y + dy, x + w + dx, y + h + dy]) } else { None }).collect();
    let wedges: Vec<(f32, f32, f32, f32, f32, f32)> = scene.items.iter().filter_map(|i| if let Item::Wedge { cx, cy, r0, r1, a0, a1, .. } = i { Some((cx + dx, cy + dy, *r0, *r1, *a0, *a1)) } else { None }).collect();
    let mut outside = 0.0f32;
    let mut over_box = 0.0f32;
    let mut over_wedge = 0.0f32;
    // Boxes in rows, so that the check stays quick with thousands of them.
    let mut rows: BTreeMap<i32, Vec<[f32; 4]>> = BTreeMap::new();
    for r in &rects {
        for row in (r[1] / 100.0) as i32..=(r[3] / 100.0) as i32 {
            rows.entry(row).or_default().push(*r);
        }
    }
    for corners in &texts {
        let (x0, x1) = (corners.iter().map(|c| c.0).fold(f32::MAX, f32::min), corners.iter().map(|c| c.0).fold(f32::MIN, f32::max));
        let (y0, y1) = (corners.iter().map(|c| c.1).fold(f32::MAX, f32::min), corners.iter().map(|c| c.1).fold(f32::MIN, f32::max));
        outside = outside.max(-x0).max(-y0).max(x1 - w).max(y1 - h);
        let middle = ((y0 + y1) / 2.0, (x0 + x1) / 2.0);
        // A text that begins or ends in a box stays in this box.
        if let Some(r) = rows.get(&((middle.0 / 100.0) as i32)).into_iter().flatten().find(|r| middle.0 > r[1] && middle.0 < r[3] && x1 > r[0] && x0 < r[2]) {
            over_box = over_box.max(r[0] - x0).max(x1 - r[2]);
        }
        if let Some((cx, cy, r0, r1, ..)) = wedges.iter().find(|(cx, cy, r0, r1, a0, a1)| {
            let (x, y) = (middle.1 - cx, middle.0 - cy);
            let mut a = y.atan2(x);
            while a < *a0 {
                a += std::f32::consts::TAU;
            }
            let r = x.hypot(y);
            r >= *r0 && r <= *r1 && a <= *a1
        }) {
            for c in corners {
                let r = (c.0 - cx).hypot(c.1 - cy);
                over_wedge = over_wedge.max(r - r1).max(if *r0 > 0.0 { r0 - r } else { 0.0 });
            }
        }
    }
    if outside > 1.0 {
        out.push(format!("a text runs {outside:.0} over the edge of the sheet of {w:.0} × {h:.0}"));
    }
    if over_box > 1.0 {
        out.push(format!("a text runs {over_box:.0} over its box"));
    }
    if over_wedge > 8.0 {
        out.push(format!("a text runs {over_wedge:.0} over its ring"));
    }
    // No box on top of another.
    'boxes: for row in rows.values() {
        for (i, a) in row.iter().enumerate() {
            for b in &row[i + 1..] {
                if a[0] + 0.1 < b[2] && b[0] + 0.1 < a[2] && a[1] + 0.1 < b[3] && b[1] + 0.1 < a[3] {
                    out.push(format!("boxes on top of each other at {a:?} {b:?}"));
                    break 'boxes;
                }
            }
        }
    }
    out
}

/// The size of a PNG picture.
fn png_size(png: &[u8]) -> (u32, u32) {
    let number = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
    (number(16), number(20))
}

fn file_problems(scene: &Scene) -> Vec<String> {
    let mut out = Vec::new();
    for page in [None, Some((210.0, 297.0)), Some((1189.0, 841.0))] {
        match render::pdf(scene, page) {
            Ok(pdf) if pdf.starts_with(b"%PDF-") => {}
            Ok(_) => out.push("no PDF".into()),
            Err(e) => out.push(format!("PDF: {e}")),
        }
    }
    match render::png(scene, 2.0) {
        Ok(png) => {
            let (w, h) = png_size(&png);
            if w as u64 * h as u64 > render::MAX_PIXELS {
                out.push(format!("a picture of {w} × {h}"));
            }
        }
        Err(e) => out.push(format!("PNG: {e}")),
    }
    out
}

/// Writes a picture for looking at it, if a folder is named.
fn show(name: &str, png: impl FnOnce() -> Result<Vec<u8>, String>) {
    if let Some(dir) = std::env::var_os("TREECRAFT_TEST_OUT").map(std::path::PathBuf::from) {
        std::fs::create_dir_all(&dir).unwrap();
        if let Ok(png) = png() {
            std::fs::write(dir.join(format!("{}.png", name.replace(['/', ' ', '(', ')', ':'], "-"))), png).unwrap();
        }
    }
}

/// Runs the checks beside each other; gives back what failed. A panic is a failure too.
fn run<T: Sync>(jobs: &[T], check: impl Fn(&T) -> Vec<String> + Sync) -> Vec<String> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let failures = std::sync::Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(job) = jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(job))).unwrap_or_else(|e| {
                        let text = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                        vec![format!("panic: {text}")]
                    });
                    failures.lock().unwrap().extend(found);
                }
            });
        }
    });
    let mut failures = failures.into_inner().unwrap();
    failures.sort();
    failures
}

/// All pairs of tree and root.
fn pairs(cases: &[Case]) -> Vec<(&Case, &'static str)> {
    cases.iter().flat_map(|c| c.roots.iter().map(move |r| (c, *r))).collect()
}

/// Far more than any of these drawings needs, as other programs may keep the computer busy.
const SLOW: Duration = Duration::from_secs(20);

#[test]
fn every_chart_survives_every_tree() {
    let cases = trees();
    let failures = run(&pairs(&cases), |(case, root)| {
        let mut out = Vec::new();
        for (name, draw) in drawings(&case.tree, root) {
            let name = format!("{} {root}, {name}", case.name);
            let start = Instant::now();
            let scene = draw();
            let drawn = start.elapsed();
            let found = scene.as_ref().map(problems).unwrap_or_default();
            if start.elapsed() > SLOW {
                out.push(format!("{name}: took {drawn:?}, with the check {:?}", start.elapsed()));
            }
            out.extend(found.into_iter().map(|p| format!("{name}: {p}")));
            if let Some(scene) = &scene {
                show(&name, || render::png(scene, 1.0));
            }
        }
        out
    });
    assert!(failures.is_empty(), "{} problems:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn every_chart_becomes_a_file() {
    let cases = trees();
    let failures = run(&pairs(&cases), |(case, root)| {
        let tree = &case.tree;
        let mut out = Vec::new();
        for (name, scene) in [
            ("ancestors", chart::ancestors(tree, root, 12)),
            ("descendants", chart::descendants(tree, root, 6)),
            ("time fan", chart::time_fan(tree, root, 7, 240.0, true)),
            ("lebenswelt", lebenswelt::build(tree, root, &lebenswelt::Options::default()).map(|v| v.scene).unwrap_or_default()),
        ] {
            out.extend(file_problems(&scene).into_iter().map(|p| format!("{} {root}, {name}: {p}", case.name)));
        }
        out
    });
    assert!(failures.is_empty(), "{} problems:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn the_geomap_survives_every_tree() {
    let cases = trees();
    let locations = locations();
    let failures = run(&pairs(&cases), |(case, root)| {
        let mut out = Vec::new();
        for who in [geomap::Who::All, geomap::Who::Ancestors(root, 0), geomap::Who::Ancestors(root, 10), geomap::Who::Ancestors(root, usize::MAX)] {
            let journey = geomap::build(&case.tree, &locations, who);
            let mut problem = |text: String| out.push(format!("{} {root}, {who:?}: {text}", case.name));
            // The slider of the years needs a beginning before the end.
            if journey.start > journey.end {
                problem(format!("the years run from {} to {}", journey.start, journey.end));
            }
            if let Some(p) = journey.places.iter().find(|p| !((-90.0..=90.0).contains(&p.lat) && (-180.0..=180.0).contains(&p.lon))) {
                problem(format!("a place at {} {}", p.lat, p.lon));
            }
            if let Some(p) = journey.persons.iter().find(|p| p.died.is_some_and(|d| d < p.born)) {
                problem(format!("{} died {:?} before the birth {}", p.xref, p.died, p.born));
            }
            let _ = journey.bounds();
            for scale in [0.0f32, 1.0, 4000.0] {
                let points: Vec<(f32, f32)> = journey.places.iter().map(|p| (p.lon as f32 * scale, p.lat as f32 * scale)).collect();
                let clusters = geomap::clusters(&journey.places, &points);
                for t in [f64::from(i32::MIN), journey.start as f64, 1850.3, 1900.0, 1950.0, journey.end as f64, 1e9] {
                    for rate in [geomap::RATES[0], geomap::RATES[5]] {
                        let frame = geomap::frame(&journey, t, rate, &points, &clusters);
                        let dots = frame.dots.iter().chain(&frame.moving).chain(frame.bubbles.iter().flat_map(|b| &b.members));
                        for dot in dots {
                            if !(dot.x.is_finite() && dot.y.is_finite() && dot.state.scale.is_finite() && dot.state.alpha.is_finite()) {
                                problem(format!("in {t}: {dot:?}"));
                            }
                            let _ = geomap::precision_note(&journey.persons[dot.person], &dot.state);
                        }
                        for route in &frame.routes {
                            let ((a, b), (c, d)) = route.line();
                            if ![a, b, c, d, route.width(), route.alpha].iter().all(|v| v.is_finite()) {
                                problem(format!("in {t}: {route:?}"));
                            }
                        }
                    }
                }
            }
        }
        out
    });
    assert!(failures.is_empty(), "{} problems:\n{}", failures.len(), failures.join("\n"));
}

/// What is wrong with a finished sheet of this size (mm).
fn sheet_problems(svg: &str, size: (f64, f64)) -> Vec<String> {
    let mut out = Vec::new();
    if svg.contains("NaN") || svg.contains("\"inf") {
        out.push("a number that is none".into());
    }
    let parsed = match render::parse(svg) {
        Ok(parsed) => parsed,
        Err(e) => return vec![e],
    };
    let (w, h) = (parsed.size().width(), parsed.size().height());
    let mm = 96.0 / 25.4;
    if (w as f64 - size.0 * mm).abs() > 1.0 || (h as f64 - size.1 * mm).abs() > 1.0 {
        out.push(format!("the sheet is {w} × {h} px instead of {size:?} mm"));
    }
    let mut texts = Vec::new();
    text_corners(parsed.root(), &mut texts);
    let far = texts.iter().flatten().map(|c| (-c.0).max(-c.1).max(c.0 - w).max(c.1 - h)).fold(0.0f32, f32::max);
    if far > 1.0 {
        out.push(format!("a text runs {far:.0} px over the edge of the sheet of {w:.0} × {h:.0} px"));
    }
    out
}

/// Draws the reports of every tree: each format, kind and title in turn; `part` = 1 draws
/// all of them, 5 every fifth (another one for every tree).
fn reports(part: usize) {
    let cases = trees();
    let locations = locations();
    let long = "Überaus lange Überschrift ".repeat(200);
    let titles = [String::new(), long, "W".repeat(5000), "<&\"\u{1}>\n🎄 שלום".to_string()];
    let pairs = pairs(&cases);
    let count = 2 * kupferstich::Format::ALL.len() + oldmap::Format::ALL.len();
    let jobs: Vec<(usize, usize)> = (0..pairs.len()).flat_map(|p| (0..count).map(move |n| (p, n))).filter(|(p, n)| (p + n) % part == 0).collect();
    let failures = run(&jobs, |&(pair, number)| {
        let (case, root) = pairs[pair];
        let start = Instant::now();
        let turn = pair + number;
        let formats = kupferstich::Format::ALL.len();
        let i = number % formats;
        let (title, subtitle) = (titles[turn % 4].clone(), titles[(turn + 1) % 4].clone());
        let (name, result) = if number < 2 * formats {
            let options = kupferstich::Options {
                kind: kupferstich::Kind::ALL[number / formats],
                generations: [7, 0, 5, 3, u32::MAX, 4, 2][i],
                format: kupferstich::Format::ALL[i],
                orientation: kupferstich::Orientation::ALL[turn % 2],
                title,
                subtitle,
                year: [None, Some(i32::MIN), Some(i32::MAX)][turn % 3],
                ..Default::default()
            };
            let _ = kupferstich::file_stem(&case.tree, root, &options);
            let name = format!("Kupferstich {:?} {} {:?} {}", options.kind, options.format.name(), options.orientation, options.generations);
            (name, kupferstich::svg(&case.tree, root, &options).map(|svg| (svg, options.sheet_mm())))
        } else {
            let options = oldmap::Options {
                generations: [6, 0, 10, u32::MAX, 2, 4, 5][i],
                format: oldmap::Format::ALL[i],
                orientation: oldmap::Orientation::ALL[turn % 3],
                title,
                subtitle,
                towns: turn % 2 == 0,
                date: [None, Some((i32::MIN, 0, 0)), Some((2026, 99, 99))][turn % 3],
                ..Default::default()
            };
            let name = format!("OldMap {} {:?} {}", options.format.name(), options.orientation, options.generations);
            let map = oldmap::map(&case.tree, &locations, root, &options);
            if let Some(dot) = map.iter().flat_map(|m| m.dots.iter().map(move |d| (m, d))).find(|(m, d)| !(d.x > 0.0 && d.x < m.width && d.y > 0.0 && d.y < m.height && d.r.is_finite())) {
                return vec![format!("{} {root}, {name}: a dot at {} {}", case.name, dot.1.x, dot.1.y)];
            }
            (name, map.map(|m| (m.svg, (m.width, m.height))))
        };
        let name = format!("{} {root}, {name}", case.name);
        let drawn = start.elapsed();
        let mut out = match result {
            Ok((svg, size)) => {
                show(&name, || render::png_from_svg(&svg, 1800));
                sheet_problems(&svg, size)
            }
            // Only for somebody who does not exist there may be no sheet.
            Err(e) if case.tree.person(root).is_none() && !e.is_empty() => Vec::new(),
            Err(e) => vec![e],
        };
        if start.elapsed() > SLOW {
            out.push(format!("took {drawn:?}, with the check {:?}", start.elapsed()));
        }
        out.into_iter().map(|p| format!("{name}: {p}")).collect()
    });
    assert!(failures.is_empty(), "{} problems:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn every_report_survives_every_tree() {
    reports(7);
}

/// The same with every format for every tree.
#[test]
#[ignore = "takes a minute or two"]
fn every_report_survives_every_tree_in_every_format() {
    reports(1);
}

/// The really large trees: every drawing ends, and the files keep a size a computer can hold.
#[test]
#[ignore = "takes some minutes"]
fn huge_trees_end() {
    let trees = [
        ("4095 ancestors", full_ancestors(12).tree(), "I1"),
        ("10 000 generations", chain(10_000).tree(), "C10000"),
        ("55 987 descendants", full_descendants(6, 7).tree(), "I1"),
        ("20 000 children", full_descendants(20_000, 2).tree(), "I1"),
    ];
    let locations = locations();
    let mut failures = Vec::new();
    let mut check = |name: String, start: Instant, limit: u64, found: Vec<String>| {
        let took = start.elapsed();
        eprintln!("{name}: {took:.1?}");
        if took > Duration::from_secs(limit) {
            failures.push(format!("{name}: took {took:?}"));
        }
        failures.extend(found.into_iter().map(|p| format!("{name}: {p}")));
    };
    for (tree_name, tree, root) in &trees {
        for (name, scene) in [
            ("ancestors", Box::new(|| Some(chart::ancestors(tree, root, usize::MAX))) as Draw),
            ("descendants", Box::new(|| Some(chart::descendants(tree, root, usize::MAX)))),
            ("compact", Box::new(|| Some(chart::compact(tree, root)))),
            ("fan", Box::new(|| Some(chart::fan(tree, root, usize::MAX, 360.0)))),
            ("time fan", Box::new(|| Some(chart::time_fan(tree, root, usize::MAX, 360.0, true)))),
            ("lebenswelt", Box::new(|| lebenswelt::build(tree, root, &lebenswelt::Options { window: u32::MAX, ..Default::default() }).ok().map(|v| v.scene))),
        ] {
            let start = Instant::now();
            let scene = scene();
            check(format!("{tree_name}, {name}"), start, 20, Vec::new());
            let start = Instant::now();
            let boxes = scene.as_ref().map_or(0, |s| s.items.iter().filter(|i| matches!(i, Item::Rect { .. })).count());
            let mut found = scene.as_ref().map(file_problems).unwrap_or_default();
            if name == "descendants" && boxes > chart::MAX_BOXES {
                found.push(format!("{boxes} boxes"));
            }
            check(format!("{tree_name}, {name} as files ({boxes} boxes)"), start, 300, found);
        }
        for kind in kupferstich::Kind::ALL {
            let start = Instant::now();
            let options = kupferstich::Options { kind, generations: 7, ..Default::default() };
            let found = kupferstich::svg(tree, root, &options).map_or_else(|e| vec![e], |svg| sheet_problems(&svg, options.sheet_mm()));
            check(format!("{tree_name}, Kupferstich {kind:?}"), start, 60, found);
        }
        let start = Instant::now();
        let found = oldmap::map(tree, &locations, root, &oldmap::Options { generations: u32::MAX, ..Default::default() }).map_or_else(|e| vec![e], |m| sheet_problems(&m.svg, (m.width, m.height)));
        check(format!("{tree_name}, OldMap"), start, 60, found);
        let start = Instant::now();
        let journey = geomap::build(tree, &locations, geomap::Who::All);
        let points = vec![(0.0, 0.0); journey.places.len()];
        let clusters = geomap::clusters(&journey.places, &points);
        geomap::frame(&journey, 1900.0, geomap::RATES[2], &points, &clusters);
        check(format!("{tree_name}, GeoMap"), start, 20, Vec::new());
    }
    assert!(failures.is_empty(), "{} problems:\n{}", failures.len(), failures.join("\n"));
}
