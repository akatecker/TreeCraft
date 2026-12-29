//! Files, data and edits a genealogy program should never meet but does: broken and foreign
//! files, contradictory data, loops, very long and very many lines, and long random series of
//! edits. Nothing may panic, get lost or be refused without a reason the user understands.
//!
//! All data is invented. Random tests use a small generator with fixed seeds, so a failure
//! comes back on every run. The very large trees run only on request:
//! `cargo test --release --test robustness -- --ignored --nocapture`

use std::time::Instant;

use treecraft::checks::{self, Finding, Severity};
use treecraft::date::GedDate;
use treecraft::edit::{self, NewPerson, Part, Relation, Who};
use treecraft::encoding::{self, Encoding};
use treecraft::gedcom::{self, Eol, Node};
use treecraft::model::{RecordType, Sex, Tree};
use treecraft::store::Store;
use treecraft::{places, relation, stats};

const DEMO: &str = include_str!("../assets/beispiel.ged");

/// Small generator with a fixed seed (xorshift).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    fn pick<'a, T>(&mut self, list: &'a [T]) -> &'a T {
        &list[self.below(list.len())]
    }
}

fn open(bytes: &[u8]) -> (Store, Tree) {
    let store = Store::open_in_memory().unwrap();
    let id = store.import("t", "T", bytes, "").unwrap_or_else(|e| panic!("import refused: {e}")).tree_id;
    let tree = store.load(id).unwrap();
    (store, tree)
}

fn export(store: &Store, tree: &Tree) -> Vec<u8> {
    store.export(tree.info.id, false).unwrap().bytes
}

fn export_text(store: &Store, tree: &Tree) -> String {
    String::from_utf8(export(store, tree)).unwrap()
}

fn record_text(tree: &Tree, xref: &str) -> String {
    gedcom::write_record(tree.node(xref).unwrap())
}

/// Everything the program works out from a tree without a window; must never panic or hang.
fn analyse(tree: &Tree) -> Vec<Finding> {
    let findings = checks::check(tree);
    checks::duplicates(tree);
    stats::compute(tree);
    stats::anniversaries(tree, 3, None, 2026);
    places::places(tree);
    let persons: Vec<&str> = tree.of_type(RecordType::Individual).map(|r| r.xref()).collect();
    for x in persons.iter().take(12) {
        tree.title(x);
        tree.lifespan(x);
        tree.children(x);
        for y in persons.iter().rev().take(6) {
            if let Some(path) = relation::find(tree, x, y) {
                relation::describe(tree, &path);
            }
        }
    }
    findings
}

fn texts(findings: &[Finding]) -> Vec<&str> {
    findings.iter().map(|f| f.text.as_str()).collect()
}

#[track_caller]
fn assert_finding(findings: &[Finding], part: &str) {
    assert!(findings.iter().any(|f| f.text.contains(part)), "missing „{part}“ in {:#?}", texts(findings));
}

// ----- files -----

#[test]
fn files_without_gedcom_are_refused_with_a_reason() {
    let mut noise = Rng(7);
    let png: Vec<u8> = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".iter().copied().chain((0..60_000).map(|_| noise.next() as u8)).collect();
    let zip: Vec<u8> = b"PK\x03\x04\x14\0\0\0\x08\0gedcom.ged".iter().copied().chain((0..60_000).map(|_| noise.next() as u8)).collect();
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        ("empty", vec![], "leer"),
        ("only a BOM", vec![0xEF, 0xBB, 0xBF], "leer"),
        ("UTF-16 BOM", vec![0xFF, 0xFE], "leer"),
        ("blank lines", b"\r\n \n\t\n".to_vec(), "leer"),
        ("one byte", b"0".to_vec(), "keine GEDCOM-Datei"),
        ("one other byte", vec![0xFF], "keine GEDCOM-Datei"),
        ("NUL bytes", vec![0; 5000], "keine GEDCOM-Datei"),
        ("PNG", png, "Bild"),
        ("ZIP", zip, "ZIP"),
        ("HTML", b"<!DOCTYPE html>\n<html><body>\n0 Treffer gefunden\n</body></html>\n".to_vec(), "HTML"),
        ("JSON", b"{\n  \"persons\": [\n0 , 1 ]\n}\n".to_vec(), "keine GEDCOM-Datei"),
        ("text", "Liebe Tante,\n0 Grad hat es hier.\n1 Kind ist krank.\n".as_bytes().to_vec(), "keine GEDCOM-Datei"),
        ("PDF", b"%PDF-1.4\n0 1 obj\n0 65535 f\n".to_vec(), "PDF"),
        ("SQLite", b"SQLite format 3\0abc".to_vec(), "Datenbank"),
        ("only a header", b"0 HEAD\n1 CHAR UTF-8\n".to_vec(), "keine Datensätze"),
    ];
    let store = Store::open_in_memory().unwrap();
    for (what, bytes, reason) in cases {
        match store.import("x", "X", &bytes, "") {
            Ok(_) => panic!("{what}: was imported"),
            Err(e) => assert!(e.to_string().contains(reason), "{what}: „{e}“ does not mention „{reason}“"),
        }
    }
    assert!(store.trees().unwrap().is_empty(), "a refused file leaves no tree behind");
    // Complete, but nobody in it (a new tree of another program): read, and said.
    let report = store.import("x", "X", b"0 HEAD\n1 CHAR UTF-8\n0 TRLR\n", "").unwrap();
    assert!(report.note.unwrap().contains("keine Personen"));
}

/// Files that are ugly but hold a person: imported, the person is found, the export is the
/// file again.
#[test]
fn ugly_files_are_read_and_come_out_unchanged() {
    let person = |tag: &str| format!("0 @I1@ {tag}\n1 NAME Jörg /Müller/\n1 SEX M\n");
    let long = "x".repeat(1_200_000);
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("no HEAD, no TRLR", person("INDI").into_bytes()),
        ("lower case tags", "0 head\n1 char UTF-8\n0 @I1@ indi\n1 name Jörg /Müller/\n1 sex M\n0 trlr\n".into()),
        ("text behind TRLR", format!("0 HEAD\n{}0 TRLR\nund noch etwas\n\n\u{1a}", person("INDI")).into_bytes()),
        ("text before HEAD", format!("Export von Programm X\n\n0 HEAD\n{}0 TRLR\n", person("INDI")).into_bytes()),
        ("NUL and control characters", format!("0 HEAD\n{}1 NOTE a\0b\u{1}\u{7f}\u{85}c\n0 TRLR\n\0\0\0", person("INDI")).into_bytes()),
        ("level jumps", format!("0 HEAD\n{}3 DATE 1900\n1 BIRT\n7 DATE 1900\n0 TRLR\n", person("INDI")).into_bytes()),
        ("odd levels", format!("0 HEAD\n{}-1 X y\n99999 DEEP z\n4294967295 MAX\n99999999999999 OVER\n1.5 HALF\n0 TRLR\n", person("INDI")).into_bytes()),
        ("tabs and leading blanks", "\t0 HEAD\n  0\t@I1@\tINDI\n\t\t1\tNAME\tJörg /Müller/\n 1 SEX M\n0 TRLR\n".into()),
        ("a line of more than 1 MB", format!("0 HEAD\n{}1 NOTE {long}\n1 _LONG {long}\n0 TRLR\n", person("INDI")).into_bytes()),
        ("mixed line ends", "0 HEAD\r\n0 @I1@ INDI\r1 NAME Jörg /Müller/\n\r1 SEX M\r\n\r\n0 TRLR".into()),
        ("GEDCOM 3 style", "0 HEAD\n1 SOUR PAF 2.0\n1 DEST ANSTFILE\n0 @1@ INDI\n1 NAME Jörg /Müller/\n1 SEX M\n0 TRLR\n".into()),
        ("GEDCOM 7", "\u{FEFF}0 HEAD\n1 GEDC\n2 VERS 7.0\n0 @I1@ INDI\n1 NAME Jörg /Müller/\n1 SEX M\n1 FAMC @VOID@\n1 NOTE @@handle\n0 TRLR\n".into()),
        ("doubled references", format!("0 HEAD\n{}{}0 TRLR\n", person("INDI"), person("INDI")).into_bytes()),
        ("reference with a space", "0 HEAD\n0 @I 1@ INDI\n1 NAME Jörg /Müller/\n1 SEX M\n1 FAMS @F 1@\n0 @F 1@ FAM\n1 HUSB @I 1@\n0 TRLR\n".into()),
        ("references with umlauts and long ones", format!("0 HEAD\n0 @Jörg_ä€@ INDI\n1 NAME Jörg /Müller/\n1 SEX M\n1 FAMS @F{0}@\n0 @F{0}@ FAM\n1 HUSB @Jörg_ä€@\n0 TRLR\n", "9".repeat(3000)).into_bytes()),
        ("empty reference", "0 HEAD\n0 @@ INDI\n1 NAME Jörg /Müller/\n1 SEX M\n0 TRLR\n".into()),
    ];
    for (what, bytes) in cases {
        let (store, tree) = open(&bytes);
        assert!(export(&store, &tree) == bytes, "{what}: the export differs from the file");
        let found = tree.records.iter().any(|r| matches!(&r.summary, treecraft::model::Summary::Person(p) if p.sex == Sex::Male && p.names[0].full == "Jörg Müller"));
        assert!(found, "{what}: the person is not recognised");
        analyse(&tree);
        store.rebuild_index(tree.info.id).unwrap();
    }
}

