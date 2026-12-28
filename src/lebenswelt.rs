//! "Lebenswelt": the family and the world as one person experiences them at a point in
//! time – the person in the middle, the relatives around, what happened in the family and
//! in the world during the last years, and a first-person account.
//!
//! Ported from the webtrees module "subjektiv" of the same author (GPL-3.0-or-later).

use crate::chart::Scene;
use crate::model::Tree;

/// The point in time: an age of the person or a calendar year.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum When {
    Age(u32),
    Year(i32),
}

#[derive(Clone, Debug)]
pub struct Options {
    pub when: When,
    /// How many years back the events reach.
    pub window: u32,
}

impl Default for Options {
    fn default() -> Self {
        Options { when: When::Age(10), window: 10 }
    }
}

/// Everything the view shows.
#[derive(Clone, Debug, Default)]
pub struct View {
    pub title: String,
    /// The circle diagram.
    pub scene: Scene,
}

pub fn build(_tree: &Tree, _root: &str, _options: &Options) -> Result<View, String> {
    Err("Die Lebenswelt ist noch nicht gebaut.".into())
}
