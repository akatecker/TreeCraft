//! The window in every language: each view draws, nothing stays German, buttons do not lie on
//! each other, and dates can be typed the way they are shown.

mod common;

use std::collections::BTreeSet;

use common::*;
use egui_kittest::kittest::{NodeT, Queryable};
use treecraft::date::{GedDate, normalise_input, typed};
use treecraft::i18n::{Lang, set_lang_here};
use treecraft::model::RecordType;
use treecraft::store::Store;
use treecraft::ui::{Action, ChartFormat, ChartKind, DEMO_GEDCOM, PrintKind, View};

/// Runs the check for every language, a few at a time.
fn in_every_language(check: impl Fn(Lang) + Sync) {
    let only = std::env::var("TREECRAFT_ONLY_LANG").ok();
    let langs: Vec<Lang> = Lang::ALL.into_iter().filter(|l| only.as_ref().is_none_or(|o| o == l.code())).collect();
    for some in langs.chunks(5) {
        std::thread::scope(|scope| {
            for lang in some {
                let check = &check;
                std::thread::Builder::new().name(lang.code().into()).spawn_scoped(scope, move || {
                    set_lang_here(Some(*lang));
                    check(*lang);
                }).unwrap();
            }
        });
    }
}

/// Everything written in the window.
fn texts(harness: &Ui<'_>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for node in harness.root().query_all(egui_kittest::kittest::By::new()) {
        let node = node.accesskit_node();
        out.extend(node.label());
        out.extend(node.value());
    }
    out
}

/// Words in Latin letters that do not come from the tree.
fn latin_words(text: &str, known: &str) -> Vec<String> {
    const NAMES: &[&str] = &["TreeCraft", "GEDCOM", "webtrees", "OpenStreetMap", "Nominatim", "CSV", "SVG", "PDF", "PNG", "UTF", "ANSEL", "BOM", "GNU", "General", "Public", "License", "Oder", "GeoMap", "OldMap", "Finder", "Explorer", "GitHub", "Epson", "EPSON", "Test", "CRLF", "ANSI", "CHAN", "Natural", "Earth", "English", "ANNO", "Resize", "panel", "test"];
    let known = known.to_lowercase();
    text.split(|c: char| !c.is_alphabetic())
        .filter(|w| w.chars().count() >= 3 && w.chars().all(|c| (c as u32) < 0x250))
        .filter(|w| !NAMES.contains(w) && !known.contains(&w.to_lowercase()) && !w.chars().all(|c| "IVXLC".contains(c)))
        .map(str::to_string)
        .collect()
}

fn demo<'a>() -> Ui<'a> {
    let store = Store::open_in_memory().unwrap();
    store.import("test", "Test", DEMO_GEDCOM, "").unwrap();
    harness_with(store)
}

fn views() -> Vec<View> {
    let person = "I10".to_string();
    let mut views = vec![View::Workspace(person.clone()), View::Record(person.clone()), View::Record("F1".into()), View::Record("S1".into()), View::Home];
    views.extend([RecordType::Individual, RecordType::Family, RecordType::Source, RecordType::Repository, RecordType::Note, RecordType::Media].map(View::List));
    views.extend(ChartKind::ALL.map(|k| View::Chart(k, person.clone())));
    views.extend([View::Relation, View::Places, View::Map, View::Stats, View::Calendar, View::Checks, View::Duplicates, View::Changes, View::Trees]);
    views
}