/// A download that broke off: whatever is left is kept byte for byte, and the umlauts in
/// front of the break are still umlauts.
#[test]
fn files_cut_off_anywhere_keep_their_text() {
    let text = "0 HEAD\r\n1 CHAR UTF-8\r\n0 @I1@ INDI\r\n1 NAME Jürgen /Größe/\r\n1 NOTE Dvořák 😀 €\r\n0 TRLR\r\n";
    for (encoding, bom) in [(Encoding::Utf8, false), (Encoding::Utf8, true), (Encoding::Utf16Le, true), (Encoding::Utf16Be, true), (Encoding::Utf16Le, false)] {
        let bytes = encoding::encode(text, encoding, bom).unwrap();
        for cut in 0..=bytes.len() {
            let store = Store::open_in_memory().unwrap();
            let Ok(report) = store.import("t", "T", &bytes[..cut], "") else {
                assert!(cut < bytes.len() / 2, "{} cut at {cut} was refused", encoding.name());
                continue;
            };
            assert_eq!(report.encoding, encoding, "cut at {cut}");
            let out = store.export(report.tree_id, false).unwrap();
            assert!(out.note.is_none() && out.bytes == bytes[..cut], "{} cut at {cut}: the export differs", encoding.name());
            let tree = store.load(report.tree_id).unwrap();
            assert!(report.note.is_some() || tree.records.last().unwrap().rtype == RecordType::Trailer, "cut at {cut}: the user is not told");
            let Some(node) = tree.node("I1") else { continue };
            if gedcom::write_record(node).contains("Größe") {
                assert_eq!(tree.person_name("I1").trim_end_matches(|c| c == ' ' || encoding::is_broken(c)), "Jürgen Größe");
            } else {
                assert!(!record_text(&tree, "I1").contains('Ã'), "cut at {cut}: umlauts were lost");
            }
        }
    }
}

#[test]
fn a_few_broken_bytes_do_not_spoil_a_utf8_file() {
    // One Latin-1 character in a file that is UTF-8 everywhere else.
    let mut bytes = "0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Jürgen /Müller/\n1 NOTE Straße in Šumava\n1 NOTE Stra".as_bytes().to_vec();
    bytes.extend_from_slice(b"\xDFe\n0 TRLR\n");
    let (store, mut tree) = open(&bytes);
    assert_eq!(tree.info.encoding, Encoding::Utf8);
    assert_eq!(tree.person_name("I1"), "Jürgen Müller");
    assert!(export(&store, &tree) == bytes);
    // Also after an edit next to it, and with a character that looks like the escape itself.
    edit::update_record(&store, &mut tree, "I1", "x", |node, eol| {
        node.add("OCCU", "Bäcker \u{10FFFF}", eol);
    })
    .unwrap();
    let out = export(&store, &tree);
    assert!(out.windows(7).any(|w| w == b"Stra\xDFe\n"));
    let real = "0 HEAD\n0 @I1@ INDI\n1 NOTE \u{10FFFF}\u{10FF80}\u{10F800} ä\n0 TRLR\n";
    for encoding in [Encoding::Utf8, Encoding::Utf16Le, Encoding::Utf16Be] {
        let bytes = encoding::encode(&encoding::decode(real.as_bytes()).text, Encoding::Utf8, false).unwrap();
        assert_eq!(bytes, real.as_bytes());
        let utf16: Vec<u8> = [0xFEu8, 0xFF].into_iter().chain(real.encode_utf16().flat_map(u16::to_be_bytes)).collect();
        let d = encoding::decode(&utf16);
        assert_eq!(encoding::encode(&d.text, d.encoding, d.bom).unwrap(), utf16, "{}", encoding.name());
    }
    // Lone halves of UTF-16 pairs survive as well.
    let mut utf16 = encoding::encode("0 HEAD\n0 @I1@ INDI\n1 NAME ", Encoding::Utf16Le, true).unwrap();
    utf16.extend_from_slice(&[0x3D, 0xD8, b'a', 0, 0x00, 0xDC, b'\n', 0, 0x41]);
    let (store, tree) = open(&utf16);
    assert!(export(&store, &tree) == utf16);
    // Written as UTF-8 on request the file is valid UTF-8.
    assert!(String::from_utf8(store.export(tree.info.id, true).unwrap().bytes).is_ok());
}

#[test]
fn a_wrong_character_set_in_the_header_is_seen_through() {
    let name = |bytes: &[u8]| {
        let (store, tree) = open(bytes);
        if tree.info.encoding.is_exact() {
            assert!(export(&store, &tree) == bytes);
        }
        (tree.info.encoding, tree.person_name("I1"))
    };
    // Says ANSEL, is UTF-8.
    assert_eq!(name("0 HEAD\n1 CHAR ANSEL\n0 @I1@ INDI\n1 NAME Jürgen /Dvořák/\n".as_bytes()), (Encoding::Utf8, "Jürgen Dvořák".into()));
    // Says ANSEL, is Windows-1252: reading it as ANSEL would lose the letters.
    assert_eq!(name(b"0 HEAD\n1 CHAR ANSEL\n0 @I1@ INDI\n1 NAME J\xFCrgen /B\xE4\xDFler/\n"), (Encoding::Cp1252, "Jürgen Bäßler".into()));
    // Says UTF-8 (or nothing), is ANSEL.
    assert_eq!(name(b"0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME J\xE8urgen /M\xE8uller/\n"), (Encoding::Ansel, "Jürgen Müller".into()));
    assert_eq!(name(b"0 HEAD\n0 @I1@ INDI\n1 NAME J\xE8urgen /M\xE8uller/\n"), (Encoding::Ansel, "Jürgen Müller".into()));
    // Real ANSEL and real Windows-1252 stay what they are, also with French accents.
    assert_eq!(name(b"0 HEAD\n1 CHAR ANSEL\n0 @I1@ INDI\n1 NAME J\xE8urgen /Dvo\xE9r\xE2ak/\n"), (Encoding::Ansel, "Jürgen Dvořák".into()));
    assert_eq!(name(b"0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME H\xE9l\xE8ne /Lef\xE8vre/\n"), (Encoding::Cp1252, "Hélène Lefèvre".into()));
}

#[test]
fn many_lines_and_deep_nesting() {
    // 200 000 lines in one record, 100 000 levels.
    let mut text = String::from("0 HEAD\n0 @I1@ INDI\n1 NAME A /B/\n");
    for i in 0..100_000 {
        text.push_str(&format!("2 CONT Zeile {i}\n"));
    }
    for level in 1..100_000 {
        text.push_str(&format!("{level} X\n"));
    }
    text.push_str("0 TRLR\n");
    let (store, tree) = open(text.as_bytes());
    assert!(export(&store, &tree) == text.as_bytes());
    analyse(&tree);
}

/// Thousands of damaged copies of the demo file: no panic, and what was imported comes out
/// byte for byte (as far as the encoding is exact).
fn damaged_files(seed: u64, rounds: usize) {
    let sources: Vec<Vec<u8>> = vec![
        DEMO.as_bytes().to_vec(),
        DEMO.replace('\n', "\r\n").into_bytes(),
        encoding::encode(&DEMO.replace("UTF-8", "UNICODE"), Encoding::Utf16Le, true).unwrap(),
        encoding::encode(&DEMO.replace("UTF-8", "ANSI"), Encoding::Cp1252, false).unwrap_or_else(|| DEMO.as_bytes().to_vec()),
    ];
    let snippets: [&[u8]; 26] = [
        b"\n", b"\r", b"\r\n", b"0 ", b"1 ", b"2 ", b" ", b"\t", b"@", b"@@", b"/", b"\0", b"\xFF", b"\xC3", b"\xE8", b"\xED\xA0\x80", b"\xF4\x8F\xBF\xBF", b"0 @I1@ INDI\n", b"1 FAMC @F1@\n", b"1 FAMS @I1@\n", b"2 DATE 31 FEB 0\n",
        b"2 DATE BET 1900 AND\n", b"1 HUSB @I3@\n", b"1 NAME\n", b"CONC", b"99999 ",
    ];
    let mut rng = Rng(seed);
    let store = Store::open_in_memory().unwrap();
    for round in 0..rounds {
        let mut bytes = rng.pick(&sources).clone();
        // Mostly a part of the file: many small files find more than a few large ones.
        let start = rng.below(bytes.len());
        let len = 200 + rng.below(3000);
        bytes = bytes[start..(start + len).min(bytes.len())].to_vec();
        for _ in 0..1 + rng.below(8) {
            let at = rng.below(bytes.len());
            match rng.below(6) {
                0 => bytes[at] = rng.next() as u8,
                1 => bytes.truncate(at.max(1)),
                2 => {
                    bytes.remove(at);
                }
                3 => {
                    let to = (at + rng.below(200)).min(bytes.len());
                    let piece = bytes[at..to].to_vec();
                    let target = rng.below(bytes.len());
                    bytes.splice(target..target, piece);
                }
                4 => {
                    let to = (at + rng.below(60)).min(bytes.len());
                    bytes.drain(at..to);
                }
                _ => {
                    let snippet = *rng.pick(&snippets);
                    bytes.splice(at..at, snippet.iter().copied());
                }
            }
            if bytes.is_empty() {
                bytes.push(b'0');
            }
        }
        let decoded = encoding::decode(&bytes);
        if decoded.encoding.is_exact() {
            assert!(encoding::encode(&decoded.text, decoded.encoding, decoded.bom).as_deref() == Some(&bytes[..]), "round {round}: decoding is not reversible ({})", decoded.encoding.name());
        }
        let Ok(report) = store.import("t", "T", &bytes, "") else { continue };
        let tree = store.load(report.tree_id).unwrap();
        if tree.info.encoding.is_exact() {
            assert!(export(&store, &tree) == bytes, "round {round}: the export differs");
        }
        analyse(&tree);
        store.delete_tree(report.tree_id).unwrap();
    }
}

#[test]
fn damaged_files_never_panic_and_stay_exact() {
    damaged_files(0x9E3779B97F4A7C15, 3000);
}

/// `cargo test --release --test robustness more_damaged -- --ignored`
#[test]
#[ignore]
fn more_damaged_files() {
    damaged_files(12345, 200_000);
}

// ----- data -----

