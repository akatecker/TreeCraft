//! Charts as files: SVG, PDF (vector, fonts embedded) and PNG.

use std::sync::{Arc, OnceLock};

use svg2pdf::usvg;

use crate::chart::{self, Scene};

/// The fonts of the system, read once.
fn fonts() -> Arc<usvg::fontdb::Database> {
    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            let mut db = usvg::fontdb::Database::new();
            db.load_system_fonts();
            // The fonts of the decorated reports are part of the program.
            for face in crate::fonts::Face::ALL {
                db.load_font_data(face.data().to_vec());
            }
            // What "sans-serif" means if none of the named fonts exists.
            for family in ["Helvetica Neue", "Helvetica", "Arial", "Segoe UI", "Liberation Sans", "DejaVu Sans"] {
                if db.faces().any(|f| f.families.iter().any(|(name, _)| name == family)) {
                    db.set_sans_serif_family(family);
                    break;
                }
            }
            Arc::new(db)
        })
        .clone()
}

fn parse(svg: &str) -> Result<usvg::Tree, String> {
    let options = usvg::Options { fontdb: fonts(), ..usvg::Options::default() };
    usvg::Tree::from_str(svg, &options).map_err(|e| format!("Die Zeichnung konnte nicht gelesen werden: {e}"))
}

/// A PDF with one page. `page` is the paper size in mm (the chart is scaled to fit);
/// without it the page is as large as the chart.
pub fn pdf(scene: &Scene, page: Option<(f32, f32)>) -> Result<Vec<u8>, String> {
    let tree = parse(&chart::to_svg(scene, page, false, true))?;
    // SVG sizes are in CSS pixels (96 per inch); a PDF counts in points (72 per inch).
    let page_options = svg2pdf::PageOptions { dpi: 96.0 };
    svg2pdf::to_pdf(&tree, svg2pdf::ConversionOptions::default(), page_options).map_err(|e| format!("Das PDF konnte nicht erzeugt werden: {e}"))
}

/// A PNG picture; `scale` 2.0 gives twice the resolution of the screen drawing.
pub fn png(scene: &Scene, scale: f32) -> Result<Vec<u8>, String> {
    let tree = parse(&chart::to_svg(scene, None, true, true))?;
    let size = tree.size();
    let mut scale = scale;
    // Keep very large charts within what a picture can hold.
    let longest = size.width().max(size.height()) * scale;
    if longest > 16000.0 {
        scale *= 16000.0 / longest;
    }
    // Whole pixels, with the drawing stretched to fill them: no empty line at the edge.
    let (w, h) = (((size.width() * scale).round() as u32).max(1), ((size.height() * scale).round() as u32).max(1));
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h).ok_or("Das Bild ist zu groß.")?;
    pixmap.fill(resvg::tiny_skia::Color::WHITE);
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height()), &mut pixmap.as_mut());
    pixmap.encode_png().map_err(|e| format!("Das Bild konnte nicht geschrieben werden: {e}"))
}

/// A PDF from a finished SVG drawing (the decorated reports). The page is as large as the
/// drawing says (`width`/`height` in mm).
pub fn pdf_from_svg(svg: &str) -> Result<Vec<u8>, String> {
    let tree = parse(svg)?;
    svg2pdf::to_pdf(&tree, svg2pdf::ConversionOptions::default(), svg2pdf::PageOptions { dpi: 96.0 }).map_err(|e| format!("Das PDF konnte nicht erzeugt werden: {e}"))
}

/// A PNG picture of a finished SVG drawing, at most `max_side` pixels wide or high.
pub fn png_from_svg(svg: &str, max_side: u32) -> Result<Vec<u8>, String> {
    let tree = parse(svg)?;
    let size = tree.size();
    let scale = max_side as f32 / size.width().max(size.height());
    // Whole pixels, with the drawing stretched to fill them: no empty line at the edge.
    let (w, h) = (((size.width() * scale).round() as u32).max(1), ((size.height() * scale).round() as u32).max(1));
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h).ok_or("Das Bild ist zu groß.")?;
    pixmap.fill(resvg::tiny_skia::Color::WHITE);
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height()), &mut pixmap.as_mut());
    pixmap.encode_png().map_err(|e| format!("Das Bild konnte nicht geschrieben werden: {e}"))
}

pub fn svg(scene: &Scene) -> String {
    chart::to_svg(scene, None, true, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    #[test]
    fn the_fonts_of_the_program_are_used() {
        let mut svg = String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"120mm\" height=\"60mm\" viewBox=\"0 0 120 60\"><rect width=\"120\" height=\"60\" fill=\"#f4ecd8\"/>");
        for (i, face) in crate::fonts::Face::ALL.into_iter().enumerate() {
            svg.push_str(&format!("<text x=\"5\" y=\"{}\" font-size=\"7\" {}>Václav Dvořák 1798 Größe</text>", 10 + 10 * i, face.svg()));
        }
        svg.push_str("</svg>");
        let pdf = pdf_from_svg(&svg).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        for name in ["EBGaramond-Regular", "EBGaramond-Italic", "EBGaramond-SemiBold", "PinyonScript"] {
            assert!(text.contains(name), "{name} is not in the PDF");
        }
        let png = png_from_svg(&svg, 1200).unwrap();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
        if let Some(dir) = std::env::var_os("TREECRAFT_TEST_OUT").map(std::path::PathBuf::from) {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("schriften.png"), &png).unwrap();
            std::fs::write(dir.join("schriften.pdf"), &pdf).unwrap();
        }
    }

    #[test]
    fn demo_charts_become_pdf_and_png() {
        let store = Store::open_in_memory().unwrap();
        let id = store.import("d", "D", include_bytes!("../assets/beispiel.ged"), "").unwrap().tree_id;
        let tree = store.load(id).unwrap();
        let out = std::env::var_os("TREECRAFT_TEST_OUT").map(std::path::PathBuf::from);
        let path = crate::relation::find(&tree, "I10", "I33").unwrap();
        for (name, scene) in [
            ("ahnen", chart::ancestors(&tree, "I30", 6)),
            ("nachkommen", chart::descendants(&tree, "I1", 9)),
            ("faecher", chart::fan(&tree, "I30", 7, 240.0)),
            ("zeitfaecher", chart::time_fan(&tree, "I30", 7, 210.0, true)),
            ("zeitfaecher-rund", chart::time_fan(&tree, "I30", 5, 360.0, true)),
            ("kompakt", chart::compact(&tree, "I30")),
            ("verwandtschaft", chart::relationship(&tree, &path)),
        ] {
            let pdf_bytes = pdf(&scene, Some((297.0, 210.0))).unwrap();
            assert!(pdf_bytes.starts_with(b"%PDF-"), "{name}");
            // Text is kept as text with an embedded font, not turned into outlines only.
            assert!(pdf_bytes.windows(9).any(|w| w == b"/FontFile") || pdf_bytes.windows(5).any(|w| w == b"/Font"), "{name}: no font in the PDF");
            let png_bytes = png(&scene, 1.0).unwrap();
            assert!(png_bytes.starts_with(&[0x89, b'P', b'N', b'G']), "{name}");
            let natural = pdf(&scene, None).unwrap();
            assert!(natural.starts_with(b"%PDF-"));
            if let Some(dir) = &out {
                std::fs::create_dir_all(dir).unwrap();
                std::fs::write(dir.join(format!("{name}.pdf")), &pdf_bytes).unwrap();
                std::fs::write(dir.join(format!("{name}.png")), &png_bytes).unwrap();
                std::fs::write(dir.join(format!("{name}.svg")), svg(&scene)).unwrap();
            }
        }
    }
}
