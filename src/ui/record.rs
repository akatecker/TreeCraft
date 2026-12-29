//! The page of one record: its facts, its family and where it is used.

use crate::i18n::{tr, tn, t, mark, tf};
use std::path::PathBuf;

use egui::RichText;

use super::{Action, App, ChartKind, PersonTarget, View, style, widgets};
use crate::edit::Relation;
use crate::gedcom::{Node, pointer_of};
use crate::model::{RecordType, Tree};
use crate::tags;

/// The file of a media object on this computer, if it can be found. Addresses on the
/// internet are never fetched.
pub fn media_path(tree: &Tree, node: &Node) -> Option<PathBuf> {
    let file = node.child_text("FILE");
    let file = file.trim();
    if file.is_empty() || file.contains("://") {
        return None;
    }
    let relative = file.replace('\\', "/");
    let mut candidates = vec![PathBuf::from(file)];
    let mut bases: Vec<PathBuf> = Vec::new();
    if !tree.info.media_dir.is_empty() {
        bases.push(PathBuf::from(&tree.info.media_dir));
    }
    if let Some(dir) = std::path::Path::new(&tree.info.source_file).parent() {
        if !dir.as_os_str().is_empty() {
            bases.push(dir.to_path_buf());
            bases.push(dir.join("media"));
        }
    }
    for base in &bases {
        candidates.push(base.join(&relative));
        // Paths from another computer: try the file name alone.
        if let Some(name) = relative.rsplit('/').next() {
            candidates.push(base.join(name));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

pub fn is_image(path: &std::path::Path) -> bool {
    matches!(path.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()).as_deref(), Some("jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "tif" | "tiff"))
}

const ADD_HELP: &str = mark!("Eine neue Person anlegen oder eine vorhandene wählen");

fn image(ui: &mut egui::Ui, path: &std::path::Path, max_height: f32) -> egui::Response {
    ui.add(egui::Image::from_uri(format!("file://{}", path.display())).max_height(max_height).max_width(ui.available_width().min(max_height * 2.0)).corner_radius(4.0))
}

/// The value of a line as text for reading.
fn shown_value(record: &str, parent: &str, node: &Node) -> String {
    let text = node.text();
    match tags::value_kind(record, parent, &node.tag, &node.value) {
        tags::ValueKind::Date => widgets::show_date(&text),
        tags::ValueKind::Choice(choices) => tags::choice_label(choices, &text),
        _ if node.tag == "NAME" && parent == "INDI" => crate::model::parse_name(&node.value, Some(node)).full,
        _ => text,
    }
}

/// A line below a fact: "Label: value", with what hangs below it.
fn sub_line(ui: &mut egui::Ui, tree: &Tree, record: &str, parent: &str, node: &Node, depth: usize, actions: &mut Vec<Action>) {
    if matches!(node.tag.as_str(), "CONT" | "CONC") {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        if depth > 0 {
            ui.add_space(depth as f32 * 16.0);
        }
        let label = if node.tag.is_empty() { t!("(keine GEDCOM-Zeile)").to_string() } else { tags::label(&node.tag, parent) };
        ui.label(RichText::new(format!("{label}:")).weak());
        match pointer_of(&node.value) {
            Some(x) => {
                widgets::record_link(ui, tree, x, actions);
            }
            None => {
                ui.label(shown_value(record, parent, node));
            }
        }
    });
    for child in &node.children {
        sub_line(ui, tree, record, &node.tag, child, depth + 1, actions);
    }
}

/// One fact of a record: label on the left, what is known on the right.
fn fact(ui: &mut egui::Ui, tree: &Tree, record: &str, node: &Node, actions: &mut Vec<Action>) {
    ui.horizontal_top(|ui| {
        let mut label = if node.tag.is_empty() { t!("(keine GEDCOM-Zeile)").to_string() } else { tags::label(&node.tag, record) };
        let kind = node.child_text("TYPE");
        if matches!(node.tag.as_str(), "EVEN" | "FACT") && !kind.is_empty() {
            label = kind.clone();
        }
        let (rect, response) = ui.allocate_exact_size(egui::vec2(132.0, 20.0), egui::Sense::hover());
        if label.chars().count() > 20 {
            response.on_hover_text(&label);
        }
        ui.painter().text(rect.left_center(), egui::Align2::LEFT_CENTER, widgets::shorten(&label, 20), style::semibold(13.5), ui.visuals().text_color());
        ui.vertical(|ui| {
            let target = pointer_of(&node.value);
            let date = node.child_text("DATE");
            let place = node.child_text("PLAC");
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                match target {
                    Some(x) => {
                        widgets::record_link(ui, tree, x, actions);
                    }
                    None => {
                        let value = shown_value(record, record, node);
                        if !value.is_empty() && !(value == "Y" && tags::is_event(&node.tag)) {
                            ui.label(value);
                        }
                    }
                }
                if !date.is_empty() {
                    ui.label(widgets::show_date(&date));
                }
                if !place.is_empty() {
                    ui.label(RichText::new(place.as_str()).color(ui.visuals().weak_text_color()));
                }
                if target.is_none() && node.value.is_empty() && date.is_empty() && place.is_empty() && node.children.is_empty() {
                    ui.weak(t!("ohne Angaben"));
                }
            });
            // What a linked note says or a linked picture shows belongs to the fact.
            if let Some(x) = target {
                match tree.get(x).map(|r| (r.rtype, &r.node)) {
                    Some((RecordType::Note, note)) => {
                        ui.label(note.text());
                    }
                    Some((RecordType::Media, media)) => {
                        if let Some(path) = media_path(tree, media).filter(|p| is_image(p)) {
                            if image(ui, &path, 150.0).interact(egui::Sense::click()).clicked() {
                                actions.push(Action::Go(View::Record(x.to_string())));
                            }
                        }
                    }
                    _ => {}
                }
            }
            for child in &node.children {
                let hidden = matches!(child.tag.as_str(), "DATE" | "PLAC") && child.children.iter().all(|c| matches!(c.tag.as_str(), "CONT" | "CONC"));
                let name_part = node.tag == "NAME" && matches!(child.tag.as_str(), "GIVN" | "SURN") && child.children.is_empty();
                let event_type = child.tag == "TYPE" && matches!(node.tag.as_str(), "EVEN" | "FACT");
                if hidden || name_part || event_type {
                    continue;
                }
                if matches!(child.tag.as_str(), "DATE" | "PLAC") {
                    // Shown above; only what hangs below (time, coordinates) is listed.
                    for below in &child.children {
                        sub_line(ui, tree, record, &child.tag, below, 0, actions);
                    }
                } else {
                    sub_line(ui, tree, record, &node.tag, child, 0, actions);
                }
            }
        });
    });
    ui.add_space(3.0);
}

fn is_family_link(record: &str, tag: &str) -> bool {
    matches!((record, tag), ("INDI", "FAMC" | "FAMS") | ("FAM", "HUSB" | "WIFE" | "CHIL"))
}

fn facts(ui: &mut egui::Ui, tree: &Tree, node: &Node, actions: &mut Vec<Action>) {
    let record = node.tag.as_str();
    let mut any = false;
    for child in &node.children {
        if matches!(child.tag.as_str(), "CONT" | "CONC" | "CHAN") || is_family_link(record, &child.tag) {
            continue;
        }
        any = true;
        fact(ui, tree, record, child, actions);
    }
    if !any {
        ui.weak(t!("Noch keine Angaben. Mit „Bearbeiten“ lassen sich Zeilen hinzufügen."));
    }
    if let Some(chan) = node.child("CHAN") {
        let date = chan.child_text("DATE");
        let time = chan.text_at(&["DATE", "TIME"]);
        ui.add_space(6.0);
        ui.label(RichText::new(tf!("Zuletzt geändert: {} {time}", widgets::show_date(&date))).small().weak());
    }
}

fn marriage_line(ui: &mut egui::Ui, tree: &Tree, fam: &str, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let text = match tree.family(fam).and_then(|f| f.marriage.as_ref()) {
            Some(m) => format!("∞ {} {}", m.date.display(), m.place).trim().to_string(),
            None => String::new(),
        };
        if !text.is_empty() {
            ui.label(RichText::new(text).weak());
        }
        if ui.link(RichText::new(t!("Familie")).small()).on_hover_text(tf!("Zur Seite der Familie {fam}: Heirat, Reihenfolge der Kinder, jemanden aus der Familie lösen")).clicked() {
            actions.push(Action::Go(View::Record(fam.to_string())));
        }
    });
}

