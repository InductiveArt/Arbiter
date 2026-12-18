use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

// A directive in the code that quiets a rule, as the ledger counts it.
#[derive(Clone, Serialize, Deserialize)]
pub struct Suppression {
    pub file: PathBuf,
    pub line: usize,
    // The directive as written, which with the file is the entry's identity:
    // a line number moves with every edit above it, so it never identifies.
    pub text: String,
    // Whether it quiets more than one named rule, which is refused, never recorded.
    pub blanket: bool,
}

impl Suppression {
    // A directive as it is written at a line of a file, and whether it
    // quiets more than one named rule.
    pub fn written(file: &Path, line: usize, text: String, blanket: bool) -> Self {
        Suppression {
            file: file.to_path_buf(),
            line,
            text,
            blanket,
        }
    }
}
