//! The trees in the database: import, export, rename, delete, settings.

use std::path::Path;

use egui::RichText;

use super::{Action, App, Dialog, View, style, widgets};

impl App {
    pub(super) fn trees_view(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button(RichText::new("GEDCOM-Datei importieren …").strong()).clicked() {
                self.actions.push(Action::ImportDialog);
            }
            if ui.button("Neuer leerer Stammbaum").clicked() {
                self.actions.push(Action::NewTree);
            }
            if ui.button("Beispielbaum laden").on_hover_text("Eine erfundene Familie zum Ausprobieren").clicked() {
                self.actions.push(Action::LoadDemo);
            }
        });
        ui.add_space(6.0);
        let current = self.tree.as_ref().map(|t| t.info.id);
        let mut rename = None;
        let mut update_chan = self.store.update_chan;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(980.0);
            if self.trees.is_empty() {
                ui.weak("Noch kein Stammbaum vorhanden.");
            }
            for info in &self.trees {
                let actions = &mut self.actions;
                widgets::card(ui, "", |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&info.title).font(style::semibold(16.0)));
                        if current == Some(info.id) {
                            ui.label(RichText::new("geöffnet").color(style::OK));
                        }
                    });
                    let records = self.store.count("record", info.id).unwrap_or(0);
                    let mut about = vec![format!("Kurzname {}", info.name), format!("{records} Datensätze"), format!("angelegt {}", info.created.get(..10).unwrap_or(&info.created))];
                    about.push(format!("Kodierung {}{}", info.encoding.name(), if info.bom { " mit BOM" } else { "" }));
                    about.push(format!("Zeilenende {}", info.eol.name()));
                    ui.label(RichText::new(about.join("  ·  ")).weak());
                    if !info.source_file.is_empty() {
                        ui.label(RichText::new(format!("Importiert aus {}", info.source_file)).small().weak());
                    }
                    ui.label(RichText::new(if info.media_dir.is_empty() { "Medienordner: nicht festgelegt (gesucht wird neben der importierten Datei)".to_string() } else { format!("Medienordner: {}", info.media_dir) }).small().weak());
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if current != Some(info.id) && ui.button("Öffnen").clicked() {
                            actions.push(Action::OpenTree(info.id));
                        }
                        if ui.button("Exportieren …").on_hover_text("Als GEDCOM-Datei in der Kodierung der importierten Datei. Was nicht geändert wurde, steht Zeichen für Zeichen wieder so in der Datei.").clicked() {
                            actions.push(Action::ExportDialog { tree: info.id, utf8: false });
                        }
                        if info.encoding != crate::encoding::Encoding::Utf8 && ui.button("Als UTF-8 exportieren …").clicked() {
                            actions.push(Action::ExportDialog { tree: info.id, utf8: true });
                        }
                        if ui.button("Umbenennen …").clicked() {
                            rename = Some(Dialog::Rename { id: info.id, name: info.name.clone(), title: info.title.clone() });
                        }
                        if ui.button("Medienordner …").clicked() {
                            actions.push(Action::MediaDirDialog(info.id));
                        }
                        if ui.button("Löschen …").clicked() {
                            actions.push(Action::Confirm {
                                title: "Stammbaum löschen?".into(),
                                text: format!("„{}“ wird mit allen {records} Datensätzen und seinem Änderungsprotokoll aus TreeCraft gelöscht. Das lässt sich nicht zurücknehmen. Die importierte GEDCOM-Datei bleibt unberührt.", info.title),
                                button: "Endgültig löschen".into(),
                                then: Box::new(Action::DeleteTree(info.id)),
                            });
                        }
                    });
                });
                ui.add_space(8.0);
            }
            ui.add_space(8.0);
            widgets::card(ui, "Einstellungen", |ui| {
                ui.checkbox(&mut update_chan, "Beim Bearbeiten das Änderungsdatum (CHAN) in den Datensatz schreiben");
                ui.label(RichText::new("So hält es auch webtrees. Ohne Haken ändert sich an einem Datensatz nur, was bearbeitet wurde.").small().weak());
            });
            ui.add_space(8.0);
            widgets::card(ui, "Über TreeCraft", |ui| {
                ui.label(format!("TreeCraft {} – Stammbäume am eigenen Rechner, mit GEDCOM-Import und -Export.", env!("CARGO_PKG_VERSION")));
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Datenbank: {}", self.store.path.display())).small().weak());
                    if ui.small_button(format!("Im {} zeigen", crate::platform::FILE_MANAGER)).clicked() {
                        if let Some(dir) = self.store.path.parent() {
                            let _ = crate::platform::open_path(dir);
                        }
                    }
                });
                ui.label(RichText::new("TreeCraft arbeitet ohne Internet. Nur die Online-Karte lädt, wenn sie eingeschaltet wird, Kartenbilder von OpenStreetMap.").small().weak());
                ui.label(RichText::new("Freie Software unter der GNU General Public License 3.0 oder später; Teile der Tabellen und Regeln stammen aus webtrees.").small().weak());
            });
            ui.add_space(16.0);
        });
        if let Some(dialog) = rename {
            self.dialog = Some(dialog);
        }
        if update_chan != self.store.update_chan {
            self.store.update_chan = update_chan;
            let _ = self.store.set_setting("update_chan", if update_chan { "1" } else { "0" });
        }
    }

    pub(super) fn import(&mut self, path: &Path) {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) => {
                self.error(format!("{} konnte nicht gelesen werden: {e}", path.display()));
                return;
            }
        };
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Stammbaum".into());
        match self.store.import(&name, &name, &bytes, &path.to_string_lossy()) {
            Ok(report) => {
                self.open_tree(report.tree_id);
                self.view = View::Home;
                self.info(format!("{} importiert: {} Datensätze, Kodierung {}. Die Datei selbst bleibt unverändert.", name, report.records.saturating_sub(1), report.encoding.name()));
            }
            Err(e) => self.error(format!("{}: {e}", path.display())),
        }
    }

    pub(super) fn export(&mut self, tree: i64, utf8: bool, path: &Path) {
        let result = self.store.export(tree, utf8).map_err(|e| e.to_string()).and_then(|exported| {
            std::fs::write(path, &exported.bytes).map_err(|e| format!("Die Datei konnte nicht geschrieben werden: {e}"))?;
            Ok(exported)
        });
        match result {
            Ok(exported) => {
                let note = exported.note.map(|n| format!(" {n}")).unwrap_or_default();
                self.info(format!("Exportiert nach {} ({} Bytes, {}).{note}", path.display(), exported.bytes.len(), exported.encoding.name()));
            }
            Err(e) => self.error(e),
        }
    }

    pub(super) fn load_demo(&mut self) {
        match self.store.import("Beispiel", "Beispiel: Familie Baumgartner", super::DEMO_GEDCOM, "") {
            Ok(report) => {
                self.import_places(super::DEMO_PLACES);
                self.open_tree(report.tree_id);
                self.view = View::Home;
                self.info("Beispielbaum geladen: eine erfundene Familie mit 33 Personen.");
            }
            Err(e) => self.error(e.to_string()),
        }
    }
}
