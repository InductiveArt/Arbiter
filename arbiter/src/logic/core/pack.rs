use std::path::Path;

use serde_json::Value;

use crate::domain::finding::Finding;
use crate::logic::core::definition::Def;
use crate::logic::core::definition::Definition;
use crate::logic::core::edge::Edge;
use crate::logic::core::language::Language;
use crate::logic::core::reader::Reader;
use crate::logic::core::repository::Repo;
use crate::logic::core::suppression::Suppression;

// A language with the readings it has made, as the graph drives it: the one
// face the core holds every language by; the core knows no language.
pub trait Pack {
    // What the language is and does, apart from anything it has read.
    fn language(&self) -> &'static dyn Language;

    // Reads one file, keeping its reading; definitions come back only from a surface file.
    fn scan(&mut self, file: &Path, source: &str, surface: bool) -> Vec<Definition>;

    // Each use read so far, resolved to the definitions it reaches.
    fn resolve(&self, mine: usize, defs: &[Def], root: &Path, repo: &Repo) -> Vec<Edge>;

    // What the readings show that breaks a law of the language.
    fn integrity(&self, root: &Path, repo: &Repo) -> Vec<Finding>;

    // Every suppression the readings hold.
    fn suppressions(&self) -> Vec<Suppression>;

    // The readings made so far, written out so another process can hold them.
    fn written(&self) -> Result<Value, String>;

    // Takes readings the same language wrote out, in place of its own.
    fn restore(&mut self, written: Value) -> Result<(), String>;
}

// A reader and the readings it has made so far, one per file read. The
// reader is a constant: a language keeps no state, so it outlives every pack
// made of it and is asked without one.
pub struct Packed<R: Reader + 'static> {
    reader: &'static R,
    readings: Vec<R::Reading>,
}

impl<R: Reader + 'static> Packed<R> {
    pub fn new(reader: &'static R) -> Self {
        Packed {
            reader,
            readings: Vec::new(),
        }
    }
}

impl<R: Reader + 'static> Pack for Packed<R> {
    fn language(&self) -> &'static dyn Language {
        self.reader
    }

    fn scan(&mut self, file: &Path, source: &str, surface: bool) -> Vec<Definition> {
        let Some((reading, definitions)) = self.reader.read(file, source, surface) else {
            return Vec::new();
        };
        self.readings.push(reading);
        definitions
    }

    fn resolve(&self, mine: usize, defs: &[Def], root: &Path, repo: &Repo) -> Vec<Edge> {
        self.reader.resolve(&self.readings, mine, defs, root, repo)
    }

    fn integrity(&self, root: &Path, repo: &Repo) -> Vec<Finding> {
        self.reader.laws(&self.readings, root, repo)
    }

    fn suppressions(&self) -> Vec<Suppression> {
        self.reader.suppressions(&self.readings)
    }

    fn written(&self) -> Result<Value, String> {
        serde_json::to_value(&self.readings).map_err(|error| error.to_string())
    }

    fn restore(&mut self, written: Value) -> Result<(), String> {
        self.readings = serde_json::from_value(written).map_err(|error| error.to_string())?;
        Ok(())
    }
}

// The languages of the packs, each at its pack's place: what a caller holds
// when it asks only what a language is and does.
pub fn languages(packs: &[Box<dyn Pack>]) -> Vec<&'static dyn Language> {
    packs.iter().map(|pack| pack.language()).collect()
}
