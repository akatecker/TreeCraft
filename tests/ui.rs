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
    // A person opens in the tree; the page with every line is one click further.
    click(&mut harness, "Baumgartner, Karl");
    assert_eq!(app(&harness).shown_person(), Some("I10"));
    click(&mut harness, "Alle Angaben");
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
        ("Kompakte Ahnentafel", "13-kompakt"),
        ("Nachkommen", "14-nachkommen"),
        ("Fächer", "15-faecher"),
        ("GeoMap", "15-geomap"),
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
    assert_eq!(app(&harness).title(), "Stammbaum");
    let shown = app(&harness).shown_person().unwrap().to_string();
    assert_eq!(app(&harness).tree.as_ref().unwrap().person_name(&shown), "Katharina Dvořák");
}

#[test]
fn charts_are_written_as_pdf_png_and_svg() {
    let mut harness = harness();
    click(&mut harness, "Beispielbaum laden");
    let dir = std::env::temp_dir().join(format!("treecraft-ui-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for view in ["Ahnentafel", "Kompakte Ahnentafel", "Nachkommen", "Fächer", "Zeitfächer", "Verwandtschaft"] {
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
    click(&mut harness, "Alle Angaben");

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
    click(&mut harness, "Alle Angaben");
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
    shot(&mut harness, "41-hell-stammbaum");
    click(&mut harness, "+ Kind von Karl Baumgartner");
    shot(&mut harness, "41-hell-neues-kind");
    click(&mut harness, "Abbrechen");
    click(&mut harness, "Alle Angaben");
    shot(&mut harness, "41-hell-person");
    click(&mut harness, "Bearbeiten");
    shot(&mut harness, "42-hell-bearbeiten");
    harness.get_all_by_label("Statistik").next().unwrap().click();
    harness.run_steps(4);
    shot(&mut harness, "43-hell-statistik");
}

// ----- the workspace: the tree with the entry form -----

const INPUT: egui::accesskit::Role = egui::accesskit::Role::TextInput;

/// Gives the keyboard to the field with this name and types into it.
fn type_into(harness: &mut Ui<'_>, name: &str, text: &str) {
    harness.get_by_role_and_label(INPUT, name).focus();
    harness.run_steps(2);
    harness.event(egui::Event::Text(text.into()));
    harness.run_steps(3);
}

fn press(harness: &mut Ui<'_>, key: egui::Key) {
    harness.key_press(key);
    harness.run_steps(4);
}

fn export_text(harness: &Ui<'_>) -> String {
    String::from_utf8(exported(harness)).unwrap()
}

#[test]
fn a_family_is_entered_in_the_tree() {
    let mut harness = harness();
    click(&mut harness, "Beispielbaum laden");
    harness.get_by_role_and_label(egui::accesskit::Role::Button, "Stammbaum").click();
    harness.run_steps(4);
    assert_eq!(app(&harness).title(), "Stammbaum");
    assert_eq!(app(&harness).shown_person(), Some("I1"), "the tree starts with the first person");
    shot(&mut harness, "50-stammbaum");

    // Johann has no parents yet: the empty box above him starts the father.
    click(&mut harness, "+ Vater von Johann Baumgartner");
    shot(&mut harness, "51-neuer-vater");
    assert!(harness.get_by_role_and_label(INPUT, "Vornamen").is_focused(), "the first field has the keyboard");
    assert_eq!(harness.get_by_role_and_label(INPUT, "Nachname").value().as_deref(), Some("Baumgartner"), "the surname is taken from the child");
    harness.event(egui::Event::Text("Matthias".into()));
    harness.run_steps(3);
    type_into(&mut harness, "Geburt: Datum", "um 1760");
    // The place: two letters, then one of the places of the tree from the list.
    type_into(&mut harness, "Geburt: Ort", "Li");
    shot(&mut harness, "52-ortsvorschlag");
    press(&mut harness, egui::Key::ArrowDown);
    press(&mut harness, egui::Key::Enter);
    let place = harness.get_by_role_and_label(INPUT, "Geburt: Ort").value().unwrap();
    assert!(place.starts_with("Linz"), "{place}");
    assert_eq!(app(&harness).tree.as_ref().unwrap().count(RecordType::Individual), 33, "taking a place does not create the person yet");
    press(&mut harness, egui::Key::Enter);
    let father = {
        let tree = app(&harness).tree.as_ref().unwrap();
        assert_eq!(tree.count(RecordType::Individual), 34);
        let father = tree.father("I1").expect("Johann has a father now");
        assert_eq!(tree.person_name(&father), "Matthias Baumgartner");
        let node = tree.node(&father).unwrap();
        assert_eq!(node.text_at(&["BIRT", "DATE"]), "ABT 1760");
        assert_eq!(node.text_at(&["BIRT", "PLAC"]), place);
        assert_eq!(node.child_text("SEX"), "M");
        father
    };
    assert_eq!(app(&harness).shown_person(), Some(father.as_str()), "the form goes on with the new person");
    shot(&mut harness, "53-vater-angelegt");

    // A field is saved when it is left; one step back takes exactly that away.
    type_into(&mut harness, "Beruf", "Leineweber");
    assert!(!export_text(&harness).contains("1 OCCU Leineweber"), "not while the field has the keyboard");
    harness.get_by_role_and_label(INPUT, "Vornamen").focus();
    harness.run_steps(4);
    assert!(export_text(&harness).contains("1 OCCU Leineweber\n"));
    click(&mut harness, "Rückgängig");
    assert!(!export_text(&harness).contains("1 OCCU Leineweber"));
    // Going to another program saves as well.
    type_into(&mut harness, "Beruf", "Leineweber");
    harness.input_mut().focused = false;
    harness.run_steps(4);
    assert!(export_text(&harness).contains("1 OCCU Leineweber\n"));
    harness.input_mut().focused = true;
    harness.run_steps(2);
    click(&mut harness, "Rückgängig");
    assert!(!export_text(&harness).contains("1 OCCU Leineweber"));
    assert_eq!(app(&harness).tree.as_ref().unwrap().count(RecordType::Individual), 34);

    // A source for new entries: chosen once at any fact, cited for everything entered after.
    click(&mut harness, "Quelle angeben: Geburt");
    harness.get_all_by_label_contains("(S1)").next().expect("the first source in the list").click();
    harness.run_steps(4);
    click(&mut harness, "Für alle weiteren Eingaben");
    assert!(harness.query_by_label("Neue Angaben bekommen:").is_some());
    type_into(&mut harness, "Tod: Datum", "3.4.1820");
    harness.get_by_role_and_label(INPUT, "Vornamen").focus();
    harness.run_steps(4);
    assert!(export_text(&harness).contains("1 DEAT\n2 DATE 3 APR 1820\n2 SOUR @S1@\n"), "the death cites the source");
    assert_eq!(harness.get_by_role_and_label(INPUT, "Tod: Datum").value().as_deref(), Some("3.4.1820"));
    shot(&mut harness, "54-quelle-fuer-neue-angaben");

    // Two more children, one Enter each; the keyboard stays in the row.
    type_into(&mut harness, "Neues Kind: Vornamen", "Josef");
    type_into(&mut harness, "Neues Kind: Geburtsdatum", "1790");
    press(&mut harness, egui::Key::Enter);
    assert!(harness.get_by_role_and_label(INPUT, "Neues Kind: Vornamen").is_focused(), "ready for the next child");
    harness.event(egui::Event::Text("Maria Anna".into()));
    harness.run_steps(3);
    press(&mut harness, egui::Key::Enter);
    shot(&mut harness, "55-kinder");
    {
        let tree = app(&harness).tree.as_ref().unwrap();
        let children = tree.children(&father);
        let names: Vec<String> = children.iter().map(|c| tree.person_name(c)).collect();
        assert_eq!(names, ["Johann Baumgartner", "Josef Baumgartner", "Maria Anna Baumgartner"]);
        assert_eq!(tree.node(&children[1]).unwrap().text_at(&["BIRT", "DATE"]), "1790");
        assert_eq!(tree.node(&children[1]).unwrap().text_at(&["BIRT", "SOUR"]), "@S1@");
        assert_eq!(tree.person(&children[2]).unwrap().sex, treecraft::model::Sex::Female, "Maria is known as a woman's name in this tree");
        assert_eq!(app(&harness).shown_person(), Some(father.as_str()), "the father stays selected");
    }

    click(&mut harness, "Beenden");
    assert!(harness.query_by_label("Neue Angaben bekommen:").is_none());

    // Father, source, death and two children: five steps back give the file as it was.
    for _ in 0..5 {
        click(&mut harness, "Rückgängig");
    }
    assert_eq!(exported(&harness), DEMO_GEDCOM);
}

#[test]
fn the_tree_selects_centres_and_opens_the_page() {
    let mut harness = harness();
    click(&mut harness, "Beispielbaum laden");
    click(&mut harness, "Personen  ·  33");
    click(&mut harness, "Baumgartner, Karl");
    assert_eq!(app(&harness).shown_person(), Some("I10"));
    let wife = app(&harness).tree.as_ref().unwrap().partner_families("I10")[0].1.clone().unwrap();

    // A click on a box shows that person's fields; the tree stays where it is.
    harness.get_by_role_and_label(egui::accesskit::Role::Button, "Rosalia Nagy 1855–1930").click();
    harness.run_steps(4);
    assert_eq!(app(&harness).shown_person(), Some(wife.as_str()));
    assert_eq!(harness.get_by_role_and_label(INPUT, "Vornamen").value().as_deref(), Some("Rosalia"));
    assert!(harness.query_by_role_and_label(egui::accesskit::Role::Button, "Karl Baumgartner 1850–1921").is_some(), "Karl is still in the tree");
    shot(&mut harness, "56-partnerin-gewaehlt");

    // The marriage is a row of its own and is written into the family.
    type_into(&mut harness, "Heirat: Ort", " ");
    harness.get_by_role_and_label(INPUT, "Vornamen").focus();
    harness.run_steps(4);
    assert_eq!(exported(&harness), DEMO_GEDCOM, "a blank after the place changes nothing");

    click(&mut harness, "In die Mitte");
    assert_eq!(app(&harness).shown_person(), Some(wife.as_str()));
    assert!(harness.query_by_label("+ Vater von Rosalia Nagy").is_some() || app(&harness).tree.as_ref().unwrap().father(&wife).is_some());
    click(&mut harness, "Alle Angaben");
    assert_eq!(app(&harness).title(), "Rosalia Nagy");
    // Back to the tree from her page.
    click(&mut harness, "Im Stammbaum");
    assert_eq!(app(&harness).shown_person(), Some(wife.as_str()));
    assert_eq!(exported(&harness), DEMO_GEDCOM);
}

#[test]
fn an_empty_tree_starts_with_a_first_person() {
    let store = Store::open_in_memory().unwrap();
    store.create_tree("Neu", "Neu").unwrap();
    let mut harness = harness_with(store);
    harness.get_by_role_and_label(egui::accesskit::Role::Button, "Stammbaum").click();
    harness.run_steps(4);
    shot(&mut harness, "57-leerer-baum");
    click(&mut harness, "+ Erste Person");
    harness.event(egui::Event::Text("Eva".into()));
    harness.run_steps(3);
    type_into(&mut harness, "Nachname", "Muster");
    press(&mut harness, egui::Key::Enter);
    let tree = app(&harness).tree.as_ref().unwrap();
    assert_eq!(tree.count(RecordType::Individual), 1);
    let eva = tree.of_type(RecordType::Individual).next().unwrap().xref().to_string();
    assert_eq!(tree.person_name(&eva), "Eva Muster");
    assert_eq!(app(&harness).shown_person(), Some(eva.as_str()));
    // Around her: boxes for parents, partner, child.
    assert!(harness.query_by_label("+ Mutter von Eva Muster").is_some());
    shot(&mut harness, "58-erste-person");
}

/// A click with the mouse at a point of the window.
fn click_at(harness: &mut Ui<'_>, pos: egui::Pos2, times: usize) {
    harness.event(egui::Event::PointerMoved(pos));
    harness.run_steps(2);
    // All of it in one step: the steps of the test are long, and two clicks have to follow
    // each other quickly to count as a double click.
    for _ in 0..times {
        for pressed in [true, false] {
            harness.input_mut().events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        }
    }
    harness.run_steps(4);
}

#[test]
fn charts_show_the_fields_of_the_clicked_person() {
    use treecraft::ui::{ChartKind, View};
    let mut harness = harness();
    click(&mut harness, "Beispielbaum laden");
    click(&mut harness, "Personen  ·  33");
    click(&mut harness, "Baumgartner, Lukas");
    let father = app(&harness).tree.as_ref().unwrap().father("I30").unwrap();
    for (view, kind) in [("Ahnentafel", ChartKind::Ancestors), ("Kompakte Ahnentafel", ChartKind::Compact), ("Fächer", ChartKind::Fan), ("Zeitfächer", ChartKind::Fan)] {
        if view == "Zeitfächer" {
            // A switch in the fan.
            harness.get_all_by_label("Fächer").next().unwrap().click();
            harness.run_steps(4);
        }
        harness.get_all_by_label(view).next().unwrap().click();
        harness.run_steps(4);
        assert_eq!(app(&harness).view, View::Chart(kind, "I30".into()), "{view}");
        // The fields of the person the chart starts from stand next to it.
        assert_eq!(app(&harness).shown_person(), Some("I30"), "{view}");
        assert_eq!(harness.get_by_role_and_label(INPUT, "Vornamen").value().as_deref(), Some("Lukas"), "{view}");
        // One click on the father shows his fields; the chart stays.
        let point = app(&harness).chart_point(&father).unwrap_or_else(|| panic!("{view}: the father is not in the chart"));
        click_at(&mut harness, point, 1);
        assert_eq!(app(&harness).shown_person(), Some(father.as_str()), "{view}");
        assert_eq!(app(&harness).view, View::Chart(kind, "I30".into()), "{view}");
        assert_eq!(harness.get_by_role_and_label(INPUT, "Vornamen").value().as_deref(), Some("Thomas"), "{view}");
        shot(&mut harness, &format!("60-{}", view.to_lowercase().replace(' ', "-")));
        // What is typed there is saved like in the tree.
        type_into(&mut harness, "Beruf", "Tischler");
        harness.get_by_role_and_label(INPUT, "Vornamen").focus();
        harness.run_steps(4);
        assert!(export_text(&harness).contains("1 OCCU Tischler"), "{view}");
        click(&mut harness, "Rückgängig");
        assert_eq!(exported(&harness), DEMO_GEDCOM, "{view}");
        // A double click makes him the person the chart starts from.
        let point = app(&harness).chart_point(&father).unwrap();
        click_at(&mut harness, point, 2);
        assert_eq!(app(&harness).view, View::Chart(kind, father.clone()), "{view}");
        assert_eq!(app(&harness).shown_person(), Some(father.as_str()), "{view}");
        // Back to Lukas for the next chart.
        click(&mut harness, "Im Stammbaum");
        harness.get_by_role_and_label(egui::accesskit::Role::Button, "Lukas Baumgartner * 1995").click();
        harness.run_steps(4);
        click(&mut harness, "In die Mitte");
        assert_eq!(app(&harness).shown_person(), Some("I30"));
    }
}

#[test]
fn the_geomap_plays_the_family_through_time() {
    let mut harness = harness();
    click(&mut harness, "Beispielbaum laden");
    harness.get_all_by_label("GeoMap").next().unwrap().click();
    harness.run_steps(4);
    click(&mut harness, "Alle Personen");
    let start = app(&harness).geomap_year();
    assert_eq!(start, 1790.0, "from the earliest birth, rounded down to ten years");
    shot(&mut harness, "61-geomap-start");
    // Playing moves the time on; pausing stops it.
    click(&mut harness, "▶  Abspielen");
    harness.run_steps(30);
    let later = app(&harness).geomap_year();
    assert!(later > start, "{later}");
    click(&mut harness, "Pause");
    let paused = app(&harness).geomap_year();
    harness.run_steps(10);
    assert_eq!(app(&harness).geomap_year(), paused);
    shot(&mut harness, "62-geomap-pause");
    // The fields of a person stand next to the map as well.
    assert!(harness.query_by_role_and_label(INPUT, "Vornamen").is_some());
    assert_eq!(exported(&harness), DEMO_GEDCOM);
}

/// Runs the window until the picture of the report is there.
fn wait_for_print(harness: &mut Ui<'_>) -> Result<(), String> {
    for _ in 0..600 {
        harness.run_steps(2);
        if let Some(result) = app(harness).print_ready() {
            return result;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err("no picture after a minute".into())
}

#[test]
fn the_engraved_tree_is_shown_and_written() {
    let mut harness = harness();
    click(&mut harness, "Beispielbaum laden");
    click(&mut harness, "Kupferstich-Stammbaum");
    assert_eq!(app(&harness).title(), "Kupferstich-Stammbaum – Johann Baumgartner");
    wait_for_print(&mut harness).unwrap();
    shot(&mut harness, "63-kupferstich");
    let dir = std::env::temp_dir().join(format!("treecraft-print-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let written = |harness: &Ui<'_>, name: &str, format| {
        let path = dir.join(name);
        app(harness).write_print(format, &path).unwrap();
        std::fs::read(&path).unwrap()
    };
    let svg = String::from_utf8(written(&harness, "a.svg", treecraft::ui::ChartFormat::Svg)).unwrap();
    assert!(svg.contains("width=\"841mm\"") && svg.contains("Baumgartner"), "A1 landscape with the family");
    let pdf = written(&harness, "a.pdf", treecraft::ui::ChartFormat::Pdf);
    assert!(pdf.starts_with(b"%PDF") && pdf.len() > 50_000, "{} bytes", pdf.len());
    // The descendants on a smaller sheet with a title of one's own: another drawing.
    // (The side bar has a "Stammbaum" too; the switch of the report comes after it.)
    harness.get_all_by_label("Stammbaum").last().unwrap().click();
    harness.run_steps(4);
    harness.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Papierformat").click();
    harness.run_steps(3);
    click(&mut harness, "Plotterrolle 610 mm (610 × 863 mm, A1 vergrößert)");
    type_into(&mut harness, "Titel", "Die Baumgartner aus Linz");
    harness.get_by_role_and_label(INPUT, "Untertitel").focus();
    harness.run_steps(3);
    wait_for_print(&mut harness).unwrap();
    shot(&mut harness, "64-kupferstich-nachkommen");
    let other = String::from_utf8(written(&harness, "b.svg", treecraft::ui::ChartFormat::Svg)).unwrap();
    // The page is as wide as the roll; the A1 drawing in it is enlarged so that its frame
    // stays clear of the margin of the plotter.
    assert!(other.contains("width=\"863mm\" height=\"610mm\"") && other.contains("scale(1.024138)") && other.contains("Die Baumgartner aus Linz") && other != svg, "{}", &other[..300]);
    assert_eq!(exported(&harness), DEMO_GEDCOM, "a report changes nothing");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_old_map_is_shown_and_written_for_a_plotter_roll() {
    let mut harness = harness();
    click(&mut harness, "Beispielbaum laden");
    click(&mut harness, "Alte Landkarte");
    assert_eq!(app(&harness).title(), "Alte Landkarte – Johann Baumgartner");
    wait_for_print(&mut harness).unwrap();
    let dir = std::env::temp_dir().join(format!("treecraft-map-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let written = |harness: &Ui<'_>, name: &str, format| {
        let path = dir.join(name);
        app(harness).write_print(format, &path).unwrap();
        std::fs::read(&path).unwrap()
    };
    let svg = String::from_utf8(written(&harness, "a.svg", treecraft::ui::ChartFormat::Svg)).unwrap();
    assert!(svg.contains("Landkarte der Vorfahren") && (svg.contains("width=\"594mm\"") || svg.contains("width=\"420mm\"")), "A2: {}", &svg[..160]);
    // The page for a roll of 914 mm, lying: as wide as the roll, the A0 map enlarged.
    for (name, option) in [("Papierformat", "Plotterrolle 914 mm (914 × 1289 mm, A0 vergrößert)"), ("Ausrichtung", "Querformat")] {
        harness.get_by_role_and_label(egui::accesskit::Role::ComboBox, name).click();
        harness.run_steps(3);
        click(&mut harness, option);
    }
    wait_for_print(&mut harness).unwrap();
    shot(&mut harness, "65-alte-landkarte");
    let roll = String::from_utf8(written(&harness, "b.svg", treecraft::ui::ChartFormat::Svg)).unwrap();
    assert!(roll.contains("width=\"1289mm\"") && roll.contains("height=\"914mm\""), "{}", &roll[..160]);
    let pdf = written(&harness, "b.pdf", treecraft::ui::ChartFormat::Pdf);
    assert!(pdf.starts_with(b"%PDF") && pdf.len() > 50_000, "{} bytes", pdf.len());
    // 914 mm, the width of the roll, in points of 1/72 inch.
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("2590.8") || text.contains("2590.9") || text.contains("2591"), "the page of the PDF is as wide as the roll");
    assert_eq!(exported(&harness), DEMO_GEDCOM, "a report changes nothing");
    std::fs::remove_dir_all(&dir).ok();
}

/// A place search service on this computer (it speaks like Nominatim): it knows Hallstatt
/// as written, "Sankt Peter" only without its old region and twice, and nothing else.
/// Returns its address and what it was asked.
fn place_service() -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = asked.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut request = Vec::new();
            let mut buffer = [0u8; 2048];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buffer) {
                    Ok(n) if n > 0 => request.extend_from_slice(&buffer[..n]),
                    _ => break,
                }
            }
            let request = String::from_utf8_lossy(&request).to_string();
            let line = request.lines().next().unwrap_or("").to_string();
            assert!(request.to_lowercase().contains("user-agent: treecraft/"), "the program says who it is: {request}");
            let body = if line.contains("q=Hallstatt%2C%20Ober%C3%B6sterreich%2C%20%C3%96sterreich ") {
                r#"[{"lat":"47.5622","lon":"13.6493","addresstype":"village","name":"Hallstatt","display_name":"Hallstatt, Bezirk Gmunden, Oberösterreich, Österreich"}]"#
            } else if line.contains("q=Sankt%20Peter%2C%20%C3%96sterreich ") {
                r#"[{"lat":"48.25","lon":"14.5","addresstype":"village","name":"Sankt Peter","display_name":"Sankt Peter, Niederösterreich, Österreich"},{"lat":"47.1","lon":"14.2","addresstype":"hamlet","name":"Sankt Peter","display_name":"Sankt Peter, Steiermark, Österreich"}]"#
            } else {
                "[]"
            };
            log.lock().unwrap().push(line);
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    (address, asked)
}

#[test]
fn coordinates_are_found_on_the_internet_and_taken_after_a_look() {
    let (address, asked) = place_service();
    let store = Store::open_in_memory().unwrap();
    store.set_setting("geocode_server", &address).unwrap();
    let gedcom = "0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Maria /Erfunden/\n1 SEX F\n1 BIRT\n2 DATE 1850\n2 PLAC Hallstatt, Oberösterreich, Österreich\n\
        1 RESI\n2 PLAC Sankt Peter, Herzogtum Erfunden, Österreich\n1 DEAT\n2 PLAC Nirgendwo, Atlantis\n\
        1 BURI\n2 PLAC Wien, Österreich\n3 MAP\n4 LATI N48.2082\n4 LONG E16.3738\n0 TRLR\n";
    store.import("orte", "Orte", gedcom.as_bytes(), "orte.ged").unwrap();
    let mut harness = harness_with(store);
    click(&mut harness, "Orte");
    // Wien has its coordinates in the file; three places have none.
    assert!(harness.query_by_label("3 Orte der Liste ohne eigene Koordinaten").is_some());
    click(&mut harness, "Koordinaten im Internet suchen …");
    // Before anything is sent, the program says what will be sent and where to.
    assert!(harness.query_by_label_contains("nur die Namen der Orte, keine Personen und keine Daten").is_some());
    assert!(asked.lock().unwrap().is_empty());
    shot(&mut harness, "66-koordinaten-frage");
    click(&mut harness, "Suchen");
    for _ in 0..200 {
        harness.run_steps(2);
        if !app(&harness).geocode_running() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(!app(&harness).geocode_running());
    harness.run_steps(3);
    shot(&mut harness, "67-koordinaten-vorschlaege");
    // Only names of places were asked, the place as written first, then shorter.
    let questions = asked.lock().unwrap().clone();
    assert_eq!(questions.len(), 5, "{questions:?}");
    assert!(questions.iter().all(|q| q.starts_with("GET /search?format=jsonv2&limit=5&accept-language=de&q=") && !q.contains("Maria") && !q.contains("Erfunden%2F") && !q.contains("1850")), "{questions:?}");
    assert!(questions.iter().any(|q| q.contains("q=Hallstatt%2C%20Ober%C3%B6sterreich%2C%20%C3%96sterreich ")));
    assert!(questions.iter().any(|q| q.contains("q=Nirgendwo%2C%20Atlantis ")) && questions.iter().any(|q| q.contains("q=Nirgendwo ")));
    // Hallstatt was found as written and is ticked; Sankt Peter only without its region,
    // so it waits for a look; nothing was found for the third place.
    assert!(harness.query_by_label("Hallstatt, Bezirk Gmunden, Oberösterreich, Österreich").is_some());
    assert!(harness.query_by_label("bitte prüfen").is_some() && harness.query_by_label("nichts gefunden").is_some());
    assert!(harness.query_by_label_contains("für 2 Orte Vorschläge, 1 ohne Treffer").is_some());
    assert!(app(&harness).store.locations().unwrap().is_empty(), "nothing is taken unseen");
    click(&mut harness, "Ausgewählte übernehmen (1)");
    let rows = app(&harness).store.locations().unwrap();
    let hallstatt = rows.iter().find(|l| l.name == "Hallstatt").unwrap();
    assert_eq!((hallstatt.lat, hallstatt.lon), (Some(47.5622), Some(13.6493)));
    assert_eq!(rows.iter().filter(|l| l.lat.is_some()).count(), 1);
    assert!(harness.query_by_label("2 Orte der Liste ohne eigene Koordinaten").is_some());
    // The doubtful one, ticked by hand.
    harness.get_by_role_and_label(egui::accesskit::Role::CheckBox, "Sankt Peter, Herzogtum Erfunden, Österreich").click();
    harness.run_steps(3);
    click(&mut harness, "Ausgewählte übernehmen (1)");
    let rows = app(&harness).store.locations().unwrap();
    assert_eq!(rows.iter().find(|l| l.name == "Sankt Peter").map(|l| (l.lat, l.lon)), Some((Some(48.25), Some(14.5))));
    // A second search asks nothing again: every answer was kept.
    click(&mut harness, "Koordinaten im Internet suchen …");
    click(&mut harness, "Suchen");
    for _ in 0..200 {
        harness.run_steps(2);
        if !app(&harness).geocode_running() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(asked.lock().unwrap().len(), 5);
    assert!(harness.query_by_label("nichts gefunden").is_some());
    assert_eq!(exported(&harness), gedcom.as_bytes(), "the coordinates are kept beside the tree, the file stays as it was");
}

#[test]
fn the_lebenswelt_shows_a_life_at_one_point_in_time() {
    use treecraft::lebenswelt::When;
    use treecraft::ui::{ChartKind, View};
    let mut harness = harness();
    click(&mut harness, "Beispielbaum laden");
    click(&mut harness, "Personen  ·  33");
    click(&mut harness, "Baumgartner, Karl");
    let karl = app(&harness).shown_person().unwrap().to_string();
    click(&mut harness, "Lebenswelt");
    assert_eq!(app(&harness).view, View::Chart(ChartKind::Lebenswelt, karl.clone()));
    assert_eq!(app(&harness).title(), "Lebenswelt – Karl Baumgartner");
    let shown = |harness: &Ui<'_>| app(harness).lebenswelt_shown().unwrap().clone();
    // It starts with the person at the age of ten; the fields of the person stand beside it.
    assert_eq!(shown(&harness).title, "Karl Baumgartner mit 10 Jahren (1860)");
    assert_eq!(harness.get_by_role_and_label(INPUT, "Vornamen").value().as_deref(), Some("Karl"));
    assert!(harness.query_by_label_contains("Wir schreiben das Jahr 1860").is_some());
    // Twenty years on he is married; the narrative, the table and the events follow.
    click(&mut harness, "+10");
    click(&mut harness, "+10");
    let view = shown(&harness);
    assert_eq!(view.title, "Karl Baumgartner mit 30 Jahren (1880)");
    assert!(harness.query_by_label_contains("Seit 1876 bin ich mit ").is_some());
    shot(&mut harness, "68-lebenswelt");
    click(&mut harness, "Lebenssituation");
    assert!(harness.query_by_label("Innerer Kreis").is_some() && harness.query_by_label_contains("verheiratet mit Rosalia Nagy seit 1876").is_some());
    click(&mut harness, "Familie und Zeitgeschehen 1870–1880");
    assert!(harness.query_by_label("Stichtag: 1880 · Karl 30 Jahre").is_some());
    assert!(harness.query_by_label("Weltausstellung in Wien").is_some());
    // The events of the world can be switched off by their kind; those of the family stay.
    click(&mut harness, "Gesellschaft und Kultur");
    assert!(harness.query_by_label("Weltausstellung in Wien").is_none());
    assert!(harness.query_by_label_contains("Geburt von Sohn Friedrich").is_some());
    shot(&mut harness, "69-lebenswelt-zeitgeschehen");
    // Without the dead the grandparents become small dots and leave the table.
    let rows = |harness: &Ui<'_>| shown(harness).table.iter().map(|g| g.rows.len()).sum::<usize>();
    let before = rows(&harness);
    click(&mut harness, "Verstorbene");
    assert_eq!(rows(&harness), before - 5, "the four grandparents and the uncle");
    click(&mut harness, "Verstorbene");
    assert_eq!(rows(&harness), before);
    // The same time as a year instead of an age.
    click(&mut harness, "Kalenderjahr");
    assert_eq!(shown(&harness).title, "Karl Baumgartner im Jahr 1880");
    assert_eq!(shown(&harness).when, When::Year(1880));
    // A click on the circle of his wife shows her fields; the same year can then be seen
    // through her eyes.
    let wife = view.people.iter().find(|p| p.given == "Rosalia").unwrap().clone();
    let point = app(&harness).chart_point(&wife.xref).expect("the wife has a circle");
    click_at(&mut harness, point, 1);
    assert_eq!(app(&harness).shown_person(), Some(wife.xref.as_str()));
    assert_eq!(harness.get_by_role_and_label(INPUT, "Vornamen").value().as_deref(), Some("Rosalia"));
    click(&mut harness, "Aus der Sicht von Rosalia");
    assert_eq!(app(&harness).view, View::Chart(ChartKind::Lebenswelt, wife.xref.clone()));
    assert_eq!(shown(&harness).title, "Rosalia Nagy im Jahr 1880");
    assert!(shown(&harness).people.iter().any(|p| p.xref == karl && p.relation == "Ehemann"));
    // The circle is written like every chart.
    let dir = std::env::temp_dir().join(format!("treecraft-lw-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("lebenswelt.svg");
    app(&harness).write_chart(treecraft::ui::ChartFormat::Svg, &path).unwrap();
    let svg = std::fs::read_to_string(&path).unwrap();
    assert!(svg.contains("<circle") && svg.contains("Rosalia"));
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(exported(&harness), DEMO_GEDCOM, "looking changes nothing");
}

/// Leaves the field that has the keyboard, so that its row is saved.
fn leave(harness: &mut Ui<'_>) {
    harness.get_by_role_and_label(INPUT, "Vornamen").focus();
    harness.run_steps(4);
}

fn open_person(harness: &mut Ui<'_>, name: &str) {
    click(harness, "Beispielbaum laden");
    click(harness, "Personen  ·  33");
    click(harness, name);
}

#[test]
fn an_occupation_gets_its_dates_later() {
    let mut harness = harness();
    open_person(&mut harness, "Baumgartner, Karl");
    // Karl's occupation is there without a date: date and place can be added.
    assert_eq!(harness.get_by_role_and_label(INPUT, "Beruf").value().as_deref(), Some("Buchhalter"));
    type_into(&mut harness, "Beruf: Datum", "von 1875 bis 1910");
    leave(&mut harness);
    type_into(&mut harness, "Beruf: Ort", "Prag");
    leave(&mut harness);
    assert!(export_text(&harness).contains("1 OCCU Buchhalter\n2 DATE FROM 1875 TO 1910\n2 PLAC Prag\n"));
    shot(&mut harness, "70-beruf-mit-datum");
    click(&mut harness, "Rückgängig");
    click(&mut harness, "Rückgängig");
    assert_eq!(exported(&harness), DEMO_GEDCOM);
    // Somebody without an occupation: the fields for date and place come with the first letter.
    click(&mut harness, "Personen  ·  33");
    click(&mut harness, "Baumgartner, Lena");
    assert!(harness.query_by_role_and_label(INPUT, "Beruf: Datum").is_none());
    type_into(&mut harness, "Beruf", "Ä");
    assert!(harness.query_by_role_and_label(INPUT, "Beruf: Datum").is_some());
}

#[test]
fn a_source_is_cited_described_and_removed_at_a_fact() {
    use egui::accesskit::Role;
    let mut harness = harness();
    open_person(&mut harness, "Baumgartner, Karl");
    let facts = |harness: &Ui<'_>| export_text(harness).split("0 @I10@ INDI").nth(1).unwrap().split("\n0 ").next().unwrap().to_string();
    assert!(!facts(&harness).contains("1 OCCU Buchhalter\n2 SOUR"));
    // Choosing a source at the occupation opens page and words at once.
    click(&mut harness, "Quelle angeben: Beruf");
    harness.get_all_by_label_contains("(S2)").next().unwrap().click();
    harness.run_steps(4);
    assert!(facts(&harness).contains("1 OCCU Buchhalter\n2 SOUR @S2@\n"));
    assert!(harness.get_by_role_and_label(INPUT, "Beruf: Fundstelle").is_focused(), "the page comes next");
    harness.event(egui::Event::Text("S. 44".into()));
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::MultilineTextInput, "Beruf: Wortlaut").focus();
    harness.run_steps(2);
    harness.event(egui::Event::Text("Karl B., Buchhalter".into()));
    harness.run_steps(3);
    shot(&mut harness, "71-quelle-offen");
    leave(&mut harness);
    assert!(facts(&harness).contains("1 OCCU Buchhalter\n2 SOUR @S2@\n3 PAGE S. 44\n3 DATA\n4 TEXT Karl B., Buchhalter\n"), "{}", facts(&harness));
    // Another fact: the source used last is offered directly.
    let title = app(&harness).tree.as_ref().unwrap().title("S2");
    click(&mut harness, "Quelle angeben: Tod");
    shot(&mut harness, "72-quelle-vorschlag");
    click(&mut harness, &title);
    let death = facts(&harness).split("1 DEAT").nth(1).unwrap().split("\n1 ").next().unwrap().to_string();
    assert!(death.contains("2 SOUR @S2@"), "{death}");
    // Removed at this fact only; the source itself stays.
    click(&mut harness, "Entfernen");
    let death = facts(&harness).split("1 DEAT").nth(1).unwrap().split("\n1 ").next().unwrap().to_string();
    assert!(!death.contains("@S2@"), "{death}");
    assert!(app(&harness).tree.as_ref().unwrap().get("S2").is_some());
    while exported(&harness) != DEMO_GEDCOM {
        click(&mut harness, "Rückgängig");
    }
}

#[test]
fn the_ways_to_write_a_date_are_shown_after_a_while() {
    let mut harness = harness();
    open_person(&mut harness, "Baumgartner, Lena");
    harness.get_by_role_and_label(INPUT, "Tod: Datum").focus();
    harness.run_steps(3);
    assert!(harness.query_by_label("um 1850").is_none(), "not at once");
    harness.run_steps(10);
    assert!(harness.query_by_label("um 1850").is_some() && harness.query_by_label("von 1850 bis 1860").is_some());
    shot(&mut harness, "73-datumshilfe");
    // A click takes the line; the keyboard stays in the field and nothing is saved yet.
    let line = harness.get_by_label("nach 1850").rect().center();
    click_at(&mut harness, line, 1);
    assert_eq!(harness.get_by_role_and_label(INPUT, "Tod: Datum").value().as_deref(), Some("nach 1850"));
    assert!(harness.get_by_role_and_label(INPUT, "Tod: Datum").is_focused());
    assert_eq!(exported(&harness), DEMO_GEDCOM);
    leave(&mut harness);
    assert!(export_text(&harness).contains("2 DATE AFT 1850\n"));
    assert!(harness.query_by_label("um 1850").is_none(), "the help goes with the keyboard");
}

#[test]
fn the_gedcom_text_stands_in_for_the_fields() {
    let mut harness = harness();
    open_person(&mut harness, "Baumgartner, Karl");
    let raw = |harness: &Ui<'_>, start: &str| harness.query_all_by_label_contains(start).next().is_some();
    assert!(!raw(&harness, "0 @I10@ INDI"));
    click(&mut harness, "GEDCOM");
    shot(&mut harness, "74-gedcom-im-detail");
    assert!(raw(&harness, "0 @I10@ INDI"));
    assert!(harness.query_by_role_and_label(INPUT, "Vornamen").is_none());
    // The family is one click away, and the choice stays for the next person.
    let fam = app(&harness).tree.as_ref().unwrap().partner_families("I10")[0].0.clone();
    click(&mut harness, &format!("Eigene Familie {fam}"));
    assert!(raw(&harness, &format!("0 @{fam}@ FAM")));
    harness.get_by_role_and_label(egui::accesskit::Role::Button, "Rosalia Nagy 1855–1930").click();
    harness.run_steps(4);
    let wife = app(&harness).shown_person().unwrap().to_string();
    assert!(raw(&harness, &format!("0 @{wife}@ INDI")));
    click(&mut harness, "Bearbeiten …");
    assert_eq!(app(&harness).title(), "Rosalia Nagy");
    assert!(harness.query_by_role(egui::accesskit::Role::MultilineTextInput).is_some(), "the text can be changed on her page");
    assert_eq!(exported(&harness), DEMO_GEDCOM);
}

#[test]
fn arrows_lead_to_more_of_the_tree() {
    use treecraft::ui::{ChartKind, View};
    let mut harness = harness();
    open_person(&mut harness, "Baumgartner, Karl");
    let tree = app(&harness).tree.as_ref().unwrap();
    let child = tree.children("I10")[0].clone();
    let child_name = format!("{}  {}", tree.person_name(&child), tree.lifespan(&child));
    // Down again from an ancestor, in every chart of ancestors.
    for (view, kind) in [("Ahnentafel", ChartKind::Ancestors), ("Kompakte Ahnentafel", ChartKind::Compact), ("Fächer", ChartKind::Fan)] {
        harness.get_all_by_label(view).next().unwrap().click();
        harness.run_steps(4);
        assert_eq!(app(&harness).view, View::Chart(kind, "I10".into()));
        shot(&mut harness, &format!("75-pfeil-{}", view.to_lowercase().replace(' ', "-")));
        harness.get_by_label_contains("Weiter zu: Kinder").click();
        harness.run_steps(4);
        shot(&mut harness, &format!("76-pfeil-menue-{}", view.to_lowercase().replace(' ', "-")));
        click(&mut harness, child_name.trim());
        assert_eq!(app(&harness).view, View::Chart(kind, child.clone()), "{view}");
        click(&mut harness, "◀");
    }
    // Up from the root of the descendants.
    harness.get_all_by_label("Nachkommen").next().unwrap().click();
    harness.run_steps(4);
    shot(&mut harness, "75-pfeil-nachkommen");
    assert!(harness.query_by_label_contains("Weiter zu: Eltern").is_some());

    // The fields fold away for more room, and come back when somebody is entered.
    assert!(harness.query_by_role_and_label(INPUT, "Vornamen").is_some());
    click(&mut harness, "Angaben ausblenden");
    assert!(harness.query_by_role_and_label(INPUT, "Vornamen").is_none());
    shot(&mut harness, "77-angaben-ausgeblendet");
    click(&mut harness, "Angaben einblenden");
    assert!(harness.query_by_role_and_label(INPUT, "Vornamen").is_some());
}

#[test]
fn arrows_stand_where_the_ancestors_go_on() {
    // Eight generations in a line; the chart shows five.
    let mut text = "0 HEAD\n1 CHAR UTF-8\n".to_string();
    for i in 1..=8 {
        text += &format!("0 @I{i}@ INDI\n1 NAME Person{i} /Muster/\n1 SEX M\n");
        if i > 1 { text += &format!("1 FAMS @F{}@\n", i - 1); }
        if i < 8 { text += &format!("1 FAMC @F{i}@\n"); }
    }
    for i in 1..8 { text += &format!("0 @F{i}@ FAM\n1 HUSB @I{}@\n1 CHIL @I{i}@\n", i + 1); }
    text += "0 TRLR\n";
    let store = Store::open_in_memory().unwrap();
    store.import("t", "T", text.as_bytes(), "").unwrap();
    let mut harness = harness_with(store);
    for view in ["Ahnentafel", "Kompakte Ahnentafel"] {
        harness.get_all_by_label(view).next().unwrap().click();
        harness.run_steps(4);
        shot(&mut harness, &format!("78-weiter-{}", view.to_lowercase().replace(' ', "-")));
        click(&mut harness, "Weitere Vorfahren: Person5 Muster");
        assert!(matches!(&app(&harness).view, treecraft::ui::View::Chart(_, x) if x == "I5"), "{view}");
        click(&mut harness, "Weiter zu: Kinder");
        click(&mut harness, "Person4 Muster");
        click(&mut harness, "◀");
        click(&mut harness, "◀");
    }
}

#[test]
fn somebody_half_entered_is_not_lost_without_a_question() {
    let mut harness = harness();
    open_person(&mut harness, "Baumgartner, Karl");
    let person = |harness: &mut Ui<'_>, label: &str| {
        harness.get_by_role_and_label(egui::accesskit::Role::Button, label).click();
        harness.run_steps(4);
    };
    // An untouched form may go without a word.
    click(&mut harness, "+ Kind von Karl Baumgartner");
    person(&mut harness, "Rosalia Nagy 1855–1930");
    assert_eq!(app(&harness).tree.as_ref().unwrap().person_name(app(&harness).shown_person().unwrap()), "Rosalia Nagy");
    // With a name in it the program asks; going on typing is possible.
    person(&mut harness, "Karl Baumgartner 1850–1921");
    click(&mut harness, "+ Kind von Karl Baumgartner");
    harness.event(egui::Event::Text("Theodor".into()));
    harness.run_steps(3);
    person(&mut harness, "Rosalia Nagy 1855–1930");
    assert!(harness.query_by_label_contains("Theodor Baumgartner ist noch nicht angelegt").is_some());
    shot(&mut harness, "79-angefangene-person");
    click(&mut harness, "Weiter eingeben");
    assert_eq!(harness.get_by_role_and_label(INPUT, "Vornamen").value().as_deref(), Some("Theodor"));
    // Created on the way out: the next view comes after that.
    harness.get_all_by_label("Quellen  ·  3").next().unwrap().click();
    harness.run_steps(4);
    harness.get_all_by_label("Anlegen").last().unwrap().click();
    harness.run_steps(6);
    assert!(export_text(&harness).contains("1 NAME Theodor /Baumgartner/\n"));
    assert_eq!(app(&harness).title(), "Quellen");
    click(&mut harness, "Rückgängig");
    assert_eq!(exported(&harness), DEMO_GEDCOM);
    // The row for one more child is treated the same way.
    click(&mut harness, "Personen  ·  33");
    click(&mut harness, "Baumgartner, Karl");
    type_into(&mut harness, "Neues Kind: Vornamen", "Emil");
    person(&mut harness, "Rosalia Nagy 1855–1930");
    assert!(harness.query_by_label_contains("Emil ist noch nicht angelegt").is_some());
    click(&mut harness, "Verwerfen");
    assert_eq!(app(&harness).tree.as_ref().unwrap().person_name(app(&harness).shown_person().unwrap()), "Rosalia Nagy");
    assert_eq!(exported(&harness), DEMO_GEDCOM);
}

#[test]
fn fitting_shows_everybody_of_a_large_family() {
    let mut text = "0 HEAD\n1 CHAR UTF-8\n0 @V@ INDI\n1 NAME Vater /Muster/\n1 SEX M\n1 FAMS @F@\n".to_string();
    for i in 1..=14 { text += &format!("0 @K{i}@ INDI\n1 NAME Kind{i} /Muster/\n1 FAMC @F@\n"); }
    text += "0 @F@ FAM\n1 HUSB @V@\n";
    for i in 1..=14 { text += &format!("1 CHIL @K{i}@\n"); }
    text += "0 TRLR\n";
    let store = Store::open_in_memory().unwrap();
    let id = store.import("t", "T", text.as_bytes(), "").unwrap().tree_id;
    store.set_setting(&format!("focus_{id}"), "K14").unwrap();
    let mut harness = harness_with(store);
    assert_eq!(app(&harness).shown_person(), Some("K14"));
    click(&mut harness, "Einpassen");
    shot(&mut harness, "80-grosse-familie");
    for i in 1..=14 {
        assert!(harness.query_by_role_and_label(egui::accesskit::Role::Button, &format!("Kind{i} Muster")).is_some(), "Kind{i} is in the picture");
    }
}
