//! Decorated reports for a sheet of paper: the engraved family tree and the old map.
//!
//! Both are drawings made in one piece (`crate::kupferstich`, `crate::oldmap`). The window
//! shows a picture of the sheet and writes it as PDF, PNG or SVG.

use crate::i18n::{mark, t, tf, tr};
use std::sync::mpsc::{Receiver, channel};

use egui::{Color32, Pos2, RichText, Sense, Vec2};

use super::charts::Format;
use super::{Action, App, PickTarget, View, style, widgets};
use crate::model::RecordType;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum PrintKind {
    Engraving,
    OldMap,
}

impl PrintKind {
    pub const ALL: [PrintKind; 2] = [PrintKind::Engraving, PrintKind::OldMap];

    pub fn label(self) -> &'static str {
        match self {
            PrintKind::Engraving => t!("Kupferstich-Stammbaum"),
            PrintKind::OldMap => t!("Alte Landkarte"),
        }
    }
}

/// The longest side of the picture shown in the window, in pixels.
const PREVIEW_SIDE: u32 = 3200;
/// The longest side of a PNG file.
const PNG_SIDE: u32 = 7000;

type Picture = Result<egui::ColorImage, String>;

#[derive(Default)]
pub struct PrintState {
    pub engraving: crate::kupferstich::Options,
    pub oldmap: crate::oldmap::Options,
    /// What the drawing was made for.
    key: String,
    /// The drawing as SVG, or why there is none.
    svg: Option<Result<String, String>>,
    /// The picture of the drawing is being made for this key.
    pending: Option<(String, Receiver<Picture>)>,
    picture: Option<Result<egui::TextureHandle, String>>,
    zoom: f32,
    offset: Vec2,
    fit: bool,
    /// Title and subtitle as typed; they go into the drawing when the field is left.
    title: String,
    subtitle: String,
    map_title: String,
    map_subtitle: String,
}

impl PrintState {
    /// Titles typed for one tree have no business on the sheet of another.
    pub fn forget_tree(&mut self) {
        for text in [&mut self.title, &mut self.subtitle, &mut self.map_title, &mut self.map_subtitle, &mut self.engraving.title, &mut self.engraving.subtitle, &mut self.oldmap.title, &mut self.oldmap.subtitle] {
            text.clear();
        }
    }
}

/// The paper size of a drawing in mm, from its `width` and `height`.
pub fn paper_size(svg: &str) -> Option<(f32, f32)> {
    let head = &svg[..svg.find('>')?];
    let side = |name: &str| {
        let rest = &head[head.find(&format!(" {name}=\""))? + name.len() + 3..];
        rest[..rest.find('"')?].trim_end_matches("mm").parse::<f32>().ok()
    };
    Some((side("width")?, side("height")?))
}

fn rasterise(svg: &str, side: u32) -> Picture {
    let png = crate::render::png_from_svg(svg, side)?;
    let picture = image::load_from_memory(&png).map_err(|e| e.to_string())?.to_rgba8();
    Ok(egui::ColorImage::from_rgba_unmultiplied([picture.width() as usize, picture.height() as usize], picture.as_raw()))
}

