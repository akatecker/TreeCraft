//! Every language of the program has every text, with the same places in it.
//!
//! `TREECRAFT_KEYS=/folder cargo test --test languages` also writes `keys.json` there: every
//! text of the program with the file it stands in, for a new translation.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{Value, json};
use treecraft::i18n::{Lang, PLURAL};

#[path = "../macros/src/key.rs"]
mod key;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Text,
    /// One form for one, another for many.
    Plural,
    /// For programs and the command line: only in German and English.
    Technical,
}

/// The string literal at the start of the text and what comes after it.
fn literal(source: &str) -> Option<(String, &str)> {
    let source = source.trim_start();
    if !source.starts_with('"') {
        return None;
    }
    let mut escaped = false;
    for (i, c) in source.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return Some((key::unescape(&source[..=i]), &source[i + 1..])),
            _ => {}
        }
    }
    None
}

/// Skips the first argument (the number) of `tn!`.
fn after_comma(source: &str) -> &str {
    let mut depth = 0;
    for (i, c) in source.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => return &source[i + 1..],
            _ => {}
        }
    }
    ""
}

fn sources(dir: &Path, out: &mut Vec<(String, String)>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("i18n.rs") && !path.ends_with("tests.rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            // Without the tests and the comments.
            let text = text.split("#[cfg(test)]\nmod tests {").next().unwrap();
            let text = text.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
            out.push((path.strip_prefix(env!("CARGO_MANIFEST_DIR")).unwrap().display().to_string(), text));
        }
    }
}

/// A key: its kind, the first file it stands in, the place there and the line of the source.
struct Found {
    kind: Kind,
    file: String,
    at: usize,
    line: String,
}

