use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

use serde::Deserialize;
use serde::Serialize;

use crate::config::Config;
use crate::file::File;
use crate::home::home;

// The word a program is handed the folder of its config files by.
pub const PACK: &str = "{pack}";

// The variable a setup is handed the file it writes variables to by.
pub const HANDED: &str = "ARBITER_ENVIRONMENT_VARIABLES";

// The word a program is handed its staging folder by.
pub const STAGED: &str = "{staged}";

// One program to start, told apart from any machine, so the same program over
// the same files is one value in every copy of a repository: the name its run
// goes by in the record, the program with the words handed to it, the folder
// it is started in, by its path from the repository, the config files handed
// to it, written where a word holding `{pack}` points once it starts, each
// then naming the files generators wrote, by their paths from the repository,
// where it has a line for them, and, when its run stands for a fact about
// files, the digest of those files, so a run over other files is another
// value: a unit's input cone for a tool run in it; and the variables it is
// started with, such as the environment it runs in; the folders it and what it starts find programs in ahead of the
// machine's own, where the environments around it link theirs, each variable
// and each such folder naming a folder of the machine's by the word the place
// gives a path; and the programs its run starts
// in turn, each handed to it as arbiter's own runs are handed theirs. A word
// holding `{staged}` is given an empty folder of the run's own, and every
// file the program leaves there is told with how it ended. Where the program
// needs a system brought up first, the words setting it up and the words
// tearing it down: the setup is started before the program and the teardown
// after it, whatever happened, each in the same folder with the same
// variables, found as the program is, and the setup hands the two that follow more variables by
// writing `NAME=value` lines to the file `ARBITER_ENVIRONMENT_VARIABLES`
// names. Where its words spread its run over workers, how many: the run is
// that many things at a time. And whether its run is the run of a unit's
// tests.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Subprocess {
    pub name: String,
    pub program: String,
    pub arguments: Vec<String>,
    pub folder: PathBuf,
    pub configs: Vec<Config>,
    #[serde(default)]
    pub generated: Vec<PathBuf>,
    pub cone: Option<String>,
    #[serde(default)]
    pub variables: BTreeMap<String, String>,
    #[serde(default)]
    pub ahead: Vec<String>,
    #[serde(default)]
    pub starts: Vec<String>,
    #[serde(default)]
    pub setup: Vec<String>,
    #[serde(default)]
    pub teardown: Vec<String>,
    #[serde(default)]
    pub workers: Option<NonZeroU32>,
    #[serde(default)]
    pub runs_tests: bool,
}

impl Subprocess {
    // The slots its run holds at least among those the gate runs programs
    // in: one a worker, and one where its words spread it over none.
    pub fn slots(&self) -> usize {
        let workers = self.workers.map_or(1, NonZeroU32::get);
        usize::try_from(workers).unwrap_or(usize::MAX)
    }

    // The file its run holds locked on this machine: the one place for a
    // system set up, since two set up at once would meet on its ports. A
    // program with no setup holds none.
    pub fn lock(&self) -> Option<PathBuf> {
        (!self.setup.is_empty()).then(|| home().join("setup.lock"))
    }

    // Whether a word hands the program a staging folder.
    pub fn stages(&self) -> bool {
        self.arguments.iter().any(|word| word.contains(STAGED))
    }

    // The program with the files generators wrote under its folder, given
    // by their paths from the repository, for its configs to name. They are
    // asked for only when a config holds a line for them.
    pub fn naming(mut self, generated: &dyn Fn() -> Vec<PathBuf>) -> Subprocess {
        if self.configs.iter().any(Config::names_generated) {
            self.generated = generated();
        }
        self
    }
}

// How one program ended, all it printed, held as text so the value reads
// back whole wherever it is handed, a byte that is not UTF-8 read as the
// replacement character, and every file it left in its staging folder: each
// by its path from that folder, its size and the digest of its content, in
// the order of their paths. A run replayed from the cache tells the files
// without holding them, so a later read compares by digest. It tells too
// where the repository stood when the program ran, as the disk resolves it:
// a run replayed where the repository stands elsewhere printed its paths
// from there. A program stopped because its run was told to stop never ended:
// it tells how long it had run, and what it had printed by then.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubprocessExit {
    pub code: Option<i32>,
    pub signal: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub staged: Vec<File>,
    pub repository: PathBuf,
    #[serde(default)]
    pub stopped_after: Option<Duration>,
}

impl SubprocessExit {
    // The exit as a repository standing in the folder given reads it: each
    // path the program printed in the repository it ran in, given from this
    // one. An exit of this very folder is read as it was printed.
    pub fn told_at(&self, repository: &Path) -> SubprocessExit {
        let from = self.repository.to_string_lossy();
        let to = repository.to_string_lossy();
        SubprocessExit {
            stdout: moved(&self.stdout, &from, &to),
            stderr: moved(&self.stderr, &from, &to),
            repository: repository.to_path_buf(),
            ..self.clone()
        }
    }

    pub fn exited_with_zero(&self) -> bool {
        self.code == Some(0) && self.stopped_after.is_none()
    }

    pub fn ended(&self, program: &str) -> String {
        if let Some(ran) = self.stopped_after {
            return format!(
                "{program} was stopped after {} s, before it ended",
                ran.as_secs()
            );
        }
        match (self.code, self.signal) {
            (Some(code), _) => format!("{program} exited with {code}"),
            (None, Some(signal)) => format!("{program} was ended by signal {signal}"),
            (None, None) => format!("{program} ended with no exit code"),
        }
    }

    // All the program printed, on both streams.
    pub fn printed(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }
}

// The text with each path in the folder `from` written in the folder `to`.
// The folder's path counts only where it is whole: not where a longer name
// goes on after it, nor where it ends a longer one. A text that names no
// folder to move from is left as written.
fn moved(text: &str, from: &str, to: &str) -> String {
    if from.is_empty() || from == to {
        return text.to_string();
    }
    let named = |character: char| character.is_alphanumeric() || "_-.".contains(character);
    let mut moved = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(from) {
        let (before, after) = (&rest[..at], &rest[at + from.len()..]);
        moved.push_str(before);
        let ends_longer = moved.chars().next_back().is_some_and(named);
        let goes_on = after.chars().next().is_some_and(named);
        moved.push_str(if ends_longer || goes_on { from } else { to });
        rest = after;
    }
    moved.push_str(rest);
    moved
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::path::PathBuf;

    use super::SubprocessExit;

    #[test]
    fn an_exit_is_read_where_another_copy_stands_with_each_path_it_printed_given_from_there() {
        let exit = SubprocessExit {
            code: Some(0),
            signal: None,
            stdout: "{\"root\":\"/work/copy/api/Cargo.toml\"}\n/work/copy\n".to_string(),
            stderr: "/work/copy-two/a.rs /work/copy.bak /home/work/copy/a.rs /work/copy/b.rs:3\n"
                .to_string(),
            staged: Vec::new(),
            repository: PathBuf::from("/work/copy"),
            stopped_after: None,
        };

        let read = exit.told_at(Path::new("/other/place"));

        assert_eq!(
            read.stdout,
            "{\"root\":\"/other/place/api/Cargo.toml\"}\n/other/place\n"
        );
        assert_eq!(
            read.stderr,
            "/work/copy-two/a.rs /work/copy.bak /home/work/copy/a.rs /other/place/b.rs:3\n",
            "a folder beside it, or one holding its path inside a longer one, is another folder"
        );
        assert_eq!(read.repository, Path::new("/other/place"));
        assert_eq!(exit.told_at(Path::new("/work/copy")), exit);
    }
}
