//! The renderer of the engraved tree: a port of `EngravingRenderer.php` of the webtrees
//! module "kupferstich" (version 1.6.2). It gets finished texts and a nested structure of
//! persons and knows nothing about GEDCOM.
//!
//! This file holds the state, the order of the drawing, the small tools and the layout
//! (where each cartouche sits in the crown). The drawing itself is in the sibling files:
//! `scenery` (paper, frame, title, ground, landscape), `wood` (trunk, roots, branches),
//! `foliage` (leaves, twigs, tendrils, birds) and `plates` (cartouches, medallions, ribbons).
//!
//! The port keeps the order of all calculations, because the look of the tree comes from
//! one chain of pseudo random numbers: every branch, leaf and blade of grass takes its
//! numbers in turn, exactly as in the original.

use crate::fonts::Face;

use super::Kind;
use super::canvas::{Align, Canvas, INK, Line, P, Rgb};

pub(super) const PARCHMENT: Rgb = Rgb(246.0, 237.0, 214.0);
pub(super) const WHITE: Rgb = Rgb(255.0, 255.0, 255.0);

/// An event of a person or a couple: sign, date, preposition and place ("* 12. Mai 1874 in Wien").
#[derive(Clone, Debug, Default)]
pub(super) struct EventText {
    pub symbol: String,
    pub date: String,
    /// "in"; "," gives "date, place".
    pub prep: String,
    pub place: String,
}

#[derive(Clone, Debug, Default)]
pub(super) struct PersonText {
    pub given: String,
    pub surname: String,
    pub lines: Vec<EventText>,
}

/// One person of the tree as the caller hands it over.
#[derive(Clone, Debug, Default)]
pub(super) struct Member {
    pub person: PersonText,
    /// Ancestors: the marriage of this person's parents.
    pub union: Option<EventText>,
    /// Descendants: the partners with their marriages.
    pub spouses: Vec<(PersonText, EventText)>,
    /// Ancestors: father and mother; descendants: the children.
    pub children: Vec<Member>,
}

/// Everything the renderer needs for one sheet.
pub(super) struct Sheet {
    pub mode: Kind,
    pub root: Member,
    pub title: String,
    pub subtitle: String,
    pub footer: String,
    pub legend: String,
    /// The year carved into a field stone.
    pub year: String,
    /// Paper size in mm.
    pub width: f64,
    pub height: f64,
    pub parchment: bool,
}

/// The oval between a couple with the sign, date and place of the marriage.
#[derive(Clone, Debug)]
pub(super) struct Medallion {
    pub lines: Vec<Line>,
    pub w: f64,
    pub h: f64,
}

/// A person in the drawing (the PHP array of a node).
#[derive(Clone, Debug)]
pub(super) struct Node {
    pub data: PersonText,
    pub spouses: Vec<(PersonText, EventText)>,
    pub generation: usize,
    pub parent: Option<usize>,
    pub kids: Vec<usize>,
    pub union: Option<EventText>,
    pub med: Option<Medallion>,
    pub mx: f64,
    pub my: f64,
    pub hide_l: bool,
    pub hide_r: bool,
    /// Start, control point and end of the garland that carries a far medallion.
    pub garland: Option<[P; 3]>,
    pub ribbon_text: String,
    pub x: f64,
    pub y: f64,
    pub theta: f64,
    pub w: f64,
    pub h: f64,
    pub leaves: usize,
    pub block: Vec<Line>,
    pub ribbon: f64,
    pub tilt: f64,
    /// Outer size with the scrolls at the sides and the ribbon.
    pub ow: f64,
    pub oh: f64,
}

pub(super) struct Engraver {
    pub c: Canvas,
    pub w: f64,
    pub h: f64,
    /// Scale of lettering and cartouches.
    pub s: f64,
    seed: i64,
    pub paper: Rgb,
    pub parchment: bool,
    /// All persons in drawing order (depth first).
    pub nodes: Vec<Node>,
    /// The course of the branch to each child, by the index of the child.
    pub paths: Vec<Vec<P>>,
    /// The children that have a branch, in the order the branches were grown.
    pub path_order: Vec<usize>,
    /// Sideways start of the main branches at the end of the trunk.
    pub fork: Vec<(usize, f64)>,
    pub trunk_top: f64,
    pub ground: Vec<P>,
    /// Edges of the trunk (left from bottom to top, right from top to bottom).
    pub trunk_left: Vec<P>,
    pub trunk_right: Vec<P>,
    /// Edges of the branch to each child.
    pub edges: Vec<Option<(Vec<P>, Vec<P>)>>,
    /// Occupied areas (cartouches and medallions).
    pub boxes: Vec<[f64; 4]>,
    /// Centre of the crown (the top of the trunk).
    pub cx: f64,
    pub cy: f64,
    /// Half axes of the outermost generation.
    pub ax: f64,
    pub ay: f64,
    pub depth: usize,
    pub ground_top: f64,
    pub title_bottom: f64,
    pub year: String,
}

// ----------------------------------------------------------------------
// Geometry
// ----------------------------------------------------------------------

