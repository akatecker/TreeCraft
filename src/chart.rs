//! Charts as drawings: boxes, lines, texts and wedges with fixed positions.
//!
//! A chart is laid out once into a `Scene`. The same scene is painted on screen and written
//! as SVG (and from there as PDF or PNG), so what is printed is what is shown.

use std::collections::{BTreeMap, HashSet};

use crate::model::{Name, Sex, Tree};
use crate::relation::{Path, Step};

pub type Rgb = (u8, u8, u8);

pub const TEXT: Rgb = (28, 28, 28);
pub const WEAK: Rgb = (96, 96, 96);
pub const LINE: Rgb = (140, 140, 140);
const WARNING: Rgb = (176, 58, 46);
const MALE: (Rgb, Rgb) = ((222, 235, 250), (118, 158, 208));
const FEMALE: (Rgb, Rgb) = ((252, 229, 236), (214, 140, 166));
const NEUTRAL: (Rgb, Rgb) = ((238, 238, 238), (160, 160, 160));

pub const BOX_W: f32 = 210.0;
pub const BOX_H: f32 = 56.0;
const H_GAP: f32 = 44.0;
const V_GAP: f32 = 14.0;

/// The most generations a pedigree or descendant chart shows.
pub const MAX_GENERATIONS: usize = 12;
/// The most boxes of a descendant chart. Beyond that no sheet and no screen can show it; a
/// line above the chart says what was left out.
pub const MAX_BOXES: usize = 10_000;
/// Names in titles are cut here: the title is also the name of the file.
const MAX_TITLE_NAME: usize = 80;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Rect { x: f32, y: f32, w: f32, h: f32, fill: Rgb, stroke: Rgb, link: Option<String> },
    Line { points: Vec<(f32, f32)>, color: Rgb, width: f32 },
    /// `y` is the vertical middle of the text; `angle` in degrees, clockwise.
    Text { x: f32, y: f32, text: String, size: f32, bold: bool, color: Rgb, anchor: Anchor, angle: f32 },
    /// A ring segment; angles in radians, clockwise from the right.
    Wedge { cx: f32, cy: f32, r0: f32, r1: f32, a0: f32, a1: f32, fill: Rgb, stroke: Rgb, link: Option<String> },
    /// A circle; `dash` gives the lengths of stroke and gap of a dashed outline.
    Circle { cx: f32, cy: f32, r: f32, fill: Option<Rgb>, stroke: Rgb, width: f32, dash: Option<(f32, f32)>, link: Option<String> },
    /// A dashed line (`on` drawn, `off` left out).
    Dashed { points: Vec<(f32, f32)>, color: Rgb, width: f32, on: f32, off: f32 },
}

