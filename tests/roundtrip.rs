//! Import and export must not change a file: byte for byte for every encoding TreeCraft can
//! write, and record for record after an edit elsewhere in the tree.
//!
//! The tests against real family files read them where they are (they are never copied into
//! the project) and are skipped if the files are missing. `TREECRAFT_REAL_GED` adds more files
//! (paths separated by `:`).

use treecraft::edit;
use treecraft::encoding::{self, Encoding};
use treecraft::gedcom::{self, Eol};
use treecraft::model::RecordType;
use treecraft::store::Store;

const DEMO: &str = include_str!("../assets/beispiel.ged");

fn real_files() -> Vec<std::path::PathBuf> {
    let mut files: Vec<std::path::PathBuf> = [
        "/pfad/zu/eigener.ged",
        "/pfad/zu/eigener.ged",
        "/pfad/zu/eigener.ged",
    ]
    .iter()
    .map(std::path::PathBuf::from)
    .collect();
    if let Ok(extra) = std::env::var("TREECRAFT_REAL_GED") {
        files.extend(extra.split(':').filter(|p| !p.is_empty()).map(std::path::PathBuf::from));
    }
    files.into_iter().filter(|p| p.exists()).collect()
}

/// Import, load, export; returns the exported bytes.
fn through_store(bytes: &[u8]) -> (Store, i64, Vec<u8>) {
    let store = Store::open_in_memory().unwrap();
    let report = store.import("test", "Test", bytes, "").unwrap();
    // Loading builds the tree in memory from the stored text; it must not change anything.
    let tree = store.load(report.tree_id).unwrap();
    assert_eq!(tree.records.len(), report.records);
    let out = store.export(report.tree_id, false).unwrap();
    assert!(out.note.is_none(), "{:?}", out.note);
    (store, report.tree_id, out.bytes)
}

fn assert_same_bytes(a: &[u8], b: &[u8], what: &str) {
    if a != b {
        let pos = a.iter().zip(b.iter()).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
        panic!("{what}: export differs from import at byte {pos} (lengths {} and {})", a.len(), b.len());
    }
}

#[test]
fn demo_file_roundtrips() {
    let (store, id, out) = through_store(DEMO.as_bytes());
    assert_same_bytes(DEMO.as_bytes(), &out, "beispiel.ged");
    let tree = store.load(id).unwrap();
    assert_eq!(tree.count(RecordType::Individual), 33);
    assert_eq!(tree.count(RecordType::Family), 12);
    assert_eq!(tree.count(RecordType::Media), 2);
    assert_eq!(tree.count(RecordType::Note), 1);
    assert_eq!(tree.count(RecordType::Other), 1);
}

#[test]
fn odd_files_roundtrip_byte_for_byte() {
    let crlf = DEMO.replace('\n', "\r\n");
    let mut with_bom = vec![0xEF, 0xBB, 0xBF];
    with_bom.extend_from_slice(crlf.as_bytes());
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("CRLF", crlf.clone().into_bytes()),
        ("BOM + CRLF", with_bom),
        ("CR", DEMO.replace('\n', "\r").into_bytes()),
        ("no final line end", DEMO.trim_end().as_bytes().to_vec()),
        ("mixed line ends", DEMO.replacen('\n', "\r\n", 40).into_bytes()),
        ("UTF-16LE", encoding::encode(&DEMO.replace("UTF-8", "UNICODE"), Encoding::Utf16Le, true).unwrap()),
        ("UTF-16BE", encoding::encode(&DEMO.replace("UTF-8", "UNICODE"), Encoding::Utf16Be, true).unwrap()),
        ("UTF-16LE without BOM", encoding::encode(DEMO, Encoding::Utf16Le, false).unwrap()),
        ("ANSI", b"0 HEAD\r\n1 CHAR ANSI\r\n0 @I1@ INDI\r\n1 NAME J\xFCrgen /M\xFCller/\r\n1 NOTE \x80 \x81 \x8D \xFF\r\n0 TRLR\r\n".to_vec()),
        ("IBMPC", b"0 HEAD\n1 CHAR IBMPC\n0 @I1@ INDI\n1 NAME J\x81rgen /M\x81ller/\n0 TRLR\n".to_vec()),
        ("MACINTOSH", b"0 HEAD\r1 CHAR MACINTOSH\r0 @I1@ INDI\r1 NAME J\x9Frgen /M\x9Fller/\r0 TRLR\r".to_vec()),
        (
            "unknown tags, odd spacing, junk",
            "Text vor dem Kopf\n0 HEAD\n1 CHAR UTF-8\n  1 _INDENT eingerückt\n\n0 @I1@ INDI\n1  NAME  Zwei  Leerzeichen /Im Namen/ \n1 _XYZ eigener Tag\n2 _TIEF @I1@\n3 CONC  mit führendem Leerzeichen\n\
             1 NOTE Zeile 1\n2 CONT\n2 CONT Zeile 3 mit @ und @@ und ä ö ü ß €\n2 CONC und angehängt \n5 SPRUNG Ebene übersprungen\nkeine GEDCOM-Zeile\n0 @I1@ INDI\n1 NOTE doppelte Kennung\n0 @X 1@ _CUSTOM Wert auf Ebene 0\n\
             0 @N1@ NOTE Notiz als Datensatz\n1 CONT zweite Zeile\n0 @M1@ OBJE\n1 FILE bild.jpg\n2 FORM jpg\n0 @U1@ SUBM\n1 NAME Einsender\n0 @U2@ SUBN\n0 @L1@ _LOC\n1 NAME Ort\n0 TRLR\nText nach dem Ende\n"
                .as_bytes()
                .to_vec(),
        ),
        ("no trailer", b"0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME A /B/".to_vec()),
    ];
    for (what, bytes) in cases {
        let (_, _, out) = through_store(&bytes);
        assert_same_bytes(&bytes, &out, what);
    }
}

