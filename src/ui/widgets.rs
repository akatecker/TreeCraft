//! Small pieces used by several views.

use egui::{Color32, RichText, Sense, Stroke};

use super::{Action, View, style};
use crate::date::GedDate;
use crate::model::Tree;

/// Cuts a text to at most `max` characters.
pub fn shorten(text: &str, max: usize) -> String {
    let text = text.lines().next().unwrap_or("");
    if text.chars().count() <= max { text.to_string() } else { format!("{}…", text.chars().take(max.saturating_sub(1)).collect::<String>().trim_end()) }
}

/// A date as shown to the user ("12. März 1850", "um 1850").
pub fn show_date(value: &str) -> String {
    GedDate::parse(value).display()
}

/// A field for a date. What is typed is turned into a GEDCOM date when the field is left.
pub fn date_field(ui: &mut egui::Ui, value: &mut String, width: f32) -> egui::Response {
    let response = ui.add(egui::TextEdit::singleline(value).hint_text("Datum").desired_width(width));
    if response.lost_focus() {
        let normal = crate::date::normalise_input(value);
        if normal != *value {
            *value = normal;
        }
    }
    let date = GedDate::parse(value);
    if !value.trim().is_empty() && !date.is_valid() {
        response.clone().on_hover_text("Dieses Datum wird nicht als GEDCOM-Datum erkannt und als freier Text behalten.")
    } else if !value.trim().is_empty() {
        response.clone().on_hover_text(date.display())
    } else {
        response
    }
}

/// A link to a record with its title.
pub fn record_link(ui: &mut egui::Ui, tree: &Tree, xref: &str, actions: &mut Vec<Action>) -> egui::Response {
    let title = shorten(&tree.title(xref), 70);
    let response = ui.link(title).on_hover_text(format!("{} {xref}", tree.get(xref).map(|r| r.rtype.label()).unwrap_or("Fehlender Datensatz")));
    if response.clicked() {
        actions.push(Action::Go(View::Record(xref.to_string())));
    }
    response
}

/// Sex marker, name as link and life dates.
pub fn person_line(ui: &mut egui::Ui, tree: &Tree, xref: &str, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let sex = tree.person(xref).map(|p| p.sex).unwrap_or_default();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 14.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 3.5, style::sex_color(sex, ui.visuals().dark_mode));
        record_link(ui, tree, xref, actions);
        let span = tree.lifespan(xref);
        if !span.is_empty() {
            ui.label(RichText::new(span).weak());
        }
    });
}

pub fn section(ui: &mut egui::Ui, text: &str) {
    ui.add_space(10.0);
    ui.label(RichText::new(text).font(style::semibold(15.0)));
    ui.add_space(2.0);
}

/// A framed block with a title.
pub fn card<R>(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::group(ui.style())
        .corner_radius(6.0)
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Not justified: buttons keep their own width.
            ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                if !title.is_empty() {
                    ui.label(RichText::new(title).font(style::semibold(14.0)));
                    ui.add_space(4.0);
                }
                add(ui)
            })
            .inner
        })
        .inner
}

/// Horizontal bars: label, bar, number.
pub fn bars(ui: &mut egui::Ui, rows: &[(String, f64)], label_width: f32, color: Color32) {
    let max = rows.iter().map(|r| r.1).fold(0.0, f64::max).max(1.0);
    let width = (ui.available_width() - label_width - 60.0).clamp(60.0, 380.0);
    for (label, value) in rows {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(label_width, 16.0), Sense::hover());
            ui.painter().text(rect.right_center(), egui::Align2::RIGHT_CENTER, shorten(label, 28), egui::FontId::proportional(12.5), ui.visuals().text_color());
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width + 40.0, 16.0), Sense::hover());
            let mut bar = rect.shrink2(egui::vec2(0.0, 2.0));
            bar.set_width((width * (*value / max) as f32).max(if *value > 0.0 { 2.0 } else { 0.0 }));
            ui.painter().rect_filled(bar, 2.0, color);
            let text = if value.fract() == 0.0 { format!("{value:.0}") } else { format!("{value:.1}") };
            ui.painter().text(egui::pos2(bar.right() + 6.0, rect.center().y), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(11.5), ui.visuals().weak_text_color());
        });
    }
}

/// Vertical bars with labels below (for time series such as births per century).
pub fn columns(ui: &mut egui::Ui, rows: &[(String, Vec<(f64, Color32)>)], height: f32) {
    let n = rows.len().max(1) as f32;
    let width = ui.available_width().min(n * 64.0).max(120.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height + 18.0), Sense::hover());
    let painter = ui.painter();
    let max = rows.iter().flat_map(|r| r.1.iter().map(|v| v.0)).fold(0.0, f64::max).max(1.0);
    let slot = rect.width() / n;
    let base = rect.top() + height;
    painter.line_segment([egui::pos2(rect.left(), base), egui::pos2(rect.right(), base)], Stroke::new(1.0, ui.visuals().weak_text_color()));
    for (i, (label, values)) in rows.iter().enumerate() {
        let x0 = rect.left() + i as f32 * slot + slot * 0.12;
        let w = slot * 0.76 / values.len().max(1) as f32;
        for (j, (value, color)) in values.iter().enumerate() {
            let h = (height - 14.0) * (*value / max) as f32;
            let bar = egui::Rect::from_min_max(egui::pos2(x0 + j as f32 * w, base - h), egui::pos2(x0 + (j as f32 + 1.0) * w - 1.0, base));
            painter.rect_filled(bar, 1.5, *color);
            if *value > 0.0 {
                painter.text(egui::pos2(bar.center().x, bar.top() - 1.0), egui::Align2::CENTER_BOTTOM, format!("{value:.0}"), egui::FontId::proportional(10.0), ui.visuals().weak_text_color());
            }
        }
        painter.text(egui::pos2(rect.left() + (i as f32 + 0.5) * slot, base + 3.0), egui::Align2::CENTER_TOP, label, egui::FontId::proportional(11.0), ui.visuals().text_color());
    }
}

/// A number with a caption, for the overview.
pub fn figure(ui: &mut egui::Ui, value: &str, caption: &str) -> egui::Response {
    egui::Frame::group(ui.style())
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_min_width(96.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(value).font(style::bold(20.0)));
                ui.label(RichText::new(caption).small().weak());
            });
        })
        .response
}

pub const MALE: Color32 = Color32::from_rgb(118, 158, 208);
pub const FEMALE: Color32 = Color32::from_rgb(214, 140, 166);
pub const ACCENT: Color32 = Color32::from_rgb(92, 142, 120);