#[test]
fn every_view_draws_in_every_language() {
    // The harness gives up at a character no font can draw.
    let german: std::sync::Mutex<BTreeSet<String>> = Default::default();
    in_every_language(|lang| {
        let mut harness = harness();
        shot(&mut harness, &format!("{}-00-willkommen", lang.code()));
        let mut harness = demo();
        for (i, view) in views().into_iter().enumerate() {
            let name = format!("{view:?}").replace(|c: char| !c.is_alphanumeric(), "");
            act(&mut harness, Action::Go(view));
            shot(&mut harness, &format!("{}-{:02}-{name}", lang.code(), i + 1));
            if i == 0 {
                act(&mut harness, Action::ShowConnect);
                shot(&mut harness, &format!("{}-00-verbinden", lang.code()));
                harness.key_press(egui::Key::Escape);
                harness.run_steps(3);
            }
            if lang == Lang::Uk {
                // The only language of ours with other letters all over: what is left in Latin
                // letters has been forgotten.
                let known = String::from_utf8_lossy(DEMO_GEDCOM);
                for text in texts(&harness) {
                    if !latin_words(&text, &known).is_empty() {
                        german.lock().unwrap().insert(format!("{name}: {text}"));
                    }
                }
            }
        }
    });
    let german = german.into_inner().unwrap();
    assert!(german.is_empty(), "{} texts are not translated:\n{}", german.len(), german.into_iter().collect::<Vec<_>>().join("\n"));
}

#[test]
fn charts_and_prints_speak_every_language() {
    let german: std::sync::Mutex<BTreeSet<String>> = Default::default();
    in_every_language(|lang| {
        let mut harness = demo();
        let dir = tempfile::tempdir().unwrap();
        let look = |name: String, svg: String| {
            if let Some(out) = std::env::var_os("TREECRAFT_TEST_OUT") {
                std::fs::create_dir_all(&out).unwrap();
                std::fs::write(std::path::Path::new(&out).join(format!("{}-{name}.svg", lang.code())), &svg).unwrap();
            }
            if lang == Lang::Uk {
                let known = String::from_utf8_lossy(DEMO_GEDCOM);
                for text in svg.split("<text").skip(1).filter_map(|t| Some(t.split_once('>')?.1.split_once("</text")?.0)) {
                    let text: String = text.split('<').map(|t| t.split_once('>').map_or(t, |t| t.1)).collect();
                    if !latin_words(&text, &known).is_empty() {
                        german.lock().unwrap().insert(format!("{name}: {text}"));
                    }
                }
            }
        };
        for kind in ChartKind::ALL {
            act(&mut harness, Action::Go(View::Chart(kind, "I10".into())));
            let path = dir.path().join("a.svg");
            // (The GeoMap is not written as a drawing.)
            if app(&harness).write_chart(ChartFormat::Svg, &path).is_ok() {
                look(format!("{kind:?}"), std::fs::read_to_string(&path).unwrap());
            }
        }
        let options = treecraft::lebenswelt::Options { when: treecraft::lebenswelt::When::Age(40), ..Default::default() };
        let account = treecraft::lebenswelt::build(app(&harness).tree.as_ref().unwrap(), "I10", &options).unwrap().text();
        look("Text".into(), account.lines().map(|l| format!("<text>{l}</text>\n")).collect());
        for kind in PrintKind::ALL {
            act(&mut harness, Action::Go(View::Print(kind, "I10".into())));
            let path = dir.path().join("b.svg");
            app(&harness).write_print(ChartFormat::Svg, &path).unwrap_or_else(|e| panic!("{lang:?} {kind:?}: {e}"));
            look(format!("{kind:?}"), std::fs::read_to_string(&path).unwrap());
        }
    });
    let german = german.into_inner().unwrap();
    assert!(german.is_empty(), "{} texts are not translated:\n{}", german.len(), german.into_iter().collect::<Vec<_>>().join("\n"));
}

