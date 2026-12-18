use std::fs;
use std::path::Path;

// The declared unit graph, the user's: which units may use which, and which
// serve users outside the repository.
pub const DECLARATIONS: &str = ".arbiter/units.toml";

// Every unit's declaration by the unit's name; none where the record is
// absent or does not parse.
pub fn declared(root: &Path) -> toml::value::Table {
    fs::read_to_string(root.join(DECLARATIONS))
        .ok()
        .and_then(|text| text.parse::<toml::Value>().ok())
        .and_then(|parsed| parsed.get("units").and_then(toml::Value::as_table).cloned())
        .unwrap_or_default()
}

// Whether a unit's declaration publishes it: its surface serves users the
// repository cannot see, and the value written says who they are.
pub fn published(units: &toml::value::Table, name: &str) -> bool {
    units
        .get(name)
        .and_then(|declaration| declaration.get("published"))
        .is_some_and(toml::Value::is_str)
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
