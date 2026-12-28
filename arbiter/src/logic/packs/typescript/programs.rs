use std::collections::HashMap;
use std::collections::HashSet;
use std::path::Path;

use serde_json::Value;

use crate::logic::core::repository::Repo;
use crate::logic::packs::typescript::lockfiles::programs;
use crate::logic::packs::typescript::package_index::index;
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

// The packages installing each program: a lock may say only that a package
// installs a program, and never its name, which the package installed says.
fn installers(root: &Path, repo: &Repo) -> HashMap<String, HashSet<String>> {
    index(root, repo, installs, programs)
}

// The programs a package's manifest says it installs, each with the package:
// the names its `bin` gives them, or the package's own, without the scope,
// where `bin` is one path.
fn installs(manifest: &Value) -> Vec<(String, String)> {
    let Some(package) = manifest.get("name").and_then(Value::as_str) else {
        return Vec::new();
    };
    let programs: Vec<&str> = match manifest.get("bin") {
        Some(Value::Object(named)) => named.keys().map(String::as_str).collect(),
        Some(Value::String(_)) => package.rsplit('/').next().into_iter().collect(),
        _ => Vec::new(),
    };
    programs
        .into_iter()
        .map(|program| (program.to_string(), package.to_string()))
        .collect()
}
