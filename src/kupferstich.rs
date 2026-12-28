//! The engraved family tree ("Kupferstich-Stammbaum"): a decorated tree in the style of a
//! copperplate engraving, as a drawing for a large sheet of paper.
//!
//! Ported from the webtrees module "kupferstich" of the same author (GPL-3.0-or-later).

use crate::model::Tree;

/// What the tree shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Kind {
    /// The person at the trunk, the ancestors in the crown.
    #[default]
    Ancestors,
    /// The person (with partners) at the trunk, the descendants in the branches.
    Descendants,
}

#[derive(Clone, Debug, Default)]
pub struct Options {
    pub kind: Kind,
}

/// The drawing as SVG; its `width` and `height` are the paper size in mm.
pub fn svg(_tree: &Tree, _root: &str, _options: &Options) -> Result<String, String> {
    Err("Der Kupferstich-Stammbaum ist noch nicht gebaut.".into())
}
