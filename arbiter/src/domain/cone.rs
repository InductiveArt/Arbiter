use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

// A cone: every file a result stands on. Each file it holds itself, by its
// path from the listed folder and the digest of its content, each unit it
// stands on, whose own files join them, and one digest of it all. Two cones
// with one digest hold the same files, and two with another tell which file
// moved.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Cone {
    pub digest: String,
    #[serde(default)]
    pub holds: BTreeMap<PathBuf, String>,
    #[serde(default)]
    pub stands_on: Vec<PathBuf>,
}
