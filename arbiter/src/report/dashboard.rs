use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;

use crate::domain::check_outcome::CheckOutcome;
use crate::domain::unit::shown;
use crate::domain::unrun_check::UnrunCheck;
use crate::report::cause::by_cause;
use crate::report::cause::seconds;
use crate::report::cause::Ran;
use crate::report::gate_run::GateRun;

// What the gate tells before its verdict: the units and files read and the
// folders left to their own gate, each check's tally, each check's findings,
// the ledger's two counts, why programs ran, every note, each check standing
// on a setup the user declared, each check left unrun with what the user
// wrote its tests need, and how many checks beyond the path asked about no
// stored result answered for.
pub fn told(command: &str, run: &GateRun) -> Vec<String> {
    let mut told = Vec::new();
    let foreign = &run.graph.repo.foreign;
    let named = if foreign.is_empty() {
        String::new()
    } else {
        let named: Vec<String> = foreign
            .iter()
            .map(|place| place.path.to_string_lossy().to_string())
            .collect();
        format!(" (foreign: {})", named.join(", "))
    };
    told.push(format!(
        "{command}: {} units, {} files{named}",
        run.units(),
        run.files()
    ));
    for (check, (passed, failed, warm, seconds)) in tallied(&run.outcomes) {
        let heat = if warm > 0 {
            format!(" ({warm} warm)")
        } else {
            String::new()
        };
        if failed == 0 {
            told.push(format!(
                "  {check:15} ok     {passed} units{heat}   {seconds:.1}s"
            ));
        } else {
            told.push(format!(
                "  {check:15} failed {failed} of {}{heat}   {seconds:.1}s",
                passed + failed
            ));
        }
    }
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for finding in &run.findings {
        *counts.entry(finding.check.as_str()).or_insert(0) += 1;
    }
    for (check, count) in &counts {
        told.push(format!("  {check:15} {count} findings"));
    }
    let ledger = &run.ledger;
    told.push(match ledger.added {
        None => format!(
            "  {:15} {} counted, no reference recorded",
            "suppressions",
            ledger.counted.len()
        ),
        Some(added) => format!(
            "  {:15} {} counted, {added} added since the signature",
            "suppressions",
            ledger.counted.len()
        ),
    });
    told.push(match ledger.third_added {
        None => format!(
            "  {:15} {} locked, no reference recorded",
            "third parties", ledger.third
        ),
        Some(added) => format!(
            "  {:15} {} locked, {added} added since the signature",
            "third parties", ledger.third
        ),
    });
    told.extend(why(command, &run.ran));
    told.extend(run.notes.iter().map(|note| format!("{command}: {note}")));
    told.extend(
        run.outcomes
            .iter()
            .filter(|outcome| outcome.set_up)
            .map(|outcome| {
                format!(
                    "{command}: {} in {} stands on the setup its entry declares",
                    outcome.check,
                    shown(&outcome.unit)
                )
            }),
    );
    told.extend(run.unrun.iter().map(|unrun| {
        format!(
            "{command}: {} is not run: its tests need {}",
            unrun.named(),
            unrun.needs
        )
    }));
    if !run.unasked.is_empty() {
        told.push(format!(
            "{command}: {} are left unasked, no stored result answering for them; the report \
             names each",
            beyond(run)
        ));
    }
    told
}

// How many checks the gate left unasked, and the path they lie beyond.
fn beyond(run: &GateRun) -> String {
    format!(
        "{} checks beyond {}",
        run.unasked.len(),
        run.asked.display()
    )
}

// How many causes the dashboard tells; the report tells each.
const CAUSES_TOLD: usize = 5;

// Why programs ran where a stored result might have answered: how many
// checks ran and the time their programs took, then each cause once with
// its checks, their units and their time, the costliest first. Nothing
// where every check was answered for.
fn why(command: &str, ran: &[Ran]) -> Vec<String> {
    if ran.is_empty() {
        return Vec::new();
    }
    let all: Vec<&Ran> = ran.iter().collect();
    let mut told = vec![format!(
        "{command}: {} checks ran, {:.1}s of programs, because",
        ran.len(),
        seconds(&all)
    )];
    let causes = by_cause(ran);
    for (cause, checks) in causes.iter().take(CAUSES_TOLD) {
        let units: BTreeSet<&Path> = checks.iter().map(|ran| ran.unit.as_path()).collect();
        told.push(format!(
            "  {:8.1}s  {} checks in {} units: {cause}",
            seconds(checks),
            checks.len(),
            units.len()
        ));
    }
    if causes.len() > CAUSES_TOLD {
        told.push(format!(
            "  and {} more causes, each in the report",
            causes.len() - CAUSES_TOLD
        ));
    }
    told
}

// The last line: clean, or how many checks failed and how many findings were
// found, and where the report holding them is. Either way it names each check
// left unrun and counts those left unasked, so it never reads as a proof of
// what was not run: clean is said of the path asked about while a check
// beyond it is unjudged.
pub fn verdict(command: &str, run: &GateRun, place: Option<&Path>) -> String {
    let mut unrun = if run.unrun.is_empty() {
        String::new()
    } else {
        let named: Vec<String> = run.unrun.iter().map(UnrunCheck::named).collect();
        format!("; not run: {}", named.join(", "))
    };
    let within = if run.unasked.is_empty() {
        String::new()
    } else {
        unrun.push_str(&format!("; not judged: {}", beyond(run)));
        format!(" within {}", run.asked.display())
    };
    if run.clean() {
        return format!(
            "{command}: clean{within} — {} checks, no findings{unrun}",
            run.outcomes.len()
        );
    }
    let shown = place
        .and_then(|path| path.strip_prefix(run.root()).ok())
        .map(|path| path.to_string_lossy().to_string())
        .unwrap_or_else(|| "the report could not be written".to_string());
    format!(
        "{command}: {} checks failed, {} findings{unrun} — {shown}",
        run.failed(),
        run.findings.len()
    )
}

// Per check: how many units passed, how many failed, how many a stored run
// answered for, and the seconds the others took.
pub fn tallied(outcomes: &[CheckOutcome]) -> BTreeMap<String, (usize, usize, usize, f64)> {
    let mut tallies: BTreeMap<String, (usize, usize, usize, f64)> = BTreeMap::new();
    for outcome in outcomes {
        let entry = tallies
            .entry(outcome.check.clone())
            .or_insert((0, 0, 0, 0.0));
        if outcome.passed {
            entry.0 += 1;
        } else {
            entry.1 += 1;
        }
        if outcome.warm {
            entry.2 += 1;
        } else {
            entry.3 += outcome.seconds;
        }
    }
    tallies
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::tallied;
    use crate::domain::check_outcome::CheckOutcome;

    fn outcome(check: &str, passed: bool, seconds: f64, warm: bool) -> CheckOutcome {
        CheckOutcome {
            check: check.to_string(),
            unit: PathBuf::from("app"),
            language: "rust".to_string(),
            passed,
            seconds,
            output: String::new(),
            warm,
            set_up: false,
        }
    }

    #[test]
    fn a_tally_counts_passes_and_failures_per_check_and_the_time_of_what_ran() {
        let outcomes = [
            outcome("lint", true, 1.0, false),
            outcome("lint", false, 2.0, false),
            outcome("test", true, 3.0, false),
            outcome("test", true, 9.0, true),
        ];
        let tallies = tallied(&outcomes);
        assert_eq!(tallies["lint"], (1, 1, 0, 3.0));
        assert_eq!(
            tallies["test"],
            (2, 0, 1, 3.0),
            "a stored run took no time in this one"
        );
    }
}
