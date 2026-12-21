use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::logic::core::user_record::Broken;
use crate::logic::core::user_record::UserRecord;

// The declared unit graph, the user's: which units may use which, and which
// serve users outside the repository.
pub const DECLARATIONS: UserRecord<Units> = UserRecord::at(
    ".arbiter/units.toml",
    "the declared boundaries cannot be read",
);

// What one unit's entry says. A field left out binds nothing.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Declaration {
    pub visibility: Option<Vec<String>>,
    pub deps: Option<Vec<String>>,
    // Who the unit's surface serves outside the repository, where anyone.
    pub published: Option<String>,
    // The same two consents for a folder or a file of the unit, by its path.
    #[serde(default)]
    pub inner: BTreeMap<String, Inner>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inner {
    pub visibility: Option<Vec<String>>,
    pub deps: Option<Vec<String>>,
}

// The record whole: each unit's declaration under the unit's name.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Units {
    #[serde(default)]
    units: BTreeMap<String, Declaration>,
}

// Every unit's declaration by the unit's name, none where no record is
// written.
pub fn declared(root: &Path) -> Result<BTreeMap<String, Declaration>, Broken> {
    Ok(DECLARATIONS.read(root)?.form.units)
}

// An exact unit path, or a folder and star covering every unit below it.
pub fn fits(pattern: &str, unit: &str) -> bool {
    if pattern == "*" {
        return true;
    }
    match pattern.strip_suffix("/*") {
        Some(base) => unit == base || unit.starts_with(&format!("{base}/")),
        None => unit == pattern,
    }
}