/// Points of a cubic Bézier curve.
pub(super) fn bezier(p0: P, p1: P, p2: P, p3: P, n: usize) -> Vec<P> {
    let mut out = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = i as f64 / n as f64;
        let u = 1.0 - t;
        out.push([
            u * u * u * p0[0] + 3.0 * u * u * t * p1[0] + 3.0 * u * t * t * p2[0] + t * t * t * p3[0],
            u * u * u * p0[1] + 3.0 * u * u * t * p1[1] + 3.0 * u * t * t * p2[1] + t * t * t * p3[1],
        ]);
    }
    out
}

/// Normals (unit vectors to the left) along a line.
pub(super) fn normals(pts: &[P]) -> Vec<P> {
    let n = pts.len();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let a = pts[i.saturating_sub(1)];
        let b = pts[(i + 1).min(n - 1)];
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let mut l = (dx * dx + dy * dy).sqrt();
        if l == 0.0 {
            l = 1.0;
        }
        out.push([dy / l, -dx / l]);
    }
    out
}

/// A line moved sideways; `offset` per point (positive = left).
pub(super) fn offset(pts: &[P], offset: &[f64]) -> Vec<P> {
    let normals = normals(pts);
    pts.iter().enumerate().map(|(i, p)| [p[0] + normals[i][0] * offset[i], p[1] + normals[i][1] * offset[i]]).collect()
}

/// A line moved sideways by the same distance everywhere.
pub(super) fn offset_by(pts: &[P], distance: f64) -> Vec<P> {
    offset(pts, &vec![distance; pts.len()])
}

/// PHP `array_slice($a, $from, $length)`.
pub(super) fn slice<T: Clone>(a: &[T], from: usize, length: usize) -> Vec<T> {
    let from = from.min(a.len());
    let to = (from + length).min(a.len());
    a[from..to].to_vec()
}

pub(super) fn reversed(mut a: Vec<P>) -> Vec<P> {
    a.reverse();
    a
}

pub(super) fn joined(parts: &[&[P]]) -> Vec<P> {
    let mut out = Vec::with_capacity(parts.iter().map(|p| p.len()).sum());
    for part in parts {
        out.extend_from_slice(part);
    }
    out
}

/// PHP `$c <=> 0`.
pub(super) fn sign(v: f64) -> f64 {
    if v > 0.0 {
        1.0
    } else if v < 0.0 {
        -1.0
    } else {
        0.0
    }
}

pub(super) fn line_height(size: f64) -> f64 {
    size * 0.3528 * 1.2
}

impl Engraver {
    pub fn new(width: f64, height: f64, parchment: bool) -> Engraver {
        Engraver {
            c: Canvas::new(),
            w: width,
            h: height,
            s: 1.0,
            seed: 20261119,
            paper: if parchment { PARCHMENT } else { WHITE },
            parchment,
            nodes: Vec::new(),
            paths: Vec::new(),
            path_order: Vec::new(),
            fork: Vec::new(),
            trunk_top: 20.0,
            ground: Vec::new(),
            trunk_left: Vec::new(),
            trunk_right: Vec::new(),
            edges: Vec::new(),
            boxes: Vec::new(),
            cx: 0.0,
            cy: 0.0,
            ax: 0.0,
            ay: 0.0,
            depth: 0,
            ground_top: 0.0,
            title_bottom: 0.0,
            year: String::new(),
        }
    }

    /// Lays the tree out and draws everything. The drawing is then in `self.c`.
    pub fn render(&mut self, sheet: Sheet) {
        self.year = sheet.year.clone();
        self.layout(sheet.root, sheet.mode);

        // The main branches grow side by side out of the end of the trunk.
        self.fork.clear();
        let kids = self.nodes[0].kids.clone();
        let mut total = 0.0;
        for &kid in &kids {
            total += self.thickness(kid) * 0.8;
        }
        let mut x = self.cx - total / 2.0;
        for &kid in &kids {
            let w = self.thickness(kid) * 0.8;
            self.fork.push((kid, x + w / 2.0 - self.cx));
            x += w;
        }
        // (Not in the original: with dozens of children the trunk was wider than the sheet;
        // here the branches then begin on top of each other.)
        let widest = self.w * 0.2;
        if total > widest {
            for fork in &mut self.fork {
                fork.1 *= widest / total;
            }
            total = widest;
        }
        self.trunk_top = (self.thickness(0) * 1.08).max(total * 1.05);

        // Branches as they grow (crooked, some S-shaped) and slightly tilted cartouches.
        self.paths = vec![Vec::new(); self.nodes.len()];
        self.path_order.clear();
        for i in 0..self.nodes.len() {
            self.nodes[i].tilt = if self.nodes[i].generation == 0 { self.between(-1.0, 1.0) } else { self.between(-3.2, 3.2) };
            for kid in self.nodes[i].kids.clone() {
                self.paths[kid] = self.natural_path(i, kid);
                self.path_order.push(kid);
            }
        }

        self.draw_background();
        self.landscape();
        self.draw_ground();
        self.leaf_haze();
        self.draw_trunk();
        self.ground_front();
        self.twigs();
        self.edges = vec![None; self.nodes.len()];
        for kid in self.path_order.clone() {
            self.draw_branch(kid);
        }
        self.fork_overlay();
        for i in 0..self.nodes.len() {
            for kid in self.nodes[i].kids.clone() {
                self.foliage_along(kid);
            }
            if self.nodes[i].kids.is_empty() && self.nodes[i].generation > 0 {
                self.crown_sprays(i);
            }
        }
        self.birds();
        for i in 0..self.nodes.len() {
            if self.nodes[i].med.is_some() {
                if let Some(garland) = self.nodes[i].garland {
                    self.draw_garland(garland);
                }
            }
        }
        for i in 0..self.nodes.len() {
            self.draw_cartouche(i);
        }
        for i in 0..self.nodes.len() {
            if self.nodes[i].med.is_some() && self.nodes[i].kids.len() >= 2 {
                self.draw_medallion(i);
            }
            if !self.nodes[i].ribbon_text.is_empty() {
                self.draw_union(i);
            }
        }
        self.draw_frame();
        self.draw_title(&sheet.title, &sheet.subtitle);
        self.draw_footer(&sheet.footer, &sheet.legend);
    }

