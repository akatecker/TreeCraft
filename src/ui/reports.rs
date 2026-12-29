//! Overview, statistics, anniversaries, checks, duplicates and the change log.

use egui::{Align, Layout, RichText, Sense};
use egui_extras::{Column, TableBuilder};

use super::{Action, App, ChartKind, View, style, widgets};
use crate::checks::Severity;
use crate::date::MONTHS_DE;
use crate::model::{RecordType, fold};
use crate::tags;

pub struct CalendarState {
    pub year: i32,
    pub month: u32,
    pub living_only: bool,
}

pub struct ChecksState {
    pub show: [bool; 3],
    pub filter: String,
}

impl Default for ChecksState {
    fn default() -> Self {
        ChecksState { show: [true; 3], filter: String::new() }
    }
}

fn severity_color(severity: Severity) -> egui::Color32 {
    match severity {
        Severity::Error => style::ERROR,
        Severity::Warning => style::WARNING,
        Severity::Hint => egui::Color32::from_rgb(90, 130, 190),
    }
}

/// The list of changes shows this many changed records.
const LOG_LIMIT: usize = 400;

/// Lines that differ between two texts are marked.
fn diff_text(ui: &mut egui::Ui, text: &str, other: &str, color: egui::Color32) {
    let other: std::collections::HashSet<&str> = other.lines().collect();
    for line in text.lines() {
        let rich = RichText::new(line).monospace().size(12.0);
        ui.label(if other.contains(line) { rich } else { rich.color(color).strong() });
    }
}

/// Numbers with captions, as many side by side as fit: (number, caption, explanation).
/// Returns which one was clicked.
fn figures(ui: &mut egui::Ui, figures: &[(String, &str, &str)]) -> Option<usize> {
    let mut clicked = None;
    let mut next = 0;
    while next < figures.len() {
        ui.horizontal(|ui| {
            let first = next;
            while let Some((value, caption, help)) = figures.get(next) {
                let text = ui.painter().layout_no_wrap(caption.to_string(), egui::TextStyle::Small.resolve(ui.style()), egui::Color32::BLACK).size().x;
                if next > first && text.max(96.0) + 26.0 > ui.available_width() {
                    break;
                }
                let response = widgets::figure(ui, value, caption).interact(Sense::click());
                let response = if help.is_empty() { response } else { response.on_hover_text(*help) };
                if response.clicked() {
                    clicked = Some(next);
                }
                next += 1;
            }
        });
    }
    clicked
}

