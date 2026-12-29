//! The GeoMap: the family on the map, played back through time (see `crate::geomap`).

use crate::i18n::{tn, t, tf};
use egui::{Color32, FontId, Pos2, RichText, Shape, Stroke, Vec2};

use super::map::Viewport;
use super::{Action, App, PickTarget, View, style, widgets};
use crate::geomap::{self, Bubble, Dot, Frame, Journey, RADIUS, Who};
use crate::model::{RecordType, Sex};

pub struct GeoMapState {
    /// Everybody in the tree instead of the ancestors of one person.
    pub all: bool,
    pub generations: usize,
    /// Years per second.
    pub rate: f64,
    /// The year shown.
    pub t: f64,
    pub playing: bool,
    view: Viewport,
    /// What the journey in the cache was made for; the time starts anew when it changes.
    key: String,
    /// The place whose persons are listed.
    list: Option<usize>,
    /// Which places share a circle, for the zoom it was worked out at.
    clusters: Option<(String, Vec<usize>)>,
}

impl Default for GeoMapState {
    fn default() -> Self {
        GeoMapState { all: false, generations: 5, rate: 5.0, t: 0.0, playing: false, view: Viewport::default(), key: String::new(), list: None, clusters: None }
    }
}

const ACCENT: Color32 = Color32::from_rgb(238, 125, 0);
const HALO: Color32 = Color32::WHITE;
const INK: Color32 = Color32::from_rgb(43, 43, 43);

fn sex_color(sex: Sex) -> Color32 {
    match sex {
        Sex::Male => Color32::from_rgb(63, 111, 176),
        Sex::Female => Color32::from_rgb(200, 70, 122),
        _ => Color32::from_rgb(140, 140, 140),
    }
}

fn faded(color: Color32, alpha: f32) -> Color32 {
    color.gamma_multiply(alpha.clamp(0.0, 1.0))
}

impl GeoMapState {
    /// Another tree has other persons and other years.
    pub fn forget_tree(&mut self) {
        self.key.clear();
        self.list = None;
        self.playing = false;
    }
}

/// The points of a part of a circle, clockwise from the angle `a0` (0 = to the right).
fn arc(centre: Pos2, r: f32, a0: f32, a1: f32) -> Vec<Pos2> {
    let steps = (((a1 - a0).abs() * r / 2.5).ceil() as usize).clamp(2, 180);
    (0..=steps).map(|i| a0 + (a1 - a0) * i as f32 / steps as f32).map(|a| centre + Vec2::new(a.cos(), a.sin()) * r).collect()
}

fn ring(painter: &egui::Painter, centre: Pos2, r: f32, stroke: Stroke, dash: Option<(f32, f32)>) {
    match dash {
        Some((on, off)) => {
            painter.extend(Shape::dashed_line(&arc(centre, r, 0.0, std::f32::consts::TAU), stroke, on, off));
        }
        None => {
            painter.circle_stroke(centre, r, stroke);
        }
    }
}

fn draw_dot(painter: &egui::Painter, journey: &Journey, dot: &Dot) {
    let (centre, state) = (Pos2::new(dot.x, dot.y), &dot.state);
    let color = sex_color(journey.persons[dot.person].sex);
    if let Some(spread) = state.birth_ring {
        ring(painter, centre, RADIUS + 16.0 * spread, Stroke::new(2.0, faded(ACCENT, 0.6 * (1.0 - spread))), None);
    }
    if let Some(fade) = state.death_ring {
        ring(painter, centre, RADIUS + 12.0 * fade, Stroke::new(1.5, faded(color, 0.5 * (1.0 - fade))), Some((2.0, 3.0)));
    }
    let r = RADIUS * state.scale;
    if r <= 0.2 {
        return;
    }
    painter.circle_filled(centre, r, faded(color, state.alpha));
    ring(painter, centre, r, Stroke::new(1.6, faded(HALO, state.alpha)), state.uncertain.then_some((2.0, 2.0)));
}

