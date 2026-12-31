//! The list of tools: what they are called, what they take and what they answer.

use crate::i18n::{self, Lang, ta};
use std::sync::OnceLock;

use serde_json::{Value, json};

use super::{Api, Args, Cx, Result, read, write};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Access {
    Read,
    /// Only adds something.
    Add,
    /// Changes or removes something that is there.
    Change,
}

pub(super) enum Run {
    /// Works on one tree; gets the parameter `tree`.
    Tree(fn(&mut Cx<'_>, &Args) -> Result<Value>),
    Global(fn(&mut Api, &Args) -> Result<Value>),
}

pub struct Tool {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub access: Access,
    /// Calling it twice with the same parameters does no more than calling it once.
    pub idempotent: bool,
    /// JSON Schema of the parameters.
    pub input: Value,
    /// JSON Schema of the answer.
    pub output: Value,
    pub(super) run: Run,
}

impl Tool {
    /// True for tools that add a tree of their own.
    pub(super) fn makes_tree(&self) -> bool {
        self.access != Access::Read && matches!(self.run, Run::Global(_))
    }
}

pub fn find(name: &str) -> Option<&'static Tool> {
    tools().iter().find(|t| t.name == name)
}

pub fn tools() -> &'static [Tool] {
    // One list for every language.
    static TOOLS: [OnceLock<Vec<Tool>>; Lang::ALL.len()] = [const { OnceLock::new() }; Lang::ALL.len()];
    TOOLS[i18n::lang() as usize].get_or_init(list)
}

