//! Test automation without screen-recording permission.
//!
//! `TREECRAFT_SCRIPT="go:persons;wait:5;shot:personen;quit"` runs steps in order:
//! - `wait:N`        wait N × 100 ms
//! - `go:VIEW`       show a view: home, trees, persons, families, sources, repos, notes, media,
//!                   places, map, stats, calendar, checks, duplicates, changes,
//!                   work:XREF (the workspace around a person), record:XREF (its page),
//!                   ancestors:XREF, descendants:XREF, fan:XREF, relation:A:B,
//!                   search:TEXT,
//!                   compact:XREF, timefan:XREF, geomap:XREF, geomap-all:, lebenswelt:XREF,
//!                   engraving:XREF, oldmap:XREF (the reports);
//!                   print: (the print dialog for the chart or report that is shown)
//!                   settings before a view: year:1880 and play: (GeoMap), age:30 and
//!                   lwyear:1900 (Lebenswelt)
//! - `tree:NAME`     open the tree with this name
//! - `key:[mods+]K`  press a key (mods: cmd, shift, alt, ctrl; K = egui key name)
//! - `text:abc`      type text (`\s` = space)
//! - `click:x,y` / `rclick:x,y` / `dclick:x,y`  mouse clicks in points
//! - `scroll:x,y,dy` mouse wheel at x,y (dy lines, positive = up)
//! - `shot:name`     save a screenshot to `$TREECRAFT_SHOT_DIR/name.png`
//! - `quit`
//!
//! `TREECRAFT_DATA=/some/folder` keeps the database there instead of the user's data folder,
//! so a test run never touches real trees.

use egui::{Event, Key, Modifiers, PointerButton, pos2};

pub enum Step {
    Wait(u32),
    Key(Modifiers, Key),
    Text(String),
    Click(PointerButton, f32, f32, bool),
    Scroll(f32, f32, f32),
    Shot(String),
    Go(String),
    Tree(String),
    Quit,
}

/// What the app has to do for the script.
pub enum Request {
    Go(String),
    Tree(String),
    Shot(std::path::PathBuf),
    Quit,
}

pub struct Script {
    steps: std::collections::VecDeque<Step>,
    next_at: f64,
    shot_dir: std::path::PathBuf,
    pending_release: Option<(PointerButton, egui::Pos2)>,
    release_key: Option<(Key, Modifiers)>,
}

impl Script {
    pub fn from_env() -> Option<Script> {
        let text = std::env::var("TREECRAFT_SCRIPT").ok()?;
        let steps = text.split(';').filter(|s| !s.trim().is_empty()).filter_map(parse).collect();
        let shot_dir = std::env::var("TREECRAFT_SHOT_DIR").map(Into::into).unwrap_or_else(|_| std::env::temp_dir());
        Some(Script { steps, next_at: 1.0, shot_dir, pending_release: None, release_key: None })
    }

    /// Runs due steps, injecting input into the next frame. Call from `raw_input_hook`.
    pub fn tick(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) -> Option<Request> {
        let now = raw.time.unwrap_or(0.0);
        if let Some((key, modifiers)) = self.release_key.take() {
            raw.events.push(Event::Key { key, physical_key: Some(key), pressed: false, repeat: false, modifiers });
            raw.events.push(Event::ModifiersChanged(Modifiers::NONE));
        }
        if let Some((button, pos)) = self.pending_release.take() {
            raw.events.push(Event::PointerButton { pos, button, pressed: false, modifiers: Modifiers::NONE });
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
        if now < self.next_at {
            return None;
        }
        let step = self.steps.pop_front()?;
        self.next_at = now + 0.25;
        match step {
            Step::Wait(n) => self.next_at = now + n as f64 * 0.1,
            Step::Key(modifiers, key) => {
                raw.events.push(Event::ModifiersChanged(modifiers));
                raw.events.push(Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers });
                self.release_key = Some((key, modifiers));
            }
            Step::Text(t) => raw.events.push(Event::Text(t)),
            Step::Click(button, x, y, double) => {
                let pos = pos2(x, y);
                raw.events.push(Event::PointerMoved(pos));
                raw.events.push(Event::PointerButton { pos, button, pressed: true, modifiers: Modifiers::NONE });
                if double {
                    raw.events.push(Event::PointerButton { pos, button, pressed: false, modifiers: Modifiers::NONE });
                    raw.events.push(Event::PointerButton { pos, button, pressed: true, modifiers: Modifiers::NONE });
                }
                self.pending_release = Some((button, pos));
            }
            Step::Scroll(x, y, dy) => {
                raw.events.push(Event::PointerMoved(pos2(x, y)));
                raw.events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, dy), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
            }
            Step::Shot(name) => {
                self.next_at = now + 0.5;
                return Some(Request::Shot(self.shot_dir.join(format!("{name}.png"))));
            }
            Step::Go(view) => return Some(Request::Go(view)),
            Step::Tree(name) => return Some(Request::Tree(name)),
            Step::Quit => return Some(Request::Quit),
        }
        None
    }
}

fn parse(s: &str) -> Option<Step> {
    let (cmd, arg) = s.trim().split_once(':').unwrap_or((s.trim(), ""));
    let xy = |a: &str| {
        let (x, y) = a.split_once(',')?;
        Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
    };
    Some(match cmd {
        "wait" => Step::Wait(arg.parse().unwrap_or(5)),
        "key" => {
            let mut m = Modifiers::NONE;
            let mut key = None;
            for part in arg.split('+') {
                match part {
                    "cmd" => m = m | Modifiers::COMMAND,
                    "shift" => m = m | Modifiers::SHIFT,
                    "alt" => m = m | Modifiers::ALT,
                    "ctrl" => m = m | Modifiers::CTRL,
                    k => key = Key::from_name(k),
                }
            }
            if m.command {
                if cfg!(target_os = "macos") {
                    m.mac_cmd = true;
                } else {
                    m.ctrl = true;
                }
            }
            Step::Key(m, key?)
        }
        "text" => Step::Text(arg.replace("\\s", " ")),
        "click" => xy(arg).map(|(x, y)| Step::Click(PointerButton::Primary, x, y, false))?,
        "dclick" => xy(arg).map(|(x, y)| Step::Click(PointerButton::Primary, x, y, true))?,
        "rclick" => xy(arg).map(|(x, y)| Step::Click(PointerButton::Secondary, x, y, false))?,
        "scroll" => {
            let mut it = arg.split(',').map(|v| v.trim().parse::<f32>());
            match (it.next(), it.next(), it.next()) {
                (Some(Ok(x)), Some(Ok(y)), Some(Ok(dy))) => Step::Scroll(x, y, dy),
                _ => return None,
            }
        }
        "shot" => Step::Shot(arg.to_string()),
        "go" => Step::Go(arg.to_string()),
        "tree" => Step::Tree(arg.to_string()),
        "quit" => Step::Quit,
        _ => return None,
    })
}

pub fn save_png(path: &std::path::Path, img: &egui::ColorImage) {
    let [w, h] = img.resolution();
    let mut data = Vec::with_capacity(w * h * 4);
    for p in img.pixels() {
        let [r, g, b, _] = p.to_srgba_unmultiplied();
        data.extend_from_slice(&[r, g, b, 255]);
    }
    if let Some(buffer) = image::RgbaImage::from_raw(w as u32, h as u32, data) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = buffer.save(path);
    }
}
