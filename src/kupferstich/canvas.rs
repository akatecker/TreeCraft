//! The drawing surface of the engraved tree: the handful of TCPDF operations the original
//! renderer uses, written as SVG. Coordinates are in mm with the origin at the top left,
//! exactly as in TCPDF, so the drawing code can stay a line-by-line port.
//!
//! How the TCPDF operations map to SVG:
//! - `Polygon`/`PolyLine`/`Line`/`Curve` become `<path>`; a closed TCPDF polygon is closed with `Z`.
//! - `StartTransform` + `Polygon(…, 'CNZ' | 'CEO')` (a clipping path) becomes a `<clipPath>`
//!   and a `<g clip-path>`; `StartTransform` + `Rotate` becomes `<g transform="rotate(…)">`.
//!   TCPDF turns counter-clockwise, SVG clockwise, hence the changed sign.
//! - `SetAlpha` becomes `fill-opacity` / `stroke-opacity`.
//! - `Text` with a baseline becomes `<text>`. TCPDF places the glyphs by their advance widths
//!   only; SVG renderers would add kerning, so `font-kerning="none"` is set. (Ligatures such
//!   as "fi" cannot be switched off in usvg; they are no wider than the single letters.)
//!
//! Consecutive strokes of the same pen are gathered into one `<path>` with several subpaths.
//! For an opaque pen this paints exactly the same and keeps the file small.
//!
//! The canvas also keeps track of the area that was really painted (clipping and rotation
//! included), so a test can prove that nothing leaves the sheet.

use std::fmt::Write;

use crate::fonts::Face;

/// A point in mm.
pub(super) type P = [f64; 2];

/// A colour with components 0–255 (fractions happen where ink is mixed with paper).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Rgb(pub f64, pub f64, pub f64);

impl Rgb {
    fn hex(self) -> String {
        let c = |v: f64| v.round().clamp(0.0, 255.0) as u8;
        format!("#{:02x}{:02x}{:02x}", c(self.0), c(self.1), c(self.2))
    }
}

/// The ink of the engraving; the default pen of the drawing.
pub(super) const INK: Rgb = Rgb(43.0, 32.0, 22.0);

/// TCPDF font sizes are in points, the drawing in mm.
pub(super) const PT: f64 = 25.4 / 72.0;

/// A text line as the renderer keeps it: font size in points, letter spacing in mm.
#[derive(Clone, Debug)]
pub(super) struct Line {
    pub text: String,
    pub face: Face,
    pub size: f64,
    pub space: f64,
    /// Extra distance above the line, in mm at scale 1.
    pub gap: f64,
}

impl Line {
    pub fn new(text: impl Into<String>, face: Face, size: f64, space: f64, gap: f64) -> Line {
        Line { text: text.into(), face, size, space, gap }
    }

