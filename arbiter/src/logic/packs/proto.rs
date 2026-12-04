mod buf;
mod contracts;
mod files;
mod generation;
mod language;
mod laws;
mod manifest;
mod read;
mod reading;
mod resolve;

use std::path::Path;
use std::path::PathBuf;

use crate::domain::file::File;
use crate::domain::finding::Finding;
use crate::logic::core::definition::Def;
use crate::logic::core::definition::Definition;
use crate::logic::core::drift::Drift;
use crate::logic::core::drift::DriftCheck;
use crate::logic::core::edge::Edge;
use crate::logic::core::language::Language;
use crate::logic::core::reader::Reader;
use crate::logic::core::reference::Reference;
use crate::logic::core::repository::Repo;
use crate::logic::core::stance::Stances;
use crate::logic::core::suppression::Suppression;
use crate::logic::packs::proto::reading::Reading;

// The contract language as the pack contracts ask for it: what it is, how
// it reads one contract, what it makes of its readings, and the code
// generated from the contracts held to them.
pub struct Proto;

impl Language for Proto {
    fn stances(&self) -> &'static Stances {
        &language::STANCES
    }

    fn label(&self) -> &'static str {
        language::LABEL
    }

    fn handles(&self, name: &str) -> bool {
        language::handles(name)
    }

    fn axioms(&self) -> &'static [&'static str] {
        language::AXIOMS
    }

    fn manifest(&self) -> Option<&'static str> {
        Some(language::MANIFEST)
    }

    fn adapter(&self) -> Option<&'static str> {
        Some(language::ADAPTER)
    }

    fn roots(&self, _root: &Path, _repo: &Repo) -> Vec<PathBuf> {
        Vec::new()
    }

    fn drift_checks(
        &self,
        root: &Path,
        folder: &Path,
        own_cone: &str,
        notes: &mut Vec<String>,
    ) -> Vec<DriftCheck> {
        generation::check(root, folder, own_cone)
            .into_iter()
            .chain(contracts::check(root, folder, notes))
            .collect()
    }

    fn drift(&self, staged: &[File], folder: &Path) -> Drift {
        generation::drift(staged, folder)
    }

    fn references(&self, root: &Path, repo: &Repo) -> Vec<Reference> {
        contracts::references(root, repo)
    }
}

impl Reader for Proto {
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
