//! The tools that change a tree. Each one checks what it was given, then makes one step in
//! the change log through `crate::edit`.

use crate::i18n::{t, ta, tf};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::read::{action_of, check_of, duplicate_json, fact_json, is_ancestor, is_structure, person_brief, severity_name, text_of};
use super::{Api, ApiError, Args, Cx, Result, plain_id};
use crate::checks::{self, Severity};
use crate::date::{self, Calendar, GedDate, Kind};
use crate::edit::{self, NewPerson, Part, Relation, Who};
use crate::gedcom::{self, Eol, Node, pointer_of};
use crate::model::{RecordType, Sex, Tree, links_of, parse_name};
use crate::store::Change;
use crate::tags::{self, ValueKind};

/// Records listed in the answer to a change (merging can touch hundreds).
const MAX_RECORDS: usize = 50;

// ----- the answer to a change -----

/// What every changing tool answers: whether something changed, the undo step and its records,
/// and what the check finds wrong with them now.
fn written(cx: &Cx<'_>, changed: bool, extra: Value) -> Result<Value> {
    let mut out = match extra {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    out.insert("changed".into(), json!(changed));
    if !changed {
        return Ok(Value::Object(out));
    }
    let step = cx.store.last_step();
    let entries = cx.store.log_step(cx.tree.info.id, step)?;
    out.insert("step".into(), json!(step));
    out.insert("label".into(), json!(entries.first().map(|e| e.label.as_str()).unwrap_or("")));
    out.insert("records".into(), entries.iter().take(MAX_RECORDS).map(|e| json!({ "id": e.xref, "action": action_of(e) })).collect());
    if entries.len() > MAX_RECORDS {
        out.insert("records_total".into(), json!(entries.len()));
    }
    let findings: Vec<Value> = checks::check(cx.tree)
        .into_iter()
        .filter(|f| f.severity != Severity::Hint && entries.iter().any(|e| e.xref == f.xref))
        .take(10)
        .map(|f| json!({ "severity": severity_name(f.severity), "id": f.xref, "text": f.text }))
        .collect();
    if !findings.is_empty() {
        out.insert("findings".into(), Value::Array(findings));
    }
    Ok(Value::Object(out))
}

/// Writes a changed copy of a record back.
fn save(cx: &mut Cx<'_>, id: &str, node: Node, label: &str) -> Result<bool> {
    Ok(edit::update_record(cx.store, cx.tree, id, label, |old, _| *old = node)?)
}

/// Line end for new lines.
fn eol_of(tree: &Tree) -> Eol {
    if tree.info.eol == Eol::None { Eol::Lf } else { tree.info.eol }
}

// ----- checking what was given -----

/// A text for a field with a single line.
fn one_line<'a>(args: &'a Args, key: &str) -> Result<&'a str> {
    let text = args.text(key).trim();
    if text.contains(['\n', '\r']) {
        return Err(ApiError::arguments(ta!("„{key}“ darf nur eine Zeile haben. Längere Texte gehören in eine Notiz (note).")));
    }
    Ok(text)
}

/// Free text must not look like a reference, or it would become one.
fn plain<'a>(key: &str, text: &'a str) -> Result<&'a str> {
    if pointer_of(text.trim()).is_some() {
        return Err(ApiError::arguments(ta!("„{key}“ sieht aus wie ein Verweis auf einen Datensatz ({}). Hier ist Text gemeint.", text.trim())));
    }
    Ok(text)
}

