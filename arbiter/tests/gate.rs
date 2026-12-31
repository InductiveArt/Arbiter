use std::collections::BTreeMap;
use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use arbiter::commands::languages;
use arbiter::commands::tasks;
use arbiter::domain::check_outcome::CheckOutcome;
use arbiter::domain::dials::Dials;
use arbiter::domain::environments::Environments;
use arbiter::domain::environments::Prepared;
use arbiter::domain::finding::Finding;
use arbiter::domain::folder::Folder;
use arbiter::domain::found_units::FoundUnits;
use arbiter::domain::law::LawFindings;
use arbiter::domain::law::LawName;
use arbiter::domain::read_checks::ReadChecks;
use arbiter::domain::repairs::Repairs;
use arbiter::domain::scope::Scope;
use arbiter::domain::unit::Unit;
use arbiter::domain::unrun_check::UnrunCheck;
use arbiter::gate::plans::planned;
use arbiter::gate::plans::REPAIRS;
use arbiter::gate::run::run;
use arbiter::gate::run::stood_before;
use arbiter::logic::laws;
use arbiter::logic::packs::graphed;
use arbiter::report::dashboard;
use arbiter::report::files;
use arbiter::report::gate_run::BeforeGate;
use arbiter::report::gate_run::GateRun;
use arbiter::report::of_plan;
use arbiter::tasks::listed;
use arbiter::tasks::load_ecosystems::load_ecosystems;
use program_runner::file::File;
use program_runner::place::Place;
use program_runner::run_subprocess::STOP_GRACE;
use program_runner::subprocess::Subprocess;
use program_runner::subprocess::SubprocessExit;
use task_runner::protocol::attempt_environment::SLOTS_HELD;

use task_runner::context::task_context::TaskContext;
use task_runner::contract::RunId;
use task_runner::contract::RunRecord;
use task_runner::contract::RunReport;
use task_runner::contract::TaskAttempt;
use task_runner::declaration::fan_out::FanOut;
use task_runner::declaration::plan::Plan;
use task_runner::declaration::pull::Done;
use task_runner::declaration::pull::Failed;
use task_runner::declaration::pull::In;
use task_runner::declaration::task::Task;
use task_runner::execution::runner::Runner;
use task_runner::record::task_failure::TaskFailure;
use task_runner::value::run_store::RunStore;

fn binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_arbiter"))
}

// The runner every plan here is run by: the arbiter binary performs each
// attempt, as the gate itself has it do.
fn runner() -> Runner {
    Runner::new()
        .task_executable(binary())
        .task_arguments(&["attempt"])
}

fn folder(name: &str) -> PathBuf {
    let dir = env::temp_dir().join(format!(
        "arbiter-tasks-{name}-{}-{}",
        std::process::id(),
        RunId::next()
    ));
    fs::create_dir_all(&dir).expect("a folder is made");
    dir
}

#[test]
fn the_ecosystems_are_loaded_and_the_units_of_a_folder_found_each_task_in_a_process_of_its_own() {
    let repository = folder("repository");
    for (path, content) in [
        ("Cargo.toml", "[package]\n"),
        ("src/lib.rs", "pub fn one() {}\n"),
        (".gitignore", "/target\n"),
        ("target/debug/built", "x"),
        ("third_party/dep/lib.rs", "x"),
        ("tools/probe/pyproject.toml", "[project]\n"),
        ("tools/probe/probe.py", "x = 1\n"),
        ("libs/Cargo.toml", "[workspace]\nmembers = [\"a\"]\n"),
        ("libs/a/Cargo.toml", "[package]\n"),
        ("libs/a/src/lib.rs", "pub fn a() {}\n"),
        ("apps/other/.arbiter/units.toml", ""),
        ("apps/other/pyproject.toml", "[project]\n"),
        ("apps/other/main.py", "x = 1\n"),
    ] {
        let file = repository.join(path);
        fs::create_dir_all(file.parent().expect("a file sits in a folder"))
            .expect("a folder is made");
        fs::write(file, content).expect("a file is written");
    }
    let mut seeds = RunStore::new();
    seeds
        .put(&Folder {
            path: repository.clone(),
        })
        .expect("a folder encodes");
    let plan = Plan::new("units", &listed(), &["load_ecosystems", "find_units"])
        .expect("the two tasks wire into a plan");
    let runs = folder("runs");

    let (report, store) = runner().run(&plan, seeds, &runs).expect("the plan is run");

    assert_eq!(*report.outcome(), RunRecord::passed());
    let loading = report
        .attempt("load_ecosystems")
        .expect("the attempt left its record");
    assert_eq!(loading.measures.get("ecosystems"), Some(&4.0));
    assert_eq!(loading.measures.get("tools"), Some(&12.0));
    let found = store.get::<FoundUnits>().expect("the units are kept");
    let told: Vec<(String, String, String)> = found
        .units
        .iter()
        .map(|unit| {
            let markers: Vec<String> = unit
                .markers
                .iter()
                .map(|marker| match marker.members_only {
                    true => format!("{} listing members", marker.ecosystem),
                    false => marker.ecosystem.clone(),
                })
                .collect();
            let files: Vec<String> = unit
                .files
                .iter()
                .map(|file| file.path.to_string_lossy().into_owned())
                .collect();
            (
                unit.path.to_string_lossy().into_owned(),
                markers.join(", "),
                files.join(" "),
            )
        })
        .collect();
    let told: Vec<(&str, &str, &str)> = told
        .iter()
        .map(|(path, markers, files)| (path.as_str(), markers.as_str(), files.as_str()))
        .collect();
    assert_eq!(
        told,
        [
            ("", "rust", ".gitignore Cargo.toml src/lib.rs"),
            ("libs", "rust listing members", "libs/Cargo.toml"),
            ("libs/a", "rust", "libs/a/Cargo.toml libs/a/src/lib.rs"),
            (
                "tools/probe",
                "python",
                "tools/probe/probe.py tools/probe/pyproject.toml"
            ),
        ]
    );
    let found = report
        .attempt("find_units")
        .expect("the attempt left its record");
    let substeps: Vec<&str> = found
        .substeps
        .iter()
        .map(|substep| substep.name.as_str())
        .collect();
    assert_eq!(
        substeps,
        ["list_files", "read_markers", "group_files_by_unit"]
    );
    let listing = &found.substeps[0];
    assert_eq!(listing.measures.get("files"), Some(&8.0));
    assert_eq!(listing.measures.get("ignored"), Some(&0.0));
    assert_eq!(listing.measures.get("skipped"), Some(&2.0));
    assert_eq!(listing.measures.get("foreign"), Some(&1.0));
    assert_eq!(listing.evidence, ["foreign: apps/other"]);
    let reading = &found.substeps[1];
    assert_eq!(reading.measures.get("markers"), Some(&4.0));
    assert_eq!(reading.measures.get("members_only"), Some(&1.0));
    let grouping = &found.substeps[2];
    assert_eq!(grouping.measures.get("units"), Some(&4.0));
    let _ = fs::remove_dir_all(&repository);
    let _ = fs::remove_dir_all(&runs);
}

#[test]
fn each_law_held_in_a_process_of_its_own_finds_what_the_laws_find_in_one() {
    let demo = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/demo"));
    let plan = Plan::fanned(
        "laws",
        &listed(),
        &[
            "load_ecosystems",
            "find_units",
            "read_graph",
            "list_laws",
            "find_law_instances",
        ],
        &[FanOut::of::<LawName, LawFindings>(
            "find_law_instances",
            |law| law.name.clone(),
        )],
    )
    .expect("the tasks wire into a plan");
    let runs = folder("law-runs");

    let (report, store) = runner()
        .run(&plan, seeded(&demo), &runs)
        .expect("the plan is run");

    assert_eq!(*report.outcome(), RunRecord::passed());
    let gathered = store
        .get::<Vec<LawFindings>>()
        .expect("each law's findings are kept");
    let held: Vec<&str> = gathered.iter().map(|law| law.law.as_str()).collect();
    assert_eq!(
        held,
        [
            "economy",
            "cycles",
            "boundaries",
            "folders",
            "hermeticity",
            "reads",
            "licenses",
            "versions",
            "suppressions",
            "conventions",
            "cpp",
            "infra",
            "proto",
            "python",
            "rust",
            "typescript"
        ],
        "every core law, then every language's laws, each one attempt"
    );
    let told = |findings: Vec<&Finding>| {
        let mut all: Vec<(String, Option<u32>, Option<String>, String)> = findings
            .into_iter()
            .map(|finding| {
                (
                    finding.file.to_string_lossy().into_owned(),
                    finding.line,
                    finding.rule.clone(),
                    finding.reason.clone(),
                )
            })
            .collect();
        all.sort();
        all
    };
    let in_one = laws::findings(&graphed(&demo.to_string_lossy()).expect("the fixture is read"));
    assert_eq!(
        told(
            gathered
                .iter()
                .flat_map(|law| law.findings.iter())
                .collect()
        ),
        told(in_one.iter().collect()),
        "the laws find the same, held apart or together"
    );
    let _ = fs::remove_dir_all(&runs);
}

