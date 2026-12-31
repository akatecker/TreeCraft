//! The API without a window: every tool with a good and a bad call, one undo step per change,
//! the same GEDCOM as the entry form, and two programs on one database.

#[path = "../src/testdata.rs"]
mod testdata;

use std::collections::HashSet;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};
use treecraft::api::{self, Access, Api, ApiError, ErrorKind};
use treecraft::edit::{self, NewPerson};
use treecraft::gedcom::Eol;
use treecraft::store::Store;
use treecraft::ui::{App, DEMO_GEDCOM};

fn api_with(gedcom: &[u8]) -> Api {
    let store = Store::open_in_memory().unwrap();
    store.import("Beispiel", "Familie Baumgartner", gedcom, "").unwrap();
    Api::new(store, None, false).unwrap().with_label_prefix("KI: ")
}

fn demo() -> Api {
    api_with(DEMO_GEDCOM)
}

/// Like `demo`, without the change date, so that texts can be compared.
fn undated(gedcom: &[u8]) -> Api {
    let api = api_with(gedcom);
    api.store().set_setting("update_chan", "0").unwrap();
    api
}

fn tree_id(api: &Api) -> i64 {
    api.store().trees().unwrap()[0].id
}

fn export(api: &Api) -> Vec<u8> {
    api.store().export(tree_id(api), false).unwrap().bytes
}

fn text(api: &Api) -> String {
    String::from_utf8(export(api)).unwrap()
}

fn ok(api: &mut Api, tool: &str, args: Value) -> Value {
    match api.call(tool, &args) {
        Ok(answer) => {
            if let Err(problem) = api::validate(&api::find(tool).unwrap().output, &answer, "") {
                panic!("{tool}: the answer does not fit its schema: {problem}\n{answer:#}");
            }
            answer
        }
        Err(e) => panic!("{tool} {args}: {e}"),
    }
}

fn err(api: &mut Api, tool: &str, args: Value) -> ApiError {
    match api.call(tool, &args) {
        Ok(answer) => panic!("{tool} {args} should fail: {answer}"),
        Err(e) => e,
    }
}

/// (tool, a call that works, a call that does not, a piece of the error text)
fn cases(dir: &std::path::Path) -> Vec<(&'static str, Value, Value, &'static str)> {
    let file = dir.join("neu.ged").to_string_lossy().into_owned();
    vec![
        ("list_trees", json!({}), json!({ "x": 1 }), "„x“ ist unbekannt"),
        ("search_persons", json!({ "name": "baum joh", "born_from": 1700, "born_to": 1800 }), json!({ "born_from": "1700" }), "muss eine ganze Zahl sein"),
        ("get_person", json!({ "person": "@I1@" }), json!({ "person": "I999" }), "search_persons"),
        ("get_family", json!({ "family": "F1" }), json!({ "family": "I1" }), "nicht vom Typ Familie"),
        ("list_records", json!({ "type": "source" }), json!({ "type": "sources" }), "muss einer dieser Werte sein"),
        ("get_entry", json!({ "record": "S1" }), json!({ "record": "I1" }), "get_person"),
        ("relationship", json!({ "from": "I1", "to": "I3" }), json!({ "from": "I1" }), "„to“ fehlt"),
        ("ancestors", json!({ "person": "I31", "generations": 3 }), json!({ "person": "I31", "generations": 0 }), "zwischen 1 und 100"),
        ("descendants", json!({ "person": "I1" }), json!({ "person": "S1" }), "nicht vom Typ Person"),
        ("run_checks", json!({ "severity": "hint" }), json!({ "record": "nix" }), "keinen Datensatz"),
        ("find_duplicates", json!({}), json!({ "limit": 501 }), "zwischen 1 und 500"),
        ("statistics", json!({}), json!([]), "JSON-Objekt"),
        ("list_places", json!({ "text": "linz", "with_records": true }), json!({ "with_records": "ja" }), "true oder false"),
        ("change_log", json!({ "with_text": true }), json!({ "tree": "Nirgends" }), "list_trees"),
        ("create_person", json!({ "given": "Eva", "surname": "Neu", "birth_date": "um 1900", "source": "S1" }), json!({ "sex": "F" }), "fehlt jede Angabe"),
        ("add_relative", json!({ "person": "I1", "relation": "father", "given": "Matthias", "surname": "Baumgartner" }), json!({ "person": "I1", "relation": "father", "existing": "I31" }), "sein eigener Vorfahre"),
        ("update_person", json!({ "person": "I31", "given": "Lena Maria" }), json!({ "person": "I31", "given": "Lena /X/" }), "Schrägstrich"),
        ("add_fact", json!({ "record": "I31", "tag": "OCCU", "value": "Ärztin", "date": "2015", "sources": ["S1", { "source": "S2", "page": "4", "quality": 2 }] }), json!({ "record": "I31", "tag": "MARR", "date": "2015" }), "bei der Familie"),
        ("change_fact", json!({ "record": "I1", "tag": "BIRT", "date": "13.3.1795" }), json!({ "record": "I1", "tag": "BIRT", "date": "irgendwann" }), "nicht lesbar"),
        ("remove_fact", json!({ "record": "I1", "tag": "OCCU" }), json!({ "record": "I1", "tag": "CREM" }), "keine Angabe CREM"),
        ("cite_source", json!({ "record": "I1", "tag": "DEAT", "source": "S1", "page": "7", "quality": 3 }), json!({ "record": "I1", "tag": "DEAT", "source": "I1" }), "nicht vom Typ Quelle"),
        ("uncite_source", json!({ "record": "I1", "tag": "BIRT", "source": "S1" }), json!({ "record": "I1", "tag": "DEAT", "source": "S1" }), "nicht angegeben"),
        ("create_source", json!({ "title": "Taufbuch", "repository": "R1", "call_number": "12/3" }), json!({ "title": " " }), "Titel"),
        ("create_repository", json!({ "name": "Archiv", "address": "Gasse 1\n1010 Wien" }), json!({}), "„name“ fehlt"),
        ("create_note", json!({ "text": "Eins\nZwei" }), json!({ "text": "@I1@" }), "Verweis"),
        ("update_note", json!({ "note": "N1", "text": "Neuer Text" }), json!({ "note": "S1", "text": "x" }), "nicht vom Typ Notiz"),
        ("link_person", json!({ "family": "F1", "person": "I31", "role": "child" }), json!({ "family": "F1", "person": "I1", "role": "child" }), "gehört schon als Partner"),
        ("unlink_person", json!({ "family": "F1", "person": "I1" }), json!({ "family": "F1", "person": "I31" }), "gehört nicht zur Familie"),
        ("sort_children", json!({ "family": "F99" }), json!({ "family": "F98" }), "list_records"),
        ("delete_record", json!({ "record": "I31" }), json!({ "record": "U1" }), "Dateikopf"),
        ("merge_records", json!({ "keep": "S1", "drop": "S2" }), json!({ "keep": "S1", "drop": "I1" }), "derselben Art"),
        ("undo", json!({}), json!({ "step": 4711 }), "nicht Schritt 4711"),
        ("redo", json!({}), json!({ "step": 0 }), "zwischen"),
        ("get_record", json!({ "record": "HEAD" }), json!({ "record": "" }), "Kennung ist leer"),
        ("search_text", json!({ "text": "webermeister" }), json!({ "text": " " }), "leer"),
        ("replace_record", json!({ "record": "R1", "gedcom": "0 @R1@ REPO\n1 NAME Anders\n" }), json!({ "record": "R1", "gedcom": "0 @R1@ REPO\n1 NOTE @N77@\n" }), "das es nicht gibt"),
        ("create_record", json!({ "gedcom": "0 INDI\n1 NAME Ida /Neu/\n1 SEX F" }), json!({ "gedcom": "0 @I1@ INDI\n1 NAME x" }), "gehört schon"),
        ("export_text", json!({}), json!({ "max_bytes": 100 }), "export_file"),
        ("export_file", json!({ "path": file }), json!({ "path": "neu.ged" }), "kein vollständiger Pfad"),
        ("import_gedcom", json!({ "text": "0 HEAD\n0 TRLR\n", "name": "Zweiter" }), json!({ "text": "kein GEDCOM" }), "keine GEDCOM-Datei"),
        ("create_tree", json!({ "name": "Leer" }), json!({ "name": "" }), "Namen"),
    ]
}

