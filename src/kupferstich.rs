//! The engraved family tree ("Kupferstich-Stammbaum"): a decorated tree in the style of a
//! copperplate engraving, as a drawing for a large sheet of paper.
//!
//! Ported from the webtrees module "kupferstich" of the same author (GPL-3.0-or-later).
//! This file is the counterpart of its `module.php`: the options of the report, and how
//! persons, families, dates and places are collected and handed to the renderer. The
//! renderer itself (`EngravingRenderer.php`) is in `kupferstich/`.

mod canvas;
mod engraving;
mod foliage;
mod plates;
mod scenery;
mod wood;

use crate::i18n::{self, Lang, mark, t, tf, tn, tr};
use std::collections::HashSet;

use crate::chart::shortened;
use crate::model::{Event, Tree};
use crate::places::split_place;

use engraving::{Engraver, EventText, Member, PersonText, Sheet};

/// What the tree shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Kind {
    /// The person at the trunk, the ancestors in the crown.
    #[default]
    Ancestors,
    /// The person (with partners) at the trunk, the descendants in the branches.
    Descendants,
}

impl Kind {
    pub const ALL: [Kind; 2] = [Kind::Ancestors, Kind::Descendants];

    /// The text of the choice in a form.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Ancestors => t!("Ahnenbaum – die Person am Stamm, ihre Vorfahren in der Krone"),
            Kind::Descendants => t!("Stammbaum – die Person mit Ehepartnern an der Wurzel, ihre Nachkommen in den Ästen"),
        }
    }
}

/// The paper size.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Format {
    /// Not offered by the original: a page as wide as a plotter roll of 914 mm with the A0
    /// drawing enlarged into it, the frame clear of the margin of the plotter (see `paper`).
    Roll914,
    A0,
    /// The same for a roll of 610 mm, with the A1 drawing.
    Roll610,
    #[default]
    A1,
    A2,
    A3,
    /// Not offered by the original. The drawing is the A3 drawing, reduced to A4 (as if the
    /// A3 sheet were printed "fit to page"): the ornaments have fixed sizes in mm and would
    /// crowd a sheet this small.
    A4,
}

impl Format {
    /// From the largest to the smallest.
    pub const ALL: [Format; 7] = [Format::Roll914, Format::A0, Format::Roll610, Format::A1, Format::A2, Format::A3, Format::A4];

    /// Short and long side in mm.
    pub fn size_mm(self) -> (f64, f64) {
        match self {
            Format::Roll914 | Format::Roll610 => {
                let roll = self.roll().expect("a roll format");
                (roll.short, roll.long)
            }
            Format::A0 => (841.0, 1189.0),
            Format::A1 => (594.0, 841.0),
            Format::A2 => (420.0, 594.0),
            Format::A3 => (297.0, 420.0),
            Format::A4 => (210.0, 297.0),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Format::Roll914 => t!("Rolle 914"),
            Format::Roll610 => t!("Rolle 610"),
            Format::A0 => "A0",
            Format::A1 => "A1",
            Format::A2 => "A2",
            Format::A3 => "A3",
            Format::A4 => "A4",
        }
    }

    /// For a roll format: the A format whose drawing is enlarged.
    pub fn base(self) -> Option<Format> {
        match self {
            Format::Roll914 => Some(Format::A0),
            Format::Roll610 => Some(Format::A1),
            _ => None,
        }
    }

    /// For a roll format: the page and the factor of the enlargement. The outer line of the
    /// ornamental frame comes to lie clear of the margin of the plotter.
    pub fn roll(self) -> Option<crate::paper::RollSheet> {
        use crate::paper::{FRAME_RESERVE_MM, PRINTER_MARGIN_MM, ROLL_NARROW_MM, ROLL_WIDE_MM, roll_sheet};
        let width = match self {
            Format::Roll914 => ROLL_WIDE_MM,
            Format::Roll610 => ROLL_NARROW_MM,
            _ => return None,
        };
        Some(roll_sheet(width, self.base()?.size_mm(), FRAME_MM, PRINTER_MARGIN_MM + FRAME_RESERVE_MM))
    }

    /// The text of the choice in a form.
    pub fn label(self) -> &'static str {
        match self {
            Format::Roll914 => t!("Plotterrolle 914 mm (914 × 1292 mm, A0 vergrößert)"),
            Format::Roll610 => t!("Plotterrolle 610 mm (610 × 863 mm, A1 vergrößert)"),
            Format::A0 => t!("A0 (841 × 1189 mm)"),
            Format::A1 => t!("A1 (594 × 841 mm)"),
            Format::A2 => t!("A2 (420 × 594 mm)"),
            Format::A3 => t!("A3 (297 × 420 mm)"),
            Format::A4 => t!("A4 (210 × 297 mm)"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Orientation {
    #[default]
    Landscape,
    Portrait,
}

impl Orientation {
    pub const ALL: [Orientation; 2] = [Orientation::Landscape, Orientation::Portrait];

    pub fn label(self) -> &'static str {
        match self {
            Orientation::Landscape => t!("Querformat"),
            Orientation::Portrait => t!("Hochformat"),
        }
    }
}

/// The colour of the sheet.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Paper {
    /// A parchment tone with aged edges and a little foxing.
    #[default]
    Parchment,
    /// White, for printing on tinted paper.
    White,
}

impl Paper {
    pub const ALL: [Paper; 2] = [Paper::Parchment, Paper::White];