/// Persons and families that contradict themselves in every way that came to mind.
#[test]
fn impossible_families_are_reported() {
    let find = |body: &str| analyse(&open(format!("0 HEAD\n1 CHAR UTF-8\n{body}0 TRLR\n").as_bytes()).1);
    let who = |x: &str, rest: &str| format!("0 @{x}@ INDI\n1 NAME {x} /Test/\n1 SEX M\n{rest}");
    // Own father, own child, own partner.
    let own = find(&(who("I1", "1 FAMS @F1@\n1 FAMC @F1@\n") + "0 @F1@ FAM\n1 HUSB @I1@\n1 CHIL @I1@\n"));
    assert_finding(&own, "I1 Test steht in derselben Familie als Partner und als Kind.");
    let own = find(&(who("I1", "1 FAMS @F1@\n") + "0 @F1@ FAM\n1 HUSB @I1@\n1 WIFE @I1@\n"));
    assert_finding(&own, "I1 Test steht in der Familie zweimal als Partner.");
    // Loops of two, three and seven generations.
    for n in [2, 3, 7] {
        let mut body = String::new();
        for i in 0..n {
            body += &who(&format!("I{i}"), &format!("1 FAMS @F{i}@\n1 FAMC @F{}@\n", (i + 1) % n));
            body += &format!("0 @F{i}@ FAM\n1 HUSB @I{i}@\n1 CHIL @I{}@\n", (i + n - 1) % n);
        }
        let loops = find(&body);
        let hits: Vec<_> = loops.iter().filter(|f| f.text.contains("eigener Vorfahre")).collect();
        assert_eq!(hits.len(), 1, "one finding for the whole loop: {:#?}", texts(&loops));
        assert_eq!(hits[0].severity, Severity::Error);
        assert!((0..n).all(|i| hits[0].text.contains(&format!("I{i} Test"))), "{}", hits[0].text);
    }
    // The same child twice, two husbands, three partners, links to the wrong kind of record.
    let odd = find(
        &(who("I1", "1 FAMS @F1@\n") + &who("I2", "1 FAMS @F1@\n") + &who("I3", "1 FAMC @F1@\n1 FAMC @F1@\n") + &who("I4", "1 FAMS @F1@\n1 FAMC @I1@\n") + "0 @F1@ FAM\n1 HUSB @I1@\n1 HUSB @I2@\n1 WIFE @I4@\n1 CHIL @I3@\n1 CHIL @I3@\n1 CHIL @F1@\n"),
    );
    assert_finding(&odd, "Kind I3 Test ist zweimal eingetragen.");
    assert_finding(&odd, "Die Familie hat 3 Partner.");
    assert_finding(&odd, "Familie der Eltern verweist auf @I1@, das ist eine Person, keine Familie.");
    assert_finding(&odd, "Kind verweist auf @F1@, das ist eine Familie, keine Person.");
    assert!(!texts(&odd).iter().any(|t| t.contains("die Familie nennt die Person aber nicht")), "{:#?}", texts(&odd));
    // Two husbands (or two wives) are a couple, nothing to complain about.
    let couple = open((String::from("0 HEAD\n") + &who("I1", "1 FAMS @F1@\n") + &who("I2", "1 FAMS @F1@\n") + "0 @F1@ FAM\n1 HUSB @I1@\n1 HUSB @I2@\n0 TRLR\n").as_bytes()).1;
    assert_eq!(couple.partner_families("I1")[0].1.as_deref(), Some("I2"));
    assert_eq!(couple.partner_families("I2")[0].1.as_deref(), Some("I1"));
    assert!(analyse(&couple).iter().all(|f| f.severity == Severity::Hint), "{:#?}", analyse(&couple));
    // Records nobody can point to, and lines that are no GEDCOM.
    let lost = find("0 INDI\n1 NAME Ohne /Kennung/\n0 @I1@ INDI\n1 NAME A /B/\n1 SEX M\n1 NOTE Anfang\nund weiter ohne Ebene\n");
    assert_finding(&lost, "ohne Kennung");
    assert_finding(&lost, "„und weiter ohne Ebene“");
    // `@VOID@` of GEDCOM 7 means "nobody", not a missing record.
    let void = find(&(who("I1", "1 FAMC @VOID@\n1 FAMS @F1@\n") + "0 @F1@ FAM\n1 HUSB @I1@\n1 WIFE @VOID@\n1 CHIL @VOID@\n"));
    assert!(void.iter().all(|f| f.severity == Severity::Hint), "{void:#?}");
}

#[test]
fn contradictory_dates_are_reported_in_plain_words() {
    let find = |father: &str, mother: &str, child: &str, marriage: &str| {
        let person = |x: &str, sex: &str, dates: &str, link: &str| format!("0 @{x}@ INDI\n1 NAME {x} /Test/\n1 SEX {sex}\n{dates}1 {link} @F1@\n");
        let body = person("I1", "M", father, "FAMS") + &person("I2", "F", mother, "FAMS") + &person("I3", "F", child, "FAMC");
        analyse(&open(format!("0 HEAD\n1 CHAR UTF-8\n{body}0 @F1@ FAM\n1 HUSB @I1@\n1 WIFE @I2@\n1 CHIL @I3@\n{marriage}0 TRLR\n").as_bytes()).1)
    };
    let birth = |d: &str| format!("1 BIRT\n2 DATE {d}\n");
    let death = |d: &str| format!("1 DEAT\n2 DATE {d}\n");
    assert_finding(&find("", "", &birth("31 FEB 1900"), ""), "Den Tag „31 FEB 1900“ gibt es im Kalender nicht.");
    assert_finding(&find("", "", &birth("29 FEB 1900"), ""), "gibt es im Kalender nicht");
    assert_finding(&find("", "", &birth("BET 1910 AND 1900"), ""), "Der Zeitraum „BET 1910 AND 1900“ endet, bevor er beginnt.");
    assert_finding(&find("", "", &birth("0"), ""), "kein gültiges GEDCOM-Datum");
    assert_finding(&find("", "", &birth("99999"), ""), "kein gültiges GEDCOM-Datum");
    assert_finding(&find("", "", &(birth("1900") + &death("1890")), ""), "Der Tod liegt vor der Geburt.");
    assert_finding(&find(&birth("1900"), "", &birth("1890"), ""), "I3 Test wurde vor dem Vater geboren.");
    assert_finding(&find("", &birth("1900"), &birth("1890"), ""), "I3 Test wurde vor der Mutter geboren.");
    assert_finding(&find(&birth("1900"), "", "", "1 MARR\n2 DATE 1903\n"), "I1 Test war bei der Heirat jünger als 14 Jahre.");
    assert_finding(&find(&birth("3000"), "", "", ""), "liegt in der Zukunft");
    // Nothing of this with ordinary data, however it is written.
    for (f, m, c, marr) in [
        (birth("12 MAR 1850") + &death("3 NOV 1920"), birth("ABT 1855"), birth("4 JUL 1880"), "1 MARR\n2 DATE 1876\n"),
        (birth("BET 1840 AND 1850"), birth("BEF 1860"), birth("BET 1870 AND 1880"), "1 MARR\n2 DATE BET 1865 AND 1870\n"),
        (birth("@#DJULIAN@ 29 FEB 1700"), birth("1705/06"), birth("INT 1730 (Taufbuch)"), "1 MARR Y\n"),
        (birth("44 B.C."), birth("(unbekannt)"), birth(""), ""),
        (birth("29 FEB 2000"), String::new(), birth("AFT 2015"), ""),
    ] {
        let findings = find(&f, &m, &c, marr);
        assert!(findings.iter().all(|f| f.kind != "Datum"), "false alarm: {:#?}", texts(&findings));
    }
}

#[test]
fn odd_names_and_dates_are_shown_without_harm() {
    let long = "ä̈".repeat(5000);
    let names = ["", "/", "//", "///", "/Nur Nachname/", "Nur Vorname", "A /B", "A/ B", "/A/ /B/", "😀 /👨‍👩‍👧‍👦/", "אברהם /כהן/", "ابن /خلدون/", "e\u{301}\u{302}\u{303} /\u{200F}x/", " \u{A0} /\u{A0}/", "\t/\t/", long.as_str(), "ẞ İ ŉ /ǅ/"];
    let dates = [
        "", " ", "31 FEB 1900", "0 JAN 1900", "32 JAN 1900", "JAN", "0", "0000", "-5", "- 5", "5 B.C.", "0 B.C.", "9999 B.C.", "99999", "1699/00", "1699/", "/", "1/2/3", "@#DHEBREW@ 1 TSH 5000", "@#DHEBREW@ 13 XYZ 1", "@#DFRENCH R@ 5 COMP 12", "@#D", "@#D@",
        "@#DJULIAN@", "@#DJULIAN@ 30 FEB 100 B.C.", "@#DROMAN@ XII", "BET 1900 AND 1800", "BET", "AND", "BET AND", "FROM TO", "FROM 1900 TO", "TO", "TO 1900", "(", ")", "()", ")(", "(a) (b)", "1900 (", "1900 )", "INT", "INT 1900 (x) y", "ABT ABT 1900", "٣ JAN 1900", "1٩00",
        "1 JAN 1900 TO 2 JAN 1900", "12.3.1850", "1 İAN 1900", "\u{212A} 1900", "UM 1850", "GESCHÄTZT 1850", long.as_str(),
    ];
    for date in dates {
        let d = GedDate::parse(date);
        (d.display(), d.short(), d.sort_key(), d.year(), d.jd_range(), d.is_valid(), d.is_empty());
        treecraft::date::normalise_input(date);
        treecraft::date::for_input(date);
        assert_eq!(d.raw, date);
    }
    let mut body = String::new();
    for (i, name) in names.iter().enumerate() {
        body += &format!("0 @I{i}@ INDI\n1 NAME {name}\n1 NAME {name}\n2 GIVN {name}\n1 SEX M\n1 SEX F\n1 SEX männlich\n1 FAMS @F{i}@\n");
        for date in dates {
            body += &format!("1 BIRT\n2 DATE {date}\n1 DEAT\n2 DATE {date}\n");
        }
        body += &format!("0 @F{i}@ FAM\n1 HUSB @I{i}@\n1 MARR\n2 DATE {}\n", dates[i]);
    }
    let text = format!("0 HEAD\n{body}0 TRLR\n");
    let (store, tree) = open(text.as_bytes());
    assert!(export(&store, &tree) == text.as_bytes());
    analyse(&tree);
    assert_eq!(tree.person_name("I4"), "Nur Nachname");
    for x in ["I0", "I1", "I2", "I3", "I13", "I14"] {
        assert_eq!(tree.person_name(x), treecraft::model::UNKNOWN_NAME, "{x}");
    }
}

