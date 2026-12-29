//! Charts on screen: the drawing from `chart` on a sheet that can be moved and zoomed.

use egui::{Color32, FontId, Pos2, RichText, Sense, Stroke, Vec2};

use super::{Action, App, ChartKind, PickTarget, View, style, widgets};
use crate::chart::{self, Anchor, Item, Scene};
use crate::model::RecordType;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Format {
    Pdf,
    Png,
    Svg,
}

pub struct ChartState {
    pub ancestors: usize,
    pub descendants: usize,
    pub fan: usize,
    pub spread: f32,
    /// The fan with time as the radius.
    pub time: bool,
    /// Circles of the years in the time fan.
    pub rings: bool,
    zoom: f32,
    offset: Vec2,
    fit: bool,
    /// 0 = as large as the chart, else an entry of `chart::PAPER`.
    pub paper: usize,
    key: String,
    /// Where the corner of the scene was drawn last.
    origin: Pos2,
}

impl Default for ChartState {
    fn default() -> Self {
        ChartState { ancestors: 5, descendants: 4, fan: 5, spread: 240.0, time: false, rings: true, zoom: 1.0, offset: Vec2::ZERO, fit: true, paper: 0, key: String::new(), origin: Pos2::ZERO }
    }
}

pub(super) const CHART_HINT: &str = "Klick zeigt die Person rechts · Doppelklick macht sie zur Ausgangsperson · Ziehen verschiebt · ⌘ + Scrollen oder Zwei-Finger-Zoom vergrößert";

fn c32(c: chart::Rgb) -> Color32 {
    Color32::from_rgb(c.0, c.1, c.2)
}

/// The link of the box or wedge at a point of the drawing.
fn hit(scene: &Scene, x: f32, y: f32) -> Option<&str> {
    scene.items.iter().rev().find_map(|item| match item {
        Item::Rect { x: rx, y: ry, w, h, link: Some(link), .. } if x >= *rx && x <= rx + w && y >= *ry && y <= ry + h => Some(link.as_str()),
        Item::Circle { cx, cy, r, link: Some(link), .. } if (x - cx).hypot(y - cy) <= *r => Some(link.as_str()),
        Item::Wedge { cx, cy, r0, r1, a0, a1, link: Some(link), .. } => {
            let (dx, dy) = (x - cx, y - cy);
            let r = (dx * dx + dy * dy).sqrt();
            if r < *r0 || r > *r1 {
                return None;
            }
            let mut a = dy.atan2(dx);
            while a < *a0 {
                a += std::f32::consts::TAU;
            }
            (a <= *a1).then_some(link.as_str())
        }
        _ => None,
    })
}

pub(super) fn zoom_buttons(state: &mut ChartState, ui: &mut egui::Ui) {
    if ui.button("−").on_hover_text("Verkleinern").clicked() {
        state.zoom = (state.zoom / 1.25).max(0.02);
    }
    ui.label(RichText::new(format!("{:.0} %", state.zoom * 100.0)).weak());
    if ui.button("+").on_hover_text("Vergrößern").clicked() {
        state.zoom = (state.zoom * 1.25).min(6.0);
    }
    if ui.button("Einpassen").clicked() {
        state.fit = true;
    }
}

pub(super) fn export_buttons(state: &mut ChartState, actions: &mut Vec<Action>, ui: &mut egui::Ui) {
    ui.separator();
    let name = |i: usize| if i == 0 { "Originalgröße".to_string() } else { chart::PAPER[i - 1].0.to_string() };
    egui::ComboBox::from_id_salt("paper").selected_text(name(state.paper)).width(110.0).show_ui(ui, |ui| {
        for i in 0..=chart::PAPER.len() {
            ui.selectable_value(&mut state.paper, i, name(i));
        }
    }).response.on_hover_text("Seitengröße des PDF. Bei einem Papierformat wird das Diagramm auf eine Seite eingepasst.").widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "Seitengröße"));
    for (label, format) in [("PDF …", Format::Pdf), ("PNG …", Format::Png), ("SVG …", Format::Svg)] {
        if ui.button(label).clicked() {
            actions.push(Action::ExportChart(format));
        }
    }
}

/// How a person in a chart was clicked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Click {
    /// Shows the person in the column on the right.
    Primary,
    /// Makes the person the root of the chart.
    Double,
    Secondary,
}

