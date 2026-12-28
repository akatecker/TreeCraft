//! The places of the tree and their coordinates.

use egui::{Align, Layout, RichText, Sense};
use egui_extras::{Column, TableBuilder};

use super::{Action, App, style, widgets};
use crate::model::fold;
use crate::places::{Locations, Place, coords_of, format_lat, format_lon, parse_degrees};
use crate::tags;

#[derive(Default)]
pub struct PlacesState {
    pub filter: String,
    pub only_missing: bool,
    pub selected: Option<String>,
    /// The place the coordinate fields were filled for.
    fields_for: Option<String>,
    lat: String,
    lon: String,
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

    pub(super) fn places_view(&mut self, ui: &mut egui::Ui) {
        self.ensure_places();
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
