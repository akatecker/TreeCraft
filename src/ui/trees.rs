//! The trees in the database: import, export, rename, delete, settings.

use crate::i18n::{tn, t, tf};
use std::path::Path;

use egui::RichText;

use super::{Action, App, Dialog, View, style, widgets};

/// The file name offered for an export: with the day, so that the imported file is not
/// overwritten by accident.
pub(super) fn export_name(name: &str) -> String {
    let (_, (year, month, day)) = crate::date::today();
    let name: String = name.chars().map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() { '_' } else { c }).collect();
    format!("{name} {year}-{month:02}-{day:02}.ged")
}

/// Writes a file in one piece: an older file of that name stays as it is until the new
/// one is complete.
pub(super) fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let failed = |e: std::io::Error| tf!("{} konnte nicht geschrieben werden: {e}", path.display());
    // A link stays a link: the file it points to is replaced.
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let part = target.with_file_name(format!(".{}.{}.teil", target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), std::process::id()));
    if let Err(e) = std::fs::write(&part, bytes) {
        let _ = std::fs::remove_file(&part);
        // Some folders allow writing a file but not adding one.
        return if e.kind() == std::io::ErrorKind::PermissionDenied && target.is_file() { std::fs::write(&target, bytes).map_err(failed) } else { Err(failed(e)) };
    }
    std::fs::rename(&part, &target).map_err(|e| {
        let _ = std::fs::remove_file(&part);
        failed(e)
    })
}

impl App {
    /// The title, with a number behind it if another tree is called that already.
    pub(super) fn free_title(&self, title: &str) -> String {
        let taken = |t: &str| self.trees.iter().any(|i| i.title == t);
        if !taken(title) {
            return title.to_string();
        }
        (2..).map(|n| format!("{title} {n}")).find(|t| !taken(t)).unwrap_or_default()
    }

