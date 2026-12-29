//! Lists of records (sortable, filterable) and the search across the tree.

use crate::i18n::{mark, t, tf, tn, tr};
use egui::{Align, Layout, RichText, Sense};
use egui_extras::{Column, TableBuilder};

use super::{Action, App, View, widgets};
use crate::gedcom::write_record;
use crate::model::{RecordType, Tree, fold};

pub enum Key {
    Text(String),
    Num(i64),
}

pub struct Row {
    pub xref: String,
    pub cells: Vec<String>,
    pub keys: Vec<Key>,
    /// Folded text the filter looks in.
    pub hay: String,
}

/// (title, initial width); the last column takes the rest.
fn columns(rtype: RecordType) -> &'static [(&'static str, f32)] {
    match rtype {
        RecordType::Individual => &[(mark!("Name"), 250.0), (mark!("G."), 28.0), (mark!("Geburt"), 120.0), (mark!("Geburtsort"), 190.0), (mark!("Tod"), 120.0), (mark!("Sterbeort"), 190.0), (mark!("Kinder"), 56.0), (mark!("Kennung"), 70.0)],
        RecordType::Family => &[(mark!("Partner"), 230.0), (mark!("Partnerin"), 230.0), (mark!("Heirat"), 120.0), (mark!("Ort"), 220.0), (mark!("Kinder"), 56.0), (mark!("Kennung"), 70.0)],
        RecordType::Source => &[(mark!("Titel"), 420.0), (mark!("Autor"), 220.0), (mark!("Verwendet"), 80.0), (mark!("Kennung"), 70.0)],
        RecordType::Repository => &[(mark!("Name"), 380.0), (mark!("Adresse"), 300.0), (mark!("Verwendet"), 80.0), (mark!("Kennung"), 70.0)],
        RecordType::Note => &[(mark!("Text"), 640.0), (mark!("Verwendet"), 80.0), (mark!("Kennung"), 70.0)],
        RecordType::Media => &[(mark!("Titel"), 320.0), (mark!("Datei"), 320.0), (mark!("Art"), 70.0), (mark!("Verwendet"), 80.0), (mark!("Kennung"), 70.0)],
        _ => &[(mark!("Bezeichnung"), 500.0), (mark!("Verwendet"), 80.0), (mark!("Kennung"), 70.0)],
    }
}

/// What a column shows, where its title does not say it.
fn column_help(title: &str) -> &'static str {
    match title {
        "G." => t!("Geschlecht: m männlich, w weiblich, d divers, leer unbekannt.\n"),
        "Verwendet" => t!("Wie viele Datensätze darauf verweisen.\n"),
        "Kennung" => t!("Die Nummer des Datensatzes in der GEDCOM-Datei.\n"),
        "Kinder" => t!("Zahl der eingetragenen Kinder.\n"),
        _ => "",
    }
}

fn add_help(rtype: RecordType) -> &'static str {
    match rtype {
        RecordType::Individual => t!("Legt eine Person ohne Verbindung zu anderen an"),
        RecordType::Family => t!("Legt eine leere Familie an. Danach fügst du Partner und Kinder hinzu."),
        RecordType::Source => t!("Legt eine Quelle an, etwa ein Kirchenbuch oder eine Urkunde"),
        RecordType::Repository => t!("Legt einen Ort an, an dem Quellen liegen: Pfarre, Archiv, Bibliothek"),
        RecordType::Note => t!("Legt eine Notiz an, die mehrere Datensätze verwenden können"),
        RecordType::Media => t!("Legt einen Verweis auf ein Foto oder Dokument an"),
        _ => t!("Legt einen Datensatz dieser Art an"),
    }
}

/// Which rows are shown and in which order; worked out again when filter or sorting change.
fn refresh_order(order: &mut std::collections::HashMap<RecordType, (String, usize, bool, Vec<usize>)>, rtype: RecordType, rows: &[Row], state: &super::ListState, columns: usize) {
    if order.get(&rtype).is_some_and(|o| o.0 == state.filter && o.1 == state.sort && o.2 == state.descending) {
        return;
    }
    let words: Vec<String> = fold(&state.filter).split_whitespace().map(str::to_string).collect();
    let mut shown: Vec<usize> = (0..rows.len()).filter(|i| words.iter().all(|w| rows[*i].hay.contains(w.as_str()))).collect();
    let col = state.sort.min(columns - 1);
    shown.sort_by(|a, b| {
        let ordering = match (&rows[*a].keys[col], &rows[*b].keys[col]) {
            (Key::Num(x), Key::Num(y)) => x.cmp(y),
            (Key::Text(x), Key::Text(y)) => x.cmp(y),
            (Key::Num(_), Key::Text(_)) => std::cmp::Ordering::Less,
            (Key::Text(_), Key::Num(_)) => std::cmp::Ordering::Greater,
        };
        if state.descending { ordering.reverse() } else { ordering }
    });
    order.insert(rtype, (state.filter.clone(), state.sort, state.descending, shown));
}

