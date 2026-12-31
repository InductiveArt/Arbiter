use std::num::NonZeroUsize;
use std::process::ExitCode;
use std::thread;

use task_runner::execution::runner::Runner;

use crate::domain::scope::Scope;
use crate::gate;
use crate::gate::preflight::preflight;
use crate::gate::preflight::unheld;
use crate::gate::seeds;
use crate::report::dashboard;
use crate::report::files;
use program_runner::home::home;
use program_runner::run_subprocess::STOP_GRACE;
use program_runner::toolchains::machine_inherits;

// The slots of a gate whose call says nothing: one a core but one, which is
// left to whatever else the machine runs, and one on a machine of one.
fn sparing_one(cores: usize) -> usize {
    cores.saturating_sub(1).max(1)
}

// What a call of the gate asks for: repairs first, no stored result read,
// the units' tests left out, how many checks may run at once when the call says, and the folder.
#[derive(Debug, PartialEq)]
struct Asked {
    fixing: bool,
    cold: bool,
    without_tests: bool,
    slots: Option<usize>,
    folder: String,
}

// The call's words read once, each for what it is: a word that is no option
// is the folder, and a second one is refused, never passed over.
fn asked(words: &[String]) -> Result<Asked, String> {
    let mut asked = Asked {
        fixing: false,
        cold: false,
        without_tests: false,
        slots: None,
        folder: ".".to_string(),
    };
    let mut folder = None;
    let mut words = words.iter().map(String::as_str);
    while let Some(word) = words.next() {
        match word {
            "--fix" => asked.fixing = true,
            "--cold" => asked.cold = true,
            "--no-tests" => asked.without_tests = true,
            "--slots" => {
                let slots = words.next().and_then(|slots| slots.parse().ok());
                asked.slots = Some(
                    slots
                        .filter(|slots| *slots > 0)
                        .ok_or("--slots takes how many checks may run at once, a number from 1")?,
                );
            }
            word => {
                if let Some(first) = folder.replace(word) {
                    return Err(format!("one folder at a time: {first}, then {word}"));
                }
            }
        }
    }
    asked.folder = folder.unwrap_or(".").to_string();
    Ok(asked)
}

pub fn run(arguments: &[String]) -> ExitCode {
    if let Some(command @ "gate") = arguments.first().map(String::as_str) {
        let Asked {
            fixing,
            cold,
            without_tests,
            slots,
            folder: asked,
        } = match asked(&arguments[1..]) {
            Ok(asked) => asked,
            Err(reason) => return told(command, &reason),
        };
        let (root, path) = match gate::run::root(&asked) {
            Ok(placed) => placed,
            Err(reason) => return told(command, &reason),
        };
        if !path.as_os_str().is_empty() {
            println!(
                "{command}: {} sits in {}; the gate judges the checks standing on it, and every law",
                path.display(),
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
        // This binary performs every attempt of the gate's plans, the gates
        // of the machine share the slots their programs run in, and a program
        // told to stop has the time its teardown needs.
        let runner = Runner::new()
            .task_arguments(&["attempt"])
            .stopping_on_signal()
            .grace(STOP_GRACE)
            .sharing_slots(home().join("slots"));
        let cores = thread::available_parallelism().map_or(1, NonZeroUsize::get);
        let runner = runner.slots(slots.unwrap_or_else(|| sparing_one(cores)));
        let asked = Scope {
            path,
            without_tests,
            ..Scope::default()
        };
        let run = match gate::run::run(&root, asked, &environments, fixing, cold, runner) {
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

#[cfg(test)]
mod tests {
    use super::asked;
    use super::sparing_one;
    use super::Asked;

    fn call(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| word.to_string()).collect()
    }

    #[test]
    fn a_call_is_read_word_by_word_and_a_word_it_cannot_place_is_refused() {
        assert_eq!(
            asked(&call(&[])),
            Ok(Asked {
                fixing: false,
                cold: false,
                without_tests: false,
                slots: None,
                folder: ".".to_string(),
            }),
            "a bare call gates here, a check a core"
        );
        assert_eq!(
            asked(&call(&[
                "--slots",
                "7",
                "--fix",
                "repo",
                "--no-tests",
                "--cold"
            ])),
            Ok(Asked {
                fixing: true,
                cold: true,
                without_tests: true,
                slots: Some(7),
                folder: "repo".to_string(),
            }),
            "the number after --slots is its own, never the folder"
        );
        for slots in [&["--slots"][..], &["--slots", "0"], &["--slots", "."]] {
            assert_eq!(
                asked(&call(slots)),
                Err("--slots takes how many checks may run at once, a number from 1".to_string())
            );
        }
        assert_eq!(
            asked(&call(&["one", "two"])),
            Err("one folder at a time: one, then two".to_string())
        );
    }

    #[test]
    fn a_gate_told_no_slots_leaves_one_core_to_the_rest_of_the_machine() {
        assert_eq!(
            [8, 4, 2, 1, 0].map(sparing_one),
            [7, 3, 1, 1, 1],
            "one a core but one, and never none"
        );
    }
}
