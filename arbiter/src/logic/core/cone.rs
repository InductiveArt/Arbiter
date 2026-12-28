use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::path::PathBuf;

use crate::domain::cone::Cone;
use crate::domain::unit_cone::UnitCone;
use crate::logic::core::definition::Def;
use crate::logic::core::edge::Edge;
use crate::logic::core::graph::unit_uses;
use crate::logic::core::repository::Repo;
use program_runner::digest::Digest;

// Each unit's input cone, in the order the units stand: what the unit holds
// and what every unit it stands on through the graph holds, however far. A
// unit holds its own files and each setting and lockfile standing in a
// folder above its own, each file by its path and the digest of its content:
// a program started in the unit looks for its settings and its lock by name
// up the folders, so a result stands on each one found there and on none
// beside. A repository of its own counts as one file of the unit holding its
// folder: data the unit's checks may read. A unit holds as well each listed
// file under a path its entry says it reads, which no import would show.
// Nothing is read from disk: the listing already holds each digest.
pub fn cones(repo: &Repo, defs: &[Def], edges: &[Edge]) -> Vec<UnitCone> {
    let listed: BTreeMap<&Path, &str> = repo
        .units
        .iter()
        .flat_map(|unit| unit.files.iter())
        .map(|file| (file.path.as_path(), file.digest.as_str()))
        .collect();
    let mut standing: BTreeMap<&Path, Vec<&Path>> = BTreeMap::new();
    for found in repo.settings.iter().chain(&repo.lockfiles) {
        standing.entry(stands_in(found)).or_default().push(found);
    }
    let holds: Vec<BTreeMap<PathBuf, String>> = repo
        .units
        .iter()
        .enumerate()
        .map(|(at, unit)| {
            let mut holds = own(repo, at);
            let above = unit.path.ancestors().skip(1);
            for found in above.filter_map(|folder| standing.get(folder)).flatten() {
                let digest = listed.get(found).copied().unwrap_or_default();
                holds.insert(found.to_path_buf(), digest.to_string());
            }
            for read in repo.reads.iter().filter(|read| read.unit == at) {
                let under = listed
                    .iter()
                    .filter(|(file, _)| file.starts_with(&read.path));
                holds.extend(under.map(|(file, digest)| (file.to_path_buf(), digest.to_string())));
            }
            holds
        })
        .collect();
    let held: Vec<String> = holds.iter().map(digested).collect();
    let reach = stands_on(repo, defs, edges);
    repo.units
        .iter()
        .zip(holds)
        .enumerate()
        .map(|(at, (unit, holds))| {
            let stood_on: Vec<(&Path, &str)> = reach[at]
                .iter()
                .map(|&other| (repo.units[other].path.as_path(), held[other].as_str()))
                .collect();
            UnitCone {
                unit: unit.path.clone(),
                cone: cone_of(holds, &stood_on),
            }
        })
        .collect()
}

// The cone of the files held and of the units stood on, each unit with the
// digest of what it holds: the one place a cone's digest is made.
pub fn cone_of(holds: BTreeMap<PathBuf, String>, stood_on: &[(&Path, &str)]) -> Cone {
    let mut digest = Digest::new();
    digest.eat(digested(&holds).as_bytes());
    for (_, held) in stood_on {
        digest.eat(held.as_bytes());
    }
    Cone {
        digest: digest.hex(),
        holds,
        stands_on: stood_on
            .iter()
            .map(|(unit, _)| unit.to_path_buf())
            .collect(),
    }
}

// One digest of the files held, each by its path and its content's digest.
fn digested(holds: &BTreeMap<PathBuf, String>) -> String {
    let mut digest = Digest::new();
    for (file, content) in holds {
        digest.eat(file.to_string_lossy().as_bytes());
        digest.eat(content.as_bytes());
    }
    digest.hex()
}

// The folder a file stands in for a program looking up from below: its own,
// or the one holding its settings folder, which a leading dot names.
fn stands_in(file: &Path) -> &Path {
    let folder = file.parent().unwrap_or(file);
    folder
        .ancestors()
        .filter(|above| {
            above
                .file_name()
                .is_some_and(|name| name.as_bytes().starts_with(b"."))
        })
        .last()
        .and_then(Path::parent)
        .unwrap_or(folder)
}

