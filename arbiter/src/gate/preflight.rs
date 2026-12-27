use crate::domain::ecosystem::Ecosystem;
use crate::domain::ecosystem::Pin;
use crate::domain::environments::Environments;
use crate::gate::environments::placed;
use crate::gate::pins::fetch;
use crate::logic::core::declarations::declared;
use crate::logic::core::home::home;
use crate::logic::core::language::Language;
use crate::logic::core::repository::is_test;
use crate::logic::core::repository::Repo;
use crate::logic::core::toolchains::provider;
use std::env;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

// The machine's own gaps: every axiom a present pack stands on that arbiter
// could not provide or the machine does not answer, then every program a
// present pack pins that could not be fetched. A toolchain arbiter
// provides is unpacked into its home now, once, and a pin fetched now, once,
// so no run waits on either. A gap is a broken machine, so the caller stops
// before preparing or running anything.
pub fn preflight(root: &Path) -> Vec<String> {
    let languages = crate::logic::packs::languages();
    // A folder that cannot be read leaves no gap to name: the run says why.
    let Ok(repo) = root
        .canonicalize()
        .map_err(|error| error.to_string())
        .and_then(|root| crate::logic::core::units::scan(&root, &languages))
    else {
        return Vec::new();
    };
    let mut needed: std::collections::BTreeMap<&str, Vec<&str>> = Default::default();
    let mut pinned: Vec<(&str, Pin)> = Vec::new();
    for language in &languages {
        let Some(manifest) = language.manifest() else {
            continue;
        };
        // A manifest on a test path is a fixture's: its language demands nothing.
        let present = repo.manifests.iter().any(|path| {
            if path.file_name().is_none_or(|name| name != manifest) {
                return false;
            }
            let unit = repo.unit_of(path);
            let home = repo.units[unit].path.clone();
            !is_test(&home)
        });
        if !present {
            continue;
        }
        for binary in language.axioms() {
            needed.entry(binary).or_default().push(language.label());
        }
        // A record that does not read leaves no pin to fetch: the run says why.
        if let Some(Ok(record)) = language.adapter().map(Ecosystem::read) {
            pinned.extend(record.pins.into_iter().map(|pin| (language.label(), pin)));
        }
    }
    let home = home();
    let mut missing = Vec::new();
    for (binary, labels) in needed {
        let gap = match provider(binary) {
            Err(reason) => Some(reason),
            Ok(Some(toolchain)) => {
                if !toolchain.present(&home) {
                    eprintln!(
                        "arbiter: providing {} {} in {}",
                        toolchain.name,
                        toolchain.version,
                        home.display()
                    );
                }
                toolchain.provided(&home).err()
            }
            Ok(None) if answers(binary) => None,
            Ok(None) => Some(format!("{binary} is not on this machine")),
        };
        if let Some(gap) = gap {
            missing.push(format!(
                "{gap}, and {} units stand on it",
                labels.join(" and ")
            ));
        }
    }
    // A pin is fetched by a toolchain: with one missing, its gap is the gap.
    if missing.is_empty() {
        let pins: Vec<Pin> = pinned.iter().map(|(_, pin)| pin.clone()).collect();
        for ((label, pin), fetched) in pinned.iter().zip(fetch(&home, &pins)) {
            if let Err(reason) = fetched {
                missing.push(format!(
                    "{} could not be fetched, and {label} units stand on it: {reason}",
                    pin.name
                ));
            }
        }
    }
    missing
}

// The gaps left once the environments are prepared: every program a unit's
// entry starts around its tests, or a drift check of its starts in turn,
// that nothing holds, each told with where it was looked for. A program is
// found as it will be when started: a toolchain's, else where an
// environment around the unit links it, else the machine's own. Where an
// environment around the unit does not stand, what it would link is not
// there to find, and its preparation says why. A gap is a broken machine,
// so the caller stops before running anything.
pub fn unheld(root: &Path, environments: &Environments) -> Vec<String> {
    let languages = crate::logic::packs::languages();
    // A folder that cannot be read leaves no gap to name: the run says why.
    let Ok(repo) = crate::logic::core::units::scan(root, &languages) else {
        return Vec::new();
    };
    let mut named: Vec<(PathBuf, String, String)> = Vec::new();
    // A record that does not read names no program: the run says why.
    for (unit, declaration) in declared(root).unwrap_or_default() {
        let Some(tests) = declaration.tests else {
            continue;
        };
        for words in [tests.setup, tests.teardown].into_iter().flatten() {
            if let Some(program) = words.get_ref().first() {
                let stands = format!("the tests of {unit} stand");
                named.push((PathBuf::from(&unit), program.clone(), stands));
            }
        }
    }
    let started = started(root, &repo, &languages).into_iter();
    named.extend(started.map(|(unit, program, check)| (unit, program, format!("{check} stands"))));
    let home = home();
    let place = placed(root, environments);
    let mut missing = Vec::new();
    for (unit, program, stands) in named {
        let ahead = place.folders(&environments.ahead(&unit));
        let gap = match provider(&program) {
            Err(reason) => Some(reason),
            Ok(Some(toolchain)) => toolchain.provided(&home).err(),
            Ok(None) if held(&program, &root.join(&unit), &ahead) => None,
            Ok(None) if !environments.stand(&unit) => None,
            Ok(None) => Some(absent(&program, root, &ahead)),
        };
        if let Some(gap) = gap {
            missing.push(format!("{gap}, and {stands} on it"));
        }
    }
    missing.dedup();
    missing
}

