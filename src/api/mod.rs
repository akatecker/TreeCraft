//! TreeCraft without a window: every operation as a named tool, JSON in and JSON out.
//!
//! `Api::call` is the only way in. The MCP server (`crate::mcp`), the command line
//! (`crate::cli`) and the tests all go through it. What a tool does to a record is done by
//! `crate::edit`, the same code the entry form uses, so an edit gives the same GEDCOM whoever
//! makes it. Every tool that changes a tree writes exactly one undo step.
//!
//! Texts and error messages are German like the rest of the program; an error always says
//! what to do next, because the reader is often an AI that wants to go on by itself.

mod read;
mod tools;
mod write;

use crate::i18n::ta;
use serde_json::{Map, Value, json};

use crate::model::{Record, RecordType, Tree};
use crate::store::{self, Store};

pub use tools::{Access, Tool, find, tools};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ErrorKind {
    UnknownTool,
    /// Missing, unknown or wrong parameters.
    Arguments,
    /// The tree or the record does not exist.
    NotFound,
    /// Understood, but it would damage the tree or does not fit the record.
    Refused,
    ReadOnly,
    /// Another program kept changing the tree.
    Stale,
    /// The database or a file.
    Storage,
}

#[derive(Clone, Debug)]
pub struct ApiError {
    pub kind: ErrorKind,
    pub message: String,
}

impl ApiError {
    fn new(kind: ErrorKind, message: impl Into<String>) -> ApiError {
        ApiError { kind, message: message.into() }
    }

    fn arguments(message: impl Into<String>) -> ApiError {
        ApiError::new(ErrorKind::Arguments, message)
    }

    fn refused(message: impl Into<String>) -> ApiError {
        ApiError::new(ErrorKind::Refused, message)
    }

    fn not_found(message: impl Into<String>) -> ApiError {
        ApiError::new(ErrorKind::NotFound, message)
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ApiError {}

impl From<store::Error> for ApiError {
    fn from(e: store::Error) -> ApiError {
        ApiError::new(if e.is_stale() { ErrorKind::Stale } else { ErrorKind::Storage }, e.0)
    }
}

pub type Result<T> = std::result::Result<T, ApiError>;

/// How often a change is tried again when another program was faster.
const ATTEMPTS: u32 = 30;

pub struct Api {
    store: Store,
    /// The tree of the last call; read again as soon as the database has a newer one.
    tree: Option<Tree>,
    /// Name of the only tree that may be used.
    only: Option<String>,
    read_only: bool,
}

/// What a tool that works on one tree gets.
pub(crate) struct Cx<'a> {
    store: &'a Store,
    tree: &'a mut Tree,
}

/// The checked parameters of a call.
pub(crate) struct Args(Map<String, Value>);

impl Args {
    fn has(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }

    fn opt(&self, key: &str) -> Option<&str> {
        self.0.get(key).and_then(Value::as_str)
    }

    /// A text, or "" if it was not given.
    fn text(&self, key: &str) -> &str {
        self.opt(key).unwrap_or("")
    }

    /// A cross reference, written as `I12` or `@I12@`.
    fn id(&self, key: &str) -> &str {
        plain_id(self.text(key))
    }

    fn opt_id(&self, key: &str) -> Option<&str> {
        self.opt(key).map(plain_id)
    }

    fn int(&self, key: &str) -> Option<i64> {
        self.0.get(key).and_then(Value::as_i64)
    }

    fn number(&self, key: &str, default: usize) -> usize {
        self.int(key).and_then(|v| usize::try_from(v).ok()).unwrap_or(default)
    }

    fn flag(&self, key: &str) -> bool {
        self.0.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    fn list(&self, key: &str) -> &[Value] {
        self.0.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
    }
}

fn plain_id(text: &str) -> &str {
    let text = text.trim();
    crate::gedcom::pointer_of(text).unwrap_or(text)
}

impl Api {
    /// `only` confines the API to one tree (by name); `read_only` refuses every change, also
    /// at the database itself.
    pub fn new(store: Store, only: Option<String>, read_only: bool) -> store::Result<Api> {
        if read_only {
            store.set_read_only()?;
        }
        let api = Api { store, tree: None, only, read_only };
        if api.only.is_some() {
            // A misspelt name shows at the start, not with the first call. Only the user reads
            // this; the AI is not told the names of the other trees.
            let names: Vec<String> = api.store.trees()?.iter().map(|t| format!("„{}“", t.name)).collect();
            api.select(None).map_err(|e| store::Error(ta!("{} Vorhanden: {}.", e.message, names.join(", "))))?;
        }
        Ok(api)
    }

    /// Marks the steps of this API in the change log.
    pub fn with_label_prefix(mut self, prefix: &'static str) -> Api {
        self.store.label_prefix = prefix;
        self
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    /// The tools that can be used with these settings.
    pub fn tools(&self) -> impl Iterator<Item = &'static Tool> + use<> {
        let (read_only, confined) = (self.read_only, self.only.is_some());
        tools().iter().filter(move |t| (!read_only || t.access == Access::Read) && !(confined && t.makes_tree()))
    }