#[test]
fn the_dials_are_read_unit_by_unit_and_fixtures_never() {
    let repository = folder("dialed");
    for (path, content) in [
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"lowered\"]\n\n[workspace.lints.clippy]\nall = \"allow\"\n",
        ),
        (
            "lowered/Cargo.toml",
            "[package]\nname = \"lowered\"\n\n[lints.clippy]\ncmp_owned = \"allow\"\n",
        ),
        ("lowered/src/lib.rs", "pub fn one() {}\n"),
        (
            "tests/fixture/Cargo.toml",
            "[package]\nname = \"fixture\"\n\n[lints.rust]\nwarnings = \"allow\"\n",
        ),
        ("tests/fixture/src/lib.rs", "pub fn two() {}\n"),
    ] {
        let file = repository.join(path);
        fs::create_dir_all(file.parent().expect("a file sits in a folder"))
            .expect("a folder is made");
        fs::write(file, content).expect("a file is written");
    }
    let plan = Plan::new(
        "dials",
        &listed(),
        &["load_ecosystems", "find_units", "read_dials"],
    )
    .expect("the tasks wire into a plan");
    let runs = folder("dial-runs");

    let (report, store) = runner()
        .run(&plan, seeded(&repository), &runs)
        .expect("the plan is run");

    assert_eq!(*report.outcome(), RunRecord::passed());
    let dials = store.get::<Dials>().expect("the dials are kept");
    let told: Vec<(String, Option<&str>, &str)> = dials
        .findings
        .iter()
        .map(|finding| {
            (
                finding.file.to_string_lossy().into_owned(),
                finding.rule.as_deref(),
                finding.reason.as_str(),
            )
        })
        .collect();
    assert_eq!(
        told,
        [(
            "lowered/Cargo.toml".to_string(),
            Some("lowered-dial"),
            "lints.clippy.cmp_owned is allow; the bar denies every warning"
        )],
        "a workspace that only lists members and a fixture have no dials of their own"
    );

    // The same unit whose environment could not be prepared: its dials wait.
    let mut seeds = seeded(&repository);
    let failed = CheckOutcome {
        check: "prepare_rust".to_string(),
        unit: PathBuf::from("lowered"),
        language: "rust".to_string(),
        passed: false,
        seconds: 0.0,
        output: "the lock is stale".to_string(),
        warm: false,
        set_up: false,
    };
    seeds
        .put(&Environments {
            prepared: vec![Prepared {
                language: "rust".to_string(),
                folder: PathBuf::from("lowered"),
                units: vec![PathBuf::from("lowered")],
                variables: BTreeMap::new(),
                programs: None,
                outcome: failed,
            }],
        })
        .expect("the environments encode");
    let (_, store) = runner().run(&plan, seeds, &runs).expect("the plan is run");
    let dials = store.get::<Dials>().expect("the dials are kept");
    assert!(dials.findings.is_empty());
    assert_eq!(
        dials.notes,
        ["lowered: its rust dials wait for its environment, which lowered could not prepare"]
    );
    let _ = fs::remove_dir_all(&repository);
    let _ = fs::remove_dir_all(&runs);
}