    pub fn label(self) -> &'static str {
        match self {
            Paper::Parchment => t!("Pergamentton"),
            Paper::White => t!("weiß (zum Druck auf getöntem Papier)"),
        }
    }
}

/// The numbers of generations a form offers.
/// Where the ornamental frame begins, measured from the edge of the sheet.
const FRAME_MM: f64 = 7.0;

pub const GENERATIONS: [u32; 6] = [2, 3, 4, 5, 6, 7];
pub const MIN_GENERATIONS: u32 = 2;
pub const MAX_GENERATIONS: u32 = 7;
pub const DEFAULT_GENERATIONS: u32 = 5;
/// More persons than this never fit on a sheet; a tree with more is drawn with fewer
/// generations, or with the first children only, and says so below.
const MAX_PERSONS: usize = 250;
/// The most partners in one cartouche; the others are counted.
const MAX_PARTNERS: usize = 8;
/// The longest names in the automatic titles and in the footer.
const NAME_MAX: usize = 60;
/// Longest title and subtitle (characters); longer texts are cut.
pub const MAX_TITLE_CHARS: usize = 120;
pub const MAX_SUBTITLE_CHARS: usize = 160;

/// Texts for a form (from the setup page of the original).
pub const NAME: &str = mark!("Kupferstich-Stammbaum");
pub const DESCRIPTION: &str = mark!("Ein feierlicher Stammbaum im Stil eines Kupferstichs: Stamm und Wurzeln, Äste mit rankenden Blättern, barocke Kartuschen mit Namen, Daten, Orten und Ehen.");
pub const GENERATIONS_HINT: &str = mark!("Mehr Generationen machen die Schrift kleiner. Auf A1 bleiben etwa fünf Generationen Vorfahren (31 Personen) oder 60–80 Nachkommen gut lesbar.");
pub const TITLE_HINT: &str = mark!("automatisch, z. B. „Stammbaum der Familie Baumgartner“");
pub const SUBTITLE_HINT: &str = mark!("automatisch");

/// The legend at the lower left.
const LEGEND: &str = mark!("* geboren   ~ getauft   † gestorben   ∞ verheiratet");

/// The options of the report, as the setup form of the original offers them.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub kind: Kind,
    /// Generations including the root person, `MIN_GENERATIONS`..=`MAX_GENERATIONS`
    /// (other values are brought into this range).
    pub generations: u32,
    pub format: Format,
    pub orientation: Orientation,
    pub paper: Paper,
    /// Empty: automatic, e.g. "Ahnenbaum von Lukas Baumgartner".
    pub title: String,
    /// Empty: automatic, e.g. "Vorfahren in 5 Generationen".
    pub subtitle: String,
    /// The year carved into a field stone at the foot of the tree; `None`: this year.
    pub year: Option<i32>,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            kind: Kind::Ancestors,
            generations: DEFAULT_GENERATIONS,
            format: Format::A1,
            orientation: Orientation::Landscape,
            paper: Paper::Parchment,
            title: String::new(),
            subtitle: String::new(),
            year: None,
        }
    }
}

impl Options {
    /// Width and height of the sheet in mm.
    pub fn sheet_mm(&self) -> (f64, f64) {
        let (short, long) = self.format.size_mm();
        match self.orientation {
            Orientation::Landscape => (long, short),
            Orientation::Portrait => (short, long),
        }
    }

    fn generations(&self) -> u32 {
        self.generations.clamp(MIN_GENERATIONS, MAX_GENERATIONS)
    }
}

/// The drawing as SVG; its `width` and `height` are the paper size in mm.
pub fn svg(tree: &Tree, root: &str, options: &Options) -> Result<String, String> {
    draw(tree, root, options).map(|drawing| drawing.svg)
}

/// Title and subtitle as they are chosen when the options leave them empty.
pub fn automatic_titles(tree: &Tree, root: &str, options: &Options) -> (String, String) {
    let (_, surname) = name_parts(tree, root);
    // The names in the titles are not endless; the title is also set smaller to fit.
    let (name, surname) = (shortened(plain_name(tree, root), NAME_MAX), shortened(surname, NAME_MAX));
    match options.kind {
        Kind::Ancestors => {
            let n = options.generations();
            (tf!("Ahnenbaum von {name}"), tn!(n, "Vorfahren in {n} Generation", "Vorfahren in {n} Generationen"))
        }
        Kind::Descendants => (if surname.is_empty() { tf!("Stammbaum von {name}") } else { tf!("Stammbaum der Familie {surname}") }, tf!("Die Nachkommen von {name}")),
    }
}

/// A file name without extension for the drawing, e.g. "Lukas-Baumgartner-A1".
pub fn file_stem(tree: &Tree, root: &str, options: &Options) -> String {
    let mut name = String::new();
    for c in plain_name(tree, root).chars().take(80) {
        if c.is_alphanumeric() {
            name.push(c);
        } else if !name.ends_with('-') {
            name.push('-');
        }
    }
    let name = name.trim_matches('-');
    format!("{}-{}", if name.is_empty() { "stammbaum" } else { name }, options.format.name().replace(' ', ""))
}

/// The finished drawing with what the tests look at.
struct Drawing {
    svg: String,
    /// The layout and the painted area, read by the tests only.
    #[cfg_attr(not(test), allow(dead_code))]
    engraver: Engraver,
}

