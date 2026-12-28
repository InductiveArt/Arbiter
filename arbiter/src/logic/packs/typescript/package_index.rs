use std::collections::HashMap;
use std::collections::HashSet;
use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::logic::core::repository::Repo;
use crate::logic::packs::typescript::installed::installed;
use crate::logic::packs::typescript::language::LOCKFILES;
use crate::logic::packs::typescript::language::MANIFEST;

// One thing the repository's packages tell of themselves, each with every
// package telling it: as each package installed beside a manifest says in
// its own manifest, and as the repository's lockfiles say, read by name and
// text. A lock may tell less than the package does, so both are asked.
pub fn index(
    root: &Path,
    repo: &Repo,
    installed_tells: fn(&Value) -> Vec<(String, String)>,
    lock_tells: fn(&str, &str) -> Vec<(String, String)>,
) -> HashMap<String, HashSet<String>> {
    let mut index: HashMap<String, HashSet<String>> = HashMap::new();
    let beside = repo
        .manifests
        .iter()
        .filter(|manifest| manifest.file_name().is_some_and(|name| name == MANIFEST));
    for manifest in beside {
        let folder = manifest.parent().unwrap_or(Path::new(""));
        for package in installed(&root.join(folder)) {
            for (told, package) in installed_tells(&package) {
                index.entry(told).or_default().insert(package);
            }
        }
    }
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
        for (told, package) in lock_tells(&name, &text) {
            index.entry(told).or_default().insert(package);
        }
    }
    index
}
