//! The workspace: the family around one person as a tree, and next to it the fields of the
//! person that is selected.
//!
//! Nothing here has a "save" button. A row of the form (a name, a birth, a marriage) is
//! written as soon as the keyboard leaves it, as one step that can be undone.

use crate::i18n::{tr, tn, t, mark, tf};
use std::collections::HashMap;

use egui::{Align, Align2, Color32, FontId, Id, Layout as UiLayout, Pos2, Rect, RichText, Role, Sense, Stroke, Vec2, WidgetInfo, pos2, vec2};

use super::{Action, App, ChartKind, PersonTarget, PickTarget, View, style, widgets};
use crate::date::GedDate;
use crate::edit::{self, NewPerson, Part, Relation};
use crate::gedcom::{Eol, Node, pointer_of};
use crate::model::{RecordType, Sex, Tree, fold};
use crate::tags;

// ----- the tree around one person -----

pub const BOX_W: f32 = 168.0;
pub const BOX_H: f32 = 46.0;
const H_GAP: f32 = 14.0;
const V_GAP: f32 = 40.0;
/// Between the person in the middle and a partner.
const PAIR_GAP: f32 = 30.0;
/// Between the children of two families.
const GROUP_GAP: f32 = 30.0;
const SLOT: f32 = BOX_W + H_GAP;
/// Width of the column with the fields.
const PANEL_W: f32 = 372.0;
/// How long the tree takes to move to a new middle.
const GLIDE_SECONDS: f64 = 0.45;

#[derive(Clone, Debug, PartialEq)]
pub enum SlotKind {
    Person(String),
    /// An empty box: a click starts entering this relative. `label` is written in the box,
    /// `hint` says whose relative it is.
    Add { target: PersonTarget, label: String, hint: String },
}

/// A box of the tree; `x`, `y` is its top left corner, the person in the middle sits at (0, 0).
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub x: f32,
    pub y: f32,
    pub kind: SlotKind,
    /// The person has parents (or children) that this tree does not show.
    pub more_up: bool,
    pub more_down: bool,
    /// A brother or sister (or the box to add one): shown, but the view is not shrunk for them.
    pub side: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub slots: Vec<Slot>,
    pub lines: Vec<Vec<(f32, f32)>>,
    /// Small texts next to lines (the marriage); `y` is the middle of the text.
    pub labels: Vec<(f32, f32, String)>,
}

impl Layout {
    /// The rectangle around ancestors, the person in the middle, partners and children.
    pub fn bounds(&self) -> Rect {
        let mut rect = Rect::NOTHING;
        for slot in self.slots.iter().filter(|s| !s.side) {
            rect = rect.union(Rect::from_min_size(pos2(slot.x, slot.y), vec2(BOX_W, BOX_H)));
        }
        rect
    }

    /// The same with the brothers and sisters.
    pub fn bounds_with_siblings(&self) -> Rect {
        let mut rect = Rect::NOTHING;
        for slot in &self.slots {
            rect = rect.union(Rect::from_min_size(pos2(slot.x, slot.y), vec2(BOX_W, BOX_H)));
        }
        rect
    }

    pub fn persons(&self) -> impl Iterator<Item = &str> {
        self.slots.iter().filter_map(|s| match &s.kind {
            SlotKind::Person(x) => Some(x.as_str()),
            SlotKind::Add { .. } => None,
        })
    }
}

fn add_slot(tree: &Tree, anchor: &str, relation: Relation, family: Option<&str>) -> SlotKind {
    SlotKind::Add {
        target: PersonTarget::Relative { anchor: anchor.to_string(), relation, family: family.map(str::to_string) },
        label: format!("+ {}", relation.label()),
        hint: tf!("+ {} von {}", relation.label(), tree.person_name(anchor)),
    }
}

fn has_parents(tree: &Tree, xref: &str) -> bool {
    tree.parent_families(xref).iter().any(|(_, father, mother)| father.is_some() || mother.is_some())
}

/// Father and mother of `child` above it, and their parents above them, up to `up` generations.
fn parents(tree: &Tree, child: &str, generation: usize, up: usize, cx: f32, out: &mut Layout) {
    let span = SLOT * (1u32 << (up - generation)) as f32;
    let y = -(generation as f32) * (BOX_H + V_GAP);
    let family = tree.parent_families(child).into_iter().next();
    let (fam, father, mother) = match family {
        Some((fam, father, mother)) => (Some(fam), father, mother),
        None => (None, None, None),
    };
    let (fx, mx) = (cx - span / 2.0, cx + span / 2.0);
    for (person, x, relation) in [(&father, fx, Relation::Father), (&mother, mx, Relation::Mother)] {
        let kind = match person {
            Some(p) => SlotKind::Person(p.clone()),
            None => add_slot(tree, child, relation, fam.as_deref()),
        };
        let more_up = generation == up && person.as_ref().is_some_and(|p| has_parents(tree, p));
        out.slots.push(Slot { x: x - BOX_W / 2.0, y, kind, more_up, more_down: false, side: false });
    }
    let middle = y + BOX_H / 2.0;
    out.lines.push(vec![(fx + BOX_W / 2.0, middle), (mx - BOX_W / 2.0, middle)]);
    out.lines.push(vec![(cx, middle), (cx, y + BOX_H + V_GAP)]);
    if generation < up {
        for (person, x) in [(father, fx), (mother, mx)] {
            if let Some(p) = person {
                parents(tree, &p, generation + 1, up, x, out);
            }
        }
    }
}

/// The tree around `centre`: ancestors above, brothers and sisters to the left, partners to
/// the right, children below. Every missing relative that can be added is an empty box.
pub fn layout(tree: &Tree, centre: Option<&str>, up: usize, siblings: bool) -> Layout {
    let mut out = Layout::default();
    let Some(centre) = centre.filter(|c| tree.person(c).is_some()) else {
        out.slots.push(Slot { x: 0.0, y: 0.0, kind: SlotKind::Add { target: PersonTarget::Standalone, label: t!("+ Erste Person").into(), hint: t!("+ Erste Person").into() }, more_up: false, more_down: false, side: false });
        return out;
    };
    let up = up.clamp(1, 5);
    let has_children = |x: &str| !tree.children(x).is_empty();
    out.slots.push(Slot { x: 0.0, y: 0.0, kind: SlotKind::Person(centre.to_string()), more_up: false, more_down: false, side: false });
    parents(tree, centre, 1, up, BOX_W / 2.0, &mut out);

    if siblings {
        let family = tree.parent_families(centre).into_iter().next().map(|f| f.0);
        let others: Vec<String> = family.as_ref().and_then(|f| tree.family(f)).map(|f| f.children.iter().filter(|c| c.as_str() != centre).cloned().collect()).unwrap_or_default();
        let bus = -V_GAP / 2.0;
        let count = others.len();
        for (i, sibling) in others.into_iter().enumerate() {
            let x = -((count - i) as f32) * SLOT;
            out.lines.push(vec![(x + BOX_W / 2.0, bus), (x + BOX_W / 2.0, 0.0)]);
            let more_down = has_children(&sibling);
            out.slots.push(Slot { x, y: 0.0, kind: SlotKind::Person(sibling), more_up: false, more_down, side: true });
        }
        let x = -((count + 1) as f32) * SLOT;
        out.slots.push(Slot { x, y: 0.0, kind: add_slot(tree, centre, Relation::Sibling, family.as_deref()), more_up: false, more_down: false, side: true });
        out.lines.push(vec![(x + BOX_W / 2.0, 0.0), (x + BOX_W / 2.0, bus), (BOX_W / 2.0, bus)]);
    }

    let families = tree.partner_families(centre);
    let child_y = BOX_H + V_GAP + 8.0;
    let middle = BOX_H / 2.0;
    if families.is_empty() {
        let x = BOX_W + PAIR_GAP;
        out.lines.push(vec![(BOX_W, middle), (x, middle)]);
        out.slots.push(Slot { x, y: 0.0, kind: add_slot(tree, centre, Relation::Partner, None), more_up: false, more_down: false, side: false });
        out.lines.push(vec![(BOX_W / 2.0, BOX_H), (BOX_W / 2.0, child_y)]);
        out.slots.push(Slot { x: 0.0, y: child_y, kind: add_slot(tree, centre, Relation::Child, None), more_up: false, more_down: false, side: false });
        return out;
    }
    // Each family: where its line to the children starts.
    let single = families.len() == 1;
    let mut drops: Vec<(f32, f32)> = Vec::new();
    let mut x = BOX_W + PAIR_GAP;
    for (fam, partner) in &families {
        let kind = match partner {
            Some(p) => SlotKind::Person(p.clone()),
            None => SlotKind::Add { target: PersonTarget::Family { fam: fam.clone(), as_child: false }, label: t!("+ Partner").into(), hint: tf!("+ Partner von {}", tree.person_name(centre)) },
        };
        let more_up = partner.as_ref().is_some_and(|p| has_parents(tree, p));
        out.lines.push(vec![(x - PAIR_GAP, middle), (x, middle)]);
        out.slots.push(Slot { x, y: 0.0, kind, more_up, more_down: false, side: false });
        let drop = if single { (x - PAIR_GAP / 2.0, middle) } else { (x + BOX_W / 2.0, BOX_H) };
        if let Some(marriage) = tree.family(fam).and_then(|f| f.marriage.as_ref()) {
            out.labels.push((drop.0 + 6.0, BOX_H + 10.0, format!("∞ {}", marriage.date.short()).trim().to_string()));
        }
        drops.push(drop);
        x += BOX_W + PAIR_GAP;
    }
    let groups: Vec<Vec<String>> = families.iter().map(|(fam, _)| tree.family(fam).map(|f| f.children.clone()).unwrap_or_default()).collect();
    let total: f32 = groups.iter().map(|g| (g.len() + 1) as f32 * SLOT).sum::<f32>() - H_GAP + (groups.len() - 1) as f32 * GROUP_GAP;
    let mut x = (x - PAIR_GAP) / 2.0 - total / 2.0;
    for (i, ((fam, _), children)) in families.iter().zip(groups).enumerate() {
        // Each family has its own height for the line across, so two families never share one.
        let bus = child_y - 12.0 - 7.0 * (families.len() - 1 - i) as f32;
        let (drop_x, drop_y) = drops[i];
        let first = x + BOX_W / 2.0;
        for child in children {
            out.lines.push(vec![(x + BOX_W / 2.0, bus), (x + BOX_W / 2.0, child_y)]);
            let more_down = has_children(&child);
            out.slots.push(Slot { x, y: child_y, kind: SlotKind::Person(child), more_up: false, more_down, side: false });
            x += SLOT;
        }
        let last = x + BOX_W / 2.0;
        out.lines.push(vec![(last, bus), (last, child_y)]);
        out.slots.push(Slot { x, y: child_y, kind: add_slot(tree, centre, Relation::Child, Some(fam)), more_up: false, more_down: false, side: false });
        out.lines.push(vec![(drop_x, drop_y), (drop_x, bus)]);
        out.lines.push(vec![(first.min(drop_x), bus), (last.max(drop_x), bus)]);
        x += SLOT - H_GAP + GROUP_GAP;
    }
    out
}

// ----- the fields of a person -----

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum RowKind {
    /// Date and place.
    #[default]
    Event,
    /// A value, date and place.
    Attribute,
    /// Text of several lines.
    Note,
    /// A reference to another record; shown, not edited here.
    Link,
}

/// One line of the record as a row of the form. `tag` and `nth` (the how-manieth line with
/// this tag) name the line; that stays the same when other lines are added.
#[derive(Clone, PartialEq, Debug, Default)]
struct Row {
    tag: String,
    nth: usize,
    /// False for a row that is only in the form yet.
    exists: bool,
    label: String,
    kind: RowKind,
    value: String,
    date: String,
    place: String,
    /// Sources cited for this line.
    sources: Vec<Citation>,
    /// Lines below this one that the form does not show.
    extra: usize,
    link: Option<String>,
}

/// One source cited for a fact.
#[derive(Clone, PartialEq, Debug, Default)]
struct Citation {
    /// The source record; `None` if the source is only described in the line itself.
    source: Option<String>,
    title: String,
    said: edit::CitationText,
    /// Lines that the form does not show.
    extra: usize,
}

fn citations(tree: &Tree, fact: &Node) -> Vec<Citation> {
    let citation = |node: &Node| {
        let source = node.pointer().filter(|x| tree.get(x).is_some()).map(str::to_string);
        let title = match (&source, node.pointer()) {
            (Some(x), _) => tree.title(x),
            (None, Some(x)) => tf!("Quelle fehlt ({x})"),
            (None, None) => node.text(),
        };
        let title = if title.trim().is_empty() { t!("Quelle ohne Titel").to_string() } else { title };
        let extra = node
            .children
            .iter()
            .map(|c| match c.tag.as_str() {
                "PAGE" | "QUAY" | "TEXT" | "CONT" | "CONC" => 0,
                "DATA" => c.children.iter().filter(|d| d.tag != "TEXT").count(),
                _ => 1,
            })
            .sum();
        Citation { source, title, said: edit::citation_text(node), extra }
    };
    fact.children_of("SOUR").map(citation).collect()
}

/// A row that only stands for its sources: those of the name, or of the person as a whole.
fn sources_row(tree: &Tree, record: &Node, tag: &str, label: &str) -> Row {
    let fact = edit::fact(record, tag, 0);
    Row { tag: tag.to_string(), exists: fact.is_some(), label: label.to_string(), sources: fact.map(|f| citations(tree, f)).unwrap_or_default(), ..Row::default() }
}

