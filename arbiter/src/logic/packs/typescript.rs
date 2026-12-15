mod aliases;
mod compiler_paths;
mod import_shape;
mod language;
mod laws;
mod licenses;
mod lockfiles;
mod mend;
mod packages;
mod paths;
mod read;
mod reading;
mod resolve;
mod routes;
mod surfaces;

use std::collections::HashMap;
use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;

use crate::domain::finding::Finding;
use crate::logic::core::definition::Def;
use crate::logic::core::definition::Definition;
use crate::logic::core::edge::Edge;
use crate::logic::core::language::Language;
use crate::logic::core::reader::Reader;
use crate::logic::core::repository::Repo;
use crate::logic::core::stance::Stances;
use crate::logic::core::suppression::Suppression;
use crate::logic::core::trees;
use crate::logic::packs::typescript::reading::Reading;

// The TypeScript language as the pack contracts ask for it: what it is,
// how it reads one file, and what it makes of its readings.
pub struct TypeScript;

impl Language for TypeScript {
    fn stances(&self) -> &'static Stances {
        &language::STANCES
    }

    fn label(&self) -> &'static str {
        language::LABEL
    }

    fn handles(&self, name: &str) -> bool {
        language::handles(name) || language::scripted(name)
    }

    fn manifest(&self) -> Option<&'static str> {
        Some(language::MANIFEST)
    }

    fn adapter(&self) -> Option<&'static str> {
        Some(language::ADAPTER)
    }

    fn configs(&self) -> &'static [(&'static str, &'static str)] {
        language::CONFIGS
    }

    fn dials(&self, home: &Path, folder: &Path) -> Option<(Vec<Finding>, Vec<String>)> {
        Some(laws::dials(home, folder))
    }

    fn shapes(&self, file: &Path, source: &str) -> Vec<trees::Shape> {
        if language::scripted(&file.to_string_lossy()) {
            return Vec::new();
        }
        trees::shapes(&language::grammar(file), source)
    }

    fn roots(&self, _root: &Path, _repo: &Repo) -> Vec<PathBuf> {
        Vec::new()
    }

    fn conventions(&self) -> &'static str {
        language::CONVENTIONS
    }

    fn declared(&self, root: &Path, repo: &Repo) -> HashMap<usize, HashSet<String>> {
        packages::declared_packages(root, repo)
            .into_iter()
            .map(|(unit, entry)| (unit, entry.dev))
            .collect()
    }

    fn outputs(&self) -> &'static [&'static str] {
        language::OUTPUTS
    }

    fn axioms(&self) -> &'static [&'static str] {
        language::AXIOMS
    }

    fn licenses(&self, root: &Path, repo: &Repo) -> Vec<(PathBuf, String, String)> {
        licenses::licenses(root, repo)
    }

    fn lockfiles(&self) -> &'static [&'static str] {
        language::LOCKFILES
    }

    fn locked(&self, name: &str, text: &str) -> Vec<(String, String)> {
        lockfiles::locked(name, text)
    }

    fn generated(&self, name: &str) -> bool {
        language::generated(name)
    }

    fn mend(&self, root: &Path, repo: &Repo) -> Vec<String> {
        mend::mend(root, repo)
    }
}

impl Reader for TypeScript {
    type Reading = Reading;

    fn read(&self, file: &Path, source: &str, surface: bool) -> Option<(Reading, Vec<Definition>)> {
        read::read(file, source, surface)
    }

    fn resolve(
        &self,
        readings: &[Reading],
        mine: usize,
        defs: &[Def],
        root: &Path,
        repo: &Repo,
    ) -> Vec<Edge> {
        resolve::edges(readings, mine, defs, root, repo)
    }

    fn laws(&self, readings: &[Reading], root: &Path, repo: &Repo) -> Vec<Finding> {
        laws::instances(readings, root, repo)
    }

    fn suppressions(&self, readings: &[Reading]) -> Vec<Suppression> {
        readings
            .iter()
            .flat_map(|reading| reading.suppressions.iter().cloned())
            .collect()
    }
}
