use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use toml::Spanned;

use crate::logic::core::language::Language;
use crate::logic::core::ledger_entry::LedgerEntry;
use crate::logic::core::repository::Repo;
use crate::logic::core::user_record::Broken;
use crate::logic::core::user_record::UserRecord;
use crate::logic::core::user_record::Written;
use crate::logic::core::word::Word;

// The conventions the repository states itself, each language's libraries
// under its name, each kept with the place it is written at.
pub const RECORD: UserRecord<BTreeMap<String, BTreeMap<String, Spanned<Convention>>>> =
    UserRecord::at(".arbiter/conventions.toml", "the record roots nothing");

// What one library uses by its own rule: the packages whose declaration
// brings it into a unit, the files it then reads, by their place there, and
// the marks a definition carries for it to be taken, as a decorator or an
// attribute is written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Convention {
    declared: Vec<String>,
    #[serde(default)]
    files: Vec<String>,
    #[serde(default)]
    marks: Vec<String>,
}

impl Convention {
    // Whether the library takes a definition carrying these marks: one is
    // the library's own as written, or a longer path ending in it.
    pub fn takes(&self, carried: &[String]) -> bool {
        let named = |last: char| last.is_alphanumeric() || last == '_';
        carried.iter().any(|written| {
            self.marks.iter().any(|mark| {
                written
                    .strip_suffix(mark.as_str())
                    .is_some_and(|before| !before.ends_with(named))
            })
        })
    }
}

// A language's conventions, each under its library's name: the form a pack
// ships its own in, and the record holds one of per language.
type Libraries = BTreeMap<String, Convention>;

// A convention the repository states itself: a library no pack knows, or a
// place a library was configured to read.
pub struct Recorded {
    pub language: String,
    pub library: String,
    pub line: usize,
    pub convention: Convention,
}

impl Recorded {
    // The identity the reference absorbs: the written decision, never a line
    // number alone, which moves with every edit above it.
    pub fn identity(&self) -> String {
        let mut written = format!(
            "convention {} {} {}",
            self.language,
            self.library,
            self.convention.declared.join(" ")
        );
        for (verb, used) in [
            ("reads", &self.convention.files),
            ("takes", &self.convention.marks),
        ] {
            if !used.is_empty() {
                written.push_str(&format!(" {verb} {}", used.join(" ")));
            }
        }
        written
    }
}

// The record whole, or how it fails to read; no record states nothing.
pub fn recorded(root: &Path) -> Result<Vec<Recorded>, Broken> {
    let Written { form, lines } = RECORD.read(root)?;
    let mut stated = Vec::new();
    for (language, libraries) in form {
        for (library, convention) in libraries {
            stated.push(Recorded {
                line: lines.at(convention.span().start),
                language: language.clone(),
                library,
                convention: convention.into_inner(),
            });
        }
    }
    Ok(stated)
}

// Each convention the repository states as the ledger counts it, none where
// the record does not read.
pub fn convention_words(root: &Path) -> Vec<LedgerEntry> {
    let place = Path::new(RECORD.file);
    let stated = recorded(root).unwrap_or_default();
    let counted = stated.iter().map(|stated| {
        LedgerEntry::written(Word::ConventionEntry, place, stated.line, stated.identity())
    });
    counted.collect()
}

// A convention at work in the repository: the pack whose language it speaks
// for, by its place among the packs, and the units declaring its library.
pub struct Held {
    pack: usize,
    convention: Convention,
    units: HashSet<usize>,
}

// Every convention at work, the ones each pack ships and the ones the
// repository records alike. A record that does not parse holds nothing.
pub fn held(languages: &[&dyn Language], root: &Path, repo: &Repo) -> Vec<Held> {
    let mut known: Vec<(usize, Convention)> = Vec::new();
    for (index, language) in languages.iter().enumerate() {
        let shipped: Libraries =
            toml::from_str(language.conventions()).expect("a pack's conventions parse");
        known.extend(shipped.into_values().map(|convention| (index, convention)));
    }
    for stated in recorded(root).unwrap_or_default() {
        if let Some(index) = languages
            .iter()
            .position(|language| language.label() == stated.language)
        {
            known.push((index, stated.convention));
        }
    }
    let declared: Vec<HashMap<usize, HashSet<String>>> = languages
        .iter()
        .map(|language| language.declared(root, repo))
        .collect();
    known
        .into_iter()
        .map(|(pack, convention)| Held {
            units: declaring(&convention, &declared[pack]),
            pack,
            convention,
        })
        .filter(|held| !held.units.is_empty())
        .collect()
}

// Every file a library reads by convention: a root, since the library calls
// what the file offers and no import names it.
pub fn roots(held: &[Held], repo: &Repo) -> Vec<PathBuf> {
    held.iter()
        .flat_map(|held| rooted(&held.convention, &held.units, repo))
        .collect()
}

