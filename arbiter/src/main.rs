use std::env;
use std::process::ExitCode;

use arbiter::commands;
use arbiter::tasks::listed;
use task_runner::attempt::task_process::run_task_process;

fn main() -> ExitCode {
    sigpipe();
    let arguments: Vec<String> = env::args().skip(1).collect();
    // The gate's runner starts this binary once per attempt, so the one
    // binary both runs a plan and performs its attempts. An attempt is
    // performed before anything else is done here: the task running a
    // program tells what it is built from, this file among it, and nothing
    // else of this binary may stand before it.
    if arguments.first().map(String::as_str) == Some("attempt") {
        return run_task_process(&arguments[1..], &listed());
    }
    // An option the command is not taught with is refused before anything
    // runs: passed over, it would start the command as if never said.
    if let Some(option) = commands::table::untaught(&arguments) {
        if option != commands::table::HELP && option != commands::table::HELP_SHORT {
            eprintln!("arbiter: {} takes no option {option}", arguments[0]);
        }
        commands::table::taught();
        return ExitCode::from(2);
    }
    match arguments.first().map(String::as_str) {
        Some("fix") => {
            eprintln!("fix became a mode: arbiter gate --fix");
            ExitCode::from(2)
        }
        Some("gate") => commands::gate::run(&arguments),
        Some("find") => commands::find::run(&arguments[1..]),
        Some("adopt") => commands::adopt::run(&arguments),
        Some("rules") => commands::rules::run(&arguments),
        Some("ledger") => commands::ledger::run(&arguments),
        Some("tasks") => commands::tasks::run(),
        Some("languages") => commands::languages::run(),
        Some(commands::table::HELP | commands::table::HELP_SHORT) => {
            commands::table::taught();
            ExitCode::from(2)
        }
        Some(command) => {
            eprintln!("arbiter: no command named {command}");
            commands::table::taught();
            ExitCode::from(2)
        }
        None => {
            commands::table::taught();
            ExitCode::from(2)
        }
    }
}

// A closed pipe ends the read, not the program: piping a report into `head` is
// a normal way to read it, never a panic.
fn sigpipe() {
    #[cfg(unix)]
    unsafe {
        unsafe extern "C" {
            fn signal(number: i32, handler: usize) -> usize;
        }
        // SIGPIPE is 13 and the default disposition is 0 on every unix here.
        signal(13, 0);
    }
}