/// Sorts "I9" before "I10".
fn xref_key(xref: &str) -> Key {
    let digits = xref.chars().rev().take_while(|c| c.is_ascii_digit()).count();
    match xref[xref.len() - digits..].parse::<i64>() {
        Ok(n) if digits > 0 && digits < 16 => Key::Num(n),
        _ => Key::Text(fold(xref)),
    }
}

fn text(value: String) -> (String, Key) {
    let key = Key::Text(fold(&value));
    (value, key)
}

fn build_rows(tree: &Tree, rtype: RecordType) -> Vec<Row> {
    let mut rows = Vec::new();
    for record in tree.of_type(rtype) {
        let xref = record.xref().to_string();
        let node = &record.node;
        let used = tree.backlinks(&xref).len() as i64;
        let mut cells: Vec<(String, Key)> = Vec::new();
        match rtype {
            RecordType::Individual => {
                let Some(p) = tree.person(&xref) else { continue };
                let name = p.names.first().cloned().unwrap_or_default();
                let shown = match (name.surname.is_empty(), name.given.is_empty()) {
                    (false, false) => format!("{}, {}", name.surname, name.given),
                    (false, true) => name.surname.clone(),
                    (true, false) => name.given.clone(),
                    (true, true) => crate::model::UNKNOWN_NAME.to_string(),
                };
                cells.push((shown, Key::Text(p.sort_key.clone())));
                let sex = match p.sex {
                    crate::model::Sex::Male => t!("m##männlich"),
                    crate::model::Sex::Female => t!("w##weiblich"),
                    crate::model::Sex::Other => t!("d##divers"),
                    crate::model::Sex::Unknown => "",
                };
                cells.push((sex.to_string(), Key::Text(sex.to_string())));
                for event in [&p.birth, &p.death] {
                    match event {
                        Some(e) => {
                            cells.push((e.date.display(), Key::Num(if e.date.is_empty() { i64::MAX } else { e.date.sort_key() as i64 })));
                            cells.push(text(e.place.clone()));
                        }
                        None => {
                            cells.push((String::new(), Key::Num(i64::MAX)));
                            cells.push(text(String::new()));
                        }
                    }
                }
                let children = tree.children(&xref).len() as i64;
                cells.push((if children > 0 { children.to_string() } else { String::new() }, Key::Num(children)));
            }
            RecordType::Family => {
                let Some(f) = tree.family(&xref) else { continue };
                for partner in [&f.husband, &f.wife] {
                    match partner {
                        Some(x) => cells.push((tree.person_name(x), Key::Text(tree.person(x).map(|p| p.sort_key.clone()).unwrap_or_default()))),
                        None => cells.push((String::new(), Key::Text("\u{10ffff}".into()))),
                    }
                }
                match &f.marriage {
                    Some(e) => {
                        cells.push((e.date.display(), Key::Num(if e.date.is_empty() { i64::MAX } else { e.date.sort_key() as i64 })));
                        cells.push(text(e.place.clone()));
                    }
                    None => {
                        cells.push((String::new(), Key::Num(i64::MAX)));
                        cells.push(text(String::new()));
                    }
                }
                cells.push((f.children.len().to_string(), Key::Num(f.children.len() as i64)));
            }
            RecordType::Source => {
                cells.push(text(tree.title(&xref)));
                cells.push(text(widgets::shorten(&node.child_text("AUTH"), 80)));
                cells.push((used.to_string(), Key::Num(used)));
            }
            RecordType::Repository => {
                cells.push(text(tree.title(&xref)));
                cells.push(text(node.child_text("ADDR").replace('\n', ", ")));
                cells.push((used.to_string(), Key::Num(used)));
            }
            RecordType::Note => {
                cells.push(text(widgets::shorten(&node.text().replace('\n', " "), 160)));
                cells.push((used.to_string(), Key::Num(used)));
            }
            RecordType::Media => {
                cells.push(text(tree.title(&xref)));
                let file = node.child_text("FILE");
                let form = node.text_at(&["FILE", "FORM"]);
                let form = if form.is_empty() { node.child_text("FORM") } else { form };
                cells.push(text(file));
                cells.push(text(form));
                cells.push((used.to_string(), Key::Num(used)));
            }
            _ => {
                cells.push(text(tree.title(&xref)));
                cells.push((used.to_string(), Key::Num(used)));
            }
        }
        cells.push((xref.clone(), xref_key(&xref)));
        let hay = fold(&cells.iter().map(|c| c.0.as_str()).collect::<Vec<_>>().join(" "));
        let (cells, keys) = cells.into_iter().unzip();
        rows.push(Row { xref, cells, keys, hay });
    }
    rows
}