    // ------------------------------------------------------------------
    // Small tools
    // ------------------------------------------------------------------

    /// Size of title and header relative to A1 (A3 smaller, A0 larger).
    pub fn page_scale(&self) -> f64 {
        (1.25f64).min((0.55f64).max(self.w.min(self.h) / 594.0))
    }

    /// The next pseudo random number in 0..1 (the linear congruential generator of the original).
    pub fn rnd(&mut self) -> f64 {
        self.seed = (self.seed * 1103515245 + 12345) & 0x7fff_ffff;
        self.seed as f64 / 0x7fff_ffff as f64
    }

    pub fn between(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.rnd()
    }

    /// +1 or −1, by one random number.
    pub fn coin(&mut self) -> f64 {
        if self.rnd() < 0.5 { 1.0 } else { -1.0 }
    }

    /// A closed, filled shape; with an outline if `outline` > 0.
    pub fn fill_shape(&mut self, pts: &[P], outline: f64, fill: Option<Rgb>) {
        let fill = fill.unwrap_or(self.paper);
        self.c.polygon(pts, Some(fill), (outline > 0.0).then_some((outline, INK)));
    }

    /// An open line in ink.
    pub fn stroke(&mut self, pts: &[P], width: f64) {
        self.c.polyline(pts, width, INK);
    }

    /// Parallel hatching inside an area.
    pub fn hatch(&mut self, clip: &[P], angle: f64, spacing: f64, width: f64, wobble: f64) {
        if clip.len() < 3 || spacing <= 0.0 {
            return;
        }
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in clip {
            min_x = min_x.min(p[0]);
            max_x = max_x.max(p[0]);
            min_y = min_y.min(p[1]);
            max_y = max_y.max(p[1]);
        }
        self.c.begin_clip(&[clip], false);
        let cxm = (min_x + max_x) / 2.0;
        let cym = (min_y + max_y) / 2.0;
        let r = ((max_x - min_x).powi(2) + (max_y - min_y).powi(2)).sqrt() / 2.0 + 1.0;
        let dx = angle.cos();
        let dy = angle.sin();
        let mut o = -r;
        while o <= r {
            let px = cxm - dy * o;
            let py = cym + dx * o;
            if wobble > 0.0 {
                let mut line = Vec::new();
                let mut k = -r;
                while k <= r {
                    let w = ((k + o * 3.0) * 0.7).sin() * wobble;
                    line.push([px + dx * k - dy * w, py + dy * k + dx * w]);
                    k += 2.5;
                }
                self.c.polyline(&line, width, INK);
            } else {
                self.c.line([px - dx * r, py - dy * r], [px + dx * r, py + dy * r], width, INK);
            }
            o += spacing;
        }
        self.c.end();
    }

    /// Text with its baseline at `y`, centred at `x`, in ink.
    pub fn text(&mut self, line: &Line, x: f64, y: f64) {
        self.c.text(line, x, y, Align::Centre, INK, None);
    }

    pub fn covered(&self, x: f64, y: f64, pad: f64) -> bool {
        self.boxes.iter().any(|b| x > b[0] - pad && x < b[2] + pad && y > b[1] - pad && y < b[3] + pad)
    }

    /// A colour between ink and paper (0 = ink, 1 = paper).
    pub fn soft_ink(&self, t: f64) -> Rgb {
        Rgb(INK.0 + (self.paper.0 - INK.0) * t, INK.1 + (self.paper.1 - INK.1) * t, INK.2 + (self.paper.2 - INK.2) * t)
    }

    /// Thickness of the branch to a person: proportional to the root of the number of end
    /// persons, so the cross sections of the twigs add up to that of the branch.
    pub fn thickness(&self, node: usize) -> f64 {
        (32.0f64).min(1.8 + 3.0 * (self.nodes[node].leaves as f64).sqrt())
    }

    // ------------------------------------------------------------------
    // Layout
    // ------------------------------------------------------------------

