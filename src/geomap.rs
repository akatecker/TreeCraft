//! "GeoMap": where the family lived, played back through time.
//!
//! Every person is a dot on the map that appears at birth, glides to the next place with
//! every event that names another place, and fades at death. Many persons at one spot are
//! shown as one circle with their number. This module prepares the data and works out what
//! is to be drawn for a point in time; drawing itself is done by the window.
//!
//! Ported from the webtrees module "geomap" of the same author (GPL-3.0-or-later).

use crate::i18n::{t, tf};
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::chart::decimal_year;
use crate::gedcom::Node;
use crate::model::{Sex, Tree};
use crate::oldmap::valid;
use crate::places::{Locations, parse_degrees, split_place};

/// Years per second the animation can run at.
pub const RATES: [f64; 6] = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0];
/// How long a dot takes to appear and to vanish, in seconds.
pub const POP_SECONDS: f64 = 0.7;
/// How long a move takes, in seconds.
pub const GLIDE_SECONDS: f64 = 0.9;
/// Radius of the dot of one person.
pub const RADIUS: f32 = 5.5;
/// From this many persons at one spot a circle with their number is drawn.
pub const BUBBLE_FROM: usize = 5;
/// Places closer together than this on the screen share a circle.
pub const CLUSTER_PIXELS: f32 = 46.0;

/// Events after death: they say nothing about where the person lived.
const POSTMORTEM: [&str; 4] = ["BURI", "CREM", "PROB", "WILL"];
/// A dead person without a date of death: taken to have lived this long after the last event.
const FALLBACK_YEARS_AFTER_LAST_EVENT: f64 = 10.0;
/// A dead person with a birth but no date of death is shown at most this long.
const MAXIMUM_AGE: f64 = 120.0;
/// Regions that are a town: their coordinates stand for a place, not for an area.
const CITY_REGIONS: [&str; 14] =
    ["wien", "vienna", "berlin", "hamburg", "bremen", "budapest", "prag", "praha", "prague", "hlavní město praha", "basel-stadt", "district of columbia", "washington, d.c.", "washington d.c."];

/// How well the place of an event is known on the map.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Precision {
    /// The place has coordinates of its own.
    Exact,
    /// The coordinates are those of the district or municipality above.
    Near,
    /// Only the region is known.
    Region,
    /// Nothing usable (the middle of a country is not used).
    Unknown,
}

/// A point on the map where somebody lived; places with the same coordinates are one.
#[derive(Clone, Debug)]
pub struct Place {
    pub lat: f64,
    pub lon: f64,
    pub name: String,
    /// Stands for a whole region whose exact places are unknown.
    pub region: bool,
    /// How many persons were here.
    pub visitors: usize,
}

/// A stay of a person, beginning with an event at a place.
#[derive(Clone, Debug)]
pub struct Stop {
    pub year: f64,
    /// The place on the map; `None` where the place has no coordinates.
    pub at: Option<usize>,
    /// The place as written.
    pub place: String,
    pub precision: Precision,
    /// The place the coordinates belong to.
    pub from: String,
}

#[derive(Clone, Debug)]
pub struct Person {
    pub xref: String,
    pub name: String,
    pub sex: Sex,
    pub born: f64,
    /// `None`: alive.
    pub died: Option<f64>,
    pub life: String,
    pub stops: Vec<Stop>,
}

/// Whom the map shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Who<'a> {
    /// A person and the ancestors, this many generations in all.
    Ancestors(&'a str, usize),
    All,
}

/// Everything the map plays back.
#[derive(Clone, Debug, Default)]
pub struct Journey {
    pub persons: Vec<Person>,
    pub places: Vec<Place>,
    /// First and last year of the playback.
    pub start: i32,
    pub end: i32,
    /// Persons left out because none of their places can be shown.
    pub without: usize,
    /// Places without coordinates of their own, with the number of persons, busiest first.
    pub missing: Vec<(String, usize)>,
}

struct Event {
    year: f64,
    coords: Option<(f64, f64)>,
    place: String,
    tag: String,
    precision: Precision,
    from: String,
}

/// The coordinates of a place: from the GEDCOM data, else from the table of locations. A
/// larger place only helps while it is still a municipality or district; the middle of a
/// region counts as "only the region is known", the middle of a country is not used.
fn locate(place: &Node, locations: &Locations) -> Option<(Option<(f64, f64)>, Precision, String)> {
    let name = place.text().trim().to_string();
    if let Some(map) = place.child("MAP") {
        if let Some((lat, lon)) = parse_degrees(&map.child_text("LATI")).zip(parse_degrees(&map.child_text("LONG"))).filter(|c| valid(c.0, c.1)) {
            return Some((Some((lat, lon)), Precision::Exact, name));
        }
    }
    if name.is_empty() {
        return None;
    }
    // From the largest part down.
    let path = split_place(&name);
    for depth in 0..path.len() {
        let levels = path.len() - depth;
        let Some(coords) = locations.exact(&path[..levels]).filter(|c| valid(c.0, c.1)) else { continue };
        let precision = if levels == 1 {
            // A country has places below it; "Wien" without anything else is a place.
            if depth > 0 || locations.has_children(&path[..1]) { Precision::Unknown } else { Precision::Exact }
        } else if depth == 0 {
            Precision::Exact
        } else if levels == 2 && !CITY_REGIONS.contains(&path[1].to_lowercase().as_str()) {
            Precision::Region
        } else {
            Precision::Near
        };
        let from = if depth == 0 { name.clone() } else { path[..levels].iter().rev().cloned().collect::<Vec<_>>().join(", ") };
        return Some(if precision == Precision::Unknown { (None, precision, from) } else { (Some(coords), precision, from) });
    }
    Some((None, Precision::Unknown, String::new()))
}

