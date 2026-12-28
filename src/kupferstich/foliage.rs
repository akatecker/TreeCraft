//! Leaves, tendrils, berries, acorns and buds; the twigs that grow into free areas; the faint
//! foliage in the background; the small birds; the laurel beside the title.

use std::f64::consts::PI;

use super::canvas::{INK, P, Rgb};
use super::engraving::{Engraver, bezier, joined, normals, offset, reversed, slice};

/// The shape of a leaf; `Any` lets the random numbers choose.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Leaf {
    Any,
    Lance,
    Oval,
    Serrate,
    Oak,
    Curl,
}

impl Engraver {
    /// Leaves, tendrils, berries and acorns along a branch.
    pub(super) fn foliage_along(&mut self, kid: usize) {
        let pts = self.paths[kid].clone();
        let n = pts.len();
        let norm = normals(&pts);
        let mut len = 0.0;
        let mut acc = vec![0.0];
        for i in 1..n {
            len += ((pts[i][0] - pts[i - 1][0]).powi(2) + (pts[i][1] - pts[i - 1][1]).powi(2)).sqrt();
            acc.push(len);
        }
        let size = (0.8f64).max(self.s);
        let step_len = 12.0 * size;
        let mut side = self.coin();
        let mut d = len * self.between(0.14, 0.22);
        while d < len * 0.88 {
            self.foliage_at(kid, &pts, &norm, &acc, d, size, &mut side);
            d += step_len * self.between(0.65, 1.35);
        }
    }

    /// What grows at one place of a branch (one turn of the loop in `foliage_along`).
    #[allow(clippy::too_many_arguments)]
    fn foliage_at(&mut self, kid: usize, pts: &[P], norm: &[P], acc: &[f64], d: f64, size: f64, side: &mut f64) {
        let n = pts.len();
        let mut i = 0;
        while i < n - 1 && acc[i] < d {
            i += 1;
        }
        let t = i as f64 / (n as f64 - 1.0);
        let width = self.thickness(kid) * (1.06 - 0.5 * t) / 2.0;
        let base = [pts[i][0] + norm[i][0] * width * *side, pts[i][1] + norm[i][1] * width * *side];
        if self.covered(base[0], base[1], 2.0) {
            *side = -*side;
            return;
        }
        let next = pts[(i + 1).min(n - 1)];
        let prev = pts[i.saturating_sub(1)];
        let ang = (next[1] - prev[1]).atan2(next[0] - prev[0]) - *side * self.between(30.0, 68.0).to_radians();
        let r = self.rnd();
        if r < 0.2 {
            let length = self.between(8.0, 16.0) * size;
            let turn = if self.rnd() < 0.75 { *side } else { -*side };
            self.tendril(base, ang, length, turn);
        } else if r < 0.3 {
            // Two or three leaves on one stalk.
            let spread = self.between(0.35, 0.6);
            let length = self.between(8.0, 12.0) * size;
            self.leaf(base, ang - spread, length, *side, Leaf::Any);
            let length = self.between(10.0, 15.0) * size;
            self.leaf(base, ang, length, *side, Leaf::Any);
            if self.rnd() < 0.6 {
                let length = self.between(8.0, 12.0) * size;
                self.leaf(base, ang + spread, length, -*side, Leaf::Any);
            }
        } else if r < 0.36 {
            self.berries(base, ang, size);
        } else if r < 0.39 {
            self.acorn(base, ang, size);
        } else if r < 0.41 {
            // A small blot of the engraver's ink.
            let x = base[0] + self.between(-3.0, 3.0);
            let y = base[1] + self.between(-3.0, 3.0);
            let radius = self.between(0.12, 0.28);
            self.c.circle(x, y, radius, Some(INK), None);
            let length = self.between(9.0, 14.0) * size;
            self.leaf(base, ang, length, *side, Leaf::Any);
        } else {
            let length = self.between(9.0, 16.0) * size;
            self.leaf(base, ang, length, *side, Leaf::Any);
        }
        *side = if self.rnd() < 0.85 { -*side } else { *side };
    }

