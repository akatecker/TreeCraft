//! The places of the tree on a map.
//!
//! Without the online map TreeCraft draws only a grid of degrees and the places. With it
//! (off until the user turns it on) the map pictures come from OpenStreetMap: the request
//! names the part of the map that is shown, never anything from the tree.

use crate::i18n::{tn, t, tf};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};

use egui::{Color32, FontId, Pos2, RichText, Sense, Stroke, Vec2};

use super::{Action, App, View, style, widgets};
use crate::places::coords_of;
use crate::store::Store;

const TILE: f64 = 256.0;
const TILE_SERVER: &str = "https://tile.openstreetmap.org";
const MAX_FETCHES: usize = 2;

type TileKey = (u8, u32, u32);

enum Tile {
    Loading,
    Ready(egui::TextureHandle),
    Failed,
}

/// The part of the map a view shows.
#[derive(Clone, Copy, Debug)]
pub struct Viewport {
    /// Longitude and latitude of the middle of the view.
    pub centre: (f64, f64),
    pub zoom: f64,
    pub fitted: bool,
}

impl Default for Viewport {
    fn default() -> Self {
        Viewport { centre: (14.0, 48.0), zoom: 5.0, fitted: false }
    }
}

impl Viewport {
    /// Shows the area between two corners (longitude, latitude) with some room around it.
    pub fn fit(&mut self, a: (f64, f64), b: (f64, f64), size: Vec2, max_zoom: f64) {
        let (p, q) = (project(a.0, a.1), project(b.0, b.1));
        let (w, h) = ((p.0 - q.0).abs(), (p.1 - q.1).abs());
        self.centre = unproject((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0);
        let need = (w / (size.x as f64 - 120.0).max(50.0)).max(h / (size.y as f64 - 120.0).max(50.0));
        self.zoom = if need > 0.0 { (1.0 / need).log2().clamp(1.0, max_zoom) } else { max_zoom.min(10.0) };
        self.fitted = true;
    }
}

/// Where the map is on the screen: turns longitude and latitude into points.
#[derive(Clone, Copy)]
pub struct Projection {
    pub rect: egui::Rect,
    cx: f64,
    cy: f64,
    pub scale: f64,
}

impl Projection {
    pub fn screen(&self, lon: f64, lat: f64) -> Pos2 {
        let (x, y) = project(lon, lat);
        self.world(x, y)
    }

    fn world(&self, x: f64, y: f64) -> Pos2 {
        Pos2::new(self.rect.center().x + ((x - self.cx) * self.scale) as f32, self.rect.center().y + ((y - self.cy) * self.scale) as f32)
    }
}

pub struct MapState {
    pub online: bool,
    pub view: Viewport,
    tiles: HashMap<TileKey, Tile>,
    fetching: usize,
    tx: Sender<(TileKey, Result<egui::ColorImage, String>)>,
    rx: Receiver<(TileKey, Result<egui::ColorImage, String>)>,
    /// Why the last map picture could not be loaded.
    error: Option<String>,
    selected: Option<String>,
}

/// Position in the world picture at zoom 0 (256 points wide), from longitude and latitude.
fn project(lon: f64, lat: f64) -> (f64, f64) {
    let lat = lat.clamp(-85.0511, 85.0511).to_radians();
    ((lon + 180.0) / 360.0 * TILE, (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::PI) / 2.0 * TILE)
}

fn unproject(x: f64, y: f64) -> (f64, f64) {
    let lon = x / TILE * 360.0 - 180.0;
    let n = std::f64::consts::PI * (1.0 - 2.0 * y / TILE);
    (lon, n.sinh().atan().to_degrees())
}

fn tile_file(key: TileKey) -> std::path::PathBuf {
    crate::store::data_dir().join("tiles").join(key.0.to_string()).join(key.1.to_string()).join(format!("{}.png", key.2))
}

/// Gets one map picture from the tile server.
fn download(key: TileKey) -> Result<Vec<u8>, String> {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(20)))
        .user_agent(concat!("TreeCraft/", env!("CARGO_PKG_VERSION"), " (desktop genealogy program)"))
        .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).build())
        .build();
    let agent: ureq::Agent = config.into();
    let mut response = agent.get(format!("{TILE_SERVER}/{}/{}/{}.png", key.0, key.1, key.2)).call().map_err(|e| e.to_string())?;
    response.body_mut().with_config().limit(4 * 1024 * 1024).read_to_vec().map_err(|e| e.to_string())
}

