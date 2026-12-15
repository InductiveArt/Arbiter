use std::collections::BTreeSet;
use std::collections::HashMap;

use crate::domain::finding::Finding;
use crate::logic::core::language::pinned;
use crate::logic::core::repository::is_test;
use crate::logic::core::repository::Repo;
use crate::logic::packs::python::distributions::distribution_map;
use crate::logic::packs::python::distributions::normalized;
use crate::logic::packs::python::distributions::standard;
use crate::logic::packs::python::distributions::Declared;
use crate::logic::packs::python::language::generated;
use crate::logic::packs::python::language::ADAPTER;
use crate::logic::packs::python::modules::dotted;
use crate::logic::packs::python::modules::module_file;
use crate::logic::packs::python::reading::Reading;

// A module imported from no distribution the unit declares, named once per
// unit at the first file importing it: shipped code leans on the shipped
// lists alone, a test on the dependency groups too.
pub fn instances(
    readings: &[Reading],
    repo: &Repo,
    declared: &HashMap<usize, Declared>,
) -> Vec<Finding> {
    let provided = pinned(ADAPTER);
    let known = distribution_map();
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
    for (file, module, symbol, line) in spoken {
        let unit = repo.unit_of(file);
        let home = repo.units[unit].path.clone();
        if is_test(&home) {
            continue;
        }
        // Generated code is scanned and holds no finding: its imports reach, and
        // the contract answers for what they name.
        let name = file
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        if generated(&name) {
            continue;
        }
        // A relative import names a place in its own package, never a distribution.
        if module.starts_with('.') {
            continue;
        }
        let top = module.split('.').next().unwrap_or(module);
        // A package without an init file is known by the modules taken from it.
        let taken = symbol.map(|symbol| dotted(module, symbol));
        let held = [Some(module), taken.as_ref()]
            .into_iter()
            .flatten()
            .any(|path| module_file(path, &repo.files).is_some());
        if standard(top) || held {
            continue;
        }
        let distribution = normalized(&known.get(top).cloned().unwrap_or_else(|| top.to_string()));
        if provided.contains(&distribution) {
            continue;
        }
        let manifest = declared.get(&unit);
        let shipped = manifest.is_some_and(|entry| entry.shipped.contains(&distribution));
        let developed = manifest.is_some_and(|entry| entry.dev.contains(&distribution));
        if shipped || (developed && is_test(file)) {
            continue;
        }
        if named.insert((unit, top.to_string())) {
            let reason = if developed {
                format!("{top} is imported by shipped code and declared only in a dependency group")
            } else {
                format!("{top} is imported, and the unit's manifest does not declare it")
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
