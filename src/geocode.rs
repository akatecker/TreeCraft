//! Finding the coordinates of places on the internet.
//!
//! The names of places – nothing else of the tree – are sent to a geocoding service that
//! speaks the search interface of Nominatim, by default the public server of OpenStreetMap.
//! Its usage policy (`POLICY_URL`) is kept: one request after the other with at least a
//! second between them, a program name in every request, every answer kept so that no
//! question is asked twice, no search while typing, and the source named where the results
//! are shown. What comes back are proposals; nothing is taken over unseen.

use crate::i18n::{t, mark, tf};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use crate::model::fold;

/// The public Nominatim server of the OpenStreetMap Foundation.
pub const DEFAULT_SERVER: &str = "https://nominatim.openstreetmap.org";
pub const POLICY_URL: &str = "https://operations.osmfoundation.org/policies/nominatim/";
pub const ATTRIBUTION: &str = mark!("Daten © OpenStreetMap-Mitwirkende, ODbL 1.0 – osm.org/copyright");
/// The policy allows one request per second at most.
pub const MIN_INTERVAL: Duration = Duration::from_millis(1100);
/// How many places are proposed for one name.
pub const HITS: usize = 5;
/// Longest name that is asked for.
const MAX_QUERY: usize = 250;
/// After so many failed requests in a row the search gives up (no network, service down).
const MAX_FAILURES: usize = 3;

/// One place the service found.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub lat: f64,
    pub lon: f64,
    /// The full name with everything above it ("Linz, Oberösterreich, Österreich").
    pub name: String,
    /// What it is, in German where known ("Stadt", "Dorf").
    pub kind: String,
}

/// A part of a place name without an addition in brackets: "Brünn (Brno)" becomes "Brünn".
fn plain(part: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in part.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.is_empty() { part.trim().to_string() } else { out }
}

/// What is asked for a place written as in GEDCOM ("Linz, Oberösterreich, Österreich"),
/// one question after the other until one has an answer: the place as written, then its
/// first and last part only (old names of regions are often unknown), then the first alone.
pub fn queries(place: &str) -> Vec<String> {
    let parts: Vec<String> = place.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
    let Some(first) = parts.first() else { return Vec::new() };
    let mut out = vec![parts.join(", ")];
    let first = plain(first);
    if parts.len() > 1 {
        out.push(format!("{first}, {}", plain(&parts[parts.len() - 1])));
    }
    out.push(first);
    let mut seen = Vec::new();
    // Longer than any address: a text that got into the place field. Nobody should be asked.
    out.retain(|q| {
        let new = !seen.contains(q) && q.chars().count() <= MAX_QUERY;
        seen.push(q.clone());
        new
    });
    out
}

fn encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The address of a search. Only the name of the place goes into it.
pub fn url(server: &str, query: &str) -> String {
    format!("{}/search?format=jsonv2&limit={HITS}&accept-language=de&q={}", server.trim().trim_end_matches('/'), encode(query))
}

fn kind(value: &str) -> String {
    match value {
        "city" | "town" => t!("Stadt"),
        "village" => t!("Dorf"),
        "hamlet" | "isolated_dwelling" => t!("Weiler"),
        "municipality" => t!("Gemeinde"),
        "suburb" | "quarter" | "neighbourhood" | "city_district" | "borough" => t!("Stadtteil"),
        "county" | "district" => t!("Bezirk"),
        "state" | "province" | "region" => t!("Land##Region, Provinz"),
        "country" => t!("Staat"),
        "road" | "residential" => t!("Straße"),
        "house" | "building" => t!("Gebäude"),
        "peak" => t!("Berg"),
        "river" | "stream" => t!("Fluss"),
        other => return other.replace('_', " "),
    }
    .to_string()
}

/// Reads the answer of the service (the `jsonv2` format of Nominatim).
pub fn parse(json: &str) -> Result<Vec<Hit>, String> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(|_| t!("Die Antwort des Suchdienstes ist nicht lesbar.").to_string())?;
    let list = value.as_array().ok_or(t!("Die Antwort des Suchdienstes ist nicht lesbar."))?;
    let number = |v: &serde_json::Value| v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()));
    let mut hits = Vec::new();
    for entry in list {
        let (Some(lat), Some(lon)) = (entry.get("lat").and_then(number), entry.get("lon").and_then(number)) else { continue };
        if !lat.is_finite() || !lon.is_finite() || lat.abs() > 90.0 || lon.abs() > 180.0 {
            continue;
        }
        let text = |key: &str| entry.get(key).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        let name = if text("display_name").is_empty() { text("name") } else { text("display_name") };
        if name.is_empty() {
            continue;
        }
        let what = if text("addresstype").is_empty() { text("type") } else { text("addresstype") };
        hits.push(Hit { lat, lon, name: name.chars().take(200).collect(), kind: kind(&what) });
        if hits.len() == HITS {
            break;
        }
    }
    Ok(hits)
}