fn name_part(args: &Args, key: &str) -> Result<String> {
    let text = args.text(key);
    if text.contains('/') {
        return Err(ApiError::arguments(ta!("„{key}“ darf keinen Schrägstrich enthalten. Vornamen und Nachname werden getrennt angegeben (given, surname).")));
    }
    plain(key, text)?;
    Ok(text.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn sex_of(letter: &str) -> Sex {
    match letter {
        "M" => Sex::Male,
        "F" => Sex::Female,
        "X" => Sex::Other,
        _ => Sex::Unknown,
    }
}

/// Reads a date as the entry form does. The form keeps text it cannot read and marks it; a
/// caller without eyes gets an error instead and can say it in parentheses, which is how
/// GEDCOM writes a date in words. `current` is what stands there already.
fn date_of(text: &str, current: &str) -> Result<String> {
    let text = text.trim();
    if text.is_empty() || text == current.trim() {
        return Ok(text.to_string());
    }
    let mut gedcom = date::normalise_input(text);
    let mut date = GedDate::parse(&gedcom);
    let unreadable = |why: &str| {
        Err(ApiError::arguments(ta!("Das Datum „{text}“ {why}. Erlaubt sind zum Beispiel 12.3.1850, 3.1850, 1850, um 1850, vor 1900, nach 1900, 1850 - 1860, von 1850 bis 1860, seit 1850, bis 1860 oder GEDCOM wie 12 MAR 1850, ABT 1850, BET 1850 AND 1860, @#DJULIAN@ 12 MAR 1650. Eine Angabe in Worten steht in Klammern: (Ostern 1850). Es wurde nichts geändert."
        )))
    };
    if date.first.is_none() {
        return if gedcom.starts_with('(') && gedcom.ends_with(')') && gedcom.len() > 2 { Ok(gedcom) } else { unreadable(ta!("ist nicht lesbar")) };
    }
    // GEDCOM is written in capitals and with its own keywords, whatever was typed.
    if date.phrase.is_empty() {
        gedcom = gedcom.to_uppercase();
        let (keyword, rest) = gedcom.split_once(' ').unwrap_or((&gedcom, ""));
        let standard = match keyword.trim_end_matches('.') {
            "ABOUT" | "CIRCA" | "CA" | "C" | "ABT" => "ABT",
            "BEFORE" | "BEF" => "BEF",
            "AFTER" | "AFT" => "AFT",
            "BETWEEN" => "BET",
            _ => keyword,
        };
        gedcom = if rest.is_empty() { gedcom } else { format!("{standard} {rest}") };
        date = GedDate::parse(&gedcom);
    }
    for part in [date.first, date.second].into_iter().flatten() {
        let (year, month, day) = (part.year, part.month, part.day);
        let real = match part.calendar {
            Calendar::Gregorian => date::jd_to_gregorian(date::gregorian_to_jd(year, month, day)) == (year, month, day),
            // Every fourth year is a leap year in the Julian calendar.
            Calendar::Julian => date::jd_to_gregorian(date::gregorian_to_jd(if year % 4 == 0 { 2000 } else { 2001 }, month, day)).2 == day,
            _ => true,
        };
        if day > 0 && month > 0 && !real {
            return unreadable(ta!("gibt es im Kalender nicht"));
        }
    }
    if matches!(date.kind, Kind::Between | Kind::FromTo) {
        if let (Some(a), Some(b)) = (date.first, date.second) {
            if b.jd_range().1 < a.jd_range().0 {
                return unreadable(ta!("endet vor seinem Anfang"));
            }
        }
    }
    Ok(gedcom)
}

/// Lines that exist for families and not for persons.
fn is_family_fact(tag: &str) -> bool {
    matches!(tag, "MARR" | "DIV" | "ENGA" | "MARB" | "MARC" | "MARL" | "MARS" | "ANUL" | "DIVF")
}

/// Events without a value of their own ("Y" only says that they happened).
fn is_pure_event(tag: &str) -> bool {
    is_family_fact(tag)
        || matches!(
            tag,
            "BIRT" | "CHR" | "BAPM" | "DEAT" | "BURI" | "CREM" | "ADOP" | "CONF" | "FCOM" | "ORDN" | "NATU" | "EMIG" | "IMMI" | "CENS" | "PROB" | "WILL" | "GRAD" | "RETI" | "BARM" | "BASM" | "BLES" | "CHRA"
        )
}

/// Refuses tags that are no facts of this record or have their own tool.
fn check_tag(record: &Node, tag: &str) -> Result<()> {
    let rtype = RecordType::from_tag(&record.tag);
    if tag.is_empty() || !tag.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
        return Err(ApiError::arguments(ta!("„{tag}“ ist kein GEDCOM-Kennzeichen. Es besteht aus Großbuchstaben, zum Beispiel BIRT, DEAT, OCCU, NOTE.")));
    }
    let own_tool = match (record.tag.as_str(), tag) {
        ("INDI", "SEX") => ta!("Das Geschlecht setzt update_person."),
        ("INDI", "FAMC" | "FAMS") | ("FAM", "HUSB" | "WIFE" | "CHIL") => ta!("Verknüpfungen ändern add_relative, link_person und unlink_person."),
        ("INDI" | "FAM" | "OBJE" | "NOTE", "SOUR") => ta!("Quellen geben cite_source und uncite_source an."),
        (_, "CHAN" | "CONT" | "CONC" | "HEAD" | "TRLR") => ta!("Diese Zeile verwaltet TreeCraft selbst."),
        ("NOTE", _) => ta!("Den Text einer Notiz ändert update_note, alles andere replace_record."),
        _ => "",
    };
    if !own_tool.is_empty() {
        return Err(ApiError::refused(ta!("{tag} ist hier keine Angabe. {own_tool}")));
    }
    let fits = tag.starts_with('_') || tags::record_lines(rtype).contains(&tag) || (rtype == RecordType::Individual && tags::is_event(tag) && !is_family_fact(tag));
    // What stands there already may be changed, whatever it is.
    if fits || record.child(tag).is_some() {
        return Ok(());
    }
    let hint = match rtype {
        RecordType::Individual if is_family_fact(tag) => ta!(" Heirat, Scheidung und Verlobung stehen bei der Familie: nimm die Kennung aus partners von get_person.").to_string(),
        RecordType::Family if tags::is_event(tag) => ta!(" Das ist eine Angabe zu einer Person, nicht zur Familie.").to_string(),
        _ => String::new(),
    };
    Err(ApiError::arguments(ta!("{tag} passt nicht zu {}.{hint} Möglich sind: {} und eigene Kennzeichen mit _ am Anfang.", rtype.label(), tags::record_lines(rtype).join(", "))))
}

fn check_value(cx: &Cx<'_>, record: &Node, tag: &str, value: &str) -> Result<()> {
    if value.is_empty() {
        return Ok(());
    }
    match tags::value_kind(&record.tag, &record.tag, tag, value) {
        ValueKind::Pointer(rtype) => {
            let target = pointer_of(value).ok_or_else(|| ApiError::arguments(ta!("{tag} braucht als Wert einen Verweis auf einen Datensatz vom Typ {}, zum Beispiel @{}1@.", rtype.label(), &rtype.tag()[..1])))?;
            cx.record_of(target, rtype)?;
        }
        ValueKind::Choice(choices) if !choices.iter().any(|(v, _)| *v == value) => {
            return Err(ApiError::arguments(ta!("{tag} kann nur einer dieser Werte sein: {}.", choices.iter().map(|(v, l)| format!("{v} ({l})")).collect::<Vec<_>>().join(", "))));
        }
        ValueKind::Choice(_) => {}
        _ => {
            plain("value", value)?;
        }
    }
    if is_pure_event(tag) && value != "Y" {
        return Err(ApiError::arguments(ta!("{} hat keinen eigenen Wert. Gib date, place, type oder note an; value darf nur „Y“ sein (das Ereignis hat stattgefunden, mehr ist nicht bekannt).", tags::label(tag, &record.tag))));
    }
    if tag == "NAME" && value.contains(['\n', '\r']) {
        return Err(ApiError::arguments(ta!("Ein Name hat nur eine Zeile.")));
    }
    Ok(())
}

/// A source to cite with what the caller said about it.
struct Citation {
    source: String,
    page: Option<String>,
    quality: Option<String>,
    text: Option<String>,
}

fn quality_of(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_i64).map(|q| q.to_string())
}

/// The parameter `sources`: ids or objects with id, page and quality.
fn citations_of(cx: &Cx<'_>, args: &Args) -> Result<Vec<Citation>> {
    let mut out = Vec::new();
    for item in args.list("sources") {
        let text = |key: &str| item[key].as_str().map(|t| t.trim().to_string());
        let source = plain_id(item.as_str().or(item["source"].as_str()).unwrap_or("")).to_string();
        cx.record_of(&source, RecordType::Source)?;
        out.push(Citation { source, page: text("page"), quality: quality_of(item.get("quality")), text: text("text") });
    }
    Ok(out)
}

/// Cites a source at a line (or changes what is said about it there).
fn put_citation(line: &mut Node, citation: &Citation, eol: Eol) {
    if line.level == 0 {
        // Directly at a record: in front of the change date.
        if !line.children_of("SOUR").any(|c| c.pointer() == Some(&citation.source)) {
            let pos = edit::insert_fact(line, "SOUR", eol);
            line.children[pos].set_text(&format!("@{}@", citation.source), eol);
        }
    } else {
        edit::cite(line, &citation.source, eol);
    }
    let Some(cite) = line.children.iter_mut().find(|c| c.tag == "SOUR" && c.pointer() == Some(&citation.source)) else { return };
    for (tag, text) in [("PAGE", &citation.page), ("QUAY", &citation.quality)] {
        if let Some(text) = text {
            cite.set_child_text(tag, text, eol);
        }
    }
    if let Some(text) = &citation.text {
        match cite.child_mut("DATA") {
            Some(data) => data.set_child_text("TEXT", text, eol),
            None if text.is_empty() => {}
            None => {
                cite.add("DATA", "", eol).add("TEXT", text, eol);
            }
        }
    }
}

