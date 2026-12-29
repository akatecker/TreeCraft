//! The old map ("OldMap"): the places of the ancestors of a person on a map drawn in the
//! style of the 17th and 18th century, as a drawing for a sheet of paper.
//!
//! Lands are named without borders; mountains, forests, rivers and lakes are drawn, towns
//! are small views of churches, castles and houses. Every place of the ancestors is a dot:
//! its area follows the number of ancestors who lived there, its colours the lines of the
//! four grandparents. Capitals and regional capitals are always on the map, with today's
//! German names.
//!
//! Ported from the webtrees module "oldmap" of the same author (GPL-3.0-or-later):
//! this file is what `module.php` does there (the options, the ancestors, their places and
//! coordinates, the texts), `oldmap/render.rs`, `draw.rs` and `decor.rs` are its
//! `MapRenderer.php`, `oldmap/geo.rs` holds its geographic data.
//!
//! Where this differs from the module on purpose (each marked in the code):
//! - coordinates are also taken from the same place elsewhere in the tree (the way
//!   TreeCraft keeps them), before the table of locations is asked;
//! - there is no filter for privacy, TreeCraft has none;
//! - the projection also holds south of and on the equator and near the poles;
//! - the text beside a bar of the scale stays in its box (in the module it can run across
//!   the frame);
//! - the drawing is an SVG: hatching and long lines are cut to the map by calculation
//!   instead of by clipping paths, which gives the same picture.

mod canvas;
mod decor;
mod draw;
mod geo;
mod geo_curated;
mod render;

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::Datelike;

use crate::chart::shortened;
use crate::date::GedDate;
use crate::gedcom::Node;
use crate::model::Tree;
use crate::places::{Locations, parse_degrees, split_place};

pub use render::{Dot, Drawing};

/// The name of the report.
pub const TITLE: &str = "OldMap";
/// What the report is, for the user.
pub const DESCRIPTION: &str = "Eine alte Landkarte im Stil des 17. und 18. Jahrhunderts: Länder ohne Grenzen benannt, Gebirge, Wälder, Flüsse und Seen von Hand gezeichnet, Städte als kleine Ansichten aus Kirchen, Burgen und Häusern. Darauf die Orte der Vorfahren als farbige Punkte: die Fläche zeigt, wie viele Vorfahren dort lebten, die Farben die vier Linien der Großeltern.";

/// The generations that can be chosen; the person counts as the first.
pub const GENERATIONS_MIN: u32 = 2;
pub const GENERATIONS_MAX: u32 = 10;
pub const GENERATIONS_DEFAULT: u32 = 6;
/// The hint below the choice of the generations.
pub const GENERATIONS_HINT: &str = "Die gewählte Person ist die erste Generation. Auf der Karte erscheinen nur Orte mit Koordinaten (am Ort selbst oder in der Ortstabelle).";
/// The label of the option `towns`.
pub const TOWNS_LABEL: &str = "Auch kleinere Städte zeigen (Haupt- und Gebietshauptorte erscheinen immer)";
/// The longest title and subtitle (in characters); longer ones are cut.
pub const TITLE_MAX: usize = 120;
pub const SUBTITLE_MAX: usize = 160;
/// What stands in the fields for title and subtitle while they are empty.
pub const TITLE_PLACEHOLDER: &str = "automatisch, z. B. „Landkarte der Vorfahren“";
pub const SUBTITLE_PLACEHOLDER: &str = "automatisch";

/// The paper size.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Format {
    A4,
    A3,
    #[default]
    A2,
    A1,
    /// Not offered by the module: a page as wide as a plotter roll of 610 mm with the A1
    /// map enlarged into it, all of it clear of the margin of the plotter (see `paper`).
    Roll610,
    A0,
    /// The same for a roll of 914 mm, with the A0 map.
    Roll914,
}

impl Format {
    pub const ALL: [Format; 7] = [Format::A4, Format::A3, Format::A2, Format::A1, Format::Roll610, Format::A0, Format::Roll914];

