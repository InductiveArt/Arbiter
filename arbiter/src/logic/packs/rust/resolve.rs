use std::collections::HashMap;
use std::collections::HashSet;
use std::collections::VecDeque;
use std::path::Path;
use std::path::PathBuf;

use crate::logic::core::definition::Def;
use crate::logic::core::edge::Edge;
use crate::logic::core::repository::Repo;
use crate::logic::packs::rust::layout::Package;
use crate::logic::packs::rust::manifest::declared_crates;
use crate::logic::packs::rust::manifest::Crates;
use crate::logic::packs::rust::module_files::module_files;
use crate::logic::packs::rust::reading::Reading;

// Each use read to the definitions it reaches: in a module of its own crate,
// in a crate of the repository its manifest takes by path, or in the contract
// a module of generated code answers for.
pub fn edges(
    readings: &[Reading],
    mine: usize,
    defs: &[Def],
    root: &Path,
    repo: &Repo,
) -> Vec<Edge> {
    let declared = declared_crates(root, repo);
    let packages = packages(&declared, repo);
    let mut defined: HashMap<(&Path, &str), Vec<usize>> = HashMap::new();
    for (index, def) in defs.iter().enumerate() {
        if def.pack == mine {
            defined
                .entry((def.file.as_path(), def.name.as_str()))
                .or_default()
                .push(index);
        }
    }
    let modules = Modules {
        readings: readings
            .iter()
            .map(|reading| (reading.file.as_path(), reading))
            .collect(),
        crates: repository_crates(&declared, &packages),
        packages: &packages,
        defined,
        contracts: contracts(readings),
        contracted: contracted(defs),
        defs,
        repo,
    };
    let mut edges = Vec::new();
    for reading in readings {
        for used in &reading.uses {
            let mut seen = HashSet::new();
            for def in modules.definitions(reading, &used.module, &used.name, &mut seen) {
                // A path back into its own file, as an inline module writes, is no edge.
                if defs[def].file != reading.file {
                    edges.push(Edge::used(def, &reading.file, used.line, repo));
                }
            }
        }
    }
    edges
}

// Each file asked for a name on one walk, a module's name ending in colons:
// asked once, since modules may take names from each other.
type Seen<'graph> = HashSet<(&'graph Path, String)>;

// What every module of the repository offers by name.
struct Modules<'graph> {
    readings: HashMap<&'graph Path, &'graph Reading>,
    packages: &'graph [Package],
    crates: HashMap<usize, HashMap<&'graph str, &'graph Package>>,
    defined: HashMap<(&'graph Path, &'graph str), Vec<usize>>,
    contracts: HashMap<&'graph Path, PathBuf>,
    contracted: HashMap<&'graph str, Vec<usize>>,
    defs: &'graph [Def],
    repo: &'graph Repo,
}

impl<'graph> Modules<'graph> {
    // The definitions a name reaches in the module a file names: the module's
    // own, or those of the files it takes in whole and of the modules it takes
    // the name from.
    fn definitions(
        &self,
        reading: &'graph Reading,
        module: &str,
        name: &str,
        seen: &mut Seen<'graph>,
    ) -> Vec<usize> {
        let mut found = Vec::new();
        let mut holders = VecDeque::from(self.holders(reading, module, seen));
        while let Some(holder) = holders.pop_front() {
            if !seen.insert((&holder.file, name.to_string())) {
                continue;
            }
            let own = self.own(&holder.file, name);
            if !own.is_empty() {
                found.extend(own);
                continue;
            }
            let included = holder.includes.iter();
            holders.extend(included.filter_map(|file| self.readings.get(file.as_path())));
            for path in forwards(holder, name) {
                if let Some((from, taken)) = path.rsplit_once("::") {
                    found.extend(self.definitions(holder, from, taken, seen));
                }
            }
        }
        found
    }

