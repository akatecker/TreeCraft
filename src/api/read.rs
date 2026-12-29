//! The tools that only read, and how persons, facts and records look as JSON.

use crate::i18n::ta;
use std::collections::{HashSet, VecDeque};

use serde_json::{Map, Value, json};

use super::{Api, ApiError, Args, Cx, Result};
use crate::checks::{self, Severity};
use crate::date::GedDate;
use crate::gedcom::{self, Node};
use crate::model::{Event, RecordType, Sex, Tree, fold};
use crate::{places, relation, stats, tags};

pub fn sex_letter(sex: Sex) -> &'static str {
    match sex {
        Sex::Male => "M",
        Sex::Female => "F",
        Sex::Other => "X",
        Sex::Unknown => "U",
    }
}

/// Short fingerprint of a line with everything below it (FNV-1a). A caller hands it back to
/// say which state it has seen.
pub fn check_of(node: &Node) -> String {
    let hash = gedcom::write_record(node).bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    format!("{:08x}", (hash ^ (hash >> 32)) as u32)
}

/// Puts a text into an object unless it is empty.
fn put(map: &mut Map<String, Value>, key: &str, text: impl Into<String>) {
    let text = text.into();
    if !text.is_empty() {
        map.insert(key.into(), Value::String(text));
    }
}

fn put_list(map: &mut Map<String, Value>, key: &str, list: Vec<Value>) {
    if !list.is_empty() {
        map.insert(key.into(), Value::Array(list));
    }
}

/// One page of a list with what is needed to ask for the next one.
fn page(args: &Args, key: &str, total: usize, default: usize, items: impl FnOnce(usize, usize) -> Vec<Value>) -> Map<String, Value> {
    let (offset, limit) = (args.number("offset", 0), args.number("limit", default));
    let items = items(offset, limit);
    let next = offset.saturating_add(items.len());
    let mut out = Map::new();
    out.insert("total".into(), json!(total));
    out.insert("offset".into(), json!(offset));
    out.insert("next_offset".into(), if next < total && !items.is_empty() { json!(next) } else { Value::Null });
    out.insert(key.into(), Value::Array(items));
    out
}

fn this_year() -> i32 {
    crate::date::today().1.0
}

fn event_brief(event: &Event) -> Value {
    let mut out = Map::new();
    out.insert("tag".into(), json!(event.tag));
    put(&mut out, "date", event.date.raw.trim());
    put(&mut out, "date_text", event.date.display());
    put(&mut out, "place", event.place.trim());
    Value::Object(out)
}

/// A person in one line.
pub fn person_brief(tree: &Tree, id: &str) -> Value {
    let Some(person) = tree.person(id) else { return json!({ "id": id, "missing": true }) };
    let mut out = Map::new();
    out.insert("id".into(), json!(id));
    out.insert("name".into(), json!(tree.person_name(id)));
    out.insert("sex".into(), json!(sex_letter(person.sex)));
    put(&mut out, "life", tree.lifespan(id));
    for (key, event) in [("birth", &person.birth), ("death", &person.death)] {
        if let Some(event) = event.as_ref().filter(|e| !e.date.is_empty() || !e.place.is_empty()) {
            out.insert(key.into(), event_brief(event));
        }
    }
    out.insert("living".into(), json!(stats::is_living(tree, id, this_year())));
    Value::Object(out)
}

fn record_brief(tree: &Tree, id: &str) -> Value {
    match tree.get(id) {
        Some(record) => json!({ "id": id, "type": record.rtype.label(), "title": tree.title(id) }),
        None => json!({ "id": id, "missing": true }),
    }
}

