//! The Lebenswelt: the family as one person knew it at one point of their life (see
//! `crate::lebenswelt`) – the circle of relatives, a narrative, the life situations and
//! what happened in the family and in the world.

use crate::i18n::{tr, tn, t, tf};
use egui::RichText;

use super::charts::{export_buttons, zoom_buttons};
use super::{Action, App, ChartKind, PickTarget, View, style, widgets};
use crate::lebenswelt::{self as lw, Category, Region, Tense, When};
use crate::model::RecordType;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Story,
    Table,
    Timeline,
}

pub struct LebensweltState {
    pub options: lw::Options,
    tab: Tab,
    categories: Vec<Category>,
    regions: Vec<Region>,
}

impl Default for LebensweltState {
    fn default() -> Self {
        LebensweltState { options: lw::Options::default(), tab: Tab::Story, categories: Category::ALL.to_vec(), regions: Region::ALL.to_vec() }
    }
}

impl App {
    /// The view for the person and the settings, made anew when they or the tree changed.
    fn ensure_lebenswelt(&mut self, xref: &str) -> String {
        let key = format!("Lebenswelt|{xref}|{:?}|{:?}", self.lebenswelt.options, self.cache.key);
        if self.cache.lebenswelt.as_ref().is_none_or(|l| l.0 != key) {
            let Some(tree) = &self.tree else { return key };
            let view = lw::build(tree, xref, &self.lebenswelt.options);
            // The circle is drawn by the canvas of the charts, which also writes it as a file.
            self.cache.scene = Some((key.clone(), view.as_ref().map(|v| v.scene.clone()).unwrap_or_default()));
            self.cache.lebenswelt = Some((key.clone(), view));
        } else if self.cache.scene.as_ref().is_none_or(|s| s.0 != key) {
            if let Some((_, Ok(view))) = &self.cache.lebenswelt {
                self.cache.scene = Some((key.clone(), view.scene.clone()));
            }
        }
        key
    }

    /// The view that is shown (for tests).
    pub fn lebenswelt_shown(&self) -> Option<&lw::View> {
        self.cache.lebenswelt.as_ref().and_then(|l| l.1.as_ref().ok())
    }

