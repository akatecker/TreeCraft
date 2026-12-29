//! What frames the map: the title cartouche, the key, the compass rose, the scale, the
//! frame with its band of degrees, the footer and the stains of old paper. Ported from
//! `MapRenderer.php` (see `render.rs`).

use crate::i18n::t;
use std::f64::consts::PI;

use super::canvas::Pt;
use super::render::*;
use crate::fonts::Face;

/// A row of the key.
enum Row {
    Head(String),
    Size(String),
    Line(String, u8),
    Town(String),
    Text(String),
}

impl Row {
    fn text(&self) -> &str {
        match self {
            Row::Head(t) | Row::Size(t) | Row::Line(t, _) | Row::Town(t) | Row::Text(t) => t,
        }
    }
}

/// "48°" or "48°30′".
fn degrees(deg: f64) -> String {
    let mut d = (deg + 1e-9).floor() as i64;
    let mut m = ((deg - d as f64) * 60.0).round() as i64;
    if m == 60 {
        d += 1;
        m = 0;
    }
    if m == 0 { format!("{d}°") } else { format!("{d}°{m}′") }
}

/// Breaks a text into lines of at most `max` mm.
fn wrap(text: &str, face: Face, size: f64, max: f64) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let attempt = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if !line.is_empty() && text_w(&attempt, face, size, 0.0) > max {
            out.push(std::mem::replace(&mut line, word.to_string()));
        } else {
            line = attempt;
        }
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

impl Renderer {
    // ------------------------------------------------------------------
    // Title
    // ------------------------------------------------------------------

    pub(super) fn title_cartouche(&mut self, title: &str, subtitle: &str, anno: &str) {
        let [mut x0, mut y0, mut x1, mut y1] = self.carts[0];
        let su = self.su;
        let cx = (x0 + x1) / 2.0;
        let reach = 0.25 * (y1 - y0) * 0.75 + 2.0 * su;
        x0 += reach;
        x1 -= reach;
        y0 += 3.0 * su;
        y1 -= 3.0 * su;
        // Shadow, field, double border with drawn-in corners
        let rc = (x1 - x0).min(y1 - y0) * 0.16;
        self.c.polygon(&self.notched(x0 + 1.2 * su, y0 + 1.2 * su, x1 + 1.2 * su, y1 + 1.2 * su, rc), None, Some((INK, 0.35)));
        self.shape(&self.notched(x0, y0, x1, y1, rc), 0.5 * su);
        self.c.polygon(&self.notched(x0 + 1.4 * su, y0 + 1.4 * su, x1 - 1.4 * su, y1 - 1.4 * su, (rc - 1.4 * su).max(0.5)), Some((0.18 * su, INK)), None);
        // Flourishes at the sides
        for side in [-1.0, 1.0] {
            let sx = if side < 0.0 { x0 } else { x1 };
            self.scroll(sx, (y0 + y1) / 2.0, side, (y1 - y0) * 0.92);
        }
        // A shell above, leaves below
        self.shell(cx, y0, (5.5 * su).min((x1 - x0) * 0.08));
        self.leaf_pair(cx, y1, 4.0 * su);
        // Text
        let inner = x1 - x0 - 10.0 * su;
        let mut ts = 30.0 * su;
        let tw = text_w(title, Face::Script.fitting(title), ts, 0.0);
        if tw > inner {
            ts *= inner / tw;
        }
        // (Beyond the module: a long subtitle is set smaller too, it ran over the frame.)
        let mut ss = ts * 0.36;
        let sw = text_w(subtitle, Face::Italic, ss, 0.0);
        if sw > inner {
            ss *= inner / sw;
        }
        let mut y = y0 + 3.2 * su + ts * 0.3528 * 0.82;
        self.put(title, Face::Script.fitting(title), ts, cx, y, 'C', INK, 0.0);
        y += ss * 0.3528 * 1.5;
        self.put(subtitle, Face::Italic, ss, cx, y, 'C', INK, 0.0);
        if !anno.is_empty() {
            y += ss * 0.3528 * 1.25;
            self.put(&anno.to_uppercase(), Face::Regular, ss * 0.72, cx, y, 'C', INK, 0.25 * ss * 0.72 * 0.3528);
        }
    }

