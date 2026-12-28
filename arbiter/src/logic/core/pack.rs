use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;

use crate::domain::finding::Finding;
use crate::logic::core::definition::Def;
use crate::logic::core::definition::Definition;
use crate::logic::core::edge::Edge;
use crate::logic::core::language::Language;
use crate::logic::core::place::Place;
use crate::logic::core::reader::Reader;
use crate::logic::core::reading_cache::ReadingCache;
use crate::logic::core::repository::Repo;
use crate::logic::core::standing::Standing;
use crate::logic::core::suppression::Suppression;
use crate::logic::core::violation;
use crate::logic::core::violation::Violation;

// A language with the readings it has made, as the graph drives it: the one
// face the core holds every language by; the core knows no language.
pub trait Pack {
    // What the language is and does, apart from anything it has read.
    fn language(&self) -> &'static dyn Language;

    // Reads one file, keeping its reading; what it offers comes back. A file
    // the cache holds as read from this source, at this path and standing,
    // is not read again.
    fn scan(
        &mut self,
        file: &Path,
        source: &str,
        standing: Standing,
        cache: &mut ReadingCache,
    ) -> Vec<Definition>;

    // Each use read so far, resolved to the definitions it reaches.
    fn resolve(&self, mine: usize, defs: &[Def], root: &Path, repo: &Repo) -> Vec<Edge>;

    // What the files read so far break: the violations every language
    // reads alike, then the laws the language alone holds.
    fn integrity(&self, root: &Path, repo: &Repo) -> Vec<Finding>;

    // Every suppression the files read so far hold.
    fn suppressions(&self) -> Vec<Suppression>;

    // Each file read so far that reaches a place by path, with its places.
    fn places(&self) -> &[(PathBuf, Vec<Place>)];

    // What was kept of the files read so far, written out so another process
    // can hold it.
    fn written(&self) -> Result<Value, String>;

    // Takes what the same language wrote out, in place of its own.
    fn restore(&mut self, written: Value) -> Result<(), String>;
}

// A reader and what it kept of the files it has read so far. The reader is
// a constant: a language keeps no state, so it outlives every pack made of
// it and is asked without one.
pub struct Packed<R: Reader + 'static> {
    reader: &'static R,
    kept: Kept<R::Reading>,
}

// What a pack keeps of the files it read: each one's reading, for its
// language, and what every language hands over alike, gathered here so no
// language gathers it.
#[derive(Serialize, Deserialize)]
struct Kept<Reading> {
    readings: Vec<Reading>,
    // The violations of each file that has any, beside its path.
    violations: Vec<(PathBuf, Vec<Violation>)>,
    suppressions: Vec<Suppression>,
    // The places of each file that reaches any, beside its path.
    places: Vec<(PathBuf, Vec<Place>)>,
}

impl<R: Reader + 'static> Packed<R> {
    pub fn new(reader: &'static R) -> Self {
        Packed {
            reader,
            kept: Kept {
                readings: Vec::new(),
                violations: Vec::new(),
                suppressions: Vec::new(),
                places: Vec::new(),
            },
        }
    }
}

impl<R: Reader + 'static> Pack for Packed<R> {
    fn language(&self) -> &'static dyn Language {
        self.reader
    }

    fn scan(
        &mut self,
        file: &Path,
        source: &str,
        standing: Standing,
        cache: &mut ReadingCache,
    ) -> Vec<Definition> {
        let key = ReadingCache::key(&[
            self.reader.label().as_bytes(),
            file.as_os_str().as_bytes(),
            format!("{standing:?}").as_bytes(),
            source.as_bytes(),
        ]);
        let read = cache.of(key, || self.reader.read(file, source, standing));
        let Some(read) = read else {
            return Vec::new();
        };
        self.kept.readings.push(read.reading);
        if !read.violations.is_empty() {
            self.kept
                .violations
                .push((file.to_path_buf(), read.violations));
        }
        self.kept.suppressions.extend(read.suppressions);
        if !read.places.is_empty() {
            self.kept.places.push((file.to_path_buf(), read.places));
        }
        read.definitions
    }

    fn resolve(&self, mine: usize, defs: &[Def], root: &Path, repo: &Repo) -> Vec<Edge> {
        self.reader
            .resolve(&self.kept.readings, mine, defs, root, repo)
    }

    fn integrity(&self, root: &Path, repo: &Repo) -> Vec<Finding> {
        let seen = self
            .kept
            .violations
            .iter()
            .map(|(file, violations)| (file.as_path(), violations.as_slice()));
        let mut findings = violation::findings(seen, repo);
        findings.extend(self.reader.laws(&self.kept.readings, root, repo));
        findings
    }

    fn suppressions(&self) -> Vec<Suppression> {
        self.kept.suppressions.clone()
    }

    fn places(&self) -> &[(PathBuf, Vec<Place>)] {
        &self.kept.places
    }

    fn written(&self) -> Result<Value, String> {
        serde_json::to_value(&self.kept).map_err(|error| error.to_string())
    }

    fn restore(&mut self, written: Value) -> Result<(), String> {
        self.kept = serde_json::from_value(written).map_err(|error| error.to_string())?;
        Ok(())
    }
}

