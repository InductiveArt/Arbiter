use std::collections::BTreeSet;
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::Path;

use crate::domain::finding::Finding;
use crate::logic::core::repository::is_test;
use crate::logic::core::repository::Repo;
use crate::logic::core::subjects;
use crate::logic::packs::rust::language::handles;
use crate::logic::packs::rust::manifest::Crates;
use crate::logic::packs::rust::reading::Reading;

// The mirror of an undeclared crate: a crate a manifest declares and no path
// of the unit reaches is pulled and trusted for nothing. A use statement and
// a qualified path both reach. A record entry quieting one keeps it; an entry
// quieting nothing is stale.
pub fn instances(
    readings: &[Reading],
    root: &Path,
    repo: &Repo,
    declared: &HashMap<usize, Crates>,
) -> Vec<Finding> {
    let mut reached: HashMap<usize, HashSet<String>> = HashMap::new();
    for reading in readings {
        let crates = reached.entry(repo.unit_of(&reading.file)).or_default();
        for used in &reading.uses {
            let first = used.module.split("::").next().unwrap_or(&used.module);
            crates.insert(first.replace('_', "-"));
        }
        for entry in &reading.entries {
            crates.insert(entry.first.replace('_', "-"));
        }
    }
    // A unit the user says this one runs is reached under each name the
    // manifest takes its folder by.
    for used in &repo.stated {
        let run = &repo.units[used.owner].path;
        let taken = declared.get(&used.user).map(|crates| &crates.taken);
        for (name, taken) in taken.into_iter().flatten() {
            if taken.folder.as_ref() == Some(run) {
                reached.entry(used.user).or_default().insert(name.clone());
            }
        }
    }
    let mut coded: HashSet<usize> = HashSet::new();
    for file in &repo.files {
        let name = file
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        if handles(&name) {
            coded.insert(repo.unit_of(file));
        }
    }
    let (subjects, _) = subjects::read(root);
    let mut live: HashSet<usize> = HashSet::new();
    let mut findings = Vec::new();
    for (unit, crates) in declared {
        let home = repo.units[*unit].path.clone();
        if is_test(&home) || !coded.contains(unit) {
            continue;
        }
        let unit_name = repo.unit_name(*unit);
        let seen = reached.get(unit);
        let unreached: BTreeSet<&String> = crates
            .taken
            .iter()
            .filter(|(name, _)| !seen.is_some_and(|set| set.contains(*name)))
            .map(|(_, taken)| &taken.key)
            .collect();
        for name in unreached {
            if Some(name.as_str()) == crates.own.as_deref() {
                continue;
            }
            if let Some(at) = subjects::quiets(&subjects, "rust", &unit_name, name) {
                live.insert(at);
                continue;
            }
            findings.push(Finding::integrity(
                &crates.manifest,
                0,
                "unused-dependency",
                format!("{name} is declared, and nothing in the unit reaches it"),
            ));
        }
    }
    findings.extend(subjects::stale(&subjects, "rust", &live));
    findings
}