/// A circle with the number of persons; the ring shows men, women and unknown, the certain
/// ones before the uncertain (pale) ones.
fn draw_bubble(painter: &egui::Painter, journey: &Journey, bubble: &Bubble) {
    let centre = Pos2::new(bubble.x, bubble.y);
    let r = bubble.r;
    if let Some(spread) = bubble.members.iter().filter_map(|m| m.state.birth_ring).reduce(f32::min) {
        ring(painter, centre, r + 14.0 * spread, Stroke::new(2.0, faded(ACCENT, 0.6 * (1.0 - spread))), None);
    }
    let width = if r > 18.0 { 6.0 } else { 5.0 };
    painter.circle_filled(centre, r + 1.5, faded(HALO, 0.94));
    let mut angle = -std::f32::consts::FRAC_PI_2;
    for sex in [Sex::Male, Sex::Female, Sex::Unknown] {
        for uncertain in [false, true] {
            let same = |s: Sex| if sex == Sex::Unknown { !matches!(s, Sex::Male | Sex::Female) } else { s == sex };
            let n = bubble.members.iter().filter(|m| same(journey.persons[m.person].sex) && m.state.uncertain == uncertain).count();
            if n == 0 {
                continue;
            }
            let next = angle + n as f32 / bubble.members.len() as f32 * std::f32::consts::TAU;
            let stroke = Stroke::new(width, faded(sex_color(sex), if uncertain { 0.4 } else { 1.0 }));
            let points = arc(centre, r - width / 2.0, angle, next);
            if bubble.region {
                painter.extend(Shape::dashed_line(&points, stroke, 3.0, 2.5));
            } else {
                painter.add(Shape::line(points, stroke));
            }
            angle = next;
        }
    }
    painter.text(centre, egui::Align2::CENTER_CENTER, bubble.members.len().to_string(), style::bold(if r > 18.0 { 13.0 } else { 11.5 }), INK);
    if bubble.region {
        let at = centre + Vec2::new(0.0, r + 10.0);
        for (dx, dy) in [(-1.2, 0.0), (1.2, 0.0), (0.0, -1.2), (0.0, 1.2), (-0.9, -0.9), (0.9, 0.9), (-0.9, 0.9), (0.9, -0.9)] {
            painter.text(at + Vec2::new(dx, dy), egui::Align2::CENTER_CENTER, &bubble.title, style::semibold(12.0), HALO);
        }
        painter.text(at, egui::Align2::CENTER_CENTER, &bubble.title, style::semibold(12.0), INK);
    }
}

/// What lies under the pointer: single persons are above the circles.
enum Hit<'a> {
    Person(&'a Dot),
    Circle(&'a Bubble),
}

fn hit<'a>(frame: &'a Frame, pointer: Pos2) -> Option<Hit<'a>> {
    let mut best = None;
    let mut distance = 10.0;
    for dot in frame.moving.iter().chain(&frame.dots) {
        if frame.bubbles.iter().any(|b| (b.x - dot.x).hypot(b.y - dot.y) < b.r) {
            continue;
        }
        let d = (dot.x - pointer.x).hypot(dot.y - pointer.y);
        if d <= (RADIUS * dot.state.scale + 3.0).max(7.0) && d < distance {
            (best, distance) = (Some(dot), d);
        }
    }
    if let Some(dot) = best {
        return Some(Hit::Person(dot));
    }
    frame.bubbles.iter().rev().find(|b| (b.x - pointer.x).hypot(b.y - pointer.y) <= b.r + 2.0).map(Hit::Circle)
}

/// The members of a circle by place, the largest first, the oldest first within a place.
fn by_place<'a>(journey: &'a Journey, bubble: &'a Bubble) -> Vec<(String, Vec<&'a Dot>)> {
    let mut groups: Vec<(String, Vec<&Dot>)> = Vec::new();
    for member in &bubble.members {
        let reported = &journey.persons[member.person].stops[member.state.reported];
        let name = if reported.at.is_none() { journey.places[member.state.at].name.clone() } else { reported.place.clone() };
        match groups.iter_mut().find(|g| g.0 == name) {
            Some(group) => group.1.push(member),
            None => groups.push((name, vec![member])),
        }
    }
    for group in &mut groups {
        group.1.sort_by(|a, b| journey.persons[a.person].born.total_cmp(&journey.persons[b.person].born));
    }
    groups.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(&b.0)));
    groups
}

