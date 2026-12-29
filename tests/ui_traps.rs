//! Traps for the person at the window: typed text that gets lost, clicks that hit the wrong
//! person, questions that cannot be answered, lists that hide something without telling.

mod common;

use common::*;
use egui_kittest::kittest::Queryable;
use treecraft::model::RecordType;
use treecraft::store::Store;
use treecraft::ui::{Action, DEMO_GEDCOM, View};

const TWO_SOURCES: &str = "0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Eva /Muster/\n1 SEX F\n1 SOUR @S1@\n1 FAMS @F1@\n0 @I2@ INDI\n1 NAME Adam /Muster/\n1 SEX M\n1 FAMS @F1@\n\
    0 @F1@ FAM\n1 HUSB @I2@\n1 WIFE @I1@\n0 @S1@ SOUR\n1 TITL Taufbuch\n0 @S2@ SOUR\n1 TITL Sterbebuch\n0 TRLR\n";

fn demo<'a>() -> Ui<'a> {
    demo_at(0.25)
}

/// `step` is the time between two frames: short, so that two clicks make a double click.
fn demo_at<'a>(step: f32) -> Ui<'a> {
    let store = Store::open_in_memory().unwrap();
    store.import("Beispiel", "Beispiel", DEMO_GEDCOM, "").unwrap();
    window(store, egui::Theme::Dark, egui::vec2(1320.0, 860.0), step)
}

/// The page of a record with its fields open for editing.
fn editing<'a>(gedcom: &str, xref: &str) -> Ui<'a> {
    let mut h = harness_of(gedcom);
    act(&mut h, Action::Page(xref.into()));
    click(&mut h, "Bearbeiten");
    h
}

/// Asks the window to close like the red button does.
fn close_window(h: &mut Ui<'_>) {
    h.input_mut().viewports.get_mut(&egui::ViewportId::ROOT).unwrap().events.push(egui::ViewportEvent::Close);
    h.step();
    h.input_mut().viewports.get_mut(&egui::ViewportId::ROOT).unwrap().events.clear();
    h.run_steps(3);
}

// ----- typed text -----

#[test]
fn closing_the_window_asks_about_unsaved_changes() {
    let mut h = editing(TWO_SOURCES, "S1");
    // (The title of a source is a field of several lines.)
    h.get_all_by_role(egui::accesskit::Role::MultilineTextInput).next().unwrap().focus();
    h.run_steps(2);
    h.event(egui::Event::Text("Neues ".into()));
    h.run_steps(3);
    close_window(&mut h);
    assert!(has(&h, "Änderungen sichern?"), "the program asks before the text is lost");
    click(&mut h, "Abbrechen");
    assert!(has(&h, "noch nicht gesichert"), "and the text is still there");
}

#[test]
fn a_new_person_does_not_throw_away_what_is_being_edited() {
    let mut h = editing("0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Eva /Muster/\n1 OCCU Lehrerin\n0 TRLR\n", "I1");
    retype(&mut h, "Lehrerin", "Schulleiterin");
    click(&mut h, "+ Person");
    assert!(has(&h, "Änderungen sichern?"));
    h.get_all_by_label("Sichern").last().unwrap().click();
    h.run_steps(4);
    assert!(export_text(&h).contains("1 OCCU Schulleiterin"));
    assert!(has(&h, "Neue Person"), "then it goes on with what was wanted");
}

#[test]
fn the_fields_do_not_replace_a_changed_text() {
    let mut h = harness_of(TWO_SOURCES);
    act(&mut h, Action::Page("S1".into()));
    click(&mut h, "GEDCOM-Text");
    h.get_all_by_role(egui::accesskit::Role::MultilineTextInput).next().unwrap().focus();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(2);
    h.event(egui::Event::Text("0 @S1@ SOUR\n1 TITL Neues Taufbuch\n".into()));
    h.run_steps(3);
    click(&mut h, "Bearbeiten");
    assert!(has(&h, "Änderungen sichern?"));
    h.get_all_by_label("Sichern").last().unwrap().click();
    h.run_steps(4);
    assert!(export_text(&h).contains("1 TITL Neues Taufbuch"));
}

#[test]
fn a_text_that_cannot_be_saved_is_not_asked_about_forever() {
    let mut h = harness_of(TWO_SOURCES);
    act(&mut h, Action::Page("S1".into()));
    click(&mut h, "GEDCOM-Text");
    h.get_all_by_role(egui::accesskit::Role::MultilineTextInput).next().unwrap().focus();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(2);
    h.event(egui::Event::Text("0 @S1@ SOUR\n5 Unsinn".into()));
    h.run_steps(3);
    side(&mut h, "Statistik");
    h.get_all_by_label("Sichern").last().unwrap().click();
    h.run_steps(4);
    assert!(!has(&h, "Änderungen sichern?"), "the question is answered");
    assert_eq!(app(&h).view, View::Record("S1".into()), "the page stays");
    assert!(has(&h, "Zeile 2"), "and says what is wrong");
}

