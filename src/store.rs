//! The SQLite database: trees, their records as GEDCOM text, search tables derived from the
//! records, the change log (undo) and settings.
//!
//! The text of a record is stored exactly as it was imported or edited. An export puts the
//! records together in file order, so an unchanged tree gives the imported file again.
//!
//! Two programs may work on one database (the window and the MCP server). Every tree counts
//! its changes in `tree.revision`; a tree in memory remembers the revision it was read at and
//! is refused as stale when it is written after somebody else changed the database.

use crate::i18n::{tr, t, mark, tf};
use std::cell::Cell;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};

use crate::encoding::{self, Encoding};
use crate::gedcom::{self, Eol, Node};
use crate::model::{self, Record, RecordType, Summary, Tree, TreeInfo};

#[derive(Debug)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

const STALE: &str = mark!("Der Stammbaum wurde inzwischen von einem anderen Programm geändert. Er wurde neu gelesen, die Änderung wurde nicht ausgeführt.");

impl Error {
    /// The tree was changed by another program since it was read. Nothing was written and the
    /// tree in memory was read again, so the same change can be tried once more.
    pub fn is_stale(&self) -> bool {
        self.0 == tr(STALE)
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Error {
        use rusqlite::ErrorCode as Code;
        let reason = match e.sqlite_error_code() {
            Some(Code::NotADatabase | Code::DatabaseCorrupt) => t!("Die Datenbank ist beschädigt oder keine TreeCraft-Datenbank. Sie wurde nicht verändert"),
            Some(Code::DatabaseBusy | Code::DatabaseLocked) => t!("Die Datenbank wird gerade von einem anderen Programm benutzt (läuft TreeCraft zweimal?). Es wurde nichts geändert"),
            Some(Code::ReadOnly) => t!("Die Datenbank ist schreibgeschützt. Es wurde nichts geändert"),
            Some(Code::DiskFull) => t!("Der Datenträger ist voll. Es wurde nichts geändert"),
            Some(Code::CannotOpen) => t!("Die Datei kann nicht geöffnet oder angelegt werden"),
            Some(Code::SystemIoFailure) => t!("Die Datenbank kann nicht gelesen oder geschrieben werden (ist der Datenträger noch verbunden?)"),
            _ => return Error(tf!("Datenbankfehler: {e}")),
        };
        Error(format!("{reason} ({e})."))
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error(tf!("Dateifehler: {e}"))
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// One change to a tree; several are committed together as one step for undo.
pub enum Change {
    /// New text for the record with this database id.
    Update { id: i64, node: Node },
    /// A new record (placed behind the last record of its type).
    Insert { node: Node },
    Delete { id: i64 },
}

/// One entry of the change log.
#[derive(Clone, Debug)]
pub struct LogEntry {
    pub group: i64,
    pub time: String,
    pub label: String,
    pub xref: String,
    pub rtype: String,
    pub old: Option<String>,
    pub new: Option<String>,
    pub undone: bool,
}

pub struct Exported {
    pub bytes: Vec<u8>,
    pub encoding: Encoding,
    /// Set if the file could not be written in the encoding it was imported in.
    pub note: Option<String>,
    /// How many places got coordinates from the table of locations.
    pub coords: usize,
}

pub struct ImportReport {
    pub tree_id: i64,
    pub records: usize,
    pub encoding: Encoding,
    /// What the user should know: broken characters, a file that seems cut off.
    pub note: Option<String>,
}

/// A place with coordinates (shared by all trees, as in webtrees).
#[derive(Clone, Debug)]
pub struct Location {
    pub id: i64,
    pub parent: Option<i64>,
    pub name: String,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
}

pub struct Store {
    conn: Connection,
    pub path: PathBuf,
    /// Write the change date (CHAN) into edited records, as webtrees does.
    pub update_chan: bool,
    /// Put in front of the label of every step written through this store ("KI: "), so that
    /// the change log tells who made it.
    pub label_prefix: &'static str,
    last_step: Cell<i64>,
}

/// How long a program waits for another one that is writing.
const BUSY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
/// How many backups made before an upgrade of the database are kept.
const BACKUPS: usize = 3;
/// Longest short name of a tree (it is also proposed as the name of the exported file).
const NAME_LENGTH: usize = 100;

const SCHEMA: &[&str] = &[
    // Version 1
    "CREATE TABLE tree (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL UNIQUE,
        title TEXT NOT NULL,
        created TEXT NOT NULL,
        source_file TEXT NOT NULL DEFAULT '',
        encoding TEXT NOT NULL,
        bom INTEGER NOT NULL DEFAULT 0,
        newline TEXT NOT NULL,
        media_dir TEXT NOT NULL DEFAULT ''
    );
    CREATE TABLE record (
        id INTEGER PRIMARY KEY,
        tree_id INTEGER NOT NULL REFERENCES tree(id) ON DELETE CASCADE,
        seq INTEGER NOT NULL,
        rtype TEXT NOT NULL,
        xref TEXT NOT NULL,
        gedcom TEXT NOT NULL
    );
    CREATE INDEX record_seq ON record(tree_id, seq);
    CREATE INDEX record_xref ON record(tree_id, xref);
    CREATE TABLE name (
        record_id INTEGER NOT NULL REFERENCES record(id) ON DELETE CASCADE,
        tree_id INTEGER NOT NULL,
        n INTEGER NOT NULL,
        full TEXT NOT NULL,
        given TEXT NOT NULL,
        surname TEXT NOT NULL,
        kind TEXT NOT NULL,
        folded TEXT NOT NULL
    );
    CREATE INDEX name_record ON name(record_id);
    CREATE INDEX name_surname ON name(tree_id, surname);
    CREATE TABLE event (
        record_id INTEGER NOT NULL REFERENCES record(id) ON DELETE CASCADE,
        tree_id INTEGER NOT NULL,
        tag TEXT NOT NULL,
        kind TEXT NOT NULL,
        date TEXT NOT NULL,
        jd_from INTEGER,
        jd_to INTEGER,
        place TEXT NOT NULL
    );
    CREATE INDEX event_record ON event(record_id);
    CREATE INDEX event_place ON event(tree_id, place);
    CREATE TABLE link (
        record_id INTEGER NOT NULL REFERENCES record(id) ON DELETE CASCADE,
        tree_id INTEGER NOT NULL,
        tag TEXT NOT NULL,
        target TEXT NOT NULL
    );
    CREATE INDEX link_record ON link(record_id);
    CREATE INDEX link_target ON link(tree_id, target);
    CREATE TABLE change (
        id INTEGER PRIMARY KEY,
        tree_id INTEGER NOT NULL REFERENCES tree(id) ON DELETE CASCADE,
        group_id INTEGER NOT NULL,
        time TEXT NOT NULL,
        label TEXT NOT NULL,
        record_id INTEGER NOT NULL,
        xref TEXT NOT NULL,
        rtype TEXT NOT NULL,
        seq INTEGER NOT NULL,
        old_gedcom TEXT,
        new_gedcom TEXT,
        undone INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX change_group ON change(tree_id, group_id);
    CREATE TABLE place_location (
        id INTEGER PRIMARY KEY,
        parent_id INTEGER REFERENCES place_location(id) ON DELETE CASCADE,
        name TEXT NOT NULL,
        lat REAL,
        lon REAL
    );
    CREATE INDEX place_location_parent ON place_location(parent_id, name);
    CREATE TABLE setting (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );",
    // 0.3.0: answers of the place search on the internet, so that nothing is asked twice.
    "CREATE TABLE geocode_answer (
        server TEXT NOT NULL,
        query TEXT NOT NULL,
        fetched TEXT NOT NULL,
        json TEXT NOT NULL,
        PRIMARY KEY (server, query)
    );",
    // 0.4.0: counts the changes of a tree, so that two programs notice each other.
    "ALTER TABLE tree ADD COLUMN revision INTEGER NOT NULL DEFAULT 0;
    CREATE INDEX change_record ON change(record_id);",
];

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Replaces the change date of a record with the current time (the way webtrees does it,
/// without a user name).
pub fn touch(node: &mut Node, eol: Eol) {
    use chrono::{Datelike, Timelike};
    let now = chrono::Local::now();
    node.children.retain(|c| c.tag != "CHAN");
    let chan = node.add("CHAN", "", eol);
    let date = chan.add("DATE", &crate::date::gedcom_day(now.year(), now.month(), now.day()), eol);
    date.add("TIME", &format!("{:02}:{:02}:{:02}", now.hour(), now.minute(), now.second()), eol);
}

/// Record types that carry a change date.
fn has_chan(tag: &str) -> bool {
    matches!(tag, "INDI" | "FAM" | "SOUR" | "REPO" | "NOTE" | "SNOTE" | "OBJE" | "SUBM")
}

/// A copy of the database next to it before its structure is changed. Without the copy
/// nothing is changed: all trees of the user are in this one file.
fn backup(conn: &Connection, path: &Path, version: i64) -> Result<()> {
    let (Some(dir), Some(stem)) = (path.parent(), path.file_stem().map(|s| s.to_string_lossy().into_owned())) else { return Ok(()) };
    let prefix = format!("{stem}-sicherung-");
    let time = chrono::Local::now().format("%Y%m%d-%H%M%S%3f");
    let copy = dir.join(format!("{prefix}{time}-v{version}.sqlite"));
    // Written under a name of its own first: several programs may start at the same moment.
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let part = dir.join(format!(".{prefix}{}-{}.teil", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let _ = std::fs::remove_file(&part);
    let failed = |e: Error| {
        let _ = std::fs::remove_file(&part);
        Error(tf!("Vor der Umstellung der Datenbank auf die neue Version konnte keine Sicherungskopie angelegt werden; die Datenbank blieb unverändert. {e}"))
    };
    conn.execute("VACUUM INTO ?1", [part.to_string_lossy()]).map_err(|e| failed(e.into()))?;
    let copied: i64 = Connection::open(&part).and_then(|c| c.query_row("PRAGMA user_version", [], |r| r.get(0))).map_err(|e| failed(e.into()))?;
    if copied != version {
        // Another program made its copy and the change while this one was waiting.
        let _ = std::fs::remove_file(&part);
        return Ok(());
    }
    std::fs::rename(&part, &copy).map_err(|e| failed(e.into()))?;
    // The names sort by time; only the latest stay. Copies the user made and named are left
    // alone: only names of exactly this form count.
    let ours = |name: &str| {
        let time = name.strip_prefix(&prefix).and_then(|n| n.strip_suffix(".sqlite")).and_then(|n| n.split_once("-v")).map(|(time, _)| time);
        time.is_some_and(|t| t.len() == 18 && t.char_indices().all(|(i, c)| if i == 8 { c == '-' } else { c.is_ascii_digit() }))
    };
    let mut old: Vec<PathBuf> = std::fs::read_dir(dir)?.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| ours(&n.to_string_lossy()))).collect();
    old.sort();
    for path in old.iter().rev().skip(BACKUPS) {
        let _ = std::fs::remove_file(path);
    }
    Ok(())
}

/// A name in one line and of a sensible length; empty if nothing is left.
fn tidy_name(name: &str, length: usize) -> String {
    let name = name.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    name.chars().take(length).collect::<String>().trim_end().to_string()
}

/// Why a file is not imported, if there is nothing in it: `None` as soon as there is one
/// record that GEDCOM knows or that has a cross reference. How ugly the file is does not matter.
fn refusal(bytes: &[u8], text: &str, pieces: &[&str]) -> Option<String> {
    let mut header = false;
    for piece in pieces {
        let root = gedcom::parse_record(gedcom::lines(piece).next().map(|(line, _)| line).unwrap_or(""));
        if root.level != 0 || root.is_junk() {
            continue;
        }
        match RecordType::from_tag(&root.tag) {
            RecordType::Header => header = true,
            // A header and a trailer: complete, if empty. With a header, records of an unknown
            // kind are records too.
            RecordType::Trailer if header => return None,
            RecordType::Other if header => return None,
            RecordType::Trailer | RecordType::Other if root.xref.is_empty() => {}
            _ => return None,
        }
    }
    if header {
        return Some(t!("Die Datei enthält nur einen Dateikopf, aber keine Datensätze (keine Personen, keine Familien). Ist sie vollständig?").into());
    }
    if text.trim().is_empty() {
        return Some(t!("Die Datei ist leer.").into());
    }
    let start = text.trim_start().get(..15).unwrap_or("").to_lowercase();
    let what = if bytes.starts_with(b"PK\x03\x04") {
        t!("eine ZIP-Datei. Entpacke sie zuerst und importiere die GEDCOM-Datei (.ged) daraus")
    } else if bytes.starts_with(b"%PDF") {
        t!("ein PDF")
    } else if bytes.starts_with(b"\x89PNG") || bytes.starts_with(b"\xFF\xD8\xFF") || bytes.starts_with(b"GIF8") {
        t!("ein Bild")
    } else if bytes.starts_with(b"SQLite format 3") {
        t!("eine Datenbank")
    } else if start.starts_with("<!doctype html") || start.starts_with("<html") {
        t!("eine HTML-Seite (wurde statt der Datei eine Webseite gespeichert?)")
    } else {
        return Some(t!("Das ist keine GEDCOM-Datei: Es gibt darin keine einzige Zeile, mit der ein Datensatz beginnt (wie „0 @I1@ INDI“).").into());
    };
    Some(tf!("Das ist keine GEDCOM-Datei, sondern {what}."))
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)?;
        Store::init(conn, path.to_path_buf())
    }

    pub fn open_in_memory() -> Result<Store> {
        Store::init(Connection::open_in_memory()?, PathBuf::new())
    }

    fn init(conn: Connection, path: PathBuf) -> Result<Store> {
        conn.busy_timeout(BUSY_TIMEOUT)?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version as usize > SCHEMA.len() {
            return Err(Error(t!("Die Datenbank stammt von einer neueren TreeCraft-Version.").into()));
        }
        if version > 0 && (version as usize) < SCHEMA.len() {
            backup(&conn, &path, version)?;
        }
        for (i, step) in SCHEMA.iter().enumerate().skip(version as usize) {
            let tx = Transaction::new_unchecked(&conn, TransactionBehavior::Immediate)?;
            // Another program may have done this step while we waited.
            if tx.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize > i {
                continue;
            }
            tx.execute_batch(step)?;
            tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1))?;
            tx.commit()?;
        }
        // Finding a place among thousands of the same region (only faster, so no new version of
        // the database and no message if it cannot be written).
        let _ = conn.execute_batch("CREATE INDEX IF NOT EXISTS place_location_nocase ON place_location(parent_id, name COLLATE NOCASE)");
        let mut store = Store { conn, path, update_chan: true, label_prefix: "", last_step: Cell::new(0) };
        store.refresh_settings();
        Ok(store)
    }

    /// Reads the settings the store itself follows (another program may have changed them).
    pub fn refresh_settings(&mut self) {
        self.update_chan = self.setting("update_chan").map(|v| v != "0").unwrap_or(true);
    }

    /// From now on the database itself refuses everything that would change it.
    pub fn set_read_only(&self) -> Result<()> {
        Ok(self.conn.execute_batch("PRAGMA query_only = ON;")?)
    }

    /// A transaction that will write: it waits for other writers before it reads anything, so
    /// what it reads is still true when it writes.
    fn write_tx(&self) -> Result<Transaction<'_>> {
        Ok(Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?)
    }

    // ----- settings -----

    pub fn setting(&self, key: &str) -> Option<String> {
        self.conn.query_row("SELECT value FROM setting WHERE key = ?1", [key], |r| r.get(0)).optional().ok().flatten()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute("INSERT INTO setting(key, value) VALUES(?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value", params![key, value])?;
        Ok(())
    }

    // ----- trees -----

    pub fn trees(&self) -> Result<Vec<TreeInfo>> {
        let mut stmt = self.conn.prepare("SELECT id, name, title, created, source_file, encoding, bom, newline, media_dir FROM tree ORDER BY title COLLATE NOCASE, id")?;
        let rows = stmt.query_map([], |r| {
            Ok(TreeInfo {
                id: r.get(0)?,
                name: r.get(1)?,
                title: r.get(2)?,
                created: r.get(3)?,
                source_file: r.get(4)?,
                encoding: Encoding::from_name(&r.get::<_, String>(5)?).unwrap_or(Encoding::Utf8),
                bom: r.get::<_, i64>(6)? != 0,
                eol: Eol::from_name(&r.get::<_, String>(7)?),
                media_dir: r.get(8)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn tree_info(&self, tree_id: i64) -> Result<TreeInfo> {
        self.trees()?.into_iter().find(|t| t.id == tree_id).ok_or_else(|| Error(t!("Der Stammbaum existiert nicht mehr.").into()))
    }

    /// A name that no tree has yet ("Name", "Name 2", …).
    pub fn free_name(&self, wanted: &str) -> Result<String> {
        let wanted = tidy_name(wanted, NAME_LENGTH);
        let wanted = if wanted.is_empty() { t!("Stammbaum").to_string() } else { wanted };
        let taken: std::collections::HashSet<String> = self.trees()?.into_iter().map(|t| t.name).collect();
        let mut name = wanted.clone();
        let mut n = 2;
        while taken.contains(&name) {
            name = format!("{wanted} {n}");
            n += 1;
        }
        Ok(name)
    }

    /// Imports a GEDCOM file as a new tree.
    pub fn import(&self, name: &str, title: &str, bytes: &[u8], source_file: &str) -> Result<ImportReport> {
        let decoded = encoding::decode(bytes);
        let eol = gedcom::dominant_eol(&decoded.text);
        let pieces = gedcom::split_records(&decoded.text);
        if let Some(reason) = refusal(bytes, &decoded.text, &pieces) {
            return Err(Error(reason));
        }
        let tx = self.write_tx()?;
        let name = self.free_name(name)?;
        let title = tidy_name(title, 2 * NAME_LENGTH);
        let title = if title.is_empty() { &name } else { &title };
        // Database ids are used again after a tree was deleted. The revision starts at the time
        // of the import, so an open copy of the deleted tree never fits the new one.
        let revision = chrono::Utc::now().timestamp_micros();
        tx.execute(
            "INSERT INTO tree(name, title, created, source_file, encoding, bom, newline, revision) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![name, title, now(), source_file, decoded.encoding.name(), decoded.bom as i64, eol.name(), revision],
        )?;
        let tree_id = tx.last_insert_rowid();
        let first = next_record_id(&tx)?;
        let (mut persons, mut trailer) = (false, false);
        for (seq, piece) in pieces.iter().enumerate() {
            let node = gedcom::parse_record(piece);
            persons |= node.tag == "INDI";
            trailer |= node.tag == "TRLR";
            debug_assert_eq!(gedcom::write_record(&node), *piece);
            tx.prepare_cached("INSERT INTO record(id, tree_id, seq, rtype, xref, gedcom) VALUES(?1, ?2, ?3, ?4, ?5, ?6)")?.execute(params![first + seq as i64, tree_id, seq as i64, node.tag, node.xref, piece])?;
            index_record(&tx, tree_id, first + seq as i64, &node)?;
        }
        tx.commit()?;
        let mut notes = Vec::new();
        let broken = decoded.text.chars().filter(|c| encoding::is_broken(*c)).count();
        if broken > 0 {
            notes.push(tf!("{broken} beschädigte Zeichen in der Datei können nicht angezeigt werden; beim Export stehen sie wieder so da."));
        }
        if !trailer {
            notes.push(t!("Am Ende der Datei fehlt die Schlusszeile (TRLR) – vielleicht ist sie nicht vollständig.").to_string());
        }
        if !persons {
            notes.push(t!("Die Datei enthält keine Personen.").to_string());
        }
        Ok(ImportReport { tree_id, records: pieces.len(), encoding: decoded.encoding, note: (!notes.is_empty()).then(|| notes.join(" ")) })
    }

    /// Creates an empty tree (header, submitter, trailer).
    pub fn create_tree(&self, name: &str, title: &str) -> Result<i64> {
        let (_, (y, m, d)) = crate::date::today();
        let text = format!(
            "0 HEAD\n1 SOUR TreeCraft\n2 NAME TreeCraft\n2 VERS {}\n1 DATE {}\n1 GEDC\n2 VERS 5.5.1\n2 FORM LINEAGE-LINKED\n1 CHAR UTF-8\n1 SUBM @X1@\n0 @X1@ SUBM\n1 NAME TreeCraft\n0 TRLR\n",
            env!("CARGO_PKG_VERSION"),
            crate::date::gedcom_day(y, m, d)
        );
        Ok(self.import(name, title, text.as_bytes(), "")?.tree_id)
    }

    pub fn rename_tree(&self, tree_id: i64, name: &str, title: &str) -> Result<()> {
        let (name, title) = (&tidy_name(name, NAME_LENGTH), &tidy_name(title, 2 * NAME_LENGTH));
        if name.is_empty() {
            return Err(Error(t!("Der Stammbaum braucht einen Namen.").into()));
        }
        let title = if title.is_empty() { name } else { title };
        let exists: Option<i64> = self.conn.query_row("SELECT id FROM tree WHERE name = ?1 AND id <> ?2", params![name, tree_id], |r| r.get(0)).optional()?;
        if exists.is_some() {
            return Err(Error(tf!("Es gibt schon einen Stammbaum mit dem Namen „{name}“.")));
        }
        self.conn.execute("UPDATE tree SET name = ?1, title = ?2 WHERE id = ?3", params![name, title, tree_id])?;
        Ok(())
    }

    pub fn set_media_dir(&self, tree_id: i64, dir: &str) -> Result<()> {
        self.conn.execute("UPDATE tree SET media_dir = ?1 WHERE id = ?2", params![dir, tree_id])?;
        Ok(())
    }

    pub fn delete_tree(&self, tree_id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM tree WHERE id = ?1", [tree_id])?;
        Ok(())
    }

    pub fn load(&self, tree_id: i64) -> Result<Tree> {
        // Records and revision as they were at one moment.
        let _snapshot = self.conn.unchecked_transaction()?;
        let info = self.tree_info(tree_id)?;
        let revision = self.revision(tree_id)?.unwrap_or_default();
        let mut stmt = self.conn.prepare("SELECT id, seq, gedcom FROM record WHERE tree_id = ?1 ORDER BY seq, id")?;
        let rows = stmt.query_map([tree_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))?;
        let mut records = Vec::new();
        for row in rows {
            let (id, seq, text) = row?;
            records.push(Record::new(id, seq, gedcom::parse_record(&text)));
        }
        let mut tree = Tree::new(info, records);
        tree.revision = revision;
        Ok(tree)
    }

    fn revision(&self, tree_id: i64) -> Result<Option<i64>> {
        Ok(self.conn.prepare_cached("SELECT revision FROM tree WHERE id = ?1")?.query_row([tree_id], |r| r.get(0)).optional()?)
    }

    /// True if another program changed (or deleted) the tree since it was read. Cheap enough
    /// to be asked every second.
    pub fn is_stale(&self, tree: &Tree) -> bool {
        // If the database cannot be read right now, nothing is known; writing checks again.
        self.revision(tree.info.id).map(|r| r != Some(tree.revision)).unwrap_or(false)
    }

    /// Refuses a tree that is not the one in the database any more. To be called inside the
    /// transaction that writes.
    fn check_revision(&self, tree: &Tree) -> Result<()> {
        match self.revision(tree.info.id)? {
            None => Err(Error(t!("Der Stammbaum existiert nicht mehr.").into())),
            Some(r) if r != tree.revision => Err(Error(tr(STALE).into())),
            Some(_) => Ok(()),
        }
    }

    /// Reads a tree again in place; views notice by its generation.
    fn refresh(&self, tree: &mut Tree) {
        if let Ok(fresh) = self.load(tree.info.id) {
            let generation = tree.generation;
            *tree = fresh;
            tree.generation = generation + 1;
        }
    }

    /// The whole tree as GEDCOM text (records in file order).
    pub fn gedcom_text(&self, tree_id: i64) -> Result<String> {
        self.gedcom_text_with(tree_id, |record| record)
    }

    fn gedcom_text_with(&self, tree_id: i64, mut change: impl FnMut(String) -> String) -> Result<String> {
        let info = self.tree_info(tree_id)?;
        let mut stmt = self.conn.prepare("SELECT gedcom FROM record WHERE tree_id = ?1 ORDER BY seq, id")?;
        let rows = stmt.query_map([tree_id], |r| r.get::<_, String>(0))?;
        let mut text = String::new();
        for row in rows {
            // Only after an edit behind a last line without a line end.
            if !text.is_empty() && !text.ends_with('\n') && !text.ends_with('\r') {
                text.push_str(info.eol.as_str());
            }
            text.push_str(&change(row?));
        }
        Ok(text)
    }

    /// Exports a tree exactly as it is. `force_utf8` writes UTF-8 whatever the imported file used.
    pub fn export(&self, tree_id: i64, force_utf8: bool) -> Result<Exported> {
        self.encode_export(tree_id, self.gedcom_text(tree_id)?, force_utf8)
    }

    /// Whether files for other programs get the coordinates of the table of locations.
    pub fn exports_places(&self) -> bool {
        self.setting("export_places").as_deref() != Some("0")
    }

    /// Exports a tree for the user: with the coordinates of the table of locations, unless
    /// that is switched off. The tree itself stays without them.
    pub fn export_with_places(&self, tree_id: i64, force_utf8: bool) -> Result<Exported> {
        if !self.exports_places() {
            return self.export(tree_id, force_utf8);
        }
        let locations = crate::places::Locations::new(&self.locations()?);
        let mut writer = crate::places::MapWriter::new(&locations, self.tree_info(tree_id)?.eol);
        let text = self.gedcom_text_with(tree_id, |record| writer.record(record))?;
        Ok(Exported { coords: writer.written, ..self.encode_export(tree_id, text, force_utf8)? })
    }

    fn encode_export(&self, tree_id: i64, text: String, force_utf8: bool) -> Result<Exported> {
        let info = self.tree_info(tree_id)?;
        let wanted = if force_utf8 || !info.encoding.is_exact() { Encoding::Utf8 } else { info.encoding };
        if wanted == info.encoding {
            if let Some(bytes) = encoding::encode(&text, wanted, info.bom) {
                return Ok(Exported { bytes, encoding: wanted, note: None, coords: 0 });
            }
        }
        // Another encoding than the header says: correct the header in the exported file.
        let text = encoding::without_broken(with_utf8_header(&text));
        let note = if force_utf8 {
            None
        } else if info.encoding.is_exact() {
            Some(tf!("Der Stammbaum enthält Zeichen, die es in {} nicht gibt. Die Datei wurde deshalb als UTF-8 geschrieben.", info.encoding.name()))
        } else {
            Some(tf!("{} kann nur gelesen werden. Die Datei wurde als UTF-8 geschrieben.", info.encoding.name()))
        };
        let bom = info.bom && info.encoding == Encoding::Utf8;
        Ok(Exported { bytes: encoding::encode(&text, Encoding::Utf8, bom).unwrap_or_default(), encoding: Encoding::Utf8, note, coords: 0 })
    }

    // ----- changes -----

    /// Writes changes to the database and to the tree in memory as one undo step.
    /// Returns false if nothing was different. If another program changed the tree in the
    /// meantime nothing is written (see `Error::is_stale`) and `tree` is read again.
    pub fn commit(&self, tree: &mut Tree, label: &str, changes: Vec<Change>) -> Result<bool> {
        match self.commit_inner(tree, label, changes) {
            Ok(changed) => Ok(changed),
            Err(e) => {
                // Memory may be ahead of the database or behind it: read the tree again.
                self.refresh(tree);
                Err(e)
            }
        }
    }

    fn commit_inner(&self, tree: &mut Tree, label: &str, changes: Vec<Change>) -> Result<bool> {
        let tree_id = tree.info.id;
        let eol = tree.info.eol;
        let gedcom7 = tree.is_gedcom7();
        let label = format!("{}{label}", self.label_prefix);
        let tx = self.write_tx()?;
        self.check_revision(tree)?;
        let group: i64 = tx.query_row("SELECT COALESCE(MAX(group_id), 0) + 1 FROM change WHERE tree_id = ?1", [tree_id], |r| r.get(0))?;
        let last_done = last_done(&tx, tree_id)?.unwrap_or(0);
        let time = now();
        let mut changed = false;
        let log = |tx: &Transaction<'_>, record_id: i64, node: &Node, seq: i64, old: Option<&str>, new: Option<&str>| -> Result<()> {
            tx.execute(
                "INSERT INTO change(tree_id, group_id, time, label, record_id, xref, rtype, seq, old_gedcom, new_gedcom) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![tree_id, group, time, label, record_id, node.xref, node.tag, seq, old, new],
            )?;
            Ok(())
        };
        for change in changes {
            match change {
                Change::Update { id, mut node } => {
                    let Some(pos) = tree.records.iter().position(|r| r.id == id) else { return Err(Error(t!("Der Datensatz existiert nicht mehr.").into())) };
                    let old = gedcom::write_record(&tree.records[pos].node);
                    if gedcom::write_record(&node) == old {
                        continue;
                    }
                    node.fix_eol(eol);
                    if gedcom7 && !tree.records[pos].node.has_conc() {
                        node.join_conc();
                    }
                    if self.update_chan && has_chan(&node.tag) {
                        touch(&mut node, eol);
                    }
                    let new = gedcom::write_record(&node);
                    tx.execute("UPDATE record SET gedcom = ?1, rtype = ?2, xref = ?3 WHERE id = ?4", params![new, node.tag, node.xref, id])?;
                    index_record(&tx, tree_id, id, &node)?;
                    log(&tx, id, &node, tree.records[pos].seq, Some(&old), Some(&new))?;
                    let seq = tree.records[pos].seq;
                    tree.records[pos] = Record::new(id, seq, node);
                    changed = true;
                }
                Change::Insert { mut node } => {
                    node.fix_eol(eol);
                    if gedcom7 {
                        node.join_conc();
                    }
                    if self.update_chan && has_chan(&node.tag) {
                        touch(&mut node, eol);
                    }
                    // Behind the last record of the same type, else in front of the trailer.
                    let pos = match tree.records.iter().rposition(|r| r.node.tag == node.tag) {
                        Some(p) => p + 1,
                        None => tree.records.iter().position(|r| r.rtype == RecordType::Trailer).unwrap_or(tree.records.len()),
                    };
                    let seq = if pos < tree.records.len() { tree.records[pos].seq } else { tree.records.last().map(|r| r.seq + 1).unwrap_or(0) };
                    tx.execute("UPDATE record SET seq = seq + 1 WHERE tree_id = ?1 AND seq >= ?2", params![tree_id, seq])?;
                    let new = gedcom::write_record(&node);
                    let id = next_record_id(&tx)?;
                    tx.execute("INSERT INTO record(id, tree_id, seq, rtype, xref, gedcom) VALUES(?1, ?2, ?3, ?4, ?5, ?6)", params![id, tree_id, seq, node.tag, node.xref, new])?;
                    index_record(&tx, tree_id, id, &node)?;
                    log(&tx, id, &node, seq, None, Some(&new))?;
                    for record in &mut tree.records[pos..] {
                        record.seq += 1;
                    }
                    tree.records.insert(pos, Record::new(id, seq, node));
                    changed = true;
                }
                Change::Delete { id } => {
                    let Some(pos) = tree.records.iter().position(|r| r.id == id) else { continue };
                    let record = tree.records.remove(pos);
                    let old = gedcom::write_record(&record.node);
                    tx.execute("DELETE FROM record WHERE id = ?1", [id])?;
                    log(&tx, id, &record.node, record.seq, Some(&old), None)?;
                    changed = true;
                }
            }
        }
        if changed {
            // A new change ends the chance to redo what was undone.
            tx.execute("DELETE FROM change WHERE tree_id = ?1 AND group_id > ?2 AND group_id < ?3", params![tree_id, last_done, group])?;
            let revision = raise_revision(&tx, tree_id)?;
            tx.commit()?;
            tree.revision = revision;
            self.last_step.set(group);
            tree.reindex();
        }
        Ok(changed)
    }

    /// Takes back the last step. Returns its label; the tree has to be loaded again.
    pub fn undo(&self, tree_id: i64) -> Result<Option<String>> {
        self.step(tree_id, true, None)
    }

    /// Repeats the step that was undone last.
    pub fn redo(&self, tree_id: i64) -> Result<Option<String>> {
        self.step(tree_id, false, None)
    }

    /// Like `undo`, but only if no other program changed the tree since it was read (its step
    /// would be the one taken back). `tree` is read again in any case.
    pub fn undo_tree(&self, tree: &mut Tree) -> Result<Option<String>> {
        let result = self.step(tree.info.id, true, Some(tree));
        self.refresh(tree);
        result
    }

    /// Like `redo`, with the check of `undo_tree`.
    pub fn redo_tree(&self, tree: &mut Tree) -> Result<Option<String>> {
        let result = self.step(tree.info.id, false, Some(tree));
        self.refresh(tree);
        result
    }

    /// Number and label of the step that undo (`backwards`) or redo would act on.
    pub fn next_step(&self, tree_id: i64, backwards: bool) -> Result<Option<(i64, String)>> {
        let done = last_done(&self.conn, tree_id)?;
        let sql = if backwards {
            "SELECT group_id, label FROM change WHERE tree_id = ?1 AND group_id = ?2 ORDER BY id DESC LIMIT 1"
        } else {
            "SELECT group_id, label FROM change WHERE tree_id = ?1 AND group_id > ?2 ORDER BY group_id ASC, id ASC LIMIT 1"
        };
        if backwards && done.is_none() {
            return Ok(None);
        }
        Ok(self.conn.query_row(sql, [tree_id, done.unwrap_or(0)], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }

    /// Number of the step the last successful `commit` of this store wrote.
    pub fn last_step(&self) -> i64 {
        self.last_step.get()
    }

    fn step(&self, tree_id: i64, backwards: bool, expected: Option<&Tree>) -> Result<Option<String>> {
        let tx = self.write_tx()?;
        if let Some(tree) = expected {
            self.check_revision(tree)?;
        }
        let Some((group, _)) = self.next_step(tree_id, backwards)? else { return Ok(None) };
        let label = replay(&tx, tree_id, group, backwards)?;
        raise_revision(&tx, tree_id)?;
        tx.commit()?;
        Ok(Some(label))
    }

    /// Labels of the steps undo and redo would act on.
    pub fn undo_state(&self, tree_id: i64) -> (Option<String>, Option<String>) {
        let done = last_done(&self.conn, tree_id).ok().flatten().unwrap_or(0);
        let label = |sql: &str| -> Option<String> { self.conn.query_row(sql, [tree_id, done], |r| r.get::<_, Option<String>>(0)).ok().flatten() };
        (
            label("SELECT label FROM change WHERE tree_id = ?1 AND group_id = ?2 LIMIT 1"),
            label("SELECT label FROM change WHERE tree_id = ?1 AND group_id > ?2 ORDER BY group_id LIMIT 1"),
        )
    }

    /// What one step changed.
    pub fn log_step(&self, tree_id: i64, group: i64) -> Result<Vec<LogEntry>> {
        self.log_rows("WHERE tree_id = ?1 AND group_id = ?2 ORDER BY id ASC", tree_id, group)
    }

    /// The change log, newest first.
    pub fn log(&self, tree_id: i64, limit: usize) -> Result<Vec<LogEntry>> {
        self.log_rows("WHERE tree_id = ?1 ORDER BY group_id DESC, id ASC LIMIT ?2", tree_id, limit as i64)
    }

    fn log_rows(&self, which: &str, tree_id: i64, value: i64) -> Result<Vec<LogEntry>> {
        let mut stmt = self.conn.prepare(&format!("SELECT group_id, time, label, xref, rtype, old_gedcom, new_gedcom, undone FROM change {which}"))?;
        let rows = stmt.query_map(params![tree_id, value], |r| {
            Ok(LogEntry { group: r.get(0)?, time: r.get(1)?, label: r.get(2)?, xref: r.get(3)?, rtype: r.get(4)?, old: r.get(5)?, new: r.get(6)?, undone: r.get::<_, i64>(7)? != 0 })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    // ----- places with coordinates -----

    pub fn locations(&self) -> Result<Vec<Location>> {
        let mut stmt = self.conn.prepare("SELECT id, parent_id, name, lat, lon FROM place_location ORDER BY id")?;
        let rows = stmt.query_map([], |r| Ok(Location { id: r.get(0)?, parent: r.get(1)?, name: r.get(2)?, lat: r.get(3)?, lon: r.get(4)? }))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Sets the coordinates of a place given from the top level down ("Österreich", "Wien").
    /// Missing levels are created without coordinates. Returns true if a place was added.
    pub fn set_location(&self, path: &[String], coords: Option<(f64, f64)>) -> Result<bool> {
        let tx = self.write_tx()?;
        let mut parent: Option<i64> = None;
        let mut added = false;
        for name in path {
            let found: Option<i64> = tx.query_row("SELECT id FROM place_location WHERE parent_id IS ?1 AND name = ?2 COLLATE NOCASE", params![parent, name], |r| r.get(0)).optional()?;
            parent = Some(match found {
                Some(id) => id,
                None => {
                    tx.execute("INSERT INTO place_location(parent_id, name) VALUES(?1, ?2)", params![parent, name])?;
                    added = true;
                    tx.last_insert_rowid()
                }
            });
        }
        if let Some(id) = parent {
            tx.execute("UPDATE place_location SET lat = ?1, lon = ?2 WHERE id = ?3", params![coords.map(|c| c.0), coords.map(|c| c.1), id])?;
        }
        tx.commit()?;
        Ok(added)
    }

    /// The answer a place search service gave to a question earlier.
    pub fn geocode_answer(&self, server: &str, query: &str) -> Option<String> {
        self.conn.query_row("SELECT json FROM geocode_answer WHERE server = ?1 AND query = ?2", params![server, query], |r| r.get(0)).optional().ok().flatten()
    }

    pub fn keep_geocode_answer(&self, server: &str, query: &str, json: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO geocode_answer(server, query, fetched, json) VALUES(?1, ?2, ?3, ?4) ON CONFLICT(server, query) DO UPDATE SET fetched = excluded.fetched, json = excluded.json",
            params![server, query, now(), json],
        )?;
        Ok(())
    }

    pub fn delete_location(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM place_location WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Number of rows per table of a tree (for tests and the overview).
    pub fn count(&self, table: &str, tree_id: i64) -> Result<i64> {
        let table = match table {
            "record" | "name" | "event" | "link" | "change" => table,
            _ => return Err(Error(t!("unbekannte Tabelle").into())),
        };
        Ok(self.conn.query_row(&format!("SELECT COUNT(*) FROM {table} WHERE tree_id = ?1"), [tree_id], |r| r.get(0))?)
    }

    /// The search tables as text, to compare them with a fresh build (tests).
    pub fn index_dump(&self, tree_id: i64) -> Result<Vec<String>> {
        let mut out = Vec::new();
        for sql in [
            "SELECT r.xref || '|N|' || n.n || '|' || n.full || '|' || n.given || '|' || n.surname || '|' || n.kind FROM name n JOIN record r ON r.id = n.record_id WHERE n.tree_id = ?1",
            "SELECT r.xref || '|E|' || e.tag || '|' || e.kind || '|' || e.date || '|' || COALESCE(e.jd_from, '') || '|' || COALESCE(e.jd_to, '') || '|' || e.place FROM event e JOIN record r ON r.id = e.record_id WHERE e.tree_id = ?1",
            "SELECT r.xref || '|L|' || l.tag || '|' || l.target FROM link l JOIN record r ON r.id = l.record_id WHERE l.tree_id = ?1",
        ] {
            let mut stmt = self.conn.prepare(sql)?;
            let rows = stmt.query_map([tree_id], |r| r.get::<_, String>(0))?;
            for row in rows {
                out.push(row?);
            }
        }
        out.sort();
        Ok(out)
    }

    /// Builds the search tables of a tree again from its records.
    pub fn rebuild_index(&self, tree_id: i64) -> Result<()> {
        let tx = self.write_tx()?;
        let rows: Vec<(i64, String)> = {
            let mut stmt = tx.prepare("SELECT id, gedcom FROM record WHERE tree_id = ?1")?;
            let rows = stmt.query_map([tree_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        for (id, text) in rows {
            index_record(&tx, tree_id, id, &gedcom::parse_record(&text))?;
        }
        tx.commit()?;
        Ok(())
    }
}

/// Counts a change of the tree and returns the new revision.
fn raise_revision(tx: &Transaction<'_>, tree_id: i64) -> Result<i64> {
    Ok(tx.query_row("UPDATE tree SET revision = revision + 1 WHERE id = ?1 RETURNING revision", [tree_id], |r| r.get(0))?)
}

/// Number for a new record. The number of a deleted record stays reserved as long as the
/// change log (of any tree) can bring it back; SQLite itself would give it away again.
fn next_record_id(tx: &Transaction<'_>) -> Result<i64> {
    Ok(tx.query_row("SELECT MAX(COALESCE((SELECT MAX(id) FROM record), 0), COALESCE((SELECT MAX(record_id) FROM change), 0)) + 1", [], |r| r.get(0))?)
}

/// Takes a step back or repeats it.
fn replay(tx: &Transaction<'_>, tree_id: i64, group: i64, backwards: bool) -> Result<String> {
    let order = if backwards { "DESC" } else { "ASC" };
    let rows: Vec<(i64, String, String, i64, Option<String>, Option<String>, String)> = {
        let mut stmt = tx.prepare(&format!("SELECT record_id, xref, rtype, seq, old_gedcom, new_gedcom, label FROM change WHERE tree_id = ?1 AND group_id = ?2 ORDER BY id {order}"))?;
        let rows = stmt.query_map(params![tree_id, group], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    let mut label = String::new();
    for (record_id, _xref, _rtype, seq, old, new, l) in rows {
        label = l;
        let (from, to) = if backwards { (new, old) } else { (old, new) };
        match (from, to) {
            (Some(_), Some(text)) => {
                let node = gedcom::parse_record(&text);
                tx.execute("UPDATE record SET gedcom = ?1, rtype = ?2, xref = ?3 WHERE id = ?4", params![text, node.tag, node.xref, record_id])?;
                index_record(tx, tree_id, record_id, &node)?;
            }
            (Some(_), None) => {
                tx.execute("DELETE FROM record WHERE id = ?1", [record_id])?;
                if backwards {
                    // The insert had moved everything behind it by one place. Without
                    // moving it back, records deleted earlier return to the wrong place.
                    tx.execute("UPDATE record SET seq = seq - 1 WHERE tree_id = ?1 AND seq > ?2", params![tree_id, seq])?;
                }
            }
            (None, Some(text)) => {
                let node = gedcom::parse_record(&text);
                // A deleted record left its place free; an inserted one needs room.
                let taken = tx.query_row("SELECT 1 FROM record WHERE tree_id = ?1 AND seq = ?2", params![tree_id, seq], |_| Ok(())).optional()?.is_some();
                if taken || !backwards {
                    tx.execute("UPDATE record SET seq = seq + 1 WHERE tree_id = ?1 AND seq >= ?2", params![tree_id, seq])?;
                }
                // Databases of earlier versions: another tree may have got the id in the
                // meantime. Take a new one, here and in the rest of the history of this tree.
                let used = tx.query_row("SELECT 1 FROM record WHERE id = ?1", [record_id], |_| Ok(())).optional()?.is_some();
                let record_id = if used {
                    let free = next_record_id(tx)?;
                    tx.execute("UPDATE change SET record_id = ?1 WHERE tree_id = ?2 AND record_id = ?3", params![free, tree_id, record_id])?;
                    free
                } else {
                    record_id
                };
                tx.execute("INSERT INTO record(id, tree_id, seq, rtype, xref, gedcom) VALUES(?1, ?2, ?3, ?4, ?5, ?6)", params![record_id, tree_id, seq, node.tag, node.xref, text])?;
                index_record(tx, tree_id, record_id, &node)?;
            }
            (None, None) => {}
        }
    }
    tx.execute("UPDATE change SET undone = ?1 WHERE tree_id = ?2 AND group_id = ?3", params![backwards as i64, tree_id, group])?;
    Ok(label)
}

/// The latest step that is not undone. The undone steps are always the last ones, so only
/// those are read; looking through the whole change log would take longer with every change.
fn last_done(conn: &Connection, tree_id: i64) -> Result<Option<i64>> {
    Ok(conn.query_row("SELECT group_id FROM change WHERE tree_id = ?1 AND undone = 0 ORDER BY group_id DESC LIMIT 1", [tree_id], |r| r.get(0)).optional()?)
}

/// Writes names, events and links of one record into the search tables.
fn index_record(tx: &Transaction<'_>, tree_id: i64, record_id: i64, node: &Node) -> Result<()> {
    tx.prepare_cached("DELETE FROM name WHERE record_id = ?1")?.execute([record_id])?;
    tx.prepare_cached("DELETE FROM event WHERE record_id = ?1")?.execute([record_id])?;
    tx.prepare_cached("DELETE FROM link WHERE record_id = ?1")?.execute([record_id])?;
    if let Summary::Person(person) = model::summarize(node) {
        let mut stmt = tx.prepare_cached("INSERT INTO name(record_id, tree_id, n, full, given, surname, kind, folded) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)")?;
        for (n, name) in person.names.iter().enumerate() {
            stmt.execute(params![record_id, tree_id, n as i64, name.full, name.given, name.surname, name.kind, model::fold(&name.full)])?;
        }
    }
    if node.level == 0 && !node.is_junk() {
        let mut stmt = tx.prepare_cached("INSERT INTO event(record_id, tree_id, tag, kind, date, jd_from, jd_to, place) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)")?;
        for event in model::events_of(node) {
            let range = event.date.jd_range();
            stmt.execute(params![record_id, tree_id, event.tag, event.kind, event.date.raw, range.map(|r| r.0), range.map(|r| r.1), event.place])?;
        }
        let mut stmt = tx.prepare_cached("INSERT INTO link(record_id, tree_id, tag, target) VALUES(?1, ?2, ?3, ?4)")?;
        for (tag, target) in model::links_of(node) {
            stmt.execute(params![record_id, tree_id, tag, target])?;
        }
    }
    Ok(())
}

/// The text with `1 CHAR UTF-8` in the header.
fn with_utf8_header(text: &str) -> String {
    let pieces = gedcom::split_records(text);
    let mut out = String::with_capacity(text.len());
    let mut done = false;
    for piece in pieces {
        let mut node = gedcom::parse_record(piece);
        if !done && node.tag == "HEAD" {
            done = true;
            let eol = node.eol;
            match node.child_mut("CHAR") {
                Some(char_line) => {
                    char_line.children.clear();
                    char_line.set_text("UTF-8", eol);
                }
                None => {
                    node.add("CHAR", "UTF-8", eol);
                }
            }
            out.push_str(&gedcom::write_record(&node));
        } else {
            out.push_str(piece);
        }
    }
    out
}

/// Where TreeCraft keeps its data: `TREECRAFT_DATA` if set, else the user's data folder.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("TREECRAFT_DATA") {
        return PathBuf::from(dir);
    }
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("TreeCraft")
}

pub fn database_path() -> PathBuf {
    data_dir().join("treecraft.sqlite")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit;

    const SMALL: &str = "0 HEAD\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Hans /Müller/\n1 SEX M\n0 TRLR\n";

    /// A database as version `version` of the schema left it, with one tree and one change.
    fn old_database(path: &Path, version: usize) -> i64 {
        let conn = Connection::open(path).unwrap();
        for step in &SCHEMA[..version] {
            conn.execute_batch(step).unwrap();
        }
        conn.execute_batch(&format!("PRAGMA user_version = {version}")).unwrap();
        conn.execute("INSERT INTO tree(name, title, created, source_file, encoding, bom, newline) VALUES('alt', 'Alt', ?1, '', 'UTF-8', 0, 'LF')", [now()]).unwrap();
        let id = conn.last_insert_rowid();
        for (seq, piece) in gedcom::split_records(SMALL).iter().enumerate() {
            let node = gedcom::parse_record(piece);
            conn.execute("INSERT INTO record(tree_id, seq, rtype, xref, gedcom) VALUES(?1, ?2, ?3, ?4, ?5)", params![id, seq as i64, node.tag, node.xref, piece]).unwrap();
        }
        id
    }

    fn backups(dir: &Path) -> Vec<PathBuf> {
        let mut list: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().contains("-sicherung-")).collect();
        list.sort();
        list
    }

    #[test]
    fn a_backup_is_made_before_the_database_is_upgraded() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("treecraft.sqlite");
        let id = old_database(&path, 1);
        let store = Store::open(&path).unwrap();
        assert_eq!(store.export(id, false).unwrap().bytes, SMALL.as_bytes());
        // The copy is the database as it was before.
        let copies = backups(dir.path());
        assert_eq!(copies.len(), 1);
        let copy = Connection::open(&copies[0]).unwrap();
        assert_eq!(copy.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
        assert_eq!(copy.query_row("SELECT COUNT(*) FROM record", [], |r| r.get::<_, i64>(0)).unwrap(), 3);
        drop((copy, store));
        // Opening again, or a new database, needs none.
        drop(Store::open(&path).unwrap());
        drop(Store::open(&dir.path().join("neu.sqlite")).unwrap());
        assert_eq!(backups(dir.path()).len(), 1);
        // Only the latest are kept, and nothing else in the folder is touched.
        std::fs::write(dir.path().join("treecraft-sicherung-2019.sqlite"), "x").unwrap();
        for i in 0..4 {
            std::fs::write(dir.path().join(format!("treecraft-sicherung-2020010{i}-000000000-v1.sqlite")), "x").unwrap();
        }
        std::fs::remove_file(&path).unwrap();
        old_database(&path, 1);
        drop(Store::open(&path).unwrap());
        let left = backups(dir.path());
        assert_eq!(left.len(), BACKUPS + 1, "{left:?}");
        assert!(left.contains(&copies[0]) && left.iter().any(|p| p.ends_with("treecraft-sicherung-2019.sqlite")));
    }

    #[cfg(unix)]
    #[test]
    fn without_a_backup_the_database_is_not_changed() {
        let dir = tempfile::tempdir().unwrap();
        // A name so long that the copy cannot be created next to it.
        let path = dir.path().join(format!("{}.sqlite", "x".repeat(225)));
        old_database(&path, 1);
        let e = Store::open(&path).err().expect("must not be upgraded");
        assert!(e.to_string().contains("Sicherungskopie"), "{e}");
        let conn = Connection::open(&path).unwrap();
        assert_eq!(conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    }

    #[test]
    fn a_full_disk_stops_the_step_and_keeps_the_tree() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("treecraft.sqlite");
        let store = Store::open(&path).unwrap();
        let id = store.import("s", "S", SMALL.as_bytes(), "").unwrap().tree_id;
        let mut tree = store.load(id).unwrap();
        let pages: i64 = store.conn.query_row("PRAGMA page_count", [], |r| r.get(0)).unwrap();
        store.conn.query_row(&format!("PRAGMA max_page_count = {}", pages + 4), [], |r| r.get::<_, i64>(0)).unwrap();
        let huge = "Text ".repeat(200_000);
        let e = edit::update_record(&store, &mut tree, "I1", "x", |node, eol| {
            node.add("NOTE", &huge, eol);
        })
        .unwrap_err();
        assert!(e.to_string().contains("voll"), "{e}");
        assert!(store.import("groß", "Groß", format!("0 HEAD\n0 @I1@ INDI\n1 NOTE {huge}\n").as_bytes(), "").is_err());
        assert_eq!(store.trees().unwrap().len(), 1);
        assert_eq!(store.export(id, false).unwrap().bytes, SMALL.as_bytes());
        assert_eq!(gedcom::write_record(tree.node("I1").unwrap()), "0 @I1@ INDI\n1 NAME Hans /Müller/\n1 SEX M\n");
    }
}
