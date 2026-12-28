//! The old map ("OldMap"): the places of the ancestors of a person on a map drawn in the
//! style of the 17th and 18th century, as a drawing for a sheet of paper.
//!
//! Ported from the webtrees module "oldmap" of the same author (GPL-3.0-or-later).

use crate::model::Tree;
use crate::places::Locations;

#[derive(Clone, Debug, Default)]
pub struct Options {}

/// The drawing as SVG; its `width` and `height` are the paper size in mm.
pub fn svg(_tree: &Tree, _locations: &Locations, _root: &str, _options: &Options) -> Result<String, String> {
    Err("Die alte Landkarte ist noch nicht gebaut.".into())
}