#[test]
fn undo_is_not_taken_back_by_an_open_form() {
    let mut h = editing("0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Eva /Muster/\n1 OCCU Lehrerin\n1 RELI alt\n0 TRLR\n", "I1");
    retype(&mut h, "Lehrerin", "Bäuerin");
    click(&mut h, "Sichern");
    click(&mut h, "Bearbeiten");
    click(&mut h, "Rückgängig");
    assert!(export_text(&h).contains("1 OCCU Lehrerin"));
    // The fields show the record as it is now; saving another line keeps the undone one.
    retype(&mut h, "alt", "neu");
    click(&mut h, "Sichern");
    let text = export_text(&h);
    assert!(text.contains("1 OCCU Lehrerin") && text.contains("1 RELI neu"), "{text}");
}

#[test]
fn discarding_asks_because_it_cannot_be_undone() {
    let mut h = editing("0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Eva /Muster/\n1 OCCU Lehrerin\n0 TRLR\n", "I1");
    retype(&mut h, "Lehrerin", "Bäuerin");
    click(&mut h, "Verwerfen");
    assert!(has(&h, "Änderungen verwerfen?"));
    click(&mut h, "Abbrechen");
    assert!(h.get_all_by_role(INPUT).any(|n| n.value().as_deref() == Some("Bäuerin")));
    click(&mut h, "Verwerfen");
    h.get_all_by_label("Verwerfen").last().unwrap().click();
    h.run_steps(4);
    assert!(export_text(&h).contains("1 OCCU Lehrerin") && !has(&h, "noch nicht gesichert"));
}

#[test]
fn a_click_beside_the_dialog_does_not_lose_the_new_person() {
    let mut h = demo();
    side(&mut h, "Personen  ·  33");
    h.get_all_by_label("+ Person").next().unwrap().click();
    h.run_steps(4);
    h.event(egui::Event::Text("Theodor".into()));
    h.run_steps(3);
    mouse(&mut h, egui::pos2(1200.0, 780.0), 1);
    assert!(h.get_all_by_role(INPUT).any(|n| n.value().as_deref() == Some("Theodor")), "the dialog and its text are still there");
    press(&mut h, egui::Key::Escape);
    assert!(!h.get_all_by_role(INPUT).any(|n| n.value().as_deref() == Some("Theodor")), "Esc closes it");
}

// ----- clicks -----

#[test]
fn a_double_click_in_a_list_opens_the_person_of_that_row() {
    let mut h = demo_at(0.05);
    let rows: Vec<String> = app(&h).tree.as_ref().unwrap().of_type(RecordType::Individual).map(|r| r.xref().to_string()).collect();
    for xref in rows {
        act(&mut h, Action::Go(View::List(RecordType::Individual)));
        h.run_steps(20);
        let Some(pos) = h.query_all_by_label(&xref).map(|n| n.rect().center()).find(|p| p.y < 820.0) else { continue };
        // On the name: there the tree of the workspace appears under the mouse.
        mouse(&mut h, egui::pos2(300.0, pos.y), 2);
        assert_eq!(app(&h).view, View::Workspace(xref.clone()), "a double click is one click");
        assert_eq!(app(&h).shown_person(), Some(xref.as_str()));
        assert!(!h.query_by_role_and_label(BUTTON, "Anlegen").is_some(), "nobody new is started by the second click ({xref})");
        act(&mut h, Action::Go(View::List(RecordType::Individual)));
    }
}

#[test]
fn a_double_click_on_a_button_leaves_its_question_open() {
    let mut h = demo_at(0.05);
    act(&mut h, Action::Page("I10".into()));
    let pos = h.get_by_role_and_label(BUTTON, "Löschen").rect().center();
    mouse(&mut h, pos, 2);
    assert!(has(&h, "Person löschen?"));
    assert_eq!(app(&h).tree.as_ref().unwrap().count(RecordType::Individual), 33);
}

#[test]
fn enter_answers_a_question_but_never_deletes_a_tree() {
    let mut h = demo();
    act(&mut h, Action::Page("I31".into()));
    click(&mut h, "Löschen");
    press(&mut h, egui::Key::Enter);
    assert_eq!(app(&h).tree.as_ref().unwrap().count(RecordType::Individual), 32, "can be undone, so Enter is enough");
    act(&mut h, Action::Go(View::Trees));
    click(&mut h, "Löschen …");
    assert!(has(&h, "nicht zurücknehmen"));
    press(&mut h, egui::Key::Enter);
    assert_eq!(app(&h).trees.len(), 1, "a whole tree needs a click on „Endgültig löschen“");
    act(&mut h, Action::Go(View::Trees));
    if !has(&h, "Endgültig löschen") {
        click(&mut h, "Löschen …");
    }
    click(&mut h, "Endgültig löschen");
    assert!(app(&h).trees.is_empty());
}