/// Sets the note written directly below a line; an empty text removes it. A reference to a
/// note record is added next to it.
fn put_note(cx: &Cx<'_>, line: &mut Node, text: &str, eol: Eol) -> Result<()> {
    if let Some(note) = pointer_of(text.trim()) {
        cx.record_of(note, RecordType::Note)?;
        if !line.children_of("NOTE").any(|c| c.pointer() == Some(note)) {
            line.add("NOTE", text.trim(), eol);
        }
        return Ok(());
    }
    match line.children.iter().position(|c| c.tag == "NOTE" && c.pointer().is_none()) {
        Some(pos) if text.trim().is_empty() => {
            line.children.remove(pos);
        }
        Some(pos) => line.children[pos].set_text(text.trim(), eol),
        None if text.trim().is_empty() => {}
        None => {
            line.add("NOTE", text.trim(), eol);
        }
    }
    Ok(())
}

// ----- persons -----

/// Reads the fields of a new person. `default_sex` follows from the relation; without one the
/// sex is guessed from the given name, as in the form.
fn new_person(cx: &Cx<'_>, args: &Args, default_sex: Sex) -> Result<(NewPerson, bool)> {
    let mut new = NewPerson { given: name_part(args, "given")?, surname: name_part(args, "surname")?, ..NewPerson::default() };
    new.birth_date = date_of(args.text("birth_date"), "")?;
    new.birth_place = plain("birth_place", one_line(args, "birth_place")?)?.to_string();
    new.death_date = date_of(args.text("death_date"), "")?;
    new.death_place = plain("death_place", one_line(args, "death_place")?)?.to_string();
    if [&new.given, &new.surname, &new.birth_date, &new.birth_place, &new.death_date, &new.death_place].iter().all(|t| t.is_empty()) {
        return Err(ApiError::arguments(ta!("Für eine neue Person fehlt jede Angabe. Gib mindestens given oder surname an; für jemanden, der schon im Stammbaum steht, die Kennung.")));
    }
    if let Some(source) = args.opt_id("source") {
        cx.record_of(source, RecordType::Source)?;
        new.source = Some(source.to_string());
    }
    let mut guessed = false;
    new.sex = match args.opt("sex") {
        Some(letter) => sex_of(letter),
        None if default_sex != Sex::Unknown => default_sex,
        None => {
            guessed = true;
            edit::guess_sex(cx.tree, &new.given)
        }
    };
    Ok((new, guessed))
}

/// The answer for a person that was just created.
fn created(cx: &Cx<'_>, id: &str, guessed: bool, mut extra: Value) -> Result<Value> {
    extra["id"] = json!(id);
    extra["person"] = person_brief(cx.tree, id);
    if guessed {
        extra["sex_guessed"] = json!(true);
    }
    let twins: Vec<Value> = checks::duplicates(cx.tree).iter().filter(|d| d.a == id || d.b == id).take(5).map(|d| duplicate_json(cx.tree, d)).collect();
    if !twins.is_empty() {
        extra["possible_duplicates"] = Value::Array(twins);
    }
    written(cx, true, extra)
}

pub fn create_person(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let (new, guessed) = new_person(cx, args, Sex::Unknown)?;
    let id = edit::create_person(cx.store, cx.tree, &new)?;
    created(cx, &id, guessed, json!({}))
}

pub fn add_relative(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let anchor = args.id("person");
    cx.person(anchor)?;
    let tree = &*cx.tree;
    let person = tree.person(anchor).cloned().unwrap_or_default();
    let relation = match args.text("relation") {
        "father" => Relation::Father,
        "mother" => Relation::Mother,
        "partner" => Relation::Partner,
        "sibling" => Relation::Sibling,
        _ => Relation::Child,
    };
    let existing = args.opt_id("existing");
    if let Some(other) = existing {
        cx.person(other)?;
        if let Some(key) = ["given", "surname", "sex", "birth_date", "birth_place", "death_date", "death_place", "source"].iter().find(|k| args.has(k)) {
            return Err(ApiError::arguments(ta!("Entweder existing (jemand, der schon im Stammbaum steht) oder Angaben zu einer neuen Person ({key}), nicht beides.")));
        }
        if other == anchor {
            return Err(ApiError::refused(ta!("Eine Person kann nicht mit sich selbst verknüpft werden.")));
        }
        let circle = match relation {
            Relation::Father | Relation::Mother => is_ancestor(tree, anchor, other),
            Relation::Child => is_ancestor(tree, other, anchor),
            Relation::Sibling => is_ancestor(tree, other, anchor) || is_ancestor(tree, anchor, other),
            Relation::Partner => false,
        };
        if circle {
            return Err(ApiError::refused(ta!("{} ist mit {} schon in gerader Linie verwandt; so würde jemand sein eigener Vorfahre. Prüfe die Kennungen mit relationship.", tree.person_name(other), tree.person_name(anchor))));
        }
        if relation == Relation::Partner {
            if let Some((fam, _)) = tree.partner_families(anchor).into_iter().find(|(_, p)| p.as_deref() == Some(other)) {
                return Err(ApiError::refused(ta!("Die beiden sind schon Partner in der Familie {fam}. Heirat und Scheidung trägst du dort mit add_fact ein.")));
            }
        }
    }
    let list = |fams: &[String]| fams.iter().map(|f| format!("{f} ({})", tree.title(f))).collect::<Vec<_>>().join(", ");
    let mut family = args.opt_id("family").map(str::to_string);
    match relation {
        Relation::Partner => {
            if family.is_some() {
                return Err(ApiError::arguments(ta!("Bei relation=partner entsteht immer eine neue Familie. Soll jemand als Partner in eine Familie, die es schon gibt: Person mit create_person anlegen, dann link_person mit role=partner.")));
            }
        }
        Relation::Father | Relation::Mother => {
            let taken = |f: &str| tree.family(f).and_then(|f| if relation == Relation::Father { f.husband.clone() } else { f.wife.clone() });
            match family.as_deref() {
                // No family has this name, so `edit` makes a new one.
                Some("new") => family = Some(String::new()),
                Some(f) => {
                    cx.family(f)?;
                    if !person.famc.iter().any(|x| x == f) {
                        return Err(ApiError::arguments(ta!("{} ist nicht Kind der Familie {f}. Elternfamilien: {}.", tree.person_name(anchor), if person.famc.is_empty() { ta!("keine (lass family weg)").into() } else { list(&person.famc) })));
                    }
                    if let Some(there) = taken(f) {
                        return Err(ApiError::refused(ta!("In der Familie {f} steht als {} schon {} ({there}). Ändere diese Person oder löse sie zuerst mit unlink_person; für ein zweites Elternpaar (Adoption, Pflege) family=new.", relation.label(), tree.person_name(&there))));
                    }
                }
                None => {
                    if let (false, Some(there)) = (person.famc.iter().any(|f| taken(f).is_none()), person.famc.iter().find_map(|f| taken(f))) {
                        return Err(ApiError::refused(ta!("{} hat schon jemanden als {}: {} ({there}). Ändere diese Person oder löse sie zuerst mit unlink_person; für ein zweites Elternpaar (Adoption, Pflege) family=new.", tree.person_name(anchor), relation.label(), tree.person_name(&there))));
                    }
                }
            }
        }
        Relation::Child => match family.as_deref() {
            Some(f) => {
                cx.family(f)?;
                if !person.fams.iter().any(|x| x == f) {
                    return Err(ApiError::arguments(ta!("{} ist nicht Partner in der Familie {f}. Eigene Familien: {}.", tree.person_name(anchor), if person.fams.is_empty() { ta!("keine (lass family weg)").into() } else { list(&person.fams) })));
                }
            }
            None if person.fams.len() > 1 => return Err(ApiError::arguments(ta!("{} hat mehrere Familien: {}. Gib mit family an, in welche das Kind gehört.", tree.person_name(anchor), list(&person.fams)))),
            None => {}
        },
        Relation::Sibling => {
            if let Some(f) = family.as_deref() {
                cx.family(f)?;
                if !person.famc.iter().any(|x| x == f) {
                    return Err(ApiError::arguments(ta!("{} ist nicht Kind der Familie {f}.", tree.person_name(anchor))));
                }
            }
        }
    }
    let revision = cx.tree.revision;
    let (id, guessed) = match existing {
        Some(other) => (edit::add_relative(cx.store, cx.tree, anchor, relation, Who::Existing(other), family.as_deref())?, false),
        None => {
            let sex = match (relation, person.sex) {
                (Relation::Father, _) | (Relation::Partner, Sex::Female) => Sex::Male,
                (Relation::Mother, _) | (Relation::Partner, Sex::Male) => Sex::Female,
                _ => Sex::Unknown,
            };
            let (new, guessed) = new_person(cx, args, sex)?;
            (edit::add_relative(cx.store, cx.tree, anchor, relation, Who::New(&new), family.as_deref())?, guessed)
        }
    };
    // The family both are in now.
    let tree = &*cx.tree;
    let families = |x: &str| tree.person(x).map(|p| p.fams.iter().chain(&p.famc).cloned().collect::<Vec<_>>()).unwrap_or_default();
    let theirs = families(&id);
    let shared: Vec<String> = families(anchor).into_iter().filter(|f| theirs.contains(f)).collect();
    let extra = json!({ "family": shared.last() });
    if existing.is_some() {
        let mut extra = extra;
        extra["id"] = json!(id);
        extra["person"] = person_brief(tree, &id);
        let changed = cx.tree.revision != revision;
        return written(cx, changed, extra);
    }
    created(cx, &id, guessed, extra)
}