impl App {
    pub(super) fn list_view(&mut self, ui: &mut egui::Ui, rtype: RecordType) {
        let Some(tree) = &self.tree else { return };
        let cols = columns(rtype);
        let state = self.lists.entry(rtype).or_default();
        let rows = self.cache.lists.entry(rtype).or_insert_with(|| build_rows(tree, rtype));
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut state.filter).hint_text(t!("Liste filtern")).desired_width(240.0)).on_hover_text(t!("Zeigt nur Zeilen, in denen alle getippten Wörter vorkommen, gleich in welcher Spalte"));
            if !state.filter.is_empty() && ui.small_button("×").on_hover_text(t!("Filter löschen")).clicked() {
                state.filter.clear();
            }
            refresh_order(&mut self.cache.order, rtype, rows, state, cols.len());
            let shown = self.cache.order[&rtype].3.len();
            ui.label(RichText::new(if shown == rows.len() { tn!(rows.len(), "1 Eintrag", "{n} Einträge", n = rows.len()) } else { tf!("{shown} von {}", rows.len()) }).weak());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(format!("+ {}", rtype.label())).on_hover_text(add_help(rtype)).clicked() {
                    self.actions.push(Action::NewRecord(rtype));
                }
            });
        });
        ui.add_space(4.0);
        if rows.is_empty() {
            ui.weak(tf!("Noch keine Einträge. Mit „+ {}“ legst du den ersten an.", rtype.label()));
            return;
        }
        if self.cache.order[&rtype].3.is_empty() {
            ui.horizontal(|ui| {
                ui.weak(tf!("Keiner der {} Einträge passt zum Filter „{}“.", rows.len(), widgets::shorten(&state.filter, 40)));
                if ui.button(t!("Filter löschen")).clicked() {
                    state.filter.clear();
                }
            });
            return;
        }
        let order = &self.cache.order[&rtype].3;
        let actions = &mut self.actions;
        ui.style_mut().interaction.selectable_labels = false;
        // In a small window names and places give way, so that no column lies outside of it.
        let widths: Vec<f32> = cols.iter().map(|c| c.1).collect();
        let gives = |w: f32| w > 120.0;
        let room = ui.available_width() - cols.len() as f32 * 10.0;
        let (soft, hard): (Vec<f32>, Vec<f32>) = widths.iter().partition(|w| gives(**w));
        let (soft, mut hard) = (soft.iter().sum::<f32>(), hard.iter().sum::<f32>());
        let tight = room < soft + hard;
        // Dates can do with a little less.
        let date = if tight { 104.0 } else { 120.0 };
        hard -= widths.iter().filter(|w| **w == 120.0).count() as f32 * (120.0 - date);
        let scale = ((room - hard) / soft).clamp(0.3, 1.0);
        let width = |w: f32| if gives(w) { w * scale } else if w == 120.0 { date } else { w };
        let step = if tight { (room / 60.0) as i32 } else { 0 };
        let mut table = TableBuilder::new(ui).id_salt(("list", rtype.tag(), step)).striped(true).resizable(true).sense(Sense::click()).cell_layout(Layout::left_to_right(Align::Center)).auto_shrink([false, false]);
        for (i, w) in widths.iter().enumerate() {
            table = table.column(if i + 1 == cols.len() { Column::remainder().at_least(*w).clip(true) } else { Column::initial(width(*w)).at_least(20.0).clip(true) });
        }
        table
            .header(24.0, |mut header| {
                for (i, (title, _)) in cols.iter().enumerate() {
                    header.col(|ui| {
                        let arrow = if state.sort == i { if state.descending { " ▼" } else { " ▲" } } else { "" };
                        if ui.add(egui::Button::new(RichText::new(format!("{}{arrow}", tr(title))).strong()).frame(false)).on_hover_text(tf!("{}Klicken sortiert danach, noch ein Klick kehrt die Reihenfolge um.", column_help(title))).clicked() {
                            if state.sort == i {
                                state.descending = !state.descending;
                            } else {
                                state.sort = i;
                                state.descending = false;
                            }
                        }
                    });
                }
            })
            .body(|body| {
                body.rows(23.0, order.len(), |mut row| {
                    let data = &rows[order[row.index()]];
                    for cell in &data.cells {
                        row.col(|ui| {
                            widgets::cell(ui, cell);
                        });
                    }
                    if row.response().clicked() {
                        actions.push(Action::Go(View::Record(data.xref.clone())));
                    }
                });
            });
    }

    pub(super) fn search_view(&mut self, ui: &mut egui::Ui) {
        let Some(tree) = &self.tree else { return };
        let query = self.search.trim().to_string();
        if query.is_empty() {
            ui.weak(t!("Tippe oben einen Suchbegriff: einen Namen, einen Ort, ein Wort aus einer Notiz oder eine Kennung wie I12."));
            return;
        }
        if self.cache.search.as_ref().is_none_or(|s| s.0 != query) {
            self.cache.search = Some((query.clone(), search(tree, &query)));
        }
        let results = &self.cache.search.as_ref().unwrap().1;
        let total: usize = results.iter().map(|r| r.1.len()).sum();
        ui.label(RichText::new(tn!(total, "{total} Treffer für „{query}“", "{total} Treffer für „{query}“")).weak());
        if total == 0 {
            ui.weak(t!("Alle Wörter müssen vorkommen. Versuche es mit weniger Wörtern oder nur dem Anfang eines Namens."));
        }
        let actions = &mut self.actions;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (rtype, hits) in results {
                if hits.is_empty() {
                    continue;
                }
                widgets::section(ui, &format!("{} ({})", rtype.plural(), hits.len()));
                for xref in hits.iter().take(MAX_HITS) {
                    if *rtype == RecordType::Individual {
                        widgets::person_line(ui, tree, xref, actions);
                    } else {
                        ui.horizontal(|ui| {
                            widgets::record_link(ui, tree, xref, actions);
                            ui.label(RichText::new(xref).weak().small());
                        });
                    }
                }
                if hits.len() > MAX_HITS {
                    ui.weak(tf!("… und {} weitere. Bitte genauer suchen.", hits.len() - MAX_HITS));
                }
            }
        });
    }
}

