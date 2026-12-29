//! What is told: the events of the family and of the world during the last years, the
//! first-person account, the summary line and the groups of the table.

use std::collections::{HashMap, HashSet};

use super::data::{self, DAYS_PER_YEAR, Dt};
use super::events::EVENTS;
use super::people::{Ctx, DIVORCED, Kind, MARRIED, Marital, MaritalKind, POSTMORTEM, RECENT_YEARS, Sit};
use super::texts::{self, age_phrase, age_short, died_age, genitive, listing};
use super::{Category, Piece, Region, Role, Section, State};
use crate::model::Sex;

// Marks inside a text: a part that refers to a person, a part in bold.
const LINK: char = '\u{E000}';
const LINK_TEXT: char = '\u{E001}';
const LINK_END: char = '\u{E002}';
const BOLD: char = '\u{E003}';
const BOLD_END: char = '\u{E004}';

fn link(xref: &str, text: &str) -> String {
    format!("{LINK}{xref}{LINK_TEXT}{text}{LINK_END}")
}

fn bold(text: &str) -> String {
    format!("{BOLD}{text}{BOLD_END}")
}

/// The text in pieces: plain parts, parts that refer to a person, parts in bold.
pub(super) fn pieces(text: &str) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut current = String::new();
    let (mut xref, mut is_bold): (Option<String>, bool) = (None, false);
    let mut reading_xref = false;
    let mut pending = String::new();
    let mut flush = |current: &mut String, xref: &Option<String>, is_bold: bool| {
        if !current.is_empty() {
            out.push(Piece { text: std::mem::take(current), xref: xref.clone(), bold: is_bold });
        }
    };
    for c in text.chars() {
        match c {
            LINK => {
                flush(&mut current, &xref, is_bold);
                reading_xref = true;
                pending.clear();
            }
            LINK_TEXT => {
                reading_xref = false;
                xref = Some(std::mem::take(&mut pending));
            }
            LINK_END => {
                flush(&mut current, &xref, is_bold);
                xref = None;
            }
            BOLD => {
                flush(&mut current, &xref, is_bold);
                is_bold = true;
            }
            BOLD_END => {
                flush(&mut current, &xref, is_bold);
                is_bold = false;
            }
            c if reading_xref => pending.push(c),
            c => current.push(c),
        }
    }
    flush(&mut current, &xref, is_bold);
    out
}

/// The text without its marks.
pub(super) fn plain(text: &str) -> String {
    pieces(text).into_iter().map(|p| p.text).collect()
}

/// "Opa Karl", "Cousine Lea"; the starting person by the given name only.
pub(super) fn who(node: &Sit) -> String {
    if node.role == Role::Focus { link(&node.id, &node.given) } else { link(&node.id, &format!("{} {}", node.rel, node.given)) }
}

/// "Opa Karl (72)".
pub(super) fn with_age(node: &Sit) -> String {
    match node.age {
        Some(age) => format!("{} ({})", who(node), age_short(age)),
        None => who(node),
    }
}

/// "Maria (34)" for partners.
fn label(node: &Sit) -> String {
    match node.age {
        Some(age) if node.state == State::Alive => format!("{} ({})", link(&node.id, &node.given), age_short(age)),
        _ => link(&node.id, &node.given),
    }
}

/// "Mein Opa Karl"; "Marias Opa Karl" needs no "Mein".
fn mine(node: &Sit) -> String {
    if node.possessive { who(node) } else { format!("{} {}", texts::my(node.sex), who(node)) }
}

/// One entry of the timeline.
#[derive(Clone, Debug)]
pub(super) struct Ev {
    pub jd: i32,
    pub year: i32,
    pub date: String,
    pub category: Category,
    pub regions: Vec<Region>,
    pub weight: u8,
    pub title: String,
    pub text: String,
    /// The sentence of the narrative (family events).
    story: String,
    /// The age of the starting person ("mit 8", "2 Jahre vor der Geburt").
    pub age: String,
    /// The same in the first person ("ich war 8").
    when: String,
    pub later: bool,
    pub xref: Option<String>,
}

