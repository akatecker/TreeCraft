//! Trunk with roots, the fork, and the branches with their bark.

use std::f64::consts::PI;

use super::canvas::{INK, P};
use super::engraving::{Engraver, bezier, joined, normals, offset, reversed, slice};

impl Engraver {
    /// The transition from the trunk into the main branches: a common outline with a round
    /// crotch; it covers the starts of the branches and the upper edge of the trunk.
    pub(super) fn fork_overlay(&mut self) {
        let kids: Vec<usize> = self.fork.iter().map(|f| f.0).collect();
        if kids.is_empty() || self.trunk_left.is_empty() {
            return;
        }
        let yb = self.cy + 20.0;
        let y0 = self.cy + 7.0;
        // The edges of the trunk between yb and just below the fork.
        let tl: Vec<P> = self.trunk_left.iter().copied().filter(|p| p[1] <= yb && p[1] >= y0).collect();
        let tr: Vec<P> = self.trunk_right.iter().copied().filter(|p| p[1] <= yb && p[1] >= y0).collect();
        if tl.is_empty() || tr.is_empty() {
            return;
        }
        let all_edges = self.edges.clone();
        let edges = |kid: usize| all_edges[kid].clone().expect("the branch was drawn");
        let ends = |kid: usize| -> usize { (3usize).max((all_edges[kid].as_ref().map(|e| e.0.len()).unwrap_or(0) as f64 * 0.12).floor() as usize) };
        let first = kids[0];
        let last = kids[kids.len() - 1];
        let mut outline: Vec<P> = Vec::new();
        let mut strokes: Vec<Vec<P>> = Vec::new();
        // The left outer edge: up the trunk, with a soft bend into the left branch.
        let le = edges(first).0;
        let a = [tl[0][0], yb];
        let b = le[3];
        let dir = [le[4][0] - le[2][0], le[4][1] - le[2][1]];
        let mut dl = (dir[0].powi(2) + dir[1].powi(2)).sqrt();
        if dl == 0.0 {
            dl = 1.0;
        }
        let dist = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt() * 0.45;
        let blend = bezier(a, [a[0], a[1] - dist], [b[0] - dir[0] / dl * dist, b[1] - dir[1] / dl * dist], b, 10);
        let piece = joined(&[&blend, &slice(&le, 4, (ends(first) as i64 - 3).max(1) as usize)]);
        outline.extend_from_slice(&piece);
        strokes.push(piece);
        // Between neighbouring branches a round crotch.
        for k in 0..kids.len() {
            let kid = kids[k];
            let right = edges(kid).1;
            if k + 1 < kids.len() {
                let next = kids[k + 1];
                let left = edges(next).0;
                let mut j = 1;
                while j < ends(kid).min(ends(next)) && right[j][0] > left[j][0] - 1.2 {
                    j += 1;
                }
                let down = reversed(slice(&right, j, ends(kid) - j + 1));
                let dip = right[j][1].max(left[j][1]) + 3.5;
                let crotch = bezier(right[j], [right[j][0], dip], [left[j][0], dip], left[j], 8);
                let up = slice(&left, j, ends(next) - j + 1);
                let piece = joined(&[&down, &crotch, &up]);
                outline.extend_from_slice(&piece);
                strokes.push(piece);
            }
        }
        // The right outer edge: out of the right branch, with a soft bend down the trunk.
        let re = edges(last).1;
        let a = [tr[tr.len() - 1][0], yb];
        let b = re[3];
        let dir = [re[4][0] - re[2][0], re[4][1] - re[2][1]];
        let mut dl = (dir[0].powi(2) + dir[1].powi(2)).sqrt();
        if dl == 0.0 {
            dl = 1.0;
        }
        let dist = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt() * 0.45;
        let blend = bezier(b, [b[0] - dir[0] / dl * dist, b[1] - dir[1] / dl * dist], [a[0], a[1] - dist], a, 10);
        let piece = joined(&[&reversed(slice(&re, 4, (ends(last) as i64 - 3).max(1) as usize)), &blend]);
        outline.extend_from_slice(&piece);
        strokes.push(piece);

        self.c.polygon(&outline, Some(self.paper), None);
        // Bark that runs from the trunk into the branches.
        self.c.begin_clip(&[&outline], false);
        for &kid in &kids {
            let pts = slice(&self.paths[kid], 0, ends(kid) + 3);
            let nm = normals(&pts);
            let w = self.thickness(kid) * 0.85 / 2.0;
            for f in [-0.55, -0.15, 0.3, 0.7] {
                let mut line = vec![[pts[0][0] + nm[0][0] * w * f, yb + 2.0]];
                for (i, p) in pts.iter().enumerate() {
                    line.push([p[0] + nm[i][0] * w * f, p[1] + nm[i][1] * w * f]);
                }
                self.stroke(&line, if f > 0.2 { 0.24 } else { 0.15 });
            }
        }
        self.c.end();
        for piece in &strokes {
            self.stroke(piece, 0.6);
        }
    }

