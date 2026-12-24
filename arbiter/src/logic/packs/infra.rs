mod language;
mod read;

use std::path::Path;

use crate::logic::core::definition::Def;
use crate::logic::core::edge::Edge;
use crate::logic::core::language::Language;
use crate::logic::core::reader::Read;
use crate::logic::core::reader::Reader;
use crate::logic::core::repository::Repo;
use crate::logic::core::stance::Stances;
use crate::logic::core::standing::Standing;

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
    // A manifest is read for what it breaks alone: no law of the pack's
    // own reads it again.
    type Reading = ();

    fn read(&self, _file: &Path, source: &str, standing: Standing) -> Option<Read<()>> {
        let violations = read::read(source, standing)?;
        Some(Read {
            violations,
            ..Read::of(())
        })
    }

    fn resolve(
        &self,
        _readings: &[()],
        _mine: usize,
        _defs: &[Def],
        _root: &Path,
        _repo: &Repo,
    ) -> Vec<Edge> {
        Vec::new()
    }
}
