//! The places of the tree and their coordinates.

use crate::i18n::{Lang, tr, tn, t, tf};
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
        0..=1 => t!("wenige Sekunden").to_string(),
        2..=89 => tn!(n, "etwa 1 Sekunde", "etwa {n} Sekunden"),
        _ => tn!(n.div_ceil(60), "etwa 1 Minute", "etwa {n} Minuten", n = n.div_ceil(60)),
    }
}

/// Degrees the way people write and paste them: "N48.30639", "48,3°", "O 14.5", "48° 18' 23\" N".
/// The letter must suit the field, the number the globe. "O" is east in German (Ost), west in
/// the Romance languages (ouest, oeste, ovest) and nothing elsewhere.
fn typed_degrees(text: &str, latitude: bool) -> Option<f64> {
    let text = text.trim().to_uppercase();
    let letters: String = text.chars().filter(|c| c.is_alphabetic()).collect();
    let negative = match (letters.as_str(), latitude) {
        ("", _) => false,
        ("N", true) | ("E", false) => false,
        ("S", true) | ("W", false) => true,
        ("O", false) => match crate::i18n::lang() {
            Lang::De => false,
            Lang::Fr | Lang::Es | Lang::It => true,
            _ => return None,
        },
        _ => return None,
    };
    let rest = text.trim_matches(|c: char| c.is_alphabetic() || c.is_whitespace());
    let value = if rest.contains(['°', '\'', '′', '’']) {
        // Degrees, minutes, seconds.
        let parts: Vec<f64> = rest.split(['°', '\'', '′', '’', '"', '″', '”', ' ']).filter(|p| !p.is_empty()).map(|p| parse_degrees(p)).collect::<Option<_>>()?;
        let (first, small) = parts.split_first()?;
        if small.len() > 2 || small.iter().any(|p| !(0.0..60.0).contains(p)) {
            return None;
        }
        let size = first.abs() + small.iter().zip([60.0, 3600.0]).map(|(p, d)| p / d).sum::<f64>();
        if *first < 0.0 { -size } else { size }
    } else {
        parse_degrees(rest)?
    };
    let value = if negative { -value } else { value };
    (value.abs() <= if latitude { 90.0 } else { 180.0 }).then_some(value)
}

/// Latitude and longitude pasted together, as map programs give them: "48.30639, 14.28611".
fn split_pair(text: &str) -> Option<(String, String)> {
    let cuts = text.char_indices().filter(|(_, c)| matches!(c, ',' | ';' | ' ' | '\t' | '/')).map(|(i, c)| (i, c.len_utf8()));
    // "48,3 14,2": the comma may belong to the number, so a cut elsewhere is tried first.
    let mut cuts: Vec<(usize, usize)> = cuts.collect();
    cuts.sort_by_key(|(i, _)| text[*i..].starts_with(','));
    cuts.into_iter().find_map(|(i, len)| {
        let clean = |t: &str| t.trim_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '/')).to_string();
        let (a, b) = (clean(&text[..i]), clean(&text[i + len..]));
        // "48,3" is one number and not two.
        let whole = |t: &str| t.chars().all(|c| c.is_ascii_digit());
        (!(whole(&a) && whole(&b)) && typed_degrees(&a, true).is_some() && typed_degrees(&b, false).is_some()).then_some((a, b))
    })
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
    /// The fields as they were filled.
    saved: (String, String),
    /// What was typed for a place and not saved before another one was looked at.
    drafts: HashMap<String, (String, String)>,
    pub geocode: GeocodeState,
}

impl PlacesState {
    /// Ends a search that is still running.
    pub fn stop(&self) {
        if let Some(job) = &self.geocode.job {
            job.stop.store(true, Ordering::Relaxed);
        }
    }

