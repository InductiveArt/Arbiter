use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

// What a gate is asked to judge of the folder listed: the checks whose
// results stand on a file at or under the path, given from the listed
// folder, the empty path asking for every check; and the store a result
// kept for a check not asked for answers from, none where the gate reads
// no store.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Scope {
    pub path: PathBuf,
    pub store: Option<PathBuf>,
}

impl Scope {
    // Whether a result standing on the files, each by its path from the
    // listed folder, is asked for.
    pub fn asks<'files>(&self, mut files: impl Iterator<Item = &'files Path>) -> bool {
        self.path.as_os_str().is_empty() || files.any(|file| file.starts_with(&self.path))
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
                store: None,
            };
            scope.asks(files.iter().map(Path::new))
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
}