/// The demo tree with a family whose children stand in the wrong order.
fn case_tree() -> Vec<u8> {
    let text = String::from_utf8(DEMO_GEDCOM.to_vec()).unwrap();
    text.replace(
        "0 @S1@ SOUR\n",
        "0 @I98@ INDI\n1 NAME Zwei /Ordnung/\n1 SEX M\n1 BIRT\n2 DATE 1905\n1 FAMC @F99@\n0 @I99@ INDI\n1 NAME Eins /Ordnung/\n1 SEX M\n1 BIRT\n2 DATE 1901\n1 FAMC @F99@\n0 @F99@ FAM\n1 CHIL @I98@\n1 CHIL @I99@\n0 @S1@ SOUR\n",
    )
    .into_bytes()
}

#[test]
fn every_tool_works_and_explains_a_bad_call() {
    let dir = tempfile::tempdir().unwrap();
    let cases = cases(dir.path());
    let covered: HashSet<&str> = cases.iter().map(|c| c.0).collect();
    for tool in api::tools() {
        assert!(covered.contains(tool.name), "no test for {}", tool.name);
        assert!(tool.name.len() <= 64 && tool.name.chars().all(|c| c.is_ascii_lowercase() || c == '_'));
    }
    let source = case_tree();
    for (tool, good, bad, message) in cases {
        let mut api = api_with(&source);
        let writes_tree = api::find(tool).unwrap().access != Access::Read && !matches!(tool, "undo" | "redo" | "export_file" | "import_gedcom" | "create_tree");
        // Something to take back and to repeat.
        if matches!(tool, "undo" | "redo") {
            ok(&mut api, "create_note", json!({ "text": "Schritt" }));
            if tool == "redo" {
                ok(&mut api, "undo", json!({}));
            }
        }
        let before = export(&api);
        let steps = |api: &Api| api.store().log(tree_id(api), 10_000).unwrap().iter().map(|e| e.group).collect::<HashSet<_>>().len();
        let steps_before = steps(&api);

        let e = err(&mut api, tool, bad);
        assert!(e.message.contains(message), "{tool}: {}", e.message);
        assert_eq!(export(&api), before, "{tool}: a refused call changes nothing");
        assert_eq!(steps(&api), steps_before, "{tool}");

        let answer = ok(&mut api, tool, good.clone());
        if writes_tree {
            assert_eq!(answer["changed"], json!(true), "{tool}: {answer:#}");
            assert_eq!(steps(&api), steps_before + 1, "{tool} is exactly one step");
            assert_ne!(export(&api), before, "{tool}");
            assert!(answer["label"].as_str().unwrap().starts_with("KI: "), "{tool}: the log tells who it was");
            // The search tables follow, and one step back gives the file byte for byte.
            let id = tree_id(&api);
            let index = api.store().index_dump(id).unwrap();
            api.store().rebuild_index(id).unwrap();
            assert_eq!(api.store().index_dump(id).unwrap(), index, "{tool}");
            let undone = ok(&mut api, "undo", json!({ "step": answer["step"] }));
            assert_eq!(undone["step"], answer["step"]);
            assert_eq!(export(&api), before, "{tool}: undo restores every byte");
        } else if api::find(tool).unwrap().access == Access::Read {
            assert_eq!(export(&api), before, "{tool} only reads");
            assert_eq!(steps(&api), steps_before);
        }
    }
    assert_eq!(std::fs::read(dir.path().join("neu.ged")).unwrap(), source, "the exported file is the imported one");
}

#[test]
fn read_only_refuses_every_change() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.sqlite");
    {
        let store = Store::open(&path).unwrap();
        store.import("Beispiel", "B", &case_tree(), "").unwrap();
        let mut api = Api::new(store, None, false).unwrap();
        ok(&mut api, "create_note", json!({ "text": "Schritt" }));
    }
    let mut api = Api::new(Store::open(&path).unwrap(), None, true).unwrap();
    let before = export(&api);
    let offered: HashSet<&str> = api.tools().map(|t| t.name).collect();
    for (tool, good, _, _) in cases(dir.path()) {
        let reads = api::find(tool).unwrap().access == Access::Read;
        assert_eq!(offered.contains(tool), reads, "{tool}");
        if reads {
            ok(&mut api, tool, good);
        } else {
            assert_eq!(err(&mut api, tool, good).kind, ErrorKind::ReadOnly, "{tool}");
        }
    }
    assert_eq!(export(&api), before);
    assert!(!dir.path().join("neu.ged").exists());
    // Not only the tools: the database itself refuses.
    let mut tree = api.store().load(tree_id(&api)).unwrap();
    assert!(edit::create_person(api.store(), &mut tree, &NewPerson { given: "X".into(), ..Default::default() }).is_err());
    assert_eq!(export(&api), before);
}