fn heading(ui: &mut egui::Ui, journey: &Journey, bubble: &Bubble, groups: &[(String, Vec<&Dot>)]) {
    let count = |sex: Sex| bubble.members.iter().filter(|m| journey.persons[m.person].sex == sex).count();
    let title = if groups.len() == 1 && !bubble.region { groups[0].0.clone() } else { format!("{}{}", journey.places[bubble.anchor].name, if bubble.region { "" } else { " …" }) };
    ui.label(RichText::new(widgets::shorten(&title, 44)).strong());
    ui.label(tn!(bubble.members.len(), "1 Person ({men} Männer, {women} Frauen)", "{n} Personen ({men} Männer, {women} Frauen)", men = count(Sex::Male), women = count(Sex::Female), n = bubble.members.len()));
    if groups.len() > 1 {
        ui.label(RichText::new(tn!(groups.len(), "1 Ort", "{n} Orte", n = groups.len())).weak());
    }
    if bubble.region {
        ui.label(RichText::new(tf!("Genauer Ort ohne Koordinaten, nur die Region ist bekannt: {}", bubble.title)).weak());
    }
}

impl App {
    /// The year the GeoMap shows.
    pub fn geomap_year(&self) -> f64 {
        self.geomap.t
    }

    /// The journey for the settings, from the cache or worked out anew.
    fn ensure_journey(&mut self, root: &str) {
        self.ensure_places();
        let state = &mut self.geomap;
        let key = format!("{}|{}|{}", state.all, if state.all { "" } else { root }, state.generations);
        if self.cache.journey.as_ref().is_some_and(|j| j.0 == key) {
            return;
        }
        let (Some(tree), Some(locations)) = (&self.tree, &self.cache.locations) else { return };
        let journey = geomap::build(tree, locations, if state.all { Who::All } else { Who::Ancestors(root, state.generations) });
        // Other persons: the time starts anew and the map shows where they lived.
        if state.key != key {
            state.key = key.clone();
            state.t = journey.start as f64;
            state.playing = false;
            state.view.fitted = false;
        }
        state.t = state.t.clamp(journey.start as f64, journey.end as f64);
        state.list = None;
        state.clusters = None;
        self.cache.journey = Some((key, journey));
    }