/// Reads a map picture from the folder of kept pictures, else from the tile server.
fn fetch(key: TileKey) -> Result<egui::ColorImage, String> {
    let file = tile_file(key);
    let bytes = match std::fs::read(&file) {
        Ok(bytes) => bytes,
        Err(_) => {
            let bytes = download(key)?;
            if let Some(dir) = file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&file, &bytes);
            bytes
        }
    };
    let picture = image::load_from_memory(&bytes).map_err(|e| e.to_string())?.to_rgba8();
    Ok(egui::ColorImage::from_rgba_unmultiplied([picture.width() as usize, picture.height() as usize], picture.as_raw()))
}

impl MapState {
    pub fn new(online: bool) -> MapState {
        let (tx, rx) = channel();
        MapState { online, view: Viewport::default(), tiles: HashMap::new(), fetching: 0, tx, rx, error: None, selected: None }
    }

    pub fn set_online(&mut self, store: &Store, online: bool) {
        self.online = online;
        let _ = store.set_setting("online_map", if online { "1" } else { "0" });
        self.error = None;
        if !online {
            self.tiles.clear();
        }
    }

    /// Another tree lies elsewhere on the map.
    pub fn forget_tree(&mut self) {
        self.selected = None;
        self.view.fitted = false;
    }

    pub fn show(&mut self, lon: f64, lat: f64) {
        self.view.centre = (lon, lat);
        self.view.zoom = self.view.zoom.max(9.0);
        self.view.fitted = true;
    }

    /// The checkbox for the online map with its explanation.
    pub fn online_switch(&mut self, store: &Store, ui: &mut egui::Ui) {
        let mut online = self.online;
        ui.checkbox(&mut online, t!("Online-Karte (OpenStreetMap)")).on_hover_text(
            t!("Lädt die Kartenbilder von tile.openstreetmap.org und merkt sie sich im Datenordner. Dabei erfährt dieser Dienst, welcher Kartenausschnitt gezeigt wird – aber keine Namen, Daten oder Orte aus dem Stammbaum. Ohne Haken arbeitet TreeCraft ganz ohne Internet."),
        );
        if self.online && let Some(error) = &self.error {
            ui.label(RichText::new(t!("Kartenbilder lassen sich nicht laden")).color(style::WARNING)).on_hover_text(error);
        }
        if online != self.online {
            self.set_online(store, online);
        }
    }