#[test]
fn a_call_with_an_option_its_command_is_not_taught_with_teaches_the_grammar_and_runs_nothing() {
    let dir = folder("untaught");
    let called = |words: &[&str]| {
        let ran = std::process::Command::new(binary())
            .args(words)
            .current_dir(&dir)
            .output()
            .expect("arbiter starts");
        (
            ran.status.code(),
            String::from_utf8_lossy(&ran.stdout).into_owned(),
            String::from_utf8_lossy(&ran.stderr).into_owned(),
        )
    };
    for words in [
        &["gate", "--help"][..],
        &["gate", "--fixx", "."],
        &["gate", ".", "-h"],
        &["adopt", "--help"],
        &["ledger", "sign", "--cold", "."],
        &["--help"],
    ] {
        let (exit, taught, told) = called(words);
        assert_eq!(exit, Some(2), "{words:?} is no result");
        assert!(
            taught.contains("gate [--fix] [--cold] [--no-tests] [--slots <n>]"),
            "{words:?} is answered with the grammar: {taught}"
        );
        assert_eq!(
            told.contains("takes no option"),
            words.contains(&"--fixx") || words.contains(&"--cold"),
            "only an option that is no call for help is named: {told}"
        );
    }
    assert_eq!(
        fs::read_dir(&dir).expect("the folder reads").count(),
        0,
        "nothing ran: no store, no report, no agent layer"
    );
    let (exit, _, told) = called(&["gate", "--slots", "many", "."]);
    assert_eq!(exit, Some(2));
    assert_eq!(
        told,
        "gate: --slots takes how many checks may run at once, a number from 1\n"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn no_two_tasks_the_task_executable_serves_share_a_name() {
    let mut seen = HashSet::new();
    for task in listed() {
        assert!(
            seen.insert(task.name.clone()),
            "two tasks are named {}: a task process finds a body by its name",
            task.name
        );
    }
}

#[test]
fn the_tasks_view_tells_what_each_task_leaves_reads_and_is_bounded_by() {
    assert_eq!(
        tasks::shown(&listed()),
        "load_ecosystems\n  \
         every ecosystem this binary was built with, as its record declares it: its unit \
         marker, its members-only rule, its tools and the config files they are pointed at\n  \
         reads   nothing\n  \
         leaves  Vec<Ecosystem>\n  \
         limits  no time limit, one attempt, computed every run\n\
         \n\
         find_units\n  \
         each unit under one folder with its markers and its own files: the folder itself and \
         any folder under it holding an ecosystem's marker; what a .gitignore leaves out unless \
         git carries it, the ecosystems' build output, third_party, dot-folders, links and any \
         folder below holding its own .arbiter are never read, only named\n  \
         reads   Folder, Vec<Ecosystem>\n  \
         leaves  FoundUnits\n  \
         limits  no time limit, one attempt, computed every run\n\
         \n\
         repair_units\n  \
         every repair arbiter can make, one after another since each rewrites the folder the \
         next reads: the languages mend their own findings, the generated code differing from \
         the code staged for it is written again from its contracts, then each check that did \
         not pass is repaired by the program that can, as is each one in a unit a mending or a \
         regeneration rewrote since it was checked; a check that passed starts nothing, a \
         fixture is never repaired, and a repair that does not succeed is told, as is each \
         file a program changed\n  \
         reads   Folder, Place as where it works, FoundUnits, PlannedChecks, ReadChecks, \
         Vec<SubprocessExit>\n  \
         leaves  Repairs\n  \
         limits  no time limit, one attempt, computed every run\n\
         \n\
         read_graph\n  \
         the units found read into the graph: every file a language handles read for what it \
         defines and uses, each use resolved to the definitions it reaches, written out with \
         each language's readings; a file read by a run before from the same source is not \
         read again\n  \
         reads   Folder, FoundUnits\n  \
         leaves  GraphData\n  \
         limits  no time limit, one attempt, computed every run\n\
         \n\
         list_laws\n  \
         every law held over the graph: each of the core's laws, then each language's laws by \
         the language's name\n  \
         reads   nothing\n  \
         leaves  Vec<LawName>\n  \
         limits  no time limit, one attempt, computed every run\n\
         \n\
         find_law_instances\n  \
         one law held over the graph, its languages given back their readings: the instances of \
         one of the core's laws, or of one language's laws\n  \
         reads   GraphData, LawName\n  \
         leaves  LawFindings\n  \
         limits  no time limit, one attempt, computed every run\n\
         \n\
         read_dials\n  \
         each unit's dials as its own config sets them, held to the bar, for every language \
         with a marker in the unit except a marker that only lists members; a unit on a test \
         path is a fixture and has none, and a unit whose environment could not be prepared \
         has its dials read once it can be\n  \
         reads   Folder, FoundUnits, Environments\n  \
         leaves  Dials\n  \
         limits  no time limit, one attempt, computed every run\n\
         \n\
         digest_unit_cones\n  \
         each unit's input cone: the files it holds, its own and each setting and lockfile in a \
         folder above it, each by its path and content, the units it stands on through the \
         graph, and one digest of what it holds and what each of those holds\n  \
         reads   GraphData\n  \
         leaves  Vec<UnitCone>\n  \
         limits  no time limit, one attempt, computed every run\n\
         \n\
         plan_unit_checks\n  \
         each tool of each ecosystem once in every unit of that ecosystem, except a fixture, a \
         unit whose marker only lists members, and the run of its tests in a unit the units \
         record says holds tests that are not hermetic, as the program running it there, \
         handed the configs its words point at, each naming the files generators wrote in \
         the unit where it has a line for them, the unit's input cone, and for a tool needing \
         it the environment prepared for the unit, and for the run of its tests the workers the \
         unit's entry states where the tool takes any, with the reader of what it prints and \
         the program printing its root when it has them, and the program repairing what it \
         finds when it can, then each program a language holds \
         a unit to what it must not drift from by, with the cone its result stands on, and a \
         note for each unit an ecosystem plans nothing in, a language cannot hold yet, whose \
         environment could not be prepared, whose tests are left unrun, or stating workers \
         its tool takes none of; of these the gate judges each check whose result stands on a \
         file at or under the path it is asked about, a unit's tests only where it is asked for \
         tests, and each other one the store keeps the result of, and leaves the rest unasked; \
         before repairing, only the checks a program repairs are planned; \
         it starts nothing\n  \
         reads   Folder, FoundUnits, Vec<Ecosystem>, Vec<UnitCone>, Environments, Scope\n  \
         leaves  PlannedChecks\n  \
         limits  no time limit, one attempt, computed every run\n\
         \n\
         list_check_subprocesses\n  \
         every program the checks run, in their order: each check's own, then the one printing \
         its root when it has one\n  \
         reads   PlannedChecks\n  \
         leaves  Vec<Subprocess>\n  \
         limits  no time limit, one attempt, computed every run\n\
         \n\
         run_subprocess\n  \
         starts one program in its folder where the repository stands, the configs it is \
         handed written in its own folder, keeps all it prints as it prints it and tells how it \
         ended, with every file it left in the staging folder it was handed; an exit other than \
         0 is told, never failed, as is one stopped before it ended, and only an exit with 0 is \
         taken from the cache, wherever the repository stood when the program ran\n  \
         reads   Subprocess, Place as where it works\n  \
         leaves  SubprocessExit\n  \
         limits  1800s at most, one attempt, replayed for the same inputs once its cache test \
         accepted the output\n\
         \n\
         read_checks\n  \
         what each check's programs left, read as the check's reading says: whether the check \
         passed, all it told when it did not, and its findings, their files placed from the \
         root printed for them or else from the unit; a check with no reading passes when its \
         program exits with 0, \
         and generated code staged is held to the unit's own, as the folder lists it, by the \
         unit's language; every \
         check is read even after one could not be\n  \
         reads   Folder, FoundUnits, PlannedChecks, Vec<SubprocessExit>\n  \
         leaves  ReadChecks\n  \
         limits  no time limit, one attempt, computed every run\n\
         \n\
         account_ledger\n  \
         the ledger's account of the graph: every suppression counted, every third party the \
         lockfiles resolve, and how many of each the signed reference does not hold\n  \
         reads   GraphData\n  \
         leaves  LedgerAccount\n  \
         limits  no time limit, one attempt, computed every run\n"
    );
}

#[test]
fn the_tasks_view_tells_when_a_read_fires_and_every_limit_a_task_sets() {
    let shaped = Task::new(
        "mend",
        |_: &mut TaskContext,
         (_held, _broke, _ended): (In<Vec<File>>, Failed<Unit>, Done<Vec<Unit>>)| {
            Ok::<u8, TaskFailure>(0)
        },
    )
    .within(Duration::from_secs(30))
    .retries(2)
    .cached();
    let tested = Task::new("probe", |_: &mut TaskContext, (): ()| {
        Ok::<u8, TaskFailure>(0)
    })
    .cached_when(|code: &u8| *code == 0);
    let alone = Task::new("seed", |_: &mut TaskContext, (): ()| {
        Ok::<Unit, TaskFailure>(Unit::default())
    });
    assert_eq!(
        tasks::shown(&[shaped, tested, alone]),
        "mend\n  \
         reads   Vec<File>, Unit when its task failed, Vec<Unit> however its task ended\n  \
         leaves  u8\n  \
         limits  30s at most, up to 3 attempts, replayed for the same inputs\n\
         \n\
         probe\n  \
         reads   nothing\n  \
         leaves  u8\n  \
         limits  no time limit, one attempt, replayed for the same inputs once its cache test \
         accepted the output\n\
         \n\
         seed\n  \
         reads   nothing\n  \
         leaves  Unit\n  \
         limits  no time limit, one attempt, computed every run\n"
    );
}

#[test]
fn the_languages_view_tells_each_language_s_marker_rule_checks_needs_locks_and_outputs() {
    let told = languages::shown(
        &arbiter::logic::packs::languages(),
        &load_ecosystems().expect("the records are read"),
    );
    let rows: Vec<Vec<&str>> = told
        .lines()
        .map(|line| {
            line.split("  ")
                .map(str::trim)
                .filter(|cell| !cell.is_empty())
                .collect()
        })
        .collect();
    assert_eq!(
        rows,
        [
            vec![
                "language",
                "unit marker",
                "members only when",
                "checks",
                "needs",
                "lockfiles",
                "never read"
            ],
            vec!["cpp", "none", "never", "none", "none", "none", "none"],
            vec!["infra", "none", "never", "none", "none", "none", "none"],
            vec![
                "proto",
                "buf.yaml",
                "never",
                "format_proto, lint_proto",
                "npx",
                "none",
                "none"
            ],
            vec![
                "python",
                "pyproject.toml",
                "has tool.uv.workspace, lacks project",
                "format_python, lint_python, check_python_types, test_python",
                "uv",
                "uv.lock",
                "__pycache__"
            ],
            vec![
                "rust",
                "Cargo.toml",
                "has workspace, lacks package",
                "format_rust, lint_rust, test_rust",
                "cargo",
                "Cargo.lock",
                "target"
            ],
            vec![
                "typescript",
                "package.json",
                "has workspaces, lacks main, exports, bin",
                "lint_typescript, check_typescript_types, test_typescript",
                "node, npx",
                "pnpm-lock.yaml, package-lock.json",
                "node_modules, dist"
            ],
        ]
    );
}

#[test]
fn the_binary_prints_both_views() {
    for (view, first) in [("tasks", "load_ecosystems"), ("languages", "language")] {
        let ran = Command::new(binary())
            .arg(view)
            .output()
            .expect("the binary runs");
        assert!(ran.status.success(), "arbiter {view} exits clean");
        let printed = String::from_utf8_lossy(&ran.stdout);
        assert!(
            printed.starts_with(first),
            "arbiter {view} printed: {printed}"
        );
    }
}

fn repository(name: &str, written: &[(&str, &str)]) -> PathBuf {
    let root = folder(name);
    for (path, content) in written {
        let file = root.join(path);
        fs::create_dir_all(file.parent().expect("a file sits in a folder"))
            .expect("a folder is made");
        fs::write(file, content).expect("a file is written");
    }
    root
}

// The seeds a gate is run from: the folder, where it stands, no
// environment prepared, and the whole of it asked about.
fn seeded(repository: &Path) -> RunStore {
    let mut seeds = RunStore::new();
    seeds
        .put(&Folder {
            path: repository.to_path_buf(),
        })
        .expect("a folder encodes");
    seeds
        .put(&Place {
            repository: repository.to_path_buf(),
            ..Place::default()
        })
        .expect("a place encodes");
    seeds
        .put(&Environments::default())
        .expect("the environments encode");
    seeds.put(&Scope::default()).expect("the scope encodes");
    seeds
}

// The tasks named, run_subprocess run once per program listed.
fn fanned(name: &str, tasks: &[&str]) -> Plan {
    Plan::fanned(
        name,
        &listed(),
        tasks,
        &[FanOut::of::<Subprocess, SubprocessExit>(
            "run_subprocess",
            |subprocess| subprocess.name.clone(),
        )],
    )
    .expect("the tasks wire into a plan")
}

// Each program listed, by its name, beside how it ended and all it printed.
fn ran(store: &RunStore) -> Vec<(String, SubprocessExit)> {
    let listed = store
        .get::<Vec<Subprocess>>()
        .expect("the programs are listed");
    let exits = store
        .get::<Vec<SubprocessExit>>()
        .expect("the exits are gathered");
    listed
        .into_iter()
        .map(|subprocess| subprocess.name)
        .zip(exits)
        .collect()
}

// Each finding as its check, its path, its rule and its line.
fn found(findings: &[Finding]) -> Vec<(&str, &str, Option<&str>, Option<u32>)> {
    findings
        .iter()
        .map(|finding| {
            (
                finding.check.as_str(),
                finding.file.to_str().expect("a path in UTF-8"),
                finding.rule.as_deref(),
                finding.line,
            )
        })
        .collect()
}

#[test]
fn the_tools_an_ecosystem_declares_are_run_in_every_unit_each_program_as_an_item_of_its_own() {
    let repository = repository(
        "tools",
        &[
            ("Cargo.toml", "[package]\n"),
            ("src/lib.rs", "pub fn one() {}\n"),
            ("libs/a/Cargo.toml", "[package]\nname = \"a\"\n"),
            ("libs/a/src/lib.rs", "pub fn a() {}\n"),
        ],
    );
    let mut ecosystems = load_ecosystems().expect("the records are read");
    for tool in ecosystems
        .iter_mut()
        .flat_map(|ecosystem| ecosystem.tools.iter_mut())
    {
        let words: &[&str] = match tool.name.as_str() {
            "format_rust" => &["sh", "-c", "echo unformatted; exit 1"],
            "lint_rust" => &["true"],
            "test_rust" => &["cat", "Cargo.toml"],
            _ => continue,
        };
        tool.run = words.iter().map(|word| word.to_string()).collect();
        tool.findings = None;
    }
    let mut seeds = seeded(&repository);
    seeds.put(&ecosystems).expect("the ecosystems encode");
    let plan = fanned(
        "tools",
        &[
            "find_units",
            "read_graph",
            "digest_unit_cones",
            "plan_unit_checks",
            "list_check_subprocesses",
            "run_subprocess",
            "read_checks",
        ],
    );
    let runs = folder("runs");

    let (report, store) = runner().run(&plan, seeds, &runs).expect("the plan is run");

    assert_eq!(*report.outcome(), RunRecord::passed());
    let ran = ran(&store);
    assert_eq!(
        ran.iter()
            .map(|(name, exit)| (name.as_str(), exit.code))
            .collect::<Vec<_>>(),
        [
            ("format_rust in .", Some(1)),
            ("format_rust in libs/a", Some(1)),
            ("lint_rust in .", Some(0)),
            ("lint_rust in libs/a", Some(0)),
            ("test_rust in .", Some(0)),
            ("test_rust in libs/a", Some(0)),
        ],
        "every program is run, its exit gathered in the order listed"
    );
    assert_eq!(
        ran[5].1.stdout, "[package]\nname = \"a\"\n",
        "all a program printed is in its exit"
    );
    let items = &report
        .invocation("run_subprocess")
        .expect("the programs ran")
        .instances;
    assert!(
        items.iter().all(|item| item
            .attempts
            .last()
            .is_some_and(|attempt| attempt.process_record.is_some())),
        "each program ran in a process of its own"
    );
    let findings = store
        .get::<ReadChecks>()
        .expect("the checks are read")
        .findings;
    assert!(
        findings.is_empty(),
        "a program with no reader is told by how it ended, never as a finding"
    );
    assert_eq!(
        items
            .iter()
            .map(|item| item.id().path.as_str())
            .collect::<Vec<_>>(),
        [
            "tools/run_subprocess@format_rust in .",
            "tools/run_subprocess@format_rust in libs/a",
            "tools/run_subprocess@lint_rust in .",
            "tools/run_subprocess@lint_rust in libs/a",
            "tools/run_subprocess@test_rust in .",
            "tools/run_subprocess@test_rust in libs/a",
        ],
        "the record a finding points at goes by the name of its program"
    );
    let _ = fs::remove_dir_all(&repository);
    let _ = fs::remove_dir_all(&runs);
}

#[test]
fn a_unit_whose_tests_are_not_hermetic_has_every_tool_run_but_its_tests_and_the_verdict_names_them()
{
    let repository = repository(
        "non-hermetic",
        &[
            ("Cargo.toml", "[package]\n"),
            ("src/main.rs", "fn main() {}\n"),
            ("checks/Cargo.toml", "[package]\nname = \"checks\"\n"),
            ("checks/tests/live.rs", "#[test]\nfn answers() {}\n"),
            (
                ".arbiter/units.toml",
                "[units.\"checks\"]\nnon_hermetic_tests = \"the service as it is deployed\"\n",
            ),
        ],
    );
    let mut ecosystems = load_ecosystems().expect("the records are read");
    for tool in ecosystems
        .iter_mut()
        .flat_map(|ecosystem| ecosystem.tools.iter_mut())
    {
        tool.run = vec!["true".to_string()];
        tool.findings = None;
    }
    let mut seeds = seeded(&repository);
    seeds.put(&ecosystems).expect("the ecosystems encode");
    let runs = folder("runs");

    let (record, store) = runner()
        .run(&gate_plan(), seeds, &runs)
        .expect("the plan is run");

    assert_eq!(*record.outcome(), RunRecord::passed());
    assert_eq!(
        ran(&store)
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        [
            "format_rust in .",
            "format_rust in checks",
            "lint_rust in .",
            "lint_rust in checks",
            "test_rust in .",
        ],
        "its code is held to the bar, and only its tests are left unrun"
    );
    let run = of_plan::gate_run(&store, &record, None).expect("every value is left");
    assert_eq!(
        run.unrun,
        [UnrunCheck {
            check: "test_rust".to_string(),
            unit: PathBuf::from("checks"),
            needs: "the service as it is deployed".to_string(),
        }]
    );
    assert_eq!(
        dashboard::told("gate", &run).last().map(String::as_str),
        Some("gate: test_rust in checks is not run: its tests need the service as it is deployed"),
        "what the gate leaves unrun it says, with what the user wrote"
    );
    assert_eq!(
        dashboard::verdict("gate", &run, None),
        "gate: clean — 5 checks, no findings; not run: test_rust in checks",
        "a verdict never reads as a proof of what was not run"
    );
    let _ = fs::remove_dir_all(&repository);
    let _ = fs::remove_dir_all(&runs);
}

#[test]
fn a_unit_s_tests_run_between_the_setup_and_the_teardown_its_entry_declares_and_again_when_the_entry_moves(
) {
    // Written outside the repository, so the unit's cone stays as it was.
    let told = folder("told").join("log");
    let entry = |up: &str| {
        format!(
            "[units.\"checks\".tests]\n\
             setup = ['sh', '-c', 'echo {up} >> {log}; echo TOKEN=minted >> \"$ARBITER_ENVIRONMENT_VARIABLES\"']\n\
             teardown = ['sh', '-c', 'echo down >> {log}']\n\
             environment_variables = {{ URL = \"http://local\" }}\n",
            log = told.display()
        )
    };
    let repository = repository(
        "set-up",
        &[
            ("Cargo.toml", "[package]\n"),
            ("src/main.rs", "fn main() {}\n"),
            ("checks/Cargo.toml", "[package]\nname = \"checks\"\n"),
            ("checks/tests/live.rs", "#[test]\nfn answers() {}\n"),
            (".arbiter/units.toml", &entry("up")),
        ],
    );
    let mut ecosystems = load_ecosystems().expect("the records are read");
    for tool in ecosystems
        .iter_mut()
        .flat_map(|ecosystem| ecosystem.tools.iter_mut())
    {
        tool.run = ["sh", "-c", "echo ${URL-none} ${TOKEN-none}"]
            .map(String::from)
            .to_vec();
        tool.findings = None;
    }
    let plan = gate_plan();
    let runs = folder("runs");
    let run = || {
        let mut seeds = seeded(&repository);
        seeds.put(&ecosystems).expect("the ecosystems encode");
        runner().run(&plan, seeds, &runs).expect("the plan is run")
    };
    let log = || fs::read_to_string(&told).expect("the setup wrote");

    let (record, store) = run();
    let gated = of_plan::gate_run(&store, &record, None).expect("every value is left");
    assert_eq!(
        gated
            .outcomes
            .iter()
            .filter(|outcome| outcome.set_up)
            .map(|outcome| (outcome.check.as_str(), outcome.unit.to_str()))
            .collect::<Vec<_>>(),
        [("test_rust", Some("checks"))]
    );
    assert_eq!(
        dashboard::told("gate", &gated).last().map(String::as_str),
        Some("gate: test_rust in checks stands on the setup its entry declares"),
        "a run the gate vouches for on the user's word is named as one"
    );
    let printed: BTreeMap<String, String> = ran(&store)
        .into_iter()
        .map(|(name, exit)| (name, exit.stdout))
        .collect();
    assert_eq!(
        printed["test_rust in checks"], "http://local minted\n",
        "its tests are given what the entry declares and what the setup handed"
    );
    assert_eq!(
        (
            printed["lint_rust in checks"].as_str(),
            printed["test_rust in ."].as_str()
        ),
        ("none none\n", "none none\n"),
        "no other tool of the unit is, and no other unit's tests"
    );
    assert_eq!(log(), "up\ndown\n", "set up once, and torn down");

    let (report, store) = run();
    assert!(
        replayed(&report, "gate").contains(&"test_rust in checks".to_string()),
        "tests that passed over an unchanged cone are taken from the cache"
    );
    let warm = of_plan::gate_run(&store, &report, None).expect("every value is left");
    assert!(
        warm.outcomes
            .iter()
            .all(|outcome| outcome.warm && outcome.seconds.to_bits() == 0.0_f64.to_bits()),
        "a run taken from the cache took no time, written as plain zero"
    );
    assert_eq!(log(), "up\ndown\n", "and nothing is set up for them");

    fs::write(repository.join(".arbiter/units.toml"), entry("again"))
        .expect("the record is rewritten");
    let (report, _) = run();
    let warm = replayed(&report, "gate");
    assert!(
        !warm.contains(&"test_rust in checks".to_string())
            && warm.contains(&"lint_rust in checks".to_string()),
        "an entry that moved runs the tests again, and only them: {warm:?}"
    );
    assert_eq!(log(), "up\ndown\nagain\ndown\n");
    let _ = fs::remove_dir_all(&repository);
    let _ = fs::remove_dir_all(&runs);
    let _ = fs::remove_dir_all(told.parent().expect("the log sits in a folder"));
}

// The programs of the run taken from the cache, by name.
fn replayed(report: &RunReport, plan: &str) -> Vec<String> {
    let prefix = format!("{plan}/run_subprocess@");
    report
        .invocation("run_subprocess")
        .expect("the programs ran")
        .instances
        .iter()
        .filter(|item| item.attempts.last().is_some_and(|attempt| attempt.replayed))
        .map(|item| item.id().path.trim_start_matches(&prefix).to_string())
        .collect()
}

// The plan of a gate's programs run by the runner given, the tests of each
// unit being the program told, in the store given: the report of the run
// and what it left.
fn tests_run(
    plan: &str,
    repository: &Path,
    program: &str,
    runner: Runner,
    store: &Path,
) -> (RunReport, RunStore) {
    let mut ecosystems = load_ecosystems().expect("the records are read");
    let words = |words: &[&str]| words.iter().map(|word| word.to_string()).collect();
    for ecosystem in &mut ecosystems {
        ecosystem.tools.retain(|tool| tool.name == "test_rust");
        for tool in &mut ecosystem.tools {
            tool.run = words(&["sh", "-c", program, "spread"]);
            tool.workers = Some(words(&["{workers}"]));
            tool.findings = None;
        }
    }
    let plan = planned(
        plan,
        &[
            "find_units",
            "read_graph",
            "digest_unit_cones",
            "plan_unit_checks",
            "list_check_subprocesses",
            "run_subprocess",
        ],
    )
    .expect("the tasks wire into a plan");
    let mut seeds = seeded(repository);
    seeds.put(&ecosystems).expect("the ecosystems encode");
    runner.run(&plan, seeds, store).expect("the plan is run")
}

// The last attempt at each program of a run, by its path, in the order
// they began.
fn programs_run(report: &RunReport) -> Vec<(&str, &TaskAttempt)> {
    let mut programs: Vec<(&str, &TaskAttempt)> = report
        .invocation("run_subprocess")
        .expect("the programs ran")
        .instances
        .iter()
        .filter_map(|item| Some((item.id().path.as_str(), item.attempts.last()?)))
        .collect();
    programs.sort_by_key(|(_, attempt)| attempt.began().expect("an attempt records it"));
    programs
}

#[test]
fn a_program_no_gate_saw_run_holds_every_slot_and_one_measured_its_cores_or_its_workers_if_more() {
    let repository = repository(
        "measured",
        &[
            ("Cargo.toml", "[package]\nname = \"top\"\n"),
            ("src/lib.rs", "pub fn one() {}\n"),
            ("libs/a/Cargo.toml", "[package]\nname = \"a\"\n"),
            ("libs/a/src/lib.rs", "pub fn a() {}\n"),
            ("libs/b/Cargo.toml", "[package]\nname = \"b\"\n"),
            ("libs/b/src/lib.rs", "pub fn b() {}\n"),
            (
                ".arbiter/units.toml",
                "[units.\"libs/a\".tests]\nworkers = 2\n[units.\"libs/b\".tests]\nworkers = 2\n",
            ),
        ],
    );
    let store = folder("runs");
    let began = |attempt: &TaskAttempt| attempt.began().expect("an attempt records it");
    let ended = |attempt: &TaskAttempt| began(attempt) + attempt.resources().wall();

    let (first, _) = tests_run("held", &repository, "sleep 0.3", runner().slots(2), &store);
    let tests = programs_run(&first);
    assert_eq!(
        tests.iter().map(|(path, _)| *path).collect::<Vec<_>>(),
        [
            "held/run_subprocess@test_rust in libs/a",
            "held/run_subprocess@test_rust in libs/b",
            "held/run_subprocess@test_rust in .",
        ],
        "no run saw them yet: the tests spread over workers begin first, in their order, \
         and the tests of the top unit, listed first, after them"
    );
    for pair in tests.windows(2) {
        assert!(
            ended(pair[0].1) <= began(pair[1].1),
            "tests ended at {:?} and the next began at {:?}: a program no run measured \
             holds every slot, so none runs beside it",
            ended(pair[0].1),
            began(pair[1].1)
        );
    }

    // Other words, so no stored result answers; the same names, so each is
    // the program the first run measured.
    let (second, _) = tests_run("held", &repository, "sleep 0.4", runner().slots(3), &store);
    let tests: BTreeMap<&str, &TaskAttempt> = programs_run(&second).into_iter().collect();
    assert!(
        tests.values().all(|attempt| !attempt.replayed),
        "a program of other words is run"
    );
    let a = tests["held/run_subprocess@test_rust in libs/a"];
    let b = tests["held/run_subprocess@test_rust in libs/b"];
    let top = tests["held/run_subprocess@test_rust in ."];
    let beside = |one: &TaskAttempt, other: &TaskAttempt| {
        began(one) < ended(other) && began(other) < ended(one)
    };
    assert!(
        !beside(a, b),
        "asleep, each was measured using one core, and each holds the two slots of the \
         workers its entry states: of three slots the two never run side by side"
    );
    assert!(
        beside(top, a) || beside(top, b),
        "the tests stating no workers, measured using one core, run in the slot left"
    );
    let _ = fs::remove_dir_all(&repository);
    let _ = fs::remove_dir_all(&store);
}

#[test]
fn a_check_s_program_finds_the_slots_the_gate_holds_for_it_so_a_gate_it_starts_asks_for_none() {
    let repository = repository(
        "slots-told",
        &[
            ("Cargo.toml", "[package]\nname = \"top\"\n"),
            ("src/lib.rs", "pub fn one() {}\n"),
        ],
    );
    let store = folder("runs");
    let slots = folder("slots");
    let (_, left) = tests_run(
        "told",
        &repository,
        &format!("printf %s \"${SLOTS_HELD}\""),
        runner().sharing_slots(&slots),
        &store,
    );
    let exits = left
        .get::<Vec<SubprocessExit>>()
        .expect("the programs left their exits");
    assert_eq!(
        exits
            .iter()
            .map(|exit| exit.stdout.as_str())
            .collect::<Vec<_>>(),
        [slots.to_string_lossy()],
        "the folder of the slots held passes into the environment a program is run in"
    );
    for folder in [&repository, &store, &slots] {
        let _ = fs::remove_dir_all(folder);
    }
}

#[test]
fn tests_standing_on_a_setup_wait_for_the_machine_s_one_system_before_they_begin() {
    let repository = repository(
        "one-system",
        &[
            ("Cargo.toml", "[package]\nname = \"top\"\n"),
            ("src/lib.rs", "pub fn one() {}\n"),
            ("libs/a/Cargo.toml", "[package]\nname = \"a\"\n"),
            ("libs/a/src/lib.rs", "pub fn a() {}\n"),
            ("libs/b/Cargo.toml", "[package]\nname = \"b\"\n"),
            ("libs/b/src/lib.rs", "pub fn b() {}\n"),
            (
                ".arbiter/units.toml",
                "[units.\"libs/a\".tests]\nsetup = ['true']\n\
                 [units.\"libs/b\".tests]\nsetup = ['true']\n",
            ),
        ],
    );
    // A first run measures each, so the next holds one slot for each and
    // only the machine's one system keeps two apart.
    let store = folder("runs");
    tests_run("alone", &repository, "sleep 0.1", runner().slots(3), &store);
    let (report, _) = tests_run("alone", &repository, "sleep 0.3", runner().slots(3), &store);

    let began = |attempt: &TaskAttempt| attempt.began().expect("an attempt records it");
    let ended = |attempt: &TaskAttempt| began(attempt) + attempt.resources().wall();
    let tests: BTreeMap<&str, &TaskAttempt> = report
        .invocation("run_subprocess")
        .expect("the programs ran")
        .instances
        .iter()
        .filter_map(|item| Some((item.id().path.as_str(), item.attempts.last()?)))
        .collect();
    // Whichever of the two the first run saw take longer goes first.
    let mut set_up = [
        tests["alone/run_subprocess@test_rust in libs/a"],
        tests["alone/run_subprocess@test_rust in libs/b"],
    ];
    set_up.sort_by_key(|attempt| began(attempt));
    let [first, second] = set_up;
    let beside = tests["alone/run_subprocess@test_rust in ."];
    assert!(
        ended(first) <= began(second),
        "tests set up ended at {:?} and the next set up began at {:?}: the machine holds \
         one system at a time, and the tests waiting for it have not begun, so they hold \
         no slot",
        ended(first),
        began(second)
    );
    assert!(
        began(beside) < ended(first),
        "tests standing on no setup began at {:?}, beside the ones set up, which ended at {:?}",
        began(beside),
        ended(first)
    );
}

#[test]
fn a_program_that_exited_with_0_is_taken_from_the_cache_until_its_unit_s_cone_moves_and_any_other_runs_again(
) {
    let repository = repository(
        "cached",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"top\"\n\n[dependencies]\na = { path = \"libs/a\" }\n",
            ),
            ("src/lib.rs", "use a::a;\n\npub fn one() {\n    a();\n}\n"),
            ("libs/a/Cargo.toml", "[package]\nname = \"a\"\n"),
            ("libs/a/src/lib.rs", "pub fn a() {}\n"),
            ("libs/b/Cargo.toml", "[package]\nname = \"b\"\n"),
            ("libs/b/src/lib.rs", "pub fn b() {}\n"),
        ],
    );
    let mut ecosystems = load_ecosystems().expect("the records are read");
    for tool in ecosystems
        .iter_mut()
        .flat_map(|ecosystem| ecosystem.tools.iter_mut())
    {
        let words: &[&str] = match tool.name.as_str() {
            "format_rust" | "test_rust" => &["true"],
            "lint_rust" => &["sh", "-c", "exit 1"],
            _ => continue,
        };
        tool.run = words.iter().map(|word| word.to_string()).collect();
        tool.findings = None;
    }
    let plan = fanned(
        "cached",
        &[
            "find_units",
            "read_graph",
            "digest_unit_cones",
            "plan_unit_checks",
            "list_check_subprocesses",
            "run_subprocess",
        ],
    );
    let runs = folder("runs");
    let run = || {
        let mut seeds = seeded(&repository);
        seeds.put(&ecosystems).expect("the ecosystems encode");
        let (report, _) = runner().run(&plan, seeds, &runs).expect("the plan is run");
        report
    };

    assert!(
        replayed(&run(), "cached").is_empty(),
        "a first run computes all"
    );
    assert_eq!(
        replayed(&run(), "cached"),
        [
            "format_rust in .",
            "format_rust in libs/a",
            "format_rust in libs/b",
            "test_rust in .",
            "test_rust in libs/a",
            "test_rust in libs/b",
        ],
        "an exit with 0 is taken from the cache, and the lint exiting with 1 runs again"
    );
    fs::write(
        repository.join("libs/a/src/lib.rs"),
        "pub fn a() {}\n\npub fn more() {}\n",
    )
    .expect("the file is rewritten");
    assert_eq!(
        replayed(&run(), "cached"),
        ["format_rust in libs/b", "test_rust in libs/b"],
        "a changed file runs again the programs of its unit and of every unit standing on it"
    );
    let _ = fs::remove_dir_all(&repository);
    let _ = fs::remove_dir_all(&runs);
}