#[test]
fn one_tree_or_a_choice_of_trees() {
    let store = Store::open_in_memory().unwrap();
    let mut api = Api::new(store, None, false).unwrap();
    assert!(err(&mut api, "search_persons", json!({})).message.contains("create_tree"));
    ok(&mut api, "create_tree", json!({ "name": "Alpha" }));
    ok(&mut api, "create_person", json!({ "given": "Anna", "surname": "Alpha" }));
    assert_eq!(ok(&mut api, "create_tree", json!({ "name": "Beta", "title": "Der zweite" }))["tree"], "Beta");
    let e = err(&mut api, "create_person", json!({ "given": "Wohin" }));
    assert!(e.kind == ErrorKind::Arguments && e.message.contains("„Alpha“, „Beta“"), "{e}");
    ok(&mut api, "create_person", json!({ "tree": "beta", "given": "Berta" }));
    assert_eq!(ok(&mut api, "search_persons", json!({ "tree": "Der zweite" }))["total"], 1);
    assert_eq!(ok(&mut api, "search_persons", json!({ "tree": "Alpha" }))["persons"][0]["name"], "Anna Alpha");

    // Confined to one tree.
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("t.sqlite")).unwrap();
    store.create_tree("Alpha", "A").unwrap();
    store.create_tree("Beta", "B").unwrap();
    let mut api = Api::new(store, Some("Beta".into()), false).unwrap();
    ok(&mut api, "create_person", json!({ "given": "Berta" }));
    assert_eq!(ok(&mut api, "search_persons", json!({ "tree": "Beta" }))["total"], 1);
    assert_eq!(err(&mut api, "search_persons", json!({ "tree": "Alpha" })).kind, ErrorKind::Refused);
    assert_eq!(ok(&mut api, "list_trees", json!({}))["trees"].as_array().unwrap().len(), 1);
    assert_eq!(err(&mut api, "create_tree", json!({ "name": "C" })).kind, ErrorKind::Refused);
    assert!(api.tools().all(|t| t.name != "import_gedcom"));
}

#[test]
fn dates_are_read_like_in_the_form_and_never_guessed() {
    let mut api = undated(DEMO_GEDCOM);
    for (typed, gedcom) in [
        ("12.3.1850", "12 MAR 1850"),
        ("3.1850", "MAR 1850"),
        ("1850-03-12", "12 MAR 1850"),
        ("1850-03", "MAR 1850"),
        ("um 1850", "ABT 1850"),
        ("vor 1.1.1900", "BEF 1 JAN 1900"),
        ("1850-1860", "BET 1850 AND 1860"),
        ("von 1850 bis 1860", "FROM 1850 TO 1860"),
        ("ABT 1850", "ABT 1850"),
        ("abt 12 mar 1850", "ABT 12 MAR 1850"),
        ("ca. 1850", "ABT 1850"),
        ("@#DJULIAN@ 29 FEB 1700", "@#DJULIAN@ 29 FEB 1700"),
        ("29.2.2000", "29 FEB 2000"),
        ("(Ostern 1850)", "(Ostern 1850)"),
        ("INT 1850 (geschätzt)", "INT 1850 (geschätzt)"),
        ("44 B.C.", "44 B.C."),
    ] {
        let answer = ok(&mut api, "add_fact", json!({ "record": "I31", "tag": "RESI", "place": "Linz", "date": typed }));
        assert_eq!(answer["fact"]["date"], gedcom, "typed {typed}");
        assert!(answer["fact"]["date_readable"].is_null());
        ok(&mut api, "undo", json!({}));
    }
    let before = export(&api);
    for typed in ["Ostern 1850", "1850-03-32", "1850-13-01", "31.2.1850", "29.2.1900", "@#DJULIAN@ 31 APR 1700", "32.1.1850", "1860 - 1850", "BET 1850", "irgendwann", "()", "31/2/1995", "45/13/1850", "13/1850"] {
        for (tool, args) in [
            ("add_fact", json!({ "record": "I31", "tag": "RESI", "date": typed })),
            ("change_fact", json!({ "record": "I1", "tag": "BIRT", "date": typed })),
            ("create_person", json!({ "given": "X", "birth_date": typed })),
            ("add_relative", json!({ "person": "I1", "relation": "mother", "given": "X", "death_date": typed })),
        ] {
            let e = err(&mut api, tool, args);
            assert!(e.kind == ErrorKind::Arguments && e.message.contains(typed) && e.message.contains("um 1850"), "{typed}: {e}");
        }
    }
    assert_eq!(export(&api), before);
    // Text that stands there already does not get in the way of another change.
    let mut api = undated(b"0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME A /B/\n1 BIRT\n2 DATE zu Ostern\n0 TRLR\n");
    let read = ok(&mut api, "get_person", json!({ "person": "I1" }));
    assert_eq!(read["facts"][0]["date_readable"], json!(false));
    ok(&mut api, "change_fact", json!({ "record": "I1", "tag": "BIRT", "date": "zu Ostern", "place": "Wien" }));
    assert!(text(&api).contains("1 BIRT\n2 DATE zu Ostern\n2 PLAC Wien\n"));
}

