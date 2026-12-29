//! Editing a record: every line of it as a field, or the GEDCOM text itself.
//!
//! The editor works on a copy of the record. Lines that are not touched keep their exact
//! original text, whatever tags they use.

use crate::i18n::{tr, t, mark, tf};
use egui::{Align, Layout, RichText};

use super::{Action, App, PickTarget, style, widgets};
use crate::date::GedDate;
use crate::gedcom::{Eol, Node, pointer_of, write_record};
use crate::model::{Record, RecordType, Tree, fold};
use crate::tags::{self, ValueKind};

pub struct Editor {
    pub xref: String,
    pub id: i64,
    pub rtype: RecordType,
    pub node: Node,
    original: Node,
    custom_tag: String,
    /// The place field that shows suggestions.
    suggest: Option<egui::Id>,
}

pub struct RawEdit {
    pub xref: String,
    pub id: i64,
    pub text: String,
    original: String,
    pub error: Option<String>,
}

impl RawEdit {
    pub fn new(record: &Record) -> RawEdit {
        let text: String = crate::gedcom::lines(&write_record(&record.node)).map(|(line, _)| format!("{line}\n")).collect();
        RawEdit { xref: record.xref().to_string(), id: record.id, original: text.clone(), text, error: None }
    }

    pub fn dirty(&self) -> bool {
        self.text != self.original
    }
}

/// Asks before the fields replace what another program wrote into the record.
fn changed_elsewhere() -> Action {
    Action::Confirm {
        title: t!("Trotzdem sichern?").into(),
        text: t!("Der Datensatz wurde inzwischen von einem anderen Programm geändert. Wenn du sicherst, gilt dein Stand, und die andere Änderung fällt weg. „Rückgängig“ holt sie zurück.").into(),
        button: t!("Trotzdem sichern").into(),
        then: Box::new(Action::SaveOver),
    }
}

enum Op {
    Delete,
    Add(String),
    Up,
    Down,
}

/// Lines that link persons and families. They are changed on the page of the record, where both
/// ends of the link are kept in step.
fn is_family_link(record: &str, level: u32, tag: &str) -> bool {
    level == 1 && matches!((record, tag), ("INDI", "FAMC" | "FAMS") | ("FAM", "HUSB" | "WIFE" | "CHIL"))
}

fn node_at<'a>(root: &'a mut Node, path: &[usize]) -> Option<&'a mut Node> {
    let mut node = root;
    for i in path {
        node = node.children.get_mut(*i)?;
    }
    Some(node)
}

/// Number of empty lines without anything below them, by their place ("BIRT/PLAC").
fn empty_leaves(node: &Node, path: &str, out: &mut std::collections::HashMap<String, usize>) {
    for child in &node.children {
        let p = format!("{path}/{}", child.tag);
        if child.children.is_empty() && child.value.is_empty() {
            *out.entry(p).or_default() += 1;
        } else {
            empty_leaves(child, &p, out);
        }
    }
}

/// Removes empty lines that the original record did not have (fields left blank).
fn prune(node: &mut Node, path: &str, allowed: &mut std::collections::HashMap<String, usize>) {
    let mut i = 0;
    while i < node.children.len() {
        let p = format!("{path}/{}", node.children[i].tag);
        prune(&mut node.children[i], &p, allowed);
        let child = &node.children[i];
        if child.children.is_empty() && child.value.is_empty() {
            match allowed.get_mut(&p) {
                Some(n) if *n > 0 => *n -= 1,
                _ => {
                    node.children.remove(i);
                    continue;
                }
            }
        }
        i += 1;
    }
}

impl Editor {
    pub fn new(record: &Record) -> Editor {
        Editor { xref: record.xref().to_string(), id: record.id, rtype: record.rtype, node: record.node.clone(), original: record.node.clone(), custom_tag: String::new(), suggest: None }
    }

    pub fn dirty(&self) -> bool {
        self.node != self.original
    }