impl App {
    pub(super) fn welcome(&mut self, ui: &mut egui::Ui) {
        ui.add_space(60.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("Willkommen bei TreeCraft").font(style::bold(26.0)));
            ui.add_space(6.0);
            ui.label("Stammbäume am eigenen Rechner bearbeiten – mit GEDCOM-Import und -Export ohne Verluste.");
            ui.add_space(18.0);
            if ui.add(egui::Button::new(RichText::new("GEDCOM-Datei importieren …").size(15.0)).min_size(egui::vec2(280.0, 34.0))).on_hover_text("Liest einen Stammbaum aus einem anderen Programm oder von webtrees ein").clicked() {
                self.actions.push(Action::ImportDialog);
            }
            ui.add_space(4.0);
            if ui.add(egui::Button::new("Beispielbaum laden").min_size(egui::vec2(280.0, 28.0))).on_hover_text("Eine erfundene Familie zum Ausprobieren. Du kannst sie später wieder löschen.").clicked() {
                self.actions.push(Action::LoadDemo);
            }
            ui.add_space(4.0);
            if ui.add(egui::Button::new("Neuen leeren Stammbaum anlegen").min_size(egui::vec2(280.0, 28.0))).on_hover_text("Beginnt von vorn, mit der ersten Person").clicked() {
                self.actions.push(Action::NewTree);
            }
            ui.add_space(18.0);
            ui.label(RichText::new("Die importierte Datei wird nur gelesen und nie verändert.").small().weak()).on_hover_text(format!("TreeCraft legt die Stammbäume in einer eigenen Datenbank ab: {}", self.store.path.display()));
        });
    }

    pub(super) fn home(&mut self, ui: &mut egui::Ui) {
        let Some(tree) = &self.tree else { return };
        let focus = self.focus_person();
        if self.cache.findings.is_none() {
            self.cache.findings = Some(crate::checks::check(tree));
        }
        if self.cache.log.is_none() {
            self.cache.log = Some(self.store.log(tree.info.id, LOG_LIMIT).unwrap_or_default());
        }
        let anniversaries = &mut self.cache.anniversaries;
        let findings = self.cache.findings.as_ref().unwrap();
        let log = self.cache.log.as_ref().unwrap();
        let actions = &mut self.actions;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.label(RichText::new(&tree.info.title).font(style::bold(24.0)));
            if !tree.info.source_file.is_empty() {
                let file = std::path::Path::new(&tree.info.source_file).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                ui.label(RichText::new(format!("importiert aus {file}")).weak()).on_hover_text(&tree.info.source_file);
            }
            ui.add_space(10.0);
            let types = [RecordType::Individual, RecordType::Family, RecordType::Source, RecordType::Repository, RecordType::Note, RecordType::Media];
            if let Some(i) = figures(ui, &types.map(|t| (tree.count(t).to_string(), t.plural(), "Zur Liste"))) {
                actions.push(Action::Go(View::List(types[i])));
            }
            ui.add_space(10.0);
            ui.columns(2, |cols| {
                let ui = &mut cols[0];
                widgets::card_with_help(ui, "Ausgangsperson", "Die zuletzt angesehene Person. Bei ihr beginnen die Diagramme und der Stammbaum.", |ui| match &focus {
                    Some(x) => {
                        widgets::person_line(ui, tree, x, actions);
                        ui.horizontal_wrapped(|ui| {
                            for kind in ChartKind::ALL {
                                let view = View::Chart(kind, x.clone());
                                if ui.button(kind.label()).on_hover_text(super::view_help(&view)).clicked() {
                                    actions.push(Action::Go(view));
                                }
                            }
                        });
                    }
                    None => {
                        ui.weak("Der Stammbaum enthält noch keine Person.");
                        if ui.button("+ Person").clicked() {
                            actions.push(Action::PersonDialog(super::PersonTarget::Standalone));
                        }
                    }
                });
                ui.add_space(8.0);
                let (_, (year, month, day)) = crate::date::today();
                let today = anniversaries.entry((year, month, Some(day))).or_insert_with(|| crate::stats::anniversaries(tree, month, Some(day), year));
                widgets::card(ui, &format!("Heute, {day}. {}", MONTHS_DE[(month - 1) as usize]), |ui| {
                    if today.is_empty() {
                        ui.weak("Keine Jahrestage.");
                    }
                    for a in today.iter().take(12) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(RichText::new(tags::label(&a.tag, if tree.family(&a.xref).is_some() { "FAM" } else { "INDI" })).weak());
                            widgets::record_link(ui, tree, &a.xref, actions);
                            ui.label(RichText::new(format!("{} · vor {} Jahren", a.year, a.years)).weak());
                        });
                    }
                    if ui.link("Alle Jahrestage des Monats").clicked() {
                        actions.push(Action::Go(View::Calendar));
                    }
                });
                let ui = &mut cols[1];
                widgets::card(ui, "Prüfung", |ui| {
                    let count = |s: Severity| findings.iter().filter(|f| f.severity == s).count();
                    let (errors, warnings, hints) = (count(Severity::Error), count(Severity::Warning), count(Severity::Hint));
                    if errors + warnings + hints == 0 {
                        ui.label(RichText::new("Keine Auffälligkeiten gefunden.").color(style::OK));
                    } else {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{errors} Fehler")).color(if errors > 0 { style::ERROR } else { ui.visuals().weak_text_color() }));
                            ui.label(RichText::new(format!("{warnings} Warnungen")).color(if warnings > 0 { style::WARNING } else { ui.visuals().weak_text_color() }));
                            ui.label(RichText::new(format!("{hints} Hinweise")).weak());
                        });
                        if ui.link("Zur Prüfung").clicked() {
                            actions.push(Action::Go(View::Checks));
                        }
                    }
                });
                ui.add_space(8.0);
                widgets::card(ui, "Letzte Änderungen", |ui| {
                    if log.is_empty() {
                        ui.weak("Noch nichts geändert.");
                    }
                    let mut last_group = None;
                    let mut shown = 0;
                    for entry in log.iter().filter(|e| !e.undone) {
                        if last_group == Some(entry.group) {
                            continue;
                        }
                        last_group = Some(entry.group);
                        shown += 1;
                        if shown > 8 {
                            break;
                        }
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(RichText::new(entry.time.get(..16).unwrap_or(&entry.time)).small().weak());
                            widgets::cell(ui, &entry.label);
                        });
                    }
                    if !log.is_empty() && ui.link("Alle Änderungen").clicked() {
                        actions.push(Action::Go(View::Changes));
                    }
                });
            });
        });
    }

    pub(super) fn stats_view(&mut self, ui: &mut egui::Ui) {
        let Some(tree) = &self.tree else { return };
        let stats = self.cache.stats.get_or_insert_with(|| crate::stats::compute(tree));
        let actions = &mut self.actions;
        let avg = |v: Option<f64>| v.map(|v| format!("{v:.1}").replace('.', ",")).unwrap_or_else(|| "–".into());
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            figures(ui, &[
                (stats.persons.to_string(), "Personen", ""),
                (stats.males.to_string(), "männlich", ""),
                (stats.females.to_string(), "weiblich", ""),
                (stats.living.to_string(), "vermutlich lebend", "Ohne Sterbedatum und nach den übrigen Daten noch nicht zu alt"),
                (stats.families.to_string(), "Familien", ""),
                (stats.events.to_string(), "Ereignisse", "Geburten, Taufen, Heiraten, Todesfälle, Begräbnisse und alle anderen eingetragenen Ereignisse"),
                (stats.places.to_string(), "Orte", ""),
                (stats.persons_with_source.to_string(), "Personen mit Quelle", "Personen, bei denen wenigstens eine Angabe mit einer Quelle belegt ist"),
            ]);
            ui.add_space(6.0);
            const AVERAGE: &str = "Durchschnitt aller, bei denen die nötigen Daten bekannt sind";
            figures(ui, &[
                (avg(stats.average_age_male), "Ø Alter Männer", AVERAGE),
                (avg(stats.average_age_female), "Ø Alter Frauen", AVERAGE),
                (avg(stats.average_marriage_age_male), "Ø Heiratsalter Männer", AVERAGE),
                (avg(stats.average_marriage_age_female), "Ø Heiratsalter Frauen", AVERAGE),
                (avg(stats.average_children), "Ø Kinder je Familie", AVERAGE),
            ]);
            ui.add_space(4.0);
            for (label, entry) in [("Früheste Geburt", &stats.earliest_birth), ("Späteste Geburt", &stats.latest_birth)] {
                if let Some((year, xref)) = entry {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{label}: {year}")).weak());
                        widgets::record_link(ui, tree, xref, actions);
                    });
                }
            }
            ui.add_space(8.0);
            ui.columns(2, |cols| {
                let ui = &mut cols[0];
                widgets::card(ui, "Geburten und Todesfälle je Jahrhundert", |ui| {
                    let rows: Vec<(String, Vec<(f64, egui::Color32)>)> = stats.centuries.iter().map(|(c, b, d)| (format!("{c}er"), vec![(*b as f64, widgets::ACCENT), (*d as f64, egui::Color32::from_gray(150))])).collect();
                    widgets::columns(ui, &rows, 130.0);
                    ui.label(RichText::new("grün: Geburten · grau: Todesfälle").small().weak());
                });
                ui.add_space(8.0);
                widgets::card(ui, "Alter beim Tod", |ui| {
                    let rows: Vec<(String, f64)> = stats.ages.iter().map(|(d, n)| (format!("{}–{} Jahre", d * 10, d * 10 + 9), *n as f64)).collect();
                    widgets::bars(ui, &rows, 110.0, widgets::ACCENT);
                });
                ui.add_space(8.0);
                widgets::card(ui, "Kinder je Familie", |ui| {
                    let rows: Vec<(String, f64)> = stats.children.iter().map(|(c, n)| (if *c == 1 { "1 Kind".to_string() } else { format!("{c} Kinder") }, *n as f64)).collect();
                    widgets::bars(ui, &rows, 110.0, widgets::ACCENT);
                });
                ui.add_space(8.0);
                widgets::card(ui, "Geburten nach Monat", |ui| {
                    let rows: Vec<(String, Vec<(f64, egui::Color32)>)> = stats.birth_months.iter().enumerate().map(|(i, n)| (MONTHS_DE[i].chars().take(3).collect(), vec![(*n as f64, widgets::ACCENT)])).collect();
                    widgets::columns(ui, &rows, 110.0);
                });
                let ui = &mut cols[1];
                widgets::card(ui, "Häufigste Nachnamen", |ui| {
                    let rows: Vec<(String, f64)> = stats.surnames.iter().map(|(n, c)| (n.clone(), *c as f64)).collect();
                    widgets::bars(ui, &rows, 150.0, widgets::ACCENT);
                });
                ui.add_space(8.0);
                widgets::card(ui, "Häufigste Vornamen (männlich)", |ui| {
                    let rows: Vec<(String, f64)> = stats.given_male.iter().map(|(n, c)| (n.clone(), *c as f64)).collect();
                    widgets::bars(ui, &rows, 150.0, widgets::MALE);
                });
                ui.add_space(8.0);
                widgets::card(ui, "Häufigste Vornamen (weiblich)", |ui| {
                    let rows: Vec<(String, f64)> = stats.given_female.iter().map(|(n, c)| (n.clone(), *c as f64)).collect();
                    widgets::bars(ui, &rows, 150.0, widgets::FEMALE);
                });
                ui.add_space(8.0);
                widgets::card(ui, "Höchstes erreichtes Alter", |ui| {
                    for (age, xref) in &stats.oldest {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{age} Jahre")).weak());
                            widgets::record_link(ui, tree, xref, actions);
                        });
                    }
                    if stats.oldest.is_empty() {
                        ui.weak("Keine Person mit Geburts- und Sterbedatum.");
                    }
                });
            });
            ui.add_space(16.0);
        });
    }

    pub(super) fn calendar_view(&mut self, ui: &mut egui::Ui) {
        let Some(tree) = &self.tree else { return };
        let state = &mut self.calendar;
        let (_, (this_year, this_month, today)) = crate::date::today();
        ui.horizontal_wrapped(|ui| {
            if ui.button("◀").on_hover_text("Voriger Monat").clicked() {
                if state.month == 1 {
                    state.month = 12;
                    state.year -= 1;
                } else {
                    state.month -= 1;
                }
            }
            ui.label(RichText::new(format!("{} {}", MONTHS_DE[(state.month - 1) as usize], state.year)).font(style::semibold(16.0)));
            if ui.button("▶").on_hover_text("Nächster Monat").clicked() {
                if state.month == 12 {
                    state.month = 1;
                    state.year += 1;
                } else {
                    state.month += 1;
                }
            }
            if ui.button("Heute").on_hover_text("Zurück zum laufenden Monat").clicked() {
                state.year = this_year;
                state.month = this_month;
            }
            ui.separator();
            ui.checkbox(&mut state.living_only, "nur Personen, die noch leben könnten").on_hover_text("Lässt alle weg, die gestorben sind oder es ihrem Alter nach sein müssten");
        });
        ui.add_space(4.0);
        let list = self.cache.anniversaries.entry((state.year, state.month, None)).or_insert_with(|| crate::stats::anniversaries(tree, state.month, None, state.year));
        let all = list.len();
        let list: Vec<_> = list.iter().filter(|a| !state.living_only || a.living).collect();
        let actions = &mut self.actions;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if list.is_empty() {
                ui.weak(match all {
                    0 => "In diesem Monat gibt es keine Jahrestage. Gezeigt werden Ereignisse, deren Tag bekannt ist.".to_string(),
                    1 => "In diesem Monat gibt es einen Jahrestag, aber von einer Person, die nicht mehr lebt.".to_string(),
                    n => format!("In diesem Monat gibt es {n} Jahrestage, aber nur von Personen, die nicht mehr leben."),
                });
            }
            let mut day = 0;
            for a in list {
                if a.day != day {
                    day = a.day;
                    ui.add_space(8.0);
                    let is_today = day == today && state.month == this_month && state.year == this_year;
                    let text = RichText::new(format!("{day}. {}", MONTHS_DE[(state.month - 1) as usize])).font(style::semibold(14.0));
                    ui.label(if is_today { text.color(style::OK) } else { text });
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add_space(14.0);
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(86.0, 18.0), Sense::hover());
                    ui.painter().text(rect.left_center(), egui::Align2::LEFT_CENTER, tags::label(&a.tag, if tree.family(&a.xref).is_some() { "FAM" } else { "INDI" }), egui::FontId::proportional(13.0), ui.visuals().weak_text_color());
                    widgets::record_link(ui, tree, &a.xref, actions);
                    let years = match a.years {
                        0 => "in diesem Jahr".to_string(),
                        n if n > 0 => format!("vor {n} Jahren"),
                        n => format!("in {} Jahren", -n),
                    };
                    ui.label(RichText::new(format!("{} · {years}", a.year)).weak());
                });
            }
            ui.add_space(16.0);
        });
    }

    pub(super) fn checks_view(&mut self, ui: &mut egui::Ui) {
        let Some(tree) = &self.tree else { return };
        let findings = self.cache.findings.get_or_insert_with(|| crate::checks::check(tree));
        let hay = self.cache.findings_hay.get_or_insert_with(|| findings.iter().map(|f| fold(&format!("{} {} {} {}", f.kind, f.text, f.xref, tree.title(&f.xref)))).collect());
        let state = &mut self.checks;
        let mut reset = false;
        ui.horizontal_wrapped(|ui| {
            for (i, severity) in [Severity::Error, Severity::Warning, Severity::Hint].into_iter().enumerate() {
                let n = findings.iter().filter(|f| f.severity == severity).count();
                ui.checkbox(&mut state.show[i], RichText::new(format!("{} ({n})", severity.label())).color(severity_color(severity))).on_hover_text(match severity {
                    Severity::Error => "Was nicht stimmen kann, etwa ein Tod vor der Geburt",
                    Severity::Warning => "Was sehr unwahrscheinlich ist und nachgesehen werden sollte",
                    Severity::Hint => "Was fehlt oder ungewöhnlich ist, aber stimmen kann",
                });
            }
            ui.add(egui::TextEdit::singleline(&mut state.filter).hint_text("Filtern").desired_width(200.0)).on_hover_text("Zeigt nur Befunde, in denen alle getippten Wörter vorkommen");
            if state.show != [true; 3] || !state.filter.is_empty() {
                reset = ui.button("Alles zeigen").on_hover_text("Hebt Filter und ausgeblendete Stufen auf").clicked();
            }
        });
        if reset {
            *state = ChecksState::default();
        }
        ui.add_space(4.0);
        let words: Vec<String> = fold(&state.filter).split_whitespace().map(str::to_string).collect();
        let shown: Vec<&crate::checks::Finding> = findings
            .iter()
            .zip(hay.iter())
            .filter(|(f, hay)| state.show[f.severity as usize] && words.iter().all(|w| hay.contains(w.as_str())))
            .map(|(f, _)| f)
            .collect();
        if findings.is_empty() {
            ui.label(RichText::new("Keine Auffälligkeiten gefunden.").color(style::OK));
            return;
        }
        if shown.is_empty() {
            ui.weak(format!("{} Befunde sind ausgeblendet.", findings.len()));
            return;
        }
        let actions = &mut self.actions;
        ui.style_mut().interaction.selectable_labels = false;
        TableBuilder::new(ui)
            .id_salt("checks")
            .striped(true)
            .resizable(true)
            .sense(Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center))
            .auto_shrink([false, false])
            .column(Column::initial(80.0))
            .column(Column::initial(120.0).clip(true))
            .column(Column::initial(240.0).clip(true))
            .column(Column::remainder().at_least(200.0).clip(true))
            .header(24.0, |mut header| {
                for title in ["Stufe", "Art", "Datensatz", "Befund"] {
                    header.col(|ui| {
                        ui.label(RichText::new(title).strong());
                    });
                }
            })
            .body(|body| {
                body.rows(23.0, shown.len(), |mut row| {
                    let f = shown[row.index()];
                    row.col(|ui| {
                        ui.label(RichText::new(f.severity.label()).color(severity_color(f.severity)));
                    });
                    row.col(|ui| {
                        widgets::cell(ui, f.kind);
                    });
                    row.col(|ui| {
                        widgets::cell(ui, format!("{} ({})", tree.title(&f.xref), f.xref));
                    });
                    row.col(|ui| {
                        widgets::cell(ui, &f.text);
                    });
                    if row.response().clicked() && tree.get(&f.xref).is_some() {
                        actions.push(Action::Go(View::Record(f.xref.clone())));
                    }
                });
            });
    }

    pub(super) fn duplicates_view(&mut self, ui: &mut egui::Ui) {
        let Some(tree) = &self.tree else { return };
        let duplicates = self.cache.duplicates.get_or_insert_with(|| crate::checks::duplicates(tree));
        let actions = &mut self.actions;
        ui.horizontal(|ui| {
            ui.label(RichText::new(if duplicates.len() == 1 { "1 mögliches Paar".to_string() } else { format!("{} mögliche Paare", duplicates.len()) }).weak());
            widgets::help(ui, "Personen mit gleichem Nachnamen und erstem Vornamen, deren Daten sich nicht widersprechen. Ob es wirklich dieselbe Person ist, entscheidest du: Ein Klick auf den Namen zeigt sie.\n\nBeim Zusammenführen übernimmt die behaltene Person alle Angaben und Verknüpfungen der anderen.");
        });
        ui.add_space(4.0);
        if duplicates.is_empty() {
            ui.label(RichText::new("Keine möglichen Dubletten gefunden.").color(style::OK));
            return;
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for d in duplicates.iter().take(300) {
                egui::Frame::group(ui.style()).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width((ui.available_width() * 0.55).min(420.0));
                            for x in [&d.a, &d.b] {
                                ui.horizontal(|ui| {
                                    widgets::person_line(ui, tree, x, actions);
                                    ui.label(RichText::new(x).small().weak());
                                });
                            }
                        });
                        ui.vertical(|ui| {
                            ui.label(RichText::new(d.reasons.join(" · ")).weak()).on_hover_text(format!("Was übereinstimmt ({} Punkte). Oben stehen die Paare mit den meisten Punkten.", d.score));
                            ui.horizontal(|ui| {
                        for (keep, drop) in [(&d.a, &d.b), (&d.b, &d.a)] {
                            if ui.button(format!("{keep} behalten")).on_hover_text(format!("Führt beide zusammen: {keep} bleibt und übernimmt alles von {drop}. Vorher wird gefragt.")).clicked() {
                                actions.push(Action::Confirm {
                                    title: "Personen zusammenführen?".into(),
                                    text: format!("{} ({drop}) geht in {} ({keep}) auf. Das lässt sich mit „Rückgängig“ zurücknehmen.", tree.person_name(drop), tree.person_name(keep)),
                                    button: "Zusammenführen".into(),
                                    then: Box::new(Action::Merge { keep: keep.clone(), drop: drop.clone() }),
                                });
                            }
                        }
                            });
                        });
                    });
                });
            }
            if duplicates.len() > 300 {
                ui.weak(format!("… und {} weitere Paare", duplicates.len() - 300));
            }
        });
    }

    pub(super) fn changes_view(&mut self, ui: &mut egui::Ui) {
        let Some(tree) = &self.tree else { return };
        if self.cache.log.is_none() {
            self.cache.log = Some(self.store.log(tree.info.id, LOG_LIMIT).unwrap_or_default());
        }
        let log = self.cache.log.as_ref().unwrap();
        if log.is_empty() {
            ui.weak("In diesem Stammbaum wurde seit dem Import noch nichts geändert.");
            return;
        }
        let mut groups: Vec<(i64, &crate::store::LogEntry, usize)> = Vec::new();
        for entry in log {
            match groups.last_mut() {
                Some(last) if last.0 == entry.group => last.2 += 1,
                _ => groups.push((entry.group, entry, 1)),
            }
        }
        ui.horizontal(|ui| {
            let n = groups.len();
            ui.label(RichText::new(if log.len() >= LOG_LIMIT { format!("Die letzten {n} Schritte") } else if n == 1 { "1 Schritt".to_string() } else { format!("{n} Schritte") }).weak());
            widgets::help(ui, "Der neueste Schritt steht oben. „Rückgängig“ nimmt immer den letzten zurück, dann den davor; einen einzelnen Schritt mittendrin kann es nicht zurücknehmen. Durchgestrichen ist, was zurückgenommen wurde.");
        });
        ui.add_space(4.0);
        let selected = &mut self.changes_selected;
        egui::Panel::left("steps").default_size((ui.available_width() * 0.45).min(380.0)).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                    for (group, entry, n) in &groups {
                        let mut text = RichText::new(format!("{}   {}{}", entry.time.get(..16).unwrap_or(&entry.time), widgets::shorten(&entry.label, 40), if *n > 1 { format!("  ({n})") } else { String::new() }));
                        if entry.undone {
                            text = text.weak().strikethrough();
                        }
                        if ui.add(egui::Button::selectable(*selected == Some(*group), text)).on_hover_text(&entry.label).clicked() {
                            *selected = Some(*group);
                        }
                    }
                });
            });
        });
        let Some(group) = *selected else {
            ui.weak("Einen Schritt wählen, um zu sehen, was sich geändert hat.");
            return;
        };
        let actions = &mut self.actions;
        egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
            for entry in log.iter().filter(|e| e.group == group) {
                ui.horizontal(|ui| {
                    let what = match (&entry.old, &entry.new) {
                        (None, Some(_)) => "angelegt",
                        (Some(_), None) => "gelöscht",
                        _ => "geändert",
                    };
                    ui.label(RichText::new(format!("{} {} {what}", RecordType::from_tag(&entry.rtype).label(), entry.xref)).font(style::semibold(14.0)));
                    if tree.get(&entry.xref).is_some() && ui.link("öffnen").clicked() {
                        actions.push(Action::Go(View::Record(entry.xref.clone())));
                    }
                    if entry.undone {
                        ui.label(RichText::new("zurückgenommen").color(style::WARNING));
                    }
                });
                ui.horizontal_top(|ui| {
                    let (old, new) = (entry.old.as_deref().unwrap_or(""), entry.new.as_deref().unwrap_or(""));
                    ui.vertical(|ui| {
                        ui.set_min_width(360.0);
                        ui.label(RichText::new("Vorher").small().weak());
                        diff_text(ui, old, new, style::ERROR);
                    });
                    ui.add_space(16.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Nachher").small().weak());
                        diff_text(ui, new, old, style::OK);
                    });
                });
                ui.add_space(10.0);
            }
        });
    }
}
