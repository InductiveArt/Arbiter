use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

use crate::domain::unit::shown;

// A check the plan leaves out of a unit on the user's word: the run of its
// tests, and what that word says they need.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UnrunCheck {
    pub check: String,
    pub unit: PathBuf,
    pub needs: String,
}

impl UnrunCheck {
    // The check by the name its program would have run under.
    pub fn named(&self) -> String {
        format!("{} in {}", self.check, shown(&self.unit))
    }
}
