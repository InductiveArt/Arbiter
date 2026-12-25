use std::collections::HashMap;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::Path;

use crate::logic::core::contracts::Contracts;
use crate::logic::core::definition::Def;
use crate::logic::core::edge::Edge;
use crate::logic::core::repository::Repo;
use crate::logic::packs::python::distributions::standard;
use crate::logic::packs::python::modules::beside;
use crate::logic::packs::python::modules::dotted;
use crate::logic::packs::python::modules::is_module_file;
use crate::logic::packs::python::modules::parted;
use crate::logic::packs::python::reading::Reading;

// Each name read off a module to the definitions it reaches: a name an import
// takes, then each one a dotted chain reaches through the module its first
// name stands for.
pub fn edges(readings: &[Reading], mine: usize, defs: &[Def], repo: &Repo) -> Vec<Edge> {
    let mut defined: HashMap<(&Path, &str), Vec<usize>> = HashMap::new();
    for (index, def) in defs.iter().enumerate().filter(|(_, def)| def.pack == mine) {
        let key = (def.file.as_path(), def.name.as_str());
        defined.entry(key).or_default().push(index);
    }
    let modules = Modules::of(readings, defined, Contracts::of(defs));
    let mut edges = Vec::new();
    for reading in readings {
        let mut reached = |found: Vec<usize>, line: usize| {
            edges.extend(
                found
                    .into_iter()
                    .map(|def| Edge::used(def, &reading.file, line, repo)),
            );
        };
        for import in &reading.imports {
            let found =
                modules.definitions(reading, &import.module, &import.name, &mut HashSet::new());
            reached(found, import.line);
        }
        let bound: HashMap<&str, &str> = reading
            .bindings
            .iter()
            .map(|binding| (binding.name.as_str(), binding.path.as_str()))
            .collect();
        for chain in &reading.chains {
            let mut names = chain.chain.split('.').map(str::trim);
            let Some(path) = names.next().and_then(|first| bound.get(first)) else {
                continue;
            };
            // Each name after the first, with the module before it; the longest
            // piece naming a module owns the name after it.
            let mut module = path.to_string();
            let mut steps = Vec::new();
            for name in names {
                let next = dotted(&module, name);
                steps.push((module, name));
                module = next;
            }
            let found = steps.iter().rev().find_map(|(module, name)| {
                let found = modules.definitions(reading, module, name, &mut HashSet::new());
                (!found.is_empty()).then_some(found)
            });
            reached(found.unwrap_or_default(), chain.line);
        }
    }
    edges
}

// What every module of the repository offers by name. A definition is a
// place in a list its asker keeps: the graph's for an edge, a law's own for
// what only that law reads.
pub struct Modules<'graph> {
    // Each file's reading, by the last segment of the module it is.
    readings: HashMap<&'graph str, Vec<&'graph Reading>>,
    // Each folder an init file makes a package of.
    packages: HashSet<&'graph Path>,
    // Each definition, by its file and its name.
    defined: HashMap<(&'graph Path, &'graph str), Vec<usize>>,
    // What a generated module is written from.
    contracts: Contracts<'graph>,
}

impl<'graph> Modules<'graph> {
    pub fn of(
        readings: &'graph [Reading],
        defined: HashMap<(&'graph Path, &'graph str), Vec<usize>>,
        contracts: Contracts<'graph>,
    ) -> Modules<'graph> {
        let mut modules = Modules {
            readings: HashMap::new(),
            packages: HashSet::new(),
            defined,
            contracts,
        };
        for reading in readings {
            if let Some(last) = last_segment(&reading.file) {
                modules.readings.entry(last).or_default().push(reading);
            }
            if reading.file.ends_with("__init__.py") {
                modules.packages.extend(reading.file.parent());
            }
        }
        modules
    }

    // The definitions a name reaches in a module as a file names it: the
    // module's own, those of its contract when it writes none, or those of
    // the modules it takes the name from. Each file is asked for a name once,
    // since modules may take names from each other.
    pub fn definitions(
        &self,
        reading: &Reading,
        module: &str,
        name: &str,
        seen: &mut HashSet<(&'graph Path, String)>,
    ) -> Vec<usize> {
        let mut found = Vec::new();
        for holder in self.holders(reading, module) {
            if !seen.insert((&holder.file, name.to_string())) {
                continue;
            }
            let mut own = self
                .defined
                .get(&(holder.file.as_path(), name))
                .cloned()
                .unwrap_or_default();
            // A generated module may write no class out and build each as it
            // runs. Its contract is the one place such a name is written.
            if let Some(contract) = holder.contract.as_ref().filter(|_| own.is_empty()) {
                own = self.contracts.named(contract, name);
            }
            if !own.is_empty() {
                found.extend(own);
                continue;
            }
            let bound = holder
                .bindings
                .iter()
                .filter(|binding| !binding.whole && binding.name == name)
                .filter_map(|binding| parted(&binding.path));
            let starred = holder
                .imports
                .iter()
                .filter(|import| import.name == "*")
                .map(|import| (import.module.as_str(), name));
            for (module, name) in bound.chain(starred) {
                found.extend(self.definitions(holder, module, name, seen));
            }
        }
        found
    }

    // The files a module named in a file can be.
    pub fn holders(&self, reading: &Reading, module: &str) -> Vec<&'graph Reading> {
        let place = beside(module, &reading.file);
        let last = match &place {
            Some(place) => place.file_name().and_then(OsStr::to_str),
            None => module.rsplit('.').next(),
        };
        let named = last.and_then(|last| self.readings.get(last));
        named
            .into_iter()
            .flatten()
            .filter(|holder| match &place {
                Some(place) => {
                    holder.file == place.with_extension("py")
                        || holder.file == place.join("__init__.py")
                }
                None => {
                    is_module_file(module, &holder.file)
                        && self.answers(module, &holder.file, &reading.file)
                }
            })
            .copied()
            .collect()
    }

    // Whether a file answers for a module before the standard library can: for
    // a name the library has too, only from a folder around the importer, where
    // Python looks first, and never from inside a package.
    fn answers(&self, module: &str, file: &Path, importer: &Path) -> bool {
        let mut names = module.split('.');
        if !names.next().is_some_and(standard) {
            return true;
        }
        let depth = 1 + names.count() + usize::from(file.ends_with("__init__.py"));
        file.ancestors()
            .nth(depth)
            .is_some_and(|root| importer.starts_with(root) && !self.packages.contains(root))
    }
}

// The last segment of the module a file is: a package's is its folder's name.
fn last_segment(file: &Path) -> Option<&str> {
    let stem = file.file_stem()?.to_str()?;
    if stem == "__init__" {
        return file.parent()?.file_name()?.to_str();
    }
    Some(stem)
}
