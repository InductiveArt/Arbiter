use std::collections::BTreeMap;
use std::path::Path;

use crate::domain::ecosystem::Ecosystem;
use program_runner::config::Config;
use program_runner::subprocess::Subprocess;
use program_runner::subprocess::PACK;

// How a tool is started from the words its record writes: the program, the
// arguments handed to it, and the configs of its ecosystem when a word points
// at them.
pub struct ToolRun {
    pub program: String,
    pub arguments: Vec<String>,
    pub configs: Vec<Config>,
}

impl ToolRun {
    // None when the words name no program.
    pub fn of(words: &[String], ecosystem: &Ecosystem) -> Option<ToolRun> {
        let (program, arguments) = words.split_first()?;
        let pointed = words.iter().any(|word| word.contains(PACK));
        Some(ToolRun {
            program: program.clone(),
            arguments: arguments.to_vec(),
            configs: if pointed {
                ecosystem.configs.clone()
            } else {
                Vec::new()
            },
        })
    }

    // The tool started in the folder, told from the repository, under the
    // name, over the cone when its run stands for a fact about the cone's
    // files.
    pub fn subprocess(&self, name: String, folder: &Path, cone: Option<&str>) -> Subprocess {
        Subprocess {
            name,
            program: self.program.clone(),
            arguments: self.arguments.clone(),
            folder: folder.to_path_buf(),
            configs: self.configs.clone(),
            generated: Vec::new(),
            cone: cone.map(str::to_string),
            variables: BTreeMap::new(),
            ahead: Vec::new(),
            starts: Vec::new(),
            setup: Vec::new(),
            teardown: Vec::new(),
            workers: None,
            runs_tests: false,
        }
    }
}
