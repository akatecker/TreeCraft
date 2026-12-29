//! Who belongs to the picture: the relatives as a tree of units (a person with partners,
//! below it the next step of kinship), the life situation of each of them at the point in
//! time, and the rules that leave out whom the person does not know (any more).

use std::collections::HashSet;

use super::data::{self, DAYS_PER_YEAR, Dt};
use super::texts::Rel;
use super::{Role, State};
use crate::model::{Sex, Tree};
use crate::relation::{self, Path, Step};

/// Without a date of death a person counts as presumably dead from this age.
const PRESUMED_DEAD_AGE: i32 = 90;
/// The dead stay in the picture for this many years.
pub(super) const RECENT_YEARS: i32 = 10;
/// Grandparents the person has known at least up to this age count as formative …
const MEMORY_AGE: i32 = 5;
/// … as long as their death is not longer ago than this.
const FORMATIVE_YEARS: i32 = 25;
/// Partners (and their family) appear this many years before the wedding or the first child.
const PARTNER_LEAD_YEARS: f64 = 1.0;
/// Without any date of a partnership: it began when the younger partner was this old.
const PARTNER_AGE_ESTIMATE: f64 = 25.0;
/// Events after the death tell no place of residence.
pub(super) const POSTMORTEM: [&str; 4] = ["BURI", "CREM", "PROB", "WILL"];

/// The signs for marriage and divorce (as elsewhere in TreeCraft).
pub(super) const MARRIED: &str = "∞";
pub(super) const DIVORCED: &str = "o|o";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    Blood,
    Spouse,
}

/// The main branches around the person, clockwise from the top.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Branch {
    None,
    Mother,
    Spouse,
    Child,
    Sibling,
    Father,
}

/// A person with the way from the starting person.
#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub xref: String,
    /// Persons and families on the way, starting with the starting person.
    nodes: Vec<String>,
    kind: Kind,
    pub role: Role,
    ring: u8,
    /// 0 = father's side, 1 = mother's side.
    side: Option<u8>,
    /// For relatives by marriage: the marriage through which they belong to the family.
    family: Option<String>,
    /// For the family of a partner: the partner.
    via: Option<String>,
    /// The person the relation is named after ("Bernhards Frau").
    named_after: Option<String>,
    /// The own partnership that must have begun as well.
    own: Option<String>,
    half: bool,
}

#[derive(Clone, Debug)]
pub(super) struct RawUnit {
    members: Vec<Entry>,
    anchor: usize,
    children: Vec<RawUnit>,
    branch: Branch,
}

impl RawUnit {
    fn single(entry: Entry) -> RawUnit {
        RawUnit { members: vec![entry], anchor: 0, children: Vec::new(), branch: Branch::None }
    }

    fn on(mut self, branch: Branch) -> RawUnit {
        self.branch = branch;
        self
    }
}

