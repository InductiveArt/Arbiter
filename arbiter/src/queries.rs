pub mod clones;
pub mod deps;
pub mod draft;
pub mod query;
pub mod references;

use crate::queries::clones::clones_query;
use crate::queries::deps::deps_query;
use crate::queries::query::Query;
use crate::queries::references::references_query;

// Every query find answers by name, listed one by one so a search for its
// name lands on its file.
pub fn all() -> Vec<Query> {
    vec![clones_query(), deps_query(), references_query()]
}
