use serde::Deserialize;
use serde::Serialize;

use crate::domain::unit_check::UnitCheck;
use crate::domain::unrun_check::UnrunCheck;
use program_runner::subprocess::SubprocessExit;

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

// Each check with how its programs ended, its own first, the exits handed in
// the order the checks list their programs.
pub fn with_exits<'ran>(
    checks: &'ran [UnitCheck],
    mut exits: &'ran [SubprocessExit],
) -> Result<Vec<(&'ran UnitCheck, &'ran [SubprocessExit])>, String> {
    let listed: usize = checks.iter().map(|check| check.subprocesses().len()).sum();
    if exits.len() != listed {
        return Err(format!(
            "the checks list {listed} programs, and the exits of {} were handed",
            exits.len()
        ));
    }
    Ok(checks
        .iter()
        .map(|check| {
            let (ran, rest) = exits.split_at(check.subprocesses().len());
            exits = rest;
            (check, ran)
        })
        .collect())
}
