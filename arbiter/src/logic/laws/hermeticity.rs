use std::collections::BTreeSet;
use std::path::Path;

use crate::domain::finding::Finding;
use crate::logic::core::declarations::non_hermetic;
use crate::logic::core::declarations::DECLARATIONS;
use crate::logic::core::definition::Def;
use crate::logic::core::graph::Graph;
use crate::logic::core::repository::is_test;
use crate::logic::core::rule;
use crate::logic::core::rule::Law;
use crate::logic::core::rule::Rule;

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
    // A record that does not read is named by the law of the unit graph.
    let said = non_hermetic(&found.root).unwrap_or_default();
    let mut findings = Vec::new();
    for said in &said {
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
        if said.needs.trim().is_empty() {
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
            .filter(|def| def.unit == unit && !is_test(&def.file))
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
    findings
}
