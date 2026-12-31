use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::thread;
use std::time::Duration;
use std::time::SystemTime;

use task_runner::context::stop_token::StopToken;
use task_runner::contract::run_record::Ended;
use task_runner::contract::RunId;
use task_runner::contract::RunRecord;
use task_runner::contract::RunReport;
use task_runner::contract::TaskAttempt;
use task_runner::declaration::fan_out::FanOut;
use task_runner::declaration::plan::Plan;
use task_runner::declaration::task::Task;
use task_runner::execution::event::Event;
use task_runner::execution::observer::Observer;
use task_runner::execution::observer::Quiet;
use task_runner::execution::run_folder::RUNNING_FILE;
use task_runner::execution::run_folder::RUNS_DIR;
use task_runner::execution::run_folder::RUN_FILE;
use task_runner::execution::run_history;
use task_runner::execution::runner::Runner;
use task_runner::kernel::printed::STDERR_FILE;
use task_runner::kernel::printed::STDOUT_FILE;
use task_runner::protocol::attempt_environment::SLOTS_HELD;
use task_runner::protocol::attempt_folder::RECORD_FILE;
use task_runner::record::refusal::RefusalReason;
use task_runner::test_tasks::tasks::listed;
use task_runner::test_tasks::tasks::square_cached_when_even;
use task_runner::test_tasks::tasks::sum;
use task_runner::test_tasks::tasks::unsummed;
use task_runner::test_tasks::values::Answered;
use task_runner::test_tasks::values::Appetite;
use task_runner::test_tasks::values::Chatter;
use task_runner::test_tasks::values::Costly;
use task_runner::test_tasks::values::Flaked;
use task_runner::test_tasks::values::Flakiness;
use task_runner::test_tasks::values::Graph;
use task_runner::test_tasks::values::Held;
use task_runner::test_tasks::values::Licenses;
use task_runner::test_tasks::values::Number;
use task_runner::test_tasks::values::Repo;
use task_runner::test_tasks::values::Reverted;
use task_runner::test_tasks::values::Root;
use task_runner::test_tasks::values::Said;
use task_runner::test_tasks::values::Source;
use task_runner::test_tasks::values::Squared;
use task_runner::test_tasks::values::Summary;
use task_runner::test_tasks::values::Told;
use task_runner::test_tasks::values::Total;
use task_runner::test_tasks::values::Turns;
use task_runner::test_tasks::values::TurnsTold;
use task_runner::test_tasks::values::Unsummed;
use task_runner::test_tasks::values::Variable;
use task_runner::test_tasks::values::VariableValue;
use task_runner::value::kept_folders::OUTPUTS_DIR;
use task_runner::value::run_store::RunStore;
use task_runner::value::task_output_hash::TaskOutputHash;
use task_runner::value::value_type::ValueType;

fn runner() -> Runner {
    Runner::new().task_executable(PathBuf::from(env!("CARGO_BIN_EXE_test-tasks")))
}

fn root(name: &str) -> PathBuf {
    let dir = env::temp_dir().join(format!(
        "task-runner-process-{name}-{}-{}",
        std::process::id(),
        RunId::next()
    ));
    fs::create_dir_all(&dir).expect("a root is made");
    dir
}

fn gate() -> Plan {
    Plan::new(
        "gate",
        &listed(),
        &["scan", "resolve", "cycles", "boundaries", "tools", "ledger"],
    )
    .expect("the gate test plan is valid")
}

fn repair() -> Plan {
    Plan::new(
        "gate",
        &listed(),
        &["fix", "check", "commit", "revert", "archive", "report"],
    )
    .expect("the repair test plan is valid")
}

fn seeded(name: &str, parses: bool) -> RunStore {
    let mut store = RunStore::new();
    store
        .put(&Root {
            name: name.to_string(),
            parses,
        })
        .expect("a root encodes");
    store
}

fn sourced(compiles: bool) -> RunStore {
    let mut store = RunStore::new();
    store
        .put(&Source {
            name: "lib.rs".to_string(),
            compiles,
        })
        .expect("a source encodes");
    store
}

// The named task run once per number, its squares summed, and the reason
// noted when they could not all be had.
fn squares(square: &str) -> Plan {
    Plan::fanned(
        "gate",
        &listed(),
        &[square, "sum", "unsummed"],
        &[FanOut::of::<Number, Squared>(square, |number| {
            number.value.to_string()
        })],
    )
    .expect("the squares test plan is valid")
}

fn numbered(values: &[i64]) -> RunStore {
    let numbers: Vec<Number> = values.iter().map(|&value| Number { value }).collect();
    let mut store = RunStore::new();
    store.put(&numbers).expect("the numbers encode");
    store
}

fn outcome_of(report: &RunReport, name: &str) -> Option<RunRecord> {
    report
        .attempt(name)
        .map(|attempt| attempt.outcome().clone())
}

// When the attempt's body ended, by its own account: when it began, and how
// long it ran.
fn ended(attempt: &TaskAttempt) -> SystemTime {
    attempt.began().expect("an attempt records when it began") + attempt.resources().wall()
}

// Whether the bodies of the attempts all ran at one time: the last to begin
// began before the first to end ended. It holds however slow the machine is,
// where a bound on how far apart they began does not.
fn overlapped(attempts: &[&TaskAttempt]) -> bool {
    let last_began = attempts.iter().filter_map(|attempt| attempt.began()).max();
    let first_ended = attempts.iter().map(|attempt| ended(attempt)).min();
    !attempts.is_empty() && last_began < first_ended
}

