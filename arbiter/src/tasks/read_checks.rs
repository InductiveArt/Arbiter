use std::fs;
use std::path::Path;
use std::path::PathBuf;

use task_runner::context::task_context::TaskContext;
use task_runner::declaration::pull::In;
use task_runner::declaration::task::Task;
use task_runner::record::task_failure::TaskFailure;

use crate::domain::cargo_json::read_cargo_json;
use crate::domain::cargo_json::rendered;
use crate::domain::cargo_json::workspace_root;
use crate::domain::diagnostic::Diagnostic;
use crate::domain::ecosystem::Reader;
use crate::domain::finding::Finding;
use crate::domain::folder::Folder;
use crate::domain::found_units::FoundUnits;
use crate::domain::github_annotations::read_github_annotations;
use crate::domain::github_annotations::rendered_annotations;
use crate::domain::planned_checks::with_exits;
use crate::domain::planned_checks::PlannedChecks;
use crate::domain::read_checks::CheckVerdict;
use crate::domain::read_checks::ReadChecks;
use crate::domain::unit_check::CheckReading;
use crate::domain::unit_check::UnitCheck;
use program_runner::subprocess::Subprocess;
use program_runner::subprocess::SubprocessExit;

pub fn read_checks_task() -> Task {
    Task::new(
        "read_checks",
        |context: &mut TaskContext,
         (folder, found, planned, exits): (
            In<Folder>,
            In<FoundUnits>,
            In<PlannedChecks>,
            In<Vec<SubprocessExit>>,
        )| { read_checks(context, &folder, &found, &planned.checks, &exits) },
    )
    .line(
        "what each check's programs left, read as the check's reading says: whether the check \
         passed, all it told when it did not, and its findings, their files placed from the \
         root printed for them or else from the unit; a check with no reading passes when its \
         program exits with 0, \
         and generated code staged is held to the unit's own, as the folder lists it, by the \
         unit's language; every \
         check is read even after one could not be",
    )
}

// The exits come as the checks list their programs. Every check is read even
// after one could not be, so one attempt tells each that could not.
fn read_checks(
    context: &mut TaskContext,
    folder: &Folder,
    found: &FoundUnits,
    checks: &[UnitCheck],
    exits: &[SubprocessExit],
) -> Result<ReadChecks, TaskFailure> {
    // A program replayed from where another copy stands printed its paths
    // from there.
    let here = resolved(&folder.path)?;
    let exits: Vec<SubprocessExit> = exits.iter().map(|exit| exit.told_at(&here)).collect();
    let ended = with_exits(checks, &exits).map_err(TaskFailure::from)?;
    let mut read = ReadChecks {
        verdicts: Vec::with_capacity(checks.len()),
        findings: Vec::new(),
        notes: Vec::new(),
    };
    let mut unread: Vec<&str> = Vec::new();
    for (check, ran) in ended {
        for exit in ran.iter().filter(|exit| exit.stopped_after.is_some()) {
            read.notes.push(format!(
                "{} did not finish: {}; the report holds what it printed",
                check.subprocess.name,
                exit.ended(&check.subprocess.program)
            ));
        }
        match read_check(folder, found, check, ran) {
            Ok((verdict, found)) => {
                read.verdicts.push(verdict);
                read.findings.extend(found);
            }
            Err(failure) => {
                context.note(format!("{}: {}", check.subprocess.name, failure.reason));
                unread.push(&check.subprocess.name);
            }
        }
    }
    let failed = read.verdicts.iter().filter(|verdict| !verdict.passed);
    context.measure("failed", failed.count() as f64);
    context.measure("findings", read.findings.len() as f64);
    if unread.is_empty() {
        Ok(read)
    } else {
        Err(TaskFailure::from(format!(
            "{} of {} checks could not be read: {}",
            unread.len(),
            checks.len(),
            unread.join(", ")
        )))
    }
}