impl Row {
    fn has_content(&self) -> bool {
        !self.value.trim().is_empty() || !self.date.trim().is_empty() || !self.place.trim().is_empty()
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
struct Marriage {
    fam: String,
    row: Row,
}

#[derive(Clone, PartialEq, Debug, Default)]
struct Fields {
    given: String,
    surname: String,
    sex: Sex,
    /// The sources of the name.
    name: Row,
    /// The sources of the person as a whole.
    own: Row,
    /// Birth, death and occupation first (always there), then every other fact.
    rows: Vec<Row>,
    marriages: Vec<Marriage>,
    /// Lines of the record that the form does not show at all.
    hidden: usize,
}

const FIXED: [&str; 3] = ["BIRT", "DEAT", "OCCU"];

/// Facts that carry a value of their own ("Buchhalter"), not only date and place.
fn takes_value(tag: &str) -> bool {
    matches!(tag, "OCCU" | "EDUC" | "RELI" | "NATI" | "TITL" | "NCHI" | "DSCR" | "PROP" | "IDNO" | "SSN" | "CAST" | "NMR" | "FACT" | "_MILI")
}

fn row_label(tag: &str, record: &str, kind: &str) -> String {
    if matches!(tag, "EVEN" | "FACT") && !kind.is_empty() { kind.to_string() } else { tags::label(tag, record) }
}

fn row_of(tree: &Tree, node: &Node, record: &str, nth: usize) -> Option<Row> {
    let tag = node.tag.as_str();
    let link = pointer_of(&node.value).map(str::to_string);
    let kind = if link.is_some() {
        RowKind::Link
    } else if tag == "NOTE" {
        RowKind::Note
    } else if tags::is_event(tag) {
        if takes_value(tag) || !(node.value.is_empty() || node.value == "Y") { RowKind::Attribute } else { RowKind::Event }
    } else {
        return None;
    };
    let below = |n: &Node| n.children.iter().filter(|c| !matches!(c.tag.as_str(), "CONT" | "CONC")).count();
    let mut extra = 0;
    for child in &node.children {
        match child.tag.as_str() {
            "CONT" | "CONC" => {}
            "DATE" | "PLAC" => extra += below(child),
            "TYPE" if matches!(tag, "EVEN" | "FACT") => {}
            "SOUR" => {}
            _ => extra += 1,
        }
    }
    let value = match (&link, kind) {
        (Some(x), _) => match tree.get(x) {
            Some(r) if r.rtype == RecordType::Note => r.node.text(),
            _ => tree.title(x),
        },
        (None, RowKind::Event) => String::new(),
        _ => node.text(),
    };
    Some(Row {
        tag: tag.to_string(),
        nth,
        exists: true,
        label: row_label(tag, record, &node.child_text("TYPE")),
        kind,
        value,
        date: crate::date::for_input(&node.child_text("DATE")),
        place: node.child_text("PLAC"),
        sources: citations(tree, node),
        extra,
        link,
    })
}

fn empty_row(tag: &str, record: &str, nth: usize) -> Row {
    let kind = if tag == "NOTE" {
        RowKind::Note
    } else if takes_value(tag) {
        RowKind::Attribute
    } else {
        RowKind::Event
    };
    Row { tag: tag.to_string(), nth, label: tags::label(tag, record), kind, ..Row::default() }
}

fn read(tree: &Tree, xref: &str) -> Option<Fields> {
    let node = tree.node(xref)?;
    let person = tree.person(xref)?;
    let mut fields = Fields { sex: person.sex, ..Fields::default() };
    if let Some(name) = node.child("NAME") {
        let name = crate::model::parse_name(&name.text(), Some(name));
        fields.given = name.given;
        fields.surname = name.surname;
    }
    fields.name = sources_row(tree, node, "NAME", t!("Name"));
    fields.own = sources_row(tree, node, "", t!("Person"));
    fields.rows = FIXED.iter().map(|tag| empty_row(tag, "INDI", 0)).collect();
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for child in &node.children {
        let tag = child.tag.as_str();
        let count = seen.entry(tag).or_insert(0);
        let nth = *count;
        *count += 1;
        if matches!(tag, "SEX" | "FAMC" | "FAMS" | "SOUR" | "CHAN" | "CONT" | "CONC" | "") || (tag == "NAME" && nth == 0) {
            continue;
        }
        let fixed = FIXED.iter().position(|t| *t == tag).filter(|_| nth == 0);
        match (row_of(tree, child, "INDI", nth), fixed) {
            // A first occupation that points somewhere (unusual) stays a link among the rest.
            (Some(row), Some(i)) if row.kind != RowKind::Link => fields.rows[i] = row,
            (Some(row), _) => fields.rows.push(row),
            (None, _) => fields.hidden += 1,
        }
    }
    for (fam, _) in tree.partner_families(xref) {
        let row = tree.node(&fam).and_then(|n| n.child("MARR")).and_then(|m| row_of(tree, m, "FAM", 0)).unwrap_or_else(|| empty_row("MARR", "FAM", 0));
        fields.marriages.push(Marriage { fam, row });
    }
    Some(fields)
}

/// The form of the selected person: what the fields say now and what the tree said when
/// they were filled.
pub struct Form {
    xref: String,
    key: (u64, u64),
    now: Fields,
    orig: Fields,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Group {
    Name,
    /// The sources of the person as a whole.
    Own,
    Row(usize),
    Marriage(usize),
}

impl Form {
    fn dirty(&self) -> bool {
        self.now != self.orig
    }

    fn group_dirty(&self, group: Group) -> bool {
        match group {
            Group::Name => self.now.given != self.orig.given || self.now.surname != self.orig.surname || self.now.name != self.orig.name,
            Group::Own => self.now.own != self.orig.own,
            Group::Row(i) => self.now.rows.get(i) != self.orig.rows.get(i),
            Group::Marriage(i) => self.now.marriages.get(i) != self.orig.marriages.get(i),
        }
    }
}

/// Carries what was typed (`now` against `orig`) over to fields that were read again. A line
/// that was changed on both sides stays as it was read; the typed text is returned.
/// Gives the fields to show, the fields as the tree has them, and what was lost.
fn rebase(now: Fields, orig: &Fields, fresh: Fields) -> (Fields, Fields, Vec<String>) {
    let mut lost = Vec::new();
    let (mut shown, mut base) = (fresh.clone(), fresh);
    let mut text = |label: &str, typed: &str, before: &str, field: &mut String| {
        if typed != before && *field != typed {
            if *field == before { *field = typed.to_string() } else { lost.push(format!("{label} {}", tf!("„{typed}“"))) }
        }
    };
    text(t!("Vornamen"), &now.given, &orig.given, &mut shown.given);
    text(t!("Nachname"), &now.surname, &orig.surname, &mut shown.surname);
    if now.sex != orig.sex {
        shown.sex = now.sex;
    }
    let mut row = |typed: Row, before: &Row, field: Option<&mut Row>| {
        let said = |r: &Row| (r.value.clone(), r.date.clone(), r.place.clone(), r.sources.iter().map(|c| (c.source.clone(), c.said.clone())).collect::<Vec<_>>());
        if typed == *before {
            return;
        }
        match field {
            Some(field) if field == before => *field = typed,
            Some(field) if said(field) == said(&typed) => {}
            _ => {
                let words: Vec<&str> = [&typed.value, &typed.date, &typed.place].into_iter().chain(typed.sources.iter().flat_map(|c| [&c.said.page, &c.said.text])).map(|t| t.trim()).filter(|t| !t.is_empty()).collect();
                lost.push(format!("{} {}", if typed.label.is_empty() { t!("Quelle") } else { typed.label.as_str() }, tf!("„{typed}“", typed = words.join(", "))));
            }
        }
    };
    row(now.name, &orig.name, Some(&mut shown.name));
    row(now.own, &orig.own, Some(&mut shown.own));
    for (typed, before) in now.rows.into_iter().zip(&orig.rows) {
        match shown.rows.iter().position(|r| r.tag == typed.tag && r.nth == typed.nth) {
            // The other side added one as well: a second occupation, but not a second birth.
            Some(i) if !before.exists && shown.rows[i].exists && typed.has_content() && (&typed.value, &typed.date, &typed.place) != (&shown.rows[i].value, &shown.rows[i].date, &shown.rows[i].place) && !matches!(typed.tag.as_str(), "BIRT" | "DEAT") => {
                let nth = shown.rows.iter().filter(|r| r.tag == typed.tag).count();
                base.rows.push(Row { nth, ..before.clone() });
                shown.rows.push(Row { nth, ..typed });
            }
            Some(i) => row(typed, before, Some(&mut shown.rows[i])),
            // Added in the form only, not in the tree yet.
            None if !before.exists => {
                shown.rows.push(typed);
                base.rows.push(before.clone());
            }
            None => row(typed, before, None),
        }
    }
    for (typed, before) in now.marriages.into_iter().zip(&orig.marriages) {
        let field = shown.marriages.iter_mut().find(|m| m.fam == typed.fam).map(|m| &mut m.row);
        row(typed.row, &before.row, field);
    }
    (shown, base, lost)
}

fn write_row(fact: &mut Node, row: &Row, old: &Row, sticky: Option<&str>, eol: Eol) {
    if row.value != old.value {
        edit::set_part(fact, Part::Value, &row.value, eol);
    }
    if row.date != old.date {
        edit::set_part(fact, Part::Date, &row.date, eol);
    }
    if row.place != old.place {
        edit::set_part(fact, Part::Place, &row.place, eol);
    }
    // A source for new entries belongs to what was entered, not to a page number corrected.
    let entered = row.value != old.value || row.date != old.date || row.place != old.place;
    if let (Some(source), true, true) = (sticky, entered, row.has_content()) {
        edit::cite(fact, source, eol);
    }
    for (nth, (now, before)) in row.sources.iter().zip(&old.sources).enumerate() {
        if now.said != before.said {
            if let Some(citation) = edit::fact_mut(fact, "SOUR", nth) {
                edit::set_citation_text(citation, &before.said, &now.said, eol);
            }
        }
    }
}

/// Writes one changed row into its record. An existing line is changed where it stands (and
/// removed if nothing is left of it), a new one is added. Returns false if nothing was done.
fn apply_row(node: &mut Node, row: &Row, old: &Row, sticky: Option<&str>, eol: Eol) -> bool {
    if row == old {
        return false;
    }
    if matches!(row.tag.as_str(), "" | "NAME") {
        let Some(fact) = edit::fact_mut(node, &row.tag, row.nth) else { return false };
        write_row(fact, row, old, None, eol);
        true
    } else if row.exists {
        let Some(pos) = edit::fact_position(node, &row.tag, row.nth) else { return false };
        write_row(&mut node.children[pos], row, old, sticky, eol);
        if edit::is_empty_fact(&node.children[pos]) {
            node.children.remove(pos);
        }
        true
    } else if row.has_content() {
        let pos = edit::insert_fact(node, &row.tag, eol);
        write_row(&mut node.children[pos], row, old, sticky, eol);
        true
    } else {
        false
    }
}

/// Writes what differs between `orig` and `now` into the person's record. Returns the names
/// of what was changed.
fn apply_person(node: &mut Node, orig: &Fields, now: &Fields, sticky: Option<&str>, eol: Eol) -> Vec<String> {
    let mut what = Vec::new();
    if now.given != orig.given || now.surname != orig.surname {
        edit::set_name(node, &now.given, &now.surname, eol);
        if let (Some(source), Some(name)) = (sticky, edit::fact_mut(node, "NAME", 0)) {
            edit::cite(name, source, eol);
        }
        what.push(t!("Name").to_string());
    }
    if now.sex != orig.sex {
        edit::set_sex(node, now.sex, eol);
        what.push(t!("Geschlecht").to_string());
    }
    // Lines that are there first and from the back, so that a line that is removed or added
    // does not move the ones still to come.
    if apply_row(node, &now.name, &orig.name, None, eol) && !what.iter().any(|w| w == "Name") {
        what.push(t!("Name").to_string());
    }
    if apply_row(node, &now.own, &orig.own, None, eol) {
        what.push(t!("Quelle zur Person").to_string());
    }
    let mut pairs: Vec<(&Row, &Row)> = now.rows.iter().zip(orig.rows.iter()).collect();
    pairs.sort_by_key(|(row, _)| (!row.exists, std::cmp::Reverse(edit::fact_position(node, &row.tag, row.nth))));
    for (row, old) in pairs {
        if apply_row(node, row, old, sticky, eol) {
            what.push(row.label.clone());
        }
    }
    what
}

// ----- entering somebody new -----

/// The form for a person that does not exist yet.
pub struct Draft {
    pub target: PersonTarget,
    pub new: NewPerson,
    /// What the form started with; anything else was typed.
    start: NewPerson,
    /// The sex was chosen by hand or follows from the relation; a guess must not change it.
    sex_fixed: bool,
}

impl Draft {
    pub fn new(target: PersonTarget, new: NewPerson) -> Draft {
        let sex_fixed = new.sex != Sex::Unknown;
        Draft { target, start: new.clone(), new, sex_fixed }
    }

    fn typed(&self) -> bool {
        let texts = |n: &NewPerson| [&n.given, &n.surname, &n.birth_date, &n.birth_place, &n.death_date, &n.death_place].map(|t| t.trim().to_string());
        let now = texts(&self.new);
        now != texts(&self.start) && now.iter().any(|t| !t.is_empty())
    }
}

/// The row below the children of a family: one more child with every press of Enter.
#[derive(Clone, Default)]
struct ChildRow {
    given: String,
    sex: Sex,
    sex_fixed: bool,
    date: String,
    place: String,
}

type OpenCitation = (String, String, usize, usize);

pub struct Workspace {
    pub selected: Option<String>,
    /// Generations of ancestors shown.
    pub up: usize,
    pub siblings: bool,
    zoom: f32,
    offset: Vec2,
    /// The view follows the tree (fits it) until the user moves or zooms it.
    auto: bool,
    fitted: Option<(Rect, Vec2)>,
    /// The next fit shows everybody, however small the boxes get.
    fit_all: bool,
    key: String,
    visible: Vec<String>,
    form: Option<Form>,
    pub draft: Option<Draft>,
    child_rows: HashMap<String, ChildRow>,
    /// The field that gets the keyboard in the next frame.
    focus: Option<Id>,
    /// "Source for new entries": cited for everything that is entered while it is set.
    pub sticky: Option<String>,
    /// Sources cited last, newest first: offered first for the next fact.
    recent: Vec<String>,
    /// The citation whose page and words are shown: record, tag, number of the line, number
    /// of the citation below it.
    open_citation: Option<OpenCitation>,
    /// The column shows the GEDCOM text of a record instead of the fields.
    raw: bool,
    /// The record shown as text, if it is not the person itself but one of its families.
    raw_record: Option<String>,
    /// The column with the fields is folded away.
    pub folded: bool,
    /// Whether the window had the keyboard in the last frame.
    window_active: bool,
    /// Where the boxes of the persons were drawn last (corner within the canvas, zoom).
    shown: HashMap<String, (Vec2, f32)>,
    /// The tree is moving to a new middle: start time and where the boxes come from.
    glide: Option<(f64, HashMap<String, (Vec2, f32)>)>,
}

impl Default for Workspace {
    fn default() -> Self {
        Workspace {
            selected: None,
            up: 2,
            siblings: true,
            zoom: 1.0,
            offset: Vec2::ZERO,
            auto: true,
            fitted: None,
            fit_all: false,
            key: String::new(),
            visible: Vec::new(),
            form: None,
            draft: None,
            child_rows: HashMap::new(),
            focus: None,
            sticky: None,
            recent: Vec::new(),
            open_citation: None,
            raw: false,
            raw_record: None,
            folded: false,
            window_active: true,
            shown: HashMap::new(),
            glide: None,
        }
    }
}

impl Workspace {
    /// Forgets what belongs to the person shown (not the zoom or the source for new entries).
    pub fn reset(&mut self) {
        self.form = None;
        self.draft = None;
        self.child_rows.clear();
        self.focus = None;
        self.open_citation = None;
        self.raw_record = None;
    }

    /// The tree is fitted again to its part of the window.
    pub fn refit(&mut self) {
        self.auto = true;
        self.fitted = None;
    }

    /// Remembers a source that was cited, to offer it first next time.
    fn used_source(&mut self, source: &str) {
        self.recent.retain(|s| s != source);
        self.recent.insert(0, source.to_string());
        self.recent.truncate(5);
    }

    pub fn shows(&self, xref: &str) -> bool {
        self.visible.iter().any(|v| v == xref)
    }
}

fn field_id(xref: &str, group: &str, nth: usize, field: &str) -> Id {
    Id::unique(("entry", xref, group, nth, field))
}

fn draft_id(field: &str) -> Id {
    Id::unique(("draft", field))
}

fn child_id(key: &str, field: &str) -> Id {
    Id::unique(("child", key, field))
}

/// Fill and border of a person's box.
fn box_colors(sex: Sex, dark: bool) -> (Color32, Color32) {
    match (sex, dark) {
        (Sex::Male, false) => (Color32::from_rgb(222, 235, 250), Color32::from_rgb(118, 158, 208)),
        (Sex::Male, true) => (Color32::from_rgb(34, 50, 74), Color32::from_rgb(84, 122, 172)),
        (Sex::Female, false) => (Color32::from_rgb(252, 229, 236), Color32::from_rgb(214, 140, 166)),
        (Sex::Female, true) => (Color32::from_rgb(72, 38, 52), Color32::from_rgb(166, 96, 122)),
        (_, false) => (Color32::from_gray(238), Color32::from_gray(160)),
        (_, true) => (Color32::from_gray(52), Color32::from_gray(112)),
    }
}

fn one_line(painter: &egui::Painter, text: &str, font: FontId, color: Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    painter.layout_job(job)
}

const ADD_HINT: &str = mark!("Eine neue Person anlegen oder eine vorhandene wählen");

fn label_cell(ui: &mut egui::Ui, text: &str) {
    let width = label_width(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 22.0), Sense::hover());
    let color = ui.visuals().weak_text_color();
    let line = one_line(ui.painter(), text, FontId::proportional(13.0), color, width);
    let cut = line.elided;
    ui.painter().galley(pos2(rect.left(), rect.center().y - line.size().y / 2.0), line, color);
    if cut {
        response.on_hover_text(text);
    }
}

/// Width of the labels in front of the fields: as wide as the longest in this language.
fn label_width(ui: &egui::Ui) -> f32 {
    let labels = [t!("Vornamen"), t!("Nachname"), t!("Geschlecht"), t!("Beruf"), t!("Heirat"), t!("Geboren"), t!("Gestorben")];
    let widest = labels.iter().map(|l| ui.painter().layout_no_wrap(l.to_string(), FontId::proportional(13.0), Color32::PLACEHOLDER).size().x).fold(0.0, f32::max);
    widest.ceil().clamp(LABEL_W, LABEL_W * 1.6)
}

fn text_field(ui: &mut egui::Ui, id: Id, name: &str, value: &mut String, width: f32, hint: &str) -> egui::Response {
    let response = ui.add(egui::TextEdit::singleline(value).id(id).hint_text(hint).desired_width(width));
    response.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, name));
    remember_focus(ui, &response);
    response
}

