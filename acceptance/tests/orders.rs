use std::env;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;
use std::thread;

use serde_json::Value;

// The repository every test here gates a copy of: a contract, a Python
// server implementing it and a TypeScript client calling it, each holding
// the code generated for it.
const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/orders");

// The only programs of the machine arbiter is run with: the system's own.
// Whatever else the repository's tools need, arbiter provides, so a machine
// that happens to hold one of them proves nothing here.
const SYSTEM: &str = "/usr/bin:/bin";

// Where the fixture's package manager installs beside the code: the one
// environment of a copy that lives in the copy.
const PREPARED: &str = "node_modules";

const CONTRACT: &str = "contracts/orders/v1/orders.proto";
const SERVER_MESSAGES: &str = "server/src/order_server/gen/orders/v1/orders_pb.py";
const CLIENT_MESSAGES: &str = "client/src/gen/orders/v1/orders_pb.ts";

#[test]
fn a_contract_first_repository_passes_the_gate_with_every_tool_run_and_a_second_run_starts_none() {
    let repository = Repository::copied("clean");
    let first = repository.gate(&[]);
    assert_eq!(first.exit, Some(0), "{}", first.told);
    assert_eq!(
        first.outcomes(),
        [
            ("check_python_types", "server", true),
            ("check_typescript_types", "client", true),
            ("format_proto", ".", true),
            ("format_python", "server", true),
            ("lint_proto", ".", true),
            ("lint_python", "server", true),
            ("lint_typescript", "client", true),
            ("prepare_python", ".", true),
            ("prepare_typescript", ".", true),
            ("stale-generated", ".", true),
            ("test_python", "server", true),
            ("test_typescript", "client", true),
        ],
        "a clean gate that ran less held less"
    );
    assert_eq!(first.findings(), []);
    assert!(
        !repository.root.join(".venv").exists(),
        "the generators run from the environment arbiter prepared, and make none in the tree"
    );
    let second = repository.gate(&[]);
    assert_eq!(second.exit, Some(0), "{}", second.told);
    assert_eq!(second.started(), [] as [&str; 0]);
}

#[test]
fn an_edited_contract_fails_the_gate_until_both_sides_are_generated_again() {
    let repository = Repository::copied("edited-contract");
    assert_eq!(repository.gate(&[]).exit, Some(0));
    repository.replace(
        CONTRACT,
        "  int64 total_cents = 5;\n",
        "  int64 total_cents = 5;\n  string note = 6;\n",
    );
    let stale = repository.gate(&[]);
    assert_eq!(stale.exit, Some(1), "{}", stale.told);
    assert_eq!(
        stale.named("stale-generated"),
        [CLIENT_MESSAGES, SERVER_MESSAGES]
    );
    let started = stale.started();
    for check in [
        "check_python_types",
        "test_python",
        "check_typescript_types",
        "test_typescript",
    ] {
        assert!(
            started.contains(&check),
            "the contract is in the cone of each side: {check} runs again"
        );
    }
    let fixed = repository.gate(&["--fix"]);
    assert_eq!(fixed.exit, Some(0), "{}", fixed.told);
    assert!(repository.read(SERVER_MESSAGES).contains("note"));
    assert!(repository.read(CLIENT_MESSAGES).contains("note: string;"));
}

#[test]
fn a_contract_change_neither_side_follows_is_refused_by_the_type_checker_of_each() {
    let repository = Repository::copied("unfollowed-contract");
    repository.replace(
        CONTRACT,
        "  string customer = 2;\n",
        "  string buyer = 2;\n",
    );
    let refused = repository.gate(&["--fix"]);
    assert_eq!(refused.exit, Some(1), "{}", refused.told);
    assert_eq!(
        refused.failed(),
        [
            ("check_python_types", "server"),
            ("check_typescript_types", "client"),
            ("test_python", "server"),
            ("test_typescript", "client"),
        ],
        "the generated code follows the contract, and the code written by hand does not"
    );
}

