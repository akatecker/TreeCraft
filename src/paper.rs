//! Paper for the large reports: sheets for the roll of a plotter.
//!
//! A plotter leaves a margin blank at every edge and puts it *inside* the page it is given:
//! what lies there is cut off, and a page narrower than the roll is pushed to one edge of
//! the paper. So the page of a roll format is exactly as wide as the roll, the drawing of
//! the nearest A format is enlarged into it, and what must be printed stays clear of the
//! edge. (This is how the sheets for the 914 mm roll were made from the A0 sheets of the
//! webtrees module before.)

use crate::i18n::t;
/// What the plotter leaves blank at each edge of the page.
pub const PRINTER_MARGIN_MM: f64 = 5.0;
/// Room between that margin and the ornamental frame of a drawing.
pub const FRAME_RESERVE_MM: f64 = 3.0;

/// The widths of the rolls offered: 36 and 24 inches.
pub const ROLL_WIDE_MM: f64 = 914.0;
pub const ROLL_NARROW_MM: f64 = 610.0;

/// A page for a roll and the factor by which the drawing of the A format grows into it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RollSheet {
    /// Across the roll: its whole width.
    pub short: f64,
    /// Along the roll, in whole mm (rounded up, so that the gap is kept).
    pub long: f64,
    pub scale: f64,
}

/// The page for a roll of this width that takes the drawing of the sheet `base` (short and
/// long side in mm) as large as possible: the line `frame` mm inside the edge of that sheet
/// comes to lie `gap` mm inside the edge of the page.
pub fn roll_sheet(roll_width: f64, base: (f64, f64), frame: f64, gap: f64) -> RollSheet {
    let scale = (roll_width - 2.0 * gap) / (base.0 - 2.0 * frame);
    RollSheet { short: roll_width, long: ((base.1 - 2.0 * frame) * scale + 2.0 * gap - 1e-6).ceil(), scale }
}

/// Puts a drawing (an SVG whose `width` and `height` are mm and whose units are mm) enlarged
/// by `scale` into the middle of a page of `width` × `height` mm; the page is filled with
/// `background` (a colour as in SVG) up to its edge.
pub fn enlarge(svg: &str, width: f64, height: f64, scale: f64, background: &str) -> Result<String, String> {
    let problem = || t!("Die Zeichnung ließ sich nicht auf das Rollenformat bringen.").to_string();
    let start = svg.find("<svg").ok_or_else(problem)?;
    let open_end = start + svg[start..].find('>').ok_or_else(problem)?;
    let close = svg.rfind("</svg>").ok_or_else(problem)?;
    let head = &svg[start..open_end];
    let side = |name: &str| -> Option<f64> {
        let rest = &head[head.find(&format!(" {name}=\""))? + name.len() + 3..];
        rest[..rest.find('"')?].trim_end_matches("mm").parse().ok()
    };
    let (w, h) = (side("width").ok_or_else(problem)?, side("height").ok_or_else(problem)?);
    let (x, y) = ((width - w * scale) / 2.0, (height - h * scale) / 2.0);
    let mut out = String::with_capacity(svg.len() + 400);
    out.push_str(&format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}mm\" height=\"{height}mm\" viewBox=\"0 0 {width} {height}\">\n"));
    out.push_str(&format!("<rect width=\"{width}\" height=\"{height}\" fill=\"{background}\"/>\n"));
    out.push_str(&format!("<g transform=\"translate({x:.4} {y:.4}) scale({scale:.6})\">"));
    out.push_str(&svg[open_end + 1..close]);
    out.push_str("</g>\n</svg>\n");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_is_as_wide_as_the_roll() {
        // The A0 engraving, whose frame begins 7 mm inside the sheet, with the frame 8 mm
        // inside the page: the sheets printed before (1291.9 × 914 mm, factor 1.0859).
        let sheet = roll_sheet(ROLL_WIDE_MM, (841.0, 1189.0), 7.0, PRINTER_MARGIN_MM + FRAME_RESERVE_MM);
        assert_eq!((sheet.short, sheet.long), (914.0, 1292.0));
        assert!((sheet.scale - 1.08585).abs() < 0.00001, "{}", sheet.scale);
        let narrow = roll_sheet(ROLL_NARROW_MM, (594.0, 841.0), 7.0, 8.0);
        assert_eq!((narrow.short, narrow.long), (610.0, 863.0));
        // A whole sheet inside the margin of the plotter.
        let whole = roll_sheet(ROLL_WIDE_MM, (841.0, 1189.0), 0.0, PRINTER_MARGIN_MM);
        assert_eq!((whole.short, whole.long), (914.0, 1289.0));
        assert!(whole.scale * 841.0 <= 904.0 + 1e-9);
    }

    #[test]
    fn a_drawing_is_enlarged_into_the_middle_of_the_page() {
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1189mm\" height=\"841mm\" viewBox=\"0 0 1189 841\">\n<title>T</title>\n<g><rect width=\"1189\" height=\"841\"/></g>\n</svg>\n";
        let sheet = roll_sheet(ROLL_WIDE_MM, (841.0, 1189.0), 7.0, 8.0);
        let out = enlarge(svg, sheet.long, sheet.short, sheet.scale, "#ffffff").unwrap();
        assert!(out.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1292mm\" height=\"914mm\" viewBox=\"0 0 1292 914\">\n<rect width=\"1292\" height=\"914\" fill=\"#ffffff\"/>\n<g transform=\"translate(0.4"), "{}", &out[..260]);
        assert!(out.contains("scale(1.085852)\">\n<title>T</title>\n<g><rect width=\"1189\" height=\"841\"/></g>\n</g>\n</svg>\n"), "{out}");
        assert!(enlarge("<p>", 1.0, 1.0, 1.0, "#fff").is_err());
    }
}