#[test]
fn facts_keep_their_address_and_other_lines() {
    let mut api = undated(DEMO_GEDCOM);
    // Two occupations: the address has to say which one.
    let second = ok(&mut api, "add_fact", json!({ "record": "I1", "tag": "OCCU", "value": "Bürgermeister", "date": "1850" }));
    assert_eq!((second["fact"]["nth"].as_i64(), second["fact"]["label"].as_str()), (Some(1), Some("Beruf")));
    let e = err(&mut api, "change_fact", json!({ "record": "I1", "tag": "OCCU", "value": "x" }));
    assert!(e.message.contains("nth"), "{e}");
    let e = err(&mut api, "change_fact", json!({ "record": "I1", "tag": "OCCU", "nth": 2, "value": "x" }));
    assert!(e.message.contains("höchstens 1"), "{e}");
    let person = ok(&mut api, "get_person", json!({ "person": "I1" }));
    let check = person["facts"].as_array().unwrap().iter().find(|f| f["tag"] == "OCCU" && f["nth"] == 1).unwrap()["check"].clone();
    ok(&mut api, "change_fact", json!({ "record": "I1", "tag": "OCCU", "nth": 1, "check": check, "note": "Laut Chronik", "type": "Ehrenamt" }));
    // The same check again: the fact is another one now.
    let e = err(&mut api, "remove_fact", json!({ "record": "I1", "tag": "OCCU", "nth": 1, "check": check }));
    assert!(e.kind == ErrorKind::Refused && e.message.contains("geändert, seit"), "{e}");
    let out = text(&api);
    assert!(out.contains("1 OCCU Webermeister\n2 DATE FROM 1820 TO 1855\n2 PLAC Linz, Oberösterreich, Österreich\n"), "the first one stays");
    assert!(out.contains("1 OCCU Bürgermeister\n2 TYPE Ehrenamt\n2 DATE 1850\n2 NOTE Laut Chronik\n"), "{out}");
    // Emptied until nothing is left: gone, as in the form.
    let gone = ok(&mut api, "change_fact", json!({ "record": "I1", "tag": "OCCU", "nth": 1, "value": "", "date": "", "note": "", "type": "" }));
    assert_eq!(gone["removed"], json!(true));
    assert_eq!(export(&api), DEMO_GEDCOM);
    // Nothing different: no step.
    let same = ok(&mut api, "change_fact", json!({ "record": "I1", "tag": "BIRT", "date": "12.3.1795" }));
    assert_eq!(same["changed"], json!(false));
    assert!(same["step"].is_null());

    // Values that would turn into something else.
    for (args, message) in [
        (json!({ "record": "I1", "tag": "OCCU", "value": "@I2@" }), "Verweis"),
        (json!({ "record": "I1", "tag": "BIRT", "value": "Linz" }), "keinen eigenen Wert"),
        (json!({ "record": "I1", "tag": "DEAT" }), "value=Y"),
        (json!({ "record": "I1", "tag": "NOTE", "value": "@N9@" }), "keinen Datensatz"),
        (json!({ "record": "I1", "tag": "RESN", "value": "geheim" }), "privacy"),
        (json!({ "record": "I1", "tag": "BIRT", "place": "Linz\nWien" }), "eine Zeile"),
        (json!({ "record": "I1", "tag": "NOTE", "value": "x", "date": "1850" }), "weder Datum noch Ort"),
        (json!({ "record": "I1", "tag": "SEX", "value": "M" }), "update_person"),
        (json!({ "record": "I1", "tag": "FAMC", "value": "@F1@" }), "link_person"),
        (json!({ "record": "I1", "tag": "SOUR", "value": "@S1@" }), "cite_source"),
        (json!({ "record": "I1", "tag": "beruf", "value": "x" }), "Großbuchstaben"),
        (json!({ "record": "F1", "tag": "BIRT", "date": "1850" }), "nicht zur Familie"),
        (json!({ "record": "I1", "tag": "OCCU", "value": "a\u{0}b" }), "Steuerzeichen"),
        (json!({ "record": "I1", "tag": "OCCU", "value": "x", "sources": ["S1", "I1"] }), "nicht vom Typ Quelle"),
        (json!({ "record": "I1", "tag": "OCCU", "value": "x", "sources": [{ "page": "1" }] }), "„source“ fehlt"),
        (json!({ "record": "N1", "tag": "REFN", "value": "x" }), "update_note"),
    ] {
        let e = err(&mut api, "add_fact", args.clone());
        assert!(e.message.contains(message), "{args}: {e}");
    }
    assert_eq!(export(&api), DEMO_GEDCOM);

    // A second name, a citation with everything, a reference to a note.
    ok(&mut api, "add_fact", json!({ "record": "I2", "tag": "NAME", "value": "Maria /Test/", "type": "married" }));
    ok(&mut api, "cite_source", json!({ "record": "I2", "tag": "NAME", "nth": 1, "source": "S1", "page": "3", "quality": 2, "text": "Wortlaut" }));
    assert!(text(&api).contains("1 NAME Maria /Test/\n2 TYPE married\n2 SOUR @S1@\n3 PAGE 3\n3 QUAY 2\n3 DATA\n4 TEXT Wortlaut\n1 SEX F\n"));
    let again = ok(&mut api, "cite_source", json!({ "record": "I2", "tag": "NAME", "nth": 1, "source": "S1", "page": "4" }));
    assert_eq!(again["fact"]["sources"], json!([{ "source": "S1", "title": again["fact"]["sources"][0]["title"], "page": "4", "quality": 2, "text": "Wortlaut" }]));
    ok(&mut api, "cite_source", json!({ "record": "I2", "source": "S2" }));
    let person = ok(&mut api, "get_person", json!({ "person": "I2" }));
    assert_eq!(person["sources"][0]["source"], "S2");
    ok(&mut api, "uncite_source", json!({ "record": "I2", "source": "S2" }));
    assert!(ok(&mut api, "get_person", json!({ "person": "I2" }))["sources"].is_null());
}

