use task_runner::context::task_context::TaskContext;
use task_runner::declaration::pull::In;
use task_runner::declaration::task::Task;
use task_runner::record::task_failure::TaskFailure;

use crate::domain::dials::Dials;
use crate::domain::environments::Environments;
use crate::domain::folder::Folder;
use crate::domain::found_units::FoundUnits;
use crate::domain::unit::shown;
use crate::logic::core::repository::is_test;

pub fn read_dials_task() -> Task {
    Task::new(
        "read_dials",
        |context: &mut TaskContext,
         (folder, found, environments): (In<Folder>, In<FoundUnits>, In<Environments>)| {
            read_dials(context, &folder, &found, &environments)
        },
    )
    .line(
        "each unit's dials as its own config sets them, held to the bar, for every language \
         with a marker in the unit except a marker that only lists members; a unit on a test \
         path is a fixture and has none, and a unit whose environment could not be prepared \
         has its dials read once it can be",
    )
}

// A config may extend one an installed package carries, so a unit's dials
// are read through its environment, and wait while it could not be prepared.
fn read_dials(
    context: &mut TaskContext,
    folder: &Folder,
    found: &FoundUnits,
    environments: &Environments,
) -> Result<Dials, TaskFailure> {
    let languages = crate::logic::packs::languages();
    let mut dials = Dials {
        findings: Vec::new(),
        notes: Vec::new(),
    };
    for unit in &found.units {
        if is_test(&unit.path) {
            continue;
        }
        context.checkpoint()?;
        let home = folder.path.join(&unit.path);
        for language in &languages {
            let Some(marker) = unit
                .markers
                .iter()
                .find(|marker| marker.ecosystem == language.label())
            else {
                continue;
            };
            if marker.members_only {
                continue;
            }
            if let Some(prepared) = environments
                .serving(language.label(), &unit.path)
                .filter(|prepared| !prepared.outcome.passed)
            {
                dials.notes.push(format!(
                    "{}: its {} dials wait for its environment, which {} could not prepare",
                    shown(&unit.path),
                    language.label(),
                    shown(&prepared.folder)
                ));
                continue;
            }
            if let Some((findings, notes)) = language.dials(&unit.path, &home) {
                dials.findings.extend(findings);
                let shown = shown(&unit.path);
                dials
                    .notes
                    .extend(notes.into_iter().map(|note| format!("{shown}: {note}")));
            }
        }
    }
    context.measure("findings", dials.findings.len() as f64);
    Ok(dials)
}
