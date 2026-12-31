use serde::Deserialize;
use serde::Serialize;

use crate::domain::finding::Finding;

// What the checks' programs left, read: each check's verdict, in the order
// the checks were planned, every finding read from what they printed, and a
// note for each program stopped before it ended.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReadChecks {
    pub verdicts: Vec<CheckVerdict>,
    pub findings: Vec<Finding>,
    #[serde(default)]
    pub notes: Vec<String>,
}

// How one check read: whether it passed, and all it told when it did not.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CheckVerdict {
    pub passed: bool,
    pub output: String,
}
