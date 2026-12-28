use std::env;
use std::path::Path;
use std::process::ExitCode;

use task_runner::attempt::task_process::run_task_process;
use task_runner::contract::RunRecord;
use task_runner::declaration::plan::Plan;
use task_runner::execution::runner::Runner;
use task_runner::test_tasks::tasks::listed;
use task_runner::test_tasks::values::Root;
use task_runner::value::run_store::RunStore;

// The runner's test tasks as one executable, for this unit's own tests: the
// runner starts it once per attempt as `test-tasks <attempt folder>`, and
// `test-tasks host <root>` is a program hosting a run of its own.
fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    match arguments.as_slice() {
        [host, root] if host == "host" => hosted(Path::new(root)),
        _ => run_task_process(&arguments, &listed()),
    }
}

// A run of the slow task under the root, stopping when this process is asked
// to, as the program a person starts does: passed or not is how it exits.
fn hosted(root: &Path) -> ExitCode {
    let plan = Plan::new("gate", &listed(), &["slow"]).expect("the plan is valid");
    let mut seeds = RunStore::new();
    let seed = Root {
        name: "repo".to_string(),
        parses: true,
    };
    seeds.put(&seed).expect("a root encodes");
    let ran = Runner::new().stopping_on_signal().run(&plan, seeds, root);
    match ran {
        Ok((report, _)) if *report.outcome() == RunRecord::passed() => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}
