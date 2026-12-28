use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use toml::Spanned;

use crate::logic::core::ledger_entry::LedgerEntry;
use crate::logic::core::repository::Repo;
use crate::logic::core::stated_read::stated_path;
use crate::logic::core::stated_read::StatedRead;
use crate::logic::core::unit_use::UnitUse;
use crate::logic::core::user_record::Broken;
use crate::logic::core::user_record::UserRecord;
use crate::logic::core::user_record::Written;
use crate::logic::core::word::Word;

// The declared unit graph, the user's: which units may use which, which
// serve users outside the repository, which hold tests the gate cannot run,
// which run another as a program, which read a path no import shows, and
// which set a system up for their tests.
pub const DECLARATIONS: UserRecord<Units> = UserRecord::at(
    ".arbiter/units.toml",
    "the declared boundaries cannot be read",
);

// What one unit's entry says. A field left out binds nothing.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Declaration {
    pub visibility: Option<Vec<String>>,
    pub deps: Option<Vec<String>>,
    // Who the unit's surface serves outside the repository, where anyone.
    pub published: Option<Spanned<String>>,
    // What the unit's tests need outside the tree, where they are not
    // hermetic: the gate holds their code to the bar and runs none of them.
    pub non_hermetic_tests: Option<Spanned<String>>,
    // The units this one runs as programs, which no import shows.
    #[serde(default)]
    pub invokes: Vec<Spanned<String>>,
    // The paths the unit reads where no import shows it: each a file, or a
    // folder for every file under it, from the unit's folder, or from the
    // repository where `//` leads it.
    #[serde(default)]
    pub reads: Vec<Spanned<String>>,
    // How the unit's tests are run, where they need a system brought up.
    pub tests: Option<Tests>,
    // The same two consents for a folder or a file of the unit, by its path.
    #[serde(default)]
    pub inner: BTreeMap<String, Inner>,
}

// What a unit's entry says of the run of its tests: the words setting up the
// system they need, started before them, the words tearing it down, started
// after them whatever happened, the variables all three are started with,
// and how many workers run the tests side by side, where no test of the
// unit leans on what another leaves or holds.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tests {
    pub setup: Option<Spanned<Vec<String>>>,
    pub teardown: Option<Spanned<Vec<String>>>,
    #[serde(default)]
    pub environment_variables: BTreeMap<String, Spanned<String>>,
    pub workers: Option<Spanned<NonZeroU32>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inner {
    pub visibility: Option<Vec<String>>,
    pub deps: Option<Vec<String>>,
}

// The record whole: each unit's declaration under the unit's name.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Units {
    #[serde(default)]
    units: BTreeMap<String, Declaration>,
}

// Every unit's declaration by the unit's name, none where no record is
// written.
pub fn declared(root: &Path) -> Result<BTreeMap<String, Declaration>, Broken> {
    Ok(DECLARATIONS.read(root)?.form.units)
}

// One thing a unit's entry says that the gate takes on the user's word, at
// the line saying it: who the unit serves, what its tests need, a unit it
// runs, a path it reads, the words setting its tests up or tearing them
// down, joined, a variable they are given, as `NAME=value`, or how many
// workers run them.
pub struct Said {
    pub unit: String,
    pub word: Word,
    pub what: String,
    pub line: usize,
}

// Every word the record carries, in the order written, none where no record
// is written. An entry is taken apart whole, so a key added to its form is
// weighed here before the record builds: counted as a word, or left as a
// bound the graph proves by itself.
fn words(root: &Path) -> Result<Vec<Said>, Broken> {
    let Written { form, lines } = DECLARATIONS.read(root)?;
    let mut said = Vec::new();
    for (unit, declaration) in form.units {
        let Declaration {
            visibility: _,
            deps: _,
            inner: _,
            published,
            non_hermetic_tests,
            invokes,
            reads,
            tests,
        } = declaration;
        let single = [
            (Word::Published, published),
            (Word::NonHermeticTests, non_hermetic_tests),
        ];
        let single = single
            .into_iter()
            .filter_map(|(word, what)| Some((word, what?)));
        let several = invokes
            .into_iter()
            .map(|what| (Word::Invokes, what))
            .chain(reads.into_iter().map(|what| (Word::Reads, what)));
        for (word, what) in single.chain(several) {
            said.push(Said {
                unit: unit.clone(),
                word,
                line: lines.at(what.span().start),
                what: what.into_inner(),
            });
        }
        let Some(Tests {
            setup,
            teardown,
            environment_variables,
            workers,
        }) = tests
        else {
            continue;
        };
        let around = [(Word::Setup, setup), (Word::Teardown, teardown)];
        for (word, words) in around {
            let Some(words) = words else {
                continue;
            };
            said.push(Said {
                unit: unit.clone(),
                word,
                line: lines.at(words.span().start),
                what: words.into_inner().join(" "),
            });
        }
        for (name, value) in environment_variables {
            said.push(Said {
                unit: unit.clone(),
                word: Word::EnvironmentVariables,
                line: lines.at(value.span().start),
                what: format!("{name}={}", value.into_inner()),
            });
        }
        if let Some(workers) = workers {
            said.push(Said {
                unit: unit.clone(),
                word: Word::Workers,
                line: lines.at(workers.span().start),
                what: workers.into_inner().to_string(),
            });
        }
    }
    said.sort_by_key(|said| said.line);
    Ok(said)
}

// What the record says in one form, nothing where it does not read: the
// law of the unit graph names the break.
pub fn said(root: &Path, word: Word) -> Vec<Said> {
    let mut all = words(root).unwrap_or_default();
    all.retain(|said| said.word == word);
    all
}

// Each word of the record as the ledger counts it.
pub fn unit_words(root: &Path) -> Result<Vec<LedgerEntry>, Broken> {
    let said = words(root)?.into_iter().map(|said| {
        let text = format!("{} {} {}", said.word.taught(), said.unit, said.what);
        LedgerEntry::written(said.word, Path::new(DECLARATIONS.file), said.line, text)
    });
    Ok(said.collect())
}

// Each use of one unit by another the record states: a unit saying it runs
// another unit that stands in the repository.
pub fn stated_uses(root: &Path, repo: &Repo) -> Vec<UnitUse> {
    let named = |name: &str| (0..repo.units.len()).find(|unit| repo.unit_name(*unit) == name);
    said(root, Word::Invokes)
        .iter()
        .filter_map(|said| {
            let (user, owner) = (named(&said.unit)?, named(&said.what)?);
            (user != owner).then(|| UnitUse {
                user,
                owner,
                file: PathBuf::from(DECLARATIONS.file),
                line: said.line,
            })
        })
        .collect()
}

// Each path the record states a unit reads, for a unit that stands in the
// repository.
pub fn stated_reads(root: &Path, repo: &Repo) -> Vec<StatedRead> {
    let named = |name: &str| (0..repo.units.len()).find(|unit| repo.unit_name(*unit) == name);
    said(root, Word::Reads)
        .iter()
        .filter_map(|said| {
            let unit = named(&said.unit)?;
            Some(StatedRead {
                unit,
                path: stated_path(&repo.units[unit].path, &said.what),
                line: said.line,
            })
        })
        .collect()
}

// An exact unit path, or a folder and star covering every unit below it.
pub fn fits(pattern: &str, unit: &str) -> bool {
    if pattern == "*" {
        return true;
    }
    match pattern.strip_suffix("/*") {
        Some(base) => unit == base || unit.starts_with(&format!("{base}/")),
        None => unit == pattern,
    }
}
