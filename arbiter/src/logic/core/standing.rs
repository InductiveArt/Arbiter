use std::path::Path;

use crate::logic::core::generated::contract;
use crate::logic::core::generated::marked;
use crate::logic::core::language::Language;
use crate::logic::core::repository::Repo;

// How a file stands in the graph, which tells its reader what to keep of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    // Held to every law of its language; what it defines lives by being used.
    Source,
    // A test or a root: what it defines is called from outside the
    // repository, so it lives without a user, and a file of the repository
    // may still reach it. It is held to the laws a test is held to.
    Rooted,
    // What a generator wrote and defines there: a file of the repository may
    // reach it, and no person deletes a part of it or answers for what it
    // says, so it lives without a user and no law or measure is held to it.
    Generated,
    // Read for what it uses alone, and held to nothing: it offers no name.
    // What a generator wrote from a contract stands so, the contract being
    // the surface.
    Unjudged,
}

impl Standing {
    // How a file of a language stands in its repository.
    pub fn of(file: &Path, source: &str, language: &dyn Language, repo: &Repo) -> Standing {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        if language.unjudged(&name) || contract(source).is_some() {
            Standing::Unjudged
        } else if marked(source) {
            Standing::Generated
        } else if repo.rooted(file) {
            Standing::Rooted
        } else {
            Standing::Source
        }
    }

    // Whether the file is held to the laws its language holds source to.
    pub fn judged(self) -> bool {
        self == Standing::Source
    }

    // Whether anything the file says is held against whoever wrote it: a
    // finding, a suppression, a measure.
    pub fn held(self) -> bool {
        matches!(self, Standing::Source | Standing::Rooted)
    }

    // Whether what the file defines enters the graph.
    pub fn offers(self) -> bool {
        self != Standing::Unjudged
    }
}
