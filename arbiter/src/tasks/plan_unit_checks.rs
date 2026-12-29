mod asked;

use std::cell::LazyCell;
use std::collections::BTreeMap;
use std::path::Path;

use task_runner::context::task_context::TaskContext;
use task_runner::declaration::pull::In;
use task_runner::declaration::task::Task;
use task_runner::record::task_failure::TaskFailure;
use toml::Spanned;

use crate::domain::ecosystem::Ecosystem;
use crate::domain::ecosystem::WORKERS;
use crate::domain::environments::Environments;
use crate::domain::folder::Folder;
use crate::domain::found_units::FoundUnits;
use crate::domain::planned_checks::PlannedChecks;
use crate::domain::scope::Scope;
use crate::domain::tool_run::ToolRun;
use crate::domain::unit::shown;
use crate::domain::unit::Unit;
use crate::domain::unit_check::CheckReading;
use crate::domain::unit_check::UnitCheck;
use crate::domain::unit_cone::UnitCone;
use crate::domain::unrun_check::UnrunCheck;
use crate::logic::core::declarations::declared;
use crate::logic::core::declarations::said;
use crate::logic::core::declarations::Tests;
use crate::logic::core::generated::written;
use crate::logic::core::repository::is_test;
use crate::logic::core::word::Word;
use crate::tasks::plan_unit_checks::asked::asked;
use crate::tasks::run_subprocess_as_built::run_subprocess_as_built_task;
use program_runner::subprocess::Subprocess;

// What planning reads: the listed folder, the units found in it, the
// ecosystems, each unit's input cone, the environments prepared, and what
// the gate is asked to judge.
type PlanReads = (
    In<Folder>,
    In<FoundUnits>,
    In<Vec<Ecosystem>>,
    In<Vec<UnitCone>>,
    In<Environments>,
    In<Scope>,
);

pub fn plan_unit_checks_task() -> Task {
    Task::new(
        "plan_unit_checks",
        |context: &mut TaskContext, reads: PlanReads| {
            let (folder, found, ecosystems, cones, environments, scope) = reads;
            let planned = plan_unit_checks(
                context,
                &folder,
                &found.units,
                &ecosystems,
                &cones,
                &environments,
            )?;
            let programs = run_subprocess_as_built_task();
            let kept = |program: &Subprocess| {
                let store = scope.store.as_deref();
                store.is_some_and(|store| programs.keeps(program, store))
            };
            let judged = asked(planned, &scope, &cones, &kept);
            context.measure("unasked", judged.unasked.len() as f64);
            Ok::<PlannedChecks, TaskFailure>(judged)
        },
    )
    .line(
        "each tool of each ecosystem once in every unit of that ecosystem, except a fixture, a \
         unit whose marker only lists members, and the run of its tests in a unit the units \
         record says holds tests that are not hermetic, as the program running it there, \
         handed the configs its words point at, each naming the files generators wrote in \
         the unit where it has a line for them, the unit's input cone, and for a tool needing \
         it the environment prepared for the unit, and for the run of its tests the workers the \
         unit's entry states where the tool takes any, with the reader of what it prints and \
         the program printing its root when it has them, and the program repairing what it \
         finds when it can, then each program a language holds \
         a unit to what it must not drift from by, with the cone its result stands on, and a \
         note for each unit an ecosystem plans nothing in, a language cannot hold yet, whose \
         environment could not be prepared, whose tests are left unrun, or stating workers \
         its tool takes none of; of these the gate judges each check whose result stands on a \
         file at or under the path it is asked about, a unit's tests only where it is asked for \
         tests, and each other one the store keeps the result of, and leaves the rest unasked; \
         before repairing, only the checks a program repairs are planned; \
         it starts nothing",
    )
}