/// Whether a hit can be taken without a second look: it carries the name of the place and
/// every further part of it ("Linz" in "Oberösterreich" in "Österreich").
pub fn plausible(place: &str, hit: &Hit) -> bool {
    let name = fold(&hit.name);
    let mut parts = place.split(',').map(|p| fold(&plain(p))).filter(|p| !p.is_empty()).peekable();
    parts.peek().is_some() && parts.all(|p| name.contains(&p))
}

/// Requests to one service, one after the other and never faster than allowed.
pub struct Client {
    agent: ureq::Agent,
    server: String,
    interval: Duration,
    last: Option<Instant>,
}

impl Client {
    pub fn new(server: &str) -> Client {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .user_agent(concat!("TreeCraft/", env!("CARGO_PKG_VERSION"), " (desktop genealogy program)"))
            .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).build())
            .build();
        let server = server.trim().trim_end_matches('/').to_string();
        // A service on this computer (tests, an own Nominatim) needs no pause.
        let local = ["http://127.0.0.1", "http://localhost", "http://[::1]"].iter().any(|l| server.starts_with(l));
        Client { agent: config.into(), server, interval: if local { Duration::ZERO } else { MIN_INTERVAL }, last: None }
    }

    /// The answer of the service to one question, as it came.
    pub fn fetch(&mut self, query: &str) -> Result<String, String> {
        if let Some(last) = self.last {
            let passed = last.elapsed();
            if passed < self.interval {
                std::thread::sleep(self.interval - passed);
            }
        }
        self.last = Some(Instant::now());
        let problem = |e: String| tf!("Der Suchdienst ist nicht erreichbar ({e}).");
        let mut response = self.agent.get(url(&self.server, query)).call().map_err(|e| problem(e.to_string()))?;
        response.body_mut().with_config().limit(1024 * 1024).read_to_string().map_err(|e| problem(e.to_string()))
    }
}

/// What a search reports while it runs.
#[derive(Debug)]
pub enum Event {
    /// An answer that came over the network, to be kept.
    Answer { query: String, json: String },
    /// A place is done. `certain` is false when only a shortened question had an answer.
    Place { place: String, hits: Vec<Hit>, certain: bool, error: Option<String> },
    /// The search has ended (all done, stopped or given up).
    End,
}