fn draw(tree: &Tree, root: &str, options: &Options) -> Result<Drawing, String> {
    if tree.person(root).is_none() {
        return Err(tf!("Die Person {root} gibt es in diesem Stammbaum nicht."));
    }
    let wanted = options.generations();
    let mut generations = wanted;
    let (member, all) = loop {
        let mut left = MAX_PERSONS;
        let member = match options.kind {
            Kind::Ancestors => Some(ancestor(tree, root, 1, generations)),
            Kind::Descendants => descendant(tree, root, 1, generations, &mut vec![root.to_string()], &mut left),
        };
        if left > 0 || generations <= MIN_GENERATIONS {
            break (member.unwrap_or_default(), left > 0);
        }
        generations -= 1;
    };
    let mut legend = tr(LEGEND).to_string();
    if !all {
        legend.push_str(&tf!("   ·   Zu viele Personen für ein Blatt: gezeigt sind die ersten {MAX_PERSONS}."));
    } else if generations < wanted {
        legend.push_str(&tf!("   ·   Zu viele Personen für ein Blatt: gezeigt sind {generations} von {wanted} Generationen."));
    }
    let (auto_title, auto_subtitle) = automatic_titles(tree, root, options);
    let cut = |text: &str, max: usize| -> String { text.trim().chars().take(max).collect() };
    let title = cut(&options.title, MAX_TITLE_CHARS);
    let subtitle = cut(&options.subtitle, MAX_SUBTITLE_CHARS);
    let source = if tree.info.title.trim().is_empty() { tree.info.name.trim() } else { tree.info.title.trim() };
    let title = if title.is_empty() { auto_title } else { title };

    // A4 is drawn as A3 and reduced (see `Format::A4`); for a roll the drawing of the A
    // format is made and enlarged at the end.
    let (width, height) = match options.format.base() {
        Some(base) => Options { format: base, ..options.clone() }.sheet_mm(),
        None => options.sheet_mm(),
    };
    let scale = if options.format == Format::A4 { 210.0 / 297.0 } else { 1.0 };
    let sheet_parchment = options.paper == Paper::Parchment;
    let sheet = Sheet {
        mode: options.kind,
        root: member,
        title: title.clone(),
        subtitle: if subtitle.is_empty() { auto_subtitle } else { subtitle },
        footer: if source.is_empty() { String::new() } else { tf!("Quelle: {}", shortened(source.to_string(), NAME_MAX)) },
        legend,
        year: options.year.unwrap_or_else(|| crate::date::today().1.0).to_string(),
        width: (width / scale).round(),
        height: (height / scale).round(),
        parchment: options.paper == Paper::Parchment,
    };
    let mut engraver = Engraver::new(sheet.width, sheet.height, sheet.parchment);
    engraver.render(sheet);
    let canvas = std::mem::replace(&mut engraver.c, canvas::Canvas::new());
    let bounds = canvas.bounds;
    let mut svg = canvas.finish(width, height, scale, &title);
    if let Some(roll) = options.format.roll() {
        let (page_width, page_height) = options.sheet_mm();
        svg = crate::paper::enlarge(&svg, page_width, page_height, roll.scale, if sheet_parchment { "#f6edd6" } else { "#ffffff" })?;
    }
    engraver.c.bounds = bounds;
    Ok(Drawing { svg, engraver })
}

// ----------------------------------------------------------------------
// The data for the drawing
// ----------------------------------------------------------------------

/// A person with the parents (father on the left, mother on the right) up to the chosen generation.
fn ancestor(tree: &Tree, xref: &str, generation: u32, generations: u32) -> Member {
    let mut member = Member { person: person_text(tree, xref), ..Member::default() };
    if generation < generations {
        if let Some((family, father, mother)) = tree.parent_families(xref).into_iter().next() {
            for parent in [father, mother].into_iter().flatten() {
                if tree.person(&parent).is_some() {
                    member.children.push(ancestor(tree, &parent, generation + 1, generations));
                }
            }
            if !member.children.is_empty() {
                let union = union_text(tree, &family);
                if !union.date.is_empty() || !union.place.is_empty() {
                    member.union = Some(union);
                }
            }
        }
    }
    member
}

/// A person with partners and children (sorted by birth) down to the chosen generation.
/// `path` holds the persons from the root to this one, so a loop in the data ends; `left`
/// is the number of persons the sheet still has room for (0: `None`).
fn descendant(tree: &Tree, xref: &str, generation: u32, generations: u32, path: &mut Vec<String>, left: &mut usize) -> Option<Member> {
    *left = left.checked_sub(1)?;
    let mut member = Member { person: person_text(tree, xref), ..Member::default() };
    let mut children: Vec<String> = Vec::new();
    let mut known: HashSet<String> = path.iter().cloned().collect();
    for (family, partner) in tree.partner_families(xref) {
        if let Some(partner) = partner.filter(|p| tree.person(p).is_some()) {
            member.spouses.push((person_text(tree, &partner), union_text(tree, &family)));
        }
        for child in tree.family(&family).map(|f| f.children.clone()).unwrap_or_default() {
            if tree.person(&child).is_some() && known.insert(child.clone()) {
                children.push(child);
            }
        }
    }
    if member.spouses.len() > MAX_PARTNERS {
        let others = member.spouses.split_off(MAX_PARTNERS).len();
        let text = tn!(others, "und ein weiterer", "und {others} weitere");
        member.spouses.push((PersonText { given: text, ..PersonText::default() }, EventText::default()));
    }
    if generation < generations {
        // Persons without a birth date keep their place in the file, after the dated ones.
        children.sort_by_cached_key(|child| tree.person(child).and_then(|p| p.birth.as_ref()).map(|e| e.date.sort_key()).unwrap_or(i32::MAX));
        for child in children {
            path.push(child.clone());
            let child = descendant(tree, &child, generation + 1, generations, path, left);
            path.pop();
            let Some(child) = child else { break };
            member.children.push(child);
        }
    }
    Some(member)
}