    pub(super) fn geomap_sheet(&mut self, ui: &mut egui::Ui, root: &str) {
        self.ensure_journey(root);
        let Some(tree) = &self.tree else { return };
        let Some((_, journey)) = &self.cache.journey else { return };
        let state = &mut self.geomap;
        let (start, end) = (journey.start as f64, journey.end as f64);
        let mut fit = false;
        ui.horizontal_wrapped(|ui| {
            if ui.selectable_label(!state.all, t!("Vorfahren von")).on_hover_text(t!("Nur diese Person und ihre Vorfahren")).clicked() {
                state.all = false;
            }
            if !state.all {
                widgets::person_line(ui, tree, root, &mut self.actions);
                if ui.button(t!("Person wählen …")).on_hover_text(t!("Die Karte für eine andere Person zeigen")).clicked() {
                    self.actions.push(Action::Pick { rtype: RecordType::Individual, target: PickTarget::ChartRoot });
                }
                ui.label(t!("Generationen"));
                ui.add(egui::DragValue::new(&mut state.generations).range(1..=10)).on_hover_text(t!("Wie weit zurück die Vorfahren gezeigt werden. Ziehen oder anklicken und tippen."));
            }
            if ui.selectable_label(state.all, t!("Alle Personen")).on_hover_text(t!("Jede Person des Stammbaums, von der ein Ort auf der Karte bekannt ist")).clicked() {
                state.all = true;
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.add(egui::Button::new(if state.playing { t!("Pause") } else { t!("▶  Abspielen") }).min_size(Vec2::new(104.0, 0.0))).on_hover_text(t!("Lässt die Jahre ablaufen: Die Punkte wandern dorthin, wo die Personen lebten. Ein Klick auf eine Person hält an.")).clicked() {
                state.playing = !state.playing;
                if state.playing && state.t >= end {
                    state.t = start;
                }
            }
            ui.label(RichText::new(format!("{}", state.t.floor() as i64)).font(style::bold(20.0)));
            ui.spacing_mut().slider_width = (ui.available_width() - 330.0).clamp(80.0, 600.0);
            ui.add(egui::Slider::new(&mut state.t, start..=end).show_value(false)).on_hover_text(t!("Das Jahr, das die Karte zeigt"));
            egui::ComboBox::from_id_salt("geomap-rate").selected_text(rate_name(state.rate)).width(92.0).show_ui(ui, |ui| {
                for rate in geomap::RATES {
                    ui.selectable_value(&mut state.rate, rate, rate_name(rate));
                }
            }).response.on_hover_text(t!("Wie schnell die Jahre beim Abspielen vergehen")).widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, t!("Geschwindigkeit")));
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("−").on_hover_text(t!("Verkleinern (auch mit dem Mausrad)")).clicked() {
                state.view.zoom = (state.view.zoom - 1.0).max(1.0);
            }
            if ui.button("+").on_hover_text(t!("Vergrößern (auch mit dem Mausrad)")).clicked() {
                state.view.zoom = (state.view.zoom + 1.0).min(18.0);
            }
            if ui.button(t!("Ausschnitt")).on_hover_text(t!("Den Teil der Karte zeigen, in dem die meisten lebten")).clicked() {
                fit = true;
            }
            ui.separator();
            self.map.online_switch(&self.store, ui);
            if journey.without > 0 {
                ui.label(RichText::new(tf!("{} ohne Ort auf der Karte", journey.without)).weak()).on_hover_text(t!("Personen, von denen kein Ereignis mit Datum und einem Ort mit Koordinaten bekannt ist."));
            }
            if !journey.missing.is_empty() && ui.link(tn!(journey.missing.len(), "1 Ort ohne Koordinaten", "{n} Orte ohne Koordinaten", n = journey.missing.len())).on_hover_text(t!("Diese Orte liegen nur ungefähr oder gar nicht auf der Karte. Unter „Orte“ lassen sich die Koordinaten ergänzen.")).clicked() {
                self.places.only_missing = true;
                self.places.filter.clear();
                self.actions.push(Action::Go(View::Places));
            }
        });
        if journey.persons.is_empty() {
            ui.add_space(12.0);
            ui.label(t!("Noch ist von niemandem ein Ereignis mit Datum und einem Ort mit Koordinaten bekannt. Unter „Orte“ kannst du Koordinaten eintragen, importieren oder im Internet suchen."));
            return;
        }
        if (fit || !state.view.fitted) && ui.available_width() > 50.0 {
            if let Some((a, b)) = journey.bounds() {
                state.view.fit(a, b, ui.available_size(), 9.0);
            }
        }
        // Playing: time goes on with the clock.
        if state.playing {
            state.t += ui.input(|i| i.stable_dt.min(0.1)) as f64 * state.rate;
            if state.t >= end {
                state.t = end;
                state.playing = false;
            }
            ui.ctx().request_repaint();
        }
        let (response, painter, projection) = self.map.base(&mut state.view, ui);
        let rect = response.rect;
        let painter = painter.with_clip_rect(rect);
        let points: Vec<(f32, f32)> = journey.places.iter().map(|p| projection.screen(p.lon, p.lat)).map(|p| (p.x, p.y)).collect();
        // Which places share a circle depends on the zoom only.
        let zoom_key = format!("{:.3}", state.view.zoom);
        if state.clusters.as_ref().is_none_or(|c| c.0 != zoom_key || c.1.len() != points.len()) {
            state.clusters = Some((zoom_key, geomap::clusters(&journey.places, &points)));
        }
        let Some((_, cluster_of)) = &state.clusters else { return };
        let frame = geomap::frame(journey, state.t, state.rate, &points, cluster_of);

