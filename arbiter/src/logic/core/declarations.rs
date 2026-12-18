use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::Deserialize;

// The declared unit graph, the user's: which units may use which, and which
// serve users outside the repository.
pub const DECLARATIONS: &str = ".arbiter/units.toml";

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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    #[serde(default)]
    units: BTreeMap<String, Declaration>,
}

// A record that does not read: the line the trouble is written on, none
// where the parser names no place, and what the parser says of it.
pub struct Broken {
    pub line: usize,
    pub reason: String,
}

// Every unit's declaration by the unit's name, none where no record is
// written. The record is held to its form as it enters: a key it does not
// know or a value of the wrong type breaks the read.
pub fn declared(root: &Path) -> Result<BTreeMap<String, Declaration>, Broken> {
    let Ok(text) = fs::read_to_string(root.join(DECLARATIONS)) else {
        return Ok(BTreeMap::new());
    };
    match toml::from_str::<Record>(&text) {
        Ok(record) => Ok(record.units),
        Err(error) => Err(Broken {
            line: error
                .span()
                .map_or(0, |span| text[..span.start].lines().count().max(1)),
            reason: error.message().to_string(),
        }),
    }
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
