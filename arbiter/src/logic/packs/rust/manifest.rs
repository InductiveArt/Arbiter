use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;

use crate::logic::core::paths::normalized;
use crate::logic::core::repository::Repo;
use crate::logic::packs::rust::language::MANIFEST;

// Each unit's manifest with the crates it takes in, by the name a path enters
// each through, dashed, which is how crates are published. Cargo already
// refuses a dev-dependency outside tests, so the tables stay one set; the
// package's own name stays apart.
pub struct Crates {
    pub manifest: PathBuf,
    pub own: Option<String>,
    // The name a path enters the library by: the package's, unless the
    // manifest gives the library one of its own.
    pub crate_name: Option<String>,
    pub taken: HashMap<String, Taken>,
    // The file the library is rooted at, and each other crate's, where the
    // manifest names one.
    pub library: Option<PathBuf>,
    pub targets: Vec<PathBuf>,
}

// A crate a manifest takes in: the key its table declares it under, and its
// folder when it is taken by path.
#[derive(Clone)]
pub struct Taken {
    pub key: String,
    pub folder: Option<PathBuf>,
}

pub fn declared_crates(root: &Path, repo: &Repo) -> HashMap<usize, Crates> {
    let mut declared: HashMap<usize, Crates> = HashMap::new();
    for manifest in &repo.manifests {
        if manifest.file_name().is_none_or(|name| name != MANIFEST) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(root.join(manifest)) else {
            continue;
        };
        let Ok(parsed) = text.parse::<toml::Value>() else {
            continue;
        };
        let folder = manifest.parent().unwrap_or(Path::new(""));
        let inherited = workspace_paths(root, folder);
        let entry = declared
            .entry(repo.unit_of(manifest))
            .or_insert_with(|| Crates {
                manifest: manifest.clone(),
                own: None,
                crate_name: None,
                taken: HashMap::new(),
                library: None,
                targets: Vec::new(),
            });
        let rooted = |target: &toml::Value| Some(folder.join(target.get("path")?.as_str()?));
        entry.library = parsed.get("lib").and_then(rooted);
        entry.targets = ["bin", "example", "test", "bench"]
            .iter()
            .filter_map(|kind| parsed.get(kind)?.as_array())
            .flatten()
            .filter_map(rooted)
            .collect();
        if let Some(own) = table_at(&parsed, "package").and_then(|package| package.get("name")) {
            if let Some(own) = own.as_str() {
                entry.own = Some(own.replace('_', "-"));
            }
        }
        let named = table_at(&parsed, "lib").and_then(|library| library.get("name")?.as_str());
        entry.crate_name = named
            .map(|name| name.replace('_', "-"))
            .or_else(|| entry.own.clone());
        for (_, table) in dependency_tables(&parsed) {
            for (name, spec) in table {
                let found = match spec.get("workspace") {
                    Some(_) => inherited.get(name).cloned(),
                    None => path_of(folder, spec),
                };
                let key = name.replace('_', "-");
                let taken = entry
                    .taken
                    .entry(key.clone())
                    .or_insert(Taken { key, folder: None });
                taken.folder = found.or(taken.folder.take());
            }
        }
    }
    entered_by_library(declared, repo)
}

// Each crate under the name a path enters it through: one taken by its
// package's name goes by its library's, and one the manifest renames keeps the
// name it was given.
fn entered_by_library(mut declared: HashMap<usize, Crates>, repo: &Repo) -> HashMap<usize, Crates> {
    let named: HashMap<PathBuf, (String, String)> = declared
        .iter()
        .filter_map(|(unit, entry)| {
            let names = (entry.own.clone()?, entry.crate_name.clone()?);
            Some((repo.units[*unit].path.clone(), names))
        })
        .collect();
    for entry in declared.values_mut() {
        entry.taken = std::mem::take(&mut entry.taken)
            .into_iter()
            .map(
                |(name, taken)| match taken.folder.as_ref().and_then(|folder| named.get(folder)) {
                    Some((package, library)) if *package == name => (library.clone(), taken),
                    _ => (name, taken),
                },
            )
            .collect();
    }
    declared
}

// Every table of a manifest that takes crates in, by its path: the package's
// own, those one target alone builds with, and the workspace's.
pub fn dependency_tables(parsed: &toml::Value) -> Vec<(String, &toml::Table)> {
    let kinds = ["dependencies", "dev-dependencies", "build-dependencies"];
    let mut tables: Vec<(String, &toml::Table)> = kinds
        .iter()
        .chain(&["workspace.dependencies"])
        .filter_map(|path| Some((path.to_string(), table_at(parsed, path)?)))
        .collect();
    for (target, held) in table_at(parsed, "target").into_iter().flatten() {
        for kind in kinds {
            if let Some(table) = table_at(held, kind) {
                tables.push((format!("target.{target}.{kind}"), table));
            }
        }
    }
    tables
}

// The folder of each crate the workspace around a folder takes by path, which
// a member inherits by the crate's name alone.
fn workspace_paths(root: &Path, folder: &Path) -> HashMap<String, PathBuf> {
    folder
        .ancestors()
        .find_map(|above| {
            let text = std::fs::read_to_string(root.join(above).join(MANIFEST)).ok()?;
            let parsed = text.parse::<toml::Value>().ok()?;
            parsed.get("workspace")?;
            let taken = table_at(&parsed, "workspace.dependencies").map(|table| {
                table
                    .iter()
                    .filter_map(|(name, spec)| Some((name.clone(), path_of(above, spec)?)))
                    .collect()
            });
            Some(taken.unwrap_or_default())
        })
        .unwrap_or_default()
}

fn path_of(folder: &Path, spec: &toml::Value) -> Option<PathBuf> {
    Some(normalized(&folder.join(spec.get("path")?.as_str()?)))
}

pub fn table_at<'manifest>(
    parsed: &'manifest toml::Value,
    path: &str,
) -> Option<&'manifest toml::Table> {
    let mut value = parsed;
    for part in path.split('.') {
        value = value.get(part)?;
    }
    value.as_table()
}
