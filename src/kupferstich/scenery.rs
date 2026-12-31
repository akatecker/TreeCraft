//! Paper, frame, title and footer; the ground with grass, stones and flowers; the far
//! landscape; the field stones with the monogram and the year.

use std::f64::consts::PI;

use crate::fonts::Face;

use super::canvas::{Align, INK, Line, P, PT, Rgb};
use super::engraving::{Engraver, bezier, joined, offset_by, sign, slice};
use super::foliage::Leaf;

/// The monogram of the author of the original (traced from his logo): three strokes, the
/// points normalised to height 1 around the centre. In the third stroke the long downstroke
/// begins at point `LOGO_TIP` (the tip at the top right); the oval ends with a small gap before it.
const LOGO: [&[P]; 3] = [
    &[
        [0.025, -0.481], [-0.003, -0.472], [-0.041, -0.453], [-0.076, -0.428], [-0.136, -0.370], [-0.197, -0.305], [-0.234, -0.248],
        [-0.262, -0.200], [-0.287, -0.146], [-0.317, -0.072], [-0.334, -0.012], [-0.346, 0.036], [-0.352, 0.071], [-0.353, 0.159],
        [-0.352, 0.243], [-0.345, 0.272], [-0.326, 0.313], [-0.300, 0.345], [-0.266, 0.371], [-0.218, 0.387], [-0.169, 0.391],
        [-0.119, 0.390], [-0.082, 0.380], [-0.048, 0.366], [-0.018, 0.345], [0.008, 0.314],
    ],
    &[
        [-0.132, -0.259], [-0.075, -0.325], [-0.024, -0.372], [0.032, -0.409], [0.086, -0.433], [0.146, -0.444], [0.213, -0.442],
        [0.270, -0.420], [0.311, -0.387], [0.343, -0.334], [0.354, -0.295], [0.359, -0.231], [0.348, -0.158], [0.327, -0.095],
        [0.279, 0.005], [0.236, 0.083], [0.199, 0.142], [0.165, 0.190], [0.128, 0.233], [0.087, 0.291], [0.073, 0.312],
    ],
    &[
        [-0.068, -0.187], [-0.103, -0.144], [-0.132, -0.101], [-0.172, -0.026], [-0.197, 0.034], [-0.210, 0.073], [-0.219, 0.120],
        [-0.219, 0.187], [-0.211, 0.210], [-0.190, 0.231], [-0.157, 0.237], [-0.124, 0.233], [-0.083, 0.200], [-0.045, 0.158],
        [0.008, 0.073], [0.044, -0.004], [0.071, -0.082], [0.083, -0.140], [0.089, -0.193], [0.052, -0.197], [0.006, -0.202],
        [-0.013, -0.229], [-0.011, -0.257], [0.017, -0.273], [0.043, -0.272], [0.071, -0.254], [0.084, -0.229], [0.089, -0.207],
        [0.131, -0.216], [0.170, -0.229], [0.207, -0.250], [0.241, -0.273], [0.217, -0.237], [0.195, -0.199], [0.182, -0.170],
        [0.160, -0.111], [0.142, -0.052], [0.123, 0.006], [0.106, 0.065], [0.090, 0.124], [0.075, 0.183], [0.060, 0.241],
        [0.046, 0.300], [0.034, 0.359], [0.021, 0.418], [0.010, 0.471],
    ],
];
const LOGO_TIP: usize = 31;

/// The shape of a field stone: width and height relative to its size, the phases of its
/// irregularity, the number of shadow strokes, the part sunk into the ground, fine cracks.
struct StoneForm {
    w: f64,
    ht: f64,
    ph: [f64; 2],
    shadow: usize,
    sink: f64,
    cracks: bool,
}

#[derive(PartialEq)]
enum Mark {
    None,
    Logo,
    Year,
}

/// A Catmull-Rom curve through the points, `n` points per section.
fn spline(pts: &[P], n: usize) -> Vec<P> {
    let m = pts.len();
    let mut out = Vec::new();
    for i in 0..m - 1 {
        let p0 = pts[i.saturating_sub(1)];
        let p1 = pts[i];
        let p2 = pts[i + 1];
        let p3 = pts[(i + 2).min(m - 1)];
        for k in 0..n {
            let t = k as f64 / n as f64;
            let t2 = t * t;
            let t3 = t2 * t;
            let mut pt = [0.0; 2];
            for c in 0..2 {
                pt[c] = 0.5 * (2.0 * p1[c] + (-p0[c] + p2[c]) * t + (2.0 * p0[c] - 5.0 * p1[c] + 4.0 * p2[c] - p3[c]) * t2 + (-p0[c] + 3.0 * p1[c] - 3.0 * p2[c] + p3[c]) * t3);
            }
            out.push(pt);
        }
    }
    out.push(pts[m - 1]);
    out
}

impl Engraver {
    // ------------------------------------------------------------------
    // Background, frame, title
    // ------------------------------------------------------------------

