mod distributions;
mod language;
mod laws;
mod licenses;
mod modules;
mod read;
mod reading;
mod resolve;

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
use crate::logic::packs::python::reading::Reading;

// The Python language as the pack contracts ask for it: what it is, how it
// reads one file, and what it makes of its readings.
pub struct Python;

impl Language for Python {
    fn stances(&self) -> &'static Stances {
        &language::STANCES
    }

    fn label(&self) -> &'static str {
        language::LABEL
    }

    fn handles(&self, name: &str) -> bool {
        language::handles(name)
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
        Some((laws::dials(home, folder), Vec::new()))
    }

    fn shapes(&self, _file: &Path, source: &str) -> Vec<trees::Shape> {
        trees::shapes(&language::grammar(), source)
    }

    fn roots(&self, root: &Path, repo: &Repo) -> Vec<PathBuf> {
        modules::roots(root, repo)
    }

    fn conventions(&self) -> &'static str {
        language::CONVENTIONS
    }

    fn declared(&self, root: &Path, repo: &Repo) -> HashMap<usize, HashSet<String>> {
        distributions::declared_distributions(root, repo)
            .into_iter()
            .map(|(unit, entry)| (unit, entry.dev))
            .collect()
    }

    fn outputs(&self) -> &'static [&'static str] {
        language::OUTPUTS
    }

    fn generated(&self, name: &str) -> bool {
        language::generated(name)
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
}

impl Reader for Python {
    type Reading = Reading;

    fn read(&self, file: &Path, source: &str, surface: bool) -> Option<(Reading, Vec<Definition>)> {
        read::read(file, source, surface)
    }

    fn resolve(
        &self,
        readings: &[Reading],
        mine: usize,
        defs: &[Def],
        _root: &Path,
        repo: &Repo,
    ) -> Vec<Edge> {
        resolve::edges(readings, mine, defs, repo)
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
