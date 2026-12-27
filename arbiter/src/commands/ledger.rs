use std::fs;
use std::path::Path;
use std::process::ExitCode;

use crate::logic::core::home::home;
use crate::logic::core::home::place;
use crate::logic::core::ledger_entry::LedgerEntry;
use crate::logic::core::pack::languages;
use crate::logic::core::reference::Reference;
use crate::logic::core::suppression::Suppression;
use crate::logic::core::toolchains::command;
use crate::logic::ledger;
use crate::logic::packs::graphed;

pub fn run(arguments: &[String]) -> ExitCode {
    if arguments.first().map(String::as_str) == Some("ledger") {
        if arguments.get(1).map(String::as_str) == Some("sign") {
            let asked = arguments.get(2).cloned().unwrap_or_else(|| ".".to_string());
            let Some(found) = graphed(&asked) else {
                eprintln!("sign: no folder at {asked}");
                return ExitCode::from(2);
            };
            let blankets = ledger::blankets(&found);
            if !blankets.is_empty() {
                eprintln!(
                    "sign: {} blanket suppressions are findings, never records",
                    blankets.len()
                );
                for suppression in &blankets {
                    eprintln!("  {}", shown(suppression));
                }
                return ExitCode::FAILURE;
            }
            let counted = ledger::counted(&found);
            let packages = ledger::packages(&found);
            match ledger::record(&found.root, &counted, &packages) {
                Ok(path) => {
                    println!(
                        "sign: {} suppressions and {} third parties recorded in {}",
                        counted.len(),
                        packages.len(),
                        path.to_string_lossy()
                    );
                    for language in languages(&found.packs) {
                        for reference in language.references(&found.root, &found.repo) {
                            println!("sign: {}", recorded(&found.root, &reference));
                        }
                    }
                    return ExitCode::SUCCESS;
                }
                Err(error) => {
                    eprintln!("sign: the reference could not be written: {error}");
                    return ExitCode::from(2);
                }
            }
        }
        let asked = arguments.get(1).cloned().unwrap_or_else(|| ".".to_string());
        let Some(found) = graphed(&asked) else {
            eprintln!("ledger: no folder at {asked}");
            return ExitCode::from(2);
        };
        return ledgered(&found);
    }
    // Dispatched only for this command, so the guard always holds.
    ExitCode::from(2)
}

// One reference a language keeps, written by the program the language
// names: the line telling it was recorded, or why it could not be. Signing
// is the user's own act, outside any gate, so its program is started here.
fn recorded(root: &Path, reference: &Reference) -> String {
    let program = &reference.subprocess;
    if let Some(folder) = root.join(&reference.file).parent() {
        let _ = fs::create_dir_all(folder);
    }
    let place = place(&home(), root, []);
    let finished = command(&program.program, &[]).and_then(|mut command| {
        command
            .args(program.arguments.iter().map(|word| place.given(word)))
            .current_dir(place.at(&program.folder))
            .envs(&program.variables)
            .output()
            .map_err(|error| format!("{} did not start: {error}", program.program))
    });
    let refused = match finished {
        Err(reason) => reason,
        Ok(output) if output.status.success() => {
            return format!(
                "{} recorded in {}",
                reference.what,
                reference.file.to_string_lossy()
            );
        }
        Ok(output) => format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
        .trim()
        .to_string(),
    };
    format!("{} could not be recorded: {refused}", reference.what)
}

// The signature's account: everything signing records, counted against what
// stands today, with each delta listed where one exists.
fn ledgered(found: &crate::logic::core::graph::Graph) -> ExitCode {
    let counted = ledger::counted(found);
    let reference = ledger::reference(&found.root);
    match &reference {
        None => {
            println!("{:14} {} counted", "suppressions", counted.len());
            for entry in &counted {
                println!("  {}", taken(entry));
            }
        }
        Some(reference) => {
            let extra = ledger::added(&counted, reference);
            println!(
                "{:14} {} counted, {} added since the signature",
                "suppressions",
                counted.len(),
                extra.len()
            );
            for entry in &extra {
                println!("  {}", taken(entry));
            }
        }
    }
    let packages = ledger::packages(found);
    match ledger::recorded_packages(&found.root) {
        None => println!("{:14} {} locked", "third parties", packages.len()),
        Some(recorded) => {
            let fresh: Vec<&String> = packages
                .iter()
                .filter(|name| !recorded.contains(*name))
                .collect();
            println!(
                "{:14} {} locked, {} added since the signature",
                "third parties",
                packages.len(),
                fresh.len()
            );
            for name in fresh {
                println!("  {name}");
            }
        }
    }
    let blankets = ledger::blankets(found);
    if !blankets.is_empty() {
        println!(
            "{:14} {} refused, never recorded",
            "blankets",
            blankets.len()
        );
        for suppression in &blankets {
            println!("  {}", shown(suppression));
        }
    }
    if reference.is_none() {
        println!("no reference recorded; arbiter ledger sign records today's");
    }
    ExitCode::SUCCESS
}

// A counted word as the account lists it: whether it states a fact or
// waives a part of the bar, then where it is written and what it says.
fn taken(entry: &LedgerEntry) -> String {
    format!(
        "{} {}:{} {}",
        entry.word.kind().label(),
        entry.file.to_string_lossy(),
        entry.line,
        entry.text
    )
}

fn shown(suppression: &Suppression) -> String {
    format!(
        "{}:{} {}",
        suppression.file.to_string_lossy(),
        suppression.line,
        suppression.text
    )
}