// The unit's own files, then each repository of its own whose folder the
// unit holds and no unit below it does, as one file.
fn own(repo: &Repo, at: usize) -> BTreeMap<PathBuf, String> {
    let unit = &repo.units[at];
    let files = unit
        .files
        .iter()
        .map(|file| (file.path.clone(), file.digest.clone()));
    let foreign = repo
        .foreign
        .iter()
        .filter(|foreign| foreign.path.starts_with(&unit.path))
        .filter(|foreign| repo.unit_of(&foreign.path) == at)
        .map(|foreign| (foreign.path.clone(), foreign.digest.clone()));
    files.chain(foreign).collect()
}

// The units each unit stands on, however far: each one it uses, and each
// one those use.
fn stands_on(repo: &Repo, defs: &[Def], edges: &[Edge]) -> Vec<BTreeSet<usize>> {
    let count = repo.units.len();
    let mut direct = vec![BTreeSet::new(); count];
    for used in unit_uses(repo, defs, edges) {
        direct[used.user].insert(used.owner);
    }
    (0..count)
        .map(|start| {
            let mut seen = BTreeSet::new();
            let mut queue: Vec<usize> = direct[start].iter().copied().collect();
            while let Some(at) = queue.pop() {
                if seen.insert(at) {
                    queue.extend(direct[at].iter().copied());
                }
            }
            seen
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::path::PathBuf;

    use super::cones;
    use crate::domain::foreign_repository::ForeignRepository;
    use crate::domain::unit::Unit;
    use crate::logic::core::definition::Def;
    use crate::logic::core::definition::Definition;
    use crate::logic::core::edge::Edge;
    use crate::logic::core::repository::Repo;
    use crate::logic::core::stated_read::StatedRead;
    use crate::logic::core::unit_use::UnitUse;
    use program_runner::file::File;

    const UNITS: [&str; 4] = ["", "a", "a/deep", "b"];

    // Three units: the top one uses a definition of `a`, which uses one of
    // `a/deep`; `b` stands alone. Each file is written as its path and
    // digest, and goes to the deepest unit above it.
    fn repo(files: &[(&str, &str)]) -> Repo {
        let unit_of = |file: &str| {
            UNITS
                .iter()
                .rev()
                .find(|unit| Path::new(file).starts_with(unit))
                .copied()
        };
        let units = UNITS
            .iter()
            .map(|path| Unit {
                path: PathBuf::from(path),
                files: files
                    .iter()
                    .filter(|(file, _)| unit_of(file) == Some(path))
                    .map(|(file, digest)| File {
                        path: PathBuf::from(file),
                        bytes: 1,
                        digest: digest.to_string(),
                    })
                    .collect(),
                ..Unit::default()
            })
            .collect();
        Repo {
            units,
            files: files.iter().map(|(file, _)| PathBuf::from(file)).collect(),
            lockfiles: vec![
                PathBuf::from("Cargo.lock"),
                PathBuf::from("a/deep/Cargo.lock"),
            ],
            settings: files
                .iter()
                .map(|(file, _)| PathBuf::from(file))
                .filter(|file| file.extension().is_some_and(|kind| kind == "toml"))
                .collect(),
            ..Repo::default()
        }
    }

    fn def(unit: usize) -> Def {
        Def::placed(
            Definition::read("x".to_string(), 1, &[]),
            PathBuf::new(),
            unit,
            0,
        )
    }

    fn edge(def: usize, unit: usize) -> Edge {
        Edge {
            def,
            file: PathBuf::new(),
            line: 1,
            unit,
            carried: None,
        }
    }

    const FILES: [(&str, &str); 11] = [
        (".cargo/config.toml", "c1"),
        ("Cargo.lock", "l1"),
        ("README.md", "m1"),
        ("rust-toolchain.toml", "r1"),
        ("src/top.rs", "t1"),
        ("a/rustfmt.toml", "f1"),
        ("a/src/a.rs", "a1"),
        ("a/deep/Cargo.lock", "l2"),
        ("a/deep/src/d.rs", "d1"),
        ("b/.cargo/config.toml", "c2"),
        ("b/src/b.rs", "b1"),
    ];

    // The files with one of them changed.
    fn edited(file: &str) -> [(&'static str, &'static str); 11] {
        let mut after = FILES;
        for entry in &mut after {
            if entry.0 == file {
                entry.1 = "changed";
            }
        }
        assert_ne!(after, FILES, "{file} is one of the files");
        after
    }

    // Each unit's digest, the top unit standing on `a`, and `a` on `a/deep`.
    fn digests(files: &[(&str, &str)]) -> Vec<String> {
        cones(&repo(files), &[def(1), def(2)], &[edge(0, 0), edge(1, 1)])
            .into_iter()
            .map(|found| found.cone.digest)
            .collect()
    }

    fn changed(file: &str) -> Vec<bool> {
        digests(&FILES)
            .iter()
            .zip(digests(&edited(file)))
            .map(|(was, now)| *was != now)
            .collect()
    }

    // Each unit's digest with one repository of its own at the path.
    fn holding(path: &str, digest: &str) -> Vec<String> {
        let mut repo = repo(&FILES);
        repo.foreign = vec![ForeignRepository {
            path: PathBuf::from(path),
            digest: digest.to_string(),
        }];
        cones(&repo, &[def(1), def(2)], &[edge(0, 0), edge(1, 1)])
            .into_iter()
            .map(|found| found.cone.digest)
            .collect()
    }

    #[test]
    fn a_repository_of_its_own_moves_the_unit_holding_it_and_each_unit_standing_on_that_one() {
        let moved = |path: &str| -> Vec<bool> {
            holding(path, "f1")
                .iter()
                .zip(holding(path, "f2"))
                .map(|(was, now)| *was != now)
                .collect()
        };
        assert_eq!(
            moved("a/deep/tests/fixtures/demo"),
            [true, true, true, false],
            "the deepest unit holds it, and the graph carries it up"
        );
        assert_eq!(moved("b/tests/fixtures/demo"), [false, false, false, true]);
        assert_eq!(moved("fixtures/demo"), [true, false, false, false]);
    }

    #[test]
    fn a_cone_follows_the_graph_however_far_and_names_each_unit() {
        let found = cones(&repo(&FILES), &[def(1), def(2)], &[edge(0, 0), edge(1, 1)]);
        let units: Vec<&str> = found
            .iter()
            .map(|cone| cone.unit.to_str().expect("a path in UTF-8"))
            .collect();
        assert_eq!(units, ["", "a", "a/deep", "b"]);
        assert_eq!(
            digests(&FILES),
            digests(&FILES),
            "the same files, the same cones"
        );
        assert_eq!(
            changed("a/deep/src/d.rs"),
            [true, true, true, false],
            "a file reaches every unit standing on its own, however far"
        );
        assert_eq!(
            changed("src/top.rs"),
            [true, false, false, false],
            "a file reaches no unit its own unit stands on"
        );
        assert_eq!(changed("b/src/b.rs"), [false, false, false, true]);
    }

    #[test]
    fn a_cone_tells_each_file_its_unit_holds_and_each_unit_it_stands_on() {
        let found = cones(&repo(&FILES), &[def(1), def(2)], &[edge(0, 0), edge(1, 1)]);
        fn path(path: &Path) -> &str {
            path.to_str().expect("a path in UTF-8")
        }
        let told = |at: usize| -> (Vec<(&str, &str)>, Vec<&str>) {
            let holds = found[at].cone.holds.iter();
            (
                holds
                    .map(|(file, digest)| (path(file), digest.as_str()))
                    .collect(),
                found[at]
                    .cone
                    .stands_on
                    .iter()
                    .map(|unit| path(unit))
                    .collect(),
            )
        };
        assert_eq!(
            told(0),
            (
                vec![
                    (".cargo/config.toml", "c1"),
                    ("Cargo.lock", "l1"),
                    ("README.md", "m1"),
                    ("rust-toolchain.toml", "r1"),
                    ("src/top.rs", "t1"),
                ],
                vec!["a", "a/deep"]
            ),
            "the top unit holds its own files and stands on both units below, however far"
        );
        assert_eq!(
            told(2),
            (
                vec![
                    (".cargo/config.toml", "c1"),
                    ("Cargo.lock", "l1"),
                    ("a/deep/Cargo.lock", "l2"),
                    ("a/deep/src/d.rs", "d1"),
                    ("a/rustfmt.toml", "f1"),
                    ("rust-toolchain.toml", "r1"),
                ],
                vec![]
            ),
            "a unit holds each setting and lock above it beside its own files"
        );
    }

    #[test]
    fn a_setting_in_a_folder_above_a_unit_is_in_its_cone() {
        assert_eq!(
            changed("rust-toolchain.toml"),
            [true, true, true, true],
            "a program started in a unit reads settings from each folder above it"
        );
        assert_eq!(
            changed("README.md"),
            [true, false, false, false],
            "a file no program looks for by its name is its own unit's alone"
        );
        assert_eq!(
            changed("a/rustfmt.toml"),
            [true, true, true, false],
            "the unit below `a` stands on no file of it but the ones in its folder"
        );
        assert_eq!(
            changed("a/src/a.rs"),
            [true, true, false, false],
            "a file deeper in the unit above is no setting of the one below"
        );
        assert_eq!(
            changed(".cargo/config.toml"),
            [true, true, true, true],
            "a settings folder is read as the folder holding it"
        );
        assert_eq!(changed("b/.cargo/config.toml"), [false, false, false, true]);
    }

    #[test]
    fn a_unit_stands_on_the_one_it_is_said_to_run() {
        let digests = |files: &[(&str, &str)], stated: Vec<UnitUse>| -> Vec<String> {
            let repo = Repo {
                stated,
                ..repo(files)
            };
            let found = cones(&repo, &[], &[]);
            found.into_iter().map(|found| found.cone.digest).collect()
        };
        let runs = || {
            vec![UnitUse {
                user: 3,
                owner: 1,
                file: PathBuf::from(".arbiter/units.toml"),
                line: 2,
            }]
        };
        let changed = edited("a/src/a.rs");

        let unsaid = digests(&FILES, Vec::new());
        assert_eq!(
            unsaid[3],
            digests(&changed, Vec::new())[3],
            "no file of `b` reaches `a`"
        );
        let said = digests(&FILES, runs());
        assert_ne!(said[3], unsaid[3]);
        assert_ne!(
            said[3],
            digests(&changed, runs())[3],
            "a change in the unit run reaches the unit running it"
        );
    }

    #[test]
    fn a_unit_holds_each_file_under_a_path_it_is_said_to_read_and_no_file_beside() {
        let digest = |files: &[(&str, &str)], reads: &[&str]| -> String {
            let reads = reads.iter().map(|path| StatedRead {
                unit: 3,
                path: PathBuf::from(path),
                line: 2,
            });
            let repo = Repo {
                reads: reads.collect(),
                ..repo(files)
            };
            cones(&repo, &[], &[]).remove(3).cone.digest
        };
        let said = ["a/src", "README.md"];
        assert_ne!(digest(&FILES, &said), digest(&FILES, &[]));
        for read in ["a/src/a.rs", "README.md"] {
            assert_eq!(digest(&FILES, &[]), digest(&edited(read), &[]));
            assert_ne!(
                digest(&FILES, &said),
                digest(&edited(read), &said),
                "{read} is under a path `b` is said to read"
            );
        }
        for beside in ["a/deep/src/d.rs", "src/top.rs"] {
            assert_eq!(
                digest(&FILES, &said),
                digest(&edited(beside), &said),
                "{beside} is under no path `b` is said to read"
            );
        }
    }

    #[test]
    fn a_lockfile_is_in_the_cone_of_each_unit_under_its_folder_and_of_each_standing_on_one() {
        assert_eq!(
            changed("Cargo.lock"),
            [true, true, true, true],
            "the lock above every unit resolves for every one"
        );
        assert_eq!(
            changed("a/deep/Cargo.lock"),
            [true, true, true, false],
            "a lock resolves nothing for a unit beside its folder that stands on none under it"
        );
    }

    #[test]
    fn a_unit_stands_on_what_is_above_each_unit_it_stands_on() {
        let runs_deep = |files: &[(&str, &str)]| -> String {
            let repo = Repo {
                stated: vec![UnitUse {
                    user: 3,
                    owner: 2,
                    file: PathBuf::from(".arbiter/units.toml"),
                    line: 2,
                }],
                ..repo(files)
            };
            cones(&repo, &[], &[]).remove(3).cone.digest
        };
        assert_ne!(
            runs_deep(&FILES),
            runs_deep(&edited("a/rustfmt.toml")),
            "the unit `b` runs is started under the settings above it"
        );
    }

    #[test]
    fn a_use_inside_its_own_unit_widens_no_cone() {
        let alone = cones(&repo(&FILES), &[def(3)], &[edge(0, 3)]);
        let none = cones(&repo(&FILES), &[], &[]);
        assert_eq!(alone, none);
    }
}