pub fn update_person(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let id = args.id("person");
    let mut node = cx.person(id)?.node.clone();
    let eol = eol_of(cx.tree);
    if !["given", "surname", "sex"].iter().any(|k| args.has(k)) {
        return Err(ApiError::arguments(ta!("Gib given, surname oder sex an. Geburt, Tod und alles andere ändern add_fact und change_fact.")));
    }
    let old = node.child("NAME").map(|n| parse_name(&n.text(), Some(n))).unwrap_or_default();
    let given = if args.has("given") { name_part(args, "given")? } else { old.given.clone() };
    let surname = if args.has("surname") { name_part(args, "surname")? } else { old.surname.clone() };
    let mut what = Vec::new();
    if given != old.given || surname != old.surname {
        edit::set_name(&mut node, &given, &surname, eol);
        what.push(t!("Name"));
    }
    if let Some(sex) = args.opt("sex").map(sex_of) {
        if cx.tree.person(id).map(|p| p.sex) != Some(sex) || node.child("SEX").is_none() {
            edit::set_sex(&mut node, sex, eol);
            what.push(t!("Geschlecht"));
        }
    }
    let label = tf!("{} geändert: {}", what.join(", "), cx.tree.person_name(id));
    let changed = save(cx, id, node, &label)?;
    let extra = json!({ "id": id, "person": person_brief(cx.tree, id) });
    written(cx, changed, extra)
}

// ----- facts -----

fn fact_label(record: &Node, tag: &str) -> String {
    tags::label(tag, &record.tag)
}

/// Finds the fact a call means and makes sure it is the one the caller has seen.
fn locate(cx: &Cx<'_>, record: &Node, args: &Args) -> Result<usize> {
    let (tag, nth) = (args.text("tag"), args.number("nth", 0));
    let count = record.children_of(tag).count();
    let id = record.xref.as_str();
    let get = match record.tag.as_str() {
        "INDI" => "get_person",
        "FAM" => "get_family",
        _ => "get_entry",
    };
    let Some(pos) = edit::fact_position(record, tag, nth) else {
        let have: Vec<String> = {
            let mut tags: Vec<&str> = record.children.iter().map(|c| c.tag.as_str()).filter(|t| !is_structure(&record.tag, t, 1)).collect();
            tags.dedup();
            tags.iter().map(|t| t.to_string()).collect()
        };
        return Err(ApiError::not_found(match count {
            0 => ta!("{} hat keine Angabe {tag}. Vorhanden: {}. Neue legt add_fact an.", cx.tree.title(id), if have.is_empty() { "keine".into() } else { have.join(", ") }),
            n => ta!("{} hat {n} Angabe(n) {tag}; nth zählt ab 0 und kann höchstens {} sein. Lies den Datensatz mit {get}.", cx.tree.title(id), n - 1),
        }));
    };
    if args.opt("check").is_some_and(|c| c != check_of(&record.children[pos])) {
        return Err(ApiError::refused(ta!("Die Angabe {tag} (nth {nth}) hat sich geändert, seit du sie gelesen hast. Lies den Datensatz noch einmal mit {get} und entscheide dann neu. Es wurde nichts geändert.")));
    }
    if count > 1 && !args.has("nth") {
        return Err(ApiError::arguments(ta!("{} hat {count} Angaben {tag}. Gib mit nth an, welche gemeint ist (0 bis {}); {get} zeigt sie.", cx.tree.title(id), count - 1)));
    }
    Ok(pos)
}

/// Writes the given parts into a fact; what was not given stays.
fn write_fact(cx: &Cx<'_>, record: &Node, fact: &mut Node, args: &Args, eol: Eol) -> Result<()> {
    let tag = fact.tag.clone();
    if let Some(value) = args.opt("value") {
        let value = value.trim();
        if fact.pointer().is_some() && pointer_of(value).is_none() && !value.is_empty() {
            return Err(ApiError::refused(ta!("Diese Angabe verweist auf den Datensatz {}. Ändere den Text dort (update_note oder change_fact) oder gib einen anderen Verweis an.", fact.value)));
        }
        check_value(cx, record, &tag, value)?;
        edit::set_part(fact, Part::Value, value, eol);
    }
    let dated = tags::is_event(&tag) || tag.starts_with('_');
    if !dated && (!args.text("date").trim().is_empty() || !args.text("place").trim().is_empty()) {
        return Err(ApiError::arguments(ta!("{} hat weder Datum noch Ort.", fact_label(record, &tag))));
    }
    if let Some(date) = args.opt("date") {
        edit::set_part(fact, Part::Date, &date_of(date, &fact.child_text("DATE"))?, eol);
    }
    if args.has("place") {
        edit::set_part(fact, Part::Place, plain("place", one_line(args, "place")?)?, eol);
    }
    if args.has("type") {
        edit::set_part(fact, Part::Type, plain("type", one_line(args, "type")?)?, eol);
    }
    if let Some(note) = args.opt("note") {
        put_note(cx, fact, note, eol)?;
    }
    for citation in citations_of(cx, args)? {
        put_citation(fact, &citation, eol);
    }
    Ok(())
}