impl App {
    /// Draws the scene and handles moving, zooming and clicks. Returns the clicked link and
    /// how it was clicked.
    pub(super) fn canvas(&mut self, ui: &mut egui::Ui, key: &str) -> Option<(String, Click)> {
        let selected = self.shown_person().map(str::to_string);
        let Some((_, scene)) = &self.cache.scene else { return None };
        let state = &mut self.chart;
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = response.rect;
        painter.rect_filled(rect, 4.0, Color32::WHITE);
        if state.key != key {
            state.key = key.to_string();
            state.fit = true;
        }
        if state.fit && rect.width() > 10.0 {
            state.fit = false;
            let zoom = ((rect.width() - 40.0) / scene.width).min((rect.height() - 40.0) / scene.height);
            state.zoom = zoom.clamp(0.02, 1.0);
            state.offset = (rect.size() - Vec2::new(scene.width, scene.height) * state.zoom) / 2.0;
        }
        if response.dragged() {
            state.offset += response.drag_delta();
        }
        if let Some(pointer) = response.hover_pos() {
            let (scroll, factor) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
            if factor != 1.0 {
                let new = (state.zoom * factor).clamp(0.02, 6.0);
                let at = (pointer - rect.min - state.offset) / state.zoom;
                state.offset = pointer - rect.min - at * new;
                state.zoom = new;
            } else if scroll != Vec2::ZERO {
                state.offset += scroll;
            }
        }
        let (zoom, origin) = (state.zoom, rect.min + state.offset);
        state.origin = origin;
        let at = |x: f32, y: f32| Pos2::new(origin.x + x * zoom, origin.y + y * zoom);
        let visible = rect.expand(40.0);
        for item in &scene.items {
            match item {
                Item::Rect { x, y, w, h, fill, stroke, .. } => {
                    let r = egui::Rect::from_min_max(at(*x, *y), at(x + w, y + h));
                    if visible.intersects(r) {
                        painter.rect_filled(r, 5.0 * zoom, c32(*fill));
                        painter.rect_stroke(r, 5.0 * zoom, Stroke::new(1.0, c32(*stroke)), egui::StrokeKind::Inside);
                    }
                }
                Item::Line { points, color, width } => {
                    let pts: Vec<Pos2> = points.iter().map(|p| at(p.0, p.1)).collect();
                    painter.line(pts, Stroke::new((width * zoom).max(0.6), c32(*color)));
                }
                Item::Dashed { points, color, width, on, off } => {
                    let pts: Vec<Pos2> = points.iter().map(|p| at(p.0, p.1)).collect();
                    painter.extend(egui::Shape::dashed_line(&pts, Stroke::new((width * zoom).max(0.6), c32(*color)), (on * zoom).max(1.0), (off * zoom).max(1.0)));
                }
                Item::Circle { cx, cy, r, fill, stroke, width, dash, .. } => {
                    let (centre, radius) = (at(*cx, *cy), r * zoom);
                    if !visible.expand(radius).contains(centre) {
                        continue;
                    }
                    if let Some(fill) = fill {
                        painter.circle_filled(centre, radius, c32(*fill));
                    }
                    let line = Stroke::new((width * zoom).max(0.6), c32(*stroke));
                    match dash {
                        Some((on, off)) => {
                            let steps = ((radius * std::f32::consts::TAU / 3.0).ceil() as usize).clamp(12, 240);
                            let pts: Vec<Pos2> = (0..=steps).map(|i| i as f32 / steps as f32 * std::f32::consts::TAU).map(|a| centre + Vec2::new(a.cos(), a.sin()) * radius).collect();
                            painter.extend(egui::Shape::dashed_line(&pts, line, (on * zoom).max(1.0), (off * zoom).max(1.0)));
                        }
                        None => {
                            painter.circle_stroke(centre, radius, line);
                        }
                    }
                }
                Item::Text { x, y, text, size, bold, color, anchor, angle } => {
                    let px = size * zoom;
                    let p = at(*x, *y);
                    if px < 2.5 || !visible.expand(200.0 * zoom).contains(p) {
                        continue;
                    }
                    let font = if *bold { style::semibold(px) } else { FontId::proportional(px) };
                    let galley = painter.layout_no_wrap(text.clone(), font, c32(*color));
                    let align = match anchor {
                        Anchor::Start => egui::Align2::LEFT_CENTER,
                        Anchor::Middle => egui::Align2::CENTER_CENTER,
                        Anchor::End => egui::Align2::RIGHT_CENTER,
                    };
                    let pos = p - align.pos_in_rect(&galley.rect).to_vec2();
                    painter.add(egui::epaint::TextShape::new(pos, galley, c32(*color)).with_angle_and_anchor(angle.to_radians(), align));
                }
                Item::Wedge { cx, cy, r0, r1, a0, a1, fill, stroke, .. } => {
                    let centre = at(*cx, *cy);
                    let line = Stroke::new(1.0, c32(*stroke));
                    if a1 - a0 >= std::f32::consts::TAU - 0.001 {
                        painter.circle_filled(centre, r1 * zoom, c32(*fill));
                        painter.circle_stroke(centre, r1 * zoom, line);
                        continue;
                    }
                    let steps = (((a1 - a0) * r1 * zoom / 5.0).ceil() as usize).clamp(2, 96);
                    let point = |r: f32, a: f32| Pos2::new(centre.x + r * zoom * a.cos(), centre.y + r * zoom * a.sin());
                    let mut mesh = egui::Mesh::default();
                    let mut outline = Vec::with_capacity(steps * 2 + 3);
                    for i in 0..=steps {
                        let a = a0 + (a1 - a0) * i as f32 / steps as f32;
                        mesh.colored_vertex(point(*r0, a), c32(*fill));
                        mesh.colored_vertex(point(*r1, a), c32(*fill));
                        if i > 0 {
                            let n = (i * 2) as u32;
                            mesh.add_triangle(n - 2, n - 1, n);
                            mesh.add_triangle(n - 1, n + 1, n);
                        }
                        outline.push(point(*r1, a));
                    }
                    for i in (0..=steps).rev() {
                        outline.push(point(*r0, a0 + (a1 - a0) * i as f32 / steps as f32));
                    }
                    outline.push(outline[0]);
                    painter.add(mesh);
                    painter.line(outline, line);
                }
            }
        }
        // The person whose fields are shown next to the chart.
        if let Some(selected) = &selected {
            let mark = Stroke::new(2.4, ui.visuals().selection.bg_fill);
            for item in &scene.items {
                match item {
                    Item::Rect { x, y, w, h, link: Some(link), .. } if link == selected => {
                        painter.rect_stroke(egui::Rect::from_min_max(at(*x, *y), at(x + w, y + h)).expand(1.5), 5.0 * zoom, mark, egui::StrokeKind::Outside);
                    }
                    Item::Circle { cx, cy, r, link: Some(link), .. } if link == selected => {
                        painter.circle_stroke(at(*cx, *cy), r * zoom + 2.0, mark);
                    }
                    Item::Wedge { cx, cy, r0, r1, a0, a1, link: Some(link), .. } if link == selected => {
                        let centre = at(*cx, *cy);
                        if a1 - a0 >= std::f32::consts::TAU - 0.001 {
                            painter.circle_stroke(centre, r1 * zoom, mark);
                            continue;
                        }
                        let mut outline: Vec<Pos2> = chart::arc(0.0, 0.0, r1 * zoom, *a0, *a1).into_iter().map(|p| centre + Vec2::new(p.0, p.1)).collect();
                        outline.extend(chart::arc(0.0, 0.0, r0 * zoom, *a1, *a0).into_iter().map(|p| centre + Vec2::new(p.0, p.1)));
                        outline.push(outline[0]);
                        painter.line(outline, mark);
                    }
                    _ => {}
                }
            }
        }
        let pointer = response.hover_pos().or(response.interact_pointer_pos());
        let target = pointer.and_then(|p| {
            let s = (p - origin) / zoom;
            hit(scene, s.x, s.y).map(str::to_string)
        });
        if let Some(link) = &target {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            if let Some(tree) = &self.tree {
                let text = format!("{}  {}", tree.person_name(link), tree.lifespan(link));
                response.clone().on_hover_text_at_pointer(text.trim().to_string());
            }
        }
        match target {
            Some(link) if response.double_clicked() => Some((link, Click::Double)),
            Some(link) if response.clicked() => Some((link, Click::Primary)),
            Some(link) if response.secondary_clicked() => Some((link, Click::Secondary)),
            _ => None,
        }
    }

