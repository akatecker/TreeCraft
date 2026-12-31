//! "Connect to an AI": what to paste into Claude or ChatGPT, for the program that is running.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use egui::RichText;

use super::{style, widgets};
use crate::connect::{self, Command, GUIDE, is_temporary};
use crate::i18n::{t, tf};

/// The choices in the dialog.
#[derive(Default)]
pub struct Connect {
    read_only: bool,
    only_tree: bool,
    /// The button that was used last.
    copied: Option<usize>,
    setup: Setup,
}

/// Setting up Claude Code from here.
#[derive(Default)]
enum Setup {
    #[default]
    None,
    Asked,
    Running(Receiver<Result<(), String>>),
    Done(Result<(), String>),
}

impl Connect {
    fn changed(&mut self) {
        self.copied = None;
        self.setup = Setup::None;
    }

    /// The question before Claude Code is set up, and what came of it.
    fn setup(&mut self, ui: &mut egui::Ui, command: &Command, claude: Option<PathBuf>) {
        if let Setup::Running(rx) = &self.setup {
            match rx.try_recv() {
                Ok(result) => self.setup = Setup::Done(result),
                Err(TryRecvError::Disconnected) => self.setup = Setup::Done(Err(t!("Claude Code antwortet nicht.").into())),
                Err(TryRecvError::Empty) => {}
            }
        }
        match &self.setup {
            Setup::None => return,
            Setup::Asked => {
                let mut answer = None;
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(t!("TreeCraft in Claude Code einrichten?")).strong());
                    ui.label(t!("Das ändert die Einstellungen von Claude Code, für alle Ordner. Ein vorhandener Eintrag „treecraft“ wird ersetzt. Was Claude im Stammbaum liest, geht an Anthropic."));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new(t!("Einrichten")).strong()).on_hover_text(command.claude_code()).clicked() {
                            answer = Some(true);
                        }
                        if ui.button(t!("Abbrechen")).clicked() {
                            answer = Some(false);
                        }
                    });
                });
                match answer {
                    Some(true) => self.start(ui.ctx(), command, claude),
                    Some(false) => self.setup = Setup::None,
                    None => {}
                }
            }
            Setup::Running(_) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(t!("Wird eingerichtet …"));
                });
            }
            Setup::Done(Ok(())) => {
                ui.label(RichText::new(t!("Eingerichtet. Beginne in Claude Code eine neue Sitzung.")).color(style::OK));
            }
            Setup::Done(Err(e)) => {
                ui.label(RichText::new(e).color(style::WARNING));
            }
        }
        ui.add_space(8.0);
    }

    fn start(&mut self, ctx: &egui::Context, command: &Command, claude: Option<PathBuf>) {
        let (tx, rx) = channel();
        self.setup = Setup::Running(rx);
        let (ctx, lang, command) = (ctx.clone(), crate::i18n::lang(), command.clone());
        std::thread::spawn(move || {
            crate::i18n::set_lang_here(Some(lang));
            let result = match claude.or_else(connect::find_claude) {
                Some(claude) => command.set_up(&claude),
                None => Err(t!("Claude Code wurde auf diesem Rechner nicht gefunden. Ist es installiert, „Befehl kopieren“ und im Terminal einfügen.").into()),
            };
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
}

/// `program` is the running program, `tree` name and title of the open tree, `claude` the
/// program of Claude Code if it is not to be searched for. `false` closes.
pub(super) fn dialog(ui: &mut egui::Ui, state: &mut Connect, program: PathBuf, claude: Option<PathBuf>, tree: Option<(&str, &str)>, data: Option<&std::path::Path>) -> bool {
    ui.set_width(460.0);
    ui.label(RichText::new(t!("Mit KI verbinden")).font(style::semibold(16.0)));
    ui.add_space(6.0);
    let lasting = !is_temporary(&program);
    if !lasting {
        ui.label(RichText::new(t!("Zuerst TreeCraft in den Ordner „Programme“ ziehen und von dort starten.")).color(style::WARNING));
        ui.add_space(4.0);
    }
    if ui.checkbox(&mut state.read_only, t!("Nur lesen")).on_hover_text(t!("Die KI darf nachsehen, aber nichts ändern. Ohne Haken lässt sich jede ihrer Änderungen rückgängig machen.")).changed() {
        state.changed();
    }
    if let Some((_, title)) = tree {
        if ui.checkbox(&mut state.only_tree, tf!("Nur der Stammbaum „{title}“")).on_hover_text(t!("Die anderen Stammbäume sieht die KI dann nicht.")).changed() {
            state.changed();
        }
    }
    ui.add_space(8.0);
    let command = Command::new(program, state.read_only, tree.filter(|_| state.only_tree).map(|t| t.0), data);
    let rows = [
        ("", t!("Befehl kopieren"), command.claude_code(), t!("Im Terminal einfügen und mit der Eingabetaste bestätigen. Danach in Claude Code eine neue Sitzung beginnen.")),
        ("Claude Desktop", t!("Eintrag kopieren"), command.json(), t!("In Claude: Einstellungen → Entwickler → Konfiguration bearbeiten. In die Datei einfügen, sichern und Claude neu starten. Stehen dort schon andere Einträge, gehört „treecraft“ zu ihnen unter „mcpServers“.")),
        ("ChatGPT", t!("Programm kopieren"), command.program_text(), t!("In ChatGPT: Einstellungen → „MCP servers“ → „Add server“, Name treecraft, Art STDIO. Das hier ist der Befehl; danach die Argumente kopieren. Andere KI-Programme brauchen dieselben Angaben.")),
        ("", t!("Argumente kopieren"), command.args_text(), t!("Gehört in das Feld für die Argumente.")),
    ];
    egui::Grid::new("connect").num_columns(3).spacing([14.0, 8.0]).show(ui, |ui| {
        ui.label(RichText::new("Claude Code").strong());
        let help = t!("Trägt TreeCraft nach einer Rückfrage in die Einstellungen von Claude Code ein. Danach dort eine neue Sitzung beginnen.");
        let idle = lasting && !matches!(state.setup, Setup::Running(_));
        if ui.add_enabled(idle, egui::Button::new(t!("In Claude Code einrichten"))).on_hover_text(help).clicked() {
            state.setup = Setup::Asked;
        }
        widgets::help(ui, help);
        ui.end_row();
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
    ui.add_space(8.0);
    state.setup(ui, &command, claude);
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
