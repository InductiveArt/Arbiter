use serde::Deserialize;
use serde::Serialize;

use crate::domain::unit_check::UnitCheck;

// Every check planned, in the order planned, and a note for each unit where
// one could not be: a marker only listing members, an ecosystem with no tool,
// or a check a language cannot plan yet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlannedChecks {
    pub checks: Vec<UnitCheck>,
    pub notes: Vec<String>,
}
