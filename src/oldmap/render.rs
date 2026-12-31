//! The old map itself: which part of the land the sheet shows, the projection, where the
//! names and cartouches find room. The drawing is in `draw.rs` (the map) and `decor.rs`
//! (cartouches, compass rose, scale, frame).
//!
//! Ported function by function from `src/MapRenderer.php` of the webtrees module "oldmap"
//! (same author, GPL-3.0-or-later); the names of the functions follow the original, so the
//! two can be read side by side. The module draws with TCPDF; here the same operations
//! write SVG (see `canvas.rs`).
//!
//! The module also gathers, for every place, the families with their years and the moves
//! between regions. Its drawing does not use them any more, so they are left out here.

use crate::i18n::map_name;
use std::collections::HashMap;

use super::canvas::{Canvas, PT, Pt, Rgb};
use super::geo;
use crate::fonts::Face;

pub(super) const INK: Rgb = [50.0, 37.0, 25.0];
pub(super) const PAPER: Rgb = [244.0, 233.0, 206.0];
pub(super) const WHITE: Rgb = [255.0, 255.0, 255.0];
pub(super) const RED: Rgb = [152.0, 44.0, 28.0];
pub(super) const WATER: Rgb = [178.0, 196.0, 188.0];

/// The colours of the four grandparent lines (ancestor numbers 4–7) and of the person with
/// the parents (0).
pub(super) fn line_color(line: u8) -> Rgb {
    match line {
        4 => [62.0, 104.0, 168.0],
        5 => [86.0, 142.0, 80.0],
        6 => [178.0, 66.0, 56.0],
        7 => [204.0, 146.0, 36.0],
        _ => [118.0, 96.0, 74.0],
    }
}

// What a cell of the occupancy grid holds.
pub(super) const G_WATER: u8 = 1;
pub(super) const G_TOWN: u8 = 2;
pub(super) const G_LABEL: u8 = 4;
pub(super) const G_MOUNT: u8 = 8;
pub(super) const G_CART: u8 = 16;
pub(super) const G_SEA: u8 = 32;

/// The common German mile in km (15 to a degree).
pub(super) const MEILE: f64 = 7.4127;

/// A place where an ancestor lived, with coordinates.
#[derive(Clone, Debug)]
pub(super) struct Station {
    pub lon: f64,
    pub lat: f64,
    pub place: String,
}

/// An ancestor: the number after Kekulé and the places in the order of the life.
#[derive(Clone, Debug)]
pub(super) struct Person {
    pub n: u32,
    pub stations: Vec<Station>,
}

