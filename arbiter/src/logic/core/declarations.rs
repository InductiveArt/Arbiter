use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;
use toml::Spanned;

use crate::logic::core::user_record::Broken;
use crate::logic::core::user_record::UserRecord;

// The declared unit graph, the user's: which units may use which, which
// serve users outside the repository, and which hold tests the gate cannot
// run.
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
    // What the unit's tests need outside the tree, where they are not
    // hermetic: the gate holds their code to the bar and runs none of them.
    pub non_hermetic_tests: Option<Spanned<String>>,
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

// A unit whose tests the gate does not run, by the user's word: what they
// need outside the tree, and the line the record says so on.
pub struct NonHermetic {
    pub unit: String,
    pub needs: String,
    pub line: usize,
}

impl NonHermetic {
    // The identity the reference absorbs: the written decision, never a line
    // number alone, which moves with every edit above it.
    pub fn identity(&self) -> String {
        format!("non_hermetic_tests {} {}", self.unit, self.needs)
    }
}

// Every unit the record says holds tests that are not hermetic, none where
// no record is written.
pub fn non_hermetic(root: &Path) -> Result<Vec<NonHermetic>, Broken> {
    let written = DECLARATIONS.read(root)?;
    let said = written.form.units.iter().filter_map(|(unit, declaration)| {
        let needs = declaration.non_hermetic_tests.as_ref()?;
        Some(NonHermetic {
            unit: unit.clone(),
            needs: needs.get_ref().clone(),
            line: written.lines.at(needs.span().start),
        })
    });
    Ok(said.collect())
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
