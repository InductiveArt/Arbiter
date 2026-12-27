use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;

use crate::domain::finding::Finding;
use crate::logic::core::declarations::said;
use crate::logic::core::declarations::Said;
use crate::logic::core::declarations::DECLARATIONS;
use crate::logic::core::definition::Def;
use crate::logic::core::graph::Graph;
use crate::logic::core::repository::is_test;
use crate::logic::core::rule;
use crate::logic::core::rule::Law;
use crate::logic::core::rule::Rule;
use crate::logic::core::word::Word;

pub const RULES: &[Rule] = &[rule::record(
    "untested-source",
    "tests",
    DECLARATIONS.file,
    "a unit whose tests the gate does not run holds tests alone; a definition outside a test is named",
)];

pub fn hermeticity_law() -> Law {
    Law {
        name: "hermeticity",
        rules: RULES,
        run: instances,
    }
}

// Each unit the record says holds tests that are not hermetic, held to that
// word: it names what the tests need, the unit holds a test, and nothing the
// unit defines sits outside one, where no run of the gate would reach it.
fn instances(found: &Graph) -> Vec<Finding> {
    let mut findings = Vec::new();
    let unrun = said(&found.root, Word::NonHermeticTests);
    for said in &unrun {
        // A declaration of no unit is stale whole, and the unit graph's law names it.
        let Some(unit) =
            (0..found.repo.units.len()).find(|unit| found.repo.unit_name(*unit) == said.unit)
        else {
            continue;
        };
        let mut stale = |lack: &str| {
            findings.push(Finding::integrity(
                Path::new(DECLARATIONS.file),
                said.line,
                "stale-unit-declaration",
                format!("{} says its tests are not hermetic and {lack}", said.unit),
            ));
        };
        if said.what.trim().is_empty() {
            stale("names nothing they need");
        }
        let files = &found.repo.files;
        if !files
            .iter()
            .any(|file| found.repo.unit_of(file) == unit && is_test(file))
        {
            stale("holds no test");
        }
        let mut outside: Vec<&Def> = found
            .defs
            .iter()
            .filter(|def| def.unit == unit && !found.repo.rooted(&def.file))
            .collect();
        outside.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
        // A file is named once, at the first thing it defines.
        let mut named = BTreeSet::new();
        for def in outside {
            if named.insert(&def.file) {
                findings.push(Finding::integrity(
                    &def.file,
                    def.line,
                    "untested-source",
                    format!(
                        "{} defines {} outside a test, and the gate runs no test of {}",
                        def.file.display(),
                        def.name,
                        said.unit
                    ),
                ));
            }
        }
    }
    let of_the_run = [
        Word::Setup,
        Word::Teardown,
        Word::EnvironmentVariables,
        Word::Workers,
    ];
    let mut entries: BTreeMap<String, Vec<Said>> = BTreeMap::new();
    for said in of_the_run
        .into_iter()
        .flat_map(|word| said(&found.root, word))
    {
        entries.entry(said.unit.clone()).or_default().push(said);
    }
    for (name, words) in &entries {
        let Some(unit) =
            (0..found.repo.units.len()).find(|unit| found.repo.unit_name(*unit) == *name)
        else {
            continue;
        };
        let line = words.iter().map(|said| said.line).min().unwrap_or(0);
        let mut stale = |lack: &str| {
            findings.push(Finding::integrity(
                Path::new(DECLARATIONS.file),
                line,
                "stale-unit-declaration",
                format!("{name} says how its tests are run and {lack}"),
            ));
        };
        let named = |word: Word| words.iter().find(|said| said.word == word);
        if !found
            .repo
            .files
            .iter()
            .any(|file| found.repo.unit_of(file) == unit && is_test(file))
        {
            stale("holds no test");
        }
        if named(Word::Teardown).is_some() && named(Word::Setup).is_none() {
            stale("names a teardown with no setup");
        }
        for (word, part) in [(Word::Setup, "setup"), (Word::Teardown, "teardown")] {
            if named(word).is_some_and(|said| said.what.trim().is_empty()) {
                stale(&format!("its {part} names no program"));
            }
        }
        if unrun.iter().any(|said| said.unit == *name) {
            stale("that the gate runs none of them");
        }
    }
    findings
}