/// A year of birth for somebody without one: a generation before the first child or the
/// marriage, else as old as the partner, else a generation after the parents.
fn estimated_birth(tree: &Tree, xref: &str) -> Option<f64> {
    const GENERATION: f64 = 25.0;
    let birth = |x: &str| tree.person(x).and_then(|p| p.birth.as_ref()).filter(|e| e.date.is_valid()).and_then(|e| decimal_year(&e.date));
    let mut candidates: Vec<f64> = Vec::new();
    for (fam, partner) in tree.partner_families(xref) {
        if let Some(family) = tree.family(&fam) {
            candidates.extend(family.marriage.as_ref().filter(|e| e.date.is_valid()).and_then(|e| decimal_year(&e.date)).map(|y| y - GENERATION));
            candidates.extend(family.children.iter().filter_map(|c| birth(c)).map(|y| y - GENERATION));
        }
        if candidates.is_empty() {
            candidates.extend(partner.as_deref().and_then(birth));
        }
    }
    if candidates.is_empty() {
        candidates.extend([tree.father(xref), tree.mother(xref)].into_iter().flatten().filter_map(|p| birth(&p)).map(|y| y + GENERATION));
    }
    candidates.into_iter().reduce(f64::min)
}

fn round3(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

/// Dates of life and the places of one person in order of time. `None` if no place can be
/// shown on the map.
fn person(tree: &Tree, locations: &Locations, xref: &str, missing: &mut HashMap<String, HashSet<String>>) -> Option<(Person, Vec<Event>)> {
    let record = tree.person(xref)?;
    let mut facts: Vec<&Node> = tree.node(xref)?.children.iter().collect();
    for fam in &record.fams {
        facts.extend(tree.node(fam).into_iter().flat_map(|n| n.children.iter()));
    }
    let mut events: Vec<Event> = Vec::new();
    let mut burial: Option<(Option<(f64, f64)>, Precision, String, String)> = None;
    let mut death_place = false;
    for fact in facts {
        let Some(place) = fact.child("PLAC") else { continue };
        let date = crate::date::GedDate::parse(&fact.child_text("DATE"));
        let (Some(year), Some((coords, precision, from))) = (if date.is_valid() { decimal_year(&date) } else { None }, locate(place, locations)) else { continue };
        let name = place.text().trim().to_string();
        if from != name {
            missing.entry(name.clone()).or_default().insert(xref.to_string());
        }
        if POSTMORTEM.contains(&fact.tag.as_str()) {
            burial.get_or_insert((coords, precision, from, name));
            continue;
        }
        death_place |= fact.tag == "DEAT";
        events.push(Event { year: round3(year), coords, place: name, tag: fact.tag.clone(), precision, from });
    }
    let own = |event: &Option<crate::model::Event>| event.as_ref().filter(|e| e.date.is_valid()).and_then(|e| decimal_year(&e.date));
    let mut born = own(&record.birth).or_else(|| estimated_birth(tree, xref));
    // A death in a year before the birth cannot be right: it counts as one without a date.
    // (Within the year of birth the order is open: "1900" stands for the middle of the year.)
    let death = own(&record.death).filter(|d| born.is_none_or(|b| d.floor() >= b.floor())).map(|d| d.max(born.unwrap_or(d)));
    // `None`: alive.
    let mut died = if record.dead { death.or(born.map(|b| b + MAXIMUM_AGE)) } else { None };
    // The place of death from the burial, if it is not known otherwise.
    if let (false, Some((coords, precision, from, place)), Some(died)) = (death_place, burial, died) {
        events.push(Event { year: round3(died), coords, place, tag: "DEAT".into(), precision, from });
    }
    if events.is_empty() {
        return None;
    }
    events.sort_by(|a, b| a.year.total_cmp(&b.year));
    if born.is_none() {
        born = Some(events[0].year);
    }
    if record.dead && death.is_none() {
        // Without a date of death nobody is shown long after the last trace.
        let last = events.last().map(|e| e.year + FALLBACK_YEARS_AFTER_LAST_EVENT).unwrap_or(f64::MAX);
        died = Some(died.map_or(last, |d| d.min(last.max(born.unwrap_or(last) + FALLBACK_YEARS_AFTER_LAST_EVENT))));
    }
    if let Some(died) = died {
        events.retain(|e| e.year <= died + 1.0);
    }
    // Without a single place that can be shown the person is left out.
    if events.iter().all(|e| e.coords.is_none()) {
        return None;
    }
    let person = Person { xref: xref.to_string(), name: tree.person_name(xref), sex: record.sex, born: round3(born?), died: died.map(round3), life: tree.lifespan(xref), stops: Vec::new() };
    Some((person, events))
}

/// The persons with their places, ready to be played back.
pub fn build(tree: &Tree, locations: &Locations, who: Who) -> Journey {
    let xrefs: Vec<String> = match who {
        Who::All => tree.of_type(crate::model::RecordType::Individual).map(|r| r.xref().to_string()).collect(),
        Who::Ancestors(root, generations) => {
            let mut result: Vec<String> = Vec::new();
            let mut seen: HashSet<String> = HashSet::new();
            let mut level: Vec<String> = if tree.person(root).is_some() { vec![root.to_string()] } else { Vec::new() };
            for _ in 0..generations {
                let mut next = Vec::new();
                for xref in level {
                    if !seen.insert(xref.clone()) {
                        continue;
                    }
                    next.extend([tree.father(&xref), tree.mother(&xref)].into_iter().flatten().filter(|p| !seen.contains(p)));
                    result.push(xref);
                }
                // A loop in the data or the first generation is reached.
                if next.is_empty() {
                    break;
                }
                level = next;
            }
            result
        }
    };
    let mut journey = Journey::default();
    let mut missing: HashMap<String, HashSet<String>> = HashMap::new();
    let mut index: HashMap<(u64, u64), usize> = HashMap::new();
    let mut visitors: Vec<HashSet<usize>> = Vec::new();
    for xref in &xrefs {
        let Some((mut person, events)) = person(tree, locations, xref, &mut missing) else {
            journey.without += 1;
            continue;
        };
        let number = journey.persons.len();
        // Events at the same place one after the other are one stay. Places without
        // coordinates remain as a gap.
        for event in events {
            let at = event.coords.map(|(lat, lon)| {
                let at = *index.entry((lat.to_bits(), lon.to_bits())).or_insert_with(|| {
                    journey.places.push(Place { lat, lon, name: if event.from.is_empty() { event.place.clone() } else { event.from.clone() }, region: false, visitors: 0 });
                    visitors.push(HashSet::new());
                    journey.places.len() - 1
                });
                if event.precision == Precision::Region {
                    journey.places[at].region = true;
                    journey.places[at].name = event.from.clone();
                }
                visitors[at].insert(number);
                at
            });
            let same = person.stops.last().is_some_and(|last| last.at == at && (at.is_some() || last.place == event.place));
            if !same {
                person.stops.push(Stop { year: event.year, at, place: event.place, precision: event.precision, from: event.from });
            }
            let _ = &event.tag;
        }
        journey.persons.push(person);
    }
    for (place, visitors) in journey.places.iter_mut().zip(&visitors) {
        place.visitors = visitors.len();
    }
    // From the earliest birth, rounded down to ten years, until today (births in the future,
    // a typing error, must not turn the span around).
    let today = crate::date::today().1.0;
    journey.end = today;
    journey.start = journey.persons.iter().map(|p| p.born).reduce(f64::min).map_or(today - 100, |first| ((first / 10.0).floor() * 10.0) as i32).min(today);
    journey.missing = missing.into_iter().map(|(name, persons)| (name, persons.len())).collect();
    journey.missing.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    journey
}

impl Journey {
    /// The area where most of them lived, as (west, south) and (east, north). In every
    /// direction 4 % of the stays may lie outside – a few emigrants would otherwise always
    /// make the map show the whole world.
    pub fn bounds(&self) -> Option<((f64, f64), (f64, f64))> {
        let span = |value: fn(&Place) -> f64| {
            let mut values: Vec<f64> = self.places.iter().flat_map(|p| std::iter::repeat_n(value(p), p.visitors)).collect();
            values.sort_by(f64::total_cmp);
            let cut = values.len() * 4 / 100;
            (values[cut], values[values.len() - 1 - cut])
        };
        if self.places.iter().all(|p| p.visitors == 0) {
            return None;
        }
        let ((south, north), (west, east)) = (span(|p| p.lat), span(|p| p.lon));
        Some(((west, south), (east, north)))
    }
}

/// How a person is shown at a point in time.
#[derive(Clone, Debug)]
pub struct State {
    /// The place on the map.
    pub at: usize,
    /// On the way from this place, with the share of the way done (0 to 1).
    pub moving: Option<(usize, f32)>,
    pub scale: f32,
    pub alpha: f32,
    /// Shown pale: no event yet, or at a place without coordinates.
    pub uncertain: bool,
    /// The places so far, in order.
    pub trail: Vec<usize>,
    /// Just born: how far the ring has spread (0 to 1).
    pub birth_ring: Option<f32>,
    /// Just died: how far the dot has faded (0 to 1).
    pub death_ring: Option<f32>,
    /// The stay the dot is drawn at.
    pub current: usize,
    /// The stay the person is in according to the records (may be without coordinates).
    pub reported: usize,
}

fn ease_out_back(x: f64) -> f64 {
    1.0 + 2.70158 * (x - 1.0).powi(3) + 1.70158 * (x - 1.0).powi(2)
}

fn ease_in_out(x: f64) -> f64 {
    if x < 0.5 { 2.0 * x * x } else { 1.0 - (-2.0 * x + 2.0).powi(2) / 2.0 }
}

/// The state of a person in the year `t` when the playback runs at `rate` years a second.
pub fn state_at(p: &Person, t: f64, rate: f64) -> Option<State> {
    let pop = POP_SECONDS * rate;
    if t < p.born {
        return None;
    }
    let end = p.died.unwrap_or(f64::INFINITY);
    if t >= end + pop {
        return None;
    }
    let index = p.stops.iter().take_while(|s| s.year <= t).count().checked_sub(1);
    // A place without coordinates, or no event yet: pale at the last (else first) known place.
    let known = index.and_then(|i| (0..=i).rev().find(|k| p.stops[*k].at.is_some()));
    let uncertain = index.is_none() || known != index;
    let current = known.or_else(|| p.stops.iter().position(|s| s.at.is_some()))?;
    let reported = index.unwrap_or(current);
    let at = p.stops[current].at?;
    // A move: glide from the place before.
    let mut moving = None;
    if let (false, Some(i)) = (uncertain, index) {
        if let Some(previous) = i.checked_sub(1).map(|k| &p.stops[k]).filter(|s| s.at.is_some()) {
            let glide = (GLIDE_SECONDS * rate).min(p.stops[i].year - previous.year);
            let progress = if glide > 0.0 { ((t - p.stops[i].year) / glide).clamp(0.0, 1.0) } else { 1.0 };
            if progress < 1.0 {
                moving = previous.at.map(|from| (from, ease_in_out(progress) as f32));
            }
        }
    }
    let (mut scale, mut alpha) = (1.0, if uncertain { 0.45 } else { 1.0 });
    let (mut birth_ring, mut death_ring) = (None, None);
    let since_birth = (t - p.born) / pop;
    if since_birth < 1.0 {
        scale = ease_out_back(since_birth.clamp(0.0, 1.0)).max(0.0);
        birth_ring = Some(since_birth as f32);
    }
    if t >= end {
        let fade = ((t - end) / pop).clamp(0.0, 1.0);
        scale *= 1.0 - fade * fade;
        alpha *= 1.0 - fade;
        death_ring = Some(fade as f32);
    }
    // The way: all known places until now.
    let mut trail: Vec<usize> = Vec::new();
    if let (Some(_), Some(known)) = (index, known) {
        for stop in &p.stops[..=known] {
            if let Some(at) = stop.at.filter(|at| trail.last() != Some(at)) {
                trail.push(at);
            }
        }
    }
    Some(State { at, moving, scale: scale as f32, alpha: alpha as f32, uncertain, trail, birth_ring, death_ring, current, reported })
}

/// Joins places that lie closer together than `CLUSTER_PIXELS` to the most visited of them.
/// `points` are the places on the screen; the answer names the place each one belongs to.
/// It depends on the zoom only, so nothing jumps while playing.
pub fn clusters(places: &[Place], points: &[(f32, f32)]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..places.len()).collect();
    order.sort_by(|a, b| places[*b].visitors.cmp(&places[*a].visitors).then(a.cmp(b)));
    let mut anchors: Vec<usize> = Vec::new();
    let mut of = vec![0; places.len()];
    for i in order {
        let mut best = None;
        let mut distance = CLUSTER_PIXELS;
        if !places[i].region {
            for &a in anchors.iter().filter(|a| !places[**a].region) {
                let d = (points[a].0 - points[i].0).hypot(points[a].1 - points[i].1);
                if d < distance {
                    (best, distance) = (Some(a), d);
                }
            }
        }
        of[i] = best.unwrap_or_else(|| {
            anchors.push(i);
            i
        });
    }
    of
}