#[test]
fn large_families_and_many_marriages() {
    let mut text = String::from("0 HEAD\n1 CHAR UTF-8\n0 @I0@ INDI\n1 NAME Viel /Beschäftigt/\n1 SEX M\n");
    for f in 0..60 {
        text += &format!("1 FAMS @F{f}@\n");
    }
    let mut n = 0;
    let mut families = String::new();
    for f in 0..60 {
        families += &format!("0 @F{f}@ FAM\n1 HUSB @I0@\n");
        for _ in 0..if f == 0 { 500 } else { 5 } {
            n += 1;
            text += &format!("0 @I{n}@ INDI\n1 NAME Kind{n} /Beschäftigt/\n1 SEX F\n1 FAMC @F{f}@\n");
            families += &format!("1 CHIL @I{n}@\n");
        }
    }
    let text = format!("{text}{families}0 TRLR\n");
    let (store, mut tree) = open(text.as_bytes());
    assert_eq!(tree.children("I0").len(), 500 + 59 * 5);
    assert!(analyse(&tree).iter().all(|f| f.severity != Severity::Error));
    edit::sort_children(&store, &mut tree, "F0").unwrap();
    edit::delete_record(&store, &mut tree, "I0").unwrap();
    assert_eq!(tree.count(RecordType::Family), 60, "families with several children stay");
    assert!(!export_text(&store, &tree).contains("@I0@"));
    store.undo(tree.info.id).unwrap();
    assert!(export(&store, &tree) == text.as_bytes());
}

fn line_of(generations: usize) -> String {
    let mut text = String::from("0 HEAD\n1 CHAR UTF-8\n");
    for i in 0..generations {
        text += &format!("0 @I{i}@ INDI\n1 NAME P{i} /Kette/\n1 SEX M\n");
        if i > 0 {
            text += &format!("1 FAMC @F{}@\n", i - 1);
        }
        if i + 1 < generations {
            text += &format!("1 FAMS @F{i}@\n");
        }
    }
    for i in 0..generations - 1 {
        text += &format!("0 @F{i}@ FAM\n1 HUSB @I{i}@\n1 CHIL @I{}@\n", i + 1);
    }
    text + "0 TRLR\n"
}

#[test]
fn ten_thousand_generations_do_not_overflow_the_stack() {
    let last = "I9999";
    // A small stack makes a hidden recursion show at once.
    std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(move || {
            let (store, mut tree) = open(line_of(10_000).as_bytes());
            let start = Instant::now();
            analyse(&tree);
            let path = relation::find(&tree, last, "I0").unwrap();
            assert_eq!(path.steps.len(), 9_999);
            let name = relation::describe(&tree, &path);
            assert!(name.chars().count() < 100 && name.starts_with("9997×Urgroßvater"), "{}", name.chars().take(80).collect::<String>());
            assert!(relation::describe(&tree, &relation::find(&tree, "I0", last).unwrap()).chars().count() < 100);
            assert!(stats::is_living(&tree, last, 2026));
            // The youngest cannot become the father of the oldest.
            let before = export(&store, &tree);
            let e = edit::add_relative(&store, &mut tree, "I0", Relation::Father, Who::Existing(last), None).unwrap_err();
            assert!(e.to_string().contains("eigener Vorfahre"), "{e}");
            assert!(export(&store, &tree) == before);
            assert!(start.elapsed().as_secs() < 20, "too slow: {:?}", start.elapsed());
        })
        .unwrap()
        .join()
        .unwrap();
}

// ----- editing -----

const SMALL: &str = "0 HEAD\n1 CHAR UTF-8\n1 SUBM @U1@\n0 @I1@ INDI\n1 NAME Hans /Müller/\n1 SEX M\n1 FAMS @F1@\n0 @I2@ INDI\n1 NAME Anna /Huber/\n1 SEX F\n1 FAMS @F1@\n0 @I3@ INDI\n1 NAME Karl /Müller/\n1 SEX M\n1 FAMC @F1@\n1 FAMS @F2@\n0 @I4@ INDI\n1 NAME Eva /Müller/\n1 SEX F\n1 FAMC @F2@\n0 @F1@ FAM\n1 HUSB @I1@\n1 WIFE @I2@\n1 CHIL @I3@\n0 @F2@ FAM\n1 HUSB @I3@\n1 CHIL @I4@\n0 @S1@ SOUR\n1 TITL Buch\n0 @U1@ SUBM\n1 NAME Ich\n0 TRLR\n";

const ODD_TEXTS: [&str; 16] = [
    "",
    " ",
    "@",
    "@@",
    "@I1@",
    "a@b.example",
    " vorne und hinten ",
    "zwei\nZeilen",
    "Wagen\r\nRücklauf\rallein\n\n",
    "\tTab\tTab",
    "0 @I9@ INDI",
    "x\u{0}y\u{1b}z",
    "a/b/c",
    "😀👨‍👩‍👧‍👦 e\u{301} אברהם",
    "\u{FEFF}BOM",
    "\u{2028}\u{85}",
];

/// Whatever is typed into a field stays inside the lines of that field.
#[test]
fn odd_text_in_fields_never_breaks_the_file() {
    let long: String = "Größenwahn 😀 e\u{301} ".repeat(700);
    let unbroken = "ä€😀".repeat(400);
    let mut all: Vec<&str> = ODD_TEXTS.to_vec();
    all.extend([long.as_str(), unbroken.as_str()]);
    for eol in ["\n", "\r\n", "\r"] {
        let source = SMALL.replace('\n', eol);
        let (store, mut tree) = open(source.as_bytes());
        for text in &all {
            let normal = text.replace("\r\n", "\n").replace('\r', "\n");
            let clean: String = normal.chars().filter(|c| *c == '\n' || *c == '\t' || !c.is_ascii_control()).collect();
            edit::update_record(&store, &mut tree, "I1", "Text", |node, eol| {
                node.add("NOTE", text, eol);
                let place = edit::insert_fact(node, "BIRT", eol);
                edit::set_part(&mut node.children[place], Part::Place, text, eol);
                edit::set_part(&mut node.children[place], Part::Date, text, eol);
                edit::set_part(&mut node.children[place], Part::Value, text, eol);
                edit::set_name(node, text, text, eol);
            })
            .unwrap();
            let node = tree.node("I1").unwrap();
            assert_eq!(node.children.iter().rev().find(|c| c.tag == "NOTE").unwrap().text(), clean, "{text:?}");
            // Names, places and dates are one line.
            for path in [&["NAME"][..], &["BIRT", "PLAC"], &["BIRT", "DATE"]] {
                assert!(!node.text_at(path).contains('\n'), "{path:?} {text:?}");
            }
            // The database gives back the same tree, and nothing slipped into another record.
            let loaded = store.load(tree.info.id).unwrap();
            assert_eq!(loaded.records.len(), tree.records.len());
            assert_eq!(loaded.node("I1").unwrap().children.len(), node.children.len(), "{text:?}");
            assert_eq!(record_text(&loaded, "I1"), record_text(&tree, "I1"));
            for (line, _) in gedcom::lines(&record_text(&tree, "I1")) {
                assert!(line.chars().count() <= gedcom::LINE_LENGTH, "line too long for {text:?}");
            }
            let created = edit::create_person(&store, &mut tree, &NewPerson { given: text.to_string(), surname: text.to_string(), birth_date: text.to_string(), birth_place: text.to_string(), death_place: text.to_string(), ..Default::default() }).unwrap();
            let person = tree.node(&created).unwrap();
            assert!(person.children.iter().all(|c| !c.is_junk() && matches!(c.tag.as_str(), "NAME" | "SEX" | "BIRT" | "DEAT" | "CHAN")), "{text:?}: {}", record_text(&tree, &created));
            assert!(!person.children_of("NAME").any(|n| n.text().contains('\n')));
            assert_eq!(tree.person("I1").unwrap().fams, ["F1"], "text must not become a link");
        }
        while store.undo(tree.info.id).unwrap().is_some() {}
        assert!(export(&store, &tree) == source.as_bytes());
    }
}

/// Text that merely looks like a link is not taken away with the record it seems to name.
#[test]
fn text_that_looks_like_a_link_is_not_deleted_with_it() {
    let source = SMALL.replace("1 SEX F\n1 FAMC @F2@\n", "1 SEX F\n1 FAMC @F2@\n1 NOTE eins\n2 CONT @I1@\n1 BIRT\n2 PLAC @I1@\n");
    let (store, mut tree) = open(source.as_bytes());
    edit::delete_record(&store, &mut tree, "I1").unwrap();
    assert!(record_text(&tree, "I4").contains("2 CONT @I1@\n") && record_text(&tree, "I4").contains("2 PLAC @I1@\n"));
}

#[test]
fn a_long_note_written_by_other_programs_is_shown_and_kept_whole() {
    // Continuations below continuations: wrong, but seen.
    let source = SMALL.replace("1 SEX F\n1 FAMC @F2@\n", "1 SEX F\n1 FAMC @F2@\n1 NOTE eins\n2 CONT zwei\n3 CONC -a\n3 CONT drei\n3 SOUR @S1@\n");
    let (store, mut tree) = open(source.as_bytes());
    let note = |tree: &Tree| tree.node("I4").unwrap().child("NOTE").unwrap().text();
    assert_eq!(note(&tree), "eins\nzwei-a\ndrei");
    edit::update_record(&store, &mut tree, "I4", "x", |node, eol| {
        let text = node.child("NOTE").unwrap().text() + "!";
        node.child_mut("NOTE").unwrap().set_text(&text, eol);
    })
    .unwrap();
    assert_eq!(note(&tree), "eins\nzwei-a\ndrei!");
    assert!(record_text(&tree, "I4").contains("2 SOUR @S1@\n"), "the citation stays: {}", record_text(&tree, "I4"));
    // Blanks at the end of a line belong to the text if a CONC follows.
    let typed = gedcom::parse_edited_record("0 @I1@ INDI\n1 NOTE eins \n2 CONC zwei  \n2 CONC drei  \n1 SEX M ", Eol::Lf).unwrap();
    assert_eq!(gedcom::write_record(&typed), "0 @I1@ INDI\n1 NOTE eins \n2 CONC zwei  \n2 CONC drei\n1 SEX M\n");
}

