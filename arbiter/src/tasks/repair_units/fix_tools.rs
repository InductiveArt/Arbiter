use task_runner::context::task_context::TaskContext;
use task_runner::record::task_failure::TaskFailure;

use crate::domain::check_outcome::CheckOutcome;
use crate::domain::folder::Folder;
use crate::domain::repairs::Repairs;
use crate::domain::unit_check::UnitCheck;
use crate::logic::core::generated::written;
use crate::tasks::repair_units::changed;
use crate::tasks::repair_units::listed;
use crate::tasks::repair_units::unrepaired;
use program_runner::place::Place;
use program_runner::subprocess::Subprocess;

// Each repair given run in its check's unit, one at a time in the order
// given. A repair that does not exit with 0, or cannot start, is one outcome
// that did not pass; each repair's configs and all it printed are kept in a
// folder of its own. The unit is listed before the repair and after it, and
// a note names every file the repair changed, whether it succeeded or not.
pub fn fix_tools(
    context: &mut TaskContext,
    folder: &Folder,
    place: &Place,
    repairs: &[(&UnitCheck, &Subprocess)],
) -> Result<Repairs, TaskFailure> {
    let mut notes = Vec::new();
    let mut failed = Vec::new();
    for (at, (check, repair)) in repairs.iter().enumerate() {
        context.checkpoint()?;
        context.note(format!("repairing: {}", repair.name));
        let kept = context.dir().join("repairs").join((at + 1).to_string());
        let unit = folder.path.join(&check.unit);
        let was = listed(context, &unit)?;
        // Read from the unit as it stands: an earlier repair may have
        // generated a file no listing before it held.
        let generated = || {
            let written = written(&unit, was.iter().map(|file| file.path.as_path()));
            written.iter().map(|file| check.unit.join(file)).collect()
        };
        let repair = (*repair).clone().naming(&generated);
        let told = unrepaired(context, place, &repair, &kept);
        let is = listed(context, &unit)?;
        notes.extend(changed(&check.check, &check.unit, &was, &is));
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
    context.measure("repairs", repairs.len() as f64);
    Ok(Repairs { notes, failed })
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::fs;
    use std::path::Path;
    use std::path::PathBuf;

    use task_runner::context::stop_token::StopToken;
    use task_runner::context::task_context::TaskContext;
    use task_runner::contract::RunId;
    use task_runner::contract::TaskAttemptId;

    use super::fix_tools;
    use crate::domain::folder::Folder;
    use crate::domain::repairs::Repairs;
    use crate::domain::tool_run::ToolRun;
    use crate::domain::unit_check::UnitCheck;
    use program_runner::config::Config;
    use program_runner::place::Place;

    // A folder of its own per test, its unit `app` holding the files given.
    fn ground(name: &str, held: &[(&str, &str)]) -> PathBuf {
        let root = env::temp_dir().join(format!(
            "arbiter-fix-{name}-{}-{}",
            std::process::id(),
            RunId::next()
        ));
        for (path, content) in held {
            let file = root.join("app").join(path);
            fs::create_dir_all(file.parent().expect("a file sits in a folder"))
                .expect("the unit is made");
            fs::write(file, content).expect("a file is written");
        }
        fs::canonicalize(&root).expect("the folder resolves")
    }

    // The check of the unit `app` whose repair is the program given.
    fn check(name: &str, program: &str, arguments: &[&str], configs: Vec<Config>) -> UnitCheck {
        let run = ToolRun {
            program: program.to_string(),
            arguments: arguments.iter().map(|word| word.to_string()).collect(),
            configs,
        };
        let unit = Path::new("app");
        let program = run.subprocess(format!("{name} in app"), unit, None);
        UnitCheck {
            check: name.to_string(),
            language: "python".to_string(),
            unit: unit.to_path_buf(),
            subprocess: program.clone(),
            cone: None,
            reading: None,
            repair: Some(program),
        }
    }

    fn repaired(root: &Path, checks: &[UnitCheck]) -> Repairs {
        let mut context = TaskContext::new(
            TaskAttemptId::new(RunId::next(), "repair_units", 1),
            StopToken::new(),
            root.join("attempt"),
        );
        let repairs: Vec<_> = checks
            .iter()
            .filter_map(|check| Some((check, check.repair.as_ref()?)))
            .collect();
        let folder = Folder {
            path: root.to_path_buf(),
        };
        let place = Place {
            repository: root.to_path_buf(),
            ..Place::default()
        };
        fix_tools(&mut context, &folder, &place, &repairs).expect("the repairs are run")
    }

    #[test]
    fn each_file_a_repair_changed_is_named_after_it_even_when_the_repair_failed() {
        let root = ground(
            "tools",
            &[("src/a.py", "a"), ("src/b.py", "b"), ("src/old.py", "old")],
        );
        let shell = |name: &str, script: &str| check(name, "sh", &["-c", script], Vec::new());
        let repairs = repaired(
            &root,
            &[
                shell("format_python", "printf A > src/a.py"),
                shell("lint_python", "true"),
                shell(
                    "check_python",
                    "printf new > src/new.py; rm src/old.py; exit 1",
                ),
            ],
        );
        assert_eq!(
            repairs.notes,
            [
                "format_python changed app/src/a.py",
                "check_python changed app/src/new.py (new), app/src/old.py (removed)",
            ]
        );
        assert_eq!(repairs.failed.len(), 1, "the repair exiting with 1 is told");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_repair_is_handed_the_files_generators_wrote_in_the_unit_as_it_stands() {
        let root = ground(
            "named",
            &[
                ("src/a.py", "import os\n"),
                ("src/made.py", "# Generated by a generator. DO NOT EDIT.\n"),
            ],
        );
        let config = Config {
            name: "ruff.toml".to_string(),
            content: "exclude = [\n  \"{generated}\",\n]\n".to_string(),
        };
        let arguments = ["{pack}/ruff.toml", "handed"];
        let repairs = repaired(
            &root,
            &[check("format_python", "cp", &arguments, vec![config])],
        );

        assert_eq!(repairs.failed, []);
        assert_eq!(
            fs::read_to_string(root.join("app/handed")).expect("the repair was handed the config"),
            format!(
                "exclude = [\n  \"{}/app/src/made.py\",\n]\n",
                root.display()
            )
        );
        let _ = fs::remove_dir_all(&root);
    }
}
