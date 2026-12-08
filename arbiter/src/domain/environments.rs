use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

use crate::domain::check_outcome::CheckOutcome;

// Every environment the repository's locks prepared before it was judged.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Environments {
    pub prepared: Vec<Prepared>,
}

// One environment as a lock prepared it: the language, the folder holding the
// lock, each unit it serves, the variables a program run in it is handed, and
// how its preparation ended, told like any check.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prepared {
    pub language: String,
    pub folder: PathBuf,
    pub units: Vec<PathBuf>,
    pub variables: BTreeMap<String, String>,
    pub outcome: CheckOutcome,
}

impl Environments {
    // The environment serving the unit in the language, when a lock prepared one.
    pub fn serving(&self, language: &str, unit: &Path) -> Option<&Prepared> {
        self.prepared.iter().find(|prepared| {
            prepared.language == language && prepared.units.iter().any(|served| served == unit)
        })
    }
}
