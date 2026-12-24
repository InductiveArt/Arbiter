use std::collections::BTreeMap;
use std::collections::HashSet;
use std::path::Path;

use serde::de::IgnoredAny;
use serde::Deserialize;
use toml::Spanned;

use crate::domain::finding::Finding;
use crate::logic::core::declarations::fits;
use crate::logic::core::ledger_entry::LedgerEntry;
use crate::logic::core::user_record::Broken;
use crate::logic::core::user_record::UserRecord;
use crate::logic::core::user_record::Written;
use crate::logic::core::word::Word;

// The suppressions the user signs in a record of their own, apart from the
// code they quiet.
pub const SUPPRESSIONS: UserRecord<Suppressions> =
    UserRecord::at(".arbiter/suppressions.toml", "the record quiets nothing");

// The record whole: its entries, in the order written.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Suppressions {
    #[serde(default)]
    suppression: Vec<Spanned<Entry>>,
}

// One entry as written. Any key may be left out: an entry too wide to honor
// is a blanket the read refuses.
#[derive(Deserialize)]
struct Entry {
    rule: Option<String>,
    language: Option<String>,
    #[serde(default)]
    packages: Vec<Spanned<String>>,
    #[serde(default)]
    units: Vec<String>,
    // Every other key it carries. An entry for a rule the record does not
    // quiet may say anything and is refused for its rule; one for the rule
    // it quiets is held to the keys above.
    #[serde(flatten)]
    unknown: BTreeMap<String, IgnoredAny>,
}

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
    let Written { form, lines } = match SUPPRESSIONS.read(root) {
        Ok(written) => written,
        Err(broken) => return (Vec::new(), vec![SUPPRESSIONS.unparsable("ledger", &broken)]),
    };
    let place = Path::new(SUPPRESSIONS.file);
    let mut subjects = Vec::new();
    let mut findings = Vec::new();
    let blanket = |reason: String| Finding::by("ledger", place, 0, "blanket-suppression", reason);
    for entry in form.suppression {
        let line = lines.at(entry.span().start);
        let entry = entry.into_inner();
        match entry.rule.as_deref() {
            Some("unused-dependency") => {
                if let Some(key) = entry.unknown.keys().next() {
                    let reason = format!(
                        "unknown field `{key}`, expected one of `rule`, `language`, \
                         `packages`, `units`"
                    );
                    let broken = Broken { line, reason };
                    return (Vec::new(), vec![SUPPRESSIONS.unparsable("ledger", &broken)]);
                }
                let Some(language) = entry.language else {
                    findings.push(blanket(
                        "an entry names no language; a suppression covers one manifest's law"
                            .to_string(),
                    ));
                    continue;
                };
                let every = |package: &Spanned<String>| package.get_ref() == "*";
                if entry.packages.is_empty() || entry.packages.iter().any(every) {
                    findings.push(blanket(format!(
                        "an entry for {language} covers every package; a blanket form is refused"
                    )));
                    continue;
                }
                if entry.units.is_empty() {
                    findings.push(blanket(format!(
                        "an entry for {language} names no units; a suppression covers a stated scope"
                    )));
                    continue;
                }
                for package in entry.packages {
                    subjects.push(Subject {
                        language: language.clone(),
                        line: lines.at(package.span().start),
                        package: package.into_inner(),
                        units: entry.units.clone(),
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

// Each subject of the record as the ledger counts it.
pub fn subject_words(root: &Path) -> Vec<LedgerEntry> {
    let place = Path::new(SUPPRESSIONS.file);
    let (subjects, _) = read(root);
    let counted = subjects.iter().map(|subject| {
        LedgerEntry::written(
            Word::SuppressionEntry,
            place,
            subject.line,
            subject.identity(),
        )
    });
    counted.collect()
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
pub fn stale(subjects: &[Subject], language: &str, live: &HashSet<usize>) -> Vec<Finding> {
    subjects
        .iter()
        .enumerate()
        .filter(|(at, subject)| subject.language == language && !live.contains(at))
        .map(|(_, subject)| {
            Finding::integrity(
                Path::new(SUPPRESSIONS.file),
                subject.line,
                "stale-suppression",
                format!(
                    "the suppression of unused-dependency on {} quiets nothing",
                    subject.package
                ),
            )
        })
        .collect()
}