#[test]
fn a_new_source_that_is_given_up_leaves_nothing_behind() {
    let mut h = harness_of(TWO_SOURCES);
    side(&mut h, "Quellen  ·  2");
    click(&mut h, "+ Quelle");
    assert!(has(&h, "Bearbeiten"));
    click(&mut h, "Schließen");
    assert_eq!(export_text(&h), TWO_SOURCES, "no empty source stays in the tree");
    assert_eq!(app(&h).view, View::List(RecordType::Source));
    // Going somewhere else instead of closing is the same.
    click(&mut h, "+ Quelle");
    side(&mut h, "Statistik");
    assert_eq!(export_text(&h), TWO_SOURCES);
    // One with a title stays.
    side(&mut h, "Quellen  ·  2");
    click(&mut h, "+ Quelle");
    click(&mut h, "+ Zeile hinzufügen");
    click(&mut h, "Titel");
    h.get_all_by_role(egui::accesskit::Role::MultilineTextInput).next().unwrap().focus();
    h.run_steps(2);
    h.event(egui::Event::Text("Matrikel".into()));
    h.run_steps(3);
    click(&mut h, "Sichern");
    side(&mut h, "Statistik");
    assert!(export_text(&h).contains("1 TITL Matrikel"));
}

#[test]
fn a_new_family_starts_where_its_members_are_added() {
    let mut h = harness_of(TWO_SOURCES);
    side(&mut h, "Familien  ·  1");
    click(&mut h, "+ Familie");
    assert!(h.query_by_role_and_label(BUTTON, "+ Partner").is_some() && h.query_by_role_and_label(BUTTON, "+ Kind").is_some());
}

// ----- the text of a record -----

#[test]
fn the_reference_of_a_record_cannot_be_broken_in_its_text() {
    let mut h = harness_of(TWO_SOURCES);
    for first in ["0 SOUR", "0 @S9@ SOUR", "0 @S2@ SOUR"] {
        act(&mut h, Action::Page("S1".into()));
        click(&mut h, "GEDCOM-Text");
        h.get_all_by_role(egui::accesskit::Role::MultilineTextInput).next().unwrap().focus();
        h.run_steps(2);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run_steps(2);
        h.event(egui::Event::Text(format!("{first}\n1 TITL Taufbuch\n")));
        h.run_steps(3);
        click(&mut h, "Sichern");
        assert_eq!(export_text(&h), TWO_SOURCES, "{first}: Eva cites @S1@");
        assert!(has(&h, "@S1@"), "{first}: the message names the reference");
        act(&mut h, Action::CancelEdit);
        act(&mut h, Action::Go(View::Home));
    }
}

#[test]
fn a_name_without_slashes_is_pointed_out_and_the_parts_follow_each_other() {
    let gedcom = "0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Eva /Muster/\n2 GIVN Eva\n2 SURN Muster\n0 TRLR\n";
    let mut h = editing(gedcom, "I1");
    // The surname below the name: the name itself follows.
    retype(&mut h, "Muster", "Probe");
    click(&mut h, "Sichern");
    assert!(export_text(&h).contains("1 NAME Eva /Probe/\n2 GIVN Eva\n2 SURN Probe\n"), "{}", export_text(&h));
    click(&mut h, "Bearbeiten");
    retype(&mut h, "Eva /Probe/", "Eva Probe");
    assert!(has(&h, "Schrägstriche"), "the surname would be missing in every list");
}

// ----- several trees -----

#[test]
fn the_same_file_twice_is_asked_about_and_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("familie.ged");
    std::fs::write(&path, TWO_SOURCES).unwrap();
    let mut h = harness();
    act(&mut h, Action::Import(path.clone()));
    assert_eq!(app(&h).trees.len(), 1);
    act(&mut h, Action::Import(path.clone()));
    assert_eq!(app(&h).trees.len(), 1);
    assert!(has(&h, "schon importiert"), "the file is in the program already");
    click(&mut h, "Abbrechen");
    act(&mut h, Action::Import(path));
    click(&mut h, "Noch einmal importieren");
    let titles: Vec<&str> = app(&h).trees.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(titles, ["familie", "familie 2"], "two trees never look the same in the list");
    act(&mut h, Action::NewTree);
    act(&mut h, Action::NewTree);
    let mut titles: Vec<&str> = app(&h).trees.iter().map(|t| t.title.as_str()).collect();
    titles.dedup();
    assert_eq!(titles.len(), 4, "{titles:?}");
}

