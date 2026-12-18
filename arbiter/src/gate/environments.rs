use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::thread;
use std::time::Instant;

use crate::domain::check_outcome::CheckOutcome;
use crate::domain::ecosystem::Ecosystem;
use crate::domain::ecosystem::Environment;
use crate::domain::environments::Environments;
use crate::domain::environments::Prepared;
use crate::domain::unit::shown;
use crate::domain::unit::Unit;
use crate::logic::core::digest::Digest;
use crate::logic::core::ecosystems::ecosystems;
use crate::logic::core::home::environment;
use crate::logic::core::home::home;
use crate::logic::core::home::locked_by;
use crate::logic::core::repository::is_test;
use crate::logic::core::toolchains::command;
use crate::logic::core::toolchains::provider;
use crate::logic::core::units;

// Every environment the repository's locks prepare, made ready before the
// repository is judged, so what a tool reports is about the code and never
// about a machine nobody set up.
pub fn prepared(root: &Path) -> Result<Environments, String> {
    let languages = crate::logic::packs::languages();
    let found = units::find(root, &languages)?;
    Ok(prepare(
        root,
        &home(),
        &found.units,
        &ecosystems(&languages)?,
    ))
}

// One environment to prepare: its language, the folder holding its lock,
// the lock, how its record prepares it, the units it serves, and the
// manifests naming what it holds: theirs and the lock folder's own.
struct Wanted<'record> {
    language: String,
    folder: PathBuf,
    lock: String,
    record: &'record Environment,
    units: Vec<PathBuf>,
    manifests: Vec<PathBuf>,
}

// Each lock prepared once for every unit it serves, the locks side by side.
// A unit its language would prepare and no lock holds is told as a
// preparation that failed: without a lock there is no environment to judge
// it in that another machine would rebuild the same.
pub fn prepare(root: &Path, home: &Path, units: &[Unit], ecosystems: &[Ecosystem]) -> Environments {
    let mut wanted: Vec<Wanted> = Vec::new();
    let mut prepared = Vec::new();
    for ecosystem in ecosystems
        .iter()
        .filter(|ecosystem| !ecosystem.environments.is_empty())
    {
        let locks: Vec<String> = ecosystem
            .environments
            .iter()
            .map(|record| record.lock.clone())
            .collect();
        for unit in units.iter().filter(|unit| {
            !is_test(&unit.path)
                && unit
                    .markers
                    .iter()
                    .any(|marker| marker.ecosystem == ecosystem.name && !marker.members_only)
        }) {
            let Some((folder, lock)) = locked_by(root, &root.join(&unit.path), &locks) else {
                prepared.push(unlocked(&ecosystem.name, unit, &locks));
                continue;
            };
            let held = match wanted
                .iter()
                .position(|held| held.language == ecosystem.name && held.folder == folder)
            {
                Some(at) => at,
                None => {
                    let place = folder.strip_prefix(root).unwrap_or(&folder).to_path_buf();
                    let Some(record) = ecosystem
                        .environments
                        .iter()
                        .find(|record| record.lock == lock)
                    else {
                        continue;
                    };
                    wanted.push(Wanted {
                        language: ecosystem.name.clone(),
                        record,
                        folder,
                        lock,
                        units: Vec::new(),
                        manifests: manifests(units, &ecosystem.name, |path| *path == place),
                    });
                    wanted.len() - 1
                }
            };
            wanted[held].units.push(unit.path.clone());
            wanted[held]
                .manifests
                .extend(manifests(units, &ecosystem.name, |path| *path == unit.path));
        }
    }
    thread::scope(|scope| {
        let running: Vec<_> = wanted
            .iter()
            .map(|wanted| scope.spawn(|| made(root, home, wanted)))
            .collect();
        for (one, wanted) in running.into_iter().zip(&wanted) {
            prepared.push(one.join().unwrap_or_else(|_| {
                told(
                    root,
                    wanted,
                    BTreeMap::new(),
                    false,
                    "its preparation panicked",
                )
            }));
        }
    });
    prepared.sort_by(|a, b| (&a.language, &a.folder).cmp(&(&b.language, &b.folder)));
    Environments { prepared }
}

