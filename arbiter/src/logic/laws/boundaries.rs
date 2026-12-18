use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

use crate::domain::finding::Finding;
use crate::logic::core::declarations::declared;
use crate::logic::core::declarations::DECLARATIONS;
use crate::logic::core::graph::Graph;
use crate::logic::core::measures::sanctioned;
use crate::logic::core::measures::shown;
use crate::logic::core::rule;
use crate::logic::core::rule::Law;
use crate::logic::core::rule::Rule;

pub const RULES: &[Rule] = &[
    rule::record(
        "uninvited-unit-use",
        "units",
        ".arbiter/units.toml",
        "a unit is used only by the units its declared visibility grants",
    ),
    rule::record(
        "stale-unit-grant",
        "units",
        ".arbiter/units.toml",
        "a visibility grant names a unit that uses it; one never used is deleted",
    ),
    rule::record(
        "undeclared-unit-use",
        "units",
        ".arbiter/units.toml",
        "a unit declaring deps names every unit it uses",
    ),
    rule::record(
        "stale-unit-declaration",
        "units",
        ".arbiter/units.toml",
        "a declared unit exists and uses each dep it declares; a declaration of neither is deleted",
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
        Err(broken) => {
            return vec![Finding::integrity(
                Path::new(DECLARATIONS),
                broken.line,
                "unparsable-user-record",
                format!(
                    "{DECLARATIONS} does not parse; the declared boundaries cannot be read: {}",
                    broken.reason
                ),
            )];
        }
    };
    if units.is_empty() {
        return Vec::new();
    }
    let mut findings = Vec::new();
    // Each resolved edge between two different units, as (user, owner, first user file).
    let mut between: BTreeSet<(String, String)> = BTreeSet::new();
    let mut witness: Vec<(String, String, PathBuf, usize)> = Vec::new();
    for edge in &found.edges {
        let owner = found.defs[edge.def].unit;
        if owner == edge.unit {
            continue;
        }
        let user = shown(found, edge.unit);
        let owned = shown(found, owner);
        if between.insert((user.clone(), owned.clone())) {
            witness.push((user, owned, edge.file.clone(), edge.line));
        }
    }
    for (user, owned, file, line) in &witness {
        let (invited, declared) = sanctioned(&units, user, owned);
        if !invited {
            let patterns = units
                .get(owned)
                .and_then(|declaration| declaration.visibility.clone())
                .unwrap_or_default();
            findings.push(Finding::integrity(
                file,
                *line,
                "uninvited-unit-use",
                format!(
                    "{user} uses {owned}, which only {} may",
                    patterns.join(", ")
                ),
            ));
        }
        if !declared {
            findings.push(Finding::integrity(
                file,
                *line,
                "undeclared-unit-use",
                format!("{user} uses {owned} and does not declare it"),
            ));
        }
    }
    for (name, declaration) in &units {
        // A declaration of no unit holds nothing: its grants and deps are not weighed.
        if !(0..found.repo.units.len()).any(|unit| shown(found, unit) == *name) {
            findings.push(Finding::integrity(
                Path::new(DECLARATIONS),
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
                        Path::new(DECLARATIONS),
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
                        Path::new(DECLARATIONS),
                        0,
                        "stale-unit-declaration",
                        format!("{name} declares {dependency} and never uses it"),
                    ));
                }
            }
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