    /// Short and long side in mm.
    pub fn size(self) -> (f64, f64) {
        match self {
            Format::A4 => (210.0, 297.0),
            Format::A3 => (297.0, 420.0),
            Format::A2 => (420.0, 594.0),
            Format::A1 => (594.0, 841.0),
            Format::A0 => (841.0, 1189.0),
            Format::Roll610 | Format::Roll914 => {
                let roll = self.roll().expect("a roll format");
                (roll.short, roll.long)
            }
        }
    }

    /// For a roll format: the A format whose map is enlarged.
    pub fn base(self) -> Option<Format> {
        match self {
            Format::Roll914 => Some(Format::A0),
            Format::Roll610 => Some(Format::A1),
            _ => None,
        }
    }

    /// For a roll format: the page and the factor of the enlargement. The whole sheet –
    /// the line below the frame too – lies inside the margin of the plotter.
    pub fn roll(self) -> Option<crate::paper::RollSheet> {
        use crate::paper::{PRINTER_MARGIN_MM, ROLL_NARROW_MM, ROLL_WIDE_MM, roll_sheet};
        let width = match self {
            Format::Roll914 => ROLL_WIDE_MM,
            Format::Roll610 => ROLL_NARROW_MM,
            _ => return None,
        };
        Some(roll_sheet(width, self.base()?.size(), 0.0, PRINTER_MARGIN_MM))
    }

    pub fn name(self) -> &'static str {
        match self {
            Format::A4 => "A4",
            Format::A3 => "A3",
            Format::A2 => "A2",
            Format::A1 => "A1",
            Format::A0 => "A0",
            Format::Roll610 => "Rolle 610",
            Format::Roll914 => "Rolle 914",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Format::A4 => "A4 (210 × 297 mm)",
            Format::A3 => "A3 (297 × 420 mm)",
            Format::A2 => "A2 (420 × 594 mm)",
            Format::A1 => "A1 (594 × 841 mm)",
            Format::A0 => "A0 (841 × 1189 mm)",
            Format::Roll610 => "Plotterrolle 610 mm (610 × 860 mm, A1 vergrößert)",
            Format::Roll914 => "Plotterrolle 914 mm (914 × 1289 mm, A0 vergrößert)",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Orientation {
    /// Whatever suits the map.
    #[default]
    Auto,
    Landscape,
    Portrait,
}

impl Orientation {
    pub const ALL: [Orientation; 3] = [Orientation::Auto, Orientation::Landscape, Orientation::Portrait];

    pub fn label(self) -> &'static str {
        match self {
            Orientation::Auto => "automatisch (passend zur Karte)",
            Orientation::Landscape => "Querformat",
            Orientation::Portrait => "Hochformat",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Paper {
    /// The tone of parchment, with faint stains.
    #[default]
    Parchment,
    /// White, for printing on tinted paper.
    White,
}

impl Paper {
    pub const ALL: [Paper; 2] = [Paper::Parchment, Paper::White];

    pub fn label(self) -> &'static str {
        match self {
            Paper::Parchment => "Pergamentton",
            Paper::White => "weiß (zum Druck auf getöntem Papier)",
        }
    }
}

/// What the setup form of the module offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// How many generations, the person included (`GENERATIONS_MIN`..=`GENERATIONS_MAX`;
    /// other values are brought into this range).
    pub generations: u32,
    pub format: Format,
    pub orientation: Orientation,
    pub paper: Paper,
    /// Smaller towns too; capitals and regional capitals always appear.
    pub towns: bool,
    /// Empty: "Landkarte der Vorfahren".
    pub title: String,
    /// Empty: "von <name> · in <n> Generationen".
    pub subtitle: String,
    /// The day the map says it was drawn on (year, month, day); `None` is today.
    pub date: Option<(i32, u32, u32)>,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            generations: GENERATIONS_DEFAULT,
            format: Format::default(),
            orientation: Orientation::default(),
            paper: Paper::default(),
            towns: true,
            title: String::new(),
            subtitle: String::new(),
            date: None,
        }
    }
}

// Events of a life with a place (birth first, death last).
const BIRTH: [&str; 3] = ["BIRT", "CHR", "BAPM"];
const MIDDLE: [&str; 8] = ["RESI", "CENS", "OCCU", "EMIG", "IMMI", "NATU", "EDUC", "MARR"];
const DEATH: [&str; 3] = ["DEAT", "BURI", "CREM"];

const MONTHS: [&str; 12] = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"];

