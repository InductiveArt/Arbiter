use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

use crate::logic::core::definition::Def;
use crate::logic::core::repository::Repo;

// One use of a definition: the definition by its place in the graph, and the
// file, line and unit using it.
#[derive(Clone, Serialize, Deserialize)]
pub struct Edge {
    pub def: usize,
    pub file: PathBuf,
    pub line: usize,
    pub unit: usize,
    // The generated definition using its contract here, by its place in the
    // graph: nobody wrote this use, so it weighs what the uses of that
    // definition weigh.
    #[serde(default)]
    pub carried: Option<usize>,
}

impl Edge {
    // A definition used from a line of a file, in the unit the repository
    // places that file in.
    pub fn used(def: usize, file: &Path, line: usize, repo: &Repo) -> Self {
        Edge {
            def,
            file: file.to_path_buf(),
            line,
            unit: repo.unit_of(file),
            carried: None,
        }
    }

    // A definition of a contract used by a generated definition standing
    // for it, where that one stands.
    pub fn carried(def: usize, from: usize, defs: &[Def]) -> Self {
        let generated = &defs[from];
        Edge {
            def,
            file: generated.file.clone(),
            line: generated.line,
            unit: generated.unit,
            carried: Some(from),
        }
    }
}
