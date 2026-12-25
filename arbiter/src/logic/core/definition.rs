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

impl Definition {
    // A name read at its line, used by the file itself when one of the
    // file's mentions names it away from that line.
    pub fn read(name: String, line: usize, mentions: &[(String, usize)]) -> Definition {
        let self_used = mentions
            .iter()
            .any(|(mentioned, at)| *mentioned == name && *at != line);
        Definition {
            name,
            line,
            self_used,
            marks: Vec::new(),
        }
    }
}

// A definition placed in the graph: its file, its unit, and the pack that read it.
#[derive(Clone, Serialize, Deserialize)]
pub struct Def {
    pub name: String,
    pub file: PathBuf,
    pub line: usize,
    pub unit: usize,
    pub pack: usize,
    // Whether the symbol lives without a user: its own file uses it, a
    // library its unit declares takes it by a mark, or a generator wrote it.
    pub self_used: bool,
    pub marks: Vec<String>,
}

impl Def {
    pub fn placed(read: Definition, file: PathBuf, unit: usize, pack: usize) -> Def {
        Def {
            name: read.name,
            file,
            line: read.line,
            unit,
            pack,
            self_used: read.self_used,
            marks: read.marks,
        }
    }
}
