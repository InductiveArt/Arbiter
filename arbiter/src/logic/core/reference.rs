use std::path::PathBuf;

use program_runner::subprocess::Subprocess;

// One reference the user's signature records through a program: what it
// records, as the line telling it says, the file by its path from the root,
// and the program writing it. The language only says what to run: whoever
// signs runs it.
pub struct Reference {
    pub what: String,
    pub file: PathBuf,
    pub subprocess: Subprocess,
}
