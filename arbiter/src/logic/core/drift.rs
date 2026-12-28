use std::path::Path;
use std::path::PathBuf;

use crate::domain::cone::Cone;
use crate::domain::unit::shown;
use crate::domain::unit_check::CheckReading;
use program_runner::subprocess::Subprocess;

// One program telling whether a unit drifted from what it is held to: the
// check it runs for, the program, the cone its result stands on, whose
// digest the program carries, how what it leaves is read when how it exits
// does not tell alone, and the program writing the unit's own again when the
// drift is one a program repairs. The language only says what to
// run: whoever plans the check runs it.
pub struct DriftCheck {
    pub check: &'static str,
    pub subprocess: Subprocess,
    pub cone: Cone,
    pub reading: Option<CheckReading>,
    pub repair: Option<Subprocess>,
}

// One drift check of one unit: the unit by its path from the listed folder,
// the language holding it, and the check.
pub struct UnitDrift {
    pub unit: PathBuf,
    pub language: &'static str,
    pub check: DriftCheck,
}

// How the generated code a unit's drift check holds differs from what a
// program staged: each difference told in one line, and each file nothing
// generates any more, by its path from the listed folder.
pub struct Drift {
    pub problems: Vec<String>,
    pub orphans: Vec<PathBuf>,
}

// The name a drift check's program runs under: the check and the unit, as a
// tool's is.
pub fn named(check: &str, root: &Path, folder: &Path) -> String {
    let unit = folder.strip_prefix(root).unwrap_or(folder);
    format!("{check} in {}", shown(unit))
}
