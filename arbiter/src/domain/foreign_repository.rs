use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

// A folder below the listed one holding a repository of its own, gated from
// its own root: its path, and one digest over the files under it. Nothing
// in it is judged here; the unit holding the folder reads it as data.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ForeignRepository {
    pub path: PathBuf,
    pub digest: String,
}
