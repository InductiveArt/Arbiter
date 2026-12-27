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
use crate::domain::place::Place;
use crate::domain::unit::shown;
use crate::domain::unit::Unit;
use crate::logic::core::digest::Digest;
use crate::logic::core::ecosystems::ecosystems;
use crate::logic::core::home::environment;
use crate::logic::core::home::home;
use crate::logic::core::home::locked_by;
use crate::logic::core::home::place;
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

// Where the repository stands on this machine, with the folder arbiter's
// home keeps for each environment prepared.
pub fn placed(root: &Path, environments: &Environments) -> Place {
    let prepared = environments.prepared.iter();
    place(
        &home(),
        root,
        prepared.map(|prepared| (prepared.language.as_str(), prepared.folder.as_path())),
    )
}

// What the file stamping an environment is named by, beside the
// environment: it says what the environment was prepared from, then the
// folder it was prepared for.
const STAMP: &str = "prepared";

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

// Each lock prepared once for every unit it serves, the locks side by side,
// once the home is swept of what serves no folder any more.
// A unit its language would prepare and no lock holds is told as a
// preparation that failed: without a lock there is no environment to judge
// it in that another machine would rebuild the same.
pub fn prepare(root: &Path, home: &Path, units: &[Unit], ecosystems: &[Ecosystem]) -> Environments {
    sweep(home);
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
    let place = place(
        home,
        root,
        wanted
            .iter()
            .map(|wanted| (wanted.language.as_str(), wanted.from(root))),
    );
    thread::scope(|scope| {
        let running: Vec<_> = wanted
            .iter()
            .map(|wanted| scope.spawn(|| made(root, &place, wanted)))
            .collect();
        for (one, wanted) in running.into_iter().zip(&wanted) {
            prepared.push(
                one.join()
                    .unwrap_or_else(|_| told(root, wanted, false, "its preparation panicked")),
            );
        }
    });
    prepared.sort_by(|a, b| (&a.language, &a.folder).cmp(&(&b.language, &b.folder)));
    Environments { prepared }
}

// The environment made ready: left as it is when it stands and its stamp
// names the inputs it would be prepared from now and its folder, else
// prepared again and stamped once its preparation passes. A stamp that cannot be written only
// costs the next run a preparation.
fn made(root: &Path, place: &Place, wanted: &Wanted) -> Prepared {
    let home = &place.home;
    let kept = environment(home, &wanted.language, &wanted.folder);
    let given = |text: &str| place.given(&apart(root, wanted, text));
    let variables: BTreeMap<String, String> = variables(root, wanted)
        .into_iter()
        .map(|(name, value)| (name, place.given(&value)))
        .collect();
    let told = |passed: bool, output: &str| told(root, wanted, passed, output);
    let lives = wanted.folder.join(given(&wanted.record.folder));
    let stamp_file = kept.with_extension(STAMP);
    let stamp = format!("{}\n{}\n", stamp(root, wanted), wanted.folder.display());
    if lives.is_dir() && fs::read_to_string(&stamp_file).ok().as_deref() == Some(stamp.as_str()) {
        let mut warm = told(true, "");
        warm.outcome.warm = true;
        return warm;
    }
    let _ = fs::remove_file(&stamp_file);
    let started = Instant::now();
    let Some((program, arguments)) = wanted.record.prepare.split_first() else {
        return told(false, "its record names no program preparing it");
    };
    let finished = command(program, &[]).and_then(|mut command| {
        command
            .args(arguments.iter().map(|word| given(word)))
            .current_dir(&wanted.folder)
            .envs(&variables)
            .output()
            .map_err(|error| format!("{program} did not start: {error}"))
    });
    let mut prepared = match finished {
        Err(reason) => told(false, &reason),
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
            told(passed, &printed)
        }
    };
    prepared.outcome.seconds = started.elapsed().as_secs_f64();
    prepared
}

// The home swept of every environment whose stamp names a folder that is
// gone: a repository removed would leave its environments for good, one
// for each copy or worktree ever gated. A stamp naming no folder is an
// older arbiter's, which may be standing on it now, and is left to it.
fn sweep(home: &Path) {
    let kept = home.join("environments");
    let stamps = fs::read_dir(&kept).into_iter().flatten().flatten();
    for stamp in stamps.map(|entry| entry.path()) {
        if stamp.extension().is_none_or(|extension| extension != STAMP) {
            continue;
        }
        let written = fs::read_to_string(&stamp).unwrap_or_default();
        let Some(folder) = written.lines().nth(1) else {
            continue;
        };
        if !Path::new(folder).exists() {
            let _ = fs::remove_dir_all(stamp.with_extension(""));
            let _ = fs::remove_file(&stamp);
        }
    }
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
        programs: None,
        outcome: outcome(language, &unit.path, false, &output),
    }
}

