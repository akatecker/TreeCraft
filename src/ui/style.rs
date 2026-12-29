//! Fonts, text sizes and the few colours TreeCraft sets itself.

use std::sync::Arc;

use egui::epaint::text::{FontTweak, VariationCoords};
use egui::{Color32, FontFamily, FontId, TextStyle};

const SEMIBOLD: &str = "semibold";
const BOLD: &str = "bold";

/// egui draws text a little lighter than the system, so the regular cut gets more weight.
const WEIGHT_REGULAR: f32 = 440.0;
const WEIGHT_SEMIBOLD: f32 = 600.0;
const WEIGHT_BOLD: f32 = 700.0;

pub const FONT_SIZE: f32 = 13.5;

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

fn weight(w: f32) -> FontTweak {
    FontTweak { coords: VariationCoords::new([(b"wght", w)]), ..Default::default() }
}

/// Loads the system fonts if available, plus semibold and bold cuts. The extra families
/// always exist (falling back to egui's own font), so using them never fails.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let fallback = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut semibold = fallback.clone();
    let mut bold = fallback;
    let try_load = |paths: &[std::path::PathBuf]| paths.iter().find_map(|p| std::fs::read(p).ok());
    let (prop, mono, semi_files, bold_files) = crate::platform::font_candidates();
    if let Some(bytes) = try_load(&prop) {
        let cut = |b: Vec<u8>, w: f32| Arc::new(egui::FontData::from_owned(b).tweak(weight(w)));
        let semi = try_load(&semi_files).map(|b| Arc::new(egui::FontData::from_owned(b)));
        let heavy = try_load(&bold_files).map(|b| Arc::new(egui::FontData::from_owned(b)));
        fonts.font_data.insert("system-semibold".into(), semi.unwrap_or_else(|| cut(bytes.clone(), WEIGHT_SEMIBOLD)));
        fonts.font_data.insert("system-bold".into(), heavy.unwrap_or_else(|| cut(bytes.clone(), WEIGHT_BOLD)));
        fonts.font_data.insert("system".into(), cut(bytes, WEIGHT_REGULAR));
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "system".into());
        semibold.insert(0, "system-semibold".into());
        bold.insert(0, "system-bold".into());
    }
    if let Some(bytes) = try_load(&mono) {
        fonts.font_data.insert("system-mono".into(), Arc::new(egui::FontData::from_owned(bytes)));
        fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "system-mono".into());
    }
    // Read once: the tests open many windows, and these files are large.
    static FALLBACK: std::sync::OnceLock<Vec<Vec<u8>>> = std::sync::OnceLock::new();
    for (i, bytes) in FALLBACK.get_or_init(|| crate::platform::fallback_fonts().iter().filter_map(|p| std::fs::read(p).ok()).collect()).iter().enumerate() {
        let name = format!("fallback-{i}");
        fonts.font_data.insert(name.clone(), Arc::new(egui::FontData::from_static(bytes)));
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push(name.clone());
        }
        semibold.push(name.clone());
        bold.push(name);
    }
    fonts.families.insert(FontFamily::Name(SEMIBOLD.into()), semibold);
    fonts.families.insert(FontFamily::Name(BOLD.into()), bold);
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context) {
    let fs = FONT_SIZE;
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, FontId::new(fs + 7.0, FontFamily::Name(BOLD.into()))),
            (TextStyle::Body, FontId::proportional(fs)),
            (TextStyle::Button, FontId::proportional(fs)),
            (TextStyle::Small, FontId::proportional(fs - 2.0)),
            (TextStyle::Monospace, FontId::monospace(fs - 1.0)),
        ]
        .into();
        style.spacing.button_padding = egui::vec2(8.0, 3.0);
        style.spacing.item_spacing = egui::vec2(7.0, 5.0);
        style.spacing.interact_size.y = 22.0;
    });
    ctx.style_mut_of(egui::Theme::Light, |style| {
        style.visuals.faint_bg_color = Color32::from_gray(245);
        style.visuals.widgets.noninteractive.fg_stroke.color = Color32::from_gray(30);
        style.visuals.widgets.inactive.fg_stroke.color = Color32::from_gray(30);
        style.visuals.hyperlink_color = Color32::from_rgb(20, 90, 190);
    });
    ctx.style_mut_of(egui::Theme::Dark, |style| {
        style.visuals.widgets.noninteractive.fg_stroke.color = Color32::from_gray(226);
        style.visuals.widgets.inactive.fg_stroke.color = Color32::from_gray(226);
        style.visuals.hyperlink_color = Color32::from_rgb(120, 175, 255);
    });
}

/// Colour for persons by sex (text accents and markers).
pub fn sex_color(sex: crate::model::Sex, dark: bool) -> Color32 {
    use crate::model::Sex;
    match (sex, dark) {
        (Sex::Male, false) => Color32::from_rgb(40, 100, 180),
        (Sex::Male, true) => Color32::from_rgb(120, 170, 240),
        (Sex::Female, false) => Color32::from_rgb(190, 60, 110),
        (Sex::Female, true) => Color32::from_rgb(240, 140, 180),
        (_, false) => Color32::from_gray(110),
        (_, true) => Color32::from_gray(170),
    }
}

pub const ERROR: Color32 = Color32::from_rgb(200, 50, 40);
/// Dark enough for text on white, light enough for text on black.
pub const WARNING: Color32 = Color32::from_rgb(180, 109, 0);
pub const OK: Color32 = Color32::from_rgb(40, 150, 70);
