//! Drives the real window contents without a screen: clicks, typing, saving, undo, export.
//!
//! `TREECRAFT_TEST_OUT=/some/folder` saves a picture of each step there.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use treecraft::model::RecordType;
use treecraft::store::Store;
use treecraft::ui::{App, DEMO_GEDCOM};

type Ui<'a> = Harness<'a, Option<App>>;

fn harness<'a>() -> Ui<'a> {
    let mut store = Some(Store::open_in_memory().unwrap());
    let mut harness = Harness::builder().with_size(egui::vec2(1320.0, 860.0)).with_max_steps(40).build_ui_state(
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

fn app<'h>(harness: &'h Ui<'_>) -> &'h App {
    harness.state().as_ref().unwrap()
}

fn shot(harness: &mut Ui<'_>, name: &str) {
    if let Some(dir) = std::env::var_os("TREECRAFT_TEST_OUT") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        match harness.render() {
            Ok(image) => image.save(dir.join(format!("{name}.png"))).unwrap(),
            Err(e) => eprintln!("no picture of {name}: {e}"),
        }
    }
}

fn click(harness: &mut Ui<'_>, label: &str) {
    harness.get_by_label(label).click();
    harness.run_steps(4);
}

fn exported(harness: &Ui<'_>) -> Vec<u8> {
    let app = app(harness);
    app.store.export(app.tree.as_ref().unwrap().info.id, false).unwrap().bytes
}

#[test]
fn load_edit_save_undo_and_export_through_the_window() {
    let mut harness = harness();
    shot(&mut harness, "01-willkommen");
    click(&mut harness, "Beispielbaum laden");
    assert_eq!(app(&harness).tree.as_ref().unwrap().count(RecordType::Individual), 33);
    assert_eq!(exported(&harness), DEMO_GEDCOM, "import and export without a change give the same file");
    shot(&mut harness, "02-uebersicht");

    // To the list of persons and from there to Karl.
    click(&mut harness, "Personen  ·  33");
    shot(&mut harness, "03-personen");
    click(&mut harness, "Baumgartner, Karl");
    assert_eq!(app(&harness).title(), "Karl Baumgartner");
    shot(&mut harness, "04-person");

    // Change his occupation.
    click(&mut harness, "Bearbeiten");
    shot(&mut harness, "05-bearbeiten");
    let field = |harness: &Ui<'_>| harness.get_all_by_role(egui::accesskit::Role::TextInput).find(|n| n.value().as_deref() == Some("Buchhalter")).map(|n| n.rect().center());
    let at = field(&harness).expect("a field with the occupation");
    harness.get_all_by_role(egui::accesskit::Role::TextInput).find(|n| n.value().as_deref() == Some("Buchhalter")).unwrap().focus();
    harness.run_steps(2);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.run_steps(2);
    harness.event(egui::Event::Text("Prokurist".into()));
    harness.run_steps(3);
    let _ = at;
    shot(&mut harness, "06-geaendert");
    click(&mut harness, "Sichern");
    let text = String::from_utf8(exported(&harness)).unwrap();
    assert!(text.contains("1 OCCU Prokurist\n") && !text.contains("Buchhalter"));
    // Apart from the occupation only the change date at the end of this record differs.
    let demo = String::from_utf8(DEMO_GEDCOM.to_vec()).unwrap();
    let without_change_date = |text: &str| -> String {
        let (mut out, mut in_record, mut in_chan) = (String::new(), false, false);
        for line in text.lines() {
            if line.starts_with("0 ") {
                in_record = line == "0 @I10@ INDI";
                in_chan = false;
            } else if in_record && line == "1 CHAN" {
                in_chan = true;
            } else if in_record && line.starts_with("1 ") {
                in_chan = false;
            }
            if !in_chan {
                out.push_str(line);
                out.push('\n');
            }
        }
        out
    };
    assert_eq!(without_change_date(&text), without_change_date(&demo).replace("1 OCCU Buchhalter\n", "1 OCCU Prokurist\n"));
    assert!(text.contains("0 @I10@ INDI\n") && text.matches("1 CHAN\n").count() == demo.matches("1 CHAN\n").count());
    shot(&mut harness, "07-gesichert");

    // Undo brings back the file byte for byte.
    click(&mut harness, "Rückgängig");
    assert_eq!(exported(&harness), DEMO_GEDCOM);
    click(&mut harness, "Wiederholen");
    assert!(String::from_utf8(exported(&harness)).unwrap().contains("1 OCCU Prokurist\n"));
    click(&mut harness, "Rückgängig");

    // A new child of Karl and Rosalia.
    click(&mut harness, "+ Kind");
    shot(&mut harness, "08-kind-dialog");
    assert!(harness.get_all_by_role(egui::accesskit::Role::TextInput).any(|f| f.is_focused()), "the first field of the dialog has the focus");
    harness.event(egui::Event::Text("Theodor".into()));
    harness.run_steps(3);
    click(&mut harness, "Anlegen");
    let tree = app(&harness).tree.as_ref().unwrap();
    assert_eq!(tree.count(RecordType::Individual), 34);
    let child = tree.children("I10").into_iter().find(|c| tree.person_name(c) == "Theodor Baumgartner").expect("the child is linked to Karl");
    assert_eq!(tree.father(&child).as_deref(), Some("I10"));
    assert_eq!(tree.mother(&child), tree.mother("I17"), "same mother as Karl's other children");
    shot(&mut harness, "09-kind-angelegt");
    click(&mut harness, "Rückgängig");
    assert_eq!(exported(&harness), DEMO_GEDCOM);
}

#[test]
fn every_view_draws_with_the_demo_tree() {
    let mut harness = harness();
    click(&mut harness, "Beispielbaum laden");
    for (label, name) in [
        ("Familien  ·  12", "10-familien"),
        ("Quellen  ·  3", "11-quellen"),
        ("Medien  ·  2", "12-medien"),
        ("Ahnentafel", "13-ahnentafel"),
        ("Nachkommen", "14-nachkommen"),
        ("Fächer", "15-faecher"),
        ("Verwandtschaft", "16-verwandtschaft"),
        ("Orte", "17-orte"),
        ("Karte", "18-karte"),
        ("Statistik", "19-statistik"),
        ("Jahrestage", "20-jahrestage"),
        ("Prüfung", "21-pruefung"),
        ("Dubletten", "22-dubletten"),
        ("Änderungen", "23-aenderungen"),
        ("Stammbäume", "24-stammbaeume"),
    ] {
        // The side bar comes first in the window, so its entry is the first with the label.
        harness.get_all_by_label(label).next().unwrap().click();
        harness.run_steps(4);
        shot(&mut harness, name);
    }
    // Searching finds Karl and opens his page.
    let search = harness.get_all_by_role(egui::accesskit::Role::TextInput).next().unwrap();
    search.focus();
    harness.run_steps(2);
    harness.get_all_by_role(egui::accesskit::Role::TextInput).next().unwrap().type_text("dvorak");
    harness.run_steps(4);
    shot(&mut harness, "25-suche");
    assert_eq!(app(&harness).title(), "Suche");
    click(&mut harness, "Katharina Dvořák");
    assert_eq!(app(&harness).title(), "Katharina Dvořák");
}
