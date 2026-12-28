use serde::Deserialize;
use serde::Serialize;

use crate::domain::unit_check::UnitCheck;
use crate::domain::unrun_check::UnrunCheck;

// Every check planned, in the order planned, a note for each unit where one
// could not be: a marker only listing members, an ecosystem with no tool, or
// a check a language cannot plan yet; each check the user's word leaves
// unrun; and each check the gate was not asked for and no stored result
// answers for, which it says nothing of.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlannedChecks {
    pub checks: Vec<UnitCheck>,
    pub notes: Vec<String>,
    pub unrun: Vec<UnrunCheck>,
    #[serde(default)]
    pub unasked: Vec<UnitCheck>,
}