/// Given name(s) and surname of a person.
fn name_parts(tree: &Tree, xref: &str) -> (String, String) {
    let Some(name) = tree.person(xref).and_then(|p| p.names.first()) else { return ("N.".to_string(), String::new()) };
    // webtrees writes unknown names as "@P.N." and "@N.N." and marks the name in use with "*".
    let given = name.given.replace("@P.N.", "N.").replace('*', "");
    let given = given.split_whitespace().collect::<Vec<_>>().join(" ");
    let surname = name.surname.replace("@N.N.", "").trim().to_string();
    (if given.is_empty() { "N.".to_string() } else { given }, surname)
}

fn plain_name(tree: &Tree, xref: &str) -> String {
    let (given, surname) = name_parts(tree, xref);
    format!("{given} {surname}").trim().to_string()
}

/// Name and life dates of a person: birth (or else baptism) and death.
fn person_text(tree: &Tree, xref: &str) -> PersonText {
    let (given, surname) = name_parts(tree, xref);
    let mut lines = Vec::new();
    if let Some(person) = tree.person(xref) {
        if let Some(birth) = &person.birth {
            lines.push(event_text(birth, if birth.tag == "BIRT" { "*" } else { "~" }));
        }
        // Only a death, not a burial in its place.
        if let Some(death) = person.death.as_ref().filter(|e| e.tag == "DEAT") {
            lines.push(event_text(death, "†"));
        }
    }
    lines.retain(|line| !line.date.is_empty() || !line.place.is_empty());
    PersonText { given, surname, lines }
}

/// The word between a date and a place. Where the name of the place would have to be inflected
/// a comma stands instead.
fn before_place() -> &'static str {
    match i18n::lang() {
        Lang::De | Lang::En => "in",
        Lang::Fr => "à",
        Lang::Es => "en",
        Lang::It => "a",
        Lang::Ro => "în",
        _ => ",",
    }
}

/// An event for the cartouche: sign, date, place (only its first part, e.g. "Wien").
fn event_text(event: &Event, symbol: &str) -> EventText {
    let date = if event.date.first.is_some() { event.date.display() } else { String::new() };
    let place = split_place(&event.place).pop().unwrap_or_default();
    EventText { symbol: symbol.to_string(), date, prep: before_place().to_string(), place }
}