#[test]
fn impossible_links_are_refused_and_change_nothing() {
    let (store, mut tree) = open(SMALL.as_bytes());
    use Relation::*;
    let cases: Vec<(&str, Relation, &str, Option<&str>, &str)> = vec![
        ("I1", Father, "I1", None, "mit sich selbst"),
        ("I1", Father, "I3", None, "eigener Vorfahre"),
        ("I1", Father, "I4", None, "eigener Vorfahre"),
        ("I4", Child, "I1", None, "eigener Vorfahre"),
        ("I4", Child, "I2", None, "eigener Vorfahre"),
        ("I3", Sibling, "I1", None, "eigener Vorfahre"),
        ("I3", Father, "I1", None, "schon"),
        ("I3", Mother, "I1", None, "schon"),
        ("I3", Mother, "I2", None, "schon"),
        ("I1", Partner, "I2", None, "schon"),
        ("I1", Child, "I3", None, "schon"),
        ("I4", Father, "I3", Some("F2"), "schon"),
        ("I1", Father, "I9", None, "existiert nicht"),
        ("I9", Father, "I1", None, "existiert nicht"),
        ("I1", Father, "S1", None, "existiert nicht"),
        ("I1", Child, "I4", Some("S1"), "keine Familie"),
        ("I1", Child, "I4", Some("F9"), "keine Familie"),
    ];
    for (anchor, relation, who, family, reason) in cases {
        match edit::add_relative(&store, &mut tree, anchor, relation, Who::Existing(who), family) {
            Ok(_) => panic!("{who} as {relation:?} of {anchor} was accepted"),
            Err(e) => assert!(e.to_string().contains(reason), "{who} as {relation:?} of {anchor}: „{e}“ does not say „{reason}“"),
        }
    }
    for (fam, who, as_child, reason) in [("F1", "I1", true, "eigener Vorfahre"), ("F1", "I4", false, "zwei Partner"), ("F2", "I3", false, "schon"), ("F2", "I4", false, "eigener Vorfahre"), ("F1", "I3", true, "schon"), ("F2", "I1", true, "eigener Vorfahre"), ("S1", "I1", true, "keine Familie"), ("F2", "S1", true, "keine Person")] {
        let e = edit::join_family(&store, &mut tree, fam, who, as_child).unwrap_err();
        assert!(e.to_string().contains(reason), "{who} in {fam}: „{e}“ does not say „{reason}“");
    }
    for (keep, drop, reason) in [("I1", "I1", "verschiedene"), ("I1", "F1", "derselben Art"), ("I1", "I3", "Vorfahre"), ("I4", "I1", "Vorfahre"), ("I1", "I2", "Paar"), ("F1", "F2", "eigener Vorfahre"), ("I1", "I9", "existiert nicht")] {
        let e = edit::merge_records(&store, &mut tree, keep, drop).unwrap_err();
        assert!(e.to_string().contains(reason), "{drop} into {keep}: „{e}“ does not say „{reason}“");
    }
    assert!(export(&store, &tree) == SMALL.as_bytes());
    assert_eq!(store.count("change", tree.info.id).unwrap(), 0, "a refused step leaves no trace");
}

/// Somebody who is in a loop already (from an imported file) can still be taken out of it.
#[test]
fn an_imported_loop_can_be_repaired() {
    let source = "0 HEAD\n0 @I1@ INDI\n1 NAME A /B/\n1 FAMS @F1@\n1 FAMC @F1@\n0 @F1@ FAM\n1 HUSB @I1@\n1 CHIL @I1@\n1 MARR\n2 DATE 1900\n0 TRLR\n";
    let (store, mut tree) = open(source.as_bytes());
    edit::add_relative(&store, &mut tree, "I1", Relation::Partner, Who::New(&NewPerson::default()), None).unwrap();
    edit::unlink_from_family(&store, &mut tree, "F1", "I1").unwrap();
    assert!(!analyse(&tree).iter().any(|f| f.severity == Severity::Error));
    // A family that names a person who is not there: the line can be taken out.
    let (store, mut tree) = open(b"0 HEAD\n0 @I1@ INDI\n1 FAMS @F1@\n0 @F1@ FAM\n1 HUSB @I1@\n1 CHIL @I7@\n1 MARR Y\n0 TRLR\n");
    assert!(edit::unlink_from_family(&store, &mut tree, "F1", "I7").unwrap());
    assert!(!record_text(&tree, "F1").contains("I7"));
}

#[test]
fn deleting_and_merging_leave_no_loose_ends() {
    // The submitter is named in the header, which has no reference of its own.
    let (store, mut tree) = open(SMALL.as_bytes());
    edit::delete_record(&store, &mut tree, "U1").unwrap();
    assert!(!export_text(&store, &tree).contains("U1"));
    store.undo(tree.info.id).unwrap();
    assert!(export(&store, &tree) == SMALL.as_bytes());

    // Referenced from everywhere: associations, adoption families, a doubled record.
    let source = "0 HEAD\n0 @I1@ INDI\n1 NAME A /B/\n1 FAMS @F1@\n1 ALIA @I1@\n0 @I2@ INDI\n1 NAME C /D/\n1 ASSO @I1@\n2 RELA Pate\n1 ADOP\n2 FAMC @F1@\n0 @I3@ INDI\n1 ASSO @I1@\n0 @I3@ INDI\n1 ASSO @I1@\n0 @F1@ FAM\n1 HUSB @I1@\n0 INDI\n1 ASSO @I1@\n0 TRLR\n";
    let (store, mut tree) = open(source.as_bytes());
    edit::delete_record(&store, &mut tree, "I1").unwrap();
    let out = export_text(&store, &tree);
    assert!(!out.contains("@I1@") && !out.contains("@F1@"), "{out}");
    store.undo(tree.info.id).unwrap();
    assert!(export(&store, &tree) == source.as_bytes());
    // Merging turns all of them.
    let mut tree = store.load(tree.info.id).unwrap();
    edit::merge_records(&store, &mut tree, "I2", "I1").unwrap();
    let out = export_text(&store, &tree);
    assert!(!out.contains("@I1@"), "{out}");
    assert_eq!(out.matches("1 ASSO @I2@").count(), 3, "{out}");
    store.undo(tree.info.id).unwrap();
    assert!(export(&store, &tree) == source.as_bytes());

    // Two records of the same couple, the partners the other way round.
    let (store, mut tree) = open(b"0 HEAD\n0 @I1@ INDI\n1 FAMS @F1@\n1 FAMS @F2@\n0 @I2@ INDI\n1 FAMS @F1@\n1 FAMS @F2@\n0 @F1@ FAM\n1 HUSB @I1@\n1 WIFE @I2@\n0 @F2@ FAM\n1 HUSB @I2@\n1 WIFE @I1@\n1 MARR Y\n0 TRLR\n");
    edit::merge_records(&store, &mut tree, "F1", "F2").unwrap();
    assert_eq!(record_text(&tree, "F1").lines().take(4).collect::<Vec<_>>(), ["0 @F1@ FAM", "1 HUSB @I1@", "1 WIFE @I2@", "1 MARR Y"]);
    assert_two_sided(&tree, "merged couple");

    // A family without events does not go away because a source it cites is deleted.
    let (store, mut tree) = open(b"0 HEAD\n0 @I1@ INDI\n1 FAMS @F1@\n0 @F1@ FAM\n1 HUSB @I1@\n1 SOUR @S1@\n0 @S1@ SOUR\n0 TRLR\n");
    edit::delete_record(&store, &mut tree, "S1").unwrap();
    assert!(tree.get("F1").is_some());
}

#[test]
fn a_new_reference_typed_as_text_is_followed_everywhere() {
    let (store, mut tree) = open(SMALL.as_bytes());
    let id = tree.get("I3").unwrap().id;
    let node = gedcom::parse_edited_record(&record_text(&tree, "I3").replace("@I3@ INDI", "@P77@ INDI"), Eol::Lf).unwrap();
    edit::save_record(&store, &mut tree, id, node, "Kennung").unwrap();
    assert!(!export_text(&store, &tree).contains("@I3@"));
    assert_eq!(tree.father("I4").as_deref(), Some("P77"));
    assert!(!analyse(&tree).iter().any(|f| f.severity == Severity::Error));
    store.undo(tree.info.id).unwrap();
    assert!(export(&store, &tree) == SMALL.as_bytes());
    // Without a reference nobody could find the person again.
    let mut tree = store.load(tree.info.id).unwrap();
    let mut bare = tree.node("I3").unwrap().clone();
    bare.xref = String::new();
    assert!(edit::save_record(&store, &mut tree, id, bare, "x").is_err());
    assert!(gedcom::parse_edited_record("0 @I 3 INDI\n1 NAME x", Eol::Lf).is_err());
}

#[test]
fn new_references_fit_foreign_styles_and_gaps() {
    let check = |xrefs: &[&str]| {
        let body: String = xrefs.iter().map(|x| format!("0 @{x}@ INDI\n1 NAME A /B/\n")).collect();
        let (store, mut tree) = open(format!("0 HEAD\n{body}0 TRLR\n").as_bytes());
        let mut seen: Vec<String> = Vec::new();
        for _ in 0..5 {
            let x = edit::create_person(&store, &mut tree, &NewPerson::default()).unwrap();
            assert!(!xrefs.contains(&x.as_str()) && !seen.contains(&x), "{x} is taken in {xrefs:?}");
            assert!(x.chars().count() <= 22, "{x}");
            seen.push(x);
        }
    };
    check(&["1", "2", "7"]);
    check(&["I0001", "I0002", "I0500"]);
    check(&["1I", "2I"]);
    check(&["I999999999999999", "I1"]);
    check(&["I99999999999999999999999", "I1"]);
    check(&["P-12-3", "P-12-4", "ä"]);
    check(&["person@home"]);
}

#[test]
fn gedcom_7_files_get_no_conc_lines() {
    let source = "0 HEAD\n1 GEDC\n2 VERS 7.0\n0 @I1@ INDI\n1 NAME A /B/\n0 @N1@ SNOTE Notiz\n0 TRLR\n";
    let (store, mut tree) = open(source.as_bytes());
    let long = "Wort ".repeat(200) + "Ende\nzweite Zeile";
    edit::update_record(&store, &mut tree, "I1", "Notiz", |node, eol| {
        node.add("NOTE", &long, eol);
    })
    .unwrap();
    let out = export_text(&store, &tree);
    assert!(!out.contains("CONC"), "{out}");
    assert_eq!(tree.node("I1").unwrap().child("NOTE").unwrap().text(), long);
    let note = edit::create_record(&store, &mut tree, RecordType::Note, "Notiz", |n, eol| n.set_text("x", eol)).unwrap();
    assert_eq!(tree.node(&note).unwrap().tag, "SNOTE");
}

