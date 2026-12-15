use std::collections::HashMap;
use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;

use crate::logic::core::paths::normalized;
use crate::logic::core::repository::Repo;
use crate::logic::packs::typescript::aliases::closest;
use crate::logic::packs::typescript::aliases::Alias;
use crate::logic::packs::typescript::compiler_paths;
use crate::logic::packs::typescript::language::MANIFEST;
use crate::logic::packs::typescript::language::OUTPUT;
use crate::logic::packs::typescript::paths::existing;

pub struct Routes<'repo> {
    pub names: HashMap<String, PathBuf>,
    // Wildcard routes kept as written, the star standing for one span of a specifier.
    pub patterns: Vec<String>,
    // Each package of the repository by its name, with its folder.
    pub packages: HashMap<String, PathBuf>,
    // Every route name a manifest writes, kept even when no repository file answers
    // it, since a route pointing at built output is declared all the same.
    pub declared: HashSet<String>,
    // Every file an exports route names: the declared surface of its unit. An
    // imports alias is inside routing and blesses nothing.
    pub surfaces: HashSet<PathBuf>,
    // The surfaces a manifest wrote a route for, as opposed to the imputed
    // src/index fallback: only a written route is the user's declaration to hold.
    pub written: HashSet<PathBuf>,
    // The aliases each manifest's imports declare, and those each compiler
    // configuration does, by the folder they are declared for.
    subpaths: HashMap<PathBuf, Vec<Alias>>,
    compiled: HashMap<PathBuf, Vec<Alias>>,
    present: HashSet<&'repo PathBuf>,
}

// What a specifier names, with the file of this repository it leads to: a
// place, by a path or an alias for one, or a package, by its name.
pub enum Lead {
    Place(Option<PathBuf>),
    Package(Option<PathBuf>),
}

impl Lead {
    pub fn file(self) -> Option<PathBuf> {
        match self {
            Lead::Place(file) | Lead::Package(file) => file,
        }
    }
}

impl Routes<'_> {
    // Where a specifier written in a file leads, as the compiler follows it. A
    // package of the repository is that package under whatever alias spells it.
    pub fn lead(&self, file: &Path, from: &str) -> Lead {
        if from.starts_with('.') {
            let folder = file.parent().unwrap_or(Path::new(""));
            return Lead::Place(self.found(&folder.join(from)));
        }
        if let Some(entry) = self.names.get(from) {
            return Lead::Package(Some(entry.clone()));
        }
        let mut aliased = false;
        for declared in [&self.compiled, &self.subpaths] {
            let aliases = nearest(declared, file);
            if let Some((alias, span)) = closest(aliases, from) {
                let leads = alias.leads(span);
                if let Some(target) = leads.iter().find_map(|place| self.found(place)) {
                    return Lead::Place(Some(target));
                }
                // An alias admitting every specifier says nothing of this one.
                aliased |= alias.pattern != "*";
            }
        }
        if aliased || from.starts_with('#') {
            Lead::Place(None)
        } else {
            Lead::Package(None)
        }
    }

    fn found(&self, place: &Path) -> Option<PathBuf> {
        existing(&normalized(place), &self.present)
    }
}

// The aliases declared closest above a file, which alone hold for it.
fn nearest<'routes>(
    declared: &'routes HashMap<PathBuf, Vec<Alias>>,
    file: &Path,
) -> &'routes [Alias] {
    file.ancestors()
        .skip(1)
        .find_map(|folder| declared.get(folder))
        .map_or(&[], Vec::as_slice)
}

