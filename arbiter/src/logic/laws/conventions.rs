use std::path::PathBuf;

use crate::domain::finding::line_at;
use crate::domain::finding::Finding;
use crate::logic::core::conventions;
use crate::logic::core::conventions::Recorded;
use crate::logic::core::graph::Graph;
use crate::logic::core::rule;
use crate::logic::core::rule::Law;
use crate::logic::core::rule::Rule;

pub const RULES: &[Rule] = &[rule::record(
    "stale-convention",
    "records",
    ".arbiter/conventions.toml",
    "a recorded convention roots a file this run, or is named: one that roots nothing is stale",
)];

pub fn conventions_law() -> Law {
    Law {
        name: "conventions",
        rules: RULES,
        run: instances,
    }
}

// What the convention record earns: a record that will not parse, and each
// convention rooting nothing, so that no entry outlives the files it was
// written for.
fn instances(found: &Graph) -> Vec<Finding> {
    let place = PathBuf::from(conventions::RECORD);
    let stated = match conventions::recorded(&found.root) {
        Ok(stated) => stated,
        Err(broken) => {
            return vec![Finding {
                check: "conventions".to_string(),
                file: place,
                line: None,
                rule: Some("unparsable-user-record".to_string()),
                reason: format!(
                    "{} does not parse; the record roots nothing: {broken}",
                    conventions::RECORD
                ),
            }];
        }
    };
    let stale = |stated: &Recorded, reason: String| Finding {
        check: "conventions".to_string(),
        file: place.clone(),
        line: line_at(stated.line),
        rule: Some("stale-convention".to_string()),
        reason,
    };
    let mut findings = Vec::new();
    for stated in &stated {
        if !found
            .packs
            .iter()
            .any(|pack| pack.label() == stated.language)
        {
            findings.push(stale(
                stated,
                format!(
                    "the convention {} is recorded for {}, which no pack reads",
                    stated.library, stated.language
                ),
            ));
        }
    }
    for pack in &found.packs {
        let own: Vec<&Recorded> = stated
            .iter()
            .filter(|stated| stated.language == pack.label())
            .collect();
        if own.is_empty() {
            continue;
        }
        let declared = pack.declared(&found.root, &found.repo);
        for stated in own {
            if conventions::rooted(&stated.convention, &declared, &found.repo).is_empty() {
                findings.push(stale(
                    stated,
                    format!(
                        "the convention {} roots no file: no unit declares it, \
                         or nothing sits where it says",
                        stated.library
                    ),
                ));
            }
        }
    }
    findings
}
