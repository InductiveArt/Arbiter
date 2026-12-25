use std::collections::BTreeSet;
use std::collections::HashSet;
use std::path::Path;

use crate::domain::finding::Finding;
use crate::logic::core::repository::is_test;
use crate::logic::core::repository::Repo;
use crate::logic::packs::typescript::reading::Reading;
use crate::logic::packs::typescript::routes::Routes;

// A module generated from a contract the repository does not hold is told at
// each import of it, never left to read as dead code.
pub fn instances(
    judged: &[&Reading],
    readings: &[Reading],
    repo: &Repo,
    routes: &Routes,
) -> Vec<Finding> {
    let phantom: HashSet<&Path> = readings
        .iter()
        .filter(|reading| {
            let contract = reading.contract.as_ref();
            contract.is_some_and(|contract| !repo.files.iter().any(|file| file.ends_with(contract)))
        })
        .map(|reading| reading.file.as_path())
        .collect();
    let mut told = BTreeSet::new();
    let mut findings = Vec::new();
    for (file, from, line) in judged.iter().flat_map(|reading| {
        reading
            .imports
            .iter()
            .map(move |import| (&reading.file, &import.from, import.line))
    }) {
        let unit = repo.unit_of(file);
        if is_test(&repo.units[unit].path) {
            continue;
        }
        let entry = routes.lead(file, from).file();
        if !entry.is_some_and(|entry| phantom.contains(entry.as_path())) {
            continue;
        }
        if told.insert((unit, from.clone())) {
            findings.push(Finding::integrity(
                file,
                line,
                "phantom-import",
                format!(
                    "{from} names no contract; a generated import answers for \
                     the contract it was generated from"
                ),
            ));
        }
    }
    findings
}