// The languages of the packs, each at its pack's place: what a caller holds
// when it asks only what a language is and does.
pub fn languages(packs: &[Box<dyn Pack>]) -> Vec<&'static dyn Language> {
    packs.iter().map(|pack| pack.language()).collect()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::path::Path;

    use super::Pack;
    use super::Packed;
    use crate::domain::unit::Unit;
    use crate::logic::core::definition::Def;
    use crate::logic::core::edge::Edge;
    use crate::logic::core::language::Language;
    use crate::logic::core::reader::Read;
    use crate::logic::core::reader::Reader;
    use crate::logic::core::reading_cache::ReadingCache;
    use crate::logic::core::repository::Repo;
    use crate::logic::core::stance::Stances;
    use crate::logic::core::standing::Standing;
    use crate::logic::core::suppression::Suppression;
    use crate::logic::core::violation::Kind;
    use crate::logic::core::violation::Violation;

    thread_local! {
        // How many files the thread's test has had read.
        static READS: Cell<usize> = const { Cell::new(0) };
    }

    // A language holding no law of its own, which reports nothing itself.
    struct Plain;

    impl Language for Plain {
        fn stances(&self) -> &'static Stances {
            &Stances(&[])
        }

        fn label(&self) -> &'static str {
            "plain"
        }

        fn handles(&self, _name: &str) -> bool {
            true
        }
    }

    impl Reader for Plain {
        type Reading = ();

        fn read(&self, file: &Path, source: &str, _standing: Standing) -> Option<Read<()>> {
            READS.set(READS.get() + 1);
            let mut read = Read::of(());
            for (at, line) in source.lines().enumerate() {
                if line == "computed" {
                    let seen = Violation::at(at + 1, Kind::ComputedImport);
                    read.violations.push(seen);
                }
                if line == "quiet" {
                    let written = Suppression::written(file, at + 1, line.to_string(), false);
                    read.suppressions.push(written);
                }
            }
            Some(read)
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

    fn shown(pack: &dyn Pack) -> (Vec<String>, Vec<String>) {
        let repo = Repo {
            units: vec![Unit::default()],
            ..Repo::default()
        };
        let broken = pack
            .integrity(Path::new(""), &repo)
            .iter()
            .map(|finding| {
                format!(
                    "{}:{} {}",
                    finding.file.display(),
                    finding.line.unwrap_or(0),
                    finding.rule.as_deref().unwrap_or("")
                )
            })
            .collect();
        let quieted = pack
            .suppressions()
            .iter()
            .map(|suppression| format!("{}:{}", suppression.file.display(), suppression.line))
            .collect();
        (broken, quieted)
    }

    #[test]
    fn what_a_reader_saw_is_reported_and_counted_whatever_its_language_holds() {
        let mut pack = Packed::new(&Plain);
        let mut cache = ReadingCache::empty();
        pack.scan(
            Path::new("first.txt"),
            "nothing\n",
            Standing::Source,
            &mut cache,
        );
        pack.scan(
            Path::new("second.txt"),
            "plain\ncomputed\nquiet\n",
            Standing::Source,
            &mut cache,
        );

        let (broken, quieted) = shown(&pack);

        assert_eq!(broken, ["second.txt:2 hidden-name"]);
        assert_eq!(quieted, ["second.txt:3"]);
    }

    #[test]
    fn what_a_pack_wrote_out_carries_everything_it_kept() {
        let mut first = Packed::new(&Plain);
        first.scan(
            Path::new("only.txt"),
            "computed\nquiet\n",
            Standing::Source,
            &mut ReadingCache::empty(),
        );
        let written = first.written().expect("what was kept writes out");

        let mut second = Packed::new(&Plain);
        second.restore(written).expect("the same language reads it");

        assert_eq!(shown(&second), shown(&first));
        assert_eq!(shown(&second).0, ["only.txt:1 hidden-name"]);
    }

    #[test]
    fn a_file_is_read_again_only_when_its_path_its_source_or_its_standing_is_another() {
        let source = "computed\nquiet\n";
        let mut cache = ReadingCache::empty();
        let mut first = Packed::new(&Plain);
        first.scan(Path::new("only.txt"), source, Standing::Source, &mut cache);
        assert_eq!(READS.get(), 1);

        let mut second = Packed::new(&Plain);
        second.scan(Path::new("only.txt"), source, Standing::Source, &mut cache);
        assert_eq!(READS.get(), 1, "the reading kept is handed back");
        assert_eq!(shown(&second), shown(&first));
        assert_eq!(shown(&second).0, ["only.txt:1 hidden-name"]);

        second.scan(Path::new("other.txt"), source, Standing::Source, &mut cache);
        assert_eq!(READS.get(), 2, "a reading names its file");
        second.scan(
            Path::new("only.txt"),
            "quiet\n",
            Standing::Source,
            &mut cache,
        );
        assert_eq!(READS.get(), 3);
        second.scan(Path::new("only.txt"), source, Standing::Rooted, &mut cache);
        assert_eq!(READS.get(), 4, "a standing has a file read its own way");
    }
}
