use std::env;
use std::path::PathBuf;
use std::process::Command;
use std::process::ExitCode;

mod built_from;

// The packages of this repository a program is run by, each with its folder
// from this one: the one that starts it, and the runner whose attempt it is.
const RUN_BY: [(&str, &str); 2] = [
    ("program_runner", "../program_runner"),
    ("task_runner", "../task_runner"),
];

// The compiler as it tells itself, then everything cargo tells this build of
// what it asked the compiler: the target, the profile, and each setting the
// code is compiled under.
fn compiled() -> Result<String, String> {
    let compiler = env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let told = Command::new(&compiler)
        .arg("-vV")
        .output()
        .map_err(|error| format!("{compiler} does not run: {error}"))?;
    let mut compiled = String::from_utf8_lossy(&told.stdout).into_owned();
    let mut asked: Vec<(String, String)> = env::vars()
        .filter(|(variable, _)| {
            [
                "TARGET",
                "PROFILE",
                "OPT_LEVEL",
                "DEBUG",
                "CARGO_ENCODED_RUSTFLAGS",
            ]
            .contains(&variable.as_str())
                || variable.starts_with("CARGO_CFG_")
        })
        .collect();
    asked.sort();
    for (variable, value) in asked {
        compiled.push_str(&format!("{variable}={value}\n"));
    }
    Ok(compiled)
}

// The binary is told what a program is run by, so the task running one tells
// it in turn, and a build that changed none of it keeps every result.
fn main() -> ExitCode {
    let package = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let name = env::var("CARGO_PKG_NAME").unwrap_or_default();
    let digest =
        compiled().and_then(|compiled| built_from::built_from(&package, &name, &RUN_BY, &compiled));
    match digest {
        Ok(digest) => println!("cargo:rustc-env=ARBITER_PROGRAMS_BUILT_FROM={digest}"),
        Err(reason) => {
            eprintln!("arbiter: {reason}");
            return ExitCode::FAILURE;
        }
    }
    for read in ["Cargo.lock", "Cargo.toml", "src/main.rs", "build"] {
        println!("cargo:rerun-if-changed={read}");
    }
    for (_, folder) in RUN_BY {
        println!("cargo:rerun-if-changed={folder}");
    }
    ExitCode::SUCCESS
}
