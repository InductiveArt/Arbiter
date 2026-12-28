use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

// A unit's input cone: the unit by its path from the listed folder, each
// file it holds by its path and the digest of its content, the units it
// stands on, however far, and one digest of what it holds and what each of
// those holds: every file its tools may read. Two cones of a unit with one
// digest hold the same files, and two with another tell which file moved.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UnitCone {
    pub unit: PathBuf,
    pub digest: String,
    #[serde(default)]
    pub holds: BTreeMap<PathBuf, String>,
    #[serde(default)]
    pub stands_on: Vec<PathBuf>,
}