impl Ctx<'_> {
    fn in_window(&self, date: &Dt) -> bool {
        date.year >= self.target_year - self.window && date.year <= self.target_year
    }

    /// The age of the starting person at an event (for the timeline).
    fn focus_age(&self, date: &Dt, birth: Option<&Dt>) -> String {
        let Some(birth) = birth else { return String::new() };
        if date.max < birth.min {
            return match birth.year - date.year {
                1 => "1 Jahr vor der Geburt".to_string(),
                years if years > 0 => format!("{years} Jahre vor der Geburt"),
                _ => "vor der Geburt".to_string(),
            };
        }
        format!("mit {}", data::age_years(birth, date))
    }

    /// The age of the starting person in the first person ("ich war 8").
    fn i_was(&self, jd: i32) -> String {
        let Some(birth_jd) = self.focus_birth_jd else { return String::new() };
        if jd < birth_jd {
            return "vor meiner Geburt".to_string();
        }
        match ((jd - birth_jd) as f64 / DAYS_PER_YEAR).floor() as i32 {
            0 => "mein erstes Lebensjahr".to_string(),
            years => format!("ich war {years}"),
        }
    }

    fn family_event(&self, date: &Dt, title: String, text: String, story: String, birth: Option<&Dt>, xref: &str) -> Ev {
        Ev {
            jd: date.min,
            year: date.year,
            date: date.text.clone(),
            category: Category::Family,
            regions: Vec::new(),
            weight: 1,
            title: plain(&title),
            text,
            story,
            age: self.focus_age(date, birth),
            when: self.i_was(date.min),
            later: date.min > self.target_jd,
            xref: Some(xref.to_string()),
        }
    }

    /// The family events of everybody who was looked at and the world events, newest first.
    pub fn timeline(&self, focus: &Sit, birth: Option<&Dt>) -> Vec<Ev> {
        let tree = self.tree;
        let from = self.target_year - self.window;
        let mut events = Vec::new();
        let mut families: HashSet<String> = HashSet::new();
        let people: Vec<&Sit> = std::iter::once(focus).chain(self.candidates.iter()).collect();
        let by_id: HashMap<&str, &Sit> = people.iter().map(|p| (p.id.as_str(), *p)).collect();
        let place = |full: String| if full.is_empty() { String::new() } else { format!("in {}", data::short_place(&full)) };

        for node in &people {
            // Who marries into the family later is not part of it yet.
            if !node.joined {
                continue;
            }
            let person = node.id.as_str();
            let me = node.role == Role::Focus;
            let name = who(node);
            // The family of a partner: only from getting to know each other.
            let since = if node.via.is_some() { node.known_jd } else { None };
            let ok = |date: &Dt| self.in_window(date) && since.is_none_or(|s| date.min >= s);

            if let Some(date) = data::birth(tree, person).filter(|d| ok(d)) {
                let story = if me { "Ich kam zur Welt.".to_string() } else { format!("{name} kam zur Welt.") };
                events.push(self.family_event(&date, format!("* Geburt von {name}"), place(data::birth_place(tree, person)), story, birth, person));
            }

            if let Some(date) = data::death(tree, person).filter(|d| ok(d)) {
                let at = data::birth_or_estimate(tree, person).map(|born| data::age_years(&born, &date));
                let (title, story) = match at {
                    Some(0) => (format!("† Tod von {name} als Säugling"), format!("{name} starb {}.", died_age(0))),
                    Some(1) => (format!("† Tod von {name} mit 1 Jahr"), format!("{name} starb {}.", died_age(1))),
                    Some(at) => (format!("† Tod von {name} mit {at} Jahren"), format!("{name} starb {}.", died_age(at))),
                    None => (format!("† Tod von {name}"), format!("{name} starb.")),
                };
                events.push(self.family_event(&date, title, place(data::death_place(tree, person)), story, birth, person));
            }

            if node.kind == Kind::Blood || node.via.is_some() {
                for fam in data::spouse_families(tree, person) {
                    if !families.insert(fam.clone()) {
                        continue;
                    }
                    let spouse = data::spouse(tree, &fam, person);
                    let given = spouse.as_deref().map(|s| link(s, &data::given_name(tree, s))).unwrap_or_else(|| crate::model::UNKNOWN_NAME.to_string());
                    let partner = match spouse.as_deref().and_then(|s| by_id.get(s)) {
                        Some(other) => who(other),
                        None => given.clone(),
                    };
                    let Some(record) = tree.node(&fam) else { continue };
                    for fact in data::facts(record, &["MARR", "DIV"]) {
                        let Some(date) = fact.date.as_ref().filter(|d| ok(d)) else { continue };
                        let (title, story) = if fact.tag() == "MARR" {
                            (format!("{MARRIED} Hochzeit von {name} und {partner}"), if me { format!("Ich heiratete {given}.") } else { format!("{name} und {partner} heirateten.") })
                        } else {
                            (format!("{DIVORCED} Scheidung von {name} und {partner}"), if me { format!("Ich ließ mich von {given} scheiden.") } else { format!("{name} und {partner} ließen sich scheiden.") })
                        };
                        events.push(self.family_event(date, title, place(fact.place()), story, birth, &fam));
                    }
                }
            }

            // The own life events of the starting person (baptism, residences, education, occupation …).
            if me {
                let Some(record) = tree.node(person) else { continue };
                for fact in data::facts(record, &[]) {
                    let tag = fact.tag();
                    if matches!(tag, "BIRT" | "DEAT" | "MARR" | "DIV") || data::IGNORE.contains(&tag) || POSTMORTEM.contains(&tag) {
                        continue;
                    }
                    let Some(date) = fact.date.as_ref().filter(|d| self.in_window(d)) else { continue };
                    let value = fact.value().trim().to_string();
                    let mut title = fact.label();
                    if !value.is_empty() && value != "Y" && !value.starts_with('@') && value.chars().count() <= 120 {
                        title.push_str(&format!(": {value}"));
                    }
                    let place = place(fact.place());
                    let story = if place.is_empty() { format!("{title}.") } else { format!("{title} {place}.") };
                    events.push(self.family_event(date, title, place, story, birth, person));
                }
            }
        }

        for (when, title, text, category, regions, weight) in EVENTS {
            let mut parts = when.split('-').map(|p| p.parse::<u32>().unwrap_or(0));
            let year = parts.next().unwrap_or(0) as i32;
            if year < from || year > self.target_year {
                continue;
            }
            let (month, day) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
            let gedcom = match (month, day) {
                (0, _) => year.to_string(),
                (m, 0) => crate::date::gedcom_day(year, m, 1).split_once(' ').map(|(_, rest)| rest.to_string()).unwrap_or_default(),
                (m, d) => crate::date::gedcom_day(year, m, d),
            };
            let Some(date) = Dt::parse(&gedcom) else { continue };
            events.push(Ev {
                jd: date.min,
                year,
                date: date.text.clone(),
                category: Category::from_key(category).unwrap_or(Category::Politics),
                regions: regions.split(',').filter_map(Region::from_key).collect(),
                weight: *weight,
                title: title.to_string(),
                text: text.to_string(),
                story: String::new(),
                age: self.focus_age(&date, birth),
                when: self.i_was(date.min),
                later: date.min > self.target_jd,
                xref: None,
            });
        }

        // Newest first; on the same day the family before the world.
        events.sort_by_key(|e| (std::cmp::Reverse(e.jd), e.category != Category::Family));
        events
    }

    fn died_sentence(&self, node: &Sit) -> String {
        let Some(year) = node.death_year else { return format!("{} ist gestorben, wann ist nicht bekannt.", mine(node)) };
        let when = match (self.focus_birth_jd, node.death_jd) {
            (Some(birth_jd), Some(death_jd)) if death_jd < birth_jd => ", noch vor meiner Geburt".to_string(),
            (Some(birth_jd), Some(death_jd)) => match ((death_jd - birth_jd) as f64 / DAYS_PER_YEAR).floor() as i32 {
                0 => ", in meinem ersten Lebensjahr".to_string(),
                years => format!(", als ich {years} war"),
            },
            _ => String::new(),
        };
        format!("{} ist {year} {} gestorben{when}.", mine(node), died_age(node.death_age.unwrap_or(0)))
    }

    fn person_sentence(&self, node: &Sit, occupation: bool) -> String {
        match node.state {
            State::Alive => {
                let phrase = age_phrase(node.age.unwrap_or(0), node.approx);
                match &node.occupation {
                    Some(job) if occupation => format!("{} ist {phrase} und von Beruf {}.", mine(node), job.value),
                    _ => format!("{} ist {phrase}.", mine(node)),
                }
            }
            State::Dead => self.died_sentence(node),
            State::Unknown => format!("Von {} sind keine Lebensdaten bekannt.", who(node)),
            State::Unborn => String::new(),
        }
    }

    fn marital_sentence(&self, info: Option<&Marital>, index: &HashMap<&str, &Sit>) -> String {
        let Some(info) = info else { return String::new() };
        if info.kind == MaritalKind::Single {
            return "Ich bin ledig.".to_string();
        }
        let name = match info.spouse.as_deref() {
            Some(spouse) => match index.get(spouse) {
                Some(node) => label(node),
                None => link(spouse, &data::given_name(self.tree, spouse)),
            },
            None => crate::model::UNKNOWN_NAME.to_string(),
        };
        let year = info.year;
        match info.kind {
            MaritalKind::Married => format!("Seit {year} bin ich mit {name} verheiratet."),
            MaritalKind::Partner => format!("Spätestens seit {year} lebe ich mit {name} zusammen."),
            MaritalKind::Divorced => format!("Von {name} bin ich seit {year} geschieden."),
            MaritalKind::Widowed => format!("Ich bin verwitwet: {name} ist {year} gestorben."),
            MaritalKind::Engaged if year == self.target_year => format!("Ich bin mit {name} verlobt, noch in diesem Jahr wollen wir heiraten."),
            MaritalKind::Engaged => format!("Ich bin mit {name} verlobt, {year} wollen wir heiraten."),
            MaritalKind::Together => format!("Ich bin mit {name} zusammen."),
            MaritalKind::Single => String::new(),
        }
    }

    /// The account in the first person, as a basis for telling the story of this time.
    pub fn narrative(&self, focus: &Sit, people: &[Sit], events: &[Ev]) -> Vec<Section> {
        let year = self.target_year;
        if focus.state == State::Unborn {
            let born = focus.birth_year.map(|y| y.to_string()).unwrap_or_else(|| "später".to_string());
            return vec![section("Ich", vec![format!("Wir schreiben das Jahr {year}. Ich bin noch nicht geboren – ich komme erst {born} zur Welt.")], Vec::new())];
        }
        if focus.state == State::Dead {
            let died = focus.death_year.map(|y| y.to_string()).unwrap_or_else(|| "?".to_string());
            return vec![section("Ich", vec![format!("Wir schreiben das Jahr {year}. Ich lebe nicht mehr, ich bin {died} gestorben.")], Vec::new())];
        }

        let by = |role: Role| -> Vec<&Sit> { people.iter().filter(|p| p.role == role).collect() };
        // The known relatives of a role with their state (also those who are not shown).
        let known = |role: Role| -> Vec<State> { self.candidates.iter().filter(|c| c.role == role).map(|c| c.state).collect() };
        let index: HashMap<&str, &Sit> = people.iter().map(|p| (p.id.as_str(), p)).collect();
        let ages = |list: &[&Sit]| -> Vec<i32> { list.iter().filter_map(|p| p.age).collect() };
        let with_ages = |list: &[&Sit]| -> String { listing(&list.iter().map(|p| with_age(p)).collect::<Vec<_>>()) };
        let detail = |p: &Sit| format!("{}: {}.", link(&p.id, &p.given), p.facts().join(", "));
        let mut sections = Vec::new();

        // Me
        let mut me = Vec::new();
        let given = link(&focus.id, &focus.given);
        me.push(match focus.age {
            Some(age) => format!("Wir schreiben das Jahr {year}. Ich bin {given} und {}.", age_phrase(age, focus.approx)),
            None => format!("Wir schreiben das Jahr {year}. Ich bin {given}."),
        });
        if let Some(place) = &focus.place {
            me.push(match place.tag.as_str() {
                "RESI" => format!("Ich wohne in {}.", place.place),
                "BIRT" | "CHR" | "BAPM" => format!("Geboren bin ich in {}.", place.place),
                _ => format!("Der letzte bekannte Ort in meinem Leben ist {} ({} {}).", place.place, place.label, place.year),
            });
        }
        if let Some(job) = &focus.occupation {
            me.push(format!("Von Beruf bin ich {}.", job.value));
        }
        me.push(self.marital_sentence(focus.marital.as_ref(), &index));
        if !focus.kids.alive.is_empty() {
            let list: Vec<String> = focus.kids.alive.iter().map(|(kid, age)| format!("{} ({})", link(kid, &data::given_name(self.tree, kid)), age_short(*age))).collect();
            let count = if list.len() == 1 { "ein Kind".to_string() } else { format!("{} Kinder", list.len()) };
            me.push(format!("Ich habe {count}: {}.", listing(&list)));
        }
        for child in by(Role::Child) {
            if child.state == State::Dead {
                me.push(self.died_sentence(child));
            }
        }
        sections.push(section("Ich", vec![join(&me)], Vec::new()));

        // Parents and siblings
        let mut parents = by(Role::Parent);
        parents.sort_by_key(|p| p.side);
        let mut parent_text: Vec<String> = parents.iter().map(|p| self.person_sentence(p, true)).collect();
        let mut couple_done = false;
        for parent in &parents {
            let Some(marital) = parent.marital.as_ref().filter(|_| parent.state == State::Alive) else { continue };
            let Some(spouse) = marital.spouse.as_deref() else { continue };
            if parents.iter().any(|p| p.id == spouse) {
                if couple_done {
                    continue;
                }
                couple_done = true;
                match marital.kind {
                    MaritalKind::Married => parent_text.push(format!("Meine Eltern sind seit {} verheiratet.", marital.year)),
                    MaritalKind::Divorced => parent_text.push(format!("Meine Eltern sind seit {} geschieden.", marital.year)),
                    _ => {}
                }
            } else if matches!(marital.kind, MaritalKind::Married | MaritalKind::Partner) {
                if let Some(step) = index.get(spouse) {
                    let whose = if parent.side == Some(1) { "Meine Mutter" } else { "Mein Vater" };
                    parent_text.push(format!("{whose} ist mit {} verheiratet.", label(step)));
                }
            }
        }

        let mut sibling_text = Vec::new();
        let siblings = by(Role::Sibling);
        let living = alive(siblings.clone());
        if living.len() == 1 {
            sibling_text.push(self.person_sentence(living[0], false));
        } else if !living.is_empty() {
            sibling_text.push(format!("Meine Geschwister: {}.", with_ages(&living)));
        } else if known(Role::Sibling).is_empty() && !parents.is_empty() {
            sibling_text.push("Geschwister habe ich keine.".to_string());
        }
        for sibling in &living {
            if sibling.age.unwrap_or(0) >= 16 && !sibling.facts().is_empty() {
                sibling_text.push(detail(sibling));
            }
        }
        for sibling in &siblings {
            if sibling.state == State::Dead {
                sibling_text.push(self.died_sentence(sibling));
            }
        }
        sections.push(section("Eltern und Geschwister", vec![join(&parent_text), join(&sibling_text)], Vec::new()));

        // Grandparents and further relatives
        let mut relatives = Vec::new();
        let mut grandparents = by(Role::Grandparent);
        grandparents.sort_by_key(|p| p.side);
        let living = alive(grandparents.clone());
        let known_grandparents = known(Role::Grandparent);
        if living.len() == 1 {
            relatives.push(format!("Von meinen Großeltern lebt noch {}.", with_ages(&living)));
        } else if !living.is_empty() {
            relatives.push(format!("Von meinen Großeltern leben noch {}.", with_ages(&living)));
        } else if !known_grandparents.is_empty() && known_grandparents.iter().all(|s| *s == State::Dead) {
            relatives.push("Meine Großeltern leben nicht mehr.".to_string());
        }
        for grandparent in &grandparents {
            if grandparent.state == State::Dead {
                relatives.push(self.died_sentence(grandparent));
            }
        }
        for side in [0u8, 1] {
            let on_side = |role: Role| -> Vec<&Sit> { by(role).into_iter().filter(|p| p.side == Some(side)).collect() };
            let aunts = alive(on_side(Role::Aunt));
            let cousins = alive(on_side(Role::Cousin));
            let mut parts = Vec::new();
            if !aunts.is_empty() {
                parts.push(with_ages(&aunts));
            }
            if !cousins.is_empty() {
                let text = if cousins.len() <= 3 {
                    with_ages(&cousins)
                } else {
                    let ages = ages(&cousins);
                    format!("{} Cousins und Cousinen zwischen {} und {} Jahren", cousins.len(), ages.iter().min().unwrap_or(&0), ages.iter().max().unwrap_or(&0))
                };
                parts.push(if aunts.is_empty() { text } else { format!("dazu {text}") });
            }
            if !parts.is_empty() {
                let whose = if side == 0 { "Auf der Seite meines Vaters" } else { "Auf der Seite meiner Mutter" };
                relatives.push(format!("{whose}: {}.", parts.join(", ")));
            }
            for person in on_side(Role::Aunt).into_iter().chain(on_side(Role::Cousin)) {
                if person.state == State::Dead {
                    relatives.push(self.died_sentence(person));
                }
            }
        }
        let nephews = alive(by(Role::Nephew));
        if !nephews.is_empty() {
            relatives.push(if nephews.len() <= 3 {
                format!("Meine Neffen und Nichten: {}.", with_ages(&nephews))
            } else {
                let ages = ages(&nephews);
                format!("Ich habe {} Neffen und Nichten zwischen {} und {} Jahren.", nephews.len(), ages.iter().min().unwrap_or(&0), ages.iter().max().unwrap_or(&0))
            });
        }
        if !relatives.is_empty() {
            sections.push(section("Großeltern und weitere Verwandte", vec![join(&relatives)], Vec::new()));
        }

        // The families of the partners
        for partner in by(Role::Spouse) {
            let members: Vec<&Sit> = people.iter().filter(|p| p.via.as_deref() == Some(partner.id.as_str())).collect();
            if members.is_empty() {
                continue;
            }
            let of = |role: Role| -> Vec<&Sit> { alive(members.iter().copied().filter(|m| m.role == role).collect()) };
            let whose = genitive(&partner.given);
            let mut lines = Vec::new();
            // Siblings and cousins with their partners ("Alexander (43) mit Christina (43)").
            let groups: [(Role, Option<Role>, &str); 8] = [
                (Role::Inlaw, None, "{} Eltern: {}."),
                (Role::PartnerSibling, Some(Role::PartnerSiblingSpouse), "{} Geschwister: {}."),
                (Role::PartnerNephew, None, "{} Neffen und Nichten: {}."),
                (Role::PartnerGrandparent, None, "{} Großeltern: {}."),
                (Role::PartnerAunt, None, "{} Onkel und Tanten: {}."),
                (Role::PartnerCousin, Some(Role::PartnerCousinSpouse), "{} Cousins und Cousinen: {}."),
                (Role::PartnerCousinChild, None, "Kinder von {} Cousins und Cousinen: {}."),
                (Role::Stepchild, None, "{} Kinder aus einer anderen Beziehung: {}."),
            ];
            for (role, partners, pattern) in groups {
                let living = of(role);
                if living.is_empty() {
                    continue;
                }
                let list = match partners {
                    Some(partner_role) => names_with_partners(&living, &of(partner_role)),
                    None => names(&living),
                };
                // The original also writes "Eltern" above a single parent.
                let pattern = match (role, living.as_slice()) {
                    (Role::Inlaw, [only]) if only.sex == Sex::Female => "{} Mutter: {}.",
                    (Role::Inlaw, [only]) if only.sex == Sex::Male => "{} Vater: {}.",
                    _ => pattern,
                };
                lines.push(pattern.replacen("{}", &whose, 1).replacen("{}", &list, 1));
            }
            for member in &members {
                if member.state == State::Dead {
                    lines.push(self.died_sentence(member));
                }
            }
            if !lines.is_empty() {
                sections.push(section(&format!("Die Familie von {}", partner.given), vec![join(&lines)], Vec::new()));
            }
        }

        // Children and grandchildren
        let mut descendants = Vec::new();
        for child in alive(by(Role::Child)) {
            if child.age.unwrap_or(0) >= 16 && !child.facts().is_empty() {
                descendants.push(detail(child));
            }
        }
        let grandchildren = alive(by(Role::Grandchild));
        if !grandchildren.is_empty() {
            descendants.push(if grandchildren.len() <= 3 {
                format!("Meine Enkelkinder: {}.", with_ages(&grandchildren))
            } else {
                let ages = ages(&grandchildren);
                format!("Ich habe {} Enkelkinder zwischen {} und {} Jahren.", grandchildren.len(), ages.iter().min().unwrap_or(&0), ages.iter().max().unwrap_or(&0))
            });
        }
        let great = alive(by(Role::Greatgrandchild));
        if !great.is_empty() {
            descendants.push(format!("Meine Urenkel: {}.", with_ages(&great)));
        }
        for person in by(Role::Grandchild).into_iter().chain(by(Role::Greatgrandchild)) {
            if person.state == State::Dead {
                descendants.push(self.died_sentence(person));
            }
        }
        if !descendants.is_empty() {
            sections.push(section("Kinder und Enkel", vec![join(&descendants)], Vec::new()));
        }

        // What happened in the family and in the world up to the point in time, oldest first.
        let (mut family, mut world) = (Vec::new(), Vec::new());
        for event in events.iter().rev().filter(|e| !e.later) {
            let prefix = format!("{}{}: ", bold(&event.year.to_string()), if event.when.is_empty() { String::new() } else { format!(" ({})", event.when) });
            if event.category == Category::Family {
                family.push(format!("{prefix}{}", event.story));
            } else if event.weight == 1 || event.year >= year - 3 {
                world.push(format!("{prefix}{} – {}", event.title, event.text));
            }
        }
        let last = |list: Vec<String>| -> Vec<String> { list[list.len().saturating_sub(12)..].to_vec() };
        let nothing = if family.is_empty() { vec!["In diesen Jahren ist in der Familie nichts verzeichnet.".to_string()] } else { Vec::new() };
        sections.push(section(&format!("Was in den letzten {} Jahren in der Familie geschah", self.window), nothing, last(family)));
        if !world.is_empty() {
            sections.push(section(&format!("Was in den letzten {} Jahren in der Welt geschah", self.window), Vec::new(), last(world)));
        }
        sections
    }

    /// "Lebende Verwandte: 12 · älteste Person: Opa Johann (85) · …".
    pub fn summary(&self, people: &[Sit]) -> String {
        let mut alive = 0;
        let (mut oldest, mut youngest): (Option<&Sit>, Option<&Sit>) = (None, None);
        let mut recent = Vec::new();
        for person in people.iter().filter(|p| p.role != Role::Focus) {
            if person.state == State::Alive {
                alive += 1;
                if let (Kind::Blood, Some(age)) = (person.kind, person.age) {
                    if oldest.and_then(|o| o.age).is_none_or(|a| age > a) {
                        oldest = Some(person);
                    }
                    if youngest.and_then(|y| y.age).is_none_or(|a| age < a) {
                        youngest = Some(person);
                    }
                }
            } else if let (State::Dead, Some(death_jd), Some(year)) = (person.state, person.death_jd, person.death_year) {
                if (self.target_jd - death_jd) as f64 <= RECENT_YEARS as f64 * DAYS_PER_YEAR {
                    recent.push(format!("{} († {year})", plain(&who(person))));
                }
            }
        }
        let mut parts = vec![format!("Lebende Verwandte: {alive}")];
        if let Some(oldest) = oldest {
            parts.push(format!("älteste Person: {}", plain(&with_age(oldest))));
        }
        if let Some(youngest) = youngest.filter(|y| oldest.is_none_or(|o| o.id != y.id)) {
            parts.push(format!("jüngste Person: {}", plain(&with_age(youngest))));
        }
        if !recent.is_empty() {
            parts.push(format!("kürzlich verstorben: {}", recent.join(", ")));
        }
        parts.join(" · ")
    }
}

