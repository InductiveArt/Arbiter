use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

use crate::domain::finding::Finding;
use crate::logic::core::conventions::convention_words;
use crate::logic::core::declarations::unit_words;
use crate::logic::core::graph::Graph;
use crate::logic::core::ledger_entry::LedgerEntry;
use crate::logic::core::pack::languages;
use crate::logic::core::repository::is_test;
use crate::logic::core::subjects::subject_words;
use crate::logic::core::suppression::Suppression;
use crate::logic::core::word::Word;

const REFERENCE: &str = ".arbiter/reference.json";

// What the ledger counts in one run: the suppressions, how many of them the
// reference does not hold, the third parties the lockfiles resolve, and how
// many of those the reference does not hold. A count against the reference
// is none when no reference is recorded.
#[derive(Clone, Serialize, Deserialize)]
pub struct LedgerAccount {
    pub counted: Vec<LedgerEntry>,
    pub added: Option<usize>,
    pub third: usize,
    pub third_added: Option<usize>,
}

pub fn account(found: &Graph) -> LedgerAccount {
    let counted = counted(found);
    let added = reference(&found.root).map(|reference| added(&counted, &reference).len());
    let packages = packages(found);
    let third_added = recorded_packages(&found.root).map(|recorded| {
        packages
            .iter()
            .filter(|name| !recorded.contains(name))
            .count()
    });
    LedgerAccount {
        counted,
        added,
        third: packages.len(),
        third_added,
    }
}

// Every word the user wrote that the gate takes: each directive naming one
// rule in the repository's own units, each generator's mark no drift check
// answers for, then what the three records say. Each states a fact no file
// shows, or leaves a finding unmade or a check unrun. A fixture's belong to
// some test.
pub fn counted(found: &Graph) -> Vec<LedgerEntry> {
    let directives = kept(found)
        .into_iter()
        .filter(|suppression| !suppression.blanket)
        .map(|suppression| {
            LedgerEntry::written(
                Word::Directive,
                &suppression.file,
                suppression.line,
                suppression.text,
            )
        });
    let mut all: Vec<LedgerEntry> = directives
        .chain(marks(found))
        .chain(subject_words(&found.root))
        // A record that does not read is named by the law of the unit graph.
        .chain(unit_words(&found.root).unwrap_or_default())
        .chain(convention_words(&found.root))
        .collect();
    all.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    all
}

// Each mark saying a generator wrote a file of the repository's own units
// that no drift check holds to what is generated now: the file is held to
// no law on that word alone, which a person can write as a generator does.
fn marks(found: &Graph) -> Vec<LedgerEntry> {
    let languages = languages(&found.packs);
    let held: Vec<PathBuf> = languages
        .iter()
        .flat_map(|language| language.generated_into(&found.root, &found.repo))
        .collect();
    let marked = found.repo.marked.iter();
    marked
        .filter(|(file, _)| !held.iter().any(|folder| file.starts_with(folder)))
        .filter(|(file, _)| !is_test(&found.repo.units[found.repo.unit_of(file)].path))
        .map(|(file, mark)| {
            LedgerEntry::written(Word::GeneratorMark, file, mark.line, mark.text.clone())
        })
        .collect()
}

pub fn blankets(found: &Graph) -> Vec<Suppression> {
    kept(found)
        .into_iter()
        .filter(|suppression| suppression.blanket)
        .collect()
}

fn kept(found: &Graph) -> Vec<Suppression> {
    let mut all: Vec<Suppression> = Vec::new();
    for pack in &found.packs {
        for suppression in pack.suppressions() {
            let unit = found.repo.unit_of(&suppression.file);
            let home = found.repo.units[unit].path.clone();
            if is_test(&home) {
                continue;
            }
            all.push(suppression);
        }
    }
    all.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    all
}

pub fn blanket_findings(found: &Graph) -> Vec<Finding> {
    blankets(found)
        .into_iter()
        .map(|suppression| {
            Finding::by(
                "ledger",
                &suppression.file,
                suppression.line,
                "blanket-suppression",
                format!("{} quiets more than one named rule", suppression.text),
            )
        })
        .collect()
}