    /// Draws the map itself – the pictures of the online map, else a grid of degrees – into
    /// the rest of the window and handles moving and zooming. What lies on the map is drawn
    /// by the caller with the returned projection.
    pub fn base(&mut self, view: &mut Viewport, ui: &mut egui::Ui) -> (egui::Response, egui::Painter, Projection) {
        let state = self;
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = response.rect;
        // Moving and zooming.
        let scale = 2f64.powf(view.zoom);
        let (mut cx, mut cy) = project(view.centre.0, view.centre.1);
        if response.dragged() {
            let d = response.drag_delta();
            cx -= d.x as f64 / scale;
            cy -= d.y as f64 / scale;
        }
        if let Some(pointer) = response.hover_pos() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let step = if pinch != 1.0 { (pinch as f64).log2() } else { scroll as f64 / 120.0 };
            let double = response.double_clicked();
            if step != 0.0 || double {
                let new_zoom = (view.zoom + if double { 1.0 } else { step }).clamp(1.0, 18.0);
                let new_scale = 2f64.powf(new_zoom);
                let off = pointer - rect.center();
                // The point under the pointer stays where it is.
                let (wx, wy) = (cx + off.x as f64 / scale, cy + off.y as f64 / scale);
                cx = wx - off.x as f64 / new_scale;
                cy = wy - off.y as f64 / new_scale;
                view.zoom = new_zoom;
            }
        }
        cy = cy.clamp(0.0, TILE);
        view.centre = unproject(cx, cy);
        let scale = 2f64.powf(view.zoom);
        let projection = Projection { rect, cx, cy, scale };
        let screen = |x: f64, y: f64| projection.world(x, y);
        let dark = ui.visuals().dark_mode && !state.online;
        painter.rect_filled(rect, 4.0, if dark { Color32::from_gray(38) } else { Color32::from_rgb(236, 240, 243) });
        // Map pictures.
        while let Ok((key, picture)) = state.rx.try_recv() {
            state.fetching = state.fetching.saturating_sub(1);
            let tile = match picture {
                Ok(picture) => {
                    state.error = None;
                    Tile::Ready(ui.ctx().load_texture(format!("tile-{}-{}-{}", key.0, key.1, key.2), picture, egui::TextureOptions::LINEAR))
                }
                Err(e) => {
                    state.error = Some(e);
                    Tile::Failed
                }
            };
            state.tiles.insert(key, tile);
        }
        if state.online {
            let z = (view.zoom.round() as i32).clamp(0, 19) as u8;
            let n = 1u32 << z;
            let size = TILE / n as f64;
            let (left, top) = (cx - rect.width() as f64 / 2.0 / scale, cy - rect.height() as f64 / 2.0 / scale);
            let (right, bottom) = (cx + rect.width() as f64 / 2.0 / scale, cy + rect.height() as f64 / 2.0 / scale);
            let (tx0, tx1) = ((left / size).floor() as i64, (right / size).floor() as i64);
            let (ty0, ty1) = (((top / size).floor() as i64).max(0), ((bottom / size).floor() as i64).min(n as i64 - 1));
            let mut wanted = Vec::new();
            for ty in ty0..=ty1 {
                for tx in tx0..=tx1 {
                    let key: TileKey = (z, tx.rem_euclid(n as i64) as u32, ty as u32);
                    let area = egui::Rect::from_min_max(screen(tx as f64 * size, ty as f64 * size), screen((tx + 1) as f64 * size, (ty + 1) as f64 * size));
                    match state.tiles.get(&key) {
                        Some(Tile::Ready(texture)) => {
                            painter.image(texture.id(), area, egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                        }
                        Some(_) => {}
                        None => wanted.push((area.center().distance(rect.center()), key)),
                    }
                }
            }
            // Nearest to the middle first, a few at a time.
            wanted.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (_, key) in wanted {
                if state.fetching >= MAX_FETCHES {
                    break;
                }
                state.fetching += 1;
                state.tiles.insert(key, Tile::Loading);
                let (tx, ctx) = (state.tx.clone(), ui.ctx().clone());
                std::thread::spawn(move || {
                    let _ = tx.send((key, fetch(key)));
                    ctx.request_repaint();
                });
            }
            // Pictures of other zoom levels are dropped once there are many.
            if state.tiles.len() > 600 {
                state.tiles.retain(|k, t| k.0 == z || matches!(t, Tile::Loading));
            }
            let note = t!("© OpenStreetMap-Mitwirkende");
            let galley = painter.layout_no_wrap(note.to_string(), FontId::proportional(10.5), Color32::from_gray(40));
            let at = rect.right_bottom() - galley.size() - Vec2::new(6.0, 4.0);
            painter.rect_filled(egui::Rect::from_min_size(at, galley.size()).expand(3.0), 2.0, Color32::from_rgba_unmultiplied(255, 255, 255, 200));
            painter.galley(at, galley, Color32::from_gray(40));
        } else {
            // Grid of degrees.
            let span = 360.0 * rect.width() as f64 / (TILE * scale);
            let step = [30.0, 10.0, 5.0, 2.0, 1.0, 0.5, 0.2, 0.1, 0.05, 0.02, 0.01].into_iter().find(|s| span / s >= 4.0).unwrap_or(0.01);
            let (lon0, lat1) = unproject(cx - rect.width() as f64 / 2.0 / scale, cy - rect.height() as f64 / 2.0 / scale);
            let (lon1, lat0) = unproject(cx + rect.width() as f64 / 2.0 / scale, cy + rect.height() as f64 / 2.0 / scale);
            let line = Stroke::new(1.0, if dark { Color32::from_gray(64) } else { Color32::from_rgb(210, 217, 223) });
            let text = if dark { Color32::from_gray(120) } else { Color32::from_rgb(140, 150, 158) };
            let label = |v: f64, pos: &str, neg: &str| format!("{}°{}", ((v.abs() * 100.0).round() / 100.0), if v >= 0.0 { pos } else { neg });
            let east = match crate::i18n::lang() {
                crate::i18n::Lang::De => "O",
                _ => "E",
            };
            let west = match crate::i18n::lang() {
                crate::i18n::Lang::Fr | crate::i18n::Lang::Es | crate::i18n::Lang::It => "O",
                _ => "W",
            };
            let mut lon = (lon0 / step).floor() * step;
            while lon <= lon1 {
                let x = screen(project(lon, 0.0).0, 0.0).x;
                painter.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], line);
                painter.text(Pos2::new(x + 3.0, rect.top() + 3.0), egui::Align2::LEFT_TOP, label(lon, east, west), FontId::proportional(10.5), text);
                lon += step;
            }
            let mut lat = (lat0 / step).floor() * step;
            while lat <= lat1 {
                let y = screen(0.0, project(0.0, lat).1).y;
                painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], line);
                painter.text(Pos2::new(rect.left() + 3.0, y - 2.0), egui::Align2::LEFT_BOTTOM, label(lat, "N", "S"), FontId::proportional(10.5), text);
                lat += step;
            }
        }
        (response, painter, projection)
    }
}

