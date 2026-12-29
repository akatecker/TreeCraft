//! Places of a tree and their coordinates.
//!
//! A place is written in GEDCOM from the smallest part to the largest ("Linz,
//! Oberösterreich, Österreich"). Coordinates come from the record itself (`PLAC/MAP`) or
//! from the table of locations, which – as in webtrees – is kept outside the GEDCOM data and
//! can be exchanged with webtrees as CSV.

use crate::i18n::t;
use std::collections::{BTreeMap, HashMap};

use crate::gedcom::{Eol, Node, parse_record, write_record};
use crate::model::{Tree, fold};
use crate::store::Location;

/// One place of the tree with everything that happened there.
#[derive(Clone, Debug)]
pub struct Place {
    /// As written in the file.
    pub full: String,
    /// From the largest part down ("Österreich", "Oberösterreich", "Linz").
    pub path: Vec<String>,
    /// (record, tag of the event)
    pub uses: Vec<(String, String)>,
    /// Coordinates written in the GEDCOM data.
    pub own_coords: Option<(f64, f64)>,
}

pub fn split_place(full: &str) -> Vec<String> {
    let mut parts: Vec<String> = full.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
    parts.reverse();
    parts
}

/// "N48.30639" / "S12,5" / "-12.5" as degrees.
pub fn parse_degrees(text: &str) -> Option<f64> {
    let t = text.trim().replace(',', ".");
    let (sign, number) = match t.chars().next()? {
        'N' | 'n' | 'E' | 'e' => (1.0, &t[1..]),
        'S' | 's' | 'W' | 'w' => (-1.0, &t[1..]),
        _ => (1.0, t.as_str()),
    };
    // "NaN" and "inf" are numbers to the parser, but no degrees.
    number.trim().parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| v * sign)
}

fn on_earth(lat: f64, lon: f64) -> bool {
    (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)
}

fn format_degrees(value: f64, positive: char, negative: char) -> String {
    let rounded = (value.abs() * 100000.0).round() / 100000.0;
    format!("{}{}", if value < 0.0 { negative } else { positive }, rounded)
}

pub fn format_lat(lat: f64) -> String {
    format_degrees(lat, 'N', 'S')
}

pub fn format_lon(lon: f64) -> String {
    format_degrees(lon, 'E', 'W')
}

fn collect(node: &Node, record: &str, event: &str, out: &mut BTreeMap<String, Place>) {
    for child in &node.children {
        let event_tag = if node.level == 0 { child.tag.as_str() } else { event };
        if child.tag == "PLAC" && !child.value.trim().is_empty() {
            let full = child.text().trim().to_string();
            let place = out.entry(full.clone()).or_insert_with(|| Place { path: split_place(&full), full, uses: Vec::new(), own_coords: None });
            place.uses.push((record.to_string(), event_tag.to_string()));
            if let Some(map) = child.child("MAP") {
                if let (Some(lat), Some(lon)) = (parse_degrees(&map.child_text("LATI")), parse_degrees(&map.child_text("LONG"))) {
                    if on_earth(lat, lon) {
                        place.own_coords = Some((lat, lon));
                    }
                }
            }
        }
        collect(child, record, event_tag, out);
    }
}

/// All places of a tree, sorted by their hierarchy.
pub fn places(tree: &Tree) -> Vec<Place> {
    let mut map = BTreeMap::new();
    for record in &tree.records {
        if !record.node.xref.is_empty() && record.node.tag != "HEAD" {
            collect(&record.node, &record.node.xref, "", &mut map);
        }
    }
    let mut list: Vec<Place> = map.into_values().collect();
    list.sort_by_cached_key(|p| p.path.iter().map(|s| fold(s)).collect::<Vec<_>>());
    list
}

/// The table of locations, ready for lookups.
#[derive(Default)]
pub struct Locations {
    by_path: HashMap<String, (i64, Option<(f64, f64)>)>,
}

fn key(path: &[String]) -> String {
    path.iter().map(|p| fold(p)).collect::<Vec<_>>().join("\u{1f}")
}

impl Locations {
    pub fn new(rows: &[Location]) -> Locations {
        let by_id: HashMap<i64, &Location> = rows.iter().map(|l| (l.id, l)).collect();
        let mut by_path = HashMap::new();
        for row in rows {
            let mut path = vec![row.name.clone()];
            let mut parent = row.parent;
            let mut guard = 0;
            while let Some(p) = parent.and_then(|id| by_id.get(&id)) {
                path.push(p.name.clone());
                parent = p.parent;
                guard += 1;
                if guard > 50 {
                    break;
                }
            }
            path.reverse();
            let coords = match (row.lat, row.lon) {
                (Some(lat), Some(lon)) => Some((lat, lon)),
                _ => None,
            };
            by_path.insert(key(&path), (row.id, coords));
        }
        Locations { by_path }
    }