pub fn add_fact(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let (id, tag) = (args.id("record"), args.text("tag"));
    let old = cx.record(id)?.node.clone();
    check_tag(&old, tag)?;
    let eol = eol_of(cx.tree);
    let mut node = old.clone();
    let pos = match (node.tag.as_str(), tag) {
        // The first name belongs to update_person; more names stand behind it.
        ("INDI", "NAME") => {
            let last = node.children.iter().rposition(|c| c.tag == "NAME").ok_or_else(|| ApiError::refused(ta!("Die Person hat noch keinen Namen. Den ersten setzt update_person.")))?;
            node.children.insert(last + 1, Node::new(1, "NAME", "").with_eol(eol));
            last + 1
        }
        _ => edit::insert_fact(&mut node, tag, eol),
    };
    write_fact(cx, &old, &mut node.children[pos], args, eol)?;
    if edit::is_empty_fact(&node.children[pos]) {
        return Err(ApiError::arguments(ta!("Zu {} fehlt jede Angabe. Gib value, date, place, type, note oder sources an.{}", fact_label(&old, tag), if is_pure_event(tag) { ta!(" Weißt du nur, dass es stattgefunden hat: value=Y.") } else { "" })));
    }
    let nth = node.children[..pos].iter().filter(|c| c.tag == tag).count();
    let label = tf!("{} hinzugefügt: {}", fact_label(&old, tag), cx.tree.title(id));
    let changed = save(cx, id, node, &label)?;
    let extra = json!({ "id": id, "fact": fact_now(cx, id, tag, nth) });
    written(cx, changed, extra)
}

fn fact_now(cx: &Cx<'_>, id: &str, tag: &str, nth: usize) -> Value {
    let fact = cx.tree.node(id).and_then(|n| edit::fact_position(n, tag, nth).map(|p| fact_json(cx.tree, &n.tag, &n.children[p], nth)));
    fact.unwrap_or_default()
}

pub fn change_fact(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let (id, tag, nth) = (args.id("record"), args.text("tag"), args.number("nth", 0));
    let old = cx.record(id)?.node.clone();
    check_tag(&old, tag)?;
    if old.tag == "INDI" && tag == "NAME" && nth == 0 {
        return Err(ApiError::refused(ta!("Den ersten Namen (nth 0) ändert update_person mit given und surname.")));
    }
    let pos = locate(cx, &old, args)?;
    if !["value", "date", "place", "type", "note", "sources"].iter().any(|k| args.has(k)) {
        return Err(ApiError::arguments(ta!("Es fehlt, was sich ändern soll: value, date, place, type, note oder sources. Ein leerer Text entfernt die Zeile.")));
    }
    let mut node = old.clone();
    write_fact(cx, &old, &mut node.children[pos], args, eol_of(cx.tree))?;
    // As in the form: a fact that says nothing any more goes away.
    let removed = edit::is_empty_fact(&node.children[pos]) && !edit::is_empty_fact(&old.children[pos]);
    if removed {
        node.children.remove(pos);
    }
    let label = tf!("{} geändert: {}", fact_label(&old, tag), cx.tree.title(id));
    let changed = save(cx, id, node, &label)?;
    let extra = if removed { json!({ "id": id, "fact": null, "removed": true }) } else { json!({ "id": id, "fact": fact_now(cx, id, tag, nth) }) };
    written(cx, changed, extra)
}

pub fn remove_fact(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let (id, tag) = (args.id("record"), args.text("tag"));
    let mut node = cx.record(id)?.node.clone();
    check_tag(&node, tag)?;
    if node.tag == "INDI" && tag == "NAME" && args.number("nth", 0) == 0 {
        return Err(ApiError::refused(ta!("Der erste Name einer Person lässt sich nicht entfernen, nur ändern (update_person).")));
    }
    let pos = locate(cx, &node, args)?;
    let removed = node.children.remove(pos);
    let label = tf!("{} entfernt: {}", fact_label(&node, tag), cx.tree.title(id));
    let changed = save(cx, id, node, &label)?;
    written(cx, changed, json!({ "id": id, "removed": text_of(&removed) }))
}

// ----- sources, notes, repositories -----

/// The line a citation stands at: a fact, or the record itself without a tag.
fn cited_line(cx: &Cx<'_>, node: &Node, args: &Args) -> Result<Option<usize>> {
    match args.opt("tag") {
        Some("NAME") if node.tag == "INDI" => locate(cx, node, args).map(Some),
        Some(tag) => {
            check_tag(node, tag)?;
            locate(cx, node, args).map(Some)
        }
        None if args.has("nth") || args.has("check") => Err(ApiError::arguments(ta!("nth und check gehören zu einer Angabe: gib auch tag an."))),
        None => Ok(None),
    }
}

fn line_of(record: &mut Node, line: Option<usize>) -> &mut Node {
    match line {
        Some(pos) => &mut record.children[pos],
        None => record,
    }
}

pub fn cite_source(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let (id, source) = (args.id("record"), args.id("source"));
    cx.record_of(source, RecordType::Source)?;
    let mut node = cx.record(id)?.node.clone();
    let line = cited_line(cx, &node, args)?;
    if line.is_none() && !matches!(node.tag.as_str(), "INDI" | "FAM" | "OBJE" | "NOTE") {
        return Err(ApiError::refused(ta!("Bei {} lässt sich keine Quelle angeben.", RecordType::from_tag(&node.tag).label())));
    }
    let given = |key: &str| args.has(key).then(|| args.text(key).trim().to_string());
    plain("page", one_line(args, "page")?)?;
    let citation = Citation { source: source.to_string(), page: given("page"), quality: quality_of(args.0.get("quality")), text: given("text") };
    let eol = eol_of(cx.tree);
    put_citation(line_of(&mut node, line), &citation, eol);
    let label = tf!("Quelle angegeben: {}", cx.tree.title(source));
    let changed = save(cx, id, node, &label)?;
    let mut extra = json!({ "id": id });
    if let Some(tag) = args.opt("tag") {
        extra["fact"] = fact_now(cx, id, tag, args.number("nth", 0));
    }
    written(cx, changed, extra)
}

