//! The German words of the Lebenswelt: short kinship words for diagram and narrative
//! (from `lang/texts/de.php` of the original module) and small grammar helpers.

use super::Role;
use crate::model::Sex;

/// "Marias", "Hans’".
pub(super) fn genitive(name: &str) -> String {
    let last = name.chars().last().and_then(|c| c.to_lowercase().next());
    if matches!(last, Some('s' | 'ß' | 'x' | 'z')) { format!("{name}’") } else { format!("{name}s") }
}

/// "A, B und C".
pub(super) fn listing(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} und {last}", rest.join(", ")),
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
        Rel::Pending(role).words().is_some()
    }

    /// The word for a man, a woman and a person of unknown sex. `%s` stands for the genitive
    /// of a name ("Marias").
    fn words(self) -> Option<[&'static str; 3]> {
        Some(match self {
            Rel::HalfSibling => ["Halbbruder", "Halbschwester", "Halbgeschwister"],
            Rel::Fiance => ["Verlobter", "Verlobte", "verlobt"],
            Rel::Partner => ["Partner", "Partnerin", "Partner"],
            Rel::Pending(role) => match role {
                Role::Inlaw => ["%s Vater", "%s Mutter", "%s Elternteil"],
                Role::PartnerSibling => ["%s Bruder", "%s Schwester", "%s Geschwister"],
                Role::PartnerSiblingSpouse | Role::PartnerCousinSpouse => ["%s Partner", "%s Partnerin", "%s Partner"],
                Role::Stepchild => ["%s Sohn", "%s Tochter", "%s Kind"],
                _ => return None,
            },
            Rel::Role(role) => match role {
                Role::Focus => ["ich", "ich", "ich"],
                Role::Parent => ["Vater", "Mutter", "Elternteil"],
                Role::Stepparent => ["Stiefvater", "Stiefmutter", "Stiefelternteil"],
                Role::Grandparent => ["Opa", "Oma", "Großelternteil"],
                Role::Sibling => ["Bruder", "Schwester", "Geschwister"],
                Role::SiblingSpouse => ["Schwager", "Schwägerin", "Schwager"],
                Role::Aunt | Role::AuntSpouse => ["Onkel", "Tante", "Onkel/Tante"],
                Role::Cousin => ["Cousin", "Cousine", "Cousin"],
                Role::Nephew => ["Neffe", "Nichte", "Neffe/Nichte"],
                Role::Spouse => ["Ehemann", "Ehefrau", "Partner"],
                Role::Inlaw => ["Schwiegervater", "Schwiegermutter", "Schwiegerelternteil"],
                Role::PartnerSibling => ["Schwager", "Schwägerin", "Schwager"],
                Role::PartnerSiblingSpouse | Role::PartnerCousinSpouse => ["%s Mann", "%s Frau", "%s Partner"],
                Role::PartnerNephew => ["%s Neffe", "%s Nichte", "%s Neffe/Nichte"],
                Role::PartnerCousinChild => ["%s Sohn", "%s Tochter", "%s Kind"],
                Role::PartnerGrandparent => ["%s Opa", "%s Oma", "%s Großelternteil"],
                Role::PartnerAunt => ["%s Onkel", "%s Tante", "%s Onkel/Tante"],
                Role::PartnerCousin => ["%s Cousin", "%s Cousine", "%s Cousin"],
                Role::Stepchild => ["Stiefsohn", "Stieftochter", "Stiefkind"],
                Role::Child => ["Sohn", "Tochter", "Kind"],
                Role::ChildSpouse => ["Schwiegersohn", "Schwiegertochter", "Schwiegerkind"],
                Role::Grandchild => ["Enkel", "Enkelin", "Enkelkind"],
                Role::GrandchildSpouse => ["Enkelschwiegersohn", "Enkelschwiegertochter", "angeheiratet"],
                Role::Greatgrandchild => ["Urenkel", "Urenkelin", "Urenkel"],
            },
        })
    }

    /// The word for a person of this sex; `whose` is the name the word may refer to. The
    /// second value says whether the name was used ("Marias Opa").
    pub fn text(self, sex: Sex, whose: &str) -> (String, bool) {
        let words = self.words().unwrap_or(["", "", ""]);
        let word = match sex {
            Sex::Male => words[0],
            Sex::Female => words[1],
            _ => words[2],
        };
        if word.contains("%s") { (word.replace("%s", &genitive(whose)), true) } else { (word.to_string(), false) }
    }
}

/// "Mein" / "Meine" before a kinship word.
pub(super) fn my(sex: Sex) -> &'static str {
    if sex == Sex::Female { "Meine" } else { "Mein" }
}

/// "noch kein Jahr alt", "1 Jahr alt", "10 Jahre alt"; with "etwa" for an uncertain birth.
pub(super) fn age_phrase(age: i32, approx: bool) -> String {
    let phrase = match age {
        0 => "noch kein Jahr alt".to_string(),
        1 => "1 Jahr alt".to_string(),
        n => format!("{n} Jahre alt"),
    };
    if approx { format!("etwa {phrase}") } else { phrase }
}

/// "Baby" for 0, else the number.
pub(super) fn age_short(age: i32) -> String {
    if age == 0 { "Baby".to_string() } else { age.to_string() }
}

/// "als Säugling", "mit 1 Jahr", "mit 67 Jahren".
pub(super) fn died_age(age: i32) -> String {
    match age {
        0 => "als Säugling".to_string(),
        1 => "mit 1 Jahr".to_string(),
        n => format!("mit {n} Jahren"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    }
}