    /// Where a person of the chart is in the window (the middle of its box, circle or
    /// segment), for tests that click on it.
    pub fn chart_point(&self, xref: &str) -> Option<Pos2> {
        let (_, scene) = self.cache.scene.as_ref()?;
        let (zoom, origin) = (self.chart.zoom, self.chart.origin);
        scene.items.iter().find_map(|item| match item {
            Item::Rect { x, y, w, h, link: Some(link), .. } if link == xref => Some((x + w / 2.0, y + h / 2.0)),
            Item::Circle { cx, cy, link: Some(link), .. } if link == xref => Some((*cx, *cy)),
            Item::Wedge { cx, cy, r0, r1, a0, a1, link: Some(link), .. } if link == xref => {
                let (r, a) = ((r0 + r1) / 2.0, (a0 + a1) / 2.0);
                Some((cx + r * a.cos(), cy + r * a.sin()))
            }
            _ => None,
        }).map(|(x, y)| Pos2::new(origin.x + x * zoom, origin.y + y * zoom))
    }

    /// What a click on a person in a chart does: show it next to the chart, or start the
    /// chart from it.
    pub(super) fn chart_click(&mut self, kind: ChartKind, link: String, click: Click) {
        self.actions.push(match click {
            Click::Primary => Action::Select(link),
            Click::Double | Click::Secondary => Action::Go(View::Chart(kind, link)),
        });
    }