    pub(super) fn trees_view(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button(RichText::new(t!("GEDCOM-Datei importieren …")).strong()).on_hover_text(t!("Liest einen Stammbaum aus einem anderen Programm oder von webtrees ein. Die Datei selbst wird nicht verändert.")).clicked() {
                self.actions.push(Action::ImportDialog);
            }
            if ui.button(t!("Neuer leerer Stammbaum")).on_hover_text(t!("Beginnt einen zweiten Stammbaum. Die vorhandenen bleiben, wie sie sind.")).clicked() {
                self.actions.push(Action::NewTree);
            }
            if ui.button(t!("Beispielbaum laden")).on_hover_text(t!("Eine erfundene Familie zum Ausprobieren")).clicked() {
                self.actions.push(Action::LoadDemo);
            }
        });
        ui.add_space(6.0);
        let current = self.tree.as_ref().map(|t| t.info.id);
        let mut rename = None;
        let mut update_chan = self.store.update_chan;
        let exports_places = self.store.exports_places();
        let mut export_places = exports_places;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(980.0));
            if self.trees.is_empty() {
                ui.weak(t!("Noch kein Stammbaum vorhanden. Importiere eine GEDCOM-Datei, lade den Beispielbaum oder beginne einen leeren."));
            }
            for info in &self.trees {
                let actions = &mut self.actions;
                widgets::card(ui, "", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&info.title).font(style::semibold(16.0)));
                        if current == Some(info.id) {
                            ui.label(RichText::new(t!("geöffnet")).color(style::OK));
                        }
                    });
                    // Without the head and the end of the file, as in the status bar.
                    let records = self.store.count("record", info.id).unwrap_or(0).saturating_sub(2);
                    let about = [tf!("Kurzname {}", info.name), tn!(records, "1 Datensatz", "{records} Datensätze"), tf!("angelegt {}", info.created.get(..10).unwrap_or(&info.created))];
                    let format = tf!("Kodierung {}{}, Zeilenende {}. So wird die Datei auch wieder geschrieben.", info.encoding.name(), if info.bom { t!(" mit BOM") } else { "" }, info.eol.name());
                    ui.label(RichText::new(about.join("  ·  ")).weak()).on_hover_text(format);
                    if !info.source_file.is_empty() {
                        widgets::cell(ui, RichText::new(tf!("Importiert aus {}", info.source_file)).small().weak());
                    }
                    if info.media_dir.is_empty() {
                        ui.label(RichText::new(t!("Medienordner: nicht festgelegt")).small().weak()).on_hover_text(t!("Bilder und Dokumente werden neben der importierten Datei gesucht."));
                    } else {
                        widgets::cell(ui, RichText::new(tf!("Medienordner: {}", info.media_dir)).small().weak());
                    }
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if current != Some(info.id) && ui.button(t!("Öffnen")).on_hover_text(t!("Mit diesem Stammbaum arbeiten")).clicked() {
                            actions.push(Action::OpenTree(info.id));
                        }
                        if ui.button(t!("Exportieren …")).on_hover_text(t!("Als GEDCOM-Datei in der Kodierung der importierten Datei. Was nicht geändert wurde, steht Zeichen für Zeichen wieder so in der Datei. Dazu kommen die Koordinaten aus der Ortsliste, wenn das in den Einstellungen unten eingeschaltet ist.")).clicked() {
                            actions.push(Action::ExportDialog { tree: info.id, utf8: false });
                        }
                        if info.encoding != crate::encoding::Encoding::Utf8 && ui.button(t!("Als UTF-8 exportieren …")).on_hover_text(t!("Für Programme, die mit der alten Kodierung nicht zurechtkommen. Der Inhalt ist derselbe.")).clicked() {
                            actions.push(Action::ExportDialog { tree: info.id, utf8: true });
                        }
                        if ui.button(t!("Umbenennen …")).on_hover_text(t!("Ändert den Titel und den Kurznamen, nicht die Daten")).clicked() {
                            rename = Some(Dialog::Rename { id: info.id, name: info.name.clone(), title: info.title.clone() });
                        }
                        if ui.button(t!("Medienordner …")).on_hover_text(t!("Wählt den Ordner, in dem die Fotos und Dokumente dieses Stammbaums liegen")).clicked() {
                            actions.push(Action::MediaDirDialog(info.id));
                        }
                        if ui.button(t!("Löschen …")).on_hover_text(t!("Entfernt den ganzen Stammbaum aus TreeCraft, nach einer Rückfrage")).clicked() {
                            actions.push(Action::Confirm {
                                title: t!("Stammbaum löschen?").into(),
                                text: tf!("„{}“ wird mit allen {records} Datensätzen und seinem Änderungsprotokoll aus TreeCraft gelöscht. Das lässt sich nicht zurücknehmen.\n\nWenn du ihn vielleicht noch brauchst, exportiere ihn vorher: Was du seit dem Import geändert hast, steht nur hier. Die importierte GEDCOM-Datei bleibt unberührt.", info.title),
                                button: t!("Endgültig löschen").into(),
                                then: Box::new(Action::DeleteTree(info.id)),
                            });
                        }
                    });
                });
                ui.add_space(8.0);
            }
            ui.add_space(8.0);
            widgets::card(ui, t!("Einstellungen"), |ui| {
                ui.horizontal(|ui| {
                    ui.label(t!("Sprache"));
                    self.language_box(ui);
                });
                self.update_settings(ui);
                ui.checkbox(&mut update_chan, t!("Beim Bearbeiten das Änderungsdatum in den Datensatz schreiben")).on_hover_text(t!("Trägt in jeden geänderten Datensatz ein, wann er zuletzt geändert wurde (GEDCOM-Zeile CHAN), wie es auch webtrees tut. Ohne Haken ändert sich nur, was du bearbeitest."));
                ui.checkbox(&mut export_places, t!("Beim Exportieren die Koordinaten der Orte mitschreiben")).on_hover_text(t!("Schreibt zu jeder Ortsangabe die Koordinaten aus der Ortsliste in die GEDCOM-Datei (MAP, LATI, LONG). Koordinaten, die schon in der Datei stehen, bleiben. Orte, deren Lage nur ungefähr bekannt ist, bekommen keine. Der Stammbaum in TreeCraft ändert sich dadurch nicht."));
            });
            ui.add_space(8.0);
            widgets::card(ui, t!("Über TreeCraft"), |ui| {
                ui.label(tf!("TreeCraft {} – Stammbäume am eigenen Rechner, mit GEDCOM-Import und -Export.", env!("CARGO_PKG_VERSION")));
                ui.horizontal(|ui| {
                    if ui.small_button(tf!("Im {} zeigen", crate::platform::FILE_MANAGER)).on_hover_text(t!("Öffnet den Ordner mit der Datenbank, etwa um sie zu sichern. In ihr stehen alle Stammbäume.")).clicked() {
                        if let Some(dir) = self.store.path.parent() {
                            let _ = crate::platform::open_path(dir);
                        }
                    }
                    widgets::cell(ui, RichText::new(tf!("Datenbank: {}", self.store.path.display())).small().weak());
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t!("TreeCraft arbeitet ohne Internet.")).small().weak());
                    let asked = t!("Ausnahmen, die du selbst einschaltest: Die Online-Karte lädt Kartenbilder von OpenStreetMap, und die Koordinatensuche schickt nach einer Rückfrage die Namen von Orten an einen Suchdienst.");
                    widgets::help(ui, &format!("{asked}\n\n{}", t!("Außerdem fragt TreeCraft beim Start bei GitHub nach einer neuen Version. Das lässt sich in den Einstellungen abschalten.")));
                });
                ui.label(RichText::new(t!("Freie Software unter der GNU General Public License 3.0 oder später; Teile der Tabellen und Regeln stammen aus webtrees.")).small().weak());
            });
            ui.add_space(16.0);
        });
        if let Some(dialog) = rename {
            self.dialog = Some(dialog);
        }
        if export_places != exports_places {
            if let Err(e) = self.store.set_setting("export_places", if export_places { "1" } else { "0" }) {
                self.error(e.to_string());
            }
        }
        if update_chan != self.store.update_chan {
            self.store.update_chan = update_chan;
            let _ = self.store.set_setting("update_chan", if update_chan { "1" } else { "0" });
        }
    }

    /// Reads a file as a new tree. A file that is here already is asked about first.
    pub(super) fn import(&mut self, path: &Path, again: bool) {
        if let Some(info) = self.trees.iter().find(|t| !t.source_file.is_empty() && Path::new(&t.source_file) == path).filter(|_| !again) {
            let day = info.created.get(..10).unwrap_or(&info.created);
            self.dialog = Some(Dialog::Confirm {
                title: t!("Datei noch einmal importieren?").into(),
                text: tf!("Diese Datei wurde schon importiert: „{}“ vom {day}.\n\nEin zweiter Import ergibt einen zweiten Stammbaum, der von dem ersten nichts weiß: Was du dort geändert hast, fehlt darin.", info.title),
                button: t!("Noch einmal importieren").into(),
                then: Some(Box::new(Action::ImportAgain(path.to_path_buf()))),
            });
            return;
        }
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) => {
                self.error(tf!("{} konnte nicht gelesen werden: {e}", path.display()));
                return;
            }
        };
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| t!("Stammbaum").into());
        match self.store.import(&name, &self.free_title(&name), &bytes, &path.to_string_lossy()) {
            Ok(report) => {
                self.open_tree(report.tree_id);
                self.view = View::Home;
                self.info(tf!("{} importiert: {} Datensätze, Kodierung {}. Die Datei selbst bleibt unverändert.{}", name, report.records.saturating_sub(2), report.encoding.name(), report.note.as_ref().map(|n| format!(" {n}")).unwrap_or_default()));
            }
            Err(e) => self.error(format!("{}: {e}", path.display())),
        }
    }

    pub(super) fn export(&mut self, tree: i64, utf8: bool, path: &Path) {
        let result = self.store.export_with_places(tree, utf8).map_err(|e| e.to_string()).and_then(|exported| {
            write_file(path, &exported.bytes)?;
            Ok(exported)
        });
        match result {
            Ok(exported) => {
                let note = exported.note.map(|n| format!(" {n}")).unwrap_or_default();
                let coords = match exported.coords {
                    0 => String::new(),
                    n => tn!(n, " Mit Koordinaten bei 1 Ortsangabe.", " Mit Koordinaten bei {n} Ortsangaben."),
                };
                self.info(tf!("Exportiert nach {} ({} Bytes, {}).{coords}{note}", path.display(), exported.bytes.len(), exported.encoding.name()));
            }
            Err(e) => self.error(e),
        }
    }

    pub(super) fn load_demo(&mut self) {
        match self.store.import(t!("Beispiel"), &self.free_title(t!("Beispiel: Familie Baumgartner")), super::DEMO_GEDCOM, "") {
            Ok(report) => {
                // Coordinates that are here already are better than those of the example.
                let _ = self.add_places(super::DEMO_PLACES);
                self.open_tree(report.tree_id);
                self.view = View::Home;
                self.info(t!("Beispielbaum geladen: eine erfundene Familie mit 33 Personen."));
            }
            Err(e) => self.error(e.to_string()),
        }
    }
}