    pub(super) fn lebenswelt_sheet(&mut self, ui: &mut egui::Ui, xref: &str) {
        let key = self.ensure_lebenswelt(xref);
        let selected = self.shown_person().map(str::to_string);
        let (Some(tree), Some((_, view))) = (&self.tree, &self.cache.lebenswelt) else { return };
        let state = &mut self.lebenswelt;
        let actions = &mut self.actions;
        let shown = view.as_ref().ok();
        ui.horizontal_wrapped(|ui| {
            widgets::person_line(ui, tree, xref, actions);
            if ui.button(t!("Person wählen …")).on_hover_text(t!("Die Lebenswelt einer anderen Person zeigen")).clicked() {
                actions.push(Action::Pick { rtype: RecordType::Individual, target: PickTarget::ChartRoot });
            }
            ui.separator();
            // The point in time: an age of the person or a year.
            ui.label(tr(lw::LABEL_WHEN));
            let by_age = matches!(state.options.when, When::Age(_));
            if ui.selectable_label(by_age, tr(lw::LABEL_AGE)).on_hover_text(t!("Den Zeitpunkt nach dem Alter der Person wählen")).clicked() && !by_age {
                state.options.when = When::Age(shown.and_then(|v| v.age).unwrap_or(lw::DEFAULT_AGE).min(lw::MAX_AGE));
            }
            if ui.selectable_label(!by_age, tr(lw::LABEL_YEAR)).on_hover_text(t!("Den Zeitpunkt nach dem Kalenderjahr wählen")).clicked() && by_age {
                state.options.when = When::Year(shown.map(|v| v.year).unwrap_or_else(|| crate::date::today().1.0));
            }
            match &mut state.options.when {
                When::Age(age) => {
                    // "1 Jahr", "3 Jahre": what follows the number.
                    let years = tn!(*age, "1 Jahr", "{n} Jahre", n = *age);
                    let unit = years.trim_start_matches(|c: char| c.is_ascii_digit()).to_string();
                    ui.add(egui::DragValue::new(age).range(0..=lw::MAX_AGE).suffix(unit)).on_hover_text(t!("Das Alter der Person; gezeigt wird ihr Geburtstag in diesem Alter. Ziehen oder anklicken und tippen."));
                }
                When::Year(year) => {
                    ui.add(egui::DragValue::new(year).range(1..=9999)).on_hover_text(t!("Gezeigt wird die Mitte dieses Jahres. Ziehen oder anklicken und tippen."));
                }
            }
            for step in shown.map(|v| v.steps.as_slice()).unwrap_or_default() {
                if ui.add_enabled(step.possible, egui::Button::new(&step.label)).on_hover_text(if step.delta < 0 { tn!(-step.delta, "1 Jahr früher", "{n} Jahre früher", n = -step.delta) } else { tn!(step.delta, "1 Jahr später", "{n} Jahre später", n = step.delta) }).on_disabled_hover_text(t!("Weiter geht es in diese Richtung nicht: vor der Geburt oder nach der heutigen Zeit.")).clicked() {
                    state.options.when = step.when;
                }
            }
            ui.separator();
            ui.label(tr(lw::LABEL_WINDOW));
            egui::ComboBox::from_id_salt("lw-window")
                .selected_text(lw::window_label(state.options.window))
                .width(120.0)
                .show_ui(ui, |ui| {
                    for years in lw::WINDOWS {
                        ui.selectable_value(&mut state.options.window, years, lw::window_label(years));
                    }
                })
                .response
                .on_hover_text(t!("Wie weit „Familie und Zeitgeschehen“ und die Erzählung zurückschauen"))
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, tr(lw::LABEL_WINDOW)));
            ui.separator();
            ui.label(tr(lw::LABEL_TOGGLES));
            ui.checkbox(&mut state.options.show_dead, tr(lw::LABEL_SHOW_DEAD)).on_hover_text(t!("Auch wer zu diesem Zeitpunkt schon gestorben war, aber noch wichtig: Eltern, Partner, Kinder, erlebte Großeltern und kürzlich Verstorbene"));
            ui.checkbox(&mut state.options.show_spouses, tr(lw::LABEL_SHOW_SPOUSES)).on_hover_text(t!("Auch die Partner der Verwandten und die Familie des eigenen Partners"));
            ui.separator();
            zoom_buttons(&mut self.chart, ui);
            export_buttons(&mut self.chart, actions, ui);
            if let Some(view) = shown {
                if ui.button(t!("Text kopieren")).on_hover_text(t!("Erzählung, Lebenssituation und Zeitgeschehen als Text in die Zwischenablage")).clicked() {
                    ui.ctx().copy_text(view.text());
                    actions.push(Action::Info(t!("Der Text liegt in der Zwischenablage.").into()));
                }
            }
        });
        let view = match view {
            Ok(view) => view,
            Err(e) => {
                ui.add_space(20.0);
                ui.label(RichText::new(e).color(style::WARNING));
                return;
            }
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&view.title).font(style::semibold(16.0)));
            widgets::help(ui, &format!("{}\n\n{}", tr(lw::HINT), tr(lw::NOTE)));
            // The same time through the eyes of the person chosen in the circle.
            if let Some(other) = selected.as_deref().filter(|s| *s != xref).and_then(|s| view.person(s)).filter(|p| p.can_switch) {
                if ui.button(lw::view_from(&other.given)).on_hover_text(tf!("Zeigt das Jahr {} aus der Sicht dieser Person.", view.year)).clicked() {
                    state.options.when = When::Year(view.year);
                    actions.push(Action::Go(View::Chart(ChartKind::Lebenswelt, other.xref.clone())));
                }
            }
        });
        if let Some(notice) = &view.notice {
            ui.label(RichText::new(notice).color(style::WARNING));
        }
        ui.label(RichText::new(&view.summary).weak());

        // Below the circle: what there is to tell.
        let given = view.given.clone();
        egui::Panel::bottom("lebenswelt-text").resizable(true).default_size((ui.available_height() * 0.42).max(180.0)).min_size(120.0).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut state.tab, Tab::Story, tr(lw::LABEL_STORY)).on_hover_text(tr(lw::LABEL_STORY_HINT));
                ui.selectable_value(&mut state.tab, Tab::Table, tr(lw::LABEL_TABLE)).on_hover_text(t!("Wie alt jeder war, wo er lebte und was er tat"));
                ui.selectable_value(&mut state.tab, Tab::Timeline, format!("{} {}–{}", tr(lw::LABEL_TIMELINE), view.timeline.from, view.timeline.to)).on_hover_text(t!("Was in diesen Jahren in der Familie und in der Welt geschah"));
            });
            ui.separator();
            if state.tab == Tab::Timeline {
                ui.horizontal_wrapped(|ui| {
                    for category in Category::ALL {
                        toggle(ui, &mut state.categories, category, category.label());
                    }
                    ui.separator();
                    for region in Region::ALL {
                        toggle(ui, &mut state.regions, region, region.label());
                    }
                });
            }
            egui::ScrollArea::vertical().id_salt(("lw-text", state.tab as u8)).auto_shrink([false, false]).show(ui, |ui| match state.tab {
                Tab::Story => story(ui, view, actions),
                Tab::Table => table(ui, view, actions),
                Tab::Timeline => timeline(ui, view, &given, &state.categories, &state.regions, tree, actions),
            });
        });
        if let Some((link, click)) = self.canvas(ui, &key) {
            self.chart_click(ChartKind::Lebenswelt, link, click);
        }
    }
}

