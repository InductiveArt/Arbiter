mod fix_tools;
mod mend_files;
mod regenerate_code;

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;
use std::time::Instant;

use task_runner::context::task_context::TaskContext;
use task_runner::declaration::pull::At;
use task_runner::declaration::pull::In;
use task_runner::declaration::task::Task;
use task_runner::record::task_failure::TaskFailure;

use crate::domain::ecosystem::Ecosystem;
use crate::domain::environments::Environments;
use crate::domain::folder::Folder;
use crate::domain::found_units::FoundUnits;
use crate::domain::repairs::Repairs;
use crate::domain::unit::Unit;
use crate::logic::core::listing::list;
use crate::logic::core::repository::is_test;
use crate::logic::packs::outputs;
use crate::logic::packs::settings_folders;
use crate::tasks::list_regenerations::regenerations;
use crate::tasks::repair_units::fix_tools::fix_tools;
use crate::tasks::repair_units::mend_files::mend_files;
use crate::tasks::repair_units::regenerate_code::regenerate_code;
use program_runner::file::File;
use program_runner::place::Place;
use program_runner::run_subprocess::run_subprocess_in;
use program_runner::subprocess::Subprocess;
use program_runner::subprocess::SubprocessExit;

// What repairing reads: the listed folder, where the repository stands on
// this machine, the units found in it, the ecosystems with their tools, the
// environments prepared, and how each program staging a unit's generated
// code ended.
type RepairReads = (
    In<Folder>,
    At<Place>,
    In<FoundUnits>,
    In<Vec<Ecosystem>>,
    In<Environments>,
    In<Vec<SubprocessExit>>,
);

pub fn repair_units_task() -> Task {
    Task::new(
        "repair_units",
        |context: &mut TaskContext,
         (folder, place, found, ecosystems, environments, staged): RepairReads| {
            repair_units(
                context,
                &folder,
                &place,
                &found,
                &ecosystems,
                &environments,
                &staged,
            )
        },
    )
    .line(
        "every repair arbiter can make, one after another since each rewrites the folder the \
         next reads: the languages mend their own findings, the generated code differing from \
         the code staged for it is written again from its contracts, then each tool that can \
         repair what it finds does, unit by unit; a fixture is never repaired, and a repair \
         that does not succeed is told, as is each file a program changed",
    )
}

// What a repair told when it did not succeed, and the seconds it took: all
// it printed when it did not exit with 0, or why it could not be run. Its
// configs and all it printed are kept in the folder given.
fn unrepaired(
    context: &mut TaskContext,
    place: &Place,
    repair: &Subprocess,
    kept: &Path,
) -> Option<(String, f64)> {
    let started = Instant::now();
    let told = match run_subprocess_in(context, repair, place, kept) {
        Ok(exit) if exit.exited_with_zero() => None,
        Ok(exit) => Some(exit.printed()),
        Err(failure) => Some(failure.reason),
    };
    told.map(|output| (output, started.elapsed().as_secs_f64()))
}

// The files of the folder a repair runs in, as a listing reads them, so what
// the repair changed is told by digest.
fn listed(context: &mut TaskContext, folder: &Path) -> Result<Vec<File>, TaskFailure> {
    let listing = list(
        folder,
        &outputs(),
        &settings_folders(),
        &BTreeSet::new(),
        &mut || context.checkpoint().map_err(|failure| failure.reason),
    )
    .map_err(TaskFailure::from)?;
    Ok(listing.files)
}

// What the repair of one check changed in its unit, as one note, or none:
// each file whose content it rewrote, each it wrote new and each it removed,
// by path from the listed folder. A file someone else changed while the
// repair ran is named too, and named after the check.
fn changed(check: &str, unit: &Path, before: &[File], after: &[File]) -> Option<String> {
    let before: BTreeMap<&Path, &str> = before
        .iter()
        .map(|file| (file.path.as_path(), file.digest.as_str()))
        .collect();
    let after: BTreeMap<&Path, &str> = after
        .iter()
        .map(|file| (file.path.as_path(), file.digest.as_str()))
        .collect();
    let paths: BTreeSet<&Path> = before.keys().chain(after.keys()).copied().collect();
    let told: Vec<String> = paths
        .into_iter()
        .filter_map(|path| {
            let shown = unit.join(path).display().to_string();
            match (before.get(path), after.get(path)) {
                (Some(was), Some(is)) if was != is => Some(shown),
                (None, Some(_)) => Some(format!("{shown} (new)")),
                (Some(_), None) => Some(format!("{shown} (removed)")),
                _ => None,
            }
        })
        .collect();
    if told.is_empty() {
        None
    } else {
        Some(format!("{check} changed {}", told.join(", ")))
    }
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
    place: &Place,
    found: &FoundUnits,
    ecosystems: &[Ecosystem],
    environments: &Environments,
    staged: &[SubprocessExit],
) -> Result<Repairs, TaskFailure> {
    let mut notes = context.substep("mend_files", |substep| mend_files(substep, folder, found))?;
    let regenerations = regenerations(folder, &found.units, environments);
    let regenerated = context.substep("regenerate_code", |substep| {
        regenerate_code(substep, folder, place, found, &regenerations, staged)
    })?;
    let units = repaired(found);
    let fixed = context.substep("fix_tools", |substep| {
        fix_tools(substep, folder, place, &units, ecosystems)
    })?;
    notes.extend(regenerated.notes);
    notes.extend(fixed.notes);
    let mut failed = regenerated.failed;
    failed.extend(fixed.failed);
    context.measure("failed", failed.len() as f64);
    Ok(Repairs { notes, failed })
}