/// Searches the places one after the other. `kept` are answers from earlier searches by
/// their question; they are not asked again. Stops when `stop` is set.
pub fn search(server: &str, places: &[String], kept: &HashMap<String, String>, stop: &Arc<AtomicBool>, tx: &Sender<Event>, wake: &dyn Fn()) {
    let mut client = Client::new(server);
    let mut failures = 0;
    'places: for place in places {
        let mut found = (Vec::new(), true, None);
        for (i, query) in queries(place).into_iter().enumerate() {
            if stop.load(Ordering::Relaxed) {
                break 'places;
            }
            let json = match kept.get(&query) {
                Some(json) => json.clone(),
                None => match client.fetch(&query) {
                    Ok(json) => {
                        failures = 0;
                        json
                    }
                    Err(e) => {
                        failures += 1;
                        found.2 = Some(e);
                        break;
                    }
                },
            };
            match parse(&json) {
                Ok(hits) => {
                    if !kept.contains_key(&query) {
                        let _ = tx.send(Event::Answer { query, json });
                    }
                    if !hits.is_empty() {
                        found = (hits, i == 0, None);
                        break;
                    }
                }
                Err(e) => {
                    found.2 = Some(e);
                    break;
                }
            }
        }
        let (hits, certain, error) = found;
        let _ = tx.send(Event::Place { place: place.clone(), hits, certain, error });
        wake();
        if failures >= MAX_FAILURES {
            break;
        }
    }
    let _ = tx.send(Event::End);
    wake();
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = r#"[{"place_id":1,"licence":"Data © OpenStreetMap contributors, ODbL 1.0. http://osm.org/copyright","lat":"48.3059078","lon":"14.286198","category":"boundary","type":"administrative","place_rank":12,"importance":0.69,"addresstype":"city","name":"Linz","display_name":"Linz, Oberösterreich, Österreich","boundingbox":["48.2","48.4","14.2","14.4"]},
        {"lat":50.5,"lon":7.28,"type":"town","name":"Linz am Rhein","display_name":"Linz am Rhein, Landkreis Neuwied, Rheinland-Pfalz, Deutschland"},
        {"lat":"x","lon":"1","display_name":"kaputt"}]"#;

    #[test]
    fn a_place_is_asked_as_written_then_shorter() {
        assert_eq!(queries("Linz, Oberösterreich, Österreich"), ["Linz, Oberösterreich, Österreich", "Linz, Österreich", "Linz"]);
        assert_eq!(queries(" Brünn (Brno) , Mähren,, Österreich-Ungarn"), ["Brünn (Brno), Mähren, Österreich-Ungarn", "Brünn, Österreich-Ungarn", "Brünn"]);
        assert_eq!(queries("Wien, Österreich"), ["Wien, Österreich", "Wien"]);
        assert_eq!(queries("Wien"), ["Wien"]);
        assert!(queries(" , ").is_empty());
        assert!(queries(&"Lange Geschichte ".repeat(100)).is_empty());
        assert_eq!(queries("((, ))"), ["((, ))", "(("]);
    }

    #[test]
    fn the_address_carries_only_the_place() {
        assert_eq!(
            url("https://nominatim.openstreetmap.org/", "Győr, Ungarn & mehr"),
            "https://nominatim.openstreetmap.org/search?format=jsonv2&limit=5&accept-language=de&q=Gy%C5%91r%2C%20Ungarn%20%26%20mehr"
        );
    }

    #[test]
    fn answers_are_read_and_weighed() {
        let hits = parse(ANSWER).unwrap();
        assert_eq!(hits.len(), 2, "the broken entry is left out");
        assert_eq!(hits[0], Hit { lat: 48.3059078, lon: 14.286198, name: "Linz, Oberösterreich, Österreich".into(), kind: "Stadt".into() });
        assert_eq!(hits[1].kind, "Stadt");
        assert!(plausible("Linz, Oberösterreich, Österreich", &hits[0]));
        assert!(plausible("Linz (Donau), Österreich", &hits[0]));
        assert!(!plausible("Linz, Oberösterreich, Österreich", &hits[1]));
        assert!(!plausible("", &hits[0]));
        assert_eq!(parse("[]").unwrap(), []);
        assert!(parse("<html>").is_err() && parse("{}").is_err());
    }

    #[test]
    fn kept_answers_are_not_asked_again() {
        // No service at this address: every request that is made fails.
        let kept = HashMap::from([("Linz, Oberösterreich, Österreich".to_string(), ANSWER.to_string()), ("Atlantis".to_string(), "[]".to_string())]);
        let (tx, rx) = std::sync::mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        search("http://127.0.0.1:9", &["Linz, Oberösterreich, Österreich".into(), "Atlantis".into(), "Graz".into()], &kept, &stop, &tx, &|| {});
        let events: Vec<Event> = rx.try_iter().collect();
        assert_eq!(events.len(), 4, "{events:?}");
        assert!(matches!(&events[0], Event::Place { place, hits, certain: true, error: None } if place.starts_with("Linz") && hits.len() == 2));
        assert!(matches!(&events[1], Event::Place { place, hits, error: None, .. } if place == "Atlantis" && hits.is_empty()));
        assert!(matches!(&events[2], Event::Place { place, hits, error: Some(_), .. } if place == "Graz" && hits.is_empty()));
        assert!(matches!(events[3], Event::End));
        // A search that was stopped asks nothing.
        stop.store(true, Ordering::Relaxed);
        search("http://127.0.0.1:9", &["Graz".into()], &kept, &stop, &tx, &|| {});
        assert!(matches!(rx.try_iter().collect::<Vec<_>>().as_slice(), [Event::End]));
    }

    /// One question to the public service (not run with the other tests: it needs the
    /// internet, and the service asks to be spared). `cargo test --lib public_service -- --ignored`
    #[test]
    #[ignore]
    fn the_public_service_answers() {
        let place = "Steyr, Oberösterreich, Österreich";
        let json = Client::new(DEFAULT_SERVER).fetch(&queries(place)[0]).unwrap();
        let hits = parse(&json).unwrap();
        let hit = hits.first().expect("Steyr is known");
        assert!(plausible(place, hit), "{hit:?}");
        assert!((hit.lat - 48.04).abs() < 0.1 && (hit.lon - 14.42).abs() < 0.1, "{hit:?}");
        println!("{hits:?}");
    }
}