// ----- undo -----

#[test]
fn undo_puts_deleted_records_back_where_they_stood() {
    let source = "0 HEAD\n0 @I1@ INDI\n0 @S1@ SOUR\n1 TITL a\n0 @S2@ SOUR\n1 TITL b\n0 @S3@ SOUR\n1 TITL c\n0 TRLR";
    let (store, mut tree) = open(source.as_bytes());
    edit::delete_record(&store, &mut tree, "S3").unwrap();
    for _ in 0..3 {
        edit::create_person(&store, &mut tree, &NewPerson::default()).unwrap();
    }
    let changed = export(&store, &tree);
    for _ in 0..3 {
        while store.undo(tree.info.id).unwrap().is_some() {}
        assert_eq!(String::from_utf8(export(&store, &tree)).unwrap(), source);
        while store.redo(tree.info.id).unwrap().is_some() {}
        assert!(export(&store, &tree) == changed);
    }
}

/// Undo in one tree still works when another tree was imported in between.
#[test]
fn undo_is_not_disturbed_by_other_trees() {
    let (store, mut tree) = open(SMALL.as_bytes());
    let id = tree.info.id;
    edit::delete_record(&store, &mut tree, "U1").unwrap();
    edit::delete_record(&store, &mut tree, "S1").unwrap();
    let other = store.import("anderer", "Anderer", DEMO.as_bytes(), "").unwrap().tree_id;
    while store.undo(id).unwrap().is_some() {}
    assert!(export(&store, &tree) == SMALL.as_bytes());
    assert!(store.export(other, false).unwrap().bytes == DEMO.as_bytes());
    // And the other way round: undo, import, redo.
    let mut tree = store.load(id).unwrap();
    let new = edit::create_person(&store, &mut tree, &NewPerson::default()).unwrap();
    let with_person = export(&store, &tree);
    store.undo(id).unwrap();
    let third = store.import("dritter", "Dritter", DEMO.as_bytes(), "").unwrap().tree_id;
    store.redo(id).unwrap();
    assert!(export(&store, &tree) == with_person);
    assert!(store.load(id).unwrap().get(&new).is_some());
    store.undo(id).unwrap();
    assert!(export(&store, &tree) == SMALL.as_bytes());
    assert!(store.export(third, false).unwrap().bytes == DEMO.as_bytes());
}

/// Every line that links a person to a family has its counterpart.
fn assert_two_sided(tree: &Tree, what: &str) {
    let findings: Vec<Finding> = checks::check(tree).into_iter().filter(|f| f.severity == Severity::Error && f.kind != "Datum").collect();
    assert!(findings.is_empty(), "{what}: {findings:#?}");
}

/// Everything wrong at once: doubled, missing and lower-case references and tags, loops,
/// one-sided links, lines that are none, mixed line ends, no line end at the end.
const UGLY: &str = "Vorspann\n0 HEAD\r\n1 SUBM @U1@\n1 CHAR UTF-8\n0 @U1@ SUBM\n1 NAME Ich\n0 @I1@ indi\n1 name Hans /Müller/\n1 FAMS @F1@\n1 FAMC @F1@\n1 NOTE eins\n2 CONT zwei\n3 CONC drei\nund ohne Ebene\n\n\
    0 @I1@ INDI\n1 NAME Doppelt /Müller/\n1 FAMS @F1@\n0 @I2@ INDI\n1 NAME //\n1 SEX F\n1 FAMS @F2@\n1 FAMC @F2@\n1 ASSO @I1@\r0 @I3@ INDI\n1  NAME  Lose /Enden/ \n1 FAMC @F9@\n1 FAMS @I1@\n3 X y\n1 SOUR @Taufbuch Linz@\n\
    0 INDI\n1 NAME Ohne /Kennung/\n1 FAMC @F1@\n0 @I 4@ INDI\n1 FAMC @F 3@\n0 @F1@ FAM\n1 HUSB @I1@\n1 HUSB @I2@\n1 CHIL @I1@\n1 CHIL @I3@\n1 CHIL @I3@\n0 @F2@ FAM\n1 WIFE @I2@\n1 HUSB @VOID@\n0 @F 3@ FAM\n1 CHIL @I 4@\n1 CHIL @S1@\n\
    0 @S1@ SOUR\n1 TITL @I1@\n0 @N1@ NOTE @I1@\n1 CONT x\n0 TRLR\ndahinter\n0 @N2@ NOTE nach dem Ende\n1 CHAN\n2 DATE 1 JAN 2020";

fn random_step(rng: &mut Rng, store: &Store, tree: &mut Tree) -> (String, Result<(), String>) {
    let xrefs = |tree: &Tree, t: RecordType| -> Vec<String> { tree.of_type(t).map(|r| r.xref().to_string()).collect() };
    let persons = xrefs(tree, RecordType::Individual);
    let families = xrefs(tree, RecordType::Family);
    let any: Vec<String> = RecordType::MAIN.into_iter().flat_map(|t| xrefs(tree, t)).collect();
    let nobody = "I0".to_string();
    let a = if persons.is_empty() { nobody.clone() } else { rng.pick(&persons).clone() };
    let b = if persons.is_empty() { nobody.clone() } else { rng.pick(&persons).clone() };
    let f = if families.is_empty() { nobody } else { rng.pick(&families).clone() };
    // (Without "@I1@": as the value of a custom tag it is a link, and a dead one is reported.)
    let text = |rng: &mut Rng| rng.pick(&ODD_TEXTS).replace("@I1@", "@I1") + rng.pick(&["", "Maria", "Wien, Österreich", "12.3.1850", "um 1900"]);
    let new = NewPerson { given: text(rng), surname: text(rng), sex: *rng.pick(&[Sex::Male, Sex::Female, Sex::Unknown]), birth_date: text(rng), birth_place: text(rng), ..Default::default() };
    let relation = *rng.pick(&[Relation::Father, Relation::Mother, Relation::Partner, Relation::Child, Relation::Sibling]);
    let family = tree.person(&a).and_then(|p| match relation {
        Relation::Child => p.fams.first().cloned(),
        Relation::Partner => None,
        _ => p.famc.first().cloned(),
    });
    let family = family.filter(|_| rng.below(2) == 0);
    let err = |e: treecraft::store::Error| e.to_string();
    match rng.below(14) {
        0 | 1 => (format!("new {relation:?} of {a}"), edit::add_relative(store, tree, &a, relation, Who::New(&new), family.as_deref()).map(|_| ()).map_err(err)),
        2 | 3 => (format!("{b} as {relation:?} of {a} in {family:?}"), edit::add_relative(store, tree, &a, relation, Who::Existing(&b), family.as_deref()).map(|_| ()).map_err(err)),
        4 => ("new person".into(), edit::create_person(store, tree, &new).map(|_| ()).map_err(err)),
        5 => {
            let as_child = rng.below(2) == 0;
            (format!("{a} joins {f}, child: {as_child}"), edit::join_family(store, tree, &f, &a, as_child).map(|_| ()).map_err(err))
        }
        6 => (format!("{a} leaves {f}"), edit::unlink_from_family(store, tree, &f, &a).map(|_| ()).map_err(err)),
        7 => {
            let fam = tree.person(&a).and_then(|p| p.fams.first().or(p.famc.first()).cloned()).unwrap_or(f);
            (format!("{a} leaves own {fam}"), edit::unlink_from_family(store, tree, &fam, &a).map(|_| ()).map_err(err))
        }
        8 => {
            let x = if any.is_empty() { a } else { rng.pick(&any).clone() };
            (format!("delete {x}"), edit::delete_record(store, tree, &x).map(|_| ()).map_err(err))
        }
        9 => {
            let t = *rng.pick(&[RecordType::Individual, RecordType::Individual, RecordType::Family, RecordType::Source]);
            let list = xrefs(tree, t);
            if list.is_empty() {
                return ("nothing to merge".into(), Err(String::new()));
            }
            let (x, y) = (rng.pick(&list).clone(), rng.pick(&list).clone());
            (format!("merge {y} into {x}"), edit::merge_records(store, tree, &x, &y).map(|_| ()).map_err(err))
        }
        10 => (format!("sort {f}"), edit::sort_children(store, tree, &f).map(|_| ()).map_err(err)),
        11 => {
            let t = *rng.pick(&[RecordType::Note, RecordType::Source, RecordType::Media]);
            let value = text(rng);
            (format!("new {t:?}"), edit::create_record(store, tree, t, "neu", |n, eol| {
                n.add("TITL", &value, eol);
            }).map(|_| ()).map_err(err))
        }
        12 => {
            let Some(id) = tree.get(&a).map(|r| r.id) else { return ("nobody".into(), Err(String::new())) };
            let mut node = tree.node(&a).unwrap().clone();
            node.xref = format!("{a}x{}", rng.below(3));
            (format!("rename {a} to {}", node.xref), edit::save_record(store, tree, id, node, "Kennung").map(|_| ()).map_err(err))
        }
        _ => {
            let (value, tag, part) = (text(rng), *rng.pick(&["BIRT", "OCCU", "NOTE", "_XYZ", "DEAT"]), *rng.pick(&[Part::Value, Part::Date, Part::Place]));
            (format!("{tag} of {a}"), edit::update_record(store, tree, &a, "Feld", |node, eol| {
                let pos = edit::fact_position(node, tag, 0).unwrap_or_else(|| edit::insert_fact(node, tag, eol));
                edit::set_part(&mut node.children[pos], part, &value, eol);
                edit::set_name(node, &value, "Neu", eol);
            }).map(|_| ()).map_err(err))
        }
    }
}