/// The marriage of a family; without one only the sign.
fn union_text(tree: &Tree, family: &str) -> EventText {
    match tree.family(family).and_then(|f| f.marriage.as_ref()) {
        Some(marriage) => event_text(marriage, "∞"),
        None => EventText { symbol: "∞".to_string(), ..EventText::default() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render;
    use crate::store::Store;

    fn demo() -> Tree {
        let store = Store::open_in_memory().unwrap();
        let id = store.import("d", "D", include_bytes!("../assets/beispiel.ged"), "").unwrap().tree_id;
        store.load(id).unwrap()
    }

    /// A tree from GEDCOM text.
    fn tree_from(text: &str) -> Tree {
        let store = Store::open_in_memory().unwrap();
        let id = store.import("t", "T", text.as_bytes(), "").unwrap().tree_id;
        store.load(id).unwrap()
    }

    fn options(kind: Kind, generations: u32, format: Format, orientation: Orientation) -> Options {
        Options { kind, generations, format, orientation, year: Some(2026), ..Options::default() }
    }

    /// The persons that have a cartouche of their own, and those named in it as partners.
    fn expected(tree: &Tree, root: &str, kind: Kind, generations: u32) -> Vec<String> {
        let mut out = vec![root.to_string()];
        let mut ring = vec![root.to_string()];
        for generation in 1..=generations {
            let mut next = Vec::new();
            for person in &ring {
                match kind {
                    Kind::Ancestors => next.extend([tree.father(person), tree.mother(person)].into_iter().flatten()),
                    Kind::Descendants => {
                        out.extend(tree.partner_families(person).into_iter().filter_map(|(_, partner)| partner));
                        next.extend(tree.children(person));
                    }
                }
            }
            if generation < generations {
                out.extend(next.iter().cloned());
            }
            ring = next;
        }
        out
    }

    /// Nothing is painted outside the sheet, every text lies inside its cartouche or
    /// medallion, and the SVG says the paper size.
    fn check(drawing: &Drawing, options: &Options, what: &str) {
        let e = &drawing.engraver;
        let (width, height) = options.sheet_mm();
        assert!(drawing.svg.starts_with(&format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}mm\" height=\"{height}mm\" viewBox=\"0 0 {width} {height}\"")), "{what}: {}", &drawing.svg[..120]);
        let b = e.c.bounds.expect("something was drawn");
        assert!(b[0] >= -0.01 && b[1] >= -0.01 && b[2] <= e.w + 0.01 && b[3] <= e.h + 0.01, "{what}: painted area {b:?} on a sheet of {} × {}", e.w, e.h);
        assert!(b[0] < 1.0 && b[1] < 1.0 && b[2] > e.w - 1.0 && b[3] > e.h - 1.0, "{what}: the paper does not cover the sheet: {b:?}");
        for (i, node) in e.nodes.iter().enumerate() {
            let (bw, bh) = e.block_size(&node.block);
            // The innermost rim lies 1.5 mm (root: 2.6 mm) inside the outline.
            let rim = if node.generation == 0 { 2.6 } else { 1.5 };
            assert!(bw <= node.w - 2.0 * rim && bh <= node.h - 2.0 * rim, "{what}: text of cartouche {i} is {bw} × {bh}, the cartouche {} × {}", node.w, node.h);
            assert!(!node.block.is_empty(), "{what}: cartouche {i} is empty");
            // The whole cartouche, tilted, with its scrolls stays inside the frame.
            let reach = (node.ow / 2.0).hypot(node.oh / 2.0 + node.ribbon);
            assert!(node.x - reach > 0.0 && node.x + reach < e.w && node.y - reach > 0.0 && node.y + reach < e.h, "{what}: cartouche {i} at {} / {} leaves the sheet", node.x, node.y);
            if let Some(med) = &node.med {
                let (mw, mh) = e.block_size(&med.lines);
                assert!(mw <= med.w - 2.0 && mh <= med.h - 1.8, "{what}: text of medallion {i} is {mw} × {mh}, the medallion {} × {}", med.w, med.h);
            }
        }
    }

    /// A made-up family in which every ancestor is known.
    fn full_tree(generations: u32) -> Tree {
        let given_m = ["Johann", "Franz Xaver", "Karl", "Leopold", "Anton", "Josef", "Matthias", "Georg", "Wenzel", "Ignaz"];
        let given_f = ["Maria Anna", "Theresia", "Katharina", "Elisabeth", "Barbara", "Rosalia", "Magdalena", "Juliana", "Franziska", "Aloisia"];
        let surnames = ["Baumgartner", "Winkler", "Dvořák", "Hofer", "Steiner", "Moser", "Kowalski", "Lang", "Huber", "Nagy", "Schwarzenberger", "Pichler"];
        let places = ["Linz, Oberösterreich", "Wien", "Steyr", "Brünn, Mähren", "Sankt Georgen an der Gusen", "Graz", "Salzburg", "Krakau"];
        let mut ged = String::from("0 HEAD\n1 CHAR UTF-8\n");
        let count = (1u32 << generations) - 1;
        for n in 1..=count {
            let generation = 32 - n.leading_zeros();
            let male = n == 1 || n % 2 == 0;
            let given = if male { given_m[(n as usize * 7) % 10] } else { given_f[(n as usize * 3) % 10] };
            let surname = surnames[(if male { n } else { n * 5 + 1 }) as usize % 12];
            let year = 1990 - 28 * generation as i32 - (n % 5) as i32;
            ged.push_str(&format!("0 @I{n}@ INDI\n1 NAME {given} /{surname}/\n1 SEX {}\n1 BIRT\n2 DATE {} {} {year}\n2 PLAC {}\n", if male { "M" } else { "F" }, n % 27 + 1, ["JAN", "MAR", "MAY", "SEP", "NOV"][n as usize % 5], places[n as usize % 8]));
            if generation > 3 || n % 3 == 0 {
                ged.push_str(&format!("1 DEAT\n2 DATE {} {} {}\n2 PLAC {}\n", n % 26 + 2, ["FEB", "APR", "JUN", "OCT", "DEC"][n as usize % 5], year + 61 + (n % 23) as i32, places[(n as usize + 3) % 8]));
            }
            if n > 1 {
                ged.push_str(&format!("1 FAMS @F{}@\n", n / 2));
            }
            if 2 * n + 1 <= count {
                ged.push_str(&format!("1 FAMC @F{n}@\n"));
            }
        }
        for n in 1..=count / 2 {
            let generation = 32 - n.leading_zeros();
            ged.push_str(&format!("0 @F{n}@ FAM\n1 HUSB @I{}@\n1 WIFE @I{}@\n1 CHIL @I{n}@\n", 2 * n, 2 * n + 1));
            if n % 7 != 3 {
                ged.push_str(&format!("1 MARR\n2 DATE {} {} {}\n2 PLAC {}\n", n % 25 + 3, ["FEB", "MAY", "JUL", "OCT"][n as usize % 4], 1990 - 28 * generation as i32 - 3, places[(n as usize + 5) % 8]));
            }
        }
        ged.push_str("0 TRLR\n");
        tree_from(&ged)
    }

    /// A crown that is full to the last twig: every ancestor known, long names and places.
    #[test]
    fn a_full_tree_of_ancestors_is_drawn() {
        for (generations, format, orientation) in [
            (3, Format::A2, Orientation::Landscape),
            (4, Format::A3, Orientation::Portrait),
            (4, Format::A4, Orientation::Landscape),
            (5, Format::A1, Orientation::Landscape),
            (6, Format::A1, Orientation::Portrait),
            (7, Format::A0, Orientation::Landscape),
        ] {
            let tree = full_tree(generations);
            let options = options(Kind::Ancestors, generations, format, orientation);
            let what = format!("full tree, {generations} generations, {} {:?}", format.name(), orientation);
            let drawing = draw(&tree, "I1", &options).unwrap();
            check(&drawing, &options, &what);
            assert_eq!(drawing.engraver.nodes.len(), (1usize << generations) - 1, "{what}");
            // Every couple has its medallion or, without a marriage, none.
            let medallions = drawing.engraver.nodes.iter().filter(|node| node.med.is_some()).count();
            assert!(medallions > 0 && medallions <= (1usize << (generations - 1)) - 1, "{what}: {medallions} medallions");
        }
    }

    #[test]
    fn both_kinds_draw_the_demo_family() {
        let tree = demo();
        for (kind, root) in [(Kind::Ancestors, "I30"), (Kind::Descendants, "I1")] {
            for generations in GENERATIONS {
                for (format, orientation) in [
                    (Format::A1, Orientation::Landscape),
                    (Format::A0, Orientation::Landscape),
                    (Format::A2, Orientation::Portrait),
                    (Format::A3, Orientation::Landscape),
                    (Format::A3, Orientation::Portrait),
                    (Format::A4, Orientation::Landscape),
                ] {
                    let options = options(kind, generations, format, orientation);
                    let what = format!("{kind:?} {generations} {format:?} {orientation:?}");
                    let drawing = draw(&tree, root, &options).unwrap_or_else(|e| panic!("{what}: {e}"));
                    check(&drawing, &options, &what);
                    // Every person appears: the cartouches, and the names in the SVG.
                    let persons = expected(&tree, root, kind, generations);
                    let partners: usize = drawing.engraver.nodes.iter().map(|n| if kind == Kind::Descendants { n.spouses.len() } else { 0 }).sum();
                    assert_eq!(drawing.engraver.nodes.len() + partners, persons.len(), "{what}");
                    for person in &persons {
                        let (given, surname) = name_parts(&tree, person);
                        for word in given.split_whitespace().chain(std::iter::once(surname.to_uppercase().as_str())) {
                            assert!(drawing.svg.contains(&format!(">{word}")) || drawing.svg.contains(&format!(" {word}")), "{what}: {word} ({person}) is missing");
                        }
                    }
                    let surnames = drawing.svg.matches(">BAUMGARTNER</text>").count();
                    let wanted = persons.iter().filter(|p| name_parts(&tree, p).1 == "Baumgartner").count();
                    assert_eq!(surnames, wanted, "{what}");
                }
            }
        }
    }

    #[test]
    fn titles_and_texts_are_those_of_the_original() {
        let tree = demo();
        let ancestors = options(Kind::Ancestors, 5, Format::A1, Orientation::Landscape);
        assert_eq!(automatic_titles(&tree, "I30", &ancestors), ("Ahnenbaum von Lukas Baumgartner".to_string(), "Vorfahren in 5 Generationen".to_string()));
        let descendants = options(Kind::Descendants, 4, Format::A1, Orientation::Landscape);
        assert_eq!(automatic_titles(&tree, "I1", &descendants), ("Stammbaum der Familie Baumgartner".to_string(), "Die Nachkommen von Johann Baumgartner".to_string()));
        assert_eq!(file_stem(&tree, "I30", &ancestors), "Lukas-Baumgartner-A1");

        let svg = svg(&tree, "I1", &descendants).unwrap();
        // The subtitle is set in capitals, the legend keeps its wide gaps.
        assert!(svg.contains(">Stammbaum der Familie Baumgartner</text>"));
        assert!(svg.contains(">DIE NACHKOMMEN VON JOHANN BAUMGARTNER</text>"));
        assert!(svg.contains(">* geboren   ~ getauft   † gestorben   ∞ verheiratet</text>"));
        assert!(svg.contains(">Quelle: D</text>"));
        // Life dates in German, the place is its first part only.
        assert!(svg.contains(">* 12. März 1795 in Linz</text>"), "birth of the root person");
        assert!(svg.contains(">† 3. November 1862 in Linz</text>"));
        assert!(svg.contains(">2026</text>"), "the year on the field stone");
        assert!(!svg.contains("Oberösterreich"));

        // A title of one's own replaces the automatic one and is cut at its longest length.
        let own = Options { title: "Die Baumgartner aus Linz & Steyr".into(), subtitle: "x".repeat(400), ..descendants.clone() };
        let svg = super::svg(&tree, "I1", &own).unwrap();
        assert!(svg.contains(">Die Baumgartner aus Linz &amp; Steyr</text>"));
        assert!(svg.contains(&format!(">{}</text>", "X".repeat(MAX_SUBTITLE_CHARS))));
        assert!(!svg.contains(&"X".repeat(MAX_SUBTITLE_CHARS + 1)));
    }

    #[test]
    fn the_drawing_is_the_same_every_time_and_white_paper_has_no_stains() {
        let tree = demo();
        let options = options(Kind::Ancestors, 4, Format::A2, Orientation::Landscape);
        let first = svg(&tree, "I30", &options).unwrap();
        assert_eq!(first, svg(&tree, "I30", &options).unwrap());
        assert!(first.contains("fill=\"#f6edd6\""), "parchment");
        let white = svg(&tree, "I30", &Options { paper: Paper::White, ..options }).unwrap();
        assert!(white.contains("fill=\"#ffffff\"") && !white.contains("#f6edd6") && !white.contains("opacity"));
    }

    #[test]
    fn a_person_without_relatives_and_an_unknown_person() {
        let tree = tree_from("0 @I1@ INDI\n1 NAME Anna /Huber/\n1 BIRT\n2 DATE ABT 1850\n0 @I2@ INDI\n");
        for kind in Kind::ALL {
            for format in Format::ALL {
                let options = Options { kind, format, year: Some(2026), ..Options::default() };
                let drawing = draw(&tree, "I1", &options).unwrap();
                check(&drawing, &options, &format!("{kind:?} {format:?}"));
                assert_eq!(drawing.engraver.nodes.len(), 1);
                assert!(drawing.svg.contains(">Anna</text>") && drawing.svg.contains(">HUBER</text>") && drawing.svg.contains(">* um 1850</text>"));
            }
            // A person without a name gets "N." as in the original.
            let nameless = svg(&tree, "I2", &Options { kind, ..Options::default() }).unwrap();
            assert!(nameless.contains(">N.</text>"));
            let error = svg(&tree, "I99", &Options { kind, ..Options::default() }).unwrap_err();
            assert_eq!(error, "Die Person I99 gibt es in diesem Stammbaum nicht.");
        }
        // Generations outside the range of the form are brought into it.
        let demo = demo();
        let few = draw(&demo, "I30", &Options { generations: 0, ..Options::default() }).unwrap();
        assert_eq!(few.engraver.depth, 1);
        let many = draw(&demo, "I30", &Options { generations: 99, ..Options::default() }).unwrap();
        assert!(many.engraver.depth <= 6);
    }

    /// Somebody with this many children, each with this many again, and so on.
    fn wide_tree(children: &[usize]) -> Tree {
        let mut ged = String::from("0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Johann /Viele/\n1 FAMS @F1@\n1 BIRT\n2 DATE 1700\n");
        let (mut ring, mut next) = (vec![1usize], 2usize);
        for (generation, &count) in children.iter().enumerate() {
            let mut born = Vec::new();
            for parent in ring {
                ged.push_str(&format!("0 @F{parent}@ FAM\n1 HUSB @I{parent}@\n"));
                for n in next..next + count {
                    ged.push_str(&format!("1 CHIL @I{n}@\n"));
                    born.push((n, parent));
                }
                next += count;
            }
            for (n, parent) in &born {
                ged.push_str(&format!("0 @I{n}@ INDI\n1 NAME Franz Xaver /Viele/\n1 FAMC @F{parent}@\n1 FAMS @F{n}@\n1 BIRT\n2 DATE 3 MAY {}\n2 PLAC Linz\n", 1730 + 30 * generation));
            }
            ring = born.iter().map(|b| b.0).collect();
        }
        tree_from(&ged)
    }

    /// Too many children or partners: the trunk stays narrower than the sheet, what has no
    /// room is left out, and the sheet says so.
    #[test]
    fn a_family_too_big_for_the_sheet_is_shortened() {
        let options = options(Kind::Descendants, 7, Format::A1, Orientation::Landscape);
        // 1 + 8 + 64 + 384 persons.
        let drawing = draw(&wide_tree(&[8, 8, 6]), "I1", &options).unwrap();
        assert_eq!(drawing.engraver.nodes.len(), 73);
        assert!(drawing.svg.contains("gezeigt sind 3 von 7 Generationen"));
        let drawing = draw(&wide_tree(&[MAX_PERSONS + 50]), "I1", &options).unwrap();
        assert_eq!(drawing.engraver.nodes.len(), MAX_PERSONS);
        assert!(drawing.svg.contains(&format!("gezeigt sind die ersten {MAX_PERSONS}.")));
        let few = draw(&wide_tree(&[60]), "I1", &options).unwrap();
        assert!(!few.svg.contains("gezeigt sind"));
        for engraver in [&drawing.engraver, &few.engraver] {
            assert!(engraver.trunk_top < engraver.w * 0.25, "the trunk is {} wide on {}", engraver.trunk_top, engraver.w);
            assert!(engraver.fork.iter().all(|f| f.1.abs() < engraver.trunk_top));
        }

        let mut ged = String::from("0 @I1@ INDI\n1 NAME Anton /Oft/\n1 SEX M\n");
        for n in 1..=60 {
            ged.push_str(&format!("1 FAMS @F{n}@\n"));
        }
        for n in 1..=60 {
            ged.push_str(&format!("0 @W{n}@ INDI\n1 NAME Frau{n} /Oft/\n1 FAMS @F{n}@\n0 @F{n}@ FAM\n1 HUSB @I1@\n1 WIFE @W{n}@\n1 MARR\n2 DATE {}\n2 PLAC Linz\n", 1800 + n));
        }
        let tree = tree_from(&ged);
        for format in Format::ALL {
            let options = Options { format, ..options.clone() };
            let drawing = draw(&tree, "I1", &options).unwrap();
            check(&drawing, &options, format.name());
            assert!(drawing.svg.contains(">und 52 weitere</text>"));
        }
    }

    /// Names and places without an end are cut, so that the cartouche keeps its size.
    #[test]
    fn endless_names_stay_in_their_cartouche() {
        for name in ["W".repeat(10_000), "Maria ".repeat(2_000), "Donaudampfschifffahrt".repeat(15)] {
            let tree = tree_from(&format!(
                "0 @I1@ INDI\n1 NAME {name} /{name}/\n1 FAMS @F1@\n1 BIRT\n2 DATE (keine Ahnung)\n2 PLAC {name}\n0 @I2@ INDI\n1 NAME {name} /{name}/\n1 FAMS @F1@\n1 FAMC @F2@\n1 DEAT\n2 PLAC {name}\n0 @F1@ FAM\n1 HUSB @I1@\n1 WIFE @I2@\n1 MARR\n2 DATE 1900\n2 PLAC {name}\n0 @F2@ FAM\n1 HUSB @I1@\n1 CHIL @I2@\n1 MARR\n2 DATE 1900\n2 PLAC {name}\n"
            ));
            for (kind, root) in [(Kind::Descendants, "I1"), (Kind::Ancestors, "I2")] {
                for format in [Format::A0, Format::A3, Format::A4] {
                    let options = options(kind, 3, format, Orientation::Portrait);
                    let drawing = draw(&tree, root, &options).unwrap();
                    check(&drawing, &options, &format!("{:.10}… {kind:?} {format:?}", name));
                    assert!(!file_stem(&tree, root, &options).is_empty() && file_stem(&tree, root, &options).len() < 200);
                }
            }
        }
    }

    #[test]
    fn a_loop_in_the_data_ends() {
        // A person who is the own grandchild.
        let tree = tree_from(
            "0 @I1@ INDI\n1 NAME A /X/\n1 FAMS @F1@\n1 FAMC @F2@\n0 @I2@ INDI\n1 NAME B /X/\n1 FAMC @F1@\n1 FAMS @F2@\n0 @F1@ FAM\n1 HUSB @I1@\n1 CHIL @I2@\n0 @F2@ FAM\n1 HUSB @I2@\n1 CHIL @I1@\n",
        );
        for kind in Kind::ALL {
            let options = Options { kind, generations: 7, year: Some(2026), ..Options::default() };
            let drawing = draw(&tree, "I1", &options).unwrap();
            check(&drawing, &options, &format!("{kind:?}"));
        }
    }

    #[test]
    fn pdf_and_png_can_be_made() {
        let tree = demo();
        let out = std::env::var_os("TREECRAFT_TEST_OUT").map(std::path::PathBuf::from);
        for (name, kind, root, generations) in [("kupferstich-ahnen", Kind::Ancestors, "I30", 5), ("kupferstich-nachkommen", Kind::Descendants, "I1", 4)] {
            let options = options(kind, generations, Format::A1, Orientation::Landscape);
            let svg = svg(&tree, root, &options).unwrap();
            let pdf = render::pdf_from_svg(&svg).unwrap();
            assert!(pdf.starts_with(b"%PDF-"), "{name}");
            let text = String::from_utf8_lossy(&pdf);
            // The page is A1 (841 × 594 mm in points) and the fonts are embedded.
            assert!(text.contains("2383.9") && text.contains("1683.7"), "{name}: the page size is not A1");
            for font in ["EBGaramond-Regular", "EBGaramond-Italic", "EBGaramond-SemiBold", "PinyonScript"] {
                assert!(text.contains(font), "{name}: {font} is not in the PDF");
            }
            let png = render::png_from_svg(&svg, 2400).unwrap();
            assert!(png.starts_with(&[0x89, b'P', b'N', b'G']), "{name}");
            if let Some(dir) = &out {
                std::fs::create_dir_all(dir).unwrap();
                std::fs::write(dir.join(format!("{name}.png")), &png).unwrap();
                std::fs::write(dir.join(format!("{name}.pdf")), &pdf).unwrap();
                // Small sheets, where the title has the least room.
                for (sheet, format, orientation) in [("a4-quer", Format::A4, Orientation::Landscape), ("a4-hoch", Format::A4, Orientation::Portrait), ("a3-quer", Format::A3, Orientation::Landscape), ("a2-hoch", Format::A2, Orientation::Portrait)] {
                    let small = super::svg(&tree, root, &Options { format, orientation, ..options.clone() }).unwrap();
                    std::fs::write(dir.join(format!("{name}-{sheet}.png")), render::png_from_svg(&small, 2000).unwrap()).unwrap();
                }
            }
        }
    }

    /// Robustness with a real file, if it is there. Nothing of it is printed or written:
    /// the messages name persons by their position in the file only.
    #[test]
    fn real_data_draws_without_trouble() {
        let Some(path) = crate::testdata::real_files().into_iter().next() else { return };
        let Ok(bytes) = std::fs::read(path) else { return };
        let store = Store::open_in_memory().unwrap();
        let Ok(imported) = store.import("r", "R", &bytes, "") else { panic!("real data: the file could not be imported") };
        let tree = store.load(imported.tree_id).unwrap();
        let persons: Vec<String> = tree.of_type(crate::model::RecordType::Individual).map(|r| r.xref().to_string()).collect();
        assert!(!persons.is_empty());
        let every = (persons.len() / 30).max(1);
        let mut drawn = 0;
        for (position, person) in persons.iter().enumerate().step_by(every) {
            for kind in Kind::ALL {
                let options = Options { kind, generations: 5, year: Some(2026), ..Options::default() };
                let Ok(drawing) = draw(&tree, person, &options) else { panic!("real data: person {position}, {kind:?}: no drawing") };
                let e = &drawing.engraver;
                let b = e.c.bounds.unwrap();
                assert!(b[0] >= -0.01 && b[1] >= -0.01 && b[2] <= e.w + 0.01 && b[3] <= e.h + 0.01, "real data: person {position}, {kind:?}: painted area {b:?}");
                assert!(e.nodes.iter().all(|n| n.x.is_finite() && n.y.is_finite() && n.w > 0.0 && n.h > 0.0), "real data: person {position}, {kind:?}: a cartouche has no place");
                if drawn % 12 == 0 {
                    let png = render::png_from_svg(&drawing.svg, 700);
                    assert!(matches!(&png, Ok(p) if p.starts_with(&[0x89, b'P', b'N', b'G'])), "real data: person {position}, {kind:?}: the SVG cannot be rendered");
                }
                drawn += 1;
            }
        }
        eprintln!("real data: {drawn} drawings of {} persons checked", persons.len());
    }
}