/// Notes that the keyboard is in a field of the entry form (not in the search, say).
fn remember_focus(ui: &egui::Ui, field: &egui::Response) {
    if field.has_focus() {
        ui.data_mut(|d| d.insert_temp(Id::unique("entry-focus"), field.id));
    }
}

/// The sex as four buttons in a row. Returns true if one was clicked.
fn sex_buttons(ui: &mut egui::Ui, value: &mut Sex) -> bool {
    let mut clicked = false;
    ui.spacing_mut().item_spacing.x = 4.0;
    for (sex, label) in [(Sex::Male, t!("männlich")), (Sex::Female, t!("weiblich")), (Sex::Other, t!("divers")), (Sex::Unknown, "?")] {
        let button = ui.add(egui::Button::selectable(*value == sex, label)).on_hover_text(sex.label());
        button.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, *value == sex, sex.label()));
        if button.clicked() {
            *value = sex;
            clicked = true;
        }
    }
    clicked
}

/// Name with life dates; a click selects the person in the tree.
fn person_chip(ui: &mut egui::Ui, tree: &Tree, xref: &str, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let sex = tree.person(xref).map(|p| p.sex).unwrap_or_default();
        let (rect, _) = ui.allocate_exact_size(vec2(8.0, 14.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 3.5, style::sex_color(sex, ui.visuals().dark_mode));
        if ui.link(widgets::shorten(&tree.person_name(xref), 34)).clicked() {
            actions.push(Action::Select(xref.to_string()));
        }
        let span = tree.lifespan(xref);
        if !span.is_empty() {
            ui.label(RichText::new(span).weak());
        }
    });
}

/// What the rows of the form need from the app.
struct Env<'a> {
    tree: &'a Tree,
    places: &'a [String],
    sticky: Option<&'a str>,
    /// Sources to offer first.
    recent: &'a [String],
    open: &'a mut Option<OpenCitation>,
    actions: &'a mut Vec<Action>,
    /// The row the keyboard is in.
    busy: Option<Group>,
}

/// Least width of the labels in front of the fields.
const LABEL_W: f32 = 76.0;

/// t!("+ Quelle"): offers the sources used last and the list of all. `cite` makes the action for
/// the chosen source, `pick` the one that opens the list.
fn add_source(ui: &mut egui::Ui, tree: &Tree, recent: &[String], used: &[Citation], text: &str, name: &str, actions: &mut Vec<Action>, cite: impl Fn(String) -> Action, pick: PickTarget) {
    let response = ui.add(egui::Button::new(RichText::new(text).small().color(ui.visuals().weak_text_color())).frame(false));
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let response = response.on_hover_text(if used.is_empty() { t!("Angeben, woher das stammt: Buch, Urkunde, Grabstein, Erzählung …") } else { t!("Noch eine Quelle für dieselbe Angabe") });
    let offered: Vec<&String> = recent.iter().filter(|s| tree.get(s).is_some_and(|r| r.rtype == RecordType::Source) && !used.iter().any(|c| c.source.as_ref() == Some(s))).collect();
    let pick = Action::Pick { rtype: RecordType::Source, target: pick };
    if offered.is_empty() {
        if response.clicked() {
            actions.push(pick);
        }
        return;
    }
    egui::Popup::menu(&response).show(|ui| {
        ui.set_min_width(230.0);
        for source in offered {
            if ui.button(widgets::shorten(&tree.title(source), 42)).clicked() {
                actions.push(cite(source.clone()));
            }
        }
        ui.separator();
        if ui.button(t!("Andere Quelle …")).on_hover_text(t!("Alle Quellen des Stammbaums; dort lässt sich auch eine neue anlegen.")).clicked() {
            actions.push(pick);
        }
    });
}

/// The sources of a fact, right below it: one line each, a click opens page and words.
fn source_lines(ui: &mut egui::Ui, env: &mut Env<'_>, record: &str, group: Group, row: &mut Row, indent: f32) {
    if row.sources.is_empty() && !(row.exists || row.has_content()) {
        return;
    }
    let (tag, nth, name) = (row.tag.clone(), row.nth, tf!("Quelle angeben: {}", row.label));
    let add = |ui: &mut egui::Ui, env: &mut Env<'_>, text: &str, used: &[Citation]| {
        let cite = |source: String| Action::Cite { record: record.to_string(), tag: tag.clone(), nth, source };
        let pick = PickTarget::Cite { record: record.to_string(), tag: tag.clone(), nth };
        add_source(ui, env.tree, env.recent, used, text, &name, env.actions, cite, pick);
    };
    ui.push_id(("sources", record, row.tag.clone(), row.nth), |ui| {
        let normal = ui.spacing().interact_size.y;
        ui.spacing_mut().interact_size.y = 14.0;
        if row.sources.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(indent);
                add(ui, env, t!("+ Quelle"), &[]);
            });
            return;
        }
        let last = row.sources.len() - 1;
        for i in 0..row.sources.len() {
            let here: OpenCitation = (record.to_string(), row.tag.clone(), row.nth, i);
            let open = env.open.as_ref() == Some(&here);
            ui.horizontal(|ui| {
                ui.add_space(indent);
                ui.spacing_mut().item_spacing.x = 5.0;
                let cited = &row.sources[i];
                let mut text = widgets::shorten(&cited.title, 30);
                if !cited.said.page.is_empty() && !open {
                    text = format!("{text}, {}", widgets::shorten(&cited.said.page, 16));
                }
                ui.label(RichText::new(t!("Quelle:")).small().weak());
                let link = ui.link(RichText::new(text).small());
                link.widget_info(|| WidgetInfo::labeled(Role::Button, true, tf!("Quelle zu {}: {}", row.label, cited.title)));
                let page = if cited.said.page.is_empty() { String::new() } else { format!(", {}", cited.said.page) };
                if link.on_hover_text(tf!("{}{page}\nKlick: Fundstelle und Wortlaut zeigen, ändern oder die Quelle entfernen", cited.title)).clicked() {
                    *env.open = if open { None } else { Some(here.clone()) };
                }
                if i == last {
                    add(ui, env, "+", &row.sources);
                }
            });
            if open {
                ui.spacing_mut().interact_size.y = normal;
                citation_fields(ui, env, record, group, row, i, indent);
                ui.spacing_mut().interact_size.y = 14.0;
            }
        }
    });
}

const QUALITY: [(&str, &str); 5] = [("", mark!("nicht bewertet")), ("3", mark!("Primärquelle")), ("2", mark!("Sekundärquelle")), ("1", mark!("fragwürdig")), ("0", mark!("unzuverlässig"))];

/// Page, words and quality of one citation.
fn citation_fields(ui: &mut egui::Ui, env: &mut Env<'_>, record: &str, group: Group, row: &mut Row, nth: usize, indent: f32) {
    let (tag, fact_nth, label) = (row.tag.clone(), row.nth, row.label.clone());
    let cited = &mut row.sources[nth];
    ui.horizontal(|ui| {
        ui.add_space(indent);
        egui::Frame::group(ui.style()).inner_margin(7.0).show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - 20.0);
                let page = ui.add(egui::TextEdit::singleline(&mut cited.said.page).id(field_id(record, &tag, fact_nth, &format!("page-{nth}"))).hint_text(t!("Fundstelle: Seite, Nummer …")).desired_width(f32::INFINITY));
                page.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, tf!("{label}: Fundstelle")));
                let words = ui.add(egui::TextEdit::multiline(&mut cited.said.text).id(field_id(record, &tag, fact_nth, &format!("words-{nth}"))).hint_text(t!("Wortlaut")).desired_rows(2).desired_width(f32::INFINITY));
                words.widget_info(|| WidgetInfo::labeled(Role::MultilineTextInput, true, tf!("{label}: Wortlaut")));
                if page.has_focus() || words.has_focus() {
                    env.busy = Some(group);
                }
                page.on_hover_text(t!("Wo es in der Quelle steht, etwa „S. 44, Nr. 3“ oder die Adresse des Digitalisats"));
                words.on_hover_text(t!("Was in der Quelle steht, Wort für Wort"));
                ui.horizontal_wrapped(|ui| {
                    let current = QUALITY.iter().find(|q| q.0 == cited.said.quality).map_or(cited.said.quality.as_str(), |q| tr(q.1)).to_string();
                    let combo = egui::ComboBox::from_id_salt("quality").selected_text(current).width(128.0).show_ui(ui, |ui| {
                        for (value, name) in QUALITY {
                            ui.selectable_value(&mut cited.said.quality, value.to_string(), tr(name));
                        }
                    });
                    combo.response.on_hover_text(t!("Wie verlässlich die Quelle für diese Angabe ist. Primär: beim Ereignis selbst aufgeschrieben, etwa ein Taufbuch.")).widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, tf!("{label}: Verlässlichkeit")));
                    if cited.extra > 0 {
                        ui.label(RichText::new(format!("+{}", cited.extra)).small().weak()).on_hover_text(t!("Weitere Zeilen zu dieser Quelle stehen unter „Alle Angaben“."));
                    }
                });
                ui.horizontal(|ui| {
                    if let Some(source) = &cited.source {
                        if ui.small_button(t!("Quelle öffnen")).on_hover_text(t!("Die Seite der Quelle: Titel, Archiv und alles, was sie belegt")).clicked() {
                            env.actions.push(Action::Go(View::Record(source.clone())));
                        }
                    }
                    if ui.small_button(t!("Entfernen")).on_hover_text(t!("Diese Quelle nur bei dieser Angabe wegnehmen. Die Quelle selbst bleibt im Stammbaum.")).clicked() {
                        env.actions.push(Action::Uncite { record: record.to_string(), tag: tag.clone(), nth: fact_nth, citation: nth });
                    }
                });
                if let Some(source) = &cited.source {
                    let mut keep = env.sticky == Some(source.as_str());
                    if ui.checkbox(&mut keep, RichText::new(t!("Für alle weiteren Eingaben")).small()).on_hover_text(t!("Alles, was du ab jetzt einträgst, bekommt diese Quelle – praktisch, wenn du ein Buch durcharbeitest. Unten steht, solange das gilt; dort lässt es sich auch beenden.")).changed() {
                        env.actions.push(Action::SetSticky(keep.then(|| source.clone())));
                    }
                }
            });
        });
    });
}

