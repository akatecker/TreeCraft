//! The places of the tree and their coordinates.

use egui::{Align, Layout, RichText, Sense};
use egui_extras::{Column, TableBuilder};

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};

use super::{Action, App, style, widgets};
use crate::geocode::{self, Hit};
use crate::model::fold;
use crate::places::{Locations, Place, coords_of, format_lat, format_lon, parse_degrees, split_place};
use crate::tags;

/// The setting that holds the address of the place search service (empty: switched off).
const SERVER_SETTING: &str = "geocode_server";

/// The search for coordinates on the internet: what runs and what was found.
#[derive(Default)]
pub struct GeocodeState {
    /// The address of the service as typed (read from the settings when first needed).
    server: Option<String>,
    job: Option<Job>,
    proposals: Vec<Proposal>,
}

struct Job {
    rx: Receiver<geocode::Event>,
    stop: Arc<AtomicBool>,
    server: String,
    total: usize,
    done: usize,
}

/// What the service found for one place of the tree.
struct Proposal {
    place: String,
    hits: Vec<Hit>,
    chosen: usize,
    /// Ticked: taken over with "Ausgewählte übernehmen".
    take: bool,
    /// The place was found as written and the hit carries all its parts.
    certain: bool,
    error: Option<String>,
}

/// "nominatim.openstreetmap.org" of "https://nominatim.openstreetmap.org/".
fn host(server: &str) -> &str {
    let rest = server.trim().split("://").last().unwrap_or("");
    rest.split('/').next().unwrap_or(rest)
}

fn seconds(n: usize) -> String {
    match n {
        0..=1 => "wenige Sekunden".to_string(),
        2..=89 => format!("etwa {n} Sekunden"),
        _ => format!("etwa {} Minuten", n.div_ceil(60)),
    }
}

#[derive(Default)]
pub struct PlacesState {
    pub filter: String,
    pub only_missing: bool,
    pub selected: Option<String>,
    /// The place the coordinate fields were filled for.
    fields_for: Option<String>,
    lat: String,
    lon: String,
    pub geocode: GeocodeState,
}

impl App {
    /// Places and the table of coordinates, computed once per change.
    pub(super) fn ensure_places(&mut self) {
        let Some(tree) = &self.tree else { return };
        if self.cache.places.is_none() {
            let mut places = crate::places::places(tree);
            places.sort_by_key(|p| p.path.iter().map(|part| fold(part)).collect::<Vec<_>>());
            self.cache.places = Some(places);
        }
        if self.cache.locations.is_none() {
            self.cache.locations = Some(Locations::new(&self.store.locations().unwrap_or_default()));
        }
    }

    /// The address of the place search service: the one set, else the server of OpenStreetMap.
    fn geocode_server(&mut self) -> String {
        let store = &self.store;
        self.places.geocode.server.get_or_insert_with(|| store.setting(SERVER_SETTING).unwrap_or_else(|| geocode::DEFAULT_SERVER.to_string())).trim().to_string()
    }

    /// Starts the search for these places (as written in the tree) beside the window.
    pub(super) fn start_geocode(&mut self, places: Vec<String>, ctx: &egui::Context) {
        let server = self.geocode_server();
        if server.is_empty() || places.is_empty() || self.places.geocode.job.is_some() {
            return;
        }
        // What was answered before is not asked again.
        let mut kept = HashMap::new();
        for place in &places {
            for query in geocode::queries(place) {
                if let Some(json) = self.store.geocode_answer(&server, &query) {
                    kept.insert(query, json);
                }
            }
        }
        let geo = &mut self.places.geocode;
        geo.proposals.retain(|p| !places.contains(&p.place));
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        geo.job = Some(Job { rx, stop: stop.clone(), server: server.clone(), total: places.len(), done: 0 });
        let ctx = ctx.clone();
        std::thread::spawn(move || geocode::search(&server, &places, &kept, &stop, &tx, &|| ctx.request_repaint()));
    }

