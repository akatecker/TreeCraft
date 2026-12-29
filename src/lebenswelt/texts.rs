//! The words of the Lebenswelt: the sentences of the account and short kinship words, taken
//! over from the original module (`lang/texts/*.php`), in `assets/lang/story/<code>.json`.
//!
//! Every language builds its sentences in its own way ("Opa Karl (72)", "Karl (grand-père,
//! 72)"), so a sentence is a template here and not put together from words.

use std::collections::HashMap;
use std::sync::OnceLock;

use super::Role;
use crate::i18n::{self, Lang};
use crate::model::Sex;

type Texts = HashMap<String, serde_json::Value>;

fn story_json(lang: Lang) -> &'static str {
    match lang {
        Lang::De => include_str!("../../assets/lang/story/de.json"),
        Lang::En => include_str!("../../assets/lang/story/en.json"),
        Lang::Fr => include_str!("../../assets/lang/story/fr.json"),
        Lang::Es => include_str!("../../assets/lang/story/es.json"),
        Lang::It => include_str!("../../assets/lang/story/it.json"),
        Lang::Hu => include_str!("../../assets/lang/story/hu.json"),
        Lang::Cs => include_str!("../../assets/lang/story/cs.json"),
        Lang::Sk => include_str!("../../assets/lang/story/sk.json"),
        Lang::Pl => include_str!("../../assets/lang/story/pl.json"),
        Lang::Uk => include_str!("../../assets/lang/story/uk.json"),
        Lang::Ro => include_str!("../../assets/lang/story/ro.json"),
        Lang::Hr => include_str!("../../assets/lang/story/hr.json"),
        Lang::Sr | Lang::SrLatn => include_str!("../../assets/lang/story/sr.json"),
        Lang::Sl => include_str!("../../assets/lang/story/sl.json"),
    }
}

fn events_json(lang: Lang) -> &'static str {
    match lang {
        Lang::De => "{}",
        Lang::En => include_str!("../../assets/lang/events/en.json"),
        Lang::Fr => include_str!("../../assets/lang/events/fr.json"),
        Lang::Es => include_str!("../../assets/lang/events/es.json"),
        Lang::It => include_str!("../../assets/lang/events/it.json"),
        Lang::Hu => include_str!("../../assets/lang/events/hu.json"),
        Lang::Cs => include_str!("../../assets/lang/events/cs.json"),
        Lang::Sk => include_str!("../../assets/lang/events/sk.json"),
        Lang::Pl => include_str!("../../assets/lang/events/pl.json"),
        Lang::Uk => include_str!("../../assets/lang/events/uk.json"),
        Lang::Ro => include_str!("../../assets/lang/events/ro.json"),
        Lang::Hr => include_str!("../../assets/lang/events/hr.json"),
        Lang::Sr | Lang::SrLatn => include_str!("../../assets/lang/events/sr.json"),
        Lang::Sl => include_str!("../../assets/lang/events/sl.json"),
    }
}

fn read(lang: Lang, json: &str) -> Texts {
    let json = if lang == Lang::SrLatn { i18n::latin(json) } else { json.to_string() };
    serde_json::from_str(&json).expect("the texts of the program can be read")
}

fn texts() -> &'static Texts {
    static TEXTS: [OnceLock<Texts>; Lang::ALL.len()] = [const { OnceLock::new() }; Lang::ALL.len()];
    let lang = i18n::lang();
    TEXTS[lang as usize].get_or_init(|| {
        // What a language does not have is said in English.
        let mut all = read(Lang::En, story_json(Lang::En));
        all.extend(read(lang, story_json(lang)));
        all
    })
}

/// Title and explanation of a world event, by its German title.
pub(super) fn world_event(title: &'static str, text: &'static str) -> (&'static str, &'static str) {
    static EVENTS: [OnceLock<Texts>; Lang::ALL.len()] = [const { OnceLock::new() }; Lang::ALL.len()];
    let lang = i18n::lang();
    if lang == Lang::De {
        return (title, text);
    }
    let of = |lang: Lang| -> Option<(&'static str, &'static str)> {
        let entry = EVENTS[lang as usize].get_or_init(|| read(lang, events_json(lang))).get(title)?;
        Some((entry.get(0)?.as_str()?, entry.get(1)?.as_str()?))
    };
    of(lang).or_else(|| of(Lang::En)).unwrap_or((title, text))
}

pub(super) fn has(key: &str) -> bool {
    texts().contains_key(key)
}