    /// Twigs with leaves around the outer cartouches (the rim of the crown).
    pub(super) fn crown_sprays(&mut self, node: usize) {
        let (nx, ny, nh, ntheta) = (self.nodes[node].x, self.nodes[node].y, self.nodes[node].h, self.nodes[node].theta);
        let count = if self.rnd() < 0.3 { 3 } else { 2 };
        for k in 0..count {
            let da = if count == 2 {
                if k == 0 { -0.55 } else { 0.55 }
            } else {
                -0.7 + 0.7 * k as f64
            };
            let theta = ntheta + da + self.between(-0.15, 0.15);
            let ux = theta.sin();
            let uy = -theta.cos();
            let len = self.between(14.0, 24.0) * self.s;
            let start = [nx + ntheta.sin() * nh * 0.35, ny - ntheta.cos() * nh * 0.45];
            let end = [start[0] + ux * len, start[1] + uy * len];
            if end[1] < self.title_bottom + 6.0 || end[0] < 28.0 || end[0] > self.w - 28.0 || end[1] > self.ground_top {
                continue;
            }
            let bend = self.between(-4.0, 4.0);
            let pts = bezier(start, [start[0] + ux * 6.0, start[1] + uy * 6.0], [end[0] - uy * bend, end[1] + ux * bend], end, 12);
            let width = self.between(0.38, 0.5);
            self.stroke(&pts, width);
            let mut side = self.coin();
            let size = (0.8f64).max(self.s);
            for i in [4usize, 7, 10] {
                // (int) round($f * 12) for $f = 0.35, 0.6, 0.85
                if self.rnd() < 0.15 {
                    continue;
                }
                let a = (pts[(i + 1).min(12)][1] - pts[i - 1][1]).atan2(pts[(i + 1).min(12)][0] - pts[i - 1][0]);
                let angle = a - side * self.between(0.6, 1.0);
                let length = self.between(7.0, 10.0) * size;
                self.leaf(pts[i], angle, length, side, Leaf::Any);
                side = -side;
            }
            let a = uy.atan2(ux);
            if self.rnd() < 0.2 {
                self.bud(end, a, size);
            } else {
                let length = self.between(8.0, 11.0) * size;
                self.leaf(end, a, length, 1.0, Leaf::Any);
            }
        }
    }

    /// A leaf in one of several shapes (lanceolate, oval, serrate, lobed, curled), with
    /// midrib, veins and varying shading.
    pub(super) fn leaf(&mut self, base: P, angle: f64, length: f64, side: f64, kind: Leaf) {
        let kind = if kind == Leaf::Any {
            let r = self.rnd();
            if r < 0.36 {
                Leaf::Lance
            } else if r < 0.58 {
                Leaf::Oval
            } else if r < 0.76 {
                Leaf::Serrate
            } else if r < 0.88 {
                Leaf::Oak
            } else {
                Leaf::Curl
            }
        } else {
            kind
        };
        let length = length * self.between(0.85, 1.15);
        let ratio = match kind {
            Leaf::Oval => (0.42, 0.52),
            Leaf::Serrate => (0.32, 0.4),
            Leaf::Oak => (0.4, 0.48),
            Leaf::Curl => (0.3, 0.38),
            _ => (0.28, 0.36),
        };
        let w = length * self.between(ratio.0, ratio.1) / 2.0;
        let bend = if kind == Leaf::Curl { self.between(0.35, 0.6) * self.coin() } else { self.between(-0.22, 0.22) };
        let ux = angle.cos();
        let uy = angle.sin();
        let nx = -uy;
        let ny = ux;
        let stalk = self.between(1.0, 2.4);
        let s0 = [base[0] + ux * stalk, base[1] + uy * stalk];
        let teeth = self.between(7.0, 11.0).round();
        let lobes = self.between(3.0, 4.0).round();
        let steps = 18usize;
        let mut axis = Vec::with_capacity(steps + 1);
        let mut left = Vec::with_capacity(steps + 1);
        let mut right = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let t = i as f64 / steps as f64;
            axis.push([s0[0] + ux * length * t + nx * bend * length * t * t, s0[1] + uy * length * t + ny * bend * length * t * t]);
            // sin(π) is a tiny positive number in floating point; the guard keeps the powers real.
            let hw = match kind {
                Leaf::Oval => w * (PI * t).sin().max(0.0).powf(0.6),
                Leaf::Serrate => w * (PI * t.powf(0.85)).sin() * (1.0 + 0.16 * (t * teeth).rem_euclid(1.0)),
                Leaf::Oak => w * (0.55 + 0.45 * (lobes * PI * t).sin().abs()) * (PI * t).sin().max(0.0).powf(0.5),
                _ => w * (PI * t.powf(0.85)).sin() * (1.0 - 0.15 * t),
            };
            left.push(hw);
            right.push(hw * if kind == Leaf::Curl { 0.55 } else { self.between(0.92, 1.08) });
        }
        let nm = normals(&axis);
        let mut edge_a = Vec::with_capacity(steps + 1);
        let mut edge_b = Vec::with_capacity(steps + 1);
        for (i, a) in axis.iter().enumerate() {
            let jit = self.between(-0.05, 0.05);
            edge_a.push([a[0] + nm[i][0] * (left[i] + jit), a[1] + nm[i][1] * (left[i] + jit)]);
            edge_b.push([a[0] - nm[i][0] * (right[i] - jit), a[1] - nm[i][1] * (right[i] - jit)]);
        }
        let outline = joined(&[&edge_a, &reversed(edge_b.clone())]);