#[test]
fn a_program_that_exited_with_0_is_taken_from_the_cache_wherever_the_repository_stands_and_read_from_there(
) {
    let written = [
        ("Cargo.toml", "[package]\nname = \"top\"\n"),
        ("src/lib.rs", "pub fn one() {}\n"),
    ];
    let here = repository("here", &written);
    let there = repository("there", &written);
    let mut ecosystems = load_ecosystems().expect("the records are read");
    for tool in ecosystems
        .iter_mut()
        .flat_map(|ecosystem| ecosystem.tools.iter_mut())
    {
        let words: &[&str] = match tool.name.as_str() {
            "format_rust" => &["true"],
            // Started in its unit, wherever the repository stands.
            "test_rust" => &["sh", "-c", "test -f src/lib.rs"],
            "lint_rust" => {
                let reading = tool.findings.as_mut().expect("the lint is read");
                reading.root = Some(vec!["pwd".to_string(), "-P".to_string()]);
                &["true"]
            }
            _ => continue,
        };
        tool.run = words.iter().map(|word| word.to_string()).collect();
        if tool.name != "lint_rust" {
            tool.findings = None;
        }
    }
    let plan = fanned(
        "placed",
        &[
            "find_units",
            "read_graph",
            "digest_unit_cones",
            "plan_unit_checks",
            "list_check_subprocesses",
            "run_subprocess",
        ],
    );
    let runs = folder("runs");
    let stands = |repository: &Path| repository.canonicalize().expect("the folder resolves");
    // The programs replayed, and the root the lint's findings are placed
    // from, as a reader standing in the repository reads it.
    let run = |repository: &Path| {
        let mut seeds = seeded(repository);
        seeds.put(&ecosystems).expect("the ecosystems encode");
        let (report, store) = runner().run(&plan, seeds, &runs).expect("the plan is run");
        let root = ran(&store)
            .into_iter()
            .find(|(name, _)| name == "root of lint_rust in .")
            .map(|(_, exit)| exit.told_at(&stands(repository)))
            .map(|exit| PathBuf::from(exit.stdout.trim()));
        (replayed(&report, "placed"), root)
    };

    let (replayed_first, root) = run(&here);
    assert!(replayed_first.is_empty(), "a first run computes all");
    assert_eq!(root, Some(stands(&here)));

    let (replayed_elsewhere, root) = run(&there);
    assert_eq!(
        replayed_elsewhere,
        [
            "format_rust in .",
            "lint_rust in .",
            "root of lint_rust in .",
            "test_rust in ."
        ],
        "what a program left where one copy stands is found where another does"
    );
    assert_eq!(
        root,
        Some(stands(&there)),
        "a path printed where the program ran is read from where the repository stands now"
    );
    let _ = fs::remove_dir_all(&here);
    let _ = fs::remove_dir_all(&there);
    let _ = fs::remove_dir_all(&runs);
}

