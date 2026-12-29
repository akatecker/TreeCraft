//! The geographic data of the old map, compiled into the program.
//!
//! Rivers, lakes and coasts come from Natural Earth 1:10m (public domain,
//! naturalearthdata.com), prepared for the webtrees module "oldmap" and taken over unchanged
//! (`assets/oldmap/water.txt`). Mountains, forests, names of lands and the towns for
//! orientation are maintained by hand in the module (GPL-3.0-or-later) and stand in
//! `geo_curated.rs`.

use std::sync::OnceLock;

pub(super) use super::geo_curated::{CITIES, FORESTS, MOUNTAINS, REGIONS};

/// The name of a town in the language of the map. There are two called Eger: Cheb in Bohemia
/// and the one in Hungary.
pub(super) fn city_name(name: &'static str, lat: f64) -> &'static str {
    crate::i18n::map_name(if name == "Eger" && lat < 49.0 { "Eger##Ungarn" } else { name })
}

/// West, south, east, north in degrees * 10000.
pub(super) type Bbox = [i32; 4];

pub(super) struct River {
    pub name: &'static str,
    /// 1 = great stream, 2 = river, 3 = small river.
    pub class: u8,
    pub bbox: Bbox,
    pub points: &'static str,
}

pub(super) struct Lake {
    pub name: &'static str,
    pub bbox: Bbox,
    pub points: &'static str,
}

/// A closed coast line; the land is inside.
pub(super) struct Land {
    pub bbox: Bbox,
    pub points: &'static str,
}

#[derive(Default)]
pub(super) struct Water {
    pub rivers: Vec<River>,
    pub lakes: Vec<Lake>,
    pub land: Vec<Land>,
}

fn bbox(text: &str) -> Option<Bbox> {
    let mut parts = text.split(',').map(|p| p.parse::<i32>());
    let b = [parts.next()?.ok()?, parts.next()?.ok()?, parts.next()?.ok()?, parts.next()?.ok()?];
    Some(b)
}

/// The table of rivers, lakes and coasts; the points stay packed until they are needed.
pub(super) fn water() -> &'static Water {
    static WATER: OnceLock<Water> = OnceLock::new();
    WATER.get_or_init(|| {
        let mut water = Water::default();
        for line in include_str!("../../assets/oldmap/water.txt").lines() {
            let fields: Vec<&'static str> = line.split('\t').collect();
            match fields.as_slice() {
                ["R", name, class, b, points] => {
                    if let (Ok(class), Some(bbox)) = (class.parse::<u8>(), bbox(b)) {
                        water.rivers.push(River { name, class, bbox, points });
                    }
                }
                ["L", name, b, points] => {
                    if let Some(bbox) = bbox(b) {
                        water.lakes.push(Lake { name, bbox, points });
                    }
                }
                ["C", b, points] => {
                    if let Some(bbox) = bbox(b) {
                        water.land.push(Land { bbox, points });
                    }
                }
                _ => {}
            }
        }
        water
    })
}

fn base64(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

/// The points of a line as (longitude, latitude) in degrees.
pub(super) fn decode(packed: &str) -> Vec<(f64, f64)> {
    let bytes = base64(packed);
    let value = |b: &[u8]| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64 / 1e4;
    bytes.chunks_exact(8).map(|c| (value(&c[..4]), value(&c[4..]))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_water_data_is_complete() {
        let water = water();
        // As many lines as the module's water.php has.
        assert_eq!((water.rivers.len(), water.lakes.len(), water.land.len()), (662, 357, 182));
        let mut points = 0;
        let mut check = |packed: &str, b: Bbox| {
            let pts = decode(packed);
            assert!(!pts.is_empty());
            points += pts.len();
            let r = |v: f64| (v * 1e4).round() as i32;
            let found = [
                pts.iter().map(|p| r(p.0)).min().unwrap(),
                pts.iter().map(|p| r(p.1)).min().unwrap(),
                pts.iter().map(|p| r(p.0)).max().unwrap(),
                pts.iter().map(|p| r(p.1)).max().unwrap(),
            ];
            assert_eq!(found, b);
        };
        for r in &water.rivers {
            assert!((1..=3).contains(&r.class));
            check(r.points, r.bbox);
        }
        for l in &water.lakes {
            check(l.points, l.bbox);
        }
        for l in &water.land {
            check(l.points, l.bbox);
        }
        assert_eq!(points, 49296);
        // The Danube is a great stream and passes Vienna.
        let danube: Vec<&River> = water.rivers.iter().filter(|r| r.name == "Donau").collect();
        assert!(!danube.is_empty() && danube.iter().all(|r| r.class == 1));
        assert!(danube.iter().flat_map(|r| decode(r.points)).any(|p| (p.0 - 16.4).abs() < 0.1 && (p.1 - 48.2).abs() < 0.1));
    }

    #[test]
    fn the_curated_data_is_complete() {
        assert_eq!((REGIONS.len(), MOUNTAINS.len(), FORESTS.len(), CITIES.len()), (42, 31, 24, 228));
        assert!(CITIES.iter().any(|c| *c == ("Wien", 16.372, 48.208, 1)));
        assert!(MOUNTAINS.iter().any(|m| m.0 == "ALPEN" && m.1.len() == 17 && m.3 == 3));
    }
}