    /// A rectangle with drawn-in corners.
    fn notched(&self, x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> Vec<Pt> {
        let mut pts = Vec::with_capacity(28);
        for (cx, cy, from, to) in [(x0, y0, 90.0, 0.0), (x1, y0, 180.0, 90.0), (x1, y1, 270.0, 180.0), (x0, y1, 0.0, -90.0)] {
            for i in 0..=6 {
                let a = (from + (to - from) * i as f64 / 6.0f64).to_radians();
                pts.push((cx + a.cos() * r, cy + a.sin() * r));
            }
        }
        pts
    }

    fn scroll(&mut self, x: f64, y: f64, side: f64, h: f64) {
        let su = self.su;
        let reach = 0.25 * h + 1.5 * su;
        let top = (x + side * reach, y - h * 0.45);
        let bot = (x + side * reach, y + h * 0.45);
        let main = bezier(top, (x - side * 1.6 * su, y - h * 0.3), (x - side * 1.6 * su, y + h * 0.3), bot, 20);
        let curl = |from: Pt, heading: f64, turn: f64| -> Vec<Pt> {
            let mut pts = Vec::with_capacity(30);
            let (mut px, mut py, mut heading) = (from.0, from.1, heading);
            for i in 0..30 {
                let i = i as f64;
                heading += turn * (0.13 + i * 0.015);
                px += heading.cos() * h * 0.024 * (1.0 - i / 42.0);
                py += heading.sin() * h * 0.024 * (1.0 - i / 42.0);
                pts.push((px, py));
            }
            pts
        };
        let up = curl(top, (top.1 - main[1].1).atan2(top.0 - main[1].0), side);
        let down = curl(bot, (bot.1 - main[19].1).atan2(bot.0 - main[19].0), -side);
        let mut pts: Vec<Pt> = up.into_iter().rev().collect();
        pts.extend(main);
        pts.extend(down);
        let n = pts.len();
        let half: Vec<f64> = (0..n).map(|i| (0.25 + 1.3 * (i as f64 / (n as f64 - 1.0) * PI).sin().max(0.0).powf(1.2)) * su / 2.0).collect();
        let l = offset(&pts, &half);
        let r = offset(&pts, &half.iter().map(|w| -w).collect::<Vec<f64>>());
        let mut outline = l;
        outline.extend(r.into_iter().rev());
        self.shape(&outline, 0.3 * su);
        let inner = offset(&pts, &half.iter().map(|w| w * 0.15).collect::<Vec<f64>>());
        let from = (n as f64 * 0.3) as usize;
        let len = (n as f64 * 0.4) as usize;
        self.line(&inner[from..(from + len).min(n)], 0.1 * su);
    }

    fn shell(&mut self, x: f64, y: f64, r: f64) {
        let mut pts = Vec::with_capacity(21);
        for i in 0..=20 {
            let a = PI + i as f64 / 20.0 * PI;
            let rr = r * (1.0 + 0.12 * (i as f64 * PI / 2.5).sin().abs());
            pts.push((x + a.cos() * rr * 1.2, y + a.sin() * rr));
        }
        self.shape(&pts, 0.35 * self.su);
        for k in 1..8 {
            let a = PI + k as f64 / 8.0 * PI;
            self.line(&[(x, y), (x + a.cos() * r * 1.12, y + a.sin() * r * 0.92)], 0.13 * self.su);
        }
    }

    fn leaf_pair(&mut self, x: f64, y: f64, len: f64) {
        for side in [-1.0, 1.0] {
            let a = PI / 2.0 - side * 0.6;
            let tip = (x + a.cos() * len, y + a.sin() * len);
            let nx = -a.sin() * len * 0.28;
            let ny = a.cos() * len * 0.28;
            let mut leaf = bezier((x, y), (x + a.cos() * len * 0.3 + nx, y + a.sin() * len * 0.3 + ny), (x + a.cos() * len * 0.75 + nx * 0.6, y + a.sin() * len * 0.75 + ny * 0.6), tip, 8);
            leaf.extend(bezier(tip, (x + a.cos() * len * 0.75 - nx * 0.6, y + a.sin() * len * 0.75 - ny * 0.6), (x + a.cos() * len * 0.3 - nx, y + a.sin() * len * 0.3 - ny), (x, y), 8));
            self.shape(&leaf, 0.22 * self.su);
            self.line(&[(x, y), (x + a.cos() * len * 0.85, y + a.sin() * len * 0.85)], 0.1 * self.su);
        }
    }

    // ------------------------------------------------------------------
    // Key
    // ------------------------------------------------------------------

    pub(super) fn legend_size(&self, legend: &Legend) -> (f64, f64) {
        let rows = Self::legend_rows(legend);
        let fs = self.fs * 0.95;
        let su = self.su;
        let mut w: f64 = 0.0;
        for row in &rows {
            let width = match row {
                Row::Head(t) => text_w(t, Face::Script.fitting(t), fs * 2.0, 0.0),
                Row::Text(t) => text_w(t, Face::Italic, fs, 0.0),
                other => text_w(other.text(), Face::Italic, fs, 0.0) + 9.0 * su,
            };
            w = w.max(width).max(if matches!(row, Row::Size(_)) { 52.0 * su } else { 0.0 });
        }
        let w = w.min((self.mx1 - self.mx0) * 0.38) + 6.0 * su;
        let h: f64 = rows.iter().map(|row| self.legend_row_height(row, fs, w - 6.0 * su)).sum();
        (w, h + 5.0 * su)
    }

    /// The rows of the key.
    fn legend_rows(legend: &Legend) -> Vec<Row> {
        let mut rows = Vec::new();
        if !legend.heading.is_empty() {
            rows.push(Row::Head(legend.heading.clone()));
        }
        if !legend.size.is_empty() {
            rows.push(Row::Size(legend.size.clone()));
        }
        for line in [4, 5, 6, 7, 0] {
            if let Some((_, text)) = legend.lines.iter().find(|l| l.0 == line && !l.1.is_empty()) {
                rows.push(Row::Line(text.clone(), line));
            }
        }
        if !legend.town.is_empty() {
            rows.push(Row::Town(legend.town.clone()));
        }
        for text in [&legend.unlocated, &legend.far, &legend.source] {
            if !text.is_empty() {
                rows.push(Row::Text(text.clone()));
            }
        }
        rows
    }

    fn legend_row_height(&self, row: &Row, fs: f64, width: f64) -> f64 {
        match row {
            Row::Head(_) => fs * 2.0 * 0.3528 * 1.15,
            Row::Size(_) => 2.0 * 5.0 * self.su * 0.8 + fs * 0.3528 * 2.4,
            _ => {
                let text = matches!(row, Row::Text(_));
                let indent = if text { 0.0 } else { 9.0 * self.su };
                let lines = wrap(row.text(), Face::Italic, fs, width - indent).len();
                let h = lines as f64 * fs * 0.3528 * 1.22 + 0.6 * self.su;
                if text { h } else { h.max(4.0 * self.su) }
            }
        }
    }

    pub(super) fn legend_cartouche(&mut self, legend: &Legend) {
        let [x0, y0, x1, y1] = self.carts[1];
        let su = self.su;
        let fs = self.fs * 0.95;
        let paper = self.paper;
        self.c.rect(x0 + su, y0 + su, x1 - x0, y1 - y0, None, Some((INK, 0.35)), false);
        self.shape(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], 0.4 * su);
        self.c.rect(x0 + 1.2 * su, y0 + 1.2 * su, x1 - x0 - 2.4 * su, y1 - y0 - 2.4 * su, Some((0.14 * su, INK)), None, false);
        let w = x1 - x0 - 6.0 * su;
        let mut y = y0 + 2.5 * su;
        for row in Self::legend_rows(legend) {
            let h = self.legend_row_height(&row, fs, w);
            match &row {
                Row::Head(text) => {
                    self.put(text, Face::Script.fitting(text), fs * 2.0, (x0 + x1) / 2.0, y + h * 0.75, 'C', INK, 0.0);
                    y += h;
                    continue;
                }
                Row::Size(text) => {
                    // Dots for one, a middling number and many ancestors
                    let max = (0..self.places.len()).filter(|&k| !self.off(k)).map(|k| self.places[k].count).max().unwrap_or(1).max(1);
                    let mut values = vec![1, ((max as f64 / 4.0).round() as u32).max(1), max];
                    values.dedup();
                    let mut cx = x0 + 4.0 * su;
                    let base = y + 2.0 * 5.0 * su * 0.8;
                    for v in values {
                        let r = (0.6 + 0.58 * (v as f64).sqrt()).min(5.5) * su;
                        self.c.circle(cx + r, base - r, r, Some((0.16 * su, INK)), Some((line_color(0), 1.0)));
                        self.put(&v.to_string(), Face::Regular, fs * 0.85, cx + r, base + fs * 0.3528 * 1.0, 'C', INK, 0.0);
                        cx += 2.0 * r + 4.0 * su;
                    }
                    self.put(text, Face::Italic, fs, cx + su, base - 1.5 * su, 'L', INK, 0.0);
                    y += h;
                    continue;
                }
                _ => {}
            }
            let text_only = matches!(row, Row::Text(_));
            let indent = if text_only { 0.0 } else { 9.0 * su };
            let tx = x0 + 3.0 * su + indent;
            let sy = y + h * 0.5;
            match &row {
                Row::Line(_, line) => {
                    self.c.circle(x0 + 6.5 * su, sy, 1.5 * su, Some((0.16 * su, INK)), Some((line_color(*line), 1.0)));
                }
                Row::Town(_) => {
                    self.town_icon(x0 + 6.5 * su, sy + 1.2 * su, 3.4 * su, 2, t!("Stadt"));
                    self.c.circle(x0 + 6.5 * su, sy + 1.2 * su, 0.42 * su, Some((0.16 * su, INK)), Some((paper, 1.0)));
                }
                _ => {}
            }
            let lines = wrap(row.text(), Face::Italic, fs, w - indent);
            let mut ly = y + (h - lines.len() as f64 * fs * 0.3528 * 1.22) / 2.0 + fs * 0.3528 * 0.95;
            for line in lines {
                self.put(&line, Face::Italic, fs, tx, ly, 'L', INK, 0.0);
                ly += fs * 0.3528 * 1.22;
            }
            y += h;
        }
    }

