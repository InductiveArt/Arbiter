mod language;
mod read;
mod reading;

use std::path::Path;

use crate::domain::finding::Finding;
use crate::logic::core::definition::Def;
use crate::logic::core::definition::Definition;
use crate::logic::core::edge::Edge;
use crate::logic::core::language::Language;
use crate::logic::core::reader::Reader;
use crate::logic::core::repository::Repo;
use crate::logic::core::stance::Stances;
use crate::logic::core::violation;
use crate::logic::packs::infra::reading::Reading;

// Deployment manifests as checked text: the pack defines no symbols and runs
// no tools; it holds the written state to the laws text alone can prove.
pub struct Infra;

impl Language for Infra {
    fn stances(&self) -> &'static Stances {
        &language::STANCES
    }

    fn label(&self) -> &'static str {
        language::LABEL
    }

    fn handles(&self, name: &str) -> bool {
        language::handles(name)
    }
}

impl Reader for Infra {
    type Reading = Reading;

    fn read(&self, file: &Path, source: &str, surface: bool) -> Option<(Reading, Vec<Definition>)> {
        read::read(file, source, surface).map(|reading| (reading, Vec::new()))
    }

    fn resolve(
        &self,
        _readings: &[Reading],
        _mine: usize,
        _defs: &[Def],
        _root: &Path,
        _repo: &Repo,
    ) -> Vec<Edge> {
        Vec::new()
    }

    fn laws(&self, readings: &[Reading], _root: &Path, repo: &Repo) -> Vec<Finding> {
        let seen = readings
            .iter()
            .map(|reading| (reading.file.as_path(), reading.violations.as_slice()));
        violation::findings(seen, repo)
    }
}
