//! The languages of the program.
//!
//! The German texts in the source are the keys: `t!("Öffnen")`, `tf!("{n} Orte", …)` and
//! `tn!(n, "1 Ort", "{n} Orte")`. The translations are in `assets/lang/<code>.json`. A text
//! without a translation appears in English, else in German. `cargo test --test languages`
//! tells which texts are missing.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicU8, Ordering};

pub use treecraft_macros::{ta, tf, tn};

/// A text of the program in the chosen language.
#[macro_export]
macro_rules! t {
    ($text:literal) => {
        $crate::i18n::tr($text)
    };
}

/// Marks a text in a table that is translated where it is used (`i18n::tr`).
#[macro_export]
macro_rules! mark {
    ($text:literal) => {
        $text
    };
}

pub use crate::{mark, t};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(u8)]
pub enum Lang {
    De,
    En,
    Fr,
    Es,
    It,
    Hu,
    Cs,
    Sk,
    Pl,
    Uk,
    Ro,
    Hr,
    /// Serbian in Cyrillic letters, and the same in Latin letters.
    Sr,
    SrLatn,
    Sl,
}

use Lang::*;

impl Lang {
    /// German and the big languages, then those of the Austro-Hungarian monarchy.
    pub const ALL: [Lang; 15] = [De, En, Fr, Es, It, Hu, Cs, Sk, Pl, Uk, Ro, Hr, Sr, SrLatn, Sl];

