//! The cartouches with the names, the marriage medallions with their garlands and the
//! ribbons above a cartouche.

use std::f64::consts::PI;

use crate::fonts::Face;

use super::canvas::{INK, Line, P};
use super::engraving::{Engraver, bezier, joined, line_height, offset, offset_by, reversed, sign};
use super::foliage::Leaf;

/// An outline with drawn-in (concave) corners: a quarter circle around each corner point,
/// so the corner is cut out towards the inside.
fn frame_shape(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> Vec<P> {
    let arc = |cx: f64, cy: f64, from: f64, to: f64| -> Vec<P> {
        (0..=8)
            .map(|i| {
                let a = (from + (to - from) * i as f64 / 8.0).to_radians();
                [cx + a.cos() * r, cy + a.sin() * r]
            })
            .collect()
    };
    joined(&[&arc(x0, y0, 90.0, 0.0), &arc(x1, y0, 180.0, 90.0), &arc(x1, y1, 270.0, 180.0), &arc(x0, y1, 0.0, -90.0)])
}

impl Engraver {
    /// A baroque cartouche: a rectangle with drawn-in corners, a double rim, volutes and a shell.
    pub(super) fn draw_cartouche(&mut self, index: usize) {
        let node = self.nodes[index].clone();
        let (x, y, w, h) = (node.x, node.y, node.w, node.h);
        let root = node.generation == 0;
        let x0 = x - w / 2.0;
        let x1 = x + w / 2.0;
        let y0 = y - h / 2.0;
        let y1 = y + h / 2.0;
        let rc = w.min(h) * 0.2;

        self.c.begin_rotate(node.tilt, x, y);
        // The shadow to the lower right (hatching).
        let shadow = frame_shape(x0 + 1.4, y0 + 1.4, x1 + 1.4, y1 + 1.4, rc);
        self.hatch(&shadow, 0.785, 0.6, 0.12, 0.0);

        // The C scrolls on the left and on the right.
        let scroll = self.scroll_height(index);
        if !node.hide_l {
            self.c_scroll(x0, y, -1.0, scroll);
        }
        if !node.hide_r {
            self.c_scroll(x1, y, 1.0, scroll);
        }
        // A shell on top, a pair of leaves below.
        if node.ribbon <= 0.0 {
            self.shell(x, y0, (7.0f64).min(w * 0.12) * if root { 1.5 } else { 1.0 });
        }
        self.leaf([x, y1], PI / 2.0 + 0.55, 6.5 * self.s, 1.0, Leaf::Any);
        self.leaf([x, y1], PI / 2.0 - 0.55, 6.5 * self.s, -1.0, Leaf::Any);

        let outer = frame_shape(x0, y0, x1, y1, rc);
        self.fill_shape(&outer, if root { 0.9 } else { 0.7 }, None);
        self.c.polygon(&frame_shape(x0 + 1.5, y0 + 1.5, x1 - 1.5, y1 - 1.5, (0.5f64).max(rc - 1.5)), None, Some((0.25, INK)));
        if root {
            self.c.polygon(&frame_shape(x0 + 2.6, y0 + 2.6, x1 - 2.6, y1 - 2.6, (0.5f64).max(rc - 2.6)), None, Some((0.25, INK)));
        }

        // The text, centred vertically.
        self.text_block(&node.block, x, y);
        self.c.end();
    }

    /// Lines of text one below the other, the block centred at (x, y).
    fn text_block(&mut self, block: &[Line], x: f64, y: f64) {
        let total: f64 = block.iter().map(|line| line_height(line.size) + line.gap * self.s).sum();
        let mut cursor = y - total / 2.0;
        for line in block {
            let lh = line_height(line.size);
            cursor += line.gap * self.s;
            self.text(line, x, cursor + lh * 0.78);
            cursor += lh;
        }
    }

    /// A C scroll at the side of the cartouche: it nestles against the rim, its ends run
    /// outwards and curl up there visibly; stronger in the middle.
    fn c_scroll(&mut self, x: f64, y: f64, side: f64, h: f64) {
        let reach = 0.26 * h + 2.0;
        let top = [x + side * reach, y - h * 0.44];
        let bottom = [x + side * reach, y + h * 0.44];
        let c1 = [x - side * 2.2, y - h * 0.3];
        let c2 = [x - side * 2.2, y + h * 0.3];
        let main = bezier(top, c1, c2, bottom, 24);
        let curl = |from: P, mut heading: f64, turn: f64| -> Vec<P> {
            let mut pts = Vec::with_capacity(34);
            let mut px = from[0];
            let mut py = from[1];
            let seg = h * 0.026;
            for i in 0..34 {
                let i = i as f64;
                heading += turn * (0.12 + i * 0.014);
                px += heading.cos() * seg * (1.0 - i / 46.0);
                py += heading.sin() * seg * (1.0 - i / 46.0);
                pts.push([px, py]);
            }
            pts
        };
        let upper = curl(top, (top[1] - c1[1]).atan2(top[0] - c1[0]), side);
        let lower = curl(bottom, (bottom[1] - c2[1]).atan2(bottom[0] - c2[0]), -side);
        let pts = joined(&[&reversed(upper.clone()), &main, &lower]);
        let n = pts.len();
        let wid: Vec<f64> = (0..n).map(|i| 0.3 + 1.7 * (i as f64 / (n as f64 - 1.0) * PI).sin().max(0.0).powf(1.2)).collect();
        self.branch_shape(&pts, &wid, true);
        for eye in [upper[upper.len() - 1], lower[lower.len() - 1]] {
            self.c.circle(eye[0], eye[1], 0.55, Some(INK), None);
        }
    }

    /// A shell (fan) as the crest.
    fn shell(&mut self, x: f64, y: f64, r: f64) {
        let pts: Vec<P> = (0..=20)
            .map(|i| {
                let a = PI + i as f64 / 20.0 * PI;
                let rr = r * (1.0 + 0.12 * (i as f64 * PI / 2.5).sin().abs());
                [x + a.cos() * rr * 1.2, y + a.sin() * rr]
            })
            .collect();
        self.fill_shape(&pts, 0.45, None);
        for k in 1..8 {
            let a = PI + k as f64 / 8.0 * PI;
            self.c.line([x, y], [x + a.cos() * r * 1.15, y + a.sin() * r * 0.95], 0.18, INK);
        }
        self.c.circle(x, y - r * 0.12, r * 0.18, Some(self.paper), Some((0.25, INK)));
    }

    /// The garland between the cartouches of a couple: a narrow, slightly fluttering band
    /// with pleats; its ends disappear behind the cartouches.
    pub(super) fn draw_garland(&mut self, curve: [P; 3]) {
        let [p0, c, p2] = curve;
        let n = 44usize;
        let phase = self.between(0.0, 6.28);
        let pts: Vec<P> = (0..=n)
            .map(|i| {
                let t = i as f64 / n as f64;
                [
                    (1.0 - t).powi(2) * p0[0] + 2.0 * (1.0 - t) * t * c[0] + t * t * p2[0],
                    (1.0 - t).powi(2) * p0[1] + 2.0 * (1.0 - t) * t * c[1] + t * t * p2[1],
                ]
            })
            .collect();
        // A slight flutter.
        let wave: Vec<f64> = (0..=n).map(|i| (i as f64 / n as f64 * PI).sin() * (i as f64 * 0.55 + phase).sin() * 0.7).collect();
        let pts = offset(&pts, &wave);
        let w = 1.9 * (0.7f64).max(self.s);
        let left = offset_by(&pts, w / 2.0);
        let right = offset_by(&pts, -w / 2.0);
        self.c.polygon(&joined(&[&left, &reversed(right.clone())]), Some(self.paper), None);
        self.stroke(&left, 0.3);
        self.stroke(&right, 0.3);
        // Pleats: short slanting strokes at intervals.
        for i in (3..n - 2).step_by(4) {
            self.c.line(left[i], right[i + 1], 0.12, INK);
            self.c.line(left[i + 1], right[i + 2], 0.12, INK);
        }
    }

    /// The marriage medallion between the cartouches of husband and wife: a small oval
    /// shield with a double rim and a bow, with sign, date and place in it.
    pub(super) fn draw_medallion(&mut self, index: usize) {
        let Some(med) = self.nodes[index].med.clone() else { return };
        let x = self.nodes[index].mx;
        let y = self.nodes[index].my;
        let a = med.w / 2.0;
        let b = med.h / 2.0;
        let oval = |cx: f64, cy: f64, ra: f64, rb: f64| -> Vec<P> {
            (0..56)
                .map(|i| {
                    let t = i as f64 / 56.0 * 2.0 * PI;
                    let c = t.cos();
                    let sn = t.sin();
                    [cx + ra * sign(c) * c.abs().powf(0.72), cy + rb * sign(sn) * sn.abs().powf(0.72)]
                })
                .collect()
        };
        let tilt = self.between(-2.5, 2.5);
        self.c.begin_rotate(tilt, x, y);
        // Shadow, shield, inner rim.
        self.hatch(&oval(x + 1.0, y + 1.0, a, b), 0.785, 0.55, 0.11, 0.0);
        self.fill_shape(&oval(x, y, a, b), 0.5, None);
        self.c.polygon(&oval(x, y, a - 1.0, b - 0.9), None, Some((0.18, INK)));
        // The bow on top: two loops and a knot.
        let k = (0.7f64).max(self.s);
        for side in [-1.0, 1.0] {
            let bow = bezier([x, y - b], [x + side * 3.4 * k, y - b - 3.0 * k], [x + side * 4.6 * k, y - b + 0.6 * k], [x, y - b], 12);
            self.fill_shape(&bow, 0.3, None);
            self.stroke(&[[x + side * 0.6 * k, y - b - 0.2 * k], [x + side * 2.6 * k, y - b - 1.0 * k]], 0.12);
        }
        self.c.circle(x, y - b, 0.75 * k, Some(self.paper), Some((0.3, INK)));
        // The text, centred vertically.
        self.text_block(&med.lines, x, y);
        self.c.end();
    }

    /// The marriage as a ribbon above the upper rim of the cartouche (ancestors, when only
    /// one parent is known).
    pub(super) fn draw_union(&mut self, index: usize) {
        let node = self.nodes[index].clone();
        let mut line = Line::new(node.ribbon_text.clone(), Face::Italic, 8.4 * self.s, 0.0, 0.0);
        let mut tw = line.width();
        if tw > node.w + 14.0 {
            line.size *= (node.w + 14.0) / tw;
            tw = node.w + 14.0;
        }
        self.c.begin_rotate(node.tilt, node.x, node.y);
        let x = node.x;
        let y = node.y - node.h / 2.0 - node.ribbon * 0.42;
        let bw = (tw + 10.0).max(node.w * 0.7);
        let bh = 6.2 * self.s;
        let x0 = x - bw / 2.0;
        let x1 = x + bw / 2.0;
        let notch = 2.4;
        // The ends behind the band, turned downwards.
        for side in [-1.0, 1.0] {
            let xe = if side < 0.0 { x0 } else { x1 };
            let tail = [
                [xe - side * 3.0, y - bh / 2.0 + 2.2],
                [xe + side * 6.0, y - bh / 2.0 + 2.2],
                [xe + side * 6.0 - side * notch, y + 2.2],
                [xe + side * 6.0, y + bh / 2.0 + 2.2],
                [xe - side * 3.0, y + bh / 2.0 + 2.2],
            ];
            self.fill_shape(&tail, 0.35, None);
            self.hatch(&tail, 0.0, 0.6, 0.11, 0.0);
        }
        let top = bezier([x0, y - bh / 2.0], [x0 + bw * 0.3, y - bh / 2.0 - 1.2], [x0 + bw * 0.7, y - bh / 2.0 - 1.2], [x1, y - bh / 2.0], 16);
        let bottom = bezier([x1, y + bh / 2.0], [x0 + bw * 0.7, y + bh / 2.0 - 1.2], [x0 + bw * 0.3, y + bh / 2.0 - 1.2], [x0, y + bh / 2.0], 16);
        let band = joined(&[&top, &bottom]);
        self.fill_shape(&band, 0.4, None);
        self.stroke(&offset_by(&top, -0.9), 0.13);
        self.stroke(&offset_by(&bottom, -0.9), 0.13);
        self.text(&line, x, y + line.size * 0.3528 * 0.3 - 0.5);
        self.c.end();
    }
}
