use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

use crate::domain::finding::Finding;
use crate::logic::core::definition::Def;
use crate::logic::core::edge::Edge;
use crate::logic::core::graph::strongly_connected;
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
        "units form an order; no two import each other, however long the loop",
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
    for edge in edges {
        let owner = defs[edge.def].unit;
        if owner != edge.unit {
            adjacency[edge.unit].insert(owner);
        }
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
        findings.push(Finding {
            check: "integrity".to_string(),
            file: PathBuf::from(&names[0]),
            line: None,
            rule: Some("unit-cycle".to_string()),
            reason: format!("units import each other: {}", names.join(", ")),
        });
    }
    findings
}
