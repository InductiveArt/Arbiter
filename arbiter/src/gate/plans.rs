use std::iter;

use task_runner::declaration::fan_out::FanOut;
use task_runner::declaration::plan::InvalidPlan;
use task_runner::declaration::plan::Plan;

use crate::domain::law::LawFindings;
use crate::domain::law::LawName;
use crate::tasks::listed;
use program_runner::subprocess::Subprocess;
use program_runner::subprocess::SubprocessExit;

// The task leaving the ecosystems, which a plan begins with unless they are
// seeded.
pub const ECOSYSTEMS: &str = "load_ecosystems";

// The tasks of a gate over a folder once its ecosystems are known, in the
// order a run records them.
pub const GATE: [&str; 11] = [
    "find_units",
    "read_graph",
    "list_laws",
    "find_law_instances",
    "read_dials",
    "digest_unit_cones",
    "plan_unit_checks",
    "list_check_subprocesses",
    "run_subprocess",
    "read_checks",
    "account_ledger",
];

// The tasks of a fixing run's repairs once the ecosystems are known: the
// checks a repair answers, planned, run and read as the gate does, then the
// repair of each that did not pass. Their programs are the gate's own, so the
// gate that follows replays each one that passed on code no repair changed.
pub const REPAIRS: [&str; 8] = [
    "find_units",
    "read_graph",
    "digest_unit_cones",
    "plan_unit_checks",
    "list_check_subprocesses",
    "run_subprocess",
    "read_checks",
    "repair_units",
];

// A plan of the tasks named, each task run once per item fanned out over its
// list when the plan holds it: each law apart, and each program apart, a
// program holding as many slots as the cores a run saw it use, never fewer
// than the workers its run is spread over, and every slot while no run saw
// it, going as early as a first gate has it go, and alone on the machine
// where it stands on a system set up for it.
pub fn planned(name: &str, tasks: &[&str]) -> Result<Plan, InvalidPlan> {
    let fan_outs: Vec<FanOut> = [
        FanOut::of::<LawName, LawFindings>("find_law_instances", |law| law.name.clone()),
        FanOut::of::<Subprocess, SubprocessExit>("run_subprocess", |subprocess| {
            subprocess.name.clone()
        })
        .holding(Subprocess::slots)
        .measured()
        .leading(lead)
        .locking(Subprocess::lock),
    ]
    .into_iter()
    .filter(|fan_out| tasks.contains(&fan_out.task.as_str()))
    .collect();
    Plan::fanned(name, &listed(), tasks, &fan_outs)
}

// How early a program goes while no gate has seen it run, a first gate
// above all: the run of a unit's tests ahead of every other program, tests
// being what takes long, and among those the ones their unit's entry spreads
// over workers, which nobody states for a quick suite. Once a gate has seen
// a program run, how long it took decides.
fn lead(subprocess: &Subprocess) -> usize {
    match (subprocess.runs_tests, subprocess.workers) {
        (false, _) => 0,
        (true, None) => 1,
        (true, Some(_)) => 2,
    }
}

// The gate as `arbiter gate` runs it, its ecosystems loaded first.
pub fn gate() -> Result<Plan, InvalidPlan> {
    planned("gate", &loaded(&GATE))
}

// A fixing run's repairs as `arbiter gate --fix` runs them first.
pub fn repairs() -> Result<Plan, InvalidPlan> {
    planned("repairs", &loaded(&REPAIRS))
}

fn loaded<'tasks>(tasks: &[&'tasks str]) -> Vec<&'tasks str> {
    iter::once(ECOSYSTEMS)
        .chain(tasks.iter().copied())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;
    use std::path::Path;

    use super::lead;
    use crate::domain::tool_run::ToolRun;

    #[test]
    fn a_first_gate_starts_the_suites_spread_over_workers_then_every_other_suite_then_the_rest() {
        let run = ToolRun {
            program: "tool".to_string(),
            arguments: Vec::new(),
            configs: Vec::new(),
        };
        let program = |runs_tests: bool, workers: Option<u32>| {
            let mut program = run.subprocess("check".to_string(), Path::new("unit"), None);
            program.runs_tests = runs_tests;
            program.workers = workers.and_then(NonZeroU32::new);
            program
        };
        let mut set_up = program(true, None);
        set_up.setup = vec!["serve".to_string()];
        assert!(lead(&program(true, Some(4))) > lead(&program(true, None)));
        assert!(lead(&program(true, None)) > lead(&program(false, None)));
        assert_eq!(
            lead(&set_up),
            lead(&program(true, None)),
            "a suite with a system set up waits for the one before it, its slots held"
        );
        assert_eq!(
            lead(&program(false, Some(4))),
            lead(&program(false, None)),
            "only the run of a unit's tests goes first"
        );
    }
}