        let width = self.between(0.22, 0.34);
        self.stroke(&[base, s0], width);
        let width = self.between(0.2, 0.3);
        self.fill_shape(&outline, width, None);
        // Shading: mostly one half, sometimes both finely, sometimes none (in the light).
        let mode = self.rnd();
        let half_a = joined(&[&edge_a, &reversed(axis.clone())]);
        let half_b = joined(&[&axis, &reversed(edge_b.clone())]);
        if mode < 0.6 {
            let a = angle + self.between(0.7, 1.1);
            let spacing = self.between(0.45, 0.7);
            self.hatch(if side > 0.0 { &half_a } else { &half_b }, a, spacing, 0.1, 0.0);
        } else if mode < 0.8 {
            let spacing = self.between(0.8, 1.1);
            self.hatch(&half_a, angle + 0.9, spacing, 0.09, 0.0);
            let spacing = self.between(0.5, 0.7);
            self.hatch(&half_b, angle - 0.9, spacing, 0.1, 0.0);
            self.hatch(if side > 0.0 { &half_a } else { &half_b }, angle - 0.4, 0.8, 0.08, 0.0);
        }
        if kind == Leaf::Curl {
            // The curled rim: a strong line along the narrow side.
            self.stroke(&slice(&edge_b, 2, steps - 3), 0.34);
        }
        let width = self.between(0.15, 0.22);
        self.stroke(&axis, width);
        // Side veins.
        let veins = self.between(3.0, 6.0).round() as usize;
        for k in 1..=veins {
            let i = (k as f64 * steps as f64 / (veins as f64 + 1.0)).round() as usize;
            let p = axis[i];
            let next = axis[(i + 1).min(steps)];
            let ta = (next[1] - axis[i - 1][1]).atan2(next[0] - axis[i - 1][0]);
            for s in [1.0, -1.0] {
                if kind == Leaf::Curl && s < 0.0 {
                    continue;
                }
                let va = ta + s * self.between(0.6, 0.9) * -1.0;
                let vl = (if s > 0.0 { right[i] } else { left[i] }) * 0.85;
                self.c.line(p, [p[0] + va.cos() * vl, p[1] + va.sin() * vl], 0.1, INK);
            }
        }
        // Rarely: a small hole eaten by a caterpillar.
        if self.rnd() < 0.05 {
            let i = (steps as f64 * self.between(0.4, 0.7)).round() as usize;
            self.c.ellipse(
                axis[i][0] + nm[i][0] * left[i] * 0.5,
                axis[i][1] + nm[i][1] * left[i] * 0.5,
                (0.3f64).max(left[i] * 0.22),
                (0.25f64).max(left[i] * 0.16),
                0.0,
                Some(self.paper),
                Some((0.12, INK)),
                1.0,
            );
        }
    }

    /// A tendril: a curled spiral, of different length and tightness, sometimes with a side tendril.
    fn tendril(&mut self, base: P, angle: f64, length: f64, side: f64) {
        let mut pts = vec![base];
        let mut x = base[0];
        let mut y = base[1];
        let mut a = angle;
        let steps = self.between(36.0, 54.0).round() as usize;
        let tight = self.between(0.009, 0.016);
        let seg = length / 26.0;
        for i in 0..steps {
            let i = i as f64;
            a += side * (0.035 + i * tight) * 3.2;
            x += a.cos() * seg * (1.0 - i / (steps as f64 * 1.5));
            y += a.sin() * seg * (1.0 - i / (steps as f64 * 1.5));
            pts.push([x, y]);
        }
        let width = self.between(0.22, 0.32);
        self.stroke(&pts, width);
        if self.rnd() < 0.35 {
            // A side tendril.
            let i = (steps as f64 * 0.3).round() as usize;
            let mut b = vec![pts[i]];
            let mut bx = pts[i][0];
            let mut by = pts[i][1];
            let mut ba = (pts[i + 1][1] - pts[i][1]).atan2(pts[i + 1][0] - pts[i][0]) + side * 0.8;
            for k in 0..22 {
                ba -= side * (0.06 + k as f64 * 0.022) * 3.2;
                bx += ba.cos() * seg * 0.7;
                by += ba.sin() * seg * 0.7;
                b.push([bx, by]);
            }
            self.stroke(&b, 0.2);
        }
        if self.rnd() < 0.55 {
            let i = (steps as f64 * self.between(0.15, 0.3)).round() as usize;
            let a = (pts[i + 1][1] - pts[i][1]).atan2(pts[i + 1][0] - pts[i][0]) - side * 0.9;
            let leaf_length = length * self.between(0.45, 0.65);
            self.leaf(pts[i], a, leaf_length, -side, Leaf::Any);
        }
    }

    /// A cluster of three to five small berries on thin stalks.
    fn berries(&mut self, base: P, angle: f64, size: f64) {
        let stem = [base[0] + angle.cos() * 4.0 * size, base[1] + angle.sin() * 4.0 * size];
        let mx = (base[0] + stem[0]) / 2.0 + self.between(-0.5, 0.5);
        let my = (base[1] + stem[1]) / 2.0 + self.between(-0.5, 0.5);
        self.stroke(&[base, [mx, my], stem], 0.22);
        let count = self.between(3.0, 5.0).round() as usize;
        for k in 0..count {
            let a = angle + (k as f64 - (count as f64 - 1.0) / 2.0) * 0.55 + self.between(-0.15, 0.15);
            let d = self.between(1.6, 2.6) * size;
            let c = [stem[0] + a.cos() * d, stem[1] + a.sin() * d];
            let r = self.between(0.75, 1.15) * size;
            self.stroke(&[stem, c], 0.12);
            self.c.circle(c[0], c[1], r, Some(self.paper), Some((0.2, INK)));
            // The crescent of shadow and the point of light.
            let arc: Vec<P> = (0..=8)
                .map(|j| {
                    let aa = (-10.0 + j as f64 * 22.0f64).to_radians();
                    [c[0] + aa.cos() * r * 0.75, c[1] + aa.sin() * r * 0.75]
                })
                .collect();
            self.stroke(&arc, 0.3);
            self.c.circle(c[0] - r * 0.35, c[1] - r * 0.35, r * 0.12, Some(INK), None);
        }
    }

    /// An acorn with a hatched cup.
    fn acorn(&mut self, base: P, angle: f64, size: f64) {
        let ux = angle.cos();
        let uy = angle.sin();
        let c = [base[0] + ux * 4.2 * size, base[1] + uy * 4.2 * size];
        self.stroke(&[base, [base[0] + ux * 1.6 * size, base[1] + uy * 1.6 * size]], 0.25);
        let nut: Vec<P> = (0..=20)
            .map(|j| {
                let a = j as f64 / 20.0 * 2.0 * PI;
                let lx = a.cos() * 2.6 * size;
                let ly = a.sin() * 1.6 * size;
                [c[0] + lx * ux - ly * uy, c[1] + lx * uy + ly * ux]
            })
            .collect();
        self.fill_shape(&nut, 0.25, None);
        self.hatch(&nut[..11], angle + 0.4, 0.45, 0.1, 0.0);
        // The cup at the stalk.
        let cup: Vec<P> = (0..=12)
            .map(|j| {
                let a = PI / 2.0 + j as f64 / 12.0 * PI;
                let lx = -1.0 * size + a.cos() * 1.7 * size;
                let ly = a.sin() * 1.9 * size;
                [c[0] + lx * ux - ly * uy, c[1] + lx * uy + ly * ux]
            })
            .collect();
        self.fill_shape(&cup, 0.3, None);
        self.hatch(&cup, angle + 0.8, 0.5, 0.11, 0.0);
        self.hatch(&cup, angle - 0.8, 0.5, 0.11, 0.0);
        let tip = [c[0] + ux * 2.6 * size, c[1] + uy * 2.6 * size];
        self.stroke(&[tip, [tip[0] + ux * 0.6, tip[1] + uy * 0.6]], 0.3);
    }

    /// A bud at the end of a twig.
    pub(super) fn bud(&mut self, at: P, angle: f64, size: f64) {
        let ux = angle.cos();
        let uy = angle.sin();
        let tip = [at[0] + ux * 4.0 * size, at[1] + uy * 4.0 * size];
        let a = bezier(at, [at[0] - uy * 1.6 * size, at[1] + ux * 1.6 * size], [tip[0] - uy * 0.8 * size - ux, tip[1] + ux * 0.8 * size - uy], tip, 8);
        let b = bezier(tip, [tip[0] + uy * 0.8 * size - ux, tip[1] - ux * 0.8 * size - uy], [at[0] + uy * 1.6 * size, at[1] - ux * 1.6 * size], at, 8);
        self.fill_shape(&joined(&[&a, &b]), 0.25, None);
        self.hatch(&a, angle + 1.0, 0.45, 0.1, 0.0);
        self.stroke(&[at, [at[0] + ux * 2.6 * size, at[1] + uy * 2.6 * size]], 0.12);
    }

    /// One or two small birds on longer branches.
    pub(super) fn birds(&mut self) {
        let mut candidates = Vec::new();
        for &kid in &self.path_order {
            let pts = &self.paths[kid];
            let n = pts.len();
            let len = ((pts[n - 1][0] - pts[0][0]).powi(2) + (pts[n - 1][1] - pts[0][1]).powi(2)).sqrt();
            if len > 70.0 && self.nodes[kid].generation >= 1 {
                candidates.push(kid);
            }
        }
        let wanted = if candidates.len() > 20 { 2 } else { 1 };
        let mut placed: Vec<P> = Vec::new();
        let mut attempt = 0;
        while attempt < 30 && placed.len() < wanted && !candidates.is_empty() {
            attempt += 1;
            let kid = candidates[(self.rnd() * candidates.len() as f64).floor() as usize];
            let pts = self.paths[kid].clone();
            let n = pts.len();
            let i = (n as f64 * self.between(0.4, 0.62)).floor() as usize;
            let dx = pts[(i + 2).min(n - 1)][0] - pts[i.saturating_sub(2)][0];
            let dy = pts[(i + 2).min(n - 1)][1] - pts[i.saturating_sub(2)][1];
            // Only on flat branches (at most 35 degrees).
            if dy.abs() > dx.abs() * 0.7 {
                continue;
            }
            let half = self.thickness(kid) * 0.8 / 2.0;
            let x = pts[i][0];
            let y = pts[i][1] - half;
            let size = 13.0 * (0.8f64).max(self.s);
            if self.covered(x, y - size * 0.5, size * 0.6) {
                continue;
            }
            if placed.iter().any(|p| (p[0] - x).abs() < 120.0) {
                continue;
            }
            let dir = self.coin();
            self.bird(x, y, dir, size);
            placed.push([x, y]);
        }
    }

    /// A small songbird, sitting; (x, y) are its feet on the branch.
    fn bird(&mut self, x: f64, y: f64, dir: f64, size: f64) {
        let k = size / 13.0;
        let p = |lx: f64, ly: f64| -> P { [x + dir * lx * k, y + (ly - 1.4) * k] };
        let body = joined(&[
            &bezier(p(5.0, -5.2), p(4.8, -6.6), p(3.4, -7.0), p(2.4, -6.7), 8),
            &bezier(p(2.4, -6.7), p(1.0, -6.4), p(-1.2, -4.6), p(-2.5, -3.2), 10),
            &[p(-7.5, -1.2), p(-8.0, 0.1), p(-3.0, -0.5)],
            &bezier(p(-3.0, -0.5), p(-1.5, 1.2), p(2.3, 0.6), p(3.4, -2.4), 10),
            &bezier(p(3.4, -2.4), p(4.6, -3.2), p(5.1, -3.8), p(5.0, -4.4), 6),
        ]);
        // Legs.
        self.stroke(&[p(0.4, -0.4), p(0.1, 1.4)], 0.25);
        self.stroke(&[p(1.3, -0.6), p(1.6, 1.4)], 0.25);
        self.stroke(&[p(-0.6, 1.4), p(0.8, 1.4)], 0.2);
        self.stroke(&[p(0.9, 1.4), p(2.3, 1.4)], 0.2);
        self.fill_shape(&body, 0.32, None);
        // Breast and back hatched.
        self.hatch(&body[..19], if dir > 0.0 { 0.6 } else { 2.5 }, 0.42, 0.1, 0.0);
        let belly = bezier(p(-3.0, -0.5), p(-1.5, 1.2), p(2.3, 0.6), p(3.4, -2.4), 10);
        for (j, q) in belly.iter().enumerate() {
            if j % 2 == 0 && j > 1 && j < 10 {
                self.c.line(*q, [q[0] + dir * 0.6 * k, q[1] - 1.1 * k], 0.1, INK);
            }
        }
        // The wing with feathers.
        let wing = joined(&[
            &bezier(p(-0.2, -4.6), p(-1.8, -4.4), p(-3.6, -2.8), p(-5.2, -1.6), 10),
            &bezier(p(-5.2, -1.6), p(-2.6, -0.6), p(0.4, -1.0), p(1.8, -2.4), 10),
            &bezier(p(1.8, -2.4), p(2.0, -3.4), p(0.8, -4.6), p(-0.2, -4.6), 8),
        ]);
        self.fill_shape(&wing, 0.28, None);
        self.hatch(&wing, if dir > 0.0 { 2.7 } else { 0.45 }, 0.5, 0.1, 0.0);
        for (ax, ay, bx, by) in [(-1.0, -3.4, -4.4, -1.8), (-0.2, -2.6, -3.6, -1.2), (0.6, -2.0, -2.4, -0.9)] {
            self.stroke(&[p(ax, ay), p((ax + bx) / 2.0, (ay + by) / 2.0 + 0.3), p(bx, by)], 0.16);
        }
        // Beak and eye.
        self.fill_shape(&[p(5.0, -5.2), p(6.9, -4.7), p(5.0, -4.3)], 0.25, Some(INK));
        let eye = p(3.7, -5.3);
        self.c.circle(eye[0], eye[1], 0.42 * k, Some(INK), None);
        self.c.circle(eye[0] + 0.12 * k, eye[1] - 0.12 * k, 0.12 * k, Some(self.paper), None);
    }

    /// A laurel twig along a curve.
    pub(super) fn laurel(&mut self, p0: P, p1: P, p2: P, p3: P, scale: f64) {
        let pts = bezier(p0, p1, p2, p3, 24);
        self.stroke(&pts, 0.5);
        for i in (3..24).step_by(3) {
            let a = (pts[i + 1][1] - pts[i - 1][1]).atan2(pts[i + 1][0] - pts[i - 1][0]);
            self.leaf(pts[i], a - 0.7, 9.0 * scale, 1.0, Leaf::Lance);
            self.leaf(pts[i], a + 0.7, 9.0 * scale, -1.0, Leaf::Lance);
        }
        let a = (p3[1] - pts[22][1]).atan2(p3[0] - pts[22][0]);
        self.leaf(p3, a, 10.0 * scale, 1.0, Leaf::Lance);
    }

    // ------------------------------------------------------------------
    // Foliage in the background and twigs
    // ------------------------------------------------------------------

    /// Faint foliage in the background: many small outlines of leaves around the branches
    /// and the outer cartouches, in a lighter tone, so that the crown looks dense and deep.
    pub(super) fn leaf_haze(&mut self) {
        let soft = self.soft_ink(0.5);
        let size = (0.8f64).max(self.s);
        for kid in self.path_order.clone() {
            let pts = self.paths[kid].clone();
            let n = pts.len();
            let w = self.thickness(kid) / 2.0;
            for i in (5..n).step_by(2) {
                let reach = (13.0 + 13.0 * i as f64 / n as f64) * size + w;
                for _ in 0..3 {
                    let a = self.between(0.0, 2.0 * PI);
                    let d = w + (reach - w) * self.rnd().powf(0.8);
                    let angle = a + self.between(-0.9, 0.9);
                    self.haze_leaf(pts[i][0] + a.cos() * d, pts[i][1] + a.sin() * d, angle, size, soft);
                }
            }
        }
        for i in 0..self.nodes.len() {
            if !self.nodes[i].kids.is_empty() || self.nodes[i].generation == 0 {
                continue;
            }
            let (x, y, w, h, theta) = (self.nodes[i].x, self.nodes[i].y, self.nodes[i].w, self.nodes[i].h, self.nodes[i].theta);
            let out = (-theta.cos()).atan2(theta.sin());
            for _ in 0..26 {
                let a = out + self.between(-1.9, 1.9);
                let d = w.max(h) * 0.5 + self.between(2.0, 24.0) * size;
                let angle = a + self.between(-0.8, 0.8);
                self.haze_leaf(x + a.cos() * d, y + a.sin() * d * 0.8, angle, size, soft);
            }
        }
    }

    /// A small outline of a leaf for the foliage in the background.
    fn haze_leaf(&mut self, x: f64, y: f64, angle: f64, size: f64, color: Rgb) {
        if x < 24.0 || x > self.w - 24.0 || y < self.title_bottom - 2.0 || y > self.ground_top - 6.0 || self.covered(x, y, 1.5) {
            return;
        }
        let len = self.between(4.0, 8.5) * size;
        let w = len * self.between(0.16, 0.24);
        let bend = self.between(-0.22, 0.22) * len;
        let ux = angle.cos();
        let uy = angle.sin();
        let nx = -uy;
        let ny = ux;
        let tip = [x + ux * len + nx * bend, y + uy * len + ny * bend];
        let a = bezier(
            [x, y],
            [x + ux * len * 0.3 + nx * w * 1.5, y + uy * len * 0.3 + ny * w * 1.5],
            [x + ux * len * 0.75 + nx * (w + bend), y + uy * len * 0.75 + ny * (w + bend)],
            tip,
            6,
        );
        let b = bezier(
            tip,
            [x + ux * len * 0.75 - nx * (w - bend), y + uy * len * 0.75 - ny * (w - bend)],
            [x + ux * len * 0.3 - nx * w * 1.5, y + uy * len * 0.3 - ny * w * 1.5],
            [x, y],
            6,
        );
        self.c.polyline(&joined(&[&a, &b]), 0.13, color);
        self.c.line([x, y], [x + (tip[0] - x) * 0.85, y + (tip[1] - y) * 0.85], 0.13, color);
        if self.rnd() < 0.3 {
            for k in 1..=3 {
                let p = a[k + 1];
                let f = 0.2 + k as f64 * 0.18;
                self.c.line(p, [x + (tip[0] - x) * f, y + (tip[1] - y) * f], 0.13, color);
            }
        }
    }

    /// Climbing side twigs that grow into free areas: curved, with leaves, some with a second shoot.
    pub(super) fn twigs(&mut self) {
        let size = (0.8f64).max(self.s);
        for kid in self.path_order.clone() {
            let pts = self.paths[kid].clone();
            let n = pts.len();
            let len = ((pts[n - 1][0] - pts[0][0]).powi(2) + (pts[n - 1][1] - pts[0][1]).powi(2)).sqrt();
            if len < 38.0 {
                continue;
            }
            let count = if len > 90.0 {
                3
            } else if len > 60.0 {
                2
            } else {
                1
            };
            for _ in 0..count {
                if self.rnd() < 0.2 {
                    continue;
                }
                let i = (n as f64 * self.between(0.2, 0.82)).floor() as usize;
                let side = self.coin();
                let next = pts[(i + 1).min(n - 1)];
                let ta = (next[1] - pts[i - 1][1]).atan2(next[0] - pts[i - 1][0]);
                let angle = ta - side * self.between(0.7, 1.3);
                let length = self.between(24.0, 58.0) * size;
                self.twig(pts[i], angle, length, side, 0);
            }
        }
    }

    fn twig(&mut self, from: P, angle: f64, length: f64, side: f64, level: u8) {
        let size = (0.8f64).max(self.s);
        let seg = 2.0;
        let steps = (length / seg).floor() as usize;
        let mut pts = vec![from];
        let mut x = from[0];
        let mut y = from[1];
        let mut a = angle;
        let mut turn = self.between(0.02, 0.07) * -side;
        let flip = (steps as f64 * self.between(0.35, 0.6)).floor() as usize;
        for i in 0..steps {
            if i == flip {
                turn = -turn * self.between(0.8, 1.6);
            }
            a += turn + self.between(-0.03, 0.03);
            x += a.cos() * seg;
            y += a.sin() * seg;
            if x < 26.0 || x > self.w - 26.0 || y < self.title_bottom || y > self.ground_top - 8.0 || (i > 3 && self.covered(x, y, 3.0)) {
                break;
            }
            pts.push([x, y]);
        }
        let n = pts.len();
        if n < 7 {
            return;
        }
        let base = if level == 0 { 1.5 * size } else { 0.9 * size };
        let half: Vec<f64> = (0..n).map(|i| (base * (1.0 - 0.75 * i as f64 / (n as f64 - 1.0)) + 0.25) / 2.0).collect();
        let left = offset(&pts, &half);
        let right = offset(&pts, &half.iter().map(|w| -w).collect::<Vec<_>>());
        self.c.polygon(&joined(&[&left, &reversed(right.clone())]), Some(self.paper), None);
        self.stroke(&left, 0.3);
        self.stroke(&right, 0.3);
        // Leaves on alternating sides, smaller towards the tip.
        let mut s = self.coin();
        let mut i = self.between(2.0, 4.0).round() as usize;
        while i < n - 1 {
            let ta = (pts[i + 1][1] - pts[i - 1][1]).atan2(pts[i + 1][0] - pts[i - 1][0]);
            let p = [pts[i][0] + (ta + s * PI / 2.0).cos() * half[i], pts[i][1] + (ta + s * PI / 2.0).sin() * half[i]];
            if !self.covered(p[0], p[1], 1.0) {
                let leaf_angle = ta + s * self.between(0.6, 1.0);
                let leaf_length = self.between(6.5, 11.0) * size * (1.0 - 0.35 * i as f64 / n as f64);
                self.leaf(p, leaf_angle, leaf_length, -s, Leaf::Any);
            }
            s = -s;
            i += self.between(3.0, 5.0).round() as usize;
        }
        // A second shoot.
        if level == 0 && n > 12 && self.rnd() < 0.5 {
            let i = (n as f64 * self.between(0.35, 0.6)).floor() as usize;
            let ta = (pts[i + 1][1] - pts[i - 1][1]).atan2(pts[i + 1][0] - pts[i - 1][0]);
            let shoot_angle = ta + side * self.between(0.6, 1.1);
            let shoot_length = length * self.between(0.35, 0.55);
            self.twig(pts[i], shoot_angle, shoot_length, -side, 1);
        }
        // The tip: a tendril, a bud or a leaf.
        let end = pts[n - 1];
        let ta = (end[1] - pts[n - 2][1]).atan2(end[0] - pts[n - 2][0]);
        let r = self.rnd();
        if r < 0.4 {
            let tendril_length = self.between(7.0, 12.0) * size;
            let turn = self.coin();
            self.tendril(end, ta, tendril_length, turn);
        } else if r < 0.55 {
            self.bud(end, ta, size);
        } else {
            let leaf_length = self.between(8.0, 11.0) * size;
            self.leaf(end, ta, leaf_length, 1.0, Leaf::Any);
        }
    }
}
