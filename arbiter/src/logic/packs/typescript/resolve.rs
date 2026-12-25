use std::collections::HashMap;
use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;

use crate::logic::core::contracts::Contracts;
use crate::logic::core::definition::Def;
use crate::logic::core::edge::Edge;
use crate::logic::core::repository::Repo;
use crate::logic::packs::typescript::reading::Forward;
use crate::logic::packs::typescript::reading::Reading;
use crate::logic::packs::typescript::routes::manifest_routes;
use crate::logic::packs::typescript::routes::Routes;

// Each import read to the definitions it reaches: where its specifier leads,
// passing through every barrel.
pub fn edges(
    readings: &[Reading],
    mine: usize,
    defs: &[Def],
    root: &Path,
    repo: &Repo,
) -> Vec<Edge> {
    let routes = manifest_routes(root, repo);
    let mut offered: HashMap<&Path, Vec<(&str, usize)>> = HashMap::new();
    for (index, def) in defs.iter().enumerate().filter(|(_, def)| def.pack == mine) {
        let names = offered.entry(&def.file).or_default();
        names.push((def.name.as_str(), index));
    }
    let modules = Modules::of(readings, &routes, offered, Contracts::of(defs));
    let mut edges = Vec::new();
    for (file, from, name, line) in readings.iter().flat_map(|reading| {
        reading
            .imports
            .iter()
            .map(move |import| (&reading.file, &import.from, &import.name, &import.line))
    }) {
        if let Some(entry) = routes.lead(file, from).file() {
            for index in modules.definitions(entry, name) {
                edges.push(Edge::used(index, file, *line, repo));
            }
        }
    }
    edges
}

// What every module of the repository offers, by its file. A definition is
// a place in a list its asker keeps: the graph's for an edge, a law's own
// for what only that law reads.
pub struct Modules<'graph> {
    // Each definition a file holds, by its name.
    offered: HashMap<&'graph Path, Vec<(&'graph str, usize)>>,
    defaults: HashMap<&'graph Path, &'graph str>,
    // Each name a barrel forwards, with the file it takes it from.
    barrels: HashMap<&'graph Path, Vec<(&'graph Forward, PathBuf)>>,
    // The contract each generated file was written from, by the path its head
    // names.
    generated: HashMap<&'graph Path, &'graph str>,
    contracts: Contracts<'graph>,
}

impl<'graph> Modules<'graph> {
    pub fn of(
        readings: &'graph [Reading],
        routes: &Routes,
        offered: HashMap<&'graph Path, Vec<(&'graph str, usize)>>,
        contracts: Contracts<'graph>,
    ) -> Modules<'graph> {
        let mut barrels: HashMap<&Path, Vec<(&Forward, PathBuf)>> = HashMap::new();
        for reading in readings {
            for forward in &reading.forwards {
                if let Some(target) = routes.lead(&reading.file, &forward.from).file() {
                    let barrel = barrels.entry(reading.file.as_path()).or_default();
                    barrel.push((forward, target));
                }
            }
        }
        let defaults = readings
            .iter()
            .filter_map(|reading| Some((reading.file.as_path(), reading.default.as_deref()?)))
            .collect();
        let generated = readings
            .iter()
            .filter_map(|reading| Some((reading.file.as_path(), reading.contract.as_deref()?)))
            .collect();
        Modules {
            offered,
            defaults,
            barrels,
            generated,
            contracts,
        }
    }

    // The definitions a name reaches from an entry, passing through every
    // barrel under the name each takes it by; a star reaches each one there.
    pub fn definitions(&self, entry: PathBuf, name: &str) -> Vec<usize> {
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
            let own: Vec<usize> = offered
                .filter(|(name, _)| wanted.is_some_and(|wanted| wanted == "*" || *name == wanted))
                .map(|(_, place)| *place)
                .collect();
            // A generated script may write out less than it offers: it holds no
            // type, and may build every name as it runs. Its contract is the
            // one place such a name is written.
            let contract = self.generated.get(file.as_path());
            if let Some(contract) = contract.filter(|_| own.is_empty()) {
                match wanted {
                    Some("*") => {
                        let held = self.contracts.definitions(contract);
                        found.extend(held.into_iter().map(|(place, _)| place));
                    }
                    Some(name) => found.extend(self.contracts.named(contract, name)),
                    None => {}
                }
            }
            found.extend(own);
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
