use std::collections::HashMap;
use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;

use serde_json::Value;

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
use crate::logic::core::trees::Shape;

// A language with the readings it has made, as the graph drives it: the one
// face the core holds every language by; the core knows no language.
pub trait Pack: Language {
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

// A reader and the readings it has made so far, one per file read.
pub struct Packed<R: Reader> {
    reader: R,
    readings: Vec<R::Reading>,
}

impl<R: Reader> Packed<R> {
    pub fn new(reader: R) -> Self {
        Packed {
            reader,
            readings: Vec::new(),
        }
    }
}

impl<R: Reader> Language for Packed<R> {
    fn label(&self) -> &'static str {
        self.reader.label()
    }

    fn handles(&self, name: &str) -> bool {
        self.reader.handles(name)
    }

    fn manifest(&self) -> Option<&'static str> {
        self.reader.manifest()
    }

    fn adapter(&self) -> Option<&'static str> {
        self.reader.adapter()
    }

    fn configs(&self) -> &'static [(&'static str, &'static str)] {
        self.reader.configs()
    }

    fn stances(&self) -> &'static Stances {
        self.reader.stances()
    }

    fn mend(&self, root: &Path, repo: &Repo) -> Vec<String> {
        self.reader.mend(root, repo)
    }

    fn dials(&self, home: &Path, folder: &Path) -> Option<(Vec<Finding>, Vec<String>)> {
        self.reader.dials(home, folder)
    }

    fn axioms(&self) -> &'static [&'static str] {
        self.reader.axioms()
    }

    fn licenses(&self, root: &Path, repo: &Repo) -> Vec<(PathBuf, String, String)> {
        self.reader.licenses(root, repo)
    }

    fn lockfiles(&self) -> &'static [&'static str] {
        self.reader.lockfiles()
    }

    fn locked(&self, name: &str, text: &str) -> Vec<(String, String)> {
        self.reader.locked(name, text)
    }

    fn epoch(&self, version: &str) -> String {
        self.reader.epoch(version)
    }

    fn outputs(&self) -> &'static [&'static str] {
        self.reader.outputs()
    }

    fn generated(&self, name: &str) -> bool {
        self.reader.generated(name)
    }

    fn drift_checks(
        &self,
        root: &Path,
        folder: &Path,
        own_cone: &str,
        notes: &mut Vec<String>,
    ) -> Vec<DriftCheck> {
        self.reader.drift_checks(root, folder, own_cone, notes)
    }

    fn drift(&self, staged: &[File], folder: &Path) -> Drift {
        self.reader.drift(staged, folder)
    }

    fn references(&self, root: &Path, repo: &Repo) -> Vec<Reference> {
        self.reader.references(root, repo)
    }

    fn shapes(&self, file: &Path, source: &str) -> Vec<Shape> {
        self.reader.shapes(file, source)
    }

    fn roots(&self, root: &Path, repo: &Repo) -> Vec<PathBuf> {
        self.reader.roots(root, repo)
    }

    fn conventions(&self) -> &'static str {
        self.reader.conventions()
    }

    fn declared(&self, root: &Path, repo: &Repo) -> HashMap<usize, HashSet<String>> {
        self.reader.declared(root, repo)
    }
}

impl<R: Reader> Pack for Packed<R> {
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
