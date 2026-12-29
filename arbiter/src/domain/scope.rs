use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

// What a gate is asked to judge of the folder listed: the checks whose
// results stand on a file at or under the path, given from the listed
// folder, the empty path asking for every check; whether the runs of the
// units' tests are left out of them; whether only the checks a repair
// answers are planned at all, as before repairing; and the store a result kept for a check
// not asked for answers from, none where the gate reads no store.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Scope {
    pub path: PathBuf,
    #[serde(default)]
    pub without_tests: bool,
    #[serde(default)]
    pub only_repairable: bool,
    pub store: Option<PathBuf>,
}

impl Scope {
    // Whether a result is asked for: the result of a unit's tests or of any
    // other check, standing on the files, each by its path from the listed
    // folder.
    pub fn asks<'files>(
        &self,
        of_tests: bool,
        mut files: impl Iterator<Item = &'files Path>,
    ) -> bool {
        let left_out = self.without_tests && of_tests;
        let whole = self.path.as_os_str().is_empty();
        !left_out && (whole || files.any(|file| file.starts_with(&self.path)))
    }

    // What the gate is asked for short of every check, in the words a
    // verdict says it with. Nothing where every check is asked for.
    pub fn short_of_all(&self) -> String {
        let mut told = String::new();
        if !self.path.as_os_str().is_empty() {
            told.push_str(&format!(" within {}", self.path.display()));
        }
        if self.without_tests {
            told.push_str(" without tests");
        }
        told
    }

    // Which checks are not asked for, in the words a count of them is
    // followed by.
    pub fn left_out(&self) -> String {
        let within = !self.path.as_os_str().is_empty();
        let beyond = within.then(|| format!("beyond {}", self.path.display()));
        let tests = self.without_tests.then(|| "running tests".to_string());
        let told: Vec<String> = beyond.into_iter().chain(tests).collect();
        told.join(" or ")
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::path::PathBuf;

    use super::Scope;

    #[test]
    fn a_result_is_asked_for_when_a_file_it_stands_on_is_at_or_under_the_path_and_always_with_none()
    {
        let asks = |path: &str, files: &[&str]| {
            let scope = Scope {
                path: PathBuf::from(path),
                ..Scope::default()
            };
            scope.asks(true, files.iter().map(Path::new))
        };
        assert!(asks("libs/a", &["src/lib.rs", "libs/a/src/lib.rs"]));
        assert!(
            asks("libs/a/src/lib.rs", &["libs/a/src/lib.rs"]),
            "a file is a path too"
        );
        assert!(
            !asks("libs/a", &["libs/ab/src/lib.rs"]),
            "a folder is told by its whole name"
        );
        assert!(!asks("libs/a", &[]));
        assert!(asks("", &[]), "the whole folder asks for every result");
    }

    #[test]
    fn a_gate_without_tests_asks_for_every_other_result_and_says_what_it_leaves_out() {
        let scope = |path: &str, without_tests: bool| Scope {
            path: PathBuf::from(path),
            without_tests,
            only_repairable: false,
            store: None,
        };
        let within = || [Path::new("libs/a/src/lib.rs")].into_iter();
        assert!(!scope("", true).asks(true, within()));
        assert!(scope("", true).asks(false, within()));
        assert!(!scope("libs/a", true).asks(true, within()));
        assert!(
            !scope("libs/b", true).asks(false, within()),
            "a check beyond the path stays beyond it"
        );
        let told = |path: &str, without_tests: bool| {
            let scope = scope(path, without_tests);
            (scope.short_of_all(), scope.left_out())
        };
        let said = |short: &str, left: &str| (short.to_string(), left.to_string());
        assert_eq!(told("", false), said("", ""));
        assert_eq!(told("a", false), said(" within a", "beyond a"));
        assert_eq!(told("", true), said(" without tests", "running tests"));
        assert_eq!(
            told("a", true),
            said(" within a without tests", "beyond a or running tests")
        );
    }
}
