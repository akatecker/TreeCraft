//! A small SVG writer with the drawing operations the old map needs. It stands in for
//! TCPDF, with which the webtrees module draws: millimetres as unit, lines with round caps
//! and joins, filled shapes, text on a baseline, clipping and rotation.

use std::fmt::Write;

use crate::fonts::Face;

pub(super) type Pt = (f64, f64);
pub(super) type Rgb = [f64; 3];

/// One typographic point in millimetres (TCPDF takes font sizes in points).
pub(super) const PT: f64 = 25.4 / 72.0;

pub(super) struct Canvas {
    out: String,
    ids: u32,
    /// While the map field clips the drawing: the field. Lines and shapes are cut to it
    /// (with a margin), so nothing far outside the sheet ends up in the file.
    pub cull: Option<[f64; 4]>,
}

/// A number with at most three decimals, without trailing zeros.
fn num(out: &mut String, v: f64) {
    let v = if v.is_finite() { v } else { 0.0 };
    let start = out.len();
    let _ = write!(out, "{v:.3}");
    if out[start..].contains('.') {
        while out.ends_with('0') {
            out.pop();
        }
        if out.ends_with('.') {
            out.pop();
        }
    }
    if &out[start..] == "-0" {
        out.truncate(start);
        out.push('0');
    }
}

pub(super) fn hex(c: Rgb) -> String {
    let b = |v: f64| v.round().clamp(0.0, 255.0) as u8;
    format!("#{:02x}{:02x}{:02x}", b(c[0]), b(c[1]), b(c[2]))
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c if (c as u32) < 0x20 => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// The part of a segment inside a rectangle (Liang–Barsky).
fn clip_segment(a: Pt, b: Pt, r: [f64; 4]) -> Option<(Pt, Pt)> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [(-dx, a.0 - r[0]), (dx, r[2] - a.0), (-dy, a.1 - r[1]), (dy, r[3] - a.1)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                if t > t1 {
                    return None;
                }
                t0 = t0.max(t);
            } else {
                if t < t0 {
                    return None;
                }
                t1 = t1.min(t);
            }
        }
    }
    let at = |t: f64| if t <= 0.0 { a } else if t >= 1.0 { b } else { (a.0 + dx * t, a.1 + dy * t) };
    Some((at(t0), at(t1)))
}

/// The parts of a line inside a rectangle.
fn clip_line(pts: &[Pt], r: [f64; 4]) -> Vec<Vec<Pt>> {
    let inside = |p: &Pt| p.0 >= r[0] && p.0 <= r[2] && p.1 >= r[1] && p.1 <= r[3];
    if pts.iter().all(inside) {
        return vec![pts.to_vec()];
    }
    let mut runs: Vec<Vec<Pt>> = Vec::new();
    let mut run: Vec<Pt> = Vec::new();
    for pair in pts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        match clip_segment(a, b, r) {
            Some((ca, cb)) => {
                if run.last() != Some(&ca) {
                    if run.len() > 1 {
                        runs.push(std::mem::take(&mut run));
                    }
                    run.clear();
                    run.push(ca);
                }
                run.push(cb);
                if cb != b && run.len() > 1 {
                    runs.push(std::mem::take(&mut run));
                }
            }
            None => {
                if run.len() > 1 {
                    runs.push(std::mem::take(&mut run));
                }
                run.clear();
            }
        }
    }
    if run.len() > 1 {
        runs.push(run);
    }
    runs
}

/// A closed shape cut to a rectangle (Sutherland–Hodgman). The edges the cut adds run along
/// the rectangle.
fn clip_shape(pts: &[Pt], r: [f64; 4]) -> Vec<Pt> {
    let inside = |p: &Pt| p.0 >= r[0] && p.0 <= r[2] && p.1 >= r[1] && p.1 <= r[3];
    if pts.iter().all(inside) {
        return pts.to_vec();
    }
    let mut poly = pts.to_vec();
    for side in 0..4 {
        if poly.is_empty() {
            break;
        }
        let keep = |p: &Pt| match side {
            0 => p.0 >= r[0],
            1 => p.0 <= r[2],
            2 => p.1 >= r[1],
            _ => p.1 <= r[3],
        };
        let cross = |a: &Pt, b: &Pt| -> Pt {
            match side {
                0 | 1 => {
                    let x = if side == 0 { r[0] } else { r[2] };
                    (x, a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0))
                }
                _ => {
                    let y = if side == 2 { r[1] } else { r[3] };
                    (a.0 + (b.0 - a.0) * (y - a.1) / (b.1 - a.1), y)
                }
            }
        };
        let mut next = Vec::with_capacity(poly.len() + 4);
        for i in 0..poly.len() {
            let a = &poly[(i + poly.len() - 1) % poly.len()];
            let b = &poly[i];
            match (keep(a), keep(b)) {
                (true, true) => next.push(*b),
                (true, false) => next.push(cross(a, b)),
                (false, true) => {
                    next.push(cross(a, b));
                    next.push(*b);
                }
                (false, false) => {}
            }
        }
        poly = next;
    }
    poly
}

