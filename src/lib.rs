//! TreeCraft – local genealogy with lossless GEDCOM import and export.

pub mod api;
pub mod chart;
pub mod checks;
pub mod cli;
pub mod connect;
pub mod date;
pub mod edit;
pub mod encoding;
mod encoding_tables;
pub mod fonts;
pub mod gedcom;
pub mod geocode;
pub mod geomap;
pub mod i18n;
pub mod kupferstich;
pub mod lebenswelt;
pub mod mcp;
pub mod model;
pub mod oldmap;
pub mod paper;
pub mod places;
pub mod platform;
pub mod printing;
pub mod relation;
pub mod render;
pub mod stats;
pub mod store;
pub mod tags;
#[cfg(test)]
mod testdata;
pub mod ui;
pub mod update;
