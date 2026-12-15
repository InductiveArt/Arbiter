use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;

use crate::logic::core::pack::Pack;
use crate::logic::core::repository::Repo;

pub const RECORD: &str = ".arbiter/conventions.toml";

// What one library reads by its own rule: the packages whose declaration
// brings it into a unit, and the files it then reads, by their place there.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Convention {
    declared: Vec<String>,
    files: Vec<String>,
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
        format!(
            "convention {} {} {} reads {}",
            self.language,
            self.library,
            self.convention.declared.join(" "),
            self.convention.files.join(" ")
        )
    }
}

// The record whole, or how it fails to parse; no record states nothing.
pub fn recorded(root: &Path) -> Result<Vec<Recorded>, String> {
    let Ok(text) = fs::read_to_string(root.join(RECORD)) else {
        return Ok(Vec::new());
    };
    let languages: BTreeMap<String, Libraries> =
        toml::from_str(&text).map_err(|error| error.message().to_string())?;
    let line_of = |header: String| {
        text.lines()
            .position(|line| line.replace([' ', '"'], "") == header)
            .map_or(0, |at| at + 1)
    };
    let mut stated = Vec::new();
    for (language, libraries) in languages {
        for (library, convention) in libraries {
            stated.push(Recorded {
                line: line_of(format!("[{language}.{library}]")),
                language: language.clone(),
                library,
                convention,
            });
        }
    }
    Ok(stated)
}

// Every file a library reads by convention, the conventions each pack ships
// and the ones the repository records alike: a root, since the library calls
// what the file offers and no import names it. A record that does not parse
// roots nothing.
pub fn roots(packs: &[Box<dyn Pack>], root: &Path, repo: &Repo) -> Vec<PathBuf> {
    let recorded = recorded(root).unwrap_or_default();
    let mut found = Vec::new();
    for pack in packs {
        let declared = pack.declared(root, repo);
        let shipped: Libraries =
            toml::from_str(pack.conventions()).expect("a pack's conventions parse");
        let stated = recorded
            .iter()
            .filter(|stated| stated.language == pack.label())
            .map(|stated| &stated.convention);
        for convention in shipped.values().chain(stated) {
            found.extend(rooted(convention, &declared, repo));
        }
    }
    found
}

// The files one convention roots: those sitting where it says, in a unit
// whose manifest declares its library.
pub fn rooted(
    convention: &Convention,
    declared: &HashMap<usize, HashSet<String>>,
    repo: &Repo,
) -> Vec<PathBuf> {
    let declares = |names: &HashSet<String>| {
        convention
            .declared
            .iter()
            .any(|pattern| names.iter().any(|name| matches(pattern, name)))
    };
    let brought: HashSet<usize> = declared
        .iter()
        .filter(|(_, names)| declares(names))
        .map(|(unit, _)| *unit)
        .collect();
    if brought.is_empty() {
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
        brought.contains(&unit) && read.iter().any(|pattern| matches(pattern, &inside))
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