/// The sentence `key` with the values in its places {1}, {2} …
pub(super) fn say(key: &str, values: &[&str]) -> String {
    let Some(text) = texts().get(key).and_then(|t| t.as_str()) else { return String::new() };
    let mut out = String::with_capacity(text.len() + 32);
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        out.push_str(before);
        let Some((number, after)) = after.split_once('}') else { break };
        out.push_str(number.parse::<usize>().ok().and_then(|n| values.get(n.wrapping_sub(1))).unwrap_or(&""));
        rest = after;
    }
    out.push_str(rest);
    out
}

/// The sentence for a number of years: 0 and 1 can have their own (`key_0`, `key_1`).
pub(super) fn say_years(key: &str, years: i32) -> String {
    let own = format!("{key}_{years}");
    if (0..=1).contains(&years) && has(&own) {
        return say(&own, &[]);
    }
    let many = format!("{key}_n");
    say(if has(&many) { &many } else { key }, &[&years.to_string()])
}

/// "Marias", "Hans’", "de Maria", "d’Anna".
pub(super) fn genitive(name: &str) -> String {
    let lower = |c: Option<char>| c.and_then(|c| c.to_lowercase().next());
    let (first, last) = (lower(name.chars().next()), lower(name.chars().last()));
    let rules = texts().get("genitive").and_then(|r| r.as_array());
    for rule in rules.into_iter().flatten() {
        let fits = |key: &str, letter: Option<char>| rule.get(key).and_then(|l| l.as_str()).is_none_or(|letters| letter.is_some_and(|c| letters.contains(c)));
        if fits("start", first) && fits("end", last) {
            return rule.get("as").and_then(|a| a.as_str()).unwrap_or("{1}").replace("{1}", name);
        }
    }
    name.to_string()
}

/// "A, B und C".
pub(super) fn listing(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{}{}{last}", rest.join(", "), say("and", &[])),
    }
}

/// A kinship word: a role, or one of the special cases around it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Rel {
    Role(Role),
    HalfSibling,
    Fiance,
    Partner,
    /// Before the wedding or without a marriage: "Marias Vater" instead of "Schwiegervater".
    Pending(Role),
}

impl Rel {
    /// True if the role has an own wording for the time before the wedding.
    pub fn has_pending(role: Role) -> bool {
        Rel::Pending(role).key().is_some()
    }

    fn key(self) -> Option<&'static str> {
        Some(match self {
            Rel::HalfSibling => "half_sibling",
            Rel::Fiance => "fiance",
            Rel::Partner => "partner",
            Rel::Pending(role) => match role {
                Role::Inlaw => "inlaw_pending",
                Role::PartnerSibling => "partner_sibling_pending",
                Role::PartnerSiblingSpouse => "partner_sibling_spouse_pending",
                Role::PartnerCousinSpouse => "partner_cousin_spouse_pending",
                Role::Stepchild => "stepchild_pending",
                _ => return None,
            },
            Rel::Role(role) => match role {
                Role::Focus => "focus",
                Role::Parent => "parent",
                Role::Stepparent => "stepparent",
                Role::Grandparent => "grandparent",
                Role::Sibling => "sibling",
                Role::SiblingSpouse => "sibling_spouse",
                Role::Aunt => "aunt",
                Role::AuntSpouse => "aunt_spouse",
                Role::Cousin => "cousin",
                Role::Nephew => "nephew",
                Role::Spouse => "spouse",
                Role::Inlaw => "inlaw",
                Role::PartnerSibling => "partner_sibling",
                Role::PartnerSiblingSpouse => "partner_sibling_spouse",
                Role::PartnerCousinSpouse => "partner_cousin_spouse",
                Role::PartnerNephew => "partner_nephew",
                Role::PartnerCousinChild => "partner_cousin_child",
                Role::PartnerGrandparent => "partner_grandparent",
                Role::PartnerAunt => "partner_aunt",
                Role::PartnerCousin => "partner_cousin",
                Role::Stepchild => "stepchild",
                Role::Child => "child",
                Role::ChildSpouse => "child_spouse",
                Role::Grandchild => "grandchild",
                Role::GrandchildSpouse => "grandchild_spouse",
                Role::Greatgrandchild => "greatgrandchild",
            },
        })
    }

    /// The word for a person of this sex; `whose` is the name the word may refer to. The
    /// second value says whether the name was used ("Marias Opa").
    pub fn text(self, sex: Sex, whose: &str) -> (String, bool) {
        let word = self.key().map(|k| by_sex(&format!("rel.{k}"), sex)).unwrap_or_default();
        if word.contains("{1}") { (word.replace("{1}", &genitive(whose)), true) } else { (word.to_string(), false) }
    }
}

/// The entry of a list with a text for a man, a woman and a person of unknown sex.
fn by_sex(key: &str, sex: Sex) -> &'static str {
    let place = match sex {
        Sex::Male => 0,
        Sex::Female => 1,
        _ => 2,
    };
    texts().get(key).and_then(|w| w.get(place)).and_then(|w| w.as_str()).unwrap_or("")
}

