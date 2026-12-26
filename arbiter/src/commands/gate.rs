use std::path::Path;
use std::process::ExitCode;

use task_runner::execution::runner::Runner;

use crate::gate;
use crate::gate::preflight::preflight;
use crate::gate::preflight::unheld;
use crate::gate::seeds;
use crate::logic::core::toolchains::machine_inherits;
use crate::report::dashboard;
use crate::report::files;

pub fn run(arguments: &[String]) -> ExitCode {
    if let Some(command @ "gate") = arguments.first().map(String::as_str) {
        let cold = arguments.iter().any(|argument| argument == "--cold");
        let fixing = arguments.iter().any(|argument| argument == "--fix");
        let asked = arguments
            .iter()
            .skip(1)
            .find(|argument| !argument.starts_with("--"))
            .cloned()
            .unwrap_or_else(|| ".".to_string());
        let root = match gate::run::root(&asked) {
            Ok(root) => root,
            Err(reason) => return told(command, &reason),
        };
        if Path::new(&asked).canonicalize().ok().as_deref() != Some(root.as_path()) {
            println!(
                "{command}: {asked} sits in {}; the verdict is the whole of it",
                root.display()
            );
        }
        let more = machine_inherits();
        if !more.is_empty() {
            println!(
                "{command}: this machine lets {} through to every program, beside what arbiter does",
                more.join(", ")
            );
        }
        // Its environments are prepared between the two: a program a lock
        // installs is held only once its environment stands.
        let prepared = refused(command, &preflight(&root))
            .and_then(|()| {
                gate::environments::prepared(&root).map_err(|reason| told(command, &reason))
            })
            .and_then(|environments| {
                refused(command, &unheld(&root, &environments)).map(|()| environments)
            });
        let environments = match prepared {
            Ok(environments) => environments,
            Err(exit) => return exit,
        };
        // This binary performs every attempt of the gate's plans.
        let runner = Runner::new().task_arguments(&["attempt"]);
        let run = match gate::run::run(&root, &environments, fixing, cold, runner) {
            Ok(run) => run,
            Err(reason) => return told(command, &reason),
        };
        for line in dashboard::told(command, &run) {
            println!("{line}");
        }
        if run.gated_nothing() {
            println!("{command}: nothing to check here");
            return ExitCode::from(2);
        }
        seeds::seeded(run.root());
        let place = files::written(&run);
        let _ = crate::court::write(&run);
        println!("{}", dashboard::verdict(command, &run, place.as_deref()));
        return if run.clean() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    // Dispatched only for this command, so the guard always holds.
    ExitCode::from(2)
}

// Why the command leaves no result, told.
fn told(command: &str, reason: &str) -> ExitCode {
    eprintln!("{command}: {reason}");
    ExitCode::from(2)
}

// The gaps of the machine told, when it has any: nothing runs on a machine
// with one.
fn refused(command: &str, gaps: &[String]) -> Result<(), ExitCode> {
    if gaps.is_empty() {
        return Ok(());
    }
    for gap in gaps {
        eprintln!("{command}: {gap}");
    }
    Err(told(
        command,
        "a machine gap is no finding; close it, then run the gate again",
    ))
}
