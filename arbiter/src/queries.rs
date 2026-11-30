pub mod deps;
pub mod fallout;
pub mod query;
pub mod rhymes;
pub mod tangles;

use crate::queries::deps::deps_query;
use crate::queries::fallout::fallout_query;
use crate::queries::query::Query;
use crate::queries::rhymes::rhymes_query;
use crate::queries::tangles::tangles_query;

// Every query find answers by name, listed one by one so a search for its
// name lands on its file.
pub fn all() -> Vec<Query> {
    vec![
        deps_query(),
        fallout_query(),
        rhymes_query(),
        tangles_query(),
    ]
}