/// Those who are alive at the point in time.
fn alive(list: Vec<&Sit>) -> Vec<&Sit> {
    list.into_iter().filter(|p| p.state == State::Alive).collect()
}

/// The sentences of a paragraph, without the empty ones.
fn join(sentences: &[String]) -> String {
    sentences.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" ")
}

fn section(title: &str, paragraphs: Vec<String>, items: Vec<String>) -> Section {
    let texts = |list: Vec<String>| list.into_iter().filter(|p| !p.is_empty()).map(|p| super::Paragraph { pieces: pieces(&p) }).collect();
    Section { title: title.to_string(), paragraphs: texts(paragraphs), items: texts(items) }
}

/// "Karl (60) und Anna (58)"; many persons as a number with the range of their ages.
fn names(people: &[&Sit]) -> String {
    if people.len() <= 4 {
        return listing(&people.iter().map(|p| label(p)).collect::<Vec<_>>());
    }
    let ages: Vec<i32> = people.iter().filter_map(|p| p.age).collect();
    match (ages.iter().min(), ages.iter().max()) {
        (Some(min), Some(max)) => format!("{}, zwischen {min} und {max} Jahre alt", people.len()),
        _ => people.len().to_string(),
    }
}

/// "Alexander (43) mit Christina (43); Angelika (41)"; many persons like `names`.
fn names_with_partners(people: &[&Sit], partners: &[&Sit]) -> String {
    if people.len() > 4 {
        return names(people);
    }
    let mut any = false;
    let mut items = Vec::new();
    for person in people {
        let own: Vec<String> = partners.iter().filter(|p| p.named_after.as_deref() == Some(person.id.as_str())).map(|p| label(p)).collect();
        let mut item = label(person);
        if !own.is_empty() {
            any = true;
            item.push_str(&format!(" mit {}", listing(&own)));
        }
        items.push(item);
    }
    if any { items.join("; ") } else { listing(&items) }
}

