use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

use crate::logic::core::violation::Violation;

// What the infra pack read from one manifest: each image it pulls by tag,
// and each name a comment gives that nothing in it carries.
#[derive(Default, Serialize, Deserialize)]
pub struct Reading {
    pub file: PathBuf,
    pub violations: Vec<Violation>,
}
