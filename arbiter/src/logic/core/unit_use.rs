use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

// One unit using another, and the first place that says so: the line of a
// file reaching a definition of the other unit, or the line of the units
// record saying the unit runs it.
#[derive(Clone, Serialize, Deserialize)]
pub struct UnitUse {
    pub user: usize,
    pub owner: usize,
    pub file: PathBuf,
    pub line: usize,
}
