use crate::domain::finding::Finding;
use crate::logic::core::declarations::declared;
use crate::logic::core::edge::Edge;
use crate::logic::core::graph::Graph;
use crate::logic::core::repository::is_test;
use crate::logic::core::rule;
use crate::logic::core::rule::Law;
use crate::logic::core::rule::Rule;

pub const RULES: &[Rule] = &[
    rule::facts(
        "dead-symbol",
        "symbols",
        "a public symbol no user reaches is named for deletion",
    ),
    rule::facts(
        "tests-only-symbol",
        "symbols",
        "a test keeps nothing alive: a symbol only tests reach is scaffolding or dead",
    ),
];

pub fn economy_law() -> Law {
    Law {
        name: "economy",
        rules: RULES,
        run: winnow,
    }
}

// Each use of a definition from another file than its own.
fn users(found: &Graph, def: usize) -> Vec<&Edge> {
    let home = &found.defs[def].file;
    let edges = found.edges.iter();
    edges
        .filter(|edge| edge.def == def && edge.file != *home)
        .collect()
}

// A public symbol no file but its own uses is named, inviting deletion.
pub fn winnow(found: &Graph) -> Vec<Finding> {
    let units = declared(&found.root).unwrap_or_default();
    let outward: Vec<bool> = (0..found.repo.units.len())
        .map(|unit| {
            units
                .get(&found.repo.unit_name(unit))
                .is_some_and(|declaration| declaration.published.is_some())
        })
        .collect();
    let mut findings = Vec::new();
    for (index, def) in found.defs.iter().enumerate() {
        if def.self_used || found.repo.rooted(&def.file) {
            continue;
        }
        // A published unit's surface serves users the repository cannot see.
        if outward[def.unit] {
            continue;
        }
        let using = users(found, index);
        // A test keeps nothing alive, wherever it lives, and neither does
        // generated code used by tests alone.
        let kept = |edge: &&Edge| match edge.carried {
            Some(generated) => users(found, generated)
                .iter()
                .any(|user| !is_test(&user.file)),
            None => !is_test(&edge.file),
        };
        if using.iter().any(kept) {
            continue;
        }
        let (name, reason) = if using.is_empty() {
            ("dead-symbol", format!("{} has no user anywhere", def.name))
        } else {
            (
                "tests-only-symbol",
                format!("{} has no user but tests", def.name),
            )
        };
        findings.push(Finding::by("winnow", &def.file, def.line, name, reason));
    }
    findings.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    findings
}