#[test]
fn a_family_is_entered_with_relatives() {
    let mut api = undated(b"0 HEAD\n1 CHAR UTF-8\n0 TRLR\n");
    let me = ok(&mut api, "create_person", json!({ "given": "Karl", "surname": "Huber", "sex": "M", "birth_date": "1900" }))["id"].as_str().unwrap().to_string();
    let wife = ok(&mut api, "add_relative", json!({ "person": me, "relation": "partner", "given": "Anna", "surname": "Maier" }));
    assert_eq!(wife["person"]["sex"], "F");
    let family = wife["family"].as_str().unwrap().to_string();
    let child = ok(&mut api, "add_relative", json!({ "person": me, "relation": "child", "given": "Eva", "surname": "Huber", "sex": "F", "birth_date": "1930" }));
    assert_eq!(child["family"], json!(family));
    let child = child["id"].as_str().unwrap().to_string();
    ok(&mut api, "add_fact", json!({ "record": family, "tag": "MARR", "date": "3.6.1925", "place": "Wien" }));
    let brother = ok(&mut api, "add_relative", json!({ "person": child, "relation": "sibling", "given": "Emil", "surname": "Huber" }));
    assert_eq!(brother["family"], json!(family));
    let person = ok(&mut api, "get_person", json!({ "person": child }));
    assert_eq!(person["parents"][0]["father"]["id"], json!(me));
    assert_eq!(person["parents"][0]["siblings"][0]["name"], "Emil Huber");
    let person = ok(&mut api, "get_person", json!({ "person": me }));
    assert_eq!(person["partners"][0]["facts"][0]["date_text"], "3. Juni 1925");
    assert_eq!(person["partners"][0]["children"].as_array().unwrap().len(), 2);

    // Refused with a way out.
    let e = err(&mut api, "add_relative", json!({ "person": child, "relation": "father", "given": "Noch", "surname": "Einer" }));
    assert!(e.message.contains("schon jemanden als Vater") && e.message.contains("family=new"), "{e}");
    ok(&mut api, "add_relative", json!({ "person": child, "relation": "father", "family": "new", "given": "Pflege", "surname": "Vater" }));
    assert_eq!(ok(&mut api, "get_person", json!({ "person": child }))["parents"].as_array().unwrap().len(), 2);
    ok(&mut api, "add_relative", json!({ "person": me, "relation": "partner", "given": "Rosa" }));
    let e = err(&mut api, "add_relative", json!({ "person": me, "relation": "child", "given": "Wessen" }));
    assert!(e.message.contains("mehrere Familien") && e.message.contains(&family), "{e}");
    assert!(err(&mut api, "add_relative", json!({ "person": child, "relation": "child", "existing": me })).message.contains("Vorfahre"));
    assert!(err(&mut api, "add_relative", json!({ "person": me, "relation": "partner", "existing": wife["id"] })).message.contains("schon Partner"));
    assert!(err(&mut api, "add_relative", json!({ "person": me, "relation": "child", "existing": child, "given": "x" })).message.contains("nicht beides"));
    assert!(err(&mut api, "add_relative", json!({ "person": me, "relation": "child", "family": child, "given": "x" })).message.contains("nicht vom Typ Familie"));
    assert!(err(&mut api, "link_person", json!({ "family": family, "person": brother["id"], "role": "partner" })).message.contains("gehört schon"));
    assert_eq!(ok(&mut api, "link_person", json!({ "family": family, "person": me, "role": "partner" }))["changed"], json!(false));

    // What the change made impossible is told at once.
    let odd = ok(&mut api, "add_fact", json!({ "record": child, "tag": "DEAT", "date": "1920" }));
    assert!(odd["findings"].as_array().unwrap().iter().any(|f| f["text"] == "Der Tod liegt vor der Geburt."), "{odd:#}");
    // Somebody who may be there already.
    let twin = ok(&mut api, "create_person", json!({ "given": "Karl", "surname": "Huber", "sex": "M", "birth_date": "1901" }));
    assert_eq!(twin["possible_duplicates"].as_array().unwrap().len(), 1);
}

#[test]
fn undo_leaves_the_steps_of_the_user_alone() {
    let mut api = demo();
    let id = tree_id(&api);
    // The user works in the window: no prefix.
    let path_store = |api: &Api| {
        let mut tree = api.store().load(id).unwrap();
        // The store of the API writes its prefix; the user's step is made without it below.
        edit::create_person(api.store(), &mut tree, &NewPerson { given: "Von der KI".into(), ..Default::default() }).unwrap();
    };
    path_store(&api);
    assert_eq!(ok(&mut api, "undo", json!({}))["label"], "KI: Person angelegt: Von der KI");
    ok(&mut api, "redo", json!({}));

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("t.sqlite");
    let window = Store::open(&file).unwrap();
    let id = window.import("b", "B", DEMO_GEDCOM, "").unwrap().tree_id;
    let mut tree = window.load(id).unwrap();
    edit::create_person(&window, &mut tree, &NewPerson { given: "Vom Nutzer".into(), ..Default::default() }).unwrap();
    let step = window.last_step();
    let mut api = Api::new(Store::open(&file).unwrap(), None, false).unwrap().with_label_prefix("KI: ");
    let e = err(&mut api, "undo", json!({}));
    assert!(e.message.contains("vom Nutzer") && e.message.contains(&format!("step={step}")), "{e}");
    ok(&mut api, "undo", json!({ "step": step }));
    assert_eq!(export(&api), DEMO_GEDCOM);
}

#[test]
fn gedcom_text_is_checked_and_kept_as_given() {
    // A space at the end of a line in front of CONC belongs to the text.
    let source = "0 HEAD\r\n1 CHAR UTF-8\r\n0 @I1@ INDI\r\n1 NAME A /B/\r\n1 NOTE Ein \r\n2 CONC Satz\r\n0 @I2@ INDI\r\n1 NAME C /D/\r\n0 TRLR\r\n";
    let mut api = undated(source.as_bytes());
    let record = ok(&mut api, "get_record", json!({ "record": "I1" }));
    let gedcom = record["gedcom"].as_str().unwrap();
    assert_eq!(gedcom, "0 @I1@ INDI\n1 NAME A /B/\n1 NOTE Ein \n2 CONC Satz\n");
    let same = ok(&mut api, "replace_record", json!({ "record": "I1", "gedcom": gedcom, "check": record["check"] }));
    assert_eq!(same["changed"], json!(false));
    let new = ok(&mut api, "replace_record", json!({ "record": "I1", "gedcom": format!("{gedcom}\n1 _XYZ 5\n"), "check": record["check"] }));
    assert_eq!(text(&api), source.replace("Satz\r\n", "Satz\r\n1 _XYZ 5\r\n"));
    assert_ne!(new["check"], record["check"]);
    let before = export(&api);
    for (gedcom, message) in [
        ("", "leer"),
        ("1 NAME x", "Ebene 0"),
        ("0 @I1@ INDI\n3 DATE 1900", "Ebene 3 folgt"),
        ("0 @I1@ INDI\n1 NAME x\n0 @I5@ INDI", "Ebene 0 ist nur"),
        ("0 @I9@ INDI\n1 NAME x", "Die erste Zeile muss"),
        ("0 @I1@ FAM", "Die erste Zeile muss"),
        ("0 @I1@ INDI\n1 FAMS @I2@", "vom Typ Familie"),
        ("0 @I1@ INDI\n1 SOUR @S1@", "das es nicht gibt"),
        ("0 @I1@ INDI\nohne Ebene", "Zeile 2"),
    ] {
        let e = err(&mut api, "replace_record", json!({ "record": "I1", "gedcom": gedcom }));
        assert!(e.message.contains(message), "{gedcom:?}: {e}");
    }
    let e = err(&mut api, "replace_record", json!({ "record": "I1", "gedcom": "0 @I1@ INDI", "check": record["check"] }));
    assert!(e.message.contains("geändert, seit"), "{e}");
    for (gedcom, message) in [("0 HEAD", "Dateikopf"), ("0 PERSON\n1 NAME x", "keine Art von Datensatz"), ("0 @a#b c@ INDI", "keine gültige Kennung"), ("0 @#x@ INDI", "keine gültige Kennung")] {
        let e = err(&mut api, "create_record", json!({ "gedcom": gedcom }));
        assert!(e.message.contains(message), "{gedcom:?}: {e}");
    }
    assert_eq!(export(&api), before);
    let made = ok(&mut api, "create_record", json!({ "gedcom": "0 _LOC\n1 NAME Ort" }));
    assert!(text(&api).ends_with(&format!("0 @{}@ _LOC\r\n1 NAME Ort\r\n0 TRLR\r\n", made["id"].as_str().unwrap())));
}

