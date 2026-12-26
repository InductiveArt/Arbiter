use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

use crate::domain::ecosystem::Config;
use crate::domain::file::File;

// The word a program is handed the folder of its config files by.
pub const PACK: &str = "{pack}";

// The variable a setup is handed the file it writes variables to by.
pub const HANDED: &str = "ARBITER_ENVIRONMENT_VARIABLES";

// The word a program is handed its staging folder by.
pub const STAGED: &str = "{staged}";

// One program to start: the name its run goes by in the record, the program
// with the words handed to it, the folder it is started in, by its absolute
// path, the config files handed to it, written where a word holding `{pack}`
// points once it starts, and, when its run stands for a fact about files, the
// digest of those files, so a run over other files is another value: a
// unit's input cone for a tool run in it; and the variables it is started
// with, such as the environment it runs in; the folders it and what it
// starts find programs in ahead of the machine's own, where the environments
// around it link theirs; and the programs its run starts
// in turn, each handed to it as arbiter's own runs are handed theirs. A word
// holding `{staged}` is given an empty folder of the run's own, and every
// file the program leaves there is told with how it ended. Where the program
// needs a system brought up first, the words setting it up and the words
// tearing it down: the setup is started before the program and the teardown
// after it, whatever happened, each in the same folder with the same
// variables, found as the program is, and the setup hands the two that follow more variables by
// writing `NAME=value` lines to the file `ARBITER_ENVIRONMENT_VARIABLES`
// names.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Subprocess {
    pub name: String,
    pub program: String,
    pub arguments: Vec<String>,
    pub folder: PathBuf,
    pub configs: Vec<Config>,
    pub cone: Option<String>,
    #[serde(default)]
    pub variables: BTreeMap<String, String>,
    #[serde(default)]
    pub ahead: Vec<PathBuf>,
    #[serde(default)]
    pub starts: Vec<String>,
    #[serde(default)]
    pub setup: Vec<String>,
    #[serde(default)]
    pub teardown: Vec<String>,
}

impl Subprocess {
    // Whether a word hands the program a staging folder.
    pub fn stages(&self) -> bool {
        self.arguments.iter().any(|word| word.contains(STAGED))
    }

    // The program with each config handed to it naming the files generators
    // wrote under its folder, given by their absolute paths. They are asked
    // for only when a config holds a line for them.
    pub fn naming(mut self, generated: &dyn Fn() -> Vec<PathBuf>) -> Subprocess {
        if self.configs.iter().any(Config::names_generated) {
            let generated = generated();
            self.configs = self
                .configs
                .iter()
                .map(|config| config.naming(&generated))
                .collect();
        }
        self
    }
}

// How one program ended, all it printed, held as text so the value reads
// back whole wherever it is handed, a byte that is not UTF-8 read as the
// replacement character, and every file it left in its staging folder: each
// by its path from that folder, its size and the digest of its content, in
// the order of their paths. A run replayed from the cache tells the files
// without holding them, so a later read compares by digest.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubprocessExit {
    pub code: Option<i32>,
    pub signal: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub staged: Vec<File>,
}

impl SubprocessExit {
    pub fn exited_with_zero(&self) -> bool {
        self.code == Some(0)
    }

    pub fn ended(&self, program: &str) -> String {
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