impl App {
    /// The drawing for the settings, made anew when they or the tree changed.
    fn ensure_print(&mut self, kind: PrintKind, root: &str, ctx: &egui::Context) {
        let options = match kind {
            PrintKind::Engraving => format!("{:?}", self.print.engraving),
            PrintKind::OldMap => format!("{:?}", self.print.oldmap),
        };
        let key = format!("{kind:?}|{root}|{options}|{:?}|{:?}", self.cache.key, crate::i18n::lang());
        if self.print.key != key {
            if kind == PrintKind::OldMap {
                self.ensure_places();
            }
            let Some(tree) = &self.tree else { return };
            let svg = match kind {
                PrintKind::Engraving => crate::kupferstich::svg(tree, root, &self.print.engraving),
                PrintKind::OldMap => match &self.cache.locations {
                    Some(locations) => crate::oldmap::svg(tree, locations, root, &self.print.oldmap),
                    None => Err(t!("Die Orte konnten nicht gelesen werden.").into()),
                },
            };
            let state = &mut self.print;
            state.key = key.clone();
            state.picture = None;
            state.pending = None;
            state.fit = true;
            if let Ok(svg) = &svg {
                // Drawing the picture takes a moment: it is done beside the window.
                let (tx, rx) = channel();
                let (svg, ctx) = (svg.clone(), ctx.clone());
                // Not larger than the graphics card takes as one picture.
                let side = PREVIEW_SIDE.min(ctx.input(|i| i.max_texture_side) as u32);
                std::thread::spawn(move || {
                    let _ = tx.send(rasterise(&svg, side));
                    ctx.request_repaint();
                });
                state.pending = Some((key, rx));
            }
            state.svg = Some(svg);
        }
        let state = &mut self.print;
        if let Some((for_key, rx)) = &state.pending {
            if let Ok(picture) = rx.try_recv() {
                if *for_key == state.key {
                    state.picture = Some(picture.map(|p| ctx.load_texture("print", p, egui::TextureOptions::LINEAR)));
                }
                state.pending = None;
            }
        }
    }

    pub(super) fn print_view(&mut self, ui: &mut egui::Ui, kind: PrintKind, root: &str) {
        let Some(tree) = &self.tree else { return };
        if tree.person(root).is_none() {
            ui.label(t!("Diese Person gibt es nicht mehr."));
            return;
        }
        ui.horizontal_wrapped(|ui| {
            widgets::person_line(ui, tree, root, &mut self.actions);
            if ui.button(t!("Person wählen …")).on_hover_text(t!("Den Bericht für eine andere Person zeichnen")).clicked() {
                self.actions.push(Action::Pick { rtype: RecordType::Individual, target: PickTarget::ChartRoot });
            }
            ui.separator();
            match kind {
                PrintKind::Engraving => {
                    let hints = crate::kupferstich::automatic_titles(tree, root, &self.print.engraving);
                    engraving_options(ui, &mut self.print, &hints);
                }
                PrintKind::OldMap => oldmap_options(ui, &mut self.print),
            }
        });
        self.ensure_print(kind, root, ui.ctx());
        let state = &mut self.print;
        let ready = matches!(state.svg, Some(Ok(_)));
        ui.horizontal_wrapped(|ui| {
            if ui.button("−").on_hover_text(t!("Verkleinern")).clicked() {
                state.zoom = (state.zoom / 1.25).max(0.02);
            }
            if ui.button("+").on_hover_text(t!("Vergrößern")).clicked() {
                state.zoom = (state.zoom * 1.25).min(8.0);
            }
            if ui.button(t!("Einpassen")).on_hover_text(t!("Zeigt das ganze Blatt. Ziehen verschiebt es, ein Doppelklick vergrößert.")).clicked() {
                state.fit = true;
            }
            ui.separator();
            for (label, format, about) in [
                (t!("PDF …"), Format::Pdf, t!("Zum Drucken und Weitergeben, in der gewählten Blattgröße")),
                (t!("PNG …"), Format::Png, t!("Als Bild, etwa für ein Textdokument oder eine Nachricht")),
                (t!("SVG …"), Format::Svg, t!("Als Zeichnung, die sich in einem Grafikprogramm weiter bearbeiten lässt")),
            ] {
                if ui.add_enabled(ready, egui::Button::new(label)).on_hover_text(about).on_disabled_hover_text(t!("Es gibt noch keine Zeichnung.")).clicked() {
                    self.actions.push(Action::ExportPrint(kind, format));
                }
            }
            if ui.add_enabled(ready, egui::Button::new(t!("Drucken …"))).on_hover_text(crate::i18n::tr(HELP_PRINT)).on_disabled_hover_text(t!("Es gibt noch keine Zeichnung.")).clicked() {
                self.actions.push(Action::PrintSheet);
            }
            if let Some(Ok(svg)) = &state.svg {
                if let Some((w, h)) = paper_size(svg) {
                    ui.label(RichText::new(tf!("Blatt {w:.0} × {h:.0} mm")).weak()).on_hover_text(t!("Das PDF hat genau diese Größe. Beim Drucken auf kleineres Papier „an Seite anpassen“ wählen."));
                }
            }
        });
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = response.rect;
        painter.rect_filled(rect, 4.0, if ui.visuals().dark_mode { Color32::from_gray(34) } else { Color32::from_gray(214) });
        let note = |text: &str, color: Color32| {
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, text, style::semibold(15.0), color);
        };
        let weak = ui.visuals().weak_text_color();
        match (&state.svg, &state.picture) {
            (Some(Err(e)), _) | (_, Some(Err(e))) => note(e, style::WARNING),
            (_, Some(Ok(texture))) => {
                let size = texture.resolution_vec2();
                if state.fit && rect.width() > 10.0 {
                    state.fit = false;
                    state.zoom = ((rect.width() - 30.0) / size.x).min((rect.height() - 30.0) / size.y).max(0.02);
                    state.offset = (rect.size() - size * state.zoom) / 2.0;
                }
                if response.dragged() {
                    state.offset += response.drag_delta();
                }
                if let Some(pointer) = response.hover_pos() {
                    let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
                    let factor = if response.double_clicked() { 1.6 } else { pinch };
                    if factor != 1.0 {
                        let new = (state.zoom * factor).clamp(0.02, 8.0);
                        let at = (pointer - rect.min - state.offset) / state.zoom;
                        state.offset = pointer - rect.min - at * new;
                        state.zoom = new;
                    } else if scroll != Vec2::ZERO {
                        state.offset += scroll;
                    }
                }
                let sheet = egui::Rect::from_min_size(rect.min + state.offset, size * state.zoom);
                let painter = painter.with_clip_rect(rect);
                painter.rect_filled(sheet.translate(Vec2::splat(3.0)), 0.0, Color32::from_black_alpha(70));
                painter.image(texture.id(), sheet, egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            }
            _ => {
                note(t!("Die Zeichnung entsteht …"), weak);
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
            }
        }
    }