    // ------------------------------------------------------------------
    // Compass rose and scale
    // ------------------------------------------------------------------

    /// The compass rose: 32 strokes, eight main points, a lily in the north, a cross in the
    /// east.
    pub(super) fn compass(&mut self) {
        let [x0, y0, x1, y1] = self.carts[2];
        let su = self.su;
        let paper = self.paper;
        let cx = (x0 + x1) / 2.0;
        let cy = (y0 + y1) / 2.0 + 1.0 * su;
        let r = (x1 - x0) / 2.6;
        // North points along the meridian through the middle of the map.
        let (ax, ay) = self.proj(self.lon0, self.lat0);
        let (bx, by) = self.proj(self.lon0, self.lat0 + 1.0);
        let north = (by - ay).atan2(bx - ax) + PI / 2.0;
        self.c.circle(cx, cy, r * 1.08, Some((0.35 * su, INK)), Some((paper, 1.0)));
        self.c.circle(cx, cy, r * 0.98, Some((0.12 * su, INK)), None);
        for k in 0..32 {
            let a = north + k as f64 * PI / 16.0 - PI / 2.0;
            let inner = if k % 2 == 0 { 0.88 } else { 0.93 };
            self.line(&[(cx + a.cos() * r * 0.98, cy + a.sin() * r * 0.98), (cx + a.cos() * r * inner, cy + a.sin() * r * inner)], 0.1 * su);
        }
        for (odd, len, wd) in [(1, 0.62, 0.11), (0, 0.95, 0.15)] {
            for k in 0..8 {
                if k % 2 != odd {
                    continue;
                }
                let a = north + k as f64 * PI / 4.0 - PI / 2.0;
                let tip = (cx + a.cos() * r * len, cy + a.sin() * r * len);
                let l = (cx + (a - PI / 2.0).cos() * r * wd, cy + (a - PI / 2.0).sin() * r * wd);
                let rr = (cx + (a + PI / 2.0).cos() * r * wd, cy + (a + PI / 2.0).sin() * r * wd);
                self.shape(&[(cx, cy), l, tip], 0.14 * su);
                self.shape_in(&[(cx, cy), tip, rr], 0.14 * su, INK);
            }
        }
        self.c.circle(cx, cy, r * 0.07, Some((0.15 * su, INK)), Some((paper, 1.0)));
        // A lily in the north, a cross in the east
        let na = north - PI / 2.0;
        let (nx, ny) = (cx + na.cos() * r * 1.2, cy + na.sin() * r * 1.2);
        self.lily(nx, ny, r * 0.32, na + PI / 2.0);
        let ea = north;
        let (ex, ey) = (cx + ea.cos() * r * 1.16, cy + ea.sin() * r * 1.16);
        self.line(&[(ex - r * 0.08, ey), (ex + r * 0.08, ey)], 0.3 * su);
        self.line(&[(ex, ey - r * 0.08), (ex, ey + r * 0.08)], 0.3 * su);
    }