/// The points of an arc (angles in radians, clockwise from the right), close enough
/// together to look round.
pub fn arc(cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> Vec<(f32, f32)> {
    let steps = (((a1 - a0).abs() * r / 4.0).ceil() as usize).clamp(2, 240);
    (0..=steps).map(|i| a0 + (a1 - a0) * i as f32 / steps as f32).map(|a| (cx + r * a.cos(), cy + r * a.sin())).collect()
}

/// The points of a cubic Bézier curve from `a` to `b` with the control points `c0` and `c1`.
pub fn curve(a: (f32, f32), c0: (f32, f32), c1: (f32, f32), b: (f32, f32)) -> Vec<(f32, f32)> {
    (0..=24)
        .map(|i| i as f32 / 24.0)
        .map(|t| {
            let u = 1.0 - t;
            let (w0, w1, w2, w3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            (w0 * a.0 + w1 * c0.0 + w2 * c1.0 + w3 * b.0, w0 * a.1 + w1 * c0.1 + w2 * c1.1 + w3 * b.1)
        })
        .collect()
}

/// A scene from shapes placed anywhere: moved to start at (0, 0) and sized to its shapes.
/// The shapes keep their order: what comes later is drawn on top.
pub fn scene(title: String, items: Vec<Item>) -> Scene {
    arrange(title, items, false)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub title: String,
    pub width: f32,
    pub height: f32,
    pub items: Vec<Item>,
}

fn colors(sex: Sex) -> (Rgb, Rgb) {
    match sex {
        Sex::Male => MALE,
        Sex::Female => FEMALE,
        _ => NEUTRAL,
    }
}

/// Rough width of a text in a Helvetica-like font (the exact font is not known here).
pub fn text_width(text: &str, size: f32, bold: bool) -> f32 {
    let em: f32 = text
        .chars()
        .map(|c| match c {
            'i' | 'j' | 'l' | 'I' | '.' | ',' | ':' | ';' | '|' | '!' | '\'' | ' ' => 0.28,
            'f' | 't' | 'r' | '-' | '(' | ')' | '*' => 0.34,
            'm' | 'w' | 'M' => 0.86,
            'W' | '@' | '%' => 0.95,
            '–' | '…' => 0.6,
            c if c.is_ascii_uppercase() => 0.68,
            c if c.is_ascii_digit() => 0.56,
            c if c.is_ascii_lowercase() => 0.54,
            c if joins(c) => 0.0,
            // Chinese, Japanese, Korean; symbols and emoji.
            '\u{1100}'..='\u{11FF}' | '\u{2E80}'..='\u{D7FF}' | '\u{F900}'..='\u{FAFF}' | '\u{FF00}'..='\u{FF60}' | '\u{20000}'..='\u{3FFFF}' => 1.02,
            '\u{2600}'..='\u{27BF}' | '\u{1F000}'..='\u{1FAFF}' => 1.3,
            '\u{0600}'..='\u{10FF}' | '\u{1200}'..='\u{1CFF}' | '\u{FB50}'..='\u{FDFF}' | '\u{10000}'..='\u{1EFFF}' => 0.85,
            c if c.is_uppercase() => 0.7,
            _ => 0.56,
        })
        .sum();
    em * size * if bold { 1.06 } else { 1.0 }
}

/// Signs that stand on or join the letter before them and take no room of their own.
fn joins(c: char) -> bool {
    matches!(c, '\u{0300}'..='\u{036F}' | '\u{0591}'..='\u{05C7}' | '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{20D0}'..='\u{20FF}' | '\u{FE00}'..='\u{FE0F}' | '\u{FE20}'..='\u{FE2F}' | '\u{1F3FB}'..='\u{1F3FF}') || c.is_control()
}

/// Cuts a text so that it fits the width ("Maximilian Baumgar…").
pub fn fit(text: &str, size: f32, bold: bool, max_width: f32) -> String {
    // As far as the text fits with the dots behind it, and whether all of it fits. A letter
    // keeps its accents. The rest of an endless text is not looked at.
    let (mut width, mut end) = (0.0, 0);
    let dots = text_width("…", size, bold);
    for (at, c) in text.char_indices() {
        width += text_width(c.encode_utf8(&mut [0; 4]), size, bold);
        if width > max_width {
            return format!("{}…", text[..end].trim_end_matches('\u{200D}').trim_end());
        }
        if width + dots <= max_width && (!joins(c) || end == at) {
            end = at + c.len_utf8();
        }
    }
    text.to_string()
}

/// The name of a person for the title of a chart, on one line and not endless.
fn title_name(tree: &Tree, xref: &str) -> String {
    shortened(tree.person_name(xref), MAX_TITLE_NAME)
}

/// The first name of a person; somebody without one is "N. N." here too.
fn name_of(tree: &Tree, xref: &str) -> Name {
    let name = tree.person(xref).and_then(|p| p.names.first().cloned()).unwrap_or_default();
    if name.given.is_empty() && name.surname.is_empty() { Name { surname: tree.person_name(xref), ..name } } else { name }
}

/// A text of at most this many letters ("Maximilia…").
pub(crate) fn shortened(text: String, max: usize) -> String {
    if text.chars().count() <= max { text } else { format!("{}…", text.chars().take(max).collect::<String>().trim_end()) }
}

/// "* 1850 Linz" / "† 1920 Wien" (the smallest part of the place).
fn life_lines(tree: &Tree, xref: &str) -> (String, String) {
    let Some(p) = tree.person(xref) else { return (String::new(), String::new()) };
    let line = |symbol: &str, event: &Option<crate::model::Event>| match event {
        Some(e) => {
            let place = e.place.split(',').next().unwrap_or("").trim();
            let date = if e.date.first.map(|d| d.day > 0).unwrap_or(false) && e.date.kind == crate::date::Kind::Exact {
                let d = e.date.first.unwrap();
                if d.year < 0 { format!("{}.{}.{} v. Chr.", d.day, d.month, -d.year) } else { format!("{}.{}.{}", d.day, d.month, d.year) }
            } else {
                e.date.short()
            };
            let text = format!("{date} {place}");
            if text.trim().is_empty() { String::new() } else { format!("{symbol} {}", text.trim()) }
        }
        None => String::new(),
    };
    (line("*", &p.birth), line("†", &p.death))
}

/// A box with name and life dates; `mark` is a small text in the corner (ancestor number).
fn person_box(tree: &Tree, xref: &str, x: f32, y: f32, mark: &str, items: &mut Vec<Item>) {
    let sex = tree.person(xref).map(|p| p.sex).unwrap_or_default();
    let (fill, stroke) = colors(sex);
    items.push(Item::Rect { x, y, w: BOX_W, h: BOX_H, fill, stroke, link: Some(xref.to_string()) });
    let inner = BOX_W - 16.0 - if mark.is_empty() { 0.0 } else { text_width(mark, 9.0, false) + 6.0 };
    items.push(Item::Text { x: x + 8.0, y: y + 14.0, text: fit(&tree.person_name(xref), 13.0, true, inner), size: 13.0, bold: true, color: TEXT, anchor: Anchor::Start, angle: 0.0 });
    let (birth, death) = life_lines(tree, xref);
    for (i, line) in [birth, death].iter().enumerate() {
        if !line.is_empty() {
            items.push(Item::Text { x: x + 8.0, y: y + 30.0 + i as f32 * 14.0, text: fit(line, 11.0, false, BOX_W - 16.0), size: 11.0, bold: false, color: WEAK, anchor: Anchor::Start, angle: 0.0 });
        }
    }
    if !mark.is_empty() {
        items.push(Item::Text { x: x + BOX_W - 6.0, y: y + 11.0, text: mark.to_string(), size: 9.0, bold: false, color: WEAK, anchor: Anchor::End, angle: 0.0 });
    }
}

fn elbow(from: (f32, f32), to: (f32, f32)) -> Item {
    let mid = (from.0 + to.0) / 2.0;
    Item::Line { points: vec![from, (mid, from.1), (mid, to.1), to], color: LINE, width: 1.2 }
}

fn finish(title: String, items: Vec<Item>) -> Scene {
    arrange(title, items, true)
}

fn arrange(title: String, mut items: Vec<Item>, lines_first: bool) -> Scene {
    // The drawing is moved so that it starts at (0, 0) and is exactly as large as its shapes.
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let mut grow = |x: f32, y: f32| {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    };
    for item in &items {
        match item {
            Item::Rect { x, y, w, h, .. } => {
                grow(*x, *y);
                grow(x + w, y + h);
            }
            Item::Wedge { cx, cy, r0, r1, a0, a1, .. } => {
                let steps = 24;
                for i in 0..=steps {
                    let a = a0 + (a1 - a0) * i as f32 / steps as f32;
                    grow(cx + r1 * a.cos(), cy + r1 * a.sin());
                    grow(cx + r0 * a.cos(), cy + r0 * a.sin());
                }
            }
            Item::Line { points, .. } | Item::Dashed { points, .. } => {
                for p in points {
                    grow(p.0, p.1);
                }
            }
            Item::Circle { cx, cy, r, .. } => {
                grow(cx - r, cy - r);
                grow(cx + r, cy + r);
            }
            Item::Text { .. } => {}
        }
    }
    if x0 > x1 {
        return Scene { title, width: 1.0, height: 1.0, items };
    }
    for item in &mut items {
        match item {
            Item::Rect { x, y, .. } | Item::Text { x, y, .. } => {
                *x -= x0;
                *y -= y0;
            }
            Item::Wedge { cx, cy, .. } | Item::Circle { cx, cy, .. } => {
                *cx -= x0;
                *cy -= y0;
            }
            Item::Line { points, .. } | Item::Dashed { points, .. } => {
                for p in points {
                    p.0 -= x0;
                    p.1 -= y0;
                }
            }
        }
    }
    if lines_first {
        // Lines below boxes.
        items.sort_by_key(|i| !matches!(i, Item::Line { .. }));
    }
    Scene { title, width: (x1 - x0).max(1.0), height: (y1 - y0).max(1.0), items }
}

// ----- ancestors -----

fn place_ancestor(tree: &Tree, xref: &str, number: u64, generation: usize, max: usize, next_y: &mut f32, items: &mut Vec<Item>, seen: &mut Vec<String>) -> f32 {
    let x = generation as f32 * (BOX_W + H_GAP);
    let (father, mother) = if generation + 1 < max && !seen.iter().any(|s| s == xref) { (tree.father(xref), tree.mother(xref)) } else { (None, None) };
    seen.push(xref.to_string());
    let mut centers = Vec::new();
    if let Some(f) = &father {
        centers.push(place_ancestor(tree, f, number * 2, generation + 1, max, next_y, items, seen));
    }
    if let Some(m) = &mother {
        centers.push(place_ancestor(tree, m, number * 2 + 1, generation + 1, max, next_y, items, seen));
    }
    seen.pop();
    let center = if centers.is_empty() {
        let c = *next_y + BOX_H / 2.0;
        *next_y += BOX_H + V_GAP;
        c
    } else {
        centers.iter().sum::<f32>() / centers.len() as f32
    };
    for c in centers {
        items.push(elbow((x + BOX_W, center), (x + BOX_W + H_GAP, c)));
    }
    person_box(tree, xref, x, center - BOX_H / 2.0, &number.to_string(), items);
    center
}

/// Ancestors from left to right, numbered as in an Ahnentafel (father 2, mother 3, …).
pub fn ancestors(tree: &Tree, root: &str, generations: usize) -> Scene {
    let mut items = Vec::new();
    if tree.person(root).is_some() {
        let mut y = 0.0;
        place_ancestor(tree, root, 1, 0, generations.clamp(1, MAX_GENERATIONS), &mut y, &mut items, &mut Vec::new());
    }
    finish(format!("Ahnentafel von {}", title_name(tree, root)), items)
}

// ----- descendants -----

const PARTNER_GAP: f32 = 4.0;

/// A person of the descendant chart with partners and children, and the height it all takes.
struct DescNode {
    xref: String,
    /// Partner, the text at the partner's box ("∞ 1875") and the children.
    families: Vec<(Option<String>, String, Vec<DescNode>)>,
    height: f32,
}

impl DescNode {
    /// The height of the person's box with the boxes of the partners below.
    fn own(&self) -> f32 {
        BOX_H + self.families.iter().filter(|f| f.0.is_some()).count() as f32 * (BOX_H + PARTNER_GAP)
    }

    fn below(&self) -> f32 {
        let (sum, n) = self.families.iter().flat_map(|f| &f.2).fold((0.0, 0), |(sum, n), child| (sum + child.height, n + 1));
        sum + if n > 1 { (n - 1) as f32 * V_GAP } else { 0.0 }
    }
}

struct DescLayout<'a> {
    tree: &'a Tree,
    max: usize,
    /// How many boxes may still be drawn.
    room: usize,
    /// Somebody was left out because there was no room.
    cut: bool,
    items: Vec<Item>,
}

impl DescLayout<'_> {
    /// Gathers the person with partners and descendants, as long as there is room.
    fn gather(&mut self, xref: &str, generation: usize, on_path: &mut HashSet<String>) -> DescNode {
        let tree = self.tree;
        self.room = self.room.saturating_sub(1);
        let mut node = DescNode { xref: xref.to_string(), families: Vec::new(), height: 0.0 };
        // Somebody who is his own ancestor is not followed again.
        if on_path.insert(xref.to_string()) {
            let mut seen: HashSet<&str> = HashSet::new();
            let mut families: HashSet<String> = HashSet::new();
            for (fam, partner) in tree.partner_families(xref) {
                if !families.insert(fam.clone()) {
                    continue;
                }
                if self.room == 0 {
                    self.cut = true;
                    break;
                }
                let family = tree.family(&fam);
                if partner.is_some() {
                    self.room -= 1;
                }
                let married = family.and_then(|f| f.marriage.as_ref()).map(|m| m.date.short()).unwrap_or_default();
                let mut children = Vec::new();
                if generation + 1 < self.max {
                    for child in family.map(|f| f.children.as_slice()).unwrap_or_default() {
                        if self.room == 0 {
                            self.cut = true;
                            break;
                        }
                        if seen.insert(child) {
                            children.push(self.gather(child, generation + 1, on_path));
                        }
                    }
                }
                node.families.push((partner, format!("∞ {married}").trim().to_string(), children));
            }
            on_path.remove(xref);
        }
        node.height = node.own().max(node.below());
        node
    }

    /// Places the person with partners and descendants; returns the middle of the own box.
    fn place(&mut self, node: &DescNode, generation: usize, top: f32) -> f32 {
        let tree = self.tree;
        let x = generation as f32 * (BOX_W + H_GAP);
        let own_top = top + (node.height - node.own()) / 2.0;
        person_box(tree, &node.xref, x, own_top, "", &mut self.items);
        let mut child_top = top + (node.height - node.below()) / 2.0;
        let mut partner_y = own_top + BOX_H + PARTNER_GAP;
        for (partner, married, children) in &node.families {
            // Children hang on the partner's box, or on the person's own box without one.
            let source_y = match partner {
                Some(p) => {
                    person_box(tree, p, x, partner_y, married, &mut self.items);
                    let y = partner_y + BOX_H / 2.0;
                    partner_y += BOX_H + PARTNER_GAP;
                    y
                }
                None => own_top + BOX_H / 2.0,
            };
            for child in children {
                let center = self.place(child, generation + 1, child_top);
                self.items.push(elbow((x + BOX_W, source_y), (x + BOX_W + H_GAP, center)));
                child_top += child.height + V_GAP;
            }
        }
        own_top + BOX_H / 2.0
    }
}