#[test]
fn junk_is_refused_and_the_open_tree_stays() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = harness_of(TWO_SOURCES);
    for (name, bytes) in [("bild.ged", &b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"[..]), ("leer.ged", b""), ("brief.ged", b"Liebe Tante,\nviele Gruesse\n")] {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        act(&mut h, Action::Import(path));
        assert_eq!(app(&h).trees.len(), 1, "{name}");
        assert!(app(&h).status_text().is_some_and(|t| t.contains("keine GEDCOM") || t.contains("Die Datei ist leer")), "{name}: {:?}", app(&h).status_text());
        assert_eq!(export_text(&h), TWO_SOURCES);
    }
    act(&mut h, Action::Import(dir.path().join("fehlt.ged")));
    assert!(app(&h).status_text().unwrap().contains("fehlt.ged"));
}

#[test]
fn an_export_that_fails_leaves_the_old_file_alone() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = harness_of(TWO_SOURCES);
    let id = app(&h).trees[0].id;
    let path = dir.path().join("a.ged");
    std::fs::write(&path, "alt").unwrap();
    act(&mut h, Action::Export { tree: id, utf8: false, path: path.clone() });
    assert_eq!(std::fs::read_to_string(&path).unwrap(), TWO_SOURCES);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "no other file is left in the folder");
    act(&mut h, Action::Export { tree: id, utf8: false, path: dir.path().join("gibt/es/nicht.ged") });
    assert!(app(&h).status_text().unwrap().contains("konnte nicht geschrieben werden"));
}

#[test]
fn another_tree_starts_without_the_filters_of_the_last_one() {
    let store = Store::open_in_memory().unwrap();
    store.import("a", "A", DEMO_GEDCOM, "").unwrap();
    let b = store.import("b", "B", TWO_SOURCES.as_bytes(), "").unwrap().tree_id;
    let mut h = harness_with(store);
    side(&mut h, "Personen  ·  33");
    h.get_all_by_role(INPUT).last().unwrap().focus();
    h.run_steps(2);
    h.event(egui::Event::Text("Karl".into()));
    h.run_steps(3);
    act(&mut h, Action::OpenTree(b));
    side(&mut h, "Personen  ·  2");
    assert!(has(&h, "Muster, Eva"), "the list of the other tree is not filtered by „Karl“");
}

// ----- lists that hide something -----

#[test]
fn an_empty_list_says_that_the_filter_hides_the_rest() {
    let mut h = demo();
    side(&mut h, "Personen  ·  33");
    h.get_all_by_role(INPUT).last().unwrap().focus();
    h.run_steps(2);
    h.event(egui::Event::Text("Xaverl".into()));
    h.run_steps(3);
    assert!(has(&h, "0 von 33"));
    click(&mut h, "Filter löschen");
    assert!(has(&h, "33 Einträge") && has(&h, "Baumgartner, Karl"));
    side(&mut h, "Prüfung");
    for level in ["Fehler (", "Warnung (", "Hinweis ("] {
        h.get_by_label_contains(level).click();
        h.run_steps(3);
    }
    click(&mut h, "Alles zeigen");
    assert!(!has(&h, "Alles zeigen"));
}

// ----- places -----

const VILLAGE: &str = "0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Eva /Muster/\n1 BIRT\n2 PLAC Erfundendorf, Musterland\n1 DEAT\n2 PLAC Probstadt, Musterland\n0 TRLR\n";

fn village<'a>() -> Ui<'a> {
    let mut h = harness_of(VILLAGE);
    side(&mut h, "Orte");
    click(&mut h, "Erfundendorf, Musterland");
    h
}

fn coordinates(h: &Ui<'_>, name: &str) -> Option<(f64, f64)> {
    app(h).store.locations().unwrap().iter().find(|l| l.name == name).and_then(|l| l.lat.zip(l.lon))
}

#[test]
fn coordinates_can_be_pasted_and_written_the_german_way() {
    let mut h = village();
    // Both numbers at once, as map programs give them.
    h.get_by_role_and_label(INPUT, "Breite").focus();
    h.run_steps(2);
    h.event(egui::Event::Paste("48.30639, 14.28611".into()));
    h.run_steps(3);
    assert_eq!(h.get_by_role_and_label(INPUT, "Breite").value().as_deref(), Some("48.30639"));
    assert_eq!(h.get_by_role_and_label(INPUT, "Länge").value().as_deref(), Some("14.28611"));
    press(&mut h, egui::Key::Enter);
    assert_eq!(coordinates(&h, "Erfundendorf"), Some((48.30639, 14.28611)), "Enter saves");
    // "O" for Ost.
    let shown = h.get_by_role_and_label(INPUT, "Länge").value().unwrap();
    retype(&mut h, &shown, "O 14,5°");
    click(&mut h, "Sichern");
    assert_eq!(coordinates(&h, "Erfundendorf"), Some((48.30639, 14.5)));
    let shown = h.get_by_role_and_label(INPUT, "Breite").value().unwrap();
    retype(&mut h, &shown, "148");
    assert!(has(&h, "−90 bis 90"), "a wrong number is named");
    press(&mut h, egui::Key::Enter);
    assert_eq!(coordinates(&h, "Erfundendorf"), Some((48.30639, 14.5)), "and not saved");
}