fn keys() -> BTreeMap<String, Found> {
    let mut files = Vec::new();
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    let mut found: BTreeMap<String, Found> = BTreeMap::new();
    for (file, text) in &files {
        for (name, kind) in [("t!(", Kind::Text), ("tf!(", Kind::Text), ("mark!(", Kind::Text), ("tn!(", Kind::Plural), ("ta!(", Kind::Technical)] {
            for (at, _) in text.match_indices(name) {
                if text[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let rest = &text[at + name.len()..];
                let (mut next, mut holes) = (0, Vec::new());
                let key = if kind == Kind::Plural {
                    let (one, rest) = literal(after_comma(rest)).unwrap_or_else(|| panic!("{file}: {}", &rest[..rest.len().min(80)]));
                    let (many, _) = literal(rest.trim_start().strip_prefix(',').unwrap()).unwrap();
                    let one = key::key_of(&one, &mut next, &mut holes);
                    format!("{one}{PLURAL}{}", key::key_of(&many, &mut next, &mut holes))
                } else {
                    let Some((text, _)) = literal(rest) else { panic!("{file}: {}", rest.chars().take(80).collect::<String>()) };
                    if matches!(name, "tf!(" | "ta!(") { key::key_of(&text, &mut next, &mut holes) } else { text }
                };
                // Tables of texts for programs.
                let kind = if name == "mark!(" && (file.ends_with("mcp.rs") || file.ends_with("cli.rs")) { Kind::Technical } else { kind };
                if key.is_empty() {
                    continue;
                }
                let line = text[..at].rfind('\n').map_or(0, |i| i + 1);
                let line = text[line..].lines().next().unwrap_or("").trim().to_string();
                let new = Found { kind, file: file.clone(), at, line };
                match found.get(&key) {
                    // A text that is also shown in the window is needed in every language.
                    Some(old) if old.kind != Kind::Technical || kind == Kind::Technical => {}
                    _ => {
                        found.insert(key, new);
                    }
                }
            }
        }
    }
    found
}

/// The places of a text: "{n} von {0}" has `0` and `n`.
fn places(text: &str) -> BTreeSet<String> {
    let mut holes = Vec::new();
    key::key_of(text, &mut 0, &mut holes);
    holes.into_iter().map(|h| h.0).collect()
}

fn table(folder: &str, lang: Lang) -> BTreeMap<String, Value> {
    let path = format!("{}/assets/lang/{folder}{}.json", env!("CARGO_MANIFEST_DIR"), lang.code());
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn translated() -> impl Iterator<Item = Lang> {
    Lang::ALL.into_iter().filter(|l| !matches!(l, Lang::De | Lang::SrLatn))
}

fn problem(lang: Lang, key: &str, kind: Kind, value: &Value) -> Option<String> {
    let german = key.split("##").next().unwrap();
    if kind == Kind::Plural {
        let forms: Vec<&str> = value.as_array()?.iter().filter_map(|v| v.as_str()).collect();
        if forms.len() != lang.plural_forms() {
            return Some(format!("needs {} forms", lang.plural_forms()));
        }
        let (one, many) = german.split_once(PLURAL).unwrap();
        let (one, many) = (places(one), places(many));
        for (i, form) in forms.iter().enumerate() {
            let own = places(form);
            // The form for one may leave the number out, if it is for one only.
            let may_miss = if i == 0 && !lang.one_is_more() { one.intersection(&many).cloned().collect() } else { many.clone() };
            if !may_miss.is_subset(&own) || !own.is_subset(&many.union(&one).cloned().collect()) {
                return Some(format!("form {} has other places: {form}", i + 1));
            }
        }
        return None;
    }
    let Some(text) = value.as_str() else { return Some("is no text".into()) };
    // Other languages count the degrees of cousins from one less (see `relation.rs`).
    let text = &text.replace("{c}", "{k}");
    if text.trim().is_empty() {
        return Some("is empty".into());
    }
    if text.contains("##") {
        return Some("contains the note of the key".into());
    }
    // Texts of `t!` and `mark!` can contain braces of their own; they have to stay too.
    if places(text) != places(german) {
        return Some(format!("has other places: {text}"));
    }
    if german.contains('|') || key.ends_with("##Eingabe") {
        // Ways to type a date: each of them needs the places.
        let wanted = places(german);
        if let Some(way) = text.split('|').find(|way| places(way) != wanted) {
            return Some(format!("the way {way:?} has other places"));
        }
    }
    let edge = |s: &str| (s.starts_with([' ', '\n']), s.ends_with([' ', '\n']));
    if edge(text) != edge(german) {
        return Some("begins or ends with another space".into());
    }
    if text.matches('\n').count() != german.matches('\n').count() {
        return Some("has another number of lines".into());
    }
    None
}

/// The account of a life, the events of the world and the names on the old map.
fn story_and_events(lang: Lang) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut say = |text: String| wrong.push(format!("{}: {text}", lang.code()));
    let (german, story) = (table("story/", Lang::De), table("story/", lang));
    for (key, text) in &german {
        match story.get(key) {
            None => say(format!("story: missing: {key}")),
            Some(own) if key == "genitive" => {
                if own.as_array().is_none_or(|rules| rules.is_empty() || rules.iter().any(|r| !r["as"].as_str().is_some_and(|a| a.contains("{1}")))) {
                    say("story: genitive needs rules with {1}".into());
                }
            }
            Some(own) if key.starts_with("rel.") && own.as_array().map(Vec::len) != Some(3) => say(format!("story: {key} needs three words")),
            Some(own) if key == "my" && own.as_array().is_some_and(|w| w.len() >= 3) => {}
            Some(own) if places(&own.to_string().replace(['[', ']'], "")) != places(&text.to_string()) => say(format!("story: {key} has other places: {own}")),
            _ => {}
        }
    }
    let events = table("events/", lang);
    for title in table("events/", Lang::En).keys() {
        if events.get(title).and_then(Value::as_array).is_none_or(|v| v.len() != 2 || v.iter().any(|t| t.as_str().is_none_or(str::is_empty))) {
            say(format!("event: missing: {title}"));
        }
    }
    for (name, own) in table("map/", lang) {
        if own.as_str().is_none_or(|o| o.trim().is_empty()) {
            say(format!("map: {name} is empty"));
        }
    }
    wrong
}

#[test]
fn every_language_has_every_text() {
    let keys = keys();
    if let Some(dir) = std::env::var_os("TREECRAFT_KEYS") {
        let list: Vec<Value> = keys.iter().map(|(key, f)| json!({ "key": key, "kind": format!("{:?}", f.kind), "file": f.file, "at": f.at, "line": f.line })).collect();
        std::fs::write(Path::new(&dir).join("keys.json"), serde_json::to_string_pretty(&list).unwrap()).unwrap();
    }
    assert!(keys.len() > 1500, "only {} texts found", keys.len());
    let mut wrong = Vec::new();
    for lang in translated() {
        let own = table("", lang);
        for (key, Found { kind, .. }) in &keys {
            if *kind == Kind::Technical && lang != Lang::En {
                continue;
            }
            match own.get(key) {
                None => wrong.push(format!("{}: missing: {key}", lang.code())),
                Some(value) if *kind == Kind::Plural && !value.is_array() => wrong.push(format!("{}: needs forms: {key}", lang.code())),
                Some(value) => wrong.extend(problem(lang, key, *kind, value).map(|p| format!("{}: {key}: {p}", lang.code()))),
            }
        }
        wrong.extend(story_and_events(lang));
        wrong.extend(own.keys().filter(|k| !keys.contains_key(*k)).map(|k| format!("{}: not needed any more: {k}", lang.code())));
    }
    let only = std::env::var("TREECRAFT_ONLY_LANG").ok();
    wrong.retain(|w| only.as_ref().is_none_or(|l| w.starts_with(&format!("{l}:"))));
    assert!(wrong.is_empty(), "{} problems:\n{}", wrong.len(), wrong.iter().take(200).cloned().collect::<Vec<_>>().join("\n"));
}

/// The buttons of the copper engraving show what stands before the dash (or the colon), the rest
/// is a hint; without either the button would carry the whole sentence.
#[test]
fn the_kinds_of_engraving_have_a_short_name() {
    for lang in treecraft::i18n::Lang::ALL {
        treecraft::i18n::set_lang_here(Some(lang));
        for kind in treecraft::kupferstich::Kind::ALL {
            let label = kind.label();
            let name = label.split_once(" – ").or_else(|| label.split_once(": ")).map_or(label, |(name, _)| name);
            assert!(name.chars().count() <= 32, "{lang:?}: {label}");
        }
    }
    treecraft::i18n::set_lang_here(None);
}
