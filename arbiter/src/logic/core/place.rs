use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

// A place a file reaches by path from where it stands, as its language reads
// it: how many folders above the file's own, the names down from there, and
// whether a tail no literal spells follows, so anything under the place may
// be meant. It is told from the file's folder, never from the repository, so
// a file read once reads the same wherever it sits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub line: usize,
    pub up: usize,
    pub down: Vec<String>,
    pub open: bool,
}

impl Place {
    // The path reached from the file, told from the repository; none where
    // it leaves the repository.
    pub fn reached_from(&self, file: &Path) -> Option<PathBuf> {
        let above = file.parent()?.ancestors().nth(self.up)?;
        Some(above.join(self.down.iter().collect::<PathBuf>()))
    }
}

// Where a path stands while an expression building it is read: at the file
// itself, or at a place told from the file's folder.
#[derive(Clone, Debug, PartialEq)]
pub struct Reach {
    file: bool,
    up: usize,
    down: Vec<String>,
    open: bool,
}

impl Reach {
    // The file being read.
    pub fn file() -> Reach {
        Reach {
            file: true,
            up: 0,
            down: Vec::new(),
            open: false,
        }
    }

    // The folder so many above: a file's first is its own folder. Under a
    // tail nothing spells, what was reached stays what may be meant.
    pub fn above(mut self, mut times: usize) -> Reach {
        if self.open {
            return self;
        }
        if self.file && times > 0 {
            self.file = false;
            times -= 1;
        }
        for _ in 0..times {
            if self.down.pop().is_none() {
                self.up += 1;
            }
        }
        self
    }

    // The path joined below, each `..` of it a folder above; a path nothing
    // spells leaves anything under the place meant.
    pub fn below(mut self, path: Option<&str>) -> Reach {
        let Some(path) = path else {
            self.open = true;
            return self;
        };
        for name in path.split('/') {
            self = match name {
                "" | "." => self,
                ".." => self.above(1),
                _ if self.open => self,
                name => {
                    self.file = false;
                    self.down.push(name.to_string());
                    self
                }
            };
        }
        self
    }

    // The place reached, as read at a line: none for the file itself, and
    // none where no name says what is reached, a folder above alone being
    // what paths are told from far more often than read.
    pub fn at(self, line: usize) -> Option<Place> {
        (!self.file && !self.down.is_empty()).then_some(Place {
            line,
            up: self.up,
            down: self.down,
            open: self.open,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::path::PathBuf;

    use super::Reach;

    fn reached(reach: Reach, file: &str) -> Option<(PathBuf, bool)> {
        let place = reach.at(1)?;
        Some((place.reached_from(Path::new(file))?, place.open))
    }

    #[test]
    fn a_place_is_told_from_the_file_s_folder_and_read_from_wherever_the_file_sits() {
        let sdk = Reach::file().above(3).below(Some("sdk/src"));
        assert_eq!(
            reached(sdk.clone(), "system/cli/tests/conftest.py"),
            Some((PathBuf::from("system/sdk/src"), false))
        );
        assert_eq!(
            reached(sdk, "cli/tests/conftest.py"),
            Some((PathBuf::from("sdk/src"), false)),
            "the same reading, the file one folder higher"
        );
        assert_eq!(
            reached(
                Reach::file().above(1).below(Some("../../web/./lock.json")),
                "system/cli/tests/conftest.py"
            ),
            Some((PathBuf::from("system/web/lock.json"), false)),
            "a `..` is a folder above, wherever it is written"
        );
        assert_eq!(
            reached(
                Reach::file().above(1).below(Some("data")).above(1),
                "a/b.py"
            ),
            None,
            "back at the folder, nothing is named"
        );
    }

    #[test]
    fn a_tail_nothing_spells_leaves_anything_under_the_place_meant() {
        let open = Reach::file().above(2).below(Some("tables")).below(None);
        assert_eq!(
            reached(open.clone().below(Some("x.csv")).above(1), "a/b/c.py"),
            Some((PathBuf::from("a/tables"), true))
        );
        assert_eq!(reached(Reach::file(), "a/b.py"), None, "the file itself");
        assert_eq!(
            reached(Reach::file().above(4).below(Some("x")), "a/b.py"),
            None,
            "above the repository"
        );
    }
}