    pub(super) fn chart_view(&mut self, ui: &mut egui::Ui, kind: ChartKind, xref: &str) {
        let Some(tree) = &self.tree else { return };
        if tree.person(xref).is_none() {
            ui.label("Diese Person gibt es nicht mehr.");
            return;
        }
        self.with_details(ui, |app, ui| match kind {
            ChartKind::GeoMap => app.geomap_sheet(ui, xref),
            ChartKind::Lebenswelt => app.lebenswelt_sheet(ui, xref),
            _ => app.chart_sheet(ui, kind, xref),
        });
    }

    /// The chart itself with its settings.
    fn chart_sheet(&mut self, ui: &mut egui::Ui, kind: ChartKind, xref: &str) {
        let Some(tree) = &self.tree else { return };
        ui.horizontal_wrapped(|ui| {
            widgets::person_line(ui, tree, xref, &mut self.actions);
            if ui.button("Person wählen …").clicked() {
                self.actions.push(Action::Pick { rtype: RecordType::Individual, target: PickTarget::ChartRoot });
            }
            ui.separator();
            if kind == ChartKind::Fan {
                ui.selectable_value(&mut self.chart.time, false, "Fächer").on_hover_text("Jede Generation ist ein Ring gleicher Breite.");
                ui.selectable_value(&mut self.chart.time, true, "Zeitfächer").on_hover_text("Die Zeit ist der Radius: Der äußere Rand jeder Person liegt beim Jahr ihrer Geburt – je früher, desto weiter außen. Gestrichelt, wo das Datum nur ungefähr bekannt oder geschätzt ist.");
                ui.separator();
            }
            let generations = match kind {
                ChartKind::Ancestors => Some((&mut self.chart.ancestors, 12)),
                ChartKind::Descendants => Some((&mut self.chart.descendants, 12)),
                ChartKind::Fan => Some((&mut self.chart.fan, if self.chart.time { 10 } else { 9 })),
                ChartKind::Compact | ChartKind::GeoMap | ChartKind::Lebenswelt => None,
            };
            match generations {
                Some((value, max)) => {
                    ui.label("Generationen");
                    ui.add(egui::DragValue::new(value).range(2..=max));
                }
                None => {
                    ui.label(RichText::new("5 Generationen").weak());
                }
            }
            if kind == ChartKind::Fan && self.chart.time {
                ui.checkbox(&mut self.chart.rings, "Jahresringe");
            }
            if kind == ChartKind::Fan {
                egui::ComboBox::from_id_salt("spread").selected_text(format!("{:.0}°", self.chart.spread)).width(70.0).show_ui(ui, |ui| {
                    for spread in [180.0, 210.0, 240.0, 270.0, 300.0, 360.0] {
                        ui.selectable_value(&mut self.chart.spread, spread, format!("{spread:.0}°"));
                    }
                }).response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "Öffnungswinkel"));
            }
            ui.separator();
            zoom_buttons(&mut self.chart, ui);
            export_buttons(&mut self.chart, &mut self.actions, ui);
        });
        let Some(tree) = &self.tree else { return };
        let generations = match kind {
            ChartKind::Ancestors => self.chart.ancestors,
            ChartKind::Descendants => self.chart.descendants,
            ChartKind::Fan => self.chart.fan,
            ChartKind::Compact | ChartKind::GeoMap | ChartKind::Lebenswelt => 5,
        };
        let key = format!("{kind:?}|{xref}|{generations}|{}|{}|{}", self.chart.spread, self.chart.time, self.chart.rings);
        if self.cache.scene.as_ref().is_none_or(|s| s.0 != key) {
            let scene = match kind {
                ChartKind::Ancestors => chart::ancestors(tree, xref, generations),
                ChartKind::Descendants => chart::descendants(tree, xref, generations),
                ChartKind::Fan if self.chart.time => chart::time_fan(tree, xref, generations, self.chart.spread, self.chart.rings),
                ChartKind::Fan => chart::fan(tree, xref, generations, self.chart.spread),
                ChartKind::Compact | ChartKind::GeoMap | ChartKind::Lebenswelt => chart::compact(tree, xref),
            };
            self.cache.scene = Some((key.clone(), scene));
        }
        ui.label(RichText::new(CHART_HINT).small().weak());
        if let Some((link, click)) = self.canvas(ui, &key) {
            self.chart_click(kind, link, click);
        }
    }

    pub(super) fn relation_view(&mut self, ui: &mut egui::Ui) {
        self.with_details(ui, |app, ui| app.relation_sheet(ui));
    }

    fn relation_sheet(&mut self, ui: &mut egui::Ui) {
        let Some(tree) = &self.tree else { return };
        let (a, b) = self.relation.clone();
        let a = a.filter(|x| tree.person(x).is_some());
        let b = b.filter(|x| tree.person(x).is_some());
        let mut swap = false;
        ui.horizontal_wrapped(|ui| {
            for (label, person, target) in [("Von", &a, PickTarget::RelationA), ("zu", &b, PickTarget::RelationB)] {
                ui.label(RichText::new(label).weak());
                match person {
                    Some(x) => widgets::person_line(ui, tree, x, &mut self.actions),
                    None => {
                        ui.weak("– nicht gewählt –");
                    }
                }
                if ui.button("Wählen …").clicked() {
                    self.actions.push(Action::Pick { rtype: RecordType::Individual, target });
                }
                ui.add_space(10.0);
            }
            if a.is_some() && b.is_some() && ui.button("Tauschen").clicked() {
                swap = true;
            }
            ui.separator();
            zoom_buttons(&mut self.chart, ui);
            export_buttons(&mut self.chart, &mut self.actions, ui);
        });
        if swap {
            self.relation = (b, a);
            return;
        }
        let Some(tree) = &self.tree else { return };
        let (Some(a), Some(b)) = (a, b) else {
            ui.add_space(8.0);
            ui.weak("Zwei Personen wählen, um ihre Verwandtschaft zu sehen.");
            return;
        };
        if a == b {
            ui.add_space(8.0);
            ui.weak("Das ist zweimal dieselbe Person.");
            return;
        }
        let key = format!("rel|{a}|{b}");
        if self.cache.scene.as_ref().is_none_or(|s| s.0 != key) {
            let scene = match crate::relation::find(tree, &a, &b) {
                Some(path) => chart::relationship(tree, &path),
                None => Scene::default(),
            };
            self.cache.scene = Some((key.clone(), scene));
        }
        let scene = &self.cache.scene.as_ref().unwrap().1;
        if scene.items.is_empty() {
            ui.add_space(8.0);
            ui.label(format!("Zwischen {} und {} ist im Stammbaum keine Verbindung erfasst.", tree.person_name(&a), tree.person_name(&b)));
            return;
        }
        ui.add_space(4.0);
        ui.label(RichText::new(&scene.title).font(style::semibold(16.0)));
        ui.add_space(4.0);
        if let Some((link, click)) = self.canvas(ui, &key) {
            self.actions.push(if click == Click::Primary { Action::Select(link) } else { Action::Go(View::Workspace(link)) });
        }
    }

    pub(super) fn export_chart(&mut self, format: Format) {
        let Some((_, scene)) = &self.cache.scene else { return };
        if scene.items.is_empty() {
            return;
        }
        let (extension, filter) = match format {
            Format::Pdf => ("pdf", "PDF"),
            Format::Png => ("png", "PNG-Bild"),
            Format::Svg => ("svg", "SVG-Zeichnung"),
        };
        let name: String = scene.title.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
        let Some(path) = rfd::FileDialog::new().set_title("Diagramm sichern").set_file_name(format!("{name}.{extension}")).add_filter(filter, &[extension]).save_file() else { return };
        match self.write_chart(format, &path) {
            Ok(()) => self.info(format!("Diagramm gesichert: {}", path.display())),
            Err(e) => self.error(e),
        }
    }

    /// Writes the chart that is shown to a file.
    pub fn write_chart(&self, format: Format, path: &std::path::Path) -> Result<(), String> {
        let Some((_, scene)) = &self.cache.scene else { return Err("Kein Diagramm geöffnet.".into()) };
        let bytes = match format {
            Format::Pdf => {
                let page = (self.chart.paper > 0).then(|| {
                    let (_, w, h) = chart::PAPER[self.chart.paper - 1];
                    // Wide charts go on a landscape page.
                    if scene.width > scene.height { (h, w) } else { (w, h) }
                });
                crate::render::pdf(scene, page)?
            }
            Format::Png => crate::render::png(scene, 2.0)?,
            Format::Svg => crate::render::svg(scene).into_bytes(),
        };
        std::fs::write(path, bytes).map_err(|e| format!("Die Datei konnte nicht geschrieben werden: {e}"))
    }
}