// Every third party the lockfiles resolve, by name alone: a new name is a new
// dependency decision, where a version move is only an upgrade.
pub fn packages(found: &Graph) -> Vec<String> {
    let mut names = std::collections::BTreeSet::new();
    for language in languages(&found.packs) {
        let locks = language.lockfiles();
        if locks.is_empty() {
            continue;
        }
        for path in &found.repo.lockfiles {
            let Some(name) = path.file_name().map(|name| name.to_string_lossy()) else {
                continue;
            };
            if !locks.contains(&name.as_ref()) {
                continue;
            }
            let unit = found.repo.unit_of(path);
            let home = found.repo.units[unit].path.clone();
            if is_test(&home) {
                continue;
            }
            let Ok(text) = fs::read_to_string(found.root.join(path)) else {
                continue;
            };
            for (locked, _) in language.locked(&name, &text) {
                names.insert(format!("{}:{locked}", language.label()));
            }
        }
    }
    names.into_iter().collect()
}

pub fn recorded_packages(root: &Path) -> Option<Vec<String>> {
    let text = fs::read_to_string(root.join(REFERENCE)).ok()?;
    let parsed: serde_json::Value = serde_json::from_str(&text).ok()?;
    let entries = parsed.get("packages")?.as_array()?;
    Some(
        entries
            .iter()
            .filter_map(|entry| entry.as_str().map(str::to_string))
            .collect(),
    )
}

// A reference that exists but cannot be read is named, never read as virgin:
// the signature's record is irreplaceable.
pub fn broken_record(root: &Path) -> Vec<Finding> {
    let Ok(text) = fs::read_to_string(root.join(REFERENCE)) else {
        return Vec::new();
    };
    if serde_json::from_str::<serde_json::Value>(&text).is_ok() {
        return Vec::new();
    }
    vec![Finding::by(
        "ledger",
        Path::new(REFERENCE),
        0,
        "unparsable-user-record",
        format!("{REFERENCE} does not parse; the signature cannot be read"),
    )]
}

pub fn reference(root: &Path) -> Option<Vec<(String, String)>> {
    let text = fs::read_to_string(root.join(REFERENCE)).ok()?;
    let parsed: serde_json::Value = serde_json::from_str(&text).ok()?;
    let entries = parsed.get("suppressions")?.as_array()?;
    Some(
        entries
            .iter()
            .filter_map(|entry| {
                let file = entry.get("file")?.as_str()?.to_string();
                let text = entry.get("text")?.as_str()?.to_string();
                Some((file, text))
            })
            .collect(),
    )
}

pub fn record(root: &Path, current: &[LedgerEntry], packages: &[String]) -> io::Result<PathBuf> {
    let entries: Vec<serde_json::Value> = current
        .iter()
        .map(|entry| {
            serde_json::json!({
                "file": entry.file.to_string_lossy(),
                "text": entry.text,
            })
        })
        .collect();
    let written = serde_json::to_string_pretty(&serde_json::json!({
        "suppressions": entries,
        "packages": packages,
    }))
    .map_err(io::Error::other)?;
    let path = root.join(REFERENCE);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&path, written + "\n")?;
    Ok(path)
}

// The entries beyond what the reference holds; each known pair absorbs one occurrence.
pub fn added<'found>(
    current: &'found [LedgerEntry],
    reference: &[(String, String)],
) -> Vec<&'found LedgerEntry> {
    let mut remaining: HashMap<(String, String), usize> = HashMap::new();
    for (file, text) in reference {
        *remaining.entry((file.clone(), text.clone())).or_default() += 1;
    }
    let mut extra = Vec::new();
    for entry in current {
        let key = (entry.file.to_string_lossy().to_string(), entry.text.clone());
        if let Some(count) = remaining.get_mut(&key) {
            if *count > 0 {
                *count -= 1;
                continue;
            }
        }
        extra.push(entry);
    }
    extra
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::added;
    use crate::logic::core::ledger_entry::LedgerEntry;
    use crate::logic::core::word::Word;

    fn one(line: usize) -> LedgerEntry {
        LedgerEntry::written(
            Word::Directive,
            Path::new("a.rs"),
            line,
            "#[allow(clippy::x)]".to_string(),
        )
    }

    #[test]
    fn the_reference_absorbs_known_entries_and_names_the_extra() {
        let current = vec![one(3), one(9)];
        let reference = vec![("a.rs".to_string(), "#[allow(clippy::x)]".to_string())];
        let extra = added(&current, &reference);
        assert_eq!(extra.len(), 1);
        assert_eq!(extra[0].line, 9);
    }
}
