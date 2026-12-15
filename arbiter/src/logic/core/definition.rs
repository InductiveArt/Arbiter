use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

// A name a file defines, as reading it gives the name: its line, whether the
// file itself uses it, by naming it away from that line or by handing it to
// what will call it, and the marks it carries, each decorator or attribute
// as written.
#[derive(Serialize, Deserialize)]
pub struct Definition {
    pub name: String,
    pub line: usize,
    pub self_used: bool,
    pub marks: Vec<String>,
}

// A definition placed in the graph: its file, its unit, and the pack that read it.
#[derive(Clone, Serialize, Deserialize)]
pub struct Def {
    pub name: String,
    pub file: PathBuf,
    pub line: usize,
    pub unit: usize,
    pub pack: usize,
    // Whether the defining file itself uses the symbol, or a library its
    // unit declares takes it by a mark.
    pub self_used: bool,
    pub marks: Vec<String>,
}
