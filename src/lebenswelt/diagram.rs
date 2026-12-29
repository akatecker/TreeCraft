//! The circle diagram: the person in the middle, the family around. Inside the closest
//! relatives, outside the more distant ones; at the top the ancestors (father's side on the
//! left, mother's side on the right), on the right the partners with their family, at the
//! bottom the children, on the left the siblings.
//!
//! The layout follows `subjektiv.js` of the original module step by step.

use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

use super::State;
use super::people::Branch;
use crate::chart::{self, Anchor, Item, Rgb};
use crate::model::Sex;

/// Smallest distance of neighbours on a ring.
const MIN_ARC: f64 = 92.0;
/// Radius of the inner ring.
const FIRST_RING: f64 = 160.0;
/// Smallest distance between rings.
const RING_GAP: f64 = 125.0;
/// At most this much angle (radians) per person at the rim.
const MAX_LEAF: f64 = 0.55;
/// Couples with a marriage date stand a little further apart.
const COUPLE_GAP: f64 = 1.35;

const RADIUS_FOCUS: f64 = 38.0;
const RADIUS_PERSON: f64 = 21.0;
const RADIUS_DOT: f64 = 6.0;

const WHITE: Rgb = (255, 255, 255);
const RING: Rgb = (217, 210, 202);
const EDGE: Rgb = (202, 202, 202);
const COUPLE: Rgb = (247, 197, 140);
const JOINT: Rgb = (243, 164, 77);
const COUPLE_LABEL: Rgb = (138, 74, 0);
const DOT: Rgb = (195, 195, 195);
const INK: Rgb = (51, 51, 51);
const GREY: Rgb = (122, 122, 122);
const PRIMARY: Rgb = (238, 125, 0);
const FILL_DEAD: Rgb = (235, 235, 235);
const FILL_UNKNOWN: Rgb = (247, 245, 242);
const FILL_FOCUS: Rgb = (253, 242, 230);
const MALE: Rgb = (63, 111, 176);
const FEMALE: Rgb = (200, 70, 122);
const NEUTRAL: Rgb = (140, 140, 140);

/// What the diagram shows of a person.
#[derive(Clone, Debug)]
pub(super) struct NodeInfo {
    pub state: State,
    /// Related by marriage (dashed circle).
    pub by_marriage: bool,
    /// Only a small dot: a connecting person, or hidden by a toggle.
    pub dot: bool,
    /// A connecting person that is not shown itself (dashed line to it).
    pub ghost: bool,
    pub sex: Sex,
    pub given: String,
    pub rel: String,
    pub mark: String,
    pub sub: String,
}

/// A unit as the diagram needs it: the persons, the anchor, the branch, the units below,
/// the marriage date per partner (on the couple line to the anchor), the marriage date on
/// the line from the middle (partners of the starting person), the other parent of the anchor.
#[derive(Clone, Debug)]
pub(super) struct DUnit {
    pub members: Vec<String>,
    pub anchor: usize,
    pub branch: Branch,
    pub children: Vec<DUnit>,
    pub labels: Vec<String>,
    pub edge_label: String,
    pub other_parent: Option<String>,
}

struct LU {
    m: Vec<String>,
    a: usize,
    b: Branch,
    c: Vec<usize>,
    lab: HashMap<String, String>,
    e: String,
    p: Option<String>,
    gap: Vec<f64>,
    span: f64,
    w: f64,
    mid: f64,
}

/// Where a person stands: position, angle (0 = up, clockwise) and radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pos {
    pub x: f64,
    pub y: f64,
    pub t: f64,
    pub r: f64,
}

pub(super) struct Layout {
    units: Vec<LU>,
    top: Vec<usize>,
    /// The persons in the order they were placed, the middle first.
    pub order: Vec<String>,
    pub pos: HashMap<String, Pos>,
    /// Radius of each ring (index 0 is the middle).
    pub radius: Vec<f64>,
}

fn polar(r: f64, t: f64) -> (f64, f64) {
    (r * t.sin(), -r * t.cos())
}

fn turn(t: f64) -> f64 {
    t.sin().atan2(t.cos())
}