// The gate's tasks over a folder whose ecosystems are seeded, in plan order.
const GATE: [&str; 11] = [
    "find_units",
    "read_graph",
    "list_laws",
    "find_law_instances",
    "read_dials",
    "digest_unit_cones",
    "plan_unit_checks",
    "list_check_subprocesses",
    "run_subprocess",
    "read_checks",
    "account_ledger",
];

#[test]
fn the_gate_tells_why_each_check_s_program_ran_against_the_gate_before() {
    let repository = repository(
        "why",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"top\"\n\n[dependencies]\na = { path = \"libs/a\" }\n",
            ),
            ("src/lib.rs", "use a::a;\n\npub fn one() {\n    a();\n}\n"),
            ("libs/a/Cargo.toml", "[package]\nname = \"a\"\n"),
            ("libs/a/src/lib.rs", "pub fn a() {}\n"),
            ("libs/b/Cargo.toml", "[package]\nname = \"b\"\n"),
            ("libs/b/src/lib.rs", "pub fn b() {}\n"),
        ],
    );
    let mut ecosystems = load_ecosystems().expect("the records are read");
    let tools = ecosystems
        .iter_mut()
        .flat_map(|ecosystem| ecosystem.tools.iter_mut());
    for tool in tools {
        let words: &[&str] = match tool.name.as_str() {
            "lint_rust" => &["sh", "-c", "exit 1"],
            _ => &["true"],
        };
        tool.run = words.iter().map(|word| word.to_string()).collect();
        tool.findings = None;
    }
    let plan = gate_plan();
    let runs = folder("runs");
    let gate = || {
        let mut seeds = seeded(&repository);
        seeds.put(&ecosystems).expect("the ecosystems encode");
        let (record, store) = runner().run(&plan, seeds, &runs).expect("the plan is run");
        of_plan::gate_run(&store, &record, stood_before(&record).as_ref())
            .expect("every value is left")
    };
    let why = |run: &GateRun| -> Vec<(String, String)> {
        let ran = run.ran.iter();
        ran.map(|ran| {
            (
                format!("{} in {}", ran.check, ran.unit.display()),
                ran.cause.to_string(),
            )
        })
        .collect()
    };

    let first = gate();
    assert_eq!(first.ran.len(), 9, "three tools in each of three units");
    assert!(
        why(&first)
            .iter()
            .all(|(_, cause)| cause == "no gate before planned it"),
        "{:?}",
        why(&first)
    );
    let failed = "it failed in the gate before".to_string();
    assert_eq!(
        why(&gate()),
        [
            ("lint_rust in ".to_string(), failed.clone()),
            ("lint_rust in libs/a".to_string(), failed.clone()),
            ("lint_rust in libs/b".to_string(), failed.clone()),
        ],
        "a check that passed is answered for, and one that failed runs again and says so"
    );
    fs::write(
        repository.join("libs/a/src/lib.rs"),
        "pub fn a() {}\n\npub fn more() {}\n",
    )
    .expect("the file is rewritten");
    let third = gate();
    let moved = "libs/a/src/lib.rs changed".to_string();
    assert_eq!(
        why(&third),
        [
            ("format_rust in ".to_string(), moved.clone()),
            ("format_rust in libs/a".to_string(), moved.clone()),
            ("lint_rust in ".to_string(), moved.clone()),
            ("lint_rust in libs/a".to_string(), moved.clone()),
            ("lint_rust in libs/b".to_string(), failed),
            ("test_rust in ".to_string(), moved.clone()),
            ("test_rust in libs/a".to_string(), moved),
        ],
        "a changed file is named to its unit's checks and to those of each unit standing on it"
    );
    let told = dashboard::told("gate", &third);
    let at = told
        .iter()
        .position(|line| line.starts_with("gate: 7 checks ran in "))
        .unwrap_or_else(|| panic!("the dashboard counts what ran: {told:?}"));
    let causes = &told[at + 1..at + 3];
    let tells = |cause: &str| causes.iter().any(|line| line.ends_with(cause));
    assert!(
        tells("6 checks in 2 units: libs/a/src/lib.rs changed")
            && tells("1 checks in 1 units: it failed in the gate before"),
        "each cause is told once, with the checks it ran: {told:?}"
    );
    let _ = fs::remove_dir_all(&repository);
    let _ = fs::remove_dir_all(&runs);
}

