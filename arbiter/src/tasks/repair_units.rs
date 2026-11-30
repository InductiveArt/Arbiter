mod fix_tools;
mod mend_files;
mod regenerate_code;

use std::path::Path;
use std::time::Instant;

use task_runner::context::task_context::TaskContext;
use task_runner::declaration::pull::In;
use task_runner::declaration::task::Task;
use task_runner::record::task_failure::TaskFailure;

use crate::domain::ecosystem::Ecosystem;
use crate::domain::folder::Folder;
use crate::domain::found_units::FoundUnits;
use crate::domain::repairs::Repairs;
use crate::domain::subprocess::Subprocess;
use crate::domain::subprocess::SubprocessExit;
use crate::domain::unit::Unit;
use crate::logic::core::repository::is_test;
use crate::tasks::list_regenerations::regenerations;
use crate::tasks::repair_units::fix_tools::fix_tools;
use crate::tasks::repair_units::mend_files::mend_files;
use crate::tasks::repair_units::regenerate_code::regenerate_code;
use crate::tasks::run_subprocess::run_subprocess_in;

// What repairing reads: the listed folder, the units found in it, the
// ecosystems with their tools, and how each program staging a unit's
// generated code ended.
type RepairReads = (
    In<Folder>,
    In<FoundUnits>,
    In<Vec<Ecosystem>>,
    In<Vec<SubprocessExit>>,
);

pub fn repair_units_task() -> Task {
    Task::new(
        "repair_units",
        |context: &mut TaskContext, (folder, found, ecosystems, staged): RepairReads| {
            repair_units(context, &folder, &found, &ecosystems, &staged)
        },
    )
    .line(
        "every repair arbiter can make, one after another since each rewrites the folder the \
         next reads: the languages mend their own findings, the generated code differing from \
         the code staged for it is written again from its contracts, then each tool that can \
         repair what it finds does, unit by unit; a fixture is never repaired, and a repair \
         that does not succeed is told",
    )
}

// What a repair told when it did not succeed, and the seconds it took: all
// it printed when it did not exit with 0, or why it could not be run. Its
// configs and all it printed are kept in the folder given.
fn unrepaired(
    context: &mut TaskContext,
    repair: &Subprocess,
    kept: &Path,
) -> Option<(String, f64)> {
    let started = Instant::now();
    let told = match run_subprocess_in(context, repair, kept) {
        Ok(exit) if exit.exited_with_zero() => None,
        Ok(exit) => Some(exit.printed()),
        Err(failure) => Some(failure.reason),
    };
    told.map(|output| (output, started.elapsed().as_secs_f64()))
}

// The units a repair may rewrite: every unit but a fixture, which is data for
// some test.
fn repaired(found: &FoundUnits) -> Vec<&Unit> {
    found
        .units
        .iter()
        .filter(|unit| !is_test(&unit.path))
        .collect()
}

fn repair_units(
    context: &mut TaskContext,
    folder: &Folder,
    found: &FoundUnits,
    ecosystems: &[Ecosystem],
    staged: &[SubprocessExit],
) -> Result<Repairs, TaskFailure> {
    let notes = context.substep("mend_files", |substep| mend_files(substep, folder, found))?;
    let regenerations = regenerations(folder, &found.units);
    let mut failed = context.substep("regenerate_code", |substep| {
        regenerate_code(substep, &regenerations, staged)
    })?;
    let units = repaired(found);
    failed.extend(context.substep("fix_tools", |substep| {
        fix_tools(substep, folder, &units, ecosystems)
    })?);
    context.measure("failed", failed.len() as f64);
    Ok(Repairs { notes, failed })
}