// Where each workspace package enters, read from the package.json manifests,
// and where each alias leads, read from them and from the compiler's
// configurations.
pub fn manifest_routes<'repo>(root: &Path, repo: &'repo Repo) -> Routes<'repo> {
    let mut routes = Routes {
        names: HashMap::new(),
        patterns: Vec::new(),
        packages: HashMap::new(),
        declared: HashSet::new(),
        surfaces: HashSet::new(),
        written: HashSet::new(),
        subpaths: HashMap::new(),
        compiled: HashMap::new(),
        present: repo.files.iter().collect(),
    };
    for manifest in &repo.manifests {
        if manifest.file_name().is_none_or(|name| name != MANIFEST) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(root.join(manifest)) else {
            continue;
        };
        let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let folder = manifest.parent().unwrap_or(Path::new("")).to_path_buf();
        if let Some(name) = parsed.get("name").and_then(serde_json::Value::as_str) {
            routes.packages.insert(name.to_string(), folder.clone());
            for (route, path) in exported(name, &parsed) {
                if route.contains('*') {
                    routes.patterns.push(route);
                    continue;
                }
                routes.declared.insert(route.clone());
                // A route whose conditions all point at built output enters the
                // source it is built from: beside the output folder, under src, or
                // by the route's own name, the way the bare name falls back to
                // src/index.
                let sub = route
                    .strip_prefix(name)
                    .and_then(|rest| rest.strip_prefix('/'))
                    .unwrap_or("index");
                let built = normalized(Path::new(&path));
                let inside = built.strip_prefix(OUTPUT).unwrap_or(&built);
                let entry = [
                    folder.join(&path),
                    folder.join(inside),
                    folder.join("src").join(inside),
                    folder.join("src").join(sub),
                ]
                .iter()
                .find_map(|place| routes.found(place));
                if let Some(entry) = entry {
                    routes.surfaces.insert(entry.clone());
                    routes.written.insert(entry.clone());
                    routes.names.insert(route, entry);
                }
            }
            if !routes.names.contains_key(name) {
                if let Some(entry) = routes.found(&folder.join("src/index")) {
                    routes.surfaces.insert(entry.clone());
                    routes.names.insert(name.to_string(), entry);
                }
            }
        }
        let imports = parsed.get("imports").and_then(serde_json::Value::as_object);
        let subpaths = imports
            .into_iter()
            .flatten()
            .filter_map(|(pattern, target)| {
                Some(Alias {
                    pattern: pattern.clone(),
                    places: vec![folder.join(condition_source(target)?)],
                })
            });
        routes.subpaths.insert(folder.clone(), subpaths.collect());
    }
    for config in &repo.files {
        if config
            .file_name()
            .is_some_and(|name| name == compiler_paths::CONFIG)
        {
            let aliases = compiler_paths::aliases(config, root, &routes.packages);
            let folder = config.parent().unwrap_or(Path::new(""));
            routes.compiled.insert(folder.to_path_buf(), aliases);
        }
    }
    routes
}

// Every route the manifest exports with the file it enters, the source condition
// first, since that is the file in the repository.
fn exported(name: &str, parsed: &serde_json::Value) -> Vec<(String, String)> {
    let mut found = Vec::new();
    if let Some(exports) = parsed.get("exports") {
        if let Some(map) = exports.as_object() {
            if map.keys().any(|key| key.starts_with('.')) {
                for (key, value) in map {
                    let Some(path) = condition_source(value) else {
                        continue;
                    };
                    let route = if key == "." {
                        name.to_string()
                    } else {
                        format!("{name}/{}", key.trim_start_matches("./"))
                    };
                    found.push((route, path));
                }
                return found;
            }
        }
        if let Some(path) = condition_source(exports) {
            found.push((name.to_string(), path));
            return found;
        }
    }
    if let Some(main) = parsed.get("main").and_then(serde_json::Value::as_str) {
        found.push((name.to_string(), main.to_string()));
    }
    found
}

fn condition_source(value: &serde_json::Value) -> Option<String> {
    if let Some(path) = value.as_str() {
        return Some(path.to_string());
    }
    for condition in ["source", "import", "default"] {
        if let Some(path) = value.get(condition).and_then(serde_json::Value::as_str) {
            return Some(path.to_string());
        }
    }
    None
}