    pub fn set_pointer(&mut self, path: &[usize], xref: &str) {
        let eol = self.node.eol;
        if let Some(node) = node_at(&mut self.node, path) {
            node.set_text(&format!("@{xref}@"), eol);
        }
    }

    /// The record as it will be saved.
    pub fn result(&self) -> Node {
        let mut node = self.node.clone();
        let mut allowed = std::collections::HashMap::new();
        empty_leaves(&self.original, "", &mut allowed);
        prune(&mut node, "", &mut allowed);
        node
    }
}

struct Cx<'a> {
    tree: &'a Tree,
    record: &'a str,
    eol: Eol,
    places: &'a [String],
    ops: Vec<(Vec<usize>, Op)>,
    suggest: &'a mut Option<egui::Id>,
    custom_tag: &'a mut String,
    actions: &'a mut Vec<Action>,
}

/// The menu of lines that can be added below a line.
fn add_menu(ui: &mut egui::Ui, cx: &mut Cx<'_>, path: &[usize], parent: &str, choices: &[&str], label: &str) {
    let about = if path.is_empty() { t!("Eine weitere Angabe zu diesem Datensatz") } else { t!("Etwas zu dieser Angabe ergänzen: Datum, Ort, Quelle, Notiz und anderes") };
    let menu = ui.menu_button(label, |ui| {
        egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
            for tag in choices {
                if ui.button(tags::label(tag, parent)).clicked() {
                    cx.ops.push((path.to_vec(), Op::Add(tag.to_string())));
                    ui.close();
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(cx.custom_tag).hint_text(t!("Kennzeichen, z. B. _XYZ")).desired_width(150.0)).on_hover_text(t!("Für Angaben, die in der Liste fehlen: das Kennzeichen, unter dem sie in der GEDCOM-Datei stehen sollen. Eigene Kennzeichen beginnen mit einem Unterstrich."));
                let tag = cx.custom_tag.trim().to_uppercase();
                let valid = !tag.is_empty() && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !matches!(tag.as_str(), "CONT" | "CONC");
                if ui.add_enabled(valid, egui::Button::new(t!("Hinzufügen"))).on_disabled_hover_text(t!("Ein Kennzeichen besteht aus Buchstaben ohne Umlaute, Ziffern und Unterstrichen.")).clicked() {
                    cx.ops.push((path.to_vec(), Op::Add(tag)));
                    cx.custom_tag.clear();
                    ui.close();
                }
            });
        });
    });
    menu.response.on_hover_text(about);
}

/// The other way round: a name part below the name was changed (`before` holds GIVN and
/// SURN as they were) and the name said the same until then.
fn sync_name_from_parts(node: &mut Node, before: &(String, String), eol: Eol) {
    let after = name_parts(node);
    if after == *before {
        return;
    }
    let value = node.text();
    let (given, rest) = match value.split_once('/') {
        Some((given, rest)) => (given.trim().to_string(), rest.split_once('/').map(|(s, end)| (s.to_string(), end.to_string()))),
        None => (value.trim().to_string(), None),
    };
    let (surname, end) = rest.clone().unwrap_or_default();
    let new_given = if given == before.0 { after.0 } else { given };
    let new_surname = if surname.trim() == before.1 { after.1 } else { surname };
    let name = if rest.is_none() && new_surname.is_empty() { new_given } else { format!("{new_given} /{new_surname}/{end}").trim_start().to_string() };
    if name != value {
        node.set_text(&name, eol);
    }
}

fn name_parts(node: &Node) -> (String, String) {
    (node.child_text("GIVN"), node.child_text("SURN"))
}