#[test]
fn typed_coordinates_wait_until_the_place_is_shown_again() {
    let mut h = village();
    type_into(&mut h, "Breite", "48.3");
    click(&mut h, "Probstadt, Musterland");
    assert_eq!(h.get_by_role_and_label(INPUT, "Breite").value().unwrap_or_default(), "", "every place has its own fields");
    assert!(app(&h).status_text().is_some_and(|s| s.contains("noch nicht gesichert")), "{:?}", app(&h).status_text());
    h.get_all_by_label("Erfundendorf, Musterland").next().unwrap().click();
    h.run_steps(4);
    assert_eq!(h.get_by_role_and_label(INPUT, "Breite").value().as_deref(), Some("48.3"));
}

#[test]
fn removing_coordinates_asks_because_it_cannot_be_undone() {
    let mut h = village();
    type_into(&mut h, "Breite", "48.3 14.2");
    press(&mut h, egui::Key::Enter);
    assert!(coordinates(&h, "Erfundendorf").is_some());
    click(&mut h, "Entfernen");
    assert!(coordinates(&h, "Erfundendorf").is_some() && has(&h, "nicht zurücknehmen"));
    h.get_all_by_label("Entfernen").last().unwrap().click();
    h.run_steps(4);
    assert!(coordinates(&h, "Erfundendorf").is_none());
}

#[test]
fn a_table_of_places_does_not_replace_coordinates_without_asking() {
    let mut h = village();
    type_into(&mut h, "Breite", "48.3 14.2");
    press(&mut h, egui::Key::Enter);
    // The example tree brings places of its own; those that are known stay as they are.
    let store = &app(&h).store;
    store.set_location(&["Österreich".to_string(), "Wien".to_string()], Some((1.0, 2.0))).unwrap();
    act(&mut h, Action::LoadDemo);
    assert_eq!(coordinates(&h, "Wien"), Some((1.0, 2.0)));
    assert_eq!(coordinates(&h, "Erfundendorf"), Some((48.3, 14.2)));
}

// ----- a second program -----

/// A window and a second connection to the same database.
fn with_second_program(name: &str, gedcom: &str) -> (Ui<'static>, Store, i64, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("treecraft-traps-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("t.sqlite");
    let store = Store::open(&file).unwrap();
    let id = store.import("t", "T", gedcom.as_bytes(), "").unwrap().tree_id;
    (harness_with(store), Store::open(&file).unwrap(), id, dir)
}

const ONE_PERSON: &str = "0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Eva /Muster/\n1 OCCU Lehrerin\n0 TRLR\n";