    pub fn len(&self) -> usize {
        self.by_path.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_path.is_empty()
    }

    /// Coordinates of exactly this place.
    pub fn exact(&self, path: &[String]) -> Option<(f64, f64)> {
        self.by_path.get(&key(path)).and_then(|(_, c)| *c)
    }

    /// Whether the table knows places below this one.
    pub fn has_children(&self, path: &[String]) -> bool {
        let prefix = key(path) + "\u{1f}";
        self.by_path.keys().any(|k| k.starts_with(&prefix))
    }

    pub fn id(&self, path: &[String]) -> Option<i64> {
        self.by_path.get(&key(path)).map(|(id, _)| *id)
    }

    /// Coordinates of the place or of the nearest larger place that has some.
    /// The flag says whether they belong to the place itself.
    pub fn lookup(&self, path: &[String]) -> Option<((f64, f64), bool)> {
        for len in (1..=path.len()).rev() {
            if let Some(coords) = self.exact(&path[..len]) {
                return Some((coords, len == path.len()));
            }
        }
        None
    }
}

/// Coordinates of a place: from the GEDCOM data first, then from the table.
pub fn coords_of(place: &Place, locations: &Locations) -> Option<((f64, f64), bool)> {
    place.own_coords.map(|c| (c, true)).or_else(|| locations.lookup(&place.path))
}

/// Writes the coordinates of the table into the records of an exported file, as GEDCOM has
/// them: `PLAC` / `MAP` / `LATI` and `LONG`. Only coordinates of exactly this place are
/// written, and a place that has a `MAP` keeps it.
pub struct MapWriter<'a> {
    locations: &'a Locations,
    eol: Eol,
    /// Coordinates by the place as written.
    known: HashMap<String, Option<(f64, f64)>>,
    /// How many places got coordinates.
    pub written: usize,
}

impl<'a> MapWriter<'a> {
    pub fn new(locations: &'a Locations, eol: Eol) -> MapWriter<'a> {
        MapWriter { locations, eol, known: HashMap::new(), written: 0 }
    }

    /// The text of a record with coordinates; every other line stays as it is.
    pub fn record(&mut self, text: String) -> String {
        if self.locations.is_empty() || !text.as_bytes().windows(4).any(|w| w.eq_ignore_ascii_case(b"PLAC")) {
            return text;
        }
        let mut node = parse_record(&text);
        if !matches!(node.tag.as_str(), "INDI" | "FAM") {
            return text;
        }
        let before = self.written;
        self.below(&mut node);
        if self.written == before { text } else { write_record(&node) }
    }

    fn below(&mut self, node: &mut Node) {
        // The places of LDS ordinances and of citations have no coordinates in GEDCOM.
        if matches!(node.tag.as_str(), "BAPL" | "CONL" | "ENDL" | "INIL" | "SLGC" | "SLGS" | "SOUR") {
            return;
        }
        for child in &mut node.children {
            if child.tag == "PLAC" {
                self.place(child);
            } else {
                self.below(child);
            }
        }
    }

    fn place(&mut self, place: &mut Node) {
        if place.child("MAP").is_some() {
            return;
        }
        let locations = self.locations;
        let coords = *self.known.entry(place.text()).or_insert_with_key(|name| {
            let path = split_place(name);
            if path.is_empty() { None } else { locations.exact(&path).filter(|c| on_earth(c.0, c.1)) }
        });
        let Some((lat, lon)) = coords else { return };
        let eol = if place.eol == Eol::None { self.eol } else { place.eol };
        place.fix_eol(eol);
        // Before the notes, as in the standard, but never between the parts of a wrapped line.
        let wrapped = place.children.iter().rposition(|c| matches!(c.tag.as_str(), "CONC" | "CONT")).map_or(0, |i| i + 1);
        let at = place.children.iter().position(|c| c.is_junk() || matches!(c.tag.as_str(), "NOTE" | "SNOTE")).unwrap_or(place.children.len()).max(wrapped);
        let map = place.add("MAP", "", eol);
        map.add("LATI", &format_lat(lat), eol);
        map.add("LONG", &format_lon(lon), eol);
        if let Some(map) = place.children.pop() {
            place.children.insert(at, map);
        }
        self.written += 1;
    }
}

fn csv_fields(line: &str, separator: char) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            c if c == separator && !quoted => fields.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    fields.push(field);
    fields
}