fn person_family(ui: &mut egui::Ui, tree: &Tree, xref: &str, actions: &mut Vec<Action>) {
    let add = |relation: Relation, family: Option<&str>| Action::PersonDialog(PersonTarget::Relative { anchor: xref.to_string(), relation, family: family.map(str::to_string) });
    widgets::card(ui, t!("Eltern und Geschwister"), |ui| {
        let parents = tree.parent_families(xref);
        if parents.is_empty() {
            ui.weak(t!("Keine Eltern erfasst."));
            ui.horizontal(|ui| {
                if ui.button(t!("+ Vater")).on_hover_text(tr(ADD_HELP)).clicked() {
                    actions.push(add(Relation::Father, None));
                }
                if ui.button(t!("+ Mutter")).on_hover_text(tr(ADD_HELP)).clicked() {
                    actions.push(add(Relation::Mother, None));
                }
                if ui.button(t!("+ Geschwister")).on_hover_text(tr(ADD_HELP)).clicked() {
                    actions.push(add(Relation::Sibling, None));
                }
            });
        }
        for (i, (fam, father, mother)) in parents.iter().enumerate() {
            if i > 0 {
                ui.separator();
            }
            for (parent, relation, label) in [(father, Relation::Father, t!("+ Vater")), (mother, Relation::Mother, t!("+ Mutter"))] {
                match parent {
                    Some(p) => widgets::person_line(ui, tree, p, actions),
                    None => {
                        if ui.button(label).on_hover_text(tr(ADD_HELP)).clicked() {
                            actions.push(add(relation, Some(fam)));
                        }
                    }
                }
            }
            marriage_line(ui, tree, fam, actions);
            let children = tree.family(fam).map(|f| f.children.clone()).unwrap_or_default();
            if children.len() > 1 {
                ui.add_space(4.0);
                ui.label(RichText::new(t!("Geschwister##mehrere")).small().weak());
                for child in children.iter().filter(|c| c.as_str() != xref) {
                    widgets::person_line(ui, tree, child, actions);
                }
            }
            if ui.button(t!("+ Geschwister")).on_hover_text(tr(ADD_HELP)).clicked() {
                actions.push(add(Relation::Sibling, Some(fam)));
            }
        }
    });
    ui.add_space(8.0);
    widgets::card(ui, t!("Partner und Kinder"), |ui| {
        let families = tree.partner_families(xref);
        if families.is_empty() {
            ui.weak(t!("Keine Partner oder Kinder erfasst."));
        }
        for (fam, partner) in &families {
            match partner {
                Some(p) => widgets::person_line(ui, tree, p, actions),
                None => {
                    ui.horizontal(|ui| {
                        ui.weak(t!("Partner unbekannt"));
                        if ui.small_button(t!("+ Partner")).on_hover_text(t!("Trägt den fehlenden Partner dieser Familie ein")).clicked() {
                            actions.push(Action::PersonDialog(PersonTarget::Family { fam: fam.clone(), as_child: false }));
                        }
                    });
                }
            }
            marriage_line(ui, tree, fam, actions);
            let children = tree.family(fam).map(|f| f.children.clone()).unwrap_or_default();
            if !children.is_empty() {
                ui.add_space(4.0);
                ui.label(RichText::new(tn!(children.len(), "Kind", "{n} Kinder", n = children.len())).small().weak());
                ui.indent(("children", fam), |ui| {
                    for child in &children {
                        widgets::person_line(ui, tree, child, actions);
                    }
                });
            }
            if ui.button(t!("+ Kind")).on_hover_text(tr(ADD_HELP)).clicked() {
                actions.push(add(Relation::Child, Some(fam)));
            }
            ui.separator();
        }
        ui.horizontal(|ui| {
            if ui.button(t!("+ Partner")).on_hover_text(t!("Legt eine weitere Familie mit einem neuen Partner an")).clicked() {
                actions.push(add(Relation::Partner, None));
            }
            if families.is_empty() && ui.button(t!("+ Kind")).on_hover_text(tr(ADD_HELP)).clicked() {
                actions.push(add(Relation::Child, None));
            }
        });
    });
}