    pub(super) fn draw_trunk(&mut self) {
        let cx = self.cx;
        let top = self.cy;
        let bot = self.ground_top + 10.0;
        let wt = self.trunk_top;
        let wb = wt * 2.2;
        let sway = self.between(-6.0, 6.0);

        // Roots, each a little different.
        for (side, spread, len) in [(-1.0, 0.9, 30.0), (-1.0, 0.55, 22.0), (-1.0, 0.2, 13.0), (1.0, 0.25, 15.0), (1.0, 0.6, 25.0), (1.0, 0.95, 33.0)] {
            let len = len * self.between(0.8, 1.25);
            let start = [cx + side * wb * self.between(0.18, 0.3), bot - 3.0];
            let end = [cx + side * (wb * 0.5 + len * 1.6), bot + 4.0 + spread * 9.0 + self.between(-2.0, 3.0)];
            let c1 = [start[0] + side * len * 0.4, start[1] + self.between(0.0, 4.0)];
            let c2 = [end[0] - side * len * 0.5, end[1] - self.between(2.0, 6.0)];
            let pts = bezier(start, c1, c2, end, 22);
            let pts = self.meander(&pts, len * 0.04, 2.5);
            let n = pts.len();
            let wid: Vec<f64> = (0..n).map(|i| wb * 0.16 * (1.0 - i as f64 / (n as f64 - 1.0)).powf(0.8) * (0.7 + spread * 0.5) + 0.3).collect();
            self.branch_shape(&pts, &wid, true);
        }

        // The trunk with curved, slightly irregular edges.
        let left = bezier([cx - wb / 2.0, bot], [cx - wb * 0.26, bot - 34.0], [cx - wt * 0.5 + sway, top + 44.0], [cx - wt / 2.0, top], 36);
        let right = bezier([cx + wt / 2.0, top], [cx + wt * 0.5 + sway, top + 44.0], [cx + wb * 0.3, bot - 30.0], [cx + wb / 2.0, bot], 36);
        let left = self.meander(&left, 1.1, 3.0);
        let right = self.meander(&right, 1.1, 3.0);
        self.trunk_left = left.clone();
        self.trunk_right = right.clone();
        // The lower edge as a flat arc just below the end of the edges (the hatching of the
        // ground below stays visible; grass and roots cover the transition).
        let mut foot = Vec::with_capacity(13);
        for i in (0..=12).rev() {
            let x = cx - wb / 2.0 + wb * i as f64 / 12.0;
            foot.push([x, self.trunk_foot(x)]);
        }
        let shape = joined(&[&left, &right, &foot]);
        self.c.polygon(&shape, Some(self.paper), None);
        self.stroke(&left, 0.7);
        self.stroke(&right, 0.7);

        // The grain: wavy lines, each with its own wave; on the right (shadow) denser and stronger.
        let n = left.len();
        let knot_f = self.between(0.25, 0.4);
        let knot_t = self.between(0.35, 0.6);
        let lines = self.between(13.0, 18.0).round() as usize;
        for k in 1..lines {
            let f = k as f64 / lines as f64 + self.between(-0.015, 0.015);
            let amp = self.between(0.3, 1.3);
            let freq = self.between(0.25, 0.7);
            let phase = self.between(0.0, 6.28);
            let from = if self.rnd() < 0.3 { self.between(2.0, n as f64 * 0.4) as usize } else { 0 };
            let to = if self.rnd() < 0.3 { self.between(n as f64 * 0.6, n as f64 - 2.0) as usize } else { n - 1 };
            let mut line = Vec::new();
            for i in from..=to {
                let l = left[i];
                let r = right[n - 1 - i];
                // The lines make way for the knothole.
                let t = 1.0 - i as f64 / (n as f64 - 1.0);
                let push = 0.09 * (-((t - knot_t) / 0.06).powi(2)).exp() * (if f < knot_f { -1.0 } else { 1.0 }) * (-((f - knot_f) / 0.18).powi(2)).exp();
                let wob = (i as f64 * freq + phase).sin() * amp;
                line.push([l[0] + (r[0] - l[0]) * (f + push) + wob, l[1] + (r[1] - l[1]) * (f + push)]);
            }
            if line.len() > 2 {
                let width = if f > 0.62 {
                    self.between(0.26, 0.36)
                } else if f < 0.2 {
                    0.13
                } else {
                    self.between(0.16, 0.22)
                };
                self.stroke(&line, width);
            }
        }
        // Cross grooves in the shadow.
        self.c.begin_clip(&[&shape], false);
        let right_part = [[cx + wt * 0.08, top], [cx + wb, top], [cx + wb, bot + 6.0], [cx + wb * 0.12, bot + 6.0]];
        let spacing = self.between(0.9, 1.2);
        self.hatch(&right_part, 0.18, spacing, 0.15, 0.25);
        self.c.end();
        // The knothole.
        let ki = ((1.0 - knot_t) * (n as f64 - 1.0)).round() as usize;
        let kx = left[ki][0] + (right[n - 1 - ki][0] - left[ki][0]) * knot_f;
        let ky = left[ki][1];
        self.knot(kx, ky, -PI / 2.0, 3.4);
    }