// The environment made ready: left as it is when it stands and its stamp
// names the inputs it would be prepared from now, else prepared again and
// stamped once its preparation passes. A stamp that cannot be written only
// costs the next run a preparation.
fn made(root: &Path, home: &Path, wanted: &Wanted) -> Prepared {
    let kept = environment(home, &wanted.language, &wanted.folder);
    let given = |text: &str| {
        text.replace("{environment}", &kept.to_string_lossy())
            .replace("{home}", &home.to_string_lossy())
    };
    let variables: BTreeMap<String, String> = wanted
        .record
        .variables
        .iter()
        .map(|(name, value)| (name.clone(), given(value)))
        .collect();
    let lives = wanted.folder.join(given(&wanted.record.folder));
    let stamp_file = kept.with_extension("prepared");
    let stamp = stamp(root, wanted);
    if lives.is_dir() && fs::read_to_string(&stamp_file).ok().as_deref() == Some(stamp.as_str()) {
        let mut warm = told(root, wanted, variables, true, "");
        warm.outcome.warm = true;
        return warm;
    }
    let _ = fs::remove_file(&stamp_file);
    let started = Instant::now();
    let Some((program, arguments)) = wanted.record.prepare.split_first() else {
        return told(
            root,
            wanted,
            variables,
            false,
            "its record names no program preparing it",
        );
    };
    let finished = command(program).and_then(|mut command| {
        command
            .args(arguments.iter().map(|word| given(word)))
            .current_dir(&wanted.folder)
            .envs(&variables)
            .output()
            .map_err(|error| format!("{program} did not start: {error}"))
    });
    let mut prepared = match finished {
        Err(reason) => told(root, wanted, variables, false, &reason),
        Ok(output) => {
            let printed = format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            let passed = output.status.success();
            if passed && fs::create_dir_all(home.join("environments")).is_ok() {
                let _ = fs::write(&stamp_file, &stamp);
            }
            told(root, wanted, variables, passed, &printed)
        }
    };
    prepared.outcome.seconds = started.elapsed().as_secs_f64();
    prepared
}

// What an environment stands for: the words preparing it, the toolchain they
// start, the lock, and the manifest of every unit it serves, each by its
// path and content.
fn stamp(root: &Path, wanted: &Wanted) -> String {
    let mut digest = Digest::new();
    for word in &wanted.record.prepare {
        digest.eat(word.as_bytes());
        digest.eat(b"\0");
    }
    let toolchain = wanted
        .record
        .prepare
        .first()
        .and_then(|program| provider(program).ok().flatten());
    if let Some(toolchain) = toolchain {
        digest.eat(format!("{}-{}", toolchain.name, toolchain.version).as_bytes());
    }
    let mut inputs = vec![wanted.folder.join(&wanted.lock)];
    inputs.extend(wanted.manifests.iter().map(|manifest| root.join(manifest)));
    inputs.sort();
    inputs.dedup();
    for input in inputs {
        digest.eat(input.to_string_lossy().as_bytes());
        digest.eat(&fs::read(&input).unwrap_or_default());
    }
    digest.hex()
}

// The language's manifests of the units whose path the test picks.
fn manifests(units: &[Unit], language: &str, picked: impl Fn(&PathBuf) -> bool) -> Vec<PathBuf> {
    units
        .iter()
        .filter(|unit| picked(&unit.path))
        .flat_map(|unit| unit.markers.iter())
        .filter(|marker| marker.ecosystem == language)
        .map(|marker| marker.path.clone())
        .collect()
}

// A unit no lock holds, told as the preparation it could not have.
fn unlocked(language: &str, unit: &Unit, locks: &[String]) -> Prepared {
    let output = format!(
        "{} has no {} in its folder or any above it: without a lock, no environment can be \
         prepared that another machine would rebuild the same; its package manager writes one",
        shown(&unit.path),
        locks.join(" or ")
    );
    Prepared {
        language: language.to_string(),
        folder: unit.path.clone(),
        units: vec![unit.path.clone()],
        variables: BTreeMap::new(),
        outcome: outcome(language, &unit.path, false, &output),
    }
}

fn told(
    root: &Path,
    wanted: &Wanted,
    variables: BTreeMap<String, String>,
    passed: bool,
    output: &str,
) -> Prepared {
    let folder = wanted
        .folder
        .strip_prefix(root)
        .unwrap_or(&wanted.folder)
        .to_path_buf();
    Prepared {
        language: wanted.language.clone(),
        outcome: outcome(&wanted.language, &folder, passed, output),
        folder,
        units: wanted.units.clone(),
        variables,
    }
}