/// Hundreds of random edits, undos and redos. After each step the file in the database, the
/// tree in memory and the search tables agree, links stand on both sides, and every state
/// comes back byte for byte.
fn random_edits(seed: u64, steps: usize, source: &str, chan: bool) {
    // The links of an ugly tree are wrong from the start.
    let two_sided = source != UGLY;
    let mut rng = Rng(seed);
    let mut store = Store::open_in_memory().unwrap();
    store.update_chan = chan;
    let id = store.import("t", "T", source.as_bytes(), "").unwrap().tree_id;
    let mut tree = store.load(id).unwrap();
    if two_sided {
        assert_two_sided(&tree, "at the start");
    }
    let mut states = vec![export(&store, &tree)];
    let mut at = 0;
    let mut done: Vec<String> = Vec::new();
    for step in 0..steps {
        let roll = rng.below(10);
        let what;
        if roll < 2 {
            let undone = store.undo(id).unwrap().is_some();
            assert_eq!(undone, at > 0);
            at -= undone as usize;
            tree = store.load(id).unwrap();
            what = format!("step {step}: undo");
        } else if roll == 2 {
            let redone = store.redo(id).unwrap().is_some();
            assert_eq!(redone, at + 1 < states.len());
            at += redone as usize;
            tree = store.load(id).unwrap();
            what = format!("step {step}: redo");
        } else {
            let (label, result) = random_step(&mut rng, &store, &mut tree);
            what = format!("step {step}: {label} -> {result:?}");
            let now = export(&store, &tree);
            if now != states[at] {
                assert!(result.is_ok(), "{what}: refused, but something changed");
                states.truncate(at + 1);
                states.push(now);
                at += 1;
            }
        }
        done.push(what.clone());
        let trace = || format!("seed {seed}, {what}\nlast steps: {:#?}", &done[done.len().saturating_sub(6)..]);
        let now = export(&store, &tree);
        assert!(now == states[at], "{}: the state is not the one from before", trace());
        // Memory, database and a fresh import say the same.
        let loaded = store.load(id).unwrap();
        assert_eq!(loaded.records.len(), tree.records.len(), "{}", trace());
        for (a, b) in loaded.records.iter().zip(&tree.records) {
            assert!(a.id == b.id && a.seq == b.seq && gedcom::write_record(&a.node) == gedcom::write_record(&b.node), "{}: {} differs", trace(), a.xref());
        }
        let text = String::from_utf8(now).unwrap();
        let pieces = gedcom::split_records(&text);
        assert_eq!(pieces.len(), tree.records.len(), "{}", trace());
        if two_sided {
            assert_two_sided(&tree, &trace());
        }
        if step % 7 == 0 {
            let dump = store.index_dump(id).unwrap();
            store.rebuild_index(id).unwrap();
            assert!(dump == store.index_dump(id).unwrap(), "{}: search tables out of step", trace());
        }
    }
    while store.undo(id).unwrap().is_some() {}
    assert!(store.export(id, false).unwrap().bytes == source.as_bytes(), "seed {seed}: undoing everything does not give the file back");
    for _ in 0..at {
        store.redo(id).unwrap().unwrap();
    }
    assert!(store.export(id, false).unwrap().bytes == states[at], "seed {seed}: redoing everything");
}

#[test]
fn random_edits_undo_and_redo_exactly() {
    for (seed, chan) in [(1, false), (2, true), (3, false), (0xDEADBEEF, false)] {
        random_edits(seed, 300, DEMO, chan);
    }
    // A small tree without a line end at the end: more collisions between the few records.
    for seed in 10..18 {
        random_edits(seed, 120, SMALL.trim_end(), false);
    }
}

#[test]
fn random_edits_of_an_ugly_tree_are_undone_exactly() {
    for seed in 20..32 {
        random_edits(seed, 150, UGLY, seed % 2 == 0);
    }
}

/// `cargo test --release --test robustness more_random -- --ignored`
#[test]
#[ignore]
fn more_random_edits() {
    for seed in 100..400 {
        random_edits(seed, 300, [DEMO, SMALL, UGLY][seed as usize % 3], seed % 2 == 0);
    }
}

// ----- the database -----

#[test]
fn a_database_that_cannot_be_used_gives_a_message() {
    let dir = tempfile::tempdir().unwrap();
    let path = |n: &str| dir.path().join(n);
    let fail = |p: &std::path::Path, reason: &str| match Store::open(p) {
        Ok(_) => panic!("{} was opened", p.display()),
        Err(e) => assert!(e.to_string().contains(reason), "„{e}“ does not say „{reason}“"),
    };
    // Missing (with its folder) and empty: a new database.
    let fresh = path("neu/ordner/treecraft.sqlite");
    assert!(Store::open(&fresh).unwrap().trees().unwrap().is_empty());
    std::fs::write(path("leer.sqlite"), b"").unwrap();
    assert!(Store::open(&path("leer.sqlite")).is_ok());
    // Not a database at all: refused, and the file stays as it is.
    std::fs::write(path("text.sqlite"), "Das ist keine Datenbank.".repeat(100)).unwrap();
    let before = std::fs::read(path("text.sqlite")).unwrap();
    fail(&path("text.sqlite"), "beschädigt");
    assert!(std::fs::read(path("text.sqlite")).unwrap() == before);
    // A folder where the file should be.
    std::fs::create_dir(path("ordner.sqlite")).unwrap();
    fail(&path("ordner.sqlite"), "nicht geöffnet");
    // From a newer version.
    drop(Store::open(&path("neuer.sqlite")).unwrap());
    rusqlite::Connection::open(path("neuer.sqlite")).unwrap().execute_batch("PRAGMA user_version = 99").unwrap();
    fail(&path("neuer.sqlite"), "neueren");
    // Damaged in the middle: an error when reading, no panic.
    let store = Store::open(&path("kaputt.sqlite")).unwrap();
    let id = store.import("d", "D", DEMO.as_bytes(), "").unwrap().tree_id;
    drop(store);
    let mut bytes = std::fs::read(path("kaputt.sqlite")).unwrap();
    let len = bytes.len();
    for b in &mut bytes[4096..len] {
        *b ^= 0x5A;
    }
    std::fs::write(path("kaputt.sqlite"), &bytes).unwrap();
    match Store::open(&path("kaputt.sqlite")).and_then(|s| s.load(id).map(|_| ())) {
        Ok(()) => panic!("damage was not noticed"),
        Err(e) => assert!(e.to_string().contains("beschädigt"), "{e}"),
    }
}

#[cfg(unix)]
#[test]
fn a_write_protected_or_locked_database_loses_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("treecraft.sqlite");
    let store = Store::open(&path).unwrap();
    let id = store.import("s", "S", SMALL.as_bytes(), "").unwrap().tree_id;
    let mut tree = store.load(id).unwrap();
    // Another program holds the database: a message after the wait, the tree in memory is
    // what the file says, and the next try works.
    let other = rusqlite::Connection::open(&path).unwrap();
    other.execute_batch("BEGIN IMMEDIATE").unwrap();
    let e = edit::create_person(&store, &mut tree, &NewPerson::default()).unwrap_err();
    assert!(e.to_string().contains("anderen Programm"), "{e}");
    assert_eq!(tree.count(RecordType::Individual), 4);
    assert!(export(&store, &tree) == SMALL.as_bytes());
    other.execute_batch("ROLLBACK").unwrap();
    edit::create_person(&store, &mut tree, &NewPerson::default()).unwrap();
    store.undo(id).unwrap();
    drop((store, other));
    // Write-protected file.
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o444)).unwrap();
    let e = match Store::open(&path) {
        Err(e) => e,
        Ok(store) => {
            let mut tree = store.load(id).unwrap();
            assert!(export(&store, &tree) == SMALL.as_bytes());
            edit::create_person(&store, &mut tree, &NewPerson::default()).unwrap_err()
        }
    };
    assert!(e.to_string().contains("schreibgeschützt"), "{e}");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(Store::open(&path).unwrap().export(id, false).unwrap().bytes == SMALL.as_bytes());
}

#[test]
fn tree_names_of_every_kind() {
    let store = Store::open_in_memory().unwrap();
    let long = "Sehr lang ".repeat(5000);
    let names = ["", "  ", "Beispiel", "Beispiel", " Beispiel ", "O'Neill \"x\"; DROP TABLE tree;--", "a\nb", "../../etc", long.as_str(), "😀"];
    for name in names {
        store.import(name, name, SMALL.as_bytes(), "").unwrap();
    }
    let trees = store.trees().unwrap();
    assert_eq!(trees.len(), names.len());
    let mut all: Vec<&str> = trees.iter().map(|t| t.name.as_str()).collect();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), names.len(), "every tree has its own name");
    for t in &trees {
        assert!(!t.name.trim().is_empty() && !t.title.trim().is_empty());
        assert!(t.name.chars().count() <= 200 && !t.name.contains('\n'), "{:?}", t.name.chars().take(40).collect::<String>());
    }
    let id = trees[0].id;
    let taken = trees[1].name.clone();
    assert!(store.rename_tree(id, &taken, "x").unwrap_err().to_string().contains("schon"));
    assert!(store.rename_tree(id, " ", " ").unwrap_err().to_string().contains("Namen"));
    store.rename_tree(id, " Neu ", "").unwrap();
    let info = store.tree_info(id).unwrap();
    assert_eq!((info.name.as_str(), info.title.as_str()), ("Neu", "Neu"));
    assert!(store.load(999).is_err() && store.export(999, false).is_err() && store.undo(999).unwrap().is_none());
}

// ----- places -----