    /// A branch as a tapering area; each bark a little different, sometimes with a knot or a stub.
    pub(super) fn branch_shape(&mut self, pts: &[P], width: &[f64], plain: bool) {
        let half: Vec<f64> = width.iter().map(|w| w / 2.0).collect();
        let left = offset(pts, &half);
        let right = offset(pts, &half.iter().map(|w| -w).collect::<Vec<_>>());
        let shape = joined(&[&left, &reversed(right)]);
        let outline = if plain { 0.42 } else { self.between(0.42, 0.55) };
        self.fill_shape(&shape, outline, None);

        // The shadow side: the side whose normal points to the lower right.
        let n = pts.len();
        let normals = normals(pts);
        let mid = n / 2;
        let sign = if normals[mid][0] + normals[mid][1] > 0.0 { 1.0 } else { -1.0 };
        let count = if plain { 3 } else { self.between(3.0, 6.0).round() as usize };
        for k in 0..count {
            let f = 0.14 + 0.72 * (k as f64 + self.between(0.35, 0.65)) / count as f64;
            let amp = self.between(0.0, 0.25 / count as f64);
            let freq = self.between(0.3, 0.9);
            let phase = self.between(0.0, 6.28);
            let from = (n as f64 * self.between(0.0, 0.22)).floor() as i64;
            let to = (n as f64 * self.between(0.7, 1.0)).floor() as i64 - 1;
            let mut line: Vec<P> = Vec::new();
            let mut i = from;
            while i <= to {
                let iu = i as usize;
                let o = sign * half[iu] * (f + amp * (i as f64 * freq + phase).sin());
                // Now and then a small gap in the line.
                if !line.is_empty() && self.rnd() < 0.025 {
                    if line.len() > 1 {
                        self.stroke(&line, if f > 0.55 { 0.22 } else { 0.14 });
                    }
                    line.clear();
                    i += 2;
                    continue;
                }
                line.push([pts[iu][0] + normals[iu][0] * o, pts[iu][1] + normals[iu][1] * o]);
                i += 1;
            }
            if line.len() > 1 {
                let width = if f > 0.55 { self.between(0.18, 0.27) } else { self.between(0.12, 0.17) };
                self.stroke(&line, width);
            }
        }
        // The light side: one short, fine line.
        let from = (n as f64 * self.between(0.05, 0.3)).floor() as usize;
        let light = offset(pts, &half.iter().map(|w| -sign * w * 0.38).collect::<Vec<_>>());
        let length = (2usize).max((n as f64 * self.between(0.25, 0.5)) as usize);
        self.stroke(&slice(&light, from, length), 0.11);
        // Cracks in the bark across the shadow.
        let cracks = if plain { 0 } else { self.between(0.0, 2.6).floor() as usize };
        for _ in 0..cracks {
            let i = self.between(3.0, n as f64 - 4.0).floor() as usize;
            let a = [pts[i][0] + normals[i][0] * sign * half[i] * 0.72, pts[i][1] + normals[i][1] * sign * half[i] * 0.72];
            let b = [pts[i + 1][0] + normals[i + 1][0] * sign * half[i + 1] * 0.97, pts[i + 1][1] + normals[i + 1][1] * sign * half[i + 1] * 0.97];
            self.stroke(&[a, b], 0.15);
        }
        if plain {
            return;
        }
        let mut length = 0.0;
        for i in 1..n {
            length += ((pts[i][0] - pts[i - 1][0]).powi(2) + (pts[i][1] - pts[i - 1][1]).powi(2)).sqrt();
        }
        // A knot.
        if length > 45.0 && self.rnd() < 0.3 {
            let i = (n as f64 * self.between(0.3, 0.7)).floor() as usize;
            let next = (i + 1).min(n - 1);
            let a = (pts[next][1] - pts[i - 1][1]).atan2(pts[next][0] - pts[i - 1][0]);
            let o = self.between(-0.25, 0.25) * half[i];
            self.knot(pts[i][0] + normals[i][0] * o, pts[i][1] + normals[i][1] * o, a, (0.9f64).max(half[i] * 0.45));
        }
        // A broken or sawn-off twig.
        if length > 35.0 && self.rnd() < 0.18 {
            let i = (n as f64 * self.between(0.25, 0.75)).floor() as usize;
            let side = self.coin();
            let base = [pts[i][0] + normals[i][0] * side * half[i] * 0.8, pts[i][1] + normals[i][1] * side * half[i] * 0.8];
            let next = (i + 1).min(n - 1);
            let ta = (pts[next][1] - pts[i - 1][1]).atan2(pts[next][0] - pts[i - 1][0]);
            let dir = ta + side * self.between(0.5, 1.1) * -1.0;
            let length = self.between(3.0, 6.0) * (0.8f64).max(self.s);
            self.stub(base, dir, (1.0f64).max(half[i] * 0.75), length);
        }
    }

