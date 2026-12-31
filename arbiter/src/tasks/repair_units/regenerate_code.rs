use std::fs;
use std::path::Path;

use task_runner::context::task_context::TaskContext;
use task_runner::record::task_failure::TaskFailure;

use crate::domain::check_outcome::CheckOutcome;
use crate::domain::folder::Folder;
use crate::domain::found_units::FoundUnits;
use crate::domain::repairs::Repairs;
use crate::domain::unit_check::UnitCheck;
use crate::tasks::repair_units::changed;
use crate::tasks::repair_units::listed;
use crate::tasks::repair_units::unrepaired;
use program_runner::place::Place;
use program_runner::subprocess::Subprocess;
use program_runner::subprocess::SubprocessExit;

// Each unit's generated code written again where it differs from the code
// staged for it, by the program its language names, then every file nothing
// generates any more deleted. Code that differs nowhere is left alone, so a
// fixing run over unchanged contracts starts nothing. Each check comes with
// its repair and how its staging ended; a staging or a repair that did not succeed is
// one outcome that did not pass, and what the repair left is the gate's to
// compare. A language arbiter does not read fails the repair, as it fails
// the gate's reading. A note names every file a regeneration changed,
// wherever in the listed folder its generators write.
pub fn regenerate_code(
    context: &mut TaskContext,
    folder: &Folder,
    place: &Place,
    found: &FoundUnits,
    staged: &[(&UnitCheck, &Subprocess, &SubprocessExit)],
) -> Result<Repairs, TaskFailure> {
    let mut notes = Vec::new();
    let mut failed = Vec::new();
    let mut regenerated: u32 = 0;
    for (check, repair, exit) in staged {
        context.checkpoint()?;
        let told = if exit.exited_with_zero() {
            let Some(language) = crate::logic::packs::language(&check.language) else {
                return Err(TaskFailure::from(format!(
                    "no language named {} compares its generated code",
                    check.language
                )));
            };
            let home = &folder.path;
            let drift = language.drift(
                &exit.staged,
                &found.listed(),
                home,
                &home.join(&check.subprocess.folder),
            );
            if drift.problems.is_empty() {
                continue;
            }
            regenerated += 1;
            context.note(format!("regenerating: {}", repair.name));
            let kept = context
                .dir()
                .join("regenerations")
                .join(regenerated.to_string());
            let was = listed(context, home)?;
            let told = unrepaired(context, place, repair, &kept);
            if told.is_none() {
                for orphan in &drift.orphans {
                    let _ = fs::remove_file(home.join(orphan));
                }
            }
            let is = listed(context, home)?;
            notes.extend(changed(&check.check, Path::new(""), &was, &is));
            told
        } else {
            Some((exit.printed(), 0.0))
        };
        if let Some((output, seconds)) = told {
            failed.push(CheckOutcome {
                check: check.check.clone(),
                unit: check.unit.clone(),
                language: check.language.clone(),
                passed: false,
                seconds,
                output,
                warm: false,
                set_up: false,
            });
        }
    }
    context.measure("regenerated", f64::from(regenerated));
    Ok(Repairs { notes, failed })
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
    use task_runner::record::task_failure::TaskFailure;

    use super::regenerate_code;
    use crate::domain::folder::Folder;
    use crate::domain::found_units::FoundUnits;
    use crate::domain::repairs::Repairs;
    use crate::domain::unit_check::CheckReading;
    use crate::domain::unit_check::UnitCheck;
    use crate::logic::core::units::find;
    use crate::logic::packs::languages;
    use program_runner::digest::Digest;
    use program_runner::place::Place;
    use program_runner::subprocess::Subprocess;
    use program_runner::subprocess::SubprocessExit;

    // A place of its own per test: a listed folder whose unit `work` holds
    // the files given and generates into `gen`, beside the attempt's own
    // folder.
    fn ground(name: &str, held: &[(&str, &str)]) -> PathBuf {
        let root = env::temp_dir().join(format!(
            "arbiter-regenerate-{name}-{}-{}",
            std::process::id(),
            RunId::next()
        ));
        fs::create_dir_all(root.join("attempt")).expect("the folder is made");
        let generation = ("buf.gen.yaml", "plugins:\n  - local: gen\n    out: gen\n");
        for (path, content) in held.iter().chain([&generation]) {
            let file = root.join("listed/work").join(path);
            fs::create_dir_all(file.parent().expect("a file sits in a folder"))
                .expect("the folder is made");
            fs::write(file, content).expect("the file is written");
        }
        root
    }

    fn listed(root: &Path) -> Folder {
        Folder {
            path: root.join("listed"),
        }
    }

    // Where the listed folder stands on this machine.
    fn place(root: &Path) -> Place {
        Place {
            repository: root.join("listed"),
            ..Place::default()
        }
    }

    // The units of the listed folder as the repairs find them.
    fn found(root: &Path) -> FoundUnits {
        find(&root.join("listed"), &languages()).expect("the folder is listed")
    }

    fn context(root: &Path) -> TaskContext {
        TaskContext::new(
            TaskAttemptId::new(RunId::next(), "repair_units", 1),
            StopToken::new(),
            root.join("attempt"),
        )
    }

    fn program(script: &str) -> Subprocess {
        Subprocess {
            name: "stale-generated in work".to_string(),
            program: "sh".to_string(),
            arguments: vec!["-c".to_string(), script.to_string()],
            folder: PathBuf::from("work"),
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

    // The check of the generated code of the unit under `work`, repaired in
    // place by the script given; its staging is never started here, only its
    // exit read.
    fn generated(repair: &str) -> UnitCheck {
        UnitCheck {
            check: "stale-generated".to_string(),
            language: "proto".to_string(),
            unit: PathBuf::from("work"),
            subprocess: program("exit 9"),
            cone: None,
            reading: Some(CheckReading::GeneratedCode),
            repair: Some(program(repair)),
        }
    }

    // The regeneration of what each check holds, its staging having ended as
    // told beside it.
    fn regenerated(
        context: &mut TaskContext,
        root: &Path,
        checks: &[(UnitCheck, SubprocessExit)],
    ) -> Result<Repairs, TaskFailure> {
        let staged: Vec<_> = checks
            .iter()
            .filter_map(|(check, exit)| Some((check, check.repair.as_ref()?, exit)))
            .collect();
        regenerate_code(context, &listed(root), &place(root), &found(root), &staged)
    }

    // How a staging ended, telling the one file it left with the content given.
    fn staged(code: i32, content: &str) -> SubprocessExit {
        SubprocessExit {
            repository: PathBuf::new(),
            stopped_after: None,
            code: Some(code),
            signal: None,
            stdout: String::new(),
            stderr: "the generator told why\n".to_string(),
            staged: vec![Digest::file(
                Path::new("work/gen/shop_pb.ts"),
                content.as_bytes(),
            )],
        }
    }

    fn read(root: &Path, file: &str) -> Option<String> {
        fs::read_to_string(root.join("listed/work").join(file)).ok()
    }

    #[test]
    fn code_differing_from_the_code_staged_is_written_again_in_place_and_its_orphans_deleted() {
        let root = ground(
            "drifted",
            &[
                ("gen/shop_pb.ts", "old"),
                (
                    "gen/gone_pb.ts",
                    "// @generated\nno contract generates this",
                ),
                ("src/own.ts", "handwritten"),
            ],
        );
        let mut context = context(&root);
        let repairs = regenerated(
            &mut context,
            &root,
            &[(generated("printf new > gen/shop_pb.ts"), staged(0, "new"))],
        )
        .expect("the repair is run");
        assert!(repairs.failed.is_empty(), "the repair succeeded");
        assert_eq!(
            repairs.notes,
            ["stale-generated changed work/gen/gone_pb.ts (removed), work/gen/shop_pb.ts"]
        );
        assert_eq!(read(&root, "gen/shop_pb.ts").as_deref(), Some("new"));
        assert_eq!(read(&root, "gen/gone_pb.ts"), None, "an orphan is deleted");
        assert_eq!(read(&root, "src/own.ts").as_deref(), Some("handwritten"));
        let attempt = context.finished(RunRecord::passed());
        assert_eq!(attempt.measures.get("regenerated"), Some(&1.0));
        assert_eq!(
            attempt.evidence.first().map(String::as_str),
            Some("regenerating: stale-generated in work")
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn code_differing_nowhere_from_the_code_staged_starts_no_repair() {
        let root = ground("clean", &[("gen/shop_pb.ts", "same")]);
        let mut context = context(&root);
        let repairs = regenerated(
            &mut context,
            &root,
            &[(generated("touch repaired"), staged(0, "same"))],
        )
        .expect("nothing is to repair");
        assert_eq!(repairs.notes, Vec::<String>::new());
        assert!(repairs.failed.is_empty());
        assert_eq!(read(&root, "repaired"), None, "no program was started");
        let attempt = context.finished(RunRecord::passed());
        assert_eq!(attempt.measures.get("regenerated"), Some(&0.0));
        assert!(attempt.resources().processes.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_staging_or_a_repair_that_did_not_succeed_is_one_outcome_that_did_not_pass() {
        let root = ground(
            "failed",
            &[
                ("gen/shop_pb.ts", "old"),
                (
                    "gen/gone_pb.ts",
                    "// @generated\nno contract generates this",
                ),
            ],
        );
        let repairs = regenerated(
            &mut context(&root),
            &root,
            &[
                (generated("touch repaired"), staged(1, "new")),
                (generated("echo no plugin; exit 2"), staged(0, "new")),
            ],
        )
        .expect("both are read");
        assert_eq!(repairs.notes, Vec::<String>::new(), "nothing was changed");
        assert_eq!(
            repairs
                .failed
                .iter()
                .map(|outcome| (
                    outcome.check.as_str(),
                    outcome.unit.to_str().expect("a path in UTF-8"),
                    outcome.language.as_str(),
                    outcome.passed,
                    outcome.output.as_str()
                ))
                .collect::<Vec<_>>(),
            [
                (
                    "stale-generated",
                    "work",
                    "proto",
                    false,
                    "the generator told why\n"
                ),
                ("stale-generated", "work", "proto", false, "no plugin\n"),
            ]
        );
        assert_eq!(
            read(&root, "repaired"),
            None,
            "nothing is repaired from a staging that failed"
        );
        assert!(
            read(&root, "gen/gone_pb.ts").is_some(),
            "nothing is deleted after a repair that failed"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn generated_code_of_a_language_arbiter_does_not_read_fails_the_repair() {
        let root = ground("unknown-language", &[("gen/shop_pb.ts", "old")]);
        let unknown = UnitCheck {
            language: "cobol".to_string(),
            ..generated("touch repaired")
        };
        let failed = regenerated(&mut context(&root), &root, &[(unknown, staged(0, "new"))])
            .expect_err("no language compares it");
        assert_eq!(
            failed.reason,
            "no language named cobol compares its generated code"
        );
        assert_eq!(read(&root, "repaired"), None, "no program was started");
        let _ = fs::remove_dir_all(&root);
    }
}
