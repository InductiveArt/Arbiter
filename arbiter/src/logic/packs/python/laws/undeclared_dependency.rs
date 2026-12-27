use std::collections::BTreeSet;
use std::collections::HashMap;
use std::collections::HashSet;

use crate::domain::finding::Finding;
use crate::logic::core::language::pinned;
use crate::logic::core::repository::is_test;
use crate::logic::core::repository::Repo;
use crate::logic::packs::python::distributions::normalized;
use crate::logic::packs::python::distributions::standard;
use crate::logic::packs::python::distributions::Declared;
use crate::logic::packs::python::distributions::Installs;
use crate::logic::packs::python::language::ADAPTER;
use crate::logic::packs::python::modules::Modules;
use crate::logic::packs::python::reading::Reading;

// A module imported from no distribution the unit declares, named once per
// unit at the first file importing it: shipped code leans on the shipped
// lists alone, a test on the dependency groups too. A module several
// distributions answer for is declared by any of them.
pub fn instances(
    readings: &[&Reading],
    repo: &Repo,
    declared: &HashMap<usize, Declared>,
    installs: &Installs,
) -> Vec<Finding> {
    let provided = pinned(ADAPTER);
    let mut named = BTreeSet::new();
    let mut findings = Vec::new();
    let spoken = readings
        .iter()
        .flat_map(|reading| {
            reading.imports.iter().map(move |import| {
                (
                    &reading.file,
                    &import.module,
                    Some(&import.name),
                    import.line,
                )
            })
        })
        .chain(readings.iter().flat_map(|reading| {
            reading
                .plains
                .iter()
                .map(move |plain| (&reading.file, &plain.module, None, plain.line))
        }));
    let modules = Modules::of(&repo.files);
    for (file, module, symbol, line) in spoken {
        let unit = repo.unit_of(file);
        let home = repo.units[unit].path.clone();
        if is_test(&home) {
            continue;
        }
        // A relative import names a place in its own package, never a distribution.
        if module.starts_with('.') {
            continue;
        }
        let top = module.split('.').next().unwrap_or(module);
        let held = modules
            .landing(module, symbol.map(String::as_str))
            .is_some();
        if standard(top) || held {
            continue;
        }
        let answering = installs.of_module(module);
        if answering.iter().any(|one| provided.contains(one)) {
            continue;
        }
        let among = |listed: &HashSet<String>| answering.iter().any(|one| listed.contains(one));
        let manifest = declared.get(&unit);
        let shipped = manifest.is_some_and(|entry| among(&entry.shipped));
        let developed = manifest.is_some_and(|entry| among(&entry.dev));
        if shipped || (developed && is_test(file)) {
            continue;
        }
        if named.insert((unit, top.to_string())) {
            let reason = if developed {
                format!("{top} is imported by shipped code and declared only in a dependency group")
            } else {
                let named: Vec<&str> = answering.iter().map(String::as_str).collect();
                let missing = if named == [normalized(top)] {
                    "it".to_string()
                } else {
                    named.join(" or ")
                };
                format!("{top} is imported, and the unit's manifest does not declare {missing}")
            };
            findings.push(Finding::integrity(
                file,
                line,
                "undeclared-dependency",
                reason,
            ));
        }
    }
    findings
}