#[test]
fn files_are_written_carefully() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = demo();
    let path = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
    std::fs::write(path("da.ged"), "wichtig").unwrap();
    assert!(err(&mut api, "export_file", json!({ "path": path("da.ged") })).message.contains("overwrite"));
    assert_eq!(std::fs::read(path("da.ged")).unwrap(), b"wichtig");
    ok(&mut api, "export_file", json!({ "path": path("da.ged"), "overwrite": true }));
    assert_eq!(std::fs::read(path("da.ged")).unwrap(), DEMO_GEDCOM);
    assert!(err(&mut api, "export_file", json!({ "path": path(".zshrc") })).message.contains(".ged"));
    assert!(err(&mut api, "export_file", json!({ "path": path("fehlt/x.ged") })).message.contains("gibt es nicht"));
    let report = ok(&mut api, "import_gedcom", json!({ "path": path("da.ged") }));
    assert_eq!(report["tree"], "da");
    assert_eq!(err(&mut api, "import_gedcom", json!({ "path": path("nix.ged") })).kind, ErrorKind::Storage);
    assert!(err(&mut api, "import_gedcom", json!({ "path": dir.path().to_string_lossy() })).message.contains("keine GEDCOM-Datei"));
    assert!(err(&mut api, "import_gedcom", json!({})).message.contains("entweder"));
}

#[test]
fn lists_come_in_pages() {
    let mut api = demo();
    let mut seen = Vec::new();
    let mut offset = json!(0);
    while !offset.is_null() {
        let page = ok(&mut api, "search_persons", json!({ "limit": 10, "offset": offset }));
        assert_eq!(page["total"], 33);
        seen.extend(page["persons"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap().to_string()));
        offset = page["next_offset"].clone();
    }
    assert_eq!((seen.len(), seen.iter().collect::<HashSet<_>>().len()), (33, 33));
    let beyond = ok(&mut api, "search_persons", json!({ "offset": 1000 }));
    assert!(beyond["persons"].as_array().unwrap().is_empty() && beyond["next_offset"].is_null());
    // Accents and case do not count; years and places narrow down.
    assert!(ok(&mut api, "search_persons", json!({ "name": "DVORAK" }))["total"].as_i64().unwrap() > 0);
    let old = ok(&mut api, "search_persons", json!({ "born_to": 1800, "place": "linz" }));
    assert!(old["total"].as_i64().unwrap() > 0 && old["total"].as_i64().unwrap() < 33);
    let up = ok(&mut api, "ancestors", json!({ "person": "I31", "generations": 1 }));
    assert_eq!((up["total"].as_i64(), up["more_generations"].as_bool()), (Some(2), Some(true)));
}

// ----- the same as the form -----

type Ui<'a> = Harness<'a, Option<App>>;

const INPUT: egui::accesskit::Role = egui::accesskit::Role::TextInput;

fn window<'a>() -> Ui<'a> {
    let mut store = Store::open_in_memory().unwrap();
    store.set_setting("update_chan", "0").unwrap();
    store.update_chan = false;
    let mut store = Some(store);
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
    harness.get_by_label("Beispielbaum laden").click();
    harness.run_steps(4);
    harness.get_by_role_and_label(egui::accesskit::Role::Button, "Stammbaum").click();
    harness.run_steps(4);
    harness
}

fn typed(harness: &mut Ui<'_>, field: &str, text: &str) {
    harness.get_by_role_and_label(INPUT, field).focus();
    harness.run_steps(2);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.run_steps(2);
    harness.event(egui::Event::Text(text.into()));
    harness.run_steps(3);
}

fn leave(harness: &mut Ui<'_>) {
    harness.input_mut().focused = false;
    harness.run_steps(4);
    harness.input_mut().focused = true;
    harness.run_steps(2);
}

fn shown(harness: &Ui<'_>) -> String {
    let app = harness.state().as_ref().unwrap();
    String::from_utf8(app.store.export(app.tree.as_ref().unwrap().info.id, false).unwrap().bytes).unwrap()
}

#[test]
fn an_edit_gives_the_same_gedcom_as_the_form() {
    let mut form = window();
    let mut api = undated(DEMO_GEDCOM);
    assert_eq!(shown(&form), text(&api));

    // The form shows I1: name, a birth that is there, an occupation.
    typed(&mut form, "Vornamen", "Johann Georg");
    leave(&mut form);
    ok(&mut api, "update_person", json!({ "person": "I1", "given": "Johann Georg" }));
    assert_eq!(text(&api), shown(&form));
    typed(&mut form, "Geburt: Datum", "um 1794");
    leave(&mut form);
    ok(&mut api, "change_fact", json!({ "record": "I1", "tag": "BIRT", "date": "um 1794" }));
    assert_eq!(text(&api), shown(&form));
    typed(&mut form, "Tod: Ort", "Steyr, Oberösterreich, Österreich");
    leave(&mut form);
    ok(&mut api, "change_fact", json!({ "record": "I1", "tag": "DEAT", "place": "Steyr, Oberösterreich, Österreich" }));
    assert_eq!(text(&api), shown(&form));
    typed(&mut form, "Beruf", "Weber");
    leave(&mut form);
    ok(&mut api, "change_fact", json!({ "record": "I1", "tag": "OCCU", "value": "Weber" }));
    assert_eq!(text(&api), shown(&form));

    // A father, then a fact he did not have.
    form.get_by_label("+ Vater von Johann Georg Baumgartner").click();
    form.run_steps(4);
    typed(&mut form, "Vornamen", "Matthias");
    typed(&mut form, "Geburt: Datum", "1760");
    form.key_press(egui::Key::Enter);
    form.run_steps(4);
    let father = ok(&mut api, "add_relative", json!({ "person": "I1", "relation": "father", "given": "Matthias", "surname": "Baumgartner", "birth_date": "1760" }));
    assert_eq!(text(&api), shown(&form));
    typed(&mut form, "Tod: Datum", "3.4.1820");
    leave(&mut form);
    ok(&mut api, "add_fact", json!({ "record": father["id"], "tag": "DEAT", "date": "3.4.1820" }));
    assert_eq!(text(&api), shown(&form));

    // One more child in the row below the children.
    typed(&mut form, "Neues Kind: Vornamen", "Josef");
    typed(&mut form, "Neues Kind: Geburtsdatum", "1797");
    form.key_press(egui::Key::Enter);
    form.run_steps(4);
    ok(&mut api, "add_relative", json!({ "person": father["id"], "relation": "child", "given": "Josef", "surname": "Baumgartner", "birth_date": "1797" }));
    assert_eq!(text(&api), shown(&form));
}