/// Descendants from left to right; partners stand below the person, children to the right.
/// Where there are too many of them (`MAX_BOXES`), fewer generations are shown, all of them
/// complete, and a line above the chart says so.
pub fn descendants(tree: &Tree, root: &str, generations: usize) -> Scene {
    let generations = generations.clamp(1, MAX_GENERATIONS);
    let title = format!("Nachkommen von {}", title_name(tree, root));
    if tree.person(root).is_none() {
        return finish(title, Vec::new());
    }
    let mut max = generations;
    loop {
        let mut layout = DescLayout { tree, max, room: MAX_BOXES, cut: false, items: Vec::new() };
        let node = layout.gather(root, 0, &mut HashSet::new());
        // The children at least are always shown, as many as there is room for.
        if layout.cut && max > 2 {
            max -= 1;
            continue;
        }
        layout.place(&node, 0, 0.0);
        let note = match (layout.cut, max < generations) {
            (true, _) => format!("Zu viele Personen für ein Diagramm: Gezeigt sind nur die ersten {MAX_BOXES}."),
            (false, true) => format!("Zu viele Personen für ein Diagramm: Gezeigt sind {max} von {generations} Generationen."),
            _ => String::new(),
        };
        if !note.is_empty() {
            // The invisible line makes room for the text.
            let width = text_width(&note, 15.0, true) + 8.0;
            layout.items.push(Item::Line { points: vec![(0.0, -40.0), (width, -40.0)], color: (255, 255, 255), width: 0.0 });
            layout.items.push(Item::Text { x: 0.0, y: -28.0, text: note, size: 15.0, bold: true, color: WARNING, anchor: Anchor::Start, angle: 0.0 });
        }
        return finish(title, layout.items);
    }
}

// ----- fan -----

fn opening(spread: f32) -> f32 {
    if spread.is_nan() { 360.0 } else { spread.clamp(90.0, 360.0) }
}

/// Fan chart of the ancestors. `spread` is the opening in degrees (180, 240, 360 …).
pub fn fan(tree: &Tree, root: &str, generations: usize, spread: f32) -> Scene {
    let generations = generations.clamp(2, 9);
    let spread = opening(spread).to_radians();
    let centre_r = 78.0;
    // Inner rings carry text along the arc, outer rings text along the radius.
    let ring = |g: usize| if g <= 4 { 86.0 } else { 150.0 };
    let radius = |g: usize| -> f32 { centre_r + (1..=g).map(ring).sum::<f32>() };
    let outer = radius(generations - 1);
    let (cx, cy) = (outer, outer);
    let start = -std::f32::consts::FRAC_PI_2 - spread / 2.0;
    let mut items = Vec::new();
    // Ancestors by number: 1 is the root, 2n the father and 2n+1 the mother of n.
    let mut current: Vec<(u64, String)> = if tree.person(root).is_some() { vec![(1, root.to_string())] } else { Vec::new() };
    for g in 0..generations {
        let mut next = Vec::new();
        for (number, xref) in &current {
            let sex = tree.person(xref).map(|p| p.sex).unwrap_or_default();
            let (fill, stroke) = colors(sex);
            let name = tree.person_name(xref);
            let years = tree.lifespan(xref);
            if g == 0 {
                items.push(Item::Wedge { cx, cy, r0: 0.0, r1: centre_r, a0: 0.0, a1: std::f32::consts::TAU, fill, stroke, link: Some(xref.clone()) });
                let p = name_of(tree, xref);
                items.push(Item::Text { x: cx, y: cy - 16.0, text: fit(&p.given, 13.0, true, centre_r * 1.7), size: 13.0, bold: true, color: TEXT, anchor: Anchor::Middle, angle: 0.0 });
                items.push(Item::Text { x: cx, y: cy, text: fit(&p.surname, 13.0, true, centre_r * 1.9), size: 13.0, bold: true, color: TEXT, anchor: Anchor::Middle, angle: 0.0 });
                items.push(Item::Text { x: cx, y: cy + 17.0, text: years, size: 11.0, bold: false, color: WEAK, anchor: Anchor::Middle, angle: 0.0 });
            } else {
                let slots = (1u64 << g) as f32;
                let slot = (number - (1u64 << g)) as f32;
                let (a0, a1) = (start + spread * slot / slots, start + spread * (slot + 1.0) / slots);
                let (r0, r1) = (radius(g - 1), radius(g));
                items.push(Item::Wedge { cx, cy, r0, r1, a0, a1, fill, stroke, link: Some(xref.clone()) });
                let mid = (a0 + a1) / 2.0;
                let (sin, cos) = mid.sin_cos();
                let arc = (a1 - a0) * (r0 + r1) / 2.0;
                if g <= 4 && arc > 54.0 {
                    // Along the arc; turned so that it is never upside down.
                    let flip = sin > 0.01;
                    let angle = mid.to_degrees() + if flip { -90.0 } else { 90.0 };
                    let p = name_of(tree, xref);
                    let lines: Vec<(String, f32, bool, Rgb)> = if arc > 150.0 {
                        vec![(name.clone(), 12.0, true, TEXT), (years.clone(), 10.5, false, WEAK)]
                    } else {
                        vec![(p.given.clone(), 11.0, true, TEXT), (p.surname.clone(), 11.0, true, TEXT), (years.clone(), 10.0, false, WEAK)]
                    };
                    let step = 14.0;
                    let total = (lines.len() - 1) as f32 * step;
                    for (i, (text, size, bold, color)) in lines.into_iter().enumerate() {
                        // First line outermost (or innermost when flipped).
                        let offset = total / 2.0 - i as f32 * step;
                        let r = (r0 + r1) / 2.0 + if flip { -offset } else { offset };
                        // The text is straight: its ends must not run over the outer edge,
                        // nor over the sides of the piece.
                        let (half, inner) = ((a1 - a0) / 2.0, r - size / 2.0);
                        let side = if half < 1.5 { 2.0 * inner * half.tan() } else { f32::MAX };
                        let edge = 2.0 * (r1 * r1 - (r + size / 2.0).powi(2)).max(0.0).sqrt();
                        let width = ((a1 - a0) * r).min(side).min(edge) - 8.0;
                        items.push(Item::Text { x: cx + cos * r, y: cy + sin * r, text: fit(&text, size, bold, width), size, bold, color, anchor: Anchor::Middle, angle });
                    }
                } else {
                    // Along the radius.
                    let flip = cos < 0.0;
                    let angle = mid.to_degrees() + if flip { 180.0 } else { 0.0 };
                    let r = (r0 + r1) / 2.0;
                    let width = r1 - r0 - 10.0;
                    let two_lines = arc > 26.0 && !years.is_empty();
                    let size = if arc > 13.0 { 10.5 } else { (arc * 0.8).clamp(4.0, 10.5) };
                    if two_lines {
                        // Perpendicular offset: half a line to each side.
                        let (ox, oy) = (-sin * 6.5, cos * 6.5);
                        let sign = if flip { -1.0 } else { 1.0 };
                        items.push(Item::Text { x: cx + cos * r - ox * sign, y: cy + sin * r - oy * sign, text: fit(&name, size, true, width), size, bold: true, color: TEXT, anchor: Anchor::Middle, angle });
                        items.push(Item::Text { x: cx + cos * r + ox * sign, y: cy + sin * r + oy * sign, text: fit(&years, size - 1.0, false, width), size: size - 1.0, bold: false, color: WEAK, anchor: Anchor::Middle, angle });
                    } else {
                        items.push(Item::Text { x: cx + cos * r, y: cy + sin * r, text: fit(&name, size, true, width), size, bold: true, color: TEXT, anchor: Anchor::Middle, angle });
                    }
                }
            }
            if g + 1 < generations {
                next.extend(tree.father(xref).map(|f| (number * 2, f)));
                next.extend(tree.mother(xref).map(|m| (number * 2 + 1, m)));
            }
        }
        current = next;
    }
    finish(format!("Fächer der Ahnen von {}", title_name(tree, root)), items)
}

