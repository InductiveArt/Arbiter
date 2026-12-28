use std::any::type_name;
use std::path::Path;

use serde::de::DeserializeOwned;
use task_runner::contract::RunReport;
use task_runner::contract::TaskAttempt;
use task_runner::contract::TaskInvocation;
use task_runner::value::run_store::RunStore;

use crate::domain::check_outcome::CheckOutcome;
use crate::domain::dials::Dials;
use crate::domain::environments::Environments;
use crate::domain::law::LawFindings;
use crate::domain::planned_checks::PlannedChecks;
use crate::domain::read_checks::CheckVerdict;
use crate::domain::read_checks::ReadChecks;
use crate::domain::unit_check::UnitCheck;
use crate::domain::unit_cone::UnitCone;
use crate::logic::core::graph_data::GraphData;
use crate::logic::ledger::LedgerAccount;
use crate::logic::packs;
use crate::report::cause::Ran;
use crate::report::cause::Standing;
use crate::report::gate_run::GateRun;
use crate::report::run_tree::Node;
use crate::report::run_tree::Outcome;

// The task whose record tells how long each program took and whether the
// cache answered for it.
const PROGRAMS: &str = "run_subprocess";

// The gate run a plan made: the values its tasks left, and its record for what
// only the run knows. A value missing means its task did not pass, and no
// report is written from half a run. Why each program ran is told against
// what the checks of the gate before stood on, where there was one.
pub fn gate_run(
    store: &RunStore,
    record: &RunReport,
    before: Option<&Standing>,
) -> Result<GateRun, String> {
    let graph = left::<GraphData>(store)?.into_graph(packs::all())?;
    let planned = left::<PlannedChecks>(store)?;
    let read = left::<ReadChecks>(store)?;
    let dials = left::<Dials>(store)?;
    let laws = left::<Vec<LawFindings>>(store)?;
    let ledger = left::<LedgerAccount>(store)?;
    let environments = left::<Environments>(store)?;
    let cones = left::<Vec<UnitCone>>(store)?;
    // Unit by unit as the units stand, each unit's environment first, then
    // its checks in the order planned: its tools, then what its languages
    // hold it to.
    let place = |unit: &Path| graph.repo.units.iter().position(|held| held.path == unit);
    let mut outcomes: Vec<CheckOutcome> = environments
        .prepared
        .into_iter()
        .map(|prepared| prepared.outcome)
        .collect();
    let checked = ended(&planned.checks, &read.verdicts, record)?;
    let standing = Standing::of(&planned.checks, &read.verdicts, cones, record);
    let ran = planned
        .checks
        .iter()
        .zip(&checked)
        .filter(|(_, outcome)| !outcome.warm)
        .map(|(check, outcome)| Ran {
            check: outcome.check.clone(),
            unit: outcome.unit.clone(),
            seconds: outcome.seconds,
            cause: standing.cause(before, &check.subprocess.name),
        })
        .collect();
    outcomes.extend(checked);
    outcomes.sort_by_key(|outcome| place(&outcome.unit));
    let mut findings = dials.findings;
    findings.extend(laws.into_iter().flat_map(|law| law.findings));
    findings.extend(read.findings);
    findings.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    let mut notes = dials.notes;
    notes.extend(planned.notes);
    Ok(GateRun {
        graph,
        outcomes,
        ran,
        notes,
        unrun: planned.unrun,
        findings,
        ledger,
        steps: steps(record),
    })
}

// The run's steps as the court draws them, each task of the plan in order.
pub fn steps(record: &RunReport) -> Vec<Node> {
    record.invocations.iter().map(step).collect()
}

fn left<T: DeserializeOwned + 'static>(store: &RunStore) -> Result<T, String> {
    store
        .get::<T>()
        .ok_or_else(|| format!("the run left no {}", type_name::<T>()))
}

// How each check ended, in the order the checks were planned: its verdict as
// it was read, and from the record what only the run knows, the time its own
// program took and whether the cache answered for it.
fn ended(
    checks: &[UnitCheck],
    verdicts: &[CheckVerdict],
    record: &RunReport,
) -> Result<Vec<CheckOutcome>, String> {
    if verdicts.len() != checks.len() {
        return Err(format!(
            "{} checks were planned, and the run left the verdicts of {}",
            checks.len(),
            verdicts.len()
        ));
    }
    let programs = record.invocation(PROGRAMS);
    Ok(checks
        .iter()
        .zip(verdicts)
        .map(|(check, verdict)| {
            let attempt = programs.and_then(|programs| item(programs, &check.subprocess.name));
            CheckOutcome {
                check: check.check.clone(),
                unit: check.unit.clone(),
                language: check.language.clone(),
                passed: verdict.passed,
                seconds: attempt.map_or(0.0, program_seconds),
                output: verdict.output.clone(),
                warm: attempt.is_some_and(|attempt| attempt.replayed),
                set_up: !check.subprocess.setup.is_empty(),
            }
        })
        .collect())
}

// The last attempt of the item a fanned task ran under the key.
fn item<'record>(fanned: &'record TaskInvocation, key: &str) -> Option<&'record TaskAttempt> {
    let path = format!("{}@{key}", fanned.id().path);
    fanned
        .instances
        .iter()
        .find(|instance| instance.id().path == path)
        .and_then(|instance| instance.attempts.last())
}

// The time the program took, with its setup and teardown where it has
// them; a replayed attempt ran none.
fn program_seconds(attempt: &TaskAttempt) -> f64 {
    attempt
        .resources()
        .processes
        .iter()
        .fold(0.0, |seconds, process| {
            seconds + process.wall_nanos as f64 / 1e9
        })
}

// One task of the run as the court draws it: its name, or its item's key for
// a task run per item, how its last attempt ended, its cost, what it noted,
// and each item under it. A task run per item costs what its items cost.
fn step(invocation: &TaskInvocation) -> Node {
    let last = invocation.attempts.last();
    let children: Vec<Node> = invocation.instances.iter().map(step).collect();
    let seconds = if children.is_empty() {
        last.map_or(0.0, TaskAttempt::seconds)
    } else {
        children.iter().map(|child| child.seconds).sum()
    };
    let path = &invocation.id().path;
    Node {
        op: path
            .split_once('@')
            .map_or_else(|| invocation.task.clone(), |(_, key)| key.to_string()),
        outcome: if last.is_some_and(|attempt| attempt.outcome().is_failure()) {
            Outcome::Failed
        } else {
            Outcome::Ok
        },
        seconds,
        evidence: last
            .map(|attempt| attempt.evidence.clone())
            .unwrap_or_default(),
        children,
    }
}