/// Keeps GIVN and SURN below a NAME in step while they still say the same as the name.
fn sync_name_parts(node: &mut Node, before: &str, eol: Eol) {
    let old = crate::model::parse_name(before, None);
    let new = crate::model::parse_name(&node.value.clone(), None);
    for (tag, old, new) in [("GIVN", &old.given, &new.given), ("SURN", &old.surname, &new.surname)] {
        if let Some(child) = node.child_mut(tag) {
            if child.text() == *old && old != new {
                child.set_text(new, eol);
            }
        }
    }
}

fn value_field(ui: &mut egui::Ui, cx: &mut Cx<'_>, node: &mut Node, path: &[usize], parent: &str, width: f32) {
    let label = tags::label(&node.tag, parent);
    let kind = tags::value_kind(cx.record, parent, &node.tag, &node.value);
    let id = ui.scope_id().with(("value", path));
    let mut text = node.text();
    let before = text.clone();
    match kind {
        ValueKind::Pointer(rtype) => {
            let target = pointer_of(&node.value).map(str::to_string);
            ui.horizontal(|ui| {
                match &target {
                    Some(x) => {
                        // Room for the button behind it.
                        widgets::short_link(ui, cx.tree, x, ((width - 90.0) / 7.5).clamp(12.0, 70.0) as usize, cx.actions);
                    }
                    None if !node.value.is_empty() => {
                        ui.label(&node.value);
                    }
                    None => {
                        ui.weak(t!("– nicht gewählt –"));
                    }
                }
                if ui.button(t!("Wählen …")).on_hover_text(t!("Einen anderen Datensatz verknüpfen oder einen neuen anlegen")).clicked() {
                    cx.actions.push(Action::Pick { rtype, target: PickTarget::Editor(path.to_vec()) });
                }
            });
            return;
        }
        ValueKind::Choice(choices) => {
            let shown = if text.is_empty() { "–".to_string() } else { tags::choice_label(choices, &text) };
            egui::ComboBox::from_id_salt(id).selected_text(shown).width(220.0).show_ui(ui, |ui| {
                for (value, label) in choices {
                    ui.selectable_value(&mut text, value.to_string(), tr(label));
                }
            }).response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, label.as_str()));
        }
        ValueKind::Date => {
            ui.horizontal(|ui| {
                let response = widgets::date_field(ui, &mut text, 200.0);
                if response.gained_focus() {
                    *cx.suggest = None;
                }
                let date = GedDate::parse(&text);
                if text.trim().is_empty() {
                    response.on_hover_text(t!("Zum Beispiel 12.3.1850, 3.1850, um 1850, vor 1900 oder 1850–1860"));
                } else if date.is_valid() {
                    ui.label(RichText::new(date.display()).weak());
                } else {
                    ui.label(RichText::new(t!("nicht als Datum erkannt – bleibt so stehen")).small().color(style::WARNING));
                }
            });
        }
        ValueKind::Place => {
            let response = ui.add(egui::TextEdit::singleline(&mut text).id(id).hint_text(t!("Ort, Bezirk, Land")).desired_width(width));
            if response.gained_focus() || response.changed() {
                *cx.suggest = Some(id);
            }
            if *cx.suggest == Some(id) && !text.trim().is_empty() {
                let wanted = fold(&text);
                let mut hits: Vec<&String> = cx.places.iter().filter(|p| fold(p).starts_with(&wanted) && **p != text).take(6).collect();
                if hits.len() < 6 {
                    hits.extend(cx.places.iter().filter(|p| !fold(p).starts_with(&wanted) && fold(p).contains(&wanted)).take(6 - hits.len()));
                }
                if !hits.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        for hit in hits {
                            if ui.small_button(hit).clicked() {
                                text = hit.clone();
                                *cx.suggest = None;
                            }
                        }
                    });
                }
            }
        }
        ValueKind::LongText => {
            let rows = text.lines().count().clamp(2, 14);
            let response = ui.add(egui::TextEdit::multiline(&mut text).id(id).desired_rows(rows).desired_width(width));
            if response.gained_focus() {
                *cx.suggest = None;
            }
        }
        ValueKind::Text => {
            let hint = if node.tag == "NAME" && parent == "INDI" { t!("Vornamen /Nachname/") } else { "" };
            let response = ui.add(egui::TextEdit::singleline(&mut text).id(id).hint_text(hint).desired_width(width));
            if response.gained_focus() {
                *cx.suggest = None;
            }
            let trimmed = text.trim();
            if node.tag == "NAME" && parent == "INDI" {
                response.on_hover_text(t!("Der Nachname steht zwischen Schrägstrichen: Maria Anna /Huber/"));
                if !trimmed.contains('/') && trimmed.contains(' ') {
                    let (given, surname) = trimmed.rsplit_once(' ').unwrap_or_default();
                    ui.label(RichText::new(tf!("Ohne Nachnamen. Er gehört zwischen Schrägstriche: {given} /{surname}/")).small().color(style::WARNING));
                }
            } else if matches!(node.tag.as_str(), "LATI" | "LONG") && !trimmed.is_empty() && crate::places::parse_degrees(trimmed).is_none() {
                ui.label(RichText::new(tf!("Keine Koordinate. Richtig wäre zum Beispiel {}.", if node.tag == "LATI" { "N48.30639" } else { "E14.28611" })).small().color(style::WARNING));
            }
        }
    }
    if text != before {
        node.set_text(&text, cx.eol);
        if node.tag == "NAME" && parent == "INDI" {
            sync_name_parts(node, &before, cx.eol);
        }
    }
}

