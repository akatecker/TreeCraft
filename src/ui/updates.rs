//! New versions of the program: the notice, the question, the exchange.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};

use egui::RichText;

use super::{Action, App, Dialog, style};
use crate::i18n::{t, tf};
use crate::update::{self, Release};

/// Switches the search at the start off ("0").
const SETTING: &str = "updates";
/// Another address to ask (tests).
const SERVER_SETTING: &str = "update_server";

#[derive(Default)]
pub struct UpdateState {
    /// The search that runs, and whether the user asked for it.
    checking: Option<(Receiver<Result<Option<Release>, String>>, bool)>,
    found: Option<Release>,
    /// The exchange that runs, the bytes loaded, and the program to start afterwards.
    installing: Option<(Receiver<Result<(), String>>, Arc<AtomicU64>, PathBuf)>,
    /// This program is started when the window has closed.
    restart: Option<PathBuf>,
}

impl App {
    pub(super) fn updates_wanted(&self) -> bool {
        self.store.setting(SETTING).as_deref() != Some("0")
    }

    pub(super) fn want_updates(&mut self, on: bool) {
        if let Err(e) = self.store.set_setting(SETTING, if on { "1" } else { "0" }) {
            self.error(e.to_string());
        }
    }

    /// At the start of the finished program. One built by hand asks nobody.
    pub(super) fn first_update_check(&mut self, ctx: &egui::Context) {
        if let Some(program) = update::installed() {
            update::clean_up(&program);
            if self.updates_wanted() {
                self.check_for_update(ctx, false);
            }
        }
    }

    pub(super) fn check_for_update(&mut self, ctx: &egui::Context, asked: bool) {
        if self.update.checking.is_some() {
            return;
        }
        let (tx, rx) = channel();
        self.update.checking = Some((rx, asked));
        let server = self.store.setting(SERVER_SETTING).unwrap_or_else(|| update::SERVER.into());
        let (ctx, lang) = (ctx.clone(), crate::i18n::lang());
        std::thread::spawn(move || {
            crate::i18n::set_lang_here(Some(lang));
            let _ = tx.send(update::check(&server));
            ctx.request_repaint();
        });
    }

    /// A new version is there (also for tests).
    pub fn update_found(&mut self, release: Release) {
        self.update.found = Some(release);
    }

    pub(super) fn poll_update(&mut self) {
        if let Some((rx, asked)) = &self.update.checking {
            let asked = *asked;
            if let Ok(result) = rx.try_recv() {
                self.update.checking = None;
                match result {
                    Ok(Some(release)) => {
                        self.update.found = Some(release);
                        if asked {
                            self.actions.push(Action::ShowUpdate);
                        }
                    }
                    Ok(None) if asked => self.info(tf!("TreeCraft {} ist die neueste Version.", env!("CARGO_PKG_VERSION"))),
                    // Without a network the program works as ever; nobody has to know.
                    Err(e) if asked => self.error(e),
                    _ => {}
                }
            }
        }
        if let Some((rx, _, program)) = &self.update.installing {
            let program = program.clone();
            if let Ok(result) = rx.try_recv() {
                self.update.installing = None;
                let version = self.update.found.as_ref().map(|r| r.version.clone()).unwrap_or_default();
                match result {
                    Err(e) => self.error(e),
                    Ok(()) => {
                        self.update.found = None;
                        if self.has_unsaved() || self.half_entered().is_some() || self.dialog.is_some() {
                            self.info(tf!("TreeCraft {version} ist installiert und läuft ab dem nächsten Start."));
                        } else {
                            self.update.restart = Some(program);
                            self.actions.push(Action::Quit);
                        }
                    }
                }
            }
        }
    }

