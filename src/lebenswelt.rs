//! "Lebenswelt": the family and the world as one person experiences them at a point in
//! time – the person in the middle, the relatives around, what happened in the family and
//! in the world during the last years, and a first-person account.
//!
//! For a person and a point in time (an age or a calendar year) the view shows the family
//! the way the person experiences it then: living, recently deceased and formative relatives
//! with their age and life situation. What the person cannot know yet (later births,
//! marriages, events) is left out.
//!
//! Ported from the webtrees module "subjektiv" of the same author (GPL-3.0-or-later): the
//! rules who belongs to the picture, the life situations, the timeline and the sentences of
//! the narrative come from its `module.php`, the layout of the diagram from `subjektiv.js`.

mod data;
mod diagram;
mod events;
mod people;
mod story;
#[cfg(test)]
mod tests;
mod texts;

use crate::i18n::{mark, t, tf, tn, tr};
use std::collections::HashMap;

use crate::chart::Scene;
use crate::model::{Sex, Tree};
use data::Dt;
use people::{Ctx, Kind, Sit, Unit};

/// The point in time: an age of the person (the birthday at that age) or a calendar year
/// (the middle of that year).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum When {
    Age(u32),
    Year(i32),
}

#[derive(Clone, Debug)]
pub struct Options {
    pub when: When,
    /// How many years back the events reach (see `WINDOWS`).
    pub window: u32,
    /// "Im Diagramm zeigen: Verstorbene". Switched off, the dead (except the person in the
    /// middle) become small dots in the diagram and are left out of the table.
    pub show_dead: bool,
    /// "Im Diagramm zeigen: Angeheiratete". Switched off, relatives by marriage become small
    /// dots in the diagram and are left out of the table.
    pub show_spouses: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { when: When::Age(DEFAULT_AGE), window: DEFAULT_WINDOW, show_dead: true, show_spouses: true }
    }
}

pub const DEFAULT_AGE: u32 = 10;
/// The highest age that can be chosen.
pub const MAX_AGE: u32 = 120;
/// The look-back periods the original offers ("letzte 10 Jahre").
pub const WINDOWS: [u32; 4] = [5, 10, 20, 30];
pub const DEFAULT_WINDOW: u32 = 10;

// The German texts of the page.
pub const LABEL_WHEN: &str = mark!("Zeitpunkt");
pub const LABEL_AGE: &str = mark!("Alter");
pub const LABEL_YEAR: &str = mark!("Kalenderjahr");
pub const LABEL_WINDOW: &str = mark!("Rückblick");
pub const LABEL_TOGGLES: &str = mark!("Im Diagramm zeigen");
pub const LABEL_SHOW_DEAD: &str = mark!("Verstorbene");
pub const LABEL_SHOW_SPOUSES: &str = mark!("Angeheiratete");
pub const LABEL_TIMELINE: &str = mark!("Familie und Zeitgeschehen");
pub const LABEL_TODAY: &str = mark!("Stichtag");
pub const LABEL_LATER: &str = mark!("später in diesem Jahr");
pub const LABEL_NO_EVENTS: &str = mark!("Keine Ereignisse in diesem Zeitraum.");
pub const LABEL_STORY: &str = mark!("Erzählung");
pub const LABEL_STORY_HINT: &str = mark!("In der Ich-Form, als Grundlage, um von dieser Zeit zu erzählen.");
pub const LABEL_TABLE: &str = mark!("Lebenssituation");
/// The headings of the table columns.
pub const TABLE_COLUMNS: [&str; 4] = [mark!("Verwandtschaft"), mark!("Name"), mark!("Alter"), mark!("Lebenssituation")];
pub const LABEL_FOCUS: &str = mark!("Ausgangsperson");
/// Below the diagram.
pub const HINT: &str = mark!("Für Details eine Person anklicken. Innen die engste Familie, außen entferntere Verwandte; links oben die Seite des Vaters, rechts oben die der Mutter, unten die eigene Familie.");
/// Below the page: who is shown.
pub const NOTE: &str = mark!("Gezeigt werden lebende Verwandte, in den letzten 10 Jahren Verstorbene und prägende Menschen (Eltern, Partner, Kinder, erlebte Großeltern). Partner erscheinen frühestens ein Jahr vor der Hochzeit (bzw. vor dem ersten gemeinsamen Kind), dann mit ihrer Familie. Wer erst später geboren wird oder einheiratet, fehlt bewusst – zu diesem Zeitpunkt ist das noch nicht bekannt.");

