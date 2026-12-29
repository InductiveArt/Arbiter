use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

use crate::domain::cone::Cone;
use crate::domain::ecosystem::Reader;
use program_runner::subprocess::Subprocess;

// One check to run in one unit: the check by name, the language holding the
// unit to it, the unit by its path from the listed folder, the program
// running the check there, the cone its result stands on when that is
// another than its unit's input cone, how what the program leaves is
// read when how it exits does not tell alone, and the program repairing what
// the check finds when one can, naming no generated file yet: a repair before
// it may write one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UnitCheck {
    pub check: String,
    pub language: String,
    pub unit: PathBuf,
    pub subprocess: Subprocess,
    #[serde(default)]
    pub cone: Option<Cone>,
    pub reading: Option<CheckReading>,
    #[serde(default)]
    pub repair: Option<Subprocess>,
}

// How what a check's program leaves is read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CheckReading {
    // What it prints is read into findings by the reader, their files placed
    // from the root another program prints, when that is not the folder the
    // check runs in.
    Findings {
        reader: Reader,
        root: Option<Box<Subprocess>>,
    },
    // The files it staged are the code the unit's contracts generate now: the
    // unit's language holds the unit's own generated code to them, and the
    // check passes only when none differs.
    GeneratedCode,
}

impl UnitCheck {
    // The programs the check runs, in the order they are listed: its own,
    // then the one printing its root when it has one.
    pub fn subprocesses(&self) -> Vec<&Subprocess> {
        let mut listed = vec![&self.subprocess];
        if let Some(CheckReading::Findings {
            root: Some(root), ..
        }) = &self.reading
        {
            listed.push(root);
        }
        listed
    }
}