fn add(units: &[DUnit], arena: &mut Vec<LU>) -> Vec<usize> {
    let mut out = Vec::new();
    for unit in units {
        let children = add(&unit.children, arena);
        let mut lab = HashMap::new();
        for (i, label) in unit.labels.iter().enumerate() {
            if !label.is_empty() {
                lab.insert(unit.members[i].clone(), label.clone());
            }
        }
        arena.push(LU { m: unit.members.clone(), a: unit.anchor, b: unit.branch, c: children, lab, e: unit.edge_label.clone(), p: unit.other_parent.clone(), gap: Vec::new(), span: 0.0, w: 0.0, mid: 0.0 });
        out.push(arena.len() - 1);
    }
    out
}

/// Step 0: Arranges couples: with several partners the person stands in the middle, the children
/// grouped by their other parent; couples with a marriage date a little further apart.
fn arrange(arena: &mut [LU], list: &[usize]) {
    for &i in list {
        let anchor = arena[i].m[arena[i].a].clone();
        let others: Vec<String> = arena[i].m.iter().filter(|id| **id != anchor).cloned().collect();
        if others.len() >= 2 && arena[i].b != Branch::Father && arena[i].b != Branch::Mother {
            let k = others.len() / 2;
            let mut m = others[..k].to_vec();
            m.push(anchor.clone());
            m.extend_from_slice(&others[k..]);
            arena[i].m = m;
            arena[i].a = k;
        }
        let mut keyed: Vec<(usize, usize)> = arena[i]
            .c
            .iter()
            .map(|&c| {
                let key = arena[c].p.as_ref().and_then(|p| arena[i].m.iter().position(|id| id == p)).unwrap_or(arena[i].a);
                (key, c)
            })
            .collect();
        keyed.sort_by_key(|(key, _)| *key);
        arena[i].c = keyed.into_iter().map(|(_, c)| c).collect();
        let unit = &arena[i];
        let gap: Vec<f64> = (1..unit.m.len())
            .map(|j| {
                let (left, right) = (&unit.m[j - 1], &unit.m[j]);
                if (*left == anchor && unit.lab.contains_key(right)) || (*right == anchor && unit.lab.contains_key(left)) { COUPLE_GAP } else { 1.0 }
            })
            .collect();
        arena[i].span = gap.iter().sum();
        arena[i].gap = gap;
        let children = arena[i].c.clone();
        arrange(arena, &children);
    }
}

/// Step 1: The weight of a unit: the number of places at the rim.
fn weigh(arena: &mut [LU], i: usize) -> f64 {
    let children = arena[i].c.clone();
    let below: f64 = children.iter().map(|&c| weigh(arena, c)).sum();
    arena[i].w = (arena[i].span + 1.0).max(below).max(1.0);
    arena[i].w
}

/// Step 3: The target angle of each unit: the middle of its range, the descendants below.
fn place(arena: &mut [LU], rings: &mut Vec<Vec<usize>>, i: usize, start: f64, ring: usize, leaf: f64) {
    arena[i].mid = start + arena[i].w * leaf / 2.0;
    while rings.len() <= ring {
        rings.push(Vec::new());
    }
    rings[ring].push(i);
    let children = arena[i].c.clone();
    let below: f64 = children.iter().map(|&c| arena[c].w).sum();
    let mut s = arena[i].mid - below * leaf / 2.0;
    for c in children {
        place(arena, rings, c, s, ring + 1, leaf);
        s += arena[c].w * leaf;
    }
}

fn shift(arena: &mut [LU], i: usize, delta: f64) {
    arena[i].mid += delta;
    for c in arena[i].c.clone() {
        shift(arena, c, delta);
    }
}

