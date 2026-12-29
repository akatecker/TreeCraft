//! What the tests that drive the window share: a window without a screen, clicks, typing,
//! pictures (`TREECRAFT_TEST_OUT=/some/folder` saves one of each step there).

#![allow(dead_code)]

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use treecraft::store::Store;
use treecraft::ui::App;

pub type Ui<'a> = Harness<'a, Option<App>>;

pub const INPUT: egui::accesskit::Role = egui::accesskit::Role::TextInput;
pub const BUTTON: egui::accesskit::Role = egui::accesskit::Role::Button;

/// A window of this size with this database; `step` is the time between two frames.
pub fn window<'a>(store: Store, theme: egui::Theme, size: egui::Vec2, step: f32) -> Ui<'a> {
    let mut store = Some(store);
    let mut harness = Harness::builder().with_theme(theme).with_size(size).with_step_dt(step).with_max_steps(40).build_ui_state(
        move |ui, app: &mut Option<App>| {
            if app.is_none() {
                *app = Some(App::new(ui.ctx(), store.take().unwrap()));
            }
            app.as_mut().unwrap().frame(ui);
        },
        None,
    );
    harness.run_steps(3);
    harness
}

pub fn harness_with<'a>(store: Store) -> Ui<'a> {
    window(store, egui::Theme::Dark, egui::vec2(1320.0, 860.0), 0.25)
}

pub fn harness<'a>() -> Ui<'a> {
    harness_with(Store::open_in_memory().unwrap())
}

/// A window with one tree made from this GEDCOM text.
pub fn harness_of<'a>(gedcom: &str) -> Ui<'a> {
    let store = Store::open_in_memory().unwrap();
    store.import("test", "Test", gedcom.as_bytes(), "").unwrap();
    harness_with(store)
}

pub fn app<'h>(harness: &'h Ui<'_>) -> &'h App {
    harness.state().as_ref().unwrap()
}

pub fn act(harness: &mut Ui<'_>, action: treecraft::ui::Action) {
    harness.state_mut().as_mut().unwrap().actions.push(action);
    harness.run_steps(4);
}

pub fn shot(harness: &mut Ui<'_>, name: &str) {
    if let Some(dir) = std::env::var_os("TREECRAFT_TEST_OUT") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        match harness.render() {
            Ok(image) => image.save(dir.join(format!("{name}.png"))).unwrap(),
            Err(e) => eprintln!("no picture of {name}: {e}"),
        }
    }
}

pub fn click(harness: &mut Ui<'_>, label: &str) {
    harness.get_by_label(label).click();
    harness.run_steps(4);
}

/// The entry of the side bar with this label (it comes first in the window).
pub fn side(harness: &mut Ui<'_>, label: &str) {
    harness.get_all_by_label(label).next().unwrap_or_else(|| panic!("no „{label}“ in the side bar")).click();
    harness.run_steps(4);
}

/// Presses and releases the mouse at a point `times` times, each in frames of its own like
/// a real hand does it.
pub fn mouse(harness: &mut Ui<'_>, pos: egui::Pos2, times: usize) {
    harness.input_mut().events.push(egui::Event::PointerMoved(pos));
    harness.step();
    for _ in 0..times {
        for pressed in [true, false] {
            harness.input_mut().events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
            harness.run_steps(2);
        }
    }
    harness.run_steps(4);
}

/// Holds the mouse still over the control with this label until its help is shown.
pub fn hover(harness: &mut Ui<'_>, label: &str) {
    let pos = harness.get_all_by_label(label).last().unwrap_or_else(|| panic!("no „{label}“")).rect().center();
    harness.input_mut().events.push(egui::Event::PointerMoved(pos));
    harness.run_steps(8);
}

pub fn has(harness: &Ui<'_>, text: &str) -> bool {
    harness.query_all_by_label_contains(text).next().is_some()
}