fn citations(tree: &Tree, node: &Node) -> Vec<Value> {
    node.children_of("SOUR")
        .map(|c| {
            let mut out = Map::new();
            match c.pointer() {
                Some(id) => {
                    out.insert("source".into(), json!(id));
                    out.insert("title".into(), json!(tree.title(id)));
                }
                None => put(&mut out, "description", c.text()),
            }
            put(&mut out, "page", c.child_text("PAGE"));
            // As a number, the way `cite_source` takes it; anything odd stays text.
            match c.child_text("QUAY") {
                q if matches!(q.as_str(), "0" | "1" | "2" | "3") => {
                    out.insert("quality".into(), json!(q.parse::<i64>().unwrap_or_default()));
                }
                q => put(&mut out, "quality", q),
            }
            put(&mut out, "text", if c.child("TEXT").is_some() { c.child_text("TEXT") } else { c.text_at(&["DATA", "TEXT"]) });
            put_list(&mut out, "notes", notes(tree, c));
            Value::Object(out)
        })
        .collect()
}

fn notes(tree: &Tree, node: &Node) -> Vec<Value> {
    node.children_of("NOTE")
        .map(|c| match c.pointer() {
            Some(id) => json!({ "note": id, "text": tree.node(id).map(|n| n.text()).unwrap_or_default() }),
            None => json!({ "text": c.text() }),
        })
        .collect()
}

/// Lines directly below a record that are no facts: they have their own place in the answer
/// or their own tool.
pub fn is_structure(record: &str, tag: &str, nth: usize) -> bool {
    match (record, tag) {
        (_, "" | "CONT" | "CONC" | "CHAN") => true,
        ("INDI", "SEX" | "FAMC" | "FAMS") | ("FAM", "HUSB" | "WIFE" | "CHIL") => true,
        ("INDI", "NAME") => nth == 0,
        ("INDI" | "FAM" | "OBJE", "SOUR") => true,
        _ => false,
    }
}

/// A fact with its address (`tag` and `nth`, counted among the lines with the same tag).
pub fn fact_json(tree: &Tree, record: &str, fact: &Node, nth: usize) -> Value {
    let mut out = Map::new();
    out.insert("tag".into(), json!(fact.tag));
    out.insert("nth".into(), json!(nth));
    out.insert("check".into(), json!(check_of(fact)));
    let kind = fact.child_text("TYPE");
    out.insert("label".into(), json!(if matches!(fact.tag.as_str(), "EVEN" | "FACT") && !kind.is_empty() { kind.clone() } else { tags::label(&fact.tag, record) }));
    put(&mut out, "value", fact.text());
    if let Some(target) = fact.pointer() {
        out.insert("link".into(), record_brief(tree, target));
        if let Some(note) = tree.get(target).filter(|r| r.rtype == RecordType::Note) {
            put(&mut out, "text", note.node.text());
        }
    }
    let date = fact.child_text("DATE");
    if !date.trim().is_empty() {
        let parsed = GedDate::parse(&date);
        put(&mut out, "date", date.trim());
        put(&mut out, "date_text", parsed.display());
        if !parsed.is_valid() {
            out.insert("date_readable".into(), json!(false));
        }
    }
    put(&mut out, "place", fact.child_text("PLAC"));
    put(&mut out, "type", kind);
    put_list(&mut out, "sources", citations(tree, fact));
    put_list(&mut out, "notes", notes(tree, fact));
    let details = fact
        .children
        .iter()
        .filter(|c| !matches!(c.tag.as_str(), "" | "CONT" | "CONC" | "DATE" | "PLAC" | "TYPE" | "SOUR" | "NOTE"))
        .map(|c| json!({ "tag": c.tag, "label": tags::label(&c.tag, &fact.tag), "value": c.text() }))
        .collect();
    put_list(&mut out, "details", details);
    Value::Object(out)
}

fn facts(tree: &Tree, record: &Node) -> Vec<Value> {
    let mut seen: std::collections::HashMap<&str, usize> = Default::default();
    let mut out = Vec::new();
    for child in &record.children {
        let count = seen.entry(child.tag.as_str()).or_insert(0);
        let nth = *count;
        *count += 1;
        if !is_structure(&record.tag, &child.tag, nth) {
            out.push(fact_json(tree, &record.tag, child, nth));
        }
    }
    out
}