#[test]
fn ansel_is_exported_as_utf8_with_a_corrected_header() {
    let bytes = b"0 HEAD\n1 CHAR ANSEL\n2 VERS 1985\n0 @I1@ INDI\n1 NAME J\xE8urgen /M\xE8uller/\n0 TRLR\n";
    let store = Store::open_in_memory().unwrap();
    let id = store.import("ansel", "Ansel", bytes, "").unwrap().tree_id;
    let out = store.export(id, false).unwrap();
    assert_eq!(out.encoding, Encoding::Utf8);
    assert!(out.note.is_some());
    assert_eq!(String::from_utf8(out.bytes).unwrap(), "0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Jürgen /Müller/\n0 TRLR\n");
}

#[test]
fn characters_outside_the_imported_encoding_force_utf8() {
    let bytes = b"0 HEAD\n1 CHAR ANSI\n0 @I1@ INDI\n1 NAME J\xFCrgen /M\xFCller/\n0 TRLR\n";
    let store = Store::open_in_memory().unwrap();
    let id = store.import("ansi", "Ansi", bytes, "").unwrap().tree_id;
    let mut tree = store.load(id).unwrap();
    let mut node = tree.node("I1").unwrap().clone();
    node.add("NOTE", "Dvořák", Eol::Lf);
    let rid = tree.get("I1").unwrap().id;
    edit::save_record(&store, &mut tree, rid, node, "Notiz").unwrap();
    let out = store.export(id, false).unwrap();
    assert_eq!(out.encoding, Encoding::Utf8);
    assert!(out.note.is_some());
    let text = String::from_utf8(out.bytes).unwrap();
    assert!(text.contains("1 CHAR UTF-8\n") && text.contains("Jürgen /Müller/") && text.contains("Dvořák"));
    // Forced UTF-8 export of an unchanged ANSI tree corrects the header as well.
    let id2 = store.import("ansi2", "Ansi", bytes, "").unwrap().tree_id;
    let out = store.export(id2, true).unwrap();
    assert!(String::from_utf8(out.bytes).unwrap().starts_with("0 HEAD\n1 CHAR UTF-8\n"));
}