/// Hangs the children below their parents: below the middle of the couple line if the other
/// parent stands next to the anchor, else below the person itself.
fn hang(arena: &mut [LU], pos: &HashMap<String, Pos>, i: usize, leaf: f64) {
    if arena[i].c.is_empty() {
        return;
    }
    struct Part {
        other: Option<String>,
        list: Vec<usize>,
        w: f64,
        c: f64,
    }
    let anchor = arena[i].m[arena[i].a].clone();
    let Some(ta) = pos.get(&anchor).map(|p| p.t) else { return };
    let mut parts: Vec<Part> = Vec::new();
    for &c in &arena[i].c {
        let other = arena[c].p.clone().filter(|p| *p != anchor && arena[i].m.contains(p) && pos.contains_key(p));
        let index = match parts.iter().position(|part| part.other == other) {
            Some(index) => index,
            None => {
                let centre = match &other {
                    Some(other) => ta + turn(pos[other].t - ta) / 2.0,
                    None => ta,
                };
                parts.push(Part { other: other.clone(), list: Vec::new(), w: 0.0, c: centre });
                parts.len() - 1
            }
        };
        parts[index].list.push(c);
        parts[index].w += arena[c].w * leaf;
    }
    for _ in 0..100 {
        if parts.len() < 2 {
            break;
        }
        let mut moved = false;
        for j in 0..parts.len() - 1 {
            let gap = parts[j + 1].c - parts[j].c;
            let need = (parts[j].w + parts[j + 1].w) / 2.0;
            if gap < need - 1e-6 {
                parts[j].c -= (need - gap) / 2.0;
                parts[j + 1].c += (need - gap) / 2.0;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    for part in parts {
        let mut s = part.c - part.w / 2.0;
        for c in part.list {
            let delta = s + arena[c].w * leaf / 2.0 - arena[c].mid;
            shift(arena, c, delta);
            s += arena[c].w * leaf;
        }
    }
}

/// Places everybody on the rings.
pub(super) fn layout(center: &str, units: &[DUnit]) -> Layout {
    let mut arena = Vec::new();
    let top = add(units, &mut arena);
    arrange(&mut arena, &top);
    let total: f64 = top.iter().map(|&u| weigh(&mut arena, u)).sum();
    let leaf = if total > 0.0 { (TAU / total).min(MAX_LEAF) } else { MAX_LEAF };

    // 2. The main branches in their direction; overlaps are pushed apart.
    struct Group {
        b: Branch,
        units: Vec<usize>,
        w: f64,
        c: f64,
        s: f64,
    }
    let mut groups: Vec<Group> = Vec::new();
    for &u in &top {
        let branch = arena[u].b;
        let index = match groups.iter().position(|g| g.b == branch) {
            Some(index) => index,
            None => {
                groups.push(Group { b: branch, units: Vec::new(), w: 0.0, c: 0.0, s: 0.0 });
                groups.len() - 1
            }
        };
        groups[index].units.push(u);
        groups[index].w += arena[u].w;
    }
    let lower = groups.iter().any(|g| matches!(g.b, Branch::Child | Branch::Spouse));
    for g in &mut groups {
        let degrees: f64 = match g.b {
            Branch::Mother => 45.0,
            Branch::Spouse => 110.0,
            Branch::Child => 180.0,
            Branch::Sibling if lower => 250.0,
            Branch::Sibling => 180.0,
            Branch::Father => 315.0,
            Branch::None => 180.0,
        };
        g.c = degrees * PI / 180.0;
        g.s = g.w * leaf;
    }
    let n = groups.len();
    for _ in 0..500 {
        if n < 2 {
            break;
        }
        let mut moved = false;
        for i in 0..n {
            let j = (i + 1) % n;
            let gap = groups[j].c + if i == n - 1 { TAU } else { 0.0 } - groups[i].c;
            let need = (groups[i].s + groups[j].s) / 2.0;
            if gap < need - 1e-6 {
                let push = (need - gap) / 2.0;
                groups[i].c -= push;
                groups[j].c += push;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }

    let mut rings: Vec<Vec<usize>> = vec![Vec::new()];
    for g in &groups {
        let mut s = g.c - g.s / 2.0;
        for &u in &g.units {
            place(&mut arena, &mut rings, u, s, 1, leaf);
            s += arena[u].w * leaf;
        }
    }

    // 4. The radii: enough room for everybody on a ring.
    let depth = rings.len() - 1;
    let mut radius = vec![0.0; depth + 1];
    for k in 1..=depth {
        let n: f64 = rings[k].iter().map(|&u| arena[u].span + 1.0).sum();
        let least = if k == 1 { FIRST_RING } else { radius[k - 1] + RING_GAP };
        radius[k] = least.max(n * MIN_ARC / TAU * 1.1);
    }
    if depth > 0 {
        radius[depth] = radius[depth].max(MIN_ARC / leaf);
        for k in (1..depth).rev() {
            radius[k] = radius[k].max(radius[depth] * k as f64 / depth as f64 * 0.85);
        }
        for k in 2..=depth {
            radius[k] = radius[k].max(radius[k - 1] + RING_GAP);
        }
    }

    // 5. Ring by ring from the inside: overlaps are resolved (the order stays), then the
    //    children are hung below their parents.
    let mut pos: HashMap<String, Pos> = HashMap::new();
    let mut order = vec![center.to_string()];
    pos.insert(center.to_string(), Pos { x: 0.0, y: 0.0, t: 0.0, r: 0.0 });
    for k in 1..=depth {
        struct Seat {
            id: String,
            unit: usize,
            index: usize,
            t: f64,
        }
        let mut ring: Vec<Seat> = Vec::new();
        let mut slots = 0.0;
        let r = radius[k];
        for &u in &rings[k] {
            slots += arena[u].span + 1.0;
        }
        let d = (MIN_ARC / r).min(TAU / slots.max(1.0));
        for &u in &rings[k] {
            let unit = &arena[u];
            let mut off = -unit.span / 2.0;
            for (i, id) in unit.m.iter().enumerate() {
                ring.push(Seat { id: id.clone(), unit: u, index: i, t: unit.mid + off * d });
                off += unit.gap.get(i).copied().unwrap_or(0.0);
            }
        }
        let n = ring.len();
        for _ in 0..600 {
            if n < 2 {
                break;
            }
            let mut moved = false;
            for i in 0..n {
                let j = (i + 1) % n;
                let gap = ring[j].t + if i == n - 1 { TAU } else { 0.0 } - ring[i].t;
                let need = if ring[i].unit == ring[j].unit && ring[j].index == ring[i].index + 1 { d * arena[ring[i].unit].gap[ring[i].index] } else { d };
                if gap < need - 1e-6 {
                    let push = (need - gap) / 2.0;
                    ring[i].t -= push;
                    ring[j].t += push;
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
        for seat in ring {
            let (x, y) = polar(r, seat.t);
            if pos.insert(seat.id.clone(), Pos { x, y, t: seat.t, r }).is_none() {
                order.push(seat.id);
            }
        }
        for u in rings[k].clone() {
            hang(&mut arena, &pos, u, leaf);
        }
    }
    Layout { units: arena, top, order, pos, radius }
}

fn f(p: (f64, f64)) -> (f32, f32) {
    (p.0 as f32, p.1 as f32)
}

fn short(text: &str, max: usize) -> String {
    if text.chars().count() > max { format!("{}…", text.chars().take(max - 1).collect::<String>()) } else { text.to_string() }
}

/// Mixes a colour with white (what a transparent stroke looks like on paper).
fn faded(color: Rgb, opacity: f32) -> Rgb {
    let mix = |c: u8| (c as f32 * opacity + 255.0 * (1.0 - opacity)).round() as u8;
    (mix(color.0), mix(color.1), mix(color.2))
}

fn line(points: Vec<(f32, f32)>, color: Rgb, width: f32, dashed: bool) -> Item {
    if dashed { Item::Dashed { points, color, width, on: 3.0, off: 4.0 } } else { Item::Line { points, color, width } }
}

/// Step 6: Draws the diagram. The shapes are placed around the middle at (0, 0).
pub(super) fn draw(center: &str, layout: &Layout, nodes: &HashMap<String, NodeInfo>, show_dead: bool, show_spouses: bool) -> Vec<Item> {
    let pos = &layout.pos;
    let arena = &layout.units;
    let node = |id: &str| nodes.get(id);
    let is_dot = |id: &str| node(id).is_none_or(|n| n.dot);
    let is_dead = |id: &str| node(id).is_some_and(|n| n.state == State::Dead);
    let is_ghost = |id: &str| node(id).is_some_and(|n| n.ghost);
    // A marriage date disappears together with the person it belongs to.
    let label_shown = |id: &str| node(id).is_some_and(|n| (show_dead || n.state != State::Dead) && (show_spouses || !n.by_marriage));

    let mut items = Vec::new();

    // The frame: room for the names below the circles.
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (-80.0f64, 80.0f64, -60.0f64, 100.0f64);
    for p in pos.values() {
        min_x = min_x.min(p.x - 66.0);
        max_x = max_x.max(p.x + 66.0);
        min_y = min_y.min(p.y - 30.0);
        max_y = max_y.max(p.y + 74.0);
    }
    for corner in [(min_x, min_y), (max_x, max_y)] {
        items.push(Item::Line { points: vec![f(corner), f(corner)], color: WHITE, width: 0.0 });
    }

    // The rings, as far as they lie inside the frame.
    for r in layout.radius.iter().skip(1) {
        let steps = ((r * TAU / 3.0).ceil() as usize).max(24);
        let mut run: Vec<(f32, f32)> = Vec::new();
        let mut runs: Vec<Vec<(f32, f32)>> = Vec::new();
        for i in 0..=steps {
            let (x, y) = polar(*r, i as f64 / steps as f64 * TAU);
            if x >= min_x && x <= max_x && y >= min_y && y <= max_y {
                run.push(f((x, y)));
            } else if !run.is_empty() {
                runs.push(std::mem::take(&mut run));
            }
        }
        runs.push(run);
        for points in runs.into_iter().filter(|points| points.len() > 1) {
            items.push(Item::Dashed { points, color: RING, width: 1.0, on: 2.0, off: 5.0 });
        }
    }

    // The middle of a couple line: there the line to the common children begins.
    let joint = |a: &Pos, b: &Pos| {
        let (x, y) = ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        Pos { x, y, r: x.hypot(y), t: x.atan2(-y) }
    };
    let curve = |a: &Pos, b: &Pos| -> Vec<(f32, f32)> {
        if a.r == 0.0 {
            return vec![(0.0, 0.0), f((b.x, b.y))];
        }
        let m = (a.r + b.r) / 2.0;
        chart::curve(f((a.x, a.y)), f(polar(m, a.t)), f(polar(m, b.t)), f((b.x, b.y)))
    };

    // Partners of the starting person (own branches): common children hang on the line to them.
    let partners: Vec<&String> = layout.top.iter().filter(|&&u| arena[u].b == Branch::Spouse).map(|&u| &arena[u].m[arena[u].a]).collect();
    let mut joints: Vec<Pos> = Vec::new();
    let mut labels: Vec<(String, String, String)> = Vec::new();

    let mut stack: Vec<(usize, Option<usize>)> = layout.top.iter().rev().map(|&u| (u, None)).collect();
    while let Some((u, parent)) = stack.pop() {
        let unit = &arena[u];
        let anchor = &unit.m[unit.a];
        let Some(target) = pos.get(anchor) else { continue };
        let from = match parent {
            None => unit.p.as_ref().filter(|p| partners.contains(p)).and_then(|p| pos.get(p)).map(|p| joint(&pos[center], p)),
            Some(parent) => {
                let parent_anchor = &arena[parent].m[arena[parent].a];
                unit.p.as_ref().filter(|p| *p != parent_anchor && arena[parent].m.contains(*p)).and_then(|p| pos.get(p)).map(|p| joint(&pos[parent_anchor], p))
            }
        };
        if let Some(from) = from {
            if !joints.iter().any(|j| (j.x - from.x).abs() < 0.5 && (j.y - from.y).abs() < 0.5) {
                joints.push(from);
            }
        }
        let start = from.unwrap_or_else(|| pos[parent.map(|p| &arena[p].m[arena[p].a]).map(String::as_str).unwrap_or(center)]);
        items.push(line(curve(&start, target), EDGE, 1.3, is_dead(anchor) || is_ghost(anchor)));
        if parent.is_none() && !unit.e.is_empty() {
            labels.push((unit.e.clone(), center.to_string(), anchor.clone()));
        }
        for (i, id) in unit.m.iter().enumerate() {
            if i == unit.a {
                continue;
            }
            let Some(other) = pos.get(id) else { continue };
            items.push(line(vec![f((target.x, target.y)), f((other.x, other.y))], COUPLE, 2.0, is_dead(id)));
            if let Some(label) = unit.lab.get(id) {
                labels.push((label.clone(), anchor.clone(), id.clone()));
            }
        }
        stack.extend(unit.c.iter().rev().map(|&c| (c, Some(u))));
    }

    for j in &joints {
        items.push(Item::Circle { cx: j.x as f32, cy: j.y as f32, r: 2.5, fill: Some(JOINT), stroke: JOINT, width: 0.0, dash: None, link: None });
    }

    // The marriage date on the couple line: on the line, else beside it (towards the
    // middle), without covering circles, names or the start of the lines to the children.
    let mut taken: Vec<[f64; 4]> = Vec::new();
    for id in &layout.order {
        let p = &pos[id];
        let focus = id == center;
        let dot = !focus && is_dot(id);
        let r = if dot { 7.0 } else if focus { RADIUS_FOCUS } else { RADIUS_PERSON };
        taken.push([p.x - r - 2.0, p.y - r - 2.0, p.x + r + 2.0, p.y + r + 2.0]);
        if let (false, Some(n)) = (dot, node(id)) {
            let mut widths = vec![short(&n.given, if focus { 24 } else { 13 }).chars().count() as f64 * if focus { 9.0 } else { 7.4 }];
            if !n.rel.is_empty() {
                widths.push(short(&n.rel, 22).chars().count() as f64 * 6.0);
            }
            if !n.sub.is_empty() {
                widths.push(n.sub.chars().count() as f64 * 6.0);
            }
            let w = widths.iter().cloned().fold(0.0, f64::max) / 2.0 + 2.0;
            taken.push([p.x - w, p.y + r + 2.0, p.x + w, p.y + r + 5.0 + 12.0 * widths.len() as f64]);
        }
    }
    for j in &joints {
        taken.push([j.x - 4.0, j.y - 4.0, j.x + 4.0, j.y + 4.0]);
    }
    let mut couple_texts: Vec<(f64, f64, String)> = Vec::new();
    for (text, a, b) in &labels {
        let (a, shown) = (&pos[a], label_shown(b));
        let b = &pos[b];
        let w = text.chars().count() as f64 * 6.2 + 6.0;
        let h = 13.0;
        let len = (b.x - a.x).hypot(b.y - a.y).max(1e-9);
        let (mut nx, mut ny) = (-(b.y - a.y) / len, (b.x - a.x) / len);
        if nx * (a.x + b.x) + ny * (a.y + b.y) > 0.0 {
            nx = -nx;
            ny = -ny;
        }
        let reach = nx.abs() * w / 2.0 + ny.abs() * h / 2.0 + 2.0;
        let free = |cx: f64, cy: f64| !taken.iter().any(|o| cx - w / 2.0 < o[2] && cx + w / 2.0 > o[0] && cy - h / 2.0 < o[3] && cy + h / 2.0 > o[1]);
        let mut spot = None;
        'search: for s in [0.5, 0.58, 0.42, 0.66, 0.34] {
            for side in [0.0, 1.0, -1.0] {
                let cx = a.x + (b.x - a.x) * s + side * nx * reach;
                let cy = a.y + (b.y - a.y) * s + side * ny * reach;
                if free(cx, cy) {
                    spot = Some((cx, cy));
                    break 'search;
                }
            }
        }
        let (cx, cy) = spot.unwrap_or(((a.x + b.x) / 2.0 + nx * reach, (a.y + b.y) / 2.0 + ny * reach));
        taken.push([cx - w / 2.0, cy - h / 2.0, cx + w / 2.0, cy + h / 2.0]);
        if shown {
            couple_texts.push((cx, cy, text.clone()));
        }
    }

    // The texts stand on white, so that lines do not run through them.
    let mut texts: Vec<Item> = Vec::new();
    let mut write = |items: &mut Vec<Item>, x: f64, baseline: f64, text: &str, size: f32, bold: bool, color: Rgb| {
        if text.is_empty() {
            return;
        }
        let y = baseline as f32 - size * 0.35;
        let half = chart::text_width(text, size, bold) / 2.0 + 2.0;
        items.push(Item::Line { points: vec![(x as f32 - half, y), (x as f32 + half, y)], color: WHITE, width: size + 1.0 });
        texts.push(Item::Text { x: x as f32, y, text: text.to_string(), size, bold, color, anchor: Anchor::Middle, angle: 0.0 });
    };
    for (cx, cy, text) in &couple_texts {
        write(&mut items, *cx, cy + 3.5, text, 10.0, true, COUPLE_LABEL);
    }
    for id in &layout.order {
        let (p, focus) = (&pos[id], id == center);
        let Some(n) = node(id).filter(|_| focus || !is_dot(id)) else { continue };
        let r = if focus { RADIUS_FOCUS } else { RADIUS_PERSON };
        let dead = n.state == State::Dead;
        let mut y = p.y + r + 14.0;
        write(&mut items, p.x, y, &short(&n.given, if focus { 24 } else { 13 }), if focus { 15.0 } else { 12.5 }, true, if dead { GREY } else { INK });
        if !focus && !n.rel.is_empty() {
            y += 12.0;
            write(&mut items, p.x, y, &short(&n.rel, 22), 10.5, false, GREY);
        }
        if !n.sub.is_empty() {
            y += 12.0;
            // The third line is the only one that can reach the circle of a neighbour on the
            // same ring (the original lets them overlap): it steps aside a little.
            let half = chart::text_width(&n.sub, 10.5, false) as f64 / 2.0 + 2.0;
            let clear = |x: f64| {
                layout.order.iter().filter(|other| *other != id).all(|other| {
                    let o = &pos[other];
                    let r = if other == center { RADIUS_FOCUS } else if is_dot(other) { RADIUS_DOT } else { RADIUS_PERSON } + 3.0;
                    let (dx, dy) = (o.x - o.x.clamp(x - half, x + half), o.y - o.y.clamp(y - 10.0, y + 3.0));
                    dx.hypot(dy) >= r
                })
            };
            let shift = [0.0, 6.0, -6.0, 12.0, -12.0, 18.0, -18.0, 24.0, -24.0, 30.0, -30.0].into_iter().find(|s| clear(p.x + s)).unwrap_or(0.0);
            write(&mut items, p.x + shift, y, &n.sub, 10.5, false, GREY);
        }
    }
    items.extend(texts);

    // The circles, the starting person last (on top).
    for id in layout.order.iter().skip(1).chain(layout.order.first()) {
        let (p, focus) = (&pos[id], id == center);
        let (x, y) = (p.x as f32, p.y as f32);
        let link = Some(id.clone());
        let Some(n) = node(id).filter(|_| focus || !is_dot(id)) else {
            items.push(Item::Circle { cx: x, cy: y, r: RADIUS_DOT as f32, fill: Some(DOT), stroke: DOT, width: 0.0, dash: None, link });
            continue;
        };
        let dead = n.state == State::Dead;
        let sex = match n.sex {
            Sex::Male => MALE,
            Sex::Female => FEMALE,
            _ => NEUTRAL,
        };
        let pale = dead || n.state == State::Unknown;
        let (fill, stroke, width, dash) = if focus {
            (FILL_FOCUS, PRIMARY, 4.0, None)
        } else {
            let fill = if dead { FILL_DEAD } else if n.state == State::Unknown { FILL_UNKNOWN } else { WHITE };
            let dash = if dead { Some((3.0, 3.0)) } else if n.by_marriage { Some((5.0, 3.0)) } else { None };
            (fill, sex, if n.by_marriage { 2.0 } else { 3.0 }, dash)
        };
        let stroke = if pale { faded(stroke, 0.6) } else { stroke };
        items.push(Item::Circle { cx: x, cy: y, r: if focus { RADIUS_FOCUS } else { RADIUS_PERSON } as f32, fill: Some(fill), stroke, width, dash, link });
        if !n.mark.is_empty() {
            let size = if focus { 28.0 } else { 16.0 };
            let baseline = y + if focus { 10.0 } else { 5.0 };
            items.push(Item::Text { x, y: baseline - size * 0.35, text: n.mark.clone(), size, bold: true, color: if dead { GREY } else { INK }, anchor: Anchor::Middle, angle: 0.0 });
        }
    }
    items
}