/// The ancestors with their numbers after Kekulé (the person 1, the father 2n, the mother
/// 2n+1). Somebody who occurs more than once counts with the smallest number.
fn ancestors(tree: &Tree, root: &str, generations: u32) -> BTreeMap<u32, String> {
    let mut result = BTreeMap::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut level: BTreeMap<u32, String> = BTreeMap::from([(1, root.to_string())]);
    for _ in 0..generations {
        if level.is_empty() {
            break;
        }
        let mut next = BTreeMap::new();
        for (n, xref) in level {
            if !seen.insert(xref.clone()) {
                continue;
            }
            // The first family in which the person is a child, as in the module.
            if let Some((_, father, mother)) = tree.parent_families(&xref).into_iter().next() {
                for (k, parent) in [(2 * n, father), (2 * n + 1, mother)] {
                    if let Some(parent) = parent.filter(|p| tree.person(p).is_some()) {
                        next.insert(k, parent);
                    }
                }
            }
            result.insert(n, xref);
        }
        level = next;
    }
    result
}

/// Finds the coordinates of the places.
struct Finder<'a> {
    locations: &'a Locations,
    /// Coordinates written at a place somewhere in the GEDCOM data, by the place as written.
    own: HashMap<String, (f64, f64)>,
    cache: HashMap<String, Option<(f64, f64)>>,
}

/// Coordinates that are a point on the earth (a file can say anything, even "N9999").
pub(crate) fn valid(lat: f64, lon: f64) -> bool {
    lat.is_finite() && lon.is_finite() && (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)
}

impl Finder<'_> {
    /// Latitude and longitude of an event: from its own `MAP` lines first, then from the
    /// same place elsewhere in the tree (TreeCraft treats a place as one thing), then from
    /// the table of locations – if need be from the place one level up, as the module does
    /// with the geographic data of webtrees.
    fn location(&mut self, fact: &Node) -> Option<(f64, f64)> {
        let place = fact.child("PLAC")?;
        if let Some(map) = place.child("MAP") {
            if let (Some(lat), Some(lon)) = (parse_degrees(&map.child_text("LATI")), parse_degrees(&map.child_text("LONG"))) {
                if valid(lat, lon) {
                    return Some((lat, lon));
                }
            }
        }
        let name = place.text().trim().to_string();
        if name.is_empty() {
            return None;
        }
        if let Some(found) = self.cache.get(&name) {
            return *found;
        }
        let path = split_place(&name);
        let mut found = self.own.get(&name).copied();
        if found.is_none() {
            found = self.locations.exact(&path);
        }
        if found.is_none() && path.len() > 1 {
            found = self.locations.exact(&path[..path.len() - 1]);
        }
        let found = found.filter(|c| valid(c.0, c.1));
        self.cache.insert(name, found);
        found
    }
}

/// The first part of the name of a place without an addition in brackets:
/// "Brünn (Brno), Mähren" becomes "Brünn".
fn place_name(place: &str) -> String {
    let first = place.split(',').next().unwrap_or("").trim().to_string();
    let mut short = String::new();
    let mut depth = 0;
    for c in first.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth > 0 => {
                depth -= 1;
                short.push(' ');
            }
            _ if depth == 0 => short.push(c),
            _ => {}
        }
    }
    let short = short.split_whitespace().collect::<Vec<_>>().join(" ");
    if !short.is_empty() && depth == 0 { short } else { first }
}