    /// Takes what the running search has found so far.
    fn poll_geocode(&mut self) {
        let Some(job) = &mut self.places.geocode.job else { return };
        let mut ended = false;
        let mut found = Vec::new();
        while let Ok(event) = job.rx.try_recv() {
            match event {
                geocode::Event::Answer { query, json } => {
                    let _ = self.store.keep_geocode_answer(&job.server, &query, &json);
                }
                geocode::Event::Place { place, hits, certain, error } => {
                    job.done += 1;
                    let certain = certain && hits.first().is_some_and(|h| geocode::plausible(&place, h));
                    found.push(Proposal { place, take: certain, hits, chosen: 0, certain, error });
                }
                geocode::Event::End => ended = true,
            }
        }
        let geo = &mut self.places.geocode;
        geo.proposals.extend(found);
        if ended {
            let job = geo.job.take();
            let (with, without) = (geo.proposals.iter().filter(|p| !p.hits.is_empty()).count(), geo.proposals.iter().filter(|p| p.hits.is_empty()).count());
            let failed = geo.proposals.iter().rev().find_map(|p| p.error.clone());
            let stopped = job.is_some_and(|j| j.done < j.total);
            match failed {
                Some(e) if with == 0 => self.error(e),
                _ => self.info(format!("Suche {}: für {with} Orte Vorschläge, {without} ohne Treffer.", if stopped { "abgebrochen" } else { "beendet" })),
            }
        }
    }

    /// Whether a search for coordinates is running (for tests).
    pub fn geocode_running(&self) -> bool {
        self.places.geocode.job.is_some()
    }

    /// Writes coordinates for several places at once.
    pub(super) fn set_locations(&mut self, places: Vec<(Vec<String>, (f64, f64))>) {
        for (path, coords) in &places {
            if let Err(e) = self.store.set_location(path, Some(*coords)) {
                self.error(e.to_string());
                return;
            }
        }
        self.epoch += 1;
        self.info(match places.len() {
            1 => "Koordinaten für 1 Ort übernommen.".to_string(),
            n => format!("Koordinaten für {n} Orte übernommen."),
        });
    }