fn family_members(ui: &mut egui::Ui, tree: &Tree, fam: &str, actions: &mut Vec<Action>) {
    let Some(family) = tree.family(fam) else { return };
    let unlink = |ui: &mut egui::Ui, person: &str, actions: &mut Vec<Action>| {
        if ui.small_button(t!("lösen")).on_hover_text(t!("Aus dieser Familie lösen (die Person bleibt erhalten)")).clicked() {
            actions.push(Action::Confirm {
                title: t!("Aus der Familie lösen?").into(),
                text: tf!("{} gehört danach nicht mehr zu dieser Familie. Die Person selbst bleibt erhalten.", tree.person_name(person)),
                button: t!("Lösen").into(),
                then: Box::new(Action::Unlink { fam: fam.to_string(), person: person.to_string() }),
            });
        }
    };
    widgets::card(ui, t!("Partner"), |ui| {
        for partner in [&family.husband, &family.wife].into_iter().flatten() {
            ui.horizontal(|ui| {
                widgets::person_line(ui, tree, partner, actions);
                unlink(ui, partner, actions);
            });
        }
        if family.husband.is_none() || family.wife.is_none() {
            if ui.button(t!("+ Partner")).on_hover_text(tr(ADD_HELP)).clicked() {
                actions.push(Action::PersonDialog(PersonTarget::Family { fam: fam.to_string(), as_child: false }));
            }
        }
    });
    ui.add_space(8.0);
    widgets::card(ui, &tf!("Kinder ({})", family.children.len()), |ui| {
        for child in &family.children {
            ui.horizontal(|ui| {
                widgets::person_line(ui, tree, child, actions);
                unlink(ui, child, actions);
            });
        }
        ui.horizontal(|ui| {
            if ui.button(t!("+ Kind")).on_hover_text(tr(ADD_HELP)).clicked() {
                actions.push(Action::PersonDialog(PersonTarget::Family { fam: fam.to_string(), as_child: true }));
            }
            if family.children.len() > 1 && ui.button(t!("Nach Geburt sortieren")).on_hover_text(t!("Bringt die Kinder in die Reihenfolge ihrer Geburt. In dieser Reihenfolge stehen sie auch in den Diagrammen.")).clicked() {
                actions.push(Action::SortChildren(fam.to_string()));
            }
        });
    });
}

