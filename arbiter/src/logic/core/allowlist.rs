use serde::Deserialize;

use crate::logic::core::user_record::UserRecord;

// The licenses third parties may carry, the user's policy.
pub const LICENSES: UserRecord<Allowlist> =
    UserRecord::at(".arbiter/licenses.toml", "the allowlist cannot be read");

// The record whole. No list is no policy yet, the seeded file's state; an
// empty list written out allows nothing.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Allowlist {
    pub allow: Option<Vec<String>>,
}