    pub(super) fn export_print(&mut self, kind: PrintKind, format: Format) {
        let Some(tree) = &self.tree else { return };
        let View::Print(_, root) = &self.view else { return };
        let (extension, filter) = match format {
            Format::Pdf => ("pdf", "PDF"),
            Format::Png => ("png", t!("PNG-Bild")),
            Format::Svg => ("svg", t!("SVG-Zeichnung")),
        };
        let paper = match kind {
            PrintKind::Engraving => self.print.engraving.format.name(),
            PrintKind::OldMap => self.print.oldmap.format.name(),
        };
        let name: String = format!("{} {} {paper}", kind.label(), tree.person_name(root)).chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
        let Some(path) = rfd::FileDialog::new().set_title(t!("Bericht sichern")).set_file_name(format!("{name}.{extension}")).add_filter(filter, &[extension]).save_file() else { return };
        match self.write_print(format, &path) {
            Ok(()) => self.info(tf!("Bericht gesichert: {}", path.display())),
            Err(e) => self.error(e),
        }
    }

    /// What goes to the printer: the name of the job and the drawing of the chart or report
    /// that is shown.
    pub fn sheet_to_print(&self) -> Option<(String, String)> {
        match &self.view {
            View::Print(kind, root) => {
                let Some(Ok(svg)) = &self.print.svg else { return None };
                Some((format!("{} – {}", kind.label(), self.tree.as_ref()?.person_name(root)), svg.clone()))
            }
            _ => {
                let (_, scene) = self.cache.scene.as_ref().filter(|(_, scene)| !scene.items.is_empty())?;
                Some((scene.title.clone(), crate::chart::to_svg(scene, self.chart_page(scene), false, true)))
            }
        }
    }