// ----- compact ancestors -----

/// Five generations of ancestors on one sheet, folded around the person in the middle (the
/// compact tree of webtrees): the parents left and right, the grandparents above and below
/// them, their parents left and right of them, and the last generation above and below.
pub fn compact(tree: &Tree, root: &str) -> Scene {
    // Where each ancestor stands in a grid of 11 columns and 13 rows (number: 1 is the
    // person, 2n the father and 2n+1 the mother of n).
    const PLACES: [(u64, usize, usize); 31] = [
        (16, 0, 0), (18, 0, 4), (24, 0, 6), (26, 0, 10),
        (8, 2, 0), (4, 2, 2), (9, 2, 4), (12, 2, 6), (6, 2, 8), (13, 2, 10),
        (17, 4, 0), (19, 4, 4), (25, 4, 6), (27, 4, 10),
        (2, 6, 2), (1, 6, 5), (3, 6, 8),
        (20, 8, 0), (22, 8, 4), (28, 8, 6), (30, 8, 10),
        (10, 10, 0), (5, 10, 2), (11, 10, 4), (14, 10, 6), (7, 10, 8), (15, 10, 10),
        (21, 12, 0), (23, 12, 4), (29, 12, 6), (31, 12, 10),
    ];
    let gap = 34.0;
    // Columns with persons are as wide as a box, the columns between them hold the lines.
    let column = |c: usize| (c / 2) as f32 * (BOX_W + gap) + if c % 2 == 1 { BOX_W + (gap - BOX_W) / 2.0 } else { 0.0 };
    // Rows: persons, short rows for the lines, two narrow rows around the middle.
    let row = |r: usize| -> f32 { (0..r).map(|i| if i % 2 == 0 { BOX_H } else if i == 5 || i == 7 { 18.0 } else { 30.0 }).sum() };
    let mut persons: BTreeMap<u64, String> = BTreeMap::new();
    if tree.person(root).is_some() {
        persons.insert(1, root.to_string());
        for number in 1..16u64 {
            if let Some(child) = persons.get(&number).cloned() {
                if let Some(father) = tree.father(&child) {
                    persons.insert(number * 2, father);
                }
                if let Some(mother) = tree.mother(&child) {
                    persons.insert(number * 2 + 1, mother);
                }
            }
        }
    }
    let corner = |number: u64| PLACES.iter().find(|p| p.0 == number).map(|&(_, r, c)| (column(c), row(r)));
    let mut items = Vec::new();
    for (number, _) in persons.iter().filter(|(n, _)| **n > 1) {
        let (Some((x, y)), Some((cx, cy))) = (corner(*number), corner(number / 2)) else { continue };
        // A line from the child to the parent, with a small arrow head at the parent.
        let (from, to) = if (y - cy).abs() < 1.0 {
            let mid = y + BOX_H / 2.0;
            if x < cx { ((cx, mid), (x + BOX_W, mid)) } else { ((cx + BOX_W, mid), (x, mid)) }
        } else {
            let mid = x + BOX_W / 2.0;
            if y < cy { ((mid, cy), (mid, y + BOX_H)) } else { ((mid, cy + BOX_H), (mid, y)) }
        };
        items.push(Item::Line { points: vec![from, to], color: LINE, width: 1.2 });
        let length = (to.0 - from.0).hypot(to.1 - from.1).max(1.0);
        let (dx, dy) = ((to.0 - from.0) / length, (to.1 - from.1) / length);
        let back = (to.0 - dx * 7.0, to.1 - dy * 7.0);
        items.push(Item::Line { points: vec![(back.0 - dy * 4.0, back.1 - dx * 4.0), to, (back.0 + dy * 4.0, back.1 + dx * 4.0)], color: LINE, width: 1.2 });
    }
    for (number, xref) in &persons {
        if let Some((x, y)) = corner(*number) {
            // More ancestors than fit on the sheet: a mark at the last generation.
            let more = *number >= 16 && (tree.father(xref).is_some() || tree.mother(xref).is_some());
            person_box(tree, xref, x, y, &if more { format!("{number} ▲") } else { number.to_string() }, &mut items);
        }
    }
    finish(format!("Kompakte Ahnentafel von {}", title_name(tree, root)), items)
}

// ----- time fan -----

/// The most generations of the time fan: already these are 1023 persons.
const TIME_FAN_GENERATIONS: usize = 10;

/// How well the birth of a person in the time fan is known.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BirthQuality {
    Exact,
    /// Only a year, "about", a range.
    Approximate,
    /// No date: placed a generation before the child.
    Estimated,
    /// Born less than twelve years before the child: moved, the date cannot be right.
    Conflict,
}

/// A date as a year with decimals (the middle of the range the date covers).
pub fn decimal_year(date: &crate::date::GedDate) -> Option<f64> {
    let (from, to) = date.jd_range()?;
    Some(1970.0 + ((from as f64 + to as f64) / 2.0 - 2_440_587.5) / 365.2425)
}

/// One ancestor of the time fan: generation, place within it (0 = leftmost), birth year.
#[derive(Clone, Debug, PartialEq)]
pub struct TimeFanPerson {
    pub generation: usize,
    pub slot: u64,
    pub xref: String,
    pub year: f64,
    pub quality: BirthQuality,
}

/// The ancestors with the year each is placed at. Children come before their parents.
pub fn time_fan_persons(tree: &Tree, root: &str, generations: usize) -> Vec<TimeFanPerson> {
    // Parents are at least this much older than their child; without a date a generation.
    const MINIMUM_GAP: f64 = 12.0;
    const GENERATION: f64 = 30.0;
    let generations = generations.min(TIME_FAN_GENERATIONS);
    let mut persons: Vec<TimeFanPerson> = Vec::new();
    let mut level: Vec<(String, u64, Option<f64>)> = if tree.person(root).is_some() { vec![(root.to_string(), 0, None)] } else { Vec::new() };
    for generation in 0..generations {
        let mut next = Vec::new();
        for (xref, slot, child_year) in level {
            let birth = tree.person(&xref).and_then(|p| p.birth.as_ref()).filter(|e| e.date.is_valid());
            let known = birth.and_then(|e| decimal_year(&e.date).map(|y| (y, e.date.kind == crate::date::Kind::Exact && e.date.jd_range().is_some_and(|(a, b)| b - a <= 1))));
            let (year, quality) = match (known, child_year) {
                (Some((year, _)), Some(child)) if year > child - MINIMUM_GAP => (child - MINIMUM_GAP, BirthQuality::Conflict),
                (Some((year, exact)), _) => (year, if exact { BirthQuality::Exact } else { BirthQuality::Approximate }),
                (None, Some(child)) => (child - GENERATION, BirthQuality::Estimated),
                (None, None) => (crate::date::today().1.0 as f64 - GENERATION, BirthQuality::Estimated),
            };
            next.extend(tree.father(&xref).map(|f| (f, slot * 2, Some(year))));
            next.extend(tree.mother(&xref).map(|m| (m, slot * 2 + 1, Some(year))));
            persons.push(TimeFanPerson { generation, slot, xref, year, quality });
        }
        level = next;
    }
    persons
}