// ----- two programs on one database -----

#[test]
fn a_stale_tree_is_refused_and_read_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.sqlite");
    let (a, b) = (Store::open(&path).unwrap(), Store::open(&path).unwrap());
    let id = a.import("t", "T", DEMO_GEDCOM, "").unwrap().tree_id;
    let (mut ta, mut tb) = (a.load(id).unwrap(), b.load(id).unwrap());
    assert!(!a.is_stale(&ta) && !b.is_stale(&tb));

    // Both change the same person; the second one must not wipe out the first change.
    edit::update_record(&a, &mut ta, "I1", "A", |n, eol| edit::set_name(n, "Von A", "Baumgartner", eol)).unwrap();
    assert!(!a.is_stale(&ta), "the own change does not make a tree stale");
    assert!(b.is_stale(&tb));
    let before = b.export(id, false).unwrap().bytes;
    let generation = tb.generation;
    let change = |tb: &mut _| edit::update_record(&b, tb, "I1", "B", |n, eol| {
        n.add("OCCU", "Von B", eol);
    });
    let e = change(&mut tb).unwrap_err();
    assert!(e.is_stale(), "{e}");
    assert_eq!(b.export(id, false).unwrap().bytes, before, "nothing written");
    assert_eq!(b.log(id, 100).unwrap().len(), 1);
    assert!(!b.is_stale(&tb) && tb.generation > generation && tb.person_name("I1").starts_with("Von A"), "read again");
    change(&mut tb).unwrap();
    let text = String::from_utf8(a.export(id, false).unwrap().bytes).unwrap();
    assert!(text.contains("1 NAME Von A /Baumgartner/") && text.contains("1 OCCU Von B"));

    // A stale undo would take back the other program's step.
    assert!(a.is_stale(&ta));
    assert!(a.undo_tree(&mut ta).unwrap_err().is_stale());
    assert!(!a.is_stale(&ta));
    assert_eq!(a.undo_tree(&mut ta).unwrap().as_deref(), Some("B"));
    assert!(!a.is_stale(&ta) && b.is_stale(&tb));
    assert!(b.redo_tree(&mut tb).unwrap_err().is_stale());
    assert_eq!(b.redo_tree(&mut tb).unwrap().as_deref(), Some("B"));
    assert!(a.is_stale(&ta));
    // Undo by number of the tree (without a tree in memory) counts as a change as well.
    a.undo(id).unwrap();
    assert!(b.is_stale(&tb));

    // Settings and other trees do not matter.
    let mut tb = b.load(id).unwrap();
    a.set_setting("x", "y").unwrap();
    let other = a.import("u", "U", DEMO_GEDCOM, "").unwrap().tree_id;
    let mut to = a.load(other).unwrap();
    edit::delete_record(&a, &mut to, "I31").unwrap();
    assert!(!b.is_stale(&tb));

    // Deleted, and another tree imported that gets the same database ids.
    let mut old = b.load(other).unwrap();
    a.delete_tree(other).unwrap();
    assert!(b.is_stale(&old));
    let again = a.import("v", "V", DEMO_GEDCOM, "").unwrap().tree_id;
    assert_eq!(again, other, "SQLite uses the number again");
    assert!(b.is_stale(&old));
    assert!(edit::delete_record(&b, &mut old, "I1").unwrap_err().is_stale());
    a.delete_tree(again).unwrap();
    let e = edit::delete_record(&b, &mut old, "I1").unwrap_err();
    assert!(!e.is_stale() && e.to_string().contains("existiert nicht mehr"), "{e}");
    a.delete_tree(id).unwrap();
    assert!(b.undo_tree(&mut tb).is_err());
}

#[test]
fn a_database_of_the_last_version_is_taken_over() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.sqlite");
    let id = {
        let store = Store::open(&path).unwrap();
        store.import("t", "T", DEMO_GEDCOM, "").unwrap().tree_id
    };
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch("DROP INDEX change_record; ALTER TABLE tree DROP COLUMN revision; PRAGMA user_version = 2;").unwrap();
    drop(old);
    // Several programs may start on the old file at the same moment.
    let threads: Vec<_> = (0..6)
        .map(|_| {
            let path = path.clone();
            std::thread::spawn(move || Store::open(&path).map(|s| s.trees().unwrap().len()).map_err(|e| e.to_string()))
        })
        .collect();
    for thread in threads {
        assert_eq!(thread.join().unwrap(), Ok(1));
    }
    let store = Store::open(&path).unwrap();
    let mut tree = store.load(id).unwrap();
    edit::delete_record(&store, &mut tree, "I31").unwrap();
    store.undo_tree(&mut tree).unwrap();
    assert_eq!(store.export(id, false).unwrap().bytes, DEMO_GEDCOM);
}