pub fn list_trees(api: &mut Api, _: &Args) -> Result<Value> {
    let only = match &api.only {
        Some(_) => Some(api.select(None)?),
        None => None,
    };
    let mut trees = Vec::new();
    for info in api.store.trees()? {
        if only.is_some_and(|id| id != info.id) {
            continue;
        }
        let tree = match &api.tree {
            Some(tree) if tree.info.id == info.id && !api.store.is_stale(tree) => tree,
            _ => &api.store.load(info.id)?,
        };
        trees.push(json!({
            "name": info.name,
            "title": info.title,
            "created": info.created,
            "imported_from": info.source_file,
            "encoding": info.encoding.name(),
            "persons": tree.count(RecordType::Individual),
            "families": tree.count(RecordType::Family),
            "sources": tree.count(RecordType::Source),
        }));
    }
    Ok(json!({ "trees": trees, "read_only": api.read_only }))
}

/// True if a date can lie in these years. Without a readable date the answer is no.
fn in_years(event: Option<&Event>, from: Option<i64>, to: Option<i64>) -> bool {
    if from.is_none() && to.is_none() {
        return true;
    }
    let Some((a, b)) = event.and_then(|e| e.date.jd_range()) else { return false };
    let year = |jd: i32| crate::date::jd_to_gregorian(jd).0 as i64;
    from.is_none_or(|f| year(b) >= f) && to.is_none_or(|t| year(a) <= t)
}

pub fn search_persons(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let tree = &*cx.tree;
    let words: Vec<String> = fold(args.text("name")).split_whitespace().map(str::to_string).collect();
    let place = fold(args.text("place").trim());
    let mut found: Vec<(&str, &str)> = Vec::new();
    for record in tree.of_type(RecordType::Individual) {
        let Some(person) = tree.person(record.xref()) else { continue };
        if !words.iter().all(|w| person.search.contains(w.as_str()))
            || args.opt("sex").is_some_and(|s| s != sex_letter(person.sex))
            || !in_years(person.birth.as_ref(), args.int("born_from"), args.int("born_to"))
            || !in_years(person.death.as_ref(), args.int("died_from"), args.int("died_to"))
            || (!place.is_empty() && !crate::model::events_of(&record.node).iter().any(|e| fold(&e.place).contains(&place)))
        {
            continue;
        }
        found.push((person.sort_key.as_str(), record.xref()));
    }
    found.sort();
    Ok(Value::Object(page(args, "persons", found.len(), 25, |offset, limit| found.iter().skip(offset).take(limit).map(|(_, id)| person_brief(tree, id)).collect())))
}