        // Without the online map nothing says where one is: the names of the places, the
        // busiest first, where there is room.
        if !self.map.online {
            let ink = if ui.visuals().dark_mode { Color32::from_gray(150) } else { Color32::from_rgb(105, 112, 120) };
            let mut order: Vec<usize> = (0..journey.places.len()).filter(|i| cluster_of[*i] == *i && rect.contains(Pos2::new(points[*i].0, points[*i].1))).collect();
            order.sort_by(|a, b| journey.places[*b].visitors.cmp(&journey.places[*a].visitors));
            let mut taken: Vec<egui::Rect> = Vec::new();
            for i in order.into_iter().take(60) {
                let name = journey.places[i].name.split(',').next().unwrap_or("").trim().to_string();
                let galley = painter.layout_no_wrap(name, FontId::proportional(11.5), ink);
                let bubble = frame.bubbles.iter().find(|b| b.anchor == i);
                if bubble.is_some_and(|b| b.region) {
                    continue;
                }
                let at = Pos2::new(points[i].0 - galley.size().x / 2.0, points[i].1 + bubble.map_or(11.0, |b| b.r + 4.0));
                let area = egui::Rect::from_min_size(at, galley.size()).expand2(Vec2::new(6.0, 2.0));
                if !taken.iter().any(|t| t.intersects(area)) {
                    painter.galley(at, galley, ink);
                    taken.push(area);
                }
            }
        }
        for route in &frame.routes {
            let (a, b) = route.line();
            painter.line_segment([Pos2::new(a.0, a.1), Pos2::new(b.0, b.1)], Stroke::new(route.width(), faded(sex_color(route.sex), 0.42 * route.alpha)));
        }
        // Who is on the way glides below the circles (the number stays readable).
        for dot in &frame.moving {
            draw_dot(&painter, journey, dot);
        }
        for bubble in &frame.bubbles {
            draw_bubble(&painter, journey, bubble);
        }
        for dot in &frame.dots {
            draw_dot(&painter, journey, dot);
        }
        // The person whose fields are shown on the right.
        if let Some(selected) = state_selected(&self.ws.selected, root) {
            if let Some(dot) = frame.moving.iter().chain(&frame.dots).find(|d| journey.persons[d.person].xref == selected) {
                painter.circle_stroke(Pos2::new(dot.x, dot.y), RADIUS + 3.5, Stroke::new(2.0, ui.visuals().selection.bg_fill));
            }
        }
        // The year, large, and the number of the living.
        let year = painter.layout_no_wrap(format!("{}", state.t.floor() as i64), style::bold(30.0), INK);
        let living = painter.layout_no_wrap(tn!(frame.living, "1 Person", "{n} Personen", n = frame.living), FontId::proportional(12.5), INK);
        let size = Vec2::new(year.size().x.max(living.size().x) + 20.0, year.size().y + living.size().y + 12.0);
        let badge = egui::Rect::from_min_size(rect.right_top() + Vec2::new(-size.x - 10.0, 10.0), size);
        painter.rect_filled(badge, 6.0, Color32::from_rgba_unmultiplied(255, 255, 255, 225));
        painter.galley(badge.min + Vec2::new(10.0, 4.0), year, INK);
        painter.galley(Pos2::new(badge.min.x + 10.0, badge.max.y - living.size().y - 6.0), living, INK);

