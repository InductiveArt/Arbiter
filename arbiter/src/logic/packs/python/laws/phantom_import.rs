use std::collections::BTreeSet;
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::Path;

use crate::domain::finding::Finding;
use crate::logic::core::contracts::Contracts;
use crate::logic::core::repository::is_test;
use crate::logic::core::repository::Repo;
use crate::logic::packs::python::modules::dotted;
use crate::logic::packs::python::reading::Reading;
use crate::logic::packs::python::resolve::Modules;

// A module generated from a contract the repository does not hold is told at
// each import of it, never as a dead contract somewhere else.
pub fn instances(judged: &[&Reading], readings: &[Reading], repo: &Repo) -> Vec<Finding> {
    let phantom: HashSet<&Path> = readings
        .iter()
        .filter(|reading| {
            let contract = reading.contract.as_ref();
            contract.is_some_and(|contract| !repo.files.iter().any(|file| file.ends_with(contract)))
        })
        .map(|reading| reading.file.as_path())
        .collect();
    let modules = Modules::of(readings, HashMap::new(), Contracts::default());
    let mut told = BTreeSet::new();
    let mut findings = Vec::new();
    for reading in judged {
        let unit = repo.unit_of(&reading.file);
        if is_test(&repo.units[unit].path) {
            continue;
        }
        // What a from-import takes is a name of the module, or a module of
        // the package.
        let taken = reading.imports.iter().flat_map(|import| {
            let inner = dotted(&import.module, &import.name);
            [(import.module.clone(), import.line), (inner, import.line)]
        });
        let whole = reading
            .plains
            .iter()
            .map(|plain| (plain.module.clone(), plain.line));
        for (module, line) in taken.chain(whole) {
            let holders = modules.holders(reading, &module);
            if !holders
                .iter()
                .any(|holder| phantom.contains(holder.file.as_path()))
            {
                continue;
            }
            if told.insert((unit, module.clone())) {
                findings.push(Finding::integrity(
                    &reading.file,
                    line,
                    "phantom-import",
                    format!(
                        "{module} names no contract; a generated import answers for \
                         the contract it was generated from"
                    ),
                ));
            }
        }
    }
    findings
}