    fn lily(&mut self, x: f64, y: f64, s: f64, rot: f64) {
        self.c.rotate(rot.to_degrees(), x, y);
        let lw = 0.15 * self.su;
        let mut mid = bezier((x, y + s * 0.35), (x - s * 0.3, y), (x - s * 0.12, y - s * 0.55), (x, y - s * 0.85), 8);
        mid.extend(bezier((x, y - s * 0.85), (x + s * 0.12, y - s * 0.55), (x + s * 0.3, y), (x, y + s * 0.35), 8));
        self.shape(&mid, lw);
        for sd in [-1.0, 1.0] {
            let mut petal = bezier((x + sd * s * 0.1, y + s * 0.1), (x + sd * s * 0.55, y - s * 0.2), (x + sd * s * 0.75, y + s * 0.15), (x + sd * s * 0.5, y + s * 0.45), 8);
            petal.extend([(x + sd * s * 0.42, y + s * 0.2), (x + sd * s * 0.1, y + s * 0.25)]);
            self.shape(&petal, lw);
        }
        self.shape(&[(x - s * 0.4, y + s * 0.25), (x + s * 0.4, y + s * 0.25), (x + s * 0.4, y + s * 0.38), (x - s * 0.4, y + s * 0.38)], lw);
        self.c.end();
    }