pub fn uncite_source(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let (id, source) = (args.id("record"), args.id("source"));
    let mut node = cx.record(id)?.node.clone();
    let line = cited_line(cx, &node, args)?;
    if !edit::uncite(line_of(&mut node, line), source) {
        return Err(ApiError::not_found(ta!("Die Quelle „{source}“ ist dort nicht angegeben. Wo sie steht, zeigen get_person, get_family und get_entry; ohne tag ist der ganze Datensatz gemeint.")));
    }
    let label = tf!("Quelle entfernt: {}", cx.tree.title(source));
    let changed = save(cx, id, node, &label)?;
    let mut extra = json!({ "id": id });
    if let Some(tag) = args.opt("tag") {
        extra["fact"] = fact_now(cx, id, tag, args.number("nth", 0));
    }
    written(cx, changed, extra)
}

/// Creates a record from texts, in the order given; empty ones are left out.
fn create_from(cx: &mut Cx<'_>, rtype: RecordType, args: &Args, lines: &[(&str, &str)]) -> Result<Value> {
    for (key, _) in lines {
        plain(key, args.text(key))?;
    }
    let texts: Vec<(&str, &str)> = lines.iter().map(|(key, tag)| (*tag, args.text(key).trim())).filter(|(_, t)| !t.is_empty()).collect();
    let repository = args.opt_id("repository").map(|r| format!("@{r}@"));
    let id = edit::create_record(cx.store, cx.tree, rtype, &tf!("{} angelegt", rtype.label()), |node, eol| {
        for (tag, text) in &texts {
            node.add(tag, text, eol);
        }
        if let Some(repository) = &repository {
            let line = node.add("REPO", repository, eol);
            if !args.text("call_number").trim().is_empty() {
                line.add("CALN", args.text("call_number").trim(), eol);
            }
        }
        if !args.text("note").trim().is_empty() {
            node.add("NOTE", args.text("note").trim(), eol);
        }
    })?;
    let extra = json!({ "id": id, "title": cx.tree.title(&id) });
    written(cx, true, extra)
}

fn check_note(cx: &Cx<'_>, args: &Args) -> Result<()> {
    if let Some(note) = pointer_of(args.text("note").trim()) {
        cx.record_of(note, RecordType::Note)?;
    }
    Ok(())
}

pub fn create_source(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    if args.text("title").trim().is_empty() {
        return Err(ApiError::arguments(ta!("Eine Quelle braucht einen Titel (title).")));
    }
    match args.opt_id("repository") {
        Some(repository) => {
            cx.record_of(repository, RecordType::Repository)?;
        }
        None if args.has("call_number") => return Err(ApiError::arguments(ta!("Die Signatur (call_number) gehört zu einem Archiv: gib auch repository an."))),
        None => {}
    }
    check_note(cx, args)?;
    create_from(cx, RecordType::Source, args, &[("title", "TITL"), ("abbreviation", "ABBR"), ("author", "AUTH"), ("publication", "PUBL"), ("text", "TEXT")])
}

pub fn create_repository(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    if args.text("name").trim().is_empty() {
        return Err(ApiError::arguments(ta!("Ein Archiv braucht einen Namen (name).")));
    }
    check_note(cx, args)?;
    create_from(cx, RecordType::Repository, args, &[("name", "NAME"), ("address", "ADDR"), ("phone", "PHON"), ("email", "EMAIL"), ("website", "WWW")])
}

pub fn create_note(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let text = plain("text", args.text("text").trim())?;
    if text.is_empty() {
        return Err(ApiError::arguments(ta!("Die Notiz ist leer (text).")));
    }
    let id = edit::create_record(cx.store, cx.tree, RecordType::Note, t!("Notiz angelegt"), |node, eol| node.set_text(text, eol))?;
    let extra = json!({ "id": id, "title": cx.tree.title(&id) });
    written(cx, true, extra)
}

pub fn update_note(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let id = args.id("note");
    let mut node = cx.record_of(id, RecordType::Note)?.node.clone();
    let text = plain("text", args.text("text").trim())?;
    if text.is_empty() {
        return Err(ApiError::arguments(ta!("Der neue Text ist leer. Soll die Notiz weg, nimm delete_record.")));
    }
    if node.text() != text {
        node.set_text(text, eol_of(cx.tree));
    }
    let label = tf!("Notiz geändert: {}", cx.tree.title(id));
    let changed = save(cx, id, node, &label)?;
    let extra = json!({ "id": id, "title": cx.tree.title(id) });
    written(cx, changed, extra)
}

// ----- links, deleting, merging -----

pub fn link_person(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let (fam, person, as_child) = (args.id("family"), args.id("person"), args.text("role") == "child");
    cx.family(fam)?;
    cx.person(person)?;
    let tree = &*cx.tree;
    let family = tree.family(fam).cloned().unwrap_or_default();
    let partners: Vec<&String> = family.husband.iter().chain(&family.wife).collect();
    let (is_partner, is_child) = (partners.iter().any(|p| *p == person), family.children.iter().any(|c| c == person));
    if (is_partner && as_child) || (is_child && !as_child) {
        return Err(ApiError::refused(ta!("{} gehört schon als {} zur Familie {fam}.", tree.person_name(person), if is_child { t!("Kind") } else { t!("Partner") })));
    }
    let circle = if as_child { partners.iter().any(|p| is_ancestor(tree, person, p)) } else { family.children.iter().any(|c| c == person || is_ancestor(tree, c, person)) };
    if circle {
        return Err(ApiError::refused(ta!("So würde jemand sein eigener Vorfahre. Prüfe die Kennungen mit relationship und get_family.")));
    }
    if !as_child && !is_partner && partners.len() == 2 {
        return Err(ApiError::refused(ta!("Die Familie {fam} hat schon zwei Partner ({}). Eine weitere Partnerschaft legt add_relative mit relation=partner als eigene Familie an.", tree.title(fam))));
    }
    // Already linked on both sides: `edit` would only repeat a partner.
    let linked_back = tree.person(person).is_some_and(|p| if as_child { &p.famc } else { &p.fams }.iter().any(|f| f == fam));
    let changed = if is_partner {
        if !linked_back {
            return Err(ApiError::refused(ta!("Die Familie {fam} nennt {} schon, nur die Gegenseite fehlt. Löse die Verknüpfung mit unlink_person und stelle sie dann neu her.", tree.person_name(person))));
        }
        false
    } else {
        edit::join_family(cx.store, cx.tree, fam, person, as_child)?
    };
    let extra = json!({ "family": fam, "title": cx.tree.title(fam), "person": person });
    written(cx, changed, extra)
}

