use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

use crate::domain::cone::Cone;

// A unit's input cone: the unit by its path from the listed folder, and the
// cone of every file its tools may read: the files it holds, and the units
// it stands on, however far.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UnitCone {
    pub unit: PathBuf,
    #[serde(flatten)]
    pub cone: Cone,
}