    pub(super) fn install_update(&mut self, ctx: &egui::Context) {
        let Some(release) = self.update.found.clone().filter(|_| self.update.installing.is_none()) else { return };
        let Some(program) = update::installed() else {
            self.error(t!("Dieses TreeCraft wurde selbst gebaut und lässt sich nur dort erneuern, wo es herkommt."));
            return;
        };
        let (tx, rx) = channel();
        let loaded = Arc::new(AtomicU64::new(0));
        self.update.installing = Some((rx, loaded.clone(), program.clone()));
        let (ctx, lang) = (ctx.clone(), crate::i18n::lang());
        std::thread::spawn(move || {
            crate::i18n::set_lang_here(Some(lang));
            let _ = tx.send(update::install(&release, &program, &loaded));
            ctx.request_repaint();
        });
    }

    /// The last thing the window does.
    pub(super) fn restart_if_updated(&mut self) {
        if let Some(program) = self.update.restart.take() {
            let _ = update::start(&program);
        }
    }

    /// The notice at the top of the sidebar; nothing if there is no new version.
    pub(super) fn update_notice(&mut self, ui: &mut egui::Ui) {
        let Some(release) = &self.update.found else { return };
        if let Some((_, loaded, _)) = &self.update.installing {
            let part = loaded.load(Ordering::Relaxed) as f32 / release.size.max(1) as f32;
            let bar = egui::ProgressBar::new(part.min(1.0)).desired_width(ui.available_width() - 8.0).text(tf!("{} wird geladen", release.version));
            ui.add(bar).on_hover_text(t!("Danach startet TreeCraft neu."));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        } else {
            let button = egui::Button::new(RichText::new(tf!("Update auf {}", release.version)).color(egui::Color32::WHITE)).fill(style::OK);
            if ui.add(button).on_hover_text(t!("Es gibt eine neue Version. Ein Klick zeigt, was neu ist.")).clicked() {
                self.actions.push(Action::ShowUpdate);
            }
        }
        ui.add_space(4.0);
    }

    pub(super) fn show_update(&mut self) {
        if let Some(release) = self.update.found.clone().filter(|_| self.dialog.is_none()) {
            self.dialog = Some(Dialog::Update(release));
        }
    }

    /// The settings and the button in the view of the trees.
    pub(super) fn update_settings(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let mut on = self.updates_wanted();
            if ui.checkbox(&mut on, t!("Beim Start nach einer neuen Version suchen")).on_hover_text(t!("Fragt bei GitHub nach der neuesten Version. Gesendet wird nichts aus deinen Stammbäumen. Installiert wird erst, wenn du es sagst.")).changed() {
                self.want_updates(on);
            }
            let button = egui::Button::new(t!("Jetzt suchen")).small();
            if ui.add_enabled(self.update.checking.is_none(), button).on_hover_text(t!("Fragt bei GitHub nach der neuesten Version")).clicked() {
                self.check_for_update(ui.ctx(), true);
            }
        });
    }
}

/// What is new, and whether to install it. `false` closes the dialog.
pub(super) fn dialog(ui: &mut egui::Ui, release: &Release, actions: &mut Vec<Action>) -> bool {
    let mut keep = true;
    ui.set_width(520.0);
    ui.label(RichText::new(tf!("TreeCraft {} ist da", release.version)).font(style::semibold(16.0)));
    ui.label(RichText::new(tf!("Du hast {}.", env!("CARGO_PKG_VERSION"))).weak());
    ui.add_space(6.0);
    egui::ScrollArea::vertical().max_height(320.0).auto_shrink([false, true]).show(ui, |ui| ui.label(&release.notes));
    ui.add_space(10.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.button(RichText::new(t!("Installieren und neu starten")).strong()).on_hover_text(t!("Lädt die neue Version, tauscht das Programm aus und startet es neu. Deine Stammbäume bleiben, wie sie sind.")).clicked() {
            actions.push(Action::InstallUpdate);
            keep = false;
        }
        if ui.button(t!("Später")).on_hover_text(t!("Der Hinweis bleibt in der Leiste links.")).clicked() {
            keep = false;
        }
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.hyperlink_to(t!("Auf GitHub ansehen"), update::PAGE);
        });
    });
    keep
}
