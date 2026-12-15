use std::collections::HashMap;
use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;

use crate::logic::core::definition::Def;
use crate::logic::core::edge::Edge;
use crate::logic::core::repository::Repo;
use crate::logic::packs::typescript::paths::contract;
use crate::logic::packs::typescript::reading::Forward;
use crate::logic::packs::typescript::reading::Reading;
use crate::logic::packs::typescript::routes::manifest_routes;

// Each import read to the definitions it reaches: where its specifier leads,
// passing through every barrel; a generated module answers for the contract
// it was generated from.
pub fn edges(
    readings: &[Reading],
    mine: usize,
    defs: &[Def],
    root: &Path,
    repo: &Repo,
) -> Vec<Edge> {
    let routes = manifest_routes(root, repo);
    // Each name a barrel forwards, with the file it takes it from.
    let mut barrels: HashMap<&Path, Vec<(&Forward, PathBuf)>> = HashMap::new();
    for reading in readings {
        for forward in &reading.forwards {
            if let Some(target) = routes.lead(&reading.file, &forward.from).file() {
                let barrel = barrels.entry(reading.file.as_path()).or_default();
                barrel.push((forward, target));
            }
        }
    }
    let mut offered: HashMap<&Path, Vec<usize>> = HashMap::new();
    for (index, def) in defs.iter().enumerate().filter(|(_, def)| def.pack == mine) {
        offered.entry(&def.file).or_default().push(index);
    }
    let defaults: HashMap<&Path, &str> = readings
        .iter()
        .filter_map(|reading| Some((reading.file.as_path(), reading.default.as_deref()?)))
        .collect();
    let modules = Modules {
        defs,
        offered,
        defaults,
        barrels,
    };
    let mut edges = Vec::new();
    for (file, from, name, line) in readings.iter().flat_map(|reading| {
        reading
            .imports
            .iter()
            .map(move |import| (&reading.file, &import.from, &import.name, &import.line))
    }) {
        // A generated module answers for the contract it was generated from, so a
        // name taken from one reaches the matching definition in the proto file.
        if let Some(contract) = contract(from) {
            let ending = format!("/{contract}.proto");
            for (index, def) in defs.iter().enumerate() {
                if def.name == *name && def.file.to_string_lossy().ends_with(&ending) {
                    edges.push(Edge {
                        def: index,
                        file: file.clone(),
                        line: *line,
                        unit: repo.unit_of(file),
                    });
                }
            }
        }
        if let Some(entry) = routes.lead(file, from).file() {
            for index in modules.definitions(entry, name) {
                edges.push(Edge {
                    def: index,
                    file: file.clone(),
                    line: *line,
                    unit: repo.unit_of(file),
                });
            }
        }
    }
    edges
}

// What every module of the repository offers, by its file.
struct Modules<'graph> {
    defs: &'graph [Def],
    offered: HashMap<&'graph Path, Vec<usize>>,
    defaults: HashMap<&'graph Path, &'graph str>,
    barrels: HashMap<&'graph Path, Vec<(&'graph Forward, PathBuf)>>,
}

impl Modules<'_> {
    // The definitions a name reaches from an entry, passing through every
    // barrel under the name each takes it by.
    fn definitions(&self, entry: PathBuf, name: &str) -> Vec<usize> {
        let mut queue = vec![(entry, name.to_string())];
        let mut seen = HashSet::new();
        let mut found = Vec::new();
        while let Some((file, name)) = queue.pop() {
            if !seen.insert((file.clone(), name.clone())) {
                continue;
            }
            let wanted = match name.as_str() {
                "default" => self.defaults.get(file.as_path()).copied(),
                name => Some(name),
            };
            let offered = self.offered.get(file.as_path()).into_iter().flatten();
            found.extend(offered.copied().filter(|index| {
                wanted.is_some_and(|wanted| wanted == "*" || self.defs[*index].name == wanted)
            }));
            for (forward, target) in self.barrels.get(file.as_path()).into_iter().flatten() {
                if let Some(taken) = taken(forward, &name) {
                    queue.push((target.clone(), taken.to_string()));
                }
            }
        }
        found
    }
}

// The name a re-export asks its module for when its own file is asked for one:
// nothing when it forwards another, and never the default by a bare star.
fn taken<'name>(forward: &'name Forward, name: &'name str) -> Option<&'name str> {
    match forward.offered.as_str() {
        "*" => (name != "default").then_some(name),
        offered => (name == "*" || name == offered).then_some(forward.name.as_str()),
    }
}