// Whether a library at work in a definition's unit takes it by a mark it
// carries: the library calls it, and no import names it.
pub fn taken(held: &[Held], pack: usize, unit: usize, carried: &[String]) -> bool {
    !carried.is_empty()
        && held.iter().any(|held| {
            held.pack == pack && held.units.contains(&unit) && held.convention.takes(carried)
        })
}

// The units a convention holds in: those whose manifest declares its library.
pub fn declaring(
    convention: &Convention,
    declared: &HashMap<usize, HashSet<String>>,
) -> HashSet<usize> {
    let declares = |names: &HashSet<String>| {
        convention
            .declared
            .iter()
            .any(|pattern| names.iter().any(|name| matches(pattern, name)))
    };
    declared
        .iter()
        .filter(|(_, names)| declares(names))
        .map(|(unit, _)| *unit)
        .collect()
}

// The files one convention roots: those sitting where it says, in a unit
// declaring its library.
pub fn rooted(convention: &Convention, declaring: &HashSet<usize>, repo: &Repo) -> Vec<PathBuf> {
    if declaring.is_empty() {
        return Vec::new();
    }
    let read: Vec<String> = convention
        .files
        .iter()
        .flat_map(|files| alternatives(files))
        .collect();
    let fitting = |file: &&PathBuf| {
        let unit = repo.unit_of(file);
        let inside = file.strip_prefix(&repo.units[unit].path).unwrap_or(file);
        let inside = inside.to_string_lossy();
        declaring.contains(&unit) && read.iter().any(|pattern| matches(pattern, &inside))
    };
    repo.files.iter().filter(fitting).cloned().collect()
}

// A pattern with each choice its braces offer written out: `{a,b}/c` is
// `a/c` and `b/c`, and an empty choice leaves nothing in its place.
fn alternatives(pattern: &str) -> Vec<String> {
    let parted = pattern
        .split_once('{')
        .and_then(|(before, rest)| Some((before, rest.split_once('}')?)));
    let Some((before, (choices, after))) = parted else {
        return vec![pattern.to_string()];
    };
    choices
        .split(',')
        .flat_map(|choice| alternatives(&format!("{before}{choice}{after}")))
        .collect()
}

// Whether a path fits a pattern, segment by segment: `**` stands for any run
// of segments, none included, and `*` for any run of characters in one.
fn matches(pattern: &str, path: &str) -> bool {
    let pattern: Vec<&str> = pattern.split('/').collect();
    let path: Vec<&str> = path.split('/').collect();
    fits(&pattern, &path)
}

fn fits(pattern: &[&str], path: &[&str]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((&"**", rest)) => (0..=path.len()).any(|skipped| fits(rest, &path[skipped..])),
        Some((first, rest)) => path
            .split_first()
            .is_some_and(|(name, below)| named(first, name) && fits(rest, below)),
    }
}

fn named(pattern: &str, name: &str) -> bool {
    let Some((before, after)) = pattern.split_once('*') else {
        return pattern == name;
    };
    name.strip_prefix(before).is_some_and(|rest| {
        rest.char_indices()
            .map(|(at, _)| at)
            .chain([rest.len()])
            .any(|at| named(after, &rest[at..]))
    })
}

#[cfg(test)]
mod tests {
    use super::alternatives;
    use super::matches;

    #[test]
    fn a_pattern_fits_a_path_segment_by_segment() {
        for (pattern, path, fitting) in [
            ("app/**/page.tsx", "app/page.tsx", true),
            ("app/**/page.tsx", "app/board/[id]/page.tsx", true),
            ("app/**/page.tsx", "src/app/page.tsx", false),
            ("app/**/page.tsx", "app/board/homepage.tsx", false),
            ("**/versions/*.py", "versions/a1_first.py", true),
            ("**/versions/*.py", "src/demo/versions/a1_first.py", true),
            ("**/versions/*.py", "src/demo/versions/deep/a1.py", false),
            ("**/*.stories.tsx", "src/Button.stories.tsx", true),
            ("**/*.stories.tsx", "src/Button.tsx", false),
            ("@storybook/*", "@storybook/react", true),
            ("@storybook/*", "storybook", false),
            ("next", "next", true),
            ("next", "next-auth", false),
        ] {
            assert_eq!(matches(pattern, path), fitting, "{pattern} over {path}");
        }
    }

    #[test]
    fn a_pattern_s_braces_write_out_each_choice() {
        assert_eq!(
            alternatives("{,src/}app/{page,route}.{ts,tsx}"),
            [
                "app/page.ts",
                "app/page.tsx",
                "app/route.ts",
                "app/route.tsx",
                "src/app/page.ts",
                "src/app/page.tsx",
                "src/app/route.ts",
                "src/app/route.tsx",
            ]
        );
        assert_eq!(alternatives("plain/path.py"), ["plain/path.py"]);
    }
}