    pub(super) fn places_view(&mut self, ui: &mut egui::Ui) {
        self.ensure_places();
        self.poll_geocode();
        let server = self.geocode_server();
        let store = &self.store;
        let (Some(tree), Some(places), Some(locations)) = (&self.tree, &self.cache.places, &self.cache.locations) else { return };
        let state = &mut self.places;
        let actions = &mut self.actions;
        let words: Vec<String> = fold(&state.filter).split_whitespace().map(str::to_string).collect();
        let shown: Vec<&Place> = places.iter().filter(|p| words.iter().all(|w| fold(&p.full).contains(w.as_str()))).filter(|p| !state.only_missing || coords_of(p, locations).is_none()).collect();
        let with = places.iter().filter(|p| coords_of(p, locations).is_some_and(|c| c.1)).count();
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut state.filter).hint_text("Orte filtern").desired_width(220.0));
            ui.checkbox(&mut state.only_missing, "nur ohne Koordinaten");
            ui.label(RichText::new(format!("{} von {} Orten · {with} mit eigenen Koordinaten", shown.len(), places.len())).weak());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Ortsliste exportieren …").clicked() {
                    actions.push(Action::ExportPlacesDialog);
                }
                if ui.button("Ortsliste importieren …").on_hover_text("CSV-Datei im Format von webtrees (Level;Place0;…;Longitude;Latitude)").clicked() {
                    actions.push(Action::ImportPlacesDialog);
                }
            });
        });
        // The search on the internet: for everything in the list that has no coordinates of
        // its own.
        let missing: Vec<&Place> = shown.iter().copied().filter(|p| p.own_coords.is_none() && locations.exact(&p.path).is_none()).collect();
        let idle = state.geocode.job.is_none() && !server.is_empty();
        ui.horizontal_wrapped(|ui| {
            let button = ui.add_enabled(idle && !missing.is_empty(), egui::Button::new("Koordinaten im Internet suchen …"));
            let button = button.on_hover_text("Sucht die Orte der Liste, die keine eigenen Koordinaten haben, bei einem Ortssuchdienst. Gesendet werden nur die Ortsnamen.").on_disabled_hover_text(if server.is_empty() {
                "Der Suchdienst ist abgeschaltet (kein Dienst eingetragen)."
            } else if missing.is_empty() {
                "Alle Orte der Liste haben Koordinaten."
            } else {
                "Die Suche läuft."
            });
            if button.clicked() {
                let own = if server == geocode::DEFAULT_SERVER {
                    format!("\n\nDer Dienst von OpenStreetMap ist für gelegentliche Suchen einzelner Nutzer gedacht, nicht für Massenabfragen. Es gelten seine Nutzungsbedingungen:\n{}", geocode::POLICY_URL)
                } else {
                    String::new()
                };
                actions.push(Action::Confirm {
                    title: "Koordinaten im Internet suchen".into(),
                    text: format!(
                        "Für {} ohne eigene Koordinaten {} an {} gesendet – nur die Namen der Orte, keine Personen und keine Daten.\n\nEs läuft eine Anfrage nach der anderen, höchstens eine je Sekunde ({}). Antworten werden gemerkt und nicht noch einmal abgefragt. Die Treffer sind Vorschläge: Übernommen wird erst, was Sie bestätigen.{own}",
                        if missing.len() == 1 { "1 Ort".to_string() } else { format!("{} Orte", missing.len()) },
                        if missing.len() == 1 { "wird der Ortsname" } else { "werden die Ortsnamen" },
                        host(&server),
                        seconds(missing.len()),
                    ),
                    button: "Suchen".into(),
                    then: Box::new(Action::Geocode(missing.iter().map(|p| p.full.clone()).collect())),
                });
            }
            ui.menu_button("Suchdienst", |ui| {
                ui.set_width(380.0);
                ui.label("Adresse des Ortssuchdienstes (Nominatim). Leer: abgeschaltet.");
                let field = state.geocode.server.get_or_insert_with(String::new);
                let mut changed = ui.add(egui::TextEdit::singleline(field).desired_width(f32::INFINITY)).changed();
                if ui.button("Standard: OpenStreetMap").clicked() {
                    *field = geocode::DEFAULT_SERVER.to_string();
                    changed = true;
                }
                if changed {
                    let _ = store.set_setting(SERVER_SETTING, field.trim());
                }
                ui.add_space(4.0);
                ui.label(RichText::new("Der öffentliche Dienst von OpenStreetMap erlaubt höchstens eine Anfrage je Sekunde und keine Massenabfragen; TreeCraft hält das ein und merkt sich jede Antwort.").small().weak());
                ui.hyperlink_to(RichText::new("Nutzungsbedingungen des Dienstes").small(), geocode::POLICY_URL);
                ui.label(RichText::new(geocode::ATTRIBUTION).small().weak());
            });
            ui.label(RichText::new(match missing.len() {
                0 => "Alle Orte der Liste haben Koordinaten.".to_string(),
                1 => "1 Ort der Liste ohne eigene Koordinaten".to_string(),
                n => format!("{n} Orte der Liste ohne eigene Koordinaten"),
            }).weak());
        });
        proposals(ui, &mut state.geocode, actions);
        ui.add_space(4.0);
        if let Some(place) = state.selected.as_ref().and_then(|s| places.iter().find(|p| p.full == *s)) {
            if state.fields_for.as_deref() != Some(place.full.as_str()) {
                state.fields_for = Some(place.full.clone());
                let coords = locations.exact(&place.path).or(place.own_coords);
                state.lat = coords.map(|c| format_lat(c.0)).unwrap_or_default();
                state.lon = coords.map(|c| format_lon(c.1)).unwrap_or_default();
            }
            egui::Panel::right("place_detail").default_size(380.0).show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.label(RichText::new(&place.full).font(style::semibold(16.0)));
                    ui.add_space(6.0);
                    widgets::card(ui, "Koordinaten", |ui| {
                        if let Some((lat, lon)) = place.own_coords {
                            ui.label(RichText::new(format!("In der GEDCOM-Datei: {} {}", format_lat(lat), format_lon(lon))).weak());
                        }
                        match coords_of(place, locations) {
                            Some((_, false)) => {
                                ui.label(RichText::new("Bisher nur über den übergeordneten Ort ungefähr bekannt.").weak());
                            }
                            None => {
                                ui.label(RichText::new("Noch keine Koordinaten.").weak());
                            }
                            _ => {}
                        }
                        egui::Grid::new("coords").num_columns(2).show(ui, |ui| {
                            ui.label("Breite");
                            ui.add(egui::TextEdit::singleline(&mut state.lat).hint_text("z. B. N48.30639 oder 48.30639").desired_width(200.0));
                            ui.end_row();
                            ui.label("Länge");
                            ui.add(egui::TextEdit::singleline(&mut state.lon).hint_text("z. B. E14.28611 oder 14.28611").desired_width(200.0));
                            ui.end_row();
                        });
                        let parsed = parse_degrees(&state.lat).zip(parse_degrees(&state.lon)).filter(|(lat, lon)| lat.abs() <= 90.0 && lon.abs() <= 180.0);
                        ui.horizontal(|ui| {
                            if ui.add_enabled(parsed.is_some(), egui::Button::new("Sichern")).clicked() {
                                actions.push(Action::SetLocation { path: place.path.clone(), coords: parsed });
                                state.fields_for = None;
                            }
                            if locations.exact(&place.path).is_some() && ui.button("Entfernen").clicked() {
                                actions.push(Action::SetLocation { path: place.path.clone(), coords: None });
                                state.fields_for = None;
                            }
                            if let Some(((lat, lon), _)) = coords_of(place, locations) {
                                if ui.button("Auf der Karte").clicked() {
                                    actions.push(Action::ShowOnMap { lon, lat });
                                }
                            }
                            if ui.add_enabled(idle, egui::Button::new("Im Internet suchen")).on_hover_text(format!("Sendet den Namen dieses Orts – sonst nichts – an {} und zeigt die Treffer als Vorschlag.", host(&server))).clicked() {
                                actions.push(Action::Geocode(vec![place.full.clone()]));
                            }
                        });
                        if parsed.is_none() && !(state.lat.is_empty() && state.lon.is_empty()) {
                            ui.label(RichText::new("Breite −90 bis 90, Länge −180 bis 180 (Grad mit Dezimalstellen).").small().color(style::WARNING));
                        }
                        ui.label(RichText::new("Koordinaten gelten für alle Stammbäume und stehen nicht in der GEDCOM-Datei (wie die Ortsliste in webtrees).").small().weak());
                    });
                    ui.add_space(8.0);
                    widgets::card(ui, &format!("Ereignisse ({})", place.uses.len()), |ui| {
                        for (xref, tag) in place.uses.iter().take(400) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let parent = if tree.family(xref).is_some() { "FAM" } else { "INDI" };
                                ui.label(RichText::new(tags::label(tag, parent)).weak());
                                widgets::record_link(ui, tree, xref, actions);
                            });
                        }
                        if place.uses.len() > 400 {
                            ui.weak(format!("… und {} weitere", place.uses.len() - 400));
                        }
                    });
                });
            });
        }
        ui.style_mut().interaction.selectable_labels = false;
        TableBuilder::new(ui)
            .id_salt("places")
            .striped(true)
            .resizable(true)
            .sense(Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center))
            .auto_shrink([false, false])
            .column(Column::initial(420.0).at_least(120.0).clip(true))
            .column(Column::initial(90.0).clip(true))
            .column(Column::remainder().at_least(160.0).clip(true))
            .header(24.0, |mut header| {
                for title in ["Ort", "Ereignisse", "Koordinaten"] {
                    header.col(|ui| {
                        ui.label(RichText::new(title).strong());
                    });
                }
            })
            .body(|body| {
                body.rows(23.0, shown.len(), |mut row| {
                    let place = shown[row.index()];
                    row.set_selected(state.selected.as_deref() == Some(place.full.as_str()));
                    row.col(|ui| {
                        ui.label(&place.full);
                    });
                    row.col(|ui| {
                        ui.label(place.uses.len().to_string());
                    });
                    row.col(|ui| match coords_of(place, locations) {
                        Some(((lat, lon), true)) => {
                            ui.label(format!("{} {}", format_lat(lat), format_lon(lon)));
                        }
                        Some(((lat, lon), false)) => {
                            ui.label(RichText::new(format!("≈ {} {}", format_lat(lat), format_lon(lon))).weak());
                        }
                        None => {
                            ui.label(RichText::new("–").weak());
                        }
                    });
                    if row.response().clicked() {
                        state.selected = Some(place.full.clone());
                    }
                });
            });
    }

    pub(super) fn import_places(&mut self, text: &str) {
        match crate::places::parse_csv(text) {
            Ok(rows) => {
                let mut added = 0;
                for (path, lat, lon) in &rows {
                    match self.store.set_location(path, Some((*lat, *lon))) {
                        Ok(true) => added += 1,
                        Ok(false) => {}
                        Err(e) => {
                            self.error(e.to_string());
                            return;
                        }
                    }
                }
                self.epoch += 1;
                self.info(format!("{} Orte gelesen, {added} neu aufgenommen.", rows.len()));
            }
            Err(e) => self.error(e),
        }
    }
}

