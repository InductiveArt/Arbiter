use program_runner::run_subprocess::run_subprocess_task;
use task_runner::declaration::task::Task;

// The one task whose results are kept, as this binary runs it: it tells
// what a program is run by, so a build that changed none of it finds them
// again.
pub fn run_subprocess_as_built_task() -> Task {
    run_subprocess_task().built_from(env!("ARBITER_PROGRAMS_BUILT_FROM"))
}