    /// A knot: an oval scar with annual rings.
    fn knot(&mut self, x: f64, y: f64, angle: f64, r: f64) {
        let deg = -angle.to_degrees();
        self.c.ellipse(x, y, r * 1.5, r, deg, Some(self.paper), Some((0.3, INK)), 1.0);
        self.c.ellipse(x, y, r * 1.0, r * 0.62, deg, None, Some((0.16, INK)), 1.0);
        let dx = self.between(-0.2, 0.2);
        self.c.ellipse(x + dx, y, r * 0.45, r * 0.3, deg, Some(INK), None, 1.0);
    }

    /// A short stub: it grows out of the branch without an edge at its start; the cut face at its end.
    fn stub(&mut self, base: P, angle: f64, width: f64, length: f64) {
        let ux = angle.cos();
        let uy = angle.sin();
        let start = [base[0] - ux * width * 0.9, base[1] - uy * width * 0.9];
        let end = [base[0] + ux * length, base[1] + uy * length];
        let bend = self.between(-0.8, 0.8);
        let pts = bezier(start, [base[0] + ux * length * 0.3 - uy * bend, base[1] + uy * length * 0.3 + ux * bend], [end[0] - ux * length * 0.3, end[1] - uy * length * 0.3], end, 10);
        let half: Vec<f64> = (0..pts.len()).map(|i| width * (0.75 - 0.25 * i as f64 / 10.0)).collect();
        let left = offset(&pts, &half);
        let right = offset(&pts, &half.iter().map(|w| -w).collect::<Vec<_>>());
        self.c.polygon(&joined(&[&left, &reversed(right.clone())]), Some(self.paper), None);
        // Only the sides are drawn, from where the stub leaves the branch.
        self.stroke(&left[3..], 0.4);
        self.stroke(&right[3..], 0.4);
        let inner = offset(&pts, &half.iter().map(|w| w * 0.4).collect::<Vec<_>>());
        self.stroke(&slice(&inner, 4, 5), 0.14);
        // The cut face with an annual ring.
        let deg = -angle.to_degrees() + 90.0;
        let rx = half[10];
        self.c.ellipse(end[0], end[1], rx, rx * 0.42, deg, Some(self.paper), Some((0.32, INK)), 1.0);
        self.c.ellipse(end[0], end[1], rx * 0.5, rx * 0.2, deg, None, Some((0.12, INK)), 1.0);
    }