    pub fn code(self) -> &'static str {
        ["de", "en", "fr", "es", "it", "hu", "cs", "sk", "pl", "uk", "ro", "hr", "sr", "sr-Latn", "sl"][self as usize]
    }

    /// The name of the language in the language itself.
    pub fn name(self) -> &'static str {
        ["Deutsch", "English", "Français", "Español", "Italiano", "Magyar", "Čeština", "Slovenčina", "Polski", "Українська", "Română", "Hrvatski", "Српски", "Srpski", "Slovenščina"][self as usize]
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|l| l.code().eq_ignore_ascii_case(code))
    }

    /// The language for a locale of the system ("de-AT", "sr_Latn_RS", "bs").
    pub fn from_locale(locale: &str) -> Option<Lang> {
        let locale = locale.replace('_', "-").to_lowercase();
        if locale.starts_with("sr") && locale.contains("latn") {
            return Some(SrLatn);
        }
        match locale.split(['-', '.', '@']).next()? {
            "bs" | "sh" => Some(Hr),
            code => Lang::from_code(code),
        }
    }

    /// The best language for this computer; English if it speaks none of ours.
    pub fn of_system() -> Lang {
        sys_locale::get_locales().find_map(|l| Lang::from_locale(&l)).unwrap_or(En)
    }

    fn json(self) -> &'static str {
        match self {
            De => "{}",
            En => include_str!("../assets/lang/en.json"),
            Fr => include_str!("../assets/lang/fr.json"),
            Es => include_str!("../assets/lang/es.json"),
            It => include_str!("../assets/lang/it.json"),
            Hu => include_str!("../assets/lang/hu.json"),
            Cs => include_str!("../assets/lang/cs.json"),
            Sk => include_str!("../assets/lang/sk.json"),
            Pl => include_str!("../assets/lang/pl.json"),
            Uk => include_str!("../assets/lang/uk.json"),
            Ro => include_str!("../assets/lang/ro.json"),
            Hr => include_str!("../assets/lang/hr.json"),
            Sr | SrLatn => include_str!("../assets/lang/sr.json"),
            Sl => include_str!("../assets/lang/sl.json"),
        }
    }

    fn map_json(self) -> &'static str {
        match self {
            De => "{}",
            En => include_str!("../assets/lang/map/en.json"),
            Fr => include_str!("../assets/lang/map/fr.json"),
            Es => include_str!("../assets/lang/map/es.json"),
            It => include_str!("../assets/lang/map/it.json"),
            Hu => include_str!("../assets/lang/map/hu.json"),
            Cs => include_str!("../assets/lang/map/cs.json"),
            Sk => include_str!("../assets/lang/map/sk.json"),
            Pl => include_str!("../assets/lang/map/pl.json"),
            Uk => include_str!("../assets/lang/map/uk.json"),
            Ro => include_str!("../assets/lang/map/ro.json"),
            Hr => include_str!("../assets/lang/map/hr.json"),
            Sr | SrLatn => include_str!("../assets/lang/map/sr.json"),
            Sl => include_str!("../assets/lang/map/sl.json"),
        }
    }

    /// How many forms a noun has after a number.
    pub fn plural_forms(self) -> usize {
        match self {
            De | En | Fr | Es | It | Hu => 2,
            Sl => 4,
            _ => 3,
        }
    }

    /// Which of the forms belongs to this number.
    pub fn plural_form(self, n: usize) -> usize {
        let (ten, hundred) = (n % 10, n % 100);
        let few = (2..=4).contains(&ten) && !(12..=14).contains(&hundred);
        match self {
            De | En | Es | It | Hu => (n != 1) as usize,
            Fr => (n > 1) as usize,
            Cs | Sk => if n == 1 { 0 } else if (2..=4).contains(&n) { 1 } else { 2 },
            Pl => if n == 1 { 0 } else if few { 1 } else { 2 },
            Uk | Hr | Sr | SrLatn => if ten == 1 && hundred != 11 { 0 } else if few { 1 } else { 2 },
            Ro => if n == 1 { 0 } else if n == 0 || (1..=19).contains(&hundred) { 1 } else { 2 },
            Sl => match hundred {
                1 => 0,
                2 => 1,
                3 | 4 => 2,
                _ => 3,
            },
        }
    }

    /// Whether the first form is also used for 21, 31 … and so has to name the number.
    pub fn one_is_more(self) -> bool {
        matches!(self, Uk | Hr | Sr | SrLatn | Sl)
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

thread_local! {
    static HERE: Cell<Option<Lang>> = const { Cell::new(None) };
}

/// The language of the program.
pub fn lang() -> Lang {
    HERE.get().unwrap_or_else(|| Lang::ALL[CURRENT.load(Ordering::Relaxed) as usize])
}

pub fn set_lang(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

/// Another language for this thread only (for tests, which run side by side).
pub fn set_lang_here(lang: Option<Lang>) {
    HERE.set(lang);
}

/// The setting with the code of the language; empty or missing: that of the computer.
pub const SETTING: &str = "language";

/// The language for this setting. `TREECRAFT_LANG` goes before it (for tests and scripts).
pub fn chosen(setting: Option<&str>) -> Lang {
    let forced = std::env::var("TREECRAFT_LANG").ok().and_then(|l| Lang::from_locale(&l));
    forced.or_else(|| Lang::from_code(setting?)).unwrap_or_else(Lang::of_system)
}

/// The name of a land, a river or a town of the old map: "Prag" is "Praha" on a Czech map.
/// Names that are the same in both languages are not in the table.
pub fn map_name(name: &'static str) -> &'static str {
    static TABLES: [OnceLock<HashMap<String, &'static str>>; Lang::ALL.len()] = [const { OnceLock::new() }; Lang::ALL.len()];
    let lang = lang();
    let table = TABLES[lang as usize].get_or_init(|| {
        let names: HashMap<String, String> = serde_json::from_str(lang.map_json()).expect("the names of the map can be read");
        names.into_iter().map(|(k, v)| (k, &*if lang == SrLatn { latin(&v) } else { v }.leak())).collect()
    });
    table.get(name).copied().unwrap_or_else(|| name.split("##").next().unwrap_or(name))
}

/// The sign before the decimals.
pub fn decimal(number: String) -> String {
    if lang() == En { number } else { number.replace('.', ",") }
}

/// Separates the two German forms in the key of a text with a number.
pub const PLURAL: &str = " ¦ ";

enum Entry {
    Text(&'static str),
    Forms(Vec<&'static str>),
}

fn table(lang: Lang) -> &'static HashMap<String, Entry> {
    static TABLES: [OnceLock<HashMap<String, Entry>>; Lang::ALL.len()] = [const { OnceLock::new() }; Lang::ALL.len()];
    TABLES[lang as usize].get_or_init(|| {
        // The program has each text once and keeps it until the end.
        let keep = |s: &str| -> &'static str { if lang == SrLatn { latin(s).leak() } else { s.to_string().leak() } };
        let json: HashMap<String, serde_json::Value> = serde_json::from_str(lang.json()).expect("the languages of the program can be read");
        json.into_iter()
            .filter_map(|(key, value)| match value {
                serde_json::Value::String(s) => Some((key, Entry::Text(keep(&s)))),
                serde_json::Value::Array(forms) => Some((key, Entry::Forms(forms.iter().filter_map(|f| f.as_str()).map(keep).collect()))),
                _ => None,
            })
            .collect()
    })
}

fn entry(key: &str) -> Option<(Lang, &'static Entry)> {
    let lang = lang();
    if lang == De {
        return None;
    }
    table(lang).get(key).map(|e| (lang, e)).or_else(|| table(En).get(key).map(|e| (En, e)))
}

/// "Titel##Adel" is the word "Titel", with a note that tells it from another "Titel".
fn german(key: &str) -> &str {
    key.split("##").next().unwrap_or(key)
}

/// The text in the chosen language.
pub fn tr(key: &'static str) -> &'static str {
    shortcut(match entry(key) {
        Some((_, Entry::Text(text))) => text,
        _ => german(key),
    })
}

/// The keys are written as on a Mac; elsewhere "(⌘S)" becomes "(Strg+S)" or "(Ctrl+S)".
pub fn shortcut(text: &'static str) -> &'static str {
    if cfg!(target_os = "macos") || !text.contains(['⌘', '⌥']) {
        return text;
    }
    static KNOWN: Mutex<BTreeMap<(&'static str, bool), &'static str>> = Mutex::new(BTreeMap::new());
    let german = lang() == De;
    KNOWN.lock().unwrap().entry((text, german)).or_insert_with(|| pc_keys(text, german).leak())
}

fn pc_keys(text: &str, german: bool) -> String {
    let (ctrl, shift) = if german { ("Strg+", "Umschalt+") } else { ("Ctrl+", "Shift+") };
    text.replace("⇧⌘", &format!("{ctrl}{shift}")).replace('⌘', ctrl).replace('⌥', "Alt+")
}

/// The text in this language, whatever the language of the program is.
pub fn tr_in(lang: Lang, key: &'static str) -> &'static str {
    match table(lang).get(key) {
        Some(Entry::Text(text)) if lang != De => text,
        _ => german(key),
    }
}

/// "Ancêtres de" and "Anna" make "Ancêtres d’Anna".
fn elide(before: &mut String, value: &str) {
    let de = before.len() >= 3 && (before.ends_with(" de ") || before == "de " || before == "De ");
    let vowel = value.chars().next().and_then(|c| c.to_lowercase().next()).is_some_and(|c| "aàâäeéèêëiîïoôöuùûüyœæ".contains(c));
    if de && vowel {
        before.truncate(before.len() - 2);
        before.push('’');
    }
}

fn put(text: &str, values: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(text.len() + 32);
    let mut rest = text;
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        let brace = &rest[at..at + 1];
        rest = &rest[at + 1..];
        if let Some(after) = rest.strip_prefix(brace) {
            out.push_str(brace);
            rest = after;
        } else if let Some((name, after)) = rest.split_once('}').filter(|_| brace == "{") {
            if let Some((_, value)) = values.iter().find(|(n, _)| *n == name) {
                if lang() == Fr {
                    elide(&mut out, value);
                }
                out.push_str(value);
            }
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// A text with values in its places (`tf!`).
pub fn fill(key: &'static str, values: &[(&str, String)]) -> String {
    put(tr(key), values)
}

/// A text for a number of things (`tn!`).
pub fn plural(n: usize, one: &str, many: &str, values: &[(&str, String)]) -> String {
    if lang() != De {
        if let Some((lang, Entry::Forms(forms))) = entry(&format!("{one}{PLURAL}{many}")) {
            if let Some(form) = forms.get(lang.plural_form(n)) {
                return put(form, values);
            }
        }
    }
    put(if n == 1 { one } else { many }, values)
}

/// Serbian in Latin letters.
pub fn latin(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let lower = c.to_lowercase().next().unwrap_or(c);
        let latin = match lower {
            'а' => "a", 'б' => "b", 'в' => "v", 'г' => "g", 'д' => "d", 'ђ' => "đ", 'е' => "e", 'ж' => "ž", 'з' => "z", 'и' => "i",
            'ј' => "j", 'к' => "k", 'л' => "l", 'љ' => "lj", 'м' => "m", 'н' => "n", 'њ' => "nj", 'о' => "o", 'п' => "p", 'р' => "r",
            'с' => "s", 'т' => "t", 'ћ' => "ć", 'у' => "u", 'ф' => "f", 'х' => "h", 'ц' => "c", 'ч' => "č", 'џ' => "dž", 'ш' => "š",
            _ => {
                out.push(c);
                continue;
            }
        };
        if c == lower {
            out.push_str(latin);
        } else {
            // "Љубав" is "Ljubav", "ЉУБАВ" is "LJUBAV".
            let all_caps = chars.peek().is_some_and(|n| n.is_uppercase());
            let mut letters = latin.chars();
            out.extend(letters.next().into_iter().flat_map(char::to_uppercase));
            if all_caps { out.extend(letters.flat_map(char::to_uppercase)) } else { out.extend(letters) }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_with_places() {
        let (n, size) = (3, 1.26);
        assert_eq!(tf!("{n} Orte, {size:.1} MB in {} und {}", "A", 'B'), "3 Orte, 1.3 MB in A und B");
        assert_eq!(tf!("{{x}} {name}", name = n + 1), "{x} 4");
        let orte = |n: usize| tn!(n, "1 Ort", "{n} Orte");
        assert_eq!((orte(1), orte(0), orte(21)), ("1 Ort".into(), "0 Orte".into(), "21 Orte".into()));
        assert_eq!(put("{1} vor {0}", &[("0", "a".into()), ("1", "b".into())]), "b vor a");
        assert_eq!(t!("Titel##Adel"), "Titel");
    }

    #[test]
    fn keys_are_named_as_on_a_pc() {
        assert_eq!(pc_keys("Suchen (⌘F), {} (⇧⌘Z), ⌥←", true), "Suchen (Strg+F), {} (Strg+Umschalt+Z), Alt+←");
        assert_eq!(pc_keys("Redo (⇧⌘Z)", false), "Redo (Ctrl+Shift+Z)");
    }

    #[test]
    fn french_loses_the_vowel() {
        set_lang_here(Some(Fr));
        let of = |name: &str| put("Ancêtres de {0}", &[("0", name.into())]);
        assert_eq!([of("Anna"), of("Émile"), of("Karl")], ["Ancêtres d’Anna", "Ancêtres d’Émile", "Ancêtres de Karl"]);
        set_lang_here(None);
    }

    #[test]
    fn numbers_choose_their_form() {
        let forms = |lang: Lang, numbers: &[usize]| numbers.iter().map(|n| lang.plural_form(*n)).collect::<Vec<_>>();
        assert_eq!(forms(Fr, &[0, 1, 2]), [0, 0, 1]);
        assert_eq!(forms(Cs, &[0, 1, 2, 4, 5, 22]), [2, 0, 1, 1, 2, 2]);
        assert_eq!(forms(Pl, &[1, 2, 5, 12, 21, 22]), [0, 1, 2, 2, 2, 1]);
        assert_eq!(forms(Uk, &[1, 11, 21, 3, 13, 5]), [0, 2, 0, 1, 2, 2]);
        assert_eq!(forms(Ro, &[1, 0, 19, 20, 101]), [0, 1, 1, 2, 1]);
        assert_eq!(forms(Sl, &[1, 2, 3, 4, 5, 101]), [0, 1, 2, 2, 3, 0]);
        for lang in Lang::ALL {
            assert!((0..300).all(|n| lang.plural_form(n) < lang.plural_forms()), "{lang:?}");
        }
    }

    #[test]
    fn locales() {
        for (locale, lang) in [("de-AT", De), ("en_US.UTF-8", En), ("sr-Latn-RS", SrLatn), ("sr_RS", Sr), ("bs-BA", Hr), ("uk", Uk)] {
            assert_eq!(Lang::from_locale(locale), Some(lang), "{locale}");
        }
        assert_eq!(Lang::from_locale("ja-JP"), None);
        assert!(Lang::ALL.iter().enumerate().all(|(i, l)| *l as usize == i));
    }

    #[test]
    fn serbian_in_latin_letters() {
        assert_eq!(latin("Његов пут, ЉУБАВ и џеп {n}"), "Njegov put, LJUBAV i džep {n}");
    }
}
