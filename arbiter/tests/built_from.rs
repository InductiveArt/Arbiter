use std::env;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process;

#[path = "../build/built_from.rs"]
mod built_from;

const RUN_BY: [(&str, &str); 1] = [("runner", "../runner")];

// A binary's package beside the one package a program is run by, and a
// third party both are locked to.
fn repository(name: &str) -> PathBuf {
    let root = env::temp_dir().join(format!("arbiter-built-from-{name}-{}", process::id()));
    let _ = fs::remove_dir_all(&root);
    for (file, content) in [
        (
            "binary/Cargo.toml",
            "[package]\nname = \"binary\"\nversion = \"0.0.1\"\n\n[dependencies]\n\
             runner = { path = \"../runner\" }\nthird = \"1\"\n",
        ),
        (
            "binary/Cargo.lock",
            "version = 4\n\n[[package]]\nname = \"binary\"\nversion = \"0.0.1\"\n\
             dependencies = [\n \"runner\",\n \"third\",\n]\n\n\
             [[package]]\nname = \"runner\"\nversion = \"0.1.0\"\n\n\
             [[package]]\nname = \"third\"\nversion = \"1.0.0\"\n\
             source = \"registry+https://example.com/index\"\nchecksum = \"aa\"\n",
        ),
        ("binary/src/main.rs", "fn main() {}\n"),
        ("binary/src/command.rs", "pub fn run() {}\n"),
        ("runner/Cargo.toml", "[package]\nname = \"runner\"\n"),
        ("runner/src/lib.rs", "pub mod start;\n"),
        ("runner/src/start.rs", "pub fn start() {}\n"),
        ("runner/tests/starts.rs", "#[test]\nfn starts() {}\n"),
    ] {
        let file = root.join(file);
        fs::create_dir_all(file.parent().expect("a file sits in a folder"))
            .expect("the folder is made");
        fs::write(file, content).expect("the file is written");
    }
    root
}

fn told(root: &Path) -> String {
    built_from::built_from(&root.join("binary"), "binary", &RUN_BY, "rustc 1")
        .expect("what a program is run by is read")
}

fn replace(root: &Path, file: &str, old: &str, new: &str) {
    let content = fs::read_to_string(root.join(file)).expect("the file is read");
    assert_eq!(content.matches(old).count(), 1, "{file} says {old} once");
    fs::write(root.join(file), content.replace(old, new)).expect("the file is written");
}

#[test]
fn what_a_program_is_run_by_stays_the_same_under_a_release_and_a_change_elsewhere_in_the_binary() {
    let root = repository("kept");
    let first = told(&root);
    assert_eq!(first.len(), 16);
    assert_eq!(told(&root), first);
    replace(&root, "binary/Cargo.toml", "0.0.1", "0.0.2");
    replace(&root, "binary/Cargo.lock", "0.0.1", "0.0.2");
    assert_eq!(told(&root), first, "the binary's own version is a release");
    replace(&root, "binary/src/command.rs", "run", "ran");
    assert_eq!(told(&root), first, "the rest of the binary runs no program");
    replace(&root, "runner/tests/starts.rs", "starts()", "started()");
    assert_eq!(told(&root), first, "a test is compiled into no binary");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn each_thing_a_program_is_run_by_changes_what_the_binary_tells() {
    type Change = fn(&Path);
    let changes: [(&str, Change); 7] = [
        ("a file of a package a program is run by", |root| {
            replace(root, "runner/src/start.rs", "{}", "{ let _ = 1; }")
        }),
        ("a file added to it", |root| {
            fs::write(root.join("runner/src/stop.rs"), "").expect("the file is written")
        }),
        ("its manifest", |root| {
            replace(
                root,
                "runner/Cargo.toml",
                "\"runner\"\n",
                "\"runner\"\n[features]\n",
            )
        }),
        ("a third party locked to another version", |root| {
            replace(root, "binary/Cargo.lock", "1.0.0", "1.0.1")
        }),
        ("the file the binary starts in", |root| {
            replace(root, "binary/src/main.rs", "{}", "{ let _ = 1; }")
        }),
        ("what the binary asks of a package", |root| {
            replace(root, "binary/Cargo.toml", "third = \"1\"", "third = \"2\"")
        }),
        ("a build script given to it", |root| {
            fs::write(root.join("runner/build.rs"), "fn main() {}\n").expect("the file is written")
        }),
    ];
    for (index, (what, change)) in changes.into_iter().enumerate() {
        let root = repository(&format!("changed-{index}"));
        let before = told(&root);
        change(&root);
        assert_ne!(told(&root), before, "{what} changed");
        let _ = fs::remove_dir_all(&root);
    }
    let root = repository("compiled");
    let binary = root.join("binary");
    assert_ne!(
        built_from::built_from(&binary, "binary", &RUN_BY, "rustc 2"),
        Ok(told(&root)),
        "another compiler builds another binary"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_package_the_lock_holds_from_a_folder_is_refused_until_it_is_named() {
    let root = repository("unnamed");
    replace(
        &root,
        "binary/Cargo.lock",
        "[[package]]\nname = \"runner\"",
        "[[package]]\nname = \"other\"\nversion = \"0.1.0\"\n\n[[package]]\nname = \"runner\"",
    );
    assert_eq!(
        built_from::built_from(&root.join("binary"), "binary", &RUN_BY, "rustc 1"),
        Err(
            "the lock holds other from a folder, and what a program is run by does not name it"
                .to_string()
        )
    );
    let _ = fs::remove_dir_all(&root);
}