fn text(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn number(description: &str, minimum: i64, maximum: i64) -> Value {
    json!({ "type": "integer", "minimum": minimum, "maximum": maximum, "description": description })
}

fn flag(description: &str) -> Value {
    json!({ "type": "boolean", "description": description })
}

fn choice(description: &str, values: &[&str]) -> Value {
    json!({ "type": "string", "enum": values, "description": description })
}

fn input(tree: bool, properties: &[(&str, Value)], required: &[&str]) -> Value {
    let mut map = serde_json::Map::new();
    if tree {
        map.insert("tree".into(), text(ta!("Name des Stammbaums aus list_trees. Nur nötig, wenn es mehrere gibt.")));
    }
    for (name, schema) in properties {
        map.insert(name.to_string(), schema.clone());
    }
    json!({ "type": "object", "properties": map, "required": required, "additionalProperties": false })
}

/// Schema of an answer: `name:type`, a `?` behind the name for what may be missing, `|null`
/// for what may be empty.
fn output(fields: &str) -> Value {
    let mut properties = serde_json::Map::new();
    let mut required = Vec::new();
    for field in fields.split_whitespace() {
        let (name, kinds) = field.split_once(':').unwrap_or((field, "string"));
        let plain = name.trim_end_matches('?');
        if plain == name {
            required.push(plain);
        }
        let kinds: Vec<&str> = kinds.split('|').collect();
        let mut schema = if kinds.len() == 1 { json!({ "type": kinds[0] }) } else { json!({ "type": kinds }) };
        if kinds[0] == "array" {
            schema["items"] = json!({});
        }
        properties.insert(plain.to_string(), schema);
    }
    json!({ "type": "object", "properties": properties, "required": required })
}

/// What every change answers besides its own fields.
const WRITTEN: &str = "changed:boolean step?:integer label?:string records?:array records_total?:integer findings?:array";
const PAGE: &str = "total:integer offset:integer next_offset:integer|null";
const PERSON: &str = "id:string name:string sex:string living:boolean life?:string birth?:object death?:object";

fn paging(limit: &str) -> [(&'static str, Value); 2] {
    [("offset", number(ta!("Erster Eintrag (0 = Anfang). Für die nächste Seite next_offset der letzten Antwort einsetzen."), 0, 1_000_000_000)), ("limit", number(limit, 1, 500))]
}

fn date(what: &str) -> Value {
    text(&ta!("{what}: 12.3.1850, 3.1850, 1850, um 1850, vor 1900, nach 1900, 1850 - 1860, von 1850 bis 1860, seit 1850, bis 1860 oder GEDCOM (12 MAR 1850, ABT 1850). Worte in Klammern: (Ostern 1850)."))
}

fn sex() -> Value {
    choice(ta!("M männlich, F weiblich, X divers, U unbekannt."), &["M", "F", "X", "U"])
}

fn new_person_fields() -> Vec<(&'static str, Value)> {
    vec![
        ("given", text(ta!("Vornamen."))),
        ("surname", text(ta!("Nachname (Geburtsname), ohne Schrägstriche."))),
        ("sex", sex()),
        ("birth_date", date(ta!("Geburtsdatum"))),
        ("birth_place", text(ta!("Geburtsort, vom kleinsten Teil zum größten: „Linz, Oberösterreich, Österreich“."))),
        ("death_date", date(ta!("Sterbedatum"))),
        ("death_place", text(ta!("Sterbeort."))),
        ("source", text(ta!("Kennung einer Quelle, die für diese Angaben eingetragen wird."))),
    ]
}

fn sources() -> Value {
    json!({
        "type": "array",
        "description": ta!("Quellen zu dieser Angabe, zusätzlich zu denen, die schon dort stehen: Kennungen („S1“) oder Objekte mit source, page (Fundstelle), quality und text (Abschrift)."),
        "items": {
            "type": ["string", "object"],
            "properties": { "source": text(ta!("Kennung der Quelle.")), "page": text(ta!("Fundstelle, z. B. „Band IV, Seite 112“.")), "quality": number(ta!("0 unzuverlässig, 1 fragwürdig, 2 Sekundärquelle, 3 Primärquelle."), 0, 3), "text": text(ta!("Wortlaut der Quelle.")) },
            "required": ["source"],
            "additionalProperties": false
        }
    })
}

fn address() -> Vec<(&'static str, Value)> {
    vec![
        ("record", text(ta!("Kennung der Person, Familie, Quelle …, bei der die Angabe steht."))),
        ("tag", text(ta!("GEDCOM-Kennzeichen der Angabe, z. B. BIRT, OCCU, MARR."))),
        ("nth", number(ta!("Die wievielte Angabe mit diesem Kennzeichen (0 = erste). Nötig, wenn es mehrere gibt."), 0, 100_000)),
        ("check", text(ta!("Prüfwert der Angabe aus der letzten Antwort. Mit ihm wird nichts geändert, wenn die Angabe inzwischen anders lautet."))),
    ]
}

fn fact_fields() -> Vec<(&'static str, Value)> {
    vec![
        ("value", text(ta!("Wert, z. B. der Beruf bei OCCU oder der Text bei NOTE. Ereignisse wie BIRT haben keinen; „Y“ heißt nur: hat stattgefunden."))),
        ("date", date(ta!("Datum"))),
        ("place", text(ta!("Ort, vom kleinsten Teil zum größten: „Linz, Oberösterreich, Österreich“. Schreibweisen des Stammbaums zeigt list_places."))),
        ("type", text(ta!("Nähere Art, vor allem bei EVEN und FACT („Übersiedlung“) und bei weiteren Namen (married, aka)."))),
        ("note", text(ta!("Notiz zu dieser Angabe (Text oder Verweis auf eine Notiz, @N1@)."))),
        ("sources", sources()),
    ]
}

fn joined(parts: &[&[(&'static str, Value)]]) -> Vec<(&'static str, Value)> {
    parts.iter().flat_map(|p| p.iter().cloned()).collect()
}

struct List(Vec<Tool>);

impl List {
    #[allow(clippy::too_many_arguments)]
    fn add(&mut self, name: &'static str, title: &'static str, access: Access, description: &'static str, fields: &[(&str, Value)], required: &[&str], answer: &str, run: Run) {
        let writes_tree = access != Access::Read && matches!(run, Run::Tree(_)) && !matches!(name, "export_file" | "undo" | "redo");
        let answer = if writes_tree { format!("{answer} {WRITTEN}") } else { answer.to_string() };
        let idempotent = access == Access::Read || matches!(name, "update_person" | "cite_source" | "link_person" | "sort_children" | "update_note" | "replace_record");
        self.0.push(Tool { name, title, description, access, idempotent, input: input(matches!(run, Run::Tree(_)), fields, required), output: output(&answer), run });
    }
}

fn list() -> Vec<Tool> {
    use Access::{Add, Change, Read};
    use Run::{Global, Tree};
    let person = |what: &str| text(&ta!("Kennung der Person{what}, z. B. „I12“."));
    let page_of = |key: &str| format!("{PAGE} {key}:array");
    let types = ["person", "family", "source", "repository", "note", "media", "submitter", "other"];
    let mut t = List(Vec::new());

    // ----- reading -----
    t.add("list_trees", ta!("Stammbäume auflisten"), Read, ta!("Listet die Stammbäume mit Namen und Umfang."), &[], &[], "trees:array read_only:boolean", Global(read::list_trees));
    t.add(
        "search_persons",
        ta!("Personen suchen"),
        Read,
        ta!("Sucht Personen nach Name, Jahren und Ort und liefert ihre Kennungen, sortiert nach Nachname. Alle Bedingungen müssen zutreffen; ohne Bedingung kommen alle Personen seitenweise. Groß- und Kleinschreibung und Akzente zählen nicht. Personen ohne lesbares Datum fallen bei einer Suche nach Jahren weg."),
        &joined(&[
            &[
                ("name", text(ta!("Teile des Namens in beliebiger Reihenfolge, z. B. „huber ann“. Auch Ehe- und weitere Namen werden durchsucht."))),
                ("sex", sex()),
                ("born_from", number(ta!("Frühestes Geburtsjahr."), -9999, 9999)),
                ("born_to", number(ta!("Spätestes Geburtsjahr."), -9999, 9999)),
                ("died_from", number(ta!("Frühestes Sterbejahr."), -9999, 9999)),
                ("died_to", number(ta!("Spätestes Sterbejahr."), -9999, 9999)),
                ("place", text(ta!("Teil eines Ortes, der bei der Person vorkommt (Geburt, Tod, Wohnort …)."))),
            ],
            &paging(ta!("Einträge je Seite (sonst 25).")),
        ]),
        &[],
        &page_of("persons"),
        Tree(read::search_persons),
    );
    t.add(
        "get_person",
        ta!("Person lesen"),
        Read,
        ta!("Liest alles zu einer Person: Namen, Lebensdaten, Angaben (facts) mit Datum, Ort, Quellen und Notizen, Eltern und Geschwister (parents), Partner mit Heirat und Kindern (partners). Jede Angabe hat als Adresse tag und nth, dazu check für change_fact und remove_fact."),
        &[("person", person(""))],
        &["person"],
        &format!("{PERSON} names:array facts:array parents:array partners:array sources?:array check:string"),
        Tree(read::get_person),
    );
    t.add(
        "get_family",
        ta!("Familie lesen"),
        Read,
        ta!("Liest eine Familie: Partner, Kinder und Angaben wie Heirat und Scheidung."),
        &[("family", text(ta!("Kennung der Familie, z. B. „F3“ (aus parents oder partners von get_person).")))],
        &["family"],
        "id:string title:string husband:object|null wife:object|null children:array facts:array sources?:array check:string",
        Tree(read::get_family),
    );
    t.add(
        "list_records",
        ta!("Quellen, Archive, Notizen … auflisten"),
        Read,
        ta!("Listet Datensätze einer Art (Quellen, Archive, Notizen, Medien, Familien …) nach Titel; used zählt, wie viele Datensätze darauf verweisen."),
        &joined(&[&[("type", choice(ta!("Art der Datensätze."), &types)), ("text", text(ta!("Nur Datensätze, die alle diese Wörter enthalten.")))], &paging(ta!("Einträge je Seite (sonst 50)."))]),
        &["type"],
        &page_of("records"),
        Tree(read::list_records),
    );
    t.add(
        "get_entry",
        ta!("Quelle, Archiv oder Notiz lesen"),
        Read,
        ta!("Liest eine Quelle, ein Archiv, eine Notiz oder ein Medienobjekt mit allen Angaben und den Datensätzen, die darauf verweisen (used_by)."),
        &joined(&[&[("record", text(ta!("Kennung, z. B. „S1“, „R2“, „N4“.")))], &paging(ta!("Verweise je Seite (sonst 50)."))]),
        &["record"],
        &format!("id:string type:string title:string text?:string facts:array sources?:array check:string {}", page_of("used_by")),
        Tree(read::get_entry),
    );
    t.add(
        "relationship",
        ta!("Verwandtschaft bestimmen"),
        Read,
        ta!("Sagt, wie zwei Personen verwandt oder verschwägert sind, und nennt den Weg von der einen zur anderen."),
        &[("from", person(ta!(", von der aus gefragt wird"))), ("to", person(ta!(", deren Verhältnis zu ihr gesucht ist")))],
        &["from", "to"],
        "related:boolean relation?:string description:string path:array",
        Tree(read::relationship),
    );
    let depth = || number(ta!("Zahl der Generationen (sonst 4)."), 1, 100);
    t.add(
        "ancestors",
        ta!("Vorfahren auflisten"),
        Read,
        ta!("Listet die Vorfahren einer Person nach Generationen (1 = Eltern). parent_of nennt die Person, über die jemand Vorfahre ist; jeder steht nur einmal da."),
        &joined(&[&[("person", person("")), ("generations", depth())], &paging(ta!("Personen je Seite (sonst 200)."))]),
        &["person"],
        &format!("person:object more_generations:boolean {}", page_of("persons")),
        Tree(read::ancestors),
    );
    t.add(
        "descendants",
        ta!("Nachkommen auflisten"),
        Read,
        ta!("Listet die Nachkommen einer Person nach Generationen (1 = Kinder). child_of nennt den Elternteil, über den jemand Nachkomme ist."),
        &joined(&[&[("person", person("")), ("generations", depth())], &paging(ta!("Personen je Seite (sonst 200)."))]),
        &["person"],
        &format!("person:object more_generations:boolean {}", page_of("persons")),
        Tree(read::descendants),
    );
    t.add(
        "run_checks",
        ta!("Stammbaum prüfen"),
        Read,
        ta!("Sucht Fehler: kaputte Verknüpfungen, unmögliche oder unlesbare Daten, fehlende Angaben. Ändert nichts."),
        &joined(&[&[("severity", choice(ta!("Ab welcher Stufe: error, warning (sonst) oder hint."), &["error", "warning", "hint"])), ("record", text(ta!("Nur Befunde zu diesem Datensatz.")))], &paging(ta!("Befunde je Seite (sonst 50)."))]),
        &[],
        &format!("counts:object {}", page_of("findings")),
        Tree(read::run_checks),
    );
    t.add(
        "find_duplicates",
        ta!("Doppelte Personen suchen"),
        Read,
        ta!("Sucht Personen, die zweimal eingetragen sein könnten, die wahrscheinlichsten zuerst. Vor dem Zusammenführen (merge_records) beide lesen und im Zweifel den Nutzer fragen."),
        &joined(&[&[("person", person(ta!(", wenn nur ihre Doppelgänger gesucht sind")))], &paging(ta!("Paare je Seite (sonst 25)."))]),
        &[],
        &page_of("pairs"),
        Tree(read::find_duplicates),
    );
    t.add(
        "statistics",
        ta!("Statistik"),
        Read,
        ta!("Zahlen zum Stammbaum: Umfang, Lebensalter, Heiratsalter, Jahrhunderte, häufige Namen, Älteste."),
        &[],
        &[],
        "persons:integer male:integer female:integer sex_unknown:integer living:integer families:integer sources:integer repositories:integer notes:integer media:integer events:integer places:integer persons_with_source:integer earliest_birth:object|null latest_birth:object|null average_age:object average_marriage_age:object average_children:number|null centuries:array surnames:array given_names_male:array given_names_female:array oldest:array births_per_month:array",
        Tree(read::statistics),
    );
    t.add(
        "list_places",
        ta!("Orte auflisten"),
        Read,
        ta!("Listet die Orte des Stammbaums mit Häufigkeit und Koordinaten (exact=false: die des nächstgrößeren Ortes). Nützlich, um neue Angaben gleich zu schreiben wie die vorhandenen."),
        &joined(&[&[("text", text(ta!("Teil des Ortsnamens."))), ("with_records", flag(ta!("Auch nennen, bei welchen Datensätzen der Ort steht.")))], &paging(ta!("Orte je Seite (sonst 50)."))]),
        &[],
        &page_of("places"),
        Tree(read::list_places),
    );
    t.add(
        "change_log",
        ta!("Änderungsprotokoll"),
        Read,
        ta!("Zeigt die letzten Änderungsschritte, auch die des Nutzers im Programm, und was undo und redo als Nächstes täten. Schritte, die über diese Schnittstelle kamen, beginnen mit „KI:“ oder „API:“."),
        &[("limit", number(ta!("Zahl der Schritte (sonst 20)."), 1, 500)), ("with_text", flag(ta!("Auch den GEDCOM-Text vorher und nachher zeigen.")))],
        &[],
        "steps:array next_undo:object|null next_redo:object|null",
        Tree(read::change_log),
    );

    // ----- changing -----
    t.add(
        "create_person",
        ta!("Person anlegen"),
        Add,
        ta!("Legt eine Person ohne Verwandte an. Vorher mit search_persons nachsehen, ob es sie schon gibt. Für Vater, Mutter, Partner, Kind oder Geschwister ist add_relative richtig."),
        &new_person_fields(),
        &[],
        "id:string person:object sex_guessed?:boolean possible_duplicates?:array",
        Tree(write::create_person),
    );
    t.add(
        "add_relative",
        ta!("Verwandte hinzufügen"),
        Add,
        ta!("Fügt jemandem Vater, Mutter, Partner, Kind oder Geschwister hinzu: entweder eine neue Person (given, surname, …) oder jemanden, der schon im Stammbaum steht (existing). Die Familie dazu wird gefunden oder angelegt. Ein Schritt."),
        &joined(&[
            &[
                ("person", person(ta!(", die jemanden dazubekommt"))),
                ("relation", choice(ta!("Was die andere Person für sie ist."), &["father", "mother", "partner", "child", "sibling"])),
                ("existing", text(ta!("Kennung einer vorhandenen Person statt einer neuen."))),
                ("family", text(ta!("Kennung der Familie, wenn es mehrere gibt: bei child eine eigene Familie der Person, bei father, mother und sibling eine Elternfamilie. „new“ bei father oder mother legt ein zweites Elternpaar an (Adoption, Pflege)."))),
            ],
            &new_person_fields(),
        ]),
        &["person", "relation"],
        "id:string person:object family:string|null sex_guessed?:boolean possible_duplicates?:array",
        Tree(write::add_relative),
    );
    t.add(
        "update_person",
        ta!("Name und Geschlecht ändern"),
        Change,
        ta!("Ändert Vornamen, Nachnamen oder Geschlecht. Was nicht angegeben ist, bleibt. Weitere Namen (Ehename) legt add_fact mit tag=NAME an."),
        &[("person", person("")), ("given", text(ta!("Vornamen."))), ("surname", text(ta!("Nachname."))), ("sex", sex())],
        &["person"],
        "id:string person:object",
        Tree(write::update_person),
    );
    t.add(
        "add_fact",
        ta!("Angabe hinzufügen"),
        Add,
        ta!("Fügt einer Person, Familie, Quelle oder einem Archiv eine Angabe hinzu. Personen: BIRT Geburt, CHR Taufe, DEAT Tod, BURI Beerdigung, OCCU Beruf, RESI Wohnort, EDUC Ausbildung, RELI Religion, EMIG, IMMI, CENS, NOTE Notiz, EVEN/FACT mit type, NAME weiterer Name („Anna /Huber/“) und andere. Familien: MARR Heirat, DIV Scheidung, ENGA Verlobung. Gibt es die Angabe schon und stimmt nur etwas nicht, ist change_fact richtig."),
        &joined(&[&[("record", text(ta!("Kennung der Person, Familie …"))), ("tag", text(ta!("GEDCOM-Kennzeichen.")))], &fact_fields()]),
        &["record", "tag"],
        "id:string fact:object",
        Tree(write::add_fact),
    );
    t.add(
        "change_fact",
        ta!("Angabe ändern"),
        Change,
        ta!("Ändert eine vorhandene Angabe. Nur was angegeben ist, ändert sich; ein leerer Text entfernt diesen Teil. Bleibt nichts übrig, verschwindet die Angabe."),
        &joined(&[&address(), &fact_fields()]),
        &["record", "tag"],
        "id:string fact:object|null removed?:boolean",
        Tree(write::change_fact),
    );
    t.add("remove_fact", ta!("Angabe entfernen"), Change, ta!("Entfernt eine Angabe mit allem, was dazugehört (Quellen, Notizen)."), &address(), &["record", "tag"], "id:string removed:string", Tree(write::remove_fact));
    t.add(
        "cite_source",
        ta!("Quelle angeben"),
        Change,
        ta!("Gibt eine Quelle zu einer Angabe an, ohne tag zum ganzen Datensatz. Steht sie dort schon, werden page, quality und text geändert."),
        &joined(&[
            &address(),
            &[("source", text(ta!("Kennung der Quelle, z. B. „S1“ (list_records, create_source)."))), ("page", text(ta!("Fundstelle, z. B. „Band IV, Seite 112“."))), ("quality", number(ta!("0 unzuverlässig, 1 fragwürdig, 2 Sekundärquelle, 3 Primärquelle."), 0, 3)), ("text", text(ta!("Wortlaut der Quelle.")))],
        ]),
        &["record", "source"],
        "id:string fact?:object|null",
        Tree(write::cite_source),
    );
    t.add(
        "uncite_source",
        ta!("Quellenangabe entfernen"),
        Change,
        ta!("Entfernt den Verweis auf eine Quelle bei einer Angabe (ohne tag: beim Datensatz selbst). Die Quelle bleibt bestehen."),
        &joined(&[&address(), &[("source", text(ta!("Kennung der Quelle.")))]]),
        &["record", "source"],
        "id:string fact?:object|null",
        Tree(write::uncite_source),
    );
    t.add(
        "create_source",
        ta!("Quelle anlegen"),
        Add,
        ta!("Legt eine Quelle an (Taufbuch, Urkunde, Brief, Buch). Vorher mit list_records nachsehen, ob es sie schon gibt."),
        &[
            ("title", text(ta!("Titel."))),
            ("author", text(ta!("Autor oder Urheber."))),
            ("publication", text(ta!("Veröffentlichung, z. B. Verlag und Jahr oder eine Internetadresse."))),
            ("abbreviation", text(ta!("Kurztitel."))),
            ("text", text(ta!("Wortlaut."))),
            ("repository", text(ta!("Kennung des Archivs, das sie verwahrt."))),
            ("call_number", text(ta!("Signatur im Archiv."))),
            ("note", text(ta!("Notiz."))),
        ],
        &["title"],
        "id:string title:string",
        Tree(write::create_source),
    );
    t.add(
        "create_repository",
        ta!("Archiv anlegen"),
        Add,
        ta!("Legt ein Archiv, eine Bibliothek oder eine Sammlung an."),
        &[("name", text(ta!("Name."))), ("address", text(ta!("Adresse, auch mehrzeilig."))), ("phone", text(ta!("Telefon."))), ("email", text(ta!("E-Mail."))), ("website", text(ta!("Webseite."))), ("note", text(ta!("Notiz.")))],
        &["name"],
        "id:string title:string",
        Tree(write::create_repository),
    );
    t.add(
        "create_note",
        ta!("Notiz anlegen"),
        Add,
        ta!("Legt eine eigenständige Notiz an, auf die mehrere Datensätze verweisen können (add_fact mit tag=NOTE und value=@N1@). Eine Notiz nur für eine Person: add_fact mit tag=NOTE und dem Text."),
        &[("text", text(ta!("Text, auch mehrzeilig.")))],
        &["text"],
        "id:string title:string",
        Tree(write::create_note),
    );
    t.add("update_note", ta!("Notiz ändern"), Change, ta!("Ersetzt den Text einer eigenständigen Notiz."), &[("note", text(ta!("Kennung der Notiz."))), ("text", text(ta!("Neuer Text.")))], &["note", "text"], "id:string title:string", Tree(write::update_note));
    t.add(
        "link_person",
        ta!("Person mit Familie verknüpfen"),
        Add,
        ta!("Nimmt eine vorhandene Person als Partner oder Kind in eine vorhandene Familie auf."),
        &[("family", text(ta!("Kennung der Familie."))), ("person", person("")), ("role", choice(ta!("Partner oder Kind."), &["partner", "child"]))],
        &["family", "person", "role"],
        "family:string title:string person:string",
        Tree(write::link_person),
    );
    t.add(
        "unlink_person",
        ta!("Person aus Familie lösen"),
        Change,
        ta!("Löst eine Person aus einer Familie. Die Person bleibt; eine Familie, die dadurch sinnlos wird (höchstens ein Mitglied, keine Angaben), wird gelöscht."),
        &[("family", text(ta!("Kennung der Familie."))), ("person", person(""))],
        &["family", "person"],
        "family:string person:string family_deleted:boolean",
        Tree(write::unlink_person),
    );
    t.add("sort_children", ta!("Kinder nach Geburt ordnen"), Change, ta!("Bringt die Kinder einer Familie in die Reihenfolge ihrer Geburt."), &[("family", text(ta!("Kennung der Familie.")))], &["family"], "family:string children:array", Tree(write::sort_children));
    let seen = || text(ta!("Prüfwert (check) des Datensatzes aus der letzten Antwort. Mit ihm wird nichts geändert, wenn der Datensatz inzwischen anders lautet."));
    t.add(
        "delete_record",
        ta!("Datensatz löschen"),
        Change,
        ta!("Löscht eine Person, Familie, Quelle, Notiz … und alle Verweise darauf. Frage vorher den Nutzer. undo holt alles zurück."),
        &[("record", text(ta!("Kennung des Datensatzes."))), ("check", seen())],
        &["record"],
        "id:string title:string",
        Tree(write::delete_record),
    );
    t.add(
        "merge_records",
        ta!("Datensätze zusammenführen"),
        Change,
        ta!("Führt zwei Datensätze derselben Art zusammen: keep bekommt die Zeilen von drop, die ihm fehlen, alle Verweise zeigen danach auf keep, drop wird gelöscht. Danach können Angaben doppelt da sein (zwei BIRT); räume sie mit remove_fact auf."),
        &[("keep", text(ta!("Kennung, die bleibt."))), ("drop", text(ta!("Kennung, die verschwindet.")))],
        &["keep", "drop"],
        "id:string title:string",
        Tree(write::merge_records),
    );
    let step = || number(ta!("Nummer des Schritts (step aus einer Antwort oder change_log). Nötig, wenn er nicht aus dieser Sitzung stammt."), 1, i64::MAX);
    let undone = "changed:boolean step:integer label:string records:array next_undo:object|null";
    t.add("undo", ta!("Rückgängig"), Change, ta!("Nimmt den letzten Schritt zurück. Schritte des Nutzers nur, wenn step ihn nennt."), &[("step", step())], &[], undone, Tree(write::undo));
    t.add("redo", ta!("Wiederholen"), Change, ta!("Wiederholt den Schritt, der zuletzt zurückgenommen wurde."), &[("step", step())], &[], undone, Tree(write::redo));

    // ----- GEDCOM -----
    t.add(
        "get_record",
        ta!("GEDCOM-Text lesen"),
        Read,
        ta!("Liest den GEDCOM-Text eines Datensatzes, wie er in der Datei steht. HEAD liefert den Dateikopf."),
        &[("record", text(ta!("Kennung des Datensatzes oder HEAD.")))],
        &["record"],
        "id:string type:string tag:string gedcom:string check:string used_by:array",
        Tree(read::get_record),
    );
    t.add(
        "search_text",
        ta!("Im GEDCOM-Text suchen"),
        Read,
        ta!("Sucht einen Text in allen GEDCOM-Zeilen, auch in Notizen, Quellenangaben und eigenen Kennzeichen („2 PLAC Linz“, „_UID“)."),
        &joined(&[&[("text", text(ta!("Gesuchter Text; Groß- und Kleinschreibung und Akzente zählen nicht."))), ("type", choice(ta!("Nur in Datensätzen dieser Art."), &types))], &paging(ta!("Zeilen je Seite (sonst 50)."))]),
        &["text"],
        &page_of("lines"),
        Tree(read::search_text),
    );
    t.add(
        "replace_record",
        ta!("GEDCOM-Text ersetzen"),
        Change,
        ta!("Ersetzt den ganzen Text eines Datensatzes, für alles, was die anderen Werkzeuge nicht können. Vorher mit get_record lesen, alle Zeilen übernehmen, die bleiben sollen, und check mitgeben. Kennung und Art bleiben. Familienverknüpfungen (FAMC, FAMS, HUSB, WIFE, CHIL) stehen auf beiden Seiten; besser link_person und unlink_person nehmen."),
        &[("record", text(ta!("Kennung des Datensatzes."))), ("gedcom", text(ta!("Vollständiger neuer Text, eine Zeile je Angabe, beginnend mit „0 @I1@ INDI“."))), ("check", seen())],
        &["record", "gedcom"],
        "id:string title:string gedcom:string check:string",
        Tree(write::replace_record),
    );
    t.add(
        "create_record",
        ta!("Datensatz aus GEDCOM anlegen"),
        Add,
        ta!("Legt einen Datensatz aus GEDCOM-Text an. Ohne Kennung in der ersten Zeile („0 INDI“) vergibt TreeCraft eine freie. Verweise müssen auf vorhandene Datensätze zeigen."),
        &[("gedcom", text(ta!("Text des Datensatzes, beginnend mit einer Zeile der Ebene 0.")))],
        &["gedcom"],
        "id:string title:string",
        Tree(write::create_record),
    );
    t.add(
        "export_text",
        ta!("Stammbaum als GEDCOM-Text"),
        Read,
        ta!("Liefert den ganzen Stammbaum als GEDCOM-Text. Nur für kleine Stammbäume sinnvoll; sonst export_file."),
        &[("max_bytes", number(ta!("Größte erlaubte Länge (sonst 200000)."), 1, 5_000_000))],
        &[],
        "bytes:integer gedcom:string",
        Tree(read::export_text),
    );
    t.add(
        "export_file",
        ta!("Stammbaum als Datei sichern"),
        Change,
        ta!("Schreibt den Stammbaum als GEDCOM-Datei auf diesen Rechner. Was nie geändert wurde, steht Zeichen für Zeichen so in der Datei wie beim Import. Dazu kommen die Koordinaten aus der Ortsliste (PLAC/MAP), wenn der Nutzer das nicht abgeschaltet hat."),
        &[("path", text(ta!("Vollständiger Pfad mit Endung .ged; ~/ steht für den Benutzerordner."))), ("utf8", flag(ta!("Immer UTF-8 schreiben statt der Kodierung der importierten Datei."))), ("overwrite", flag(ta!("Eine vorhandene Datei ersetzen.")))],
        &["path"],
        "path:string bytes:integer encoding:string places_with_coordinates:integer note:string|null",
        Tree(write::export_file),
    );
    t.add(
        "import_gedcom",
        ta!("GEDCOM importieren"),
        Add,
        ta!("Liest eine GEDCOM-Datei oder GEDCOM-Text als neuen Stammbaum ein. Vorhandene Stammbäume bleiben, wie sie sind. Löschen kann ihn nur der Nutzer im Programm."),
        &[("path", text(ta!("Vollständiger Pfad der Datei; ~/ steht für den Benutzerordner."))), ("text", text(ta!("GEDCOM-Text statt einer Datei."))), ("name", text(ta!("Kurzname des neuen Stammbaums."))), ("title", text(ta!("Titel.")))],
        &[],
        "tree:string title:string records:integer encoding:string",
        Global(write::import_gedcom),
    );
    t.add(
        "create_tree",
        ta!("Leeren Stammbaum anlegen"),
        Add,
        ta!("Legt einen leeren Stammbaum an. Löschen kann ihn nur der Nutzer im Programm."),
        &[("name", text(ta!("Kurzname."))), ("title", text(ta!("Titel.")))],
        &["name"],
        "tree:string title:string",
        Global(write::create_tree),
    );
    t.0
}