    pub fn call(&mut self, tool: &str, args: &Value) -> Result<Value> {
        let tool = find(tool).ok_or_else(|| ApiError::new(ErrorKind::UnknownTool, ta!("Das Werkzeug „{tool}“ gibt es nicht. Vorhanden: {}.", self.tools().map(|t| t.name).collect::<Vec<_>>().join(", "))))?;
        if self.read_only && tool.access != Access::Read {
            return Err(ApiError::new(ErrorKind::ReadOnly, ta!("„{}“ ändert etwas, TreeCraft läuft hier aber nur zum Lesen (--read-only). Ändern kann der Nutzer selbst im Programm oder indem er den Server ohne --read-only startet.", tool.name)));
        }
        if self.only.is_some() && tool.makes_tree() {
            return Err(ApiError::refused(ta!("Der Server ist mit --tree auf einen Stammbaum festgelegt und legt keine neuen an.")));
        }
        let args = Args(checked(tool, args)?);
        self.store.refresh_settings();
        match tool.run {
            tools::Run::Global(run) => run(self, &args),
            tools::Run::Tree(run) => {
                let id = self.select(args.opt("tree"))?;
                let mut attempt = 0;
                loop {
                    self.open(id)?;
                    let Some(tree) = &mut self.tree else { return Err(ApiError::not_found(ta!("Der Stammbaum existiert nicht mehr."))) };
                    let result = run(&mut Cx { store: &self.store, tree }, &args);
                    match result {
                        // Nothing was written and the tree is up to date again: the whole call
                        // is done once more, with all its checks.
                        Err(e) if e.kind == ErrorKind::Stale && attempt < ATTEMPTS => {
                            attempt += 1;
                            std::thread::sleep(std::time::Duration::from_millis(attempt as u64));
                        }
                        Err(e) if e.kind == ErrorKind::Stale => {
                            return Err(ApiError::new(e.kind, ta!("Ein anderes Programm ändert den Stammbaum gerade ununterbrochen. Es wurde nichts geändert; versuche es gleich noch einmal.")));
                        }
                        result => return result,
                    }
                }
            }
        }
    }

    /// Forgets the tree in memory (after something went wrong in the middle of a call).
    pub fn forget(&mut self) {
        self.tree = None;
    }

    /// Finds the tree a call means.
    fn select(&self, wanted: Option<&str>) -> Result<i64> {
        let trees = self.store.trees()?;
        let by_name = |name: &str| -> Option<i64> {
            let name = name.trim();
            let title: Vec<_> = trees.iter().filter(|t| t.title == name).collect();
            trees
                .iter()
                .find(|t| t.name == name)
                .or_else(|| trees.iter().find(|t| t.name.to_lowercase() == name.to_lowercase()))
                .or(if title.len() == 1 { title.first().copied() } else { None })
                .map(|t| t.id)
        };
        if let Some(only) = &self.only {
            let id = by_name(only).ok_or_else(|| ApiError::not_found(ta!("Den Stammbaum „{only}“, auf den der Server mit --tree festgelegt ist, gibt es nicht. Der Nutzer muss den Namen in den Einstellungen des Servers berichtigen.")))?;
            return match wanted {
                Some(name) if by_name(name) != Some(id) => Err(ApiError::refused(ta!("Der Server ist auf den Stammbaum „{only}“ festgelegt. Lass den Parameter tree weg."))),
                _ => Ok(id),
            };
        }
        let names = || trees.iter().map(|t| format!("„{}“", t.name)).collect::<Vec<_>>().join(", ");
        match wanted {
            Some(name) => by_name(name).ok_or_else(|| ApiError::not_found(ta!("Den Stammbaum „{name}“ gibt es nicht. Vorhanden: {}. Die Namen liefert list_trees.", names()))),
            None => match trees.as_slice() {
                [] => Err(ApiError::not_found(ta!("Es gibt noch keinen Stammbaum. Lege einen mit create_tree an oder lies eine Datei mit import_gedcom ein."))),
                [tree] => Ok(tree.id),
                _ => Err(ApiError::arguments(ta!("Es gibt mehrere Stammbäume: {}. Gib mit dem Parameter tree an, welcher gemeint ist; wenn das nicht klar ist, frage den Nutzer.", names()))),
            },
        }
    }

    /// Makes sure `self.tree` is this tree as the database has it now.
    fn open(&mut self, id: i64) -> Result<()> {
        if !self.tree.as_ref().is_some_and(|t| t.info.id == id && !self.store.is_stale(t)) {
            self.tree = None;
            self.tree = Some(self.store.load(id)?);
        }
        Ok(())
    }
}

impl Cx<'_> {
    /// The record with this id, whatever it is.
    fn record(&self, id: &str) -> Result<&Record> {
        self.tree.get(id).ok_or_else(|| {
            let found = if id.is_empty() { ta!("Die Kennung ist leer.").to_string() } else { ta!("Im Stammbaum „{}“ gibt es keinen Datensatz mit der Kennung „{id}“.", self.tree.info.name) };
            ApiError::not_found(ta!("{found} Personen findest du mit search_persons, alles andere mit list_records."))
        })
    }

