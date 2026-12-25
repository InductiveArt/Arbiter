use std::collections::HashMap;
use std::collections::HashSet;
use std::fs;
use std::path::Path;

use crate::logic::core::repository::Repo;
use crate::logic::packs::typescript::language::LOCKFILES;
use crate::logic::packs::typescript::lockfiles::programs;
use crate::logic::packs::typescript::packages::Declared;

// Where a package manager links the programs of a unit's packages, as a
// command naming one by its path says it.
const LINKED: &str = "node_modules/.bin/";

// The packages each unit runs, in a script of its own or in a command the
// repository holds for it: a word of the command names the package itself,
// or a program a lockfile says the package installs.
pub fn packages_run(
    root: &Path,
    repo: &Repo,
    declared: &HashMap<usize, Declared>,
) -> HashMap<usize, HashSet<String>> {
    let mut run: HashMap<usize, HashSet<String>> = HashMap::new();
    for (unit, words) in &repo.commands {
        run.entry(*unit).or_default().extend(words.iter().cloned());
    }
    for (unit, entry) in declared {
        run.entry(*unit)
            .or_default()
            .extend(entry.scripts.iter().cloned());
    }
    let installers = installers(root, repo);
    for words in run.values_mut() {
        let packages: Vec<String> = words
            .iter()
            .map(|word| word.rsplit_once(LINKED).map_or(word.as_str(), |at| at.1))
            .filter_map(|program| installers.get(program))
            .flatten()
            .cloned()
            .collect();
        words.extend(packages);
    }
    run
}

// The packages installing each program, as the repository's lockfiles say.
fn installers(root: &Path, repo: &Repo) -> HashMap<String, HashSet<String>> {
    let mut installers: HashMap<String, HashSet<String>> = HashMap::new();
    for lock in &repo.lockfiles {
        let name = lock
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        if !LOCKFILES.contains(&name.as_str()) {
            continue;
        }
        let Ok(text) = fs::read_to_string(root.join(lock)) else {
            continue;
        };
        for (program, package) in programs(&name, &text) {
            installers.entry(program).or_default().insert(package);
        }
    }
    installers
}
