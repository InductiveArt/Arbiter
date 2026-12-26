use std::fs;
use std::path::Path;
use std::path::PathBuf;

use crate::logic::core::home::environment;
use crate::logic::packs::python::language::LABEL;

// The folder each distribution installed in the environment arbiter
// prepared from the lock in the folder keeps its own account in, in the
// order of their paths; none before that environment is prepared.
pub fn installed(home: &Path, locked: &Path) -> Vec<PathBuf> {
    let locked = locked
        .canonicalize()
        .unwrap_or_else(|_| locked.to_path_buf());
    let lib = environment(home, LABEL, &locked).join("lib");
    let pythons = fs::read_dir(lib).into_iter().flatten().flatten();
    let mut accounts: Vec<PathBuf> = pythons
        .flat_map(|python| fs::read_dir(python.path().join("site-packages")))
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ending| ending == "dist-info"))
        .collect();
    accounts.sort();
    accounts
}