/// "Mein" / "Meine" before a kinship word, or a pattern with {1} for the word; French has another word before a vowel.
pub(super) fn my(sex: Sex, word: &str) -> &'static str {
    let vowel = word.chars().next().and_then(|c| c.to_lowercase().next()).is_some_and(|c| "aeiouyàâäéèêëîïôöûüœæ".contains(c));
    let own = texts().get("my").and_then(|m| m.get(3)).and_then(|m| m.as_str()).filter(|_| vowel);
    own.unwrap_or_else(|| by_sex("my", sex))
}

/// "noch kein Jahr alt", "1 Jahr alt", "10 Jahre alt"; with "etwa" for an uncertain birth.
pub(super) fn age_phrase(age: i32, approx: bool) -> String {
    let phrase = say_years("age", age);
    if approx { say("approx", &[&phrase]) } else { phrase }
}

/// "Baby" for 0, else the number.
pub(super) fn age_short(age: i32) -> String {
    if age == 0 { say("baby", &[]) } else { age.to_string() }
}

/// "als Säugling", "mit 1 Jahr", "mit 67 Jahren".
pub(super) fn died_age(age: i32) -> String {
    say_years("died", age)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::set_lang_here;

    #[test]
    fn grammar() {
        assert_eq!(genitive("Maria"), "Marias");
        assert_eq!(genitive("Hans"), "Hans’");
        assert_eq!(genitive("Max"), "Max’");
        assert_eq!(genitive("Franz"), "Franz’");
        assert_eq!(listing(&[]), "");
        assert_eq!(listing(&["A".into()]), "A");
        assert_eq!(listing(&["A".into(), "B".into(), "C".into()]), "A, B und C");
        assert_eq!(Rel::Role(Role::Grandparent).text(Sex::Female, ""), ("Oma".to_string(), false));
        assert_eq!(Rel::Role(Role::PartnerGrandparent).text(Sex::Male, "Rosalia"), ("Rosalias Opa".to_string(), true));
        assert_eq!(Rel::Pending(Role::Inlaw).text(Sex::Female, "Hans"), ("Hans’ Mutter".to_string(), true));
        assert!(Rel::has_pending(Role::Stepchild) && !Rel::has_pending(Role::Child));
        assert_eq!(age_phrase(1, true), "etwa 1 Jahr alt");
        assert_eq!(died_age(0), "als Säugling");
        assert_eq!(world_event("Pest in Wien", "x"), ("Pest in Wien", "x"));
    }

    #[test]
    fn grammar_of_other_languages() {
        set_lang_here(Some(Lang::Fr));
        assert_eq!((genitive("Anna"), genitive("Karl")), ("d’Anna".to_string(), "de Karl".to_string()));
        assert_eq!((my(Sex::Female, "épouse"), my(Sex::Female, "mère")), ("Mon", "Ma"));
        set_lang_here(Some(Lang::En));
        assert_eq!(listing(&["A".into(), "B".into()]), "A and B");
        assert_eq!(world_event("Pest in Wien", "x").0, "Plague in Vienna");
        set_lang_here(None);
    }

    #[test]
    fn every_language_has_every_sentence() {
        let places = |v: &serde_json::Value| {
            let text = v.to_string();
            (1..=4).filter(|n| text.contains(&format!("{{{n}}}"))).collect::<Vec<_>>()
        };
        let base = read(Lang::De, story_json(Lang::De));
        let events: Vec<&str> = super::super::events::EVENTS.iter().map(|e| e.1).collect();
        let mut wrong = Vec::new();
        for lang in Lang::ALL {
            let own = read(lang, story_json(lang));
            for (key, german) in &base {
                match own.get(key) {
                    None => wrong.push(format!("{} story: {key} is missing", lang.code())),
                    Some(text) if key.starts_with("rel.") && text.as_array().map(Vec::len) != Some(3) => wrong.push(format!("{} story: {key} needs three words", lang.code())),
                    Some(text) if key != "genitive" && key != "my" && places(text) != places(german) => wrong.push(format!("{} story: {key} has other places", lang.code())),
                    _ => {}
                }
            }
            let own = read(lang, events_json(lang));
            if lang != Lang::De && lang != Lang::SrLatn {
                wrong.extend(events.iter().filter(|e| own.get(**e).and_then(|v| v.as_array()).is_none_or(|v| v.len() != 2 || v.iter().any(|t| t.as_str().is_none_or(str::is_empty)))).map(|e| format!("{} events: {e}", lang.code())));
            }
        }
        assert!(wrong.is_empty(), "{} texts:\n{}", wrong.len(), wrong.iter().take(60).cloned().collect::<Vec<_>>().join("\n"));
    }
}
