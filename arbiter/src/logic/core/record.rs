use std::fs;
use std::path::Path;
use std::path::PathBuf;

use crate::domain::finding::line_at;
use crate::domain::finding::Finding;
use crate::logic::core::declarations::fits;

pub const SUPPRESSIONS: &str = ".arbiter/suppressions.toml";

// One signed exception: a package the unused-dependency law of one language
// may not name, in the units given. The grain is one subject per package,
// the shape the ledger counts and the staleness law reads.
pub struct Subject {
    pub language: String,
    pub package: String,
    pub units: Vec<String>,
    pub line: usize,
}

impl Subject {
    // The identity the reference absorbs: the written decision, never a line
    // number alone, which moves with every edit above it.
    pub fn identity(&self) -> String {
        format!(
            "unused-dependency {} {} {}",
            self.language,
            self.package,
            self.units.join(" ")
        )
    }
}

// The record whole: the subjects the laws may honor, and the findings the
// file earns. The record quiets unused-dependency alone - a cycle is fixed,
// never signed; a form wider than its named subjects is a blanket, refused
// and never recorded.
pub fn read(root: &Path) -> (Vec<Subject>, Vec<Finding>) {
    let place = PathBuf::from(SUPPRESSIONS);
    let Ok(text) = fs::read_to_string(root.join(SUPPRESSIONS)) else {
        return (Vec::new(), Vec::new());
    };
    let Ok(parsed) = text.parse::<toml::Value>() else {
        return (
            Vec::new(),
            vec![Finding {
                check: "ledger".to_string(),
                file: place,
                line: None,
                rule: Some("unparsable-user-record".to_string()),
                reason: format!("{SUPPRESSIONS} does not parse; the record quiets nothing"),
            }],
        );
    };
    let entries = parsed
        .get("suppression")
        .and_then(toml::Value::as_array)
        .cloned()
        .unwrap_or_default();
    let line_of = |needle: &str| {
        text.lines()
            .position(|line| line.contains(needle))
            .map_or(0, |at| at + 1)
    };
    let mut subjects = Vec::new();
    let mut findings = Vec::new();
    let blanket = |reason: String| Finding {
        check: "ledger".to_string(),
        file: place.clone(),
        line: None,
        rule: Some("blanket-suppression".to_string()),
        reason,
    };
    for entry in &entries {
        let listed = |name: &str| -> Vec<String> {
            entry
                .get(name)
                .and_then(toml::Value::as_array)
                .map(|list| {
                    list.iter()
                        .filter_map(toml::Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default()
        };
        let word = |name: &str| entry.get(name).and_then(toml::Value::as_str);
        match word("rule") {
            Some("unused-dependency") => {
                let Some(language) = word("language") else {
                    findings.push(blanket(
                        "an entry names no language; a suppression covers one manifest's law"
                            .to_string(),
                    ));
                    continue;
                };
                let packages = listed("packages");
                if packages.is_empty() || packages.iter().any(|package| package == "*") {
                    findings.push(blanket(format!(
                        "an entry for {language} covers every package; a blanket form is refused"
                    )));
                    continue;
                }
                let units = listed("units");
                if units.is_empty() {
                    findings.push(blanket(format!(
                        "an entry for {language} names no units; a suppression covers a stated scope"
                    )));
                    continue;
                }
                for package in packages {
                    let line = line_of(&format!("\"{package}\""));
                    subjects.push(Subject {
                        language: language.to_string(),
                        package,
                        units: units.clone(),
                        line,
                    });
                }
            }
            None => findings.push(blanket(
                "an entry names no rule; a suppression names the one rule it quiets".to_string(),
            )),
            Some(other) => findings.push(blanket(format!(
                "{other} is fixed, never recorded; the record quiets unused-dependency alone"
            ))),
        }
    }
    (subjects, findings)
}

// The subject quieting this package in this unit, so the pack skips the
// finding and the subject is proven alive.
pub fn quiets(subjects: &[Subject], language: &str, unit: &str, package: &str) -> Option<usize> {
    subjects.iter().position(|subject| {
        subject.language == language
            && subject.package == package
            && subject.units.iter().any(|pattern| fits(pattern, unit))
    })
}

// A subject that quieted nothing this run is named: the package is gone, or
// imported after all, and a suppression that suppresses nothing is stale.
pub fn stale(
    subjects: &[Subject],
    language: &str,
    live: &std::collections::HashSet<usize>,
) -> Vec<Finding> {
    subjects
        .iter()
        .enumerate()
        .filter(|(at, subject)| subject.language == language && !live.contains(at))
        .map(|(_, subject)| Finding {
            check: "integrity".to_string(),
            file: PathBuf::from(SUPPRESSIONS),
            line: line_at(subject.line),
            rule: Some("stale-suppression".to_string()),
            reason: format!(
                "the suppression of unused-dependency on {} quiets nothing",
                subject.package
            ),
        })
        .collect()
}
