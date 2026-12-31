//! What is drawn inside the map field: sea and coasts, the graticule, names of the lands,
//! lakes, mountains as molehills, forests of little trees, rivers, towns as small views and
//! the places of the ancestors. Ported from `MapRenderer.php` (see `render.rs`).

use crate::i18n::map_name;
use std::f64::consts::PI;

use super::canvas::Pt;
use super::geo;
use super::render::*;
use crate::fonts::Face;

/// The parts of a segment inside a closed shape (what TCPDF's clipping leaves of it).
fn inside_shape(a: Pt, b: Pt, shape: &[Pt]) -> Vec<(Pt, Pt)> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let mut cuts = vec![0.0, 1.0];
    let n = shape.len();
    for i in 0..n {
        let (p, q) = (shape[i], shape[(i + 1) % n]);
        let (ex, ey) = (q.0 - p.0, q.1 - p.1);
        let den = dx * ey - dy * ex;
        if den.abs() < 1e-12 {
            continue;
        }
        let t = ((p.0 - a.0) * ey - (p.1 - a.1) * ex) / den;
        let s = ((p.0 - a.0) * dy - (p.1 - a.1) * dx) / den;
        if t > 0.0 && t < 1.0 && (0.0..=1.0).contains(&s) {
            cuts.push(t);
        }
    }
    cuts.sort_by(|x, y| x.total_cmp(y));
    let at = |t: f64| (a.0 + dx * t, a.1 + dy * t);
    let mut out: Vec<(Pt, Pt)> = Vec::new();
    for pair in cuts.windows(2) {
        if pair[1] - pair[0] < 1e-9 {
            continue;
        }
        let mid = at((pair[0] + pair[1]) / 2.0);
        if in_polygon(mid.0, mid.1, shape) {
            match out.last_mut() {
                Some(last) if last.1 == at(pair[0]) => last.1 = at(pair[1]),
                _ => out.push((at(pair[0]), at(pair[1]))),
            }
        }
    }
    out
}

impl Renderer {
    // ------------------------------------------------------------------
    // Sea, graticule, names of the lands, lakes
    // ------------------------------------------------------------------

    pub(super) fn draw_sea(&mut self) {
        let su = self.su;
        let tint = self.tint();
        let paper = self.paper;
        self.c.rect(self.mx0, self.my0, self.mx1 - self.mx0, self.my1 - self.my0, None, Some((tint, 1.0)), false);
        let land = std::mem::take(&mut self.land);
        let mut runs: Vec<Vec<Pt>> = Vec::new();
        for ring in &land {
            runs.extend(self.visible_runs(ring, 25.0 * su));
        }
        // Wavy lines along the coast, wider apart and finer towards the open sea.
        let rings = [(0.8, 0.2), (1.7, 0.18), (2.8, 0.16), (4.1, 0.14), (5.7, 0.12), (7.6, 0.1), (9.9, 0.08)];
        for (d, w) in rings.into_iter().rev() {
            let (d, w) = (d * su, w * su);
            for run in &runs {
                self.line_in(run, 2.0 * d + w, mix(tint, INK, 0.75));
            }
            for run in &runs {
                self.line_in(run, 2.0 * d - w, tint);
            }
        }
        for ring in &land {
            self.c.polygon(ring, None, Some((paper, 1.0)));
        }
        for run in &runs {
            self.line(run, 0.42 * su);
        }
        self.land = land;
    }

