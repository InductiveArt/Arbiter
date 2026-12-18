use std::path::PathBuf;

use crate::domain::finding::line_at;
use crate::domain::finding::Finding;
use crate::logic::core::conventions;
use crate::logic::core::conventions::Recorded;
use crate::logic::core::definition::Def;
use crate::logic::core::graph::Graph;
use crate::logic::core::pack::languages;
use crate::logic::core::rule;
use crate::logic::core::rule::Law;
use crate::logic::core::rule::Rule;

pub const RULES: &[Rule] = &[rule::record(
    "stale-convention",
    "records",
    ".arbiter/conventions.toml",
    "a recorded convention roots a file or takes a definition this run, or is named: one that reaches nothing is stale",
)];

pub fn conventions_law() -> Law {
    Law {
        name: "conventions",
        rules: RULES,
        run: instances,
    }
}

// What the convention record earns: a record that will not parse, and each
// convention reaching nothing, so that no entry outlives the code it was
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
    let languages = languages(&found.packs);
    let mut findings = Vec::new();
    for stated in &stated {
        if !languages
            .iter()
            .any(|language| language.label() == stated.language)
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
    for (index, language) in languages.iter().enumerate() {
        let own: Vec<&Recorded> = stated
            .iter()
            .filter(|stated| stated.language == language.label())
            .collect();
        if own.is_empty() {
            continue;
        }
        let declared = language.declared(&found.root, &found.repo);
        for stated in own {
            let declaring = conventions::declaring(&stated.convention, &declared);
            let takes = |def: &Def| {
                def.pack == index
                    && declaring.contains(&def.unit)
                    && stated.convention.takes(&def.marks)
            };
            let why = if declaring.is_empty() {
                "no unit declares it"
            } else if conventions::rooted(&stated.convention, &declaring, &found.repo).is_empty()
                && !found.defs.iter().any(takes)
            {
                "nothing in the units declaring it sits where it says or carries its marks"
            } else {
                continue;
            };
            findings.push(stale(
                stated,
                format!("the convention {} reaches nothing: {why}", stated.library),
            ));
        }
    }
    findings
}