/// The places of a life in the order of time, with coordinates: the birth (the baptism only
/// if no birth has a place), what lies between by its date, the death (or the burial).
fn stations(tree: &Tree, xref: &str, finder: &mut Finder) -> Vec<render::Station> {
    let Some(node) = tree.node(xref) else { return Vec::new() };
    let mut facts: Vec<&Node> = node.children.iter().collect();
    if let Some(person) = tree.person(xref) {
        for family in &person.fams {
            if let Some(family) = tree.node(family) {
                facts.extend(family.children_of("MARR"));
            }
        }
    }
    // webtrees hands the events over sorted, the birth before the baptism and the death
    // before the burial; the same order is made here by the kind of the event.
    let mut birth: Vec<(usize, render::Station)> = Vec::new();
    let mut middle: Vec<(i32, render::Station)> = Vec::new();
    let mut death: Vec<(usize, render::Station)> = Vec::new();
    for fact in facts {
        let tag = fact.tag.as_str();
        let (b, m, d) = (BIRTH.iter().position(|t| *t == tag), MIDDLE.contains(&tag), DEATH.iter().position(|t| *t == tag));
        if b.is_none() && !m && d.is_none() {
            continue;
        }
        let Some((lat, lon)) = finder.location(fact) else { continue };
        let station = render::Station { lon, lat, place: shortened(place_name(&fact.child_text("PLAC")), NAME_MAX) };
        if let Some(order) = b {
            birth.push((order, station));
        } else if let Some(order) = d {
            death.push((order, station));
        } else if let Some((day, _)) = GedDate::parse(&fact.child_text("DATE")).jd_range() {
            middle.push((day, station));
        }
    }
    birth.sort_by_key(|s| s.0);
    middle.sort_by_key(|s| s.0);
    death.sort_by_key(|s| s.0);
    let mut out: Vec<render::Station> = Vec::new();
    out.extend(birth.into_iter().next().map(|s| s.1));
    out.extend(middle.into_iter().map(|s| s.1));
    out.extend(death.into_iter().next().map(|s| s.1));
    out
}

/// The name at birth: the first name that is not a married name.
fn surname(tree: &Tree, xref: &str) -> String {
    let mut first = String::new();
    if let Some(node) = tree.node(xref) {
        for name in node.children_of("NAME") {
            let kind = name.child_text("TYPE").trim().to_lowercase();
            if kind == "married" {
                continue;
            }
            let value = name.text();
            let Some(a) = value.find('/') else { continue };
            let Some(len) = value[a + 1..].find('/') else { continue };
            let sur = value[a + 1..a + 1 + len].trim();
            if sur.is_empty() {
                continue;
            }
            if kind == "birth" || kind == "maiden" {
                return sur.to_string();
            }
            if first.is_empty() {
                first = sur.to_string();
            }
        }
    }
    if !first.is_empty() {
        return first;
    }
    let sur = tree.person(xref).and_then(|p| p.names.first()).map(|n| n.surname.trim().to_string()).unwrap_or_default();
    if sur.is_empty() { "…".to_string() } else { sur }
}

/// Given name and surname without decoration.
fn plain_name(tree: &Tree, xref: &str) -> String {
    let name = tree.person(xref).and_then(|p| p.names.first()).cloned().unwrap_or_default();
    let given = name.given.replace('*', "");
    let given = given.trim();
    format!("{} {}", if given.is_empty() { "N." } else { given }, name.surname.trim()).trim().to_string()
}

fn cut(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect()
}

/// The longest names of persons, places and trees in the texts of the map.
const NAME_MAX: usize = 60;