    /// Lets a line wind a little sideways (fixed at its ends).
    pub(super) fn meander(&mut self, pts: &[P], amplitude: f64, waves: f64) -> Vec<P> {
        let n = pts.len();
        let phase = self.between(0.0, 6.28);
        let phase2 = self.between(0.0, 6.28);
        let off: Vec<f64> = (0..n)
            .map(|i| {
                let t = i as f64 / (n as f64 - 1.0).max(1.0);
                (PI * t).sin() * amplitude * ((2.0 * PI * waves * t + phase).sin() * 0.75 + (2.0 * PI * waves * 2.3 * t + phase2).sin() * 0.25)
            })
            .collect();
        offset(pts, &off)
    }

    /// The branch from the parent to the child: a basic curve with bends, sometimes S-shaped.
    pub(super) fn natural_path(&mut self, parent: usize, child: usize) -> Vec<P> {
        let [p0, p1, p2, p3] = self.branch_curve(parent, child);
        let pts = bezier(p0, p1, p2, p3, 48);
        let length = ((p3[0] - p0[0]).powi(2) + (p3[1] - p0[1]).powi(2)).sqrt();
        let main = self.nodes[parent].generation == 0;
        let amplitude = length * if main { self.between(0.006, 0.014) } else { self.between(0.012, 0.032) };
        let waves = self.between(1.2, 2.6);
        let mut pts = self.meander(&pts, amplitude, waves);
        if !main && self.rnd() < 0.38 {
            // An S swing: one full wave, zero at both ends.
            let amp = length * self.between(0.045, 0.085) * self.coin();
            let last = pts.len() as f64 - 1.0;
            let off: Vec<f64> = (0..pts.len()).map(|i| amp * (2.0 * PI * i as f64 / last).sin()).collect();
            pts = offset(&pts, &off);
        }
        pts
    }

    /// The branch to a child. Its width follows the number of descendants in the crown (the
    /// cross section of a branch is the sum of its twigs), with a small collar at its start.
    pub(super) fn draw_branch(&mut self, kid: usize) {
        let pts = self.paths[kid].clone();
        let from_trunk = self.nodes[kid].parent == Some(0);
        let w = self.thickness(kid);
        let w0 = if from_trunk { w * 0.85 } else { w * 1.06 };
        let w1 = if !self.nodes[kid].kids.is_empty() { w * 0.9 } else { w * 0.5 };
        let n = pts.len();
        let wav = self.between(0.0, 6.28);
        let wid: Vec<f64> = (0..n)
            .map(|i| {
                let t = i as f64 / (n as f64 - 1.0);
                let collar = if from_trunk { 0.0 } else { 0.28 * (1.0 - t / 0.1).max(0.0) };
                (w0 + (w1 - w0) * t) * (1.0 + 0.05 * (t * 7.0 + wav).sin()) * (1.0 + collar)
            })
            .collect();
        let half: Vec<f64> = wid.iter().map(|w| w / 2.0).collect();
        self.edges[kid] = Some((offset(&pts, &half), offset(&pts, &half.iter().map(|w| -w).collect::<Vec<_>>())));
        self.branch_shape(&pts, &wid, false);
    }

    /// The control points of a branch: it leaves the parent outwards and runs radially into the child.
    fn branch_curve(&mut self, parent: usize, child: usize) -> [P; 4] {
        let from_trunk = self.nodes[parent].generation == 0;
        let mut p0 = [self.nodes[parent].x, self.nodes[parent].y];
        if from_trunk {
            let off = self.fork.iter().find(|f| f.0 == child).map(|f| f.1).unwrap_or(0.0);
            p0 = [self.cx + off, self.cy + 6.0];
        }
        let p3 = [self.nodes[child].x, self.nodes[child].y];
        let d = ((p3[0] - p0[0]).powi(2) + (p3[1] - p0[1]).powi(2)).sqrt();
        let (tc, tp) = (self.nodes[child].theta, self.nodes[parent].theta);
        let u0 = if from_trunk { [tc.sin() * 0.7, -1.0] } else { [tp.sin(), -tp.cos()] };
        let u3 = [tc.sin(), -tc.cos()];
        let l0 = (u0[0].powi(2) + u0[1].powi(2)).sqrt();
        let k = d * self.between(0.36, 0.48);
        [p0, [p0[0] + u0[0] / l0 * k, p0[1] + u0[1] / l0 * k], [p3[0] - u3[0] * k, p3[1] - u3[1] * k], p3]
    }
}
