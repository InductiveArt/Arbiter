use std::path::Path;

use crate::domain::finding::Finding;
use crate::logic::core::graph::Graph;
use crate::logic::core::pack::languages;
use crate::logic::core::rule;
use crate::logic::core::rule::Law;
use crate::logic::core::rule::Rule;

pub const RULES: &[Rule] = &[rule::record(
    "blanket-suppression",
    "suppressions",
    crate::logic::core::subjects::SUPPRESSIONS.file,
    "a suppression names the one rule it quiets; a blanket form is refused, never recorded",
)];

pub fn suppressions_law() -> Law {
    Law {
        name: "suppressions",
        rules: RULES,
        run: instances,
    }
}

// Everything the suppression record governs: its guards, a suppression
// naming a language no pack reads, the blanket forms, and a record that will
// not parse.
fn instances(found: &Graph) -> Vec<Finding> {
    let mut findings = Vec::new();
    let (subjects, guards) = crate::logic::core::subjects::read(&found.root);
    findings.extend(guards);
    let languages = languages(&found.packs);
    for subject in &subjects {
        if !languages
            .iter()
            .any(|language| language.label() == subject.language)
        {
            findings.push(Finding::integrity(
                Path::new(crate::logic::core::subjects::SUPPRESSIONS.file),
                subject.line,
                "stale-suppression",
                format!(
                    "{} is suppressed for {}, which no pack reads",
                    subject.package, subject.language
                ),
            ));
        }
    }
    findings.extend(crate::logic::ledger::blanket_findings(found));
    findings.extend(crate::logic::ledger::broken_record(&found.root));
    findings
}