/// What the search on the internet found: a list to tick off and take over.
fn proposals(ui: &mut egui::Ui, geo: &mut GeocodeState, actions: &mut Vec<Action>) {
    if geo.job.is_none() && geo.proposals.is_empty() {
        return;
    }
    ui.add_space(4.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new("Vorschläge aus dem Internet").strong());
            if let Some(job) = &geo.job {
                ui.add(egui::ProgressBar::new(job.done as f32 / job.total.max(1) as f32).desired_width(180.0).text(format!("{} von {}", job.done, job.total)));
                if ui.button("Abbrechen").clicked() {
                    job.stop.store(true, Ordering::Relaxed);
                }
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
        });
        egui::ScrollArea::vertical().id_salt("proposals").max_height(230.0).auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("proposals").num_columns(5).striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
                for (i, proposal) in geo.proposals.iter_mut().enumerate() {
                    ui.add_enabled(!proposal.hits.is_empty(), egui::Checkbox::new(&mut proposal.take, proposal.place.as_str()));
                    let Some(hit) = proposal.hits.get(proposal.chosen).cloned() else {
                        match &proposal.error {
                            Some(e) => ui.label(RichText::new(e).color(style::WARNING)),
                            None => ui.label(RichText::new("nichts gefunden").weak()),
                        };
                        ui.end_row();
                        continue;
                    };
                    if proposal.hits.len() == 1 {
                        ui.add(egui::Label::new(&hit.name).truncate());
                    } else {
                        egui::ComboBox::from_id_salt(("hit", i)).selected_text(&hit.name).width(360.0).truncate().show_ui(ui, |ui| {
                            for (n, other) in proposal.hits.iter().enumerate() {
                                if ui.selectable_value(&mut proposal.chosen, n, format!("{} ({})", other.name, other.kind)).clicked() {
                                    // Chosen by hand: that is the look that was missing.
                                    proposal.take = true;
                                }
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&hit.kind).weak());
                        if !proposal.certain {
                            ui.label(RichText::new("bitte prüfen").color(style::WARNING)).on_hover_text("Der Ort wurde nur mit verkürztem Namen gefunden, oder der Treffer trägt nicht alle Teile des Ortsnamens.");
                        }
                    });
                    ui.label(format!("{} {}", format_lat(hit.lat), format_lon(hit.lon)));
                    if ui.small_button("Karte").on_hover_text("Den Treffer auf der Karte zeigen").clicked() {
                        actions.push(Action::ShowOnMap { lon: hit.lon, lat: hit.lat });
                    }
                    ui.end_row();
                }
            });
        });
        ui.horizontal(|ui| {
            let ticked = geo.proposals.iter().filter(|p| p.take && !p.hits.is_empty()).count();
            if ui.add_enabled(ticked > 0, egui::Button::new(format!("Ausgewählte übernehmen ({ticked})"))).clicked() {
                let taken: Vec<(Vec<String>, (f64, f64))> = geo.proposals.iter().filter(|p| p.take).filter_map(|p| p.hits.get(p.chosen).map(|h| (split_place(&p.place), (h.lat, h.lon)))).collect();
                geo.proposals.retain(|p| !(p.take && !p.hits.is_empty()));
                actions.push(Action::SetLocations(taken));
            }
            if geo.job.is_none() && ui.button("Liste schließen").clicked() {
                geo.proposals.clear();
            }
            ui.label(RichText::new(geocode::ATTRIBUTION).small().weak());
        });
    });
}