/// After an edit only the edited records may differ; everything else stays byte for byte.
fn edit_touches_only_its_records(text: &str, what: &str) {
    let store = Store::open_in_memory().unwrap();
    let id = store.import("edit", "Edit", text.as_bytes(), "").unwrap().tree_id;
    let mut tree = store.load(id).unwrap();
    let Some(person) = tree.of_type(RecordType::Individual).map(|r| r.xref().to_string()).find(|x| !x.is_empty()) else { return };
    let before: Vec<String> = gedcom::split_records(text).into_iter().map(str::to_string).collect();

    // 1. Add a note with line breaks, a long line and special characters to one person.
    let note = format!("Erste Zeile\n\nDritte Zeile mit ä ö ü ß ř – {}Ende", "ein langes Wort nach dem anderen ".repeat(20));
    let mut node = tree.node(&person).unwrap().clone();
    node.add("NOTE", &note, tree.info.eol);
    node.add("_TC_TEST", "eigener Tag", tree.info.eol);
    let rid = tree.get(&person).unwrap().id;
    edit::save_record(&store, &mut tree, rid, node, "Notiz").unwrap();
    let exported = String::from_utf8(store.export(id, true).unwrap().bytes).unwrap();
    let after: Vec<&str> = gedcom::split_records(&exported);
    assert_eq!(before.len(), after.len(), "{what}: number of records");
    let mut different = 0;
    for (a, b) in before.iter().zip(&after) {
        if a != b {
            different += 1;
            let node = gedcom::parse_record(b);
            assert_eq!(node.xref, person, "{what}: an untouched record changed");
            assert_eq!(node.children.iter().rev().find(|c| c.tag == "NOTE").unwrap().text(), note);
            assert!(node.child("_TC_TEST").is_some());
        }
    }
    assert_eq!(different, 1, "{what}: exactly one record differs");

    // 2. A new child: one new person and one new family, plus the link in the parent.
    let own_families = tree.person(&person).unwrap().fams.clone();
    let child = edit::add_relative(&store, &mut tree, &person, edit::Relation::Child, edit::Who::New(&edit::NewPerson { given: "Test".into(), surname: "Kind".into(), ..Default::default() }), None).unwrap();
    let exported2 = String::from_utf8(store.export(id, true).unwrap().bytes).unwrap();
    let after2 = gedcom::split_records(&exported2);
    let untouched: Vec<&&str> = after.iter().filter(|r| gedcom::parse_record(r).xref != person && !own_families.contains(&gedcom::parse_record(r).xref)).collect();
    for record in &untouched {
        assert!(after2.contains(record), "{what}: a record was lost or changed by adding a child");
    }
    assert!(after2.iter().any(|r| gedcom::parse_record(r).xref == child));

    // 3. Undo everything: the export is the imported file again.
    while store.undo(id).unwrap().is_some() {}
    let restored = store.export(id, false).unwrap().bytes;
    assert_same_bytes(&encoding::encode(text, tree.info.encoding, tree.info.bom).unwrap(), &restored, what);

    // 4. The search tables match a fresh build after all this.
    let dump = store.index_dump(id).unwrap();
    store.rebuild_index(id).unwrap();
    assert_eq!(dump, store.index_dump(id).unwrap(), "{what}: search tables out of step");
}

#[test]
fn editing_the_demo_file_changes_only_what_was_edited() {
    edit_touches_only_its_records(DEMO, "beispiel.ged");
    edit_touches_only_its_records(&DEMO.replace('\n', "\r\n"), "beispiel.ged CRLF");
}

#[test]
fn real_files_roundtrip_byte_for_byte() {
    let files = real_files();
    if files.is_empty() {
        eprintln!("keine echten GEDCOM-Dateien gefunden – Test übersprungen");
        return;
    }
    for path in files {
        let bytes = std::fs::read(&path).unwrap();
        let (store, id, out) = through_store(&bytes);
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        assert_same_bytes(&bytes, &out, &name);
        // Every single record must come back from the node tree unchanged as well.
        let tree = store.load(id).unwrap();
        let text = encoding::decode(&bytes).text;
        let pieces = gedcom::split_records(&text);
        assert_eq!(pieces.len(), tree.records.len());
        for (piece, record) in pieces.iter().zip(&tree.records) {
            assert_eq!(gedcom::write_record(&record.node), *piece, "{name}: record {}", record.xref());
        }
        eprintln!("{name}: {} Datensätze, {} Bytes, {} – identisch", tree.records.len(), bytes.len(), tree.info.encoding.name());
    }
}

#[test]
fn real_files_survive_an_edit_elsewhere() {
    for path in real_files() {
        let decoded = encoding::decode(&std::fs::read(&path).unwrap());
        if decoded.encoding != Encoding::Utf8 || decoded.bom {
            continue;
        }
        edit_touches_only_its_records(&decoded.text, &path.file_name().unwrap().to_string_lossy());
    }
}

#[test]
fn database_file_keeps_trees_between_runs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("treecraft.sqlite");
    let id = {
        let store = Store::open(&path).unwrap();
        store.import("Beispiel", "Familie Baumgartner", DEMO.as_bytes(), "beispiel.ged").unwrap().tree_id
    };
    let store = Store::open(&path).unwrap();
    let trees = store.trees().unwrap();
    assert_eq!(trees.len(), 1);
    assert_eq!((trees[0].id, trees[0].title.as_str(), trees[0].eol), (id, "Familie Baumgartner", Eol::Lf));
    assert_same_bytes(DEMO.as_bytes(), &store.export(id, false).unwrap().bytes, "after reopening");
    // Two trees side by side, same names get a number.
    let second = store.import("Beispiel", "Zweiter", DEMO.as_bytes(), "").unwrap().tree_id;
    assert_eq!(store.tree_info(second).unwrap().name, "Beispiel 2");
    store.delete_tree(id).unwrap();
    assert_eq!(store.trees().unwrap().len(), 1);
    assert_eq!(store.count("record", id).unwrap(), 0);
    assert_eq!(store.count("name", id).unwrap(), 0);
    assert!(store.count("name", second).unwrap() > 30);
}