#[test]
fn a_break_every_tool_accepts_is_refused_against_the_signed_contracts_until_they_are_signed_anew() {
    let repository = Repository::copied("signed-contract");
    repository.sign();
    let held = repository.gate(&[]);
    assert_eq!(held.exit, Some(0), "{}", held.told);
    assert!(held
        .outcomes()
        .contains(&("inter-language-break", ".", true)));
    repository.replace(
        CONTRACT,
        "  int64 unit_price_cents = 3;\n",
        "  int64 unit_price_cents = 4;\n",
    );
    let broken = repository.gate(&["--fix"]);
    assert_eq!(broken.exit, Some(1), "{}", broken.told);
    assert_eq!(
        broken.failed(),
        [("inter-language-break", ".")],
        "the field keeps its name, so the code of both sides still compiles and passes"
    );
    assert!(broken
        .output("inter-language-break")
        .contains("unit_price_cents"));
    repository.sign();
    let signed = repository.gate(&[]);
    assert_eq!(signed.exit, Some(0), "{}", signed.told);
}

#[test]
fn a_generated_file_edited_by_hand_is_named_and_written_again_as_the_contract_has_it() {
    let repository = Repository::copied("hand-edit");
    let generated = repository.read(CLIENT_MESSAGES);
    repository.write(CLIENT_MESSAGES, &format!("{generated}\n// by hand\n"));
    let stale = repository.gate(&[]);
    assert_eq!(stale.exit, Some(1), "{}", stale.told);
    assert_eq!(stale.named("stale-generated"), [CLIENT_MESSAGES]);
    let fixed = repository.gate(&["--fix"]);
    assert_eq!(fixed.exit, Some(0), "{}", fixed.told);
    assert_eq!(repository.read(CLIENT_MESSAGES), generated);
}

#[test]
fn a_generated_file_no_contract_writes_any_more_is_named_and_removed() {
    let repository = Repository::copied("orphans");
    let orphans = [
        (
            "client/src/gen/orders/v1/old_pb.ts",
            "// @generated by protoc-gen-es v2.17.0\n",
        ),
        (
            "server/src/order_server/gen/orders/v1/old_connect.py",
            "# Generated from orders/v1/old.proto. DO NOT EDIT.\n",
        ),
        (
            "server/src/order_server/gen/orders/v1/old_pb.py",
            "# Generated from orders/v1/old.proto. DO NOT EDIT.\n",
        ),
    ];
    for (orphan, head) in orphans {
        repository.write(orphan, head);
    }
    let stale = repository.gate(&[]);
    assert_eq!(stale.exit, Some(1), "{}", stale.told);
    assert_eq!(
        stale.named("stale-generated"),
        orphans.map(|(orphan, _)| orphan)
    );
    let fixed = repository.gate(&["--fix"]);
    assert_eq!(fixed.exit, Some(0), "{}", fixed.told);
    for (orphan, _) in orphans {
        assert!(
            !repository.root.join(orphan).exists(),
            "{orphan} is removed"
        );
    }
}

#[test]
fn a_file_a_person_wrote_is_held_to_the_linter_wherever_it_sits_and_whatever_it_is_named() {
    let repository = Repository::copied("by-hand");
    repository.write(
        "client/src/gen/orders/v1/by_hand_pb.ts",
        "export const loose: any = 1;\n",
    );
    repository.write(
        "server/src/order_server/gen/orders/v1/by_hand_pb2.py",
        "print(\"by hand\")\n",
    );
    let refused = repository.gate(&[]);
    assert_eq!(refused.exit, Some(1), "{}", refused.told);
    assert_eq!(
        refused.failed(),
        [("lint_python", "server"), ("lint_typescript", "client")],
        "a folder or a name a generator would give excuses nothing"
    );
}

