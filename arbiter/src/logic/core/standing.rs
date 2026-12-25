use std::path::Path;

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
    // Read for what it uses and judged by nothing: it offers no name, no
    // finding lands in it and no measure counts it. What a generator wrote
    // stands so in every language, its contract being the surface.
    Unjudged,
}

impl Standing {
    // How a file of a language stands in its repository.
    pub fn of(file: &Path, source: &str, language: &dyn Language, repo: &Repo) -> Standing {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        if marked(source) || language.unjudged(&name) {
            Standing::Unjudged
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

    // Whether what the file defines enters the graph.
    pub fn offers(self) -> bool {
        self != Standing::Unjudged
    }
}
