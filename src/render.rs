//! Charts as files: SVG, PDF (vector, fonts embedded) and PNG.

use crate::i18n::{t, tf};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use svg2pdf::usvg;

use crate::chart::{self, Scene};

/// The largest picture that is made (as many pixels as 16000 × 5000): it needs 320 MB of
/// memory while it is drawn.
pub const MAX_PIXELS: u64 = 80_000_000;
/// The longest side of a picture; many programs do not open larger ones.
const MAX_SIDE: f32 = 16_000.0;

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
                    keep_in_memory(&mut db, family);
                    break;
                }
            }
            Arc::new(db)
        })
        .clone()
}

/// Holds the files of a font in memory. Otherwise the file is opened anew for every single
/// letter, and the PDF of a chart of some hundred persons takes many seconds.
fn keep_in_memory(db: &mut usvg::fontdb::Database, family: &str) {
    use usvg::fontdb::{FaceInfo, Source};
    let faces: Vec<FaceInfo> = db.faces().filter(|f| f.families.iter().any(|(name, _)| name == family)).cloned().collect();
    let mut files: HashMap<PathBuf, Arc<Vec<u8>>> = HashMap::new();
    for face in faces {
        let Source::File(path) = &face.source else { continue };
        if !files.contains_key(path) {
            let Ok(data) = std::fs::read(path) else { continue };
            files.insert(path.clone(), Arc::new(data));
        }
        let source = Source::Binary(files[path].clone());
        db.remove_face(face.id);
        db.push_face_info(FaceInfo { source, ..face });
    }
}

/// What is known about the fonts for letters that the font of the drawing does not have.
#[derive(Default)]
struct Known {
    found: HashMap<char, Option<usvg::fontdb::ID>>,
    /// Fonts that broke off the reading of a drawing when they were used for this letter.
    broken: HashSet<(char, usvg::fontdb::ID)>,
}

fn known() -> MutexGuard<'static, Known> {
    static KNOWN: OnceLock<Mutex<Known>> = OnceLock::new();
    KNOWN.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner())
}

thread_local! {
    /// The font `fallback` gave last on this thread, and for which letter.
    static LAST: Cell<Option<(char, usvg::fontdb::ID)>> = const { Cell::new(None) };
}

/// Finds the font for a letter that the font of the drawing does not have. All fonts of the
/// computer have to be looked through for that, so the answer is remembered.
fn fallback(c: char, used: &[usvg::fontdb::ID], db: &mut Arc<usvg::fontdb::Database>) -> Option<usvg::fontdb::ID> {
    let id = look_for(c, used, db);
    LAST.set(id.map(|id| (c, id)));
    id
}

fn look_for(c: char, used: &[usvg::fontdb::ID], db: &usvg::fontdb::Database) -> Option<usvg::fontdb::ID> {
    let (remembered, broken) = {
        let known = known();
        (known.found.get(&c).copied(), known.broken.iter().filter(|b| b.0 == c).map(|b| b.1).collect::<Vec<_>>())
    };
    match remembered {
        Some(None) => None,
        Some(Some(id)) if !used.contains(&id) => Some(id),
        _ => {
            // Pictures first in the font made for them. The "last resort" of macOS claims to
            // have every letter and shows a box for each: it would blot out the whole text.
            let named = |face: &usvg::fontdb::FaceInfo, names: &[&str]| face.families.iter().any(|(name, _)| names.contains(&name.trim_start_matches('.')));
            let has = |face: &&usvg::fontdb::FaceInfo| !used.contains(&face.id) && !broken.contains(&face.id) && !named(face, &["LastResort"]) && db.with_face_data(face.id, |data, index| ttf_parser::Face::parse(data, index).is_ok_and(|f| f.glyph_index(c).is_some())).unwrap_or(false);
            let emoji = ["Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji"];
            let id = db.faces().filter(|f| c >= '\u{1F000}' && named(f, &emoji)).find(has).or_else(|| db.faces().find(has)).map(|face| face.id);
            known().found.entry(c).or_insert(id);
            id
        }
    }
}

/// With some fonts of Windows usvg panics at Hebrew letters (it expects the letters in another
/// order). Such a font is left out for the letter, and the drawing is read again with the next
/// one. `None` if it is not the fault of a font.
fn without_broken_fonts<T>(read: impl Fn() -> T) -> Option<T> {
    for _ in 0..50 {
        LAST.set(None);
        if let Ok(done) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(&read)) {
            return Some(done);
        }
        let (c, id) = LAST.get()?;
        let mut known = known();
        known.broken.insert((c, id));
        known.found.remove(&c);
    }
    None
}

/// Reads an SVG drawing the way it is read for the PDF and the picture.
pub fn parse(svg: &str) -> Result<usvg::Tree, String> {
    let read = || {
        let font_resolver = usvg::FontResolver { select_fallback: Box::new(fallback), ..usvg::FontResolver::default() };
        let options = usvg::Options { fontdb: fonts(), font_resolver, ..usvg::Options::default() };
        usvg::Tree::from_str(svg, &options).map_err(|e| e.to_string())
    };
    without_broken_fonts(read).unwrap_or_else(|| Err("usvg".into())).map_err(|e| tf!("Die Zeichnung konnte nicht gelesen werden: {e}"))
}

