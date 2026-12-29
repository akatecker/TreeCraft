//! Coordinates from the table of places in exported GEDCOM files.

use treecraft::places::{places, split_place};
use treecraft::store::Store;

fn store_with(text: &[u8]) -> (Store, i64) {
    let store = Store::open_in_memory().unwrap();
    let id = store.import("t", "T", text, "").unwrap().tree_id;
    for (place, lat, lon) in [("Linz, Oberösterreich, Österreich", 48.30639, 14.28611), ("Oberösterreich, Österreich", 48.2, 14.0), ("Buenos Aires", -34.6, -58.38)] {
        store.set_location(&split_place(place), Some((lat, lon))).unwrap();
    }
    (store, id)
}

fn written(text: &str) -> (String, usize) {
    let (store, id) = store_with(text.as_bytes());
    assert!(store.export(id, false).unwrap().bytes == text.as_bytes(), "the tree itself stays as it is");
    let out = store.export_with_places(id, false).unwrap();
    assert!(store.export(id, false).unwrap().bytes == text.as_bytes(), "exporting changes nothing in the tree");
    (String::from_utf8(out.bytes).unwrap(), out.coords)
}

const MAP_LINZ: &str = "3 MAP\n4 LATI N48.30639\n4 LONG E14.28611\n";

#[test]
fn known_places_get_their_coordinates() {
    let body = |a: &str, b: &str, c: &str| format!("0 HEAD\n1 PLAC\n2 FORM Ort, Land, Staat\n0 @I1@ INDI\n1 BIRT\n2 DATE 1850\n2 PLAC Linz, Oberösterreich, Österreich\n{a}2 NOTE x\n1 DEAT\n2 PLAC Buenos Aires\n{b}0 @F1@ FAM\n1 MARR\n2 PLAC  linz,Oberösterreich ,Österreich\n{c}0 TRLR\n");
    let (text, n) = written(&body("", "", ""));
    assert_eq!(text, body(MAP_LINZ, "3 MAP\n4 LATI S34.6\n4 LONG W58.38\n", MAP_LINZ));
    assert_eq!(n, 3);
}

#[test]
fn nothing_is_guessed_and_nothing_is_replaced() {
    for text in [
        // Only the region is known: its middle is not where the village lies.
        "0 HEAD\n0 @I1@ INDI\n1 BIRT\n2 PLAC Kleindorf, Oberösterreich, Österreich\n0 TRLR\n",
        // The file has coordinates already, right or wrong.
        "0 HEAD\n0 @I1@ INDI\n1 BIRT\n2 PLAC Linz, Oberösterreich, Österreich\n3 MAP\n4 LATI N1\n4 LONG E2\n1 DEAT\n2 PLAC Linz, Oberösterreich, Österreich\n3 MAP\n0 TRLR\n",
        // Here GEDCOM allows no coordinates.
        "0 HEAD\n1 PLAC Linz, Oberösterreich, Österreich\n0 @I1@ INDI\n1 BAPL\n2 PLAC Linz, Oberösterreich, Österreich\n0 @S1@ SOUR\n1 DATA\n2 EVEN BIRT\n3 PLAC Linz, Oberösterreich, Österreich\n0 TRLR\n",
        "0 HEAD\n0 @I1@ INDI\n1 BIRT\n2 PLAC\n0 TRLR\n",
    ] {
        assert_eq!(written(text), (text.to_string(), 0));
    }
}