#[test]
fn saving_a_record_does_not_wipe_out_what_another_program_wrote() {
    let (mut h, other, id, dir) = with_second_program("both", ONE_PERSON);
    act(&mut h, Action::Page("I1".into()));
    click(&mut h, "Bearbeiten");
    retype(&mut h, "Lehrerin", "Bäuerin");
    let mut tree = other.load(id).unwrap();
    treecraft::edit::update_record(&other, &mut tree, "I1", "Religion", |node, eol| node.children.push(treecraft::gedcom::Node::new(1, "RELI", "ev.").with_eol(eol))).unwrap();
    h.run_steps(12);
    click(&mut h, "Sichern");
    assert!(export_text(&h).contains("1 RELI ev."), "nothing is overwritten without a question");
    assert!(has(&h, "inzwischen von einem anderen Programm geändert"));
    assert!(has(&h, "Rückgängig“ holt sie zurück"));
    click(&mut h, "Trotzdem sichern");
    assert!(export_text(&h).contains("1 OCCU Bäuerin"));
    drop(h);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_record_deleted_elsewhere_is_not_offered_for_saving() {
    let (mut h, other, id, dir) = with_second_program("gone", ONE_PERSON);
    act(&mut h, Action::Page("I1".into()));
    click(&mut h, "Bearbeiten");
    retype(&mut h, "Lehrerin", "Bäuerin");
    let mut tree = other.load(id).unwrap();
    treecraft::edit::delete_record(&other, &mut tree, "I1").unwrap();
    h.run_steps(12);
    assert!(app(&h).status_text().is_some_and(|t| t.contains("gelöscht")), "{:?}", app(&h).status_text());
    act(&mut h, Action::Go(View::Stats));
    assert!(!has(&h, "Änderungen sichern?"));
    drop(h);
    let _ = std::fs::remove_dir_all(dir);
}

// ----- the window -----

#[test]
fn leaving_through_the_menu_keeps_what_was_typed() {
    let mut h = editing("0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Eva /Muster/\n1 OCCU Lehrerin\n0 TRLR\n", "I1");
    retype(&mut h, "Lehrerin", "Bäuerin");
    // "Quit" of the menu ends the program without asking the window.
    eframe::App::on_exit(h.state_mut().as_mut().unwrap());
    assert!(export_text(&h).contains("1 OCCU Bäuerin"));
}

#[test]
fn a_long_message_leaves_its_close_button_in_the_window() {
    let mut h = window(Store::open_in_memory().unwrap(), egui::Theme::Light, egui::vec2(900.0, 600.0), 0.25);
    act(&mut h, Action::Error(format!("/Users/jemand/{}/familie.ged konnte nicht gelesen werden", "sehr langer Ordner/".repeat(20))));
    let close = h.get_by_label("×").rect();
    assert!(close.right() < 900.0, "{close:?}");
    click(&mut h, "×");
    assert!(app(&h).status_text().is_none());
}

#[test]
fn back_and_forward_work_on_a_german_keyboard() {
    let mut h = demo();
    let first = app(&h).view.clone();
    act(&mut h, Action::Go(View::Stats));
    // The keys that carry Ö and Ä.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Semicolon);
    h.run_steps(3);
    assert_eq!(app(&h).view, first);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Quote);
    h.run_steps(3);
    assert_eq!(app(&h).view, View::Stats);
    // And the arrows, which every keyboard has.
    h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::ArrowLeft);
    h.run_steps(3);
    assert_eq!(app(&h).view, first);
    h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::ArrowRight);
    h.run_steps(3);
    assert_eq!(app(&h).view, View::Stats);
}

#[test]
fn renaming_works_with_the_keyboard_alone() {
    let mut h = demo();
    act(&mut h, Action::Go(View::Trees));
    click(&mut h, "Umbenennen …");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(2);
    h.event(egui::Event::Text("Meine Familie".into()));
    h.run_steps(3);
    press(&mut h, egui::Key::Enter);
    assert_eq!(app(&h).trees[0].title, "Meine Familie");
    assert!(!has(&h, "Stammbaum umbenennen"));
}

#[test]
fn a_title_typed_for_one_tree_is_not_printed_on_another() {
    let store = Store::open_in_memory().unwrap();
    store.import("a", "A", DEMO_GEDCOM, "").unwrap();
    let b = store.import("b", "B", TWO_SOURCES.as_bytes(), "").unwrap().tree_id;
    let mut h = harness_with(store);
    act(&mut h, Action::Go(View::Print(treecraft::ui::PrintKind::Engraving, "I10".into())));
    type_into(&mut h, "Titel", "Die Baumgartners");
    press(&mut h, egui::Key::Enter);
    act(&mut h, Action::OpenTree(b));
    act(&mut h, Action::Go(View::Print(treecraft::ui::PrintKind::Engraving, "I1".into())));
    assert!(!h.get_all_by_role(INPUT).any(|n| n.value().as_deref() == Some("Die Baumgartners")));
}

const LONG_NAMES: &str = "0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Maximilian Ferdinand Leopold Amadeus Balthasar /von und zu Unterhinterobergrünwaldkirchenbach-Schrattenthal/\n1 SEX M\n1 BIRT\n2 DATE 12 MAR 1850\n\
    2 PLAC Sankt Bartholomä bei Unterhinterobergrünwaldkirchenbach, Bezirkshauptmannschaft Hintertupfing an der Schrattenthaler Ache, Kronland Erfundenien, Musterreich\n1 OCCU k. k. Oberhofkanzleiratsstellvertretersgehilfe außer Dienst\n1 FAMS @F1@\n1 SOUR @S1@\n1 OBJE @M1@\n\
    0 @I2@ INDI\n1 NAME Maximilian /von und zu Unterhinterobergrünwaldkirchenbach-Schrattenthal/\n1 SEX M\n1 FAMC @F1@\n0 @I3@ INDI\n1 NAME Maximilian /von und zu Unterhinterobergrünwaldkirchenbach-Schrattenthal/\n1 SEX M\n0 @F1@ FAM\n1 HUSB @I1@\n1 CHIL @I2@\n\
    0 @S1@ SOUR\n1 TITL Tauf-, Trauungs- und Sterbebuch der Pfarre Sankt Bartholomä bei Unterhinterobergrünwaldkirchenbach, Band XXVII, 1849 bis 1851\n0 @M1@ OBJE\n1 FILE /gibt/es/nicht/bild.jpg\n1 TITL Ein Bild\n0 TRLR\n";