    /// The width in mm, as TCPDF `GetStringWidth` gives it: the advance widths plus the
    /// letter spacing between the characters (not after the last one).
    pub fn width(&self) -> f64 {
        let chars = self.text.chars().count();
        let spacing = if self.space > 0.0 { self.space * chars.saturating_sub(1) as f64 } else { self.space * chars as f64 };
        self.face.width(&self.text, (self.size * PT) as f32) as f64 + spacing
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Align {
    Left,
    Centre,
    Right,
}

/// What `end()` has to restore.
enum Open {
    Rotate([f64; 6]),
    Clip(Option<[f64; 4]>),
}

struct Batch {
    width: f64,
    color: Rgb,
    d: String,
}

pub(super) struct Canvas {
    out: String,
    next_id: u32,
    open: Vec<Open>,
    /// From the current coordinates to the sheet.
    matrix: [f64; 6],
    /// The box of the current clipping area on the sheet.
    clip: Option<[f64; 4]>,
    /// The box of everything painted so far, on the sheet.
    pub bounds: Option<[f64; 4]>,
    batch: Option<Batch>,
}

const IDENTITY: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// Writes a number with at most two decimals (0.01 mm is far below what a print shows).
fn num(out: &mut String, v: f64) {
    let v = if v.is_finite() { v } else { 0.0 };
    let r = (v * 100.0).round() / 100.0;
    if r == r.trunc() {
        let _ = write!(out, "{}", r as i64);
    } else {
        let _ = write!(out, "{r:.2}");
        if out.ends_with('0') {
            out.pop();
        }
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn path_of(pts: &[P], d: &mut String) {
    for (i, p) in pts.iter().enumerate() {
        d.push(if i == 0 { 'M' } else { ' ' });
        num(d, p[0]);
        d.push(' ');
        num(d, p[1]);
    }
}

impl Canvas {
    pub fn new() -> Canvas {
        Canvas { out: String::new(), next_id: 0, open: Vec::new(), matrix: IDENTITY, clip: None, bounds: None, batch: None }
    }

    /// The finished drawing: the sheet is `width` × `height` mm; `scale` is the size of one
    /// drawing unit in mm (1 except where a drawing is reduced to a smaller sheet).
    pub fn finish(mut self, width: f64, height: f64, scale: f64, title: &str) -> String {
        self.flush();
        debug_assert!(self.open.is_empty());
        let mut svg = String::with_capacity(self.out.len() + 600);
        let _ = write!(
            svg,
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">\n<title>{t}</title>\n",
            w = width,
            h = height,
            t = escape(title)
        );
        let transform = if scale == 1.0 { String::new() } else { format!(" transform=\"scale({scale:.6})\"") };
        let _ = write!(svg, "<g fill=\"none\" stroke=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{transform}>\n", INK.hex());
        svg.push_str(&self.out);
        svg.push_str("</g>\n</svg>\n");
        svg
    }

    // ------------------------------------------------------------------
    // The painted area
    // ------------------------------------------------------------------

    fn map(&self, p: P) -> P {
        let m = &self.matrix;
        [m[0] * p[0] + m[2] * p[1] + m[4], m[1] * p[0] + m[3] * p[1] + m[5]]
    }

    /// Notes a painted box given in the current coordinates.
    fn note(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        if !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()) {
            return;
        }
        let corners = [self.map([x0, y0]), self.map([x1, y0]), self.map([x1, y1]), self.map([x0, y1])];
        let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for c in corners {
            b = [b[0].min(c[0]), b[1].min(c[1]), b[2].max(c[0]), b[3].max(c[1])];
        }
        if let Some(clip) = self.clip {
            b = [b[0].max(clip[0]), b[1].max(clip[1]), b[2].min(clip[2]), b[3].min(clip[3])];
            if b[0] > b[2] || b[1] > b[3] {
                return;
            }
        }
        self.bounds = Some(match self.bounds {
            Some(o) => [o[0].min(b[0]), o[1].min(b[1]), o[2].max(b[2]), o[3].max(b[3])],
            None => b,
        });
    }

    fn note_points(&mut self, pts: &[P], pad: f64) {
        if pts.is_empty() {
            return;
        }
        let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for p in pts {
            b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
        }
        self.note(b[0] - pad, b[1] - pad, b[2] + pad, b[3] + pad);
    }

    // ------------------------------------------------------------------
    // Paths
    // ------------------------------------------------------------------

    fn flush(&mut self) {
        if let Some(batch) = self.batch.take() {
            self.out.push_str("<path d=\"");
            self.out.push_str(&batch.d);
            self.out.push('"');
            if batch.color != INK {
                let _ = write!(self.out, " stroke=\"{}\"", batch.color.hex());
            }
            self.out.push_str(" stroke-width=\"");
            num(&mut self.out, batch.width);
            self.out.push_str("\"/>\n");
        }
    }

    /// The path data of the batch for this pen.
    fn batch(&mut self, width: f64, color: Rgb) -> &mut String {
        let same = matches!(&self.batch, Some(b) if b.width == width && b.color == color);
        if !same {
            self.flush();
            self.batch = Some(Batch { width, color, d: String::new() });
        }
        &mut self.batch.as_mut().expect("just set").d
    }

    fn paint(&mut self, fill: Option<Rgb>, stroke: Option<(f64, Rgb)>) {
        if let Some(fill) = fill {
            let _ = write!(self.out, " fill=\"{}\"", fill.hex());
        }
        match stroke {
            Some((width, color)) => {
                if color != INK {
                    let _ = write!(self.out, " stroke=\"{}\"", color.hex());
                }
                self.out.push_str(" stroke-width=\"");
                num(&mut self.out, width);
                self.out.push('"');
            }
            None => self.out.push_str(" stroke=\"none\""),
        }
    }

    /// TCPDF `PolyLine(…, 'D')`: an open line.
    pub fn polyline(&mut self, pts: &[P], width: f64, color: Rgb) {
        if pts.len() < 2 {
            return;
        }
        self.note_points(pts, width / 2.0);
        let d = self.batch(width, color);
        path_of(pts, d);
    }

    /// TCPDF `Line`.
    pub fn line(&mut self, a: P, b: P, width: f64, color: Rgb) {
        self.polyline(&[a, b], width, color);
    }

    /// TCPDF `Curve(…, 'D')`: one cubic Bézier curve.
    pub fn curve(&mut self, p: [P; 4], width: f64, color: Rgb) {
        self.note_points(&p, width / 2.0);
        let d = self.batch(width, color);
        d.push('M');
        num(d, p[0][0]);
        d.push(' ');
        num(d, p[0][1]);
        d.push('C');
        for (i, q) in p[1..].iter().enumerate() {
            if i > 0 {
                d.push(' ');
            }
            num(d, q[0]);
            d.push(' ');
            num(d, q[1]);
        }
    }

    /// TCPDF `Polygon` (closed) with style 'F', 'D' or 'DF'.
    pub fn polygon(&mut self, pts: &[P], fill: Option<Rgb>, stroke: Option<(f64, Rgb)>) {
        if pts.len() < 2 || (fill.is_none() && stroke.is_none()) {
            return;
        }
        self.flush();
        self.note_points(pts, stroke.map(|s| s.0 / 2.0).unwrap_or(0.0));
        self.out.push_str("<path d=\"");
        path_of(pts, &mut self.out);
        self.out.push_str("Z\"");
        self.paint(fill, stroke);
        self.out.push_str("/>\n");
    }

    /// TCPDF `Rect`. `opacity` is the alpha of TCPDF `SetAlpha`; `miter` keeps sharp corners
    /// (the state of TCPDF before the first pen with round joins is set).
    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, fill: Option<Rgb>, stroke: Option<(f64, Rgb)>, opacity: f64, miter: bool) {
        self.flush();
        let pad = stroke.map(|s| s.0 / 2.0).unwrap_or(0.0);
        self.note(x - pad, y - pad, x + w + pad, y + h + pad);
        self.out.push_str("<rect x=\"");
        num(&mut self.out, x);
        self.out.push_str("\" y=\"");
        num(&mut self.out, y);
        self.out.push_str("\" width=\"");
        num(&mut self.out, w.max(0.0));
        self.out.push_str("\" height=\"");
        num(&mut self.out, h.max(0.0));
        self.out.push('"');
        self.paint(fill, stroke);
        if opacity < 1.0 {
            let _ = write!(self.out, " {}=\"{opacity}\"", if fill.is_some() { "fill-opacity" } else { "stroke-opacity" });
        }
        if miter {
            self.out.push_str(" stroke-linejoin=\"miter\"");
        }
        self.out.push_str("/>\n");
    }

    /// TCPDF `Ellipse`; `angle` in degrees, counter-clockwise as in TCPDF.
    pub fn ellipse(&mut self, x: f64, y: f64, rx: f64, ry: f64, angle: f64, fill: Option<Rgb>, stroke: Option<(f64, Rgb)>, opacity: f64) {
        self.flush();
        let pad = rx.max(ry) + stroke.map(|s| s.0 / 2.0).unwrap_or(0.0);
        self.note(x - pad, y - pad, x + pad, y + pad);
        self.out.push_str("<ellipse cx=\"");
        num(&mut self.out, x);
        self.out.push_str("\" cy=\"");
        num(&mut self.out, y);
        self.out.push_str("\" rx=\"");
        num(&mut self.out, rx.abs());
        self.out.push_str("\" ry=\"");
        num(&mut self.out, ry.abs());
        self.out.push('"');
        self.paint(fill, stroke);
        if opacity < 1.0 {
            let _ = write!(self.out, " fill-opacity=\"{opacity}\"");
        }
        if angle != 0.0 && rx != ry {
            self.out.push_str(" transform=\"rotate(");
            num(&mut self.out, -angle);
            self.out.push(' ');
            num(&mut self.out, x);
            self.out.push(' ');
            num(&mut self.out, y);
            self.out.push_str(")\"");
        }
        self.out.push_str("/>\n");
    }

    /// TCPDF `Circle`.
    pub fn circle(&mut self, x: f64, y: f64, r: f64, fill: Option<Rgb>, stroke: Option<(f64, Rgb)>) {
        self.ellipse(x, y, r, r, 0.0, fill, stroke, 1.0);
    }

    // ------------------------------------------------------------------
    // Text
    // ------------------------------------------------------------------

    /// Text with its baseline at `y`, aligned at `x` (TCPDF `Text` with `calign = 'L'`).
    /// `halo` paints the glyphs with an outline of this width in the same colour as well
    /// (TCPDF text rendering "fill, then stroke").
    pub fn text(&mut self, line: &Line, x: f64, y: f64, align: Align, color: Rgb, halo: Option<f64>) {
        if line.text.is_empty() {
            return;
        }
        self.flush();
        let w = line.width();
        let left = match align {
            Align::Centre => x - w / 2.0,
            Align::Right => x - w,
            Align::Left => x,
        };
        let size = line.size * PT;
        let (up, down, _) = line.face.metrics(size as f32);
        let pad = halo.unwrap_or(0.0) / 2.0;
        // The painted box is taken a little smaller than the line box: the ascender of the
        // font includes room for accents on capitals.
        self.note(left - pad, y - up as f64 * 0.8 - pad, left + w + pad, y + down as f64 * 0.8 + pad);
        self.out.push_str("<text xml:space=\"preserve\" x=\"");
        num(&mut self.out, left);
        self.out.push_str("\" y=\"");
        num(&mut self.out, y);
        let _ = write!(self.out, "\" font-size=\"{size:.3}\" {} font-kerning=\"none\" fill=\"{}\"", line.face.svg(), color.hex());
        if line.space != 0.0 {
            let _ = write!(self.out, " letter-spacing=\"{:.3}\"", line.space);
        }
        match halo {
            Some(width) => {
                let _ = write!(self.out, " stroke=\"{}\" stroke-width=\"{width:.3}\"", color.hex());
            }
            None => self.out.push_str(" stroke=\"none\""),
        }
        self.out.push('>');
        self.out.push_str(&escape(&line.text));
        self.out.push_str("</text>\n");
    }

    // ------------------------------------------------------------------
    // Rotation and clipping
    // ------------------------------------------------------------------

    /// TCPDF `StartTransform` + `Rotate`: `angle` in degrees counter-clockwise around (x, y).
    pub fn begin_rotate(&mut self, angle: f64, x: f64, y: f64) {
        self.flush();
        self.out.push_str("<g transform=\"rotate(");
        // Angles are written with more decimals than lengths: a cartouche is long.
        let _ = write!(self.out, "{:.4} ", -angle);
        num(&mut self.out, x);
        self.out.push(' ');
        num(&mut self.out, y);
        self.out.push_str(")\">\n");
        // The same rotation for the painted area.
        let (sin, cos) = (-angle).to_radians().sin_cos();
        let local = [cos, sin, -sin, cos, x - cos * x + sin * y, y - sin * x - cos * y];
        let m = self.matrix;
        self.open.push(Open::Rotate(m));
        self.matrix = [
            m[0] * local[0] + m[2] * local[1],
            m[1] * local[0] + m[3] * local[1],
            m[0] * local[2] + m[2] * local[3],
            m[1] * local[2] + m[3] * local[3],
            m[0] * local[4] + m[2] * local[5] + m[4],
            m[1] * local[4] + m[3] * local[5] + m[5],
        ];
    }

    /// TCPDF `StartTransform` + `Polygon(…, 'CNZ')`, or 'CEO' with `even_odd`: everything
    /// until `end()` is painted inside these closed outlines only.
    pub fn begin_clip(&mut self, rings: &[&[P]], even_odd: bool) {
        self.flush();
        self.next_id += 1;
        let _ = write!(self.out, "<clipPath id=\"k{}\"><path d=\"", self.next_id);
        let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for ring in rings {
            path_of(ring, &mut self.out);
            self.out.push('Z');
            for p in ring.iter() {
                let q = self.map(*p);
                b = [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])];
            }
        }
        self.out.push('"');
        if even_odd {
            self.out.push_str(" clip-rule=\"evenodd\"");
        }
        let _ = write!(self.out, "/></clipPath>\n<g clip-path=\"url(#k{})\">\n", self.next_id);
        self.open.push(Open::Clip(self.clip));
        self.clip = Some(match self.clip {
            Some(c) => [c[0].max(b[0]), c[1].max(b[1]), c[2].min(b[2]), c[3].min(b[3])],
            None => b,
        });
    }

    /// TCPDF `StopTransform`.
    pub fn end(&mut self) {
        self.flush();
        match self.open.pop() {
            Some(Open::Rotate(matrix)) => self.matrix = matrix,
            Some(Open::Clip(clip)) => self.clip = clip,
            None => return,
        }
        self.out.push_str("</g>\n");
    }
}