// One check read from the exits of its programs, its own then its root's,
// as its reading says: with none, how its program exited is the whole of it.
fn read_check(
    folder: &Folder,
    found: &FoundUnits,
    check: &UnitCheck,
    ran: &[SubprocessExit],
) -> Result<(CheckVerdict, Vec<Finding>), TaskFailure> {
    let Some((exit, rest)) = ran.split_first() else {
        return Err(TaskFailure::from("no exit was handed for it"));
    };
    match &check.reading {
        None => Ok((exited(check, exit, exit.printed()), Vec::new())),
        Some(CheckReading::Findings {
            reader: Reader::CargoJson,
            root,
        }) => {
            let found = cargo_findings(folder, check, root.as_deref(), exit, rest.first())?;
            let printed = format!("{}{}", rendered(&exit.stdout), exit.stderr);
            Ok((exited(check, exit, printed), found))
        }
        Some(CheckReading::Findings {
            reader: Reader::GithubAnnotations,
            root: None,
        }) => {
            let diagnostics = read_github_annotations(&exit.stdout);
            let found = placed(
                &check.check,
                diagnostics,
                &folder.path.join(&check.subprocess.folder),
                &folder.path,
            )?;
            let printed = format!("{}{}", rendered_annotations(&exit.stdout), exit.stderr);
            Ok((exited(check, exit, printed), found))
        }
        Some(CheckReading::Findings {
            reader: Reader::GithubAnnotations,
            root: Some(_),
        }) => Err(TaskFailure::from(
            "github annotations name their files whole or from the unit, so no root is read",
        )),
        Some(CheckReading::GeneratedCode) => {
            Ok((generated(folder, found, check, exit)?, Vec::new()))
        }
    }
}

// The verdict of a check its program's exit decides: passed on 0, else all
// it told, as a person reads it, after how it was stopped where it never
// ended.
fn exited(check: &UnitCheck, exit: &SubprocessExit, told: String) -> CheckVerdict {
    let passed = exit.exited_with_zero();
    let output = if passed {
        String::new()
    } else if exit.stopped_after.is_some() {
        format!("{}\n{told}", exit.ended(&check.subprocess.program))
    } else {
        told
    };
    CheckVerdict { passed, output }
}

// The verdict of a check staging generated code: a program that did not
// exit with 0 generated nothing to compare, and tells why itself; else the
// check passes only when the committed code differs nowhere from the code
// staged, as the unit's language compares them.
fn generated(
    folder: &Folder,
    found: &FoundUnits,
    check: &UnitCheck,
    exit: &SubprocessExit,
) -> Result<CheckVerdict, TaskFailure> {
    if !exit.exited_with_zero() {
        return Ok(exited(check, exit, exit.printed()));
    }
    let Some(language) = crate::logic::packs::language(&check.language) else {
        return Err(TaskFailure::from(format!(
            "no language named {} compares its generated code",
            check.language
        )));
    };
    let drift = language.drift(
        &exit.staged,
        &found.listed(),
        &folder.path,
        &folder.path.join(&check.subprocess.folder),
    );
    Ok(CheckVerdict {
        passed: drift.problems.is_empty(),
        output: drift.problems.join("\n"),
    })
}

// The findings cargo printed for a check, placed. The root is read only when
// a finding needs placing: a tool that could not read its own project prints
// nothing to place, and its root fails the same way.
fn cargo_findings(
    folder: &Folder,
    check: &UnitCheck,
    root: Option<&Subprocess>,
    exit: &SubprocessExit,
    located: Option<&SubprocessExit>,
) -> Result<Vec<Finding>, TaskFailure> {
    let diagnostics = read_cargo_json(&exit.stdout);
    if diagnostics.is_empty() {
        return Ok(Vec::new());
    }
    let base = match (root, located) {
        (None, _) => folder.path.join(&check.subprocess.folder),
        (Some(root), Some(located)) => {
            if !located.exited_with_zero() {
                return Err(TaskFailure::from(format!(
                    "no root for its paths: {}",
                    located.ended(&root.program)
                )));
            }
            workspace_root(&located.stdout).map_err(TaskFailure::from)?
        }
        (Some(_), None) => {
            return Err(TaskFailure::from("no exit was handed for its root"));
        }
    };
    placed(&check.check, diagnostics, &base, &folder.path)
}