/// Reads a table of places with coordinates. Two forms are understood:
///
/// * the export of the geographic data of webtrees: `Level;Place0;Place1;…;Longitude;Latitude`
///   with the place from the largest part down, one part per column;
/// * a simple table with a column for the place as it is written in the tree ("Linz,
///   Oberösterreich, Österreich") and one each for latitude and longitude, named in German
///   or English (`Ort;Breite;Länge`, `place,lat,lon`, …).
///
/// Fields are separated by semicolons, tabs or commas (whatever the header line uses);
/// degrees may be written as `N48.30639`, `48.30639` or `48,30639`. Returns the places from
/// the largest part down with latitude and longitude; lines without valid coordinates are
/// left out.
pub fn parse_csv(text: &str) -> Result<Vec<(Vec<String>, f64, f64)>, String> {
    let text = text.trim_start_matches('\u{FEFF}');
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let first = lines.next().ok_or(t!("Die Datei ist leer."))?;
    let separator = [';', '\t', ','].into_iter().max_by_key(|s| csv_fields(first, *s).len()).unwrap_or(';');
    let header: Vec<String> = csv_fields(first, separator).iter().map(|h| fold(h.trim())).collect();
    let column = |names: &[&str]| header.iter().position(|h| names.contains(&h.as_str()));
    let (Some(lon_col), Some(lat_col)) = (column(&["longitude", "lon", "lng", "long", "lange", "laenge"]), column(&["latitude", "lat", "breite"])) else {
        return Err(t!("Die Kopfzeile muss Spalten für Breite und Länge enthalten: „Latitude“ und „Longitude“ (CSV-Export von webtrees) oder „Breite“ und „Länge“.").into());
    };
    // webtrees: one column per level. Otherwise: one column with the whole place.
    let levels: Vec<usize> = header.iter().enumerate().filter(|(_, h)| h.starts_with("place") && h[5..].chars().all(|c| c.is_ascii_digit()) && h.len() > 5).map(|(i, _)| i).collect();
    let whole = column(&["ort", "place", "ortsname", "name", "plac"]);
    if levels.is_empty() && whole.is_none() {
        return Err(t!("Die Spalte mit dem Ort fehlt: „Place0“, „Place1“ … (webtrees) oder „Ort“.").into());
    }
    let mut out = Vec::new();
    for line in lines {
        let fields = csv_fields(line, separator);
        // A comma between the degrees of a table separated by commas: "48,3" cannot be told
        // from two fields, so such a line has too many fields and is left out below.
        if fields.len() <= lon_col.max(lat_col) || (separator == ',' && fields.len() > header.len()) {
            continue;
        }
        let path: Vec<String> = if levels.is_empty() {
            split_place(fields.get(whole.unwrap_or(0)).map(String::as_str).unwrap_or(""))
        } else {
            levels.iter().filter_map(|i| fields.get(*i)).map(|f| f.trim().to_string()).take_while(|f| !f.is_empty()).collect()
        };
        let (Some(lon), Some(lat)) = (parse_degrees(&fields[lon_col]), parse_degrees(&fields[lat_col])) else { continue };
        if path.is_empty() || !on_earth(lat, lon) {
            continue;
        }
        out.push((path, lat, lon));
    }
    Ok(out)
}