/// A text along a circle around (cx, cy): every letter is turned to stand on the circle.
/// `middle` is the angle of the middle of the text in degrees, clockwise from the top;
/// `flip` writes it the other way round, for the lower half of the circle.
fn arc_text(items: &mut Vec<Item>, cx: f32, cy: f32, r: f32, middle: f32, flip: bool, text: &str, size: f32, bold: bool, color: Rgb) {
    let total = text_width(text, size, bold);
    let mut done = 0.0;
    for c in text.chars() {
        let glyph = c.to_string();
        let w = text_width(&glyph, size, bold);
        let along = done + w / 2.0 - total / 2.0;
        done += w;
        if c == ' ' {
            continue;
        }
        let degrees = middle + (along / r).to_degrees() * if flip { -1.0 } else { 1.0 };
        let (sin, cos) = degrees.to_radians().sin_cos();
        items.push(Item::Text { x: cx + r * sin, y: cy - r * cos, text: glyph, size, bold, color, anchor: Anchor::Middle, angle: degrees + if flip { 180.0 } else { 0.0 } });
    }
}

/// The fan of the ancestors with time as the radius (the "Zeitfächer"): the outer edge of
/// every person lies at the year of birth – the earlier, the further out – and the inner
/// edge at the birth of the child. `spread` is the opening in degrees; `rings` draws the
/// circles of the years.
pub fn time_fan(tree: &Tree, root: &str, generations: usize, spread: f32, rings: bool) -> Scene {
    const R0: f32 = 60.0;
    const FONT: f32 = 11.0;
    const MALE_LINE: Rgb = (63, 111, 176);
    const FEMALE_LINE: Rgb = (200, 70, 122);
    let generations = generations.clamp(2, TIME_FAN_GENERATIONS);
    let degree = opening(spread);
    let persons = time_fan_persons(tree, root, generations);
    let title = format!("Zeitfächer der Ahnen von {}", title_name(tree, root));
    let Some(first) = persons.first() else { return finish(title, Vec::new()) };
    let depth = persons.iter().map(|p| p.generation).max().unwrap_or(0) + 1;
    let outer = 260.0 + 45.0 * depth.max(4) as f32;
    let (y_root, y_oldest) = (first.year, persons.iter().map(|p| p.year).fold(f64::MAX, f64::min));
    let k = (outer - R0) as f64 / (y_root - y_oldest).max(1.0);
    let r_time = |year: f64| R0 + ((y_root - year) * k) as f32;
    // Angles of the fan are counted in degrees from the top, clockwise.
    let point = |r: f32, a: f32| (r * a.to_radians().sin(), -r * a.to_radians().cos());
    let radians = |a: f32| (a - 90.0).to_radians();
    let year_of = |generation: usize, slot: u64| persons.iter().find(|p| p.generation == generation && p.slot == slot).map(|p| p.year);
    let names = |xref: &str| {
        let name = name_of(tree, xref);
        (name.given.split_whitespace().next().unwrap_or("").to_string(), name.surname)
    };
    let fit_name = |xref: &str, room: f32, size: f32| -> String {
        let (given, surname) = names(xref);
        let initial = given.chars().next().map(|c| format!("{c}. {surname}"));
        let candidates = [Some(format!("{given} {surname}").trim().to_string()), initial, Some(surname.clone())];
        for candidate in candidates.into_iter().flatten() {
            if !candidate.is_empty() && text_width(&candidate, size, true) <= room {
                return candidate;
            }
        }
        let cut = fit(&surname, size, true, room);
        if cut.chars().count() >= 3 { cut } else { String::new() }
    };
    let lifespan = |p: &TimeFanPerson| {
        let death = tree.person(&p.xref).and_then(|x| x.death.as_ref()).and_then(|e| e.date.year()).map(|y| y.to_string()).unwrap_or_default();
        format!("{}{}–{death}", if p.quality == BirthQuality::Exact { "" } else { "~" }, p.year.floor() as i64)
    };

    let (mut segments, mut edges, mut labels, mut circles) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for p in &persons {
        let span = degree / (1u64 << p.generation) as f32;
        let a0 = -degree / 2.0 + p.slot as f32 * span;
        let a1 = a0 + span;
        let r_in = if p.generation == 0 { 0.0 } else { r_time(year_of(p.generation - 1, p.slot / 2).unwrap_or(y_root)) };
        let r_out = if p.generation == 0 { R0 } else { r_time(p.year) };
        let sex = tree.person(&p.xref).map(|x| x.sex).unwrap_or_default();
        let (fill, line) = match sex {
            Sex::Male => ((234, 239, 246), MALE_LINE),
            Sex::Female => ((249, 235, 240), FEMALE_LINE),
            _ => ((242, 242, 242), (140, 140, 140)),
        };
        segments.push(Item::Wedge { cx: 0.0, cy: 0.0, r0: r_in, r1: r_out, a0: radians(a0), a1: radians(a1), fill, stroke: (255, 255, 255), link: Some(p.xref.clone()) });
        // The line of the birth (the outer edge); dashed where the date is not certain.
        let re = (r_out - 1.6).max(0.0);
        let edge = arc(0.0, 0.0, re, radians(a0 + 0.3), radians(a1 - 0.3));
        edges.push(match p.quality {
            BirthQuality::Exact => Item::Line { points: edge, color: line, width: 3.0 },
            BirthQuality::Conflict => Item::Dashed { points: edge, color: (220, 53, 69), width: 3.0, on: 2.0, off: 3.0 },
            _ => Item::Dashed { points: edge, color: line, width: 3.0, on: 5.0, off: 4.0 },
        });
        if p.generation == 0 {
            labels.push(Item::Text { x: 0.0, y: -R0 / 2.0 - 6.0, text: fit_name(&p.xref, R0 * 1.7, FONT), size: FONT, bold: true, color: TEXT, anchor: Anchor::Middle, angle: 0.0 });
            labels.push(Item::Text { x: 0.0, y: -R0 / 2.0 + 8.0, text: lifespan(p), size: 9.5, bold: false, color: WEAK, anchor: Anchor::Middle, angle: 0.0 });
            continue;
        }
        let thick = r_out - r_in;
        let rl = r_in + thick / 2.0;
        let am = (a0 + a1) / 2.0;
        let arc_length = (a1 - a0).to_radians() * rl;
        if arc_length >= 40.0 && thick >= 15.0 {
            // Wide segments: the text follows the arc, never upside down.
            let flip = am.abs() > 95.0;
            let name = fit_name(&p.xref, arc_length - 8.0, FONT);
            if thick >= 34.0 {
                let (r_name, r_years) = if flip { (rl - 6.0, rl + 7.0) } else { (rl + 6.0, rl - 7.0) };
                arc_text(&mut labels, 0.0, 0.0, r_name, am, flip, &name, FONT, true, TEXT);
                arc_text(&mut labels, 0.0, 0.0, r_years, am, flip, &lifespan(p), 9.5, false, WEAK);
            } else {
                arc_text(&mut labels, 0.0, 0.0, rl, am, flip, &name, FONT, true, TEXT);
            }
        } else {
            // Narrow segments: the text runs outwards.
            let size = FONT.min(arc_length * 0.75);
            if size >= 6.0 && thick >= 24.0 {
                let name = fit_name(&p.xref, thick - 6.0, size);
                let (x, y) = point(rl, am);
                labels.push(Item::Text { x, y, text: name, size, bold: true, color: TEXT, anchor: Anchor::Middle, angle: if am >= 0.0 { am - 90.0 } else { am + 90.0 } });
            }
        }
    }
    if rings {
        let span = y_root - y_oldest;
        let step = [10.0, 25.0, 50.0, 100.0, 200.0].into_iter().find(|s| span / s <= 7.0).unwrap_or(500.0);
        let end = if degree >= 360.0 { 179.9 } else { degree / 2.0 };
        let mut year = (y_oldest / step).ceil() * step;
        while year < y_root {
            let r = r_time(year);
            if r - R0 >= 8.0 {
                circles.push(Item::Dashed { points: arc(0.0, 0.0, r, radians(-degree / 2.0), radians(end)), color: (190, 184, 176), width: 0.8, on: 3.0, off: 4.0 });
                let (x, y) = point(r, -degree / 2.0);
                let wide = degree >= 270.0;
                circles.push(Item::Text { x: x - 3.0, y: y + if wide { -4.0 } else { 9.0 }, text: format!("{year:.0}"), size: 10.0, bold: false, color: WEAK, anchor: if wide { Anchor::End } else { Anchor::Middle }, angle: 0.0 });
            }
            year += step;
        }
    }
    let mut items = segments;
    items.extend(circles);
    items.extend(edges);
    items.extend(labels);
    scene(title, items)
}