pub fn get_person(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let id = args.id("person");
    let node = &cx.person(id)?.node;
    let tree = &*cx.tree;
    let mut out = match person_brief(tree, id) {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    let person = tree.person(id).cloned().unwrap_or_default();
    let names = person.names.iter().map(|n| {
        let mut name = Map::new();
        name.insert("full".into(), json!(n.full));
        name.insert("given".into(), json!(n.given));
        name.insert("surname".into(), json!(n.surname));
        put(&mut name, "type", n.kind.as_str());
        Value::Object(name)
    });
    out.insert("names".into(), Value::Array(names.collect()));
    out.insert("facts".into(), Value::Array(facts(tree, node)));
    put_list(&mut out, "sources", citations(tree, node));
    let parents = person.famc.iter().filter_map(|fam| {
        let family = tree.family(fam)?;
        let mut entry = Map::new();
        entry.insert("family".into(), json!(fam));
        put(&mut entry, "pedigree", node.children_of("FAMC").find(|c| c.pointer() == Some(fam)).map(|c| c.child_text("PEDI")).unwrap_or_default());
        entry.insert("father".into(), family.husband.as_ref().map(|x| person_brief(tree, x)).unwrap_or_default());
        entry.insert("mother".into(), family.wife.as_ref().map(|x| person_brief(tree, x)).unwrap_or_default());
        entry.insert("siblings".into(), family.children.iter().filter(|c| *c != id).map(|c| person_brief(tree, c)).collect());
        Some(Value::Object(entry))
    });
    out.insert("parents".into(), Value::Array(parents.collect()));
    let partners = tree.partner_families(id).into_iter().filter_map(|(fam, partner)| {
        let family = tree.family(&fam)?;
        Some(json!({
            "family": fam,
            "partner": partner.map(|p| person_brief(tree, &p)),
            "facts": facts(tree, tree.node(&fam)?),
            "children": family.children.iter().map(|c| person_brief(tree, c)).collect::<Vec<_>>(),
        }))
    });
    out.insert("partners".into(), Value::Array(partners.collect()));
    out.insert("check".into(), json!(check_of(node)));
    Ok(Value::Object(out))
}

pub fn get_family(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let id = args.id("family");
    let node = &cx.family(id)?.node;
    let tree = &*cx.tree;
    let family = tree.family(id).cloned().unwrap_or_default();
    let mut out = Map::new();
    out.insert("id".into(), json!(id));
    out.insert("title".into(), json!(tree.title(id)));
    out.insert("husband".into(), family.husband.map(|x| person_brief(tree, &x)).unwrap_or_default());
    out.insert("wife".into(), family.wife.map(|x| person_brief(tree, &x)).unwrap_or_default());
    out.insert("children".into(), family.children.iter().map(|x| person_brief(tree, x)).collect());
    out.insert("facts".into(), Value::Array(facts(tree, node)));
    put_list(&mut out, "sources", citations(tree, node));
    out.insert("check".into(), json!(check_of(node)));
    Ok(Value::Object(out))
}

/// The record types of `list_records`, as they are named in the parameters.
pub fn type_of(name: &str) -> Option<RecordType> {
    Some(match name {
        "person" => RecordType::Individual,
        "family" => RecordType::Family,
        "source" => RecordType::Source,
        "repository" => RecordType::Repository,
        "note" => RecordType::Note,
        "media" => RecordType::Media,
        "submitter" => RecordType::Submitter,
        "other" => RecordType::Other,
        _ => return None,
    })
}

pub fn list_records(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let tree = &*cx.tree;
    let rtype = type_of(args.text("type")).ok_or_else(|| ApiError::arguments(ta!("Diesen Typ gibt es nicht.")))?;
    let words: Vec<String> = fold(args.text("text")).split_whitespace().map(str::to_string).collect();
    let mut found: Vec<(String, &str)> = tree
        .of_type(rtype)
        .filter(|r| !r.node.xref.is_empty())
        .filter(|r| {
            // Title and content of the record, without the change date.
            words.is_empty() || {
                let mut text = tree.title(r.xref());
                r.node.walk(&mut |n| {
                    text.push(' ');
                    text.push_str(&n.value);
                });
                let text = fold(&text);
                words.iter().all(|w| text.contains(w.as_str()))
            }
        })
        .map(|r| (tree.title(r.xref()), r.xref()))
        .collect();
    found.sort_by_cached_key(|(title, id)| (fold(title), id.to_string()));
    let entry = |(title, id): &(String, &str)| json!({ "id": id, "title": title, "used": tree.backlinks(id).len() });
    Ok(Value::Object(page(args, "records", found.len(), 50, |offset, limit| found.iter().skip(offset).take(limit).map(entry).collect())))
}

pub fn get_entry(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let id = args.id("record");
    let record = cx.record(id)?;
    let tree = &*cx.tree;
    match record.rtype {
        RecordType::Individual => return Err(ApiError::arguments(ta!("„{id}“ ist eine Person. Lies sie mit get_person."))),
        RecordType::Family => return Err(ApiError::arguments(ta!("„{id}“ ist eine Familie. Lies sie mit get_family."))),
        _ => {}
    }
    let used = tree.backlinks(id);
    let mut out = page(args, "used_by", used.len(), 50, |offset, limit| used.iter().skip(offset).take(limit).map(|x| record_brief(tree, x)).collect());
    out.insert("id".into(), json!(id));
    out.insert("type".into(), json!(record.rtype.label()));
    out.insert("title".into(), json!(tree.title(id)));
    // The text of a note stands in the record line itself.
    put(&mut out, "text", record.node.text());
    out.insert("facts".into(), Value::Array(facts(tree, &record.node)));
    put_list(&mut out, "sources", citations(tree, &record.node).into_iter().filter(|_| record.rtype == RecordType::Media).collect());
    out.insert("check".into(), json!(check_of(&record.node)));
    Ok(Value::Object(out))
}

/// True if `older` is an ancestor of `younger`.
pub fn is_ancestor(tree: &Tree, older: &str, younger: &str) -> bool {
    let mut seen: HashSet<String> = HashSet::new();
    let mut queue = vec![younger.to_string()];
    while let Some(current) = queue.pop() {
        for (_, father, mother) in tree.parent_families(&current) {
            for parent in [father, mother].into_iter().flatten() {
                if parent == older {
                    return true;
                }
                if seen.insert(parent.clone()) {
                    queue.push(parent);
                }
            }
        }
    }
    false
}

fn generations(cx: &Cx<'_>, args: &Args, up: bool) -> Result<Value> {
    let id = args.id("person");
    cx.person(id)?;
    let tree = &*cx.tree;
    let depth = args.number("generations", 4);
    let mut seen: HashSet<String> = HashSet::from([id.to_string()]);
    let mut queue: VecDeque<(String, usize)> = VecDeque::from([(id.to_string(), 0)]);
    let mut found: Vec<(usize, String, String)> = Vec::new();
    let mut more = false;
    while let Some((current, generation)) = queue.pop_front() {
        let next: Vec<String> = if up { tree.parent_families(&current).into_iter().flat_map(|(_, f, m)| [f, m]).flatten().collect() } else { tree.children(&current) };
        for person in next {
            if seen.contains(&person) || tree.person(&person).is_none() {
                continue;
            }
            if generation >= depth {
                more = true;
                continue;
            }
            seen.insert(person.clone());
            found.push((generation + 1, person.clone(), current.clone()));
            queue.push_back((person, generation + 1));
        }
    }
    let entry = |(generation, person, via): &(usize, String, String)| {
        let mut out = person_brief(tree, person);
        out["generation"] = json!(generation);
        out[if up { "parent_of" } else { "child_of" }] = json!(via);
        out
    };
    let mut out = page(args, "persons", found.len(), 200, |offset, limit| found.iter().skip(offset).take(limit).map(entry).collect());
    out.insert("person".into(), person_brief(tree, id));
    out.insert("more_generations".into(), json!(more));
    Ok(Value::Object(out))
}

pub fn ancestors(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    generations(cx, args, true)
}

pub fn descendants(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    generations(cx, args, false)
}

pub fn relationship(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let (from, to) = (args.id("from"), args.id("to"));
    cx.person(from)?;
    cx.person(to)?;
    let tree = &*cx.tree;
    let Some(path) = relation::find(tree, from, to) else {
        return Ok(json!({ "related": false, "description": ta!("{} und {} sind im Stammbaum nicht verbunden.", tree.person_name(from), tree.person_name(to)), "path": [] }));
    };
    let steps: Vec<Value> = path
        .steps
        .iter()
        .map(|(step, person)| {
            let step = match step {
                relation::Step::Up => "parent",
                relation::Step::Down => "child",
                relation::Step::Partner => "partner",
            };
            json!({ "step": step, "id": person, "name": tree.person_name(person), "life": tree.lifespan(person) })
        })
        .collect();
    let what = relation::describe(tree, &path);
    Ok(json!({ "related": true, "relation": what, "description": ta!("{} ist für {}: {what}.", tree.person_name(to), tree.person_name(from)), "path": steps }))
}

pub fn severity_name(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Hint => "hint",
    }
}

