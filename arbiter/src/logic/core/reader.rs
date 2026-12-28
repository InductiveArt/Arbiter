use std::path::Path;

use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde::Serialize;

use crate::domain::finding::Finding;
use crate::logic::core::definition::Def;
use crate::logic::core::definition::Definition;
use crate::logic::core::edge::Edge;
use crate::logic::core::language::Language;
use crate::logic::core::place::Place;
use crate::logic::core::repository::Repo;
use crate::logic::core::standing::Standing;
use crate::logic::core::suppression::Suppression;
use crate::logic::core::violation::Violation;

// One file as its reader leaves it: the reading only its language
// understands, and beside it what every language hands the core alike, which
// no language carries or reports itself. Written out whole, so a file that
// has not changed is not read again.
#[derive(Serialize, Deserialize)]
pub struct Read<Reading> {
    pub reading: Reading,
    // What the file offers, when its standing lets it offer.
    pub definitions: Vec<Definition>,
    pub violations: Vec<Violation>,
    pub suppressions: Vec<Suppression>,
    // Each place the file reaches by path from where it stands.
    pub places: Vec<Place>,
}

impl<Reading> Read<Reading> {
    // A file that offers, breaks and quiets nothing: what a reader starts
    // from, stating only what it found.
    pub fn of(reading: Reading) -> Self {
        Read {
            reading,
            definitions: Vec::new(),
            violations: Vec::new(),
            suppressions: Vec::new(),
            places: Vec::new(),
        }
    }
}

// How a language reads one file into a reading of its own, and what it makes
// of its readings: the edges their uses resolve to, and the laws of its own
// they break.
pub trait Reader: Language {
    // Written out whole, so readings can travel to another process.
    type Reading: Serialize + DeserializeOwned;

    // One file read whole, as its standing has it read. A file the language
    // cannot read leaves nothing.
    fn read(&self, file: &Path, source: &str, standing: Standing) -> Option<Read<Self::Reading>>;

    // Each use the readings hold, resolved to the definitions it reaches.
    fn resolve(
        &self,
        readings: &[Self::Reading],
        mine: usize,
        defs: &[Def],
        root: &Path,
        repo: &Repo,
    ) -> Vec<Edge>;

    // What the readings show that breaks a law the language alone holds.
    fn laws(&self, readings: &[Self::Reading], root: &Path, repo: &Repo) -> Vec<Finding> {
        let _ = (readings, root, repo);
        Vec::new()
    }
}