    pub(super) fn scale_bar(&mut self, miles: &str, km: &str) {
        let [x0, y0, x1, y1] = self.carts[3];
        let su = self.su;
        let paper = self.paper;
        let km_mm = 111.0 / self.mm_per_deg();
        let avail = (x1 - x0) - 8.0 * su;
        self.c.rect(x0, y0, x1 - x0, y1 - y0, None, Some((paper, 0.85)), false);
        self.c.rect(x0, y0, x1 - x0, y1 - y0, Some((0.25 * su, INK)), None, false);
        const STEPS: [f64; 12] = [1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0, 250.0, 500.0, 1000.0];
        let rows = [(miles, MEILE, y0 + (y1 - y0) * 0.36), (km, 1.0, y0 + (y1 - y0) * 0.8)];
        for (label, unit, by) in rows {
            let mm_per_unit = unit / km_mm;
            let total = avail / mm_per_unit;
            let mut nice = 1.0;
            for v in STEPS {
                if v <= total {
                    nice = v;
                }
            }
            let bx = x0 + 4.0 * su;
            let size = self.fs * 0.78;
            // (Beyond the module: there the text after a long bar runs out of the box and,
            // near the edge of the map, across the frame. If it does not fit, the bar is
            // the longest one whose text still ends in the box; where the text of the
            // module fits, nothing changes.)
            let room = x1 - 0.5 * su - text_w(label, Face::Italic, size, 0.0) - 1.2 * su - bx;
            if nice * mm_per_unit > room {
                if let Some(v) = STEPS.iter().rev().find(|v| **v * mm_per_unit <= room) {
                    nice = *v;
                }
            }
            let len = nice * mm_per_unit;
            let whole = nice as i64;
            let segs = if nice <= 5.0 {
                whole
            } else if whole == 25 || whole == 250 {
                whole / 5
            } else if whole % 4 == 0 {
                whole / 4
            } else {
                whole / 5
            };
            let segs = segs.clamp(2, 10);
            let bh = 1.1 * su;
            for k in 0..segs {
                let sx = bx + len * k as f64 / segs as f64;
                self.c.rect(sx, by - bh, len / segs as f64, bh, Some((0.15 * su, INK)), if k % 2 == 0 { Some((INK, 1.0)) } else { None }, false);
            }
            for k in [0, segs] {
                let v = (nice * k as f64 / segs as f64).round() as i64;
                self.put(&v.to_string(), Face::Regular, size, bx + len * k as f64 / segs as f64, by - bh - 0.5 * su, 'C', INK, 0.0);
            }
            self.put(label, Face::Italic, size, bx + len + 1.2 * su, by - 0.1 * su, 'L', INK, 0.0);
        }
    }