fn used_by(ui: &mut egui::Ui, tree: &Tree, xref: &str, actions: &mut Vec<Action>) {
    let users = tree.backlinks(xref);
    if users.is_empty() {
        return;
    }
    widgets::card(ui, &tf!("Verwendet von ({})", users.len()), |ui| {
        for user in users.iter().take(300) {
            if tree.person(user).is_some() {
                widgets::person_line(ui, tree, user, actions);
            } else {
                ui.horizontal(|ui| {
                    widgets::record_link(ui, tree, user, actions);
                    ui.label(RichText::new(tree.get(user).map(|r| r.rtype.label()).unwrap_or("")).small().weak());
                });
            }
        }
        if users.len() > 300 {
            ui.weak(tf!("… und {} weitere", users.len() - 300));
        }
    });
}

impl App {
    pub(super) fn record_view(&mut self, ui: &mut egui::Ui, xref: &str) {
        let Some(tree) = &self.tree else { return };
        let Some(record) = tree.get(xref) else {
            ui.label(t!("Diesen Datensatz gibt es nicht mehr."));
            return;
        };
        let rtype = record.rtype;
        let editing = self.editor.as_ref().is_some_and(|e| e.xref == xref);
        ui.horizontal_wrapped(|ui| {
            let title = tree.title(xref);
            let short = widgets::shorten(&title, 80);
            let label = ui.label(RichText::new(&short).font(style::bold(21.0)));
            if short != title {
                label.on_hover_text(&title);
            }
            let mut parts = vec![rtype.label().to_string(), xref.to_string()];
            if let Some(p) = tree.person(xref) {
                parts.insert(1, p.sex.label().to_string());
                let span = tree.lifespan(xref);
                if !span.is_empty() {
                    parts.push(span);
                }
            }
            ui.label(RichText::new(parts.join("  ·  ")).weak());
        });
        ui.horizontal_wrapped(|ui| {
            if !editing {
                if ui.button(t!("Bearbeiten")).on_hover_text(t!("Zeigt jede Angabe dieses Datensatzes als Feld, zum Ändern, Ergänzen und Entfernen")).clicked() {
                    self.actions.push(Action::Edit(xref.to_string()));
                }
                if ui.selectable_label(self.show_raw, t!("GEDCOM-Text")).on_hover_text(t!("Zeigt den Datensatz so, wie er in der GEDCOM-Datei steht. Für alles, wofür es kein Feld gibt.")).clicked() {
                    if self.show_raw && self.raw.as_ref().is_some_and(|r| r.dirty()) {
                        self.actions.push(Action::Info(t!("Der GEDCOM-Text wurde geändert: erst sichern oder verwerfen.").into()));
                    } else {
                        self.show_raw = !self.show_raw;
                        self.raw = None;
                    }
                }
                if rtype == RecordType::Individual {
                    ui.separator();
                    if ui.button(t!("Im Stammbaum")).on_hover_text(t!("Diese Person im Stammbaum zeigen und dort weiter eingeben")).clicked() {
                        self.actions.push(Action::Go(View::Workspace(xref.to_string())));
                    }
                    for kind in ChartKind::ALL {
                        let view = View::Chart(kind, xref.to_string());
                        if ui.button(kind.label()).on_hover_text(super::view_help(&view)).clicked() {
                            self.actions.push(Action::Go(view));
                        }
                    }
                    if ui.button(t!("Verwandtschaft …")).on_hover_text(t!("Verwandtschaft dieser Person mit einer anderen")).clicked() {
                        self.relation = (Some(xref.to_string()), self.relation.1.clone().filter(|b| b != xref));
                        self.actions.push(Action::Go(View::Relation));
                    }
                }
                ui.separator();
                if ui.button(t!("Löschen")).on_hover_text(t!("Entfernt den ganzen Datensatz, nach einer Rückfrage. „Rückgängig“ holt ihn zurück.")).clicked() {
                    let extra = match (rtype, tree.backlinks(xref).len()) {
                        (_, 0) => String::new(),
                        (RecordType::Family, _) => t!(" Die Personen selbst bleiben erhalten, sind danach aber nicht mehr als Paar, Eltern und Kinder verbunden.").to_string(),
                        (RecordType::Individual, _) => t!(" Partner, Eltern und Kinder bleiben erhalten, sind aber nicht mehr mit dieser Person verbunden.").to_string(),
                        (_, uses) => tn!(uses, " Der eine Verweis darauf wird entfernt.", " Die {uses} Verweise darauf werden entfernt."),
                    };
                    self.actions.push(Action::Confirm {
                        title: tf!("{} löschen?", rtype.label()),
                        text: tf!("„{}“ wird gelöscht.{extra} Das lässt sich mit „Rückgängig“ zurücknehmen.", tree.title(xref)),
                        button: t!("Löschen").into(),
                        then: Box::new(Action::Delete(xref.to_string())),
                    });
                }
            } else {
                ui.label(RichText::new(t!("Bearbeiten")).font(style::semibold(14.0)));
            }
        });
        ui.separator();
        if editing {
            self.editor_ui(ui);
            return;
        }
        if self.show_raw {
            self.raw_ui(ui, xref);
            return;
        }
        let actions = &mut self.actions;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if rtype == RecordType::Media {
                match media_path(tree, &record.node) {
                    Some(path) => {
                        if is_image(&path) {
                            image(ui, &path, 420.0);
                        }
                        ui.horizontal(|ui| {
                            if ui.button(t!("Datei öffnen")).on_hover_text(t!("Öffnet die Datei mit dem Programm, das auf diesem Rechner dafür zuständig ist")).clicked() {
                                if let Err(e) = crate::platform::open_path(&path) {
                                    actions.push(Action::Error(tf!("Die Datei konnte nicht geöffnet werden: {e}")));
                                }
                            }
                            widgets::cell(ui, RichText::new(path.display().to_string()).small().weak());
                        });
                    }
                    None => {
                        let file = record.node.child_text("FILE");
                        if file.contains("://") {
                            ui.label(RichText::new(t!("Die Datei liegt im Internet und wird nicht geladen.")).weak());
                        } else if !file.is_empty() {
                            ui.label(RichText::new(tf!("Die Datei „{}“ wurde nicht gefunden. Unter „Stammbäume“ lässt sich der Ordner mit den Mediendateien angeben.", file.rsplit(['/', '\\']).next().unwrap_or(&file))).color(style::WARNING));
                        }
                    }
                }
                ui.add_space(8.0);
            }
            if rtype == RecordType::Note {
                widgets::card(ui, "", |ui| {
                    ui.label(record.node.text());
                });
                ui.add_space(8.0);
            }
            let wide = ui.available_width() > 860.0;
            let side = matches!(rtype, RecordType::Individual | RecordType::Family);
            let side_panel = |ui: &mut egui::Ui, actions: &mut Vec<Action>| match rtype {
                RecordType::Individual => person_family(ui, tree, xref, actions),
                RecordType::Family => family_members(ui, tree, xref, actions),
                _ => {}
            };
            if side && wide {
                ui.columns(2, |cols| {
                    widgets::card(&mut cols[0], t!("Angaben"), |ui| facts(ui, tree, &record.node, actions));
                    side_panel(&mut cols[1], actions);
                });
            } else {
                if side {
                    side_panel(ui, actions);
                    ui.add_space(8.0);
                }
                widgets::card(ui, t!("Angaben"), |ui| facts(ui, tree, &record.node, actions));
            }
            if !side {
                ui.add_space(8.0);
                used_by(ui, tree, xref, actions);
            }
            ui.add_space(16.0);
        });
    }
}
