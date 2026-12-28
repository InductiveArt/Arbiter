mod buf;
mod contracts;
mod generation;
mod language;
mod laws;
mod manifest;
mod read;
mod reading;
mod resolve;

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;

use crate::domain::finding::Finding;
use crate::logic::core::definition::Def;
use crate::logic::core::drift::Drift;
use crate::logic::core::drift::DriftCheck;
use crate::logic::core::edge::Edge;
use crate::logic::core::language::Language;
use crate::logic::core::reader::Read;
use crate::logic::core::reader::Reader;
use crate::logic::core::reference::Reference;
use crate::logic::core::repository::Repo;
use crate::logic::core::stance::Stances;
use crate::logic::core::standing::Standing;
use crate::logic::packs::proto::reading::Reading;
use program_runner::file::File;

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

    fn commands(&self, root: &Path, repo: &Repo) -> BTreeMap<usize, BTreeSet<String>> {
        generation::commands(root, repo)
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

    fn drift(&self, staged: &[File], listed: &HashSet<&Path>, root: &Path, folder: &Path) -> Drift {
        generation::drift(staged, listed, root, folder)
    }

    fn generated_into(&self, root: &Path, repo: &Repo) -> Vec<PathBuf> {
        generation::generated_into(root, repo)
    }

    fn references(&self, root: &Path, repo: &Repo) -> Vec<Reference> {
        contracts::references(root, repo)
    }
}

impl Reader for Proto {
    type Reading = Reading;

    fn read(&self, file: &Path, source: &str, standing: Standing) -> Option<Read<Reading>> {
        read::read(file, source, standing)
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
}
