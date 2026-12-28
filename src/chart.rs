//! Charts as drawings: boxes, lines, texts and wedges with fixed positions.
//!
//! A chart is laid out once into a `Scene`. The same scene is painted on screen and written
//! as SVG (and from there as PDF or PNG), so what is printed is what is shown.

use std::collections::HashSet;

use crate::model::{Sex, Tree};
use crate::relation::{Path, Step};

pub type Rgb = (u8, u8, u8);

pub const TEXT: Rgb = (28, 28, 28);
pub const WEAK: Rgb = (96, 96, 96);
pub const LINE: Rgb = (140, 140, 140);
const MALE: (Rgb, Rgb) = ((222, 235, 250), (118, 158, 208));
const FEMALE: (Rgb, Rgb) = ((252, 229, 236), (214, 140, 166));
const NEUTRAL: (Rgb, Rgb) = ((238, 238, 238), (160, 160, 160));

pub const BOX_W: f32 = 210.0;
pub const BOX_H: f32 = 56.0;
const H_GAP: f32 = 44.0;
const V_GAP: f32 = 14.0;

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
            'm' | 'w' | 'M' | 'W' => 0.86,
            '–' | '…' => 0.6,
            c if c.is_ascii_uppercase() => 0.68,
            c if c.is_ascii_digit() => 0.56,
            c if c.is_ascii_lowercase() => 0.54,
            c if c.is_uppercase() => 0.7,
            _ => 0.56,
        })
        .sum();
    em * size * if bold { 1.06 } else { 1.0 }
}

/// Cuts a text so that it fits the width ("Maximilian Baumgar…").
pub fn fit(text: &str, size: f32, bold: bool, max_width: f32) -> String {
    if text_width(text, size, bold) <= max_width {
        return text.to_string();
    }
    let mut out: String = text.to_string();
    while !out.is_empty() && text_width(&out, size, bold) + size * 0.6 > max_width {
        out.pop();
    }
    format!("{}…", out.trim_end())
}

/// "* 1850 Linz" / "† 1920 Wien" (the smallest part of the place).
fn life_lines(tree: &Tree, xref: &str) -> (String, String) {
    let Some(p) = tree.person(xref) else { return (String::new(), String::new()) };
    let line = |symbol: &str, event: &Option<crate::model::Event>| match event {
        Some(e) => {
            let place = e.place.split(',').next().unwrap_or("").trim();
            let date = if e.date.first.map(|d| d.day > 0).unwrap_or(false) && e.date.kind == crate::date::Kind::Exact {
                let d = e.date.first.unwrap();
                format!("{}.{}.{}", d.day, d.month, d.year)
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
        place_ancestor(tree, root, 1, 0, generations.max(1), &mut y, &mut items, &mut Vec::new());
    }
    finish(format!("Ahnentafel von {}", tree.person_name(root)), items)
}

// ----- descendants -----

const PARTNER_GAP: f32 = 4.0;

struct DescLayout<'a> {
    tree: &'a Tree,
    max: usize,
    items: Vec<Item>,
}

impl DescLayout<'_> {
    fn families(&self, xref: &str, on_path: &HashSet<String>) -> Vec<(String, Option<String>)> {
        if on_path.contains(xref) { Vec::new() } else { self.tree.partner_families(xref) }
    }

    fn children(&self, fam: &str, generation: usize) -> Vec<String> {
        if generation + 1 >= self.max { Vec::new() } else { self.tree.family(fam).map(|f| f.children.clone()).unwrap_or_default() }
    }

    fn height(&self, xref: &str, generation: usize, on_path: &mut HashSet<String>) -> f32 {
        let families = self.families(xref, on_path);
        let partners = families.iter().filter(|(_, p)| p.is_some()).count();
        let own = BOX_H + partners as f32 * (BOX_H + PARTNER_GAP);
        on_path.insert(xref.to_string());
        let mut kids = 0.0;
        let mut n = 0;
        for (fam, _) in &families {
            for child in self.children(fam, generation) {
                kids += self.height(&child, generation + 1, on_path);
                n += 1;
            }
        }
        on_path.remove(xref);
        if n > 1 {
            kids += (n - 1) as f32 * V_GAP;
        }
        own.max(kids)
    }

    /// Places the person with partners and descendants; returns the middle of the own box.
    fn place(&mut self, xref: &str, generation: usize, top: f32, on_path: &mut HashSet<String>) -> f32 {
        let tree = self.tree;
        let families = self.families(xref, on_path);
        let partners = families.iter().filter(|(_, p)| p.is_some()).count();
        let own = BOX_H + partners as f32 * (BOX_H + PARTNER_GAP);
        let block = self.height(xref, generation, on_path);
        let x = generation as f32 * (BOX_W + H_GAP);
        let own_top = top + (block - own) / 2.0;
        person_box(tree, xref, x, own_top, "", &mut self.items);
        on_path.insert(xref.to_string());
        let mut kids_height = 0.0;
        let mut n = 0;
        for (fam, _) in &families {
            for child in self.children(fam, generation) {
                kids_height += self.height(&child, generation + 1, on_path);
                n += 1;
            }
        }
        if n > 1 {
            kids_height += (n - 1) as f32 * V_GAP;
        }
        let mut child_top = top + (block - kids_height) / 2.0;
        let mut partner_y = own_top + BOX_H + PARTNER_GAP;
        for (fam, partner) in &families {
            // Children hang on the partner's box, or on the person's own box without one.
            let source_y = match partner {
                Some(p) => {
                    person_box(tree, p, x, partner_y, "", &mut self.items);
                    let married = tree.family(fam).and_then(|f| f.marriage.as_ref()).map(|m| m.date.short()).unwrap_or_default();
                    self.items.push(Item::Text { x: x + BOX_W - 6.0, y: partner_y + 11.0, text: format!("∞ {married}").trim().to_string(), size: 9.0, bold: false, color: WEAK, anchor: Anchor::End, angle: 0.0 });
                    let y = partner_y + BOX_H / 2.0;
                    partner_y += BOX_H + PARTNER_GAP;
                    y
                }
                None => own_top + BOX_H / 2.0,
            };
            for child in self.children(fam, generation) {
                let h = self.height(&child, generation + 1, on_path);
                let center = self.place(&child, generation + 1, child_top, on_path);
                self.items.push(elbow((x + BOX_W, source_y), (x + BOX_W + H_GAP, center)));
                child_top += h + V_GAP;
            }
        }
        on_path.remove(xref);
        own_top + BOX_H / 2.0
    }
}