/// One person on the map.
#[derive(Clone, Debug)]
pub struct Dot {
    /// Index into `Journey::persons`.
    pub person: usize,
    pub x: f32,
    pub y: f32,
    pub state: State,
}

/// A circle standing for several persons.
#[derive(Clone, Debug)]
pub struct Bubble {
    /// The place the circle is drawn at.
    pub anchor: usize,
    pub members: Vec<Dot>,
    pub region: bool,
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub title: String,
}

/// A way several persons of one sex went.
#[derive(Clone, Debug)]
pub struct Route {
    pub a: (f32, f32),
    pub b: (f32, f32),
    pub sex: Sex,
    pub persons: usize,
    pub alpha: f32,
}

impl Route {
    pub fn width(&self) -> f32 {
        (1.3 + 0.9 * (self.persons as f32).log2()).min(6.0)
    }

    /// The line as drawn: men and women on the same way run next to each other.
    pub fn line(&self) -> ((f32, f32), (f32, f32)) {
        let (a, b) = (self.a, self.b);
        let length = (b.0 - a.0).hypot(b.1 - a.1).max(0.001);
        let lead = if a.0 != b.0 { a.0 - b.0 } else { a.1 - b.1 };
        let side = match self.sex {
            Sex::Male => 1.0,
            Sex::Female => -1.0,
            _ => 0.0,
        };
        let shift = side * (self.width() / 2.0 + 0.3) * if lead > 0.0 { -1.0 } else { 1.0 };
        let (dx, dy) = (-(b.1 - a.1) / length * shift, (b.0 - a.0) / length * shift);
        ((a.0 + dx, a.1 + dy), (b.0 + dx, b.1 + dy))
    }
}

