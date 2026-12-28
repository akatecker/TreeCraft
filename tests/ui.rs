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
    harness_with(Store::open_in_memory().unwrap())
}

fn harness_with<'a>(store: Store) -> Ui<'a> {
    harness_themed(store, egui::Theme::Dark)
}

fn harness_themed<'a>(store: Store, theme: egui::Theme) -> Ui<'a> {
    let mut store = Some(store);
    let mut harness = Harness::builder().with_theme(theme).with_size(egui::vec2(1320.0, 860.0)).with_max_steps(40).build_ui_state(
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

#[test]
fn charts_are_written_as_pdf_png_and_svg() {
    let mut harness = harness();
    click(&mut harness, "Beispielbaum laden");
    let dir = std::env::temp_dir().join(format!("treecraft-ui-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for view in ["Ahnentafel", "Nachkommen", "Fächer", "Verwandtschaft"] {
        harness.get_all_by_label(view).next().unwrap().click();
        harness.run_steps(4);
        let app = app(&harness);
        for (format, name, magic) in [
            (treecraft::ui::ChartFormat::Pdf, "a.pdf", &b"%PDF"[..]),
            (treecraft::ui::ChartFormat::Png, "a.png", &b"\x89PNG"[..]),
            (treecraft::ui::ChartFormat::Svg, "a.svg", &b"<svg"[..]),
        ] {
            let path = dir.join(name);
            app.write_chart(format, &path).unwrap_or_else(|e| panic!("{view} {name}: {e}"));
            let bytes = std::fs::read(&path).unwrap();
            assert!(bytes.len() > 500 && bytes.windows(magic.len()).take(64).any(|w| w == magic), "{view} {name}: {} bytes", bytes.len());
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn delete_raw_text_and_merge_through_the_window() {
    let mut harness = harness();
    click(&mut harness, "Beispielbaum laden");
    click(&mut harness, "Personen  ·  33");
    click(&mut harness, "Baumgartner, Lena");

    // The record as GEDCOM text: one more line, saved, and only that line is new.
    click(&mut harness, "GEDCOM-Text");
    shot(&mut harness, "30-gedcom-text");
    let raw = harness.get_all_by_role(egui::accesskit::Role::MultilineTextInput).next().expect("the text of the record");
    assert!(raw.value().unwrap().starts_with("0 @I31@ INDI"));
    raw.focus();
    harness.run_steps(2);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.run_steps(2);
    harness.key_press(egui::Key::ArrowRight);
    harness.run_steps(2);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(2);
    harness.event(egui::Event::Text("1 NOTE Zeile aus dem Textfenster".into()));
    harness.run_steps(3);
    shot(&mut harness, "31-gedcom-text-geaendert");
    click(&mut harness, "Sichern");
    let text = String::from_utf8(exported(&harness)).unwrap();
    assert!(text.contains("\n1 NOTE Zeile aus dem Textfenster\n"), "the new line is in the record");
    click(&mut harness, "Rückgängig");
    assert_eq!(exported(&harness), DEMO_GEDCOM);

    // Deleting asks first, takes the person out of her family and can be undone.
    click(&mut harness, "GEDCOM-Text");
    click(&mut harness, "Löschen");
    shot(&mut harness, "32-loeschen-frage");
    harness.get_all_by_label("Löschen").last().unwrap().click();
    harness.run_steps(4);
    let tree = app(&harness).tree.as_ref().unwrap();
    assert_eq!(tree.count(RecordType::Individual), 32);
    assert!(!String::from_utf8(exported(&harness)).unwrap().contains("@I31@"), "no line points to the deleted person any more");
    click(&mut harness, "Rückgängig");
    assert_eq!(exported(&harness), DEMO_GEDCOM);
}

#[test]
fn duplicates_are_merged_through_the_window() {
    let store = Store::open_in_memory().unwrap();
    let gedcom = "0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Johann /Huber/\n1 SEX M\n1 BIRT\n2 DATE 12 MAR 1850\n2 PLAC Wien\n1 FAMS @F1@\n\
        0 @I2@ INDI\n1 NAME Johann /Huber/\n1 SEX M\n1 BIRT\n2 DATE 1850\n2 PLAC Wien\n1 OCCU Tischler\n1 FAMC @F2@\n\
        0 @I3@ INDI\n1 NAME Anna /Huber/\n1 SEX F\n1 FAMC @F1@\n\
        0 @I4@ INDI\n1 NAME Josef /Huber/\n1 SEX M\n1 FAMS @F2@\n\
        0 @F1@ FAM\n1 HUSB @I1@\n1 CHIL @I3@\n0 @F2@ FAM\n1 HUSB @I4@\n1 CHIL @I2@\n0 TRLR\n";
    store.import("huber", "Huber", gedcom.as_bytes(), "huber.ged").unwrap();
    let mut harness = harness_with(store);
    harness.get_all_by_label("Dubletten").next().unwrap().click();
    harness.run_steps(4);
    shot(&mut harness, "33-dubletten");
    click(&mut harness, "I1 behalten");
    click(&mut harness, "Zusammenführen");
    let tree = app(&harness).tree.as_ref().unwrap();
    assert_eq!(tree.count(RecordType::Individual), 3);
    assert!(tree.get("I2").is_none());
    // Johann keeps his child and gains the occupation and the parents of the other record.
    assert_eq!(tree.children("I1"), ["I3"]);
    assert_eq!(tree.father("I1").as_deref(), Some("I4"));
    let text = String::from_utf8(exported(&harness)).unwrap();
    assert!(text.contains("1 OCCU Tischler\n") && !text.contains("@I2@"));
    click(&mut harness, "Rückgängig");
    assert_eq!(String::from_utf8(exported(&harness)).unwrap(), gedcom);
}

#[test]
fn a_field_keeps_the_keyboard_when_the_status_message_runs_out() {
    let mut harness = harness();
    click(&mut harness, "Beispielbaum laden");
    click(&mut harness, "Personen  ·  33");
    click(&mut harness, "Baumgartner, Karl");
    click(&mut harness, "Bearbeiten");
    let field = |h: &Ui<'_>, value: &str| h.get_all_by_role(egui::accesskit::Role::TextInput).any(|n| n.value().as_deref() == Some(value) && n.is_focused());
    harness.get_all_by_role(egui::accesskit::Role::TextInput).find(|n| n.value().as_deref() == Some("Buchhalter")).unwrap().focus();
    harness.run_steps(2);
    assert!(field(&harness, "Buchhalter"));
    // More than the six seconds a message stays.
    harness.run_steps(40);
    assert!(app(&harness).status_text().is_none(), "the message is gone");
    assert!(field(&harness, "Buchhalter"), "the field still has the keyboard");
    harness.event(egui::Event::Text("!".into()));
    harness.run_steps(3);
    assert!(harness.get_all_by_role(egui::accesskit::Role::TextInput).any(|n| n.value().is_some_and(|v| v.contains('!') && v.contains("Buchhalter"))));
}

#[test]
fn the_light_theme_draws_too() {
    let mut harness = harness_themed(Store::open_in_memory().unwrap(), egui::Theme::Light);
    click(&mut harness, "Beispielbaum laden");
    shot(&mut harness, "40-hell-uebersicht");
    click(&mut harness, "Personen  ·  33");
    click(&mut harness, "Baumgartner, Karl");
    shot(&mut harness, "41-hell-person");
    click(&mut harness, "Bearbeiten");
    shot(&mut harness, "42-hell-bearbeiten");
    harness.get_all_by_label("Statistik").next().unwrap().click();
    harness.run_steps(4);
    shot(&mut harness, "43-hell-statistik");
}