fn toggle<T: Copy + PartialEq>(ui: &mut egui::Ui, chosen: &mut Vec<T>, value: T, label: &str) {
    let on = chosen.contains(&value);
    if ui.selectable_label(on, label).on_hover_text(if on { t!("Wird gezeigt. Ein Klick blendet es aus.") } else { t!("Ist ausgeblendet. Ein Klick zeigt es wieder.") }).clicked() {
        if on {
            chosen.retain(|c| *c != value);
        } else {
            chosen.push(value);
        }
    }
}

/// A text whose names can be clicked.
fn paragraph(ui: &mut egui::Ui, paragraph: &lw::Paragraph, bullet: bool, actions: &mut Vec<Action>) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if bullet {
            ui.label("•  ");
        }
        for piece in &paragraph.pieces {
            let text = if piece.bold { RichText::new(&piece.text).strong() } else { RichText::new(&piece.text) };
            match &piece.xref {
                Some(xref) => {
                    if ui.link(text).clicked() {
                        actions.push(Action::Select(xref.clone()));
                    }
                }
                None => {
                    ui.label(text);
                }
            }
        }
    });
}

fn story(ui: &mut egui::Ui, view: &lw::View, actions: &mut Vec<Action>) {
    for section in &view.narrative {
        if section.paragraphs.is_empty() && section.items.is_empty() {
            continue;
        }
        ui.add_space(6.0);
        ui.label(RichText::new(&section.title).font(style::semibold(14.0)));
        for text in &section.paragraphs {
            paragraph(ui, text, false, actions);
        }
        for item in &section.items {
            paragraph(ui, item, true, actions);
        }
    }
}

fn table(ui: &mut egui::Ui, view: &lw::View, actions: &mut Vec<Action>) {
    for group in &view.table {
        ui.add_space(6.0);
        ui.label(RichText::new(&group.title).font(style::semibold(14.0)));
        for row in &group.rows {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(RichText::new(&row.relation).strong()).on_hover_text(&row.relation_long);
                if ui.link(&row.name).clicked() {
                    actions.push(Action::Select(row.xref.clone()));
                }
                let age = if row.dead && !row.detail.is_empty() { format!("{} ({})", row.age_text, row.detail) } else { row.age_text.clone() };
                ui.label(RichText::new(age).weak());
            });
            let mut lines = vec![row.situation()];
            lines.extend(row.this_year.iter().cloned());
            for line in lines.iter().filter(|l| !l.is_empty()) {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(14.0);
                    ui.label(line);
                });
            }
        }
    }
}

fn timeline(ui: &mut egui::Ui, view: &lw::View, given: &str, categories: &[Category], regions: &[Region], tree: &crate::model::Tree, actions: &mut Vec<Action>) {
    let today = view.timeline.today_index();
    let mark = |ui: &mut egui::Ui| {
        ui.add_space(4.0);
        ui.label(RichText::new(format!("{}: {}", tr(lw::LABEL_TODAY), view.now)).color(widgets::ACCENT).strong());
        ui.add_space(4.0);
    };
    let mut any = false;
    for (i, event) in view.timeline.events.iter().enumerate() {
        if i == today {
            mark(ui);
        }
        if !event.shown(categories, regions) {
            continue;
        }
        any = true;
        let later = event.tense == Tense::Later;
        ui.label(RichText::new(event.date_line(given)).small().weak());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let title = if later { RichText::new(&event.title).weak() } else if event.weight == 1 || event.family { RichText::new(&event.title).strong() } else { RichText::new(&event.title) };
            match event.xref.as_ref().filter(|x| tree.person(x).is_some()) {
                Some(xref) => {
                    if ui.link(title).clicked() {
                        actions.push(Action::Select(xref.clone()));
                    }
                }
                None => {
                    ui.label(title);
                }
            }
            if !event.text.is_empty() {
                ui.label(RichText::new(&event.text).weak());
            }
        });
        ui.add_space(3.0);
    }
    if today == view.timeline.events.len() && today > 0 {
        mark(ui);
    }
    if !any {
        let hidden = categories.is_empty() || regions.is_empty() || view.timeline.events.iter().any(|e| !e.shown(categories, regions));
        ui.label(RichText::new(if hidden { t!("Alles ausgeblendet. Oben wählst du, welche Arten von Ereignissen und welche Länder gezeigt werden.") } else { tr(lw::LABEL_NO_EVENTS) }).weak());
    }
}
