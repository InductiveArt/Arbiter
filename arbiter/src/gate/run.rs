use std::fs;
use std::path::Path;
use std::path::PathBuf;

use task_runner::contract::RunReport;
use task_runner::declaration::plan::InvalidPlan;
use task_runner::declaration::plan::Plan;
use task_runner::execution::run_history;
use task_runner::execution::runner::Runner;
use task_runner::value::run_store::RunStore;

use crate::domain::environments::Environments;
use crate::domain::folder::Folder;
use crate::domain::planned_checks::PlannedChecks;
use crate::domain::read_checks::ReadChecks;
use crate::domain::repairs::Repairs;
use crate::domain::unit_cone::UnitCone;
use crate::gate::environments::placed;
use crate::gate::plans;
use crate::gate::store;
use crate::logic::core::reading_cache::ReadingCache;
use crate::report::cause::Standing;
use crate::report::gate_run::GateRun;
use crate::report::of_plan;

// The folder the gate judges whole when asked about any folder inside it:
// within the repository holding the folder, up to its `.git`, the nearest
// folder holding `.arbiter/`; else the repository; else the folder itself,
// as a first gate outside any repository.
pub fn root(asked: &str) -> Result<PathBuf, String> {
    let folder = PathBuf::from(asked)
        .canonicalize()
        .map_err(|_| format!("no folder at {asked}"))?;
    let repository = folder.ancestors().find(|above| above.join(".git").exists());
    let gated = folder
        .ancestors()
        .filter(|above| repository.is_none_or(|repository| above.starts_with(repository)))
        .find(|above| above.join(".arbiter").is_dir())
        .or(repository)
        .unwrap_or(&folder)
        .to_path_buf();
    Ok(gated)
}

// One gate over a repository and the environments prepared for it: when
// fixing its repairs, then the gate's plan over what they left, and the run
// the report is written from. The runner given performs every attempt; its
// runs and cache are kept in the repository's store. A plan that cannot run,
// or a task that did not pass, leaves no run.
pub fn run(
    folder: &Path,
    environments: &Environments,
    fixing: bool,
    cold: bool,
    runner: Runner,
) -> Result<GateRun, String> {
    let store = store::opened(folder).map_err(|error| {
        format!(
            "the store in {} could not be made: {error}",
            folder.display()
        )
    })?;
    let runner = if cold { runner.cold() } else { runner };
    // A cold gate reads nothing a run before it kept, a file's reading
    // among it: the gate's own run keeps them anew.
    if cold {
        let _ = fs::remove_file(ReadingCache::place(folder));
    }
    let repaired = if fixing {
        let (record, values) = ran(&runner, plans::repairs(), folder, &store, environments)?;
        let repairs = values.get::<Repairs>().ok_or_else(|| unfinished(&record))?;
        Some((record, repairs))
    } else {
        None
    };
    let (record, values) = ran(&runner, plans::gate(), folder, &store, environments)?;
    let gated = of_plan::gate_run(&values, &record, stood_before(&record).as_ref())?;
    Ok(match repaired {
        None => gated,
        Some((record, repairs)) => {
            let mut gated = gated.repaired(repairs);
            let mut steps = of_plan::steps(&record);
            steps.append(&mut gated.steps);
            gated.steps = steps;
            gated
        }
    })
}

// What the checks of the gate before this one stood on: the newest run kept
// beside it, begun before it, that left its planned checks, their verdicts
// and its cones. None where this is the first gate the store holds.
pub fn stood_before(record: &RunReport) -> Option<Standing> {
    run_history::before(record).find_map(|earlier| {
        let planned: PlannedChecks = run_history::left(&earlier, "plan_unit_checks")?;
        let read: ReadChecks = run_history::left(&earlier, "read_checks")?;
        let cones: Vec<UnitCone> = run_history::left(&earlier, "digest_unit_cones")?;
        Some(Standing::of(
            &planned.checks,
            &read.verdicts,
            cones,
            &earlier,
        ))
    })
}

// The plan run over the folder, its prepared environments and where it
// stands on this machine, refused as a
// whole when it cannot run, and as unfinished when a task did not pass.
fn ran(
    runner: &Runner,
    plan: Result<Plan, InvalidPlan>,
    folder: &Path,
    store: &Path,
    environments: &Environments,
) -> Result<(RunReport, RunStore), String> {
    let plan = plan.map_err(|invalid| format!("the plan does not hold: {invalid:?}"))?;
    let mut seeds = RunStore::new();
    seeds
        .put(&Folder {
            path: folder.to_path_buf(),
        })
        .and_then(|()| seeds.put(environments))
        .and_then(|()| seeds.put(&placed(folder, environments)))
        .map_err(|error| format!("the seed does not encode: {error}"))?;
    let (record, values) = runner.run(&plan, seeds, store).map_err(|refusal| {
        format!(
            "the {} plan was refused: {}",
            plan.name,
            refusal.to_string().trim_end()
        )
    })?;
    if record.outcome().is_failure() {
        return Err(unfinished(&record));
    }
    Ok((record, values))
}

// Why a run left no result, and where its record is.
fn unfinished(record: &RunReport) -> String {
    format!(
        "the run did not finish: {}; its record is in {}",
        record.outcome(),
        record.dir().display()
    )
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::root;

    #[test]
    fn a_folder_inside_a_repository_is_judged_as_the_whole_repository() {
        let made = std::env::temp_dir().join(format!("arbiter-root-{}", std::process::id()));
        let _ = fs::remove_dir_all(&made);
        fs::create_dir_all(made.join("system/dataset/src")).expect("the folder is writable");
        let top = made.canonicalize().expect("the folder exists");
        let deep = top.join("system/dataset/src");
        let at = |path: &Path| root(&path.to_string_lossy()).expect("the folder exists");

        assert_eq!(at(&deep), deep, "outside any repository, the folder itself");
        fs::create_dir_all(top.join(".git")).expect("the folder is writable");
        assert_eq!(at(&deep), top, "inside a repository, the repository");
        fs::create_dir_all(top.join("system/.arbiter")).expect("the folder is writable");
        assert_eq!(
            at(&deep),
            top.join("system"),
            "the nearest gated folder within the repository"
        );
        let _ = fs::remove_dir_all(&top);
    }
}