const MAX_HITS: usize = 200;

/// Records that contain all words of the query: persons by their names and places first,
/// everything else by its whole text.
pub fn search(tree: &Tree, query: &str) -> Vec<(RecordType, Vec<String>)> {
    let words: Vec<String> = fold(query).split_whitespace().map(str::to_string).collect();
    let mut out: Vec<(RecordType, Vec<String>)> = RecordType::MAIN.iter().map(|t| (*t, Vec::new())).collect();
    if words.is_empty() {
        return out;
    }
    for record in &tree.records {
        let Some(slot) = out.iter_mut().find(|o| o.0 == record.rtype) else { continue };
        let xref = record.xref();
        let hit = if xref.eq_ignore_ascii_case(query.trim().trim_matches('@')) {
            true
        } else {
            let hay = match record.rtype {
                RecordType::Family => fold(&format!("{} {}", tree.title(xref), write_record(&record.node))),
                _ => fold(&write_record(&record.node)),
            };
            words.iter().all(|w| hay.contains(w.as_str()))
        };
        if hit {
            slot.1.push(xref.to_string());
        }
    }
    // Persons whose name matches come before those that match only in other lines.
    if let Some(persons) = out.iter_mut().find(|o| o.0 == RecordType::Individual) {
        persons.1.sort_by_key(|x| {
            let p = tree.person(x);
            let by_name = p.is_some_and(|p| words.iter().all(|w| p.search.contains(w.as_str())));
            (!by_name, p.map(|p| p.sort_key.clone()).unwrap_or_default())
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    #[test]
    fn search_and_rows_on_the_demo_tree() {
        let store = Store::open_in_memory().unwrap();
        let id = store.import("d", "D", super::super::DEMO_GEDCOM, "").unwrap().tree_id;
        let tree = store.load(id).unwrap();
        let hits = search(&tree, "baumgartner karl");
        let persons = &hits.iter().find(|h| h.0 == RecordType::Individual).unwrap().1;
        assert_eq!(persons.first().map(String::as_str), Some("I10"));
        assert!(search(&tree, "i10").iter().any(|h| h.1 == vec!["I10".to_string()]));
        assert!(search(&tree, "dvorak").iter().any(|h| h.0 == RecordType::Individual && !h.1.is_empty()), "accents are ignored");
        let rows = build_rows(&tree, RecordType::Individual);
        assert_eq!(rows.len(), 33);
        assert!(rows.iter().all(|r| r.cells.len() == columns(RecordType::Individual).len() && r.keys.len() == r.cells.len()));
        for t in RecordType::MAIN {
            for row in build_rows(&tree, t) {
                assert_eq!(row.cells.len(), columns(t).len(), "{t:?}");
            }
        }
    }
}