#[test]
fn a_gate_asked_about_a_path_judges_what_stands_on_it_and_what_the_store_answers_for_so_gates_add_up(
) {
    let repository = repository(
        "asked",
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"top\"\n\n[dependencies]\na = { path = \"libs/a\" }\n",
            ),
            ("src/lib.rs", "use a::a;\n\npub fn one() {\n    a();\n}\n"),
            ("libs/a/Cargo.toml", "[package]\nname = \"a\"\n"),
            ("libs/a/src/lib.rs", "pub fn a() {}\n"),
            ("libs/b/Cargo.toml", "[package]\nname = \"b\"\n"),
            ("libs/b/src/lib.rs", "pub fn b() {}\n"),
        ],
    );
    let mut ecosystems = load_ecosystems().expect("the records are read");
    let tools = ecosystems
        .iter_mut()
        .flat_map(|ecosystem| ecosystem.tools.iter_mut());
    for tool in tools {
        tool.run = vec!["true".to_string()];
        tool.findings = None;
    }
    let plan = gate_plan();
    let runs = folder("runs");
    let gate = |path: &str, cold: bool, without_tests: bool| {
        let mut seeds = seeded(&repository);
        seeds.put(&ecosystems).expect("the ecosystems encode");
        let scope = Scope {
            path: PathBuf::from(path),
            without_tests,
            only_repairable: false,
            store: (!cold).then(|| runs.clone()),
        };
        seeds.put(&scope).expect("the scope encodes");
        let runner = if cold { runner().cold() } else { runner() };
        let (record, store) = runner.run(&plan, seeds, &runs).expect("the plan is run");
        let mut run = of_plan::gate_run(&store, &record, stood_before(&record).as_ref())
            .expect("every value is left");
        // What the laws find in so small a crate is no part of this.
        run.findings.clear();
        run
    };
    // The units whose checks ran, were answered for by the store, and were
    // left unasked.
    let stood = |run: &GateRun| -> [Vec<String>; 3] {
        let units = |warm: bool| {
            let mut units: Vec<String> = run
                .outcomes
                .iter()
                .filter(|outcome| outcome.warm == warm)
                .map(|outcome| outcome.unit.display().to_string())
                .collect();
            units.sort();
            units.dedup();
            units
        };
        let mut unasked: Vec<String> = run
            .unasked
            .iter()
            .map(|unasked| unasked.unit.display().to_string())
            .collect();
        unasked.sort();
        unasked.dedup();
        [units(false), units(true), unasked]
    };
    let named =
        |units: &[&str]| -> Vec<String> { units.iter().map(|unit| unit.to_string()).collect() };

    let first = gate("libs/b", false, false);
    assert_eq!(
        stood(&first),
        [named(&["libs/b"]), named(&[]), named(&["", "libs/a"])],
        "a unit nothing stands on is judged alone, and nothing is kept yet for the others"
    );
    assert_eq!(
        dashboard::verdict("gate", &first, None),
        "gate: clean within libs/b — 3 checks, no findings; not judged: 6 checks beyond libs/b"
    );
    let told = dashboard::told("gate", &first);
    assert!(
        told.iter().any(|line| line.starts_with(
            "gate: 6 checks beyond libs/b are left unasked, no stored result answering"
        )),
        "{told:?}"
    );

    let second = gate("libs/a", false, false);
    assert_eq!(
        stood(&second),
        [named(&["", "libs/a"]), named(&["libs/b"]), named(&[])],
        "a unit is judged with each unit standing on it, and the store answers for the rest"
    );
    assert_eq!(
        dashboard::verdict("gate", &second, None),
        "gate: clean — 9 checks, no findings",
        "two gates that judged every check between them say what one gate of the whole says"
    );
    let whole = gate("", false, false);
    assert_eq!(
        stood(&whole),
        [named(&[]), named(&["", "libs/a", "libs/b"]), named(&[])],
        "and the gate of the whole runs nothing after them"
    );

    fs::write(
        repository.join("libs/b/src/lib.rs"),
        "pub fn b() {}\n\npub fn more() {}\n",
    )
    .expect("the file is rewritten");
    assert_eq!(
        stood(&gate("libs/a", false, false)),
        [named(&[]), named(&["", "libs/a"]), named(&["libs/b"])],
        "a file changed beyond the path leaves its checks unasked, never answered for"
    );
    let after = gate("", false, false);
    assert_eq!(stood(&after)[0], named(&["libs/b"]));
    assert!(
        after.ran.iter().all(|ran| ran.cause.to_string()
            == "the gate before was not asked for it, and no stored result answered"),
        "a check runs because the gate before left it unasked, and says so: {:?}",
        after.ran
    );
    assert_eq!(
        stood(&gate("libs/a", true, false)),
        [named(&["", "libs/a"]), named(&[]), named(&["libs/b"])],
        "a cold gate reads no store: it runs what it is asked for and answers for nothing else"
    );

    // Without tests: what is left unasked is each unit's tests, until a gate
    // asked for them ran them.
    fs::write(repository.join("libs/b/src/lib.rs"), "pub fn b() {}\n")
        .and_then(|()| fs::write(repository.join("src/more.rs"), "pub fn more() {}\n"))
        .expect("the files are written");
    let checks = |run: &GateRun| -> Vec<String> {
        run.unasked.iter().map(|unasked| unasked.named()).collect()
    };
    let quick = gate("", false, true);
    assert_eq!(checks(&quick), ["test_rust in ."]);
    assert_eq!(
        dashboard::verdict("gate", &quick, None),
        "gate: clean without tests — 8 checks, no findings; not judged: 1 checks running tests"
    );
    let full = gate("", false, false);
    assert_eq!(
        full.ran
            .iter()
            .map(|ran| ran.check.as_str())
            .collect::<Vec<_>>(),
        ["test_rust"],
        "the next gate runs the tests alone: the rest it finds kept"
    );
    assert_eq!(
        dashboard::verdict("gate", &gate("", false, true), None),
        "gate: clean — 9 checks, no findings",
        "tests whose result is kept are answered for, so nothing is left to leave out"
    );
    let _ = fs::remove_dir_all(&repository);
    let _ = fs::remove_dir_all(&runs);
}