/// The texts of the key ("Erklärung").
#[derive(Clone, Debug, Default)]
pub(super) struct Legend {
    pub heading: String,
    pub size: String,
    /// (line 4–7 or 0, text)
    pub lines: Vec<(u8, String)>,
    pub town: String,
    pub unlocated: String,
    /// The words before the places outside the map.
    pub far: String,
    pub source: String,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Data {
    pub title: String,
    pub subtitle: String,
    pub anno: String,
    pub footer: String,
    pub persons: Vec<Person>,
    pub legend: Legend,
    pub miles: String,
    pub km: String,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Setup {
    /// Short and long side of the paper in mm.
    pub format: (f64, f64),
    /// `None`: whatever suits the map.
    pub landscape: Option<bool>,
    pub white: bool,
    /// Smaller towns too.
    pub towns: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Place {
    pub name: String,
    pub lon: f64,
    pub lat: f64,
    /// How often somebody lived here (weight for the map section).
    pub visits: u32,
    /// Ancestors who lived here.
    pub count: u32,
    /// Ancestors per grandparent line, in the order they turned up.
    pub lines: Vec<(u8, u32)>,
    /// 0 = village, else the rank of the town it belongs to.
    pub rank: u8,
    /// Merged into a town.
    pub hidden: bool,
    pub x: f64,
    pub y: f64,
    /// Size of the little view.
    pub s: f64,
    /// Radius of the dot.
    pub r: f64,
}

#[derive(Clone, Debug)]
pub(super) struct Label {
    pub x: f64,
    pub y: f64,
    pub text: String,
    pub face: Face,
    pub size: f64,
    pub space: f64,
    pub width: f64,
}

#[derive(Clone, Debug)]
pub(super) struct Town {
    pub name: &'static str,
    pub x: f64,
    pub y: f64,
    pub s: f64,
    pub rank: u8,
    pub label: Label,
}

/// A place of the ancestors as it stands on the finished map.
#[derive(Clone, Debug)]
pub struct Dot {
    /// The name of the place; for a known town today's German name.
    pub name: String,
    pub lon: f64,
    pub lat: f64,
    /// The middle of the dot on the sheet in mm.
    pub x: f64,
    pub y: f64,
    /// The radius of the dot in mm.
    pub r: f64,
    /// Ancestors who lived here.
    pub count: u32,
    /// Ancestors per line of the grandparents (4–7; 0 = the person and the parents).
    pub lines: Vec<(u8, u32)>,
    /// 0 = village, 1 = capital, 2 = regional capital, 3 = smaller town.
    pub rank: u8,
    /// The name as written beside the dot, with its box in mm (x0, y0, x1, y1).
    pub label: Option<(String, [f64; 4])>,
}

/// The finished map and what stands on it.
#[derive(Clone, Debug)]
pub struct Drawing {
    /// The drawing; 1 unit is 1 mm.
    pub svg: String,
    /// The sheet in mm.
    pub width: f64,
    pub height: f64,
    /// The map field in mm (x0, y0, x1, y1).
    pub field: [f64; 4],
    /// The places of the ancestors.
    pub dots: Vec<Dot>,
    /// Towns for orientation: name and the box of the name.
    pub towns: Vec<(String, [f64; 4])>,
    /// Places left out because they are far away (the key names them): name and number of
    /// ancestors.
    pub far: Vec<(String, u32)>,
    /// Title, key, compass rose and scale in mm (x0, y0, x1, y1).
    pub cartouches: Vec<[f64; 4]>,
    /// The map shows a coast.
    pub sea: bool,
    /// Pieces of rivers and lakes in reach of the map.
    pub rivers: usize,
    pub lakes: usize,
    /// The ancestors looked at, and how many of them have no place with coordinates.
    pub persons: usize,
    pub unlocated: usize,
}

pub(super) struct Renderer {
    pub c: Canvas,
    pub setup: Setup,
    /// Page size in mm.
    pub pw: f64,
    pub ph: f64,
    /// Page size relative to A4, and its root (line widths, signs).
    pub u: f64,
    pub su: f64,
    /// Margin up to the frame and width of the degree band.
    pub m: f64,
    pub bw: f64,
    pub seed: i64,
    pub paper: Rgb,
    // The map field.
    pub mx0: f64,
    pub my0: f64,
    pub mx1: f64,
    pub my1: f64,
    // Equidistant conic projection.
    pub lon0: f64,
    pub lat0: f64,
    pub n: f64,
    pub g: f64,
    pub rho0: f64,
    pub k: f64,
    pub ox: f64,
    pub oy: f64,
    /// Section of the data (west, south, east, north).
    pub bbox: [f64; 4],
    /// What the field shows (west, south, east, north).
    pub vis: [f64; 4],
    /// Basic font size in points.
    pub fs: f64,
    // Occupancy grid.
    pub cell: f64,
    pub gw: i64,
    pub gh: i64,
    pub grid: Vec<u8>,
    pub places: Vec<Place>,
    /// Places outside the map, in the order they were taken out.
    pub far: Vec<usize>,
    pub rivers: Vec<(&'static str, u8, Vec<Pt>)>,
    pub lakes: Vec<(&'static str, Vec<Pt>)>,
    pub land: Vec<Vec<Pt>>,
    pub sea: bool,
    /// Title, key, compass rose, scale.
    pub carts: Vec<[f64; 4]>,
    /// Names of the places of the family, by place.
    pub names: Vec<Option<Label>>,
    pub towns: Vec<Town>,
}

// ----------------------------------------------------------------------
// Helpers
// ----------------------------------------------------------------------

/// CRC-32 as PHP's `crc32` gives it.
pub(super) fn crc32(text: &str) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in text.bytes() {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

pub(super) fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

pub(super) fn bezier(p0: Pt, p1: Pt, p2: Pt, p3: Pt, n: usize) -> Vec<Pt> {
    let mut out = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = i as f64 / n as f64;
        let u = 1.0 - t;
        out.push((
            u * u * u * p0.0 + 3.0 * u * u * t * p1.0 + 3.0 * u * t * t * p2.0 + t * t * t * p3.0,
            u * u * u * p0.1 + 3.0 * u * u * t * p1.1 + 3.0 * u * t * t * p2.1 + t * t * t * p3.1,
        ));
    }
    out
}

/// Normals (to the left of the direction of travel, y pointing down).
fn normals(pts: &[Pt]) -> Vec<Pt> {
    let n = pts.len();
    (0..n)
        .map(|i| {
            let a = pts[i.saturating_sub(1)];
            let b = pts[(i + 1).min(n - 1)];
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let mut l = (dx * dx + dy * dy).sqrt();
            if l == 0.0 {
                l = 1.0;
            }
            (dy / l, -dx / l)
        })
        .collect()
}

pub(super) fn offset(pts: &[Pt], off: &[f64]) -> Vec<Pt> {
    let nm = normals(pts);
    pts.iter().enumerate().map(|(i, p)| (p.0 + nm[i].0 * off[i], p.1 + nm[i].1 * off[i])).collect()
}

/// Moving average over three points; the ends stay.
pub(super) fn smooth(pts: Vec<Pt>, passes: usize) -> Vec<Pt> {
    let n = pts.len();
    let mut pts = pts;
    for _ in 0..passes {
        if n <= 2 {
            break;
        }
        let mut out = Vec::with_capacity(n);
        out.push(pts[0]);
        for i in 1..n - 1 {
            out.push(((pts[i - 1].0 + 2.0 * pts[i].0 + pts[i + 1].0) / 4.0, (pts[i - 1].1 + 2.0 * pts[i].1 + pts[i + 1].1) / 4.0));
        }
        out.push(pts[n - 1]);
        pts = out;
    }
    pts
}

/// Lengths along a line, summed up.
pub(super) fn lengths(pts: &[Pt]) -> Vec<f64> {
    let mut cum = Vec::with_capacity(pts.len());
    cum.push(0.0);
    for i in 1..pts.len() {
        let d = ((pts[i].0 - pts[i - 1].0).powi(2) + (pts[i].1 - pts[i - 1].1).powi(2)).sqrt();
        cum.push(cum[i - 1] + d);
    }
    cum
}

/// A line with room for a text of the width `tw` in its middle, and where the text starts:
/// a line that is too short goes on straight at both ends.
pub(super) fn line_for_text(mut pts: Vec<Pt>, tw: f64) -> (Vec<Pt>, f64) {
    let cum = lengths(&pts);
    let len = cum[cum.len() - 1];
    let more = (tw - len) / 2.0;
    if more > 0.0 {
        let (first, last) = (along(&pts, &cum, 0.0), along(&pts, &cum, len));
        pts.insert(0, (first.0 - first.2.cos() * more, first.1 - first.2.sin() * more));
        pts.push((last.0 + last.2.cos() * more, last.1 + last.2.sin() * more));
    }
    (pts, (-more).max(0.0))
}

/// Point and direction at the length `s` along a line.
pub(super) fn along(pts: &[Pt], cum: &[f64], s: f64) -> (f64, f64, f64) {
    let n = pts.len();
    if n < 2 {
        let p = pts.first().copied().unwrap_or((0.0, 0.0));
        return (p.0, p.1, 0.0);
    }
    let s = s.min(cum[n - 1]).max(0.0);
    let mut i = 1;
    while i < n - 1 && cum[i] < s {
        i += 1;
    }
    let mut seg = cum[i] - cum[i - 1];
    if seg == 0.0 {
        seg = 1e-9;
    }
    let t = (s - cum[i - 1]) / seg;
    let (a, b) = (pts[i - 1], pts[i]);
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, (b.1 - a.1).atan2(b.0 - a.0))
}

pub(super) fn area(pts: &[Pt]) -> f64 {
    let n = pts.len();
    let mut a = 0.0;
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        a += pts[j].0 * pts[i].1 - pts[i].0 * pts[j].1;
        j = i;
    }
    a.abs() / 2.0
}

pub(super) fn in_polygon(x: f64, y: f64, poly: &[Pt]) -> bool {
    let n = poly.len();
    let mut inside = false;
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (yi, yj) = (poly[i].1, poly[j].1);
        if (yi > y) != (yj > y) {
            let xc = poly[j].0 + (poly[i].0 - poly[j].0) * (y - yj) / (yi - yj);
            if x < xc {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

fn overlap(a: [f64; 4], b: [f64; 4]) -> f64 {
    let w = a[2].min(b[2]) - a[0].max(b[0]);
    let h = a[3].min(b[3]) - a[1].max(b[1]);
    if w > 0.0 && h > 0.0 { w * h } else { 0.0 }
}

/// Distance on the globe in km.
pub(super) fn km(lon1: f64, lat1: f64, lon2: f64, lat2: f64) -> f64 {
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let a = ((p2 - p1) / 2.0).sin().powi(2) + p1.cos() * p2.cos() * ((lon2 - lon1).to_radians() / 2.0).sin().powi(2);
    6371.0 * 2.0 * a.sqrt().atan2((1.0 - a).sqrt())
}

/// A name for comparing: without an addition in brackets, in small letters.
pub(super) fn norm(name: &str) -> String {
    let mut out = String::new();
    match (name.find('('), name.rfind(')')) {
        (Some(a), Some(b)) if a < b => {
            out.push_str(name[..a].trim_end());
            out.push_str(name[b + 1..].trim_start());
        }
        _ => out.push_str(name),
    }
    out.trim().to_lowercase()
}

pub(super) fn icon_size(rank: u8) -> f64 {
    match rank {
        1 => 5.0,
        2 => 4.0,
        3 => 3.0,
        _ => 2.5,
    }
}

/// Width of a text in mm as TCPDF's `GetStringWidth` gives it: `size` in points, `space`
/// added between the letters (not after the last).
pub(super) fn text_w(text: &str, face: Face, size: f64, space: f64) -> f64 {
    if text.is_empty() {
        return 0.0;
    }
    face.width(text, 1000.0) as f64 / 1000.0 * size * PT + space * (text.chars().count() as f64 - 1.0)
}

pub(super) fn label_box(l: &Label) -> [f64; 4] {
    let th = l.size * 0.3528;
    [l.x, l.y - th, l.x + l.width, l.y + th * 0.25]
}

impl Renderer {
    fn new(setup: Setup) -> Renderer {
        Renderer {
            c: Canvas::new(1.0, 1.0),
            setup,
            pw: 297.0,
            ph: 210.0,
            u: 1.0,
            su: 1.0,
            m: 10.0,
            bw: 3.0,
            seed: 17520,
            paper: if setup.white { WHITE } else { PAPER },
            mx0: 0.0,
            my0: 0.0,
            mx1: 0.0,
            my1: 0.0,
            lon0: 15.0,
            lat0: 48.0,
            n: 0.75,
            g: 2.0,
            rho0: 1.0,
            k: 1.0,
            ox: 0.0,
            oy: 0.0,
            bbox: [14.0, 47.0, 18.0, 50.0],
            vis: [0.0; 4],
            fs: 5.0,
            cell: 1.2,
            gw: 0,
            gh: 0,
            grid: Vec::new(),
            places: Vec::new(),
            far: Vec::new(),
            rivers: Vec::new(),
            lakes: Vec::new(),
            land: Vec::new(),
            sea: false,
            carts: Vec::new(),
            names: Vec::new(),
            towns: Vec::new(),
        }
    }

    // ------------------------------------------------------------------
    // Data
    // ------------------------------------------------------------------

    /// Gathers the places (the same place up to about 2 km) with the number of ancestors who
    /// lived there, split by the lines of the four grandparents.
    fn collect(&mut self, persons: &[Person]) {
        self.places.clear();
        for person in persons {
            let mut seq: Vec<usize> = Vec::new();
            for st in &person.stations {
                let key = self.place_key(st.lon, st.lat, &st.place);
                if seq.last() == Some(&key) {
                    continue;
                }
                seq.push(key);
            }
            if seq.is_empty() {
                continue;
            }
            // The line of the grandparents from the ancestor number: 4–7 are the lines,
            // below that (person, parents) 0.
            let n = person.n;
            let line = if n >= 4 { (n >> (31 - n.leading_zeros() - 2)) as u8 } else { 0 };
            let mut unique: Vec<usize> = Vec::new();
            for key in &seq {
                if !unique.contains(key) {
                    unique.push(*key);
                }
            }
            for key in unique {
                let place = &mut self.places[key];
                place.count += 1;
                match place.lines.iter_mut().find(|l| l.0 == line) {
                    Some(l) => l.1 += 1,
                    None => place.lines.push((line, 1)),
                }
            }
            for key in seq {
                self.places[key].visits += 1;
            }
        }
    }

    fn place_key(&mut self, lon: f64, lat: f64, name: &str) -> usize {
        for (key, p) in self.places.iter().enumerate() {
            if (p.lon - lon).abs() < 0.028 && (p.lat - lat).abs() < 0.018 {
                return key;
            }
        }
        self.places.push(Place { name: name.to_string(), lon, lat, visits: 0, count: 0, lines: Vec::new(), rank: 0, hidden: false, x: 0.0, y: 0.0, s: 0.0, r: 0.0 });
        self.places.len() - 1
    }

    /// The section: all places except outliers far away (they go into the key), with a
    /// margin and a smallest size.
    fn extent(&mut self) {
        self.far.clear();
        let mut inside: Vec<usize> = (0..self.places.len()).collect();
        let lon = |r: &Renderer, k: usize| r.places[k].lon;
        let lat = |r: &Renderer, k: usize| r.places[k].lat;
        let sorted = |mut v: Vec<f64>| {
            v.sort_by(|a, b| a.total_cmp(b));
            v
        };
        // Outliers relative to the spread: further than 1.6 times as far as 85 % of the
        // places (at least 200 km). A place weighs as often as somebody lived there.
        if inside.len() > 3 {
            let (mut lons, mut lats) = (Vec::new(), Vec::new());
            for &key in &inside {
                for _ in 0..self.places[key].visits.max(1) {
                    lons.push(lon(self, key));
                    lats.push(lat(self, key));
                }
            }
            let (lons, lats) = (sorted(lons), sorted(lats));
            let (ml, mb) = (lons[lons.len() / 2], lats[lats.len() / 2]);
            let mut dist = Vec::new();
            for &key in &inside {
                let d = km(ml, mb, lon(self, key), lat(self, key));
                for _ in 0..self.places[key].visits.max(1) {
                    dist.push(d);
                }
            }
            let dist = sorted(dist);
            let limit = (1.6 * dist[(0.85 * (dist.len() as f64 - 1.0)).floor() as usize]).max(200.0);
            let mut keep = Vec::new();
            for &key in &inside {
                if km(ml, mb, lon(self, key), lat(self, key)) > limit {
                    self.far.push(key);
                } else {
                    keep.push(key);
                }
            }
            inside = keep;
        }
        while inside.len() > 1 {
            let (w, h) = self.span_km(&inside);
            if w <= 1300.0 && h <= 950.0 {
                break;
            }
            let lons = sorted(inside.iter().map(|&k| lon(self, k)).collect());
            let lats = sorted(inside.iter().map(|&k| lat(self, k)).collect());
            let (ml, mb) = (lons[lons.len() / 2], lats[lats.len() / 2]);
            let mut best = 0;
            let mut far = -1.0;
            for (i, &key) in inside.iter().enumerate() {
                let d = km(ml, mb, lon(self, key), lat(self, key));
                if d > far {
                    far = d;
                    best = i;
                }
            }
            self.far.push(inside.remove(best));
        }
        if inside.is_empty() {
            self.bbox = [14.0, 46.8, 18.5, 50.2];
            return;
        }
        let fold = |f: fn(f64, f64) -> f64, v: &mut dyn Iterator<Item = f64>| v.reduce(f).unwrap_or(0.0);
        let mut w = fold(f64::min, &mut inside.iter().map(|&k| lon(self, k)));
        let mut e = fold(f64::max, &mut inside.iter().map(|&k| lon(self, k)));
        let mut s = fold(f64::min, &mut inside.iter().map(|&k| lat(self, k)));
        let mut nn = fold(f64::max, &mut inside.iter().map(|&k| lat(self, k)));
        let mid = (s + nn) / 2.0;
        // (Beyond the module: near the poles a degree of longitude has no width; keep it
        // at least as wide as at 85 degrees, so the section stays finite.)
        let kx = 111.32 * mid.to_radians().cos().max(85f64.to_radians().cos());
        let pad_x = (0.2 * (e - w) * kx).max(30.0) / kx;
        let pad_y = (0.2 * (nn - s) * 111.0).max(25.0) / 111.0;
        w -= pad_x;
        e += pad_x;
        s -= pad_y;
        nn += pad_y;
        // At least about 200 x 140 km, so the region can be recognised.
        let (cx, cy) = ((w + e) / 2.0, (s + nn) / 2.0);
        let hw = ((e - w) / 2.0).max(100.0 / kx);
        let hh = ((nn - s) / 2.0).max(70.0 / 111.0);
        self.bbox = [cx - hw, cy - hh, cx + hw, cy + hh];
    }

    /// "Außerhalb der Karte: Buenos Aires (2)" for the key.
    fn far_text(&self, prefix: &str) -> String {
        if self.far.is_empty() || prefix.is_empty() {
            return String::new();
        }
        let parts: Vec<String> = self.far.iter().map(|&k| format!("{} ({})", self.places[k].name, self.places[k].count)).collect();
        format!("{} {}", prefix, parts.join(", "))
    }

    fn span_km(&self, keys: &[usize]) -> (f64, f64) {
        let lons = keys.iter().map(|&k| self.places[k].lon);
        let lats = keys.iter().map(|&k| self.places[k].lat);
        let (w, e) = (lons.clone().fold(f64::INFINITY, f64::min), lons.fold(f64::NEG_INFINITY, f64::max));
        let (s, n) = (lats.clone().fold(f64::INFINITY, f64::min), lats.fold(f64::NEG_INFINITY, f64::max));
        let mid = (s + n) / 2.0;
        ((e - w) * 111.32 * mid.to_radians().cos(), (n - s) * 111.0)
    }

    // ------------------------------------------------------------------
    // Page and projection
    // ------------------------------------------------------------------

    fn page(&mut self) {
        let b = self.bbox;
        self.lon0 = (b[0] + b[2]) / 2.0;
        self.lat0 = (b[1] + b[3]) / 2.0;
        let p1 = (b[1] + (b[3] - b[1]) / 6.0).to_radians();
        let p2 = (b[3] - (b[3] - b[1]) / 6.0).to_radians();
        self.n = if (p2 - p1).abs() < 1e-6 { p1.sin() } else { (p1.cos() - p2.cos()) / (p2 - p1) };
        // (Beyond the module, which was made for Central Europe: on the equator the cone
        // becomes a cylinder and the constant would be zero; keep it a little away from it.)
        if self.n.abs() < 0.01 {
            self.n = if self.n < 0.0 { -0.01 } else { 0.01 };
        }
        self.g = p1.cos() / self.n + p1;
        self.rho0 = self.g - self.lat0.to_radians();
        self.k = 1.0;
        self.ox = 0.0;
        self.oy = 0.0;

        // Outline of the section in the projection.
        let (mut xs, mut ys) = (Vec::new(), Vec::new());
        for i in 0..=12 {
            let t = i as f64 / 12.0;
            for q in [(b[0] + (b[2] - b[0]) * t, b[1]), (b[0] + (b[2] - b[0]) * t, b[3]), (b[0], b[1] + (b[3] - b[1]) * t), (b[2], b[1] + (b[3] - b[1]) * t)] {
                let (x, y) = self.proj(q.0, q.1);
                xs.push(x);
                ys.push(y);
            }
        }
        let min = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, f64::min);
        let max = |v: &[f64]| v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let w_e = max(&xs) - min(&xs);
        let h_e = max(&ys) - min(&ys);

        let landscape = self.setup.landscape.unwrap_or(w_e >= h_e);
        let (a, c) = self.setup.format;
        self.pw = if landscape { c } else { a };
        self.ph = if landscape { a } else { c };
        self.u = (self.pw * self.ph / (210.0 * 297.0)).sqrt();
        self.su = self.u.sqrt();
        self.m = 7.0 + 2.2 * self.u;
        self.bw = 2.4 + 0.9 * self.u;
        self.c = Canvas::new(self.pw, self.ph);

        self.fs = 4.6 * self.u.powf(0.42);
        self.mx0 = self.m + self.bw;
        self.mx1 = self.pw - self.m - self.bw;
        self.my0 = self.m + self.bw;
        self.my1 = self.ph - self.m - self.bw;

        self.k = ((self.mx1 - self.mx0) / w_e).min((self.my1 - self.my0) / h_e);
        self.ox = (self.mx0 + self.mx1) / 2.0 - (min(&xs) + max(&xs)) / 2.0 * self.k;
        self.oy = (self.my0 + self.my1) / 2.0 - (min(&ys) + max(&ys)) / 2.0 * self.k;

        // What the field shows (its edge calculated back).
        let mut lo = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for i in 0..=16 {
            let t = i as f64 / 16.0;
            for q in [
                (self.mx0 + (self.mx1 - self.mx0) * t, self.my0),
                (self.mx0 + (self.mx1 - self.mx0) * t, self.my1),
                (self.mx0, self.my0 + (self.my1 - self.my0) * t),
                (self.mx1, self.my0 + (self.my1 - self.my0) * t),
            ] {
                let (lon, lat) = self.inverse(q.0, q.1);
                lo = [lo[0].min(lon), lo[1].min(lat), lo[2].max(lon), lo[3].max(lat)];
            }
        }
        // (Beyond the module: keep the section sane whatever the coordinates were, so
        // nothing that walks through it can run without end.)
        if !lo.iter().all(|v| v.is_finite()) {
            lo = b;
        }
        self.vis = [lo[0].max(self.lon0 - 180.0), lo[1].max(-90.0), lo[2].min(self.lon0 + 180.0), lo[3].min(90.0)];
    }

    /// Longitude and latitude to page coordinates in mm (y pointing down).
    pub(super) fn proj(&self, lon: f64, lat: f64) -> Pt {
        let rho = self.g - lat.to_radians();
        let th = self.n * (lon - self.lon0).to_radians();
        (self.ox + rho * th.sin() * self.k, self.oy - (self.rho0 - rho * th.cos()) * self.k)
    }

    /// Page coordinates to (longitude, latitude).
    pub(super) fn inverse(&self, px: f64, py: f64) -> (f64, f64) {
        let x = (px - self.ox) / self.k;
        let y = (self.oy - py) / self.k;
        // (Beyond the module: south of the equator the cone opens downwards, the radius
        // is negative there.)
        let sign = if self.n < 0.0 { -1.0 } else { 1.0 };
        let rho = sign * (x * x + (self.rho0 - y).powi(2)).sqrt();
        let th = (sign * x).atan2(sign * (self.rho0 - y));
        (self.lon0 + (th / self.n).to_degrees(), (self.g - rho).to_degrees())
    }

    /// mm per degree of latitude (in the middle of the map).
    pub(super) fn mm_per_deg(&self) -> f64 {
        self.k * std::f64::consts::PI / 180.0
    }

    // ------------------------------------------------------------------
    // Geographic data
    // ------------------------------------------------------------------

    fn load_geo(&mut self) {
        let v = [self.vis[0] - 0.5, self.vis[1] - 0.4, self.vis[2] + 0.5, self.vis[3] + 0.4];
        let hit = |b: &geo::Bbox| !((b[2] as f64 / 1e4) < v[0] || (b[0] as f64 / 1e4) > v[2] || (b[3] as f64 / 1e4) < v[1] || (b[1] as f64 / 1e4) > v[3]);
        let water = geo::water();
        for r in water.rivers.iter().filter(|r| hit(&r.bbox)) {
            let pts = self.project_all(&geo::decode(r.points));
            self.rivers.push((map_name(if r.name == "Eger" { "Eger##Fluss" } else { r.name }), r.class, pts));
        }
        for l in water.lakes.iter().filter(|l| hit(&l.bbox)) {
            let pts = self.project_all(&geo::decode(l.points));
            self.lakes.push((map_name(l.name), pts));
        }
        for l in water.land.iter().filter(|l| hit(&l.bbox)) {
            let pts = self.project_all(&geo::decode(l.points));
            self.land.push(pts);
        }
    }

    fn project_all(&self, pts: &[(f64, f64)]) -> Vec<Pt> {
        pts.iter().map(|p| self.proj(p.0, p.1)).collect()
    }

    // ------------------------------------------------------------------
    // Preparation: occupancy, cartouches, names
    // ------------------------------------------------------------------

    fn prepare(&mut self, data: &Data, legend: &Legend) {
        self.cell = (0.7 * self.su).max(0.8);
        self.gw = (self.pw / self.cell).ceil() as i64;
        self.gh = (self.ph / self.cell).ceil() as i64;
        self.grid = vec![0; (self.gw * self.gh) as usize];

        // Places of the family that belong to a known town (suburbs too, e.g. the districts
        // of Vienna) become this town: one dot, today's name, the rank of the town;
        // everything else is a village (rank 0).
        let mut target: HashMap<usize, usize> = HashMap::new();
        let mut keys: Vec<usize> = (0..self.places.len()).collect();
        keys.sort_by(|a, b| self.places[*b].count.cmp(&self.places[*a].count));
        let city_norms: Vec<[String; 2]> = geo::CITIES.iter().map(|c| [norm(c.0), norm(geo::city_name(c.0, c.2))]).collect();
        for key in keys {
            if self.off(key) {
                continue;
            }
            let p = self.places[key].clone();
            let name = norm(&p.name);
            let mut best: Option<(usize, f64)> = None;
            for (ci, &(_, clon, clat, crank)) in geo::CITIES.iter().enumerate() {
                let mut d = km(p.lon, p.lat, clon, clat);
                if city_norms[ci].contains(&name) && d < 25.0 {
                    d = 0.0;
                }
                let reach = match crank {
                    1 => 7.0,
                    2 => 3.0,
                    _ => 1.5,
                };
                if d <= reach && best.is_none_or(|b| d < b.1) {
                    best = Some((ci, d));
                }
            }
            let Some((ci, _)) = best else { continue };
            let (cname, clon, clat, crank) = geo::CITIES[ci];
            let Some(&t) = target.get(&ci) else {
                target.insert(ci, key);
                let place = &mut self.places[key];
                place.name = geo::city_name(cname, clat).to_string();
                place.lon = clon;
                place.lat = clat;
                place.rank = crank;
                continue;
            };
            self.places[t].count += p.count;
            for (line, c) in p.lines {
                match self.places[t].lines.iter_mut().find(|l| l.0 == line) {
                    Some(l) => l.1 += c,
                    None => self.places[t].lines.push((line, c)),
                }
            }
            self.places[key].hidden = true;
        }
        for key in 0..self.places.len() {
            let (x, y) = self.proj(self.places[key].lon, self.places[key].lat);
            let (u, su) = (self.u, self.su);
            let p = &mut self.places[key];
            p.x = x;
            p.y = y;
            p.s = icon_size(p.rank) * u.powf(0.42);
            p.r = (0.6 + 0.58 * (p.count.max(1) as f64).sqrt()).min(5.5) * su;
        }

        // Sea: samples outside all land.
        self.sea = false;
        if self.land.is_empty() {
            self.sea = true;
        } else {
            'samples: for i in 0..=14 {
                for j in 0..=10 {
                    let x = self.mx0 + (self.mx1 - self.mx0) * i as f64 / 14.0;
                    let y = self.my0 + (self.my1 - self.my0) * j as f64 / 10.0;
                    if !self.on_land(x, y) {
                        self.sea = true;
                        break 'samples;
                    }
                }
            }
        }
        if self.sea {
            self.mark_rect(self.mx0, self.my0, self.mx1, self.my1, G_WATER | G_SEA);
            let land = std::mem::take(&mut self.land);
            for ring in &land {
                self.fill_grid(ring, G_WATER | G_SEA, true);
            }
            self.land = land;
        }
        let lakes = std::mem::take(&mut self.lakes);
        for (_, pts) in &lakes {
            self.fill_grid(pts, G_WATER, false);
        }
        self.lakes = lakes;
        let rivers = std::mem::take(&mut self.rivers);
        for (_, cls, pts) in &rivers {
            self.mark_line(pts, if *cls == 1 { 0.9 * self.su } else { 0.4 * self.su }, G_WATER);
        }
        self.rivers = rivers;

        self.place_cartouches(data, legend);
        for key in 0..self.places.len() {
            if !self.off(key) {
                let p = &self.places[key];
                let (x, y, r) = (p.x, p.y, p.r);
                self.mark_rect(x - r, y - r, x + r, y + r, G_TOWN);
            }
        }
        for r in self.carts.clone() {
            self.mark_rect(r[0] - 1.5, r[1] - 1.5, r[2] + 1.5, r[3] + 1.5, G_CART);
        }
        // Capitals and regional capitals always, then the important places of the family,
        // then smaller towns.
        self.prepare_towns(true);
        self.place_names();
        if self.setup.towns {
            self.prepare_towns(false);
        }
    }

    /// Names of the places of the family: capitals always, otherwise the places with the
    /// most ancestors, where there is room. These places also get their little view.
    fn place_names(&mut self) {
        self.names = vec![None; self.places.len()];
        let mut keys: Vec<usize> = (0..self.places.len()).filter(|&k| !self.off(k) && !self.places[k].name.is_empty()).collect();
        let order = |p: &Place| (if p.rank == 0 { 9 } else { p.rank as i64 }, -(p.count as i64));
        keys.sort_by(|a, b| order(&self.places[*a]).cmp(&order(&self.places[*b])));
        let mut counts: Vec<u32> = keys.iter().map(|&k| self.places[k].count).collect();
        counts.sort_by(|a, b| b.cmp(a));
        let min_count = if counts.is_empty() { 2 } else { counts[(counts.len() - 1).min(14)].max(2) };
        for key in keys {
            let p = self.places[key].clone();
            let forced = p.rank >= 1 && p.rank <= 2;
            if !forced && p.count < min_count {
                continue;
            }
            if let Some(spot) = self.name_spot(&p.name, p.rank, p.x, p.y, p.r.max(p.s * 0.55), forced) {
                self.names[key] = Some(spot);
                self.mark_rect(p.x - p.s * 0.5, p.y - p.r - p.s * 0.9, p.x + p.s * 0.5, p.y, G_TOWN);
            }
        }
    }

    /// Not drawn: outside the map or merged into a town.
    pub(super) fn off(&self, key: usize) -> bool {
        self.far.contains(&key) || self.places[key].hidden
    }

    /// Room for a name to the right, to the left, below or above the sign. `forced`: if
    /// nothing is free, the spot that covers the least.
    fn name_spot(&mut self, name: &str, rank: u8, x: f64, y: f64, r: f64, forced: bool) -> Option<Label> {
        let face = if rank == 1 || rank == 2 { Face::SemiBold } else { Face::Regular };
        let size = self.fs * if rank == 1 { 1.12 } else if rank == 2 { 0.98 } else { 0.86 };
        let text = if rank == 1 { name.to_uppercase() } else { name.to_string() };
        let sp = if rank == 1 { 0.06 * size } else { 0.0 };
        let tw = text_w(&text, face, size, sp);
        let th = size * 0.3528;
        let mut best: Option<Pt> = None;
        let mut cost = f64::INFINITY;
        let spots = [(x + r + 0.6, y + th * 0.35), (x - r - 0.6 - tw, y + th * 0.35), (x - tw / 2.0, y + r + 0.5 + th), (x - tw / 2.0, y - r - th * 0.4 - 0.6)];
        for (i, (tx, ty)) in spots.into_iter().enumerate() {
            if !self.in_map(tx, ty, 1.0) || !self.in_map(tx + tw, ty - th, 1.0) {
                continue;
            }
            let c = self.busy(tx, ty - th, tx + tw, ty + th * 0.25, G_TOWN | G_LABEL | G_CART) + i as f64 * 0.01;
            if c < cost {
                cost = c;
                best = Some((tx, ty));
            }
            if c < 0.05 {
                break;
            }
        }
        let best = best?;
        if !forced && cost >= 0.05 {
            return None;
        }
        self.mark_rect(best.0 - 0.4, best.1 - th - 0.4, best.0 + tw + 0.4, best.1 + th * 0.3, G_LABEL);
        Some(Label { x: best.0, y: best.1, text, face, size, space: sp, width: tw })
    }

    /// The cells a rectangle touches.
    fn cells(&self, x0: f64, y0: f64, x1: f64, y1: f64) -> (i64, i64, i64, i64) {
        let c = self.cell;
        (((x0 / c).floor() as i64).max(0), ((x1 / c).floor() as i64).min(self.gw - 1), ((y0 / c).floor() as i64).max(0), ((y1 / c).floor() as i64).min(self.gh - 1))
    }

    /// Share of the occupied cells in a rectangle.
    fn busy(&self, x0: f64, y0: f64, x1: f64, y1: f64, mask: u8) -> f64 {
        let (i0, i1, j0, j1) = self.cells(x0, y0, x1, y1);
        let (mut n, mut hit) = (0u32, 0u32);
        for j in j0..=j1 {
            for i in i0..=i1 {
                n += 1;
                if self.grid[(j * self.gw + i) as usize] & mask != 0 {
                    hit += 1;
                }
            }
        }
        if n > 0 { hit as f64 / n as f64 } else { 0.0 }
    }

    fn on_land(&self, x: f64, y: f64) -> bool {
        self.land.iter().any(|ring| in_polygon(x, y, ring))
    }

    pub(super) fn mark_rect(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, flag: u8) {
        let (i0, i1, j0, j1) = self.cells(x0, y0, x1, y1);
        for j in j0..=j1 {
            for i in i0..=i1 {
                self.grid[(j * self.gw + i) as usize] |= flag;
            }
        }
    }

    pub(super) fn mark_disc(&mut self, x: f64, y: f64, r: f64, flag: u8) {
        let c = self.cell;
        let (i0, i1, j0, j1) = self.cells(x - r, y - r, x + r, y + r);
        let rr = (r + c * 0.5).powi(2);
        for j in j0..=j1 {
            for i in i0..=i1 {
                if ((i as f64 + 0.5) * c - x).powi(2) + ((j as f64 + 0.5) * c - y).powi(2) <= rr {
                    self.grid[(j * self.gw + i) as usize] |= flag;
                }
            }
        }
    }

    fn mark_line(&mut self, pts: &[Pt], r: f64, flag: u8) {
        for i in 1..pts.len() {
            let ((x0, y0), (x1, y1)) = (pts[i - 1], pts[i]);
            if x0.max(x1) < self.mx0 - 5.0 || x0.min(x1) > self.mx1 + 5.0 || y0.max(y1) < self.my0 - 5.0 || y0.min(y1) > self.my1 + 5.0 {
                continue;
            }
            // A long piece only matters where it crosses the sheet.
            let d = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
            let steps = ((d / (self.cell * 0.8)).ceil() as i64).max(1);
            for s in 0..=steps {
                let t = s as f64 / steps as f64;
                let (x, y) = (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
                // A disc off the sheet touches no cell.
                if x < -r || y < -r || x > self.pw + r || y > self.ph + r {
                    continue;
                }
                self.mark_disc(x, y, r, flag);
            }
        }
    }

    /// Sets an area in the grid (or clears it with `clear`), row by row.
    fn fill_grid(&mut self, poly: &[Pt], flag: u8, clear: bool) {
        if poly.is_empty() {
            return;
        }
        let c = self.cell;
        let min_y = poly.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let max_y = poly.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
        let j0 = ((min_y.max(self.my0) / c).floor() as i64).max(0);
        let j1 = ((max_y.min(self.my1) / c).floor() as i64).min(self.gh - 1);
        let n = poly.len();
        for j in j0..=j1 {
            let y = (j as f64 + 0.5) * c;
            let mut xs: Vec<f64> = Vec::new();
            let mut k = n - 1;
            for i in 0..n {
                let (yi, yk) = (poly[i].1, poly[k].1);
                if (yi > y) != (yk > y) {
                    xs.push(poly[k].0 + (poly[i].0 - poly[k].0) * (y - yk) / (yi - yk));
                }
                k = i;
            }
            xs.sort_by(|a, b| a.total_cmp(b));
            let mut q = 0;
            while q + 1 < xs.len() {
                let i0 = ((xs[q] / c - 0.5).ceil() as i64).max(0);
                let i1 = ((xs[q + 1] / c - 0.5).floor() as i64).min(self.gw - 1);
                for i in i0..=i1 {
                    let cell = &mut self.grid[(j * self.gw + i) as usize];
                    *cell = if clear { *cell & !flag } else { *cell | flag };
                }
                q += 2;
            }
        }
    }

    pub(super) fn rect_free(&self, x0: f64, y0: f64, x1: f64, y1: f64, mask: u8) -> bool {
        let (i0, i1, j0, j1) = self.cells(x0, y0, x1, y1);
        for j in j0..=j1 {
            for i in i0..=i1 {
                if self.grid[(j * self.gw + i) as usize] & mask != 0 {
                    return false;
                }
            }
        }
        true
    }

    /// Is the rectangle covered by `flag` all over?
    pub(super) fn rect_free_of_mask(&self, x0: f64, y0: f64, x1: f64, y1: f64, flag: u8) -> bool {
        let (i0, i1, j0, j1) = self.cells(x0, y0, x1, y1);
        let mut j = j0;
        while j <= j1 {
            let mut i = i0;
            while i <= i1 {
                if self.grid[(j * self.gw + i) as usize] & flag == 0 {
                    return false;
                }
                i += 2;
            }
            j += 2;
        }
        true
    }

    pub(super) fn in_map(&self, x: f64, y: f64, pad: f64) -> bool {
        x > self.mx0 + pad && x < self.mx1 - pad && y > self.my0 + pad && y < self.my1 - pad
    }

    // ------------------------------------------------------------------
    // Cartouches: title, key, compass rose, scale into free corners
    // ------------------------------------------------------------------

    fn place_cartouches(&mut self, data: &Data, legend: &Legend) {
        self.carts.clear();
        let su = self.su;
        // Title
        let mut tsize = 30.0 * su;
        let mut tw = text_w(&data.title, Face::Script.fitting(&data.title), tsize, 0.0);
        let max_w = (self.mx1 - self.mx0) * 0.42;
        if tw > max_w {
            tsize *= max_w / tw;
            tw = max_w;
        }
        // (Beyond the module: a long subtitle is set smaller instead of pushing the cartouche
        // over the edge of the sheet.)
        let sw = text_w(&data.subtitle, Face::Italic, tsize * 0.36, 0.0).min((self.mx1 - self.mx0) * 0.62);
        let h = tsize * 0.3528 * 1.05 + tsize * 0.36 * 0.3528 * 2.6 + 15.0 * su;
        let w = tw.max(sw) + 14.0 * su + 2.0 * (0.25 * h * 0.75 + 2.0 * su);
        let spot = self.best_spot(w, h, [-6.0, -6.0, 0.0, 0.0]);
        self.carts.push(spot);
        // Key
        let (lw, lh) = self.legend_size(legend);
        let spot = self.best_spot(lw, lh, [2.0, 2.0, -4.0, -4.0]);
        self.carts.push(spot);
        // Compass rose
        let r = 11.0 * su;
        let spot = self.best_spot(2.6 * r, 2.6 * r, [-3.0, -3.0, 0.0, 0.0]);
        self.carts.push(spot);
        // Scale
        let spot = self.best_spot(62.0 * su, 17.0 * su, [2.0, 2.0, -3.0, -3.0]);
        self.carts.push(spot);
    }

    /// The freest spot for a rectangle: corners and edges. `pref` is the liking for
    /// top left, top right, bottom left, bottom right (smaller = rather).
    fn best_spot(&self, w: f64, h: f64, pref: [f64; 4]) -> [f64; 4] {
        let inset = 4.0 * self.su;
        let x0 = self.mx0 + inset;
        let x1 = self.mx1 - inset - w;
        let y0 = self.my0 + inset;
        let y1 = self.my1 - inset - h;
        let cands = [
            (x0, y0, pref[0]),
            (x1, y0, pref[1]),
            (x0, y1, pref[2]),
            (x1, y1, pref[3]),
            ((x0 + x1) / 2.0, y0, 6.0 + pref[0].min(pref[1])),
            ((x0 + x1) / 2.0, y1, 6.0 + pref[2].min(pref[3])),
            (x0 + (x1 - x0) * 0.25, y0, 4.0 + pref[0]),
            (x0 + (x1 - x0) * 0.75, y0, 4.0 + pref[1]),
            (x0 + (x1 - x0) * 0.25, y1, 4.0 + pref[2]),
            (x0 + (x1 - x0) * 0.75, y1, 4.0 + pref[3]),
            (x0, (y0 + y1) / 2.0, 8.0 + pref[0].min(pref[2])),
            (x1, (y0 + y1) / 2.0, 8.0 + pref[1].min(pref[3])),
        ];
        let mut best = None;
        let mut cost = f64::INFINITY;
        for (cx, cy, p) in cands {
            let r = [cx, cy, cx + w, cy + h];
            let mut c = p;
            for o in &self.carts {
                if overlap(r, [o[0] - 3.0, o[1] - 3.0, o[2] + 3.0, o[3] + 3.0]) > 0.0 {
                    c += 1e6;
                }
            }
            for (key, pl) in self.places.iter().enumerate() {
                if self.off(key) {
                    continue;
                }
                let pad = 6.0 * self.su + pl.s;
                if pl.x > r[0] - pad && pl.x < r[2] + pad && pl.y > r[1] - pad && pl.y < r[3] + pad {
                    c += 100.0 + 25.0 * pl.count as f64;
                }
            }
            if c < cost {
                cost = c;
                best = Some(r);
            }
        }
        best.unwrap_or([x0, y0, x0 + w, y0 + h])
    }

    // ------------------------------------------------------------------
    // Towns for orientation
    // ------------------------------------------------------------------

    /// Towns that are not places of the family: `main` = capitals and regional capitals
    /// (rank 1–2), always with their name; otherwise smaller towns (rank 3), only where
    /// there is room.
    fn prepare_towns(&mut self, main: bool) {
        if main {
            self.towns.clear();
        }
        let km_per_mm = 111.0 / self.mm_per_deg();
        let names: Vec<String> = (0..self.places.len()).filter(|&k| !self.off(k)).map(|k| norm(&self.places[k].name)).collect();
        for &(name, lon, lat, rank) in geo::CITIES {
            let name = geo::city_name(name, lat);
            if main != (rank <= 2) || names.contains(&norm(name)) {
                continue;
            }
            if !main && km_per_mm > 1.6 {
                continue;
            }
            let (x, y) = self.proj(lon, lat);
            if !self.in_map(x, y, 4.0 * self.su) {
                continue;
            }
            let near = (0..self.places.len()).any(|k| !self.off(k) && km(self.places[k].lon, self.places[k].lat, lon, lat) < 4.0);
            if near {
                continue;
            }
            let s = icon_size(rank) * self.u.powf(0.42);
            if !main && !self.rect_free(x - s * 0.5, y - s * 0.9, x + s * 0.5, y + 0.8, G_TOWN | G_LABEL | G_CART) {
                continue;
            }
            let Some(label) = self.name_spot(name, rank, x, y, (0.6 * self.su).max(s * 0.55), main) else { continue };
            self.mark_rect(x - s * 0.5, y - s * 0.9, x + s * 0.5, y + 0.8, G_TOWN);
            self.towns.push(Town { name, x, y, s, rank, label });
        }
    }

    // ------------------------------------------------------------------
    // Drawing helpers
    // ------------------------------------------------------------------

    pub(super) fn rnd(&mut self) -> f64 {
        self.seed = (self.seed * 1103515245 + 12345) & 0x7fff_ffff;
        self.seed as f64 / 0x7fff_ffff as f64
    }

    pub(super) fn between(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.rnd()
    }

    /// A line in ink (TCPDF `PolyLine`).
    pub(super) fn line(&mut self, pts: &[Pt], width: f64) {
        self.c.line(pts, width, INK);
    }

    pub(super) fn line_in(&mut self, pts: &[Pt], width: f64, color: Rgb) {
        self.c.line(pts, width, color);
    }

    /// A closed shape with an outline in ink, filled with the paper.
    pub(super) fn shape(&mut self, pts: &[Pt], outline: f64) {
        let paper = self.paper;
        self.shape_in(pts, outline, paper);
    }

    pub(super) fn shape_in(&mut self, pts: &[Pt], outline: f64, fill: Rgb) {
        if pts.len() < 3 {
            return;
        }
        self.c.polygon(pts, if outline > 0.0 { Some((outline, INK)) } else { None }, Some((fill, 1.0)));
    }

    /// Text with the baseline at `y`; `align` is 'L', 'C' or 'R'.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn put(&mut self, text: &str, face: Face, size: f64, x: f64, y: f64, align: char, color: Rgb, space: f64) {
        if text.is_empty() {
            return;
        }
        let w = text_w(text, face, size, space);
        let left = match align {
            'C' => x - w / 2.0,
            'R' => x - w,
            _ => x,
        };
        self.c.text(text, face, size, left, y, color, space, 0.0);
    }

    /// Text letter by letter along a line (the baseline moved to the left by `lift`).
    /// TCPDF turns every letter on its own; so does this.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn text_on_path(&mut self, text: &str, face: Face, size: f64, space: f64, pts: &[Pt], start: f64, color: Rgb, lift: f64) {
        let cum = lengths(pts);
        let mut s = start;
        let mut buf = [0u8; 4];
        for ch in text.chars() {
            let letter: &str = ch.encode_utf8(&mut buf);
            let cw = text_w(letter, face, size, 0.0);
            let (x, y, a) = along(pts, &cum, s + cw / 2.0);
            let bx = x - a.cos() * cw / 2.0 + a.sin() * lift;
            let by = y - a.sin() * cw / 2.0 - a.cos() * lift;
            self.c.text(letter, face, size, bx, by, color, 0.0, a.to_degrees());
            s += cw + space;
        }
    }

    /// The colour of water on the paper.
    pub(super) fn tint(&self) -> Rgb {
        mix(self.paper, WATER, 0.42)
    }

    /// The parts of a closed ring that lie near the map field.
    pub(super) fn visible_runs(&self, ring: &[Pt], pad: f64) -> Vec<Vec<Pt>> {
        let mut runs = Vec::new();
        let mut cur: Vec<Pt> = Vec::new();
        for p in ring.iter().chain(ring.first()) {
            if p.0 > self.mx0 - pad && p.0 < self.mx1 + pad && p.1 > self.my0 - pad && p.1 < self.my1 + pad {
                cur.push(*p);
            } else {
                if cur.len() > 1 {
                    runs.push(std::mem::take(&mut cur));
                }
                cur.clear();
            }
        }
        if cur.len() > 1 {
            runs.push(cur);
        }
        runs
    }
}

/// Draws the map.
pub(super) fn render(data: &Data, setup: Setup) -> Drawing {
    let mut r = Renderer::new(setup);
    r.collect(&data.persons);
    r.extent();
    // Places far away go into the key: "Außerhalb der Karte: Buenos Aires (2)".
    let mut legend = data.legend.clone();
    legend.far = r.far_text(&legend.far);
    r.page();
    r.load_geo();
    r.prepare(data, &legend);

    let paper = r.paper;
    r.c.rect(0.0, 0.0, r.pw, r.ph, None, Some((paper, 1.0)), false);
    r.c.clip_rect(r.mx0, r.my0, r.mx1 - r.mx0, r.my1 - r.my0);
    r.c.cull = Some([r.mx0, r.my0, r.mx1, r.my1]);
    if r.sea {
        r.draw_sea();
    }
    r.graticule();
    r.draw_washes();
    r.region_names();
    r.draw_lakes();
    r.draw_mountains();
    r.draw_forests();
    r.draw_rivers();
    r.river_names();
    if r.sea {
        r.sea_decor();
    }
    r.draw_towns();
    r.draw_places();
    r.c.cull = None;
    r.c.end();

    r.title_cartouche(&data.title, &data.subtitle, &data.anno);
    r.legend_cartouche(&legend);
    r.compass();
    r.scale_bar(&data.miles, &data.km);
    r.frame();
    r.footer(&data.footer);
    r.aging();

    let dots = (0..r.places.len())
        .filter(|&k| !r.off(k))
        .map(|k| {
            let p = &r.places[k];
            Dot {
                name: p.name.clone(),
                lon: p.lon,
                lat: p.lat,
                x: p.x,
                y: p.y,
                r: p.r,
                count: p.count,
                lines: p.lines.clone(),
                rank: p.rank,
                label: r.names[k].as_ref().map(|l| (l.text.clone(), label_box(l))),
            }
        })
        .collect();
    Drawing {
        width: r.pw,
        height: r.ph,
        field: [r.mx0, r.my0, r.mx1, r.my1],
        dots,
        towns: r.towns.iter().map(|t| (t.name.to_string(), label_box(&t.label))).collect(),
        far: r.far.iter().map(|&k| (r.places[k].name.clone(), r.places[k].count)).collect(),
        cartouches: r.carts.clone(),
        sea: r.sea,
        rivers: r.rivers.len(),
        lakes: r.lakes.len(),
        persons: data.persons.len(),
        unlocated: data.persons.iter().filter(|p| p.stations.is_empty()).count(),
        svg: r.c.finish(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers_match_php() {
        // PHP: crc32('Wien') = 2636708543 … checked against known values of the algorithm.
        assert_eq!(crc32(""), 0);
        assert_eq!(crc32("123456789"), 0xcbf4_3926);
        assert_eq!(norm("Brünn (Brno) "), "brünn");
        assert_eq!(norm("  Wien"), "wien");
        // Vienna – Bratislava is about 55 km.
        let d = km(16.372, 48.208, 17.107, 48.144);
        assert!((d - 55.0).abs() < 2.0, "{d}");
        let pts = [(0.0, 0.0), (3.0, 4.0), (3.0, 10.0)];
        let cum = lengths(&pts);
        assert_eq!(cum, vec![0.0, 5.0, 11.0]);
        let (x, y, a) = along(&pts, &cum, 8.0);
        assert!((x - 3.0).abs() < 1e-9 && (y - 7.0).abs() < 1e-9 && (a - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        assert_eq!(area(&[(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)]), 12.0);
        assert!(in_polygon(1.0, 1.0, &[(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)]));
        assert!(!in_polygon(5.0, 1.0, &[(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)]));
    }

    #[test]
    fn the_random_numbers_are_those_of_the_module() {
        // seed = (seed * 1103515245 + 12345) & 0x7fffffff, starting at 17520.
        let mut r = Renderer::new(Setup { format: (210.0, 297.0), landscape: None, white: false, towns: true });
        let first = r.rnd();
        assert_eq!(r.seed, (17520i64 * 1103515245 + 12345) & 0x7fff_ffff);
        assert!((0.0..=1.0).contains(&first));
        let mut again = Renderer::new(r.setup);
        assert_eq!(again.rnd(), first);
        let v = again.between(2.0, 7.0);
        assert!((2.0..=7.0).contains(&v));
    }

    #[test]
    fn projection_and_back() {
        let mut r = Renderer::new(Setup { format: (420.0, 594.0), landscape: None, white: false, towns: true });
        r.bbox = [13.0, 46.5, 19.0, 50.5];
        r.page();
        // The section fills the field and the middle of the section is the middle of the field.
        let (x, y) = r.proj(16.0, 48.5);
        assert!((x - (r.mx0 + r.mx1) / 2.0).abs() < 0.5, "{x}");
        assert!((y - (r.my0 + r.my1) / 2.0).abs() < 8.0, "{y}");
        for (lon, lat) in [(13.0, 46.5), (19.0, 50.5), (16.37, 48.21), (14.42, 50.09)] {
            let (x, y) = r.proj(lon, lat);
            assert!(r.in_map(x, y, -0.01), "{lon} {lat}");
            let (lon2, lat2) = r.inverse(x, y);
            assert!((lon - lon2).abs() < 1e-9 && (lat - lat2).abs() < 1e-9);
        }
        // North is up, east is right; a degree of latitude is as long everywhere on the
        // middle meridian (equidistant).
        let a = r.proj(16.0, 47.0);
        let b = r.proj(16.0, 48.0);
        let c = r.proj(16.0, 49.0);
        assert!(b.1 < a.1 && c.1 < b.1);
        assert!(((a.1 - b.1) - (b.1 - c.1)).abs() < 1e-9);
        assert!(((a.1 - b.1) - r.mm_per_deg()).abs() < 1e-9);
        assert!(r.proj(17.0, 48.0).0 > b.0);
        assert!(r.vis[0] < 13.0 && r.vis[2] > 19.0 && r.vis[1] <= 46.5 && r.vis[3] >= 50.5);
    }

    #[test]
    fn the_projection_holds_south_of_and_on_the_equator() {
        for bbox in [[-60.0, -36.0, -56.0, -33.0], [30.0, -2.0, 34.0, 2.0], [100.0, -1.0, 104.0, 3.0], [10.0, 84.0, 40.0, 89.5]] {
            let mut r = Renderer::new(Setup { format: (210.0, 297.0), landscape: None, white: false, towns: true });
            r.bbox = bbox;
            r.page();
            let (lon, lat) = ((bbox[0] + bbox[2]) / 2.0, (bbox[1] + bbox[3]) / 2.0);
            let (x, y) = r.proj(lon, lat);
            assert!(r.in_map(x, y, 0.0), "{bbox:?}");
            // North is up and east is right there too, and the way back leads back.
            assert!(r.proj(lon, lat + 0.5).1 < y && r.proj(lon + 0.5, lat).0 > x, "{bbox:?}");
            for (lon, lat) in [(bbox[0], bbox[1]), (bbox[2], bbox[3]), (lon, lat)] {
                let (x, y) = r.proj(lon, lat);
                let (lon2, lat2) = r.inverse(x, y);
                assert!((lon - lon2).abs() < 1e-6 && (lat - lat2).abs() < 1e-6, "{bbox:?}: {lon} {lat} -> {lon2} {lat2}");
            }
            assert!(r.vis.iter().all(|v| v.is_finite()));
            assert!(r.vis[0] <= bbox[0] + 1e-6 && r.vis[2] >= bbox[2] - 1e-6 && r.vis[1] <= bbox[1] + 1e-6 && r.vis[3] >= bbox[3] - 1e-6, "{bbox:?} {:?}", r.vis);
            assert!(r.vis[2] - r.vis[0] <= 360.0 && r.vis[3] <= 90.0 && r.vis[1] >= -90.0);
        }
    }
}