/// Date, "in" and place of one row. `prefix` leads the names of the fields ("Geburt" gives
/// "Geburt: Datum" and "Geburt: Ort").
fn date_and_place(ui: &mut egui::Ui, env: &mut Env<'_>, record: &str, group: Group, row: &mut Row, prefix: &str) {
    // A period ("von 1870 bis 1873") gets the room it needs.
    let text = ui.painter().layout_no_wrap(row.date.clone(), egui::TextStyle::Body.resolve(ui.style()), Color32::WHITE).size().x;
    let (date, taken) = widgets::typed_date_field(ui, field_id(record, &row.tag, row.nth, "date"), &tf!("{prefix}: Datum"), &mut row.date, (text + 14.0).clamp(92.0, 168.0));
    if date.has_focus() || taken {
        env.busy = Some(group);
    }
    ui.label(RichText::new(t!("in##vor dem Feld für den Ort")).weak());
    let extra = if row.extra > 0 { 24.0 } else { 0.0 };
    let width = (ui.available_width() - extra - 2.0 * ui.spacing().item_spacing.x - 8.0).max(60.0);
    let (place, picked) = widgets::place_field(ui, field_id(record, &row.tag, row.nth, "place"), &tf!("{prefix}: Ort"), &mut row.place, env.places, width);
    if place.has_focus() || picked {
        env.busy = Some(group);
    }
    remember_focus(ui, &date);
    remember_focus(ui, &place);
    if row.extra > 0 {
        ui.label(RichText::new(format!("+{}", row.extra)).small().weak()).on_hover_text(t!("Weitere Zeilen zu dieser Angabe (Alter, Ursache, Zeugen …) stehen unter „Alle Angaben“."));
    }
}

impl App {
    /// The person whose fields the workspace shows.
    pub fn shown_person(&self) -> Option<&str> {
        if !self.has_details() {
            return None;
        }
        self.ws.selected.as_deref().or(self.view_person()).filter(|x| !x.is_empty())
    }

    /// Whether the view has the column with the fields of a person on the right: the tree
    /// and every chart.
    pub(super) fn has_details(&self) -> bool {
        matches!(self.view, View::Workspace(_) | View::Chart(..) | View::Relation)
    }

    /// The person the view is about (the middle of the tree, the root of a chart).
    pub(super) fn view_person(&self) -> Option<&str> {
        match &self.view {
            View::Workspace(x) | View::Chart(_, x) => Some(x.as_str()),
            View::Relation => self.relation.0.as_deref(),
            _ => None,
        }
    }