struct Marker {
    name: String,
    full: String,
    lon: f64,
    lat: f64,
    count: usize,
}

impl App {
    pub(super) fn map_view(&mut self, ui: &mut egui::Ui) {
        self.ensure_places();
        let (Some(places), Some(locations)) = (&self.cache.places, &self.cache.locations) else { return };
        let mut markers: Vec<Marker> = places
            .iter()
            .filter_map(|p| match coords_of(p, locations) {
                Some(((lat, lon), true)) => Some(Marker { name: p.path.last().cloned().unwrap_or_default(), full: p.full.clone(), lon, lat, count: p.uses.len() }),
                _ => None,
            })
            .collect();
        markers.sort_by(|a, b| b.count.cmp(&a.count));
        let missing = places.len() - markers.len();
        let mut fit = false;
        ui.horizontal_wrapped(|ui| {
            if ui.button("−").on_hover_text(t!("Verkleinern (auch mit dem Mausrad)")).clicked() {
                self.map.view.zoom = (self.map.view.zoom - 1.0).max(1.0);
            }
            if ui.button("+").on_hover_text(t!("Vergrößern (auch mit dem Mausrad)")).clicked() {
                self.map.view.zoom = (self.map.view.zoom + 1.0).min(18.0);
            }
            if ui.button(t!("Alle Orte")).on_hover_text(t!("Zeigt den Teil der Karte, in dem alle Orte des Stammbaums liegen")).clicked() {
                fit = true;
            }
            ui.separator();
            self.map.online_switch(&self.store, ui);
            ui.label(RichText::new(tn!(markers.len(), "1 Ort auf der Karte", "{n} Orte auf der Karte", n = markers.len())).weak());
            widgets::help(ui, t!("Ziehen verschiebt die Karte, Scrollen vergrößert sie. Je größer ein Kreis, desto mehr Ereignisse an diesem Ort; ein Klick zeigt sie. Ohne Online-Karte sind nur das Gradnetz und die Orte zu sehen."));
            if missing > 0 && ui.link(tf!("{missing} ohne Koordinaten")).on_hover_text(t!("Diese Orte fehlen auf der Karte. Der Klick zeigt sie in der Ortsliste, wo du Koordinaten eintragen oder suchen kannst.")).clicked() {
                self.places.only_missing = true;
                self.places.filter.clear();
                self.actions.push(Action::Go(View::Places));
            }
        });
        if markers.is_empty() {
            ui.label(t!("Noch kein Ort hat Koordinaten. Unter „Orte“ kannst du sie eintragen, importieren oder im Internet suchen."));
        }
        if (fit || !self.map.view.fitted) && !markers.is_empty() && ui.available_width() > 50.0 {
            let (lon0, lon1) = markers.iter().fold((f64::MAX, f64::MIN), |a, m| (a.0.min(m.lon), a.1.max(m.lon)));
            let (lat0, lat1) = markers.iter().fold((f64::MAX, f64::MIN), |a, m| (a.0.min(m.lat), a.1.max(m.lat)));
            self.map.view.fit((lon0, lat0), (lon1, lat1), ui.available_size(), 12.0);
        }
        let mut view = self.map.view;
        let (response, painter, projection) = self.map.base(&mut view, ui);
        self.map.view = view;
        let state = &mut self.map;
        let rect = response.rect;
        let dark = ui.visuals().dark_mode && !state.online;
        // Places: the busiest first, names only where there is room.
        let pointer = response.hover_pos();
        let mut hovered: Option<&Marker> = None;
        let mut taken: Vec<egui::Rect> = Vec::new();
        let ink = if dark { Color32::from_gray(225) } else { Color32::from_rgb(40, 44, 48) };
        for marker in &markers {
            let p = projection.screen(marker.lon, marker.lat);
            if !rect.expand(20.0).contains(p) {
                continue;
            }
            let radius = (3.0 + (marker.count as f32).sqrt() * 1.6).min(15.0);
            let selected = state.selected.as_deref() == Some(marker.full.as_str());
            painter.circle_filled(p, radius, if selected { Color32::from_rgb(214, 96, 60) } else { Color32::from_rgba_unmultiplied(52, 122, 168, 215) });
            painter.circle_stroke(p, radius, Stroke::new(1.2, Color32::WHITE));
            if pointer.is_some_and(|m| m.distance(p) <= radius + 3.0) && hovered.is_none() {
                hovered = Some(marker);
            }
            let galley = painter.layout_no_wrap(marker.name.clone(), FontId::proportional(12.0), ink);
            let at = Pos2::new(p.x + radius + 3.0, p.y - galley.size().y / 2.0);
            let area = egui::Rect::from_min_size(at, galley.size()).expand(2.0);
            if !taken.iter().any(|t| t.intersects(area)) {
                // A light edge keeps the name readable on the map picture.
                if state.online {
                    painter.rect_filled(area, 3.0, Color32::from_rgba_unmultiplied(255, 255, 255, 190));
                }
                painter.galley(at, galley, ink);
                taken.push(area);
            }
            taken.push(egui::Rect::from_center_size(p, Vec2::splat(radius * 2.0)));
        }
        if let Some(marker) = hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            response.clone().on_hover_text_at_pointer(format!("{}\n{}", marker.full, tn!(marker.count, "1 Ereignis", "{n} Ereignisse", n = marker.count)));
            if response.clicked() {
                state.selected = Some(marker.full.clone());
                self.places.selected = Some(marker.full.clone());
            }
        }
        if let Some(full) = state.selected.clone() {
            let area = egui::Rect::from_min_size(rect.left_bottom() + Vec2::new(10.0, -64.0), Vec2::new(340.0, 54.0));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
            egui::Frame::popup(ui.style()).show(&mut child, |ui| {
                ui.label(RichText::new(widgets::shorten(&full, 48)).strong()).on_hover_text(&full);
                ui.horizontal(|ui| {
                    if ui.link(t!("Ereignisse an diesem Ort")).on_hover_text(t!("Zeigt den Ort in der Ortsliste, mit allen Personen, die dort etwas erlebt haben")).clicked() {
                        self.places.selected = Some(full.clone());
                        self.actions.push(Action::Go(View::Places));
                    }
                    if ui.small_button("×").on_hover_text(t!("Schließen")).clicked() {
                        state.selected = None;
                    }
                });
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs the internet, so it only runs when asked for:
    /// `cargo test --lib map -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn one_map_picture_can_be_downloaded() {
        let bytes = download((4, 8, 5)).unwrap();
        println!("{} bytes", bytes.len());
        assert!(bytes.starts_with(b"\x89PNG"));
    }

    #[test]
    fn projection_roundtrips() {
        for (lon, lat) in [(14.28611, 48.30639), (-73.98, 40.75), (151.2, -33.87), (0.0, 0.0)] {
            let (x, y) = project(lon, lat);
            assert!((0.0..=TILE).contains(&x) && (0.0..=TILE).contains(&y));
            let (lon2, lat2) = unproject(x, y);
            assert!((lon - lon2).abs() < 1e-9 && (lat - lat2).abs() < 1e-9);
        }
        // Linz lies in tile 8/138/88 (checked against the usual tile numbering).
        let (x, y) = project(14.28611, 48.30639);
        assert_eq!(((x / TILE * 256.0).floor() as u32, (y / TILE * 256.0).floor() as u32), (138, 88));
    }
}