/// Everything the drawing needs, taken from the tree.
fn data(tree: &Tree, locations: &Locations, root: &str, options: &Options) -> Result<render::Data, String> {
    if tree.person(root).is_none() {
        return Err(format!("Die Person „{root}“ gibt es in diesem Stammbaum nicht."));
    }
    let generations = options.generations.clamp(GENERATIONS_MIN, GENERATIONS_MAX);
    let mut finder = Finder {
        locations,
        own: crate::places::places(tree).into_iter().filter_map(|p| p.own_coords.map(|c| (p.full, c))).collect(),
        cache: HashMap::new(),
    };
    let ancestors = ancestors(tree, root, generations);
    let mut persons = Vec::new();
    let mut unlocated = 0;
    for (n, xref) in &ancestors {
        let stations = stations(tree, xref, &mut finder);
        if stations.is_empty() {
            unlocated += 1;
        }
        persons.push(render::Person { n: *n, stations });
    }

    let name = shortened(plain_name(tree, root), NAME_MAX);
    let title = cut(&options.title, TITLE_MAX);
    let subtitle = cut(&options.subtitle, SUBTITLE_MAX);
    let (year, month, day) = options.date.unwrap_or_else(|| {
        let today = chrono::Local::now().date_naive();
        (today.year(), today.month(), today.day())
    });
    let records = if tree.info.title.trim().is_empty() { tree.info.name.trim() } else { tree.info.title.trim() };
    let records = shortened(records.to_string(), NAME_MAX);
    let drawn = format!("Gezeichnet am {day}. {} {year}", MONTHS[(month.clamp(1, 12) - 1) as usize]);

    // The lines of the four grandparents, named after their names at birth.
    let mut lines = Vec::new();
    for (n, who) in [(4, "Großvater väterlicherseits"), (5, "Großmutter väterlicherseits"), (6, "Großvater mütterlicherseits"), (7, "Großmutter mütterlicherseits")] {
        if let Some(xref) = ancestors.get(&n) {
            lines.push((n as u8, format!("Linie {} ({who})", shortened(surname(tree, xref), NAME_MAX))));
        }
    }
    lines.push((0, format!("{name} und Eltern")));

    Ok(render::Data {
        title: if title.is_empty() { "Landkarte der Vorfahren".to_string() } else { title },
        subtitle: if subtitle.is_empty() { format!("von {name} · in {generations} {}", if generations == 1 { "Generation" } else { "Generationen" }) } else { subtitle },
        anno: format!("Gezeichnet Anno {year}"),
        footer: if records.is_empty() { drawn } else { format!("{drawn} nach den Familiendaten von {records}") },
        persons,
        legend: render::Legend {
            heading: "Erklärung".to_string(),
            size: "Vorfahren, die dort lebten".to_string(),
            lines,
            town: "Stadt (Haupt- und Gebietshauptorte immer)".to_string(),
            unlocated: match unlocated {
                0 => String::new(),
                1 => "1 Person ohne Ort mit Koordinaten".to_string(),
                n => format!("{n} Personen ohne Ort mit Koordinaten"),
            },
            far: "Außerhalb der Karte:".to_string(),
            source: "Flüsse, Seen und Küsten: Natural Earth".to_string(),
        },
        miles: "Gemeine deutsche Meilen (15 auf einen Grad)".to_string(),
        km: "Kilometer".to_string(),
    })
}

/// The map with what stands on it: the drawing, the size of the sheet, the dots, the places
/// that are too far away and the number of ancestors without a place with coordinates.
pub fn map(tree: &Tree, locations: &Locations, root: &str, options: &Options) -> Result<Drawing, String> {
    let data = data(tree, locations, root, options)?;
    let setup = render::Setup {
        format: options.format.base().unwrap_or(options.format).size(),
        landscape: match options.orientation {
            Orientation::Auto => None,
            Orientation::Landscape => Some(true),
            Orientation::Portrait => Some(false),
        },
        white: options.paper == Paper::White,
        towns: options.towns,
    };
    let mut drawing = render::render(&data, setup);
    if let Some(roll) = options.format.roll() {
        // The map of the A format, enlarged into the middle of the page for the roll.
        let k = roll.scale;
        let (width, height) = if drawing.width > drawing.height { (roll.long, roll.short) } else { (roll.short, roll.long) };
        let (dx, dy) = ((width - drawing.width * k) / 2.0, (height - drawing.height * k) / 2.0);
        let place = |b: &mut [f64; 4]| *b = [b[0] * k + dx, b[1] * k + dy, b[2] * k + dx, b[3] * k + dy];
        drawing.svg = crate::paper::enlarge(&drawing.svg, width, height, k, if options.paper == Paper::White { "#ffffff" } else { "#f4e9ce" })?;
        (drawing.width, drawing.height) = (width, height);
        place(&mut drawing.field);
        for dot in &mut drawing.dots {
            (dot.x, dot.y, dot.r) = (dot.x * k + dx, dot.y * k + dy, dot.r * k);
            if let Some(label) = &mut dot.label {
                place(&mut label.1);
            }
        }
        drawing.towns.iter_mut().for_each(|t| place(&mut t.1));
        drawing.cartouches.iter_mut().for_each(place);
    }
    Ok(drawing)
}

/// The drawing as SVG; its `width` and `height` are the paper size in mm.
///
/// Ancestors without a place that has coordinates cannot be drawn; the key says how many
/// they are, as it names the places that lie too far away for the map.
pub fn svg(tree: &Tree, locations: &Locations, root: &str, options: &Options) -> Result<String, String> {
    map(tree, locations, root, options).map(|d| d.svg)
}

#[cfg(test)]
mod tests;