/// "letzte 10 Jahre" (the choices of the look-back period).
pub fn window_label(years: u32) -> String {
    tf!("letzte {years} Jahre")
}

/// "Aus der Sicht von Anna" (switching to another person at the same time).
pub fn view_from(given: &str) -> String {
    tf!("Aus der Sicht von {given}")
}

/// What a relative is to the person in the middle. The order is the order of the table.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Role {
    Focus,
    Parent,
    Stepparent,
    Sibling,
    SiblingSpouse,
    Spouse,
    Child,
    ChildSpouse,
    Grandparent,
    /// Uncle or aunt.
    Aunt,
    AuntSpouse,
    /// Nephew or niece.
    Nephew,
    Grandchild,
    GrandchildSpouse,
    Cousin,
    Greatgrandchild,
    /// Parent of a partner.
    Inlaw,
    PartnerSibling,
    PartnerSiblingSpouse,
    PartnerNephew,
    /// Child of a partner from another relationship.
    Stepchild,
    PartnerGrandparent,
    PartnerAunt,
    PartnerCousin,
    PartnerCousinSpouse,
    PartnerCousinChild,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Alive,
    Dead,
    /// Born after the point in time.
    Unborn,
    /// No birth date, not even an estimated one.
    Unknown,
}

/// One person of the picture with the life situation at the point in time.
#[derive(Clone, Debug)]
pub struct Person {
    pub xref: String,
    pub name: String,
    /// The name the person is called by in the diagram and the narrative.
    pub given: String,
    pub sex: Sex,
    pub role: Role,
    /// 0 = the middle, 1 = the inner ring, then outwards (kinship distance, as in the table).
    pub ring: u8,
    /// 0 = father's side, 1 = mother's side.
    pub side: Option<u8>,
    pub state: State,
    pub focus: bool,
    pub dead: bool,
    /// Related by marriage (dashed circle).
    pub by_marriage: bool,
    /// The partner of the middle person through whom this person belongs to the picture.
    pub via: Option<String>,
    /// Not shown itself: a small dot in the diagram on which shown relatives hang.
    pub ghost: bool,
    /// Drawn as a small dot and left out of the table because of the toggles.
    pub hidden: bool,
    /// Short kinship word ("Opa", "Rosalias Mutter"); "Ausgangsperson" for the middle.
    pub relation: String,
    /// The kinship in full if it says more than the short word, else empty.
    pub relation_long: String,
    pub age: Option<u32>,
    /// The age is uncertain (birth estimated or not known to the day).
    pub approx: bool,
    /// The text in the circle: the age ("30", "~81") or "†".
    pub mark: String,
    /// The line below name and kinship in the diagram ("† vor 3 J., mit 67"), often empty.
    pub sub: String,
    /// Column "Alter": "30 Jahre", "ca. 81 Jahre", "† 1862", "Lebensdaten unbekannt".
    pub age_text: String,
    /// "vor 3 Jahren mit 67 gestorben", "Sterbedatum unbekannt" …
    pub detail: String,
    /// "verheiratet mit Rosalia Nagy seit 1876".
    pub marital: String,
    /// "3 Kinder (2–9), 1 verstorben".
    pub children: String,
    /// "Beruf: Tischler".
    pub occupation: String,
    /// "in Wien, Österreich (Wohnort 1850)"; for the dead the place of death.
    pub place: String,
    /// What happens to the person in the chosen year.
    pub this_year: Vec<String>,
    /// The person is alive at the point in time, so the view can be switched to him or her.
    pub can_switch: bool,
}

impl Person {
    /// Column "Lebenssituation": the lines joined as in the original.
    pub fn situation(&self) -> String {
        let detail = if self.dead { "" } else { self.detail.as_str() };
        [detail, &self.marital, &self.children, &self.occupation, &self.place].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ")
    }

    /// One line about the person (the tooltip of the circle).
    pub fn tip(&self) -> String {
        let head = format!("{} {}", self.age_text, self.detail);
        [self.name.as_str(), self.relation_long_or_short(), head.trim()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" – ")
    }

    fn relation_long_or_short(&self) -> &str {
        if self.relation_long.is_empty() { &self.relation } else { &self.relation_long }
    }
}