pub fn run_checks(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    if let Some(id) = args.opt_id("record") {
        cx.record(id)?;
    }
    let tree = &*cx.tree;
    let all = checks::check(tree);
    let count = |s: Severity| all.iter().filter(|f| f.severity == s).count();
    let counts = json!({ "error": count(Severity::Error), "warning": count(Severity::Warning), "hint": count(Severity::Hint) });
    let least = match args.text("severity") {
        "error" => Severity::Error,
        "hint" => Severity::Hint,
        _ => Severity::Warning,
    };
    let found: Vec<_> = all.iter().filter(|f| f.severity <= least && args.opt_id("record").is_none_or(|id| id == f.xref)).collect();
    let entry = |f: &&checks::Finding| json!({ "severity": severity_name(f.severity), "kind": f.kind, "id": f.xref, "title": tree.title(&f.xref), "text": f.text });
    let mut out = page(args, "findings", found.len(), 50, |offset, limit| found.iter().skip(offset).take(limit).map(entry).collect());
    out.insert("counts".into(), counts);
    Ok(Value::Object(out))
}

pub fn duplicate_json(tree: &Tree, d: &checks::Duplicate) -> Value {
    json!({ "a": person_brief(tree, &d.a), "b": person_brief(tree, &d.b), "score": d.score, "reasons": d.reasons })
}