    /// The view on the left, the fields of the chosen person in a column of fixed width on
    /// the right.
    pub(super) fn with_details(&mut self, ui: &mut egui::Ui, left: impl FnOnce(&mut App, &mut egui::Ui)) {
        let centre = self.view_person().filter(|x| self.tree.as_ref().is_some_and(|t| t.person(x).is_some())).map(str::to_string);
        let all = ui.available_rect_before_wrap();
        let folded = self.ws.folded;
        let split = if folded { all.right() - 8.0 } else { (all.right() - PANEL_W).max(all.left() + 200.0) };
        let (left_rect, right_rect) = (Rect::from_min_max(all.min, pos2(split - 10.0, all.bottom())), Rect::from_min_max(pos2(split, all.top()), all.max));
        ui.scope_builder(egui::UiBuilder::new().max_rect(left_rect), |ui| {
            ui.set_clip_rect(left_rect.intersect(ui.clip_rect()));
            left(self, ui);
        });
        ui.painter().vline(split - 5.0, all.y_range(), ui.visuals().widgets.noninteractive.bg_stroke);
        if !folded {
            ui.scope_builder(egui::UiBuilder::new().max_rect(right_rect), |ui| {
                ui.set_clip_rect(right_rect.intersect(ui.clip_rect()));
                self.entry_panel(ui, centre.as_deref());
            });
        }
        // The arrow on the line between both: more room for the drawing, or the fields back.
        let handle = Rect::from_center_size(pos2(split - 10.0, all.center().y), vec2(13.0, 46.0));
        let (name, hover) = if folded { (t!("Angaben einblenden"), t!("Die Angaben der Person wieder zeigen")) } else { (t!("Angaben ausblenden"), t!("Die Angaben ausblenden: mehr Platz für den Baum")) };
        let response = ui.interact(handle, Id::unique("fold-details"), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        let visuals = ui.style().interact(&response);
        ui.painter().rect(handle, 5.0, visuals.weak_bg_fill, ui.visuals().widgets.noninteractive.bg_stroke, egui::StrokeKind::Inside);
        widgets::arrow(ui.painter(), handle.center(), if folded { vec2(-1.0, 0.0) } else { vec2(1.0, 0.0) }, 4.0, visuals.text_color());
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if response.on_hover_text(hover).clicked() {
            self.actions.push(Action::FoldDetails(!folded));
        }
        ui.advance_cursor_after_rect(all);
    }

    fn prefilled(&self, target: &PersonTarget) -> NewPerson {
        let mut new = NewPerson::default();
        let Some(tree) = &self.tree else { return new };
        let surname_of = |x: &str| tree.person(x).and_then(|p| p.names.first()).map(|n| n.surname.clone()).unwrap_or_default();
        match target {
            PersonTarget::Relative { anchor, relation, family } => match relation {
                Relation::Father => {
                    new.sex = Sex::Male;
                    new.surname = surname_of(anchor);
                }
                Relation::Mother => new.sex = Sex::Female,
                Relation::Sibling => new.surname = surname_of(anchor),
                Relation::Child => {
                    let father = family.as_ref().and_then(|f| tree.family(f)).and_then(|f| f.husband.clone()).or_else(|| (tree.person(anchor).map(|p| p.sex) != Some(Sex::Male)).then(|| tree.partner_families(anchor).into_iter().find_map(|f| f.1)).flatten().filter(|p| tree.person(p).map(|p| p.sex) == Some(Sex::Male)));
                    new.surname = surname_of(father.as_deref().unwrap_or(anchor));
                }
                Relation::Partner => {
                    new.sex = match tree.person(anchor).map(|p| p.sex) {
                        Some(Sex::Male) => Sex::Female,
                        Some(Sex::Female) => Sex::Male,
                        _ => Sex::Unknown,
                    }
                }
            },
            PersonTarget::Family { fam, as_child: true } => {
                if let Some(father) = tree.family(fam).and_then(|f| f.husband.clone()) {
                    new.surname = surname_of(&father);
                }
            }
            _ => {}
        }
        new
    }

    /// Starts entering a new person: in the workspace next to the tree, elsewhere as a dialog.
    pub(super) fn start_person(&mut self, target: PersonTarget) {
        let new = self.prefilled(&target);
        if self.has_details() {
            self.ws.folded = false;
            self.ws.raw = false;
            self.ws.draft = Some(Draft::new(target, NewPerson { source: self.sticky_source(), ..new }));
            self.ws.focus = Some(draft_id("given"));
        } else {
            self.dialog = Some(super::Dialog::Person { target, new });
        }
    }

    /// The source for new entries, if it is set and still exists.
    pub(super) fn sticky_source(&self) -> Option<String> {
        let tree = self.tree.as_ref()?;
        self.ws.sticky.clone().filter(|s| tree.get(s).is_some_and(|r| r.rtype == RecordType::Source))
    }

    /// Writes what was typed into the form and not saved yet.
    /// Going to another program counts as leaving the row: what was typed is saved.
    pub(super) fn flush_when_window_is_left(&mut self, ctx: &egui::Context) {
        let (active, closing) = ctx.input(|i| (i.focused, i.viewport().close_requested()));
        if closing || (self.ws.window_active && !active) {
            self.flush_form();
        }
        self.ws.window_active = active;
    }

    /// The keyboard is in a field of the entry form, and everything in the form is saved.
    /// Then ⌘Z means the last change of the tree, not the letters in the field.
    pub(super) fn entry_is_saved(&self, ctx: &egui::Context) -> bool {
        let field: Option<Id> = ctx.data(|d| d.get_temp(Id::unique("entry-focus")));
        field.is_some() && ctx.memory(|m| m.focused()) == field && self.ws.form.as_ref().is_some_and(|f| !f.dirty()) && self.half_entered().is_none()
    }

    /// Somebody who was typed but not created yet: how to call them, and what creates them.
    pub(super) fn half_entered(&self) -> Option<(String, Action)> {
        if let Some(draft) = self.ws.draft.as_ref().filter(|d| d.typed()) {
            return Some((draft.new.display(), Action::AddPerson { target: draft.target.clone(), new: Some(draft.new.clone()), existing: None }));
        }
        let anchor = self.ws.form.as_ref()?.xref.clone();
        let (family, row) = self.ws.child_rows.iter().find(|(_, r)| !r.given.trim().is_empty() || !r.date.trim().is_empty())?;
        let name = if row.given.trim().is_empty() { t!("Das neue Kind").to_string() } else { row.given.trim().to_string() };
        Some((name, Action::AddChild { anchor, family: (!family.is_empty()).then(|| family.clone()) }))
    }

    /// Whether an action would throw away what is typed into the form of a new person.
    pub(super) fn drops_entry(&self, action: &Action) -> bool {
        match action {
            Action::Go(view) => *view != self.view,
            Action::Select(xref) => self.ws.draft.is_some() || self.shown_person() != Some(xref.as_str()),
            Action::PersonDialog(target) => self.ws.draft.as_ref().is_none_or(|d| d.target != *target),
            Action::Page(_) | Action::EditRaw(_) | Action::Back | Action::Forward | Action::OpenTree(_) | Action::Quit | Action::Delete(_) | Action::LoadDemo | Action::NewTree | Action::Import(_) | Action::LeaveEntry => true,
            _ => false,
        }
    }

    /// After the tree was read again: the form shows it, with what was typed in between.
    /// Returns what could not be kept because the same line was changed by the other side.
    pub(super) fn rebase_form(&mut self) -> Vec<String> {
        let (Some(tree), Some(form)) = (&self.tree, self.ws.form.take()) else { return Vec::new() };
        let Some(fresh) = read(tree, &form.xref) else { return if form.dirty() { vec![t!("die Person wurde gelöscht").to_string()] } else { Vec::new() } };
        let (now, orig, lost) = rebase(form.now, &form.orig, fresh);
        self.ws.form = Some(Form { xref: form.xref, key: (self.epoch, tree.generation), now, orig });
        lost
    }

    pub(super) fn flush_form(&mut self) {
        // Refused because another program was quicker: once more on what it left.
        for _ in 0..3 {
            if !self.flush_once() {
                return;
            }
            let lost = self.rebase_form();
            if !lost.is_empty() {
                self.error(tf!("Ein anderes Programm hat inzwischen dasselbe geändert. Deine Eingabe wurde nicht übernommen: {}", lost.join(", ")));
            }
        }
    }

    /// Returns true if the tree had been changed by another program and was read again.
    fn flush_once(&mut self) -> bool {
        let Some(form) = &mut self.ws.form else { return false };
        if !form.dirty() {
            return false;
        }
        // Whatever happens, the form is read again from the tree afterwards.
        form.key = (0, 0);
        let (xref, orig, now) = (form.xref.clone(), form.orig.clone(), form.now.clone());
        let sticky = self.sticky_source();
        let Some(tree) = &mut self.tree else { return false };
        let Some(node) = tree.node(&xref) else { return false };
        let eol = tree.info.eol;
        let name = tree.person_name(&xref);
        let mut saved: Vec<String> = Vec::new();
        let mut changed = node.clone();
        let what = apply_person(&mut changed, &orig, &now, sticky.as_deref(), eol);
        if !what.is_empty() {
            let label = tf!("{} geändert: {name}", what.join(", "));
            match edit::update_record(&self.store, tree, &xref, &label, |node, _| *node = changed) {
                Ok(true) => saved.extend(what),
                Ok(false) => {}
                Err(e) if e.is_stale() => return true,
                Err(e) => {
                    self.error(e.to_string());
                    return false;
                }
            }
        }
        for (marriage, old) in now.marriages.iter().zip(&orig.marriages) {
            let label = tf!("Heirat geändert: {}", tree.title(&marriage.fam));
            match edit::update_record(&self.store, tree, &marriage.fam, &label, |node, eol| {
                apply_row(node, &marriage.row, &old.row, sticky.as_deref(), eol);
            }) {
                Ok(true) => saved.push(t!("Heirat").to_string()),
                Ok(false) => {}
                Err(e) if e.is_stale() => return true,
                Err(e) => {
                    self.error(e.to_string());
                    return false;
                }
            }
        }
        if !saved.is_empty() {
            let text = tf!("Gesichert: {}", saved.join(", "));
            let rows = |f: &Fields| f.rows.iter().chain(f.marriages.iter().map(|m| &m.row)).map(|r| r.date.clone()).collect::<Vec<_>>();
            let before = rows(&orig);
            let odd = rows(&now).into_iter().find(|d| !before.contains(d) && !GedDate::parse(&crate::date::normalise_input(d)).is_real());
            match odd {
                Some(date) => self.error(format!("{text}. {date}: {}", tr(widgets::NO_DATE))),
                None => self.info(text),
            }
        }
        false
    }

    /// Cites a source for a line of a record and opens the citation for page and words.
    pub(super) fn cite(&mut self, record: &str, tag: &str, nth: usize, source: &str) {
        let Some(tree) = &mut self.tree else { return };
        let title = widgets::shorten(&tree.title(source), 40);
        let label = tf!("Quelle angegeben: {title}");
        let result = edit::update_record(&self.store, tree, record, &label, |node, eol| {
            if let Some(fact) = edit::fact_mut(node, tag, nth) {
                edit::cite(fact, source, eol);
            }
        });
        let position = tree.node(record).and_then(|n| edit::fact(n, tag, nth)).and_then(|f| f.children_of("SOUR").position(|c| c.pointer() == Some(source)));
        match result {
            Ok(changed) => {
                let Some(position) = position else { return };
                self.ws.used_source(source);
                self.ws.open_citation = Some((record.to_string(), tag.to_string(), nth, position));
                self.ws.focus = Some(field_id(record, tag, nth, &format!("page-{position}")));
                self.info(if changed { label } else { tf!("Diese Quelle ist hier schon angegeben: {title}") });
            }
            Err(e) => self.error(e.to_string()),
        }
    }

    /// Takes one citation away from a line of a record.
    pub(super) fn uncite(&mut self, record: &str, tag: &str, nth: usize, citation: usize) {
        let Some(tree) = &mut self.tree else { return };
        let result = edit::update_record(&self.store, tree, record, t!("Quelle bei einer Angabe entfernt"), |node, _| {
            if let Some(fact) = edit::fact_mut(node, tag, nth) {
                edit::remove_citation(fact, citation);
            }
        });
        self.ws.open_citation = None;
        match result {
            Ok(true) => self.info(t!("Quelle bei dieser Angabe entfernt. Mit „Rückgängig“ lässt sich das zurücknehmen.")),
            Ok(false) => {}
            Err(e) => self.error(e.to_string()),
        }
    }

    /// Notes that a person is dead when neither date nor place are known.
    pub(super) fn mark_dead(&mut self, person: &str) {
        let Some(tree) = &mut self.tree else { return };
        let eol = tree.info.eol;
        let result = edit::update_record(&self.store, tree, person, t!("Gestorben, Datum unbekannt"), |node, _| {
            if edit::fact_position(node, "DEAT", 0).is_none() {
                let pos = edit::insert_fact(node, "DEAT", eol);
                edit::set_part(&mut node.children[pos], Part::Value, "Y", eol);
            }
        });
        match result {
            Ok(true) => self.info(t!("Als gestorben vermerkt. Mit „Rückgängig“ lässt sich das zurücknehmen.")),
            Ok(false) => {}
            Err(e) => self.error(e.to_string()),
        }
    }

    pub(super) fn remove_fact(&mut self, record: &str, tag: &str, nth: usize) {
        let Some(tree) = &mut self.tree else { return };
        let label = tf!("{} entfernt: {}", tags::label(tag, "INDI"), tree.title(record));
        let result = edit::update_record(&self.store, tree, record, &label, |node, _| {
            if let Some(pos) = edit::fact_position(node, tag, nth) {
                node.children.remove(pos);
            }
        });
        match result {
            Ok(true) => self.info(tf!("{label}. Mit „Rückgängig“ lässt sich das zurücknehmen.")),
            Ok(false) => {}
            Err(e) => self.error(e.to_string()),
        }
    }

    /// Creates the child typed into the row below the children of a family.
    pub(super) fn add_child(&mut self, anchor: &str, family: Option<String>) {
        let key = family.clone().unwrap_or_default();
        let Some(row) = self.ws.child_rows.get(&key).cloned() else { return };
        if row.given.trim().is_empty() && row.date.trim().is_empty() {
            return;
        }
        let target = PersonTarget::Relative { anchor: anchor.to_string(), relation: Relation::Child, family: family.clone() };
        let mut new = self.prefilled(&target);
        new.given = row.given.clone();
        new.sex = row.sex;
        new.birth_date = row.date.clone();
        new.birth_place = row.place.clone();
        new.source = self.sticky_source();
        let Some(tree) = &mut self.tree else { return };
        match edit::add_relative(&self.store, tree, anchor, Relation::Child, edit::Who::New(&new), family.as_deref()) {
            Ok(child) => {
                // The place stays: brothers and sisters are mostly born in the same one.
                let next = ChildRow { place: row.place, ..ChildRow::default() };
                let key = family.or_else(|| tree.person(&child).and_then(|p| p.famc.first().cloned())).unwrap_or_default();
                let name = tree.person_name(&child);
                self.ws.child_rows.clear();
                self.ws.focus = Some(child_id(&key, "given"));
                self.ws.child_rows.insert(key, next);
                self.info(tf!("Kind angelegt: {name}"));
            }
            Err(e) => self.error(e.to_string()),
        }
    }

    pub(super) fn workspace_view(&mut self, ui: &mut egui::Ui, centre: &str) {
        let centre = self.tree.as_ref().and_then(|t| t.person(centre)).map(|_| centre.to_string());
        self.with_details(ui, |app, ui| {
            app.tree_toolbar(ui);
            app.tree_canvas(ui, centre.as_deref());
        });
    }

    fn tree_toolbar(&mut self, ui: &mut egui::Ui) {
        let ws = &mut self.ws;
        // Next to each other if there is room, else in two lines.
        let wide = ui.available_width() >= 470.0;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(t!("Ahnen")).weak());
            if ui.add_enabled(ws.up > 1, egui::Button::new("−")).on_hover_text(t!("Eine Generation Ahnen weniger zeigen")).on_disabled_hover_text(t!("Weniger geht nicht: Die Eltern sind immer da.")).clicked() {
                ws.up -= 1;
            }
            ui.label(format!("{}", ws.up));
            if ui.add_enabled(ws.up < 4, egui::Button::new("+")).on_hover_text(t!("Eine Generation Ahnen mehr zeigen")).on_disabled_hover_text(t!("Mehr Generationen zeigt die Ahnentafel unter „Diagramme“.")).clicked() {
                ws.up += 1;
            }
            ui.checkbox(&mut ws.siblings, t!("Geschwister##mehrere")).on_hover_text(t!("Die Geschwister der Person in der Mitte zeigen"));
            if !wide {
                ui.end_row();
            }
            ui.with_layout(UiLayout::right_to_left(Align::Center), |ui| {
                if ui.button(t!("Einpassen")).on_hover_text(t!("Alles zeigen, auch wenn es dafür klein wird")).clicked() {
                    ws.auto = true;
                    ws.fit_all = true;
                    ws.fitted = None;
                }
                if ui.button("+").on_hover_text(t!("Vergrößern")).clicked() {
                    ws.zoom = (ws.zoom * 1.2).min(2.5);
                    ws.auto = false;
                }
                ui.label(RichText::new(format!("{:.0} %", ws.zoom * 100.0)).weak());
                if ui.button("−").on_hover_text(t!("Verkleinern")).clicked() {
                    ws.zoom = (ws.zoom / 1.2).max(0.3);
                    ws.auto = false;
                }
                widgets::help(ui, t!("Klick: Angaben der Person zeigen\nDoppelklick: Person in die Mitte holen\nRechte Maustaste: weitere Möglichkeiten\nZiehen: verschieben\n⌘ + Scrollen oder zwei Finger: vergrößern"));
            });
        });
        ui.add_space(2.0);
    }

    fn tree_canvas(&mut self, ui: &mut egui::Ui, centre: Option<&str>) {
        let Some(tree) = &self.tree else { return };
        let ws = &mut self.ws;
        let actions = &mut self.actions;
        let layout = layout(tree, centre, ws.up, ws.siblings);
        ws.visible = layout.persons().map(str::to_string).collect();
        let selected = ws.selected.clone().filter(|s| tree.person(s).is_some()).or_else(|| centre.map(str::to_string));
        let dark = ui.visuals().dark_mode;

        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = response.rect;
        painter.rect_filled(rect, 6.0, ui.visuals().extreme_bg_color);
        let mut bounds = layout.bounds();
        let key = format!("{}|{}|{}", centre.unwrap_or(""), ws.up, ws.siblings);
        let now = ui.input(|i| i.time);
        if ws.key != key {
            // Another person in the middle (or more of the tree): the boxes that stay glide
            // to their new places, so the eye can follow what happens.
            if !ws.key.is_empty() && !ws.shown.is_empty() {
                ws.glide = Some((now, std::mem::take(&mut ws.shown)));
            }
            ws.key = key;
            ws.auto = true;
            ws.fit_all = false;
        }
        if ws.auto && rect.width() > 40.0 && ws.fitted != Some((bounds, rect.size())) {
            ws.fitted = Some((bounds, rect.size()));
            let room = rect.size() - vec2(36.0, 36.0);
            // Brothers and sisters are in the picture as long as the boxes stay easy to read.
            let wide = layout.bounds_with_siblings();
            if ws.fit_all || (room.x / wide.width()).min(room.y / wide.height()) >= 0.72 {
                bounds = wide;
            }
            ws.zoom = (room.x / bounds.width()).min(room.y / bounds.height()).clamp(if ws.fit_all { 0.05 } else { 0.55 }, 1.0);
            let size = bounds.size() * ws.zoom;
            ws.offset = rect.size() / 2.0 - bounds.center().to_vec2() * ws.zoom;
            // A tree too large for the window keeps the person in the middle in view.
            if size.x > room.x {
                ws.offset.x = rect.width() / 2.0 - BOX_W / 2.0 * ws.zoom;
            }
            if size.y > room.y {
                ws.offset.y = rect.height() / 2.0 - BOX_H / 2.0 * ws.zoom;
            }
        }
        if response.dragged() {
            ws.offset += response.drag_delta();
            ws.auto = false;
            ws.glide = None;
        }
        if let Some(pointer) = response.hover_pos() {
            let (scroll, factor) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
            if factor != 1.0 {
                let new = (ws.zoom * factor).clamp(0.3, 2.5);
                let at = (pointer - rect.min - ws.offset) / ws.zoom;
                ws.offset = pointer - rect.min - at * new;
                ws.zoom = new;
                ws.auto = false;
            } else if scroll != Vec2::ZERO {
                ws.offset += scroll;
                ws.auto = false;
            }
        }
        // How far the glide has come: 0 at the start, 1 at the end (slow – fast – slow).
        let progress = ws.glide.as_ref().map(|(start, _)| (((now - *start) / GLIDE_SECONDS) as f32).clamp(0.0, 1.0)).map(|t| t * t * (3.0 - 2.0 * t));
        if progress.is_some_and(|p| p >= 1.0) {
            ws.glide = None;
        } else if progress.is_some() {
            ui.ctx().request_repaint();
        }
        let from = ws.glide.take();
        let arriving = progress.filter(|_| from.is_some()).unwrap_or(1.0);
        let mut shown = HashMap::new();
        let (zoom, origin) = (ws.zoom, rect.min + ws.offset);
        let at = |x: f32, y: f32| Pos2::new(origin.x + x * zoom, origin.y + y * zoom);
        // What is new in the picture (lines, boxes that were not there) fades in.
        let line = Stroke::new((1.2 * zoom).max(0.8), (if dark { Color32::from_gray(120) } else { Color32::from_gray(150) }).gamma_multiply(arriving));
        for points in &layout.lines {
            painter.line(points.iter().map(|p| at(p.0, p.1)).collect(), line);
        }
        let weak = ui.visuals().weak_text_color();
        let text = ui.visuals().text_color();
        for (x, y, label) in &layout.labels {
            painter.text(at(*x, *y), Align2::LEFT_CENTER, label, FontId::proportional(10.5 * zoom), weak.gamma_multiply(arriving));
        }
        let accent = ui.visuals().hyperlink_color;
        for (i, slot) in layout.slots.iter().enumerate() {
            let target = at(slot.x, slot.y);
            // A person who was in the picture before comes from there; everything else fades in.
            let came_from = match (&slot.kind, &from) {
                (SlotKind::Person(xref), Some((_, before))) => before.get(xref),
                _ => None,
            };
            let (corner, zoom, alpha) = match came_from {
                Some((old, old_zoom)) => (rect.min + *old + (target - rect.min - *old) * arriving, old_zoom + (zoom - old_zoom) * arriving, 1.0),
                None => (target, zoom, arriving),
            };
            let r = Rect::from_min_size(corner, vec2(BOX_W, BOX_H) * zoom);
            if let SlotKind::Person(xref) = &slot.kind {
                shown.insert(xref.clone(), (corner - rect.min, zoom));
            }
            if !rect.intersects(r) {
                continue;
            }
            let (text, weak, accent) = (text.gamma_multiply(alpha), weak.gamma_multiply(alpha), accent.gamma_multiply(alpha));
            let hit = ui.interact(r.intersect(rect), Id::unique(("tree-box", i)), Sense::click());
            match &slot.kind {
                SlotKind::Person(xref) => {
                    let name = tree.person_name(xref);
                    let span = tree.lifespan(xref);
                    hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{name} {span}").trim()));
                    let (fill, stroke) = box_colors(tree.person(xref).map(|p| p.sex).unwrap_or_default(), dark);
                    let (fill, stroke) = (fill.gamma_multiply(alpha), stroke.gamma_multiply(alpha));
                    painter.rect_filled(r, 5.0 * zoom, fill);
                    let is_selected = selected.as_deref() == Some(xref.as_str());
                    let border = if is_selected { Stroke::new(2.2, accent) } else { Stroke::new(if hit.hovered() { 1.6 } else { 1.0 }, stroke) };
                    painter.rect_stroke(r, 5.0 * zoom, border, egui::StrokeKind::Inside);
                    let is_centre = centre == Some(xref.as_str());
                    let font = if is_centre { style::bold(12.5 * zoom) } else { style::semibold(12.5 * zoom) };
                    let width = (BOX_W - 16.0) * zoom;
                    let galley = one_line(&painter, &name, font, text, width);
                    let top = if span.is_empty() { r.center().y - galley.size().y / 2.0 } else { r.top() + 6.0 * zoom };
                    painter.galley(pos2(r.left() + 8.0 * zoom, top), galley, text);
                    if !span.is_empty() {
                        let galley = one_line(&painter, &span, FontId::proportional(11.0 * zoom), weak, width);
                        painter.galley(pos2(r.left() + 8.0 * zoom, r.bottom() - 6.0 * zoom - galley.size().y), galley, weak);
                    }
                    // A small arrow: there is more family in this direction.
                    let arrow = |tip: Pos2, direction: f32| {
                        let s = 4.0 * zoom;
                        painter.add(egui::Shape::convex_polygon(vec![tip, tip + vec2(-s, -s * direction), tip + vec2(s, -s * direction)], stroke, Stroke::NONE));
                    };
                    if slot.more_up {
                        arrow(r.center_top() - vec2(0.0, 7.0 * zoom), -1.0);
                    }
                    if slot.more_down {
                        arrow(r.center_bottom() + vec2(0.0, 7.0 * zoom), 1.0);
                    }
                    if hit.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if hit.double_clicked() {
                        actions.push(Action::Go(View::Workspace(xref.clone())));
                    } else if hit.clicked() {
                        actions.push(Action::Select(xref.clone()));
                    }
                    hit.context_menu(|ui| {
                        if ui.button(t!("In die Mitte holen")).on_hover_text(t!("Den Stammbaum um diese Person zeigen (Doppelklick)")).clicked() {
                            actions.push(Action::Go(View::Workspace(xref.clone())));
                        }
                        if ui.button(t!("Alle Angaben")).on_hover_text(t!("Die ganze Seite der Person: jede Zeile, Notizen, Medien, Löschen")).clicked() {
                            actions.push(Action::Page(xref.clone()));
                        }
                        ui.separator();
                        for kind in ChartKind::ALL {
                            if ui.button(kind.label()).clicked() {
                                actions.push(Action::Go(View::Chart(kind, xref.clone())));
                            }
                        }
                    });
                }
                SlotKind::Add { target, label, hint } => {
                    hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, hint.as_str()));
                    let active = hit.hovered() || ws.draft.as_ref().is_some_and(|d| d.target == *target);
                    if active {
                        painter.rect_filled(r, 5.0 * zoom, ui.visuals().faint_bg_color);
                    }
                    let color = if active { accent } else { weak };
                    let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                    painter.extend(egui::Shape::dashed_line(&corners, Stroke::new(1.0, color), 5.0 * zoom, 4.0 * zoom));
                    painter.text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(12.0 * zoom), color);
                    if hit.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if hit.clicked() {
                        actions.push(Action::PersonDialog(target.clone()));
                    }
                    hit.on_hover_text(hint.as_str());
                }
            }
        }
        ws.shown = shown;
        ws.glide = from;
    }

    fn entry_panel(&mut self, ui: &mut egui::Ui, centre: Option<&str>) {
        // A dialog that was just closed still holds the keyboard in this frame: wait for it.
        if self.ws.focus.is_some() && !ui.memory(|m| m.allows_interaction(ui.layer_id())) {
            ui.ctx().request_repaint();
        } else if let Some(id) = self.ws.focus.take() {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let sticky = self.sticky_source();
        ui.with_layout(UiLayout::bottom_up(Align::LEFT), |ui| {
            if let Some(source) = &sticky {
                self.sticky_row(ui, source);
                ui.separator();
            }
            ui.with_layout(UiLayout::top_down(Align::LEFT), |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.add_space(6.0);
                    if self.ws.draft.is_some() {
                        self.draft_form(ui);
                    } else {
                        self.person_form(ui, centre, sticky.as_deref());
                    }
                    ui.add_space(12.0);
                });
            });
        });
    }

    /// Only while a source is kept for everything that is entered: says so, always in view.
    fn sticky_row(&mut self, ui: &mut egui::Ui, source: &str) {
        let Some(tree) = &self.tree else { return };
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 4.0, widgets::ACCENT);
            ui.label(t!("Neue Angaben bekommen:"));
            ui.with_layout(UiLayout::right_to_left(Align::Center), |ui| {
                if ui.small_button(t!("Beenden")).on_hover_text(t!("Neue Angaben ab jetzt ohne diese Quelle eintragen. Was schon belegt ist, bleibt belegt.")).clicked() {
                    self.actions.push(Action::SetSticky(None));
                }
                ui.with_layout(UiLayout::left_to_right(Align::Center), |ui| {
                    let title = tree.title(source);
                    ui.add(egui::Label::new(RichText::new(&title).font(style::semibold(13.0))).truncate()).on_hover_text(title);
                });
            });
        });
    }

    /// The form for somebody new: a relative of the person in the tree, or a first person.
    fn draft_form(&mut self, ui: &mut egui::Ui) {
        let Some(tree) = &self.tree else { return };
        let Some(draft) = &mut self.ws.draft else { return };
        let actions = &mut self.actions;
        let places: &[String] = self.cache.place_ranked.get_or_insert_with(|| ranked_places(tree));
        let title = match &draft.target {
            PersonTarget::Standalone => t!("Neue Person").to_string(),
            PersonTarget::Relative { anchor, relation, .. } => tf!("{} von {}", relation.label(), tree.person_name(anchor)),
            PersonTarget::Family { fam, as_child } => tf!("{} in Familie {}", if *as_child { t!("Kind") } else { t!("Partner") }, tree.title(fam)),
        };
        ui.label(RichText::new(widgets::shorten(&title, 44)).font(style::semibold(16.0)));
        ui.add_space(6.0);
        let new = &mut draft.new;
        // Enter creates the person only while one of these fields has (or just had) the keyboard.
        let touched = std::cell::Cell::new(false);
        let note = |r: &egui::Response| touched.set(touched.get() || r.has_focus() || r.lost_focus());
        ui.horizontal(|ui| {
            label_cell(ui, t!("Vornamen"));
            let field = text_field(ui, draft_id("given"), t!("Vornamen"), &mut new.given, ui.available_width() - 16.0, "");
            if field.changed() && !draft.sex_fixed {
                new.sex = edit::guess_sex(tree, &new.given);
            }
            note(&field);
        });
        ui.horizontal(|ui| {
            label_cell(ui, t!("Nachname"));
            note(&text_field(ui, draft_id("surname"), t!("Nachname"), &mut new.surname, ui.available_width() - 16.0, ""));
        });
        ui.horizontal(|ui| {
            label_cell(ui, t!("Geschlecht"));
            if sex_buttons(ui, &mut new.sex) {
                draft.sex_fixed = true;
            }
        });
        for (label, prefix, date, place) in [(t!("Geboren"), t!("Geburt"), &mut new.birth_date, &mut new.birth_place), (t!("Gestorben"), t!("Tod"), &mut new.death_date, &mut new.death_place)] {
            ui.horizontal(|ui| {
                label_cell(ui, label);
                let (field, taken) = widgets::typed_date_field(ui, draft_id(&format!("{prefix}-date")), &tf!("{prefix}: Datum"), date, 92.0);
                note(&field);
                touched.set(touched.get() || taken);
                ui.label(RichText::new(t!("in##vor dem Feld für den Ort")).weak());
                let width = (ui.available_width() - 16.0).max(60.0);
                let (field, picked) = widgets::place_field(ui, draft_id(&format!("{prefix}-place")), &tf!("{prefix}: Ort"), place, places, width);
                note(&field);
                touched.set(touched.get() || picked);
            });
        }
        // Where it is known from: the source is cited for birth and death.
        ui.horizontal(|ui| {
            label_cell(ui, t!("Quelle"));
            match new.source.clone().filter(|s| tree.get(s).is_some()) {
                Some(source) => {
                    let title = tree.title(&source);
                    ui.label(widgets::shorten(&title, 32)).on_hover_text(title);
                    if ui.small_button("×").on_hover_text(t!("Ohne diese Quelle anlegen")).clicked() {
                        new.source = None;
                    }
                }
                None => add_source(ui, tree, &self.ws.recent, &[], t!("+ Quelle"), t!("Quelle angeben: neue Person"), actions, Action::DraftSource, PickTarget::Draft),
            }
        });

        // Somebody with this name may be in the tree already.
        let (given, surname) = (fold(new.given.trim()), fold(new.surname.trim()));
        if given.chars().count() >= 2 && surname.chars().count() >= 2 {
            let same: Vec<&str> = tree
                .of_type(RecordType::Individual)
                .map(|r| r.xref())
                .filter(|x| tree.person(x).is_some_and(|p| p.names.iter().any(|n| fold(&n.surname) == surname && fold(&n.given).starts_with(&given))))
                .take(4)
                .collect();
            if !same.is_empty() {
                ui.add_space(6.0);
                ui.label(RichText::new(t!("Schon im Stammbaum?")).small().weak());
                for xref in same {
                    ui.horizontal(|ui| {
                        ui.label(format!("{} {}", widgets::shorten(&tree.person_name(xref), 28), tree.lifespan(xref)));
                        match &draft.target {
                            PersonTarget::Standalone => {
                                if ui.small_button(t!("zeigen")).on_hover_text(t!("Zu dieser Person gehen; hier wird dann niemand angelegt")).clicked() {
                                    actions.push(Action::Go(View::Workspace(xref.to_string())));
                                }
                            }
                            target => {
                                if ui.small_button(t!("verknüpfen")).on_hover_text(t!("Diese Person nehmen, statt eine neue anzulegen")).clicked() {
                                    actions.push(Action::AddPerson { target: target.clone(), new: None, existing: Some(xref.to_string()) });
                                }
                            }
                        }
                    });
                }
            }
        }
        ui.add_space(10.0);
        let enter = touched.get() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        // With a dialog open (the picker, a question) the key belongs to that.
        let escape = self.dialog.is_none() && ui.input(|i| i.key_pressed(egui::Key::Escape));
        let mut close = false;
        ui.horizontal(|ui| {
            if ui.button(RichText::new(t!("Anlegen")).strong()).on_hover_text(t!("Eingabetaste")).clicked() || enter {
                actions.push(Action::AddPerson { target: draft.target.clone(), new: Some(new.clone()), existing: None });
            }
            if ui.button(t!("Abbrechen")).on_hover_text(t!("Niemanden anlegen (Esc)")).clicked() {
                close = true;
            }
            // Escape may be meant for a list or a menu: it asks if something was typed.
            if escape {
                actions.push(Action::LeaveEntry);
            }
        });
        if draft.target != PersonTarget::Standalone {
            ui.add_space(4.0);
            if ui.link(t!("Vorhandene Person wählen …")).clicked() {
                actions.push(Action::Pick { rtype: RecordType::Individual, target: PickTarget::Person(draft.target.clone()) });
            }
        }
        if close {
            self.ws.draft = None;
        }
    }

    /// The fields of the selected person and its family.
    fn person_form(&mut self, ui: &mut egui::Ui, centre: Option<&str>, sticky: Option<&str>) {
        let key = self.cache.key;
        let Some(tree) = &self.tree else { return };
        let ws = &mut self.ws;
        let Some(xref) = ws.selected.clone().filter(|s| tree.person(s).is_some()).or_else(|| centre.map(str::to_string)) else {
            if tree.count(RecordType::Individual) > 0 {
                ui.label(RichText::new(t!("Niemand gewählt")).font(style::semibold(16.0)));
                ui.add_space(4.0);
                ui.label(t!("Ein Klick auf eine Person im Diagramm zeigt hier ihre Angaben."));
                return;
            }
            ui.label(RichText::new(t!("Noch niemand im Stammbaum")).font(style::semibold(16.0)));
            ui.add_space(4.0);
            ui.label(t!("Mit einem Klick auf das leere Kästchen legst du die erste Person an. Danach wachsen von ihr aus Eltern, Partner und Kinder."));
            return;
        };
        // The form follows the tree: it is read again whenever the tree changed.
        if !ws.form.as_ref().is_some_and(|f| f.xref == xref && f.key == key) {
            let Some(mut fields) = read(tree, &xref) else { return };
            let mut orig = fields.clone();
            // Rows that were added and are still empty stay.
            if let Some(old) = ws.form.take().filter(|f| f.xref == xref) {
                for row in old.now.rows.into_iter().skip(FIXED.len()).filter(|r| !r.exists && !r.has_content()) {
                    let nth = fields.rows.iter().filter(|r| r.tag == row.tag).count();
                    let row = Row { nth, ..row };
                    fields.rows.push(row.clone());
                    orig.rows.push(row);
                }
            }
            ws.form = Some(Form { xref: xref.clone(), key, now: fields, orig });
        }
        let Some(form) = &mut ws.form else { return };
        let places: &[String] = self.cache.place_ranked.get_or_insert_with(|| ranked_places(tree));
        let recent: Vec<String> = sticky.map(str::to_string).into_iter().chain(ws.recent.iter().filter(|s| Some(s.as_str()) != sticky).cloned()).collect();
        let mut env = Env { tree, places, sticky, recent: &recent, open: &mut ws.open_citation, actions: &mut self.actions, busy: None };
        let now = &mut form.now;

        ui.allocate_ui_with_layout(vec2(ui.available_width() - 12.0, 24.0), UiLayout::right_to_left(Align::Center), |ui| {
            if ui.selectable_label(ws.raw, RichText::new("GEDCOM").small()).on_hover_text(t!("Zeigt statt der Felder den Datensatz so, wie er in der GEDCOM-Datei steht")).clicked() {
                ws.raw = !ws.raw;
                env.actions.push(Action::Flush);
            }
            ui.with_layout(UiLayout::left_to_right(Align::Center), |ui| {
                let (name, span) = (tree.person_name(&xref), tree.lifespan(&xref));
                let room = (ui.available_width() - span.chars().count() as f32 * 8.0 - 10.0).max(80.0);
                ui.scope(|ui| {
                    ui.set_max_width(room);
                    ui.add(egui::Label::new(RichText::new(name.as_str()).font(style::bold(17.0))).truncate()).on_hover_text(name.as_str());
                });
                ui.label(RichText::new(span).weak());
            });
        });
        ui.horizontal_wrapped(|ui| {
            match &self.view {
                View::Chart(kind, _) => {
                    if ui.add_enabled(centre != Some(xref.as_str()), egui::Button::new(t!("Als Ausgangsperson"))).on_hover_text(t!("Das Diagramm von dieser Person aus zeigen")).on_disabled_hover_text(t!("Das Diagramm geht schon von dieser Person aus.")).clicked() {
                        env.actions.push(Action::Go(View::Chart(*kind, xref.clone())));
                    }
                    if ui.button(t!("Im Stammbaum")).on_hover_text(t!("Diese Person im Stammbaum zeigen")).clicked() {
                        env.actions.push(Action::Go(View::Workspace(xref.clone())));
                    }
                }
                View::Relation => {
                    if ui.button(t!("Im Stammbaum")).on_hover_text(t!("Diese Person im Stammbaum zeigen")).clicked() {
                        env.actions.push(Action::Go(View::Workspace(xref.clone())));
                    }
                }
                _ => {
                    if ui.add_enabled(centre != Some(xref.as_str()), egui::Button::new(t!("In die Mitte"))).on_hover_text(t!("Den Stammbaum um diese Person zeigen")).on_disabled_hover_text(t!("Diese Person ist schon in der Mitte.")).clicked() {
                        env.actions.push(Action::Go(View::Workspace(xref.clone())));
                    }
                }
            }
            if ui.button(t!("Alle Angaben")).on_hover_text(t!("Die ganze Seite der Person: jede Zeile, Notizen, Medien, Löschen")).clicked() {
                env.actions.push(Action::Page(xref.clone()));
            }
        });
        ui.add_space(6.0);
        if ws.raw {
            raw_text(ui, tree, &xref, &mut ws.raw_record, env.actions);
            return;
        }

        ui.horizontal(|ui| {
            label_cell(ui, t!("Vornamen"));
            if text_field(ui, field_id(&xref, "NAME", 0, "given"), t!("Vornamen"), &mut now.given, ui.available_width() - 16.0, "").has_focus() {
                env.busy = Some(Group::Name);
            }
        });
        ui.horizontal(|ui| {
            label_cell(ui, t!("Nachname"));
            if text_field(ui, field_id(&xref, "NAME", 0, "surname"), t!("Nachname"), &mut now.surname, ui.available_width() - 16.0, "").has_focus() {
                env.busy = Some(Group::Name);
            }
        });
        let indent = label_width(ui) + ui.spacing().item_spacing.x;
        source_lines(ui, &mut env, &xref, Group::Name, &mut now.name, indent);
        ui.horizontal(|ui| {
            label_cell(ui, t!("Geschlecht"));
            sex_buttons(ui, &mut now.sex);
        });
        for (i, (label, prefix)) in [(t!("Geboren"), t!("Geburt")), (t!("Gestorben"), t!("Tod"))].into_iter().enumerate() {
            ui.horizontal(|ui| {
                let row = &now.rows[i];
                // Known to be dead, but not when or where.
                if i == 1 && row.exists && !row.has_content() {
                    label_cell(ui, t!("† ohne Datum"));
                } else {
                    label_cell(ui, label);
                }
                date_and_place(ui, &mut env, &xref, Group::Row(i), &mut now.rows[i], prefix);
            });
            source_lines(ui, &mut env, &xref, Group::Row(i), &mut now.rows[i], indent);
        }
        ui.horizontal(|ui| {
            label_cell(ui, t!("Beruf"));
            if text_field(ui, field_id(&xref, "OCCU", 0, "value"), t!("Beruf"), &mut now.rows[2].value, ui.available_width() - 16.0, "").has_focus() {
                env.busy = Some(Group::Row(2));
            }
        });
        // When and where, as soon as there is an occupation.
        if now.rows[2].exists || now.rows[2].has_content() {
            ui.horizontal(|ui| {
                ui.add_space(indent);
                date_and_place(ui, &mut env, &xref, Group::Row(2), &mut now.rows[2], t!("Beruf"));
            });
            source_lines(ui, &mut env, &xref, Group::Row(2), &mut now.rows[2], indent);
        }

        // Everything else that is known about the person.
        let mut remove_draft = None;
        for (i, row) in now.rows.iter_mut().enumerate().skip(FIXED.len()) {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(widgets::shorten(&row.label, 30)).font(style::semibold(13.0)));
                ui.with_layout(UiLayout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("×").on_hover_text(tf!("{} entfernen", row.label)).clicked() {
                        if row.exists {
                            env.actions.push(Action::RemoveFact { record: xref.clone(), tag: row.tag.clone(), nth: row.nth });
                        } else {
                            remove_draft = Some(i);
                        }
                    }
                });
            });
            let name = row.label.clone();
            match row.kind {
                RowKind::Link => {
                    let target = row.link.clone().unwrap_or_default();
                    if ui.link(widgets::shorten(&row.value, 110)).on_hover_text(t!("Öffnen")).clicked() {
                        env.actions.push(Action::Go(View::Record(target)));
                    }
                }
                RowKind::Note => {
                    let field = ui.add(egui::TextEdit::multiline(&mut row.value).id(field_id(&xref, &row.tag, row.nth, "value")).desired_rows(2).desired_width(ui.available_width() - 16.0));
                    field.widget_info(|| WidgetInfo::labeled(Role::MultilineTextInput, true, name.as_str()));
                    if field.has_focus() {
                        env.busy = Some(Group::Row(i));
                    }
                }
                RowKind::Attribute | RowKind::Event => {
                    if row.kind == RowKind::Attribute && text_field(ui, field_id(&xref, &row.tag, row.nth, "value"), &name, &mut row.value, ui.available_width() - 16.0, "").has_focus() {
                        env.busy = Some(Group::Row(i));
                    }
                    ui.horizontal(|ui| date_and_place(ui, &mut env, &xref, Group::Row(i), row, &name));
                }
            }
            if row.kind != RowKind::Link || !row.sources.is_empty() {
                source_lines(ui, &mut env, &xref, Group::Row(i), row, 0.0);
            }
        }
        if let Some(i) = remove_draft {
            now.rows.remove(i);
            form.orig.rows.remove(i);
        }
        let now = &mut form.now;
        // Sources for the person as a whole.
        if !now.own.sources.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new(t!("Quellen zur Person")).font(style::semibold(13.0)));
            source_lines(ui, &mut env, &xref, Group::Own, &mut now.own, 0.0);
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let more = ui.menu_button(t!("+ Angabe"), |ui| {
                for tag in ["BAPM", "CHR", "RESI", "OCCU", "BURI", "RELI", "EDUC", "CONF", "EMIG", "IMMI", "TITL", "NOTE"] {
                    if ui.button(tags::label(tag, "INDI")).clicked() {
                        // A second occupation only if the first one is filled in.
                        let first_free = now.rows.iter().position(|r| r.tag == tag && !r.exists);
                        let (nth, field) = match first_free {
                            Some(i) => (now.rows[i].nth, now.rows[i].kind),
                            None => {
                                let row = empty_row(tag, "INDI", now.rows.iter().filter(|r| r.tag == tag).count());
                                now.rows.push(row.clone());
                                form.orig.rows.push(row.clone());
                                (row.nth, row.kind)
                            }
                        };
                        ws.focus = Some(field_id(&xref, tag, nth, if field == RowKind::Event { "date" } else { "value" }));
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button(t!("Quelle zur Person")).on_hover_text(t!("Eine Quelle, die die Person als Ganzes belegt, nicht eine einzelne Angabe")).clicked() {
                    env.actions.push(Action::Pick { rtype: RecordType::Source, target: PickTarget::Cite { record: xref.clone(), tag: String::new(), nth: 0 } });
                }
                if !now.rows[1].exists && !now.rows[1].has_content() && ui.button(t!("Gestorben, Datum unbekannt")).on_hover_text(t!("Festhalten, dass die Person nicht mehr lebt, auch wenn sonst nichts darüber bekannt ist")).clicked() {
                    env.actions.push(Action::MarkDead(xref.clone()));
                }
            });
            more.response.on_hover_text(t!("Noch etwas über die Person: Taufe, Wohnort, Ausbildung, Notiz …"));
            if now.hidden > 0 {
                let lines = tn!(now.hidden, "1 weitere Zeile", "{n} weitere Zeilen", n = now.hidden);
                ui.label(RichText::new(tf!("{lines} unter „Alle Angaben“")).small().weak());
            }
        });

        // The family: parents, brothers and sisters, partners and children.
        ui.add_space(10.0);
        ui.separator();
        let add = |relation: Relation, family: Option<&str>| Action::PersonDialog(PersonTarget::Relative { anchor: xref.clone(), relation, family: family.map(str::to_string) });
        let heading = |ui: &mut egui::Ui, text: &str| {
            ui.add_space(4.0);
            ui.label(RichText::new(text).small().weak());
        };
        heading(ui, t!("Eltern"));
        let parents = tree.parent_families(&xref).into_iter().next();
        let fam = parents.as_ref().map(|p| p.0.as_str());
        let (father, mother) = parents.as_ref().map(|p| (p.1.clone(), p.2.clone())).unwrap_or_default();
        for (person, relation) in [(&father, Relation::Father), (&mother, Relation::Mother)] {
            match person {
                Some(p) => person_chip(ui, tree, p, env.actions),
                None => {
                    if ui.small_button(format!("+ {}", relation.label())).on_hover_text(tr(ADD_HINT)).clicked() {
                        env.actions.push(add(relation, fam));
                    }
                }
            }
        }
        let siblings: Vec<String> = fam.and_then(|f| tree.family(f)).map(|f| f.children.iter().filter(|c| **c != xref).cloned().collect()).unwrap_or_default();
        heading(ui, t!("Geschwister##mehrere"));
        for sibling in &siblings {
            person_chip(ui, tree, sibling, env.actions);
        }
        if ui.small_button(t!("+ Geschwister")).on_hover_text(tr(ADD_HINT)).clicked() {
            env.actions.push(add(Relation::Sibling, fam));
        }

        let families = tree.partner_families(&xref);
        for (i, (fam, partner)) in families.iter().enumerate() {
            heading(ui, if i == 0 { t!("Partner") } else { t!("Weitere Ehe oder Partnerschaft") });
            match partner {
                Some(p) => person_chip(ui, tree, p, env.actions),
                None => {
                    if ui.small_button(t!("+ Partner")).on_hover_text(tr(ADD_HINT)).clicked() {
                        env.actions.push(Action::PersonDialog(PersonTarget::Family { fam: fam.clone(), as_child: false }));
                    }
                }
            }
            if let Some(marriage) = now.marriages.get_mut(i) {
                ui.horizontal(|ui| {
                    label_cell(ui, t!("Heirat"));
                    date_and_place(ui, &mut env, fam, Group::Marriage(i), &mut marriage.row, t!("Heirat"));
                });
                source_lines(ui, &mut env, fam, Group::Marriage(i), &mut marriage.row, indent);
            }
            let children = tree.family(fam).map(|f| f.children.clone()).unwrap_or_default();
            heading(ui, &match children.len() {
                0 => t!("Kinder").to_string(),
                n => tn!(n, "1 Kind", "{n} Kinder"),
            });
            for child in &children {
                person_chip(ui, tree, child, env.actions);
            }
            child_row(ui, &mut env, &mut ws.child_rows, &xref, Some(fam));
        }
        if families.is_empty() {
            heading(ui, t!("Kinder"));
            child_row(ui, &mut env, &mut ws.child_rows, &xref, None);
        }
        ui.add_space(6.0);
        if ui.small_button(if families.is_empty() { t!("+ Partner") } else { t!("+ Weiterer Partner") }).on_hover_text(tr(ADD_HINT)).clicked() {
            env.actions.push(add(Relation::Partner, None));
        }

        // Typed and left: save. A row that still has the keyboard waits.
        if form.dirty() && !env.busy.is_some_and(|g| form.group_dirty(g)) {
            env.actions.push(Action::Flush);
        }
    }
}

