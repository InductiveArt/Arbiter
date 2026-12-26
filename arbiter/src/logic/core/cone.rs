use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;

use crate::domain::unit_cone::UnitCone;
use crate::logic::core::definition::Def;
use crate::logic::core::digest::Digest;
use crate::logic::core::edge::Edge;
use crate::logic::core::graph::unit_uses;
use crate::logic::core::repository::Repo;

// Each unit's input cone, in the order the units stand: its own files, the
// files of every unit it stands on through the graph, however far, and every
// lockfile, each file by its path and the digest of its content. A
// repository of its own counts as one file of the unit holding its folder:
// data the unit's checks may read. Nothing is read from disk: the listing
// already holds each digest.
pub fn cones(repo: &Repo, defs: &[Def], edges: &[Edge]) -> Vec<UnitCone> {
    let listed: BTreeMap<&Path, &str> = repo
        .units
        .iter()
        .flat_map(|unit| unit.files.iter())
        .map(|file| (file.path.as_path(), file.digest.as_str()))
        .collect();
    let mut locks = Digest::new();
    for lock in &repo.lockfiles {
        locks.eat(lock.to_string_lossy().as_bytes());
        locks.eat(
            listed
                .get(lock.as_path())
                .copied()
                .unwrap_or_default()
                .as_bytes(),
        );
    }
    let locks = locks.hex();
    let own: Vec<String> = (0..repo.units.len()).map(|at| own(repo, at)).collect();
    let reach = stands_on(repo, defs, edges);
    repo.units
        .iter()
        .enumerate()
        .map(|(at, unit)| {
            let mut digest = Digest::new();
            digest.eat(locks.as_bytes());
            digest.eat(own[at].as_bytes());
            for &other in &reach[at] {
                digest.eat(own[other].as_bytes());
            }
            UnitCone {
                unit: unit.path.clone(),
                digest: digest.hex(),
            }
        })
        .collect()
}

// The unit's own files, in the order of their paths, then each repository
// of its own whose folder the unit holds and no unit below it does.
fn own(repo: &Repo, at: usize) -> String {
    let unit = &repo.units[at];
    let mut files: Vec<_> = unit.files.iter().collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let mut digest = Digest::new();
    for file in files {
        digest.eat(file.path.to_string_lossy().as_bytes());
        digest.eat(file.digest.as_bytes());
    }
    for foreign in &repo.foreign {
        if foreign.path.starts_with(&unit.path) && repo.unit_of(&foreign.path) == at {
            digest.eat(foreign.path.to_string_lossy().as_bytes());
            digest.eat(foreign.digest.as_bytes());
        }
    }
    digest.hex()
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
    use std::path::PathBuf;

    use super::cones;
    use crate::domain::file::File;
    use crate::domain::foreign_repository::ForeignRepository;
    use crate::domain::unit::Unit;
    use crate::logic::core::definition::Def;
    use crate::logic::core::definition::Definition;
    use crate::logic::core::edge::Edge;
    use crate::logic::core::repository::Repo;
    use crate::logic::core::unit_use::UnitUse;

    // Three units: the top one uses a definition of `a`, which uses one of
    // `a/deep`; `b` stands alone. Each file is written as its path and digest.
    fn repo(files: &[(&str, &str)]) -> Repo {
        let units = ["", "a", "a/deep", "b"]
            .iter()
            .map(|path| Unit {
                path: PathBuf::from(path),
                files: files
                    .iter()
                    .filter(|(file, _)| {
                        PathBuf::from(file).parent().map(PathBuf::from) == Some(PathBuf::from(path))
                    })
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
            lockfiles: vec![PathBuf::from("Cargo.lock")],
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

    const FILES: [(&str, &str); 5] = [
        ("Cargo.lock", "l1"),
        ("top.rs", "t1"),
        ("a/a.rs", "a1"),
        ("a/deep/d.rs", "d1"),
        ("b/b.rs", "b1"),
    ];

    // Each unit's digest, the top unit standing on `a`, and `a` on `a/deep`.
    fn digests(files: &[(&str, &str)]) -> Vec<String> {
        cones(&repo(files), &[def(1), def(2)], &[edge(0, 0), edge(1, 1)])
            .into_iter()
            .map(|cone| cone.digest)
            .collect()
    }

    fn changed(file: &str) -> Vec<bool> {
        let before = digests(&FILES);
        let mut after = FILES;
        for entry in &mut after {
            if entry.0 == file {
                entry.1 = "changed";
            }
        }
        before
            .iter()
            .zip(digests(&after))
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
            .map(|cone| cone.digest)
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
            changed("a/deep/d.rs"),
            [true, true, true, false],
            "a file reaches every unit standing on its own, however far"
        );
        assert_eq!(
            changed("top.rs"),
            [true, false, false, false],
            "a file reaches no unit its own unit stands on"
        );
        assert_eq!(changed("b/b.rs"), [false, false, false, true]);
    }

    #[test]
    fn a_unit_stands_on_the_one_it_is_said_to_run() {
        let digests = |files: &[(&str, &str)], stated: Vec<UnitUse>| -> Vec<String> {
            let repo = Repo {
                stated,
                ..repo(files)
            };
            let found = cones(&repo, &[], &[]);
            found.into_iter().map(|cone| cone.digest).collect()
        };
        let runs = || {
            vec![UnitUse {
                user: 3,
                owner: 1,
                file: PathBuf::from(".arbiter/units.toml"),
                line: 2,
            }]
        };
        let mut changed = FILES;
        changed[2].1 = "changed";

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
    fn a_lockfile_is_in_every_cone() {
        assert_eq!(changed("Cargo.lock"), [true, true, true, true]);
    }

    #[test]
    fn a_use_inside_its_own_unit_widens_no_cone() {
        let alone = cones(&repo(&FILES), &[def(3)], &[edge(0, 3)]);
        let none = cones(&repo(&FILES), &[], &[]);
        assert_eq!(alone, none);
    }
}
