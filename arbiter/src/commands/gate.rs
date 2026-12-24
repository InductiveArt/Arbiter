use std::path::Path;
use std::process::ExitCode;

use task_runner::execution::runner::Runner;

use crate::gate;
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
            Err(reason) => {
                eprintln!("{command}: {reason}");
                return ExitCode::from(2);
            }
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
        let gaps = crate::gate::preflight::preflight(&root);
        if !gaps.is_empty() {
            for gap in &gaps {
                eprintln!("{command}: {gap}");
            }
            eprintln!("{command}: a machine gap is no finding; close it, then run the gate again");
            return ExitCode::from(2);
        }
        // This binary performs every attempt of the gate's plans.
        let runner = Runner::new().task_arguments(&["attempt"]);
        let run = match gate::run::run(&root, fixing, cold, runner) {
            Ok(run) => run,
            Err(reason) => {
                eprintln!("{command}: {reason}");
                return ExitCode::from(2);
            }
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