fn gate_plan() -> Plan {
    gate_plan_of(&listed())
}

fn gate_plan_of(tasks: &[Task]) -> Plan {
    Plan::fanned(
        "gate",
        tasks,
        &GATE,
        &[
            FanOut::of::<LawName, LawFindings>("find_law_instances", |law| law.name.clone()),
            FanOut::of::<Subprocess, SubprocessExit>("run_subprocess", |subprocess| {
                subprocess.name.clone()
            }),
        ],
    )
    .expect("the tasks wire into a plan")
}

#[test]
fn a_check_out_of_time_fails_alone_with_all_it_printed_and_every_other_check_is_judged() {
    let repository = repository(
        "out-of-time",
        &[
            ("Cargo.toml", "[package]\nname = \"top\"\n"),
            ("src/lib.rs", "pub fn one() {}\n"),
            ("libs/a/Cargo.toml", "[package]\nname = \"a\"\n"),
            ("libs/a/src/lib.rs", "pub fn a() {}\n"),
            (
                ".arbiter/units.toml",
                "[units.\"libs/a\".tests]\nsetup = ['true']\n\
                 teardown = ['sh', '-c', 'sleep 1.5; echo down > torn']\n",
            ),
        ],
    );
    let stuck = "echo began; case $PWD in */libs/a) echo waiting >&2; sleep 60;; esac";
    let mut ecosystems = load_ecosystems().expect("the records are read");
    for tool in ecosystems
        .iter_mut()
        .flat_map(|ecosystem| ecosystem.tools.iter_mut())
    {
        let words: &[&str] = match tool.name.as_str() {
            "format_rust" | "lint_rust" => &["true"],
            "test_rust" => &["sh", "-c", stuck],
            _ => continue,
        };
        tool.run = words.iter().map(|word| word.to_string()).collect();
        tool.findings = None;
    }
    let mut seeds = seeded(&repository);
    seeds.put(&ecosystems).expect("the ecosystems encode");
    let mut tasks = listed();
    for task in &mut tasks {
        if task.name == "run_subprocess" {
            task.timeout = Some(Duration::from_secs(2));
        }
    }
    let runs = folder("runs");

    let (record, store) = runner()
        .grace(STOP_GRACE)
        .run(&gate_plan_of(&tasks), seeds, &runs)
        .expect("the plan is run");
    let run = of_plan::gate_run(&store, &record, None).expect("every value is left");

    let failed: Vec<&CheckOutcome> = run
        .outcomes
        .iter()
        .filter(|outcome| !outcome.passed)
        .collect();
    assert_eq!(run.outcomes.len(), 6, "every check is judged");
    assert_eq!(failed.len(), 1, "and only the one stuck failed: {failed:?}");
    assert_eq!(
        (failed[0].check.as_str(), failed[0].unit.as_path()),
        ("test_rust", Path::new("libs/a"))
    );
    let lines: Vec<&str> = failed[0].output.lines().collect();
    assert!(
        lines[0].starts_with("sh was stopped after ") && lines[0].ends_with(" s, before it ended"),
        "it tells first that it never ended: {lines:?}"
    );
    assert_eq!(lines[1..], ["began", "waiting"], "then all it printed");
    assert!(
        run.notes
            .iter()
            .any(|note| note
                .starts_with("test_rust in libs/a did not finish: sh was stopped after ")),
        "the dashboard names it: {:?}",
        run.notes
    );
    assert!(
        repository.join("libs/a/torn").is_file(),
        "what its setup brought up is torn down, though that takes a while"
    );
    let _ = fs::remove_dir_all(&repository);
    let _ = fs::remove_dir_all(&runs);
}

#[test]
fn the_report_is_written_from_the_values_the_plan_left_and_the_record_of_its_run() {
    let repository = repository(
        "reported",
        &[
            ("Cargo.toml", "[package]\nname = \"top\"\n"),
            ("src/lib.rs", "pub fn one() {}\n"),
            ("libs/a/Cargo.toml", "[package]\nname = \"a\"\n"),
            ("libs/a/src/lib.rs", "pub fn a() {}\n"),
        ],
    );
    let mut ecosystems = load_ecosystems().expect("the records are read");
    for tool in ecosystems
        .iter_mut()
        .flat_map(|ecosystem| ecosystem.tools.iter_mut())
    {
        let words: &[&str] = match tool.name.as_str() {
            "format_rust" => &["sh", "-c", "echo unformatted; exit 1"],
            "lint_rust" | "test_rust" => &["true"],
            _ => continue,
        };
        tool.run = words.iter().map(|word| word.to_string()).collect();
        tool.findings = None;
    }
    let mut seeds = seeded(&repository);
    seeds.put(&ecosystems).expect("the ecosystems encode");
    let plan = gate_plan();
    let runs = folder("runs");

    let (record, store) = runner().run(&plan, seeds, &runs).expect("the plan is run");
    let run = of_plan::gate_run(&store, &record, None).expect("every value is left");

    assert_eq!(
        run.outcomes
            .iter()
            .map(|outcome| (
                outcome.check.as_str(),
                outcome.unit.to_str().expect("a path in UTF-8"),
                outcome.language.as_str(),
                outcome.passed
            ))
            .collect::<Vec<_>>(),
        [
            ("format_rust", "", "rust", false),
            ("lint_rust", "", "rust", true),
            ("test_rust", "", "rust", true),
            ("format_rust", "libs/a", "rust", false),
            ("lint_rust", "libs/a", "rust", true),
            ("test_rust", "libs/a", "rust", true),
        ],
        "unit by unit, each unit's tools in the order planned"
    );
    assert_eq!(run.outcomes[0].output, "unformatted\n");
    assert!(
        run.outcomes
            .iter()
            .all(|outcome| outcome.seconds > 0.0 && !outcome.warm),
        "each program's time is read from the record of its run"
    );
    let graph = graphed(&repository.to_string_lossy()).expect("the folder is read");
    let held = laws::findings(&graph);
    assert!(
        held.iter().all(|finding| run.findings.contains(finding)),
        "every finding of the laws is reported"
    );
    assert!(
        run.findings
            .iter()
            .all(|finding| finding.check != "format_rust"),
        "a check that failed is told by its outcome alone"
    );
    assert!(
        run.findings
            .windows(2)
            .all(|pair| (&pair[0].file, pair[0].line) <= (&pair[1].file, pair[1].line)),
        "in the order of file and line"
    );
    assert_eq!(run.ledger.counted.len(), 0);
    assert!(files::report(&run.outcomes, &run.findings)
        .contains("\n## format_rust — libs/a\n\nunformatted\n"));
    let _ = fs::remove_dir_all(&repository);
    let _ = fs::remove_dir_all(&runs);
}