/// The GEDCOM text of the person or of one of the families it belongs to.
fn raw_text(ui: &mut egui::Ui, tree: &Tree, person: &str, shown: &mut Option<String>, actions: &mut Vec<Action>) {
    let mut records: Vec<(String, String, String)> = vec![(person.to_string(), t!("Person").to_string(), tree.person_name(person))];
    records.extend(tree.parent_families(person).into_iter().map(|f| (f.0.clone(), t!("Elternfamilie").to_string(), tree.title(&f.0))));
    records.extend(tree.partner_families(person).into_iter().map(|f| (f.0.clone(), t!("Eigene Familie").to_string(), tree.title(&f.0))));
    let current = shown.clone().filter(|x| records.iter().any(|r| r.0 == *x)).unwrap_or_else(|| person.to_string());
    ui.horizontal_wrapped(|ui| {
        for (xref, label, title) in &records {
            if ui.selectable_label(*xref == current, format!("{label} {xref}")).on_hover_text(title.as_str()).clicked() {
                *shown = Some(xref.clone());
            }
        }
    });
    let Some(node) = tree.node(&current) else { return };
    let text: String = crate::gedcom::lines(&crate::gedcom::write_record(node)).map(|(line, _)| format!("{line}\n")).collect();
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if ui.small_button(t!("Kopieren")).on_hover_text(t!("Den Text in die Zwischenablage legen")).clicked() {
            ui.ctx().copy_text(text.clone());
            actions.push(Action::Info(t!("GEDCOM-Text kopiert.").into()));
        }
        if ui.small_button(t!("Bearbeiten …")).on_hover_text(t!("Den Text auf der Seite des Datensatzes ändern")).clicked() {
            actions.push(Action::EditRaw(current.clone()));
        }
    });
    ui.add_space(4.0);
    let label = ui.add(egui::Label::new(RichText::new(text.trim_end()).monospace().size(12.0)).wrap().selectable(true));
    label.widget_info(|| WidgetInfo::labeled(Role::Label, true, text.as_str()));
}

