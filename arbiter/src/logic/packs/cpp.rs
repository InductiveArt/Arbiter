mod language;
mod read;
mod reading;
mod resolve;

use std::path::Path;

use crate::logic::core::definition::Def;
use crate::logic::core::edge::Edge;
use crate::logic::core::language::Language;
use crate::logic::core::reader::Read;
use crate::logic::core::reader::Reader;
use crate::logic::core::repository::Repo;
use crate::logic::core::stance::Stances;
use crate::logic::core::standing::Standing;
use crate::logic::core::trees;
use crate::logic::packs::cpp::reading::Reading;

// The C++ language as the pack contracts ask for it: what it is, how it
// reads one file, and what it makes of its readings.
pub struct Cpp;

impl Language for Cpp {
    fn stances(&self) -> &'static Stances {
        &language::STANCES
    }

    fn label(&self) -> &'static str {
        language::LABEL
    }

    fn handles(&self, name: &str) -> bool {
        language::handles(name)
    }

    fn shapes(&self, _file: &Path, source: &str) -> Vec<trees::Shape> {
        trees::shapes(&language::grammar(), source)
    }
}

impl Reader for Cpp {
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
}