impl Canvas {
    pub fn new(width: f64, height: f64) -> Canvas {
        let mut out = String::with_capacity(1 << 20);
        out.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"");
        num(&mut out, width);
        out.push_str("mm\" height=\"");
        num(&mut out, height);
        out.push_str("mm\" viewBox=\"0 0 ");
        num(&mut out, width);
        out.push(' ');
        num(&mut out, height);
        // Like the pen of the module: round caps and joins unless a shape says otherwise.
        out.push_str("\">\n<g fill=\"none\" stroke-linecap=\"round\" stroke-linejoin=\"round\">\n");
        Canvas { out, ids: 0, cull: None }
    }

    pub fn finish(mut self) -> String {
        self.out.push_str("</g>\n</svg>\n");
        self.out
    }

    fn cull_rect(&self, pad: f64) -> Option<[f64; 4]> {
        self.cull.map(|c| [c[0] - pad, c[1] - pad, c[2] + pad, c[3] + pad])
    }

    fn path_data(&mut self, pts: &[Pt], close: bool) {
        self.out.push_str(" d=\"M");
        for (i, p) in pts.iter().enumerate() {
            if i == 1 {
                self.out.push('L');
            } else if i > 1 {
                self.out.push(' ');
            }
            num(&mut self.out, p.0);
            self.out.push(' ');
            num(&mut self.out, p.1);
        }
        if close {
            self.out.push('Z');
        }
        self.out.push('"');
    }

    fn attr(&mut self, name: &str, v: f64) {
        self.out.push(' ');
        self.out.push_str(name);
        self.out.push_str("=\"");
        num(&mut self.out, v);
        self.out.push('"');
    }

    fn stroke(&mut self, width: f64, color: Rgb) {
        let _ = write!(self.out, " stroke=\"{}\"", hex(color));
        self.attr("stroke-width", width);
    }

    fn fill(&mut self, color: Rgb, alpha: f64) {
        let _ = write!(self.out, " fill=\"{}\"", hex(color));
        if alpha < 1.0 {
            self.attr("fill-opacity", alpha);
        }
    }

    /// TCPDF `PolyLine(…, 'D')`.
    pub fn line(&mut self, pts: &[Pt], width: f64, color: Rgb) {
        if pts.len() < 2 {
            return;
        }
        let runs = match self.cull_rect(width + 3.0) {
            Some(r) => clip_line(pts, r),
            None => vec![pts.to_vec()],
        };
        for run in runs {
            self.out.push_str("<path");
            self.path_data(&run, false);
            self.stroke(width, color);
            self.out.push_str("/>\n");
        }
    }

    /// TCPDF `Polygon`: a closed shape, filled and/or outlined.
    pub fn polygon(&mut self, pts: &[Pt], outline: Option<(f64, Rgb)>, fill: Option<(Rgb, f64)>) {
        if pts.len() < 3 {
            return;
        }
        let width = outline.map(|o| o.0).unwrap_or(0.0);
        let pts = match self.cull_rect(width + 3.0) {
            Some(r) => clip_shape(pts, r),
            None => pts.to_vec(),
        };
        if pts.len() < 3 {
            return;
        }
        self.out.push_str("<path");
        self.path_data(&pts, true);
        if let Some((color, alpha)) = fill {
            self.fill(color, alpha);
        }
        if let Some((width, color)) = outline {
            self.stroke(width, color);
        }
        self.out.push_str("/>\n");
    }

    /// TCPDF `Rect`; `miter` gives sharp corners (the frame).
    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, outline: Option<(f64, Rgb)>, fill: Option<(Rgb, f64)>, miter: bool) {
        self.out.push_str("<rect");
        self.attr("x", x);
        self.attr("y", y);
        self.attr("width", w.max(0.0));
        self.attr("height", h.max(0.0));
        if let Some((color, alpha)) = fill {
            self.fill(color, alpha);
        }
        if let Some((width, color)) = outline {
            self.stroke(width, color);
            if miter {
                self.out.push_str(" stroke-linejoin=\"miter\"");
            }
        }
        self.out.push_str("/>\n");
    }

    /// TCPDF `Circle`.
    pub fn circle(&mut self, x: f64, y: f64, r: f64, outline: Option<(f64, Rgb)>, fill: Option<(Rgb, f64)>) {
        self.circle_with(x, y, r, outline, fill, "");
    }

    /// A circle that darkens what lies below it (TCPDF `SetAlpha(…, 'Multiply')`).
    pub fn circle_multiply(&mut self, x: f64, y: f64, r: f64, color: Rgb, alpha: f64) {
        self.circle_with(x, y, r, None, Some((color, alpha)), " style=\"mix-blend-mode:multiply\"");
    }

    fn circle_with(&mut self, x: f64, y: f64, r: f64, outline: Option<(f64, Rgb)>, fill: Option<(Rgb, f64)>, extra: &str) {
        self.out.push_str("<circle");
        self.attr("cx", x);
        self.attr("cy", y);
        self.attr("r", r.max(0.0));
        if let Some((color, alpha)) = fill {
            self.fill(color, alpha);
        }
        if let Some((width, color)) = outline {
            self.stroke(width, color);
        }
        self.out.push_str(extra);
        self.out.push_str("/>\n");
    }

    /// TCPDF `Ellipse`, filled; `angle` turns it counter-clockwise (degrees).
    pub fn ellipse(&mut self, x: f64, y: f64, rx: f64, ry: f64, angle: f64, color: Rgb, alpha: f64) {
        self.out.push_str("<ellipse");
        self.attr("cx", x);
        self.attr("cy", y);
        self.attr("rx", rx.max(0.0));
        self.attr("ry", ry.max(0.0));
        self.fill(color, alpha);
        // SVG turns clockwise (y points down), TCPDF counter-clockwise.
        self.out.push_str(" transform=\"rotate(");
        num(&mut self.out, -angle);
        self.out.push(' ');
        num(&mut self.out, x);
        self.out.push(' ');
        num(&mut self.out, y);
        self.out.push_str(")\"/>\n");
    }

    /// TCPDF `PieSector(x, y, r, a, b, 'F', false, 0)`: the sector from angle `a` to `b`,
    /// counted counter-clockwise from the right (degrees), so 90 points up.
    pub fn pie(&mut self, x: f64, y: f64, r: f64, a: f64, b: f64, color: Rgb) {
        let at = |deg: f64| (x + r * deg.to_radians().cos(), y - r * deg.to_radians().sin());
        let (p, q) = (at(a), at(b));
        self.out.push_str("<path d=\"M");
        num(&mut self.out, x);
        self.out.push(' ');
        num(&mut self.out, y);
        self.out.push('L');
        num(&mut self.out, p.0);
        self.out.push(' ');
        num(&mut self.out, p.1);
        self.out.push('A');
        num(&mut self.out, r);
        self.out.push(' ');
        num(&mut self.out, r);
        // Counter-clockwise on the sheet is sweep 0 in SVG.
        self.out.push_str(if b - a > 180.0 { " 0 1 0 " } else { " 0 0 0 " });
        num(&mut self.out, q.0);
        self.out.push(' ');
        num(&mut self.out, q.1);
        self.out.push_str("Z\"");
        self.fill(color, 1.0);
        self.out.push_str("/>\n");
    }

    /// TCPDF `Text` with the baseline at `y` and the left edge at `x`. `size` is in points,
    /// `spacing` is added between the letters (mm, TCPDF `setFontSpacing`); `turn` rotates
    /// the text clockwise around (x, y), in degrees.
    ///
    /// TCPDF sets the letters without kerning; the same is asked for here, so the widths
    /// computed in advance fit the drawn text.
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, text: &str, face: Face, size: f64, x: f64, y: f64, color: Rgb, spacing: f64, turn: f64) {
        if text.trim().is_empty() {
            return;
        }
        self.out.push_str("<text");
        self.attr("x", x);
        self.attr("y", y);
        self.attr("font-size", size * PT);
        let _ = write!(self.out, " {} fill=\"{}\" style=\"font-kerning:none\"", face.svg(), hex(color));
        if spacing != 0.0 {
            self.attr("letter-spacing", spacing);
        }
        if turn != 0.0 {
            self.out.push_str(" transform=\"rotate(");
            num(&mut self.out, turn);
            self.out.push(' ');
            num(&mut self.out, x);
            self.out.push(' ');
            num(&mut self.out, y);
            self.out.push_str(")\"");
        }
        if text.starts_with(' ') || text.ends_with(' ') {
            self.out.push_str(" xml:space=\"preserve\"");
        }
        let _ = write!(self.out, ">{}</text>\n", escape(text));
    }

    /// Everything until `end` is clipped to a rectangle (TCPDF `Rect(…, 'CNZ')` inside
    /// `StartTransform`).
    pub fn clip_rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.ids += 1;
        let _ = write!(self.out, "<clipPath id=\"c{}\"><rect", self.ids);
        self.attr("x", x);
        self.attr("y", y);
        self.attr("width", w.max(0.0));
        self.attr("height", h.max(0.0));
        let _ = write!(self.out, "/></clipPath>\n<g clip-path=\"url(#c{})\">\n", self.ids);
    }

    /// Everything until `end` is clipped to a shape (TCPDF `Polygon(…, 'CNZ')`).
    pub fn clip_polygon(&mut self, pts: &[Pt]) {
        let pts = match self.cull_rect(3.0) {
            Some(r) => clip_shape(pts, r),
            None => pts.to_vec(),
        };
        self.ids += 1;
        let _ = write!(self.out, "<clipPath id=\"c{}\"><path", self.ids);
        if pts.len() >= 3 {
            self.path_data(&pts, true);
        } else {
            self.out.push_str(" d=\"\"");
        }
        let _ = write!(self.out, "/></clipPath>\n<g clip-path=\"url(#c{})\">\n", self.ids);
    }

    /// Everything until `end` is turned clockwise around a point (TCPDF `Rotate(-degrees)`).
    pub fn rotate(&mut self, degrees: f64, x: f64, y: f64) {
        self.out.push_str("<g transform=\"rotate(");
        num(&mut self.out, degrees);
        self.out.push(' ');
        num(&mut self.out, x);
        self.out.push(' ');
        num(&mut self.out, y);
        self.out.push_str(")\">\n");
    }

    /// Closes `clip_rect`, `clip_polygon` or `rotate` (TCPDF `StopTransform`).
    pub fn end(&mut self) {
        self.out.push_str("</g>\n");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_colours() {
        let mut s = String::new();
        for v in [1.0, 0.25, -0.0004, 12.3456, -3.1] {
            num(&mut s, v);
            s.push(' ');
        }
        assert_eq!(s, "1 0.25 0 12.346 -3.1 ");
        assert_eq!(hex([50.0, 37.0, 25.0]), "#322519");
        assert_eq!(hex([300.0, -4.0, 127.6]), "#ff0080");
    }

    #[test]
    fn lines_and_shapes_are_cut_to_the_field() {
        let r = [0.0, 0.0, 10.0, 10.0];
        let runs = clip_line(&[(-5.0, 5.0), (5.0, 5.0), (5.0, 20.0), (8.0, 20.0), (8.0, 5.0)], r);
        assert_eq!(runs, vec![vec![(0.0, 5.0), (5.0, 5.0), (5.0, 10.0)], vec![(8.0, 10.0), (8.0, 5.0)]]);
        assert_eq!(clip_line(&[(1.0, 1.0), (2.0, 2.0)], r), vec![vec![(1.0, 1.0), (2.0, 2.0)]]);
        assert!(clip_line(&[(-1.0, -1.0), (-2.0, 5.0)], r).is_empty());
        let shape = clip_shape(&[(-10.0, -10.0), (30.0, -10.0), (30.0, 30.0), (-10.0, 30.0)], r);
        assert_eq!(shape.len(), 4);
        assert!(shape.iter().all(|p| p.0 >= 0.0 && p.0 <= 10.0 && p.1 >= 0.0 && p.1 <= 10.0));
        assert!(clip_shape(&[(20.0, 20.0), (30.0, 20.0), (30.0, 30.0)], r).is_empty());
    }
}
