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
use crate::domain::scope::Scope;
use crate::domain::unit_cone::UnitCone;
use crate::gate::environments::placed;
use crate::gate::plans;
use crate::gate::store;
use crate::logic::core::reading_cache::ReadingCache;
use crate::report::cause::Standing;
use crate::report::gate_run::GateRun;
use crate::report::of_plan;
use crate::report::of_plan::REPAIRING;

// The folder the gate judges when asked about a path, and the path from
// it: within the repository holding the path, up to its `.git`, the nearest
// folder holding `.arbiter/`, else the repository. Outside any repository
// nothing bounds the way up, and a folder above may hold an `.arbiter/`
// that gates nothing, arbiter's own home among them: the folder asked about
// is the whole, or the folder of a file.
pub fn root(asked: &str) -> Result<(PathBuf, PathBuf), String> {
    let at = PathBuf::from(asked)
        .canonicalize()
        .map_err(|_| format!("nothing at {asked}"))?;
    let repository = at.ancestors().find(|above| above.join(".git").exists());
    let gated = match repository {
        Some(repository) => at
            .ancestors()
            .take_while(|above| above.starts_with(repository))
            .find(|above| above.join(".arbiter").is_dir())
            .unwrap_or(repository),
        None => at.ancestors().find(|above| above.is_dir()).unwrap_or(&at),
    };
    let path = at.strip_prefix(gated).unwrap_or(Path::new(""));
    Ok((gated.to_path_buf(), path.to_path_buf()))
}

// One gate over a repository and the environments prepared for it, asked
// for what the scope says of it, whose store is told here: when fixing, the
// checks a repair answers and the repair of each that did not pass, then the
// gate's plan over what they left, and the run the report is written from.
// The runner given performs every attempt; its runs and cache are kept in the
// repository's store, which a cold gate reads nothing from, a result kept for
// a check it is not asked for among it. A plan that cannot run, or a task
// that did not pass, leaves no run.
pub fn run(
    folder: &Path,
    asked: Scope,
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
    let scope = Scope {
        store: (!cold).then(|| store.clone()),
        ..asked
    };
    let runner = if cold { runner.cold() } else { runner };
    // A cold gate reads nothing a run before it kept, a file's reading
    // among it: the gate's own run keeps them anew.
    if cold {
        let _ = fs::remove_file(ReadingCache::place(folder));
    }
    let repaired = if fixing {
        let repairs = plans::repairs();
        let repairable = Scope {
            only_repairable: true,
            ..scope.clone()
        };
        Some(ran(
            &runner,
            repairs,
            folder,
            &repairable,
            &store,
            environments,
        )?)
    } else {
        None
    };
    let (record, values) = ran(&runner, plans::gate(), folder, &scope, &store, environments)?;
    let stood = stood_before(&record);
    let gated = of_plan::gate_run(&values, &record, stood.as_ref())?;
    let Some((record, values)) = repaired else {
        return Ok(gated);
    };
    let repairs = values.get::<Repairs>().ok_or_else(|| unfinished(&record))?;
    let before = of_plan::before_gate(&values, &record, stood.as_ref())?;
    Ok(gated.repaired(before, repairs))
}

// What the checks of the gate before this one stood on: the newest run kept
// beside it, begun before it, that left its planned checks, their verdicts
// and its cones. The checks a fixing run made before repairing are part of
// the gate after them, never one of their own. None where this is the first
// gate the store holds.
pub fn stood_before(record: &RunReport) -> Option<Standing> {
    let mut gates = run_history::before(record).filter(|run| run.invocation(REPAIRING).is_none());
    gates.find_map(|earlier| {
        let planned: PlannedChecks = run_history::left(&earlier, "plan_unit_checks")?;
        let read: ReadChecks = run_history::left(&earlier, "read_checks")?;
        let cones: Vec<UnitCone> = run_history::left(&earlier, "digest_unit_cones")?;
        let standing = Standing::of(&planned.checks, &read.verdicts, cones, &earlier);
        Some(standing.leaving(&planned.unasked))
    })
}

// The plan run over the folder, what the gate is asked to judge of it, its
// prepared environments and where it stands on this machine, refused as a
// whole when it cannot run, and as unfinished when a task did not pass.
fn ran(
    runner: &Runner,
    plan: Result<Plan, InvalidPlan>,
    folder: &Path,
    scope: &Scope,
    store: &Path,
    environments: &Environments,
) -> Result<(RunReport, RunStore), String> {
    let plan = plan.map_err(|invalid| format!("the plan does not hold: {invalid:?}"))?;
    let mut seeds = RunStore::new();
    seeds
        .put(&Folder {
            path: folder.to_path_buf(),
        })
        .and_then(|()| seeds.put(scope))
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
    fn a_path_is_asked_about_within_the_nearest_gated_folder_of_its_repository_and_never_above_it()
    {
        let made = std::env::temp_dir().join(format!("arbiter-root-{}", std::process::id()));
        let _ = fs::remove_dir_all(&made);
        fs::create_dir_all(made.join("system/dataset/src")).expect("the folder is writable");
        fs::write(made.join("system/dataset/src/lib.x"), "").expect("the file is writable");
        fs::create_dir_all(made.join(".arbiter")).expect("the folder is writable");
        let top = made.canonicalize().expect("the folder exists");
        let deep = top.join("system/dataset/src");
        let at = |path: &Path| {
            let (gated, asked) = root(&path.to_string_lossy()).expect("the path exists");
            (gated, asked.to_string_lossy().to_string())
        };

        assert_eq!(
            at(&deep),
            (deep.clone(), String::new()),
            "outside any repository the folder itself, whatever a folder above holds"
        );
        assert_eq!(
            at(&deep.join("lib.x")),
            (deep.clone(), "lib.x".to_string()),
            "and the folder of a file"
        );
        fs::create_dir_all(top.join(".git")).expect("the folder is writable");
        assert_eq!(
            at(&deep),
            (top.clone(), "system/dataset/src".to_string()),
            "inside a repository, the repository"
        );
        assert_eq!(at(&top), (top.clone(), String::new()), "the whole of it");
        fs::create_dir_all(top.join("system/.arbiter")).expect("the folder is writable");
        assert_eq!(
            at(&deep.join("lib.x")),
            (top.join("system"), "dataset/src/lib.x".to_string()),
            "the nearest gated folder within the repository"
        );
        let _ = fs::remove_dir_all(&top);
    }
}