pub fn find_duplicates(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    if let Some(id) = args.opt_id("person") {
        cx.person(id)?;
    }
    let tree = &*cx.tree;
    let found: Vec<_> = checks::duplicates(tree).into_iter().filter(|d| args.opt_id("person").is_none_or(|id| d.a == id || d.b == id)).collect();
    Ok(Value::Object(page(args, "pairs", found.len(), 25, |offset, limit| found.iter().skip(offset).take(limit).map(|d| duplicate_json(tree, d)).collect())))
}

pub fn statistics(cx: &mut Cx<'_>, _: &Args) -> Result<Value> {
    let tree = &*cx.tree;
    let s = stats::compute(tree);
    let counted = |list: &[(String, usize)]| list.iter().map(|(name, n)| json!({ "name": name, "count": n })).collect::<Vec<_>>();
    let birth = |b: &Option<(i32, String)>| b.as_ref().map(|(year, id)| json!({ "year": year, "id": id, "name": tree.person_name(id) }));
    // The program shows these with one decimal as well.
    let round = |v: Option<f64>| v.map(|v| (v * 10.0).round() / 10.0);
    Ok(json!({
        "persons": s.persons,
        "male": s.males,
        "female": s.females,
        "sex_unknown": s.unknown_sex,
        "living": s.living,
        "families": s.families,
        "sources": s.sources,
        "repositories": s.repositories,
        "notes": s.notes,
        "media": s.media,
        "events": s.events,
        "places": s.places,
        "persons_with_source": s.persons_with_source,
        "earliest_birth": birth(&s.earliest_birth),
        "latest_birth": birth(&s.latest_birth),
        "average_age": { "male": round(s.average_age_male), "female": round(s.average_age_female) },
        "average_marriage_age": { "male": round(s.average_marriage_age_male), "female": round(s.average_marriage_age_female) },
        "average_children": round(s.average_children),
        "centuries": s.centuries.iter().map(|(from, births, deaths)| json!({ "from": from, "births": births, "deaths": deaths })).collect::<Vec<_>>(),
        "surnames": counted(&s.surnames),
        "given_names_male": counted(&s.given_male),
        "given_names_female": counted(&s.given_female),
        "oldest": s.oldest.iter().map(|(age, id)| json!({ "age": age, "id": id, "name": tree.person_name(id) })).collect::<Vec<_>>(),
        "births_per_month": s.birth_months,
    }))
}

pub fn list_places(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let tree = &*cx.tree;
    let locations = places::Locations::new(&cx.store.locations()?);
    let wanted = fold(args.text("text").trim());
    let found: Vec<_> = places::places(tree).into_iter().filter(|p| fold(&p.full).contains(&wanted)).collect();
    let entry = |p: &places::Place| {
        let mut out = json!({ "place": p.full, "used": p.uses.len() });
        if let Some(((lat, lon), exact)) = places::coords_of(p, &locations) {
            out["latitude"] = json!(lat);
            out["longitude"] = json!(lon);
            out["exact"] = json!(exact);
        }
        if args.flag("with_records") {
            out["records"] = p.uses.iter().take(200).map(|(id, tag)| json!({ "id": id, "tag": tag, "title": tree.title(id) })).collect();
        }
        out
    };
    Ok(Value::Object(page(args, "places", found.len(), 50, |offset, limit| found.iter().skip(offset).take(limit).map(entry).collect())))
}

/// What a step did to one record.
pub fn action_of(entry: &crate::store::LogEntry) -> &'static str {
    match (&entry.old, &entry.new) {
        (None, _) => "created",
        (_, None) => "deleted",
        _ => "changed",
    }
}