pub fn type_into(harness: &mut Ui<'_>, name: &str, text: &str) {
    harness.get_by_role_and_label(INPUT, name).focus();
    harness.run_steps(2);
    harness.event(egui::Event::Text(text.into()));
    harness.run_steps(3);
}

/// Replaces what stands in the text field that shows `old`.
pub fn retype(harness: &mut Ui<'_>, old: &str, new: &str) {
    harness.get_all_by_role(INPUT).find(|n| n.value().as_deref() == Some(old)).unwrap_or_else(|| panic!("no field with „{old}“")).focus();
    harness.run_steps(2);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.run_steps(2);
    harness.event(egui::Event::Text(new.into()));
    harness.run_steps(3);
}

pub fn press(harness: &mut Ui<'_>, key: egui::Key) {
    harness.key_press(key);
    harness.run_steps(4);
}

pub fn export_text(harness: &Ui<'_>) -> String {
    let app = app(harness);
    String::from_utf8(app.store.export(app.tree.as_ref().unwrap().info.id, false).unwrap().bytes).unwrap()
}

/// A tree with this many invented persons in families of five (two parents, three children),
/// one generation below the other.
pub fn large_gedcom(persons: usize) -> String {
    use std::fmt::Write;
    const GIVEN: [&str; 16] = ["Aldo", "Berta", "Cilian", "Dorit", "Egon", "Fanni", "Gero", "Hedda", "Ivo", "Jutta", "Kuno", "Lotte", "Marius", "Nelda", "Otmar", "Pia"];
    const SURNAMES: [&str; 12] = ["Ameisbichl", "Brunnwald", "Czernin", "Dornstetter", "Eibenholz", "Flurhuber", "Grasmugg", "Himmelreich", "Irrgeher", "Jochum", "Kaltenegger", "Lindwurm"];
    let mut families: Vec<(usize, usize, Vec<usize>)> = Vec::new();
    // Person n (from 1): the children of family f are 3 f + 3 and the two after it; partners
    // are persons 2 f + 1 and 2 f + 2 – good enough for a tree that hangs together.
    let mut child_of = vec![0usize; persons + 1];
    let mut partner_in = vec![0usize; persons + 1];
    let mut next = 3;
    while next + 2 <= persons {
        let f = families.len();
        let (a, b) = (2 * f + 1, 2 * f + 2);
        let children = vec![next, next + 1, next + 2];
        for c in &children {
            child_of[*c] = f + 1;
        }
        partner_in[a] = f + 1;
        partner_in[b] = f + 1;
        families.push((a, b, children));
        next += 3;
    }
    let mut out = String::from("0 HEAD\n1 CHAR UTF-8\n");
    for n in 1..=persons {
        let year = 1600 + (n as f64).ln() as i64 * 35 + (n % 25) as i64;
        let _ = write!(out, "0 @I{n}@ INDI\n1 NAME {} /{}/\n1 SEX {}\n1 BIRT\n2 DATE {} MAR {year}\n2 PLAC Dorf {}, Bezirk {}, Musterland\n1 DEAT\n2 DATE {}\n1 OCCU Bauer {n}\n", GIVEN[n % 16], SURNAMES[(n / 7) % 12], if n % 2 == 1 { "M" } else { "F" }, n % 28 + 1, n % 900, n % 40, year + 61);
        if child_of[n] > 0 {
            let _ = writeln!(out, "1 FAMC @F{}@", child_of[n]);
        }
        if partner_in[n] > 0 {
            let _ = writeln!(out, "1 FAMS @F{}@", partner_in[n]);
        }
    }
    for (f, (a, b, children)) in families.iter().enumerate() {
        let _ = write!(out, "0 @F{}@ FAM\n1 HUSB @I{a}@\n1 WIFE @I{b}@\n", f + 1);
        for c in children {
            let _ = writeln!(out, "1 CHIL @I{c}@");
        }
    }
    out.push_str("0 @S1@ SOUR\n1 TITL Erfundenes Kirchenbuch\n0 TRLR\n");
    out
}