#[test]
fn the_api_follows_the_window_and_nothing_gets_lost() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.sqlite");
    let window = Store::open(&path).unwrap();
    let id = window.import("t", "T", DEMO_GEDCOM, "").unwrap().tree_id;
    let mut api = Api::new(Store::open(&path).unwrap(), None, false).unwrap();
    assert_eq!(ok(&mut api, "search_persons", json!({}))["total"], 33);
    let mut tree = window.load(id).unwrap();
    edit::create_person(&window, &mut tree, &NewPerson { given: "Neu".into(), ..Default::default() }).unwrap();
    assert_eq!(ok(&mut api, "search_persons", json!({}))["total"], 34, "read again before the call");
    ok(&mut api, "create_person", json!({ "given": "Auch neu" }));
    assert!(window.is_stale(&tree));

    // The window writes all the time while the API adds persons.
    let writer = std::thread::spawn({
        let path = path.clone();
        move || {
            let store = Store::open(&path).unwrap();
            let mut tree = store.load(id).unwrap();
            for n in 0..40 {
                loop {
                    match edit::update_record(&store, &mut tree, "I1", "Fenster", |node, eol| {
                        node.add("OCCU", &format!("Beruf {n}"), eol);
                    }) {
                        Ok(_) => break,
                        Err(e) => assert!(e.is_stale(), "{e}"),
                    }
                }
            }
        }
    });
    for n in 0..40 {
        ok(&mut api, "create_person", json!({ "given": format!("Kind {n}") }));
        ok(&mut api, "add_fact", json!({ "record": "I1", "tag": "EDUC", "value": format!("Schule {n}") }));
    }
    writer.join().unwrap();
    let text = String::from_utf8(window.export(id, false).unwrap().bytes).unwrap();
    for n in 0..40 {
        assert!(text.contains(&format!("1 OCCU Beruf {n}\n")) && text.contains(&format!("1 EDUC Schule {n}\n")) && text.contains(&format!("1 NAME Kind {n} //\n")), "change {n} is lost");
    }
    // Every step back, whoever made it.
    let mut tree = window.load(id).unwrap();
    while window.undo_tree(&mut tree).unwrap().is_some() {}
    assert_eq!(window.export(id, false).unwrap().bytes, DEMO_GEDCOM);
}

/// Reads and edits the real family files where they are; prints only numbers.
#[test]
fn real_files_are_read_and_restored() {
    let files = testdata::real_files();
    for (n, file) in files.iter().enumerate() {
        let Ok(bytes) = std::fs::read(file) else {
            eprintln!("skipped, not there: file {n}");
            continue;
        };
        let mut api = api_with(&bytes);
        let tree = api.store().load(tree_id(&api)).unwrap();
        let ids: Vec<(String, &str)> = tree.records.iter().filter(|r| !r.node.xref.is_empty()).map(|r| (r.node.xref.clone(), r.rtype.tag())).collect();
        for (id, tag) in ids.iter().step_by((ids.len() / 400).max(1)) {
            let result = match *tag {
                "INDI" => api.call("get_person", &json!({ "person": id })),
                "FAM" => api.call("get_family", &json!({ "family": id })),
                _ => api.call("get_entry", &json!({ "record": id })),
            };
            assert!(result.is_ok(), "file {n}: {id} cannot be read");
        }
        for tool in ["run_checks", "find_duplicates", "statistics", "list_places", "search_persons"] {
            assert!(api.call(tool, &json!({})).is_ok(), "file {n}: {tool}");
        }
        let person = ids.iter().find(|(_, tag)| *tag == "INDI").unwrap().0.clone();
        let made = api.call("add_relative", &json!({ "person": person, "relation": "partner", "given": "Test" })).map_err(|_| "add_relative").unwrap();
        for tool in [("add_fact", json!({ "record": made["id"], "tag": "OCCU", "value": "Test" })), ("delete_record", json!({ "record": person }))] {
            assert!(api.call(tool.0, &tool.1).is_ok(), "file {n}: {}", tool.0);
        }
        for _ in 0..3 {
            assert!(api.call("undo", &json!({})).is_ok(), "file {n}");
        }
        assert!(export(&api) == bytes, "file {n}: undo does not restore the file");
        eprintln!("file {n}: {} records", ids.len());
    }
}

#[test]
fn line_ends_of_the_file_are_kept() {
    let source = String::from_utf8(DEMO_GEDCOM.to_vec()).unwrap().replace('\n', "\r\n");
    let mut api = undated(source.as_bytes());
    ok(&mut api, "add_fact", json!({ "record": "I31", "tag": "NOTE", "value": "Eins\nZwei" }));
    ok(&mut api, "create_source", json!({ "title": "T", "text": "a\r\nb" }));
    let out = text(&api);
    assert_eq!(out.matches('\n').count(), out.matches("\r\n").count());
    assert!(out.contains("1 NOTE Eins\r\n2 CONT Zwei\r\n") && out.contains("1 TEXT a\r\n2 CONT b\r\n"));
    assert_eq!(api.store().trees().unwrap()[0].eol, Eol::CrLf);
}

#[test]
fn undo_works_after_another_tree_was_changed() {
    let store = Store::open_in_memory().unwrap();
    store.import("a", "A", DEMO_GEDCOM, "").unwrap();
    store.import("b", "B", DEMO_GEDCOM, "").unwrap();
    let mut api = Api::new(store, None, false).unwrap();
    // The last record of the database goes, and the other tree gets a new one.
    let made = ok(&mut api, "create_note", json!({ "tree": "b", "text": "Letzter Datensatz" }));
    ok(&mut api, "delete_record", json!({ "tree": "b", "record": made["id"] }));
    ok(&mut api, "create_note", json!({ "tree": "a", "text": "Im anderen Baum" }));
    ok(&mut api, "undo", json!({ "tree": "b" }));
    let read = ok(&mut api, "get_entry", json!({ "tree": "b", "record": made["id"] }));
    assert_eq!(read["text"], "Letzter Datensatz");
    ok(&mut api, "undo", json!({ "tree": "b" }));
    assert!(ok(&mut api, "search_text", json!({ "tree": "a", "text": "Im anderen Baum" }))["total"] == 1);
    ok(&mut api, "undo", json!({ "tree": "a" }));
    for tree in api.store().trees().unwrap() {
        assert_eq!(api.store().export(tree.id, false).unwrap().bytes, DEMO_GEDCOM);
    }
}

#[test]
fn the_manual_names_every_tool() {
    let manual = include_str!("../docs/API.md");
    for tool in api::tools() {
        assert!(manual.contains(&format!("| `{}` |", tool.name)), "{} is missing in docs/API.md", tool.name);
    }
}

#[test]
fn an_exported_file_brings_the_coordinates() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.ged").to_string_lossy().into_owned();
    let mut api = api_with(b"0 HEAD\n0 @I1@ INDI\n1 BIRT\n2 PLAC Linz\n0 TRLR\n");
    api.store().set_location(&["Linz".to_string()], Some((48.3, 14.3))).unwrap();
    assert_eq!(ok(&mut api, "export_file", json!({ "path": path }))["places_with_coordinates"], 1);
    assert!(std::fs::read_to_string(&path).unwrap().contains("2 PLAC Linz\n3 MAP\n4 LATI N48.3\n4 LONG E14.3\n"));
}