// ----- relationship -----

/// The way between two persons: parents stand above their children, partners side by side.
pub fn relationship(tree: &Tree, path: &Path) -> Scene {
    let mut items = Vec::new();
    let (mut col, mut row) = (0i32, 0i32);
    let mut cells = vec![(path.start.clone(), col, row, None)];
    let mut after_up = true;
    for (step, person) in &path.steps {
        match step {
            Step::Up => {
                // A new climb after coming down starts in its own column.
                if !after_up {
                    col += 1;
                }
                row -= 1;
                after_up = true;
            }
            Step::Down => {
                col += 1;
                row += 1;
                after_up = false;
            }
            Step::Partner => {
                col += 1;
                after_up = false;
            }
        }
        cells.push((person.clone(), col, row, Some(*step)));
    }
    let top = cells.iter().map(|c| c.2).min().unwrap_or(0);
    let pos = |col: i32, row: i32| (col as f32 * (BOX_W + H_GAP), (row - top) as f32 * (BOX_H + 34.0));
    for pair in cells.windows(2) {
        let (a, b) = (pos(pair[0].1, pair[0].2), pos(pair[1].1, pair[1].2));
        let step = pair[1].3.unwrap();
        let (from, to) = match step {
            Step::Up if pair[0].1 == pair[1].1 => ((a.0 + BOX_W / 2.0, a.1), (b.0 + BOX_W / 2.0, b.1 + BOX_H)),
            Step::Up => ((a.0 + BOX_W, a.1 + BOX_H / 2.0), (b.0 + BOX_W / 2.0, b.1 + BOX_H)),
            Step::Down => ((a.0 + BOX_W, a.1 + BOX_H / 2.0), (b.0 + BOX_W / 2.0, b.1)),
            Step::Partner => ((a.0 + BOX_W, a.1 + BOX_H / 2.0), (b.0, b.1 + BOX_H / 2.0)),
        };
        let points = match step {
            Step::Down => vec![from, (to.0, from.1), to],
            Step::Up if pair[0].1 != pair[1].1 => vec![from, (to.0, from.1), to],
            _ => vec![from, to],
        };
        items.push(Item::Line { points, color: LINE, width: if step == Step::Partner { 2.4 } else { 1.2 } });
        if step == Step::Partner {
            items.push(Item::Text { x: (from.0 + to.0) / 2.0, y: from.1 - 9.0, text: "∞".into(), size: 13.0, bold: false, color: WEAK, anchor: Anchor::Middle, angle: 0.0 });
        }
    }
    for (person, col, row, _) in &cells {
        let (x, y) = pos(*col, *row);
        person_box(tree, person, x, y, "", &mut items);
    }
    let title = match path.steps.last() {
        Some((_, last)) => format!("{} ist {} von {}", title_name(tree, last), shortened(crate::relation::describe(tree, path), 160), title_name(tree, &path.start)),
        None => title_name(tree, &path.start),
    };
    finish(title, items)
}

// ----- SVG -----

/// A text as it may stand in an SVG file. Signs that XML does not allow (control characters
/// from a broken import) are left out: with one of them no program could read the file.
pub(crate) fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut picture = false;
    for c in text.chars() {
        // Emoji joined to one picture are written one by one: the program that makes the PDF
        // cannot count them otherwise and loses the letters around.
        if (picture && c == '\u{200D}') || matches!(c, '\u{FE0F}' | '\u{1F3FB}'..='\u{1F3FF}') {
            continue;
        }
        picture = matches!(c, '\u{2600}'..='\u{27BF}' | '\u{1F000}'..='\u{1FAFF}');
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}' => out.push(' '),
            // The last two turn the direction of writing, also of what follows the name.
            c if c.is_control() || matches!(c, '\u{FFFE}' | '\u{FFFF}' | '\u{202D}' | '\u{202E}') => {}
            c => out.push(c),
        }
    }
    out
}