#[test]
fn odd_lines_stay_as_they_are() {
    // Wrapped place, notes and forms below it, lower case tags, blank lines, spaces.
    let (text, n) = written("0 HEAD\n0 @I1@ INDI\n1 birt\n2 plac Linz, Ober\n3 CONC österreich, Österreich\n3 FORM a, b, c\n3 NOTE y\n\n  1  DEAT Y\n0 TRLR\n");
    assert_eq!(text, format!("0 HEAD\n0 @I1@ INDI\n1 birt\n2 plac Linz, Ober\n3 CONC österreich, Österreich\n3 FORM a, b, c\n{MAP_LINZ}3 NOTE y\n\n  1  DEAT Y\n0 TRLR\n"));
    assert_eq!(n, 1);
    // Windows line ends, and a file that stops in the middle.
    let (text, _) = written("0 HEAD\r\n0 @I1@ INDI\r\n1 BIRT\r\n2 PLAC Buenos Aires");
    assert_eq!(text, "0 HEAD\r\n0 @I1@ INDI\r\n1 BIRT\r\n2 PLAC Buenos Aires\r\n3 MAP\r\n4 LATI S34.6\r\n4 LONG W58.38\r\n");
}

#[test]
fn the_file_is_read_back_with_its_coordinates() {
    let (store, id) = store_with(include_bytes!("../assets/beispiel.ged"));
    let out = store.export_with_places(id, false).unwrap();
    assert!(out.coords > 10, "{}", out.coords);
    // A computer that knows no places.
    let other = Store::open_in_memory().unwrap();
    let id = other.import("t", "T", &out.bytes, "").unwrap().tree_id;
    let tree = other.load(id).unwrap();
    let linz = places(&tree).into_iter().find(|p| p.full == "Linz, Oberösterreich, Österreich").unwrap();
    assert_eq!(linz.own_coords, Some((48.30639, 14.28611)));
    // Without the new lines it is the old file.
    let text = String::from_utf8(out.bytes.clone()).unwrap();
    let without: String = text.split_inclusive('\n').filter(|l| !["3 MAP", "4 LATI", "4 LONG"].iter().any(|t| l.starts_with(t))).collect();
    assert!(without.as_bytes() == include_bytes!("../assets/beispiel.ged"));
    // Exporting the copy again adds nothing a second time.
    let again = other.export_with_places(id, false).unwrap();
    assert!(again.bytes == out.bytes && again.coords == 0);
}

#[test]
fn it_can_be_switched_off() {
    let demo = include_bytes!("../assets/beispiel.ged");
    let (store, id) = store_with(demo);
    assert!(store.exports_places());
    store.set_setting("export_places", "0").unwrap();
    assert!(!store.exports_places());
    let out = store.export_with_places(id, false).unwrap();
    assert!(out.bytes == demo && out.coords == 0);
}

/// The real files, read where they lie; only counted, nothing shown or kept.
#[test]
fn real_files_only_gain_lines_with_coordinates() {
    let files = [
        "/pfad/zu/eigener.ged",
        "/pfad/zu/eigener.ged",
        "/pfad/zu/eigener.ged",
    ];
    for (number, path) in files.iter().enumerate() {
        let Ok(bytes) = std::fs::read(path) else { continue };
        let store = Store::open_in_memory().unwrap();
        let id = store.import("t", "T", &bytes, "").unwrap().tree_id;
        // Invented coordinates for every place.
        for (i, place) in places(&store.load(id).unwrap()).iter().enumerate() {
            store.set_location(&place.path, Some((45.0 + (i % 40) as f64 / 10.0, 10.0 + (i % 60) as f64 / 10.0))).unwrap();
        }
        let out = store.export_with_places(id, false).unwrap();
        assert!(out.coords > 0, "file {number}");
        let mut left: Vec<&[u8]> = out.bytes.split_inclusive(|b| *b == b'\n').collect();
        assert_eq!(left.len(), bytes.split_inclusive(|b| *b == b'\n').count() + 3 * out.coords, "file {number}");
        let old: std::collections::HashSet<&[u8]> = bytes.split_inclusive(|b| *b == b'\n').collect();
        left.retain(|l| old.contains(l) || !(l.starts_with(b"3 MAP") || l.starts_with(b"4 LATI ") || l.starts_with(b"4 LONG ")));
        assert!(left.concat() == bytes, "file {number}: something else changed");
    }
}
