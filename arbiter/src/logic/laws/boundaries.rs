use std::collections::BTreeSet;
use std::path::Path;

use crate::domain::finding::Finding;
use crate::logic::core::declarations::declared;
use crate::logic::core::declarations::said;
use crate::logic::core::declarations::Said;
use crate::logic::core::declarations::DECLARATIONS;
use crate::logic::core::graph::unit_uses;
use crate::logic::core::graph::Graph;
use crate::logic::core::measures::sanctioned;
use crate::logic::core::measures::shown;
use crate::logic::core::rule;
use crate::logic::core::rule::Law;
use crate::logic::core::rule::Rule;
use crate::logic::core::unit_use::UnitUse;
use crate::logic::core::word::Word;

pub const RULES: &[Rule] = &[
    rule::record(
        "uninvited-unit-use",
        "units",
        DECLARATIONS.file,
        "a unit is used only by the units its declared visibility grants",
    ),
    rule::record(
        "stale-unit-grant",
        "units",
        DECLARATIONS.file,
        "a visibility grant names a unit that uses it; one never used is deleted",
    ),
    rule::record(
        "undeclared-unit-use",
        "units",
        DECLARATIONS.file,
        "a unit declaring deps names every unit it uses",
    ),
    rule::record(
        "stale-unit-declaration",
        "units",
        DECLARATIONS.file,
        "a declared unit exists and what its entry says is backed: a dep is used, tests said not hermetic are held, tests said set up are there with a setup to run, a published unit names who it serves, a unit it invokes stands and no import already reaches it; a declaration nothing backs is deleted",
    ),
];

pub fn boundaries_law() -> Law {
    Law {
        name: "boundaries",
        rules: RULES,
        run: instances,
    }
}

// The declared unit graph, held against the resolved one. A unit declaring nothing is
// unchecked: the file is adopted one unit at a time, the way a baseline is.
fn instances(found: &Graph) -> Vec<Finding> {
    let units = match declared(&found.root) {
        Ok(units) => units,
        Err(broken) => return vec![DECLARATIONS.unparsable("integrity", &broken)],
    };
    if units.is_empty() {
        return Vec::new();
    }
    let mut findings = Vec::new();
    // Each use of one unit by another, by the units' names, at the first place saying so.
    let uses = unit_uses(&found.repo, &found.defs, &found.edges);
    let named = |used: &UnitUse| (shown(found, used.user), shown(found, used.owner));
    let between: BTreeSet<(String, String)> = uses.iter().map(named).collect();
    for used in &uses {
        let (user, owned) = named(used);
        let (invited, declared) = sanctioned(&units, &user, &owned);
        if !invited {
            let patterns = units
                .get(&owned)
                .and_then(|declaration| declaration.visibility.clone())
                .unwrap_or_default();
            findings.push(Finding::integrity(
                &used.file,
                used.line,
                "uninvited-unit-use",
                format!(
                    "{user} uses {owned}, which only {} may",
                    patterns.join(", ")
                ),
            ));
        }
        if !declared {
            findings.push(Finding::integrity(
                &used.file,
                used.line,
                "undeclared-unit-use",
                format!("{user} uses {owned} and does not declare it"),
            ));
        }
    }
    for (name, declaration) in &units {
        // A declaration of no unit holds nothing: its grants and deps are not weighed.
        if !(0..found.repo.units.len()).any(|unit| shown(found, unit) == *name) {
            findings.push(Finding::integrity(
                Path::new(DECLARATIONS.file),
                0,
                "stale-unit-declaration",
                format!("{name} is declared and no unit sits there"),
            ));
            continue;
        }
        if let Some(patterns) = &declaration.visibility {
            // A starred grant spans units that may not exist yet; only a named one can be stale.
            for pattern in patterns {
                if pattern.contains('*') {
                    continue;
                }
                let used = between
                    .iter()
                    .any(|(user, owned)| owned == name && user == pattern);
                if !used {
                    findings.push(Finding::integrity(
                        Path::new(DECLARATIONS.file),
                        0,
                        "stale-unit-grant",
                        format!("{name} grants {pattern}, which never uses it"),
                    ));
                }
            }
        }
        if let Some(declared) = &declaration.deps {
            for dependency in declared {
                let used = between.contains(&(name.clone(), dependency.clone()));
                if !used {
                    findings.push(Finding::integrity(
                        Path::new(DECLARATIONS.file),
                        0,
                        "stale-unit-declaration",
                        format!("{name} declares {dependency} and never uses it"),
                    ));
                }
            }
        }
    }
    let record = Path::new(DECLARATIONS.file);
    let sits = |name: &str| (0..found.repo.units.len()).any(|unit| shown(found, unit) == name);
    let mut stale = |said: &Said, lack: String| {
        findings.push(Finding::integrity(
            record,
            said.line,
            "stale-unit-declaration",
            format!("{} {lack}", said.unit),
        ));
    };
    // What a declaration of no unit says is not weighed: the unit is named above.
    for said in said(&found.root, Word::Published) {
        if sits(&said.unit) && said.what.trim().is_empty() {
            stale(&said, "is published and names no one it serves".to_string());
        }
    }
    for said in said(&found.root, Word::Invokes) {
        if !sits(&said.unit) {
            continue;
        }
        let run = &said.what;
        // A use the record states is placed in the record: one placed in a
        // file is an import, and the word adds nothing to it.
        let imported = uses
            .iter()
            .any(|used| named(used) == (said.unit.clone(), run.clone()) && used.file != record);
        if *run == said.unit {
            stale(&said, "says it invokes itself".to_string());
        } else if !sits(run) {
            stale(
                &said,
                format!("says it invokes {run} and no unit sits there"),
            );
        } else if imported {
            let lack = format!("says it invokes {run}, which its imports already reach");
            stale(&said, lack);
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use crate::logic::core::declarations::fits;

    #[test]
    fn a_star_covers_the_folder_and_everything_below() {
        assert!(fits("apps/*", "apps/api"));
        assert!(fits("apps/*", "apps/web/admin"));
        assert!(!fits("apps/*", "apps-extra"));
        assert!(fits("libs/core", "libs/core"));
        assert!(!fits("libs/core", "libs/core_py"));
    }
}
