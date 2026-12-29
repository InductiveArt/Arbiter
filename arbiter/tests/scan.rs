use std::fs;
use std::path::Path;
use std::process::Command;

use arbiter::domain::scope::Scope;
use arbiter::logic::packs::graphed;

#[test]
fn a_git_ignored_folder_is_not_the_repository() {
    let root = std::env::temp_dir().join(format!("arbiter-scan-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("scrap")).expect("the folder is writable");
    fs::write(root.join(".gitignore"), "scrap/\n").expect("the folder is writable");
    fs::write(root.join("kept.py"), "value = 1\n").expect("the folder is writable");
    fs::write(root.join("scrap/ghost.py"), "ghost = 1\n").expect("the folder is writable");
    let path = root.to_string_lossy();

    let bare = graphed(&path).expect("the folder exists");
    assert!(
        !bare
            .repo
            .files
            .iter()
            .any(|file| file.ends_with("scrap/ghost.py")),
        "a .gitignore speaks with or without git"
    );

    let init = Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["init", "-q"])
        .status()
        .expect("git runs");
    assert!(init.success(), "git init succeeds");

    let repo = graphed(&path).expect("the folder exists");
    assert!(
        repo.repo.files.iter().any(|file| file.ends_with("kept.py")),
        "a file git would carry is read"
    );
    assert!(
        !repo
            .repo
            .files
            .iter()
            .any(|file| file.ends_with("scrap/ghost.py")),
        "a file git ignores is not"
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_folder_with_its_own_arbiter_is_another_repository() {
    let root = std::env::temp_dir().join(format!("arbiter-foreign-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("exhibit/.arbiter")).expect("the folder is writable");
    fs::write(root.join("kept.py"), "value = 1\n").expect("the folder is writable");
    fs::write(
        root.join("exhibit/pyproject.toml"),
        "[project]\nname = \"exhibit\"\n",
    )
    .expect("the folder is writable");
    fs::write(root.join("exhibit/app.py"), "app = 1\n").expect("the folder is writable");
    let path = root.to_string_lossy();

    let graph = graphed(&path).expect("the folder exists");
    assert!(
        !graph
            .repo
            .files
            .iter()
            .any(|file| file.starts_with("exhibit")),
        "the border is never crossed"
    );
    assert!(
        !graph
            .repo
            .manifests
            .iter()
            .any(|manifest| manifest.starts_with("exhibit")),
        "a foreign manifest declares no unit here"
    );
    let foreign: Vec<&Path> = graph
        .repo
        .foreign
        .iter()
        .map(|foreign| foreign.path.as_path())
        .collect();
    assert_eq!(
        foreign,
        [Path::new("exhibit")],
        "the run names the jurisdiction it passed by"
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_workspace_manifest_with_no_entry_is_a_container() {
    let manifest = "package.json";
    assert!(lists_members(
        manifest,
        r#"{"name":"root","workspaces":["libs/a"]}"#
    ));
    assert!(!lists_members(
        manifest,
        r#"{"name":"root","workspaces":["libs/a"],"exports":{".":"./src/index.ts"}}"#
    ));
    assert!(!lists_members(
        manifest,
        r#"{"name":"lib","main":"./src/index.ts"}"#
    ));
}

#[test]
fn a_published_unit_keeps_its_unused_surface() {
    let root = std::env::temp_dir().join(format!("arbiter-published-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("the folder is writable");
    fs::write(root.join("ghost.py"), "ghost = 1\n").expect("the folder is writable");
    let path = root.to_string_lossy();

    let graph = graphed(&path).expect("the folder exists");
    let flagged = arbiter::logic::laws::economy::winnow(&graph);
    assert_eq!(flagged.len(), 1, "an unused symbol is a finding");

    fs::create_dir_all(root.join(".arbiter")).expect("the folder is writable");
    fs::write(
        root.join(".arbiter/units.toml"),
        "[units.\".\"]\npublished = \"read by programs outside this repository\"\n",
    )
    .expect("the folder is writable");
    let declared = graphed(&path).expect("the folder exists");
    let kept = arbiter::logic::laws::economy::winnow(&declared);
    assert!(kept.is_empty(), "a published surface holds no finding");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_declaration_naming_no_unit_is_stale() {
    let root = std::env::temp_dir().join(format!("arbiter-no-unit-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join(".arbiter")).expect("the folder is writable");
    fs::write(root.join("kept.py"), "value = 1\n").expect("the folder is writable");
    fs::write(
        root.join(".arbiter/units.toml"),
        "[units.\"libs/gone\"]\npublished = \"read by programs outside this repository\"\n",
    )
    .expect("the folder is writable");

    let graph = graphed(&root.to_string_lossy()).expect("the folder exists");
    let stale: Vec<String> = arbiter::logic::laws::findings(&graph)
        .into_iter()
        .filter(|finding| finding.rule.as_deref() == Some("stale-unit-declaration"))
        .map(|finding| finding.reason)
        .collect();
    assert_eq!(stale, ["libs/gone is declared and no unit sits there"]);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn fix_splits_an_import_to_one_per_line() {
    let root = std::env::temp_dir().join(format!("arbiter-mend-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("the folder is writable");
    fs::write(
        root.join("m.ts"),
        "export const a = 1;\nexport type B = number;\n",
    )
    .expect("the folder is writable");
    fs::write(
        root.join("n.ts"),
        "const d = 4;\nexport default d;\nexport const c = 3;\n",
    )
    .expect("the folder is writable");
    fs::write(
        root.join("user.ts"),
        "import { a, type B } from \"./m\";\nimport d, { c } from \"./n\";\n\nexport const sum: B = a + c + d;\n",
    )
    .expect("the folder is writable");

    let graph = graphed(&root.to_string_lossy()).expect("the folder exists");
    let typescript =
        arbiter::logic::packs::language("typescript").expect("arbiter reads typescript");
    let notes = typescript.mend(&graph.root, &graph.repo);
    assert_eq!(notes.len(), 1, "one file is rewritten");

    let mended = fs::read_to_string(root.join("user.ts")).expect("the file stays readable");
    assert_eq!(
        mended,
        "import { a } from \"./m\";\nimport type { B } from \"./m\";\nimport d from \"./n\";\nimport { c } from \"./n\";\n\nexport const sum: B = a + c + d;\n"
    );

    let again = graphed(&root.to_string_lossy()).expect("the folder exists");
    let quiet = typescript.mend(&again.root, &again.repo);
    assert!(quiet.is_empty(), "a split file stays split");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_file_is_mended_unless_its_head_says_a_generator_wrote_it() {
    let root = std::env::temp_dir().join(format!("arbiter-mend-mark-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("the folder is writable");
    let crowded = "import { a, b } from \"./m\";\n\nexport const sum = a + b;\n";
    let generated = format!("// @generated by a generator\n{crowded}");
    fs::write(root.join("orders.ts"), &generated).expect("the folder is writable");
    fs::write(root.join("orders_pb.ts"), crowded).expect("the folder is writable");

    let graph = graphed(&root.to_string_lossy()).expect("the folder exists");
    let typescript =
        arbiter::logic::packs::language("typescript").expect("arbiter reads typescript");
    let notes = typescript.mend(&graph.root, &graph.repo);
    assert_eq!(notes, ["orders_pb.ts split to one import per line"]);
    assert_eq!(
        fs::read_to_string(root.join("orders.ts")).expect("the file stays readable"),
        generated
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_first_gate_seeds_the_decision_files_and_never_overwrites() {
    let root = std::env::temp_dir().join(format!("arbiter-seed-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("the folder is writable");

    arbiter::gate::seeds::seeded(&root);
    let units = fs::read_to_string(root.join(".arbiter/units.toml")).expect("units.toml seeded");
    assert!(units.starts_with("# The unit graph, declared."));
    assert!(
        units
            .lines()
            .all(|line| line.is_empty() || line.starts_with('#')),
        "a seed declares nothing"
    );
    let licenses =
        fs::read_to_string(root.join(".arbiter/licenses.toml")).expect("licenses.toml seeded");
    assert!(licenses
        .lines()
        .all(|line| line.is_empty() || line.starts_with('#')));

    fs::write(
        root.join(".arbiter/units.toml"),
        "[units.\"libs/x\"]\ndeps = []\n",
    )
    .expect("the folder is writable");
    arbiter::gate::seeds::seeded(&root);
    let kept = fs::read_to_string(root.join(".arbiter/units.toml")).expect("still readable");
    assert!(
        kept.starts_with("[units."),
        "a written decision is never overwritten"
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn fix_splits_a_use_to_one_per_line() {
    let root = std::env::temp_dir().join(format!("arbiter-mend-rs-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src")).expect("the folder is writable");
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"mendy\"\nversion = \"0.0.1\"\n",
    )
    .expect("the folder is writable");
    fs::write(
        root.join("src/lib.rs"),
        "use std::collections::{BTreeMap, BTreeSet};\nuse std::fmt::{self, Write as _};\n\npub fn hinge() {}\n",
    )
    .expect("the folder is writable");

    let graph = graphed(&root.to_string_lossy()).expect("the folder exists");
    let rust = arbiter::logic::packs::language("rust").expect("arbiter reads rust");
    let notes = rust.mend(&graph.root, &graph.repo);
    assert_eq!(notes.len(), 1, "one file is rewritten");

    let mended = fs::read_to_string(root.join("src/lib.rs")).expect("the file stays readable");
    assert_eq!(
        mended,
        "use std::collections::BTreeMap;\nuse std::collections::BTreeSet;\nuse std::fmt;\nuse std::fmt::Write as _;\n\npub fn hinge() {}\n"
    );

    let again = graphed(&root.to_string_lossy()).expect("the folder exists");
    let quiet = again
        .packs
        .iter()
        .find(|pack| pack.language().label() == "rust")
        .expect("the rust pack exists")
        .integrity(&again.root, &again.repo);
    assert!(
        quiet
            .iter()
            .all(|finding| finding.rule.as_deref() != Some("crowded-import")),
        "the split leaves no crowded use"
    );

    let _ = fs::remove_dir_all(&root);
}

// The runner the gate runs its plans with, the arbiter binary performing
// each attempt.
// A gate asked about the path alone, its tests among what it judges.
fn about(path: &Path) -> Scope {
    Scope {
        path: path.to_path_buf(),
        ..Scope::default()
    }
}

fn runner() -> task_runner::execution::runner::Runner {
    task_runner::execution::runner::Runner::new()
        .task_executable(env!("CARGO_BIN_EXE_arbiter"))
        .task_arguments(&["attempt"])
}

#[test]
fn a_fixing_run_reads_what_its_repairs_leave() {
    let root = std::env::temp_dir().join(format!("arbiter-fixing-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src")).expect("the folder is writable");
    for (file, content) in [
        (
            "Cargo.toml",
            "[package]\nname = \"fixing\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n",
        ),
        ("src/lib.rs", "pub mod deps;\npub mod user;\n"),
        (
            "src/deps.rs",
            "pub fn used() -> u8 {\n    1\n}\n\npub fn other() -> u8 {\n    2\n}\n",
        ),
        (
            "src/user.rs",
            "use crate::deps::*;\n\npub fn run() -> u8 {\n    used() + other()\n}\n",
        ),
    ] {
        fs::write(root.join(file), content).expect("the folder is writable");
    }
    let asked = root.to_string_lossy().to_string();
    let (gated, within) = arbiter::gate::run::root(&asked).expect("the folder exists");

    let prepared =
        || arbiter::gate::environments::prepared(&gated).expect("the environments are prepared");

    let fixed = arbiter::gate::run::run(&gated, about(&within), &prepared(), true, true, runner())
        .expect("the gate runs");
    let user = fs::read_to_string(root.join("src/user.rs")).expect("the file stays readable");
    assert!(
        !user.contains("::*"),
        "the lint's repair names each symbol the glob brought: {user}"
    );
    assert!(
        fixed
            .findings
            .iter()
            .any(|finding| finding.rule.as_deref() == Some("crowded-import")
                && finding.file.ends_with("src/user.rs")),
        "the run reads the file as the repairs left it"
    );

    let again = arbiter::gate::run::run(&gated, about(&within), &prepared(), true, true, runner())
        .expect("the gate runs");
    assert!(
        again
            .findings
            .iter()
            .all(|finding| finding.rule.as_deref() != Some("crowded-import")),
        "a second repair splits what the first wrote"
    );
    let user = fs::read_to_string(root.join("src/user.rs")).expect("the file stays readable");
    assert_eq!(
        user.lines()
            .filter(|line| line.starts_with("use crate::deps::"))
            .count(),
        2,
        "one use for each symbol the file takes: {user}"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_file_a_gate_read_is_not_read_again_until_it_changes_or_a_cold_gate_reads_every_file_anew() {
    let root = std::env::temp_dir().join(format!("arbiter-kept-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("the folder is writable");
    let computed = "import importlib\n\nimportlib.import_module(\"demo.\" + \"kind\")\n";
    fs::write(root.join("load.py"), computed).expect("the folder is writable");
    let asked = root.to_string_lossy().to_string();
    let (gated, within) = arbiter::gate::run::root(&asked).expect("the folder exists");
    let named = |cold: bool| -> bool {
        let prepared =
            arbiter::gate::environments::prepared(&gated).expect("the environments are prepared");
        arbiter::gate::run::run(&gated, about(&within), &prepared, false, cold, runner())
            .expect("the gate runs")
            .findings
            .iter()
            .any(|finding| finding.rule.as_deref() == Some("hidden-name"))
    };
    let kept = arbiter::logic::core::reading_cache::ReadingCache::place(&gated);
    // Each reading kept is written over as a file that left nothing.
    let emptied = || {
        let text = fs::read_to_string(&kept).expect("the readings are kept");
        let lines: Vec<String> = text
            .lines()
            .map(|line| match line.split_once('\t') {
                Some((key, _)) => format!("{key}\tnull"),
                None => line.to_string(),
            })
            .collect();
        assert!(lines.len() > 1, "the gate kept a reading: {text}");
        fs::write(&kept, lines.join("\n") + "\n").expect("the readings are written");
    };

    assert!(named(false), "the computed import is read and named");
    emptied();
    assert!(
        !named(false),
        "the file is not read again: what was kept of it stands"
    );
    emptied();
    fs::write(root.join("load.py"), format!("{computed}\n")).expect("the folder is writable");
    assert!(named(false), "a file that changed is read again");
    emptied();
    assert!(named(true), "a cold gate reads every file anew");
    assert!(named(false), "and keeps what it read");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_computed_python_import_is_named_and_a_literal_reaches() {
    let root = std::env::temp_dir().join(format!("arbiter-load-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src/demo")).expect("the folder is writable");
    fs::write(
        root.join("pyproject.toml"),
        "[project]\nname = \"demo\"\nversion = \"0\"\n",
    )
    .expect("the folder is writable");
    fs::write(
        root.join("src/demo/load.py"),
        "import importlib\n\nimportlib.import_module(\"requests\")\nimportlib.import_module(\"demo.\" + \"kind\")\n",
    )
    .expect("the folder is writable");

    let graph = graphed(&root.to_string_lossy()).expect("the folder exists");
    let shown: Vec<String> = graph
        .packs
        .iter()
        .find(|pack| pack.language().label() == "python")
        .expect("the python pack exists")
        .integrity(&graph.root, &graph.repo)
        .iter()
        .map(|finding| finding.reason.clone())
        .collect();
    assert!(
        shown
            .iter()
            .any(|reason| reason
                == "requests is imported, and the unit's manifest does not declare it"),
        "a literal run-time import reaches the dependency law: {shown:?}"
    );
    assert!(
        shown.iter().any(|reason| reason
            == "imports a module through a computed value; a module is named by a literal"),
        "a computed run-time import is named: {shown:?}"
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_python_entry_point_loads_a_module_only_its_caller_can_name() {
    let root = std::env::temp_dir().join(format!("arbiter-entry-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src/demo")).expect("the folder is writable");
    fs::write(
        root.join("pyproject.toml"),
        "[project]\nname = \"demo\"\nversion = \"0\"\n\n[project.scripts]\ndemo = \"demo.cli:main\"\n",
    )
    .expect("the folder is writable");
    let loader = "import importlib\nimport sys\n\n\ndef main() -> None:\n    importlib.import_module(sys.argv[1])\n";
    for file in ["src/demo/cli.py", "src/demo/plain.py"] {
        fs::write(root.join(file), loader).expect("the folder is writable");
    }

    let graph = graphed(&root.to_string_lossy()).expect("the folder exists");
    let hidden: Vec<String> = graph
        .packs
        .iter()
        .find(|pack| pack.language().label() == "python")
        .expect("the python pack exists")
        .integrity(&graph.root, &graph.repo)
        .iter()
        .filter(|finding| finding.rule.as_deref() == Some("hidden-name"))
        .map(|finding| finding.file.to_string_lossy().to_string())
        .collect();
    assert_eq!(
        hidden,
        ["src/demo/plain.py"],
        "the entry point the manifest declares loads what its caller names; a module beside it does not"
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_contracts_import_outside_its_module_needs_a_declared_dependency() {
    let root = std::env::temp_dir().join(format!("arbiter-buf-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("the folder is writable");
    fs::write(
        root.join("buf.yaml"),
        "version: v2\nlint:\n  use:\n    - STANDARD\n",
    )
    .expect("the folder is writable");
    fs::write(
        root.join("ping.proto"),
        "syntax = \"proto3\";\npackage acme;\nimport \"vendor/thing.proto\";\nmessage Pinger { string id = 1; }\n",
    )
    .expect("the folder is writable");

    let graph = graphed(&root.to_string_lossy()).expect("the folder exists");
    let shown: Vec<String> = graph
        .packs
        .iter()
        .find(|pack| pack.language().label() == "proto")
        .expect("the proto pack exists")
        .integrity(&graph.root, &graph.repo)
        .iter()
        .map(|finding| finding.reason.clone())
        .collect();
    assert!(
        shown.iter().any(|reason| reason
            == "vendor/thing.proto is imported, and the unit's manifest does not declare it"),
        "an external import without a dep is named: {shown:?}"
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_buf_workspace_is_the_unit_its_modules_are_checked_in() {
    assert!(!lists_members(
        "buf.yaml",
        "version: v2\nmodules:\n  - path: billing\n"
    ));
    assert!(!lists_members(
        "buf.yaml",
        "version: v2\nlint:\n  use:\n    - STANDARD\n"
    ));
}

#[test]
fn a_file_a_language_s_programs_look_for_by_name_is_a_setting_wherever_it_stands() {
    let root = std::env::temp_dir().join(format!("arbiter-settings-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (file, content) in [
        ("README.md", ""),
        ("rust-toolchain.toml", ""),
        (".cargo/config.toml", ""),
        (".cache/config.toml", ""),
        ("system/README.md", ""),
        ("system/pyproject.toml", ""),
        ("system/items/pyproject.toml", ""),
        ("system/items/tests/conftest.py", ""),
        ("web/package.json", "{}"),
        ("web/notes/config.toml", ""),
    ] {
        let file = root.join(file);
        fs::create_dir_all(file.parent().expect("a file sits in a folder"))
            .expect("the folder is writable");
        fs::write(file, content).expect("the folder is writable");
    }
    let root = fs::canonicalize(&root).expect("the folder resolves");
    let repo = arbiter::logic::core::units::scan(&root, &arbiter::logic::packs::languages())
        .expect("the folder is scanned");
    let settings: Vec<String> = repo
        .settings
        .iter()
        .map(|file| file.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        settings,
        [
            ".cargo/config.toml",
            "rust-toolchain.toml",
            "system/items/pyproject.toml",
            "system/items/tests/conftest.py",
            "system/pyproject.toml",
            "web/package.json",
        ],
        "a name is a setting where a program looks for it, and a page beside it is none"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_cargo_workspace_without_a_package_is_a_container() {
    let manifest = "Cargo.toml";
    assert!(lists_members(
        manifest,
        "[workspace]\nmembers = [\"a\", \"b\"]\n"
    ));
    assert!(!lists_members(
        manifest,
        "[package]\nname = \"solo\"\nversion = \"0.0.1\"\n"
    ));
    assert!(!lists_members(
        manifest,
        "[workspace]\nmembers = [\"a\"]\n\n[package]\nname = \"rooted\"\n"
    ));
}

#[test]
fn a_module_named_with_an_underscore_is_entered_only_from_inside_its_package() {
    let root = std::env::temp_dir().join(format!("arbiter-private-py-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for folder in ["src/demo/_inner", "src/other", "tests"] {
        fs::create_dir_all(root.join(folder)).expect("the folder is writable");
    }
    for (file, content) in [
        ("pyproject.toml", "[project]\nname = \"demo\"\nversion = \"0\"\n"),
        (
            "src/demo/_inner/keys.py",
            "def encode(key: str) -> str:\n    return key\n",
        ),
        (
            "src/demo/keys.py",
            "def _secret() -> int:\n    return 1\n",
        ),
        (
            "src/demo/api.py",
            "from demo._inner.keys import encode\n\nprint(encode(\"a\"))\n",
        ),
        (
            "src/other/use.py",
            "import demo._inner.keys\nfrom demo._inner.keys import encode\nfrom demo.keys import _secret\n\nprint(encode(\"a\"), demo._inner.keys.encode(\"b\"), _secret())\n",
        ),
        (
            "tests/test_api.py",
            "from demo._inner.keys import encode\n\n\ndef test_encode() -> None:\n    assert encode(\"a\") == \"a\"\n",
        ),
    ] {
        fs::write(root.join(file), content).expect("the folder is writable");
    }

    let graph = graphed(&root.to_string_lossy()).expect("the folder exists");
    let mut shown: Vec<(String, Option<u32>)> = graph
        .packs
        .iter()
        .find(|pack| pack.language().label() == "python")
        .expect("the python pack exists")
        .integrity(&graph.root, &graph.repo)
        .iter()
        .filter(|finding| finding.rule.as_deref() == Some("private-import"))
        .map(|finding| (finding.file.to_string_lossy().to_string(), finding.line))
        .collect();
    shown.sort();
    assert_eq!(
        shown,
        [
            ("src/other/use.py".to_string(), Some(1)),
            ("src/other/use.py".to_string(), Some(2)),
            ("tests/test_api.py".to_string(), Some(1)),
        ],
        "the package's own module enters its interior; a sibling package and a test do not, \
         and a private name is the type checker's"
    );
    let reason = graph
        .packs
        .iter()
        .find(|pack| pack.language().label() == "python")
        .expect("the python pack exists")
        .integrity(&graph.root, &graph.repo)
        .into_iter()
        .find(|finding| finding.rule.as_deref() == Some("private-import"))
        .map(|finding| finding.reason)
        .expect("a finding is named");
    assert_eq!(
        reason,
        "imports demo._inner, the interior of demo; a module named with _ is entered from inside its package"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_type_alias_statement_defines_its_name_and_its_uses_resolve() {
    let root = std::env::temp_dir().join(format!("arbiter-alias-py-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src/demo")).expect("the folder is writable");
    for (file, content) in [
        ("pyproject.toml", "[project]\nname = \"demo\"\nversion = \"0\"\n"),
        (
            "src/demo/feed.py",
            "type FeedEntry = int | str\ntype Pair[T] = tuple[T, T]\n",
        ),
        (
            "src/demo/use.py",
            "from demo.feed import FeedEntry\nfrom demo.feed import Pair\n\n\ndef first(entries: Pair[FeedEntry]) -> FeedEntry:\n    return entries[0]\n",
        ),
    ] {
        fs::write(root.join(file), content).expect("the folder is writable");
    }

    let graph = graphed(&root.to_string_lossy()).expect("the folder exists");
    let defined: Vec<(String, usize)> = graph
        .defs
        .iter()
        .filter(|def| def.file.ends_with("src/demo/feed.py"))
        .map(|def| (def.name.clone(), def.line))
        .collect();
    assert_eq!(
        defined,
        [("FeedEntry".to_string(), 1), ("Pair".to_string(), 2)],
        "a plain and a generic alias are each the module's own name"
    );
    let used: Vec<&str> = graph
        .edges
        .iter()
        .filter(|edge| edge.file.ends_with("src/demo/use.py"))
        .map(|edge| graph.defs[edge.def].name.as_str())
        .collect();
    assert!(
        used.contains(&"FeedEntry") && used.contains(&"Pair"),
        "the importing file is a resolved use of each: {used:?}"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_class_standing_where_a_protocol_is_asked_names_it() {
    let root = std::env::temp_dir().join(format!("arbiter-doors-py-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src/demo")).expect("the folder is writable");
    fs::write(
        root.join("pyproject.toml"),
        "[project]\nname = \"demo\"\nversion = \"0\"\n",
    )
    .expect("the folder is writable");
    fs::write(
        root.join("src/demo/core.py"),
        "from typing import Protocol\n\n\nclass Completer(Protocol):\n    def complete(self, prompt: str) -> str: ...\n\n\nclass Anthropic:\n    def complete(self, prompt: str) -> str:\n        return prompt\n\n\nclass Named(Completer):\n    def complete(self, prompt: str) -> str:\n        return prompt\n\n\ndef asked(prompt: str, completer: Completer) -> str:\n    return completer.complete(prompt)\n\n\nprint(asked(\"hi\", Anthropic()))\nprint(asked(\"hi\", Named()))\n",
    )
    .expect("the folder is writable");

    let graph = graphed(&root.to_string_lossy()).expect("the folder exists");
    let shown: Vec<String> = graph
        .packs
        .iter()
        .find(|pack| pack.language().label() == "python")
        .expect("the python pack exists")
        .integrity(&graph.root, &graph.repo)
        .iter()
        .filter(|finding| finding.rule.as_deref() == Some("undeclared-protocol"))
        .map(|finding| finding.reason.clone())
        .collect();
    assert_eq!(
        shown,
        [
            "Anthropic stands where Completer is asked and names no such base; \
          a protocol satisfied by shape is still named"
        ]
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_class_standing_where_an_interface_is_asked_names_it() {
    let root = std::env::temp_dir().join(format!("arbiter-doors-ts-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src")).expect("the folder is writable");
    fs::write(
        root.join("package.json"),
        "{\n  \"name\": \"demo\",\n  \"version\": \"0.0.0\"\n}\n",
    )
    .expect("the folder is writable");
    fs::write(
        root.join("src/core.ts"),
        "interface Completer {\n  complete(prompt: string): string;\n}\n\nclass Anthropic {\n  complete(prompt: string): string {\n    return prompt;\n  }\n}\n\nclass Named implements Completer {\n  complete(prompt: string): string {\n    return prompt;\n  }\n}\n\nfunction asked(prompt: string, completer: Completer): string {\n  return completer.complete(prompt);\n}\n\nasked(\"hi\", new Anthropic());\nasked(\"hi\", new Named());\n",
    )
    .expect("the folder is writable");

    let graph = graphed(&root.to_string_lossy()).expect("the folder exists");
    let shown: Vec<String> = graph
        .packs
        .iter()
        .find(|pack| pack.language().label() == "typescript")
        .expect("the typescript pack exists")
        .integrity(&graph.root, &graph.repo)
        .iter()
        .filter(|finding| finding.rule.as_deref() == Some("undeclared-protocol"))
        .map(|finding| finding.reason.clone())
        .collect();
    assert_eq!(
        shown,
        [
            "Anthropic stands where Completer is asked and names no such base; \
          a protocol satisfied by shape is still named"
        ]
    );

    let _ = fs::remove_dir_all(&root);
}

// Each class the pack of a language finds standing unnamed where a protocol
// is asked, by its file and the reason given.
fn unnamed_doors(root: &std::path::Path, label: &str) -> Vec<(String, String)> {
    let graph = graphed(&root.to_string_lossy()).expect("the folder exists");
    graph
        .packs
        .iter()
        .find(|pack| pack.language().label() == label)
        .expect("the pack exists")
        .integrity(&graph.root, &graph.repo)
        .iter()
        .filter(|finding| finding.rule.as_deref() == Some("undeclared-protocol"))
        .map(|finding| {
            (
                finding.file.to_string_lossy().to_string(),
                finding.reason.clone(),
            )
        })
        .collect()
}

#[test]
fn a_python_call_is_held_to_the_function_it_reaches() {
    let root = std::env::temp_dir().join(format!("arbiter-doors-reach-py-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (file, text) in [
        ("kit/pyproject.toml", "[project]\nname = \"kit\"\nversion = \"0\"\n"),
        ("kit/src/kit/__init__.py", "from kit.doors import opened\n"),
        (
            "kit/src/kit/doors.py",
            "from typing import Protocol\n\n\nclass Keeper(Protocol):\n    def keep(self, item: str) -> str: ...\n\n\nclass Crate(Keeper):\n    def keep(self, item: str) -> str:\n        return item\n\n\ndef opened(keeper: Keeper) -> str:\n    return keeper.keep(\"x\")\n",
        ),
        ("desk/pyproject.toml", "[project]\nname = \"desk\"\nversion = \"0\"\n"),
        ("desk/src/desk/__init__.py", ""),
        (
            "desk/src/desk/app.py",
            "class Ledger:\n    def keep(self, item: str) -> str:\n        return item\n\n\ndef opened(ledger: Ledger) -> str:\n    return ledger.keep(\"x\")\n\n\nprint(opened(Ledger()))\n",
        ),
        (
            "desk/src/desk/lent.py",
            "from kit import opened\n\n\nclass Crate:\n    def keep(self, item: str) -> str:\n        return item\n\n\nprint(opened(Crate()))\n",
        ),
    ] {
        let path = root.join(file);
        fs::create_dir_all(path.parent().expect("the file sits in a folder"))
            .expect("the folder is writable");
        fs::write(path, text).expect("the folder is writable");
    }

    // The desk's own opened asks for no protocol, and its Crate is not the
    // kit's: one name in two files is two things.
    assert_eq!(
        unnamed_doors(&root, "python"),
        [(
            "desk/src/desk/lent.py".to_string(),
            "Crate stands where Keeper is asked and names no such base; \
             a protocol satisfied by shape is still named"
                .to_string()
        )]
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_typescript_call_is_held_to_the_function_it_reaches() {
    let root = std::env::temp_dir().join(format!("arbiter-doors-reach-ts-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (file, text) in [
        ("package.json", "{\n  \"name\": \"demo\",\n  \"version\": \"0.0.0\"\n}\n"),
        (
            "src/doors.ts",
            "export interface Keeper {\n  keep(item: string): string;\n}\n\nexport class Crate implements Keeper {\n  keep(item: string): string {\n    return item;\n  }\n}\n\nexport function opened(keeper: Keeper): string {\n  return keeper.keep(\"x\");\n}\n",
        ),
        ("src/shelf.ts", "export { opened } from \"./doors\";\n"),
        (
            "src/app.ts",
            "class Ledger {\n  keep(item: string): string {\n    return item;\n  }\n}\n\nfunction opened(ledger: Ledger): string {\n  return ledger.keep(\"x\");\n}\n\nopened(new Ledger());\n",
        ),
        (
            "src/lent.ts",
            "import { opened } from \"./shelf\";\n\nclass Crate {\n  keep(item: string): string {\n    return item;\n  }\n}\n\nopened(new Crate());\n",
        ),
    ] {
        let path = root.join(file);
        fs::create_dir_all(path.parent().expect("the file sits in a folder"))
            .expect("the folder is writable");
        fs::write(path, text).expect("the folder is writable");
    }

    assert_eq!(
        unnamed_doors(&root, "typescript"),
        [(
            "src/lent.ts".to_string(),
            "Crate stands where Keeper is asked and names no such base; \
             a protocol satisfied by shape is still named"
                .to_string()
        )]
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn an_image_whose_digest_a_template_fills_in_is_named_by_digest() {
    let root = std::env::temp_dir().join(format!("arbiter-chart-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("chart/templates")).expect("the folder is writable");
    fs::write(
        root.join("chart/templates/api.yaml"),
        "apiVersion: apps/v1\nkind: Deployment\nspec:\n  template:\n    spec:\n      containers:\n        - name: api\n          image: \"{{ .Values.image.repository }}@{{ .Values.image.digest }}\"\n        - name: side\n          image: \"{{ .Values.image.repository }}:{{ .Values.image.tag }}\"\n",
    )
    .expect("the folder is writable");

    let graph = graphed(&root.to_string_lossy()).expect("the folder exists");
    let shown: Vec<String> = graph
        .packs
        .iter()
        .find(|pack| pack.language().label() == "infra")
        .expect("the infra pack exists")
        .integrity(&graph.root, &graph.repo)
        .iter()
        .filter(|finding| finding.rule.as_deref() == Some("unpinned-image"))
        .map(|finding| format!("{} {}", finding.line.unwrap_or(0), finding.reason))
        .collect();
    // Nothing but a digest may follow the at sign, whatever the template
    // fills in; a tag a template fills in is a tag all the same.
    assert_eq!(
        shown,
        [
            "10 {{ .Values.image.repository }}:{{ .Values.image.tag }} is pulled by tag; \
          an image is named by digest, never by a tag alone"
        ]
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_broken_unit_declaration_is_named_never_read_as_virgin() {
    let root = std::env::temp_dir().join(format!("arbiter-units-record-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join(".arbiter")).expect("the folder is writable");
    fs::write(root.join(".arbiter/units.toml"), "[units. not toml")
        .expect("the folder is writable");
    let found = graphed(&root.to_string_lossy()).expect("the folder exists");
    let findings = arbiter::logic::laws::findings(&found);
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].rule.as_deref(), Some("unparsable-user-record"));
    assert!(findings[0]
        .reason
        .contains("the declared boundaries cannot be read"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_unit_declaration_of_the_wrong_form_is_named_where_it_is_written() {
    let root = std::env::temp_dir().join(format!("arbiter-units-form-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join(".arbiter")).expect("the folder is writable");
    let told = |record: &str| -> Vec<(Option<u32>, String)> {
        fs::write(root.join(".arbiter/units.toml"), record).expect("the folder is writable");
        let found = graphed(&root.to_string_lossy()).expect("the folder exists");
        arbiter::logic::laws::findings(&found)
            .into_iter()
            .filter(|finding| finding.rule.as_deref() == Some("unparsable-user-record"))
            .map(|finding| (finding.line, finding.reason))
            .collect()
    };

    let mistyped = told("[units.\".\"]\npublished = true\n");
    assert_eq!(
        mistyped.len(),
        1,
        "a value of the wrong type is one finding"
    );
    assert_eq!(mistyped[0].0, Some(2), "named at the line it is written on");
    assert!(
        mistyped[0].1.contains("expected a string"),
        "{}",
        mistyped[0].1
    );

    let misspelled = told("[units.\".\"]\nvisiblity = [\"apps/*\"]\n");
    assert_eq!(
        misspelled.len(),
        1,
        "a key the record does not know is one finding"
    );
    assert!(misspelled[0].1.contains("visiblity"), "{}", misspelled[0].1);
    assert_eq!(misspelled[0].0, Some(2), "a key is named at its own line");

    let inner = told("[units.\".\".inner.\"src\"]\ndeps = \"src/domain\"\n");
    assert_eq!(
        inner.len(),
        1,
        "a folder's entry is held to its form as a unit's is"
    );

    let _ = fs::remove_dir_all(&root);
}

// Each finding a record of the given text earns for not reading, by its
// line and its reason.
fn unread(name: &str, file: &str, text: &str) -> Vec<(Option<u32>, String)> {
    let root = std::env::temp_dir().join(format!("arbiter-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join(".arbiter")).expect("the folder is writable");
    fs::write(root.join(file), text).expect("the folder is writable");
    let found = graphed(&root.to_string_lossy()).expect("the folder exists");
    let told = arbiter::logic::laws::findings(&found)
        .into_iter()
        .filter(|finding| finding.rule.as_deref() == Some("unparsable-user-record"))
        .map(|finding| (finding.line, finding.reason))
        .collect();
    let _ = fs::remove_dir_all(&root);
    told
}

#[test]
fn a_convention_of_the_wrong_form_is_named_where_it_is_written() {
    let told = unread(
        "convention-form",
        ".arbiter/conventions.toml",
        "# what a library uses\n[python.alembic]\ndeclared = \"alembic\"\n",
    );
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].0, Some(3), "named at the line it is written on");
    assert!(
        told[0]
            .1
            .starts_with(".arbiter/conventions.toml does not parse; the record roots nothing: "),
        "{}",
        told[0].1
    );
}

#[test]
fn an_allowlist_of_the_wrong_form_is_named_never_read_as_no_policy() {
    let mistyped = unread(
        "licenses-type",
        ".arbiter/licenses.toml",
        "allow = \"MIT\"\n",
    );
    assert_eq!(mistyped.len(), 1, "{mistyped:?}");
    assert_eq!(mistyped[0].0, Some(1));
    assert!(
        mistyped[0]
            .1
            .starts_with(".arbiter/licenses.toml does not parse; the allowlist cannot be read: "),
        "{}",
        mistyped[0].1
    );

    let misspelled = unread(
        "licenses-key",
        ".arbiter/licenses.toml",
        "# what third parties may carry\nalow = [\"MIT\"]\n",
    );
    assert_eq!(misspelled.len(), 1, "{misspelled:?}");
    assert_eq!(misspelled[0].0, Some(2));
    assert!(misspelled[0].1.contains("alow"), "{}", misspelled[0].1);
}

#[test]
fn a_suppression_record_of_the_wrong_form_is_named_never_read_as_empty() {
    let misspelled = unread(
        "suppressions-key",
        ".arbiter/suppressions.toml",
        "[[suppresion]]\nrule = \"unused-dependency\"\n",
    );
    assert_eq!(misspelled.len(), 1, "{misspelled:?}");
    assert_eq!(misspelled[0].0, Some(1));
    assert!(
        misspelled[0]
            .1
            .starts_with(".arbiter/suppressions.toml does not parse; the record quiets nothing: "),
        "{}",
        misspelled[0].1
    );
    assert!(
        misspelled[0].1.contains("suppresion"),
        "{}",
        misspelled[0].1
    );

    let mistyped = unread(
        "suppressions-type",
        ".arbiter/suppressions.toml",
        "[[suppression]]\nrule = \"unused-dependency\"\nlanguage = \"python\"\n\
         packages = \"coverage\"\nunits = [\"*\"]\n",
    );
    assert_eq!(mistyped.len(), 1, "{mistyped:?}");
    assert_eq!(mistyped[0].0, Some(4));

    let unknown = unread(
        "suppressions-entry",
        ".arbiter/suppressions.toml",
        "# signed\n[[suppression]]\nrule = \"unused-dependency\"\nlanguage = \"python\"\n\
         package = [\"coverage\"]\nunits = [\"*\"]\n",
    );
    assert_eq!(unknown.len(), 1, "{unknown:?}");
    assert_eq!(unknown[0].0, Some(2), "named at the entry carrying it");
    assert!(unknown[0].1.contains("`package`"), "{}", unknown[0].1);
}

#[test]
fn a_recorded_suppression_is_placed_at_its_own_package() {
    let root = std::env::temp_dir().join(format!("arbiter-subject-line-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join(".arbiter")).expect("the folder is writable");
    fs::write(
        root.join(".arbiter/suppressions.toml"),
        "[[suppression]]\nrule = \"unused-dependency\"\nlanguage = \"python\"\n\
         packages = [\"coverage\"]\nunits = [\"app\"]\n\n\
         [[suppression]]\nrule = \"unused-dependency\"\nlanguage = \"rust\"\n\
         packages = [\n  \"serde\",\n  \"coverage\",\n]\nunits = [\"tool\"]\n",
    )
    .expect("the folder is writable");
    let (subjects, findings) = arbiter::logic::core::subjects::read(&root);
    assert!(findings.is_empty());
    let placed: Vec<(&str, &str, usize)> = subjects
        .iter()
        .map(|subject| {
            (
                subject.language.as_str(),
                subject.package.as_str(),
                subject.line,
            )
        })
        .collect();
    assert_eq!(
        placed,
        [
            ("python", "coverage", 4),
            ("rust", "serde", 11),
            ("rust", "coverage", 12)
        ]
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_broken_reference_is_named_never_read_as_virgin() {
    let root = std::env::temp_dir().join(format!("arbiter-record-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join(".arbiter")).expect("the folder is writable");
    fs::write(root.join(".arbiter/reference.json"), "{ not json").expect("the folder is writable");
    let broken = arbiter::logic::ledger::broken_record(&root);
    assert_eq!(broken.len(), 1);
    assert_eq!(broken[0].rule.as_deref(), Some("unparsable-user-record"));
    assert!(broken[0].reason.contains("the signature cannot be read"));
    fs::write(root.join(".arbiter/reference.json"), "{}").expect("the folder is writable");
    assert!(arbiter::logic::ledger::broken_record(&root).is_empty());
    let _ = fs::remove_dir_all(&root);
}

// Whether the records read one manifest as only listing members, read from
// disk the way a scan reads it: listed, then read as its ecosystem's marker.
fn lists_members(marker: &str, content: &str) -> bool {
    static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("arbiter-members-{}-{call}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("the folder is writable");
    fs::write(root.join(marker), content).expect("the folder is writable");
    let root = fs::canonicalize(&root).expect("the folder resolves");
    let listing = arbiter::logic::core::listing::list(
        &root,
        &[],
        &[],
        &std::collections::BTreeSet::new(),
        &mut || Ok(()),
    )
    .expect("the folder is listed");
    let records = arbiter::logic::core::ecosystems::ecosystems(&arbiter::logic::packs::languages())
        .expect("the records read");
    let markers = arbiter::logic::core::markers::read_markers(
        &root,
        &listing.files,
        &records,
        &mut || Ok(()),
    )
    .expect("the marker is read");
    let _ = fs::remove_dir_all(&root);
    markers.iter().any(|marker| marker.members_only)
}

// A Python unit named checks whose one test reaches a service, said by the
// record to hold tests that are not hermetic, with the files given beside.
fn non_hermetic(name: &str, said: &str, beside: &[(&str, &str)]) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("arbiter-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let written = [
        ("checks/pyproject.toml", "[project]\nname = \"checks\"\n"),
        (".arbiter/units.toml", said),
    ];
    for (path, content) in written.iter().chain(beside) {
        let file = root.join(path);
        fs::create_dir_all(file.parent().expect("a file sits in a folder"))
            .expect("the folder is writable");
        fs::write(file, content).expect("the folder is writable");
    }
    root
}

// Each finding of the rules given, as its place and what it says.
fn under(root: &std::path::Path, rules: &[&str]) -> Vec<(String, Option<u32>, String)> {
    let graph = graphed(&root.to_string_lossy()).expect("the folder exists");
    arbiter::logic::laws::findings(&graph)
        .into_iter()
        .filter(|finding| {
            finding
                .rule
                .as_deref()
                .is_some_and(|rule| rules.contains(&rule))
        })
        .map(|finding| {
            (
                finding.file.to_string_lossy().to_string(),
                finding.line,
                finding.reason,
            )
        })
        .collect()
}

// Each finding of the rules the non-hermetic entry is held by.
fn held_to_its_word(root: &std::path::Path) -> Vec<(String, Option<u32>, String)> {
    under(root, &["untested-source", "stale-unit-declaration"])
}

const LIVE_TEST: (&str, &str) = (
    "checks/tests/test_live.py",
    "from urllib.request import urlopen\n\n\ndef test_answers():\n    assert urlopen(\"http://localhost:8080\").status == 200\n",
);

const SAID: &str = "[units.\"checks\"]\nnon_hermetic_tests = \"the service as it is deployed\"\n";

#[test]
fn a_unit_whose_tests_are_not_hermetic_holds_tests_alone() {
    let alone = non_hermetic("tests-alone", SAID, &[LIVE_TEST]);
    assert!(
        held_to_its_word(&alone).is_empty(),
        "tests, and nothing the gate would leave untested"
    );
    let _ = fs::remove_dir_all(&alone);

    let beside = non_hermetic(
        "source-beside",
        SAID,
        &[
            LIVE_TEST,
            (
                "checks/client.py",
                "def call():\n    return 1\n\n\ndef recall():\n    return call()\n",
            ),
        ],
    );
    assert_eq!(
        held_to_its_word(&beside),
        [(
            "checks/client.py".to_string(),
            Some(1),
            "checks/client.py defines call outside a test, and the gate runs no test of checks"
                .to_string()
        )],
        "a file is named once, at the first thing it defines"
    );
    let _ = fs::remove_dir_all(&beside);
}

#[test]
fn a_unit_said_to_hold_non_hermetic_tests_is_stale_when_it_holds_none_or_names_no_need() {
    let none = non_hermetic("no-test", SAID, &[]);
    assert_eq!(
        held_to_its_word(&none),
        [(
            ".arbiter/units.toml".to_string(),
            Some(2),
            "checks says its tests are not hermetic and holds no test".to_string()
        )]
    );
    let _ = fs::remove_dir_all(&none);

    let unnamed = non_hermetic(
        "no-need",
        "[units.\"checks\"]\nnon_hermetic_tests = \" \"\n",
        &[LIVE_TEST],
    );
    assert_eq!(
        held_to_its_word(&unnamed),
        [(
            ".arbiter/units.toml".to_string(),
            Some(2),
            "checks says its tests are not hermetic and names nothing they need".to_string()
        )]
    );
    let _ = fs::remove_dir_all(&unnamed);
}

#[test]
fn what_the_gate_leaves_unrun_by_the_user_s_word_is_counted_in_the_ledger() {
    let root = non_hermetic("counted", SAID, &[LIVE_TEST]);
    assert_eq!(
        counted(&root),
        [(
            ".arbiter/units.toml".to_string(),
            2,
            "non_hermetic_tests checks the service as it is deployed".to_string(),
            "waived"
        )]
    );
    let _ = fs::remove_dir_all(&root);
}

const SET_UP: &str = "[units.\"checks\".tests]\n\
    setup = [\"docker\", \"compose\", \"up\", \"--wait\"]\n\
    teardown = [\"docker\", \"compose\", \"down\"]\n\
    environment_variables = { PLATFORM_URL = \"http://localhost:8080\" }\n\
    workers = 4\n";

#[test]
fn how_a_unit_s_tests_are_run_is_counted_in_the_ledger_as_stated() {
    let root = non_hermetic("set-up-counted", SET_UP, &[LIVE_TEST]);
    let file = ".arbiter/units.toml".to_string();
    assert_eq!(
        counted(&root),
        [
            (
                file.clone(),
                2,
                "setup checks docker compose up --wait".to_string(),
                "stated"
            ),
            (
                file.clone(),
                3,
                "teardown checks docker compose down".to_string(),
                "stated"
            ),
            (
                file.clone(),
                4,
                "environment_variables checks PLATFORM_URL=http://localhost:8080".to_string(),
                "stated"
            ),
            (file, 5, "workers checks 4".to_string(), "stated"),
        ]
    );
    assert!(held_to_its_word(&root).is_empty(), "an entry backed whole");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_unit_said_to_run_its_tests_some_way_is_stale_when_nothing_backs_what_its_entry_says() {
    let stale = |name: &str, said: &str, beside: &[(&str, &str)]| {
        let root = non_hermetic(name, said, beside);
        let found = held_to_its_word(&root);
        let _ = fs::remove_dir_all(&root);
        found
            .into_iter()
            .map(|(_, line, reason)| (line, reason))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        stale("set-up-no-test", SET_UP, &[]),
        [(
            Some(2),
            "checks says how its tests are run and holds no test".to_string()
        )]
    );
    assert_eq!(
        stale(
            "workers-no-test",
            "[units.\"checks\".tests]\nworkers = 4\n",
            &[]
        ),
        [(
            Some(2),
            "checks says how its tests are run and holds no test".to_string()
        )]
    );
    assert_eq!(
        stale(
            "set-up-torn-only",
            "[units.\"checks\".tests]\nteardown = [\"true\"]\n",
            &[LIVE_TEST]
        ),
        [(
            Some(2),
            "checks says how its tests are run and names a teardown with no setup".to_string()
        )]
    );
    assert_eq!(
        stale(
            "set-up-no-program",
            "[units.\"checks\".tests]\nsetup = []\n",
            &[LIVE_TEST]
        ),
        [(
            Some(2),
            "checks says how its tests are run and its setup names no program".to_string()
        )]
    );
    assert_eq!(
        stale(
            "set-up-unrun",
            "[units.\"checks\"]\nnon_hermetic_tests = \"the service as it is deployed\"\n\
             [units.\"checks\".tests]\nsetup = [\"true\"]\n",
            &[LIVE_TEST]
        ),
        [(
            Some(4),
            "checks says how its tests are run and that the gate runs none of them".to_string()
        )]
    );
}

// What the ledger counts in a repository: each entry's place, what it says,
// and whether it states a fact or waives a part of the bar.
fn counted(root: &std::path::Path) -> Vec<(String, usize, String, &'static str)> {
    let graph = graphed(&root.to_string_lossy()).expect("the folder exists");
    arbiter::logic::ledger::counted(&graph)
        .into_iter()
        .map(|entry| {
            (
                entry.file.to_string_lossy().to_string(),
                entry.line,
                entry.text,
                entry.word.kind().label(),
            )
        })
        .collect()
}

// Two Python units and what the units record says of them: tool, which its
// manifest offers as a program, and prober, whose manifest declares tool and
// whose code only starts it.
fn running(name: &str, said: &str, beside: &[(&str, &str)]) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("arbiter-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let written = [
        (
            "tool/pyproject.toml",
            "[project]\nname = \"tool\"\n\n[project.scripts]\ntool = \"tool.main:run\"\n",
        ),
        ("tool/tool/__init__.py", ""),
        ("tool/tool/main.py", "def run():\n    return 0\n"),
        (
            "prober/pyproject.toml",
            "[project]\nname = \"prober\"\ndependencies = [\"tool\"]\n",
        ),
        (
            "prober/prober.py",
            "import subprocess\n\n\ndef probe():\n    return subprocess.run([\"tool\"], check=False).returncode\n",
        ),
        (".arbiter/units.toml", said),
    ];
    for (path, content) in written.iter().chain(beside) {
        let file = root.join(path);
        fs::create_dir_all(file.parent().expect("a file sits in a folder"))
            .expect("the folder is writable");
        fs::write(file, content).expect("the folder is writable");
    }
    root
}

const USES: [&str; 5] = [
    "unused-dependency",
    "stale-unit-declaration",
    "stale-suppression",
    "uninvited-unit-use",
    "undeclared-unit-use",
];

const RUNS: &str = "[units.\"prober\"]\ninvokes = [\"tool\"]\n";

#[test]
fn a_unit_another_only_runs_is_used_by_the_one_whose_entry_says_so() {
    let unsaid = running("runs-unsaid", "", &[]);
    assert_eq!(
        under(&unsaid, &USES),
        [(
            "prober/pyproject.toml".to_string(),
            None,
            "tool is declared, and nothing in the unit reaches it".to_string()
        )],
        "no import reaches a unit that is only run"
    );
    let _ = fs::remove_dir_all(&unsaid);

    let said = running("runs-said", RUNS, &[]);
    assert!(under(&said, &USES).is_empty(), "{:?}", under(&said, &USES));
    let _ = fs::remove_dir_all(&said);

    let listed = running(
        "runs-listed",
        "[units.\"prober\"]\ndeps = [\"tool\"]\n",
        &[],
    );
    assert!(
        under(&listed, &USES).contains(&(
            ".arbiter/units.toml".to_string(),
            None,
            "prober declares tool and never uses it".to_string()
        )),
        "a dep no import reaches is stale until the entry says the unit is run"
    );
    let _ = fs::remove_dir_all(&listed);

    let both = running(
        "runs-both",
        "[units.\"prober\"]\ndeps = [\"tool\"]\ninvokes = [\"tool\"]\n",
        &[],
    );
    assert!(under(&both, &USES).is_empty(), "{:?}", under(&both, &USES));
    let _ = fs::remove_dir_all(&both);
}

#[test]
fn running_a_unit_is_using_it_and_the_declared_graph_holds_it() {
    let uninvited = running(
        "runs-uninvited",
        "[units.\"prober\"]\ndeps = []\ninvokes = [\"tool\"]\n\n\
         [units.\"tool\"]\nvisibility = [\"elsewhere\"]\n",
        &[],
    );
    assert_eq!(
        under(&uninvited, &["uninvited-unit-use", "undeclared-unit-use"]),
        [
            (
                ".arbiter/units.toml".to_string(),
                Some(3),
                "prober uses tool, which only elsewhere may".to_string()
            ),
            (
                ".arbiter/units.toml".to_string(),
                Some(3),
                "prober uses tool and does not declare it".to_string()
            )
        ],
        "the use is named where the record states it"
    );
    let _ = fs::remove_dir_all(&uninvited);
}

#[test]
fn saying_a_unit_runs_another_is_stale_when_none_sits_there_or_an_import_reaches_it() {
    let gone = running(
        "runs-gone",
        "[units.\"prober\"]\ninvokes = [\"tool\", \"gone\"]\n",
        &[],
    );
    assert_eq!(
        under(&gone, &["stale-unit-declaration"]),
        [(
            ".arbiter/units.toml".to_string(),
            Some(2),
            "prober says it invokes gone and no unit sits there".to_string()
        )]
    );
    let _ = fs::remove_dir_all(&gone);

    let imported = running(
        "runs-imported",
        RUNS,
        &[
            ("tool/tool/told.py", "def told():\n    return 1\n"),
            (
                "prober/direct.py",
                "from tool.told import told\n\n\ndef direct():\n    return told()\n",
            ),
        ],
    );
    assert_eq!(
        under(&imported, &["stale-unit-declaration"]),
        [(
            ".arbiter/units.toml".to_string(),
            Some(2),
            "prober says it invokes tool, which its imports already reach".to_string()
        )]
    );
    let _ = fs::remove_dir_all(&imported);
}

// The unit `prober` with a test reading two files by path from where it
// stands: one the unit `tool` holds, one the folder above every unit does.
fn reading(name: &str, said: &str) -> std::path::PathBuf {
    running(
        name,
        said,
        &[
            (
                "prober/tests/test_probe.py",
                "from pathlib import Path\n\nROOT = Path(__file__).parents[2]\n\n\n\
                 def test_rates():\n    \
                 assert (ROOT / \"tool\" / \"tables\" / \"rates.csv\").read_text()\n    \
                 assert (ROOT / \"notes\" / \"told.txt\").read_text()\n    \
                 assert (Path(__file__).parent / \"own.txt\").read_text()\n",
            ),
            ("prober/tests/own.txt", "own\n"),
            ("tool/tables/rates.csv", "rate\n1\n"),
            ("notes/told.txt", "told\n"),
        ],
    )
}

const READS: [&str; 2] = ["undeclared-read", "stale-unit-declaration"];

#[test]
fn a_file_reached_by_path_beyond_the_unit_s_cone_is_named_until_the_cone_holds_it() {
    let reached = |target: &str, line: u32| {
        (
            "prober/tests/test_probe.py".to_string(),
            Some(line),
            format!(
                "reaches {target} by path, which the cone of prober does not hold: \
                 a change there leaves its checks warm"
            ),
        )
    };
    let unsaid = reading("reads-unsaid", "");
    assert_eq!(
        under(&unsaid, &READS),
        [
            reached("tool/tables/rates.csv", 7),
            reached("notes/told.txt", 8)
        ],
        "a file of the unit itself is in its cone; one of another unit, or of none, is not"
    );
    let _ = fs::remove_dir_all(&unsaid);

    let run = reading("reads-run", RUNS);
    assert_eq!(
        under(&run, &READS),
        [reached("notes/told.txt", 8)],
        "a unit stood on is in the cone whole"
    );
    let _ = fs::remove_dir_all(&run);

    let said = reading(
        "reads-said",
        "[units.\"prober\"]\nreads = [\"//notes\", \"//tool/tables/rates.csv\"]\n",
    );
    assert!(
        under(&said, &READS).is_empty(),
        "{:?}",
        under(&said, &READS)
    );
    assert_eq!(
        counted(&said)
            .into_iter()
            .map(|(_, line, text, kind)| (line, text, kind))
            .collect::<Vec<_>>(),
        [
            (2, "reads prober //notes".to_string(), "stated"),
            (
                2,
                "reads prober //tool/tables/rates.csv".to_string(),
                "stated"
            )
        ],
        "what the unit is said to read is the user's word, and counted"
    );
    let _ = fs::remove_dir_all(&said);
}

#[test]
fn saying_a_unit_reads_a_path_is_stale_when_nothing_is_listed_there_or_the_unit_holds_it() {
    let stale = reading(
        "reads-stale",
        "[units.\"prober\"]\nreads = [\"//notes\", \"//gone\", \"tests\", \"//tool/tables\"]\n",
    );
    assert_eq!(
        under(&stale, &READS),
        [
            (
                ".arbiter/units.toml".to_string(),
                Some(2),
                "prober says it reads //gone and nothing is listed there".to_string()
            ),
            (
                ".arbiter/units.toml".to_string(),
                Some(2),
                "prober says it reads tests, which the unit holds itself".to_string()
            )
        ]
    );
    let _ = fs::remove_dir_all(&stale);
}

#[test]
fn a_suppression_quiets_nothing_beside_the_entry_saying_the_unit_is_run() {
    let quieted = "[[suppression]]\nrule = \"unused-dependency\"\nlanguage = \"python\"\n\
                   packages = [\"tool\"]\nunits = [\"prober\"]\n";
    let alone = running(
        "runs-quieted",
        "",
        &[(".arbiter/suppressions.toml", quieted)],
    );
    assert!(
        under(&alone, &USES).is_empty(),
        "{:?}",
        under(&alone, &USES)
    );
    let _ = fs::remove_dir_all(&alone);

    let beside = running(
        "runs-twice",
        RUNS,
        &[(".arbiter/suppressions.toml", quieted)],
    );
    assert_eq!(
        under(&beside, &USES)
            .into_iter()
            .map(|(file, line, _)| (file, line))
            .collect::<Vec<_>>(),
        [(".arbiter/suppressions.toml".to_string(), Some(4))],
        "one use is said one way"
    );
    let _ = fs::remove_dir_all(&beside);
}

#[test]
fn what_the_user_states_of_a_unit_is_counted_in_the_ledger() {
    let root = running(
        "runs-counted",
        "[units.\"prober\"]\ninvokes = [\"tool\"]\n\n\
         [units.\"tool\"]\npublished = \"the people who install it\"\n",
        &[],
    );
    assert_eq!(
        counted(&root),
        [
            (
                ".arbiter/units.toml".to_string(),
                2,
                "invokes prober tool".to_string(),
                "stated"
            ),
            (
                ".arbiter/units.toml".to_string(),
                5,
                "published tool the people who install it".to_string(),
                "stated"
            )
        ]
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_unit_published_to_no_one_named_is_stale() {
    let root = running(
        "published-unnamed",
        "[units.\"tool\"]\npublished = \" \"\n",
        &[],
    );
    assert_eq!(
        under(&root, &["stale-unit-declaration"]),
        [(
            ".arbiter/units.toml".to_string(),
            Some(2),
            "tool is published and names no one it serves".to_string()
        )]
    );
    let _ = fs::remove_dir_all(&root);
}

const SHUT: &str = "[units.\"tool\"]\nvisibility = [\"elsewhere\"]\n";

#[test]
fn an_import_landing_in_an_entry_point_or_a_test_is_a_use_of_its_unit() {
    let entered = running(
        "lands-entry",
        SHUT,
        &[(
            "prober/prober.py",
            "from tool.main import run\n\n\ndef probe():\n    return run()\n",
        )],
    );
    assert_eq!(
        under(&entered, &["uninvited-unit-use"]),
        [(
            "prober/prober.py".to_string(),
            Some(1),
            "prober uses tool, which only elsewhere may".to_string()
        )],
        "the file a manifest offers as a program is reached like any other"
    );
    let _ = fs::remove_dir_all(&entered);

    let helped = running(
        "lands-test",
        SHUT,
        &[
            ("tool/tool/tests/helpers.py", "def made():\n    return 1\n"),
            (
                "prober/tests/test_probe.py",
                "from tool.tests.helpers import made\n\n\ndef test_made():\n    assert made() == 1\n",
            ),
        ],
    );
    assert_eq!(
        under(&helped, &["uninvited-unit-use"]),
        [(
            "prober/tests/test_probe.py".to_string(),
            Some(1),
            "prober uses tool, which only elsewhere may".to_string()
        )],
        "a helper another unit's tests offer is reached like any other"
    );
    let named: Vec<String> = under(&helped, &["dead-symbol", "tests-only-symbol"])
        .into_iter()
        .map(|(_, _, reason)| reason)
        .collect();
    assert_eq!(
        named,
        ["probe has no user anywhere"],
        "what an entry point or a test defines lives without a user"
    );
    let _ = fs::remove_dir_all(&helped);
}

#[test]
fn what_a_test_offers_is_no_part_of_the_order_inside_its_unit() {
    let root = std::env::temp_dir().join(format!("arbiter-test-order-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let written = [
        ("pyproject.toml", "[project]\nname = \"kept\"\n"),
        ("kept/__init__.py", ""),
        ("kept/store/__init__.py", ""),
        ("kept/store/shelf.py", "def shelved():\n    return 1\n"),
        (
            "kept/store/test_shelf.py",
            "from kept.tests.helpers import filled\n\n\ndef test_filled():\n    assert filled() == 1\n",
        ),
        ("kept/tests/__init__.py", ""),
        (
            "kept/tests/helpers.py",
            "from kept.store.shelf import shelved\n\n\ndef filled():\n    return shelved()\n",
        ),
    ];
    for (path, content) in written {
        let file = root.join(path);
        fs::create_dir_all(file.parent().expect("a file sits in a folder"))
            .expect("the folder is writable");
        fs::write(file, content).expect("the folder is writable");
    }
    assert!(
        under(&root, &["sibling-cycle"]).is_empty(),
        "a test using a helper that uses the code under test closes no cycle: {:?}",
        under(&root, &["sibling-cycle"])
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_test_s_use_is_no_part_of_the_order_inside_its_unit() {
    let root = std::env::temp_dir().join(format!("arbiter-test-user-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let written = [
        ("pyproject.toml", "[project]\nname = \"kept\"\n"),
        ("kept/__init__.py", ""),
        ("kept/store/__init__.py", ""),
        ("kept/store/shelf.py", "def shelved():\n    return 1\n"),
        ("kept/stock/__init__.py", ""),
        (
            "kept/stock/count.py",
            "from kept.store.shelf import shelved\n\n\ndef counted():\n    return shelved()\n",
        ),
        (
            "kept/store/test_shelf.py",
            "from kept.stock.count import counted\n\n\ndef test_counted():\n    assert counted() == 1\n",
        ),
    ];
    for (path, content) in written {
        let file = root.join(path);
        fs::create_dir_all(file.parent().expect("a file sits in a folder"))
            .expect("the folder is writable");
        fs::write(file, content).expect("the folder is writable");
    }
    assert!(
        under(&root, &["sibling-cycle"]).is_empty(),
        "the source has an order, and a test builds nothing: {:?}",
        under(&root, &["sibling-cycle"])
    );

    fs::write(
        root.join("kept/store/shelf.py"),
        "from kept.stock.count import counted\n\n\ndef shelved():\n    return counted()\n",
    )
    .expect("the folder is writable");
    assert_eq!(
        under(&root, &["sibling-cycle"]),
        [(
            "kept".to_string(),
            None,
            "the children of kept form a cycle: kept/stock <-> kept/store".to_string()
        )],
        "source reaching back closes the cycle"
    );
    let _ = fs::remove_dir_all(&root);
}
