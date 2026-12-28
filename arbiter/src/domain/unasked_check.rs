use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

use crate::domain::unit::shown;

// A check a gate says nothing of: its result stands on no file at or under
// the path the gate was asked about, and no stored result answers for it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UnaskedCheck {
    pub check: String,
    pub unit: PathBuf,
    pub language: String,
}

impl UnaskedCheck {
    // The check by the name its program would have run under.
    pub fn named(&self) -> String {
        format!("{} in {}", self.check, shown(&self.unit))
    }
}