    pub(super) fn print_sheet(&mut self) {
        let Some((title, svg)) = self.sheet_to_print() else { return };
        match crate::printing::print(&svg, &title) {
            Ok(true) => self.info(t!("Druckauftrag abgeschickt.")),
            Ok(false) => {}
            Err(e) => self.error(tf!("Das Drucken hat nicht geklappt: {e}")),
        }
    }

    /// Writes the drawing that is shown.
    pub fn write_print(&self, format: Format, path: &std::path::Path) -> Result<(), String> {
        let svg = match &self.print.svg {
            Some(Ok(svg)) => svg,
            Some(Err(e)) => return Err(e.clone()),
            None => return Err(t!("Kein Bericht geöffnet.").into()),
        };
        let bytes = match format {
            Format::Pdf => crate::render::pdf_from_svg(svg)?,
            Format::Png => crate::render::png_from_svg(svg, PNG_SIDE)?,
            Format::Svg => svg.clone().into_bytes(),
        };
        super::trees::write_file(path, &bytes)
    }

    /// Whether the picture of the report is on the screen (for tests).
    pub fn print_ready(&self) -> Option<Result<(), String>> {
        match (&self.print.svg, &self.print.picture) {
            (Some(Err(e)), _) | (_, Some(Err(e))) => Some(Err(e.clone())),
            (_, Some(Ok(_))) => Some(Ok(())),
            _ => None,
        }
    }
}

/// A text field whose content goes into `value` when it is left or Return is pressed, so
/// the drawing is not made anew with every letter.
fn committed_text(ui: &mut egui::Ui, label: &str, draft: &mut String, value: &mut String, hint: &str, width: f32, max_chars: usize) {
    ui.label(label);
    let response = ui.add(egui::TextEdit::singleline(draft).hint_text(hint).desired_width(width).char_limit(max_chars)).on_hover_text(t!("Leer gelassen, setzt TreeCraft den Text ein, der grau im Feld steht. Übernommen wird mit Enter oder beim Verlassen des Feldes."));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, label));
    if response.lost_focus() && draft.trim() != value.as_str() {
        *value = draft.trim().to_string();
    }
}

pub(super) const HELP_PRINT: &str = mark!("Öffnet das Druckfenster. Auf kleinerem Papier wird das ganze Blatt verkleinert gedruckt.");
const HELP_FORMAT: &str = mark!("Die Größe des Blatts. Für einen Ausdruck auf A4 oder A3 dieselbe Größe wählen, sonst wird die Schrift klein.");
const HELP_ORIENTATION: &str = mark!("Das Blatt quer oder hoch");
const HELP_PAPER: &str = mark!("Der Hintergrund: Pergamentton oder weiß, wenn du auf getöntes Papier druckst");

/// A choice from a list; `label` is the text in the list, `short` the text on the button.
#[allow(clippy::too_many_arguments)]
fn choice<T: Copy + PartialEq>(ui: &mut egui::Ui, id: &str, name: &str, help: &'static str, value: &mut T, all: &[T], label: impl Fn(T) -> String, width: f32, short: impl Fn(T) -> String) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(short(*value))
        .width(width)
        .show_ui(ui, |ui| {
            for option in all {
                ui.selectable_value(value, *option, label(*option));
            }
        })
        .response
        .on_hover_text(tr(help))
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, name));
}