pub fn unlink_person(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let (fam, person) = (args.id("family"), args.id("person"));
    let family = &cx.family(fam)?.node;
    let member = |node: &Node, tags: &[&str], target: &str| node.children.iter().any(|c| tags.contains(&c.tag.as_str()) && c.pointer() == Some(target));
    if !member(family, &["HUSB", "WIFE", "CHIL"], person) && !member(&cx.person(person)?.node, &["FAMS", "FAMC"], fam) {
        return Err(ApiError::not_found(ta!("{} gehört nicht zur Familie {fam}. Wer dazugehört, zeigt get_family.", cx.tree.person_name(person))));
    }
    cx.person(person)?;
    let changed = edit::unlink_from_family(cx.store, cx.tree, fam, person)?;
    let extra = json!({ "family": fam, "person": person, "family_deleted": cx.tree.get(fam).is_none() });
    written(cx, changed, extra)
}

pub fn sort_children(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let fam = args.id("family");
    cx.family(fam)?;
    let changed = edit::sort_children(cx.store, cx.tree, fam)?;
    let children: Vec<Value> = cx.tree.family(fam).map(|f| f.children.iter().map(|c| person_brief(cx.tree, c)).collect()).unwrap_or_default();
    written(cx, changed, json!({ "family": fam, "children": children }))
}

fn check_seen(node: &Node, id: &str, args: &Args) -> Result<()> {
    if args.opt("check").is_some_and(|c| c != check_of(node)) {
        return Err(ApiError::refused(ta!("Der Datensatz {id} hat sich geändert, seit du ihn gelesen hast. Lies ihn noch einmal und entscheide dann neu. Es wurde nichts geändert.")));
    }
    Ok(())
}

pub fn delete_record(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let id = args.id("record");
    let record = cx.record(id)?;
    check_seen(&record.node, id, args)?;
    if cx.tree.header().is_some_and(|h| links_of(&h.node).iter().any(|(_, t)| t == id)) {
        return Err(ApiError::refused(ta!("Auf {id} verweist der Dateikopf des Stammbaums; dieser Datensatz muss bleiben.")));
    }
    let title = cx.tree.title(id);
    let changed = edit::delete_record(cx.store, cx.tree, id)?;
    written(cx, changed, json!({ "id": id, "title": title }))
}

pub fn merge_records(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let (keep, drop) = (args.id("keep"), args.id("drop"));
    let (a, b) = (cx.record(keep)?.rtype, cx.record(drop)?.rtype);
    if keep == drop || a != b {
        return Err(ApiError::arguments(ta!("Nur zwei verschiedene Datensätze derselben Art lassen sich zusammenführen.")));
    }
    if is_ancestor(cx.tree, keep, drop) || is_ancestor(cx.tree, drop, keep) {
        return Err(ApiError::refused(ta!("Eine der beiden Personen ist Vorfahre der anderen; das ist nicht dieselbe Person.")));
    }
    let changed = edit::merge_records(cx.store, cx.tree, keep, drop)?;
    let extra = json!({ "id": keep, "title": cx.tree.title(keep) });
    written(cx, changed, extra)
}

// ----- undo -----

/// Whether the step came over this interface. The language, and with it the mark of an AI,
/// may have changed since.
fn is_own(label: &str, prefix: &str) -> bool {
    const AI: [&str; 2] = ["KI: ", "AI: "];
    label.starts_with(prefix) || (AI.contains(&prefix) && AI.iter().any(|p| label.starts_with(p)))
}

fn step_back(cx: &mut Cx<'_>, args: &Args, backwards: bool) -> Result<Value> {
    let word = if backwards { ta!("zurücknehmen") } else { ta!("wiederholen") };
    let Some((step, label)) = cx.store.next_step(cx.tree.info.id, backwards)? else {
        return Err(ApiError::refused(ta!("Es gibt keinen Schritt, den man {word} könnte.")));
    };
    match args.int("step") {
        Some(wanted) if wanted != step => {
            return Err(ApiError::refused(ta!("Als Nächstes lässt sich Schritt {step} („{label}“) {word}, nicht Schritt {wanted}. Es geht nur der Reihe nach; die Schritte zeigt change_log.")));
        }
        None if !is_own(&label, cx.store.label_prefix) => {
            return Err(ApiError::refused(ta!("Schritt {step} („{label}“) stammt nicht aus dieser Sitzung, sondern vom Nutzer oder von einem anderen Programm. Frage den Nutzer; wenn er es will, rufe das Werkzeug mit step={step} auf.")));
        }
        _ => {}
    }
    let result = if backwards { cx.store.undo_tree(cx.tree) } else { cx.store.redo_tree(cx.tree) }?;
    let next = cx.store.next_step(cx.tree.info.id, true)?.map(|(step, label)| json!({ "step": step, "label": label }));
    let records: Vec<Value> = cx.store.log_step(cx.tree.info.id, step)?.iter().take(MAX_RECORDS).map(|e| json!({ "id": e.xref, "action": action_of(e) })).collect();
    Ok(json!({ "changed": result.is_some(), "step": step, "label": label, "records": records, "next_undo": next }))
}

pub fn undo(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    step_back(cx, args, true)
}

pub fn redo(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    step_back(cx, args, false)
}

// ----- GEDCOM text -----

/// Reads one record from text. Unlike `parse_edited_record`, which checks it, this keeps
/// spaces at the end of a line: in front of a CONC line they belong to the text.
fn parse_text(text: &str, eol: Eol) -> Result<Node> {
    gedcom::parse_edited_record(text, eol).map_err(|e| ApiError::arguments(ta!("{e} Jede Zeile besteht aus Ebene, Kennzeichen und Wert, zum Beispiel „1 OCCU Schmied“. Es wurde nichts geändert.")))?;
    let lines: String = gedcom::lines(text).filter(|(line, _)| !line.trim().is_empty()).map(|(line, _)| format!("{line}{}", eol.as_str())).collect();
    Ok(gedcom::parse_record(&lines))
}

/// Every reference in `node` that is not in `known` must lead to a record of the right type.
fn check_links(cx: &Cx<'_>, node: &Node, known: &[(String, String)]) -> Result<()> {
    for (tag, target) in links_of(node) {
        if target == node.xref || known.iter().any(|(t, x)| *t == tag && *x == target) {
            continue;
        }
        let there = cx.tree.get(&target).ok_or_else(|| ApiError::refused(ta!("{tag} verweist auf @{target}@, das es nicht gibt. Lege den Datensatz zuerst an oder nimm die Zeile heraus. Es wurde nichts geändert.")))?;
        if let ValueKind::Pointer(rtype) = tags::value_kind(&node.tag, &node.tag, &tag, &format!("@{target}@")) {
            if there.rtype != rtype {
                return Err(ApiError::refused(ta!("{tag} muss auf einen Datensatz vom Typ {} verweisen, @{target}@ ist aber {}. Es wurde nichts geändert.", rtype.label(), there.rtype.label())));
            }
        }
    }
    Ok(())
}

