mod language;
mod laws;
mod layout;
mod manifest;
mod mend;
mod module_files;
mod read;
mod reading;
mod resolve;
mod use_tree;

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
use crate::logic::packs::rust::reading::Reading;

// The Rust language as the pack contracts ask for it: what it is, how it
// reads one file, and what it makes of its readings.
pub struct Rust;

impl Language for Rust {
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

    fn dials(&self, home: &Path, folder: &Path) -> Option<(Vec<Finding>, Vec<String>)> {
        Some((laws::dials(home, folder), Vec::new()))
    }

    fn mend(&self, root: &Path, repo: &Repo) -> Vec<String> {
        mend::mend(root, repo)
    }

    fn shapes(&self, _file: &Path, source: &str) -> Vec<trees::Shape> {
        trees::shapes(&language::grammar(), source)
    }

    fn roots(&self, _root: &Path, repo: &Repo) -> Vec<PathBuf> {
        language::roots(repo)
    }

    fn conventions(&self) -> &'static str {
        language::CONVENTIONS
    }

    fn declared(&self, root: &Path, repo: &Repo) -> HashMap<usize, HashSet<String>> {
        manifest::declared_crates(root, repo)
            .into_iter()
            .map(|(unit, crates)| (unit, crates.taken.into_keys().collect()))
            .collect()
    }

    fn outputs(&self) -> &'static [&'static str] {
        language::OUTPUTS
    }

    fn axioms(&self) -> &'static [&'static str] {
        language::AXIOMS
    }

    fn lockfiles(&self) -> &'static [&'static str] {
        language::LOCKFILES
    }

    fn epoch(&self, version: &str) -> String {
        language::epoch(version)
    }
}

impl Reader for Rust {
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