#[test]
fn a_message_nothing_uses_is_found_dead_where_the_contract_writes_it() {
    let repository = Repository::copied("dead-message");
    let contract = repository.read(CONTRACT);
    repository.write(
        CONTRACT,
        &format!("{contract}\nmessage Unused {{\n  string id = 1;\n}}\n"),
    );
    let found = repository.gate(&["--fix"]);
    assert_eq!(found.exit, Some(1), "{}", found.told);
    assert_eq!(
        found.failed(),
        [],
        "every tool passes: the finding alone refuses"
    );
    let written = contract.lines().count() + 2;
    assert_eq!(
        found.findings(),
        [("dead-symbol", CONTRACT, written)],
        "the code generated for it uses it for no one"
    );
}

// The arbiter this suite runs, built as its user builds it. Cargo builds
// nothing when the program is built already.
fn arbiter() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let built = Command::new("cargo")
            .args(["build", "--frozen", "--bin", "arbiter"])
            .arg("--message-format=json")
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../arbiter"))
            .output()
            .expect("cargo runs");
        assert!(
            built.status.success(),
            "arbiter is built: {}",
            String::from_utf8_lossy(&built.stderr)
        );
        String::from_utf8_lossy(&built.stdout)
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .find_map(|message| message["executable"].as_str().map(PathBuf::from))
            .expect("cargo names the program it built")
    })
}

// A copy of the fixture as a repository of its own.
struct Repository {
    root: PathBuf,
}

impl Repository {
    // The copy is made outside every other repository, so no tool reads a
    // rule of one above it, and git is shown its files as a user's would be.
    // The folder keeps its name from run to run: arbiter keeps the
    // environment it prepared for a folder for as long as the folder
    // stands, and the next run finds it prepared. It is no temporary folder:
    // a host empties those of files left unread for days and leaves the
    // folders standing, an environment prepared in them hollow.
    fn copied(scenario: &str) -> Self {
        let home = env::var_os("HOME").expect("the user has a home");
        let root = Path::new(&home)
            .join(".cache/arbiter-acceptance")
            .join(scenario);
        fs::create_dir_all(&root).expect("the folder is made");
        let root = fs::canonicalize(root).expect("the folder resolves");
        emptied(&root);
        let copied = Command::new("cp")
            .arg("-R")
            .arg(format!("{FIXTURE}/."))
            .arg(&root)
            .status()
            .expect("cp runs");
        assert!(copied.success(), "the fixture is copied");
        for arguments in [&["init", "--quiet"][..], &["add", "--all"]] {
            let ran = Command::new("git")
                .args(arguments)
                .current_dir(&root)
                .status()
                .expect("git runs");
            assert!(ran.success(), "git {arguments:?}");
        }
        Self { root }
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.root.join(file)).expect("the file is read")
    }

    fn write(&self, file: &str, content: &str) {
        fs::write(self.root.join(file), content).expect("the file is written");
    }

    // The one place the file says `old`, written as `new`.
    fn replace(&self, file: &str, old: &str, new: &str) {
        let content = self.read(file);
        assert_eq!(content.matches(old).count(), 1, "{file} says it once");
        self.write(file, &content.replace(old, new));
    }

    // The user's signature, given here on a copy no one keeps: today's
    // contracts recorded as the image later runs are held to.
    fn sign(&self) {
        let signed = Command::new(arbiter())
            .args(["ledger", "sign", "."])
            .current_dir(&self.root)
            .env("PATH", SYSTEM)
            .output()
            .expect("arbiter runs");
        let told = String::from_utf8_lossy(&signed.stdout);
        assert!(
            signed.status.success() && told.contains("contracts of . recorded"),
            "the contracts are signed: {told}{}",
            String::from_utf8_lossy(&signed.stderr)
        );
    }

    // Each scenario gates a copy of its own, so the scenarios run side by
    // side and the suite takes what its longest one does.
    fn gate(&self, arguments: &[&str]) -> Run {
        let ran = Command::new(arbiter())
            .arg("gate")
            .args(arguments)
            .arg(".")
            .current_dir(&self.root)
            .env("PATH", SYSTEM)
            .output()
            .expect("arbiter runs");
        let lines = fs::read_to_string(self.root.join(".arbiter/last/findings.jsonl"))
            .unwrap_or_else(|error| {
                panic!(
                    "the run left no lines: {error}\n{}{}",
                    String::from_utf8_lossy(&ran.stdout),
                    String::from_utf8_lossy(&ran.stderr)
                )
            });
        Run {
            exit: ran.status.code(),
            told: String::from_utf8_lossy(&ran.stdout).into_owned(),
            lines: lines
                .lines()
                .map(|line| serde_json::from_str(line).expect("each line is JSON"))
                .collect(),
        }
    }
}