fn outcome(language: &str, folder: &Path, passed: bool, output: &str) -> CheckOutcome {
    CheckOutcome {
        check: format!("prepare_{language}"),
        unit: folder.to_path_buf(),
        language: language.to_string(),
        passed,
        seconds: 0.0,
        output: if passed {
            String::new()
        } else {
            output.to_string()
        },
        warm: false,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::path::PathBuf;

    use super::prepare;
    use crate::domain::ecosystem::Ecosystem;
    use crate::domain::ecosystem::Environment;
    use crate::domain::marker::Marker;
    use crate::domain::unit::Unit;

    fn unit(path: &str) -> Unit {
        Unit {
            path: PathBuf::from(path),
            markers: vec![Marker {
                path: PathBuf::from(path).join("unit.toml"),
                ecosystem: "x".to_string(),
                members_only: false,
            }],
            files: Vec::new(),
        }
    }

    // A language whose lock prepares an `env` folder beside it, counting each
    // preparation in a file of the home, and refusing a lock reading "stale".
    fn ecosystem(counted: &Path) -> Ecosystem {
        let script = format!(
            "grep -q stale x.lock && {{ echo the lock is stale; exit 1; }}; \
             mkdir -p env && echo prepared >> {}",
            counted.display()
        );
        Ecosystem {
            name: "x".to_string(),
            marker: "unit.toml".to_string(),
            members_only: None,
            tools: Vec::new(),
            environments: vec![Environment {
                lock: "x.lock".to_string(),
                prepare: vec!["sh".to_string(), "-c".to_string(), script],
                folder: "env".to_string(),
                variables: [("X_ENV".to_string(), "{environment}".to_string())].into(),
            }],
            configs: Vec::new(),
        }
    }

    #[test]
    fn a_lock_prepares_its_environment_once_for_every_unit_it_serves_until_its_inputs_move() {
        let made = std::env::temp_dir().join(format!("arbiter-prepare-{}", std::process::id()));
        let _ = fs::remove_dir_all(&made);
        let root = made.join("repo");
        let home = made.join("home");
        let counted = made.join("count");
        for folder in ["ws/a", "ws/b", "loose"] {
            fs::create_dir_all(root.join(folder)).expect("the folder is writable");
            fs::write(root.join(folder).join("unit.toml"), "").expect("the folder is writable");
        }
        fs::write(root.join("ws/x.lock"), "one").expect("the folder is writable");
        let units = [unit("ws/a"), unit("ws/b"), unit("loose")];
        let ecosystems = [ecosystem(&counted)];
        let preparations = || {
            fs::read_to_string(&counted)
                .unwrap_or_default()
                .lines()
                .count()
        };

        let first = prepare(&root, &home, &units, &ecosystems);
        let told: Vec<(&Path, bool, bool)> = first
            .prepared
            .iter()
            .map(|p| (p.folder.as_path(), p.outcome.passed, p.outcome.warm))
            .collect();
        assert_eq!(
            told,
            [
                (Path::new("loose"), false, false),
                (Path::new("ws"), true, false)
            ]
        );
        assert!(first.prepared[0].outcome.output.contains("has no x.lock"));
        let served = &first.prepared[1];
        assert_eq!(served.units, [PathBuf::from("ws/a"), PathBuf::from("ws/b")]);
        assert_eq!(served.outcome.check, "prepare_x");
        assert!(served.variables["X_ENV"].starts_with(&home.to_string_lossy().to_string()));
        assert_eq!(preparations(), 1, "one lock, one preparation");

        let again = prepare(&root, &home, &units, &ecosystems);
        assert!(again.prepared[1].outcome.passed && again.prepared[1].outcome.warm);
        assert_eq!(
            preparations(),
            1,
            "an environment standing on unchanged inputs is kept"
        );

        fs::write(root.join("ws/a/unit.toml"), "more").expect("the folder is writable");
        prepare(&root, &home, &units, &ecosystems);
        assert_eq!(preparations(), 2, "a manifest it serves moved");

        fs::remove_dir_all(root.join("ws/env")).expect("the environment is removable");
        prepare(&root, &home, &units, &ecosystems);
        assert_eq!(preparations(), 3, "an environment gone is prepared again");

        fs::write(root.join("ws/x.lock"), "stale").expect("the folder is writable");
        let refused = prepare(&root, &home, &units, &ecosystems);
        assert!(!refused.prepared[1].outcome.passed);
        assert!(refused.prepared[1]
            .outcome
            .output
            .contains("the lock is stale"));
        let retried = prepare(&root, &home, &units, &ecosystems);
        assert!(
            !retried.prepared[1].outcome.warm,
            "a refused preparation leaves no stamp to stand on"
        );
        let _ = fs::remove_dir_all(&made);
    }
}
