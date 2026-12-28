use task_runner::context::task_context::TaskContext;
use task_runner::record::task_failure::TaskFailure;

use crate::domain::check_outcome::CheckOutcome;
use crate::domain::ecosystem::Ecosystem;
use crate::domain::folder::Folder;
use crate::domain::repairs::Repairs;
use crate::domain::tool_run::ToolRun;
use crate::domain::unit::shown;
use crate::domain::unit::Unit;
use crate::logic::core::generated::written;
use crate::tasks::repair_units::changed;
use crate::tasks::repair_units::listed;
use crate::tasks::repair_units::unrepaired;
use program_runner::file::File;
use program_runner::place::Place;

// Each tool that can repair what it finds, run in every unit of its ecosystem
// one at a time: unit by unit, each unit's ecosystems in the order given and
// their tools in the order the record writes them. A unit whose marker only
// lists members is repaired through its members. A repair that does not exit
// with 0, or cannot start, is one outcome that did not pass; each repair's
// configs and all it printed are kept in a folder of its own. The unit is
// listed before its first repair and after each, and a note names every file
// a repair changed, whether it succeeded or not.
pub fn fix_tools(
    context: &mut TaskContext,
    folder: &Folder,
    place: &Place,
    units: &[&Unit],
    ecosystems: &[Ecosystem],
) -> Result<Repairs, TaskFailure> {
    let mut notes = Vec::new();
    let mut failed = Vec::new();
    let mut ran: u32 = 0;
    for unit in units {
        let at = folder.path.join(&unit.path);
        let mut before: Option<Vec<File>> = None;
        for ecosystem in ecosystems {
            let held = unit
                .markers
                .iter()
                .any(|marker| marker.ecosystem == ecosystem.name && !marker.members_only);
            if !held {
                continue;
            }
            for tool in &ecosystem.tools {
                let Some(words) = &tool.fix else {
                    continue;
                };
                let Some(run) = ToolRun::of(words, ecosystem) else {
                    return Err(TaskFailure::from(format!(
                        "the repair of the tool {} names no program",
                        tool.name
                    )));
                };
                context.checkpoint()?;
                ran += 1;
                let name = format!("{} in {}", tool.name, shown(&unit.path));
                context.note(format!("repairing: {name}"));
                let kept = context.dir().join("repairs").join(ran.to_string());
                let was = match before.take() {
                    Some(files) => files,
                    None => listed(context, &at)?,
                };
                // Read from the unit as it stands: an earlier repair may
                // have generated a file no listing before it held.
                let generated = || {
                    let written = written(&at, was.iter().map(|file| file.path.as_path()));
                    written.iter().map(|file| unit.path.join(file)).collect()
                };
                let subprocess = run
                    .subprocess(name.clone(), &unit.path, None)
                    .naming(&generated);
                let told = unrepaired(context, place, &subprocess, &kept);
                let is = listed(context, &at)?;
                notes.extend(changed(&tool.name, &unit.path, &was, &is));
                before = Some(is);
                if let Some((output, seconds)) = told {
                    failed.push(CheckOutcome {
                        check: tool.name.clone(),
                        unit: unit.path.clone(),
                        language: ecosystem.name.clone(),
                        passed: false,
                        seconds,
                        output,
                        warm: false,
                        set_up: false,
                    });
                }
            }
        }
    }
    context.measure("repairs", f64::from(ran));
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
    use crate::domain::ecosystem::Ecosystem;
    use crate::domain::ecosystem::Tool;
    use crate::domain::folder::Folder;
    use crate::domain::marker::Marker;
    use crate::domain::unit::Unit;
    use program_runner::config::Config;
    use program_runner::place::Place;

    // Where the listed folder stands on this machine.
    fn place(root: &Path) -> Place {
        Place {
            repository: root.to_path_buf(),
            ..Place::default()
        }
    }

    // A tool whose repair is the script given.
    fn tool(name: &str, script: &str) -> Tool {
        Tool {
            name: name.to_string(),
            run: vec!["true".to_string()],
            fix: Some(vec!["sh".to_string(), "-c".to_string(), script.to_string()]),
            ..Tool::default()
        }
    }

    #[test]
    fn each_file_a_repair_changed_is_named_after_it_even_when_the_repair_failed() {
        let root = env::temp_dir().join(format!(
            "arbiter-fix-tools-{}-{}",
            std::process::id(),
            RunId::next()
        ));
        let unit = root.join("app");
        fs::create_dir_all(unit.join("src")).expect("the unit is made");
        for (file, content) in [("src/a.py", "a"), ("src/b.py", "b"), ("src/old.py", "old")] {
            fs::write(unit.join(file), content).expect("a file is written");
        }
        let ecosystem = Ecosystem {
            name: "python".to_string(),
            marker: "pyproject.toml".to_string(),
            tools: vec![
                tool("format_python", "printf A > src/a.py"),
                tool("lint_python", "true"),
                tool(
                    "check_python",
                    "printf new > src/new.py; rm src/old.py; exit 1",
                ),
            ],
            ..Ecosystem::default()
        };
        let app = Unit {
            path: PathBuf::from("app"),
            markers: vec![Marker {
                path: PathBuf::from("app/pyproject.toml"),
                ecosystem: "python".to_string(),
                ..Marker::default()
            }],
            ..Unit::default()
        };
        let mut context = TaskContext::new(
            TaskAttemptId::new(RunId::next(), "repair_units", 1),
            StopToken::new(),
            root.join("attempt"),
        );
        let repairs = fix_tools(
            &mut context,
            &Folder { path: root.clone() },
            &place(&root),
            &[&app],
            &[ecosystem],
        )
        .expect("the repairs are run");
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
        let root = env::temp_dir().join(format!(
            "arbiter-fix-named-{}-{}",
            std::process::id(),
            RunId::next()
        ));
        let unit = root.join("app");
        fs::create_dir_all(unit.join("src")).expect("the unit is made");
        let root = fs::canonicalize(&root).expect("the folder resolves");
        for (file, content) in [
            ("app/src/a.py", "import os\n"),
            (
                "app/src/made.py",
                "# Generated by a generator. DO NOT EDIT.\n",
            ),
        ] {
            fs::write(root.join(file), content).expect("a file is written");
        }
        let ecosystem = Ecosystem {
            name: "python".to_string(),
            marker: "pyproject.toml".to_string(),
            tools: vec![Tool {
                name: "format_python".to_string(),
                run: vec!["true".to_string()],
                fix: Some(
                    ["cp", "{pack}/ruff.toml", "handed"]
                        .map(str::to_string)
                        .to_vec(),
                ),
                ..Tool::default()
            }],
            configs: vec![Config {
                name: "ruff.toml".to_string(),
                content: "exclude = [\n  \"{generated}\",\n]\n".to_string(),
            }],
            ..Ecosystem::default()
        };
        // The unit as listed before any repair, when it held no generated file.
        let app = Unit {
            path: PathBuf::from("app"),
            markers: vec![Marker {
                path: PathBuf::from("app/pyproject.toml"),
                ecosystem: "python".to_string(),
                ..Marker::default()
            }],
            ..Unit::default()
        };
        let mut context = TaskContext::new(
            TaskAttemptId::new(RunId::next(), "repair_units", 1),
            StopToken::new(),
            root.join("attempt"),
        );

        let repairs = fix_tools(
            &mut context,
            &Folder { path: root.clone() },
            &place(&root),
            &[&app],
            &[ecosystem],
        )
        .expect("the repairs are run");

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