pub fn replace_record(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let id = args.id("record");
    let record = cx.record(id)?;
    let (row, old) = (record.id, record.node.clone());
    check_seen(&old, id, args)?;
    let eol = eol_of(cx.tree);
    let node = parse_text(args.text("gedcom"), eol)?;
    if node.tag != old.tag || node.xref != old.xref {
        return Err(ApiError::refused(ta!("Die erste Zeile muss „0 @{}@ {}“ bleiben: Kennung und Art eines Datensatzes ändern sich nicht. Es wurde nichts geändert.", old.xref, old.tag)));
    }
    check_links(cx, &node, &links_of(&old))?;
    let label = tf!("{} als GEDCOM-Text bearbeitet", cx.tree.title(id));
    // The same lines with other line ends are no change.
    let changed = text_of(&node) != text_of(&old) && edit::save_record(cx.store, cx.tree, row, node, &label)?;
    let now = cx.record(id)?;
    let extra = json!({ "id": id, "title": cx.tree.title(id), "gedcom": text_of(&now.node), "check": check_of(&now.node) });
    written(cx, changed, extra)
}

pub fn create_record(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    let mut node = parse_text(args.text("gedcom"), eol_of(cx.tree))?;
    let rtype = RecordType::from_tag(&node.tag);
    if matches!(rtype, RecordType::Header | RecordType::Trailer) {
        return Err(ApiError::refused(ta!("Dateikopf und Dateiende gibt es schon; sie lassen sich nicht anlegen.")));
    }
    let known = tags::record_lines(rtype).len() > 1 || node.tag.starts_with('_') || node.tag == "SUBN";
    if !known {
        return Err(ApiError::arguments(ta!("„{}“ ist keine Art von Datensatz. Üblich sind INDI, FAM, SOUR, REPO, NOTE, OBJE, SUBM oder eigene mit _ am Anfang.", node.tag)));
    }
    if node.xref.is_empty() {
        node.xref = cx.tree.new_xref(rtype, &[]);
    } else if cx.tree.get(&node.xref).is_some() {
        return Err(ApiError::refused(ta!("Die Kennung @{}@ gehört schon zu „{}“. Lass sie weg (0 {} …), dann vergibt TreeCraft eine freie; ändern geht mit replace_record.", node.xref, cx.tree.title(&node.xref), node.tag)));
    } else if pointer_of(&format!("@{}@", node.xref)).is_none() || node.xref.len() > 60 {
        return Err(ApiError::arguments(ta!("@{}@ ist keine gültige Kennung. Lass sie weg, dann vergibt TreeCraft eine freie.", node.xref)));
    }
    check_links(cx, &node, &[])?;
    let id = node.xref.clone();
    let label = tf!("{} aus GEDCOM-Text angelegt", rtype.label());
    cx.store.commit(cx.tree, &label, vec![Change::Insert { node }])?;
    let extra = json!({ "id": id, "title": cx.tree.title(&id) });
    written(cx, true, extra)
}

// ----- files and trees -----

/// A path given by the caller: absolute, `~/` stands for the user's folder.
fn path_of(text: &str) -> Result<PathBuf> {
    let text = text.trim();
    let path = match (text.strip_prefix("~/"), dirs::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(text),
    };
    if !path.is_absolute() {
        return Err(ApiError::arguments(ta!("„{text}“ ist kein vollständiger Pfad. Gib ihn vom Anfang an, zum Beispiel ~/Documents/familie.ged.")));
    }
    Ok(path)
}

fn file_error(path: &Path, e: std::io::Error) -> ApiError {
    let why = match e.kind() {
        std::io::ErrorKind::NotFound => ta!("Datei oder Ordner gibt es nicht").to_string(),
        std::io::ErrorKind::PermissionDenied => ta!("der Zugriff ist nicht erlaubt").to_string(),
        _ => e.to_string(),
    };
    ApiError::new(super::ErrorKind::Storage, format!("{}: {why}.", path.display()))
}

pub fn export_file(cx: &mut Cx<'_>, args: &Args) -> Result<Value> {
    use std::io::Write;
    let path = path_of(args.text("path"))?;
    // Only GEDCOM files: this tool must not be a way to write over anything else.
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ged")) {
        return Err(ApiError::arguments(ta!("Der Dateiname muss auf .ged enden.")));
    }
    let exported = cx.store.export_with_places(cx.tree.info.id, args.flag("utf8"))?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true);
    if args.flag("overwrite") { options.create(true).truncate(true) } else { options.create_new(true) };
    let mut file = options.open(&path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            ApiError::refused(ta!("{} gibt es schon. Nimm einen anderen Namen, oder overwrite=true, wenn der Nutzer sie ersetzen will.", path.display()))
        } else {
            file_error(&path, e)
        }
    })?;
    file.write_all(&exported.bytes).map_err(|e| file_error(&path, e))?;
    Ok(json!({ "path": path.to_string_lossy(), "bytes": exported.bytes.len(), "encoding": exported.encoding.name(), "places_with_coordinates": exported.coords, "note": exported.note }))
}

/// Larger files are not GEDCOM.
const MAX_FILE: u64 = 1 << 30;

pub fn import_gedcom(api: &mut Api, args: &Args) -> Result<Value> {
    let (bytes, source, name) = match (args.opt("path"), args.opt("text")) {
        (Some(path), None) => {
            let path = path_of(path)?;
            let about = std::fs::metadata(&path).map_err(|e| file_error(&path, e))?;
            if !about.is_file() || about.len() > MAX_FILE {
                return Err(ApiError::arguments(ta!("{} ist keine GEDCOM-Datei.", path.display())));
            }
            let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            (std::fs::read(&path).map_err(|e| file_error(&path, e))?, path.to_string_lossy().into_owned(), name)
        }
        (None, Some(text)) => (text.as_bytes().to_vec(), String::new(), t!("Import").to_string()),
        _ => return Err(ApiError::arguments(ta!("Gib entweder path (Datei) oder text (GEDCOM-Text) an."))),
    };
    let name = args.opt("name").map(str::trim).filter(|n| !n.is_empty()).unwrap_or(&name);
    let title = args.opt("title").map(str::trim).filter(|n| !n.is_empty()).unwrap_or(name);
    let report = api.store.import(name, title, &bytes, &source)?;
    let info = api.store.tree_info(report.tree_id)?;
    Ok(json!({ "tree": info.name, "title": info.title, "records": report.records, "encoding": report.encoding.name() }))
}

pub fn create_tree(api: &mut Api, args: &Args) -> Result<Value> {
    let name = args.text("name").trim();
    if name.is_empty() {
        return Err(ApiError::arguments(ta!("Der Stammbaum braucht einen Namen (name).")));
    }
    let title = args.opt("title").map(str::trim).filter(|n| !n.is_empty()).unwrap_or(name);
    let id = api.store.create_tree(name, title)?;
    let info = api.store.tree_info(id)?;
    Ok(json!({ "tree": info.name, "title": info.title }))
}