    // ------------------------------------------------------------------
    // Frame, footer, ageing
    // ------------------------------------------------------------------

    pub(super) fn frame(&mut self) {
        let su = self.su;
        let m = self.m;
        let paper = self.paper;
        // The band of degrees: fields filled in turn between the minutes of arc
        let major = self.graticule_step();
        let minor = major / if (1.0..5.0).contains(&major) { 6.0 } else if major >= 5.0 { 5.0 } else { 3.0 };
        for side in ["top", "bottom", "left", "right"] {
            self.band(side, minor, major);
        }
        let bw = self.bw;
        let (mx0, my0, mx1, my1) = (self.mx0, self.my0, self.mx1, self.my1);
        self.c.rect(mx0 - bw, my0 - bw, mx1 - mx0 + 2.0 * bw, my1 - my0 + 2.0 * bw, Some((0.5 * su, INK)), None, true);
        self.c.rect(mx0, my0, mx1 - mx0, my1 - my0, Some((0.3 * su, INK)), None, true);
        // The outer border around the whole sheet
        self.c.rect(m, m, self.pw - 2.0 * m, self.ph - 2.0 * m, Some((0.45 * su, INK)), None, true);
        self.c.rect(m - 1.2 * su, m - 1.2 * su, self.pw - 2.0 * m + 2.4 * su, self.ph - 2.0 * m + 2.4 * su, Some((0.15 * su, INK)), None, true);
        for (x, y) in [(mx0 - bw, my0 - bw), (mx1, my0 - bw), (mx0 - bw, my1), (mx1, my1)] {
            self.c.rect(x, y, bw, bw, Some((0.2 * su, INK)), Some((paper, 1.0)), true);
            self.c.circle(x + bw / 2.0, y + bw / 2.0, bw * 0.22, None, Some((INK, 1.0)));
        }
    }