#[test]
fn a_fixing_run_repairs_one_thing_at_a_time_before_the_gate_and_a_failed_repair_stands_for_its_check(
) {
    let repository = repository(
        "repaired",
        &[
            ("Cargo.toml", "[package]\nname = \"top\"\n"),
            (
                "src/lib.rs",
                "use std::{fmt, io};\n\npub fn one(_: &dyn fmt::Debug, _: io::ErrorKind) {}\n",
            ),
            ("libs/a/Cargo.toml", "[package]\nname = \"a\"\n"),
            ("libs/a/src/lib.rs", "pub fn a() {}\n"),
            ("libs/clean/Cargo.toml", "[package]\nname = \"clean\"\n"),
            ("libs/clean/src/lib.rs", "pub fn clean() {}\n"),
            ("libs/clean/formatted", ""),
            ("libs/clean/linted", ""),
            ("libs/mended/Cargo.toml", "[package]\nname = \"mended\"\n"),
            (
                "libs/mended/src/lib.rs",
                "use std::{fmt, io};\n\npub fn one(_: &dyn fmt::Debug, _: io::ErrorKind) {}\n",
            ),
            ("libs/mended/formatted", ""),
            ("libs/mended/linted", ""),
            (
                "tests/fixture/Cargo.toml",
                "[package]\nname = \"fixture\"\n",
            ),
            ("tests/fixture/src/lib.rs", "use std::{fmt, io};\n"),
        ],
    );
    let runs = folder("runs");
    let order = runs.join("order");
    let shell = |script: String| vec!["sh".to_string(), "-c".to_string(), script];
    let mut ecosystems = load_ecosystems().expect("the records are read");
    for tool in ecosystems
        .iter_mut()
        .flat_map(|ecosystem| ecosystem.tools.iter_mut())
    {
        let (check, repair) = match tool.name.as_str() {
            "format_rust" => (
                "test -e formatted",
                format!(
                    "echo format $(pwd -P) >> {}; touch formatted",
                    order.display()
                ),
            ),
            "lint_rust" => (
                "test -e linted",
                format!(
                    "echo lint $(pwd -P) >> {}; touch linted; echo broken; exit 3",
                    order.display()
                ),
            ),
            "test_rust" => {
                tool.run = vec!["true".to_string()];
                continue;
            }
            _ => continue,
        };
        tool.run = shell(check.to_string());
        tool.fix = Some(shell(repair));
        tool.findings = None;
    }
    let seeds = || {
        let mut seeds = seeded(&repository);
        seeds.put(&ecosystems).expect("the ecosystems encode");
        seeds
    };
    let repair = fanned("repair", &REPAIRS);
    let mut repairable = seeds();
    repairable
        .put(&Scope {
            only_repairable: true,
            ..Scope::default()
        })
        .expect("the scope encodes");

    let (record, store) = runner()
        .run(&repair, repairable, &runs)
        .expect("the repairs are run");

    assert_eq!(*record.outcome(), RunRecord::passed());
    let here = fs::canonicalize(&repository).expect("the folder resolves");
    let here = here.display();
    assert_eq!(
        fs::read_to_string(&order)
            .expect("the repairs ran")
            .lines()
            .collect::<Vec<_>>(),
        [
            format!("format {here}"),
            format!("format {here}/libs/a"),
            format!("format {here}/libs/mended"),
            format!("lint {here}"),
            format!("lint {here}/libs/a"),
            format!("lint {here}/libs/mended"),
        ],
        "one at a time, in the order the checks are planned: each that did not pass, and each \
         of a unit mended since; a unit whose checks passed starts nothing"
    );
    let repairs = store.get::<Repairs>().expect("the repairs are told");
    assert_eq!(
        repairs.notes,
        [
            "libs/mended/src/lib.rs split to one use per line",
            "src/lib.rs split to one use per line",
            "format_rust changed formatted (new)",
            "format_rust changed libs/a/formatted (new)",
            "lint_rust changed linted (new)",
            "lint_rust changed libs/a/linted (new)",
        ]
    );
    assert!(fs::read_to_string(repository.join("src/lib.rs"))
        .expect("readable")
        .starts_with("use std::fmt;\nuse std::io;\n"));
    assert_eq!(
        fs::read_to_string(repository.join("tests/fixture/src/lib.rs")).expect("readable"),
        "use std::{fmt, io};\n",
        "a fixture is never repaired"
    );
    assert_eq!(
        repairs
            .failed
            .iter()
            .map(|failed| (
                failed.check.as_str(),
                failed.unit.to_str().expect("a path in UTF-8"),
                failed.output.as_str()
            ))
            .collect::<Vec<_>>(),
        [
            ("lint_rust", "", "broken\n"),
            ("lint_rust", "libs/a", "broken\n"),
            ("lint_rust", "libs/mended", "broken\n")
        ]
    );

    let before = BeforeGate {
        repairing: 24.3,
        ..of_plan::before_gate(&store, &record, None).expect("every value is left")
    };
    assert_eq!(
        before.ran.len(),
        8,
        "the format and the lint of each of the four units"
    );
    let (record, store) = runner()
        .run(&gate_plan(), seeds(), &runs)
        .expect("the gate is run");
    let run = of_plan::gate_run(&store, &record, None)
        .expect("every value is left")
        .repaired(before, repairs);

    assert_eq!(
        run.outcomes
            .iter()
            .map(|outcome| (
                outcome.check.as_str(),
                outcome.unit.to_str().expect("a path in UTF-8"),
                outcome.passed,
                outcome.output.as_str()
            ))
            .collect::<Vec<_>>(),
        [
            ("format_rust", "", true, ""),
            ("lint_rust", "", false, "broken\n"),
            ("test_rust", "", true, ""),
            ("format_rust", "libs/a", true, ""),
            ("lint_rust", "libs/a", false, "broken\n"),
            ("test_rust", "libs/a", true, ""),
            ("format_rust", "libs/clean", true, ""),
            ("lint_rust", "libs/clean", true, ""),
            ("test_rust", "libs/clean", true, ""),
            ("format_rust", "libs/mended", true, ""),
            ("lint_rust", "libs/mended", false, "broken\n"),
            ("test_rust", "libs/mended", true, ""),
        ],
        "the failed repair stands for its check, which passed on the repaired files"
    );
    assert_eq!(
        run.notes.last().map(String::as_str),
        Some("lint_rust changed libs/a/linted (new)"),
        "the repairs' notes follow the gate's own"
    );
    let told = dashboard::told("gate", &run);
    assert!(
        told.iter().any(|line| line.contains(" checks ran in ")
            && line.ends_with(", after 24.3 s of fixes, because")),
        "the time the repairs were waited for is told with the gate's: {told:?}"
    );
    let _ = fs::remove_dir_all(&repository);
    let _ = fs::remove_dir_all(&runs);
}

#[test]
fn a_fixing_gate_repairs_only_what_its_checks_found_and_counts_those_checks_as_its_own() {
    let manifest = |name: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n")
    };
    // The lock as cargo writes it: it would rewrite any other, and the unit
    // would have changed.
    let lock = |name: &str| {
        format!(
            "# This file is automatically @generated by Cargo.\n\
             # It is not intended for manual editing.\n\
             version = 4\n\n[[package]]\nname = \"{name}\"\nversion = \"0.1.0\"\n"
        )
    };
    let repository = repository(
        "check-first",
        &[
            ("libs/a/Cargo.lock", &lock("a")),
            ("libs/b/Cargo.lock", &lock("b")),
            ("libs/a/Cargo.toml", &manifest("a")),
            ("libs/a/src/lib.rs", "pub fn a( ) {}\n"),
            ("libs/b/Cargo.toml", &manifest("b")),
            ("libs/b/src/lib.rs", "pub fn b() {}\n"),
        ],
    );
    let fixing = || {
        let asked = Scope {
            without_tests: true,
            ..Scope::default()
        };
        let none = Environments::default();
        run(&repository, asked, &none, true, false, runner()).expect("the gate is run")
    };
    let ran = |gate: &GateRun| -> Vec<String> {
        let ran = gate.ran.iter();
        ran.map(|ran| format!("{} in {}: {}", ran.check, ran.unit.display(), ran.cause))
            .collect()
    };
    let changed = |gate: &GateRun| -> Vec<String> {
        let notes = gate.notes.iter().filter(|note| note.contains(" changed "));
        notes.cloned().collect()
    };

    let first = fixing();
    assert_eq!(changed(&first), ["format_rust changed libs/a/src/lib.rs"]);
    assert_eq!(first.failed(), 0, "what was found is repaired");
    assert!(first.repairing.is_some_and(|seconds| seconds > 0.0));
    assert_eq!(
        ran(&first),
        [
            "format_rust in libs/a: no gate before planned it",
            "format_rust in libs/b: no gate before planned it",
            "lint_rust in libs/a: no gate before planned it",
            "lint_rust in libs/b: no gate before planned it",
            "format_rust in libs/a: no gate before planned it",
            "lint_rust in libs/a: no gate before planned it",
        ],
        "each check once, and again where a repair changed its unit"
    );
    assert!(
        first.outcomes.iter().all(|outcome| !outcome.warm),
        "a check this gate ran before repairing is no stored one"
    );

    let second = fixing();
    assert_eq!(changed(&second), [""; 0]);
    assert_eq!(ran(&second), [""; 0], "nothing moved, so nothing starts");

    fs::write(repository.join("libs/b/src/lib.rs"), "pub fn c() {}\n")
        .expect("the file is rewritten");
    let third = fixing();
    assert_eq!(changed(&third), [""; 0], "clean code is not repaired");
    assert_eq!(
        ran(&third),
        [
            "format_rust in libs/b: libs/b/src/lib.rs changed",
            "lint_rust in libs/b: libs/b/src/lib.rs changed",
        ],
        "each check runs once, told against the gate before and not this one's own repairs"
    );
    let _ = fs::remove_dir_all(&repository);
}

#[test]
fn the_rust_tools_as_the_built_in_record_writes_them_place_each_fault_in_its_file_in_a_crate_or_a_workspace(
) {
    let manifest = |name: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n")
    };
    // A crate that is its own workspace, so the one at the top does not claim it.
    let alone = |name: &str| format!("{}[workspace]\n", manifest(name));
    let repository = repository(
        "crates",
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"libs/a\"]\nresolver = \"2\"\n",
            ),
            ("libs/a/Cargo.toml", &manifest("a")),
            (
                "libs/a/src/lib.rs",
                "pub fn same(x: u32) -> bool {\n    x == x\n}\n",
            ),
            ("clean/Cargo.toml", &alone("clean")),
            ("clean/src/lib.rs", "pub fn one() {}\n"),
            ("globbed/Cargo.toml", &alone("globbed")),
            (
                "globbed/src/lib.rs",
                "mod deps;\n\nuse deps::*;\n\npub fn run() -> u8 {\n    used()\n}\n",
            ),
            ("globbed/src/deps.rs", "pub fn used() -> u8 {\n    1\n}\n"),
            ("solo/Cargo.toml", &alone("solo")),
            (
                "solo/src/lib.rs",
                "pub fn same(x: u32) -> bool{\n    x == x\n}\n",
            ),
        ],
    );
    let plan = fanned(
        "gate",
        &[
            "load_ecosystems",
            "find_units",
            "read_graph",
            "digest_unit_cones",
            "plan_unit_checks",
            "list_check_subprocesses",
            "run_subprocess",
            "read_checks",
        ],
    );
    let runs = folder("runs");

    let (report, store) = runner()
        .run(&plan, seeded(&repository), &runs)
        .expect("the plan is run");

    assert_eq!(*report.outcome(), RunRecord::passed());
    let ran = ran(&store);
    assert_eq!(
        ran.len(),
        16,
        "three tools in each of four units, and a root for each lint: {:?}",
        ran.iter().map(|(name, _)| name).collect::<Vec<_>>()
    );
    let findings = store
        .get::<ReadChecks>()
        .expect("the checks are read")
        .findings;
    assert_eq!(
        found(&findings),
        [
            (
                "lint_rust",
                "globbed/src/lib.rs",
                Some("clippy::wildcard_imports"),
                Some(3)
            ),
            (
                "lint_rust",
                "libs/a/src/lib.rs",
                Some("clippy::eq_op"),
                Some(2)
            ),
            (
                "lint_rust",
                "solo/src/lib.rs",
                Some("clippy::eq_op"),
                Some(2)
            ),
        ],
        "a member's file is placed from the root of the workspace cargo wrote it from, \
         and a glob import is a fault like any other"
    );
    let told = ran
        .iter()
        .find(|(name, _)| name == "format_rust in solo")
        .map(|(_, exit)| exit.stdout.as_str())
        .expect("the format ran in solo");
    assert!(
        told.contains("bool {"),
        "the tool's own output is kept: {told}"
    );
    let _ = fs::remove_dir_all(&repository);
    let _ = fs::remove_dir_all(&runs);
}
