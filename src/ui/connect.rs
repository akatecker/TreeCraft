//! "Connect to an AI": what to paste into Claude or ChatGPT, for the program that is running.

use egui::RichText;

use super::{style, widgets};
use crate::connect::{Command, GUIDE, is_temporary};
use crate::i18n::{t, tf};

/// The choices in the dialog.
#[derive(Default)]
pub struct Connect {
    read_only: bool,
    only_tree: bool,
    /// The button that was used last.
    copied: Option<usize>,
}

/// `program` is the running program, `tree` name and title of the open tree. `false` closes.
pub(super) fn dialog(ui: &mut egui::Ui, state: &mut Connect, program: std::path::PathBuf, tree: Option<(&str, &str)>, data: Option<&std::path::Path>) -> bool {
    ui.set_width(460.0);
    ui.label(RichText::new(t!("Mit KI verbinden")).font(style::semibold(16.0)));
    ui.add_space(6.0);
    let lasting = !is_temporary(&program);
    if !lasting {
        ui.label(RichText::new(t!("Zuerst TreeCraft in den Ordner „Programme“ ziehen und von dort starten.")).color(style::WARNING));
        ui.add_space(4.0);
    }
    if ui.checkbox(&mut state.read_only, t!("Nur lesen")).on_hover_text(t!("Die KI darf nachsehen, aber nichts ändern. Ohne Haken lässt sich jede ihrer Änderungen rückgängig machen.")).changed() {
        state.copied = None;
    }
    if let Some((_, title)) = tree {
        if ui.checkbox(&mut state.only_tree, tf!("Nur der Stammbaum „{title}“")).on_hover_text(t!("Die anderen Stammbäume sieht die KI dann nicht.")).changed() {
            state.copied = None;
        }
    }
    ui.add_space(8.0);
    let command = Command::new(program, state.read_only, tree.filter(|_| state.only_tree).map(|t| t.0), data);
    let rows = [
        ("Claude Code", t!("Befehl kopieren"), command.claude_code(), t!("Im Terminal einfügen und mit der Eingabetaste bestätigen. Danach in Claude Code eine neue Sitzung beginnen.")),
        ("Claude Desktop", t!("Eintrag kopieren"), command.json(), t!("In Claude: Einstellungen → Entwickler → Konfiguration bearbeiten. In die Datei einfügen, sichern und Claude neu starten. Stehen dort schon andere Einträge, gehört „treecraft“ zu ihnen unter „mcpServers“.")),
        ("ChatGPT", t!("Programm kopieren"), command.program_text(), t!("In ChatGPT: Einstellungen → „MCP servers“ → „Add server“, Name treecraft, Art STDIO. Das hier ist der Befehl; danach die Argumente kopieren. Andere KI-Programme brauchen dieselben Angaben.")),
        ("", t!("Argumente kopieren"), command.args_text(), t!("Gehört in das Feld für die Argumente.")),
    ];
    egui::Grid::new("connect").num_columns(3).spacing([14.0, 8.0]).show(ui, |ui| {
        for (i, (name, button, text, help)) in rows.into_iter().enumerate() {
            ui.label(RichText::new(name).strong());
            if ui.add_enabled(lasting, egui::Button::new(button)).on_hover_text(format!("{help}\n\n{text}")).clicked() {
                ui.ctx().copy_text(text);
                state.copied = Some(i);
            }
            ui.horizontal(|ui| {
                widgets::help(ui, help);
                if state.copied == Some(i) {
                    ui.label(RichText::new(t!("Kopiert")).color(style::OK));
                }
            });
            ui.end_row();
        }
    });
    ui.add_space(10.0);
    let mut keep = true;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.button(t!("Schließen")).clicked() {
            keep = false;
        }
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.hyperlink_to(t!("Anleitung"), GUIDE).on_hover_text(t!("Ahnenforschung mit KI: Einrichten, bewährte Aufträge und Arbeitsweise (auf Deutsch, öffnet den Browser)"));
        });
    });
    keep
}
