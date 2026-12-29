//! The fonts that come with TreeCraft for the decorated reports: EB Garamond and Pinyon
//! Script (both under the SIL Open Font License, see `assets/fonts`).
//!
//! They are part of the program, so a report looks the same on every computer, and their
//! widths are known here, so a layout can be computed before anything is drawn.

use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Face {
    Regular,
    Italic,
    SemiBold,
    SemiBoldItalic,
    /// Pinyon Script, a copperplate hand.
    Script,
}

impl Face {
    pub const ALL: [Face; 5] = [Face::Regular, Face::Italic, Face::SemiBold, Face::SemiBoldItalic, Face::Script];

    /// The font file.
    pub fn data(self) -> &'static [u8] {
        match self {
            Face::Regular => include_bytes!("../assets/fonts/EBGaramond-Regular.ttf"),
            Face::Italic => include_bytes!("../assets/fonts/EBGaramond-Italic.ttf"),
            Face::SemiBold => include_bytes!("../assets/fonts/EBGaramond-SemiBold.ttf"),
            Face::SemiBoldItalic => include_bytes!("../assets/fonts/EBGaramond-SemiBoldItalic.ttf"),
            Face::Script => include_bytes!("../assets/fonts/PinyonScript-Regular.ttf"),
        }
    }

    /// The attributes that select this face in an SVG text element.
    pub fn svg(self) -> &'static str {
        match self {
            Face::Regular => "font-family=\"EB Garamond\"",
            Face::Italic => "font-family=\"EB Garamond\" font-style=\"italic\"",
            Face::SemiBold => "font-family=\"EB Garamond\" font-weight=\"600\"",
            Face::SemiBoldItalic => "font-family=\"EB Garamond\" font-weight=\"600\" font-style=\"italic\"",
            Face::Script => "font-family=\"Pinyon Script\"",
        }
    }

    fn parsed(self) -> &'static ttf_parser::Face<'static> {
        static FACES: [OnceLock<ttf_parser::Face<'static>>; 5] = [const { OnceLock::new() }; 5];
        FACES[self as usize].get_or_init(|| ttf_parser::Face::parse(self.data(), 0).expect("the fonts of the program can be read"))
    }

    /// The width of a text at this font size (same unit as the size). Kerning is left out,
    /// so the drawn text can be a little narrower.
    pub fn width(self, text: &str, size: f32) -> f32 {
        let face = self.parsed();
        let known = |c: char| face.glyph_index(c).and_then(|g| face.glyph_hor_advance(g));
        let units: u32 = text.chars().filter_map(known).map(u32::from).sum();
        let width = units as f32 * size / face.units_per_em() as f32;
        // With a letter the font does not have, the renderer sets the whole text in another
        // font if that one has all of it: about as wide as in the charts.
        if text.chars().all(|c| known(c).is_some()) { width } else { width.max(crate::chart::text_width(text, size, false)) }
    }

    /// This face, or the italic for a text the copperplate hand cannot write (Cyrillic).
    pub fn fitting(self, text: &str) -> Face {
        let writes = |face: Face| text.chars().all(|c| face.has(c));
        if self == Face::Script && !writes(self) && writes(Face::Italic) { Face::Italic } else { self }
    }

    /// Whether the font has a glyph for this character.
    pub fn has(self, c: char) -> bool {
        self.parsed().glyph_index(c).is_some()
    }

    /// Height above the baseline, depth below it (positive) and the height of capital
    /// letters, for this font size.
    pub fn metrics(self, size: f32) -> (f32, f32, f32) {
        let face = self.parsed();
        let em = face.units_per_em() as f32;
        let cap = face.capital_height().map(|c| c as f32).unwrap_or(face.ascender() as f32 * 0.66);
        (face.ascender() as f32 * size / em, -(face.descender() as f32) * size / em, cap * size / em)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fonts_are_there_and_measure_text() {
        for face in Face::ALL {
            assert!(face.width("Baumgartner", 10.0) > 20.0, "{face:?}");
            assert!(face.has('ř') || face == Face::Script, "{face:?}");
        }
        assert_eq!([Face::Script.fitting("Família Őry"), Face::Script.fitting("Родина Коваль"), Face::Script.fitting("歐陽")], [Face::Script, Face::Italic, Face::Script]);
        // TCPDF gives 200/1000 for a blank and 692/1000 for "A" in EB Garamond Regular.
        assert!((Face::Regular.width(" ", 1000.0) - 200.0).abs() < 0.5);
        assert!((Face::Regular.width("A", 1000.0) - 692.0).abs() < 0.5);
        // Letters that come from another font count with their real width, not half of it.
        assert!(Face::Script.width("歐陽歐陽", 100.0) >= 400.0);
        assert!(Face::Script.width("Familie 歐陽", 100.0) > 200.0 + Face::Script.width("Familie ", 100.0));
        let (up, down, cap) = Face::Regular.metrics(1000.0);
        assert!(up > 900.0 && down > 200.0 && (cap - 658.0).abs() < 20.0, "{up} {down} {cap}");
    }
}