    fn layout(&mut self, root: Member, mode: Kind) {
        self.nodes.clear();
        self.collect(root, 0, None);
        self.depth = self.nodes.iter().map(|n| n.generation).max().unwrap_or(0);

        let inset = 17.0;
        self.title_bottom = inset + 72.0 * self.page_scale();
        let ground_h = (70.0f64).min(self.h * 0.11);
        self.ground_top = self.h - inset - ground_h;
        let trunk_h = if self.depth <= 2 { self.h * 0.10 } else { self.h * 0.13 };
        self.cx = self.w / 2.0;
        self.cy = self.ground_top - trunk_h;
        let landscape = self.w > self.h;
        let max_angle = (if landscape { 100.0f64 } else { 82.0 }).to_radians();

        // Choose the scale so that all cartouches fit into the crown without overlapping;
        // smaller paper sizes start smaller.
        let avail = 2.0 * max_angle;
        let page = self.w.min(self.h) / 594.0;
        let start = (1.6f64).min(1.6 * page.sqrt());
        let mut span = self.try_scale(start, mode, inset, trunk_h, landscape, avail);
        let mut fits = span >= 0.0;
        if !fits {
            // Find the largest scale that fits by bisection.
            let mut lo = 0.4;
            let mut hi = start;
            for _ in 0..9 {
                let mid = (lo + hi) / 2.0;
                if self.try_scale(mid, mode, inset, trunk_h, landscape, avail) >= 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            span = self.try_scale(lo, mode, inset, trunk_h, landscape, avail);
            fits = span >= 0.0;
            if !fits {
                span = self.arrange(1.0);
            }
        }
        if !fits {
            // Does not fit even when small: push together.
            self.arrange(if span > 0.0 { avail / span } else { 1.0 });
            return;
        }
        // Few persons: fan the crown out wider.
        let leaves = self.nodes[0].leaves;
        let wide = (avail * (if leaves <= 4 { 0.62 } else if leaves <= 8 { 0.78 } else { 0.94 })).min(span * 2.4);
        let squeeze = if span > 0.0 { (1.0f64).max(wide / span) } else { 1.0 };
        if squeeze > 1.0 {
            self.arrange(squeeze);
            if self.overlapping() {
                self.arrange(1.0);
            }
        }
    }

    /// Lays everything out at scale `s`; the angle the crown needs, or −1 if it does not fit.
    fn try_scale(&mut self, s: f64, mode: Kind, inset: f64, trunk_h: f64, landscape: bool, avail: f64) -> f64 {
        self.s = s;
        self.measure_all(mode);
        let outer = self.outer_box_size();
        let trunk = trunk_h.max(self.nodes[0].h + 30.0);
        self.ax = self.w / 2.0 - inset - 10.0 - outer.0 / 2.0;
        self.ay = self.ground_top - trunk - self.title_bottom - outer.1 / 2.0 - 4.0;
        // The crown at most a little higher than wide; the trunk gets longer instead.
        self.ay = self.ay.min(self.ax * (if landscape { 1.05 } else { 1.9 }));
        self.cy = self.title_bottom + outer.1 / 2.0 + 4.0 + self.ay;
        let span = self.arrange(1.0);
        if self.depth == 0 || (span <= avail && self.rings_fit() && !self.overlapping()) { span } else { -1.0 }
    }

    /// Finds the angles of all persons: the leaves one after the other, parents above their
    /// children, then overlaps in each ring are pushed apart (descendants move along).
    /// The result is centred on the vertical and spread by `factor`; returns the angle used.
    fn arrange(&mut self, factor: f64) -> f64 {
        // Start centred: the angle two cartouches need depends on where in the arc they are.
        let needed = self.place_leaves(0.0, false);
        self.place_leaves(-needed / 2.0, true);
        for _ in 0..4 {
            self.center_parents();
            self.recenter();
            for g in 1..=self.depth {
                self.relax_ring(g);
            }
        }
        self.center_parents();
        let span = self.recenter();
        for node in &mut self.nodes {
            node.theta *= factor;
        }
        self.place_inner();
        span * factor
    }

    /// Centres the crown on the vertical; returns the angle it covers.
    fn recenter(&mut self) -> f64 {
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        for node in &self.nodes {
            if node.generation > 0 {
                min = min.min(node.theta);
                max = max.max(node.theta);
            }
        }
        if min == f64::INFINITY {
            return 0.0;
        }
        let mid = (min + max) / 2.0;
        for node in &mut self.nodes {
            node.theta -= mid;
        }
        max - min
    }

    /// Parents (inside) above the middle of their children.
    fn center_parents(&mut self) {
        for i in (0..self.nodes.len()).rev() {
            if let (Some(&first), Some(&last)) = (self.nodes[i].kids.first(), self.nodes[i].kids.last()) {
                self.nodes[i].theta = (self.nodes[first].theta + self.nodes[last].theta) / 2.0;
            }
        }
    }

    /// Brings the persons of one ring to their least distance (the order stays).
    fn relax_ring(&mut self, generation: usize) {
        let ring: Vec<usize> = (0..self.nodes.len()).filter(|&i| self.nodes[i].generation == generation).collect();
        let n = ring.len();
        if n < 2 {
            return;
        }
        // Push to the least distance from left to right and from right to left, then take
        // the mean: both sequences keep the distance, so their mean does too.
        for _ in 0..3 {
            let p: Vec<f64> = ring.iter().map(|&i| self.nodes[i].theta).collect();
            let need: Vec<f64> = (0..n - 1).map(|k| self.step(ring[k], ring[k + 1], (p[k] + p[k + 1]) / 2.0, Some(generation))).collect();
            let mut f = p.clone();
            for k in 1..n {
                f[k] = p[k].max(f[k - 1] + need[k - 1]);
            }
            let mut b = p.clone();
            for k in (0..n - 1).rev() {
                b[k] = p[k].min(b[k + 1] - need[k]);
            }
            let mut moved = false;
            for (k, &i) in ring.iter().enumerate() {
                let d = (f[k] + b[k]) / 2.0 - p[k];
                if d.abs() > 1e-9 {
                    self.shift_subtree(i, d);
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
    }

    fn shift_subtree(&mut self, index: usize, delta: f64) {
        self.nodes[index].theta += delta;
        for kid in self.nodes[index].kids.clone() {
            self.shift_subtree(kid, delta);
        }
    }

    /// Do two cartouches (with scrolls and ribbon) cover each other?
    pub fn overlapping(&self) -> bool {
        let n = self.nodes.len();
        for i in 0..n {
            let a = &self.nodes[i];
            for j in i + 1..n {
                let b = &self.nodes[j];
                if self.couple_medallion(i, j).is_some() {
                    continue;
                }
                if (a.x - b.x).abs() < (a.ow + b.ow) / 2.0 - 2.0 && (a.y - b.y).abs() < (a.oh + b.oh) / 2.0 - 1.0 {
                    return true;
                }
            }
        }
        for node in &self.nodes {
            let Some(med) = &node.med else { continue };
            if node.kids.len() < 2 || node.garland.is_some() {
                continue;
            }
            for (j, other) in self.nodes.iter().enumerate() {
                if j == node.kids[0] || j == node.kids[1] {
                    continue;
                }
                if (node.mx - other.x).abs() < (med.w + other.w) / 2.0 - 1.0 && (node.my - other.y).abs() < (med.h + other.h) / 2.0 - 1.0 {
                    return true;
                }
            }
        }
        false
    }

    /// Stores the persons flat (depth first, children in order).
    fn collect(&mut self, member: Member, generation: usize, parent: Option<usize>) -> usize {
        let index = self.nodes.len();
        self.nodes.push(Node {
            data: member.person,
            spouses: member.spouses,
            generation,
            parent,
            kids: Vec::new(),
            union: member.union,
            med: None,
            mx: 0.0,
            my: 0.0,
            hide_l: false,
            hide_r: false,
            garland: None,
            ribbon_text: String::new(),
            x: 0.0,
            y: 0.0,
            theta: 0.0,
            w: 0.0,
            h: 0.0,
            leaves: 1,
            block: Vec::new(),
            ribbon: 0.0,
            tilt: 0.0,
            ow: 0.0,
            oh: 0.0,
        });
        let mut kids = Vec::new();
        for child in member.children {
            kids.push(self.collect(child, generation + 1, Some(index)));
        }
        if !kids.is_empty() {
            self.nodes[index].leaves = kids.iter().map(|&k| self.nodes[k].leaves).sum();
        }
        self.nodes[index].kids = kids;
        index
    }

    fn measure_all(&mut self, mode: Kind) {
        for node in &mut self.nodes {
            node.med = None;
            node.ribbon_text.clear();
        }
        let depth = self.depth as f64;
        for i in 0..self.nodes.len() {
            let generation = self.nodes[i].generation;
            let root = generation == 0;
            // The root person stays large, even when the crown has to be set small.
            let mut k = if root {
                (2.4f64).min((1.45f64).max(1.1 * self.page_scale() / self.s))
            } else {
                1.0 + 0.4 * ((depth - generation as f64).max(0.0) / (depth - 1.0).max(1.0)).powf(1.3)
            };
            let mut block = self.member_block(i, k, mode);
            // (Not in the original: a root person with many partners stays below half of the sheet.)
            let highest = self.h * 0.45;
            let high = self.block_size(&block).1;
            if root && high > highest {
                k *= highest / high;
                block = self.member_block(i, k, mode);
            }
            let (w, h) = self.block_size(&block);
            self.nodes[i].block = block;
            self.nodes[i].w = w + 2.0 * 6.0 * self.s * k;
            self.nodes[i].h = h + 2.0 * 4.6 * self.s * k;
            // The marriage of the parents (ancestors): a medallion between father and mother;
            // if only one parent is known, a ribbon on that parent's cartouche.
            if mode == Kind::Ancestors && !self.nodes[i].kids.is_empty() {
                if let Some(union) = self.nodes[i].union.clone() {
                    if self.nodes[i].kids.len() >= 2 {
                        let kk = 1.0 + 0.4 * ((depth - generation as f64 - 1.0).max(0.0) / (depth - 1.0).max(1.0)).powf(1.3);
                        let lines = self.union_block(&union, kk);
                        let (mw, mh) = self.block_size(&lines);
                        self.nodes[i].med = Some(Medallion { lines, w: mw * 1.3 + 2.0 * self.s, h: mh * 1.32 + 1.5 * self.s });
                    } else {
                        let kid = self.nodes[i].kids[0];
                        self.nodes[kid].ribbon_text = union_text(&union);
                    }
                }
            }
            let ribbon = !self.nodes[i].ribbon_text.is_empty();
            self.nodes[i].ribbon = if ribbon { 7.5 * self.s * k.min(1.25) } else { 0.0 };
            // Outer size with the C scrolls and the ribbon.
            self.nodes[i].ow = self.nodes[i].w + 2.0 * (0.3 * self.scroll_height(i) + 2.5);
            self.nodes[i].oh = self.nodes[i].h + 2.0 * self.nodes[i].ribbon + 4.0 * self.s;
        }
    }

    /// The lines of a cartouche: the person and, for descendants, the partners.
    fn member_block(&self, index: usize, k: f64, mode: Kind) -> Vec<Line> {
        let mut block = self.person_block(&self.nodes[index].data, k);
        if mode == Kind::Descendants {
            for (spouse, union) in &self.nodes[index].spouses {
                for (n, text) in self.event_lines(union, 8.6 * self.s * k, 46.0 * self.s * k).into_iter().enumerate() {
                    block.push(fit(Line::new(text, Face::Italic, 8.6 * self.s * k, 0.0, if n == 0 { 1.8 } else { 0.0 }), 52.0 * self.s * k));
                }
                for (n, mut line) in self.person_block(spouse, k * 0.88).into_iter().enumerate() {
                    if n == 0 {
                        line.gap = 0.8;
                    }
                    block.push(line);
                }
            }
        }
        block
    }

    /// The lines of the marriage medallion: sign, date, place.
    fn union_block(&self, union: &EventText, k: f64) -> Vec<Line> {
        let s = self.s * k;
        let mut lines = vec![Line::new(if union.symbol.is_empty() { "∞" } else { union.symbol.as_str() }, Face::SemiBold, 11.5 * s, 0.0, 0.0)];
        if !union.date.is_empty() {
            lines.push(fit(Line::new(union.date.clone(), Face::Italic, 7.9 * s, 0.0, -0.6), 30.0 * s));
        }
        if !union.place.is_empty() {
            let place = if union.prep == "," || union.prep.is_empty() { union.place.clone() } else { format!("{} {}", union.prep, union.place) };
            lines.push(fit(Line::new(place, Face::Italic, 7.9 * s, 0.0, 0.0), 30.0 * s));
        }
        lines
    }

    /// The lines of a person: given name(s), SURNAME, life dates.
    fn person_block(&self, person: &PersonText, k: f64) -> Vec<Line> {
        let s = self.s * k;
        let mut lines = Vec::new();
        let given = person.given.trim();
        let sur = person.surname.trim();
        if !given.is_empty() {
            for part in wrap(given, Face::SemiBold, 12.5 * s, 46.0 * s) {
                lines.push(fit(Line::new(part, Face::SemiBold, 12.5 * s, 0.0, 0.0), 50.0 * s));
            }
        }
        if !sur.is_empty() {
            lines.push(fit(Line::new(sur.to_uppercase(), Face::Regular, 9.6 * s, 0.45 * s, 0.2), 50.0 * s));
        }
        let mut first = true;
        for event in &person.lines {
            for text in self.event_lines(event, 8.4 * s, 44.0 * s) {
                lines.push(fit(Line::new(text, Face::Italic, 8.4 * s, 0.0, if first { 1.3 } else { 0.0 }), 50.0 * s));
                first = false;
            }
        }
        lines
    }

    /// An event as one line ("* 12. Mai 1874 in Wien") or, if that is too wide, as two
    /// ("* 12. Mai 1874" / "in Wien").
    fn event_lines(&self, event: &EventText, size: f64, max: f64) -> Vec<String> {
        // Preposition "," (languages without a fitting preposition): "date, place".
        let comma = event.prep == ",";
        let date = format!("{} {}", event.symbol, event.date).trim().to_string();
        let place = if comma { event.place.trim().to_string() } else { format!("{} {}", event.prep, event.place).trim().to_string() };
        if event.place.is_empty() {
            return vec![date];
        }
        if event.date.is_empty() {
            return vec![format!("{} {}", event.symbol, event.place).trim().to_string()];
        }
        let one = format!("{date}{}{place}", if comma { ", " } else { " " });
        if Line::new(one.clone(), Face::Italic, size, 0.0, 0.0).width() <= max {
            return vec![one];
        }
        vec![date, place]
    }

    pub fn block_size(&self, block: &[Line]) -> (f64, f64) {
        let mut w: f64 = 0.0;
        let mut h = 0.0;
        for line in block {
            w = w.max(line.width());
            h += line_height(line.size) + line.gap * self.s;
        }
        (w, h)
    }

    /// Do the generations fit one behind the other (at the top and at the sides)?
    fn rings_fit(&self) -> bool {
        let mut w = vec![0.0f64; self.depth + 1];
        let mut h = vec![0.0f64; self.depth + 1];
        for node in &self.nodes {
            let g = node.generation;
            w[g] = w[g].max(node.ow);
            h[g] = h[g].max(node.oh);
        }
        for g in 0..self.depth {
            let df = self.radius_factor(g + 1) - self.radius_factor(g);
            if self.ay * df < (h[g] + h[g + 1]) / 2.0 + 3.0 * self.s {
                return false;
            }
            if g > 0 && self.ax * df < (w[g] + w[g + 1]) / 2.0 * 0.92 {
                return false;
            }
        }
        true
    }

    fn outer_box_size(&self) -> (f64, f64) {
        let mut w: f64 = 40.0;
        let mut h: f64 = 20.0;
        for node in &self.nodes {
            if node.kids.is_empty() && node.generation > 0 {
                w = w.max(node.ow);
                h = h.max(node.oh);
            }
        }
        (w, h)
    }

    fn radius_factor(&self, generation: usize) -> f64 {
        if self.depth <= 1 {
            return if generation == 0 { 0.0 } else { 1.0 };
        }
        let first = if self.depth >= 5 {
            0.2
        } else if self.depth >= 4 {
            0.26
        } else if self.depth == 3 {
            0.36
        } else {
            0.55
        };
        if generation == 0 { 0.0 } else { first + (generation as f64 - 1.0) / (self.depth as f64 - 1.0) * (1.0 - first) }
    }

    fn ellipse_point(&self, generation: usize, theta: f64) -> P {
        let f = self.radius_factor(generation);
        [self.cx + self.ax * f * theta.sin(), self.cy - self.ay * f * theta.cos()]
    }

    /// Spreads the leaves (persons without further ancestors or descendants) one after the
    /// other over the crown so that the cartouches do not cover each other. Returns the
    /// angle needed.
    fn place_leaves(&mut self, start: f64, store: bool) -> f64 {
        let mut theta = start;
        let mut prev: Option<usize> = None;
        for i in 0..self.nodes.len() {
            if !self.nodes[i].kids.is_empty() || self.nodes[i].generation == 0 {
                continue;
            }
            if let Some(prev) = prev {
                theta += self.step(prev, i, theta, None);
            }
            if store {
                self.nodes[i].theta = theta;
            }
            prev = Some(i);
        }
        theta - start
    }

    /// The angle between two neighbouring cartouches.
    fn step(&self, ia: usize, ib: usize, theta: f64, ring: Option<usize>) -> f64 {
        let a = &self.nodes[ia];
        let b = &self.nodes[ib];
        let generation = ring.unwrap_or(a.generation.max(b.generation));
        let f = (0.1f64).max(self.radius_factor(generation));
        let med = self.couple_medallion(ia, ib);
        let (w, h) = match med {
            Some(med) => ((a.w + b.w) / 2.0 + med.w + 1.5 * self.s, (a.h + b.h) / 2.0 + med.h + 1.5 * self.s),
            None => ((a.ow + b.ow) / 2.0, (a.oh + b.oh) / 2.0),
        };
        let mut d = 0.0;
        let t = theta;
        for _ in 0..3 {
            let tm = t + d / 2.0;
            let tx = self.ax * f * tm.cos();
            let ty = self.ay * f * tm.sin();
            let ds = (tx * tx + ty * ty).sqrt();
            let ux = tx.abs() / ds;
            let uy = ty.abs() / ds;
            let need = (if ux > 1e-6 { w / ux } else { 1e9 }).min(if uy > 1e-6 { h / uy } else { 1e9 }) + (if med.is_some() { 2.0 } else { 6.0 }) * self.s;
            d = need / ds;
        }
        d
    }

    /// The medallion that lies between two persons (the parents of the same child), if any.
    fn couple_medallion(&self, ia: usize, ib: usize) -> Option<&Medallion> {
        let parent = self.nodes[ia].parent?;
        if self.nodes[ib].parent != Some(parent) {
            return None;
        }
        self.nodes[parent].med.as_ref()
    }

    /// The cartouche of the root person: at the trunk, below the fork (cy).
    fn root_y(&self) -> f64 {
        let h = self.nodes[0].h + 2.0 * self.nodes[0].ribbon;
        let drop = (h / 2.0 + 9.0).max((self.ground_top - self.cy) * 0.42);
        (self.cy + drop).min(self.ground_top - h / 2.0 - 4.0)
    }

    /// Positions from the angles.
    fn place_inner(&mut self) {
        self.boxes.clear();
        for i in 0..self.nodes.len() {
            let [x, y] = if self.nodes[i].generation == 0 { [self.cx, self.root_y()] } else { self.ellipse_point(self.nodes[i].generation, self.nodes[i].theta) };
            let node = &mut self.nodes[i];
            node.x = x;
            node.y = y;
            node.hide_l = false;
            node.hide_r = false;
            self.boxes.push([x - node.w / 2.0, y - node.h / 2.0 - node.ribbon, x + node.w / 2.0, y + node.h / 2.0]);
        }
        // Marriage medallions between the cartouches of the couple.
        for i in 0..self.nodes.len() {
            let Some(med) = self.nodes[i].med.clone() else { continue };
            if self.nodes[i].kids.len() < 2 {
                continue;
            }
            let ia = self.nodes[i].kids[0];
            let ib = self.nodes[i].kids[1];
            let a = self.nodes[ia].clone();
            let b = self.nodes[ib].clone();
            let gx = (b.x - a.x).abs() - (a.w + b.w) / 2.0;
            let gy = (b.y - a.y).abs() - (a.h + b.h) / 2.0;
            self.nodes[i].garland = None;
            if gx.max(gy) > med.w.max(med.h) + 9.0 * self.s {
                // Far apart: a garland from cartouche to cartouche, the medallion hangs in the middle.
                let edge = |from: &Node, to: &Node| -> P {
                    let dx = to.x - from.x;
                    let dy = to.y - from.y;
                    let t = (if dx.abs() > 1e-6 { (from.w / 2.0) / dx.abs() } else { 1e9 }).min(if dy.abs() > 1e-6 { (from.h / 2.0) / dy.abs() } else { 1e9 });
                    [from.x + dx * t * 0.92, from.y + dy * t * 0.92]
                };
                let ea = edge(&a, &b);
                let eb = edge(&b, &a);
                let mid = [(ea[0] + eb[0]) / 2.0, (ea[1] + eb[1]) / 2.0];
                let dist = ((eb[0] - ea[0]).powi(2) + (eb[1] - ea[1]).powi(2)).sqrt();
                // It sags towards the centre of the crown (so downwards at the top).
                let ix = self.cx - mid[0];
                let iy = self.cy - mid[1];
                let mut il = (ix * ix + iy * iy).sqrt();
                if il == 0.0 {
                    il = 1.0;
                }
                let sag = (24.0f64).min((5.0f64).max(dist * 0.13));
                let ctrl = [mid[0] + ix / il * sag * 2.0, mid[1] + iy / il * sag * 2.0];
                let at = |t: f64| -> P {
                    [
                        (1.0 - t).powi(2) * ea[0] + 2.0 * (1.0 - t) * t * ctrl[0] + t * t * eb[0],
                        (1.0 - t).powi(2) * ea[1] + 2.0 * (1.0 - t) * t * ctrl[1] + t * t * eb[1],
                    ]
                };
                let mut spot = at(0.5);
                for t in [0.5, 0.42, 0.58, 0.34, 0.66, 0.26, 0.74] {
                    let q = at(t);
                    let free = !self.nodes.iter().any(|other| (q[0] - other.x).abs() < (med.w + other.ow) / 2.0 && (q[1] - other.y).abs() < (med.h + other.oh) / 2.0);
                    if free {
                        spot = q;
                        break;
                    }
                }
                self.nodes[i].garland = Some([ea, ctrl, eb]);
                self.nodes[i].mx = spot[0];
                self.nodes[i].my = spot[1] + med.h * 0.3;
                self.boxes.push([spot[0] - med.w / 2.0, spot[1] - med.h / 2.0, spot[0] + med.w / 2.0, spot[1] + med.h]);
                continue;
            }
            let (mx, my);
            if gx >= gy {
                // Side by side: the scrolls that face each other are left out.
                let (il, ir) = if a.x <= b.x { (ia, ib) } else { (ib, ia) };
                let l = &self.nodes[il];
                let r = &self.nodes[ir];
                mx = (l.x + l.w / 2.0 + r.x - r.w / 2.0) / 2.0;
                my = (l.y + r.y) / 2.0;
                self.nodes[il].hide_r = true;
                self.nodes[ir].hide_l = true;
            } else {
                let (it, iu) = if a.y <= b.y { (ia, ib) } else { (ib, ia) };
                let t = &self.nodes[it];
                let u = &self.nodes[iu];
                mx = (t.x + u.x) / 2.0;
                my = (t.y + t.h / 2.0 + u.y - u.h / 2.0) / 2.0;
            }
            self.nodes[i].mx = mx;
            self.nodes[i].my = my;
            self.boxes.push([mx - med.w / 2.0, my - med.h / 2.0, mx + med.w / 2.0, my + med.h / 2.0]);
        }
    }

    /// The height of the C scrolls: as the cartouche, limited for high cartouches (with partners).
    pub fn scroll_height(&self, node: usize) -> f64 {
        let n = &self.nodes[node];
        n.h.min(34.0 * self.s * if n.generation == 0 { 1.6 } else { 1.0 })
    }
}

/// The marriage as one line ("∞ 12. Juni 1898 in Wien").
fn union_text(union: &EventText) -> String {
    let symbol = if union.symbol.is_empty() { "∞" } else { union.symbol.as_str() };
    let mut text = format!("{symbol} {}", union.date).trim().to_string();
    if !union.place.is_empty() {
        if union.prep == "," {
            text.push_str(", ");
        } else {
            text.push_str(&format!(" {} ", union.prep.trim()));
        }
        text.push_str(&union.place);
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// More lines of given names than this do not fit into a cartouche.
const GIVEN_LINES: usize = 4;

/// Spreads words over lines, at most `GIVEN_LINES`.
fn wrap(text: &str, face: Face, size: f64, max: f64) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let attempt = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if !line.is_empty() && Line::new(attempt.clone(), face, size, 0.0, 0.0).width() > max {
            out.push(std::mem::replace(&mut line, word.to_string()));
            if out.len() == GIVEN_LINES {
                out[GIVEN_LINES - 1].push('…');
                return out;
            }
        } else {
            line = attempt;
        }
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

/// Makes lines that are too wide smaller; what is still too wide then is cut ("Maximilia…"),
/// or one endless word would make the cartouche wider than the sheet. (The original does
/// not cut.)
fn fit(mut line: Line, max: f64) -> Line {
    let w = line.width();
    if w > max {
        line.size *= (0.68f64).max(max / w);
    }
    if w * 0.68 > max {
        line.text = cut(&line, max);
    }
    line
}

/// As much of the text of a line as has room, with dots behind it.
fn cut(line: &Line, max: f64) -> String {
    let wide = |text: &str| Line { text: text.to_string(), ..line.clone() }.width() + line.space.max(0.0);
    let mut room = max - wide("…");
    let mut out = String::new();
    for c in line.text.chars() {
        room -= wide(c.encode_utf8(&mut [0; 4]));
        if room < 0.0 {
            break;
        }
        out.push(c);
    }
    format!("{}…", out.trim_end())
}
