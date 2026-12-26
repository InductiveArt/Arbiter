use std::collections::HashSet;
use std::path::Path;

use serde::Deserialize;
use serde::Serialize;

use crate::domain::foreign_repository::ForeignRepository;
use crate::domain::unit::Unit;

// What finding the units leaves: every unit under the folder, and each folder
// below it holding a repository of its own, named and never judged.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FoundUnits {
    pub units: Vec<Unit>,
    pub foreign: Vec<ForeignRepository>,
}

impl FoundUnits {
    // Every file the units hold, by its path from the listed folder.
    pub fn listed(&self) -> HashSet<&Path> {
        let files = self.units.iter().flat_map(|unit| &unit.files);
        files.map(|file| file.path.as_path()).collect()
    }
}