fn edit_line(ui: &mut egui::Ui, cx: &mut Cx<'_>, node: &mut Node, path: &mut Vec<usize>, parent: &str, depth: usize) {
    let label = tags::label(&node.tag, parent);
    let locked = is_family_link(cx.record, node.level, &node.tag);
    let indent = depth as f32 * 20.0;
    let label_width = (170.0 - indent).max(90.0);
    ui.horizontal_top(|ui| {
        ui.add_space(indent);
        let (rect, response) = ui.allocate_exact_size(egui::vec2(label_width, 22.0), egui::Sense::hover());
        response.on_hover_text(format!("{label} (GEDCOM: {})", node.tag));
        let font = if depth == 0 { style::semibold(13.5) } else { egui::FontId::proportional(13.0) };
        let color = if depth == 0 { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
        ui.painter().text(rect.left_center(), egui::Align2::LEFT_CENTER, widgets::shorten(&label, 24), font, color);
        let buttons = 150.0;
        let width = (ui.available_width() - buttons).max(120.0);
        ui.vertical(|ui| {
            ui.set_width(width);
            if locked {
                ui.horizontal(|ui| {
                    if let Some(x) = pointer_of(&node.value) {
                        widgets::short_link(ui, cx.tree, x, ((width - 30.0) / 7.5).clamp(12.0, 70.0) as usize, cx.actions);
                    }
                    widgets::help(ui, t!("Wer zu welcher Familie gehört, änderst du nicht hier, sondern auf der Seite der Person oder der Familie. So stimmen immer beide Seiten überein."));
                });
            } else if node.tag.is_empty() {
                ui.label(RichText::new(t!("(Zeile ohne GEDCOM-Aufbau – bleibt unverändert)")).small().weak());
            } else {
                value_field(ui, cx, node, path, parent, width);
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if !locked {
                if ui.small_button("×").on_hover_text(t!("Zeile mit allem darunter entfernen")).clicked() {
                    cx.ops.push((path.clone(), Op::Delete));
                }
                if depth == 0 {
                    if ui.small_button("▼").on_hover_text(t!("Eine Zeile nach unten")).clicked() {
                        cx.ops.push((path.clone(), Op::Down));
                    }
                    if ui.small_button("▲").on_hover_text(t!("Eine Zeile nach oben. Bei mehreren Namen oder Berufen gilt der oberste.")).clicked() {
                        cx.ops.push((path.clone(), Op::Up));
                    }
                }
            }
            let choices = tags::sub_lines(parent, &node.tag, pointer_of(&node.value).is_some());
            if !node.tag.is_empty() {
                add_menu(ui, cx, path, &node.tag.clone(), choices, "+");
            }
        });
    });
    let tag = node.tag.clone();
    let parts = name_parts(node);
    for (i, child) in node.children.iter_mut().enumerate() {
        if matches!(child.tag.as_str(), "CONT" | "CONC") {
            continue;
        }
        path.push(i);
        edit_line(ui, cx, child, path, &tag, depth + 1);
        path.pop();
    }
    if tag == "NAME" && parent == "INDI" {
        sync_name_from_parts(node, &parts, cx.eol);
    }
}

/// Throwing away what was typed is the one step here that cannot be undone.
fn discard_question() -> Action {
    Action::Confirm {
        title: t!("Änderungen verwerfen?").into(),
        text: t!("Was du seit dem letzten Sichern eingegeben hast, geht verloren. Das lässt sich nicht zurücknehmen.").into(),
        button: t!("Verwerfen").into(),
        then: Box::new(Action::CancelEdit),
    }
}

const SAVE_HELP: &str = mark!("Schreibt die Änderungen in den Stammbaum. „Rückgängig“ nimmt sie wieder zurück. (⌘S)");

impl App {
    /// The fields of the record being edited.
    pub(super) fn editor_ui(&mut self, ui: &mut egui::Ui) {
        let (Some(tree), Some(editor)) = (&self.tree, &mut self.editor) else { return };
        // The record was changed elsewhere (undo, redo): the fields show it as it is now.
        if let Some(record) = tree.get(&editor.xref).filter(|r| !editor.dirty() && r.node != editor.original) {
            *editor = Editor::new(record);
        }
        let places = self.cache.place_names.get_or_insert_with(|| {
            let mut names: Vec<String> = crate::places::places(tree).into_iter().map(|p| p.full).collect();
            names.sort_by_key(|n| fold(n));
            names
        });
        let dirty = editor.dirty();
        ui.horizontal(|ui| {
            if ui.add_enabled(dirty, egui::Button::new(RichText::new(t!("Sichern")).strong())).on_hover_text(tr(SAVE_HELP)).on_disabled_hover_text(t!("Noch nichts geändert.")).clicked() {
                self.actions.push(Action::SaveEdit);
            }
            let leave = if dirty { ui.button(t!("Verwerfen")).on_hover_text(t!("Vergisst alles, was seit dem letzten Sichern eingegeben wurde")) } else { ui.button(t!("Schließen")) };
            if leave.clicked() {
                self.actions.push(if dirty { discard_question() } else { Action::CancelEdit });
            }
            if dirty {
                ui.label(RichText::new(t!("Geändert, noch nicht gesichert")).color(style::WARNING));
            }
        });
        ui.add_space(4.0);
        let record_tag = editor.node.tag.clone();
        let eol = if tree.info.eol == Eol::None { Eol::Lf } else { tree.info.eol };
        let Editor { node, custom_tag, suggest, rtype, .. } = editor;
        let mut cx = Cx { tree, record: &record_tag, eol, places, ops: Vec::new(), suggest, custom_tag, actions: &mut self.actions };
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(900.0));
            if *rtype == RecordType::Note {
                // The text of a note stands in the record line itself.
                let mut text = node.text();
                let before = text.clone();
                ui.add(egui::TextEdit::multiline(&mut text).desired_rows(8).desired_width(f32::INFINITY));
                if text != before {
                    node.set_text(&text, eol);
                }
                ui.add_space(6.0);
            }
            let mut path = Vec::new();
            for (i, child) in node.children.iter_mut().enumerate() {
                if matches!(child.tag.as_str(), "CONT" | "CONC" | "CHAN") {
                    continue;
                }
                path.push(i);
                egui::Frame::group(ui.style()).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    edit_line(ui, &mut cx, child, &mut path, &record_tag, 0);
                });
                path.pop();
            }
            ui.add_space(6.0);
            add_menu(ui, &mut cx, &[], &record_tag, tags::record_lines(*rtype), t!("+ Zeile hinzufügen"));
            ui.add_space(20.0);
        });
        let ops = std::mem::take(&mut cx.ops);
        for (path, op) in ops {
            match op {
                Op::Add(tag) => {
                    let top = path.is_empty();
                    if let Some(parent) = node_at(node, &path) {
                        let mut line = Node::new(parent.level + 1, &tag, "").with_eol(eol);
                        if top && tags::is_event(&tag) && !matches!(tag.as_str(), "OCCU" | "TITL" | "RELI" | "NATI" | "EDUC" | "DSCR" | "IDNO" | "NCHI" | "FACT" | "PROP") {
                            line.add("DATE", "", eol);
                            line.add("PLAC", "", eol);
                        }
                        if top && tag == "NAME" && record_tag == "INDI" {
                            line.add("GIVN", "", eol);
                            line.add("SURN", "", eol);
                        }
                        // New lines of a record go before the change date at its end.
                        let at = if top { parent.children.iter().position(|c| c.tag == "CHAN").unwrap_or(parent.children.len()) } else { parent.children.len() };
                        parent.children.insert(at, line);
                    }
                }
                Op::Delete => {
                    if let Some((last, rest)) = path.split_last() {
                        if let Some(parent) = node_at(node, rest) {
                            if *last < parent.children.len() {
                                parent.children.remove(*last);
                            }
                        }
                    }
                }
                Op::Up | Op::Down => {
                    if let Some((last, rest)) = path.split_last() {
                        if let Some(parent) = node_at(node, rest) {
                            // The neighbour is the next line that is shown (text lines and the change date stay put).
                            let movable = |n: &Node| !matches!(n.tag.as_str(), "CONT" | "CONC" | "CHAN");
                            let other = if matches!(op, Op::Up) { (0..*last).rev().find(|i| movable(&parent.children[*i])) } else { (*last + 1..parent.children.len()).find(|i| movable(&parent.children[*i])) };
                            if let Some(other) = other {
                                parent.children.swap(*last, other);
                            }
                        }
                    }
                }
            }
        }
    }

    /// The GEDCOM text of the record as an editable text.
    pub(super) fn raw_ui(&mut self, ui: &mut egui::Ui, xref: &str) {
        let Some(tree) = &self.tree else { return };
        let Some(record) = tree.get(xref) else { return };
        let raw = self.raw.get_or_insert_with(|| RawEdit::new(record));
        if raw.xref != xref || !raw.dirty() {
            // Shown as it is now, also after undo and redo.
            let error = raw.error.take();
            *raw = RawEdit { error, ..RawEdit::new(record) };
        }
        let dirty = raw.dirty();
        ui.horizontal(|ui| {
            if ui.add_enabled(dirty, egui::Button::new(RichText::new(t!("Sichern")).strong())).on_hover_text(tr(SAVE_HELP)).on_disabled_hover_text(t!("Noch nichts geändert.")).clicked() {
                self.actions.push(Action::SaveRaw);
            }
            if ui.add_enabled(dirty, egui::Button::new(t!("Verwerfen"))).on_hover_text(t!("Vergisst alles, was seit dem letzten Sichern eingegeben wurde")).on_disabled_hover_text(t!("Noch nichts geändert.")).clicked() {
                self.actions.push(discard_question());
            }
            widgets::help(ui, t!("Der Datensatz, wie er in der GEDCOM-Datei steht. Jede Zeile besteht aus Ebene, Kennzeichen und Wert, zum Beispiel „2 DATE 12 MAR 1850“. Was tiefer steht, gehört zur Zeile darüber."));
            if dirty {
                ui.label(RichText::new(t!("Geändert, noch nicht gesichert")).color(style::WARNING));
            }
        });
        if let Some(error) = &raw.error {
            ui.label(RichText::new(error).color(style::ERROR));
        }
        ui.add_space(4.0);
        // Long lines wrap: a text field of unlimited width cannot be clicked into.
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let width = ui.available_width();
            let response = ui.add(egui::TextEdit::multiline(&mut raw.text).id(egui::Id::unique("gedcom-text")).code_editor().desired_width(width).desired_rows(24));
            if response.changed() {
                raw.error = None;
            }
        });
    }

    /// Saves although another program changed the record in the meantime.
    pub(super) fn save_over(&mut self) {
        let Some(tree) = &self.tree else { return };
        if self.show_raw && let Some(raw) = &mut self.raw {
            if let Some(record) = tree.get(&raw.xref) {
                raw.original = RawEdit::new(record).text;
            }
            self.save_raw();
        } else if let Some(editor) = &mut self.editor {
            if let Some(record) = tree.get(&editor.xref) {
                editor.original = record.node.clone();
            }
            self.save_editor();
        }
    }

    pub(super) fn save_editor(&mut self) {
        let (Some(tree), Some(editor)) = (&mut self.tree, &self.editor) else { return };
        if tree.get(&editor.xref).is_some_and(|r| r.node != editor.original) {
            self.actions.push(changed_elsewhere());
            return;
        }
        let label = tf!("{} bearbeitet", widgets::shorten(&tree.title(&editor.xref), 60));
        match crate::edit::save_record(&self.store, tree, editor.id, editor.result(), &label) {
            Ok(changed) => {
                self.editor = None;
                self.info(if changed { t!("Gesichert.") } else { t!("Nichts geändert.") });
            }
            Err(e) => self.error(e.to_string()),
        }
    }

    pub(super) fn save_raw(&mut self) {
        let (Some(tree), Some(raw)) = (&mut self.tree, &mut self.raw) else { return };
        let eol = if tree.info.eol == Eol::None { Eol::Lf } else { tree.info.eol };
        let node = match crate::gedcom::parse_edited_record(&raw.text, eol) {
            Ok(node) => node,
            Err(e) => {
                raw.error = Some(e);
                return;
            }
        };
        let expected = tree.get(&raw.xref).map(|r| r.node.tag.clone()).unwrap_or_default();
        if node.tag != expected {
            raw.error = Some(tf!("Die Art des Datensatzes ({expected}) kann nicht geändert werden."));
            return;
        }
        if tree.get(&raw.xref).is_some_and(|r| RawEdit::new(r).text != raw.original) {
            self.actions.push(changed_elsewhere());
            return;
        }
        let new_xref = node.xref.clone();
        // Without its reference, or with another one, nobody would find the record any more.
        if new_xref != raw.xref {
            let uses = tree.backlinks(&raw.xref).len();
            let old = &raw.xref;
            raw.error = if new_xref.is_empty() {
                Some(tf!("In der ersten Zeile fehlt die Kennung @{old}@. Ohne sie ginge der Datensatz verloren."))
            } else if tree.get(&new_xref).is_some() {
                Some(tf!("Die Kennung @{new_xref}@ gehört schon einem anderen Datensatz. Hier muss @{old}@ stehen."))
            } else if uses > 0 {
                Some(tf!("Die Kennung @{old}@ muss bleiben: {uses} andere Datensätze verweisen darauf."))
            } else {
                None
            };
            if raw.error.is_some() {
                return;
            }
        }
        let label = tf!("{} als GEDCOM-Text bearbeitet", widgets::shorten(&tree.title(&raw.xref), 60));
        match crate::edit::save_record(&self.store, tree, raw.id, node, &label) {
            Ok(changed) => {
                let old = raw.xref.clone();
                self.raw = None;
                if new_xref != old {
                    // The record has a new cross reference: follow it.
                    if matches!(&self.view, super::View::Record(x) if *x == old) {
                        self.view = super::View::Record(new_xref);
                    }
                }
                self.info(if changed { t!("Gesichert.") } else { t!("Nichts geändert.") });
            }
            Err(e) => raw.error = Some(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_text_reads_back_exactly() {
        // The editor writes every keystroke into the line and reads it back for the next
        // frame, so nothing typed may get lost on the way.
        let long = "Wort ".repeat(120);
        for text in ["a ", " a", "a\n", "\n", "a\n\nb", "  ", "Zeile 1\n  eingerückt\n", long.as_str(), "ä@ö @ü", ""] {
            let mut node = Node::new(1, "NOTE", "");
            node.set_text(text, Eol::Lf);
            assert_eq!(node.text(), text, "{text:?}");
            let record = crate::gedcom::parse_record(&format!("0 @N1@ NOTE\n{}", write_record(&node)));
            assert_eq!(record.children[0].text(), text, "after writing and parsing {text:?}");
        }
    }

    #[test]
    fn blank_fields_are_dropped_but_original_empty_lines_stay() {
        let text = "0 @I1@ INDI\n1 NAME Hans /Huber/\n1 BIRT\n2 DATE 1 JAN 1900\n2 PLAC\n1 DEAT\n1 _XYZ\n";
        let record = Record::new(1, 1, crate::gedcom::parse_record(text));
        let mut editor = Editor::new(&record);
        assert!(!editor.dirty());
        assert_eq!(write_record(&editor.result()), text, "nothing typed, nothing changed");
        // A new event whose fields stay empty disappears; one with a date stays.
        let mut burial = Node::new(1, "BURI", "").with_eol(Eol::Lf);
        burial.add("DATE", "", Eol::Lf);
        burial.add("PLAC", "", Eol::Lf);
        editor.node.children.push(burial);
        let mut occupation = Node::new(1, "CHR", "").with_eol(Eol::Lf);
        occupation.add("DATE", "3 JAN 1900", Eol::Lf);
        occupation.add("PLAC", "", Eol::Lf);
        editor.node.children.push(occupation);
        assert!(editor.dirty());
        assert_eq!(write_record(&editor.result()), format!("{text}1 CHR\n2 DATE 3 JAN 1900\n"));
        // Names stay in step with their parts, and the parts with their name.
        let mut name = crate::gedcom::parse_record("1 NAME Hans /Huber/ jun.\n2 GIVN Hans\n2 SURN Huber\n");
        for (tag, text, wanted) in [("SURN", "Hube", "Hans /Hube/ jun."), ("SURN", "", "Hans // jun."), ("SURN", "Maier", "Hans /Maier/ jun."), ("GIVN", "Karl", "Karl /Maier/ jun.")] {
            let before = name_parts(&name);
            name.child_mut(tag).unwrap().set_text(text, Eol::Lf);
            sync_name_from_parts(&mut name, &before, Eol::Lf);
            assert_eq!(name.value, wanted);
        }
        // A name that says something else than its parts is left alone.
        let mut other = crate::gedcom::parse_record("1 NAME Hansi /Huber/\n2 GIVN Johann\n");
        let before = name_parts(&other);
        other.child_mut("GIVN").unwrap().set_text("Johannes", Eol::Lf);
        sync_name_from_parts(&mut other, &before, Eol::Lf);
        assert_eq!(other.value, "Hansi /Huber/");
        let mut name = crate::gedcom::parse_record("1 NAME Hans /Huber/\n2 GIVN Hans\n2 SURN Huber\n");
        let before = name.value.clone();
        name.set_text("Johann /Huber/", Eol::Lf);
        sync_name_parts(&mut name, &before, Eol::Lf);
        assert_eq!(write_record(&name), "1 NAME Johann /Huber/\n2 GIVN Johann\n2 SURN Huber\n");
    }
}