/// A group of the table ("Innerer Kreis", "Familie von Rosalia").
#[derive(Clone, Debug)]
pub struct Group {
    pub title: String,
    pub rows: Vec<Person>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Category {
    Family,
    Politics,
    War,
    Science,
    Society,
    Disaster,
}

impl Category {
    pub const ALL: [Category; 6] = [Category::Family, Category::Politics, Category::War, Category::Science, Category::Society, Category::Disaster];

    pub fn label(self) -> &'static str {
        match self {
            Category::Family => t!("Familie"),
            Category::Politics => t!("Politik"),
            Category::War => t!("Krieg"),
            Category::Science => t!("Wissenschaft und Technik"),
            Category::Society => t!("Gesellschaft und Kultur"),
            Category::Disaster => t!("Katastrophen und Seuchen"),
        }
    }

    fn from_key(key: &str) -> Option<Category> {
        Some(match key {
            "familie" => Category::Family,
            "politik" => Category::Politics,
            "krieg" => Category::War,
            "wissen" => Category::Science,
            "gesellschaft" => Category::Society,
            "katastrophe" => Category::Disaster,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Region {
    World,
    Europe,
    Austria,
    Bohemia,
    Germany,
}

impl Region {
    pub const ALL: [Region; 5] = [Region::World, Region::Europe, Region::Austria, Region::Bohemia, Region::Germany];

    pub fn label(self) -> &'static str {
        match self {
            Region::World => t!("Welt"),
            Region::Europe => t!("Europa"),
            Region::Austria => t!("Österreich"),
            Region::Bohemia => t!("Böhmen und Mähren"),
            Region::Germany => t!("Deutschland"),
        }
    }

    fn from_key(key: &str) -> Option<Region> {
        Some(match key.trim() {
            "welt" => Region::World,
            "europa" => Region::Europe,
            "at" => Region::Austria,
            "cz" => Region::Bohemia,
            "de" => Region::Germany,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tense {
    /// Up to the point in time.
    Past,
    /// Later in the chosen year (shown pale, "später in diesem Jahr").
    Later,
}

/// One entry of the timeline.
#[derive(Clone, Debug)]
pub struct Event {
    /// "8. Oktober 1848", "September 2015", "1679".
    pub date: String,
    pub year: i32,
    /// The age of the middle person then: "mit 8", "2 Jahre vor der Geburt"; empty if unknown.
    pub age: String,
    pub title: String,
    /// Family events: the place ("in Wien, Österreich"); world events: the explanation.
    pub text: String,
    pub category: Category,
    /// Empty for family events (they are shown whatever regions are chosen).
    pub regions: Vec<Region>,
    /// 1 = epochal, 2 = important.
    pub weight: u8,
    pub tense: Tense,
    /// A family event (else a world event).
    pub family: bool,
    /// The person or family concerned (family events).
    pub xref: Option<String>,
}

impl Event {
    /// Is the event shown if only these categories and regions are chosen?
    pub fn shown(&self, categories: &[Category], regions: &[Region]) -> bool {
        (self.regions.is_empty() || self.regions.iter().any(|r| regions.contains(r))) && categories.contains(&self.category)
    }

    /// The line above the title: "3. Juni 1876 · Karl mit 25" or "… · später in diesem Jahr".
    pub fn date_line(&self, given: &str) -> String {
        match self.tense {
            Tense::Later => format!("{} · {}", self.date, tr(LABEL_LATER)),
            Tense::Past if !self.age.is_empty() => format!("{} · {given} {}", self.date, self.age),
            Tense::Past => self.date.clone(),
        }
    }
}

/// The events of the family and of the world, newest first.
#[derive(Clone, Debug, Default)]
pub struct Timeline {
    /// First and last year of the look-back period.
    pub from: i32,
    pub to: i32,
    pub events: Vec<Event>,
}

impl Timeline {
    /// Where the line "Stichtag: …" belongs: before the event with this index (the first
    /// one that is not later in the year).
    pub fn today_index(&self) -> usize {
        self.events.iter().position(|e| e.tense == Tense::Past).unwrap_or(self.events.len())
    }
}

/// A part of a text of the narrative.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub text: String,
    /// The person this part names.
    pub xref: Option<String>,
    pub bold: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Paragraph {
    pub pieces: Vec<Piece>,
}

impl Paragraph {
    pub fn text(&self) -> String {
        self.pieces.iter().map(|p| p.text.as_str()).collect()
    }
}

/// A section of the narrative: a heading, paragraphs and list items.
#[derive(Clone, Debug)]
pub struct Section {
    pub title: String,
    pub paragraphs: Vec<Paragraph>,
    pub items: Vec<Paragraph>,
}

/// A step to an earlier or later point in time.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// Years: -10, -1, 1, 10.
    pub delta: i32,
    /// "-10", "+1".
    pub label: String,
    /// False if the step would leave the ages that can be chosen.
    pub possible: bool,
    /// The point in time the step leads to.
    pub when: When,
}

/// Everything the view shows.
#[derive(Clone, Debug)]
pub struct View {
    /// "Karl Baumgartner mit 30 Jahren (1880)" or "Karl Baumgartner im Jahr 1880".
    pub title: String,
    pub root: String,
    /// The given name of the person in the middle.
    pub given: String,
    /// The point in time that is shown. A person without a birth date is always shown by year.
    pub when: When,
    pub year: i32,
    /// The age of the person in the middle, if a birth date is known or can be estimated.
    pub age: Option<u32>,
    /// "1880 · Karl 30 Jahre".
    pub now: String,
    pub steps: Vec<Step>,
    /// "Lebende Verwandte: 9 · älteste Person: … · kürzlich verstorben: …".
    pub summary: String,
    /// Set if the person is not alive at the point in time.
    pub notice: Option<String>,
    /// The circle diagram. The circle of every person carries the cross reference as link.
    pub scene: Scene,
    /// Everybody in the diagram, the middle first, then clockwise as in the circle.
    pub people: Vec<Person>,
    pub timeline: Timeline,
    pub narrative: Vec<Section>,
    /// The table of life situations (without the persons hidden by the toggles).
    pub table: Vec<Group>,
}

impl Default for View {
    fn default() -> Self {
        View {
            title: String::new(),
            root: String::new(),
            given: String::new(),
            when: When::Age(DEFAULT_AGE),
            year: 0,
            age: None,
            now: String::new(),
            steps: Vec::new(),
            summary: String::new(),
            notice: None,
            scene: Scene::default(),
            people: Vec::new(),
            timeline: Timeline::default(),
            narrative: Vec::new(),
            table: Vec::new(),
        }
    }
}

impl View {
    pub fn person(&self, xref: &str) -> Option<&Person> {
        self.people.iter().find(|p| p.xref == xref)
    }

    /// The page as plain text: title, narrative, table and timeline.
    pub fn text(&self) -> String {
        let mut out = vec![self.title.clone()];
        out.extend(self.notice.clone());
        out.push(self.summary.clone());
        let mut story = vec![tr(LABEL_STORY).to_string()];
        for section in &self.narrative {
            if section.paragraphs.is_empty() && section.items.is_empty() {
                continue;
            }
            story.push(format!("\n{}", section.title));
            story.extend(section.paragraphs.iter().map(Paragraph::text));
            story.extend(section.items.iter().map(|i| format!("- {}", i.text())));
        }
        out.push(story.join("\n"));
        let mut table = vec![tr(LABEL_TABLE).to_string()];
        for group in &self.table {
            table.push(format!("\n{}", group.title));
            for row in &group.rows {
                let age = if row.dead && !row.detail.is_empty() { format!("{} ({})", row.age_text, row.detail) } else { row.age_text.clone() };
                let mut cells = vec![row.relation.clone(), row.name.clone(), age, row.situation()];
                cells.extend(row.this_year.iter().cloned());
                table.push(format!("- {}", cells.into_iter().filter(|c| !c.is_empty()).collect::<Vec<_>>().join(" | ")));
            }
        }
        out.push(table.join("\n"));
        let mut epoch = vec![format!("{} {}–{}", tr(LABEL_TIMELINE), self.timeline.from, self.timeline.to)];
        if self.timeline.events.is_empty() {
            epoch.push(tr(LABEL_NO_EVENTS).to_string());
        }
        let today = self.timeline.today_index();
        for (i, event) in self.timeline.events.iter().enumerate() {
            if i == today {
                epoch.push(format!("- {}: {}", tr(LABEL_TODAY), self.now));
            }
            let text = if event.text.is_empty() { String::new() } else { format!(" – {}", event.text) };
            epoch.push(format!("- {}: {}{text}", event.date_line(&self.given), event.title));
        }
        if today == self.timeline.events.len() && today > 0 {
            epoch.push(format!("- {}: {}", tr(LABEL_TODAY), self.now));
        }
        out.push(epoch.join("\n"));
        out.join("\n\n")
    }
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let next = if month >= 12 { crate::date::gregorian_to_jd(year + 1, 1, 1) } else { crate::date::gregorian_to_jd(year, month + 1, 1) };
    (next - crate::date::gregorian_to_jd(year, month, 1)) as u32
}

/// The point in time as a date: the birthday at the chosen age, or the middle of the year.
fn target(when: When, birth: Option<&Dt>, this_year: i32) -> Result<(Dt, i32, bool), String> {
    let (year, month, day, by_age) = match (when, birth) {
        (When::Age(age), Some(birth)) => {
            let year = birth.year + age.min(MAX_AGE) as i32;
            let month = if birth.month > 0 { birth.month } else { 7 };
            let day = birth.day.max(1);
            // A birthday on a day the month does not have that year (29 February) is kept
            // on the day after.
            if day > days_in_month(year, month) { (if month == 12 { year + 1 } else { year }, month % 12 + 1, 1, true) } else { (year, month, day, true) }
        }
        // Without a birth date an age says nothing: the current year.
        (When::Age(_), None) => (this_year, 7, 1, false),
        (When::Year(year), _) => (year, 7, 1, false),
    };
    if !(1..=9999).contains(&year) {
        return Err(tf!("{year} ist kein Jahr, das gezeigt werden kann."));
    }
    let date = Dt::parse(&crate::date::gedcom_day(year, month, day)).ok_or_else(|| tf!("{year} ist kein Jahr, das gezeigt werden kann."))?;
    Ok((date, year, by_age))
}

fn years(n: i32) -> String {
    tn!(n, "1 Jahr", "{n} Jahre")
}

fn person(node: &Sit, hidden: bool) -> Person {
    let focus = node.role == Role::Focus;
    let long = if !focus && node.relation.to_lowercase() != node.rel.to_lowercase() { node.relation.clone() } else { String::new() };
    Person {
        xref: node.id.clone(),
        name: node.name.clone(),
        given: node.given.clone(),
        sex: node.sex,
        role: node.role,
        ring: node.ring,
        side: node.side,
        state: node.state,
        focus,
        dead: node.state == State::Dead,
        by_marriage: node.kind == Kind::Spouse,
        via: node.via.clone(),
        ghost: node.ghost,
        hidden,
        relation: if focus { node.relation.clone() } else { node.rel.clone() },
        relation_long: long,
        age: node.age.map(|a| a.max(0) as u32),
        approx: node.approx,
        mark: node.mark.clone(),
        sub: node.sub.clone(),
        age_text: node.headline.clone(),
        detail: node.detail.clone(),
        marital: node.marital_text.clone(),
        children: node.kids_text.clone(),
        occupation: node.occupation_text.clone(),
        place: node.place_text.clone(),
        this_year: node.this_year.clone(),
        can_switch: node.state == State::Alive && !focus,
    }
}

/// The units as the diagram needs them, with the marriage dates on the couple lines.
fn diagram_units(ctx: &Ctx, units: &[Unit], parent: &str) -> Vec<diagram::DUnit> {
    units
        .iter()
        .map(|unit| {
            let anchor = &unit.members[unit.anchor];
            diagram::DUnit {
                members: unit.members.iter().map(|m| m.id.clone()).collect(),
                anchor: unit.anchor,
                branch: unit.branch,
                children: diagram_units(ctx, &unit.children, &anchor.id),
                labels: unit.members.iter().enumerate().map(|(i, m)| if i == unit.anchor || m.ghost { String::new() } else { ctx.couple_label(&anchor.id, &m.id) }).collect(),
                edge_label: if anchor.ghost { String::new() } else { ctx.couple_label(parent, &anchor.id) },
                other_parent: ctx.other_parent(&anchor.id, parent),
            }
        })
        .collect()
}

/// Builds the view of the tree from the point of view of `root` at the chosen point in time.
pub fn build(tree: &Tree, root: &str, options: &Options) -> Result<View, String> {
    if tree.person(root).is_none() {
        return Err(tf!("Die Person „{root}“ gibt es in diesem Baum nicht."));
    }
    let (today_jd, (this_year, _, _)) = crate::date::today();
    let window = options.window.clamp(1, 500) as i32;
    let birth = data::birth_or_estimate(tree, root);
    let (date, year, by_age) = target(options.when, birth.as_ref(), this_year)?;
    let age = birth.as_ref().map(|b| data::age_years(b, &date));

    let mut ctx = Ctx::new(tree, date, year, birth.as_ref().map(Dt::mid), window, today_jd);
    let focus = ctx.focus(root);
    let raw = ctx.units(root);
    let units = ctx.prune(raw);

    // The order of the circle (clockwise), the starting person first.
    let mut everybody = vec![focus.clone()];
    people::flatten(&units, &mut everybody);
    let visible: Vec<Sit> = everybody.iter().filter(|p| !p.ghost).cloned().collect();

    let events = ctx.timeline(&focus, birth.as_ref());
    let narrative = ctx.narrative(&focus, &visible, &events);

    let name = focus.name.clone();
    let notice = match focus.state {
        State::Unborn => Some(tf!("{name} ist {year} noch nicht geboren.")),
        State::Dead => Some(match focus.death_year {
            Some(died) => tf!("{name} ist {died} gestorben."),
            None => tf!("{name} lebt {year} vermutlich nicht mehr."),
        }),
        _ => None,
    };
    let title = match age {
        Some(age) if by_age => tn!(age, "{name} mit 1 Jahr ({year})", "{name} mit {age} Jahren ({year})"),
        _ => tf!("{name} im Jahr {year}"),
    };
    // (The original also gives an age to somebody who is not alive at that time.)
    let living = !matches!(focus.state, State::Dead | State::Unborn);
    let now = match age {
        Some(age) if living => format!("{year} · {} {}", focus.given, years(age)),
        _ => year.to_string(),
    };
    let steps = [-10, -1, 1, 10]
        .into_iter()
        .map(|delta: i32| {
            let label = if delta > 0 { format!("+{delta}") } else { delta.to_string() };
            match age {
                Some(age) if by_age => {
                    let value = age + delta;
                    Step { delta, label, possible: (0..=MAX_AGE as i32).contains(&value), when: When::Age(value.clamp(0, MAX_AGE as i32) as u32) }
                }
                _ => Step { delta, label, possible: (1..=9999).contains(&(year + delta)), when: When::Year(year + delta) },
            }
        })
        .collect();

    // Hidden by the toggles: a small dot in the diagram, no row in the table.
    let hidden = |p: &Sit| p.role != Role::Focus && ((p.state == State::Dead && !options.show_dead) || (p.kind == Kind::Spouse && !options.show_spouses));
    let nodes: HashMap<String, diagram::NodeInfo> = everybody
        .iter()
        .map(|p| {
            let info = diagram::NodeInfo {
                state: p.state,
                by_marriage: p.kind == Kind::Spouse,
                dot: p.ghost || hidden(p),
                ghost: p.ghost,
                sex: p.sex,
                given: p.given.clone(),
                rel: if p.role == Role::Focus { String::new() } else { p.rel.clone() },
                mark: p.mark.clone(),
                sub: p.sub.clone(),
            };
            (p.id.clone(), info)
        })
        .collect();
    let layout = diagram::layout(root, &diagram_units(&ctx, &units, root));
    let scene = crate::chart::scene(title.clone(), diagram::draw(root, &layout, &nodes, options.show_dead, options.show_spouses));

    let table = story::table_groups(&visible)
        .into_iter()
        .map(|(title, rows)| Group { title, rows: rows.iter().filter(|p| !hidden(p)).map(|p| person(p, false)).collect() })
        .filter(|group| !group.rows.is_empty())
        .collect();
    let timeline = Timeline {
        from: year - window,
        to: year,
        events: events
            .iter()
            .map(|e| Event {
                date: e.date.clone(),
                year: e.year,
                // No age after the death of the person (the original counts on).
                age: if focus.death_jd.is_some_and(|died| focus.state == State::Dead && e.jd > died) { String::new() } else { e.age.clone() },
                title: e.title.clone(),
                text: e.text.clone(),
                category: e.category,
                regions: e.regions.clone(),
                weight: e.weight,
                tense: if e.later { Tense::Later } else { Tense::Past },
                family: e.category == Category::Family,
                xref: e.xref.clone(),
            })
            .collect(),
    };

    Ok(View {
        title,
        root: root.to_string(),
        given: focus.given.clone(),
        when: if by_age { When::Age(age.unwrap_or(0).max(0) as u32) } else { When::Year(year) },
        year,
        age: age.map(|a| a.max(0) as u32),
        now,
        steps,
        summary: ctx.summary(&visible),
        notice,
        scene,
        people: everybody.iter().map(|p| person(p, hidden(p))).collect(),
        timeline,
        narrative,
        table,
    })
}