#[test]
fn odd_tables_of_places() {
    for bad in ["", "\n\n", "\u{FEFF}", "Ort", "Ort\nWien\n", "a;b;c\n1;2;3\n", "Ort;Breite\nWien;48\n", "\"Ort;Breite;Länge\nWien;48;16\n", "\0\0\0"] {
        let e = places::parse_csv(bad).unwrap_err();
        assert!(e.contains("Datei") || e.contains("Kopfzeile") || e.contains("Spalte"), "{bad:?}: {e}");
    }
    let good = (vec!["Wien".to_string()], 48.2, 16.4);
    let table = "Ort;Breite;Länge\nWien;48,2;16,4\n\"offen;48;16\nLeer;;\n;48;16\n,;48;16\nNaN;NaN;16\nInf;inf;16\nWeit;91;16\nWeiter;48;181\nVertauscht;164,1;48,2\nRiesig;1e300;1\nText;Nord;Ost\nKurz;48\n";
    assert_eq!(places::parse_csv(table).unwrap(), [good.clone()]);
    for text in ["NaN", "inf", "-inf", "infinity", "Nnan", "", " ", "N", "ä", "1e999"] {
        assert_eq!(places::parse_degrees(text), None, "{text}");
    }
    // Impossible coordinates in the GEDCOM file are no coordinates.
    let map = |lat: &str, lon: &str| {
        let (_, tree) = open(format!("0 HEAD\n0 @I1@ INDI\n1 BIRT\n2 PLAC Wien\n3 MAP\n4 LATI {lat}\n4 LONG {lon}\n0 TRLR\n").as_bytes());
        places::places(&tree)[0].own_coords
    };
    assert_eq!(map("N48.2", "E16.4"), Some((48.2, 16.4)));
    for (lat, lon) in [("NaN", "E16"), ("N480", "E16"), ("N48", "E999"), ("inf", "inf"), ("", "")] {
        assert_eq!(map(lat, lon), None, "{lat} {lon}");
    }
    // Names with everything a separator could be come back from the export.
    let store = Store::open_in_memory().unwrap();
    for name in ["Semi;kolon", "Anf\"ührung", "Zeile\nzwei", "O'Neill", "😀"] {
        store.set_location(&["Land".to_string(), name.to_string()], Some((1.5, -2.5))).unwrap();
    }
    let rows = places::parse_csv(&places::to_csv(&store.locations().unwrap())).unwrap();
    assert_eq!(rows.len(), 5, "{rows:?}");
    assert!(rows.iter().all(|r| (r.1, r.2) == (1.5, -2.5) && r.0.len() == 2), "{rows:?}");
    assert!(rows.iter().any(|r| r.0[1] == "Semi;kolon") && rows.iter().any(|r| r.0[1] == "Anf\"ührung"));
}

// ----- size -----

/// A town of `n` persons: couples with children over several generations, dates, places.
fn town(n: usize) -> String {
    let mut rng = Rng(42);
    let given = ["Johann", "Maria", "Franz", "Anna", "Josef", "Theresia", "Karl", "Eva", "Leopold", "Rosa"];
    let mut text = String::from("0 HEAD\n1 CHAR UTF-8\n");
    let mut families = String::new();
    // Person i and i+1 are a couple (i even); their children come later in the file.
    let mut famc: Vec<Option<usize>> = vec![None; n];
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); n / 2 + 1];
    for i in 20..n {
        let f = (i / 2).saturating_sub(10 + rng.below(8)) / 2;
        famc[i] = Some(f);
        children[f].push(i);
    }
    for (i, famc) in famc.iter().enumerate() {
        let sex = i % 2;
        let year = 1500 + (i * 500) / n;
        text += &format!("0 @I{i}@ INDI\n1 NAME {} {} /Name{}/\n1 SEX {}\n1 BIRT\n2 DATE {} MAR {year}\n2 PLAC Dorf{}, Bezirk{}, Land\n1 DEAT\n2 DATE {}\n", given[sex + 2 * rng.below(5)], given[sex + 2 * rng.below(5)], rng.below(n / 50 + 1), if sex == 0 { "M" } else { "F" }, 1 + rng.below(28), rng.below(3000), rng.below(40), year + 60);
        if let Some(f) = famc {
            text += &format!("1 FAMC @F{f}@\n");
        }
        if i / 2 * 2 + 1 < n {
            text += &format!("1 FAMS @F{}@\n", i / 2);
        }
    }
    for (f, list) in children.iter().enumerate().take(n / 2) {
        families += &format!("0 @F{f}@ FAM\n1 HUSB @I{}@\n1 WIFE @I{}@\n", 2 * f, 2 * f + 1);
        for c in list {
            families += &format!("1 CHIL @I{c}@\n");
        }
    }
    text + &families + "0 TRLR\n"
}

fn measure<T>(what: &str, limit_ms: u128, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = f();
    let ms = start.elapsed().as_millis();
    println!("{what:<42} {ms:>7} ms");
    // The computers of GitHub are shared; the same step takes several times as long at times.
    let limit_ms = if std::env::var_os("GITHUB_ACTIONS").is_some() { limit_ms * 5 } else { limit_ms };
    assert!(ms <= limit_ms, "{what}: {ms} ms, allowed are {limit_ms}");
    out
}

fn large_tree(n: usize, factor: u128) {
    let dir = tempfile::tempdir().unwrap();
    let text = town(n);
    println!("{n} Personen, {} MB, {} Zeilen", text.len() / 1_000_000, text.lines().count());
    let store = Store::open(&dir.path().join("t.sqlite")).unwrap();
    let id = measure("Import", 10_000 * factor, || store.import("t", "T", text.as_bytes(), "").unwrap().tree_id);
    let mut tree = measure("Laden", 3_000 * factor, || store.load(id).unwrap());
    measure("Prüfen", 3_000 * factor, || checks::check(&tree).len());
    let pairs = measure("Dubletten", 5_000 * factor, || checks::duplicates(&tree).len());
    println!("  {pairs} Paare");
    measure("Statistik", 3_000 * factor, || stats::compute(&tree));
    measure("Orte", 2_000 * factor, || places::places(&tree).len());
    measure("Verwandtschaft", 1_000 * factor, || relation::find(&tree, &format!("I{}", n - 1), "I20"));
    measure("Feld ändern", 1_000 * factor, || edit::update_record(&store, &mut tree, "I100", "x", |node, eol| edit::set_name(node, "Neu", "Name", eol)).unwrap());
    measure("Kind anlegen", 2_000 * factor, || edit::add_relative(&store, &mut tree, "I100", Relation::Child, Who::New(&NewPerson::default()), None).unwrap());
    measure("Person löschen", 1_000 * factor, || edit::delete_record(&store, &mut tree, "I200").unwrap());
    measure("Rückgängig (3)", 3_000 * factor, || while store.undo(id).unwrap().is_some() {});
    let out = measure("Export", 3_000 * factor, || store.export(id, false).unwrap().bytes);
    assert!(out == text.as_bytes());
    measure("Baum löschen", 10_000 * factor, || store.delete_tree(id).unwrap());
}

/// Anything quadratic shows here already (a debug build is about ten times slower).
#[test]
fn a_town_of_five_thousand() {
    large_tree(5_000, 1);
}

/// `cargo test --release --test robustness two_hundred_thousand -- --ignored --nocapture`
#[test]
#[ignore]
fn two_hundred_thousand_persons() {
    large_tree(200_000, 1);
}

/// `cargo test --release --test robustness a_million_lines -- --ignored --nocapture`
#[test]
#[ignore]
fn a_million_lines() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("t.sqlite")).unwrap();
    // One record of a million lines, then a million records of one line.
    let mut one = String::from("0 HEAD\n0 @I1@ INDI\n1 NAME A /B/\n1 NOTE x\n");
    let mut many = String::from("0 HEAD\n");
    for i in 0..1_000_000 {
        one += &format!("2 CONT Zeile {i}\n");
        many += &format!("0 @I{i}@ INDI\n");
    }
    for (what, text) in [("eine Person mit 1 Mio. Zeilen", one), ("1 Mio. leere Personen", many)] {
        println!("{what}");
        let id = measure("Import", 30_000, || store.import("t", "T", text.as_bytes(), "").unwrap().tree_id);
        let mut tree = measure("Laden", 10_000, || store.load(id).unwrap());
        measure("Prüfen", 10_000, || checks::check(&tree).len());
        measure("Feld ändern", 5_000, || edit::update_record(&store, &mut tree, "I1", "x", |node, eol| edit::set_name(node, "Neu", "Name", eol)).unwrap());
        measure("Rückgängig", 5_000, || store.undo(id).unwrap());
        assert!(store.export(id, false).unwrap().bytes == text.as_bytes());
    }
}

/// `cargo test --release --test robustness long_history -- --ignored --nocapture`
#[test]
#[ignore]
fn a_long_history_and_a_large_table_of_places() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("t.sqlite")).unwrap();
    let id = store.import("t", "T", DEMO.as_bytes(), "").unwrap().tree_id;
    let mut tree = store.load(id).unwrap();
    let note = "Lange Notiz. ".repeat(1500);
    measure("20 000 Änderungen", 120_000, || {
        for i in 0..20_000 {
            edit::update_record(&store, &mut tree, "I1", "x", |node, eol| {
                node.set_child_text("_N", &format!("{i} {note}"), eol);
            })
            .unwrap();
        }
    });
    measure("eine weitere", 200, || edit::update_record(&store, &mut tree, "I1", "x", |node, eol| node.set_child_text("_N", "Ende", eol)).unwrap());
    measure("Zustand für die Knöpfe", 50, || store.undo_state(id));
    measure("Rückgängig", 200, || store.undo(id).unwrap());
    measure("Protokoll", 1_000, || store.log(id, 400).unwrap().len());
    let mut csv = String::from("Ort;Breite;Länge\n");
    for i in 0..30_000 {
        csv += &format!("Ort{i}, Land;{};{}\n", i % 90, i % 180);
    }
    let rows = measure("30 000 Orte lesen", 2_000, || places::parse_csv(&csv).unwrap());
    measure("30 000 Orte sichern", 30_000, || {
        for (path, lat, lon) in &rows {
            store.set_location(path, Some((*lat, *lon))).unwrap();
        }
    });
    let locations = places::Locations::new(&store.locations().unwrap());
    measure("has_children", 100, || (0..10).filter(|i| locations.has_children(&["Land".into(), format!("Ort{i}")])).count());
}

#[test]
fn nodes_can_be_compared_after_writing() {
    // What an edit writes reads back as the same lines.
    for text in ODD_TEXTS {
        let mut node = Node::record("I1", "INDI");
        node.add("NOTE", text, Eol::Lf);
        node.fix_eol(Eol::Lf);
        let again = gedcom::parse_record(&gedcom::write_record(&node));
        assert_eq!(again.child("NOTE").unwrap().text(), node.child("NOTE").unwrap().text(), "{text:?}");
    }
}