// Ecosystems in the order given, the tools of each in the order its record
// writes them, each tool once per unit, then each language's drift checks,
// unit by unit. A unit on a test path is a fixture: data for some test, not
// code to check. A tool needing an environment runs in the one prepared for
// its unit, and waits when that preparation failed, which tells the cause
// itself: run without it, the tool would only report what is missing. The
// run of a unit's tests is left out where the user's record says they are
// not hermetic: started from the tree alone, it would only report what they
// need and the tree does not hold. It is given the workers the unit's entry
// states where its tool takes any, and a tool taking none runs the tests as
// it does, which a note says.
fn plan_unit_checks(
    context: &mut TaskContext,
    folder: &Folder,
    units: &[Unit],
    ecosystems: &[Ecosystem],
    cones: &[UnitCone],
    environments: &Environments,
) -> Result<PlannedChecks, TaskFailure> {
    let cones: BTreeMap<&Path, &str> = cones
        .iter()
        .map(|of| (of.unit.as_path(), of.cone.digest.as_str()))
        .collect();
    let non_hermetic: BTreeMap<String, String> = said(&folder.path, Word::NonHermeticTests)
        .into_iter()
        .map(|said| (said.unit, said.what))
        .collect();
    // A record that does not read sets nothing up: the unit graph's law
    // names the break.
    let set_up: BTreeMap<String, Tests> = declared(&folder.path)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(unit, declaration)| Some((unit, declaration.tests?)))
        .collect();
    // Read once, and only when a tool planned is handed a config naming them.
    let written = LazyCell::new(|| {
        let files = units.iter().flat_map(|unit| &unit.files);
        written(&folder.path, files.map(|file| file.path.as_path()))
    });
    let mut checks = Vec::new();
    let mut waiting = Vec::new();
    let mut unspread = Vec::new();
    let mut unrun = Vec::new();
    for ecosystem in ecosystems {
        let held: Vec<&Unit> = units
            .iter()
            .filter(|unit| !is_test(&unit.path))
            .filter(|unit| {
                unit.markers
                    .iter()
                    .any(|marker| marker.ecosystem == ecosystem.name && !marker.members_only)
            })
            .collect();
        for tool in &ecosystem.tools {
            let Some(words) = ToolRun::of(&tool.run, ecosystem) else {
                return Err(TaskFailure::from(format!(
                    "the tool {} names no program",
                    tool.name
                )));
            };
            let root = match tool
                .findings
                .as_ref()
                .and_then(|reading| reading.root.as_ref())
            {
                None => None,
                Some(root) => Some(ToolRun::of(root, ecosystem).ok_or_else(|| {
                    TaskFailure::from(format!(
                        "the root of the tool {} names no program",
                        tool.name
                    ))
                })?),
            };
            let repair = match &tool.fix {
                None => None,
                Some(fix) => Some(ToolRun::of(fix, ecosystem).ok_or_else(|| {
                    TaskFailure::from(format!(
                        "the repair of the tool {} names no program",
                        tool.name
                    ))
                })?),
            };
            for unit in &held {
                if let Some(needs) = non_hermetic
                    .get(&shown(&unit.path))
                    .filter(|_| tool.runs_tests)
                {
                    unrun.push(UnrunCheck {
                        check: tool.name.clone(),
                        unit: unit.path.clone(),
                        needs: needs.clone(),
                    });
                    continue;
                }
                let Some(cone) = cones.get(unit.path.as_path()) else {
                    return Err(TaskFailure::from(format!(
                        "the unit {} has no input cone",
                        shown(&unit.path)
                    )));
                };
                let prepared = environments.serving(&ecosystem.name, &unit.path);
                let variables = match prepared {
                    Some(prepared) if tool.prepared && !prepared.outcome.passed => {
                        waiting.push(format!(
                            "{} in {} waits for its environment, which {} could not prepare",
                            tool.name,
                            shown(&unit.path),
                            shown(&prepared.folder)
                        ));
                        continue;
                    }
                    Some(prepared) if tool.prepared => prepared.variables.clone(),
                    _ => BTreeMap::new(),
                };
                let at = &unit.path;
                // A unit's folder holds the units below it, and a tool run
                // in it meets their files too.
                let generated = || {
                    let under = written.iter().filter(|file| file.starts_with(&unit.path));
                    under.cloned().collect()
                };
                let name = format!("{} in {}", tool.name, shown(&unit.path));
                let reading = tool
                    .findings
                    .as_ref()
                    .map(|reading| CheckReading::Findings {
                        reader: reading.reader,
                        root: root.as_ref().map(|root| {
                            let root = root.subprocess(format!("root of {name}"), at, Some(cone));
                            Box::new(root.naming(&generated))
                        }),
                    });
                let repair = repair
                    .as_ref()
                    .map(|repair| repair.subprocess(name.clone(), at, None));
                let mut subprocess = words.subprocess(name, at, Some(cone)).naming(&generated);
                subprocess.variables = variables;
                subprocess.runs_tests = tool.runs_tests;
                if let Some(tests) = set_up.get(&shown(&unit.path)).filter(|_| tool.runs_tests) {
                    let words = |words: &Option<Spanned<Vec<String>>>| {
                        words.as_ref().map(Spanned::get_ref).cloned()
                    };
                    subprocess.setup = words(&tests.setup).unwrap_or_default();
                    subprocess.teardown = words(&tests.teardown).unwrap_or_default();
                    // The entry names a program as a script of the unit does.
                    subprocess.ahead = environments.ahead(&unit.path);
                    // A variable the unit's environment sets stays arbiter's.
                    for (name, value) in &tests.environment_variables {
                        subprocess
                            .variables
                            .entry(name.clone())
                            .or_insert_with(|| value.get_ref().clone());
                    }
                    match (&tests.workers, &tool.workers) {
                        (Some(stated), Some(words)) => {
                            subprocess.workers = Some(*stated.get_ref());
                            let stated = stated.get_ref().to_string();
                            let added = words.iter().map(|word| word.replace(WORKERS, &stated));
                            subprocess.arguments.extend(added);
                        }
                        (Some(_), None) => unspread.push(format!(
                            "{} states the workers of its tests, and {} takes none",
                            shown(&unit.path),
                            tool.name
                        )),
                        (None, _) => {}
                    }
                }
                checks.push(UnitCheck {
                    check: tool.name.clone(),
                    language: ecosystem.name.clone(),
                    unit: unit.path.clone(),
                    subprocess,
                    cone: None,
                    reading,
                    repair,
                });
            }
        }
    }
    let mut notes = unplanned(units, ecosystems);
    notes.extend(waiting);
    notes.extend(unspread);
    for drift in crate::logic::packs::drift_checks(&folder.path, units, environments, &mut notes) {
        checks.push(UnitCheck {
            check: drift.check.check.to_string(),
            language: drift.language.to_string(),
            unit: drift.unit,
            subprocess: drift.check.subprocess,
            cone: Some(drift.check.cone),
            reading: drift.check.reading,
            repair: drift.check.repair,
        });
    }
    context.measure("checks", checks.len() as f64);
    Ok(PlannedChecks {
        checks,
        notes,
        unrun,
        unasked: Vec::new(),
    })
}