/// The places of the tree, the most used first.
fn ranked_places(tree: &Tree) -> Vec<String> {
    let mut list: Vec<(usize, String)> = crate::places::places(tree).into_iter().map(|p| (p.uses.len(), p.full)).collect();
    list.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    list.into_iter().map(|p| p.1).collect()
}

/// One more child: given names, date and place of birth, sex – Enter adds the child and
/// empties the row for the next one.
fn child_row(ui: &mut egui::Ui, env: &mut Env<'_>, rows: &mut HashMap<String, ChildRow>, anchor: &str, family: Option<&str>) {
    let key = family.unwrap_or("");
    let row = rows.entry(key.to_string()).or_default();
    let mut used = false;
    ui.horizontal(|ui| {
        let given = text_field(ui, child_id(key, "given"), t!("Neues Kind: Vornamen"), &mut row.given, 96.0, t!("Neues Kind …")).on_hover_text(t!("Vornamen, Geburtsdatum und Ort eintippen, dann Eingabetaste: Das Kind wird angelegt, und die Zeile ist frei für das nächste."));
        if given.changed() && !row.sex_fixed {
            row.sex = edit::guess_sex(env.tree, &row.given);
        }
        used |= given.has_focus() || given.lost_focus();
        let (date, taken) = widgets::typed_date_field(ui, child_id(key, "date"), t!("Neues Kind: Geburtsdatum"), &mut row.date, 76.0);
        used |= date.has_focus() || date.lost_focus() || taken;
        let width = (ui.available_width() - 2.0 * 24.0 - 2.0 * ui.spacing().item_spacing.x - 16.0).max(50.0);
        let (place, picked) = widgets::place_field(ui, child_id(key, "place"), t!("Neues Kind: Geburtsort"), &mut row.place, env.places, width);
        used |= place.has_focus() || place.lost_focus() || picked;
        for (sex, letter, name) in [(Sex::Male, t!("m##männlich"), t!("Neues Kind: männlich")), (Sex::Female, t!("w##weiblich"), t!("Neues Kind: weiblich"))] {
            let button = ui.add(egui::Button::selectable(row.sex == sex, letter)).on_hover_text(sex.label());
            button.widget_info(|| WidgetInfo::selected(Role::Button, true, row.sex == sex, name));
            if button.clicked() {
                row.sex = if row.sex == sex { Sex::Unknown } else { sex };
                row.sex_fixed = true;
            }
        }
    });
    if used && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        env.actions.push(Action::AddChild { anchor: anchor.to_string(), family: family.map(str::to_string) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree_from(text: &str) -> Tree {
        let store = crate::store::Store::open_in_memory().unwrap();
        let id = store.import("t", "T", text.as_bytes(), "").unwrap().tree_id;
        store.load(id).unwrap()
    }

    fn demo() -> Tree {
        tree_from(std::str::from_utf8(crate::ui::DEMO_GEDCOM).unwrap())
    }

    fn slot_of<'a>(layout: &'a Layout, xref: &str) -> &'a Slot {
        layout.slots.iter().find(|s| s.kind == SlotKind::Person(xref.to_string())).unwrap_or_else(|| panic!("no box for {xref}"))
    }

    #[test]
    fn the_tree_around_a_person() {
        let tree = demo();
        let karl = "I10";
        let layout = layout(&tree, Some(karl), 2, true);
        let centre = slot_of(&layout, karl);
        assert_eq!((centre.x, centre.y), (0.0, 0.0));
        // Parents one row up, left and right of the middle; their parents next to each other above.
        let (father, mother) = (tree.father(karl).unwrap(), tree.mother(karl).unwrap());
        let (f, m) = (slot_of(&layout, &father), slot_of(&layout, &mother));
        assert_eq!(f.y, -(BOX_H + V_GAP));
        assert_eq!((f.x + m.x) / 2.0, 0.0);
        assert_eq!(m.x - f.x, 2.0 * SLOT);
        let grandfather = slot_of(&layout, &tree.father(&father).unwrap());
        assert_eq!(grandfather.y, -2.0 * (BOX_H + V_GAP));
        // The partner to the right, the children below, and an empty box after the last child.
        let (fam, partner) = tree.partner_families(karl).into_iter().next().unwrap();
        assert_eq!(slot_of(&layout, &partner.unwrap()).x, BOX_W + PAIR_GAP);
        let children = tree.family(&fam).unwrap().children.clone();
        assert!(!children.is_empty());
        for child in &children {
            assert_eq!(slot_of(&layout, child).y, BOX_H + V_GAP + 8.0);
        }
        let adds: Vec<&str> = layout.slots.iter().filter_map(|s| if let SlotKind::Add { label, .. } = &s.kind { Some(label.as_str()) } else { None }).collect();
        assert!(adds.contains(&"+ Kind") && adds.contains(&"+ Geschwister"), "{adds:?}");
        // Nothing overlaps.
        for (i, a) in layout.slots.iter().enumerate() {
            for b in &layout.slots[i + 1..] {
                assert!((a.x - b.x).abs() >= BOX_W || (a.y - b.y).abs() >= BOX_H, "{a:?} and {b:?} overlap");
            }
        }
        // Without brothers and sisters and with one more generation the tree is still sound.
        let wide = super::layout(&tree, Some(karl), 3, false);
        assert!(wide.persons().count() >= layout.persons().count() - tree.family(&tree.parent_families(karl)[0].0).unwrap().children.len());
        assert!(!wide.slots.iter().any(|s| matches!(&s.kind, SlotKind::Add { label, .. } if label == "+ Geschwister")));
    }

    #[test]
    fn an_empty_tree_offers_the_first_person() {
        let tree = tree_from("0 HEAD\n1 CHAR UTF-8\n0 TRLR\n");
        let layout = layout(&tree, None, 2, true);
        assert_eq!(layout.slots.len(), 1);
        assert!(matches!(&layout.slots[0].kind, SlotKind::Add { target: PersonTarget::Standalone, .. }));
    }

    #[test]
    fn somebody_alone_gets_boxes_for_everybody() {
        let tree = tree_from("0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Eva /Muster/\n1 SEX F\n0 TRLR\n");
        let layout = layout(&tree, Some("I1"), 2, true);
        let mut adds: Vec<&str> = layout.slots.iter().filter_map(|s| if let SlotKind::Add { label, .. } = &s.kind { Some(label.as_str()) } else { None }).collect();
        adds.sort();
        assert_eq!(adds, ["+ Geschwister", "+ Kind", "+ Mutter", "+ Partner", "+ Vater"]);
    }

    #[test]
    fn the_form_reads_and_writes_a_person() {
        let tree = demo();
        let fields = read(&tree, "I1").unwrap();
        assert_eq!((fields.given.as_str(), fields.surname.as_str(), fields.sex), ("Johann", "Baumgartner", Sex::Male));
        assert_eq!((fields.rows[0].date.as_str(), fields.rows[0].place.as_str()), ("12.3.1795", "Linz, Oberösterreich, Österreich"));
        assert_eq!(fields.rows[0].sources.iter().map(|c| c.source.as_deref()).collect::<Vec<_>>(), [Some("S1")]);
        assert_eq!(fields.rows[0].extra, 0, "page and quality hang below the source, not below the birth");
        assert_eq!(fields.rows[2].value, "Webermeister");
        let labels: Vec<&str> = fields.rows.iter().skip(3).map(|r| r.label.as_str()).collect();
        assert_eq!(labels, ["Religion", "Notiz"]);
        assert_eq!(fields.rows[4].kind, RowKind::Link);

        // Change the death, clear the religion, add a burial: only these lines change.
        let node = tree.node("I1").unwrap();
        let mut now = fields.clone();
        let mut orig = fields.clone();
        now.rows[1].date = "4.11.1862".into();
        now.rows[3].value.clear();
        let burial = Row { place: "Linz".into(), ..empty_row("BURI", "INDI", 0) };
        orig.rows.push(empty_row("BURI", "INDI", 0));
        now.rows.push(burial);
        let mut changed = node.clone();
        let what = apply_person(&mut changed, &orig, &now, Some("S2"), tree.info.eol);
        assert_eq!(what.len(), 3);
        let (before, after) = (crate::gedcom::write_record(node), crate::gedcom::write_record(&changed));
        let expected = before
            .replace("2 DATE 3 NOV 1862\n2 PLAC Linz, Oberösterreich, Österreich\n", "2 DATE 4 NOV 1862\n2 PLAC Linz, Oberösterreich, Österreich\n2 SOUR @S2@\n")
            .replace("1 RELI römisch-katholisch\n", "1 BURI\n2 PLAC Linz\n2 SOUR @S2@\n");
        assert_eq!(after, expected);
        // Nothing typed: nothing changes.
        let mut same = node.clone();
        assert!(apply_person(&mut same, &fields, &fields, Some("S2"), tree.info.eol).is_empty());
        assert_eq!(&same, node);
    }
    /// The longest run of lines both texts share, in order.
    fn common_lines(a: &[&str], b: &[&str]) -> usize {
        let mut row = vec![0usize; b.len() + 1];
        for x in a {
            let mut diagonal = 0;
            for (j, y) in b.iter().enumerate() {
                let above = row[j + 1];
                row[j + 1] = if x == y { diagonal + 1 } else { above.max(row[j]) };
                diagonal = above;
            }
        }
        row[b.len()]
    }

    /// Every person of the real files (read from their place, skipped if they are missing):
    /// the form shows them without changing anything, and one typed field changes only its
    /// own lines.
    #[test]
    fn the_form_leaves_real_records_alone() {
        let files = crate::testdata::real_files();
        let mut persons = 0;
        for file in files {
            let Ok(bytes) = std::fs::read(file) else {
                eprintln!("skipped: a file cannot be read");
                continue;
            };
            let store = crate::store::Store::open_in_memory().unwrap();
            let id = store.import("t", "T", &bytes, "").unwrap().tree_id;
            let tree = store.load(id).unwrap();
            let xrefs: Vec<String> = tree.of_type(crate::model::RecordType::Individual).map(|r| r.xref().to_string()).collect();
            for xref in xrefs {
                persons += 1;
                let node = tree.node(&xref).unwrap();
                let fields = read(&tree, &xref).unwrap();
                let before = crate::gedcom::write_record(node);
                let mut same = node.clone();
                assert!(apply_person(&mut same, &fields, &fields, Some("S1"), tree.info.eol).is_empty(), "{xref}: nothing typed");
                assert_eq!(crate::gedcom::write_record(&same), before, "{xref}: untouched");
                // The dates are shown so that typing them again gives the same line.
                for row in fields.rows.iter().chain(fields.marriages.iter().map(|m| &m.row)).filter(|r| !r.date.is_empty()) {
                    let fact = match fields.marriages.iter().find(|m| std::ptr::eq(&m.row, row)) {
                        Some(m) => edit::fact_position(tree.node(&m.fam).unwrap(), &row.tag, row.nth).map(|i| &tree.node(&m.fam).unwrap().children[i]),
                        None => edit::fact_position(node, &row.tag, row.nth).map(|i| &node.children[i]),
                    };
                    assert_eq!(crate::date::normalise_input(&row.date), fact.unwrap().child_text("DATE"), "{xref} {}", row.tag);
                }
                // A new death place and another occupation.
                let mut now = fields.clone();
                now.rows[1].place = "Prüfort".into();
                now.rows[2].value = "Prüfberuf".into();
                let mut changed = node.clone();
                apply_person(&mut changed, &fields, &now, None, tree.info.eol);
                let after = crate::gedcom::write_record(&changed);
                let (a, b): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
                let kept = common_lines(&a, &b);
                assert!(a.len() - kept <= 2, "{xref}: at most the old place and the old occupation go");
                assert!(b.len() - kept <= 3, "{xref}: at most DEAT, PLAC and OCCU are new");
                assert!(after.contains("2 PLAC Prüfort") && after.contains("1 OCCU Prüfberuf"), "{xref}");
            }
        }
        eprintln!("{persons} persons checked");
    }

}