        // Pointing and clicking.
        let target = response.hover_pos().and_then(|p| hit(&frame, p));
        match &target {
            Some(Hit::Person(dot)) => {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                let person = &journey.persons[dot.person];
                let stop = &person.stops[dot.state.reported];
                let note = geomap::precision_note(person, &dot.state);
                response.clone().on_hover_ui_at_pointer(|ui| {
                    ui.set_max_width(280.0);
                    ui.label(RichText::new(&person.name).strong());
                    if !person.life.is_empty() {
                        ui.label(&person.life);
                    }
                    if stop.at.is_some() {
                        ui.label(RichText::new(&stop.place).weak());
                    }
                    if !note.is_empty() {
                        ui.label(RichText::new(note).weak());
                    }
                });
                if response.clicked() {
                    state.playing = false;
                    self.actions.push(Action::Select(person.xref.clone()));
                }
            }
            Some(Hit::Circle(bubble)) => {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                let groups = by_place(journey, bubble);
                response.clone().on_hover_ui_at_pointer(|ui| {
                    ui.set_max_width(280.0);
                    heading(ui, journey, bubble, &groups);
                    if groups.len() > 1 {
                        for (name, members) in groups.iter().take(6) {
                            ui.label(format!("{}  ·  {}", name.split(',').next().unwrap_or("").trim(), members.len()));
                        }
                        if groups.len() > 6 {
                            ui.label(RichText::new(tf!("und {} weitere", groups.len() - 6)).weak());
                        }
                    }
                });
                if response.clicked() {
                    state.playing = false;
                    state.list = Some(bubble.anchor);
                }
            }
            None => {
                if response.clicked() {
                    state.list = None;
                }
            }
        }
        // The persons of the circle that was clicked.
        let listed = state.list.and_then(|anchor| frame.bubbles.iter().find(|b| b.anchor == anchor));
        if let Some(bubble) = listed {
            let groups = by_place(journey, bubble);
            let height = (rect.height() - 40.0).min(330.0);
            let area = egui::Rect::from_min_size(rect.left_top() + Vec2::new(10.0, 10.0), Vec2::new(330.0, height));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
            let mut close = false;
            let mut zoom_in = false;
            egui::Frame::popup(ui.style()).show(&mut child, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(306.0);
                    heading(ui, journey, bubble, &groups);
                    ui.horizontal(|ui| {
                        // Several points of the map in one circle: zooming in splits it.
                        let spots: std::collections::HashSet<usize> = bubble.members.iter().map(|m| m.state.at).collect();
                        zoom_in = spots.len() > 1 && ui.button(t!("Heranzoomen")).on_hover_text(t!("Vergrößert, bis die Orte dieses Kreises einzeln zu sehen sind")).clicked();
                        close = ui.button(t!("Schließen")).clicked();
                    });
                    egui::ScrollArea::vertical().max_height(height - 110.0).id_salt("geomap-list").show(ui, |ui| {
                        let mut left = 400usize;
                        for (name, members) in &groups {
                            if left == 0 {
                                break;
                            }
                            if groups.len() > 1 || bubble.region {
                                ui.add_space(3.0);
                                ui.label(RichText::new(widgets::shorten(name, 44)).small().strong());
                            }
                            for member in members.iter().take(left) {
                                let person = &journey.persons[member.person];
                                ui.horizontal(|ui| {
                                    let (dot, _) = ui.allocate_exact_size(Vec2::splat(9.0), egui::Sense::hover());
                                    ui.painter().circle_filled(dot.center(), 4.0, faded(sex_color(person.sex), if member.state.uncertain { 0.4 } else { 1.0 }));
                                    let link = ui.link(widgets::shorten(&person.name, 26));
                                    let note = geomap::precision_note(person, &member.state);
                                    let link = if note.is_empty() { link } else { link.on_hover_text(note) };
                                    if link.clicked() {
                                        self.actions.push(Action::Select(person.xref.clone()));
                                    }
                                    ui.label(RichText::new(&person.life).weak());
                                });
                            }
                            left -= members.len().min(left);
                        }
                        if bubble.members.len() > 400 {
                            ui.label(RichText::new(tf!("und {} weitere", bubble.members.len() - 400)).weak());
                        }
                    });
                });
            });
            if zoom_in {
                let places: Vec<&geomap::Place> = bubble.members.iter().map(|m| &journey.places[m.state.at]).collect();
                let (west, east) = places.iter().fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.lon), a.1.max(p.lon)));
                let (south, north) = places.iter().fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.lat), a.1.max(p.lat)));
                state.view.fit((west, south), (east, north), rect.size(), 14.0);
                state.list = None;
            }
            if close {
                state.list = None;
            }
        } else if state.list.is_some() && !state.playing {
            // The circle has dissolved (time or zoom changed).
            state.list = None;
        }
    }
}

fn state_selected<'a>(selected: &'a Option<String>, root: &'a str) -> Option<&'a str> {
    selected.as_deref().or(Some(root)).filter(|x| !x.is_empty())
}

/// "10 Jahre/s", how fast the years pass.
fn rate_name(rate: f64) -> String {
    let years = rate.round() as i32;
    format!("{}/s", tn!(years, "1 Jahr", "{n} Jahre", n = years))
}