    /// The band of degrees on one side: where the meridians (top, bottom) or the parallels
    /// (left, right) meet the edge of the map, fields in turn, the degrees outside.
    fn band(&mut self, side: &str, minor: f64, major: f64) {
        let su = self.su;
        let horiz = side == "top" || side == "bottom";
        let edge = match side {
            "top" => self.my0,
            "bottom" => self.my1,
            "left" => self.mx0,
            _ => self.mx1,
        };
        let vis = self.vis;
        let mut ticks: Vec<(f64, f64)> = Vec::new();
        if horiz {
            let mut lon = (vis[0] / minor).floor() * minor;
            while lon <= vis[2] + minor {
                // A meridian is a straight line in the conic projection.
                let (ax, ay) = self.proj(lon, vis[1] - 2.0);
                let (bx, by) = self.proj(lon, vis[3] + 2.0);
                if (by - ay).abs() >= 1e-9 {
                    let x = ax + (bx - ax) * (edge - ay) / (by - ay);
                    if x > self.mx0 && x < self.mx1 {
                        ticks.push((x, lon));
                    }
                }
                lon += minor;
            }
        } else {
            let mut lat = (vis[1] / minor).floor() * minor;
            while lat <= vis[3] + minor {
                // A parallel: look for the longitude at which it meets the upright edge.
                let (mut lo, mut hi) = (vis[0] - 5.0, vis[2] + 5.0);
                for _ in 0..40 {
                    let mid = (lo + hi) / 2.0;
                    if self.proj(mid, lat).0 < edge {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                let y = self.proj((lo + hi) / 2.0, lat).1;
                if y > self.my0 && y < self.my1 {
                    ticks.push((y, lat));
                }
                lat += minor;
            }
        }
        ticks.sort_by(|a, b| a.0.total_cmp(&b.0));
        let bw = self.bw;
        let b0 = match side {
            "top" => self.my0 - bw,
            "bottom" => self.my1,
            "left" => self.mx0 - bw,
            _ => self.mx1,
        };
        let (lo, hi) = if horiz { (self.mx0, self.mx1) } else { (self.my0, self.my1) };
        let mut pos = vec![lo];
        pos.extend(ticks.iter().map(|t| t.0));
        pos.push(hi);
        // The fields alternate by the whole number of minutes, so neighbouring sides fit.
        let first = ticks.first().map(|t| (t.1 / minor).round() as i64).unwrap_or(0);
        for i in 0..pos.len() - 1 {
            let fill = if (first + i as i64) % 2 == 0 { Some((INK, 1.0)) } else { None };
            let (a, c) = (pos[i], pos[i + 1]);
            if horiz {
                self.c.rect(a, b0 + bw * 0.3, c - a, bw * 0.4, Some((0.1 * su, INK)), fill, false);
            } else {
                self.c.rect(b0 + bw * 0.3, a, bw * 0.4, c - a, Some((0.1 * su, INK)), fill, false);
            }
        }
        let size = self.fs * 0.85;
        for (p, deg) in ticks {
            let is_major = (deg / major - (deg / major).round()).abs() < 1e-6;
            let len = if is_major { bw } else { bw * 0.3 };
            if horiz {
                let y = if side == "top" { self.my0 } else { self.my1 };
                self.line(&[(p, y), (p, if side == "top" { y - len } else { y + len })], 0.12 * su);
            } else {
                let x = if side == "left" { self.mx0 } else { self.mx1 };
                self.line(&[(x, p), (if side == "left" { x - len } else { x + len }, p)], 0.12 * su);
            }
            if !is_major {
                continue;
            }
            let label = degrees(deg);
            match side {
                "top" => self.put(&label, Face::Regular, size, p, self.my0 - bw - 1.0 * su, 'C', INK, 0.0),
                "bottom" => self.put(&label, Face::Regular, size, p, self.my1 + bw + 0.8 * su + size * 0.3528 * 0.7, 'C', INK, 0.0),
                _ => {
                    // Upright along the edge: reading upwards on the left, downwards on the right.
                    let x = if side == "left" { self.mx0 - bw - 1.0 * su } else { self.mx1 + bw + 1.0 * su };
                    self.c.rotate(if side == "left" { -90.0 } else { 90.0 }, x, p);
                    self.put(&label, Face::Regular, size, x, p, 'C', INK, 0.0);
                    self.c.end();
                }
            }
        }
    }

    pub(super) fn footer(&mut self, text: &str) {
        self.put(text, Face::Italic, self.fs * 0.8, self.pw - self.m, self.ph - self.m * 0.32, 'R', INK, 0.0);
    }

    /// Faint stains as on old paper.
    pub(super) fn aging(&mut self) {
        if self.setup.white {
            return;
        }
        // The stains reach over the edge of the sheet; TCPDF's page cuts them off.
        self.c.clip_rect(0.0, 0.0, self.pw, self.ph);
        for _ in 0..12 {
            let x = self.between(0.0, self.pw);
            let y = self.between(0.0, self.ph);
            let r = self.between(20.0, 70.0) * self.su;
            let ry = r * self.between(0.5, 0.9);
            let angle = self.between(0.0, 180.0);
            self.c.ellipse(x, y, r, ry, angle, [150.0, 115.0, 70.0], 0.022);
        }
        // Darker edges
        let e = 6.0 * self.su;
        for (x, y, w, h) in [(0.0, 0.0, self.pw, e), (0.0, self.ph - e, self.pw, e), (0.0, 0.0, e, self.ph), (self.pw - e, 0.0, e, self.ph)] {
            self.c.rect(x, y, w, h, None, Some(([140.0, 105.0, 60.0], 0.06)), false);
        }
        self.c.end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn degrees_and_wrapping() {
        assert_eq!(degrees(48.0), "48°");
        assert_eq!(degrees(48.5), "48°30′");
        assert_eq!(degrees(15.999999999), "16°");
        assert_eq!(degrees(16.166666666), "16°10′");
        let lines = wrap("Linie Baumgartner (Großvater väterlicherseits)", Face::Italic, 5.0, 30.0);
        assert!(lines.len() >= 2, "{lines:?}");
        assert_eq!(lines.join(" "), "Linie Baumgartner (Großvater väterlicherseits)");
        assert!(lines.iter().all(|l| text_w(l, Face::Italic, 5.0, 0.0) <= 30.0 || !l.contains(' ')));
        assert!(wrap("", Face::Italic, 5.0, 30.0).is_empty());
    }
}