impl Wanted<'_> {
    // The folder holding the lock, told from the repository.
    fn from<'folder>(&'folder self, root: &Path) -> &'folder Path {
        self.folder.strip_prefix(root).unwrap_or(&self.folder)
    }
}

// A word of the environment's record told apart from any machine: the
// folder the home keeps for the environment named by the word standing for
// it, which a place gives its path.
fn apart(root: &Path, wanted: &Wanted, word: &str) -> String {
    let kept = Place::environment(&wanted.language, wanted.from(root));
    word.replace("{environment}", &kept)
}

// The variables a program run in the environment is handed, told apart from
// any machine.
fn variables(root: &Path, wanted: &Wanted) -> BTreeMap<String, String> {
    let handed = wanted.record.variables.iter();
    handed
        .map(|(name, value)| (name.clone(), apart(root, wanted, value)))
        .collect()
}

// How the environment's preparation ended, with what a program started
// around a unit it serves is handed of it.
fn told(root: &Path, wanted: &Wanted, passed: bool, output: &str) -> Prepared {
    let folder = wanted.from(root).to_path_buf();
    Prepared {
        language: wanted.language.clone(),
        outcome: outcome(&wanted.language, &folder, passed, output),
        folder,
        units: wanted.units.clone(),
        variables: variables(root, wanted),
        programs: Some(apart(root, wanted, &wanted.record.programs)),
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
        set_up: false,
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
                ..Marker::default()
            }],
            ..Unit::default()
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
            environments: vec![Environment {
                lock: "x.lock".to_string(),
                prepare: vec!["sh".to_string(), "-c".to_string(), script],
                folder: "env".to_string(),
                programs: "env/bin".to_string(),
                variables: [("X_ENV".to_string(), "{environment}".to_string())].into(),
            }],
            ..Ecosystem::default()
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
        assert_eq!(
            served.variables["X_ENV"], "{environment x ws}",
            "the folder the home keeps is named by its word, the same in every copy"
        );
        assert_eq!(served.programs.as_deref(), Some("env/bin"));
        assert_eq!(first.prepared[0].programs, None, "no lock, nothing linked");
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

    #[test]
    fn an_environment_kept_in_the_home_goes_once_the_folder_it_was_prepared_for_is_gone() {
        let made = std::env::temp_dir().join(format!("arbiter-swept-{}", std::process::id()));
        let _ = fs::remove_dir_all(&made);
        let home = made.join("home");
        let kept_in_home = Ecosystem {
            name: "x".to_string(),
            marker: "unit.toml".to_string(),
            environments: vec![Environment {
                lock: "x.lock".to_string(),
                prepare: ["sh", "-c", "mkdir -p \"$X_ENV\""]
                    .map(str::to_string)
                    .into(),
                folder: "{environment}".to_string(),
                programs: "{environment}/bin".to_string(),
                variables: [("X_ENV".to_string(), "{environment}".to_string())].into(),
            }],
            ..Ecosystem::default()
        };
        let repository = |name: &str| {
            let root = made.join(name);
            fs::create_dir_all(root.join("a")).expect("the folder is writable");
            fs::write(root.join("a/unit.toml"), "").expect("the folder is writable");
            fs::write(root.join("a/x.lock"), "one").expect("the folder is writable");
            root
        };
        let kept = || {
            let mut kept: Vec<String> = fs::read_dir(home.join("environments"))
                .expect("the home keeps environments")
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect();
            kept.sort();
            kept
        };
        let (passing, staying) = (repository("passing"), repository("staying"));
        let ecosystems = [kept_in_home];
        prepare(&passing, &home, &[unit("a")], &ecosystems);
        prepare(&staying, &home, &[unit("a")], &ecosystems);
        let both = kept();
        assert_eq!(both.len(), 4, "each environment and its stamp: {both:?}");
        fs::write(
            home.join("environments/older.prepared"),
            "a stamp naming no folder",
        )
        .expect("the home is writable");

        fs::remove_dir_all(&passing).expect("the repository is removable");
        let again = prepare(&staying, &home, &[unit("a")], &ecosystems);

        assert!(
            again.prepared[0].outcome.warm,
            "the one still served is kept"
        );
        let left = kept();
        assert_eq!(
            left.len(),
            3,
            "the environment of the folder that is gone went with its stamp, and one \
             an older arbiter stamped is left to it: {left:?}"
        );
        assert!(left.contains(&"older.prepared".to_string()));
        let _ = fs::remove_dir_all(&made);
    }
}