    pub(super) fn draw_background(&mut self) {
        let (w, h) = (self.w, self.h);
        self.c.rect(0.0, 0.0, w, h, Some(self.paper), None, 1.0, false);
        if !self.parchment {
            return;
        }
        // The outermost band and some spots reach over the edge of the sheet; TCPDF cuts
        // them off at the page, here a clipping path of the sheet does.
        let sheet = [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]];
        self.c.begin_clip(&[&sheet], false);
        // Aged edges: thin, half transparent bands towards the inside.
        for k in 0..14 {
            let i = k as f64 * 2.2;
            self.c.rect(i, i, w - 2.0 * i, h - 2.0 * i, None, Some((4.4, Rgb(120.0, 86.0, 40.0))), 0.035, true);
        }
        // Foxing.
        for _ in 0..40 {
            let x = self.between(0.0, w);
            let y = self.between(0.0, h);
            let r = self.between(0.5, 2.2);
            self.c.ellipse(x, y, r, r, 0.0, Some(Rgb(150.0, 110.0, 60.0)), None, 0.02);
        }
        self.c.end();
    }

    pub(super) fn draw_frame(&mut self) {
        let (w, h) = (self.w, self.h);
        // A hatched band between two lines.
        let outer = [[11.5, 11.5], [w - 11.5, 11.5], [w - 11.5, h - 11.5], [11.5, h - 11.5]];
        let inner = [[15.5, 15.5], [15.5, h - 15.5], [w - 15.5, h - 15.5], [w - 15.5, 15.5]];
        self.c.begin_clip(&[&outer, &inner], true);
        let mut o = -h;
        while o < w + h {
            self.c.line([o, 0.0], [o + h, h], 0.16, INK);
            o += 1.15;
        }
        self.c.end();
        for (i, width) in [(9.0, 1.3), (11.5, 0.3), (15.5, 0.3), (17.0, 0.55)] {
            self.c.rect(i, i, w - 2.0 * i, h - 2.0 * i, None, Some((width, INK)), 1.0, false);
        }

        // Rosettes in the corners.
        for [x, y] in [[13.5, 13.5], [w - 13.5, 13.5], [13.5, h - 13.5], [w - 13.5, h - 13.5]] {
            self.c.rect(x - 6.5, y - 6.5, 13.0, 13.0, Some(self.paper), Some((0.5, INK)), 1.0, false);
            self.c.rect(x - 5.4, y - 5.4, 10.8, 10.8, None, Some((0.2, INK)), 1.0, false);
            self.rosette(x, y, 4.3);
        }
        // Corner ornaments at the top (the landscape lies at the bottom).
        self.corner_flourish(19.5, 19.5, 1.0, 1.0);
        self.corner_flourish(w - 19.5, 19.5, -1.0, 1.0);
        // Ornaments in the middle of the sides.
        for (x, y, rot) in [(w / 2.0, h - 13.5, 0.0), (13.5, h / 2.0, 90.0), (w - 13.5, h / 2.0, 90.0)] {
            self.c.begin_rotate(rot, x, y);
            self.c.rect(x - 16.0, y - 3.6, 32.0, 7.2, Some(self.paper), Some((0.45, INK)), 1.0, false);
            self.text(&Line::new("☙ ❦ ❧", Face::Regular, 13.0, 0.6, 0.0), x, y + 1.6);
            self.c.end();
        }
    }

    fn rosette(&mut self, x: f64, y: f64, r: f64) {
        for k in 0..8 {
            let a = k as f64 * PI / 4.0;
            let tip = [x + a.cos() * r, y + a.sin() * r];
            let l = [x + (a - 0.45).cos() * r * 0.55, y + (a - 0.45).sin() * r * 0.55];
            let rr = [x + (a + 0.45).cos() * r * 0.55, y + (a + 0.45).sin() * r * 0.55];
            let petal = joined(&[&bezier([x, y], l, l, tip, 8), &bezier(tip, rr, rr, [x, y], 8)]);
            self.fill_shape(&petal, 0.25, None);
            self.stroke(&[[x, y], [x + a.cos() * r * 0.75, y + a.sin() * r * 0.75]], 0.12);
        }
        self.c.circle(x, y, r * 0.22, Some(self.paper), Some((0.25, INK)));
        self.c.circle(x, y, r * 0.08, Some(INK), None);
    }

    pub(super) fn draw_title(&mut self, title: &str, subtitle: &str) {
        let cx = self.w / 2.0;
        let page = self.page_scale();
        let cy = 17.0 + 33.0 * page;
        let mut line = Line::new(title, Face::Script.fitting(title), 58.0 * page, 0.0, 0.0);
        let mut tw = line.width();
        if tw > self.w * 0.62 {
            line.size *= self.w * 0.62 / tw;
            tw = self.w * 0.62;
        }
        // Not in the original: its ends of the band and laurel twigs have fixed sizes
        // (about 118 mm on each side of the title) and run over the frame and off the sheet
        // when the paper is narrow (A3, A2 upright) and the title long. Here they are made
        // smaller (`q`) until they fit inside the frame, down to half their size; only then
        // the title itself shrinks further. On wide sheets `q` is 1 and nothing changes.
        // They also stay clear of the ornaments in the corners, which hang down beside them.
        let room = self.w / 2.0 - 20.0 - 26.0 * page;
        let mut q = ((room - tw / 2.0) / 118.0).min(1.0);
        if q < 0.5 {
            q = 0.5;
            let widest = ((room - 118.0 * q) * 2.0).max(10.0);
            if tw > widest {
                line.size *= widest / tw;
                tw = widest;
            }
        }
        let bh = (20.0f64).max(line.size * 0.3528 * 1.25);
        let x0 = cx - tw / 2.0 - 26.0 * q;
        let x1 = cx + tw / 2.0 + 26.0 * q;
        let y0 = cy - bh / 2.0;
        let y1 = cy + bh / 2.0;
        let sag = 3.2;

        // The turned ends behind the band.
        for side in [-1.0, 1.0] {
            let xe = if side < 0.0 { x0 } else { x1 };
            let out = xe + side * 34.0 * q;
            let drop = 8.5 * q;
            let tail = [
                [xe - side * 10.0 * q, y0 + drop],
                [out, y0 + drop - 2.0 * q],
                [out - side * 9.0 * q, cy + drop - 1.0 * q],
                [out, y1 + drop + 1.0 * q],
                [xe - side * 10.0 * q, y1 + drop],
            ];
            self.fill_shape(&tail, 0.55, None);
            self.hatch(&tail, if side < 0.0 { 0.35 } else { 2.8 }, 0.75, 0.14, 0.0);
            self.stroke(&[[xe - side * 8.0 * q, y0 + drop + 2.2 * q], [out - side * 2.5 * q, y0 + drop + 0.4 * q]], 0.18);
            self.stroke(&[[xe - side * 8.0 * q, y1 + drop - 2.2 * q], [out - side * 2.5 * q, y1 + drop - 0.4 * q]], 0.18);
            // The fold.
            let fold = [[xe, y1 - 0.5], [xe - side * 10.0 * q, y1 + drop], [xe - side * 10.0 * q, y0 + drop], [xe, y0 + 0.4]];
            self.fill_shape(&fold, 0.5, None);
            self.hatch(&fold, 1.57, 0.55, 0.16, 0.0);
        }

        // The band with slightly sagging edges.
        let top = bezier([x0, y0], [x0 + (x1 - x0) * 0.3, y0 + sag], [x0 + (x1 - x0) * 0.7, y0 + sag], [x1, y0], 40);
        let bottom = bezier([x1, y1], [x0 + (x1 - x0) * 0.7, y1 + sag], [x0 + (x1 - x0) * 0.3, y1 + sag], [x0, y1], 40);
        let band = joined(&[&top, &bottom]);
        self.fill_shape(&band, 0.7, None);
        self.stroke(&offset_by(&top, -1.6), 0.22);
        self.stroke(&offset_by(&bottom, -1.6), 0.22);
        // Shading at the ends of the band.
        for side in [-1.0, 1.0] {
            let xe = if side < 0.0 { x0 } else { x1 };
            let part = [[xe, y0 + 0.3], [xe + side * -16.0 * q, y0 + 1.2], [xe + side * -16.0 * q, y1 + 1.2], [xe, y1 - 0.3]];
            self.hatch(&part, 1.57, 1.1, 0.12, 0.0);
        }
        self.text(&line, cx, cy + line.size * 0.3528 * 0.28 + sag * 0.7);

        // Laurel twigs at the sides. Where they reach below the ornaments in the corners
        // (not in the original: small sheets), they rise only as far as there is room.
        let below_corner = tw / 2.0 + 118.0 * q > self.w / 2.0 - 19.5 - 74.0 * page;
        let rise = if below_corner { (20.0 * q).min(14.0 * page - 2.5 - 2.0 * q).max(0.0) } else { 20.0 * q };
        for side in [-1.0, 1.0] {
            let x = if side < 0.0 { x0 - 36.0 * q } else { x1 + 36.0 * q };
            let foot = cy + 6.0 * q;
            self.laurel([x, foot], [x + side * 15.0 * q, foot], [x + side * 32.0 * q, foot - rise * 0.5], [x + side * 44.0 * q, foot - rise], 0.9 * q);
        }

        if !subtitle.is_empty() {
            let f = (0.7f64).max(page);
            let mut sub = Line::new(subtitle.to_uppercase(), Face::SemiBold, 15.0 * f, 1.4 * f, 0.0);
            let mut sw = sub.width();
            // The second limit is not in the original: it keeps the rules beside the
            // subtitle inside the frame on narrow sheets.
            let widest = (self.w * 0.7).min(self.w - 132.0);
            if sw > widest {
                sub.size *= widest / sw;
                sub.space *= widest / sw;
                sw = sub.width();
            }
            let y = y1 + sag + 15.0 * page;
            self.text(&sub, cx, y);
            self.text(&Line::new("❧", Face::Regular, 18.0, 0.0, 0.0), cx + sw / 2.0 + 9.0, y + 0.6);
            self.text(&Line::new("☙", Face::Regular, 18.0, 0.0, 0.0), cx - sw / 2.0 - 9.0, y + 0.6);
            self.stroke(&[[cx - sw / 2.0 - 46.0, y - 2.2], [cx - sw / 2.0 - 16.0, y - 2.2]], 0.3);
            self.stroke(&[[cx + sw / 2.0 + 16.0, y - 2.2], [cx + sw / 2.0 + 46.0, y - 2.2]], 0.3);
        }
    }

    pub(super) fn draw_footer(&mut self, footer: &str, legend: &str) {
        let y = self.h - 20.6;
        // Not in the original: a very long text is set smaller so that it stays clear of
        // the ornament in the middle of the lower frame.
        let widest = self.w / 2.0 - 24.0 - 16.0 - 3.0;
        for (text, x, align) in [(footer, self.w - 24.0, Align::Right), (legend, 24.0, Align::Left)] {
            if text.is_empty() {
                continue;
            }
            let mut line = Line::new(text, Face::Italic, 9.5, 0.0, 0.0);
            let mut w = line.width();
            if w > widest {
                line.size *= widest / w;
                w = line.width();
            }
            self.c.rect(if align == Align::Right { x - w - 2.0 } else { x - 2.0 }, y - 3.4, w + 4.0, 5.0, Some(self.paper), None, 1.0, false);
            self.c.text(&line, x, y, align, INK, None);
        }
    }

    // ------------------------------------------------------------------
    // Ground
    // ------------------------------------------------------------------

    /// The ground as in an engraving: an irregular ground line with a slight rise at the
    /// trunk, hatching of broken strokes along the shape of the ground, tufts of single
    /// blades, stones and meadow flowers.
    pub(super) fn draw_ground(&mut self) {
        let cx = self.cx;
        let base = self.h - 17.6;
        let top = self.ground_top + 6.0;
        let half = self.w * 0.44;
        let n = 160usize;
        let ph1 = self.between(0.0, 6.28);
        let ph2 = self.between(0.0, 6.28);
        let mut edge: Vec<P> = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let u = i as f64 / n as f64;
            let x = cx - half + 2.0 * half * u;
            let e = (2.0 * u - 1.0).abs();
            let prof = (1.0 - e.powf(2.2)).max(0.0).powf(1.7);
            let und = (u * PI * 6.0 + ph1).sin() * 1.6 + (u * PI * 17.0 + ph2).sin() * 0.6;
            let mound = 3.5 * (-((x - cx) / 45.0).powi(2)).exp();
            edge.push([x, base - (base - top) * prof + und * prof - mound]);
        }
        self.ground = edge.clone();
        let poly = joined(&[&edge, &[[cx + half, base], [cx - half, base]]]);
        self.fill_shape(&poly, 0.0, None);

        // Hatching: lines parallel to the ground line, denser towards the bottom, broken into pieces.
        self.c.begin_clip(&[&poly], false);
        let depth = base - top;
        let mut d = 1.6;
        while d < depth + 4.0 {
            let density = (0.95f64).min(0.25 + 0.75 * d / depth);
            let mut piece: Vec<P> = Vec::new();
            for i in 0..=n {
                let fade = 1.0 - (2.0 * i as f64 / n as f64 - 1.0).abs().powi(4);
                let on = self.rnd() < density * fade || (!piece.is_empty() && self.rnd() < 0.75 * fade);
                if on {
                    piece.push([edge[i][0], edge[i][1] + d + (i as f64 * 0.9 + d).sin() * 0.18]);
                } else {
                    if piece.len() > 1 {
                        self.stroke(&piece, if d / depth > 0.6 { 0.18 } else { 0.13 });
                    }
                    piece.clear();
                }
            }
            if piece.len() > 1 {
                self.stroke(&piece, 0.14);
            }
            d += self.between(1.0, 1.5);
        }
        self.c.end();

        // The ground line with changing strength, finer towards the ends.
        for i in (0..n).step_by(8) {
            let fade = 1.0 - (2.0 * (i as f64 + 4.0) / n as f64 - 1.0).abs().powi(3);
            let width = (0.18 + 0.4 * fade) * self.between(0.85, 1.15);
            self.stroke(&slice(&edge, i, 9), width);
        }

        // Stones near the trunk and here and there.
        for k in 0..4 {
            let side = if k % 2 == 0 { -1.0 } else { 1.0 };
            let x = cx + side * self.between(34.0, 110.0);
            let i = ((x - (cx - half)) / (2.0 * half) * n as f64).round().clamp(0.0, n as f64) as usize;
            let y = edge[i][1] + self.between(1.0, 3.5);
            let r = self.between(2.2, 4.5);
            self.stone(x, y, r);
        }
        // Tufts of grass along the ground line, denser at the trunk.
        for _ in 0..70 {
            let u = self.rnd();
            let u = 0.5 + (u - 0.5) * (0.4 + 0.6 * self.rnd());
            let i = (u * n as f64).round() as usize;
            let x = edge[i][0] + self.between(-1.0, 1.0);
            let y = edge[i][1] + self.between(0.0, 1.5);
            let height = self.between(3.0, 8.5) * (1.0 - (2.0 * u - 1.0).abs() * 0.5);
            self.tuft(x, y, height, false);
        }
        // Meadow flowers.
        for _ in 0..9 {
            let i = self.between(8.0, n as f64 - 8.0).floor() as usize;
            if (edge[i][0] - cx).abs() < 45.0 {
                continue;
            }
            let height = self.between(7.0, 13.0);
            self.wildflower(edge[i][0], edge[i][1] + 1.0, height);
        }
        // Field stones, without random numbers (the rest of the engraving stays as it is):
        // on the right the stone with the carved monogram and a small empty one behind it,
        // on the left one with the year of the drawing and further out a flat, half sunken one.
        let h = self.logo_size();
        if let Some(logo) = self.ground_spot(1.0, [0.22, 0.27, 0.17, 0.32], h, 1.6) {
            self.field_stone(logo + h * 1.12, h * 0.5, StoneForm { w: 1.75, ht: 1.15, ph: [2.4, 0.3], shadow: 3, sink: 0.0, cracks: false }, Mark::None);
            self.field_stone(logo, h, StoneForm { w: 1.6, ht: 1.32, ph: [0.7, 2.1], shadow: 5, sink: 0.0, cracks: true }, Mark::Logo);
        }
        if let Some(year) = self.ground_spot(-1.0, [0.25, 0.2, 0.3, 0.15], h * 0.72, 2.0) {
            self.field_stone(year - h * 1.6, h * 0.6, StoneForm { w: 1.9, ht: 0.8, ph: [4.0, 1.2], shadow: 3, sink: 0.3, cracks: false }, Mark::None);
            self.field_stone(year, h * 0.72, StoneForm { w: 2.0, ht: 1.05, ph: [1.6, 5.0], shadow: 4, sink: 0.0, cracks: false }, Mark::Year);
        }
    }

    /// The size of the field stones (the height of the monogram) for the paper size.
    fn logo_size(&self) -> f64 {
        let k = self.w.min(self.h) / 594.0;
        if k >= 1.0 { 7.0 + 4.8 * k.min(1.25) } else { 11.8 * k.powf(0.75) }
    }

    /// The first place on the ground line (as a share of the sheet's width left or right of
    /// the middle) where no cartouche hangs low; x or nothing.
    fn ground_spot(&self, side: f64, fractions: [f64; 4], h: f64, wide: f64) -> Option<f64> {
        for f in fractions {
            let x = self.cx + side * self.w * f;
            let y = self.ground_at(x);
            let free = !self.boxes.iter().any(|b| b[0] < x + h * wide + 4.0 && b[2] > x - h * wide - 4.0 && b[3] > y - h * 1.4 - 4.0);
            if free {
                return Some(x);
            }
        }
        None
    }

    /// The height of the ground line at x (linear between the points).
    fn ground_at(&self, x: f64) -> f64 {
        let g = &self.ground;
        let n = g.len() - 1;
        if x <= g[0][0] {
            return g[0][1];
        }
        for i in 1..=n {
            if g[i][0] >= x {
                let mut span = g[i][0] - g[i - 1][0];
                if span == 0.0 {
                    span = 1.0;
                }
                let t = (x - g[i - 1][0]) / span;
                return g[i - 1][1] + (g[i][1] - g[i - 1][1]) * t;
            }
        }
        g[n][1]
    }

    /// The slope of the ground line at x (radians, weakened).
    fn ground_slope(&self, x: f64) -> f64 {
        let d = 4.0;
        (self.ground_at(x + d) - self.ground_at(x - d)).atan2(2.0 * d) * 0.7
    }

    /// Tufts of grass in front of the foot of the trunk (drawn after the trunk): they grow
    /// at the lower edge of the trunk out of the ground in front of it, with a light rim so
    /// that they stand in front of the bark.
    pub(super) fn ground_front(&mut self) {
        if self.ground.is_empty() {
            return;
        }
        let half = self.trunk_top * 1.1;
        for _ in 0..16 {
            let u = self.between(-1.0, 1.0);
            let dy = self.between(2.0, 5.0);
            let hh = self.between(3.0, 7.0);
            let x = self.cx + u * half * 1.12;
            self.tuft(x, self.trunk_foot(x) + (dy - 2.0) * 0.45, hh * 0.72, true);
        }
    }

    /// The lower edge of the trunk at x (a flat arc; outside the trunk the height of its ends).
    pub(super) fn trunk_foot(&self, x: f64) -> f64 {
        let half = self.trunk_top * 1.1;
        let u = ((x - self.cx + half) / (2.0 * half)).clamp(0.0, 1.0);
        self.ground_top + 10.0 + 1.2 * (PI * u).sin() + 0.3 * (7.0 * u).sin()
    }

    /// A tuft of grass: bent, pointed blades of different height; with `halo` a light rim
    /// around the blades that interrupts the strokes behind them.
    fn tuft(&mut self, x: f64, y: f64, height: f64, halo: bool) {
        let blades = self.between(4.0, 9.0).round() as usize;
        let mut shapes = Vec::with_capacity(blades);
        for b in 0..blades {
            let h = height * self.between(0.45, 1.0);
            let lean = self.between(-0.55, 0.55) + (b as f64 - blades as f64 / 2.0) * 0.08;
            let bx = x + self.between(-1.4, 1.4);
            let w = self.between(0.35, 0.7);
            let tip = [bx + lean * h, y - h];
            let mid = [bx + lean * h * 0.25, y - h * 0.55];
            let left = bezier([bx - w / 2.0, y], [mid[0] - w * 0.3, mid[1]], [mid[0] - w * 0.1, mid[1] - h * 0.2], tip, 6);
            let right = bezier(tip, [mid[0] + w * 0.15, mid[1] - h * 0.2], [mid[0] + w * 0.35, mid[1]], [bx + w / 2.0, y], 6);
            shapes.push(joined(&[&left, &right]));
        }
        if halo {
            for shape in &shapes {
                self.c.polygon(shape, None, Some((0.5, self.paper)));
            }
        }
        for shape in &shapes {
            self.c.polygon(shape, Some(INK), None);
        }
    }

    /// A stone: irregularly rounded, hatched on the shadow side.
    fn stone(&mut self, x: f64, y: f64, r: f64) {
        let k = self.between(7.0, 10.0).round() as usize;
        let mut pts = Vec::with_capacity(k);
        for i in 0..k {
            let a = PI + i as f64 / (k as f64 - 1.0) * PI;
            let rr = r * self.between(0.8, 1.15);
            pts.push([x + a.cos() * rr * 1.3, y + a.sin() * rr * 0.75]);
        }
        self.fill_shape(&pts, 0.35, None);
        let mut shade = pts[k / 2..].to_vec();
        shade.push([x, y]);
        self.hatch(&shade, 0.6, 0.45, 0.11, 0.0);
    }

    /// A meadow flower: a bent stalk, one leaf, a blossom with petals or a bud.
    fn wildflower(&mut self, x: f64, y: f64, height: f64) {
        let lean = self.between(-2.5, 2.5);
        let head = [x + lean, y - height];
        let stem = bezier([x, y], [x + lean * 0.1, y - height * 0.4], [x + lean * 0.7, y - height * 0.8], head, 10);
        self.stroke(&stem, 0.22);
        let i = self.between(3.0, 5.0).round() as usize;
        let angle = -PI / 2.0 + if self.rnd() < 0.5 { -0.9 } else { 0.9 };
        self.leaf(stem[i], angle, height * 0.35, 1.0, Leaf::Lance);
        if self.rnd() < 0.2 {
            self.bud(head, -PI / 2.0 + lean * 0.1, 0.8);
            return;
        }
        let petals = self.between(5.0, 8.0).round() as usize;
        let r = self.between(1.1, 1.7);
        for k in 0..petals {
            let a = k as f64 * 2.0 * PI / petals as f64 + self.between(-0.1, 0.1);
            self.c.ellipse(head[0] + a.cos() * r, head[1] + a.sin() * r * 0.8, r * 0.85, r * 0.42, -a.to_degrees(), Some(self.paper), Some((0.16, INK)), 1.0);
        }
        self.c.circle(head[0], head[1], r * 0.42, Some(self.paper), Some((0.16, INK)));
        for _ in 0..4 {
            let dx = self.between(-0.3, 0.3) * r;
            let dy = self.between(-0.3, 0.3) * r;
            self.c.circle(head[0] + dx, head[1] + dy, 0.12, Some(INK), None);
        }
    }

    // ------------------------------------------------------------------
    // The monogram on a field stone, hidden
    // ------------------------------------------------------------------

    /// The strokes of the monogram with height `h` around (x, y), turned by `deg` degrees.
    /// The ends of the oval stop with a small gap before the downstroke.
    fn logo_paths(x: f64, y: f64, h: f64, deg: f64) -> Vec<Vec<P>> {
        let (sin, cos) = deg.to_radians().sin_cos();
        let mut paths: Vec<Vec<P>> = LOGO
            .iter()
            .map(|pts| {
                let moved: Vec<P> = pts.iter().map(|p| [x + (p[0] * cos - p[1] * sin) * h, y + (p[0] * sin + p[1] * cos) * h]).collect();
                spline(&moved, 8)
            })
            .collect();
        let desc = paths[2][LOGO_TIP * 8..].to_vec();
        // The width of the stroke and of the gap.
        let keep = 0.052 * h;
        for path in paths.iter_mut().take(2) {
            while path.len() > 2 {
                let end = path[path.len() - 1];
                let near = desc.iter().map(|q| (q[0] - end[0]).powi(2) + (q[1] - end[1]).powi(2)).fold(f64::INFINITY, f64::min);
                if near.sqrt() >= keep {
                    break;
                }
                path.pop();
            }
        }
        paths
    }

    /// The monogram carved in: the ground around the cuts smoothed, a dark notch, a light bottom.
    fn carve_logo(&mut self, x: f64, y: f64, h: f64, deg: f64) {
        let paths = Self::logo_paths(x, y, h, deg);
        let sw = 0.042 * h;
        for (width, color) in [(sw * 2.1, self.paper), (sw, INK), (sw * 0.36, self.paper)] {
            for line in &paths {
                self.c.polyline(line, width, color);
            }
        }
    }

    /// A field stone on the ground line at x, like the monogram of old engravers on a stone
    /// or tablet: a rounded outline with a flat front, shadow on the right and on the
    /// ground, tilted a little with the slope.
    fn field_stone(&mut self, x: f64, h: f64, form: StoneForm, mark: Mark) {
        let ground_y = self.ground_at(x);
        let w = h * form.w;
        let ht = h * form.ht;
        let rest = ground_y + 1.6 * (h / 8.0).min(1.0);
        let bot = rest + ht * form.sink;
        let my = bot - ht * 0.5;
        let [p1, p2] = form.ph;
        self.c.begin_rotate(-self.ground_slope(x).to_degrees(), x, bot);
        let mut pts = Vec::with_capacity(40);
        for i in 0..40 {
            let a = 2.0 * PI * i as f64 / 40.0;
            let r = 1.0 + 0.045 * (3.0 * a + p1).sin() + 0.03 * (5.0 * a + p2).sin() + 0.015 * (11.0 * a + p1 * 2.0).sin();
            let c = a.cos();
            let sn = a.sin();
            pts.push([x + sign(c) * c.abs().powf(0.8) * w / 2.0 * r, rest.min(my + sign(sn) * sn.abs().powf(0.75) * ht / 2.0 * r)]);
        }
        // The cast shadow on the ground.
        let gap = (0.8f64).min(0.12 * h);
        for k in 0..form.shadow {
            let k = k as f64;
            self.stroke(&[[x + w * 0.28, pts[10][1] - 0.4 + k * gap], [x + w * (0.78 - k * 0.45 / form.shadow as f64), pts[10][1] - 0.2 + k * gap]], 0.13);
        }
        self.fill_shape(&pts, 0.45, None);
        self.c.begin_clip(&[&pts], false);
        // The shadow side.
        self.hatch(&[[x + w * 0.38, my - ht], [x + w, my - ht], [x + w, bot + 1.0], [x + w * 0.22, bot + 1.0]], 0.6, (0.55f64).min(0.08 * h), 0.12, 0.0);
        if form.cracks {
            self.stroke(&[[x - w * 0.46, my - ht * 0.05], [x - w * 0.4, my + ht * 0.06], [x - w * 0.43, my + ht * 0.2]], 0.14);
            self.stroke(&[[x + w * 0.3, my - ht * 0.44], [x + w * 0.26, my - ht * 0.34]], 0.14);
        }
        match mark {
            Mark::Logo => self.carve_logo(x - w * 0.09, my + ht * 0.02, h, -3.0),
            Mark::Year => {
                let year = self.year.clone();
                self.carve_text(&year, x - w * 0.08, my + ht * 0.03, w * 0.4, ht * 0.3);
            }
            Mark::None => {}
        }
        self.c.end();
        // Draw the outline again (the notches must not cut into it).
        self.c.polygon(&pts, None, Some((0.45, INK)));
        self.c.end();
    }

    /// Lettering cut into stone: a light rim that interrupts the hatching, the characters on
    /// top. The size is chosen so that the text is at most `max_w` wide and `max_h` high;
    /// (x, y) is the centre.
    fn carve_text(&mut self, text: &str, x: f64, y: f64, max_w: f64, max_h: f64) {
        let mut w10 = Line::new(text, Face::Regular, 10.0, 0.0, 0.0).width();
        if w10 == 0.0 {
            w10 = 1.0;
        }
        // The figures (old style figures) are about 0.5 em high.
        let size = (10.0 * max_w / w10).min(max_h / (0.5 * 0.3528));
        let line = Line::new(text, Face::Regular, size, size * 0.03, 0.0);
        let base = y + 0.25 * size * 0.3528;
        // The light rim: the text with a wide outline in the colour of the paper.
        self.c.text(&line, x, base, Align::Centre, self.paper, Some(0.12 * size * 0.3528));
        self.c.text(&line, x, base, Align::Centre, INK, None);
    }

    // ------------------------------------------------------------------
    // Landscape and ornaments of the frame
    // ------------------------------------------------------------------

    /// The far landscape at the horizon: hills, a village with a church on the left, poplars
    /// and a chapel on the right; fine and light, so that it lies behind the tree.
    pub(super) fn landscape(&mut self) {
        let soft = self.soft_ink(0.35);
        let base = self.h - 17.6;
        let k = self.page_scale();
        for side in [-1.0, 1.0] {
            let x0 = if side < 0.0 { 17.6 } else { self.w - 17.6 };
            let x1 = self.cx + side * self.w * 0.2;
            let h = self.between(15.0, 22.0) * k;
            let hill = bezier([x0, base - h], [x0 + (x1 - x0) * 0.3, base - h - 10.0 * k], [x0 + (x1 - x0) * 0.65, base - h + 4.0 * k], [x1, base - 3.0 * k], 40);
            let poly = joined(&[&hill, &[[x1, base], [x0, base]]]);
            self.c.polygon(&poly, Some(self.paper), None);
            self.c.polyline(&hill, 0.22, soft);
            // Field boundaries: a few fine lines that follow the hill. They are moved
            // outwards and can start beyond the frame (on narrow sheets beyond the sheet,
            // where TCPDF cuts them off); here they end at the inner line of the frame.
            let inside = [[17.0, 0.0], [self.w - 17.0, 0.0], [self.w - 17.0, self.h], [17.0, self.h]];
            self.c.begin_clip(&[&inside], false);
            for d in [4.0, 9.0, 15.0] {
                let line: Vec<P> = hill.iter().enumerate().filter(|(i, p)| *i > 3 && *i < 34 && p[1] + d * k < base - 6.0).map(|(_, p)| [p[0] + d * 2.0 * side, p[1] + d * k]).collect();
                if line.len() > 2 {
                    self.c.polyline(&line, 0.12, soft);
                }
            }
            self.c.end();
            if side < 0.0 {
                self.village(hill[9][0], hill[9][1], k, soft);
            } else {
                self.poplars(hill[8][0], hill[8][1], k, soft);
            }
        }
        // Far birds in the sky.
        let sky = self.soft_ink(0.25);
        for (fx, fy) in [(0.1, 0.24), (0.13, 0.2), (0.9, 0.27), (0.87, 0.22), (0.92, 0.19)] {
            let x = self.w * fx + self.between(-6.0, 6.0);
            let y = self.h * fy + self.between(-6.0, 6.0);
            let w = self.between(1.6, 2.6) * k;
            self.c.curve([[x - w, y - w * 0.35], [x - w * 0.6, y - w * 0.7], [x - w * 0.2, y - w * 0.4], [x, y]], 0.2, sky);
            self.c.curve([[x, y], [x + w * 0.2, y - w * 0.5], [x + w * 0.6, y - w * 0.75], [x + w, y - w * 0.3]], 0.2, sky);
        }
    }

    /// A village: a church with an onion dome, houses and trees.
    fn village(&mut self, x: f64, y: f64, k: f64, color: Rgb) {
        let line = Some((0.2, color));
        let fill = Some(self.paper);
        // Trees behind the houses.
        for (dx, dy, r) in [(-15.0, 0.0, 4.5), (-9.0, 1.0, 3.6), (20.0, 1.5, 4.2), (27.0, 2.5, 3.4)] {
            self.round_tree(x + dx * k, y + dy * k, r * k, color);
        }
        // Houses.
        for (dx, w, h) in [(-6.0, 5.5, 4.0), (8.0, 6.5, 4.4), (15.0, 5.0, 3.6)] {
            let hx = x + dx * k;
            self.c.rect(hx, y - h * k + 1.2 * k, w * k, h * k, fill, line, 1.0, false);
            self.c.polygon(&[[hx - 0.6 * k, y - h * k + 1.2 * k], [hx + w * k / 2.0, y - (h + 2.8) * k + 1.2 * k], [hx + w * k + 0.6 * k, y - h * k + 1.2 * k]], fill, line);
            self.c.rect(hx + w * k * 0.4, y - h * k * 0.55 + 1.2 * k, 0.9 * k, 1.1 * k, Some(color), None, 1.0, false);
        }
        // The nave.
        self.c.rect(x + 1.5 * k, y - 6.5 * k + 1.5 * k, 9.0 * k, 6.5 * k, fill, line, 1.0, false);
        self.c.polygon(&[[x + 1.0 * k, y - 5.0 * k], [x + 6.0 * k, y - 9.5 * k], [x + 11.0 * k, y - 5.0 * k]], fill, line);
        // The tower with its onion dome.
        let tx = x - 2.2 * k;
        self.c.rect(tx, y - 12.0 * k + 1.5 * k, 3.8 * k, 12.0 * k, fill, line, 1.0, false);
        self.c.rect(tx + 1.3 * k, y - 8.5 * k, 1.2 * k, 1.8 * k, Some(color), None, 1.0, false);
        let cx = tx + 1.9 * k;
        let top = y - 10.5 * k;
        let dome = joined(&[
            &bezier([tx - 0.3 * k, top], [tx - 1.6 * k, top - 3.2 * k], [cx - 0.5 * k, top - 3.4 * k], [cx, top - 6.0 * k], 8),
            &bezier([cx, top - 6.0 * k], [cx + 0.5 * k, top - 3.4 * k], [tx + 5.4 * k, top - 3.2 * k], [tx + 4.1 * k, top], 8),
        ]);
        self.c.polygon(&dome, fill, line);
        self.c.line([cx, top - 6.0 * k], [cx, top - 8.2 * k], 0.2, color);
        self.c.line([cx - 0.8 * k, top - 7.4 * k], [cx + 0.8 * k, top - 7.4 * k], 0.2, color);
        // Shadow on the right side of the tower.
        for i in 0..9 {
            let yy = y - 10.2 * k + i as f64 * 1.25 * k;
            self.c.line([tx + 2.4 * k, yy], [tx + 3.7 * k, yy], 0.1, color);
        }
    }

    /// A row of poplars with a small chapel.
    fn poplars(&mut self, x: f64, y: f64, k: f64, color: Rgb) {
        let line = Some((0.2, color));
        for (dx, h) in [(-22.0f64, 13.0), (-16.0, 15.5), (-10.0, 12.0), (12.0, 14.5), (18.0, 11.5)] {
            let px = x + dx * k;
            let py = y + dx.abs() * 0.12 * k + 1.5 * k;
            let tip = [px, py - h * k];
            let shape = joined(&[
                &bezier([px - 0.3 * k, py], [px - 2.6 * k, py - h * k * 0.35], [px - 1.6 * k, py - h * k * 0.8], tip, 8),
                &bezier(tip, [px + 1.6 * k, py - h * k * 0.8], [px + 2.6 * k, py - h * k * 0.35], [px + 0.3 * k, py], 8),
            ]);
            self.c.polygon(&shape, Some(self.paper), line);
            for i in 2..7 {
                self.c.line([px + 0.2 * k, py - h * k * i as f64 / 8.0], [shape[18 - i][0] - 0.2 * k, shape[18 - i][1] + 0.6 * k], 0.1, color);
            }
        }
        // The chapel.
        self.c.rect(x - 2.0 * k, y - 3.5 * k + 1.5 * k, 5.0 * k, 4.0 * k, Some(self.paper), line, 1.0, false);
        self.c.polygon(&[[x - 2.6 * k, y - 2.0 * k], [x + 0.5 * k, y - 5.5 * k], [x + 3.6 * k, y - 2.0 * k]], Some(self.paper), line);
        self.c.line([x + 0.5 * k, y - 5.5 * k], [x + 0.5 * k, y - 7.6 * k], 0.2, color);
        self.c.line([x - 0.3 * k, y - 6.9 * k], [x + 1.3 * k, y - 6.9 * k], 0.2, color);
    }

    /// A round tree (a far crown with a wavy rim).
    fn round_tree(&mut self, x: f64, y: f64, r: f64, color: Rgb) {
        let mut pts = Vec::with_capacity(73);
        for i in 0..=72 {
            let a = i as f64 / 72.0 * 2.0 * PI;
            let rr = r * (1.0 + 0.07 * (a * 4.5).sin().abs());
            pts.push([x + a.cos() * rr, y - r * 0.9 + a.sin() * rr * 0.95]);
        }
        self.c.polygon(&pts, Some(self.paper), Some((0.2, color)));
        for i in 0..6 {
            let yy = y - r * 0.9 + (i as f64 - 1.0) * r * 0.3;
            self.c.line([x + r * 0.1, yy], [x + r * 0.8, yy + r * 0.1], 0.1, color);
        }
        self.c.line([x, y], [x, y + r * 0.35], 0.25, color);
    }

    /// The corner ornament in the frame: two volutes along the edges, leaves in the diagonal.
    fn corner_flourish(&mut self, x: f64, y: f64, sx: f64, sy: f64) {
        let k = self.page_scale();
        let p = |lx: f64, ly: f64| -> P { [x + sx * lx * k, y + sy * ly * k] };
        for swap in [0, 1] {
            let q = |lx: f64, ly: f64| -> P { if swap == 0 { p(lx, ly) } else { p(ly, lx) } };
            let main = bezier(q(5.0, 6.0), q(22.0, 1.0), q(38.0, 15.0), q(57.0, 7.5), 30);
            // The curl at the end.
            let n = main.len();
            let mut head = (main[n - 1][1] - main[n - 2][1]).atan2(main[n - 1][0] - main[n - 2][0]);
            let turn = (if swap == 0 { 1.0 } else { -1.0 }) * sx * sy;
            let mut curl = Vec::with_capacity(40);
            let mut cx = main[n - 1][0];
            let mut cy = main[n - 1][1];
            for i in 0..40 {
                let i = i as f64;
                head += turn * (0.1 + i * 0.011);
                cx += head.cos() * 0.85 * k * (1.0 - i / 52.0);
                cy += head.sin() * 0.85 * k * (1.0 - i / 52.0);
                curl.push([cx, cy]);
            }
            let pts = joined(&[&main, &curl]);
            let m = pts.len();
            let wid: Vec<f64> = (0..m)
                .map(|i| {
                    let t = i as f64 / (m as f64 - 1.0);
                    (0.35 + 2.0 * ((t * 1.25).min(1.0) * PI).sin().max(0.0).powf(1.1)) * k
                })
                .collect();
            self.branch_shape(&pts, &wid, true);
            self.c.circle(curl[39][0], curl[39][1], 0.6 * k, Some(INK), None);
            // Small leaves at the volute.
            for i in [10usize, 19] {
                let a = (main[i + 1][1] - main[i - 1][1]).atan2(main[i + 1][0] - main[i - 1][0]);
                self.leaf(main[i], a + turn * 0.9, 8.5 * k, 1.0, Leaf::Lance);
            }
        }
        // Leaves in the diagonal.
        let diag = sy.atan2(sx);
        let o = p(5.5, 5.5);
        self.leaf(o, diag, 17.0 * k, 1.0, Leaf::Serrate);
        self.leaf(o, diag - 0.6, 12.0 * k, 1.0, Leaf::Lance);
        self.leaf(o, diag + 0.6, 12.0 * k, -1.0, Leaf::Lance);
        self.c.circle(o[0], o[1], 1.5 * k, Some(self.paper), Some((0.35, INK)));
        self.c.circle(o[0], o[1], 0.5 * k, Some(INK), None);
    }
}

// TCPDF's point size in mm is 25.4 / 72; the original writes 0.3528 where it turns a font
// size into a length by hand. Both are kept as they are.
const _: () = assert!(PT > 0.3527 && PT < 0.3529);
