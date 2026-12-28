use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

// A path a unit is said to read where no import shows it: the unit, the path
// told from the repository, a file or the folder above every file meant, and
// the line of the units record saying so.
#[derive(Clone, Serialize, Deserialize)]
pub struct StatedRead {
    pub unit: usize,
    pub path: PathBuf,
    pub line: usize,
}

// The path an entry writes, told from the repository: from the unit's folder,
// or from the repository where `//` leads it.
pub fn stated_path(unit: &Path, written: &str) -> PathBuf {
    match written.strip_prefix("//") {
        Some(whole) => whole.split('/').filter(|name| !name.is_empty()).collect(),
        None => unit.join(written.trim_end_matches('/')),
    }
}
