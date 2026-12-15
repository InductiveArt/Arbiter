use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::PathBuf;

use serde::Deserialize;

use crate::logic::core::repository::Repo;

// What one library reads by its own rule: the packages whose declaration
// brings it into a unit, and the files it then reads, by their place there.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Convention {
    declared: Vec<String>,
    files: Vec<String>,
}

// Every file a library reads by convention in a unit declaring it: a root,
// since the library calls what the file offers and no import names it.
pub fn roots(
    conventions: &str,
    declared: &HashMap<usize, &HashSet<String>>,
    repo: &Repo,
) -> Vec<PathBuf> {
    let conventions: BTreeMap<String, Convention> =
        toml::from_str(conventions).expect("a pack's conventions parse");
    let mut read: HashMap<usize, Vec<String>> = HashMap::new();
    for convention in conventions.values() {
        for (unit, names) in declared {
            let brought = convention
                .declared
                .iter()
                .any(|pattern| names.iter().any(|name| matches(pattern, name)));
            if brought {
                let files = convention
                    .files
                    .iter()
                    .flat_map(|files| alternatives(files));
                read.entry(*unit).or_default().extend(files);
            }
        }
    }
    if read.is_empty() {
        return Vec::new();
    }
    let rooted = |file: &&PathBuf| {
        let unit = repo.unit_of(file);
        let inside = file.strip_prefix(&repo.units[unit].path).unwrap_or(file);
        let inside = inside.to_string_lossy();
        read.get(&unit)
            .is_some_and(|patterns| patterns.iter().any(|pattern| matches(pattern, &inside)))
    };
    repo.files.iter().filter(rooted).cloned().collect()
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