// A note for each unit an ecosystem holds and plans nothing in, unit by unit:
// a marker only listing members is checked through its members, and an
// ecosystem with no tool declares none yet.
fn unplanned(units: &[Unit], ecosystems: &[Ecosystem]) -> Vec<String> {
    let mut notes = Vec::new();
    for unit in units.iter().filter(|unit| !is_test(&unit.path)) {
        for ecosystem in ecosystems {
            let Some(marker) = unit
                .markers
                .iter()
                .find(|marker| marker.ecosystem == ecosystem.name)
            else {
                continue;
            };
            if marker.members_only {
                notes.push(format!(
                    "{} is a {} workspace; its members are the units checked",
                    shown(&unit.path),
                    ecosystem.name
                ));
            } else if ecosystem.tools.is_empty() {
                notes.push(format!(
                    "{} is {}, which declares no tools yet",
                    shown(&unit.path),
                    ecosystem.name
                ));
            }
        }
    }
    notes
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::env;
    use std::fs;
    use std::path::Path;
    use std::path::PathBuf;

    use task_runner::context::stop_token::StopToken;
    use task_runner::context::task_context::TaskContext;
    use task_runner::contract::RunId;
    use task_runner::contract::RunRecord;
    use task_runner::contract::TaskAttemptId;

    use super::plan_unit_checks;
    use crate::domain::check_outcome::CheckOutcome;
    use crate::domain::cone::Cone;
    use crate::domain::ecosystem::Ecosystem;
    use crate::domain::ecosystem::FindingsReading;
    use crate::domain::ecosystem::Reader;
    use crate::domain::ecosystem::Tool;
    use crate::domain::environments::Environments;
    use crate::domain::environments::Prepared;
    use crate::domain::folder::Folder;
    use crate::domain::marker::Marker;
    use crate::domain::unit::Unit;
    use crate::domain::unit_check::CheckReading;
    use crate::domain::unit_check::UnitCheck;
    use crate::domain::unit_cone::UnitCone;
    use program_runner::config::Config;
    use program_runner::file::File;
    use program_runner::subprocess::Subprocess;

    // Planning writes nothing, so no folder of its own is needed.
    fn context() -> TaskContext {
        TaskContext::new(
            TaskAttemptId::new(RunId::next(), "plan_unit_checks", 1),
            StopToken::new(),
            env::temp_dir(),
        )
    }

    fn folder() -> Folder {
        Folder {
            path: PathBuf::from("/repository"),
        }
    }

    // Each unit by its path, with the ecosystems marking it and whether each
    // marker only lists members.
    fn units(told: &[(&str, &[(&str, bool)])]) -> Vec<Unit> {
        told.iter()
            .map(|(path, markers)| Unit {
                path: PathBuf::from(path),
                markers: markers
                    .iter()
                    .map(|(ecosystem, members_only)| Marker {
                        path: PathBuf::from(path).join("marker"),
                        ecosystem: ecosystem.to_string(),
                        members_only: *members_only,
                    })
                    .collect(),
                ..Unit::default()
            })
            .collect()
    }

    // A cone for each unit, its digest naming the unit.
    fn cones(units: &[Unit]) -> Vec<UnitCone> {
        units
            .iter()
            .map(|unit| UnitCone {
                unit: unit.path.clone(),
                cone: Cone {
                    digest: format!("cone of {}", unit.path.display()),
                    ..Cone::default()
                },
            })
            .collect()
    }

    fn planned(units: &[Unit], ecosystems: &[Ecosystem]) -> Vec<UnitCheck> {
        plan_unit_checks(
            &mut context(),
            &folder(),
            units,
            ecosystems,
            &cones(units),
            &Environments::default(),
        )
        .expect("the checks are planned")
        .checks
    }

    fn ecosystem(name: &str, tools: &[(&str, &[&str])], configs: &[(&str, &str)]) -> Ecosystem {
        Ecosystem {
            name: name.to_string(),
            marker: "marker".to_string(),
            tools: tools
                .iter()
                .map(|(name, run)| Tool {
                    name: name.to_string(),
                    run: words(run),
                    ..Tool::default()
                })
                .collect(),
            configs: configs
                .iter()
                .map(|(name, content)| Config {
                    name: name.to_string(),
                    content: content.to_string(),
                })
                .collect(),
            ..Ecosystem::default()
        }
    }

    fn words(told: &[&str]) -> Vec<String> {
        told.iter().map(|word| word.to_string()).collect()
    }

    // Each check's program by its name, its folder and its whole line.
    fn told(checks: &[UnitCheck]) -> Vec<(String, String, String)> {
        checks
            .iter()
            .map(|check| line_of(&check.subprocess))
            .collect()
    }

    fn line_of(subprocess: &Subprocess) -> (String, String, String) {
        let mut line = vec![subprocess.program.clone()];
        line.extend(subprocess.arguments.iter().cloned());
        (
            subprocess.name.clone(),
            subprocess.folder.to_string_lossy().into_owned(),
            line.join(" "),
        )
    }

    fn line(name: &str, folder: &str, words: &str) -> (String, String, String) {
        (name.to_string(), folder.to_string(), words.to_string())
    }

    #[test]
    fn each_tool_is_planned_once_per_unit_of_its_ecosystem_in_the_order_written() {
        let ecosystems = vec![
            ecosystem(
                "rust",
                &[
                    ("format_rust", &["cargo", "fmt", "--check"]),
                    ("lint_rust", &["cargo", "clippy"]),
                ],
                &[],
            ),
            ecosystem("python", &[("format_python", &["ruff", "format"])], &[]),
        ];
        let units = units(&[
            ("", &[("rust", false)]),
            ("libs", &[("rust", true)]),
            ("libs/a", &[("python", false), ("rust", false)]),
            ("tools/probe", &[("python", false)]),
        ]);
        let mut context = context();
        let checks = plan_unit_checks(
            &mut context,
            &folder(),
            &units,
            &ecosystems,
            &cones(&units),
            &Environments::default(),
        )
        .expect("the checks are planned")
        .checks;
        assert_eq!(
            told(&checks),
            [
                line("format_rust in .", "", "cargo fmt --check"),
                line("format_rust in libs/a", "libs/a", "cargo fmt --check"),
                line("lint_rust in .", "", "cargo clippy"),
                line("lint_rust in libs/a", "libs/a", "cargo clippy"),
                line("format_python in libs/a", "libs/a", "ruff format"),
                line("format_python in tools/probe", "tools/probe", "ruff format"),
            ]
        );
        assert_eq!(
            checks
                .iter()
                .map(|check| (check.check.as_str(), check.unit.as_path()))
                .collect::<Vec<_>>()[..2],
            [
                ("format_rust", Path::new("")),
                ("format_rust", Path::new("libs/a"))
            ],
            "each check names its tool and its unit"
        );
        assert!(
            checks.iter().all(|check| check.reading.is_none()),
            "a tool whose findings are not read has no reading and asks no root"
        );
        let recorded = context.finished(RunRecord::passed());
        assert!(
            recorded.resources().processes.is_empty(),
            "planning starts no program"
        );
        assert_eq!(recorded.measures.get("checks"), Some(&6.0));
    }

    #[test]
    fn a_tool_whose_findings_are_read_is_run_by_its_own_words_beside_its_root() {
        let mut rust = ecosystem(
            "rust",
            &[("lint_rust", &["cargo", "clippy", "--message-format=json"])],
            &[],
        );
        rust.tools[0].findings = Some(FindingsReading {
            reader: Reader::CargoJson,
            root: Some(words(&["cargo", "locate-project", "--workspace"])),
        });
        let checks = planned(&units(&[("libs/a", &[("rust", false)])]), &[rust]);
        assert_eq!(
            told(&checks),
            [line(
                "lint_rust in libs/a",
                "libs/a",
                "cargo clippy --message-format=json"
            )]
        );
        let Some(CheckReading::Findings {
            reader: Reader::CargoJson,
            root: Some(root),
        }) = &checks[0].reading
        else {
            panic!("its findings are read as cargo prints them, and its root is asked");
        };
        assert_eq!(
            line_of(root),
            line(
                "root of lint_rust in libs/a",
                "libs/a",
                "cargo locate-project --workspace"
            ),
            "the root is asked in the folder the tool runs in"
        );
        assert_eq!(root.cone, checks[0].subprocess.cone, "over the same files");
    }

    #[test]
    fn each_program_carries_the_cone_of_its_unit_and_a_fixture_is_never_checked() {
        let ecosystems = vec![ecosystem(
            "rust",
            &[("lint_rust", &["cargo", "clippy"])],
            &[],
        )];
        let checks = planned(
            &units(&[
                ("", &[("rust", false)]),
                ("libs/a", &[("rust", false)]),
                ("tests/fixture", &[("rust", false)]),
            ]),
            &ecosystems,
        );
        assert_eq!(
            checks
                .iter()
                .map(|check| (
                    check.subprocess.name.as_str(),
                    check.subprocess.cone.as_deref()
                ))
                .collect::<Vec<_>>(),
            [
                ("lint_rust in .", Some("cone of ")),
                ("lint_rust in libs/a", Some("cone of libs/a"))
            ]
        );
    }

    #[test]
    fn a_unit_an_ecosystem_plans_nothing_in_is_noted_unit_by_unit_and_a_fixture_never() {
        let ecosystems = vec![
            ecosystem("proto", &[], &[]),
            ecosystem("rust", &[("lint_rust", &["cargo", "clippy"])], &[]),
        ];
        let units = units(&[
            ("", &[("rust", true)]),
            ("contracts", &[("proto", false)]),
            ("tests/fixture", &[("rust", true)]),
        ]);
        let planned = plan_unit_checks(
            &mut context(),
            &folder(),
            &units,
            &ecosystems,
            &cones(&units),
            &Environments::default(),
        )
        .expect("the checks are planned");
        assert!(planned.checks.is_empty());
        assert_eq!(
            planned.notes,
            [
                ". is a rust workspace; its members are the units checked",
                "contracts is proto, which declares no tools yet"
            ]
        );
    }

    #[test]
    fn a_unit_with_no_input_cone_fails_the_plan() {
        let ecosystems = vec![ecosystem(
            "rust",
            &[("lint_rust", &["cargo", "clippy"])],
            &[],
        )];
        let units = units(&[("libs/a", &[("rust", false)])]);
        let failed = plan_unit_checks(
            &mut context(),
            &folder(),
            &units,
            &ecosystems,
            &[],
            &Environments::default(),
        )
        .expect_err("no cone to stand on");
        assert_eq!(failed.reason, "the unit libs/a has no input cone");
    }

    #[test]
    fn a_program_whose_words_point_at_the_configs_is_handed_them_and_keeps_the_word_for_its_run() {
        let ecosystems = vec![ecosystem(
            "python",
            &[
                (
                    "lint_python",
                    &["ruff", "check", "--config", "{pack}/ruff.toml"],
                ),
                ("format_python", &["ruff", "format"]),
            ],
            &[("ruff.toml", "line-length = 100\n")],
        )];
        let checks = planned(&units(&[("", &[("python", false)])]), &ecosystems);
        assert_eq!(
            checks[0].subprocess.arguments,
            ["check", "--config", "{pack}/ruff.toml"]
        );
        assert_eq!(
            checks[0].subprocess.configs,
            [Config {
                name: "ruff.toml".to_string(),
                content: "line-length = 100\n".to_string(),
            }]
        );
        assert!(
            checks[1].subprocess.configs.is_empty(),
            "words that never point at the configs are handed none"
        );
    }

    #[test]
    fn a_config_holding_a_line_for_them_names_the_files_generators_wrote_in_the_unit_it_is_handed_in(
    ) {
        let root = env::temp_dir().join(format!("arbiter-plan-named-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let files = [
            ("app/src/by_hand_pb2.py", "import os\n"),
            (
                "app/src/made.py",
                "# Generated by a generator. DO NOT EDIT.\n",
            ),
            ("app/src/made.pyi", "class Order: ...\n"),
            ("app/inner/made.py", "# @generated\n"),
            ("other/made.py", "# @generated\n"),
        ];
        for (file, content) in files {
            let path = root.join(file);
            fs::create_dir_all(path.parent().expect("a file sits in a folder"))
                .expect("a folder is made");
            fs::write(path, content).expect("a file is written");
        }
        let mut units = units(&[
            ("app", &[("python", false)]),
            ("app/inner", &[("python", false)]),
            ("other", &[("rust", false)]),
        ]);
        for (file, _) in files {
            let unit = units
                .iter_mut()
                .rev()
                .find(|unit| Path::new(file).starts_with(&unit.path))
                .expect("a unit holds the file");
            unit.files.push(File {
                path: PathBuf::from(file),
                bytes: 0,
                digest: String::new(),
            });
        }
        let ecosystems = vec![ecosystem(
            "python",
            &[
                (
                    "lint_python",
                    &["ruff", "check", "--config", "{pack}/ruff.toml"],
                ),
                ("format_python", &["ruff", "format"]),
            ],
            &[("ruff.toml", "exclude = [\n  \"{generated}\",\n]\n")],
        )];

        let planned = plan_unit_checks(
            &mut context(),
            &Folder { path: root.clone() },
            &units,
            &ecosystems,
            &cones(&units),
            &Environments::default(),
        )
        .expect("the checks are planned");

        let named = |check: &str| {
            let check = planned
                .checks
                .iter()
                .find(|planned| planned.subprocess.name == check);
            let generated = &check.expect("the check is planned").subprocess.generated;
            generated
                .iter()
                .map(|file| file.to_string_lossy().into_owned())
                .collect::<Vec<String>>()
        };
        assert_eq!(
            named("lint_python in app"),
            ["app/inner/made.py", "app/src/made.py", "app/src/made.pyi"],
            "each by its path from the repository, those of a unit below among them, and none \
             for its name"
        );
        assert_eq!(named("lint_python in app/inner"), ["app/inner/made.py"]);
        assert_eq!(
            named("format_python in app"),
            [""; 0],
            "a tool handed no config with a line for them is told none"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_ecosystem_with_no_unit_plans_nothing() {
        let ecosystems = vec![ecosystem(
            "python",
            &[(
                "lint_python",
                &["ruff", "check", "--config", "{pack}/ruff.toml"],
            )],
            &[("ruff.toml", "line-length = 100\n")],
        )];
        let checks = planned(
            &units(&[("", &[("rust", false)]), ("libs", &[("python", true)])]),
            &ecosystems,
        );
        assert!(checks.is_empty());
    }

    #[test]
    fn a_tool_or_a_root_naming_no_program_fails_even_with_no_unit_to_run_it_in() {
        let ecosystems = vec![ecosystem("rust", &[("format_rust", &[])], &[])];
        let failed = plan_unit_checks(
            &mut context(),
            &folder(),
            &units(&[]),
            &ecosystems,
            &[],
            &Environments::default(),
        )
        .expect_err("nothing to start");
        assert_eq!(failed.reason, "the tool format_rust names no program");
        let mut rootless = ecosystem("rust", &[("lint_rust", &["cargo"])], &[]);
        rootless.tools[0].findings = Some(FindingsReading {
            reader: Reader::CargoJson,
            root: Some(Vec::new()),
        });
        let failed = plan_unit_checks(
            &mut context(),
            &folder(),
            &units(&[]),
            &[rootless],
            &[],
            &Environments::default(),
        )
        .expect_err("no root to start");
        assert_eq!(
            failed.reason,
            "the root of the tool lint_rust names no program"
        );
    }

    #[test]
    fn each_language_s_drift_checks_are_planned_after_the_tools_unit_by_unit_and_a_fixture_never() {
        let root = env::temp_dir().join(format!(
            "arbiter-plan-drift-{}-{}",
            std::process::id(),
            RunId::next()
        ));
        for (file, content) in [
            ("api/buf.yaml", "version: v2\n"),
            ("api/buf.gen.yaml", "version: v2\n"),
            ("api/shop.proto", "syntax = \"proto3\";\n"),
            (".arbiter/contracts/api.binpb", "image"),
            ("unsigned/buf.yaml", "version: v2\n"),
            ("tests/fixture/buf.yaml", "version: v2\n"),
            ("tests/fixture/buf.gen.yaml", "version: v2\n"),
        ] {
            let path = root.join(file);
            fs::create_dir_all(path.parent().expect("a file sits in a folder"))
                .expect("a folder is made");
            fs::write(path, content).expect("a file is written");
        }
        let ecosystems = vec![ecosystem("proto", &[("lint_proto", &["buf", "lint"])], &[])];
        let units = units(&[
            ("api", &[("proto", false)]),
            ("unsigned", &[("proto", false)]),
            ("tests/fixture", &[("proto", false)]),
        ]);
        let listed = Folder { path: root.clone() };

        let planned = plan_unit_checks(
            &mut context(),
            &listed,
            &units,
            &ecosystems,
            &cones(&units),
            &Environments::default(),
        )
        .expect("the checks are planned");

        let named: Vec<(&str, &str, &str)> = planned
            .checks
            .iter()
            .map(|check| {
                (
                    check.subprocess.name.as_str(),
                    check.check.as_str(),
                    check.language.as_str(),
                )
            })
            .collect();
        assert_eq!(
            named,
            [
                ("lint_proto in api", "lint_proto", "proto"),
                ("lint_proto in unsigned", "lint_proto", "proto"),
                ("stale-generated in api", "stale-generated", "proto"),
                (
                    "inter-language-break in api",
                    "inter-language-break",
                    "proto"
                ),
            ]
        );
        let generated = &planned.checks[2];
        assert_eq!(generated.unit, PathBuf::from("api"));
        assert_eq!(generated.subprocess.folder, PathBuf::from("api"));
        assert_eq!(generated.reading, Some(CheckReading::GeneratedCode));
        let repair = generated.repair.as_ref().expect("buf writes it in place");
        assert!(!repair.stages(), "the repair writes in place");
        assert!(
            planned.checks[3].repair.is_none(),
            "a break against the signed image is no program's to repair"
        );
        assert_ne!(
            generated.subprocess.cone.as_deref(),
            Some("cone of api"),
            "a drift check stands on what its program reads, not on the unit's cone"
        );
        let own = generated.cone.as_ref().expect("which the check tells");
        assert_eq!(Some(&own.digest), generated.subprocess.cone.as_ref());
        assert!(own.holds.contains_key(Path::new("api/shop.proto")));
        assert!(
            planned.checks[0].cone.is_none(),
            "a tool's check stands on its unit's cone"
        );
        assert!(
            planned.checks[3].reading.is_none(),
            "how the program exits tells a break"
        );
        assert_eq!(
            planned.notes,
            ["unsigned has no contracts reference; arbiter ledger sign records today's"]
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_tests_an_entry_sets_up_find_the_programs_the_environments_around_the_unit_link() {
        let root = env::temp_dir().join(format!("arbiter-plan-set-up-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(".arbiter")).expect("a folder is made");
        fs::write(
            root.join(".arbiter/units.toml"),
            "[units.\"web/app\".tests]\nsetup = [\"serve\"]\nteardown = [\"stop\"]\n",
        )
        .expect("a file is written");
        let mut ecosystems = vec![ecosystem(
            "typescript",
            &[
                ("lint_typescript", &["biome"]),
                ("test_typescript", &["vitest"]),
            ],
            &[],
        )];
        ecosystems[0].tools[1].runs_tests = true;
        let units = units(&[("web/app", &[("typescript", false)])]);
        let mut linking = Environments::default();
        linking.prepared.push(Prepared {
            language: "typescript".to_string(),
            folder: PathBuf::from("web"),
            units: vec![PathBuf::from("web/app")],
            variables: BTreeMap::new(),
            programs: Some("modules/.bin".to_string()),
            outcome: CheckOutcome {
                check: "prepare_typescript".to_string(),
                unit: PathBuf::from("web"),
                language: "typescript".to_string(),
                passed: true,
                seconds: 0.0,
                output: String::new(),
                warm: false,
                set_up: false,
            },
        });

        let planned = plan_unit_checks(
            &mut context(),
            &Folder { path: root.clone() },
            &units,
            &ecosystems,
            &cones(&units),
            &linking,
        )
        .expect("the checks are planned");

        let ahead: Vec<(&str, &[String])> = planned
            .checks
            .iter()
            .map(|check| {
                (
                    check.subprocess.name.as_str(),
                    check.subprocess.ahead.as_slice(),
                )
            })
            .collect();
        assert_eq!(
            ahead,
            [
                ("lint_typescript in web/app", [].as_slice()),
                (
                    "test_typescript in web/app",
                    [
                        "{repository}/web/app/modules/.bin".to_string(),
                        "{repository}/web/modules/.bin".to_string()
                    ]
                    .as_slice()
                ),
            ],
            "the entry names a program as a script of the unit does, and no other tool is handed any"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_run_of_a_unit_s_tests_is_given_the_workers_its_entry_states_where_its_tool_takes_any() {
        let root = env::temp_dir().join(format!("arbiter-plan-workers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(".arbiter")).expect("a folder is made");
        fs::write(
            root.join(".arbiter/units.toml"),
            "[units.spread.tests]\nworkers = 4\n[units.web.tests]\nworkers = 2\n",
        )
        .expect("a file is written");
        let mut ecosystems = vec![
            ecosystem(
                "python",
                &[
                    ("lint_python", &["ruff"]),
                    ("test_python", &["pytest", "-q"]),
                ],
                &[],
            ),
            ecosystem("typescript", &[("test_typescript", &["vitest"])], &[]),
        ];
        ecosystems[0].tools[0].workers = Some(words(&["--jobs={workers}"]));
        ecosystems[0].tools[1].runs_tests = true;
        ecosystems[0].tools[1].workers = Some(words(&["-n", "{workers}"]));
        ecosystems[1].tools[0].runs_tests = true;
        let units = units(&[
            ("spread", &[("python", false)]),
            ("serial", &[("python", false)]),
            ("web", &[("typescript", false)]),
        ]);

        let planned = plan_unit_checks(
            &mut context(),
            &Folder { path: root.clone() },
            &units,
            &ecosystems,
            &cones(&units),
            &Environments::default(),
        )
        .expect("the checks are planned");

        assert_eq!(
            told(&planned.checks),
            [
                line("lint_python in spread", "spread", "ruff"),
                line("lint_python in serial", "serial", "ruff"),
                line("test_python in spread", "spread", "pytest -q -n 4"),
                line("test_python in serial", "serial", "pytest -q"),
                line("test_typescript in web", "web", "vitest"),
            ],
            "only the run of the tests is given workers, and only in a unit stating them"
        );
        assert_eq!(
            planned
                .checks
                .iter()
                .map(|check| check.subprocess.slots())
                .collect::<Vec<_>>(),
            [1, 1, 4, 1, 1],
            "a run given workers holds a slot for each at least, and any other run one"
        );
        assert_eq!(
            planned
                .checks
                .iter()
                .map(|check| check.subprocess.runs_tests)
                .collect::<Vec<_>>(),
            [false, false, true, true, true],
            "a program is told whether its run is the run of its unit's tests"
        );
        assert_eq!(
            planned.notes,
            ["web states the workers of its tests, and test_typescript takes none"]
        );
        let _ = fs::remove_dir_all(&root);
    }

    // A tool needing an environment is handed the one prepared for its unit,
    // and waits with a note when that preparation failed; a tool needing
    // none runs either way.
    #[test]
    fn a_tool_needing_an_environment_runs_in_the_one_prepared_for_its_unit_or_waits() {
        let mut ecosystems = vec![ecosystem(
            "python",
            &[("lint_python", &["ruff"]), ("test_python", &["pytest"])],
            &[],
        )];
        ecosystems[0].tools[1].prepared = true;
        let units = units(&[
            ("ready", &[("python", false)]),
            ("broken", &[("python", false)]),
        ]);
        let prepared = |folder: &str, passed: bool| Prepared {
            language: "python".to_string(),
            folder: PathBuf::from(folder),
            units: vec![PathBuf::from(folder)],
            variables: BTreeMap::from([("VIRTUAL".to_string(), format!("/home/{folder}"))]),
            programs: Some(format!("/home/{folder}/bin")),
            outcome: CheckOutcome {
                check: "prepare_python".to_string(),
                unit: PathBuf::from(folder),
                language: "python".to_string(),
                passed,
                seconds: 0.0,
                output: String::new(),
                warm: false,
                set_up: false,
            },
        };
        let environments = Environments {
            prepared: vec![prepared("ready", true), prepared("broken", false)],
        };
        let planned = plan_unit_checks(
            &mut context(),
            &folder(),
            &units,
            &ecosystems,
            &cones(&units),
            &environments,
        )
        .expect("the checks are planned");
        let handed: Vec<(&str, Option<&str>)> = planned
            .checks
            .iter()
            .map(|check| {
                (
                    check.subprocess.name.as_str(),
                    check
                        .subprocess
                        .variables
                        .get("VIRTUAL")
                        .map(String::as_str),
                )
            })
            .collect();
        assert_eq!(
            handed,
            [
                ("lint_python in ready", None),
                ("lint_python in broken", None),
                ("test_python in ready", Some("/home/ready")),
            ]
        );
        assert_eq!(
            planned.notes,
            ["test_python in broken waits for its environment, which broken could not prepare"]
        );
    }
}
