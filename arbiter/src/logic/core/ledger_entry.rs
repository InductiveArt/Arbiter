use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

use crate::logic::core::word::Word;

// One word the user wrote, as the ledger counts it: its form, and where it
// is written.
#[derive(Clone, Serialize, Deserialize)]
pub struct LedgerEntry {
    pub word: Word,
    pub file: PathBuf,
    pub line: usize,
    // The decision as written, which with the file is the entry's identity:
    // a line number moves with every edit above it, so it never identifies.
    pub text: String,
}

impl LedgerEntry {
    pub fn written(word: Word, file: &Path, line: usize, text: String) -> Self {
        LedgerEntry {
            word,
            file: file.to_path_buf(),
            line,
            text,
        }
    }
}