// Each program a drift check of a unit starts in turn by a bare name, with
// the unit and the check starting it. One named by a path is the tree's,
// and its absence is the check's to tell. A unit on a test path is a
// fixture, held to nothing.
fn started(
    root: &Path,
    repo: &Repo,
    languages: &[&dyn Language],
) -> Vec<(PathBuf, String, String)> {
    let mut started = Vec::new();
    for unit in repo.units.iter().filter(|unit| !is_test(&unit.path)) {
        let folder = root.join(&unit.path);
        for language in languages {
            for check in language.drift_checks(root, &folder, "", &mut Vec::new()) {
                let named = check.subprocess.starts.into_iter();
                let bare = named.filter(|program| !program.contains('/'));
                started.extend(
                    bare.map(|program| (unit.path.clone(), program, check.subprocess.name.clone())),
                );
            }
        }
    }
    started
}

// Whether something holds the program: by a bare name, a folder ahead or
// the machine's PATH; else its path from the folder it is started in.
fn held(program: &str, folder: &Path, ahead: &[PathBuf]) -> bool {
    if program.contains('/') {
        return folder.join(program).is_file();
    }
    let machine = env::var_os("PATH");
    let machine = machine.iter().flat_map(env::split_paths);
    let mut places = ahead.iter().cloned().chain(machine);
    places.any(|place| place.join(program).is_file())
}

// A program nothing holds, told with each folder ahead it was looked for
// in, by its path from the listed folder where it sits in it.
fn absent(program: &str, root: &Path, ahead: &[PathBuf]) -> String {
    if program.contains('/') || ahead.is_empty() {
        return format!("{program} is not on this machine");
    }
    let looked: Vec<String> = ahead
        .iter()
        .map(|place| place.strip_prefix(root).unwrap_or(place))
        .map(|place| place.to_string_lossy().into_owned())
        .collect();
    format!(
        "{program} is not on this machine: it is in none of {}, nor on the PATH",
        looked.join(", ")
    )
}

