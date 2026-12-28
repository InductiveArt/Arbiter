pub mod account_ledger;
pub mod digest_unit_cones;
pub mod find_law_instances;
pub mod find_units;
pub mod list_check_subprocesses;
pub mod list_laws;
pub mod list_regenerations;
pub mod load_ecosystems;
pub mod plan_unit_checks;
pub mod read_checks;
pub mod read_dials;
pub mod read_graph;
pub mod repair_units;

use task_runner::declaration::task::Task;

use crate::tasks::account_ledger::account_ledger_task;
use crate::tasks::digest_unit_cones::digest_unit_cones_task;
use crate::tasks::find_law_instances::find_law_instances_task;
use crate::tasks::find_units::find_units_task;
use crate::tasks::list_check_subprocesses::list_check_subprocesses_task;
use crate::tasks::list_laws::list_laws_task;
use crate::tasks::list_regenerations::list_regenerations_task;
use crate::tasks::load_ecosystems::load_ecosystems_task;
use crate::tasks::plan_unit_checks::plan_unit_checks_task;
use crate::tasks::read_checks::read_checks_task;
use crate::tasks::read_dials::read_dials_task;
use crate::tasks::read_graph::read_graph_task;
use crate::tasks::repair_units::repair_units_task;
use program_runner::run_subprocess::run_subprocess_task;

// Every task this binary defines for the runner, the ones the gate's plans
// are made of, listed one by one so a search for its name lands on its file.
pub fn listed() -> Vec<Task> {
    vec![
        load_ecosystems_task(),
        find_units_task(),
        list_regenerations_task(),
        repair_units_task(),
        read_graph_task(),
        list_laws_task(),
        find_law_instances_task(),
        read_dials_task(),
        digest_unit_cones_task(),
        plan_unit_checks_task(),
        list_check_subprocesses_task(),
        // The one task whose results are kept: it tells what a program is
        // run by, so a build that changed none of it finds them again.
        run_subprocess_task().built_from(env!("ARBITER_PROGRAMS_BUILT_FROM")),
        read_checks_task(),
        account_ledger_task(),
    ]
}
