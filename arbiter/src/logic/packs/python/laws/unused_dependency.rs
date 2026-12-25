use std::collections::BTreeSet;
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::Path;

use crate::domain::finding::Finding;
use crate::logic::core::language::pinned;
use crate::logic::core::repository::is_test;
use crate::logic::core::repository::Repo;
use crate::logic::core::subjects;
use crate::logic::packs::proto::generation::commands;
use crate::logic::packs::python::distributions::distribution_of_module;
use crate::logic::packs::python::distributions::distribution_of_program;
use crate::logic::packs::python::distributions::Declared;
use crate::logic::packs::python::language::handles;
use crate::logic::packs::python::language::ADAPTER;
use crate::logic::packs::python::modules::landing;
use crate::logic::packs::python::reading::Reading;

// Where uv installs the programs of a unit's distributions, as a command
// naming one by its path says it.
const PROGRAMS: &str = ".venv/bin/";

// The mirror of an undeclared distribution: one a manifest declares and no
// file of the unit reaches is pulled and trusted for nothing. A record entry
// quieting one keeps it; an entry quieting nothing is stale.
pub fn instances(
    readings: &[Reading],
    root: &Path,
    repo: &Repo,
    declared: &HashMap<usize, Declared>,
) -> Vec<Finding> {
    let provided = pinned(ADAPTER);
    // The units some manifest declares, each by the distribution its own
    // manifest names: only an import landing in one of them reaches more
    // than its first name says, so a repository declaring none resolves none.
    let members: HashMap<usize, &String> = declared
        .iter()
        .filter_map(|(unit, entry)| Some((*unit, entry.name.as_ref()?)))
        .filter(|(_, name)| declared.values().any(|entry| entry.dev.contains(*name)))
        .collect();
    let mut landed: HashMap<(&str, Option<&str>), Option<&String>> = HashMap::new();
    let mut reached: HashMap<usize, HashSet<String>> = HashMap::new();
    for reading in readings {
        let spoken = reading
            .imports
            .iter()
            .map(|import| (&import.module, Some(import.name.as_str())))
            .chain(reading.plains.iter().map(|plain| (&plain.module, None)));
        let seen = reached.entry(repo.unit_of(&reading.file)).or_default();
        for (module, name) in spoken {
            let top = module.split('.').next().unwrap_or(module);
            seen.insert(distribution_of_module(top));
            if members.is_empty() {
                continue;
            }
            // An import landing in such a unit reaches the distribution its
            // manifest names, whatever its packages are called: a namespace
            // shared by several units names none of them.
            let member = *landed.entry((module.as_str(), name)).or_insert_with(|| {
                let file = landing(module, name, &repo.files)?;
                members.get(&repo.unit_of(&file)).copied()
            });
            seen.extend(member.cloned());
        }
    }
    // A unit the user says this one runs is reached as its manifest names it.
    for used in &repo.stated {
        if let Some(run) = declared
            .get(&used.owner)
            .and_then(|entry| entry.name.as_ref())
        {
            reached.entry(used.user).or_default().insert(run.clone());
        }
    }
    // A distribution is reached by a command running a program it installs.
    for (unit, words) in commands(root, repo) {
        let run = words.iter().map(|word| {
            let program = word.rsplit_once(PROGRAMS).map_or(word.as_str(), |at| at.1);
            distribution_of_program(program)
        });
        reached.entry(unit).or_default().extend(run);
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
    for (unit, entry) in declared {
        let home = repo.units[*unit].path.clone();
        if is_test(&home) || !coded.contains(unit) {
            continue;
        }
        let name = repo.unit_name(*unit);
        let seen = reached.get(unit);
        let within = |name: &str| seen.is_some_and(|set| set.contains(name));
        for distribution in entry.dev.iter().collect::<BTreeSet<_>>() {
            if provided.contains(distribution) || within(distribution) {
                continue;
            }
            // A stub distribution serves the type checker of the library it types,
            // and a plugin of the pinned runner loads by entry point, not import.
            let base = distribution
                .strip_prefix("types-")
                .or_else(|| distribution.strip_suffix("-stubs"));
            if base.is_some_and(within) {
                continue;
            }
            if distribution.starts_with("pytest-") && provided.contains("pytest") {
                continue;
            }
            if let Some(at) = subjects::quiets(&subjects, "python", &name, distribution) {
                live.insert(at);
                continue;
            }
            findings.push(Finding::integrity(
                &entry.manifest,
                0,
                "unused-dependency",
                format!("{distribution} is declared, and nothing in the unit reaches it"),
            ));
        }
    }
    findings.extend(subjects::stale(&subjects, "python", &live));
    findings
}