/// Writes the table of locations in the CSV format of webtrees.
pub fn to_csv(rows: &[Location]) -> String {
    let by_id: HashMap<i64, &Location> = rows.iter().map(|l| (l.id, l)).collect();
    let mut entries: Vec<(Vec<String>, f64, f64)> = Vec::new();
    for row in rows {
        let (Some(lat), Some(lon)) = (row.lat, row.lon) else { continue };
        let mut path = vec![row.name.clone()];
        let mut parent = row.parent;
        while let Some(p) = parent.and_then(|id| by_id.get(&id)) {
            path.push(p.name.clone());
            parent = p.parent;
            if path.len() > 50 {
                break;
            }
        }
        path.reverse();
        entries.push((path, lat, lon));
    }
    entries.sort_by_cached_key(|e| e.0.iter().map(|s| fold(s)).collect::<Vec<_>>());
    let levels = entries.iter().map(|e| e.0.len()).max().unwrap_or(1);
    let quote = |s: &str| {
        // The table is read line by line, so a name has to stay in one.
        let s = s.split(['\n', '\r']).map(str::trim).collect::<Vec<_>>().join(" ");
        if s.contains(';') || s.contains('"') { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
    };
    let mut out = String::from("Level");
    for i in 0..levels {
        out.push_str(&format!(";Place{i}"));
    }
    out.push_str(";Longitude;Latitude;Zoom;Icon\n");
    for (path, lat, lon) in entries {
        out.push_str(&(path.len() - 1).to_string());
        for i in 0..levels {
            out.push(';');
            out.push_str(&path.get(i).map(|s| quote(s)).unwrap_or_default());
        }
        out.push_str(&format!(";{};{};;\n", format_lon(lon), format_lat(lat)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    #[test]
    fn degrees() {
        assert_eq!(parse_degrees("N48.30639"), Some(48.30639));
        assert_eq!(parse_degrees("W12,5"), Some(-12.5));
        assert_eq!(parse_degrees("-3.25"), Some(-3.25));
        assert_eq!(parse_degrees("x"), None);
        assert_eq!(format_lat(-12.5), "S12.5");
        assert_eq!(format_lon(14.286111), "E14.28611");
    }

    #[test]
    fn csv_roundtrip_through_the_database() {
        let csv = include_str!("../assets/beispiel-orte.csv");
        let rows = parse_csv(csv).unwrap();
        assert_eq!(rows.len(), 21);
        assert_eq!(rows[3], (vec!["Österreich".to_string(), "Oberösterreich".to_string(), "Linz".to_string()], 48.30639, 14.28611));
        let store = Store::open_in_memory().unwrap();
        for (path, lat, lon) in &rows {
            store.set_location(path, Some((*lat, *lon))).unwrap();
        }
        let locations = Locations::new(&store.locations().unwrap());
        assert_eq!(locations.len(), 21);
        assert_eq!(locations.exact(&split_place("Linz, Oberösterreich, Österreich")), Some((48.30639, 14.28611)));
        // An unknown village falls back to its region.
        assert_eq!(locations.lookup(&split_place("Kleinmünchen, Oberösterreich, Österreich")), Some(((48.2, 14.0), false)));
        assert_eq!(locations.lookup(&split_place("Atlantis")), None);
        let again = parse_csv(&to_csv(&store.locations().unwrap())).unwrap();
        let mut sorted = rows.clone();
        sorted.sort_by_cached_key(|e| e.0.iter().map(|s| fold(s)).collect::<Vec<_>>());
        assert_eq!(again, sorted);
        assert!(parse_csv("a;b\n1;2\n").is_err());
    }

    #[test]
    fn simple_tables_of_places_are_read_too() {
        let linz = (vec!["Österreich".to_string(), "Oberösterreich".to_string(), "Linz".to_string()], 48.30639, 14.28611);
        let wien = (vec!["Österreich".to_string(), "Wien".to_string()], 48.2082, 16.3738);
        // German names, semicolons, decimal commas, a column that does not matter.
        assert_eq!(parse_csv("\u{FEFF}Ort;Breite;Länge;Bemerkung\r\nLinz, Oberösterreich, Österreich;48,30639;14,28611;Hauptplatz\r\nWien, Österreich;N48.2082;E16.3738;\r\n").unwrap(), [linz.clone(), wien.clone()]);
        // English names, commas, the place in quotes, the columns in another order.
        assert_eq!(parse_csv("lon,lat,place\n14.28611,48.30639,\"Linz, Oberösterreich, Österreich\"\n16.3738,48.2082,\"Wien, Österreich\"\n").unwrap(), [linz.clone(), wien.clone()]);
        // Tabs; lines without usable coordinates are left out.
        assert_eq!(parse_csv("Name\tLatitude\tLongitude\nWien, Österreich\t48.2082\t16.3738\nNirgends\t\t\nZu weit\t95\t10\n").unwrap(), [wien]);
        assert!(parse_csv("Breite;Länge\n1;2\n").unwrap_err().contains("Ort"));
        assert!(parse_csv("Ort;x\nWien;2\n").unwrap_err().contains("Breite"));
    }

    #[test]
    fn places_of_the_demo_tree() {
        let store = Store::open_in_memory().unwrap();
        let id = store.import("d", "D", include_bytes!("../assets/beispiel.ged"), "").unwrap().tree_id;
        let tree = store.load(id).unwrap();
        let list = places(&tree);
        let linz = list.iter().find(|p| p.full == "Linz, Oberösterreich, Österreich").unwrap();
        assert_eq!(linz.path, vec!["Österreich", "Oberösterreich", "Linz"]);
        assert!(linz.uses.iter().any(|(x, tag)| x == "I1" && tag == "BIRT"));
        assert!(linz.uses.iter().any(|(x, tag)| x == "F1" && tag == "MARR"));
        assert!(list.windows(2).all(|w| w[0].path.iter().map(|s| fold(s)).collect::<Vec<_>>() <= w[1].path.iter().map(|s| fold(s)).collect::<Vec<_>>()));
    }
}