// Whether the binary exists and answers; --version is the one flag they all take.
fn answers(binary: &str) -> bool {
    Command::new(binary)
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use std::path::PathBuf;

    use super::answers;
    use super::held;
    use super::started;
    use super::unheld;
    use crate::domain::check_outcome::CheckOutcome;
    use crate::domain::environments::Environments;
    use crate::domain::environments::Prepared;
    use crate::logic::core::units::scan;
    use crate::logic::packs::languages;

    #[test]
    fn a_program_a_generation_starts_by_a_bare_name_is_the_machine_s_to_hold_before_any_run() {
        let made = std::env::temp_dir().join(format!("arbiter-started-{}", std::process::id()));
        let _ = fs::remove_dir_all(&made);
        let config = "version: v2\nplugins:\n  \
                      - local: [\"uv\", \"run\", \"protoc-gen-py\"]\n    out: gen\n  \
                      - local: protoc-gen-absent\n    out: gen\n  \
                      - local: node_modules/.bin/protoc-gen-es\n    out: gen\n  \
                      - remote: buf.build/bufbuild/es\n    out: gen\n";
        for (file, content) in [
            ("api/buf.yaml", "version: v2\n"),
            ("api/buf.gen.yaml", config),
            ("api/tests/fixtures/shop/buf.yaml", "version: v2\n"),
            ("api/tests/fixtures/shop/buf.gen.yaml", config),
            ("plain/buf.yaml", "version: v2\n"),
        ] {
            let at = made.join(file);
            fs::create_dir_all(at.parent().expect("a file sits in a folder")).expect("writable");
            fs::write(at, content).expect("writable");
        }
        let root = made.canonicalize().expect("the folder resolves");
        let languages = languages();
        let repo = scan(&root, &languages).expect("the folder is read");

        let check = "stale-generated in api".to_string();
        let api = PathBuf::from("api");
        assert_eq!(
            started(&root, &repo, &languages),
            [
                (api.clone(), "uv".to_string(), check.clone()),
                (api, "protoc-gen-absent".to_string(), check)
            ],
            "a program named by a path is the tree's, and a fixture's generation is run by nobody"
        );
        let _ = fs::remove_dir_all(&made);
    }

    #[test]
    fn a_program_named_bare_is_found_where_an_environment_around_its_unit_links_it() {
        let made = std::env::temp_dir().join(format!("arbiter-unheld-{}", std::process::id()));
        let _ = fs::remove_dir_all(&made);
        let config = "version: v2\nplugins:\n  \
                      - local: protoc-gen-linked\n    out: gen\n  \
                      - local: protoc-gen-absent\n    out: gen\n";
        let entry = "[units.\"web/app\".tests]\nsetup = [\"serve-linked\"]\n\
                     teardown = [\"stop-absent\"]\n";
        for (file, content) in [
            ("web/app/buf.yaml", "version: v2\n"),
            ("web/app/buf.gen.yaml", config),
            ("web/modules/.bin/protoc-gen-linked", ""),
            ("web/app/modules/.bin/serve-linked", ""),
            (".arbiter/units.toml", entry),
        ] {
            let at = made.join(file);
            fs::create_dir_all(at.parent().expect("a file sits in a folder")).expect("writable");
            fs::write(at, content).expect("writable");
        }
        let root = made.canonicalize().expect("the folder resolves");
        let prepared = |passed: bool| Environments {
            prepared: vec![Prepared {
                language: "typescript".to_string(),
                folder: PathBuf::from("web"),
                units: vec![PathBuf::from("web/app")],
                variables: Default::default(),
                programs: Some("modules/.bin".to_string()),
                outcome: CheckOutcome {
                    check: "prepare_typescript".to_string(),
                    unit: PathBuf::from("web"),
                    language: "typescript".to_string(),
                    passed,
                    seconds: 0.0,
                    output: String::new(),
                    warm: false,
                    set_up: false,
                },
            }],
        };

        let looked = "it is in none of web/app/modules/.bin, web/modules/.bin, nor on the PATH";
        assert_eq!(
            unheld(&root, &prepared(true)),
            [
                format!(
                    "stop-absent is not on this machine: {looked}, \
                     and the tests of web/app stand on it"
                ),
                format!(
                    "protoc-gen-absent is not on this machine: {looked}, \
                     and stale-generated in web/app stands on it"
                ),
            ],
            "one linked beside the unit or beside the lock is held"
        );
        assert_eq!(
            unheld(&root, &prepared(false)),
            [] as [String; 0],
            "an environment that does not stand is its preparation's to tell"
        );
        assert_eq!(
            unheld(&root, &Environments::default()),
            [
                "serve-linked is not on this machine, and the tests of web/app stand on it",
                "stop-absent is not on this machine, and the tests of web/app stand on it",
                "protoc-gen-linked is not on this machine, \
                 and stale-generated in web/app stands on it",
                "protoc-gen-absent is not on this machine, \
                 and stale-generated in web/app stands on it",
            ],
            "with no environment around the unit, the machine alone holds a program"
        );
        let _ = fs::remove_dir_all(&made);
    }

    #[test]
    fn a_program_is_held_in_a_folder_ahead_or_on_the_path_or_by_its_path_from_its_folder() {
        let made = std::env::temp_dir().join(format!("arbiter-held-{}", std::process::id()));
        let _ = fs::remove_dir_all(&made);
        fs::create_dir_all(made.join("scripts")).expect("the folder is writable");
        fs::write(made.join("scripts/up.sh"), "").expect("the folder is writable");
        assert!(held("sh", &made, &[]));
        assert!(held("./scripts/up.sh", &made, &[]));
        assert!(!held("./scripts/down.sh", &made, &[]));
        assert!(!held("surely-no-machine-carries-this-binary", &made, &[]));
        assert!(held("up.sh", &made, &[made.join("scripts")]));
        assert!(!held("down.sh", &made, &[made.join("scripts")]));
        let _ = fs::remove_dir_all(&made);
    }

    #[test]
    fn an_absent_binary_does_not_answer_and_a_present_one_does() {
        assert!(answers("true"));
        assert!(!answers("surely-no-machine-carries-this-binary"));
    }
}