#[test]
fn dates_are_understood_as_they_are_shown() {
    let wrong: std::sync::Mutex<Vec<String>> = Default::default();
    in_every_language(|lang| {
        let check = |typed: String, wanted: &str| {
            let got = normalise_input(&typed);
            if got != wanted {
                wrong.lock().unwrap().push(format!("{}: „{typed}“ gives {got}, not {wanted}", lang.code()));
            }
        };
        let months = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];
        for month in months {
            for (before, after) in [("", ""), ("ABT ", ""), ("BEF ", ""), ("AFT ", ""), ("FROM ", ""), ("TO ", ""), ("BET ", " AND 1 JAN 1901"), ("FROM ", " TO 1 JAN 1901")] {
                for date in [format!("12 {month} 1850"), format!("1 {month} 1850"), format!("{month} 1850"), "1850".to_string()] {
                    // The date as the program shows it.
                    let gedcom = format!("{before}{date}{after}");
                    check(GedDate::parse(&gedcom).display(), &gedcom);
                }
            }
        }
        // The date as the program proposes to type it.
        for keyword in ["ABT", "BEF", "AFT", "FROM", "TO", "EST", "CAL"] {
            check(typed(keyword, "1850", ""), &format!("{keyword} 1850"));
        }
        check(typed("FROM TO", "1850", "1860"), "FROM 1850 TO 1860");
        check(typed("BET AND", "1850", "1860"), "BET 1850 AND 1860");
        check(treecraft::date::day_short(12, 3, "1850"), "12 MAR 1850");
        // The German way works everywhere.
        check("um 1850".into(), "ABT 1850");
        check("12.3.1850".into(), "12 MAR 1850");
    });
    let wrong = wrong.into_inner().unwrap();
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.iter().take(120).cloned().collect::<Vec<_>>().join("\n"));
}

#[test]
fn buttons_do_not_lie_on_each_other_in_a_small_window() {
    let wrong: std::sync::Mutex<Vec<String>> = Default::default();
    in_every_language(|lang| {
        let store = Store::open_in_memory().unwrap();
        store.import("test", "Test", DEMO_GEDCOM, "").unwrap();
        let mut harness = window(store, egui::Theme::Dark, egui::vec2(980.0, 600.0), 0.25);
        for view in views() {
            act(&mut harness, Action::Go(view.clone()));
            let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(980.0, 600.0));
            let buttons: Vec<(egui::Rect, String)> = harness.query_all_by_role(BUTTON).map(|n| (n.rect(), n.accesskit_node().label().unwrap_or_default())).filter(|(r, l)| !l.is_empty() && r.width() > 1.0 && window.intersects(*r)).collect();
            for (i, (a, la)) in buttons.iter().enumerate() {
                if a.right() > window.right() + 1.0 && a.top() < 90.0 {
                    wrong.lock().unwrap().push(format!("{} {view:?}: „{la}“ runs out of the window: {a:?}", lang.code()));
                }
                for (b, lb) in &buttons[i + 1..] {
                    let both = a.shrink(1.5).intersect(b.shrink(1.5));
                    if both.is_positive() && a.top() < 130.0 && !a.contains_rect(*b) && !b.contains_rect(*a) {
                        wrong.lock().unwrap().push(format!("{} {view:?}: „{la}“ {a:?} lies on „{lb}“ {b:?}", lang.code()));
                    }
                }
            }
        }
    });
    let wrong = wrong.into_inner().unwrap();
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.iter().take(60).cloned().collect::<Vec<_>>().join("\n"));
}

#[test]
fn the_language_is_chosen_in_the_settings_and_kept() {
    // Changes the language of the whole program, so not here: this thread keeps its own. The
    // box and the setting are checked, and that the choice leads to that language.
    set_lang_here(Some(Lang::De));
    let mut harness = demo();
    act(&mut harness, Action::Go(View::Trees));
    harness.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Sprache").click();
    harness.run_steps(3);
    for lang in Lang::ALL {
        assert!(harness.query_all_by_label(lang.name()).next().is_some(), "{lang:?}");
    }
    click(&mut harness, "Magyar");
    assert_eq!(app(&harness).store.setting("language").as_deref(), Some("hu"));
    assert_eq!(treecraft::i18n::chosen(Some("hu")), Lang::Hu);
    treecraft::i18n::set_lang(Lang::De);
}
