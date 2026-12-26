use std::collections::BTreeSet;
use std::path::Path;

use crate::domain::finding::Finding;
use crate::logic::core::definition::Def;
use crate::logic::core::edge::Edge;
use crate::logic::core::graph::strongly_connected;
use crate::logic::core::graph::unit_uses;
use crate::logic::core::graph::Graph;
use crate::logic::core::measures::sibling_cycles;
use crate::logic::core::repository::Repo;
use crate::logic::core::rule;
use crate::logic::core::rule::Law;
use crate::logic::core::rule::Rule;

pub const RULES: &[Rule] = &[
    rule::facts(
        "unit-cycle",
        "units",
        "units form an order; no two use each other, however long the loop",
    ),
    rule::facts(
        "sibling-cycle",
        "folders",
        "every folder's children form an order; two siblings reaching each other are one concept split, or a representation unfinished",
    ),
];

pub fn cycles_law() -> Law {
    Law {
        name: "cycles",
        rules: RULES,
        run: instances,
    }
}

// The cycles the resolved graph holds, between units and between the
// children of one folder. A cycle is fixed, never signed: no record quiets
// one.
fn instances(found: &Graph) -> Vec<Finding> {
    let mut findings = cycles(&found.defs, &found.edges, &found.repo);
    findings.extend(sibling_cycles(found).into_iter().map(|(place, members)| {
        Finding::integrity(
            Path::new(&place),
            0,
            "sibling-cycle",
            format!(
                "the children of {place} form a cycle: {}",
                members.join(" <-> ")
            ),
        )
    }));
    findings
}

fn cycles(defs: &[Def], edges: &[Edge], repo: &Repo) -> Vec<Finding> {
    let mut adjacency = vec![BTreeSet::new(); repo.units.len()];
    for used in unit_uses(repo, defs, edges) {
        adjacency[used.user].insert(used.owner);
    }
    let mut findings = Vec::new();
    for group in strongly_connected(&adjacency) {
        if group.len() < 2 {
            continue;
        }
        let mut names: Vec<String> = group
            .iter()
            .map(|&unit| repo.units[unit].path.to_string_lossy().to_string())
            .collect();
        names.sort();
        findings.push(Finding::integrity(
            Path::new(&names[0]),
            0,
            "unit-cycle",
            format!("units use each other: {}", names.join(", ")),
        ));
    }
    findings
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::cycles;
    use crate::domain::unit::Unit;
    use crate::logic::core::definition::Def;
    use crate::logic::core::definition::Definition;
    use crate::logic::core::edge::Edge;
    use crate::logic::core::repository::Repo;
    use crate::logic::core::unit_use::UnitUse;

    #[test]
    fn a_unit_run_by_one_it_is_imported_by_closes_a_cycle() {
        let units = ["tool", "prober"].iter().map(|path| Unit {
            path: PathBuf::from(path),
            ..Unit::default()
        });
        let mut repo = Repo {
            units: units.collect(),
            ..Repo::default()
        };
        let offered = Definition::read("probe".to_string(), 1, &[]);
        let defs = [Def::placed(offered, PathBuf::from("prober/probe.py"), 1, 0)];
        let edges = [Edge {
            def: 0,
            file: PathBuf::from("tool/main.py"),
            line: 1,
            unit: 0,
            carried: None,
        }];
        assert!(cycles(&defs, &edges, &repo).is_empty());

        repo.stated = vec![UnitUse {
            user: 1,
            owner: 0,
            file: PathBuf::from(".arbiter/units.toml"),
            line: 2,
        }];
        let named: Vec<String> = cycles(&defs, &edges, &repo)
            .into_iter()
            .map(|finding| finding.reason)
            .collect();
        assert_eq!(named, ["units use each other: prober, tool"]);
    }
}