pub fn change_log(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let (id, limit) = (cx.tree.info.id, args.number("limit", 20));
    // A step can hold many records: read more rows until there are enough steps.
    let mut rows = limit * 8 + 1;
    let entries = loop {
        let entries = cx.store.log(id, rows)?;
        let steps = entries.iter().map(|e| e.group).collect::<HashSet<_>>().len();
        if entries.len() < rows || steps > limit {
            break entries;
        }
        rows *= 4;
    };
    let mut steps: Vec<Value> = Vec::new();
    let mut last = None;
    for entry in &entries {
        if last != Some(entry.group) {
            if steps.len() == limit {
                break;
            }
            last = Some(entry.group);
            steps.push(json!({ "step": entry.group, "time": entry.time, "label": entry.label, "undone": entry.undone, "records": [] }));
        }
        let mut record = json!({ "id": entry.xref, "action": action_of(entry) });
        if args.flag("with_text") {
            record["old"] = json!(entry.old);
            record["new"] = json!(entry.new);
        }
        if let Some(list) = steps.last_mut().and_then(|s| s["records"].as_array_mut()) {
            list.push(record);
        }
    }
    let (undo, redo) = (cx.store.next_step(id, true)?, cx.store.next_step(id, false)?);
    let step = |s: Option<(i64, String)>| s.map(|(step, label)| json!({ "step": step, "label": label }));
    Ok(json!({ "steps": steps, "next_undo": step(undo), "next_redo": step(redo) }))
}

/// The lines of a record, each with a plain line end.
pub fn text_of(node: &Node) -> String {
    gedcom::lines(&gedcom::write_record(node)).map(|(line, _)| format!("{line}\n")).collect()
}

pub fn get_record(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let id = args.id("record");
    let record = match (cx.tree.get(id), id) {
        (None, "HEAD") => cx.tree.header().ok_or_else(|| ApiError::not_found(ta!("Der Stammbaum hat keinen Dateikopf.")))?,
        _ => cx.record(id)?,
    };
    Ok(json!({ "id": id, "type": record.rtype.label(), "tag": record.node.tag, "gedcom": text_of(&record.node), "check": check_of(&record.node), "used_by": cx.tree.backlinks(id) }))
}

pub fn search_text(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let tree = &*cx.tree;
    let wanted = fold(args.text("text"));
    if wanted.trim().is_empty() {
        return Err(ApiError::arguments(ta!("„text“ ist leer. Gib an, wonach gesucht werden soll.")));
    }
    let rtype = args.opt("type").and_then(type_of);
    let mut found = Vec::new();
    for record in tree.records.iter().filter(|r| rtype.is_none_or(|t| r.rtype == t)) {
        let text = gedcom::write_record(&record.node);
        for (n, (line, _)) in gedcom::lines(&text).enumerate() {
            if fold(line).contains(&wanted) {
                found.push((record, n + 1, line.to_string()));
            }
        }
    }
    let entry = |(record, n, line): &(&crate::model::Record, usize, String)| {
        let id = if record.xref().is_empty() { record.node.tag.as_str() } else { record.xref() };
        let title = if record.xref().is_empty() { record.rtype.label().to_string() } else { tree.title(record.xref()) };
        json!({ "id": id, "title": title, "line": n, "text": line })
    };
    Ok(Value::Object(page(args, "lines", found.len(), 50, |offset, limit| found.iter().skip(offset).take(limit).map(entry).collect())))
}

pub fn export_text(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let text = cx.store.gedcom_text(cx.tree.info.id)?;
    let limit = args.number("max_bytes", 200_000);
    if text.len() > limit {
        return Err(ApiError::refused(ta!("Der Stammbaum ist als GEDCOM {} Bytes groß, erlaubt sind {limit}. Hol einzelne Datensätze mit get_record, suche mit search_text, schreibe eine Datei mit export_file oder setze max_bytes höher (bis 5000000).",
            text.len()
        )));
    }
    Ok(json!({ "bytes": text.len(), "gedcom": text }))
}