fn engraving_options(ui: &mut egui::Ui, state: &mut PrintState, hints: &(String, String)) {
    use crate::kupferstich as k;
    let options = &mut state.engraving;
    for kind in k::Kind::ALL {
        // "Ahnenbaum – die Person am Stamm …": the name on the button, the rest as a hint.
        let (name, hint) = kind.label().split_once(" – ").or_else(|| kind.label().split_once(": ")).unwrap_or((kind.label(), ""));
        let button = ui.selectable_value(&mut options.kind, kind, name);
        if !hint.is_empty() {
            button.on_hover_text(hint);
        }
    }
    ui.separator();
    ui.label(t!("Generationen")).on_hover_text(tr(k::GENERATIONS_HINT));
    ui.add(egui::DragValue::new(&mut options.generations).range(k::MIN_GENERATIONS..=k::MAX_GENERATIONS)).on_hover_text(tr(k::GENERATIONS_HINT));
    choice(ui, "k-format", t!("Papierformat"), HELP_FORMAT, &mut options.format, &k::Format::ALL, |f| f.label().to_string(), 86.0, |f| f.name().to_string());
    choice(ui, "k-orientation", t!("Ausrichtung"), HELP_ORIENTATION, &mut options.orientation, &k::Orientation::ALL, |o| o.label().to_string(), 96.0, |o| o.label().to_string());
    choice(ui, "k-paper", t!("Papier"), HELP_PAPER, &mut options.paper, &k::Paper::ALL, |p| p.label().to_string(), 96.0, |p| p.label().to_string());
    ui.end_row();
    committed_text(ui, t!("Titel"), &mut state.title, &mut options.title, &hints.0, 260.0, k::MAX_TITLE_CHARS);
    committed_text(ui, t!("Untertitel"), &mut state.subtitle, &mut options.subtitle, &hints.1, 260.0, k::MAX_SUBTITLE_CHARS);
    let mut year = options.year.unwrap_or(crate::date::today().1.0);
    ui.label(t!("Jahr im Stein")).on_hover_text(t!("Die Jahreszahl, die in den Feldstein am Fuß des Baums gemeißelt ist."));
    if ui.add(egui::DragValue::new(&mut year).range(1000..=2999)).on_hover_text(t!("Ziehen oder anklicken und tippen")).changed() {
        options.year = Some(year);
    }
}

/// The first words of a label: "weiß (zum Druck …)" becomes "weiß".
fn before_bracket(label: &str) -> String {
    label.split(" (").next().unwrap_or(label).to_string()
}

fn oldmap_options(ui: &mut egui::Ui, state: &mut PrintState) {
    use crate::oldmap as m;
    let options = &mut state.oldmap;
    ui.label(t!("Generationen")).on_hover_text(tr(m::GENERATIONS_HINT));
    ui.add(egui::DragValue::new(&mut options.generations).range(m::GENERATIONS_MIN..=m::GENERATIONS_MAX)).on_hover_text(tr(m::GENERATIONS_HINT));
    choice(ui, "m-format", t!("Papierformat"), HELP_FORMAT, &mut options.format, &m::Format::ALL, |f| f.label().to_string(), 86.0, |f| f.name().to_string());
    choice(ui, "m-orientation", t!("Ausrichtung"), HELP_ORIENTATION, &mut options.orientation, &m::Orientation::ALL, |o| o.label().to_string(), 96.0, |o| before_bracket(o.label()));
    choice(ui, "m-paper", t!("Papier"), HELP_PAPER, &mut options.paper, &m::Paper::ALL, |p| p.label().to_string(), 96.0, |p| before_bracket(p.label()));
    ui.checkbox(&mut options.towns, t!("Kleinere Städte")).on_hover_text(tr(m::TOWNS_LABEL));
    ui.end_row();
    committed_text(ui, t!("Titel"), &mut state.map_title, &mut options.title, tr(m::TITLE_PLACEHOLDER), 260.0, m::TITLE_MAX);
    committed_text(ui, t!("Untertitel"), &mut state.map_subtitle, &mut options.subtitle, tr(m::SUBTITLE_PLACEHOLDER), 260.0, m::SUBTITLE_MAX);
}