#[test]
fn a_task_starts_only_once_every_type_it_reads_is_produced() {
    let root = root("order");
    // Declared in reverse, so the order can come only from the data.
    let plan = Plan::new(
        "gate",
        &listed(),
        &["ledger", "tools", "boundaries", "cycles", "resolve", "scan"],
    )
    .expect("the plan is valid");
    let (report, store) = runner()
        .run(&plan, seeded("repo", true), &root)
        .expect("the root is seeded");
    assert_eq!(*report.outcome(), RunRecord::passed());
    assert_eq!(
        store.get::<Summary>().map(|summary| summary.line),
        Some("41 42 clippy+test".to_string())
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn independent_tasks_run_at_the_same_time() {
    let root = root("parallel");
    let (report, _) = runner()
        .run(&gate(), seeded("repo", true), &root)
        .expect("the root is seeded");
    assert_eq!(*report.outcome(), RunRecord::passed());
    let cycles = report.attempt("cycles").expect("ran");
    let bounds = report.attempt("boundaries").expect("ran");
    assert!(
        overlapped(&[cycles, bounds]),
        "two independent tasks began at {:?} and {:?}, one after the other ended",
        cycles.began(),
        bounds.began()
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn one_slot_runs_the_tasks_one_after_the_other() {
    let root = root("serial");
    let (report, _) = runner()
        .slots(1)
        .run(&gate(), seeded("repo", true), &root)
        .expect("the root is seeded");
    assert_eq!(*report.outcome(), RunRecord::passed());
    let cycles = report.attempt("cycles").expect("ran");
    let bounds = report.attempt("boundaries").expect("ran");
    assert!(
        !overlapped(&[cycles, bounds]),
        "two tasks on one slot began at {:?} and {:?}, one before the other ended",
        cycles.began(),
        bounds.began()
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn every_task_keeps_its_own_invocation_in_plan_order_with_path_ids() {
    let root = root("ids");
    let (report, _) = runner()
        .run(&gate(), seeded("repo", true), &root)
        .expect("the root is seeded");
    let ids: Vec<&str> = report
        .invocations
        .iter()
        .map(|invocation| invocation.id().path.as_str())
        .collect();
    assert_eq!(
        ids,
        [
            "gate/scan",
            "gate/resolve",
            "gate/cycles",
            "gate/boundaries",
            "gate/tools",
            "gate/ledger"
        ]
    );
    let tools = report.attempt("tools").expect("the tools task ran");
    let substeps: Vec<&str> = tools
        .substeps
        .iter()
        .map(|substep| substep.name.as_str())
        .collect();
    assert_eq!(substeps, ["clippy", "test"]);
    let scan = report.attempt("scan").expect("the scan task ran");
    assert_eq!(scan.evidence, ["scanned repo"]);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_run_has_its_own_id_and_every_invocation_carries_it() {
    let root = root("runs");
    let (one, _) = runner()
        .run(&gate(), seeded("repo", true), &root)
        .expect("the root is seeded");
    let (two, _) = runner()
        .run(&gate(), seeded("repo", true), &root)
        .expect("the root is seeded");
    assert_ne!(one.run(), two.run());
    assert!(one
        .invocations
        .iter()
        .all(|invocation| invocation.id().run() == one.run()));
    assert!(two
        .invocations
        .iter()
        .all(|invocation| invocation.id().run() == two.run()));
    let scan = one.attempt("scan").expect("the scan task ran");
    assert_eq!(scan.id().to_string(), format!("{}/gate/scan#1", one.run()));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn an_attempt_records_its_slot_and_the_time_it_waited_for_one() {
    let root = root("slots");
    let plan = Plan::new("gate", &listed(), &["cycles", "boundaries"]).expect("valid");
    let mut seeds = RunStore::new();
    seeds.put(&Graph { nodes: 4 }).expect("encodes");
    let (report, _) = runner()
        .slots(1)
        .run(&plan, seeds, &root)
        .expect("the graph is seeded");
    let first = report.attempt("cycles").expect("ran");
    let second = report.attempt("boundaries").expect("ran");
    assert_eq!((first.slot, second.slot), (Some(0), Some(0)));
    assert_eq!(
        (report.slots, first.slots_held, second.slots_held),
        (1, Some(1), Some(1)),
        "the run records the slots it had, and an attempt the one it held"
    );
    let first_wait = first.wait().expect("an attempt records its wait");
    let second_wait = second.wait().expect("an attempt records its wait");
    // The slot is free for the first and held by it for the 200ms it runs,
    // so the second waits that much longer, however slow the machine is.
    assert!(
        second_wait >= first_wait + Duration::from_millis(150),
        "the first task waited {first_wait:?} for a free slot, and the second \
         {second_wait:?} behind a 200ms task on that slot"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn an_attempt_s_record_carries_the_kernel_s_account_of_its_process() {
    let root = root("account");
    let plan = Plan::new("gate", &listed(), &["hungry"]).expect("valid");
    let mut seeds = RunStore::new();
    seeds.put(&Appetite { mebibytes: 64 }).expect("encodes");
    let (report, store) = runner()
        .run(&plan, seeds, &root)
        .expect("the appetite is seeded");
    assert_eq!(*report.outcome(), RunRecord::passed());
    assert_eq!(store.get::<Held>().map(|held| held.bytes), Some(64 << 20));
    let attempt = report.attempt("hungry").expect("ran");
    let process_record = attempt
        .process_record
        .as_ref()
        .expect("an attempt has an account");
    assert_eq!(
        (
            process_record.exit_code,
            process_record.signal,
            process_record.killed
        ),
        (Some(0), None, false)
    );
    assert!(
        process_record.usage().max_rss_bytes >= 64 << 20,
        "a process holding 64 MiB peaked at {} bytes",
        process_record.usage().max_rss_bytes
    );
    assert!(process_record.usage().cpu() > Duration::ZERO);
    assert!(
        process_record.usage().minor_faults > 0,
        "touching 64 MiB faults pages in"
    );
    let startup = process_record
        .startup()
        .expect("the task process marked when its body began");
    assert!(
        startup < process_record.wall(),
        "startup {startup:?} within a wall of {:?}",
        process_record.wall()
    );
    assert!(
        attempt.resources().cpu().is_some(),
        "the attempt measured its own thread too"
    );
    assert!(process_record.wall() >= attempt.resources().wall());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_report_sums_the_kernel_s_account_of_every_attempt() {
    let root = root("bill");
    let plan = Plan::new("gate", &listed(), &["flaky"]).expect("valid");
    let mut seeds = RunStore::new();
    seeds.put(&Flakiness { passes_at: 2 }).expect("encodes");
    let (report, _) = runner()
        .run(&plan, seeds, &root)
        .expect("the flakiness is seeded");
    assert_eq!(*report.outcome(), RunRecord::passed());
    let attempts = report.attempts_of("flaky");
    assert_eq!(attempts.len(), 2);
    let billed: Duration = attempts
        .iter()
        .filter_map(|attempt| attempt.process_record.as_ref())
        .map(|process_record| process_record.usage().cpu())
        .sum();
    assert_eq!(report.usage().cpu(), billed);
    assert!(report.usage().cpu() > Duration::ZERO);
    let peak = attempts
        .iter()
        .filter_map(|attempt| attempt.process_record.as_ref())
        .map(|process_record| process_record.usage().max_rss_bytes)
        .max()
        .expect("accounted");
    assert_eq!(report.usage().max_rss_bytes, peak);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_failed_task_skips_every_task_standing_on_it_and_the_rest_still_run() {
    let root = root("skip");
    let plan = Plan::new(
        "gate",
        &listed(),
        &[
            "scan",
            "resolve",
            "cycles",
            "boundaries",
            "tools",
            "ledger",
            "licenses",
        ],
    )
    .expect("the plan is valid");
    let (report, store) = runner()
        .run(&plan, seeded("broken", false), &root)
        .expect("the root is seeded");
    assert!(matches!(report.outcome().ended, Some(Ended::Failed(_))));
    assert_eq!(outcome_of(&report, "scan"), Some(RunRecord::passed()));
    assert_eq!(
        outcome_of(&report, "resolve"),
        Some(RunRecord::failed("the parser choked".to_string()))
    );
    assert_eq!(
        outcome_of(&report, "cycles"),
        Some(RunRecord::skipped("gate/resolve".to_string()))
    );
    assert_eq!(
        outcome_of(&report, "ledger"),
        Some(RunRecord::skipped("gate/resolve".to_string()))
    );
    assert_eq!(outcome_of(&report, "licenses"), Some(RunRecord::passed()));
    assert_eq!(store.get::<Licenses>().map(|found| found.bytes), Some(6));
    let cycles = report
        .attempt("cycles")
        .expect("the skipped task has a record");
    assert_eq!(cycles.id().attempt, 0, "a skipped task never attempted");
    assert!(cycles.began().is_none() && cycles.process_record.is_none());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_body_that_panics_fails_its_attempt_and_the_rest_of_the_run_goes_on() {
    let root = root("panic");
    let plan = Plan::new("gate", &listed(), &["scan", "boom"]).expect("the plan is valid");
    let (report, _) = runner()
        .run(&plan, seeded("repo", true), &root)
        .expect("the root is seeded");
    assert!(matches!(report.outcome().ended, Some(Ended::Failed(_))));
    assert_eq!(outcome_of(&report, "scan"), Some(RunRecord::passed()));
    let boom = report.attempt("boom").expect("recorded");
    match &boom.outcome().ended {
        Some(Ended::Failed(reason)) => {
            assert!(reason.contains("exited with code 101"), "{reason}");
            assert!(reason.contains("boom"), "{reason}");
        }
        other => panic!("a panic did not fail the attempt: {other:?}"),
    }
    let process_record = boom.process_record.as_ref().expect("accounted");
    assert_eq!(process_record.exit_code, Some(101));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_failed_attempt_is_tried_again_up_to_the_retries_and_each_keeps_its_record() {
    let root = root("retries");
    let plan = Plan::new("gate", &listed(), &["flaky"]).expect("the plan is valid");
    let mut seeds = RunStore::new();
    seeds.put(&Flakiness { passes_at: 3 }).expect("encodes");
    let (report, store) = runner()
        .run(&plan, seeds, &root)
        .expect("the flakiness is seeded");
    assert_eq!(*report.outcome(), RunRecord::passed());
    assert_eq!(store.get::<Flaked>().map(|flaked| flaked.attempt), Some(3));
    let attempts: Vec<(u32, RunRecord)> = report
        .attempts_of("flaky")
        .iter()
        .map(|recorded| (recorded.id().attempt, recorded.outcome().clone()))
        .collect();
    assert_eq!(
        attempts,
        [
            (1, RunRecord::failed("attempt 1 failed".to_string())),
            (2, RunRecord::failed("attempt 2 failed".to_string())),
            (3, RunRecord::passed())
        ]
    );
    for attempt in 1..=3 {
        assert!(
            report
                .dir()
                .join("gate")
                .join(format!("flaky#{attempt}"))
                .join(RECORD_FILE)
                .is_file(),
            "attempt {attempt} left its record on disk"
        );
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_failure_read_fires_only_once_the_retries_are_spent() {
    let root = root("spent");
    let plan = Plan::new("gate", &listed(), &["never", "answer"]).expect("the plan is valid");
    let (report, store) = runner()
        .run(&plan, seeded("repo", true), &root)
        .expect("the root is seeded");
    assert_eq!(report.attempts_of("never").len(), 2);
    assert_eq!(report.attempts_of("answer").len(), 1);
    assert_eq!(
        store.get::<Answered>().map(|answered| answered.line),
        Some("gate/never#2".to_string())
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_task_out_of_time_is_timed_out_and_its_process_tree_ended_so_the_slot_is_freed() {
    let root = root("timeout");
    let plan = Plan::new("gate", &listed(), &["sleeper", "quick"]).expect("the plan is valid");
    let (report, _) = runner()
        .slots(1)
        .run(&plan, seeded("repo", true), &root)
        .expect("the root is seeded");
    assert!(
        report.seconds < 3.0,
        "the run took {}s: the sleeping command held the slot",
        report.seconds
    );
    assert_eq!(outcome_of(&report, "sleeper"), Some(RunRecord::timed_out()));
    assert_eq!(outcome_of(&report, "quick"), Some(RunRecord::passed()));
    assert!(matches!(report.outcome().ended, Some(Ended::Failed(_))));
    let sleeper = report.attempt("sleeper").expect("recorded");
    let process_record = sleeper.process_record.as_ref().expect("accounted");
    assert!(process_record.killed, "the run stopped it");
    assert!(
        process_record.wall() < Duration::from_secs(2),
        "the task process lived {:?} past a 100ms allowance",
        process_record.wall()
    );
    let command = sleeper
        .resources()
        .processes
        .first()
        .expect("the task process recorded the command it ran before it stopped");
    assert_eq!(
        command.exit_code, None,
        "the five second sleep did not end on its own"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_body_that_checks_in_stops_at_its_next_checkpoint_once_out_of_time() {
    let root = root("checkpoint");
    let plan = Plan::new("gate", &listed(), &["looper", "quick"]).expect("the plan is valid");
    let (report, store) = runner()
        .slots(1)
        .run(&plan, seeded("repo", true), &root)
        .expect("the root is seeded");
    assert!(report.seconds < 2.0, "the run took {}s", report.seconds);
    assert_eq!(outcome_of(&report, "looper"), Some(RunRecord::timed_out()));
    assert_eq!(outcome_of(&report, "quick"), Some(RunRecord::passed()));
    assert!(store.get::<Turns>().is_none());
    let looper = report.attempt("looper").expect("recorded");
    assert!(
        looper.evidence.first().is_some_and(|line| line == "turn 0"),
        "the record the body left on stopping is kept: {:?}",
        looper.evidence
    );
    let process_record = looper.process_record.as_ref().expect("accounted");
    assert_eq!(
        (process_record.signal, process_record.exit_code),
        (None, Some(1)),
        "a body that stopped at its checkpoint ended on its own"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_body_that_answers_once_out_of_time_is_taken_at_its_answer_and_its_record_tells_it_was_stopped()
{
    let root = root("answered");
    let plan = Plan::new("gate", &listed(), &["answerer"]).expect("the plan is valid");
    let (report, store) = runner()
        .run(&plan, seeded("repo", true), &root)
        .expect("the root is seeded");
    assert!(report.seconds < 2.0, "the run took {}s", report.seconds);
    assert_eq!(outcome_of(&report, "answerer"), Some(RunRecord::passed()));
    let told = store.get::<TurnsTold>().expect("its answer is handed on");
    assert!(told.taken < 300, "it was stopped before its last turn");
    let answerer = report.attempt("answerer").expect("recorded");
    assert!(
        answerer
            .process_record
            .as_ref()
            .is_some_and(|record| record.killed),
        "the run asked it to stop"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_body_deaf_to_the_request_to_stop_is_killed_once_the_grace_is_spent() {
    let root = root("deaf");
    let plan = Plan::new("gate", &listed(), &["deaf"]).expect("the plan is valid");
    let (report, _) = runner()
        .grace(Duration::from_millis(100))
        .run(&plan, seeded("repo", true), &root)
        .expect("the root is seeded");
    assert!(report.seconds < 2.0, "the run took {}s", report.seconds);
    assert_eq!(outcome_of(&report, "deaf"), Some(RunRecord::timed_out()));
    let deaf = report.attempt("deaf").expect("recorded");
    let process_record = deaf.process_record.as_ref().expect("accounted");
    assert_eq!(process_record.signal, Some(9), "it was killed");
    assert!(process_record.killed);
    assert!(
        deaf.began().is_some(),
        "the run knows when it began even without a record"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_run_stops_what_it_has_out_when_its_own_process_is_asked_to_stop_or_interrupted() {
    for signal in ["-TERM", "-INT"] {
        let root = root("signalled");
        let mut host = Command::new(env!("CARGO_BIN_EXE_test-tasks"))
            .arg("host")
            .arg(&root)
            .spawn()
            .expect("the host starts");
        // The run's folder, once the attempt of its task is a process.
        let out = || {
            let runs = fs::read_dir(root.join(RUNS_DIR)).ok()?;
            let run = runs.flatten().next()?.path();
            let attempt = run.join("gate").join("slow#1");
            attempt.join(STDOUT_FILE).is_file().then_some(run)
        };
        let run = loop {
            if let Some(run) = out() {
                break run;
            }
            let ended = host.try_wait().expect("the host is asked after");
            assert_eq!(ended, None, "the host ended before its task went out");
            thread::sleep(Duration::from_millis(10));
        };
        let asked = Command::new("kill")
            .args([signal, &host.id().to_string()])
            .status()
            .expect("kill starts");
        assert!(asked.success(), "the host is there to be asked");
        let exit = host.wait().expect("the host ends");
        assert_eq!(
            exit.code(),
            Some(1),
            "the host ends by itself after {signal}, its run not passed"
        );
        let report = RunReport::read(&run.join(RUN_FILE)).expect("the run left its record");
        assert_eq!(
            outcome_of(&report, "slow"),
            Some(RunRecord::cancelled()),
            "what was out is stopped before the host ends, and never left running"
        );
        let _ = fs::remove_dir_all(&root);
    }
}

#[test]
fn cancelling_a_run_stops_what_is_out_and_about_to_go_out_while_a_failure_s_readers_still_answer() {
    let root = root("cancel");
    let plan = Plan::new(
        "gate",
        &listed(),
        &["slow", "later", "after", "undo", "tell"],
    )
    .expect("valid");
    let cancel = StopToken::new();
    let token = cancel.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(300));
        token.stop();
    });
    let (report, store) = runner()
        .slots(1)
        .run_with(&plan, seeded("repo", true), &root, &cancel, &mut Quiet)
        .expect("the root is seeded");
    assert!(report.seconds < 2.5, "the run took {}s", report.seconds);
    assert_eq!(outcome_of(&report, "slow"), Some(RunRecord::cancelled()));
    assert_eq!(outcome_of(&report, "later"), Some(RunRecord::cancelled()));
    assert_eq!(
        report.attempt("later").map(|attempt| attempt.id().attempt),
        Some(0),
        "a task about to go out never attempted"
    );
    assert_eq!(
        outcome_of(&report, "after"),
        Some(RunRecord::skipped("gate/slow".to_string()))
    );
    assert_eq!(outcome_of(&report, "undo"), Some(RunRecord::passed()));
    assert_eq!(
        store.get::<Said>().map(|said| said.line),
        Some("cancelled passed".to_string())
    );
    assert!(matches!(report.outcome().ended, Some(Ended::Failed(_))));
    let _ = fs::remove_dir_all(&root);
}

// Writes down each event as one line, so the order can be read back.
struct Heard(Vec<String>);

impl Observer for Heard {
    fn event(&mut self, event: Event<'_>) {
        self.0.push(match event {
            Event::Started { attempt_id, slot } => {
                format!("started {} on {slot}", attempt_id.path())
            }
            Event::Ended { attempt } => {
                format!("ended {} {}", attempt.id().path(), attempt.outcome())
            }
            Event::Settled { path, outcome } => format!("settled {path} {outcome}"),
            Event::Finished { report } => format!("finished {}", report.outcome()),
        })
    }
}

#[test]
fn an_observer_hears_each_start_each_record_each_settling_and_the_finish_in_order() {
    let root = root("observed");
    let mut heard = Heard(Vec::new());
    let (report, _) = runner()
        .run_with(
            &gate(),
            seeded("repo", true),
            &root,
            &StopToken::new(),
            &mut heard,
        )
        .expect("the root is seeded");
    assert_eq!(*report.outcome(), RunRecord::passed());
    let heard = heard.0;
    assert_eq!(
        heard.first().map(String::as_str),
        Some("started gate/scan on 0")
    );
    assert_eq!(heard.last().map(String::as_str), Some("finished passed"));
    for name in ["scan", "resolve", "cycles", "boundaries", "tools", "ledger"] {
        let at = |prefix: &str| {
            heard
                .iter()
                .position(|line| line.starts_with(&format!("{prefix} gate/{name} ")))
                .unwrap_or_else(|| panic!("{name} was not heard to have {prefix}: {heard:#?}"))
        };
        assert!(
            at("started") < at("ended") && at("ended") < at("settled"),
            "{name} was heard out of order: {heard:#?}"
        );
    }
    assert_eq!(heard.len(), 6 * 3 + 1);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_run_refuses_to_start_when_a_read_type_is_neither_produced_nor_seeded() {
    let root = root("unseeded");
    let plan = Plan::new("gate", &listed(), &["scan", "resolve"]).expect("the plan is valid");
    let refused = runner().run(&plan, RunStore::new(), &root);
    assert_eq!(
        refused.err().map(|refused| refused.reasons),
        Some(vec![RefusalReason::Unseeded {
            value_type: ValueType::of::<Root>()
        }])
    );
    assert!(
        fs::read_dir(root.join(RUNS_DIR))
            .map(|entries| entries.count())
            .unwrap_or(0)
            == 0,
        "nothing ran"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_fanned_task_runs_once_per_item_and_its_readers_read_the_outputs_gathered_in_item_order() {
    let root = root("fanned");
    let (report, store) = runner()
        .run(&squares("square"), numbered(&[1, 2, 3]), &root)
        .expect("the numbers are seeded");
    assert_eq!(*report.outcome(), RunRecord::passed());
    assert_eq!(
        store.get::<Vec<Squared>>(),
        Some(vec![
            Squared { value: 1 },
            Squared { value: 4 },
            Squared { value: 9 }
        ])
    );
    assert_eq!(store.get::<Total>().map(|total| total.value), Some(14));
    let square = report
        .invocation("square")
        .expect("the fanned task is recorded");
    assert_eq!(
        square
            .attempts
            .iter()
            .map(|attempt| (attempt.id().attempt, attempt.outcome().clone()))
            .collect::<Vec<_>>(),
        [(0, RunRecord::passed())],
        "the task's own record is its items' gathering"
    );
    let paths: Vec<&str> = square
        .instances
        .iter()
        .map(|instance| instance.id().path.as_str())
        .collect();
    assert_eq!(
        paths,
        ["gate/square@1", "gate/square@2", "gate/square@3"],
        "an item goes by its key"
    );
    assert!(
        square.instances.iter().all(|instance| instance
            .attempts
            .last()
            .is_some_and(|attempt| attempt.process_record.is_some())),
        "each item ran as a process of its own"
    );
    let second = TaskAttempt::read(
        &report
            .dir()
            .join("gate")
            .join("square@2#1")
            .join(RECORD_FILE),
    )
    .expect("an item keeps its record in a folder named by its key");
    assert_eq!(second.evidence, ["squared 2"]);
    assert_eq!(
        outcome_of(&report, "unsummed"),
        Some(RunRecord::unneeded("gate/square".to_string()))
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn an_item_that_fails_fails_its_fanned_task_naming_it_and_the_failure_s_readers_answer() {
    let root = root("fanned-failure");
    let (report, store) = runner()
        .run(&squares("square"), numbered(&[1, -2, 3]), &root)
        .expect("the numbers are seeded");
    let reason = "1 of 3 items did not pass: gate/square@-2".to_string();
    assert_eq!(
        outcome_of(&report, "square"),
        Some(RunRecord::failed(reason.clone()))
    );
    let item = report
        .invocation("square")
        .and_then(|square| square.instances[1].attempts.last())
        .map(|attempt| attempt.outcome().clone());
    assert_eq!(
        item,
        Some(RunRecord::failed("-2 has no square here".to_string()))
    );
    assert_eq!(
        outcome_of(&report, "sum"),
        Some(RunRecord::skipped("gate/square".to_string()))
    );
    assert_eq!(
        store.get::<Unsummed>().map(|unsummed| unsummed.reason),
        Some(reason)
    );
    assert!(matches!(report.outcome().ended, Some(Ended::Failed(_))));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_items_of_a_fanned_task_run_at_the_same_time() {
    let root = root("fanned-parallel");
    let (report, _) = runner()
        .slots(4)
        .run(&squares("slow_square"), numbered(&[1, 2, 3]), &root)
        .expect("the numbers are seeded");
    assert_eq!(*report.outcome(), RunRecord::passed());
    let items: Vec<&TaskAttempt> = report
        .invocation("slow_square")
        .expect("the fanned task is recorded")
        .instances
        .iter()
        .filter_map(|instance| instance.attempts.last())
        .collect();
    assert_eq!(items.len(), 3);
    assert!(
        overlapped(&items),
        "three items began at {:?}, one after another ended",
        items.iter().map(|item| item.began()).collect::<Vec<_>>()
    );
    let _ = fs::remove_dir_all(&root);
}

// The squares of the numbers, each a measured item, run in the root with the
// runner given: each item's last attempt, in the order of the numbers.
fn measured(runner: Runner, root: &std::path::Path, numbers: &[i64]) -> Vec<TaskAttempt> {
    let measured =
        FanOut::of::<Number, Squared>("slow_square", |number| number.value.to_string()).measured();
    squared(measured, runner, root, numbers)
}

// The squares of the numbers, fanned as told, run in the root with the
// runner given: each item's last attempt, in the order of the numbers.
fn squared(
    measured: FanOut,
    runner: Runner,
    root: &std::path::Path,
    numbers: &[i64],
) -> Vec<TaskAttempt> {
    let plan = Plan::fanned(
        "gate",
        &listed(),
        &["slow_square", "sum", "unsummed"],
        &[measured],
    )
    .expect("the plan is valid");
    let (report, _) = runner
        .run(&plan, numbered(numbers), root)
        .expect("the numbers are seeded");
    assert_eq!(*report.outcome(), RunRecord::passed());
    let fanned = report.invocation("slow_square").expect("it is recorded");
    fanned
        .instances
        .iter()
        .filter_map(|instance| instance.attempts.last().cloned())
        .collect()
}

#[test]
fn a_measured_item_holds_every_slot_until_a_run_has_seen_it_then_as_many_as_the_cores_it_used() {
    let root = root("slots-measured");
    let held = |items: &[TaskAttempt]| -> Vec<Option<u64>> {
        items.iter().map(|item| item.slots_held).collect()
    };
    let first = measured(runner().slots(3).keep(1), &root, &[1, 2, 3]);
    assert_eq!(
        held(&first),
        [Some(3), Some(3), Some(3)],
        "an item no run has seen may use every core: it holds every slot"
    );
    for pair in first.windows(2) {
        assert!(
            !overlapped(&[&pair[0], &pair[1]]),
            "an item holding every slot runs alone"
        );
    }
    let second = measured(runner().slots(3).keep(1), &root, &[1, 2, 3, 4]);
    assert_eq!(
        held(&second),
        [Some(1), Some(1), Some(1), Some(3)],
        "an item that slept used no core to speak of and holds one slot; one never seen \
         still holds them all"
    );
    assert!(
        overlapped(&[&second[0], &second[1], &second[2]]),
        "the items measured run at one time"
    );
    // A run between, kept alone, sweeps the records the measures came from.
    measured(runner().slots(3).keep(1), &root, &[9]);
    let later = measured(runner().slots(3).keep(1), &root, &[1, 2, 3]);
    assert_eq!(
        held(&later),
        [Some(1), Some(1), Some(1)],
        "what a run measured is remembered after its record is swept"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_measured_item_holds_no_fewer_slots_than_its_fanned_task_tells_of_it() {
    let root = root("slots-told-at-least");
    // The number 2 is told to hold two slots, and any other one.
    let told = || {
        FanOut::of::<Number, Squared>("slow_square", |number| number.value.to_string())
            .holding(|number: &Number| if number.value == 2 { 2 } else { 1 })
            .measured()
    };
    let held = |items: &[TaskAttempt]| -> Vec<Option<u64>> {
        items.iter().map(|item| item.slots_held).collect()
    };
    let first = squared(told(), runner().slots(3), &root, &[1, 2, 3]);
    assert_eq!(
        held(&first),
        [Some(3), Some(3), Some(3)],
        "no run has seen them: each holds every slot, whatever it is told to hold"
    );
    let second = squared(told(), runner().slots(3), &root, &[1, 2, 3]);
    assert_eq!(
        held(&second),
        [Some(1), Some(2), Some(1)],
        "asleep, each was measured using one core, and the one told to hold two holds two: \
         what its run does elsewhere no measure of it sees"
    );
    let narrow = squared(told(), runner().slots(1), &root, &[1, 2, 3]);
    assert_eq!(
        held(&narrow),
        [Some(1), Some(1), Some(1)],
        "none holds more slots than there are"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn runs_sharing_their_slots_never_hold_more_between_them_than_one_run_has() {
    let shared = root("slots-shared");
    let roots = [root("slots-shared-one"), root("slots-shared-two")];
    let sharing = || runner().slots(2).sharing_slots(shared.join("slots"));
    // Seen once, each item holds one slot after.
    for (root, numbers) in roots.iter().zip([[1, 2, 3], [4, 5, 6]]) {
        measured(sharing(), root, &numbers);
    }
    let both: Vec<Vec<TaskAttempt>> = thread::scope(|scope| {
        let runs: Vec<_> = roots
            .iter()
            .zip([[1, 2, 3], [4, 5, 6]])
            .map(|(root, numbers)| scope.spawn(move || measured(sharing(), root, &numbers)))
            .collect();
        let ended = runs
            .into_iter()
            .map(|run| run.join().expect("the run ends"));
        ended.collect()
    });
    let items: Vec<&TaskAttempt> = both.iter().flatten().collect();
    assert_eq!(items.len(), 6);
    assert!(items.iter().all(|item| item.slots_held == Some(1)));
    // How many items were out at the moment each one began.
    let most = items
        .iter()
        .map(|item| {
            let out = items
                .iter()
                .filter(|other| other.began() <= item.began() && item.began() < Some(ended(other)));
            out.count()
        })
        .max();
    assert!(
        most <= Some(2),
        "two runs of two slots each, sharing them, have two items out at most, and had {most:?}"
    );
    for root in roots.iter().chain([&shared]) {
        let _ = fs::remove_dir_all(root);
    }
}

#[test]
fn an_item_holding_slots_runs_share_is_told_their_folder_so_a_run_it_starts_asks_for_none() {
    let told = |runner: Runner, name: &str| -> Option<Vec<VariableValue>> {
        let root = root(name);
        let measured =
            FanOut::of::<Number, VariableValue>("variable", |number| number.value.to_string())
                .measured();
        let plan =
            Plan::fanned("gate", &listed(), &["variable"], &[measured]).expect("the plan is valid");
        let mut seeds = numbered(&[1, 2]);
        seeds
            .put(&Variable {
                name: SLOTS_HELD.to_string(),
            })
            .expect("a name encodes");
        let (report, store) = runner
            .run(&plan, seeds, &root)
            .expect("the seeds are whole");
        assert_eq!(*report.outcome(), RunRecord::passed());
        let _ = fs::remove_dir_all(&root);
        store.get::<Vec<VariableValue>>()
    };
    let shared = root("slots-told").join("slots");
    let folder = Some(shared.to_string_lossy().into_owned());
    assert_eq!(
        told(runner().sharing_slots(&shared), "slots-told-shared"),
        Some(vec![
            VariableValue {
                value: folder.clone()
            },
            VariableValue { value: folder },
        ]),
        "what each item starts finds the folder of the slots held for it"
    );
    // Under a gate the tests are themselves what an item holding slots
    // started, and find its folder.
    let above = || VariableValue {
        value: env::var(SLOTS_HELD).ok(),
    };
    assert_eq!(
        told(runner(), "slots-told-own"),
        Some(vec![above(), above()]),
        "a run sharing no slots tells nothing of its own: its items find what it found"
    );
}

#[test]
fn an_item_waits_for_the_file_its_fanned_task_tells_of_it_holding_no_slot_meanwhile() {
    let ran = |name: &str, numbers: &[i64], held_by_another: bool| {
        let root = root(name);
        let file = root.join("one-at-a-time");
        // Every number but 1 holds the one file while it is squared.
        let locking = {
            let file = file.clone();
            FanOut::of::<Number, Squared>("paced_square", |number| number.value.to_string())
                .locking(move |number: &Number| (number.value != 1).then(|| file.clone()))
        };
        let plan = Plan::fanned(
            "gate",
            &listed(),
            &["paced_square", "sum", "unsummed"],
            &[locking],
        )
        .expect("the plan is valid");
        // Another on the machine holds the file, and lets it go after a while.
        let let_go = held_by_another.then(|| {
            fs::create_dir_all(&root).expect("the root is made");
            let held = fs::File::create(&file).expect("the file is made");
            held.lock().expect("the file is locked");
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(300));
                let at = SystemTime::now();
                drop(held);
                at
            })
        });
        let (report, _) = runner()
            .slots(2)
            .run(&plan, numbered(numbers), &root)
            .expect("the numbers are seeded");
        assert_eq!(*report.outcome(), RunRecord::passed());
        let fanned = report.invocation("paced_square").expect("it is recorded");
        let items: Vec<TaskAttempt> = fanned
            .instances
            .iter()
            .filter_map(|instance| instance.attempts.last().cloned())
            .collect();
        let _ = fs::remove_dir_all(&root);
        (
            items,
            let_go.map(|thread| thread.join().expect("it let go")),
        )
    };
    let (items, _) = ran("locking", &[3, 2, 1], false);
    assert!(
        !overlapped(&[&items[0], &items[1]]),
        "of two items holding one file, one began at {:?} and the other at {:?}, before it ended",
        items[0].began(),
        items[1].began()
    );
    assert!(
        overlapped(&[&items[0], &items[2]]),
        "the item behind the one waiting for the file began at {:?}, after the first ended: \
         the one waiting held a slot of the two",
        items[2].began()
    );
    let (items, let_go) = ran("locked-by-another", &[2], true);
    assert!(
        let_go <= items[0].began(),
        "an item began at {:?}, before another on the machine let its file go at {let_go:?}",
        items[0].began()
    );
}

#[test]
fn an_item_an_earlier_run_saw_take_longest_begins_first_and_one_never_seen_ahead_of_it() {
    let root = root("longest-first");
    // The order the items began in: one slot, so each begins as the one
    // before it ends.
    let began = |numbers: &[i64]| {
        let (report, _) = runner()
            .slots(1)
            .run(&squares("paced_square"), numbered(numbers), &root)
            .expect("the numbers are seeded");
        assert_eq!(*report.outcome(), RunRecord::passed());
        let fanned = report.invocation("paced_square").expect("it is recorded");
        let mut items: Vec<(SystemTime, &str)> = fanned
            .instances
            .iter()
            .map(|instance| {
                let attempt = instance.attempts.last().expect("each item ran");
                let key = instance
                    .id()
                    .path
                    .split_once('@')
                    .expect("an item has a key");
                (
                    attempt.began().expect("an attempt records when it began"),
                    key.1,
                )
            })
            .collect();
        items.sort_unstable();
        items
            .into_iter()
            .map(|(_, key)| key.to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        began(&[1, 3, 2]),
        ["1", "3", "2"],
        "no run before this one tells how long an item takes"
    );
    assert_eq!(
        began(&[1, 3, 2]),
        ["3", "2", "1"],
        "the run before saw each item run, the longest going first"
    );
    assert_eq!(
        began(&[1, 4, 2, 3]),
        ["4", "3", "2", "1"],
        "an item no run saw may be the longest, so it goes ahead of every one seen"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn an_item_no_run_saw_begins_as_early_as_its_fanned_task_tells_of_it_until_a_run_has_seen_it() {
    let root = root("leading");
    // The smaller the number, the earlier it is told to go: the reverse of
    // how long each takes.
    let leading = FanOut::of::<Number, Squared>("paced_square", |number| number.value.to_string())
        .leading(|number: &Number| usize::try_from(10 - number.value).unwrap_or(0));
    let plan = Plan::fanned(
        "gate",
        &listed(),
        &["paced_square", "sum", "unsummed"],
        &[leading],
    )
    .expect("the plan is valid");
    let began = || {
        let (report, _) = runner()
            .slots(1)
            .run(&plan, numbered(&[2, 3, 1]), &root)
            .expect("the numbers are seeded");
        let fanned = report.invocation("paced_square").expect("it is recorded");
        let mut items: Vec<(SystemTime, i64)> = fanned
            .instances
            .iter()
            .map(|instance| {
                let attempt = instance.attempts.last().expect("each item ran");
                let key = instance
                    .id()
                    .path
                    .split_once('@')
                    .expect("an item has a key");
                (
                    attempt.began().expect("an attempt records when it began"),
                    key.1.parse().expect("the key is the number"),
                )
            })
            .collect();
        items.sort_unstable();
        items.into_iter().map(|(_, key)| key).collect::<Vec<_>>()
    };
    assert_eq!(
        began(),
        [1, 2, 3],
        "no run saw them: as early as each is told to go"
    );
    assert_eq!(
        began(),
        [3, 2, 1],
        "a run saw them: the longest first, whatever each is told"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn each_item_of_a_cached_fanned_task_is_replayed_on_its_own() {
    let root = root("fanned-cached");
    let plan = squares("square");
    runner()
        .run(&plan, numbered(&[1, 2, 3]), &root)
        .expect("the numbers are seeded");
    let (report, store) = runner()
        .run(&plan, numbered(&[1, 5, 3]), &root)
        .expect("the numbers are seeded");
    let replayed: Vec<bool> = report
        .invocation("square")
        .expect("the fanned task is recorded")
        .instances
        .iter()
        .map(|instance| {
            instance
                .attempts
                .last()
                .is_some_and(|attempt| attempt.replayed)
        })
        .collect();
    assert_eq!(replayed, [true, false, true], "only the changed item ran");
    assert_eq!(store.get::<Total>().map(|total| total.value), Some(35));
    assert!(
        report
            .dir()
            .join("gate")
            .join("square@1#0")
            .join(RECORD_FILE)
            .is_file(),
        "a replayed item keeps its record in its own folder"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_task_telling_what_it_is_built_from_tells_whether_a_root_keeps_its_output_on_a_value() {
    let root = root("keeps");
    let built = square_cached_when_even().built_from("the square as written");
    let plan = Plan::fanned(
        "gate",
        &[built.clone(), sum(), unsummed()],
        &["square_cached_when_even", "sum", "unsummed"],
        &[FanOut::of::<Number, Squared>(
            "square_cached_when_even",
            |number| number.value.to_string(),
        )],
    )
    .expect("the squares test plan is valid");
    let keeps = |task: &Task, value: i64| task.keeps(&Number { value }, &root);
    assert!(!keeps(&built, 2), "a root no run filled keeps nothing");
    runner()
        .run(&plan, numbered(&[1, 2, 3]), &root)
        .expect("the numbers are seeded");

    assert!(keeps(&built, 2), "the output the cache names is kept");
    assert!(!keeps(&built, 1), "an output its cache test refuses is not");
    assert!(!keeps(&built, 4), "nor is one no run computed");
    assert!(
        !keeps(&square_cached_when_even().built_from("another square"), 2),
        "an output is kept under what the task is built from"
    );
    assert!(
        !keeps(&square_cached_when_even(), 2),
        "a task telling nothing is kept under the executable running it, which only a run knows"
    );
    let (again, _) = runner()
        .run(&plan, numbered(&[1, 2, 3]), &root)
        .expect("the numbers are seeded");
    let replayed: Vec<bool> = again
        .invocation("square_cached_when_even")
        .expect("the fanned task is recorded")
        .instances
        .iter()
        .filter_map(|instance| instance.attempts.last())
        .map(|attempt| attempt.replayed)
        .collect();
    assert_eq!(
        replayed,
        [false, true, false],
        "what the task says is kept is what the next run replays"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn only_an_output_its_cache_test_accepts_is_replayed_and_any_other_is_computed_again() {
    let root = root("cache-tested");
    let plan = squares("square_cached_when_even");
    let replayed = |report: &RunReport| -> Vec<(bool, bool)> {
        report
            .invocation("square_cached_when_even")
            .expect("the fanned task is recorded")
            .instances
            .iter()
            .filter_map(|instance| instance.attempts.last())
            .map(|attempt| (attempt.replayed, attempt.cache_key.is_some()))
            .collect()
    };
    let (first, _) = runner()
        .run(&plan, numbered(&[1, 2, 3]), &root)
        .expect("the numbers are seeded");
    assert_eq!(
        replayed(&first),
        [(false, false), (false, true), (false, false)],
        "only the even square is named in the cache"
    );
    let (second, store) = runner()
        .run(&plan, numbered(&[1, 2, 3]), &root)
        .expect("the numbers are seeded");
    assert_eq!(
        replayed(&second),
        [(false, false), (true, true), (false, false)],
        "the odd squares are computed again on the same inputs"
    );
    assert_eq!(store.get::<Total>().map(|total| total.value), Some(14));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_task_reading_a_failure_is_unneeded_when_that_task_passes_and_the_run_stays_clean() {
    let root = root("unneeded");
    let (report, store) = runner()
        .run(&repair(), sourced(true), &root)
        .expect("the source is seeded");
    assert_eq!(*report.outcome(), RunRecord::passed());
    assert_eq!(outcome_of(&report, "commit"), Some(RunRecord::passed()));
    assert_eq!(
        outcome_of(&report, "revert"),
        Some(RunRecord::unneeded("gate/check".to_string()))
    );
    assert!(
        store.get::<Reverted>().is_none(),
        "a branch not taken leaves no value"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_task_reading_a_failure_runs_when_that_task_fails_and_the_passed_branch_is_skipped() {
    let root = root("reverted");
    let (report, store) = runner()
        .run(&repair(), sourced(false), &root)
        .expect("the source is seeded");
    assert!(matches!(report.outcome().ended, Some(Ended::Failed(_))));
    assert_eq!(
        outcome_of(&report, "check"),
        Some(RunRecord::failed(
            "lib.rs fixed does not compile".to_string()
        ))
    );
    assert_eq!(
        outcome_of(&report, "commit"),
        Some(RunRecord::skipped("gate/check".to_string()))
    );
    assert_eq!(outcome_of(&report, "revert"), Some(RunRecord::passed()));
    let revert = report.attempt("revert").expect("the revert task ran");
    assert_eq!(
        revert.evidence,
        ["undid lib.rs fixed as gate/check: lib.rs fixed does not compile"]
    );
    assert_eq!(
        store.get::<Reverted>().map(|reverted| reverted.text),
        Some("lib.rs fixed".to_string())
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn what_stands_on_a_branch_not_taken_is_unneeded_for_the_same_reason() {
    let root = root("branch");
    let (report, _) = runner()
        .run(&repair(), sourced(true), &root)
        .expect("the source is seeded");
    assert_eq!(*report.outcome(), RunRecord::passed());
    assert_eq!(
        outcome_of(&report, "archive"),
        Some(RunRecord::unneeded("gate/check".to_string()))
    );
    let (report, _) = runner()
        .run(&repair(), sourced(false), &root)
        .expect("the source is seeded");
    assert_eq!(outcome_of(&report, "archive"), Some(RunRecord::passed()));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_task_reading_a_completion_runs_whatever_happened_to_its_producer() {
    let root = root("completion");
    let (_, store) = runner()
        .run(&repair(), sourced(true), &root)
        .expect("the source is seeded");
    assert_eq!(
        store.get::<Told>().map(|told| told.line),
        Some("passed unneeded by gate/check".to_string())
    );
    let (_, store) = runner()
        .run(&repair(), sourced(false), &root)
        .expect("the source is seeded");
    assert_eq!(
        store.get::<Told>().map(|told| told.line),
        Some("skipped by gate/check passed".to_string())
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_cached_task_is_replayed_from_the_store_on_the_same_inputs_and_computed_on_others() {
    let root = root("cached");
    let plan = Plan::new("gate", &listed(), &["costly"]).expect("valid");
    let (first, first_store) = runner()
        .run(&plan, seeded("repo", true), &root)
        .expect("the root is seeded");
    let computed = first_store.get::<Costly>().expect("computed");
    let attempt = first.attempt("costly").expect("ran");
    assert!(!attempt.replayed && attempt.id().attempt == 1 && attempt.process_record.is_some());
    let (second, second_store) = runner()
        .run(&plan, seeded("repo", true), &root)
        .expect("the root is seeded");
    let replayed = second.attempt("costly").expect("recorded");
    assert!(replayed.replayed, "the same inputs replay the output");
    assert_eq!(replayed.id().attempt, 0, "no process ran");
    assert!(replayed.process_record.is_none());
    assert_eq!(second_store.get::<Costly>(), Some(computed));
    assert_eq!(
        (&replayed.output, &replayed.cache_key),
        (&attempt.output, &attempt.cache_key),
        "a replay names the output and the key the first run left"
    );
    assert!(attempt.cache_key.is_some(), "a cached task names its key");
    let hash = attempt
        .output_hash()
        .expect("a passed task names its output");
    let kept = fs::read(root.join(OUTPUTS_DIR).join(hash.as_str())).expect("the output is kept");
    assert_eq!(
        TaskOutputHash::of(&kept),
        hash,
        "the output is kept under the hash of its bytes"
    );
    let written = TaskAttempt::read(&second.dir().join("gate").join("costly#0").join(RECORD_FILE))
        .expect("a replay leaves its record");
    assert_eq!(&written, replayed, "a replay's record names what it took");
    let (third, third_store) = runner()
        .run(&plan, seeded("other", true), &root)
        .expect("the root is seeded");
    assert!(!third.attempt("costly").expect("ran").replayed);
    assert_ne!(third_store.get::<Costly>(), second_store.get::<Costly>());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_runs_kept_before_one_are_read_back_newest_first_with_what_each_task_left() {
    let root = root("history");
    let plan = Plan::new("gate", &listed(), &["costly"]).expect("valid");
    let run = |repo: &str| {
        runner()
            .run(&plan, seeded(repo, true), &root)
            .expect("the root is seeded")
    };
    let (first, first_store) = run("repo");
    let (second, second_store) = run("other");
    let (third, _) = run("third");
    assert_eq!(
        run_history::before(&first).count(),
        0,
        "the first run has none"
    );
    let before: Vec<RunReport> = run_history::before(&third).collect();
    assert_eq!(
        before.iter().map(RunReport::run).collect::<Vec<_>>(),
        [second.run(), first.run()],
        "each run begun before it, the newest first"
    );
    assert_eq!(
        before
            .iter()
            .map(|record| run_history::left::<Costly>(record, "costly"))
            .collect::<Vec<_>>(),
        [second_store.get::<Costly>(), first_store.get::<Costly>()],
        "an earlier run still tells what its task left, after a later run left another"
    );
    assert!(
        run_history::left::<Costly>(&before[0], "unknown").is_none(),
        "a task the run never ran left nothing"
    );
    assert!(
        run_history::left::<Told>(&before[0], "costly").is_none(),
        "what a task left reads as its own type alone"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn an_output_is_replayed_wherever_the_work_is_placed_and_computed_on_another_input() {
    let root = root("placed");
    let plan = Plan::new("gate", &listed(), &["square_at"]).expect("valid");
    let run = |number: i64, at: &str| {
        let mut seeds = seeded(at, true);
        seeds
            .put(&Number { value: number })
            .expect("a number encodes");
        let (report, store) = runner().run(&plan, seeds, &root).expect("the plan is run");
        let attempt = report.attempt("square_at").expect("recorded");
        (attempt.replayed, store.get::<Squared>())
    };

    assert_eq!(run(3, "here"), (false, Some(Squared { value: 9 })));
    assert_eq!(
        run(3, "there"),
        (true, Some(Squared { value: 9 })),
        "the root only places the work, so the square left at one is found at another"
    );
    assert_eq!(
        run(4, "there"),
        (false, Some(Squared { value: 16 })),
        "another number is another square"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_cold_run_computes_a_cached_task_again_and_still_names_what_it_left_in_the_cache() {
    let root = root("cold");
    let plan = Plan::new("gate", &listed(), &["costly"]).expect("valid");
    runner()
        .run(&plan, seeded("repo", true), &root)
        .expect("the root is seeded");
    let (cold, cold_store) = runner()
        .cold()
        .run(&plan, seeded("repo", true), &root)
        .expect("the root is seeded");
    let computed = cold.attempt("costly").expect("ran");
    assert!(
        !computed.replayed && computed.process_record.is_some(),
        "the same inputs are computed again"
    );
    assert!(computed.cache_key.is_some(), "and what they left is cached");
    let (warm, warm_store) = runner()
        .run(&plan, seeded("repo", true), &root)
        .expect("the root is seeded");
    assert!(warm.attempt("costly").expect("recorded").replayed);
    assert_eq!(
        warm_store.get::<Costly>(),
        cold_store.get::<Costly>(),
        "the next run replays what the cold one computed"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_task_executable_is_handed_the_words_given_before_each_attempt_s_folder() {
    let root = root("worded");
    let plan = Plan::new("gate", &listed(), &["scan"]).expect("valid");
    // A program refusing any call that does not begin with the words, then
    // performing the attempt as the test tasks do.
    let executable = root.join("worded");
    fs::write(
        &executable,
        format!(
            "#!/bin/sh\n[ \"$1\" = attempt ] || exit 9\nshift\nexec {} \"$@\"\n",
            env!("CARGO_BIN_EXE_test-tasks")
        ),
    )
    .expect("a file is written");
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).expect("made executable");
    let (report, _) = Runner::new()
        .task_executable(&executable)
        .task_arguments(&["attempt"])
        .run(&plan, seeded("repo", true), &root)
        .expect("the run is verified");
    assert_eq!(*report.outcome(), RunRecord::passed());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_run_leaves_each_attempt_s_order_record_and_printing_on_disk_and_its_output_in_the_store() {
    let root = root("disk");
    let (report, _) = runner()
        .run(&gate(), seeded("repo", true), &root)
        .expect("the root is seeded");
    assert_eq!(
        report.dir(),
        root.join(RUNS_DIR).join(report.run().to_string())
    );
    for name in ["scan", "resolve", "cycles", "boundaries", "tools", "ledger"] {
        let attempt = report.dir().join("gate").join(format!("{name}#1"));
        for file in [RECORD_FILE, STDOUT_FILE, STDERR_FILE] {
            assert!(attempt.join(file).is_file(), "{name} left {file}");
        }
        let recorded = TaskAttempt::read(&attempt.join(RECORD_FILE)).expect("readable");
        assert_eq!(
            Some(&recorded),
            report.attempt(name),
            "{name}'s folder keeps its record as the run completed it"
        );
    }
    assert!(
        report.dir().join(RUN_FILE).is_file(),
        "the run wrote its report"
    );
    assert!(
        !report.dir().join(RUNNING_FILE).exists(),
        "a finished run is no longer marked as going"
    );
    let written = RunReport::read(&report.dir().join(RUN_FILE)).expect("readable");
    assert_eq!(written, report, "the run's file holds its report whole");
    assert_eq!(written.invocations.len(), 6);
    let ledger = report.attempt("ledger").expect("the ledger ran");
    let hash = ledger.output.clone().expect("the ledger left an output");
    let output = fs::read(root.join(OUTPUTS_DIR).join(hash.as_str())).expect("the output is kept");
    assert_eq!(
        serde_json::from_slice::<Summary>(&output)
            .map(|summary| summary.line)
            .ok(),
        Some("41 42 clippy+test".to_string())
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_run_keeps_only_the_newest_runs_and_the_outputs_and_cache_entries_they_name() {
    let root = root("keep");
    let plan = Plan::new("gate", &listed(), &["costly"]).expect("valid");
    let runner = runner().keep(2);
    let (first, _) = runner
        .run(&plan, seeded("alpha", true), &root)
        .expect("seeded");
    runner
        .run(&plan, seeded("beta", true), &root)
        .expect("seeded");
    let (third, _) = runner
        .run(&plan, seeded("beta", true), &root)
        .expect("seeded");
    assert!(third.attempt("costly").expect("recorded").replayed);
    let runs: Vec<String> = fs::read_dir(root.join(RUNS_DIR))
        .expect("runs are listed")
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    assert_eq!(runs.len(), 2, "two runs are kept: {runs:?}");
    assert!(
        !runs.contains(&first.run().to_string()),
        "the oldest run is gone"
    );
    let outputs = fs::read_dir(root.join(OUTPUTS_DIR))
        .expect("the outputs are listed")
        .count();
    assert_eq!(outputs, 1, "only the output the kept runs name remains");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_chatty_task_process_s_output_is_capped_on_disk_and_counted_whole() {
    let root = root("cap");
    let plan = Plan::new("gate", &listed(), &["printer"]).expect("valid");
    let mut seeds = RunStore::new();
    seeds.put(&Chatter { bytes: 1 << 20 }).expect("encodes");
    let (report, _) = runner()
        .cap(1024)
        .run(&plan, seeds, &root)
        .expect("the chatter is seeded");
    assert_eq!(*report.outcome(), RunRecord::passed());
    let process_record = report
        .attempt("printer")
        .and_then(|attempt| attempt.process_record.as_ref())
        .expect("accounted");
    assert_eq!(
        (process_record.stdout_bytes, process_record.stdout_kept),
        (1 << 20, 1024)
    );
    let kept = fs::metadata(
        report
            .dir()
            .join("gate")
            .join("printer#1")
            .join(STDOUT_FILE),
    )
    .expect("the output file is there")
    .len();
    assert_eq!(kept, 1024);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_run_refuses_a_seed_of_a_type_a_task_produces() {
    let root = root("shadowed");
    let plan = Plan::new("gate", &listed(), &["scan", "resolve"]).expect("the plan is valid");
    let mut seeds = seeded("repo", true);
    seeds
        .put(&Repo {
            files: 1,
            parses: true,
        })
        .expect("a repo encodes");
    let refused = runner()
        .run(&plan, seeds, &root)
        .err()
        .expect("the seed shadows what scan produces");
    assert_eq!(
        refused.reasons,
        vec![RefusalReason::Shadowed {
            value_type: ValueType::of::<Repo>(),
            by: "scan".to_string()
        }]
    );
    assert_eq!(
        fs::read_dir(root.join(RUNS_DIR))
            .map(|entries| entries.count())
            .unwrap_or(0),
        0,
        "no run began"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_run_refuses_a_task_executable_that_is_not_an_executable_file() {
    let root = root("noexecutable");
    let plan = Plan::new("gate", &listed(), &["scan"]).expect("the plan is valid");
    let missing = PathBuf::from("/nonexistent/tasks");
    let refused = Runner::new()
        .task_executable(missing.clone())
        .run(&plan, seeded("repo", true), &root)
        .err()
        .expect("there is no task executable to run");
    assert!(
        matches!(&refused.reasons[..], [RefusalReason::NoTaskExecutable { path, .. }] if path == &missing),
        "{refused}"
    );
    assert_eq!(
        fs::read_dir(root.join(RUNS_DIR))
            .map(|entries| entries.count())
            .unwrap_or(0),
        0,
        "no run began"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_task_executable_that_cannot_start_fails_its_attempt() {
    let root = root("notaprogram");
    let plan = Plan::new("gate", &listed(), &["scan"]).expect("valid");
    // An executable file whose interpreter does not exist: it passes
    // verification and the kernel refuses to start it.
    let executable = root.join("executable");
    fs::write(&executable, "#!/nonexistent/interpreter\n").expect("a file is written");
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).expect("made executable");
    let (report, _) = Runner::new()
        .task_executable(executable)
        .run(&plan, seeded("repo", true), &root)
        .expect("the run is verified");
    let scan = report.attempt("scan").expect("recorded");
    match &scan.outcome().ended {
        Some(Ended::Failed(reason)) => {
            assert!(
                reason.starts_with("the task process could not start"),
                "{reason}"
            )
        }
        other => panic!("a missing task executable did not fail the attempt: {other:?}"),
    }
    assert_eq!(scan.id().attempt, 1);
    assert!(scan.process_record.is_none(), "no process ran");
    let _ = fs::remove_dir_all(&root);
}