// A passing test leaves its folder and nothing in it; a failing one leaves
// the copy, whose `.arbiter/last/report.md` holds what every tool printed.
impl Drop for Repository {
    fn drop(&mut self) {
        if !thread::panicking() {
            emptied(&self.root);
        }
    }
}

// The folder with nothing left in it but the environment arbiter prepared
// in it, which a lock that has not moved keeps as it stands. The folder
// itself stays: removed, it would take the environment arbiter keeps for it
// elsewhere along.
fn emptied(folder: &Path) {
    for held in fs::read_dir(folder).into_iter().flatten().flatten() {
        let held = held.path();
        if held.file_name().is_some_and(|name| name == PREPARED) {
            continue;
        }
        let removed = match held.is_dir() && !held.is_symlink() {
            true => fs::remove_dir_all(&held),
            false => fs::remove_file(&held),
        };
        removed.unwrap_or_else(|error| panic!("{} is removed: {error}", held.display()));
    }
}

// What one run of the gate left: how it exited, what it printed, and the
// lines it wrote, one for each finding and each check's outcome.
struct Run {
    exit: Option<i32>,
    told: String,
    lines: Vec<Value>,
}

impl Run {
    fn each<'run>(&'run self, kind: &'run str) -> impl Iterator<Item = &'run Value> {
        self.lines.iter().filter(move |line| line["kind"] == kind)
    }

    // Each check by its name, its unit and whether it passed, in the order
    // of the names.
    fn outcomes(&self) -> Vec<(&str, &str, bool)> {
        let mut outcomes: Vec<(&str, &str, bool)> = self
            .each("outcome")
            .map(|outcome| {
                (
                    text(&outcome["check"]),
                    text(&outcome["unit"]),
                    outcome["passed"] == true,
                )
            })
            .collect();
        outcomes.sort_unstable();
        outcomes
    }

    // Each check that failed, by its name and its unit.
    fn failed(&self) -> Vec<(&str, &str)> {
        self.outcomes()
            .into_iter()
            .filter(|(_, _, passed)| !passed)
            .map(|(check, unit, _)| (check, unit))
            .collect()
    }

    // The checks a program was started for: each one not taken warm.
    fn started(&self) -> Vec<&str> {
        self.each("outcome")
            .filter(|outcome| outcome["warm"] == false)
            .map(|outcome| text(&outcome["check"]))
            .collect()
    }

    // What the one unit's failed check of that name printed.
    fn output(&self, check: &str) -> &str {
        let outcome = self
            .each("outcome")
            .find(|outcome| outcome["check"] == check)
            .expect("the check ran");
        text(&outcome["output"])
    }

    // The files a failed check names, one a line, each line opening with it.
    fn named(&self, check: &str) -> Vec<&str> {
        self.output(check)
            .lines()
            .filter_map(|line| line.split_whitespace().next())
            .collect()
    }

    // Each finding by its rule, its file and its line.
    fn findings(&self) -> Vec<(&str, &str, usize)> {
        self.each("finding")
            .map(|finding| {
                (
                    text(&finding["rule"]),
                    text(&finding["file"]),
                    finding["line"].as_u64().expect("a finding has a line") as usize,
                )
            })
            .collect()
    }
}

fn text(value: &Value) -> &str {
    value.as_str().expect("the line holds text there")
}