    /// Ships and a sea monster on the open sea.
    pub(super) fn sea_decor(&mut self) {
        let su = self.su;
        let items = [(14.0 * su, true), (11.0 * su, true), (16.0 * su, false)];
        let mut taken: Vec<Pt> = Vec::new();
        for (size, ship) in items {
            'tries: for _ in 0..160 {
                let x = self.between(self.mx0 + size, self.mx1 - size);
                let y = self.between(self.my0 + size, self.my1 - size);
                if !self.rect_free_of_mask(x - size * 1.3, y - size, x + size * 1.3, y + size * 0.6, G_SEA) {
                    continue;
                }
                if !self.rect_free(x - size * 1.3, y - size, x + size * 1.3, y + size * 0.6, G_LABEL | G_CART | G_TOWN) {
                    continue;
                }
                for t in &taken {
                    if ((t.0 - x).powi(2) + (t.1 - y).powi(2)).sqrt() < 60.0 * su {
                        continue 'tries;
                    }
                }
                taken.push((x, y));
                if ship {
                    let dir = if self.rnd() < 0.5 { 1.0 } else { -1.0 };
                    self.ship(x, y, size, dir);
                } else {
                    self.monster(x, y, size);
                }
                break;
            }
        }
    }

    fn ship(&mut self, x: f64, y: f64, s: f64, dir: f64) {
        let lw = 0.16 * self.su;
        let p = |a: f64, b: f64| -> Pt { (x + dir * a * s, y + b * s) };
        // Hull
        let mut hull = bezier(p(-0.55, -0.12), p(-0.4, 0.12), p(0.3, 0.14), p(0.6, -0.16), 14);
        hull.extend([p(0.48, -0.1), p(-0.42, -0.08)]);
        self.shape(&hull, lw);
        for k in 1..=3 {
            let k = k as f64;
            self.line(&bezier(p(-0.46, -0.08 + k * 0.045), p(-0.3, 0.05 + k * 0.02), p(0.2, 0.06 + k * 0.02), p(0.5, -0.1 + k * 0.04), 10), lw * 0.7);
        }
        // Masts with swelling sails
        for (mx, mh) in [(-0.22, 0.62), (0.12, 0.78), (0.38, 0.5)] {
            self.line(&[p(mx, -0.1), p(mx, -0.1 - mh)], lw);
            for (t0, t1) in [(0.12, 0.34), (0.38, 0.6)] {
                let w = 0.14 * mh / 0.62;
                let top = -0.1 - mh * (1.0 - t0 * 0.9);
                let bot = -0.1 - mh * (1.0 - t1 * 1.05);
                let mut sail = bezier(p(mx - w, top), p(mx - w * 0.6, top - 0.02), p(mx + w * 0.6, top - 0.02), p(mx + w, top), 6);
                sail.extend(bezier(p(mx + w * 1.1, bot), p(mx + w * 0.6, bot + 0.06), p(mx - w * 0.6, bot + 0.06), p(mx - w * 1.1, bot), 6));
                self.shape(&sail, lw * 0.9);
                self.line(&[p(mx + w * 0.45, top + 0.02), p(mx + w * 0.6, bot - 0.02)], lw * 0.6);
            }
            self.shape_in(&[p(mx, -0.1 - mh), p(mx + 0.12, -0.1 - mh + 0.03), p(mx, -0.1 - mh + 0.06)], lw * 0.6, RED);
        }
        self.line(&[p(0.48, -0.12), p(0.78, -0.3)], lw * 0.8);
        // Waves
        for k in -2..=2 {
            let k = k as f64;
            self.line(&bezier(p(k * 0.28 - 0.12, 0.2), p(k * 0.28 - 0.05, 0.14), p(k * 0.28 + 0.05, 0.14), p(k * 0.28 + 0.12, 0.2), 6), lw * 0.8);
        }
    }

    fn monster(&mut self, x: f64, y: f64, s: f64) {
        let lw = 0.17 * self.su;
        // Three coils above the water
        for (cx, h) in [(-0.55, 0.22), (-0.15, 0.3), (0.25, 0.24)] {
            let arc = bezier((x + (cx - 0.16) * s, y), (x + (cx - 0.14) * s, y - h * 1.3 * s), (x + (cx + 0.14) * s, y - h * 1.3 * s), (x + (cx + 0.16) * s, y), 14);
            let inner = bezier((x + (cx + 0.1) * s, y), (x + (cx + 0.08) * s, y - h * 0.75 * s), (x + (cx - 0.08) * s, y - h * 0.75 * s), (x + (cx - 0.1) * s, y), 12);
            let mut coil = arc.clone();
            coil.extend(inner);
            self.shape(&coil, lw);
            for k in 1..5 {
                let q = arc[(k as f64 * 14.0 / 5.0).round() as usize];
                self.line(&[q, (q.0 + 0.03 * s, q.1 + 0.05 * s)], lw * 0.7);
            }
        }
        // Head with jaws and crest
        let hx = x + 0.62 * s;
        let neck = bezier((x + 0.48 * s, y), (x + 0.5 * s, y - 0.3 * s), (hx - 0.06 * s, y - 0.42 * s), (hx + 0.12 * s, y - 0.38 * s), 12);
        let back = bezier((hx + 0.16 * s, y - 0.3 * s), (hx, y - 0.28 * s), (x + 0.62 * s, y - 0.15 * s), (x + 0.6 * s, y), 12);
        let mut head = neck.clone();
        head.extend([(hx + 0.26 * s, y - 0.36 * s), (hx + 0.18 * s, y - 0.33 * s), (hx + 0.27 * s, y - 0.29 * s)]);
        head.extend(back);
        self.shape(&head, lw);
        self.c.circle(hx + 0.08 * s, y - 0.37 * s, 0.018 * s, None, Some((INK, 1.0)));
        for k in 0..4 {
            let q = neck[3 + k * 2];
            self.shape(&[q, (q.0 - 0.02 * s, q.1 - 0.07 * s), (q.0 + 0.03 * s, q.1 - 0.01 * s)], lw * 0.6);
        }
        // Tail fin and fountain
        let tx = x - 0.8 * s;
        self.shape(&[(tx + 0.08 * s, y), (tx - 0.05 * s, y - 0.22 * s), (tx + 0.02 * s, y - 0.12 * s), (tx + 0.1 * s, y - 0.24 * s), (tx + 0.12 * s, y)], lw);
        for a in [-0.5, -0.2, 0.15, 0.45] {
            self.line(
                &bezier((hx + 0.05 * s, y - 0.46 * s), (hx + 0.05 * s + a * 0.1 * s, y - 0.62 * s), (hx + 0.05 * s + a * 0.22 * s, y - 0.64 * s), (hx + 0.05 * s + a * 0.3 * s, y - 0.55 * s), 8),
                lw * 0.7,
            );
        }
        // Waves around the coils
        for k in -3..=3 {
            let k = k as f64;
            self.line(&bezier((x + (k * 0.3 - 0.12) * s, y + 0.05 * s), (x + (k * 0.3 - 0.04) * s, y - 0.01 * s), (x + (k * 0.3 + 0.04) * s, y - 0.01 * s), (x + (k * 0.3 + 0.12) * s, y + 0.05 * s), 6), lw * 0.8);
        }
    }

    /// The step of the graticule in degrees.
    pub(super) fn graticule_step(&self) -> f64 {
        let span = (self.vis[2] - self.vis[0]).max(self.vis[3] - self.vis[1]);
        if span <= 3.0 {
            0.5
        } else if span <= 8.0 {
            1.0
        } else if span <= 16.0 {
            2.0
        } else {
            5.0
        }
    }

    pub(super) fn graticule(&mut self) {
        let step = self.graticule_step();
        let col = mix(self.paper, INK, 0.4);
        let vis = self.vis;
        let mut lon = (vis[0] / step).ceil() * step;
        while lon <= vis[2] {
            let pts: Vec<Pt> = (0..=30).map(|i| self.proj(lon, vis[1] - 1.0 + (vis[3] - vis[1] + 2.0) * i as f64 / 30.0)).collect();
            self.line_in(&pts, 0.1 * self.su, col);
            lon += step;
        }
        let mut lat = (vis[1] / step).ceil() * step;
        while lat <= vis[3] {
            let pts: Vec<Pt> = (0..=60).map(|i| self.proj(vis[0] - 1.0 + (vis[2] - vis[0] + 2.0) * i as f64 / 60.0, lat)).collect();
            self.line_in(&pts, 0.1 * self.su, col);
            lat += step;
        }
    }

    /// Names of the lands in spaced capitals, slightly bent, pale in the background; above
    /// them the title of the land (kingdom, duchy …) in italics.
    pub(super) fn region_names(&mut self) {
        let col = mix(self.paper, INK, 0.55);
        let mw = self.mx1 - self.mx0;
        for &(pre, name, c, span) in geo::REGIONS {
            let (pre, name) = (map_name(pre), map_name(name));
            let (x, y) = self.proj(c.0, c.1);
            if !self.in_map(x, y, 12.0 * self.su) {
                continue;
            }
            let xa = self.proj(c.0 - span / 2.0, c.1).0;
            let xb = self.proj(c.0 + span / 2.0, c.1).0;
            let want = ((xb - xa).abs() * 0.85).min(mw * 0.42);
            let w1 = text_w(name, Face::Regular, 1.0, 0.5 * 0.3528);
            let mut size = if w1 > 0.0 { want / w1 } else { 10.0 };
            if size < 7.0 * self.su {
                continue;
            }
            size = size.min(46.0 * self.su);
            let space = 0.5 * size * 0.3528;
            let tw = text_w(name, Face::Regular, size, space) - space;
            // A flat arc
            let bend = (if crc32(name) % 2 == 0 { 1.0 } else { -1.0 }) * tw * 0.05;
            let path: Vec<Pt> = (0..=24)
                .map(|i| {
                    let t = i as f64 / 24.0;
                    (x - tw / 2.0 + tw * t, y + size * 0.3528 * 0.35 + bend * (1.0 - (2.0 * t - 1.0).powi(2)))
                })
                .collect();
            self.text_on_path(name, Face::Regular, size, space, &path, 0.0, col, 0.0);
            if !pre.is_empty() {
                self.put(pre, Face::Italic, size * 0.42, x, y - size * 0.3528 * 0.75 + bend, 'C', col, 0.08 * size * 0.3528);
            }
        }
    }

    pub(super) fn draw_lakes(&mut self) {
        let su = self.su;
        let tint = self.tint();
        let lakes = std::mem::take(&mut self.lakes);
        for (name, pts) in &lakes {
            if pts.is_empty() {
                continue;
            }
            let min_x = pts.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
            let max_x = pts.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
            let min_y = pts.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
            let max_y = pts.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
            if max_x < self.mx0 || min_x > self.mx1 || max_y < self.my0 || min_y > self.my1 {
                continue;
            }
            let area = area(pts);
            self.c.polygon(pts, None, Some((tint, 1.0)));
            let mut ring = pts.clone();
            ring.push(pts[0]);
            if area > 12.0 * su * su {
                // Lines along the shore, inside the lake only.
                self.c.clip_polygon(pts);
                for (d, w) in [(2.6, 0.1), (1.6, 0.13), (0.8, 0.16)] {
                    self.line_in(&ring, 2.0 * d * su + w * su, mix(tint, INK, 0.75));
                    self.line_in(&ring, 2.0 * d * su - w * su, tint);
                }
                self.c.end();
            }
            self.line(&ring, 0.32 * su);
            let cx = pts.iter().map(|p| p.0).sum::<f64>() / pts.len() as f64;
            let cy = pts.iter().map(|p| p.1).sum::<f64>() / pts.len() as f64;
            if area > 250.0 * su * su {
                let dir = if self.rnd() < 0.5 { 1.0 } else { -1.0 };
                self.fish(cx + area.sqrt() * 0.12, cy + area.sqrt() * 0.1, 3.2 * su, dir);
            }
            if name.is_empty() || area < 25.0 * su * su {
                continue;
            }
            let size = self.fs * 0.92;
            let space = 0.05 * size * 0.3528;
            let tw = text_w(name, Face::Italic, size, space);
            if tw < (max_x - min_x) * 0.75 && in_polygon(cx, cy, pts) {
                self.put(name, Face::Italic, size, cx, cy + size * 0.12, 'C', INK, space);
            } else if self.rect_free(max_x + 1.0, cy - size * 0.35, max_x + 1.0 + tw, cy + 0.5, G_TOWN | G_LABEL | G_CART) {
                self.put(name, Face::Italic, size, max_x + 1.0, cy + size * 0.12, 'L', INK, space);
                self.mark_rect(max_x + 1.0, cy - size * 0.35, max_x + 1.0 + tw, cy + 0.5, G_LABEL);
            }
        }
        self.lakes = lakes;
    }

    fn fish(&mut self, x: f64, y: f64, s: f64, dir: f64) {
        let lw = 0.13 * self.su;
        let p = |a: f64, b: f64| -> Pt { (x + dir * a * s, y + b * s) };
        let mut body = bezier(p(-0.5, 0.0), p(-0.2, -0.32), p(0.25, -0.3), p(0.5, 0.0), 10);
        body.extend(bezier(p(0.5, 0.0), p(0.25, 0.28), p(-0.2, 0.3), p(-0.5, 0.0), 10));
        self.shape(&body, lw);
        self.shape(&[p(-0.48, 0.0), p(-0.78, -0.22), p(-0.72, 0.0), p(-0.78, 0.22)], lw);
        self.c.circle(x + dir * 0.3 * s, y - 0.05 * s, 0.05 * s, None, Some((INK, 1.0)));
        self.line(&[p(0.18, -0.2), p(0.12, 0.0), p(0.18, 0.2)], lw * 0.8);
        for k in 0..3 {
            let k = k as f64;
            self.line(&[p(-0.25 + k * 0.14, -0.12), p(-0.18 + k * 0.14, 0.0), p(-0.25 + k * 0.14, 0.12)], lw * 0.6);
        }
    }

    // ------------------------------------------------------------------
    // Mountains and forests
    // ------------------------------------------------------------------

    pub(super) fn draw_mountains(&mut self) {
        let mut items: Vec<(f64, f64, f64)> = Vec::new();
        let mut names: Vec<(&str, Vec<Pt>, f64)> = Vec::new();
        let mask = G_WATER | G_TOWN | G_LABEL | G_CART;
        for &(name, ridge, hw, size) in geo::MOUNTAINS {
            let name = map_name(name);
            let pts: Vec<Pt> = ridge.iter().map(|q| self.proj(q.0, q.1)).collect();
            let min_x = pts.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
            let max_x = pts.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
            let min_y = pts.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
            let max_y = pts.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
            let hwmm = hw * self.mm_per_deg();
            if max_x < self.mx0 - hwmm || min_x > self.mx1 + hwmm || max_y < self.my0 - hwmm || min_y > self.my1 + hwmm {
                continue;
            }
            let w0 = (2.2 + 1.6 * size as f64) * self.su;
            let rows = ((2.0 * hwmm / (w0 * 1.05)).round() as i64).clamp(1, 3);
            let cum = lengths(&pts);
            let len = cum[cum.len() - 1];
            for r in 0..rows {
                // The rows are shifted against each other, so no combs appear.
                let mut s = w0 * 0.35 * r as f64;
                while s <= len {
                    let (x, y, a) = along(&pts, &cum, s);
                    let off = if rows == 1 {
                        self.between(-0.25, 0.25) * hwmm
                    } else {
                        (-1.0 + 2.0 * (r as f64 + 0.5) / rows as f64) * hwmm + self.between(-0.25, 0.25) * w0
                    };
                    let px = x - a.sin() * off;
                    let py = y + a.cos() * off;
                    let edge = rows > 1 && (r == 0 || r == rows - 1);
                    let wm = w0 * self.between(0.72, 1.18) * if edge { 0.78 } else { 1.0 };
                    if self.in_map(px, py, -wm) && self.rect_free(px - wm * 0.45, py - wm * 0.62, px + wm * 0.45, py + 0.3, mask) {
                        items.push((px, py, wm));
                    }
                    s += w0 * self.between(0.62, 0.9);
                }
            }
            if !name.is_empty() {
                names.push((name, pts, hwmm + w0 * 0.4));
            }
        }
        // Those further back first.
        items.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (x, y, w) in items {
            self.molehill(x, y, w);
            self.mark_rect(x - w * 0.45, y - w * 0.6, x + w * 0.45, y + 0.2, G_MOUNT);
        }
        for (name, pts, below) in names {
            self.path_name(name, &pts, Face::Italic, self.fs * 1.05, 0.25, below);
        }
    }

    /// A mountain as a "molehill": an outline with a peak, hatching on the eastern side.
    fn molehill(&mut self, x: f64, y: f64, w: f64) {
        let lw = 0.14 * self.su;
        let paper = self.paper;
        let h = w * self.between(0.5, 0.78);
        let px = x + w * self.between(-0.1, 0.12);
        let py = y - h;
        let round = self.between(0.0, 0.12);
        let left = bezier((x - w / 2.0, y), (x - w * 0.3, y - h * 0.18), (px - w * (0.16 + round), py + h * 0.04), (px, py), 12);
        let right = bezier((px, py), (px + w * (0.12 + round), py + h * 0.08), (x + w * 0.32, y - h * 0.3), (x + w / 2.0, y), 12);
        let mut hill = left.clone();
        hill.extend(right.iter().copied());
        self.c.polygon(&hill, None, Some((paper, 1.0)));
        // The shaded side in the east: hatching parallel to the slope. TCPDF clips the
        // strokes to the hill; here they are cut to its outline, which keeps the drawing
        // free of hundreds of clipping paths.
        let dx = x + w / 2.0 - px;
        let dy = y - py;
        let step = (0.32 * self.su).max(0.28);
        let count = (w * 0.42 / step).floor().min(14.0) as i64;
        for k in 1..=count {
            let o = k as f64 * step;
            let a = (px - o * 0.95, py + o * 0.25);
            let f = 1.0 - k as f64 / (count as f64 + 2.0);
            let b = (a.0 + dx * f, a.1 + dy * f);
            let width = lw * (0.8 - 0.4 * k as f64 / count as f64);
            let color = mix(INK, paper, 0.1 + 0.3 * k as f64 / count as f64);
            for (p, q) in inside_shape(a, b, &hill) {
                self.line_in(&[p, q], width, color);
            }
        }
        self.line(&left, lw);
        self.line(&right, lw * 1.5);
        self.line(&[(x - w * 0.62, y + 0.1), (x - w * 0.42, y + 0.1)], lw * 0.6);
    }

    pub(super) fn draw_forests(&mut self) {
        let t = 1.9 * self.su;
        let mask = G_WATER | G_TOWN | G_LABEL | G_CART | G_MOUNT;
        let mut trees: Vec<(f64, f64, f64, bool)> = Vec::new();
        for &(_, c, r, density) in geo::FORESTS {
            let (x, y) = self.proj(c.0, c.1);
            let rx = r.0 * self.mm_per_deg() * c.1.to_radians().cos();
            let ry = r.1 * self.mm_per_deg();
            if x + rx < self.mx0 || x - rx > self.mx1 || y + ry < self.my0 || y - ry > self.my1 {
                continue;
            }
            let count = (density * PI * rx * ry / (t * t * 1.6)).min(900.0) as i64;
            for _ in 0..count {
                let a = self.between(0.0, 2.0 * PI);
                let d = self.rnd().sqrt();
                let tx = x + a.cos() * rx * d;
                let ty = y + a.sin() * ry * d;
                if self.in_map(tx, ty, 1.0) && self.rect_free(tx - t * 0.45, ty - t * 1.2, tx + t * 0.45, ty + 0.2, mask) {
                    let size = t * self.between(0.8, 1.15);
                    let conifer = self.rnd() < 0.35;
                    trees.push((tx, ty, size, conifer));
                    self.mark_rect(tx - t * 0.35, ty - t * 1.0, tx + t * 0.35, ty, G_MOUNT);
                }
            }
        }
        // Small groves scattered over the land
        let area = (self.mx1 - self.mx0) * (self.my1 - self.my0);
        let groves = (area / (2600.0 * self.u)).round() as i64;
        for _ in 0..groves {
            let gx = self.between(self.mx0 + 5.0, self.mx1 - 5.0);
            let gy = self.between(self.my0 + 5.0, self.my1 - 5.0);
            if !self.rect_free(gx - 3.0 * t, gy - 3.0 * t, gx + 3.0 * t, gy + t, mask | G_SEA) {
                continue;
            }
            let n = self.between(2.0, 7.0).round() as i64;
            for _ in 0..n {
                let tx = gx + self.between(-2.2, 2.2) * t;
                let ty = gy + self.between(-1.2, 1.2) * t;
                if self.rect_free(tx - t * 0.45, ty - t * 1.2, tx + t * 0.45, ty + 0.2, mask) {
                    let size = t * self.between(0.75, 1.1);
                    let conifer = self.rnd() < 0.3;
                    trees.push((tx, ty, size, conifer));
                    self.mark_rect(tx - t * 0.35, ty - t * 1.0, tx + t * 0.35, ty, G_MOUNT);
                }
            }
        }
        trees.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (x, y, s, conifer) in trees {
            if conifer {
                self.conifer(x, y, s);
            } else {
                self.tree(x, y, s);
            }
        }
    }

    fn tree(&mut self, x: f64, y: f64, s: f64) {
        let lw = 0.13 * self.su;
        self.line(&[(x, y), (x + s * 0.03, y - s * 0.45)], lw * 1.3);
        let cx = x + s * 0.02;
        let cy = y - s * 0.78;
        let r = s * 0.42;
        let mut pts: Vec<Pt> = Vec::new();
        let k = self.between(7.0, 10.0).round() as i64;
        for i in 0..k {
            let a0 = 2.0 * PI * i as f64 / k as f64;
            let a1 = 2.0 * PI * (i + 1) as f64 / k as f64;
            let am = (a0 + a1) / 2.0;
            let ro = r * self.between(1.05, 1.25);
            pts.extend(bezier(
                (cx + a0.cos() * r, cy + a0.sin() * r * 0.9),
                (cx + (am - 0.2).cos() * ro, cy + (am - 0.2).sin() * ro * 0.9),
                (cx + (am + 0.2).cos() * ro, cy + (am + 0.2).sin() * ro * 0.9),
                (cx + a1.cos() * r, cy + a1.sin() * r * 0.9),
                4,
            ));
        }
        self.shape(&pts, lw);
        for _ in 0..3 {
            let a = self.between(-0.2, 1.4);
            let q = (cx + a.cos() * r * 0.55, cy + a.sin() * r * 0.5);
            self.line(&[q, (q.0 - r * 0.25, q.1 + r * 0.12)], lw * 0.7);
        }
    }

    fn conifer(&mut self, x: f64, y: f64, s: f64) {
        let lw = 0.13 * self.su;
        self.line(&[(x, y), (x, y - s * 0.25)], lw * 1.3);
        let mut right: Vec<Pt> = vec![(x, y - s * 1.25)];
        for (t, wd) in [(0.5, 0.2), (0.75, 0.3), (1.0, 0.38)] {
            right.push((x + s * wd, y - s * (0.25 + (1.0 - t) * 0.9)));
            right.push((x + s * wd * 0.45, y - s * (0.25 + (1.0 - t) * 0.9) - s * 0.06));
        }
        let mut pts = right.clone();
        pts.push((x, y - s * 0.22));
        pts.extend(right[1..].iter().rev().map(|p| (2.0 * x - p.0, p.1)));
        self.shape(&pts, lw);
        self.line(&[(x + s * 0.05, y - s * 1.05), (x + s * 0.12, y - s * 0.35)], lw * 0.7);
    }

    // ------------------------------------------------------------------
    // Rivers
    // ------------------------------------------------------------------

    pub(super) fn draw_rivers(&mut self) {
        let su = self.su;
        let tint = self.tint();
        let mut list = self.rivers.clone();
        // Small rivers first, the great streams on top.
        list.sort_by(|a, b| b.1.cmp(&a.1));
        let ink = mix(INK, self.paper, 0.12);
        for (_, cls, pts) in &list {
            if *cls == 1 {
                let b = 0.8 * su;
                self.line_in(pts, b + 0.3 * su, ink);
                self.line_in(pts, b, tint);
                self.wavelets(pts, b);
            } else if *cls == 2 {
                self.line_in(pts, 0.3 * su, ink);
            } else {
                self.line_in(pts, 0.19 * su, ink);
            }
        }
        // Fish in wide streams
        if 0.8 * su >= 1.4 {
            for (_, cls, pts) in &list {
                if *cls != 1 {
                    continue;
                }
                let cum = lengths(pts);
                let len = cum[cum.len() - 1];
                let mut s = self.between(40.0, 120.0) * su;
                while s < len - 20.0 {
                    let (x, y, a) = along(pts, &cum, s);
                    if self.in_map(x, y, 5.0) && self.rect_free(x - 3.0, y - 3.0, x + 3.0, y + 3.0, G_TOWN | G_LABEL | G_CART) {
                        self.c.rotate(a.to_degrees(), x, y);
                        self.fish(x, y, 0.8 * su * 2.4, 1.0);
                        self.c.end();
                    }
                    s += self.between(160.0, 260.0) * su;
                }
            }
        }
    }

    /// Small waves in a wide stream.
    fn wavelets(&mut self, pts: &[Pt], b: f64) {
        let cum = lengths(pts);
        let len = cum[cum.len() - 1];
        let step = 3.2 * self.su;
        let lw = 0.09 * self.su;
        let col = mix(self.tint(), INK, 0.7);
        let mut s = step * 0.5;
        while s < len {
            let (x, y, a) = along(pts, &cum, s);
            if self.in_map(x, y, -2.0) {
                let o = self.between(-0.22, 0.22) * b;
                let cx = x - a.sin() * o;
                let cy = y + a.cos() * o;
                let l = b * 0.55;
                let (ux, uy) = (a.cos(), a.sin());
                let (nx, ny) = (-uy, ux);
                let w = b * 0.12;
                self.line_in(
                    &bezier((cx - ux * l, cy - uy * l), (cx - ux * l * 0.5 + nx * w, cy - uy * l * 0.5 + ny * w), (cx + ux * l * 0.5 - nx * w, cy + uy * l * 0.5 - ny * w), (cx + ux * l, cy + uy * l), 6),
                    lw,
                    col,
                );
            }
            s += step * self.between(0.8, 1.25);
        }
    }

    pub(super) fn river_names(&mut self) {
        let km_per_mm = 111.0 / self.mm_per_deg();
        // The longest piece of every river, in the order the rivers turn up.
        let mut by_name: Vec<(&'static str, u8, Vec<Pt>, f64)> = Vec::new();
        for (name, cls, pts) in &self.rivers {
            if name.is_empty() || (*cls == 3 && km_per_mm > 1.0) {
                continue;
            }
            let cum = lengths(pts);
            let len = cum[cum.len() - 1];
            match by_name.iter_mut().find(|e| e.0 == *name) {
                Some(e) => {
                    if e.3 < len {
                        *e = (name, *cls, pts.clone(), len);
                    }
                }
                None => by_name.push((name, *cls, pts.clone(), len)),
            }
        }
        for (name, cls, pts, _) in by_name {
            let size = self.fs * match cls {
                1 => 1.25,
                2 => 1.0,
                _ => 0.86,
            };
            let lift = (if cls == 1 { 0.8 * self.su } else { 0.3 * self.su }) * 0.5 + 0.5;
            self.path_name(name, &pts, Face::Italic, size, 0.18, lift);
        }
    }

    /// A name along a line at a calm, free spot (in the middle if possible).
    fn path_name(&mut self, name: &str, pts: &[Pt], face: Face, size: f64, spacing: f64, lift: f64) {
        // Only the visible part counts.
        let mut vis: Vec<Pt> = Vec::new();
        for p in pts {
            if self.in_map(p.0, p.1, 4.0) {
                vis.push(*p);
            } else if vis.len() > 1 {
                break;
            } else {
                vis.clear();
            }
        }
        if vis.len() < 2 {
            return;
        }
        let space = spacing * size * 0.3528;
        let tw = text_w(name, face, size, space);
        let cum = lengths(&vis);
        let len = cum[cum.len() - 1];
        if len < tw * 1.15 {
            return;
        }
        let th = size * 0.3528;
        let mask = G_TOWN | G_LABEL | G_CART;
        let mut best: Option<f64> = None;
        let mut cost = f64::INFINITY;
        let mut s = 0.0;
        while s + tw <= len {
            let (x0, y0, _) = along(&vis, &cum, s);
            let (x1, y1, _) = along(&vis, &cum, s + tw);
            let chord = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
            if chord >= tw * 0.95 {
                let mut ok = true;
                let mut q = 0.0;
                while q <= tw && ok {
                    let (x, y, a) = along(&vis, &cum, s + q);
                    let d = lift + th * 0.4;
                    let (mx, my) = (x + a.sin() * d, y - a.cos() * d);
                    let (fx, fy) = (x - a.sin() * d, y + a.cos() * d);
                    if !self.rect_free(mx - 0.6, my - 0.6, mx + 0.6, my + 0.6, mask) || !self.rect_free(fx - 0.6, fy - 0.6, fx + 0.6, fy + 0.6, mask) {
                        ok = false;
                    }
                    q += 1.5;
                }
                if ok {
                    let c = ((s + tw / 2.0) - len / 2.0).abs() / len + (1.0 - chord / tw) * 3.0;
                    if c < cost {
                        cost = c;
                        best = Some(s);
                    }
                }
            }
            s += (tw * 0.1).max(1.5);
        }
        let Some(best) = best else { return };
        let mut seg: Vec<Pt> = Vec::new();
        let mut q = 0.0;
        while q <= tw + 0.01 {
            let (x, y, _) = along(&vis, &cum, best + q);
            seg.push((x, y));
            q += (tw / 40.0).max(0.5);
        }
        // Smoothed, so the letters do not run apart at bends.
        // Over the length of a letter, so that several share a bend, and over the distance
        // to the ridge or river, or the line would fold on the inner side of a sharp bend.
        let reach = (tw / name.chars().count() as f64).max(lift) / (tw / 40.0).max(0.5);
        let passes = ((2.0 * reach * reach) as usize).clamp(4, 400);
        let mut seg = smooth(seg, passes);
        // Readable from left to right
        if seg[seg.len() - 1].0 < seg[0].0 {
            seg.reverse();
        }
        // The letters are spaced on the line they stand on, not on the ridge or river below
        // it: on the outer side of a bend that line is longer, on the inner side shorter.
        let base = smooth(offset(&seg, &vec![lift; seg.len()]), passes);
        let (base, start) = line_for_text(base, tw);
        self.text_on_path(name, face, size, space, &base, start, INK, 0.0);
        for p in &seg {
            self.mark_disc(p.0, p.1, lift + th, G_LABEL);
        }
    }

    // ------------------------------------------------------------------
    // Towns and the places of the ancestors
    // ------------------------------------------------------------------

    pub(super) fn draw_towns(&mut self) {
        let paper = self.paper;
        for t in self.towns.clone() {
            self.town_icon(t.x, t.y, t.s, t.rank, t.name);
            self.c.circle(t.x, t.y, 0.42 * self.su, Some((0.16 * self.su, INK)), Some((paper, 1.0)));
            let l = &t.label;
            self.put(&l.text, l.face, l.size, l.x, l.y, 'L', INK, l.space);
        }
    }

    /// A delicate tint of the lines around their places, as if coloured by hand.
    pub(super) fn draw_washes(&mut self) {
        let su = self.su;
        for key in 0..self.places.len() {
            if self.off(key) {
                continue;
            }
            let (x, y) = (self.places[key].x, self.places[key].y);
            for (line, c) in self.places[key].lines.clone() {
                let col = mix(line_color(line), self.paper, 0.35);
                let r = (5.0 + 2.6 * (c as f64).sqrt()).min(20.0) * su;
                self.c.circle_multiply(x, y, r, col, 0.07);
                self.c.circle_multiply(x, y, r * 0.6, col, 0.07);
            }
        }
    }

    /// The places of the family: a little view (for named places, as large as the town is
    /// important) and a dot whose area follows the number of ancestors, divided by the
    /// lines of the grandparents.
    pub(super) fn draw_places(&mut self) {
        let mut keys: Vec<usize> = (0..self.places.len()).filter(|&k| !self.off(k)).collect();
        keys.sort_by(|a, b| self.places[*b].count.cmp(&self.places[*a].count));
        for &key in &keys {
            if self.names[key].is_some() {
                let p = self.places[key].clone();
                self.town_icon(p.x, p.y - p.r + 0.55 * self.su, p.s, if p.rank == 0 { 3 } else { p.rank }, &p.name);
            }
        }
        for &key in &keys {
            let p = self.places[key].clone();
            self.pie(&p);
        }
        for &key in &keys {
            if let Some(l) = self.names[key].clone() {
                self.put(&l.text, l.face, l.size, l.x, l.y, 'L', INK, l.space);
            }
        }
    }

    fn pie(&mut self, p: &Place) {
        let r = p.r;
        let total: u32 = p.lines.iter().map(|l| l.1).sum();
        let lw = 0.16 * self.su;
        let paper = self.paper;
        self.c.circle(p.x, p.y, r, None, Some((paper, 1.0)));
        if total == 0 {
            return;
        }
        // Lines 4 to 7 in their order, line 0 (the person and the parents) last.
        let mut lines = p.lines.clone();
        lines.sort_by_key(|l| if l.0 == 0 { u8::MAX } else { l.0 });
        if lines.len() == 1 {
            self.c.circle(p.x, p.y, r, None, Some((line_color(lines[0].0), 1.0)));
        } else {
            // From the top, clockwise.
            let mut a = 90.0;
            for (line, c) in lines {
                let d = 360.0 * c as f64 / total as f64;
                self.c.pie(p.x, p.y, r, a - d, a, line_color(line));
                a -= d;
            }
        }
        self.c.circle(p.x, p.y, r, Some((lw, INK)), None);
    }

    /// A little view of a town made of church, castle, palace, tower, ruin and houses, always
    /// the same for a place (derived from its name).
    pub(super) fn town_icon(&mut self, x: f64, y: f64, s: f64, rank: u8, name: &str) {
        let mut state = (crc32(name) & 0x7fff_ffff) as i64;
        let mut r = move || -> f64 {
            state = (state * 1103515245 + 12345) & 0x7fff_ffff;
            state as f64 / 0x7fff_ffff as f64
        };
        const RANK1: &[&[&str]] = &[
            &["house", "cathedral", "house", "castle", "house"],
            &["tower", "house", "church", "house", "palace"],
            &["house", "castle", "house", "cathedral", "tower"],
            &["palace", "house", "church", "house", "tower"],
        ];
        const RANK2: &[&[&str]] = &[
            &["house", "church", "house"],
            &["castle", "house", "church"],
            &["house", "church", "house", "tower"],
            &["palace", "house", "church"],
            &["house", "house", "church"],
            &["church", "house", "castle"],
        ];
        const RANK3: &[&[&str]] = &[
            &["church", "house"],
            &["house", "church"],
            &["castle", "house"],
            &["ruin", "house"],
            &["house", "church", "house"],
            &["church", "house", "house"],
            &["house", "church"],
            &["tower", "house"],
        ];
        let options = match rank {
            1 => RANK1,
            2 => RANK2,
            _ => RANK3,
        };
        let parts = options[(r() * options.len() as f64).floor() as usize % options.len()];
        let width = |part: &str| match part {
            "church" => 1.5,
            "cathedral" => 1.9,
            "castle" => 1.6,
            "palace" => 1.9,
            "tower" => 0.65,
            "ruin" => 1.2,
            _ => 1.0,
        };
        let height = |part: &str| match part {
            "church" => 0.95,
            "cathedral" => 1.05,
            "castle" => 0.78,
            "palace" => 0.62,
            "tower" => 0.9,
            "ruin" => 0.62,
            "mill" => 0.72,
            _ => 0.42,
        };
        let sum: f64 = parts.iter().map(|part| width(part) * 0.86).sum();
        let scale = s / sum;
        let base = y - 0.55 * self.su;
        let mut cur = x - s / 2.0;
        let mut items: Vec<(&str, f64, f64, f64)> = Vec::new();
        for part in parts {
            let w = width(part) * scale;
            let h = height(part) * s * (0.9 + 0.2 * r());
            items.push((part, cur, w, h));
            cur += w * 0.86;
        }
        // Tall buildings at the back, houses in front
        items.sort_by(|a, b| b.3.total_cmp(&a.3));
        for (part, x0, w, h) in items {
            let front = if part == "house" { 0.25 * self.su } else { 0.0 };
            self.building(part, x0, w, base + front, h, &mut r);
        }
        let lw = 0.13 * self.su;
        self.line(&[(x - s * 0.55, base + 0.35 * self.su), (x + s * 0.55, base + 0.35 * self.su)], lw);
        for k in 0..4 {
            let sx = x + s * (0.1 + k as f64 * 0.12);
            self.line(&[(sx, base + 0.65 * self.su), (sx + s * 0.08, base + 0.65 * self.su)], lw * 0.6);
        }
    }

    fn building(&mut self, part: &str, x0: f64, w: f64, base: f64, h: f64, r: &mut dyn FnMut() -> f64) {
        let lw = 0.12 * self.su;
        match part {
            "house" => {
                let bh = h * 0.55;
                self.shape(&[(x0, base), (x0, base - bh), (x0 + w, base - bh), (x0 + w, base)], lw);
                self.shape(&[(x0 - w * 0.06, base - bh), (x0 + w * 0.5, base - h), (x0 + w * 1.06, base - bh)], lw);
                for k in 1..=3 {
                    let t = k as f64 / 4.0;
                    self.line(&[(x0 + w * 0.5 + w * 0.5 * t, base - h + (h - bh) * t), (x0 + w * 0.5 + w * 0.2 * t, base - bh)], lw * 0.6);
                }
                self.line(&[(x0 + w * 0.4, base), (x0 + w * 0.4, base - bh * 0.45), (x0 + w * 0.58, base - bh * 0.45), (x0 + w * 0.58, base)], lw * 0.7);
                if r() < 0.4 {
                    self.shape(&[(x0 + w * 0.72, base - bh - (h - bh) * 0.45), (x0 + w * 0.72, base - h * 0.92), (x0 + w * 0.82, base - h * 0.92), (x0 + w * 0.82, base - bh - (h - bh) * 0.25)], lw * 0.8);
                }
            }
            "church" => {
                let tw = w * 0.34;
                let nh = h * 0.42;
                // Nave
                self.shape(&[(x0 + tw * 0.8, base), (x0 + tw * 0.8, base - nh), (x0 + w, base - nh), (x0 + w, base)], lw);
                self.shape(&[(x0 + tw * 0.8, base - nh), (x0 + tw * 0.8, base - h * 0.62), (x0 + w * 0.98, base - h * 0.6), (x0 + w * 1.04, base - nh)], lw);
                self.line(&[(x0 + w * 0.62, base - nh * 0.3), (x0 + w * 0.62, base - nh * 0.7)], lw * 0.8);
                self.line(&[(x0 + w * 0.82, base - nh * 0.3), (x0 + w * 0.82, base - nh * 0.7)], lw * 0.8);
                // Tower
                let style = if r() < 0.45 {
                    "onion"
                } else if r() < 0.6 {
                    "spire"
                } else {
                    "dome"
                };
                self.tower(x0, tw, base, h * 0.68, h, style);
            }
            "cathedral" => {
                let tw = w * 0.22;
                self.shape(&[(x0 + tw, base), (x0 + tw, base - h * 0.5), (x0 + w - tw, base - h * 0.5), (x0 + w - tw, base)], lw);
                self.shape(&[(x0 + tw, base - h * 0.5), (x0 + w / 2.0, base - h * 0.74), (x0 + w - tw, base - h * 0.5)], lw);
                self.c.circle(x0 + w / 2.0, base - h * 0.33, w * 0.08, Some((lw * 0.8, INK)), None);
                let style = if r() < 0.5 { "spire" } else { "onion" };
                self.tower(x0, tw, base, h * 0.7, h, style);
                self.tower(x0 + w - tw, tw, base, h * 0.7, h, style);
            }
            "castle" => {
                let wh = h * 0.42;
                self.shape(&[(x0, base), (x0, base - wh), (x0 + w, base - wh), (x0 + w, base)], lw);
                self.battlement(x0, w, base - wh, wh * 0.18);
                self.line(&bezier((x0 + w * 0.35, base), (x0 + w * 0.35, base - wh * 0.6), (x0 + w * 0.5, base - wh * 0.6), (x0 + w * 0.5, base), 6), lw * 0.8);
                let kx = x0 + w * 0.58;
                let kw = w * 0.3;
                self.shape(&[(kx, base - wh), (kx, base - h * 0.82), (kx + kw, base - h * 0.82), (kx + kw, base - wh)], lw);
                if r() < 0.5 {
                    self.battlement(kx, kw, base - h * 0.82, h * 0.08);
                    self.line(&[(kx + kw / 2.0, base - h * 0.9), (kx + kw / 2.0, base - h * 1.12)], lw * 0.8);
                    self.shape_in(&[(kx + kw / 2.0, base - h * 1.12), (kx + kw / 2.0 + w * 0.2, base - h * 1.07), (kx + kw / 2.0, base - h * 1.02)], lw * 0.6, RED);
                } else {
                    self.shape(&[(kx - kw * 0.1, base - h * 0.82), (kx + kw / 2.0, base - h * 1.1), (kx + kw * 1.1, base - h * 0.82)], lw);
                }
                self.line(&[(kx + kw * 0.5, base - h * 0.6), (kx + kw * 0.5, base - h * 0.7)], lw);
            }
            "palace" => {
                let bh = h * 0.62;
                self.shape(&[(x0, base), (x0, base - bh), (x0 + w, base - bh), (x0 + w, base)], lw);
                self.shape(&[(x0 - w * 0.03, base - bh), (x0 + w * 0.1, base - h * 0.85), (x0 + w * 0.9, base - h * 0.85), (x0 + w * 1.03, base - bh)], lw);
                self.shape(&[(x0 + w * 0.38, base - h * 0.85), (x0 + w * 0.5, base - h * 1.05), (x0 + w * 0.62, base - h * 0.85)], lw);
                for k in 1..=5 {
                    let wx = x0 + w * k as f64 / 6.0;
                    self.line(&[(wx, base - bh * 0.3), (wx, base - bh * 0.5)], lw * 0.8);
                    self.line(&[(wx, base - bh * 0.68), (wx, base - bh * 0.86)], lw * 0.8);
                }
            }
            "tower" => {
                let style = if r() < 0.5 { "spire" } else { "cone" };
                self.tower(x0 + w * 0.15, w * 0.7, base, h * 0.72, h, style);
            }
            "ruin" => {
                let wh = h * 0.6;
                let poly = [
                    (x0, base),
                    (x0, base - wh * 0.7),
                    (x0 + w * 0.1, base - wh * 0.55),
                    (x0 + w * 0.18, base - wh * 0.9),
                    (x0 + w * 0.3, base - wh),
                    (x0 + w * 0.36, base - wh * 0.8),
                    (x0 + w * 0.42, base - wh * 0.86),
                    (x0 + w * 0.44, base - wh * 0.4),
                    (x0 + w * 0.7, base - wh * 0.45),
                    (x0 + w * 0.8, base - wh * 0.3),
                    (x0 + w, base - wh * 0.32),
                    (x0 + w, base),
                ];
                self.shape(&poly, lw);
                self.line(&bezier((x0 + w * 0.12, base), (x0 + w * 0.12, base - wh * 0.4), (x0 + w * 0.3, base - wh * 0.4), (x0 + w * 0.3, base), 6), lw * 0.8);
                for k in 0..3 {
                    let k = k as f64;
                    self.line(&[(x0 + w * (0.55 + k * 0.12), base - wh * 0.05), (x0 + w * (0.5 + k * 0.12), base - wh * 0.25)], lw * 0.6);
                }
            }
            "mill" => {
                let cx = x0 + w / 2.0;
                self.shape(&[(x0 + w * 0.25, base), (x0 + w * 0.33, base - h * 0.55), (x0 + w * 0.67, base - h * 0.55), (x0 + w * 0.75, base)], lw);
                self.shape(&[(x0 + w * 0.3, base - h * 0.55), (cx, base - h * 0.72), (x0 + w * 0.7, base - h * 0.55)], lw);
                let hub = (cx, base - h * 0.6);
                for a in [0.6f64, 2.17, 3.74, 5.31] {
                    let tip = (hub.0 + a.cos() * w * 0.62, hub.1 + a.sin() * w * 0.62);
                    let nx = -a.sin() * w * 0.08;
                    let ny = a.cos() * w * 0.08;
                    self.line(&[hub, tip], lw);
                    self.shape(&[(hub.0 + a.cos() * w * 0.2, hub.1 + a.sin() * w * 0.2), tip, (tip.0 + nx, tip.1 + ny), (hub.0 + a.cos() * w * 0.2 + nx, hub.1 + a.sin() * w * 0.2 + ny)], lw * 0.7);
                }
            }
            _ => {}
        }
    }

    /// A tower with its roof: spire, onion, dome with lantern or cone; a cross or a knob.
    fn tower(&mut self, x0: f64, w: f64, base: f64, body_h: f64, h: f64, style: &str) {
        let lw = 0.12 * self.su;
        self.shape(&[(x0, base), (x0, base - body_h), (x0 + w, base - body_h), (x0 + w, base)], lw);
        let cx = x0 + w / 2.0;
        let top = base - body_h;
        let roof = h - body_h;
        self.line(&[(cx, top + body_h * 0.2), (cx, top + body_h * 0.32)], lw * 1.2);
        match style {
            "onion" => {
                let mut bulb = bezier((x0 - w * 0.05, top), (x0 - w * 0.25, top - roof * 0.35), (cx - w * 0.05, top - roof * 0.5), (cx, top - roof * 0.72), 8);
                bulb.extend(bezier((cx, top - roof * 0.72), (cx + w * 0.05, top - roof * 0.5), (x0 + w * 1.25, top - roof * 0.35), (x0 + w * 1.05, top), 8));
                self.shape(&bulb, lw);
                self.line(&[(cx + w * 0.2, top - roof * 0.08), (cx + w * 0.32, top - roof * 0.3)], lw * 0.6);
                self.line(&[(cx, top - roof * 0.72), (cx, top - roof)], lw);
            }
            "dome" => {
                self.shape(&bezier((x0, top), (x0, top - roof * 0.6), (x0 + w, top - roof * 0.6), (x0 + w, top), 10), lw);
                self.shape(&[(cx - w * 0.12, top - roof * 0.45), (cx - w * 0.12, top - roof * 0.72), (cx + w * 0.12, top - roof * 0.72), (cx + w * 0.12, top - roof * 0.45)], lw * 0.8);
                self.line(&[(cx, top - roof * 0.72), (cx, top - roof)], lw);
            }
            "cone" => {
                self.shape(&[(x0 - w * 0.12, top), (cx, top - roof * 0.9), (x0 + w * 1.12, top)], lw);
                self.line(&[(cx, top - roof * 0.9), (cx, top - roof)], lw);
                return;
            }
            _ => {
                self.shape(&[(x0 - w * 0.04, top), (cx, top - roof * 0.92), (x0 + w * 1.04, top)], lw);
                self.line(&[(cx + w * 0.12, top - roof * 0.2), (cx + w * 0.05, top - roof * 0.7)], lw * 0.6);
                self.line(&[(cx, top - roof * 0.92), (cx, top - roof * 1.08)], lw);
            }
        }
        // Cross
        let ty = top - roof * if style == "onion" || style == "dome" { 1.0 } else { 1.08 };
        self.line(&[(cx - w * 0.12, ty + w * 0.1), (cx + w * 0.12, ty + w * 0.1)], lw * 0.8);
    }

    fn battlement(&mut self, x0: f64, w: f64, top: f64, mh: f64) {
        let n = ((w / (mh * 1.4).max(0.3)).round() as i64).max(3);
        let mut k = 0;
        while k < n {
            let a = x0 + w * k as f64 / n as f64;
            let b = x0 + w * (k + 1).min(n) as f64 / n as f64;
            self.shape(&[(a, top), (a, top - mh), (b, top - mh), (b, top)], 0.1 * self.su);
            k += 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hatching_stays_inside_the_hill() {
        let hill = [(0.0, 0.0), (5.0, -6.0), (10.0, 0.0)];
        let parts = inside_shape((-5.0, -2.0), (15.0, -2.0), &hill);
        assert_eq!(parts.len(), 1);
        let (p, q) = parts[0];
        assert!((p.0 - 10.0 / 6.0).abs() < 1e-9 && (q.0 - (10.0 - 10.0 / 6.0)).abs() < 1e-9, "{p:?} {q:?}");
        assert!(inside_shape((-5.0, 2.0), (15.0, 2.0), &hill).is_empty());
        // A line that is inside from the start stays whole.
        assert_eq!(inside_shape((4.0, -1.0), (6.0, -1.0), &hill), vec![((4.0, -1.0), (6.0, -1.0))]);
    }
}
