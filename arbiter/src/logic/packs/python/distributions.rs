use std::collections::HashMap;
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::sync::LazyLock;

use serde::Deserialize;

use crate::logic::core::repository::Repo;
use crate::logic::packs::python::language::MANIFEST;

// The import names of the standard library, one per line.
const STDLIB: &str = include_str!("../../../../packs/python/stdlib.txt");

// The distribution of each module and program named otherwise than it is.
#[derive(Deserialize)]
struct Installed {
    imports: HashMap<String, String>,
    programs: HashMap<String, String>,
}

static INSTALLED: LazyLock<Installed> = LazyLock::new(|| {
    toml::from_str(include_str!("../../../../packs/python/distributions.toml"))
        .expect("the pack's record of distributions reads")
});

// Whether the standard library answers for a module's first name.
pub fn standard(top: &str) -> bool {
    static NAMES: LazyLock<HashSet<&str>> = LazyLock::new(|| STDLIB.lines().collect());
    NAMES.contains(top)
}

// Distribution names as PEP 503 reads them: lowercased, runs of separators as one dash.
pub fn normalized(name: &str) -> String {
    name.to_lowercase()
        .replace(['_', '.'], "-")
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<&str>>()
        .join("-")
}

// The distribution installing a module, by the first name of an import.
pub fn distribution_of_module(top: &str) -> String {
    normalized(INSTALLED.imports.get(top).map_or(top, String::as_str))
}

// The distribution installing a program, by the name a command gives it.
pub fn distribution_of_program(program: &str) -> String {
    normalized(
        INSTALLED
            .programs
            .get(program)
            .map_or(program, String::as_str),
    )
}

// One unit's declarations, the lists that ship kept apart from the dependency
// groups: a test import may lean on either, shipped code on the first alone.
#[derive(Default)]
pub struct Declared {
    pub manifest: PathBuf,
    // The distribution the unit is, as its manifest names it: what another
    // unit declares to use it, whatever its packages are called.
    pub name: Option<String>,
    pub shipped: HashSet<String>,
    pub dev: HashSet<String>,
}

pub fn declared_distributions(root: &Path, repo: &Repo) -> HashMap<usize, Declared> {
    let mut declared: HashMap<usize, Declared> = HashMap::new();
    for manifest in &repo.manifests {
        if manifest.file_name().is_none_or(|name| name != MANIFEST) {
            continue;
        }
        let Ok(text) = fs::read_to_string(root.join(manifest)) else {
            continue;
        };
        let Ok(parsed) = text.parse::<toml::Value>() else {
            continue;
        };
        let entry = declared.entry(repo.unit_of(manifest)).or_default();
        entry.manifest = manifest.clone();
        entry.name = parsed
            .get("project")
            .and_then(|project| project.get("name"))
            .and_then(toml::Value::as_str)
            .map(normalized);
        let mut ships: Vec<&toml::Value> = Vec::new();
        ships.extend(
            parsed
                .get("project")
                .and_then(|project| project.get("dependencies")),
        );
        if let Some(table) = parsed
            .get("project")
            .and_then(|project| project.get("optional-dependencies"))
            .and_then(toml::Value::as_table)
        {
            ships.extend(table.values());
        }
        for list in ships {
            for name in requirement_names(list) {
                entry.shipped.insert(name.clone());
                entry.dev.insert(name);
            }
        }
        if let Some(table) = parsed
            .get("dependency-groups")
            .and_then(toml::Value::as_table)
        {
            for list in table.values() {
                for name in requirement_names(list) {
                    entry.dev.insert(name);
                }
            }
        }
    }
    declared
}

fn requirement_names(list: &toml::Value) -> Vec<String> {
    let Some(entries) = list.as_array() else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(toml::Value::as_str)
        .map(|requirement| {
            let name: String = requirement
                .chars()
                .take_while(|part| part.is_ascii_alphanumeric() || matches!(part, '-' | '_' | '.'))
                .collect();
            normalized(&name)
        })
        .collect()
}

// PyPI treats hyphens, underscores and case as one name; so does this reading.
pub fn normalized_name(name: &str) -> String {
    name.to_lowercase().replace('-', "_")
}