/// The persons for the table: own relatives by ring (the middle and the inner ring
/// together), then the family of each partner. Returns (title, persons).
pub(super) fn table_groups(people: &[Sit]) -> Vec<(String, Vec<Sit>)> {
    let mut sorted: Vec<&Sit> = people.iter().collect();
    sorted.sort_by_key(|p| (p.role as usize, p.side.unwrap_or(0), p.birth_year.unwrap_or(9999)));
    let mut rings: [Vec<Sit>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut partners: Vec<(String, String, Vec<Sit>)> = Vec::new();
    for person in sorted {
        match &person.via {
            Some(via) => match partners.iter_mut().find(|(id, _, _)| id == via) {
                Some((_, _, rows)) => rows.push(person.clone()),
                None => partners.push((via.clone(), format!("Familie von {}", person.via_name), vec![person.clone()])),
            },
            None => rings[(person.ring.clamp(1, 3) - 1) as usize].push(person.clone()),
        }
    }
    let titles = ["Innerer Kreis", "Zweiter Kreis", "Äußerer Kreis"];
    let mut groups: Vec<(String, Vec<Sit>)> = rings.into_iter().enumerate().filter(|(_, rows)| !rows.is_empty()).map(|(i, rows)| (titles[i].to_string(), rows)).collect();
    groups.extend(partners.into_iter().map(|(_, title, rows)| (title, rows)));
    groups
}