/// Descendants from left to right; partners stand below the person, children to the right.
pub fn descendants(tree: &Tree, root: &str, generations: usize) -> Scene {
    let mut layout = DescLayout { tree, max: generations.max(1), items: Vec::new() };
    if tree.person(root).is_some() {
        layout.place(root, 0, 0.0, &mut HashSet::new());
    }
    finish(format!("Nachkommen von {}", tree.person_name(root)), layout.items)
}

// ----- fan -----

/// Fan chart of the ancestors. `spread` is the opening in degrees (180, 240, 360 …).
pub fn fan(tree: &Tree, root: &str, generations: usize, spread: f32) -> Scene {
    let generations = generations.clamp(2, 9);
    let spread = spread.clamp(90.0, 360.0).to_radians();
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
                let p = tree.person(xref).and_then(|p| p.names.first().cloned()).unwrap_or_default();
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
                    let p = tree.person(xref).and_then(|p| p.names.first().cloned()).unwrap_or_default();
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
                        let width = (a1 - a0) * r - 8.0;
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
    finish(format!("Fächer der Ahnen von {}", tree.person_name(root)), items)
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
        Some((_, last)) => format!("{} ist {} von {}", tree.person_name(last), crate::relation::describe(tree, path), tree.person_name(&path.start)),
        None => tree.person_name(&path.start),
    };
    finish(title, items)
}

// ----- SVG -----

fn esc(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn rgb(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

/// Paper sizes for printing (name, width and height in millimetres, portrait).
pub const PAPER: [(&str, f32, f32); 5] = [("A4", 210.0, 297.0), ("A3", 297.0, 420.0), ("A2", 420.0, 594.0), ("A1", 594.0, 841.0), ("A0", 841.0, 1189.0)];

/// Writes the scene as SVG. With `page` (width, height in mm) the chart is scaled to fit
/// that page; without it the drawing keeps its own size (96 px = 1 inch).
pub fn to_svg(scene: &Scene, page: Option<(f32, f32)>, background: bool, with_title: bool) -> String {
    let margin = 24.0;
    let title_h = if with_title && !scene.title.is_empty() { 34.0 } else { 0.0 };
    let (w, h) = (scene.width + 2.0 * margin, scene.height + 2.0 * margin + title_h);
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
        out.push_str(&format!("<text x=\"0\" y=\"{}\" font-size=\"18\" font-weight=\"bold\" fill=\"{}\">{}</text>\n", -margin - 6.0, rgb(TEXT), esc(&scene.title)));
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
}