/// Goes through the views and checks that no button lies outside of the window. With
/// `TREECRAFT_TEST_OUT` there is a picture of each.
#[test]
fn every_button_is_inside_a_small_window() {
    use egui_kittest::kittest::NodeT;
    use treecraft::ui::{ChartKind, PrintKind};
    let mut outside = Vec::new();
    for (name, gedcom) in [("beispiel", DEMO_GEDCOM), ("lang", LONG_NAMES.as_bytes())] {
        for (size, theme) in [(egui::vec2(900.0, 600.0), egui::Theme::Light), (egui::vec2(980.0, 600.0), egui::Theme::Dark), (egui::vec2(1700.0, 1000.0), egui::Theme::Light)] {
            let store = Store::open_in_memory().unwrap();
            store.import("t", "Stammbaum der Familie", gedcom, "").unwrap();
            let mut h = window(store, theme, size, 0.25);
            let list = |t| Action::Go(View::List(t));
            let page = |x: &str| Action::Page(x.into());
            let steps: Vec<(&str, Action)> = vec![
                ("uebersicht", Action::Go(View::Home)),
                ("personen", list(RecordType::Individual)),
                ("familien", list(RecordType::Family)),
                ("quellen", list(RecordType::Source)),
                ("medien", list(RecordType::Media)),
                ("person", page("I1")),
                ("person-bearbeiten", Action::Edit("I1".into())),
                ("familie", page("F1")),
                ("quelle", page("S1")),
                ("quelle-bearbeiten", Action::Edit("S1".into())),
                ("medium", page("M1")),
                ("geomap", Action::Go(View::Chart(ChartKind::GeoMap, "I1".into()))),
                ("lebenswelt", Action::Go(View::Chart(ChartKind::Lebenswelt, "I1".into()))),
                ("kupferstich", Action::Go(View::Print(PrintKind::Engraving, "I1".into()))),
                ("landkarte", Action::Go(View::Print(PrintKind::OldMap, "I1".into()))),
                ("orte", Action::Go(View::Places)),
                ("karte", Action::Go(View::Map)),
                ("statistik", Action::Go(View::Stats)),
                ("jahrestage", Action::Go(View::Calendar)),
                ("pruefung", Action::Go(View::Checks)),
                ("dubletten", Action::Go(View::Duplicates)),
                ("aenderungen", Action::Go(View::Changes)),
                ("stammbaeume", Action::Go(View::Trees)),
            ];
            for (step, action) in steps {
                act(&mut h, action);
                for node in h.query_all_by_role(BUTTON).chain(h.query_all_by_role(egui::accesskit::Role::Link)) {
                    let r = node.rect();
                    if r.right() > size.x + 0.5 || r.left() < 0.0 {
                        outside.push(format!("{name} {}: {step}: {:?} {r:?}", size.x, node.accesskit_node().label()));
                    }
                }
                shot(&mut h, &format!("fenster-{name}-{}-{step}", size.x));
            }
        }
    }
    assert!(outside.is_empty(), "outside of the window:\n{}", outside.join("\n"));
}

// ----- help -----

#[test]
fn the_question_marks_and_switched_off_buttons_explain_themselves() {
    let mut h = demo();
    act(&mut h, Action::Go(View::Duplicates));
    assert!(!has(&h, "deren Daten sich nicht widersprechen"), "the window itself is free of explanations");
    hover(&mut h, "Hilfe");
    assert!(has(&h, "deren Daten sich nicht widersprechen"));
    act(&mut h, Action::Page("I10".into()));
    click(&mut h, "Bearbeiten");
    hover(&mut h, "Sichern");
    assert!(has(&h, "Noch nichts geändert."), "a button that is off says why");
    hover(&mut h, "Rückgängig");
    assert!(has(&h, "nichts zurückzunehmen"));
}

/// A character the fonts do not have is drawn as a box.
#[test]
fn every_character_of_the_window_is_in_the_fonts() {
    let h = harness();
    let mut missing = std::collections::BTreeSet::new();
    for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src/ui")).unwrap() {
        let path = file.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        for c in text.chars().filter(|c| !c.is_ascii()) {
            for font in [egui::FontId::proportional(13.0), egui::FontId::new(14.0, egui::FontFamily::Name("semibold".into()))] {
                if !h.ctx.fonts_mut(|f| f.has_glyph(&font, c)) {
                    missing.insert((path.file_name().unwrap().to_string_lossy().into_owned(), c));
                }
            }
        }
    }
    assert!(missing.is_empty(), "{missing:?}");
}