    /// Fills the coordinate fields for this place. What was typed for the last one is kept;
    /// its name is returned then.
    fn fill_fields(&mut self, place: &str, saved: (String, String)) -> Option<String> {
        let mut left = None;
        if self.fields_for.as_deref() != Some(place) {
            if let Some(old) = self.fields_for.take().filter(|_| (&self.lat, &self.lon) != (&self.saved.0, &self.saved.1)) {
                self.drafts.insert(old.clone(), (std::mem::take(&mut self.lat), std::mem::take(&mut self.lon)));
                left = Some(old);
            }
            (self.lat, self.lon) = self.drafts.remove(place).unwrap_or_else(|| saved.clone());
            self.fields_for = Some(place.to_string());
            self.saved = saved;
        } else if self.saved != saved {
            (self.lat, self.lon) = saved.clone();
            self.saved = saved;
        }
        left
    }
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
                _ => self.info(if stopped { tf!("Suche abgebrochen: für {with} Orte Vorschläge, {without} ohne Treffer.") } else { tf!("Suche beendet: für {with} Orte Vorschläge, {without} ohne Treffer.") }),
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
            n => tn!(n, "Koordinaten für 1 Ort übernommen.", "Koordinaten für {n} Orte übernommen."),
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
        let shown: Vec<&Place> = places.iter().filter(|p| words.is_empty() || words.iter().all(|w| fold(&p.full).contains(w.as_str()))).filter(|p| !state.only_missing || coords_of(p, locations).is_none()).collect();
        let with = places.iter().filter(|p| coords_of(p, locations).is_some_and(|c| c.1)).count();
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut state.filter).hint_text(t!("Orte filtern")).desired_width(220.0));
            ui.checkbox(&mut state.only_missing, t!("nur ohne Koordinaten")).on_hover_text(t!("Blendet alle Orte aus, deren Lage bekannt ist"));
            ui.label(RichText::new(tf!("{} von {} Orten · {with} mit eigenen Koordinaten", shown.len(), places.len())).weak()).on_hover_text(t!("Orte ohne eigene Koordinaten liegen auf der Karte höchstens ungefähr: dort, wo der übergeordnete Ort liegt (mit ≈ gezeigt)."));
        });
        // The search on the internet: for everything in the list that has no coordinates of
        // its own.
        let missing: Vec<&Place> = shown.iter().copied().filter(|p| p.own_coords.is_none() && locations.exact(&p.path).is_none()).collect();
        let idle = state.geocode.job.is_none() && !server.is_empty();
        ui.horizontal_wrapped(|ui| {
            let button = ui.add_enabled(idle && !missing.is_empty(), egui::Button::new(t!("Koordinaten im Internet suchen …")));
            let button = button.on_hover_text(t!("Sucht die Orte der Liste, die keine eigenen Koordinaten haben, bei einem Ortssuchdienst. Gesendet werden nur die Ortsnamen.")).on_disabled_hover_text(if server.is_empty() {
                t!("Der Suchdienst ist abgeschaltet (kein Dienst eingetragen).")
            } else if shown.is_empty() {
                t!("In der Liste steht kein Ort.")
            } else if missing.is_empty() {
                t!("Alle Orte der Liste haben Koordinaten.")
            } else {
                t!("Die Suche läuft.")
            });
            if button.clicked() {
                let own = if server == geocode::DEFAULT_SERVER {
                    tf!("\n\nDer Dienst von OpenStreetMap ist für gelegentliche Suchen einzelner Nutzer gedacht, nicht für Massenabfragen. Es gelten seine Nutzungsbedingungen:\n{}", geocode::POLICY_URL)
                } else {
                    String::new()
                };
                actions.push(Action::Confirm {
                    title: t!("Koordinaten im Internet suchen").into(),
                    text: tn!(missing.len(), "Für 1 Ort ohne eigene Koordinaten wird der Ortsname an {host} gesendet – nur der Name, keine Personen und keine Daten.", "Für {n} Orte ohne eigene Koordinaten werden die Ortsnamen an {host} gesendet – nur die Namen der Orte, keine Personen und keine Daten.", n = missing.len(), host = host(&server)) + "\n\n" + &tf!("Es läuft eine Anfrage nach der anderen, höchstens eine je Sekunde ({}). Antworten werden gemerkt und nicht noch einmal abgefragt. Die Treffer sind Vorschläge: Übernommen wird erst, was du bestätigst.{own}",
                        seconds(missing.len()),
                    ),
                    button: t!("Suchen").into(),
                    then: Box::new(Action::Geocode(missing.iter().map(|p| p.full.clone()).collect())),
                });
            }
            ui.menu_button(t!("Suchdienst"), |ui| {
                ui.set_width(380.0);
                ui.horizontal(|ui| {
                    ui.label(t!("Adresse des Ortssuchdienstes"));
                    widgets::help(ui, t!("Ein Dienst der Bauart Nominatim. Ein leeres Feld schaltet die Suche ab.\n\nDer öffentliche Dienst von OpenStreetMap erlaubt höchstens eine Anfrage je Sekunde und keine Massenabfragen; TreeCraft hält das ein und merkt sich jede Antwort."));
                });
                let field = state.geocode.server.get_or_insert_with(String::new);
                let mut changed = ui.add(egui::TextEdit::singleline(field).desired_width(f32::INFINITY)).changed();
                if ui.button(t!("Standard: OpenStreetMap")).on_hover_text(t!("Trägt wieder den öffentlichen Dienst von OpenStreetMap ein")).clicked() {
                    *field = geocode::DEFAULT_SERVER.to_string();
                    changed = true;
                }
                if changed {
                    let _ = store.set_setting(SERVER_SETTING, field.trim());
                }
                ui.add_space(4.0);
                ui.hyperlink_to(RichText::new(t!("Nutzungsbedingungen des Dienstes")).small(), geocode::POLICY_URL);
                ui.label(RichText::new(tr(geocode::ATTRIBUTION)).small().weak());
            }).response.on_hover_text(t!("Welcher Dienst im Internet nach Koordinaten gefragt wird, oder keiner"));
            ui.label(RichText::new(match missing.len() {
                0 if shown.is_empty() => String::new(),
                0 => t!("Alle Orte der Liste haben Koordinaten.").to_string(),
                n => tn!(n, "1 Ort der Liste ohne eigene Koordinaten", "{n} Orte der Liste ohne eigene Koordinaten"),
            }).weak());
            if ui.button(t!("Ortsliste importieren …")).on_hover_text(t!("Liest Orte mit Koordinaten aus einer CSV-Datei, wie sie webtrees schreibt. Vorhandene Koordinaten werden erst nach einer Rückfrage ersetzt.")).clicked() {
                actions.push(Action::ImportPlacesDialog);
            }
            if ui.button(t!("Ortsliste exportieren …")).on_hover_text(t!("Schreibt alle bekannten Koordinaten in eine CSV-Datei, zum Sichern oder für webtrees")).clicked() {
                actions.push(Action::ExportPlacesDialog);
            }
        });
        proposals(ui, &mut state.geocode, actions);
        ui.add_space(4.0);
        if let Some(place) = state.selected.as_ref().and_then(|s| places.iter().find(|p| p.full == *s)) {
            let coords = locations.exact(&place.path).or(place.own_coords);
            let saved = coords.map(|c| (format_lat(c.0), format_lon(c.1))).unwrap_or_default();
            if let Some(old) = state.fill_fields(&place.full, saved) {
                actions.push(Action::Info(tf!("Die Koordinaten für „{}“ sind noch nicht gesichert. Sie stehen wieder in den Feldern, sobald du den Ort anklickst.", widgets::shorten(&old, 40))));
            }
            egui::Panel::right("place_detail").default_size((ui.available_width() * 0.45).min(380.0)).show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.label(RichText::new(&place.full).font(style::semibold(16.0)));
                    ui.add_space(6.0);
                    widgets::card_with_help(ui, t!("Koordinaten"), t!("Die Lage des Ortes in Grad. Sie gilt für alle Stammbäume und wird beim Exportieren in die GEDCOM-Datei geschrieben. Steht dort schon eine, gilt die aus der Datei.\n\nAus einem Kartenprogramm lassen sich beide Zahlen auf einmal in das Feld Breite einfügen."), |ui| {
                        if let Some((lat, lon)) = place.own_coords {
                            ui.label(RichText::new(tf!("In der GEDCOM-Datei: {} {}", format_lat(lat), format_lon(lon))).weak());
                        }
                        match coords_of(place, locations) {
                            Some((_, false)) => {
                                ui.label(RichText::new(t!("Bisher nur über den übergeordneten Ort ungefähr bekannt.")).weak());
                            }
                            None => {
                                ui.label(RichText::new(t!("Noch keine Koordinaten.")).weak());
                            }
                            _ => {}
                        }
                        let mut enter = false;
                        let width = (ui.available_width() - 60.0).clamp(100.0, 200.0);
                        egui::Grid::new("coords").num_columns(2).show(ui, |ui| {
                            let label = ui.label(t!("Breite"));
                            let field = ui.add(egui::TextEdit::singleline(&mut state.lat).hint_text(t!("z. B. 48.30639")).desired_width(width)).labelled_by(label.id);
                            enter |= field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            // Both numbers at once, copied from a map program.
                            let pasted = field.changed() && ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))));
                            if field.lost_focus() || pasted {
                                if let Some((lat, lon)) = split_pair(&state.lat) {
                                    (state.lat, state.lon) = (lat, lon);
                                }
                            }
                            field.on_hover_text(t!("Nord-Süd-Lage in Grad: 48.30639, N48.30639 oder 48° 18' 23\""));
                            ui.end_row();
                            let label = ui.label(t!("Länge"));
                            let field = ui.add(egui::TextEdit::singleline(&mut state.lon).hint_text(t!("z. B. 14.28611")).desired_width(width)).labelled_by(label.id);
                            enter |= field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            field.on_hover_text(t!("Ost-West-Lage in Grad: 14.28611, O14.28611 oder 14° 17' 10\". Westlich von London mit Minus oder W."));
                            ui.end_row();
                        });
                        let parsed = typed_degrees(&state.lat, true).zip(typed_degrees(&state.lon, false));
                        ui.horizontal_wrapped(|ui| {
                            let save = ui.add_enabled(parsed.is_some(), egui::Button::new(t!("Sichern"))).on_hover_text(t!("Merkt sich diese Koordinaten (Enter)")).on_disabled_hover_text(t!("Dazu braucht es eine gültige Breite und Länge."));
                            if save.clicked() || (enter && parsed.is_some()) {
                                actions.push(Action::SetLocation { path: place.path.clone(), coords: parsed });
                            }
                            if locations.exact(&place.path).is_some() && ui.button(t!("Entfernen")).on_hover_text(t!("Löscht die Koordinaten, nicht den Ort")).clicked() {
                                actions.push(Action::Confirm {
                                    title: t!("Koordinaten entfernen?").into(),
                                    text: tf!("„{}“ hat danach keine Koordinaten mehr, in keinem Stammbaum. Das lässt sich nicht zurücknehmen.", place.full),
                                    button: t!("Entfernen").into(),
                                    then: Box::new(Action::SetLocation { path: place.path.clone(), coords: None }),
                                });
                            }
                            if let Some(((lat, lon), _)) = coords_of(place, locations) {
                                if ui.button(t!("Auf der Karte")).on_hover_text(t!("Zeigt, wo der Ort liegt")).clicked() {
                                    actions.push(Action::ShowOnMap { lon, lat });
                                }
                            }
                            if ui.add_enabled(idle, egui::Button::new(t!("Im Internet suchen"))).on_hover_text(tf!("Sendet den Namen dieses Orts – sonst nichts – an {} und zeigt die Treffer als Vorschlag.", host(&server))).on_disabled_hover_text(if server.is_empty() { t!("Der Suchdienst ist abgeschaltet (kein Dienst eingetragen).") } else { t!("Die Suche läuft schon.") }).clicked() {
                                actions.push(Action::Geocode(vec![place.full.clone()]));
                            }
                        });
                        if parsed.is_none() && !(state.lat.is_empty() && state.lon.is_empty()) {
                            ui.label(RichText::new(t!("Breite −90 bis 90, Länge −180 bis 180 (Grad mit Dezimalstellen).")).small().color(style::WARNING));
                        }
                    });
                    ui.add_space(8.0);
                    widgets::card(ui, &tf!("Ereignisse ({})", place.uses.len()), |ui| {
                        for (xref, tag) in place.uses.iter().take(400) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let parent = if tree.family(xref).is_some() { "FAM" } else { "INDI" };
                                ui.label(RichText::new(tags::label(tag, parent)).weak());
                                widgets::record_link(ui, tree, xref, actions);
                            });
                        }
                        if place.uses.len() > 400 {
                            ui.weak(tf!("… und {} weitere", place.uses.len() - 400));
                        }
                    });
                });
            });
        }
        if shown.is_empty() {
            ui.weak(if places.is_empty() { t!("Noch keine Orte. Sie erscheinen hier, sobald sie bei einem Ereignis eingetragen sind.") } else { t!("Kein Ort passt zum Filter.") });
            if !places.is_empty() && ui.button(t!("Alle Orte zeigen")).clicked() {
                state.filter.clear();
                state.only_missing = false;
            }
            return;
        }
        ui.style_mut().interaction.selectable_labels = false;
        let name_width = (ui.available_width() - 290.0).clamp(120.0, 420.0);
        TableBuilder::new(ui)
            .id_salt(("places", (name_width / 60.0) as i32))
            .striped(true)
            .resizable(true)
            .sense(Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center))
            .auto_shrink([false, false])
            .column(Column::initial(name_width).at_least(120.0).clip(true))
            .column(Column::initial(90.0).clip(true))
            .column(Column::remainder().at_least(160.0).clip(true))
            .header(24.0, |mut header| {
                for title in [t!("Ort"), t!("Ereignisse"), t!("Koordinaten")] {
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
                        widgets::cell(ui, &place.full);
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

    /// Takes places with coordinates from a table. Those that are known with other
    /// coordinates are left alone; they are returned.
    pub(super) fn add_places(&mut self, text: &str) -> Result<(usize, usize, Vec<(Vec<String>, (f64, f64))>), String> {
        let rows = crate::places::parse_csv(text)?;
        let known = Locations::new(&self.store.locations().map_err(|e| e.to_string())?);
        let (mut added, mut other) = (0, Vec::new());
        for (path, lat, lon) in &rows {
            match known.exact(path) {
                Some((a, b)) if (a - lat).abs() < 1e-5 && (b - lon).abs() < 1e-5 => {}
                Some(_) => other.push((path.clone(), (*lat, *lon))),
                None => {
                    self.store.set_location(path, Some((*lat, *lon))).map_err(|e| e.to_string())?;
                    added += 1;
                }
            }
        }
        self.epoch += 1;
        Ok((rows.len(), added, other))
    }

    pub(super) fn import_places(&mut self, text: &str) {
        match self.add_places(text) {
            Ok((read, added, other)) => {
                self.info(tf!("{read} Orte gelesen, {added} neu aufgenommen."));
                if !other.is_empty() {
                    let examples: Vec<String> = other.iter().take(3).map(|(path, _)| format!("„{}“", path.iter().rev().cloned().collect::<Vec<_>>().join(", "))).collect();
                    self.actions.push(Action::Confirm {
                        title: t!("Vorhandene Koordinaten ersetzen?").into(),
                        text: tf!("{} Orte der Datei haben hier schon andere Koordinaten, zum Beispiel {}. Ersetzen lässt sich nicht zurücknehmen.", other.len(), examples.join(", ")),
                        button: t!("Ersetzen").into(),
                        then: Box::new(Action::SetLocations(other)),
                    });
                }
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
            ui.label(RichText::new(t!("Vorschläge aus dem Internet")).strong());
            if let Some(job) = &geo.job {
                ui.add(egui::ProgressBar::new(job.done as f32 / job.total.max(1) as f32).desired_width(180.0).text(tf!("{} von {}", job.done, job.total)));
                if ui.button(t!("Abbrechen")).on_hover_text(t!("Beendet die Suche. Was schon gefunden wurde, bleibt.")).clicked() {
                    job.stop.store(true, Ordering::Relaxed);
                }
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
        });
        egui::ScrollArea::both().id_salt("proposals").max_height(230.0).auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("proposals").num_columns(5).striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
                for (i, proposal) in geo.proposals.iter_mut().enumerate() {
                    ui.add_enabled(!proposal.hits.is_empty(), egui::Checkbox::new(&mut proposal.take, proposal.place.as_str()));
                    let Some(hit) = proposal.hits.get(proposal.chosen).cloned() else {
                        match &proposal.error {
                            Some(e) => ui.label(RichText::new(e).color(style::WARNING)),
                            None => ui.label(RichText::new(t!("nichts gefunden")).weak()),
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
                            ui.label(RichText::new(t!("bitte prüfen")).color(style::WARNING)).on_hover_text(t!("Der Ort wurde nur mit verkürztem Namen gefunden, oder der Treffer trägt nicht alle Teile des Ortsnamens."));
                        }
                    });
                    ui.label(format!("{} {}", format_lat(hit.lat), format_lon(hit.lon)));
                    if ui.small_button(t!("Karte")).on_hover_text(t!("Den Treffer auf der Karte zeigen")).clicked() {
                        actions.push(Action::ShowOnMap { lon: hit.lon, lat: hit.lat });
                    }
                    ui.end_row();
                }
            });
        });
        ui.horizontal(|ui| {
            let ticked = geo.proposals.iter().filter(|p| p.take && !p.hits.is_empty()).count();
            if ui.add_enabled(ticked > 0, egui::Button::new(tf!("Ausgewählte übernehmen ({ticked})"))).on_hover_text(t!("Merkt sich die Koordinaten aller Orte mit Haken")).on_disabled_hover_text(t!("Erst bei wenigstens einem Treffer den Haken setzen.")).clicked() {
                let taken: Vec<(Vec<String>, (f64, f64))> = geo.proposals.iter().filter(|p| p.take).filter_map(|p| p.hits.get(p.chosen).map(|h| (split_place(&p.place), (h.lat, h.lon)))).collect();
                geo.proposals.retain(|p| !(p.take && !p.hits.is_empty()));
                actions.push(Action::SetLocations(taken));
            }
            if geo.job.is_none() && ui.button(t!("Liste schließen")).on_hover_text(t!("Verwirft die übrigen Vorschläge")).clicked() {
                geo.proposals.clear();
            }
            ui.label(RichText::new(tr(geocode::ATTRIBUTION)).small().weak());
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn degrees_as_people_write_them() {
        for (text, latitude, wanted) in [("48.30639", true, 48.30639), ("N48,3", true, 48.3), ("48,3° N", true, 48.3), ("O 14.5", false, 14.5), ("E14.5°", false, 14.5), ("W 3", false, -3.0), ("-3.5", false, -3.5), ("48° 18' 36\"", true, 48.31), ("S 48°30'", true, -48.5)] {
            let value = typed_degrees(text, latitude).unwrap_or_else(|| panic!("{text}"));
            assert!((value - wanted).abs() < 1e-9, "{text}: {value}");
        }
        for (text, latitude) in [("", true), ("91", true), ("181", false), ("O 14", true), ("N 48", false), ("Linz", true), ("48° 61'", true), ("nan", true), ("inf", false), ("48.3 14.2", true)] {
            assert_eq!(typed_degrees(text, latitude), None, "{text}");
        }
    }

    #[test]
    fn two_numbers_at_once() {
        let pair = |t: &str| split_pair(t).map(|(a, b)| (typed_degrees(&a, true).unwrap(), typed_degrees(&b, false).unwrap()));
        for text in ["48.3, 14.25", "48.3,14.25", "48.3 14.25", "48,3 14,25", "48,3; 14,25", "N48.3 E14.25", "48.3° N, 14.25° O"] {
            assert_eq!(pair(text), Some((48.3, 14.25)), "{text}");
        }
        for text in ["48.3", "48,3", "48,30639", "", "N 48.3", "Linz, Wien"] {
            assert_eq!(pair(text), None, "{text}");
        }
    }
}