/// A unit after pruning: only the members that are shown.
#[derive(Clone, Debug)]
pub(super) struct Unit {
    pub members: Vec<Sit>,
    pub anchor: usize,
    pub children: Vec<Unit>,
    pub branch: Branch,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum MaritalKind {
    Married,
    Partner,
    Divorced,
    Widowed,
    Engaged,
    Together,
    Single,
}

#[derive(Clone, Debug)]
pub(super) struct Marital {
    pub kind: MaritalKind,
    pub spouse: Option<String>,
    jd: i32,
    pub year: i32,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Kids {
    /// Living children with their age, the oldest first.
    pub alive: Vec<(String, i32)>,
    pub dead: Vec<String>,
}

#[derive(Clone, Debug)]
pub(super) struct Occupation {
    pub value: String,
    label: String,
    year: Option<i32>,
}

#[derive(Clone, Debug)]
pub(super) struct PlaceInfo {
    pub place: String,
    pub label: String,
    pub tag: String,
    pub year: i32,
}

/// The life situation of one person at the point in time.
#[derive(Clone, Debug)]
pub(super) struct Sit {
    pub id: String,
    pub ring: u8,
    pub kind: Kind,
    pub role: Role,
    pub side: Option<u8>,
    pub half: bool,
    /// Not shown itself, but stands as a small dot because shown relatives hang on it.
    pub ghost: bool,
    pub state: State,
    pub sex: Sex,
    pub given: String,
    pub name: String,
    /// Kinship in full ("Großvater").
    pub relation: String,
    /// Short kinship word ("Opa", "Rosalias Opa").
    pub rel: String,
    pub age: Option<i32>,
    pub approx: bool,
    pub birth_year: Option<i32>,
    pub death_jd: Option<i32>,
    pub death_year: Option<i32>,
    pub death_age: Option<i32>,
    /// Belongs to the family already (relatives by marriage: from one year before the wedding).
    pub joined: bool,
    pub known_jd: Option<i32>,
    pending: bool,
    engaged: bool,
    married: bool,
    pub via: Option<String>,
    pub via_name: String,
    pub named_after: Option<String>,
    named_after_name: String,
    /// The short kinship word contains a name ("Rosalias Opa").
    pub possessive: bool,
    /// The text in the circle: the age or "†".
    pub mark: String,
    /// Third line below the circle ("† vor 3 J., mit 67").
    pub sub: String,
    pub headline: String,
    pub detail: String,
    pub marital_text: String,
    pub kids_text: String,
    pub occupation_text: String,
    pub place_text: String,
    pub this_year: Vec<String>,
    pub marital: Option<Marital>,
    pub kids: Kids,
    pub occupation: Option<Occupation>,
    pub place: Option<PlaceInfo>,
}

impl Sit {
    /// The lines of the life situation ("verheiratet mit … seit 1876", "3 Kinder (2–9)" …).
    pub fn facts(&self) -> Vec<String> {
        [&self.marital_text, &self.kids_text, &self.occupation_text, &self.place_text].into_iter().filter(|t| !t.is_empty()).cloned().collect()
    }
}

/// Everything that is fixed for one view: the tree and the point in time.
pub(super) struct Ctx<'a> {
    pub tree: &'a Tree,
    pub target: Dt,
    pub target_jd: i32,
    pub target_year: i32,
    pub focus_birth_jd: Option<i32>,
    pub window: i32,
    pub today_jd: i32,
    seen: HashSet<String>,
    /// Everybody who was looked at, also those who are left out.
    pub candidates: Vec<Sit>,
}

fn path(nodes: &[String], more: &[&str]) -> Vec<String> {
    nodes.iter().cloned().chain(more.iter().map(|s| s.to_string())).collect()
}

impl<'a> Ctx<'a> {
    pub fn new(tree: &'a Tree, target: Dt, year: i32, focus_birth_jd: Option<i32>, window: i32, today_jd: i32) -> Ctx<'a> {
        let target_jd = target.min;
        Ctx { tree, target, target_jd, target_year: year, focus_birth_jd, window, today_jd, seen: HashSet::new(), candidates: Vec::new() }
    }

    // ----- kinship -----

    /// A person with the way from the starting person. Everybody occurs only once.
    #[allow(clippy::too_many_arguments)]
    fn entry(&mut self, xref: &str, nodes: Vec<String>, kind: Kind, role: Role, ring: u8, side: Option<u8>, family: Option<&str>, via: Option<&str>) -> Option<Entry> {
        if !self.seen.insert(xref.to_string()) {
            return None;
        }
        Some(Entry { xref: xref.to_string(), nodes, kind, role, ring, side, family: family.map(str::to_string), via: via.map(str::to_string), named_after: None, own: None, half: false })
    }

    /// The starting person itself.
    pub fn focus(&mut self, xref: &str) -> Sit {
        let entry = self.entry(xref, vec![xref.to_string()], Kind::Blood, Role::Focus, 0, None, None, None);
        let entry = entry.unwrap_or(Entry { xref: xref.to_string(), nodes: vec![xref.to_string()], kind: Kind::Blood, role: Role::Focus, ring: 0, side: None, family: None, via: None, named_after: None, own: None, half: false });
        self.situation(&entry)
    }

    fn first_child_family(&self, xref: &str) -> Option<String> {
        data::child_families(self.tree, xref).into_iter().next()
    }

    /// The family as a tree of units. Order clockwise from the top: mother, partners,
    /// children, siblings, father.
    pub fn units(&mut self, focus: &str) -> Vec<RawUnit> {
        let tree = self.tree;
        let start = vec![focus.to_string()];
        // The closest relatives claim their place first, so that somebody who is related
        // in more than one way stands on the inside.
        let mut parents: [Option<Entry>; 2] = [None, None];
        if let Some(fam) = self.first_child_family(focus) {
            for (side, parent) in [data::husband(tree, &fam), data::wife(tree, &fam)].into_iter().enumerate() {
                if let Some(parent) = parent {
                    parents[side] = self.entry(&parent, path(&start, &[&fam, &parent]), Kind::Blood, Role::Parent, 1, Some(side as u8), None, None);
                }
            }
        }

        let mut siblings = Vec::new();
        for (sibling, nodes, half) in self.siblings_of(focus, &start) {
            if let Some(mut entry) = self.entry(&sibling, nodes, Kind::Blood, Role::Sibling, 1, None, None, None) {
                entry.half = half;
                siblings.push(entry);
            }
        }

        let mut spouses = Vec::new();
        for marriage in data::spouse_families(tree, focus) {
            if let Some(spouse) = data::spouse(tree, &marriage, focus) {
                spouses.extend(self.entry(&spouse, path(&start, &[&marriage, &spouse]), Kind::Spouse, Role::Spouse, 1, None, Some(&marriage), None));
            }
        }
        spouses.sort_by_key(|s| s.family.as_deref().and_then(|f| self.family_start(f)).map(|(jd, _)| jd as i64).unwrap_or(i64::MAX));

        let mut children = Vec::new();
        for (child, nodes) in self.children_of(focus, &start) {
            children.extend(self.entry(&child, nodes, Kind::Blood, Role::Child, 1, None, None, None));
        }

        let parent_people: Vec<String> = parents.iter().flatten().map(|e| e.xref.clone()).collect();

        let mut units = Vec::new();
        let mut pending = Vec::new();
        if let Some(mother) = parents[1].clone() {
            units.push(self.parent_unit(mother, &parent_people).on(Branch::Mother));
        }
        for spouse in spouses {
            pending.push((units.len(), spouse.clone()));
            units.push(RawUnit::single(spouse).on(Branch::Spouse));
        }
        for child in children {
            units.push(self.descendant_unit(child).on(Branch::Child));
        }
        for sibling in siblings {
            let mut nephews = Vec::new();
            for (nephew, nodes) in self.children_of(&sibling.xref, &sibling.nodes) {
                nephews.extend(self.entry(&nephew, nodes, Kind::Blood, Role::Nephew, 2, None, None, None).map(RawUnit::single));
            }
            units.push(self.couple(sibling, Role::SiblingSpouse, nephews).on(Branch::Sibling));
        }
        if let Some(father) = parents[0].clone() {
            units.push(self.parent_unit(father, &parent_people).on(Branch::Father));
        }

        // The families of the partners last, so that own relatives come first if somebody
        // is related in more than one way.
        for (index, spouse) in pending {
            units[index].children = self.partner_family(&spouse);
        }
        units
    }

    /// Father or mother with step-parents, grandparents, uncles/aunts and cousins.
    fn parent_unit(&mut self, parent: Entry, parents: &[String]) -> RawUnit {
        let tree = self.tree;
        let side = parent.side;

        let mut steps = Vec::new();
        for fam in data::spouse_families(tree, &parent.xref) {
            if let Some(spouse) = data::spouse(tree, &fam, &parent.xref).filter(|s| !parents.contains(s)) {
                steps.extend(self.entry(&spouse, path(&parent.nodes, &[&fam, &spouse]), Kind::Spouse, Role::Stepparent, 1, side, Some(&fam), None));
            }
        }

        let mut grandparents = Vec::new();
        if let Some(fam) = self.first_child_family(&parent.xref) {
            for grandparent in [data::husband(tree, &fam), data::wife(tree, &fam)].into_iter().flatten() {
                grandparents.extend(self.entry(&grandparent, path(&parent.nodes, &[&fam, &grandparent]), Kind::Blood, Role::Grandparent, 2, side, None, None));
            }
        }

        let mut aunts = Vec::new();
        for (aunt, nodes, _) in self.siblings_of(&parent.xref, &parent.nodes) {
            let Some(entry) = self.entry(&aunt, nodes.clone(), Kind::Blood, Role::Aunt, 2, side, None, None) else { continue };
            let mut cousins = Vec::new();
            for (cousin, cousin_nodes) in self.children_of(&aunt, &nodes) {
                cousins.extend(self.entry(&cousin, cousin_nodes, Kind::Blood, Role::Cousin, 3, side, None, None).map(RawUnit::single));
            }
            aunts.push(self.couple(entry, Role::AuntSpouse, cousins));
        }

        // Father's side at the top left, mother's side at the top right; the grandparents
        // towards the middle.
        let old: Vec<RawUnit> = if grandparents.is_empty() { Vec::new() } else { vec![RawUnit { members: grandparents, anchor: 0, children: Vec::new(), branch: Branch::None }] };
        if side == Some(0) {
            let anchor = steps.len();
            steps.push(parent);
            aunts.extend(old);
            RawUnit { members: steps, anchor, children: aunts, branch: Branch::None }
        } else {
            let mut members = vec![parent];
            members.extend(steps);
            let mut children = old;
            children.extend(aunts);
            RawUnit { members, anchor: 0, children, branch: Branch::None }
        }
    }

    /// A child, grandchild or great-grandchild with partners and descendants.
    fn descendant_unit(&mut self, entry: Entry) -> RawUnit {
        let next = match entry.ring {
            1 => Some(Role::Grandchild),
            2 => Some(Role::Greatgrandchild),
            _ => None,
        };
        let spouse_role = match entry.ring {
            1 => Some(Role::ChildSpouse),
            2 => Some(Role::GrandchildSpouse),
            _ => None,
        };
        let mut children = Vec::new();
        if let Some(role) = next {
            for (child, nodes) in self.children_of(&entry.xref, &entry.nodes) {
                if let Some(next) = self.entry(&child, nodes, Kind::Blood, role, entry.ring + 1, None, None, None) {
                    children.push(self.descendant_unit(next));
                }
            }
        }
        match spouse_role {
            Some(role) => self.couple(entry, role, children),
            None => RawUnit { members: vec![entry], anchor: 0, children, branch: Branch::None },
        }
    }

    /// The family of a partner: parents (with grandparents, uncles/aunts and cousins),
    /// siblings (with partners and children) and children from other relationships. It
    /// belongs to the picture from the same time as the partner; not any more after a divorce.
    fn partner_family(&mut self, spouse: &Entry) -> Vec<RawUnit> {
        let tree = self.tree;
        let partner = spouse.xref.clone();
        let Some(marriage) = spouse.family.clone() else { return Vec::new() };
        if self.divorced(&marriage) {
            return Vec::new();
        }

        let mut units = Vec::new();
        if let Some(fam) = self.first_child_family(&partner) {
            for (side, parent) in [data::husband(tree, &fam), data::wife(tree, &fam)].into_iter().enumerate() {
                let Some(parent) = parent else { continue };
                if let Some(entry) = self.partner_entry(spouse, &parent, path(&spouse.nodes, &[&fam, &parent]), Role::Inlaw, 2, Some(side as u8), None, None) {
                    units.push(self.partner_parent_unit(spouse, entry));
                }
            }
        }

        for (sibling, nodes, half) in self.siblings_of(&partner, &spouse.nodes) {
            let Some(mut entry) = self.partner_entry(spouse, &sibling, nodes.clone(), Role::PartnerSibling, 2, None, None, None) else { continue };
            entry.half = half;
            let mut nephews = Vec::new();
            for (nephew, nephew_nodes) in self.children_of(&sibling, &nodes) {
                nephews.extend(self.partner_entry(spouse, &nephew, nephew_nodes, Role::PartnerNephew, 3, None, None, None).map(RawUnit::single));
            }
            units.push(self.partner_couple(spouse, entry, Role::PartnerSiblingSpouse, nephews));
        }

        let mut children = Vec::new();
        for other in data::spouse_families(tree, &partner) {
            if other != marriage {
                for child in data::children(tree, &other) {
                    let nodes = path(&spouse.nodes, &[&other, &child]);
                    children.push((child, nodes));
                }
            }
        }
        children.sort_by_cached_key(|(child, _)| self.sort_key(child));
        for (child, nodes) in children {
            units.extend(self.partner_entry(spouse, &child, nodes, Role::Stepchild, 2, None, None, None).map(RawUnit::single));
        }
        units
    }

    /// A parent of the partner with his or her parents, siblings and their children.
    fn partner_parent_unit(&mut self, spouse: &Entry, parent: Entry) -> RawUnit {
        let tree = self.tree;
        let side = parent.side;

        let mut grandparents = Vec::new();
        if let Some(fam) = self.first_child_family(&parent.xref) {
            for grandparent in [data::husband(tree, &fam), data::wife(tree, &fam)].into_iter().flatten() {
                grandparents.extend(self.partner_entry(spouse, &grandparent, path(&parent.nodes, &[&fam, &grandparent]), Role::PartnerGrandparent, 3, side, None, None));
            }
        }

        let mut aunts = Vec::new();
        for (aunt, nodes, _) in self.siblings_of(&parent.xref, &parent.nodes) {
            let Some(entry) = self.partner_entry(spouse, &aunt, nodes.clone(), Role::PartnerAunt, 3, side, None, None) else { continue };
            let mut cousins = Vec::new();
            for (cousin, cousin_nodes) in self.children_of(&aunt, &nodes) {
                let Some(child) = self.partner_entry(spouse, &cousin, cousin_nodes.clone(), Role::PartnerCousin, 4, side, None, None) else { continue };
                let mut kids = Vec::new();
                for (kid, kid_nodes) in self.children_of(&cousin, &cousin_nodes) {
                    kids.extend(self.partner_entry(spouse, &kid, kid_nodes, Role::PartnerCousinChild, 5, side, Some(&cousin), None).map(RawUnit::single));
                }
                cousins.push(self.partner_couple(spouse, child, Role::PartnerCousinSpouse, kids));
            }
            aunts.push(RawUnit { members: vec![entry], anchor: 0, children: cousins, branch: Branch::None });
        }

        // As with the own parents: the grandparents towards the middle of the partner's branch.
        let old: Vec<RawUnit> = if grandparents.is_empty() { Vec::new() } else { vec![RawUnit { members: grandparents, anchor: 0, children: Vec::new(), branch: Branch::None }] };
        let children = if side == Some(0) {
            aunts.extend(old);
            aunts
        } else {
            let mut children = old;
            children.extend(aunts);
            children
        };
        RawUnit { members: vec![parent], anchor: 0, children, branch: Branch::None }
    }

    /// A sibling or cousin of the partner with the current own partner (the partnership that
    /// began last and is not divorced) and children.
    fn partner_couple(&mut self, spouse: &Entry, entry: Entry, role: Role, children: Vec<RawUnit>) -> RawUnit {
        let tree = self.tree;
        let limit = self.target_jd as f64 + PARTNER_LEAD_YEARS * DAYS_PER_YEAR;
        let mut current: Option<String> = None;
        let mut latest: Option<f64> = None;
        for fam in data::spouse_families(tree, &entry.xref) {
            let start = self.partnership_start(&fam).map(|(jd, _)| jd as f64).unwrap_or(f64::MIN);
            if start <= limit && latest.is_none_or(|l| start > l) {
                current = Some(fam);
                latest = Some(start);
            }
        }
        let mut members = vec![entry.clone()];
        if let Some(fam) = current {
            if let Some(other) = data::spouse(tree, &fam, &entry.xref).filter(|_| !self.divorced(&fam)) {
                members.extend(self.partner_entry(spouse, &other, path(&entry.nodes, &[&fam, &other]), role, entry.ring, entry.side, Some(&entry.xref), Some(&fam)));
            }
        }
        RawUnit { members, anchor: 0, children, branch: Branch::None }
    }

    /// A person from the family of a partner. `named_after` is the person the relation is
    /// named after ("Bernhards Frau"), else it is the partner ("Marias Opa"); `own` is the
    /// own partnership that must have begun as well.
    #[allow(clippy::too_many_arguments)]
    fn partner_entry(&mut self, spouse: &Entry, xref: &str, nodes: Vec<String>, role: Role, ring: u8, side: Option<u8>, named_after: Option<&str>, own: Option<&str>) -> Option<Entry> {
        let mut entry = self.entry(xref, nodes, Kind::Spouse, role, ring, side, spouse.family.as_deref(), Some(&spouse.xref))?;
        entry.named_after = named_after.map(str::to_string);
        entry.own = own.map(str::to_string);
        Some(entry)
    }

    /// Is the marriage divorced at the point in time?
    fn divorced(&self, fam: &str) -> bool {
        let Some(node) = self.tree.node(fam) else { return false };
        data::facts(node, &["DIV"]).iter().any(|f| f.date.as_ref().is_some_and(|d| d.min <= self.target_jd))
    }

    /// A person with all partners.
    fn couple(&mut self, entry: Entry, role: Role, children: Vec<RawUnit>) -> RawUnit {
        let tree = self.tree;
        let mut members = vec![entry.clone()];
        for fam in data::spouse_families(tree, &entry.xref) {
            if let Some(spouse) = data::spouse(tree, &fam, &entry.xref) {
                members.extend(self.entry(&spouse, path(&entry.nodes, &[&fam, &spouse]), Kind::Spouse, role, entry.ring, entry.side, Some(&fam), None));
            }
        }
        RawUnit { members, anchor: 0, children, branch: Branch::None }
    }

    /// Full and half siblings (without the person), by birth: (person, way, half).
    fn siblings_of(&self, xref: &str, nodes: &[String]) -> Vec<(String, Vec<String>, bool)> {
        let tree = self.tree;
        let Some(fam) = self.first_child_family(xref) else { return Vec::new() };
        let mut result = Vec::new();
        for child in data::children(tree, &fam) {
            if child != xref {
                let way = path(nodes, &[&fam, &child]);
                result.push((child, way, false));
            }
        }
        for parent in [data::husband(tree, &fam), data::wife(tree, &fam)].into_iter().flatten() {
            for other in data::spouse_families(tree, &parent) {
                if other == fam {
                    continue;
                }
                for child in data::children(tree, &other) {
                    if child != xref {
                        let way = path(nodes, &[&fam, &parent, &other, &child]);
                        result.push((child, way, true));
                    }
                }
            }
        }
        result.sort_by_cached_key(|(child, _, _)| self.sort_key(child));
        result
    }

    /// The children from all families, by birth.
    fn children_of(&self, xref: &str, nodes: &[String]) -> Vec<(String, Vec<String>)> {
        let tree = self.tree;
        let mut result = Vec::new();
        for fam in data::spouse_families(tree, xref) {
            for child in data::children(tree, &fam) {
                let way = path(nodes, &[&fam, &child]);
                result.push((child, way));
            }
        }
        result.sort_by_cached_key(|(child, _)| self.sort_key(child));
        result
    }

    fn sort_key(&self, xref: &str) -> i64 {
        data::birth_or_estimate(self.tree, xref).map(|d| d.min as i64).unwrap_or(i64::MAX)
    }

    /// Looks at everybody and leaves out whom the person does not know (any more) at this
    /// time. Who is not shown but has shown descendants or partners stays as a small dot.
    pub fn prune(&mut self, units: Vec<RawUnit>) -> Vec<Unit> {
        let mut result = Vec::new();
        for unit in units {
            let children = self.prune(unit.children);
            let mut anchor = unit.anchor;
            let role = unit.members[anchor].role;
            let mut nodes = Vec::new();
            let mut keep = Vec::new();
            for entry in &unit.members {
                let node = self.situation(entry);
                self.candidates.push(node.clone());
                keep.push(self.relevant(&node));
                nodes.push(node);
            }
            if !keep[anchor] {
                if let Some(i) = (0..nodes.len()).find(|i| keep[*i] && nodes[*i].role == role) {
                    anchor = i;
                }
            }
            if !keep.contains(&true) && children.is_empty() {
                continue;
            }
            if !keep[anchor] {
                nodes[anchor].ghost = true;
                keep[anchor] = true;
            }
            let mut members = Vec::new();
            let mut index = 0;
            for (i, node) in nodes.into_iter().enumerate() {
                if keep[i] {
                    if i == anchor {
                        index = members.len();
                    }
                    members.push(node);
                }
            }
            result.push(Unit { members, anchor: index, children, branch: unit.branch });
        }
        result
    }

    /// Does the person belong to the picture the starting person has at this time?
    fn relevant(&self, node: &Sit) -> bool {
        if !node.joined {
            return false;
        }
        match node.state {
            State::Alive => return true,
            State::Unknown => return node.ring <= 1 && node.kind == Kind::Blood,
            State::Unborn => return false,
            State::Dead => {}
        }
        // Parents, partners and children always belong to the picture, also after their death.
        if matches!(node.role, Role::Parent | Role::Spouse | Role::Child) {
            return true;
        }
        let Some(death_jd) = node.death_jd else { return false };
        // Lived through together: the death came after the own birth, or after getting to know each other.
        let since = self.focus_birth_jd.unwrap_or(i32::MIN).max(node.known_jd.unwrap_or(i32::MIN));
        let shared = death_jd >= since;
        let recent = (self.target_jd - death_jd) as f64 <= RECENT_YEARS as f64 * DAYS_PER_YEAR;
        if node.role == Role::Sibling {
            return shared;
        }
        if node.role == Role::Grandparent {
            if let Some(birth_jd) = self.focus_birth_jd {
                let remembered = (death_jd - birth_jd) as f64 >= MEMORY_AGE as f64 * DAYS_PER_YEAR;
                let formative = (self.target_jd - death_jd) as f64 <= FORMATIVE_YEARS as f64 * DAYS_PER_YEAR;
                return (recent && shared) || (remembered && formative);
            }
        }
        recent && shared
    }

    // ----- life situation -----

    /// The kinship in full, from the way through the tree.
    fn relation_name(&self, nodes: &[String]) -> String {
        let tree = self.tree;
        let Some(start) = nodes.first() else { return String::new() };
        let mut steps = Vec::new();
        let mut i = 0;
        while i + 2 < nodes.len() {
            let (from, fam, to) = (&nodes[i], &nodes[i + 1], &nodes[i + 2]);
            let Some(family) = tree.family(fam) else { return String::new() };
            match (family.children.contains(from), family.children.contains(to)) {
                (true, true) => {
                    let parent = family.husband.clone().or_else(|| family.wife.clone()).unwrap_or_default();
                    steps.push((Step::Up, parent));
                    steps.push((Step::Down, to.clone()));
                }
                (true, false) => steps.push((Step::Up, to.clone())),
                (false, true) => steps.push((Step::Down, to.clone())),
                (false, false) => steps.push((Step::Partner, to.clone())),
            }
            i += 2;
        }
        // Where TreeCraft has no word, it lists the way ("Vater → Tochter → Ehemann"):
        // then the short word says more.
        let name = relation::describe(tree, &Path { start: start.clone(), steps });
        if name.contains('→') { String::new() } else { name }
    }

    /// The life situation of a person at the point in time.
    fn situation(&self, entry: &Entry) -> Sit {
        let tree = self.tree;
        let xref = entry.xref.as_str();
        let role = entry.role;
        let sex = match tree.person(xref).map(|p| p.sex) {
            Some(Sex::Male) => Sex::Male,
            Some(Sex::Female) => Sex::Female,
            _ => Sex::Unknown,
        };
        let mut node = Sit {
            id: xref.to_string(),
            ring: entry.ring,
            kind: entry.kind,
            role,
            side: entry.side,
            half: entry.half,
            ghost: false,
            state: State::Unknown,
            sex,
            given: data::given_name(tree, xref),
            name: data::full_name(tree, xref),
            relation: if role == Role::Focus { super::LABEL_FOCUS.to_string() } else { self.relation_name(&entry.nodes) },
            rel: String::new(),
            age: None,
            approx: false,
            birth_year: None,
            death_jd: None,
            death_year: None,
            death_age: None,
            joined: true,
            known_jd: None,
            pending: false,
            engaged: false,
            married: true,
            via: None,
            via_name: String::new(),
            named_after: None,
            named_after_name: String::new(),
            possessive: false,
            mark: "?".to_string(),
            sub: String::new(),
            headline: String::new(),
            detail: String::new(),
            marital_text: String::new(),
            kids_text: String::new(),
            occupation_text: String::new(),
            place_text: String::new(),
            this_year: Vec::new(),
            marital: None,
            kids: Kids::default(),
            occupation: None,
            place: None,
        };
        // Relatives by marriage (and the family of a partner) belong to the family from one
        // year before the wedding or the first common child; before that they count as engaged.
        if entry.kind == Kind::Spouse {
            if let Some(fam) = entry.family.as_deref() {
                // Like webtrees: without a marriage entry "partner" instead of "husband/wife".
                node.married = data::has_marriage(tree, fam);
                if let Some((jd, married)) = self.partnership_start(fam) {
                    let known = (jd as f64 - PARTNER_LEAD_YEARS * DAYS_PER_YEAR).floor() as i32;
                    node.known_jd = Some(known);
                    node.joined = known <= self.target_jd;
                    node.pending = jd > self.target_jd;
                    node.engaged = married;
                }
            }
        }
        // Partners of siblings/cousins of the partner: also only from their own partnership.
        if let Some(own) = entry.own.as_deref() {
            node.married = data::has_marriage(tree, own);
            node.pending = false;
            node.engaged = false;
            if let Some((jd, married)) = self.partnership_start(own) {
                let since = (jd as f64 - PARTNER_LEAD_YEARS * DAYS_PER_YEAR).floor() as i32;
                node.joined = node.joined && since <= self.target_jd;
                node.known_jd = Some(node.known_jd.unwrap_or(i32::MIN).max(since));
                node.pending = jd > self.target_jd;
                node.engaged = married;
            }
        }
        if let Some(via) = entry.via.as_deref() {
            node.via = Some(via.to_string());
            node.via_name = data::given_name(tree, via);
        }
        if let Some(other) = entry.named_after.as_deref() {
            node.named_after = Some(other.to_string());
            node.named_after_name = data::given_name(tree, other);
        }
        (node.rel, node.possessive) = self.short_relation(&node);
        // Before the wedding nobody is a wife or a father-in-law yet.
        if (node.pending || !node.married) && (node.role == Role::Spouse || Rel::has_pending(node.role)) {
            node.relation.clear();
        }

        let death = data::death(tree, xref);
        let Some(birth) = data::birth_or_estimate(tree, xref) else {
            node.headline = "Lebensdaten unbekannt".to_string();
            return node;
        };
        node.birth_year = Some(birth.year);
        node.approx = data::birth(tree, xref).is_none() || !birth.is_exact();

        if birth.mid() > self.target_jd {
            node.state = State::Unborn;
            node.mark = String::new();
            node.headline = format!("geboren {}", birth.year);
            return node;
        }

        let age = data::age_years(&birth, &self.target);
        let recorded_dead = data::is_dead(tree, xref, self.today_jd);
        let dead = match &death {
            Some(death) => death.min <= self.target_jd,
            // A death without a date: presumably dead after the last entry and at a high age.
            None if recorded_dead => data::last_event_year(tree, xref).is_none_or(|last| last < self.target_year) && age >= PRESUMED_DEAD_AGE,
            None => false,
        };

        if dead {
            node.state = State::Dead;
            node.mark = "†".to_string();
            if let Some(death) = &death {
                let years = (self.target_year - death.year).max(0);
                let at = data::age_years(&birth, death);
                node.death_jd = Some(death.min);
                node.death_year = Some(death.year);
                node.death_age = Some(at);
                node.headline = format!("† {}", death.year);
                node.detail = match years {
                    0 => format!("in diesem Jahr mit {at} gestorben"),
                    1 => format!("vor 1 Jahr mit {at} gestorben"),
                    n => format!("vor {n} Jahren mit {at} gestorben"),
                };
                node.sub = if years > 0 { format!("† vor {years} J., mit {at}") } else { format!("† dieses Jahr, mit {at}") };
                let place = data::death_place(tree, xref);
                if !place.is_empty() {
                    node.place_text = format!("in {}", data::short_place(&place));
                }
            } else {
                node.headline = "†".to_string();
                node.detail = "vermutlich verstorben, Datum unbekannt".to_string();
            }
            node.this_year = self.this_year(xref);
            return node;
        }

        node.state = State::Alive;
        node.age = Some(age);
        node.mark = format!("{}{age}", if node.approx { "~" } else { "" });
        node.headline = format!("{}{}", if node.approx { "ca. " } else { "" }, data::age(&birth, &self.target).text());
        if recorded_dead && death.is_none() {
            node.detail = "Sterbedatum unbekannt".to_string();
        }
        node.marital = self.marital_info(xref, age);
        node.kids = self.children_info(xref);
        node.occupation = self.occupation_info(xref, age);
        node.place = self.place_info(xref);
        node.marital_text = self.marital_text(node.marital.as_ref());
        node.kids_text = kids_text(&node.kids);
        node.occupation_text = node.occupation.as_ref().map(|o| format!("{}: {}{}", o.label, o.value, o.year.map(|y| format!(" ({y})")).unwrap_or_default())).unwrap_or_default();
        node.place_text = node
            .place
            .as_ref()
            .map(|p| format!("in {}{}", p.place, if p.year != self.target_year { format!(" ({} {})", p.label, p.year) } else { String::new() }))
            .unwrap_or_default();
        node.this_year = self.this_year(xref);
        node
    }

    /// The short kinship word (Vater, Oma, Cousine, Marias Opa …) for diagram and narrative,
    /// and whether it contains the name of the partner ("Marias Opa").
    fn short_relation(&self, node: &Sit) -> (String, bool) {
        let mut rel = if node.role == Role::Sibling && node.half { Rel::HalfSibling } else { Rel::Role(node.role) };
        // Before the wedding or without a marriage: fiancée/partner, "Marias Vater" instead
        // of "Schwiegervater".
        if node.pending || !node.married {
            if node.role == Role::Spouse {
                rel = if node.pending && node.engaged { Rel::Fiance } else { Rel::Partner };
            } else if Rel::has_pending(node.role) {
                rel = Rel::Pending(node.role);
            }
        }
        let whose = if node.named_after_name.is_empty() { &node.via_name } else { &node.named_after_name };
        rel.text(node.sex, whose)
    }

    /// The beginning of a partnership: the wedding, else the birth of the first child.
    fn family_start(&self, fam: &str) -> Option<(i32, i32)> {
        let tree = self.tree;
        if let Some(marriage) = data::marriage(tree, fam) {
            return Some((marriage.min, marriage.year));
        }
        data::children(tree, fam).iter().filter_map(|c| data::birth(tree, c)).map(|d| (d.min, d.year)).min_by_key(|(jd, _)| *jd)
    }

    /// The beginning of a partnership for the question from when on the partner belongs to
    /// the family: wedding or first child, else the earliest dated event of the family, else
    /// estimated (children without a date, the age of the partners). The second value says
    /// whether a wedding date is known.
    fn partnership_start(&self, fam: &str) -> Option<(i32, bool)> {
        let tree = self.tree;
        let married = data::marriage(tree, fam).is_some();
        if let Some((jd, _)) = self.family_start(fam) {
            return Some((jd, married));
        }
        let mut first: Option<i32> = None;
        if let Some(node) = tree.node(fam) {
            for fact in data::facts(node, &[]) {
                if let Some(date) = &fact.date {
                    if !data::IGNORE.contains(&fact.tag()) {
                        first = Some(first.map_or(date.min, |f| f.min(date.min)));
                    }
                }
            }
        }
        for child in data::children(tree, fam) {
            if let Some(date) = data::birth_or_estimate(tree, &child) {
                first = Some(first.map_or(date.min, |f| f.min(date.min)));
            }
        }
        if let Some(first) = first {
            return Some((first, false));
        }
        let latest = [data::husband(tree, fam), data::wife(tree, fam)].into_iter().flatten().filter_map(|p| data::birth_or_estimate(tree, &p)).map(|d| d.min).max()?;
        Some(((latest as f64 + PARTNER_AGE_ESTIMATE * DAYS_PER_YEAR).floor() as i32, false))
    }

    /// The marital status at the point in time.
    fn marital_info(&self, xref: &str, age: i32) -> Option<Marital> {
        let tree = self.tree;
        let mut best: Option<Marital> = None;
        let mut soon: Option<Marital> = None;
        let mut later = false;
        for fam in data::spouse_families(tree, xref) {
            let Some((jd, year)) = self.family_start(&fam) else { continue };
            let spouse = data::spouse(tree, &fam, xref);
            let wedding = data::marriage(tree, &fam).is_some();
            if jd > self.target_jd {
                later = true;
                // Wedding or first child within a year: engaged or together.
                if (jd - self.target_jd) as f64 <= PARTNER_LEAD_YEARS * DAYS_PER_YEAR && soon.as_ref().is_none_or(|s| jd < s.jd) {
                    soon = Some(Marital { kind: if wedding { MaritalKind::Engaged } else { MaritalKind::Together }, spouse, jd, year });
                }
                continue;
            }
            let mut info = Marital { kind: if wedding { MaritalKind::Married } else { MaritalKind::Partner }, spouse: spouse.clone(), jd, year };
            if let Some(node) = tree.node(&fam) {
                for divorce in data::facts(node, &["DIV"]) {
                    if let Some(date) = divorce.date.as_ref().filter(|d| d.min <= self.target_jd) {
                        info.kind = MaritalKind::Divorced;
                        info.jd = date.min;
                        info.year = date.year;
                    }
                }
            }
            if info.kind != MaritalKind::Divorced {
                if let Some(death) = spouse.as_deref().and_then(|s| data::death(tree, s)).filter(|d| d.min <= self.target_jd) {
                    info.kind = MaritalKind::Widowed;
                    info.jd = death.min;
                    info.year = death.year;
                }
            }
            if best.as_ref().is_none_or(|b| info.jd >= b.jd) {
                best = Some(info);
            }
        }
        if soon.is_some() && best.as_ref().is_none_or(|b| matches!(b.kind, MaritalKind::Divorced | MaritalKind::Widowed)) {
            return soon;
        }
        // Single only if a later marriage is known.
        if best.is_none() && later && age >= 16 {
            return Some(Marital { kind: MaritalKind::Single, spouse: None, jd: 0, year: 0 });
        }
        best
    }

    fn marital_text(&self, info: Option<&Marital>) -> String {
        let Some(info) = info else { return String::new() };
        let name = info.spouse.as_deref().map(|s| data::full_name(self.tree, s)).unwrap_or_else(|| crate::model::UNKNOWN_NAME.to_string());
        let year = info.year;
        match info.kind {
            MaritalKind::Married => format!("verheiratet mit {name} seit {year}"),
            MaritalKind::Partner => format!("mit {name} zusammen, spätestens seit {year}"),
            MaritalKind::Divorced => format!("von {name} geschieden seit {year}"),
            MaritalKind::Widowed => format!("verwitwet seit {year} ({name})"),
            MaritalKind::Engaged => format!("verlobt mit {name}, Hochzeit {year}"),
            MaritalKind::Together => format!("mit {name} zusammen"),
            MaritalKind::Single => "ledig".to_string(),
        }
    }

    /// The living and the dead children at the point in time.
    fn children_info(&self, xref: &str) -> Kids {
        let tree = self.tree;
        let mut kids = Kids::default();
        for fam in data::spouse_families(tree, xref) {
            for child in data::children(tree, &fam) {
                let Some(birth) = data::birth(tree, &child).filter(|b| b.mid() <= self.target_jd) else { continue };
                if data::death(tree, &child).is_some_and(|d| d.min <= self.target_jd) {
                    kids.dead.push(child);
                } else {
                    kids.alive.push((child, data::age_years(&birth, &self.target)));
                }
            }
        }
        kids.alive.sort_by_key(|(_, age)| std::cmp::Reverse(*age));
        kids
    }

    /// The occupation: the last dated one up to the point in time, else an undated one for adults.
    fn occupation_info(&self, xref: &str, age: i32) -> Option<Occupation> {
        let node = self.tree.node(xref)?;
        let mut dated = None;
        let mut undated = None;
        for fact in data::facts(node, &["OCCU"]) {
            let value = fact.value().trim().to_string();
            if value.is_empty() {
                continue;
            }
            match &fact.date {
                Some(date) => {
                    if date.min <= self.target_jd {
                        dated = Some(Occupation { value, label: fact.label(), year: Some(date.year) });
                    }
                }
                None => {
                    undated.get_or_insert(Occupation { value, label: fact.label(), year: None });
                }
            }
        }
        dated.or(undated.filter(|_| age >= 18))
    }

    /// The last known place up to the point in time.
    fn place_info(&self, xref: &str) -> Option<PlaceInfo> {
        let mut last = None;
        for (fact, date) in data::dated(self.tree, xref) {
            if date.min > self.target_jd {
                break;
            }
            let place = fact.place();
            if !place.is_empty() && !POSTMORTEM.contains(&fact.tag()) {
                last = Some(PlaceInfo { place: data::short_place(&place), label: fact.label(), tag: fact.tag().to_string(), year: date.year });
            }
        }
        last
    }

    /// The events of the chosen year: own ones, marriage, the birth of a child, the death
    /// of the partner.
    fn this_year(&self, xref: &str) -> Vec<String> {
        let tree = self.tree;
        let later = |date: &Dt| if date.min > self.target_jd { " (später in diesem Jahr)" } else { "" };
        let mut result = Vec::new();
        for (fact, date) in data::dated(tree, xref) {
            if date.year != self.target_year {
                continue;
            }
            let mut text = fact.label();
            let value = fact.value().trim().to_string();
            if fact.tag() == "OCCU" && !value.is_empty() {
                text.push_str(&format!(": {value}"));
            }
            let place = fact.place();
            let place = if place.is_empty() { String::new() } else { format!(" in {}", data::short_place(&place)) };
            result.push(format!("{text}{place} – {}{}", date.text, later(&date)));
        }
        for fam in data::spouse_families(tree, xref) {
            for child in data::children(tree, &fam) {
                if let Some(date) = data::birth(tree, &child).filter(|d| d.year == self.target_year) {
                    result.push(format!("Geburt von {} – {}{}", data::full_name(tree, &child), date.text, later(&date)));
                }
            }
            if let Some(spouse) = data::spouse(tree, &fam, xref) {
                if let Some(date) = data::death(tree, &spouse).filter(|d| d.year == self.target_year) {
                    result.push(format!("Tod von {} – {}", data::full_name(tree, &spouse), date.text));
                }
            }
        }
        result
    }

    // ----- what the diagram needs besides the persons -----

    /// The marriage date for the line between two partners as it holds at the point in time:
    /// "∞ 1873", after a divorce "o|o 1890"; empty without a dated marriage or before the
    /// wedding. (The original writes ⚭ and ⚮, which most fonts do not have.)
    pub fn couple_label(&self, xref: &str, partner: &str) -> String {
        let tree = self.tree;
        for fam in data::spouse_families(tree, xref) {
            if data::spouse(tree, &fam, xref).as_deref() != Some(partner) {
                continue;
            }
            let Some(node) = tree.node(&fam) else { continue };
            let mut label = String::new();
            for fact in data::facts(node, &["MARR", "DIV"]) {
                let Some(date) = fact.date.as_ref().filter(|d| d.min <= self.target_jd) else { continue };
                if fact.tag() == "MARR" && label.is_empty() {
                    label = format!("{MARRIED} {}", date.year);
                } else if fact.tag() == "DIV" {
                    label = format!("{DIVORCED} {}", date.year);
                }
            }
            if !label.is_empty() {
                return label;
            }
        }
        String::new()
    }

    /// The other parent of a child, if the child comes from a family with `parent`.
    pub fn other_parent(&self, child: &str, parent: &str) -> Option<String> {
        let tree = self.tree;
        for fam in data::child_families(tree, child) {
            let (husband, wife) = (data::husband(tree, &fam), data::wife(tree, &fam));
            if husband.as_deref() == Some(parent) && wife.is_some() {
                return wife;
            }
            if wife.as_deref() == Some(parent) && husband.is_some() {
                return husband;
            }
        }
        None
    }
}

/// "3 Kinder (2–9), 1 verstorben".
fn kids_text(kids: &Kids) -> String {
    let count = kids.alive.len();
    let dead = kids.dead.len();
    if count == 0 && dead == 0 {
        return String::new();
    }
    let mut text = format!("{count} {}", if count == 1 { "Kind" } else { "Kinder" });
    let ages = kids.alive.iter().map(|(_, age)| *age);
    if let (Some(min), Some(max)) = (ages.clone().min(), ages.max()) {
        text.push_str(&if min == max { format!(" ({min})") } else { format!(" ({min}–{max})") });
    }
    if dead > 0 {
        text.push_str(&format!(", {dead} verstorben"));
    }
    text
}

/// The persons in the order of the circle (clockwise), the members of a unit first.
pub(super) fn flatten(units: &[Unit], people: &mut Vec<Sit>) {
    for unit in units {
        people.extend(unit.members.iter().cloned());
        flatten(&unit.children, people);
    }
}