// ----- a large tree -----

/// How long a frame takes with 20 000 persons. Run it with
/// `cargo test --release --test ui_traps large -- --ignored --nocapture`.
#[test]
#[ignore]
fn a_large_tree_stays_fluid() {
    use treecraft::ui::ChartKind;
    let store = Store::open_in_memory().unwrap();
    store.import("gross", "Groß", large_gedcom(20_000).as_bytes(), "").unwrap();
    let mut h = harness_with(store);
    let timed = |h: &mut Ui<'_>, what: &str, action: Option<Action>| {
        let start = std::time::Instant::now();
        if let Some(action) = action {
            h.state_mut().as_mut().unwrap().actions.push(action);
        }
        h.run_steps(2);
        let first = start.elapsed();
        h.run_steps(4);
        let start = std::time::Instant::now();
        h.run_steps(10);
        println!("{what:28} erstes Bild {:7.1} ms, danach je Bild {:6.1} ms", first.as_secs_f64() * 1000.0, start.elapsed().as_secs_f64() * 100.0);
    };
    let list = |t| Some(Action::Go(View::List(t)));
    timed(&mut h, "Stammbaum", Some(Action::Go(View::Workspace("I50".into()))));
    timed(&mut h, "Übersicht", Some(Action::Go(View::Home)));
    timed(&mut h, "Personen", list(RecordType::Individual));
    h.get_all_by_role(INPUT).last().unwrap().focus();
    h.run_steps(2);
    h.event(egui::Event::Text("lindwurm".into()));
    timed(&mut h, "Personen, Filter getippt", None);
    timed(&mut h, "Familien", list(RecordType::Family));
    timed(&mut h, "Seite einer Person", Some(Action::Page("I50".into())));
    timed(&mut h, "Bearbeiten", Some(Action::Edit("I50".into())));
    timed(&mut h, "Vorfahren", Some(Action::Go(View::Chart(ChartKind::Ancestors, "I19000".into()))));
    timed(&mut h, "GeoMap", Some(Action::Go(View::Chart(ChartKind::GeoMap, "I19000".into()))));
    timed(&mut h, "Lebenswelt", Some(Action::Go(View::Chart(ChartKind::Lebenswelt, "I50".into()))));
    timed(&mut h, "Orte", Some(Action::Go(View::Places)));
    timed(&mut h, "Karte", Some(Action::Go(View::Map)));
    timed(&mut h, "Statistik", Some(Action::Go(View::Stats)));
    timed(&mut h, "Jahrestage", Some(Action::Go(View::Calendar)));
    timed(&mut h, "Prüfung", Some(Action::Go(View::Checks)));
    timed(&mut h, "Dubletten", Some(Action::Go(View::Duplicates)));
    timed(&mut h, "Änderungen", Some(Action::Go(View::Changes)));
    h.get_all_by_role(INPUT).next().unwrap().focus();
    h.run_steps(2);
    h.event(egui::Event::Text("lindwurm berta".into()));
    timed(&mut h, "Suche", None);
    timed(&mut h, "Auswahl einer Person", Some(Action::Pick { rtype: RecordType::Individual, target: treecraft::ui::PickTarget::RelationA }));
    h.event(egui::Event::Text("lindwurm berta".into()));
    timed(&mut h, "Auswahl, getippt", None);
}

#[test]
fn an_export_brings_the_coordinates_unless_that_is_switched_off() {
    const BOX: &str = "Beim Exportieren die Koordinaten der Orte mitschreiben";
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open_in_memory().unwrap();
    let text = "0 HEAD\n0 @I1@ INDI\n1 NAME A /B/\n1 BIRT\n2 PLAC Linz\n0 TRLR\n";
    let id = store.import("a", "A", text.as_bytes(), "").unwrap().tree_id;
    store.set_location(&["Linz".to_string()], Some((48.3, 14.3))).unwrap();
    let mut h = harness_with(store);
    act(&mut h, Action::Go(View::Trees));
    shot(&mut h, "84-koordinaten-export");
    let path = dir.path().join("a.ged");
    act(&mut h, Action::Export { tree: id, utf8: false, path: path.clone() });
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text.replace("Linz\n", "Linz\n3 MAP\n4 LATI N48.3\n4 LONG E14.3\n"));
    assert!(app(&h).status_text().unwrap().contains("Mit Koordinaten bei 1 Ortsangabe."), "{:?}", app(&h).status_text());
    assert_eq!(export_text(&h), text, "the tree itself stays without them");
    click(&mut h, BOX);
    act(&mut h, Action::Export { tree: id, utf8: false, path: path.clone() });
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}