    // The files holding the module a path names: those its path spells, or
    // those of the module the one above it takes the name from.
    fn holders(
        &self,
        reading: &'graph Reading,
        module: &str,
        seen: &mut Seen<'graph>,
    ) -> Vec<&'graph Reading> {
        let unit = self.repo.unit_of(&reading.file);
        let spelled: Vec<&Reading> = module_files(
            &reading.file,
            module,
            &self.packages[unit],
            &reading.imports,
            self.crates.get(&unit),
        )
        .iter()
        .filter_map(|file| self.readings.get(file.as_path()).copied())
        .collect();
        let Some((above, last)) = module.rsplit_once("::") else {
            return spelled;
        };
        if !spelled.is_empty() {
            return spelled;
        }
        let mut found = Vec::new();
        for holder in self.holders(reading, above, seen) {
            if seen.insert((&holder.file, format!("{last}::"))) {
                for path in forwards(holder, last) {
                    found.extend(self.holders(holder, &path, seen));
                }
            }
        }
        found
    }

    // What a file defines under a name, itself or in the contract it answers for.
    fn own(&self, file: &Path, name: &str) -> Vec<usize> {
        let own = self.defined.get(&(file, name)).into_iter().flatten();
        let contract = self.contracts.get(file).into_iter().flat_map(|package| {
            let named = self.contracted.get(name).into_iter().flatten();
            named.filter(move |def| {
                self.defs[**def]
                    .file
                    .parent()
                    .is_some_and(|folder| folder.ends_with(package))
            })
        });
        own.chain(contract).copied().collect()
    }
}

// The paths a file takes a name from: where it imports the name, and each
// module it takes every name of.
fn forwards(reading: &Reading, name: &str) -> Vec<String> {
    let imported = reading
        .imports
        .iter()
        .filter(|import| import.name == name)
        .map(|import| import.path.clone());
    let starred = reading.globs.iter().map(|glob| format!("{glob}::{name}"));
    imported.chain(starred).collect()
}

// Each unit as its manifest lays it out, in the order the units stand.
fn packages(declared: &HashMap<usize, Crates>, repo: &Repo) -> Vec<Package> {
    repo.units
        .iter()
        .enumerate()
        .map(|(unit, found)| {
            let entry = declared.get(&unit);
            Package {
                folder: found.path.clone(),
                library: entry.and_then(|entry| entry.library.clone()),
                targets: entry.map(|entry| entry.targets.clone()).unwrap_or_default(),
            }
        })
        .collect()
}

// The crates each unit reaches inside this repository by name: its own, and
// each its manifest takes by path, under the name it takes it by. A crate
// taken from a registry is a release, compiled from no source here.
fn repository_crates<'graph>(
    declared: &'graph HashMap<usize, Crates>,
    packages: &'graph [Package],
) -> HashMap<usize, HashMap<&'graph str, &'graph Package>> {
    let homes: HashMap<&Path, &Package> = declared
        .keys()
        .map(|unit| (packages[*unit].folder.as_path(), &packages[*unit]))
        .collect();
    declared
        .iter()
        .map(|(unit, entry)| {
            let own = entry.crate_name.iter().map(|name| (name, &packages[*unit]));
            let taken = entry
                .taken
                .iter()
                .filter_map(|(name, taken)| Some((name, *homes.get(taken.folder.as_deref()?)?)));
            let reached = own.chain(taken);
            (
                *unit,
                reached.map(|(name, home)| (name.as_str(), home)).collect(),
            )
        })
        .collect()
}

// A module taking in what a generator wrote answers for the contract it was
// generated from, as a generated module does in every language: the
// generated file is named for the contract's package, and the package's
// definitions sit in the folder its name spells.
fn contracts(readings: &[Reading]) -> HashMap<&Path, PathBuf> {
    let generated: HashSet<&Path> = readings
        .iter()
        .filter(|reading| reading.generated)
        .map(|reading| reading.file.as_path())
        .collect();
    readings
        .iter()
        .filter(|reading| !reading.generated)
        .flat_map(|reading| {
            reading
                .includes
                .iter()
                .filter(|taken| generated.contains(taken.as_path()))
                .filter_map(|taken| {
                    let named = taken.file_name()?.to_string_lossy();
                    let package = named.strip_suffix(".rs")?;
                    Some((reading.file.as_path(), package.split('.').collect()))
                })
        })
        .collect()
}

// Each name a contract defines, with its definitions.
fn contracted(defs: &[Def]) -> HashMap<&str, Vec<usize>> {
    let mut contracted: HashMap<&str, Vec<usize>> = HashMap::new();
    for (index, def) in defs.iter().enumerate() {
        if def
            .file
            .extension()
            .is_some_and(|extension| extension == "proto")
        {
            contracted.entry(def.name.as_str()).or_default().push(index);
        }
    }
    contracted
}