// Each diagnostic as a finding of the check, its file by path from the listed
// folder when it is under it and by its whole path when it is not. Both
// folders are taken as the disk resolves them, so a link in the way of either
// does not move a file out of its place.
fn placed(
    check: &str,
    diagnostics: Vec<Diagnostic>,
    base: &Path,
    listed: &Path,
) -> Result<Vec<Finding>, TaskFailure> {
    let base = resolved(base)?;
    let listed = resolved(listed)?;
    Ok(diagnostics
        .into_iter()
        .map(|diagnostic| {
            let whole = base.join(&diagnostic.file);
            Finding {
                check: check.to_string(),
                rule: diagnostic.code,
                file: whole
                    .strip_prefix(&listed)
                    .map_or_else(|_| whole.clone(), Path::to_path_buf),
                line: diagnostic.line,
                reason: diagnostic.message,
            }
        })
        .collect())
}

fn resolved(folder: &Path) -> Result<PathBuf, TaskFailure> {
    fs::canonicalize(folder).map_err(|error| {
        TaskFailure::from(format!(
            "{} could not be resolved: {error}",
            folder.display()
        ))
    })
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

    use super::placed;
    use super::read_checks;
    use crate::domain::diagnostic::Diagnostic;
    use crate::domain::ecosystem::Reader;
    use crate::domain::finding::Finding;
    use crate::domain::folder::Folder;
    use crate::domain::found_units::FoundUnits;
    use crate::domain::read_checks::CheckVerdict;
    use crate::domain::unit_check::CheckReading;
    use crate::domain::unit_check::UnitCheck;
    use crate::logic::core::units::find;
    use crate::logic::packs::languages;
    use program_runner::digest::Digest;
    use program_runner::subprocess::Subprocess;
    use program_runner::subprocess::SubprocessExit;

    const LINT: &str = r#"{"reason":"compiler-message","message":{"code":{"code":"clippy::eq_op"},"level":"error","message":"equal expressions as operands to `==`","spans":[{"file_name":"src/lib.rs","is_primary":true,"line_start":2}]}}"#;

    // A folder of its own per test, as the disk resolves it.
    fn listed(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!(
            "arbiter-read-checks-{name}-{}-{}",
            std::process::id(),
            RunId::next()
        ));
        fs::create_dir_all(&dir).expect("the folder is made");
        fs::canonicalize(&dir).expect("the folder resolves")
    }

    // The units of a folder as the gate finds them.
    fn found(root: &Path) -> FoundUnits {
        find(root, &languages()).expect("the folder is listed")
    }

    fn context() -> TaskContext {
        TaskContext::new(
            TaskAttemptId::new(RunId::next(), "read_checks", 1),
            StopToken::new(),
            env::temp_dir(),
        )
    }

    fn program(name: &str, folder: &Path) -> Subprocess {
        Subprocess {
            name: name.to_string(),
            program: "cargo".to_string(),
            arguments: Vec::new(),
            folder: folder.to_path_buf(),
            configs: Vec::new(),
            generated: Vec::new(),
            cone: None,
            variables: BTreeMap::new(),
            ahead: Vec::new(),
            starts: Vec::new(),
            setup: Vec::new(),
            teardown: Vec::new(),
            workers: None,
            runs_tests: false,
        }
    }

    // The lint of one unit under the listed folder, its findings read as
    // cargo prints them, beside the program printing its root.
    fn lint(unit: &str) -> UnitCheck {
        let name = format!("lint_rust in {unit}");
        let at = Path::new(unit);
        UnitCheck {
            check: "lint_rust".to_string(),
            language: "rust".to_string(),
            unit: PathBuf::from(unit),
            subprocess: program(&name, at),
            cone: None,
            reading: Some(CheckReading::Findings {
                reader: Reader::CargoJson,
                root: Some(Box::new(program(&format!("root of {name}"), at))),
            }),
            repair: None,
        }
    }

    fn exit(code: i32, stdout: &str) -> SubprocessExit {
        SubprocessExit {
            repository: PathBuf::new(),
            code: Some(code),
            signal: None,
            stdout: stdout.to_string(),
            stderr: String::new(),
            staged: Vec::new(),
            stopped_after: None,
        }
    }

    // The check of one unit's generated code under the listed folder, read
    // from what its program staged by the language named.
    fn generation(unit: &str, language: &str) -> UnitCheck {
        UnitCheck {
            check: "stale-generated".to_string(),
            language: language.to_string(),
            unit: PathBuf::from(unit),
            subprocess: program(&format!("stale-generated in {unit}"), Path::new(unit)),
            cone: None,
            reading: Some(CheckReading::GeneratedCode),
            repair: None,
        }
    }

    // An exit with 0 of a program that staged one file with the content given.
    fn staging(file: &str, content: &str) -> SubprocessExit {
        SubprocessExit {
            staged: vec![Digest::file(Path::new(file), content.as_bytes())],
            ..exit(0, "")
        }
    }

    fn verdict(passed: bool, output: &str) -> CheckVerdict {
        CheckVerdict {
            passed,
            output: output.to_string(),
        }
    }

    #[test]
    fn a_root_is_read_only_when_a_finding_needs_placing_and_the_finding_s_file_runs_from_it() {
        let listed = listed("rooted");
        fs::create_dir_all(listed.join("libs").join("b")).expect("the folder is made");
        let checks = [lint("a"), lint("libs/b")];
        let root = format!("{{\"root\":\"{}\"}}", listed.join("Cargo.toml").display());
        // The first check prints nothing to place, so its failed root is never read.
        let exits = [exit(0, ""), exit(101, ""), exit(101, LINT), exit(0, &root)];
        let read = read_checks(
            &mut context(),
            &Folder {
                path: listed.clone(),
            },
            &found(&listed),
            &checks,
            &exits,
        )
        .expect("both checks are read");
        assert_eq!(
            read.verdicts,
            [verdict(true, ""), verdict(false, "")],
            "a check passes when its own program exits with 0, whatever its root does"
        );
        let told: Vec<(&str, &Path, Option<u32>)> = read
            .findings
            .iter()
            .map(|finding| (finding.check.as_str(), finding.file.as_path(), finding.line))
            .collect();
        assert_eq!(
            told,
            [("lint_rust", Path::new("src/lib.rs"), Some(2))],
            "the file runs from the root cargo named, not from the unit"
        );
        let _ = fs::remove_dir_all(&listed);
    }

    #[test]
    fn a_finding_with_no_root_to_place_it_fails_its_check_once_every_check_is_read() {
        let listed = listed("rootless");
        let checks = [lint("a"), lint("b")];
        let exits = [
            exit(101, LINT),
            exit(101, ""),
            exit(101, LINT),
            exit(101, ""),
        ];
        let mut context = context();
        let failed = read_checks(
            &mut context,
            &Folder {
                path: listed.clone(),
            },
            &found(&listed),
            &checks,
            &exits,
        )
        .expect_err("no finding can be placed");
        assert_eq!(
            failed.reason,
            "2 of 2 checks could not be read: lint_rust in a, lint_rust in b"
        );
        let attempt = context.finished(RunRecord::failed(failed.reason.clone()));
        assert_eq!(
            attempt.evidence,
            [
                "lint_rust in a: no root for its paths: cargo exited with 101",
                "lint_rust in b: no root for its paths: cargo exited with 101"
            ]
        );
        let _ = fs::remove_dir_all(&listed);
    }

    #[test]
    fn exits_that_do_not_match_the_programs_the_checks_list_fail_the_task() {
        let listed = listed("unmatched");
        let failed = read_checks(
            &mut context(),
            &Folder {
                path: listed.clone(),
            },
            &found(&listed),
            &[lint("a")],
            &[exit(0, "")],
        )
        .expect_err("the root's exit is missing");
        assert_eq!(
            failed.reason,
            "the checks list 2 programs, and the exits of 1 were handed"
        );
        let _ = fs::remove_dir_all(&listed);
    }

    #[test]
    fn a_file_under_the_listed_folder_is_told_from_it_even_through_a_link_and_one_outside_whole() {
        let attempt = env::temp_dir().join(format!(
            "arbiter-read-checks-placed-{}-{}",
            std::process::id(),
            RunId::next()
        ));
        let member = attempt.join("libs").join("a");
        fs::create_dir_all(&member).expect("the folder is made");
        // The base as the disk resolves it, the listed folder as written: on a
        // system whose temporary folder sits behind a link the two differ.
        let base = fs::canonicalize(&attempt).expect("the folder resolves");
        let diagnostic = |file: &str| Diagnostic {
            file: PathBuf::from(file),
            line: Some(2),
            code: Some("clippy::eq_op".to_string()),
            message: "told".to_string(),
        };
        let found = placed(
            "lint_rust",
            vec![
                diagnostic("libs/a/src/lib.rs"),
                diagnostic("/elsewhere/x.rs"),
            ],
            &base,
            &attempt,
        )
        .expect("both folders resolve");
        let paths: Vec<&Path> = found.iter().map(|finding| finding.file.as_path()).collect();
        assert_eq!(
            paths,
            [Path::new("libs/a/src/lib.rs"), Path::new("/elsewhere/x.rs")]
        );
        assert_eq!(found[0].check, "lint_rust");
        assert_eq!(found[0].rule.as_deref(), Some("clippy::eq_op"));
        let _ = fs::remove_dir_all(&attempt);
    }

    #[test]
    fn a_check_with_no_reading_passes_on_an_exit_with_0_and_tells_all_it_printed_on_any_other() {
        let listed = listed("unread");
        let mut check = lint("a");
        check.reading = None;
        let checks = [check.clone(), check];
        let failing = SubprocessExit {
            stderr: "and warned\n".to_string(),
            ..exit(1, "printed\n")
        };
        let read = read_checks(
            &mut context(),
            &Folder {
                path: listed.clone(),
            },
            &found(&listed),
            &checks,
            &[exit(0, "all good\n"), failing],
        )
        .expect("both checks are read");
        assert_eq!(
            read.verdicts,
            [verdict(true, ""), verdict(false, "printed\nand warned\n")]
        );
        assert!(read.findings.is_empty());
        let _ = fs::remove_dir_all(&listed);
    }

    #[test]
    fn a_failed_check_read_as_cargo_prints_tells_what_cargo_rendered_then_what_it_printed_beside() {
        let listed = listed("rendered");
        let mut check = lint("a");
        check.reading = Some(CheckReading::Findings {
            reader: Reader::CargoJson,
            root: None,
        });
        let printed = r#"{"reason":"compiler-message","message":{"rendered":"error: told\n"}}"#;
        let failing = SubprocessExit {
            stderr: "error: could not compile\n".to_string(),
            ..exit(101, printed)
        };
        let read = read_checks(
            &mut context(),
            &Folder {
                path: listed.clone(),
            },
            &found(&listed),
            &[check],
            &[failing],
        )
        .expect("the check is read");
        assert_eq!(
            read.verdicts,
            [verdict(false, "error: told\nerror: could not compile\n")]
        );
        let _ = fs::remove_dir_all(&listed);
    }

    #[test]
    fn a_program_replayed_from_where_another_copy_stands_has_its_paths_read_from_this_one() {
        let listed = listed("replayed");
        fs::create_dir_all(listed.join("a")).expect("the unit is made");
        let mut check = lint("a");
        check.reading = Some(CheckReading::Findings {
            reader: Reader::GithubAnnotations,
            root: None,
        });
        let elsewhere = SubprocessExit {
            repository: PathBuf::from("/elsewhere/copy"),
            ..exit(
                0,
                "::warning title=lint/style/useConst,\
                 file=/elsewhere/copy/a/src/shell.ts,line=5::Use const.\n",
            )
        };
        let read = read_checks(
            &mut context(),
            &Folder {
                path: listed.clone(),
            },
            &found(&listed),
            &[check],
            &[elsewhere],
        )
        .expect("the check is read");
        assert_eq!(
            read.findings
                .iter()
                .map(|finding| finding.file.as_path())
                .collect::<Vec<_>>(),
            [Path::new("a/src/shell.ts")],
            "the file is in this repository, wherever the program printed it from"
        );
        let _ = fs::remove_dir_all(&listed);
    }

    #[test]
    fn a_check_read_as_github_annotations_names_each_warning_from_the_listed_folder() {
        let listed = listed("annotations");
        fs::create_dir_all(listed.join("a")).expect("the unit is made");
        let mut check = lint("a");
        check.reading = Some(CheckReading::Findings {
            reader: Reader::GithubAnnotations,
            root: None,
        });
        let printed = format!(
            "::warning title=lint/style/useConst,file={},line=5::Use const.\n",
            listed.join("a/src/shell.ts").display()
        );
        let failing = SubprocessExit {
            stderr: "Some warnings were emitted.\n".to_string(),
            ..exit(1, &printed)
        };
        let read = read_checks(
            &mut context(),
            &Folder {
                path: listed.clone(),
            },
            &found(&listed),
            &[check],
            &[failing],
        )
        .expect("the check is read");
        assert_eq!(
            read.findings,
            [Finding {
                check: "lint_rust".to_string(),
                rule: Some("lint/style/useConst".to_string()),
                file: PathBuf::from("a/src/shell.ts"),
                line: Some(5),
                reason: "Use const.".to_string(),
            }]
        );
        assert_eq!(
            read.verdicts,
            [verdict(
                false,
                &format!(
                    "{}:5: warning: lint/style/useConst: Use const.\nSome warnings were emitted.\n",
                    listed.join("a/src/shell.ts").display()
                )
            )]
        );
        let _ = fs::remove_dir_all(&listed);
    }

    #[test]
    fn generated_code_passes_only_when_the_unit_s_own_differs_nowhere_from_the_code_staged() {
        let listed = listed("generated");
        for (file, content) in [
            (
                "same/buf.gen.yaml",
                "plugins:\n  - local: gen\n    out: gen\n",
            ),
            ("same/gen/shop_pb.ts", "generated"),
            (
                "stale/buf.gen.yaml",
                "plugins:\n  - local: gen\n    out: gen\n",
            ),
            ("stale/gen/shop_pb.ts", "edited by hand"),
            ("stale/gen/old_pb.ts", "// @generated\nno longer generated"),
        ] {
            let path = listed.join(file);
            fs::create_dir_all(path.parent().expect("a file sits in a folder"))
                .expect("the folder is made");
            fs::write(path, content).expect("the file is written");
        }
        let checks = [
            generation("same", "proto"),
            generation("stale", "proto"),
            generation("broken", "proto"),
        ];
        let failing = SubprocessExit {
            stderr: "plugin not found\n".to_string(),
            ..exit(1, "")
        };
        let read = read_checks(
            &mut context(),
            &Folder {
                path: listed.clone(),
            },
            &found(&listed),
            &checks,
            &[
                staging("same/gen/shop_pb.ts", "generated"),
                staging("stale/gen/shop_pb.ts", "generated"),
                failing,
            ],
        )
        .expect("the three checks are read");
        assert_eq!(
            read.verdicts,
            [
                verdict(true, ""),
                verdict(
                    false,
                    "stale/gen/old_pb.ts is orphaned; no contract generates it\n\
                     stale/gen/shop_pb.ts drifted from what the contracts generate"
                ),
                verdict(false, "plugin not found\n"),
            ],
            "an exit with 0 only says the code was generated; a failed program tells why itself"
        );
        assert!(read.findings.is_empty());
        let _ = fs::remove_dir_all(&listed);
    }

    #[test]
    fn generated_code_of_a_language_arbiter_does_not_know_cannot_be_read() {
        let listed = listed("unknown-language");
        let failed = read_checks(
            &mut context(),
            &Folder {
                path: listed.clone(),
            },
            &found(&listed),
            &[generation("a", "cobol")],
            &[staging("gen/a.cbl", "generated")],
        )
        .expect_err("no language compares it");
        assert_eq!(
            failed.reason,
            "1 of 1 checks could not be read: stale-generated in a"
        );
        let _ = fs::remove_dir_all(&listed);
    }
}