/// Everything to draw for one moment, from bottom to top: the ways, the persons on the
/// move, the circles, the persons at rest.
#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub routes: Vec<Route>,
    pub moving: Vec<Dot>,
    pub bubbles: Vec<Bubble>,
    pub dots: Vec<Dot>,
    /// Persons alive at this moment.
    pub living: usize,
}

pub fn bubble_radius(persons: usize) -> f32 {
    (9.5 + 2.0 * (persons as f32).sqrt()).min(27.0)
}

fn short_name(name: &str) -> String {
    name.split(',').next().unwrap_or("").trim().to_string()
}

/// What is to be drawn in the year `t`. `points` are the places on the screen and
/// `cluster_of` the result of `clusters` for them.
pub fn frame(journey: &Journey, t: f64, rate: f64, points: &[(f32, f32)], cluster_of: &[usize]) -> Frame {
    let mut items: Vec<Dot> = Vec::new();
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (number, person) in journey.persons.iter().enumerate() {
        let Some(state) = state_at(person, t, rate) else { continue };
        // A move within one circle: still counted there.
        if state.moving.is_none_or(|(from, _)| cluster_of[from] == cluster_of[state.at]) {
            groups.entry(cluster_of[state.at]).or_default().push(items.len());
        }
        items.push(Dot { person: number, x: points[state.at].0, y: points[state.at].1, state });
    }
    let mut out = Frame { living: items.iter().filter(|i| i.state.death_ring.is_none()).count(), ..Frame::default() };
    // From `BUBBLE_FROM` persons (for regions always) a circle, else single dots.
    let mut bubble_at: HashSet<usize> = HashSet::new();
    let mut resting: Vec<usize> = Vec::new();
    for (anchor, all) in &groups {
        let region = journey.places[*anchor].region;
        // Who has just died no longer counts in the circle.
        let alive: Vec<usize> = all.iter().copied().filter(|i| items[*i].state.death_ring.is_none()).collect();
        if alive.len() >= if region { 1 } else { BUBBLE_FROM } {
            bubble_at.insert(*anchor);
            for i in all {
                items[*i].state.moving = None;
            }
            out.bubbles.push(Bubble {
                anchor: *anchor,
                members: alive.iter().map(|i| items[*i].clone()).collect(),
                region,
                x: points[*anchor].0,
                y: points[*anchor].1,
                r: bubble_radius(alive.len()),
                title: short_name(&journey.places[*anchor].name),
            });
            continue;
        }
        // A few persons at the same point: next to each other.
        let mut spots: HashMap<(i32, i32), usize> = HashMap::new();
        for &i in all {
            let item = &mut items[i];
            if item.state.moving.is_some() {
                continue;
            }
            let k = spots.entry(((item.x / 8.0).round() as i32, (item.y / 8.0).round() as i32)).or_insert(0);
            let r = if *k == 0 { 0.0 } else { 8.5 * (*k as f32).sqrt() };
            item.x += r * (*k as f32 * 2.39996).cos();
            item.y += r * (*k as f32 * 2.39996).sin();
            *k += 1;
            resting.push(i);
        }
    }
    // Ways end where the symbol sits.
    let end = |at: usize| if bubble_at.contains(&cluster_of[at]) { points[cluster_of[at]] } else { points[at] };
    let mut on_the_way: Vec<usize> = Vec::new();
    for (i, item) in items.iter_mut().enumerate() {
        if let Some((from, share)) = item.state.moving {
            let (a, b) = (end(from), end(item.state.at));
            (item.x, item.y) = (a.0 + (b.0 - a.0) * share, a.1 + (b.1 - a.1) * share);
            on_the_way.push(i);
        }
    }
    // The same way of several persons is one line that grows with their number.
    let mut routes: BTreeMap<(u8, i32, i32, i32, i32), Route> = BTreeMap::new();
    for item in &items {
        let trail = &item.state.trail;
        for i in 1..trail.len() {
            let a = end(trail[i - 1]);
            let b = if i == trail.len() - 1 && item.state.moving.is_some() { (item.x, item.y) } else { end(trail[i]) };
            if (a.0 - b.0).hypot(a.1 - b.1) < 2.0 {
                continue;
            }
            let sex = journey.persons[item.person].sex;
            let key = (sex as u8, a.0.round() as i32, a.1.round() as i32, b.0.round() as i32, b.1.round() as i32);
            let route = routes.entry(key).or_insert(Route { a, b, sex, persons: 0, alpha: 0.0 });
            route.persons += 1;
            route.alpha = route.alpha.max(item.state.alpha);
        }
    }
    out.routes = routes.into_values().collect();
    out.moving = on_the_way.into_iter().map(|i| items[i].clone()).collect();
    out.dots = resting.into_iter().map(|i| items[i].clone()).collect();
    // Regions below, large circles before small ones.
    out.bubbles.sort_by(|a, b| b.region.cmp(&a.region).then(b.r.total_cmp(&a.r)));
    out
}