    fn record_of(&self, id: &str, rtype: RecordType) -> Result<&Record> {
        let record = self.record(id)?;
        if record.rtype != rtype {
            let hint = if rtype == RecordType::Individual { ta!("Personen findest du mit search_persons.") } else { ta!("Suche mit list_records.") };
            return Err(ApiError::not_found(ta!("„{id}“ ist nicht vom Typ {}, sondern {} („{}“). {hint}", rtype.label(), record.rtype.label(), self.tree.title(id))));
        }
        Ok(record)
    }

    fn person(&self, id: &str) -> Result<&Record> {
        self.record_of(id, RecordType::Individual)
    }

    fn family(&self, id: &str) -> Result<&Record> {
        self.record_of(id, RecordType::Family)
    }
}

/// Checks the parameters of a call against the schema of the tool. `null` means "not given".
fn checked(tool: &Tool, args: &Value) -> Result<Map<String, Value>> {
    let mut args = match args {
        Value::Null => Map::new(),
        Value::Object(map) => map.clone(),
        _ => return Err(ApiError::arguments(ta!("Die Parameter von „{}“ müssen ein JSON-Objekt sein.", tool.name))),
    };
    args.retain(|_, v| !v.is_null());
    let args = Value::Object(args);
    if let Err(problem) = validate(&tool.input, &args, "") {
        let known: Vec<&str> = tool.input["properties"].as_object().map(|p| p.keys().map(String::as_str).collect()).unwrap_or_default();
        return Err(ApiError::arguments(format!("{}: {problem} Parameter: {}.", tool.name, if known.is_empty() { "keine".to_string() } else { known.join(", ") })));
    }
    if let Some(path) = control_character(&args, "") {
        return Err(ApiError::arguments(ta!("{}: {path} enthält ein Steuerzeichen, das in GEDCOM nicht erlaubt ist.", tool.name)));
    }
    match args {
        Value::Object(map) => Ok(map),
        _ => Ok(Map::new()),
    }
}

fn control_character(value: &Value, path: &str) -> Option<String> {
    match value {
        Value::String(text) => text.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')).then(|| format!("„{path}“")),
        Value::Array(list) => list.iter().find_map(|v| control_character(v, path)),
        Value::Object(map) => map.iter().find_map(|(k, v)| control_character(v, k)),
        _ => None,
    }
}

/// Checks a value against the part of JSON Schema the tool list uses.
pub fn validate(schema: &Value, value: &Value, path: &str) -> std::result::Result<(), String> {
    let name = if path.is_empty() { ta!("Die Angabe").to_string() } else { format!("„{path}“") };
    let kinds: Vec<&str> = match &schema["type"] {
        Value::String(kind) => vec![kind],
        Value::Array(kinds) => kinds.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    let is = |kind: &str| match kind {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        _ => false,
    };
    if !kinds.is_empty() && !kinds.iter().any(|k| is(k)) {
        let german = |kind: &str| match kind {
            "object" => ta!("ein Objekt"),
            "array" => ta!("eine Liste"),
            "string" => ta!("ein Text"),
            "integer" => ta!("eine ganze Zahl"),
            "number" => ta!("eine Zahl"),
            "boolean" => ta!("true oder false"),
            _ => "leer",
        };
        return Err(ta!("{name} muss {} sein.", kinds.iter().map(|k| german(k)).collect::<Vec<_>>().join(ta!(" oder "))));
    }
    if let Some(allowed) = schema["enum"].as_array() {
        if !allowed.contains(value) {
            return Err(ta!("{name} muss einer dieser Werte sein: {}.", allowed.iter().map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())).collect::<Vec<_>>().join(", ")));
        }
    }
    if let Some(number) = value.as_f64() {
        if schema["minimum"].as_f64().is_some_and(|m| number < m) || schema["maximum"].as_f64().is_some_and(|m| number > m) {
            let end = |key: &str| schema[key].as_i64().map(|v| v.to_string()).unwrap_or_else(|| "beliebig".into());
            return Err(ta!("{name} muss zwischen {} und {} liegen.", end("minimum"), end("maximum")));
        }
    }
    if let Some(list) = value.as_array() {
        for item in list {
            validate(&schema["items"], item, path)?;
        }
    }
    if let Some(map) = value.as_object() {
        for key in schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            if !map.contains_key(key) {
                return Err(ta!("„{key}“ fehlt."));
            }
        }
        for (key, item) in map {
            match schema["properties"].get(key) {
                Some(inner) => validate(inner, item, key)?,
                None if schema["additionalProperties"] == json!(false) => return Err(ta!("„{key}“ ist unbekannt.")),
                None => {}
            }
        }
    }
    Ok(())
}