fn rgb(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

/// Paper sizes for printing (name, width and height in millimetres, portrait).
pub const PAPER: [(&str, f32, f32); 5] = [("A4", 210.0, 297.0), ("A3", 297.0, 420.0), ("A2", 420.0, 594.0), ("A1", 594.0, 841.0), ("A0", 841.0, 1189.0)];

/// A sheet becomes at most this wide for the sake of its title.
const TITLE_ROOM: f32 = 760.0;

/// Writes the scene as SVG. With `page` (width, height in mm) the chart is scaled to fit
/// that page; without it the drawing keeps its own size (96 px = 1 inch).
pub fn to_svg(scene: &Scene, page: Option<(f32, f32)>, background: bool, with_title: bool) -> String {
    let margin = 24.0;
    let title_h = if with_title && !scene.title.is_empty() { 34.0 } else { 0.0 };
    // A small chart gets a sheet wide enough for its title; what is longer is cut.
    let title_w = if title_h > 0.0 { text_width(&scene.title, 18.0, true).min(TITLE_ROOM) } else { 0.0 };
    let title = fit(&scene.title, 18.0, true, scene.width.max(TITLE_ROOM));
    let (w, h) = (scene.width.max(title_w) + 2.0 * margin, scene.height + 2.0 * margin + title_h);
    let size = match page {
        Some((pw, ph)) => format!("width=\"{pw}mm\" height=\"{ph}mm\""),
        None => format!("width=\"{w}\" height=\"{h}\""),
    };
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" {size} viewBox=\"{} {} {w} {h}\" font-family=\"Helvetica Neue, Helvetica, Arial, Liberation Sans, sans-serif\">\n",
        -margin,
        -margin - title_h
    );
    if background {
        out.push_str(&format!("<rect x=\"{}\" y=\"{}\" width=\"{w}\" height=\"{h}\" fill=\"#ffffff\"/>\n", -margin, -margin - title_h));
    }
    if title_h > 0.0 {
        out.push_str(&format!("<text x=\"0\" y=\"{}\" font-size=\"18\" font-weight=\"bold\" fill=\"{}\">{}</text>\n", -margin - 6.0, rgb(TEXT), esc(&title)));
    }
    for item in &scene.items {
        match item {
            Item::Rect { x, y, w, h, fill, stroke, .. } => {
                out.push_str(&format!("<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" rx=\"5\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1\"/>\n", rgb(*fill), rgb(*stroke)));
            }
            Item::Line { points, color, width } => {
                let pts: Vec<String> = points.iter().map(|p| format!("{:.1},{:.1}", p.0, p.1)).collect();
                out.push_str(&format!("<polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{width}\"/>\n", pts.join(" "), rgb(*color)));
            }
            Item::Text { x, y, text, size, bold, color, anchor, angle } => {
                let anchor = match anchor {
                    Anchor::Start => "start",
                    Anchor::Middle => "middle",
                    Anchor::End => "end",
                };
                let rotate = if *angle != 0.0 { format!(" transform=\"rotate({angle:.2} {x:.1} {y:.1})\"") } else { String::new() };
                let weight = if *bold { " font-weight=\"bold\"" } else { "" };
                // The middle of the text sits about a third of the font size above the baseline.
                out.push_str(&format!("<text x=\"{x:.1}\" y=\"{:.1}\" font-size=\"{size}\" text-anchor=\"{anchor}\" fill=\"{}\"{weight}{rotate}>{}</text>\n", y + size * 0.35, rgb(*color), esc(text)));
            }
            Item::Dashed { points, color, width, on, off } => {
                let pts: Vec<String> = points.iter().map(|p| format!("{:.1},{:.1}", p.0, p.1)).collect();
                out.push_str(&format!("<polyline points=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{width}\" stroke-dasharray=\"{on} {off}\"/>\n", pts.join(" "), rgb(*color)));
            }
            Item::Circle { cx, cy, r, fill, stroke, width, dash, .. } => {
                let fill = fill.map(rgb).unwrap_or_else(|| "none".into());
                let dash = dash.map(|(on, off)| format!(" stroke-dasharray=\"{on} {off}\"")).unwrap_or_default();
                out.push_str(&format!("<circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{r:.1}\" fill=\"{fill}\" stroke=\"{}\" stroke-width=\"{width}\"{dash}/>\n", rgb(*stroke)));
            }
            Item::Wedge { cx, cy, r0, r1, a0, a1, fill, stroke, .. } => {
                let style = format!("fill=\"{}\" stroke=\"{}\" stroke-width=\"1\"", rgb(*fill), rgb(*stroke));
                if a1 - a0 >= std::f32::consts::TAU - 0.001 {
                    out.push_str(&format!("<circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{r1:.1}\" {style}/>\n"));
                    continue;
                }
                let p = |r: f32, a: f32| format!("{:.2} {:.2}", cx + r * a.cos(), cy + r * a.sin());
                let large = if a1 - a0 > std::f32::consts::PI { 1 } else { 0 };
                out.push_str(&format!(
                    "<path d=\"M {} A {r1:.2} {r1:.2} 0 {large} 1 {} L {} A {r0:.2} {r0:.2} 0 {large} 0 {} Z\" {style}/>\n",
                    p(*r1, *a0),
                    p(*r1, *a1),
                    p(*r0, *a1),
                    p(*r0, *a0)
                ));
            }
        }
    }
    out.push_str("</svg>\n");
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

    fn boxes(scene: &Scene) -> Vec<(f32, f32, String)> {
        scene.items.iter().filter_map(|i| if let Item::Rect { x, y, link, .. } = i { Some((*x, *y, link.clone().unwrap_or_default())) } else { None }).collect()
    }

    fn assert_no_overlap(scene: &Scene) {
        let b = boxes(scene);
        for (i, a) in b.iter().enumerate() {
            for c in &b[i + 1..] {
                let apart = (a.0 - c.0).abs() >= BOX_W - 0.01 || (a.1 - c.1).abs() >= BOX_H - 0.01;
                assert!(apart, "boxes overlap: {a:?} {c:?}");
            }
        }
    }

    #[test]
    fn ancestors_of_lukas() {
        let tree = demo();
        let scene = ancestors(&tree, "I30", 5);
        let b = boxes(&scene);
        // Lukas, parents, Peter+Ingrid, Walter+Gertrude, Friedrich+Hermine.
        assert_eq!(b.len(), 9);
        assert_no_overlap(&scene);
        let x_of = |x: &str| b.iter().find(|e| e.2 == x).unwrap().0;
        assert_eq!(x_of("I30"), 0.0);
        assert_eq!(x_of("I17"), 4.0 * (BOX_W + H_GAP));
        assert!(scene.items.iter().any(|i| matches!(i, Item::Text { text, .. } if text == "16")), "Friedrich has number 16");
        assert_eq!(boxes(&ancestors(&tree, "I30", 9)).len(), 19);
        assert!(scene.width > 4.0 * BOX_W && scene.height >= 2.0 * BOX_H);
    }

    #[test]
    fn descendants_of_johann() {
        let tree = demo();
        let scene = descendants(&tree, "I1", 9);
        assert_no_overlap(&scene);
        let b = boxes(&scene);
        // Franz appears once, with both wives below him.
        assert_eq!(b.iter().filter(|e| e.2 == "I3").count(), 1);
        let franz = b.iter().find(|e| e.2 == "I3").unwrap();
        let wives: Vec<_> = b.iter().filter(|e| e.2 == "I6" || e.2 == "I32").collect();
        assert_eq!(wives.len(), 2);
        assert!(wives.iter().all(|w| w.0 == franz.0 && w.1 > franz.1));
        assert!(b.iter().any(|e| e.2 == "I31"));
        assert_eq!(boxes(&descendants(&tree, "I1", 2)).len(), 2 + 3 + 3);
    }

    #[test]
    fn fan_and_relationship() {
        let tree = demo();
        let scene = fan(&tree, "I30", 5, 240.0);
        let wedges = scene.items.iter().filter(|i| matches!(i, Item::Wedge { .. })).count();
        assert_eq!(wedges, 9);
        assert!(scene.height < scene.width * 1.2);
        let path = crate::relation::find(&tree, "I10", "I33").unwrap();
        let rel = relationship(&tree, &path);
        assert_eq!(boxes(&rel).len(), 5);
        assert_no_overlap(&rel);
        assert_eq!(rel.title, "Paul Steiner ist Cousin 1. Grades von Karl Baumgartner");
    }

    #[test]
    fn svg_is_well_formed_and_escaped() {
        let scene = Scene { title: "A & B".into(), width: 100.0, height: 50.0, items: vec![Item::Text { x: 1.0, y: 2.0, text: "<Müller>".into(), size: 10.0, bold: true, color: TEXT, anchor: Anchor::Start, angle: 30.0 }] };
        let svg = to_svg(&scene, Some((297.0, 210.0)), true, true);
        assert!(svg.contains("A &amp; B") && svg.contains("&lt;Müller&gt;") && svg.contains("width=\"297mm\"") && svg.contains("rotate(30.00"));
        assert_eq!(fit("Maximilian Baumgartner", 13.0, true, 60.0).chars().last(), Some('…'));
        assert_eq!(fit("Kurz", 13.0, true, 200.0), "Kurz");
    }
    #[test]
    fn the_compact_chart_folds_five_generations() {
        let tree = demo();
        let scene = compact(&tree, "I30");
        let boxes = boxes(&scene);
        // The person stands in the middle, father left and mother right of it, on one line.
        let at = |xref: &str| boxes.iter().find(|b| b.2 == xref).unwrap_or_else(|| panic!("{xref} is missing"));
        let (father, mother) = (tree.father("I30").unwrap(), tree.mother("I30").unwrap());
        assert!(at(&father).0 < at("I30").0 && at("I30").0 < at(&mother).0);
        assert_eq!(at(&father).1, at("I30").1);
        // The father's father stands above the father, his mother below.
        if let (Some(up), Some(down)) = (tree.father(&father), tree.mother(&father)) {
            assert!(at(&up).1 < at(&father).1 && at(&down).1 > at(&father).1);
            assert_eq!(at(&up).0, at(&father).0);
        }
        // Nobody twice, nothing on top of each other.
        for (i, a) in boxes.iter().enumerate() {
            for b in &boxes[i + 1..] {
                assert!((a.0 - b.0).abs() >= BOX_W || (a.1 - b.1).abs() >= BOX_H, "{} and {} overlap", a.2, b.2);
            }
        }
        assert_eq!(boxes.len(), time_fan_persons(&tree, "I30", 5).len(), "everybody of five generations, nobody else");
        assert!(compact(&tree, "nobody").items.is_empty());
    }

    #[test]
    fn the_time_fan_places_everybody_by_the_year_of_birth() {
        let tree = demo();
        let persons = time_fan_persons(&tree, "I30", 6);
        assert_eq!(persons[0].xref, "I30");
        // Every parent is placed at least twelve years before the child.
        for p in persons.iter().filter(|p| p.generation > 0) {
            let child = persons.iter().find(|c| c.generation == p.generation - 1 && c.slot == p.slot / 2).expect("the child comes first");
            assert!(p.year <= child.year - 12.0 + 1e-6, "{} {} is not older than {}", p.xref, p.year, child.xref);
        }
        // Karl was born on 23 Aug 1850: exact, and about two thirds through the year.
        let karl = persons.iter().find(|p| p.xref == "I10").expect("Karl is an ancestor of I30");
        assert_eq!(karl.quality, BirthQuality::Exact);
        assert!((karl.year - 1850.64).abs() < 0.01, "{}", karl.year);
        // A date that is only a year is not exact.
        assert_eq!(decimal_year(&crate::date::GedDate::parse("1850")).map(|y| y.floor()), Some(1850.0));
        // Theresia Winkler was born "about 1799": not exact.
        let theresia = time_fan_persons(&tree, "I3", 2).into_iter().find(|p| p.generation == 1 && p.slot == 1).expect("the mother of I3");
        assert_eq!((theresia.quality, theresia.year.floor()), (BirthQuality::Approximate, 1799.0));

        let scene = time_fan(&tree, "I30", 6, 210.0, true);
        let wedges: Vec<(f32, f32, &str)> = scene.items.iter().filter_map(|i| if let Item::Wedge { r0, r1, link, .. } = i { Some((*r0, *r1, link.as_deref().unwrap())) } else { None }).collect();
        assert_eq!(wedges.len(), persons.len());
        // The inner edge of a parent is the outer edge of the child.
        let (father, mother) = (tree.father("I30").unwrap(), tree.mother("I30").unwrap());
        let of = |xref: &str| wedges.iter().find(|w| w.2 == xref).unwrap();
        assert_eq!((of(&father).0, of(&mother).0), (of("I30").1, of("I30").1));
        // The earlier born of the two reaches further out.
        let year = |xref: &str| persons.iter().find(|p| p.xref == xref).unwrap().year;
        assert_eq!(of(&father).1 > of(&mother).1, year(&father) < year(&mother));
        assert!(scene.items.iter().any(|i| matches!(i, Item::Dashed { .. })), "rings or uncertain births are dashed");
        assert!(time_fan(&tree, "nobody", 5, 210.0, true).items.is_empty());
    }


    /// A tree from GEDCOM text.
    fn tree_from(text: &str) -> Tree {
        let store = Store::open_in_memory().unwrap();
        let id = store.import("t", "T", text.as_bytes(), "").unwrap().tree_id;
        store.load(id).unwrap()
    }

    fn texts(scene: &Scene) -> Vec<&str> {
        scene.items.iter().filter_map(|i| if let Item::Text { text, .. } = i { Some(text.as_str()) } else { None }).collect()
    }

    #[test]
    fn a_text_is_cut_to_its_width_and_keeps_its_accents() {
        assert_eq!(fit("Anna", 12.0, false, 100.0), "Anna");
        for name in ["Wolfgang Amadeus ".repeat(20), "歐陽".repeat(50), "e\u{301}\u{323}".repeat(100), "🎄".repeat(100), "مُحَمَّد ".repeat(50)] {
            let short = fit(&name, 12.0, true, 100.0);
            assert!(short.ends_with('…') && text_width(&short, 12.0, true) <= 100.0 && short.chars().count() > 4, "{short}");
        }
        // The accents of the last letter are not torn off.
        assert!(fit(&"e\u{301}\u{323}".repeat(100), 12.0, true, 100.0).ends_with("e\u{301}\u{323}…"));
        // Endless texts: the rest is not even looked at.
        let endless = "W".repeat(5_000_000);
        let start = std::time::Instant::now();
        fit(&endless, 12.0, false, 100.0);
        assert!(start.elapsed().as_millis() < 500);
    }

    #[test]
    fn letters_that_xml_does_not_know_are_left_out() {
        assert_eq!(esc("a\u{0}b\u{1}\u{8}c\u{FFFE}\u{FFFF}d"), "abcd");
        assert_eq!(esc("<A & \"B\">"), "&lt;A &amp; &quot;B&quot;&gt;");
        assert_eq!(esc("one\ntwo"), "one two");
        // An override of the direction would turn the rest of the sheet around.
        assert_eq!(esc("a\u{202E}b"), "ab");
    }

    #[test]
    fn a_loop_among_the_descendants_ends_and_a_child_is_drawn_once() {
        // I1 and I2 are each other's father; I2 is named twice as a child and I1 has the
        // link to the family twice.
        let tree = tree_from("0 @I1@ INDI\n1 NAME A /X/\n1 FAMS @F1@\n1 FAMS @F1@\n1 FAMC @F2@\n0 @I2@ INDI\n1 NAME B /X/\n1 FAMC @F1@\n1 FAMS @F2@\n0 @F1@ FAM\n1 HUSB @I1@\n1 CHIL @I2@\n1 CHIL @I2@\n0 @F2@ FAM\n1 HUSB @I2@\n1 CHIL @I1@\n");
        let scene = descendants(&tree, "I1", usize::MAX);
        assert_no_overlap(&scene);
        let links: Vec<String> = boxes(&scene).into_iter().map(|b| b.2).collect();
        assert_eq!(links.iter().filter(|l| *l == "I2").count(), 1, "{links:?}");
        assert!(links.len() <= 3, "{links:?}");
    }

    #[test]
    fn too_many_descendants_are_cut_with_a_note() {
        let mut ged = String::from("0 @I1@ INDI\n1 NAME Adam /Viele/\n1 FAMS @F1@\n0 @F1@ FAM\n1 HUSB @I1@\n");
        for n in 2..MAX_BOXES + 50 {
            ged.push_str(&format!("1 CHIL @I{n}@\n"));
        }
        for n in 2..MAX_BOXES + 50 {
            ged.push_str(&format!("0 @I{n}@ INDI\n1 NAME Kind /Viele/\n1 FAMC @F1@\n"));
        }
        let tree = tree_from(&ged);
        let scene = descendants(&tree, "I1", 5);
        assert_eq!(boxes(&scene).len(), MAX_BOXES);
        assert!(texts(&scene).iter().any(|t| t.contains("nur die ersten 10000")));
        assert!(!texts(&descendants(&demo(), "I1", 9)).iter().any(|t| t.contains("Zu viele")));
    }

    #[test]
    fn a_long_title_stays_on_the_sheet() {
        let tree = tree_from(&format!("0 @I1@ INDI\n1 NAME {} /Lang/\n", "Maximiliana ".repeat(800)));
        let scene = ancestors(&tree, "I1", 2);
        assert!(scene.title.chars().count() < 120, "{}", scene.title);
        let svg = to_svg(&scene, None, true, true);
        let width: f32 = svg.split("viewBox=\"").nth(1).unwrap().split('"').next().unwrap().split(' ').nth(2).unwrap().parse().unwrap();
        // The SVG holds the title once as a text; it is not wider than the sheet.
        let title = svg.split("</text>").map(|t| t.rsplit('>').next().unwrap()).find(|t| t.starts_with("Vorfahren") || t.starts_with("Ahnen")).unwrap();
        assert!(text_width(title, 18.0, true) <= width - 48.0, "{title} on {width}");
    }

    #[test]
    fn a_person_without_a_name_and_a_year_before_christ() {
        let tree = tree_from("0 @I1@ INDI\n1 SEX M\n1 BIRT\n2 DATE 15 MAR 100 B.C.\n");
        assert!(texts(&fan(&tree, "I1", 3, 240.0)).contains(&"N. N."));
        let scene = ancestors(&tree, "I1", 2);
        assert!(texts(&scene).iter().any(|t| t.contains("v. Chr.")), "{:?}", texts(&scene));
        assert!(!texts(&scene).iter().any(|t| t.contains("-100")));
    }

    #[test]
    fn an_opening_that_is_no_number_gives_a_full_circle() {
        let tree = demo();
        assert_eq!(fan(&tree, "I30", 4, f32::NAN), fan(&tree, "I30", 4, 360.0));
        assert_eq!(fan(&tree, "I30", usize::MAX, 5.0), fan(&tree, "I30", 9, 90.0));
    }
}