/// A PDF with one page. `page` is the paper size in mm (the chart is scaled to fit);
/// without it the page is as large as the chart.
pub fn pdf(scene: &Scene, page: Option<(f32, f32)>) -> Result<Vec<u8>, String> {
    let tree = parse(&chart::to_svg(scene, page, false, true))?;
    // SVG sizes are in CSS pixels (96 per inch); a PDF counts in points (72 per inch).
    let page_options = svg2pdf::PageOptions { dpi: 96.0 };
    svg2pdf::to_pdf(&tree, svg2pdf::ConversionOptions::default(), page_options).map_err(|e| tf!("Das PDF konnte nicht erzeugt werden: {e}"))
}

/// A PNG picture; `scale` 2.0 gives twice the resolution of the screen drawing. Very large
/// charts are drawn smaller, within what a picture can hold.
pub fn png(scene: &Scene, scale: f32) -> Result<Vec<u8>, String> {
    let tree = parse(&chart::to_svg(scene, None, true, true))?;
    picture(&tree, scale)
}

/// Draws at this scale, or smaller if that would be more than `MAX_SIDE` or `MAX_PIXELS`.
fn picture(tree: &usvg::Tree, scale: f32) -> Result<Vec<u8>, String> {
    pixels(tree, scale)?.encode_png().map_err(|e| tf!("Das Bild konnte nicht geschrieben werden: {e}"))
}

/// The drawing in pixels, on white.
pub(crate) fn pixels(tree: &usvg::Tree, scale: f32) -> Result<resvg::tiny_skia::Pixmap, String> {
    let size = tree.size();
    let longest = size.width().max(size.height());
    let scale = scale.min(MAX_SIDE / longest).min((MAX_PIXELS as f32 * 0.99 / size.width() / size.height()).sqrt());
    // Whole pixels, with the drawing stretched to fill them: no empty line at the edge.
    let (w, h) = (((size.width() * scale).round() as u32).max(1), ((size.height() * scale).round() as u32).max(1));
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h).ok_or(t!("Das Bild ist zu groß."))?;
    pixmap.fill(resvg::tiny_skia::Color::WHITE);
    resvg::render(tree, resvg::tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height()), &mut pixmap.as_mut());
    Ok(pixmap)
}

/// A PDF from a finished SVG drawing (the decorated reports). The page is as large as the
/// drawing says (`width`/`height` in mm).
pub fn pdf_from_svg(svg: &str) -> Result<Vec<u8>, String> {
    let tree = parse(svg)?;
    svg2pdf::to_pdf(&tree, svg2pdf::ConversionOptions::default(), svg2pdf::PageOptions { dpi: 96.0 }).map_err(|e| tf!("Das PDF konnte nicht erzeugt werden: {e}"))
}

/// A PNG picture of a finished SVG drawing, at most `max_side` pixels wide or high.
pub fn png_from_svg(svg: &str, max_side: u32) -> Result<Vec<u8>, String> {
    let tree = parse(svg)?;
    picture(&tree, max_side as f32 / tree.size().width().max(tree.size().height()))
}

pub fn svg(scene: &Scene) -> String {
    chart::to_svg(scene, None, true, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    #[test]
    fn a_font_that_breaks_the_drawing_is_replaced_by_another() {
        let find = || fallback('Ω', &[], &mut fonts());
        let first = find().expect("a font with Greek letters");
        let other = without_broken_fonts(|| {
            let id = find();
            assert_ne!(id, Some(first), "this font breaks the drawing");
            id
        });
        assert!(other.flatten().is_some_and(|id| id != first));
        assert_ne!(find(), Some(first), "it is remembered");
        assert_eq!(without_broken_fonts(|| if true { panic!("not the fault of a font") }), None);
    }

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

    /// One emoji or a letter that no font has must not turn the whole name into boxes.
    #[test]
    fn a_strange_letter_does_not_blot_out_the_others() {
        let glyphs = |text: &str| -> usize {
            let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"900\" height=\"60\"><text x=\"5\" y=\"40\" font-size=\"20\" font-family=\"sans-serif\">{}</text></svg>", chart::esc(text));
            let tree = parse(&svg).unwrap();
            let usvg::Node::Text(text) = &tree.root().children()[0] else { panic!("no text") };
            text.layouted().iter().flat_map(|span| &span.positioned_glyphs).filter(|g| g.id.0 != 0).map(|g| g.text.chars().filter(|c| c.is_ascii_alphabetic()).count()).sum()
        };
        for text in ["Anna 👨‍👩‍👧‍👦 Huber", "Anna 🎄 Huber", "Anna \u{E000} Huber", "Anna \u{10FFFD} Huber"] {
            assert_eq!(glyphs(text), 9, "{text:?}");
        }
    }

    #[test]
    fn a_picture_never_gets_larger_than_allowed() {
        for (w, h, scale) in [(20_000, 20_000, 2.0), (100_000, 50, 1.0), (50, 3_000_000, 4.0), (10, 10, 1.0)] {
            let tree = parse(&format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\"><rect width=\"5\" height=\"5\"/></svg>")).unwrap();
            let png = picture(&tree, scale).unwrap();
            let side = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as u64;
            assert!(side(16) * side(20) <= MAX_PIXELS && side(16) <= 16_000 && side(20) <= 16_000, "{w} × {h}: {} × {}", side(16), side(20));
        }
    }
}
