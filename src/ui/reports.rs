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

/// Lines that differ between two texts are marked.
fn diff_text(ui: &mut egui::Ui, text: &str, other: &str, color: egui::Color32) {
    let other: std::collections::HashSet<&str> = other.lines().collect();
    for line in text.lines() {
        let rich = RichText::new(line).monospace().size(12.0);
        ui.label(if other.contains(line) { rich } else { rich.color(color).strong() });
    }
}

impl App {
    pub(super) fn welcome(&mut self, ui: &mut egui::Ui) {
        ui.add_space(60.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("Willkommen bei TreeCraft").font(style::bold(26.0)));
            ui.add_space(6.0);
            ui.label("Stammbäume am eigenen Rechner bearbeiten – mit GEDCOM-Import und -Export ohne Verluste.");
            ui.add_space(18.0);
            if ui.add(egui::Button::new(RichText::new("GEDCOM-Datei importieren …").size(15.0)).min_size(egui::vec2(280.0, 34.0))).clicked() {
                self.actions.push(Action::ImportDialog);
            }
            ui.add_space(4.0);
            if ui.add(egui::Button::new("Beispielbaum laden").min_size(egui::vec2(280.0, 28.0))).on_hover_text("Eine erfundene Familie zum Ausprobieren").clicked() {
                self.actions.push(Action::LoadDemo);
            }
            ui.add_space(4.0);
            if ui.add(egui::Button::new("Neuen leeren Stammbaum anlegen").min_size(egui::vec2(280.0, 28.0))).clicked() {
                self.actions.push(Action::NewTree);
            }
            ui.add_space(18.0);
            ui.label(RichText::new(format!("Die Daten liegen in {}", self.store.path.display())).small().weak());
            ui.label(RichText::new("Die importierte Datei wird nur gelesen und nie verändert.").small().weak());
        });
    }

    pub(super) fn home(&mut self, ui: &mut egui::Ui) {
        let Some(tree) = &self.tree else { return };
        let focus = self.focus_person();
        if self.cache.findings.is_none() {
            self.cache.findings = Some(crate::checks::check(tree));
        }
        if self.cache.log.is_none() {
            self.cache.log = Some(self.store.log(tree.info.id, 400).unwrap_or_default());
        }
        let findings = self.cache.findings.as_ref().unwrap();
        let log = self.cache.log.as_ref().unwrap();
        let actions = &mut self.actions;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.label(RichText::new(&tree.info.title).font(style::bold(24.0)));
            let mut about = vec![format!("Kurzname {}", tree.info.name), format!("Kodierung {}", tree.info.encoding.name())];
            if !tree.info.source_file.is_empty() {
                about.push(format!("importiert aus {}", std::path::Path::new(&tree.info.source_file).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
            }
            ui.label(RichText::new(about.join("  ·  ")).weak());
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                for t in [RecordType::Individual, RecordType::Family, RecordType::Source, RecordType::Repository, RecordType::Note, RecordType::Media] {
                    if widgets::figure(ui, &tree.count(t).to_string(), t.plural()).interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        actions.push(Action::Go(View::List(t)));
                    }
                }
            });
            ui.add_space(10.0);
            ui.columns(2, |cols| {
                let ui = &mut cols[0];
                widgets::card(ui, "Ausgangsperson", |ui| match &focus {
                    Some(x) => {
                        widgets::person_line(ui, tree, x, actions);
                        ui.horizontal_wrapped(|ui| {
                            for kind in [ChartKind::Ancestors, ChartKind::Descendants, ChartKind::Fan] {
                                if ui.button(kind.label()).clicked() {
                                    actions.push(Action::Go(View::Chart(kind, x.clone())));
                                }
                            }
                        });
                        ui.label(RichText::new("Die zuletzt angesehene Person. Diagramme beginnen bei ihr.").small().weak());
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
                let today = crate::stats::anniversaries(tree, month, Some(day), year);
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
                            ui.label(widgets::shorten(&entry.label, 54));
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
            ui.horizontal_wrapped(|ui| {
                widgets::figure(ui, &stats.persons.to_string(), "Personen");
                widgets::figure(ui, &stats.males.to_string(), "männlich");
                widgets::figure(ui, &stats.females.to_string(), "weiblich");
                widgets::figure(ui, &stats.living.to_string(), "vermutlich lebend");
                widgets::figure(ui, &stats.families.to_string(), "Familien");
                widgets::figure(ui, &stats.events.to_string(), "Ereignisse");
                widgets::figure(ui, &stats.places.to_string(), "Orte");
                widgets::figure(ui, &stats.persons_with_source.to_string(), "Personen mit Quelle");
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                widgets::figure(ui, &avg(stats.average_age_male), "Ø Alter Männer");
                widgets::figure(ui, &avg(stats.average_age_female), "Ø Alter Frauen");
                widgets::figure(ui, &avg(stats.average_marriage_age_male), "Ø Heiratsalter Männer");
                widgets::figure(ui, &avg(stats.average_marriage_age_female), "Ø Heiratsalter Frauen");
                widgets::figure(ui, &avg(stats.average_children), "Ø Kinder je Familie");
            });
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
                    let rows: Vec<(String, Vec<(f64, egui::Color32)>)> = stats.centuries.iter().map(|(c, b, d)| (format!("{}", c), vec![(*b as f64, widgets::ACCENT), (*d as f64, egui::Color32::from_gray(150))])).collect();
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
                    let rows: Vec<(String, f64)> = stats.children.iter().map(|(c, n)| (format!("{c} Kinder"), *n as f64)).collect();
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
        ui.horizontal(|ui| {
            if ui.button("◀").clicked() {
                if state.month == 1 {
                    state.month = 12;
                    state.year -= 1;
                } else {
                    state.month -= 1;
                }
            }
            ui.label(RichText::new(format!("{} {}", MONTHS_DE[(state.month - 1) as usize], state.year)).font(style::semibold(16.0)));
            if ui.button("▶").clicked() {
                if state.month == 12 {
                    state.month = 1;
                    state.year += 1;
                } else {
                    state.month += 1;
                }
            }
            if ui.button("Heute").clicked() {
                state.year = this_year;
                state.month = this_month;
            }
            ui.separator();
            ui.checkbox(&mut state.living_only, "nur Personen, die noch leben könnten");
        });
        ui.add_space(4.0);
        let list = crate::stats::anniversaries(tree, state.month, None, state.year);
        let list: Vec<_> = list.iter().filter(|a| !state.living_only || a.living).collect();
        let actions = &mut self.actions;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if list.is_empty() {
                ui.weak("In diesem Monat gibt es keine Jahrestage mit vollständigem Datum.");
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
        let state = &mut self.checks;
        ui.horizontal(|ui| {
            for (i, severity) in [Severity::Error, Severity::Warning, Severity::Hint].into_iter().enumerate() {
                let n = findings.iter().filter(|f| f.severity == severity).count();
                ui.checkbox(&mut state.show[i], RichText::new(format!("{} ({n})", severity.label())).color(severity_color(severity)));
            }
            ui.add(egui::TextEdit::singleline(&mut state.filter).hint_text("Filtern").desired_width(200.0));
        });
        ui.add_space(4.0);
        let words: Vec<String> = fold(&state.filter).split_whitespace().map(str::to_string).collect();
        let shown: Vec<&crate::checks::Finding> = findings
            .iter()
            .filter(|f| state.show[f.severity as usize])
            .filter(|f| {
                let hay = fold(&format!("{} {} {} {}", f.kind, f.text, f.xref, tree.title(&f.xref)));
                words.iter().all(|w| hay.contains(w.as_str()))
            })
            .collect();
        if findings.is_empty() {
            ui.label(RichText::new("Keine Auffälligkeiten gefunden.").color(style::OK));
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
                        ui.label(f.kind);
                    });
                    row.col(|ui| {
                        ui.label(format!("{} ({})", tree.title(&f.xref), f.xref));
                    });
                    row.col(|ui| {
                        ui.label(&f.text).on_hover_text(&f.text);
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
        ui.label(RichText::new("Personen mit gleichem Nachnamen und erstem Vornamen, deren Daten sich nicht widersprechen. Beim Zusammenführen übernimmt die behaltene Person alle Angaben und Verknüpfungen der anderen.").weak());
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
                            ui.set_width(330.0);
                            for x in [&d.a, &d.b] {
                                ui.horizontal(|ui| {
                                    widgets::person_line(ui, tree, x, actions);
                                    ui.label(RichText::new(x).small().weak());
                                });
                            }
                        });
                        ui.vertical(|ui| {
                            ui.set_width(260.0);
                            ui.label(RichText::new(d.reasons.join(" · ")).weak());
                            ui.label(RichText::new(format!("Übereinstimmung {}", d.score)).small().weak());
                        });
                        for (keep, drop) in [(&d.a, &d.b), (&d.b, &d.a)] {
                            if ui.button(format!("{keep} behalten")).on_hover_text(format!("{drop} geht in {keep} auf")).clicked() {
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
            }
            if duplicates.len() > 300 {
                ui.weak(format!("… und {} weitere Paare", duplicates.len() - 300));
            }
        });
    }

    pub(super) fn changes_view(&mut self, ui: &mut egui::Ui) {
        let Some(tree) = &self.tree else { return };
        if self.cache.log.is_none() {
            self.cache.log = Some(self.store.log(tree.info.id, 400).unwrap_or_default());
        }
        let log = self.cache.log.as_ref().unwrap();
        if log.is_empty() {
            ui.weak("In diesem Stammbaum wurde seit dem Import noch nichts geändert.");
            return;
        }
        ui.label(RichText::new("Jeder Schritt lässt sich zurücknehmen (Rückgängig) und wiederholen. Die Liste zeigt die letzten Schritte, der neueste zuerst.").weak());
        ui.add_space(4.0);
        let mut groups: Vec<(i64, &crate::store::LogEntry, usize)> = Vec::new();
        for entry in log {
            match groups.last_mut() {
                Some(last) if last.0 == entry.group => last.2 += 1,
                _ => groups.push((entry.group, entry, 1)),
            }
        }
        let selected = &mut self.changes_selected;
        egui::Panel::left("steps").default_size(380.0).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                    for (group, entry, n) in &groups {
                        let mut text = RichText::new(format!("{}   {}{}", entry.time.get(..16).unwrap_or(&entry.time), widgets::shorten(&entry.label, 40), if *n > 1 { format!("  ({n})") } else { String::new() }));
                        if entry.undone {
                            text = text.weak().strikethrough();
                        }
                        if ui.add(egui::Button::selectable(*selected == Some(*group), text)).clicked() {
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