/// A note on how well the place of a person is known ("" if it is exact).
pub fn precision_note(person: &Person, state: &State) -> String {
    let (reported, current) = (&person.stops[state.reported], &person.stops[state.current]);
    if reported.at.is_none() {
        tf!("Ort ohne Koordinaten: {}", reported.place)
    } else if state.uncertain {
        t!("Aufenthaltsort unsicher (erster bekannter Ort)").to_string()
    } else {
        match current.precision {
            Precision::Region => tf!("Genauer Ort ohne Koordinaten, nur die Region ist bekannt: {}", current.from),
            Precision::Near => tf!("Ungefähr: Koordinaten von {}", current.from),
            _ => String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::places::parse_csv;
    use crate::store::Store;

    fn demo() -> (Tree, Locations) {
        let store = Store::open_in_memory().unwrap();
        let id = store.import("d", "D", include_bytes!("../assets/beispiel.ged"), "").unwrap().tree_id;
        for (path, lat, lon) in parse_csv(include_str!("../assets/beispiel-orte.csv")).unwrap() {
            store.set_location(&path, Some((lat, lon))).unwrap();
        }
        (store.load(id).unwrap(), Locations::new(&store.locations().unwrap()))
    }

    fn place(text: &str) -> Node {
        crate::gedcom::parse_record(&format!("0 @X@ INDI\n1 BIRT\n2 PLAC {text}\n")).children[0].children[0].clone()
    }

    #[test]
    fn how_well_a_place_is_known() {
        let (_, locations) = demo();
        let at = |text: &str| locate(&place(text), &locations).map(|(coords, precision, from)| (coords.is_some(), precision, from));
        assert_eq!(at("Linz, Oberösterreich, Österreich"), Some((true, Precision::Exact, "Linz, Oberösterreich, Österreich".into())));
        // A village that is not in the table: only its region is known.
        assert_eq!(at("Kleinmünchen, Oberösterreich, Österreich"), Some((true, Precision::Region, "Oberösterreich, Österreich".into())));
        // Below a town that is a region of its own the coordinates are nearly right.
        assert_eq!(at("Ottakring, Wien, Österreich"), Some((true, Precision::Near, "Wien, Österreich".into())));
        // The middle of a country is not used, and a country alone is no place.
        assert_eq!(at("Hallstatt, Salzkammergut, Österreich"), Some((false, Precision::Unknown, "Österreich".into())));
        assert_eq!(at("Österreich"), Some((false, Precision::Unknown, "Österreich".into())));
        assert_eq!(at("Atlantis"), Some((false, Precision::Unknown, String::new())));
        assert_eq!(at(""), None);
    }

    #[test]
    fn the_journey_of_the_demo_family() {
        let (tree, locations) = demo();
        let all = build(&tree, &locations, Who::All);
        assert_eq!(all.persons.len() + all.without, 33);
        assert!(all.persons.len() >= 25, "{}", all.persons.len());
        assert_eq!(all.start, 1790, "Johann was born in 1795");
        // Every stay with a place points to it, and the years of a person never go back.
        for p in &all.persons {
            assert!(p.stops.iter().any(|s| s.at.is_some()));
            assert!(p.stops.windows(2).all(|w| w[0].year <= w[1].year), "{}", p.xref);
            assert!(p.stops.iter().filter_map(|s| s.at).all(|at| at < all.places.len()));
            assert!(p.stops.windows(2).all(|w| w[0].at != w[1].at || w[0].at.is_none()), "{}: the same place twice in a row", p.xref);
            assert!(p.died.is_none_or(|d| d >= p.born));
        }
        // Johann: born and died in Linz, married there – one stay.
        let johann = all.persons.iter().find(|p| p.xref == "I1").unwrap();
        assert_eq!(johann.stops.len(), 1);
        assert_eq!(all.places[johann.stops[0].at.unwrap()].name, "Linz, Oberösterreich, Österreich");
        assert!((johann.born - 1795.19).abs() < 0.01 && (johann.died.unwrap() - 1862.84).abs() < 0.01);
        // The ancestors of Lukas are fewer, and he is the first of them.
        let some = build(&tree, &locations, Who::Ancestors("I30", 5));
        assert_eq!(some.persons[0].xref, "I30");
        assert!(some.persons.len() < all.persons.len() && some.persons.len() >= 8);
        assert_eq!(build(&tree, &locations, Who::Ancestors("I30", 1)).persons.len(), 1);
        assert!(build(&tree, &locations, Who::Ancestors("nobody", 5)).persons.is_empty());
        // Most of them lived between Linz and Vienna.
        let ((west, south), (east, north)) = all.bounds().unwrap();
        assert!(west < 14.5 && east > 16.0 && south < 48.0 && north > 48.2, "{west} {south} {east} {north}");
    }

    fn walker() -> Person {
        let stop = |year: f64, at: Option<usize>| Stop { year, at, place: format!("{at:?}"), precision: Precision::Exact, from: String::new() };
        Person { xref: "I1".into(), name: "A".into(), sex: Sex::Male, born: 1800.0, died: Some(1870.0), life: String::new(), stops: vec![stop(1800.0, Some(0)), stop(1830.0, Some(1)), stop(1850.0, None), stop(1860.0, Some(0))] }
    }

    #[test]
    fn a_person_appears_moves_and_fades() {
        let p = walker();
        let rate = 5.0;
        assert!(state_at(&p, 1799.9, rate).is_none());
        // Just born: small, with a ring.
        let s = state_at(&p, 1800.5, rate).unwrap();
        assert!(s.birth_ring.is_some() && s.scale < 1.0 && s.at == 0 && !s.uncertain);
        let s = state_at(&p, 1820.0, rate).unwrap();
        assert_eq!((s.at, s.moving, s.scale, s.alpha, s.trail.clone()), (0, None, 1.0, 1.0, vec![0]));
        // Half a glide (0.9 s × 5 years/s = 4.5 years) after the move.
        let s = state_at(&p, 1832.25, rate).unwrap();
        assert_eq!(s.at, 1);
        assert_eq!(s.moving.map(|m| m.0), Some(0));
        assert!((s.moving.unwrap().1 - 0.5).abs() < 1e-6);
        assert!(state_at(&p, 1835.0, rate).unwrap().moving.is_none());
        // At a place without coordinates: pale, at the last known place.
        let s = state_at(&p, 1855.0, rate).unwrap();
        assert_eq!((s.at, s.uncertain, s.alpha, s.reported, s.current), (1, true, 0.45, 2, 1));
        // Back: no glide out of the unknown; the way names every known place.
        let s = state_at(&p, 1860.1, rate).unwrap();
        assert_eq!((s.at, s.moving, s.trail.clone()), (0, None, vec![0, 1, 0]));
        // Dying: fading for 0.7 s × 5 years/s.
        let s = state_at(&p, 1871.75, rate).unwrap();
        assert!((s.death_ring.unwrap() - 0.5).abs() < 1e-6 && (s.alpha - 0.5).abs() < 1e-6);
        assert!(state_at(&p, 1873.6, rate).is_none());
        // Before the first event of somebody whose birth is only estimated: pale.
        let late = Person { born: 1790.0, ..walker() };
        let s = state_at(&late, 1795.0, rate).unwrap();
        assert!(s.uncertain && s.at == 0 && s.trail.is_empty());
    }

    #[test]
    fn many_at_one_place_become_a_circle() {
        let place = |lon: f64, visitors: usize| Place { lat: 48.0, lon, name: format!("Ort {lon}, Land"), region: false, visitors };
        let stay = |at: usize| Stop { year: 1800.0, at: Some(at), place: String::new(), precision: Precision::Exact, from: String::new() };
        let person = |i: usize, sex: Sex, stops: Vec<Stop>| Person { xref: format!("I{i}"), name: String::new(), sex, born: 1800.0, died: None, life: String::new(), stops };
        let mut persons: Vec<Person> = (0..6).map(|i| person(i, if i % 2 == 0 { Sex::Male } else { Sex::Female }, vec![stay(0)])).collect();
        persons.extend((6..8).map(|i| person(i, Sex::Male, vec![stay(2)])));
        // One of them moves from the far place to the circle in 1850.
        persons.push(person(8, Sex::Female, vec![stay(2), Stop { year: 1850.0, ..stay(0) }]));
        let journey = Journey { persons, places: vec![place(14.0, 7), place(14.1, 0), place(16.0, 3)], start: 1800, end: 1900, ..Journey::default() };
        let points = [(100.0, 100.0), (120.0, 100.0), (400.0, 100.0)];
        let of = clusters(&journey.places, &points);
        assert_eq!(of, vec![0, 0, 2], "the near place joins the busiest one");
        let f = frame(&journey, 1840.0, 5.0, &points, &of);
        assert_eq!(f.living, 9);
        assert_eq!(f.bubbles.len(), 1);
        assert_eq!((f.bubbles[0].members.len(), f.bubbles[0].title.as_str(), f.bubbles[0].r), (6, "Ort 14", bubble_radius(6)));
        // The three at the far place stand next to each other, not on top of each other.
        assert_eq!(f.dots.len(), 3);
        assert_eq!((f.dots[0].x, f.dots[0].y), (400.0, 100.0));
        assert!((f.dots[1].x - 400.0).hypot(f.dots[1].y - 100.0) > 8.0);
        assert!(f.routes.is_empty() && f.moving.is_empty());
        // On the way: between the places, with a line behind her.
        let f = frame(&journey, 1852.25, 5.0, &points, &of);
        assert_eq!(f.moving.len(), 1);
        assert!((f.moving[0].x - 250.0).abs() < 0.01);
        assert_eq!((f.routes.len(), f.routes[0].persons, f.routes[0].sex), (1, 1, Sex::Female));
        assert_eq!(f.routes[0].b, (f.moving[0].x, f.moving[0].y));
        // Arrived: she counts in the circle, the line stays.
        let f = frame(&journey, 1860.0, 5.0, &points, &of);
        assert_eq!((f.bubbles[0].members.len(), f.dots.len(), f.routes.len()), (7, 2, 1));
        assert_eq!(f.routes[0].b, (100.0, 100.0));
    }
    /// The real files (read from their place, skipped if they are missing): the map and the
    /// new charts work with them. Only technical properties are checked; nothing of the
    /// data is printed or written anywhere.
    #[test]
    fn real_trees_are_played_back() {
        let files = [
            "/pfad/zu/eigener.ged",
            "/pfad/zu/eigener.ged",
            "/pfad/zu/eigener.ged",
        ];
        for (number, file) in files.iter().enumerate() {
            let Ok(bytes) = std::fs::read(file) else {
                eprintln!("skipped, not there: file {number}");
                continue;
            };
            let store = Store::open_in_memory().unwrap();
            let id = store.import("t", "T", &bytes, "").unwrap().tree_id;
            let tree = store.load(id).unwrap();
            // The files carry no coordinates (webtrees keeps them in a table of its own), so
            // every second place gets invented ones – enough to exercise moves and gaps.
            assert_eq!(build(&tree, &Locations::default(), Who::All).persons.len(), 0, "file {number}: coordinates in the file");
            for (i, place) in crate::places::places(&tree).iter().enumerate().filter(|(i, _)| i % 2 == 0) {
                store.set_location(&place.path, Some((45.0 + (i % 37) as f64 * 0.11, 9.0 + (i % 53) as f64 * 0.17))).unwrap();
            }
            let locations = Locations::new(&store.locations().unwrap());
            let xrefs: Vec<String> = tree.of_type(crate::model::RecordType::Individual).map(|r| r.xref().to_string()).collect();
            let all = build(&tree, &locations, Who::All);
            assert_eq!(all.persons.len() + all.without, xrefs.len(), "file {number}");
            eprintln!("file {number}: {} persons, {} on the map, {} places, {}–{}", xrefs.len(), all.persons.len(), all.places.len(), all.start, all.end);
            let check = |journey: &Journey| {
                for p in &journey.persons {
                    assert!(p.stops.iter().any(|s| s.at.is_some()));
                    assert!(p.stops.windows(2).all(|w| w[0].year <= w[1].year));
                    assert!(p.born.is_finite() && p.died.is_none_or(|d| d.is_finite()));
                }
                // Places on an invented screen; every tenth year is worked out.
                let points: Vec<(f32, f32)> = journey.places.iter().map(|p| ((p.lon * 40.0) as f32, (p.lat * -60.0) as f32)).collect();
                let of = clusters(&journey.places, &points);
                assert!(of.iter().enumerate().all(|(i, a)| of[*a] == *a && (journey.places[i].region == (*a == i) || !journey.places[i].region)));
                let mut most = 0;
                for year in (journey.start..=journey.end).step_by(10) {
                    for rate in [1.0, 50.0] {
                        let f = frame(journey, year as f64 + 0.3, rate, &points, &of);
                        let shown = f.dots.len() + f.moving.len() + f.bubbles.iter().map(|b| b.members.len()).sum::<usize>();
                        assert!(shown <= journey.persons.len() && f.living <= journey.persons.len());
                        assert!(f.bubbles.iter().all(|b| b.region || b.members.len() >= BUBBLE_FROM));
                        assert!(f.routes.iter().all(|r| r.persons >= 1 && r.width() <= 6.0));
                        most = most.max(f.living);
                    }
                }
                assert!(journey.persons.is_empty() || most > 0);
            };
            check(&all);
            for xref in xrefs.iter().step_by(40) {
                let some = build(&tree, &locations, Who::Ancestors(xref, 10));
                assert!(some.persons.len() <= all.persons.len());
                check(&some);
                // The new charts of the same persons.
                let fan = crate::chart::time_fan_persons(&tree, xref, 10);
                assert_eq!(fan[0].xref, *xref);
                for p in fan.iter().filter(|p| p.generation > 0) {
                    let child = fan.iter().find(|c| c.generation == p.generation - 1 && c.slot == p.slot / 2).unwrap();
                    assert!(p.year <= child.year - 12.0 + 1e-6);
                }
                for degree in [180.0, 360.0] {
                    let scene = crate::chart::time_fan(&tree, xref, 10, degree, true);
                    assert!(scene.width.is_finite() && scene.height.is_finite() && scene.width > 0.0);
                    assert_eq!(scene.items.iter().filter(|i| matches!(i, crate::chart::Item::Wedge { .. })).count(), fan.len());
                }
                let compact = crate::chart::compact(&tree, xref);
                let boxes = compact.items.iter().filter(|i| matches!(i, crate::chart::Item::Rect { .. })).count();
                assert_eq!(boxes, crate::chart::time_fan_persons(&tree, xref, 5).len());
            }
        }
    }


    fn tree_from(text: &str) -> Tree {
        let store = Store::open_in_memory().unwrap();
        let id = store.import("t", "T", text.as_bytes(), "").unwrap().tree_id;
        store.load(id).unwrap()
    }

    #[test]
    fn years_that_cannot_be_right() {
        const LINZ: &str = "2 PLAC Linz\n3 MAP\n4 LATI N48.3\n4 LONG E14.3\n";
        // Only somebody born in the future: the span of years must not be turned around.
        let journey = build(&tree_from(&format!("0 @I1@ INDI\n1 NAME A /B/\n1 BIRT\n2 DATE 9999\n{LINZ}")), &Locations::default(), Who::All);
        assert!(journey.start <= journey.end, "{} to {}", journey.start, journey.end);
        // Dead before the birth: as if the date of death were not known.
        let journey = build(&tree_from(&format!("0 @I1@ INDI\n1 NAME A /B/\n1 BIRT\n2 DATE 1900\n{LINZ}1 DEAT\n2 DATE 1850\n{LINZ}")), &Locations::default(), Who::All);
        assert!(journey.persons[0].died.is_none_or(|d| d >= journey.persons[0].born), "{:?}", journey.persons[0].died);
        // Born and dead in the same year stays as it is.
        let journey = build(&tree_from(&format!("0 @I1@ INDI\n1 NAME A /B/\n1 BIRT\n2 DATE 1900\n{LINZ}1 DEAT\n2 DATE 3 JAN 1900\n{LINZ}")), &Locations::default(), Who::All);
        assert!(journey.persons[0].died.is_some_and(|d| d.floor() == 1900.0 && d >= journey.persons[0].born));
    }

    #[test]
    fn coordinates_that_are_not_on_the_earth() {
        for (lat, lon) in [("N9999", "E14"), ("inf", "E14"), ("N48", "NaN"), ("N48", "E1e300"), ("-91", "0"), ("0", "181")] {
            let place = crate::gedcom::parse_record(&format!("0 @X@ INDI\n1 BIRT\n2 PLAC Linz\n3 MAP\n4 LATI {lat}\n4 LONG {lon}\n")).children[0].children[0].clone();
            assert!(locate(&place, &Locations::default()).is_none_or(|(coords, ..)| coords.is_none()), "{lat} {lon}");
        }
    }

    #[test]
    fn a_loop_of_ancestors_ends_with_any_number_of_generations() {
        let tree = tree_from("0 @I1@ INDI\n1 NAME A /X/\n1 FAMS @F1@\n1 FAMC @F2@\n1 BIRT\n2 DATE 1900\n0 @I2@ INDI\n1 NAME B /X/\n1 FAMC @F1@\n1 FAMS @F2@\n1 BIRT\n2 DATE 1900\n0 @F1@ FAM\n1 HUSB @I1@\n1 CHIL @I2@\n0 @F2@ FAM\n1 HUSB @I2@\n1 CHIL @I1@\n");
        assert!(build(&tree, &Locations::default(), Who::Ancestors("I1", usize::MAX)).persons.len() <= 2);
    }
}
