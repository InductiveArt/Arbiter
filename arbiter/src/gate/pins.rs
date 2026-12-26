use std::fs;
use std::path::Path;
use std::thread;

use crate::domain::ecosystem::Pin;
use crate::logic::core::digest::Digest;
use crate::logic::core::toolchains::command;
use crate::logic::core::toolchains::provider;

// The one flag every pinned program answers, starting nothing of its work.
const ANSWER: &str = "--version";

// Each pin fetched, side by side, and for each how it went, in the order
// given: a pin that answered once on this machine is stamped in the home,
// where its launcher keeps what it fetched, and is never started here again;
// one that does not answer says what its start printed, and leaves no stamp.
pub fn fetch(home: &Path, pins: &[Pin]) -> Vec<Result<(), String>> {
    thread::scope(|scope| {
        let running: Vec<_> = pins
            .iter()
            .map(|pin| scope.spawn(|| fetched(home, pin)))
            .collect();
        running
            .into_iter()
            .map(|one| {
                one.join()
                    .unwrap_or_else(|_| Err("its fetch panicked".to_string()))
            })
            .collect()
    })
}

// A stamp that cannot be written only costs the next run a start.
fn fetched(home: &Path, pin: &Pin) -> Result<(), String> {
    let stamp = home.join("pins").join(stamp(pin));
    if stamp.is_file() {
        return Ok(());
    }
    let Some((program, arguments)) = pin.start.split_first() else {
        return Err("its record names no program starting it".to_string());
    };
    eprintln!("arbiter: fetching {} in {}", pin.name, home.display());
    // Started where no project sits, so the launcher reads no unit's own.
    let apart = home.join("empty");
    fs::create_dir_all(&apart)
        .map_err(|error| format!("{} could not be made: {error}", apart.display()))?;
    let output = command(program, &[])?
        .args(arguments)
        .arg(ANSWER)
        .current_dir(&apart)
        .output()
        .map_err(|error| format!("{program} did not start: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "{} {ANSWER} printed\n{}{}",
            pin.start.join(" "),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr).trim_end()
        ));
    }
    if fs::create_dir_all(home.join("pins")).is_ok() {
        let _ = fs::write(&stamp, pin.start.join(" "));
    }
    Ok(())
}

// What a fetched pin stands for: the words starting it and the toolchain
// they start, whose caches hold it.
fn stamp(pin: &Pin) -> String {
    let mut digest = Digest::new();
    for word in &pin.start {
        digest.eat(word.as_bytes());
        digest.eat(b"\0");
    }
    let toolchain = pin
        .start
        .first()
        .and_then(|program| provider(program).ok().flatten());
    if let Some(toolchain) = toolchain {
        digest.eat(format!("{}-{}", toolchain.name, toolchain.version).as_bytes());
    }
    digest.hex()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::fetch;
    use crate::domain::ecosystem::Pin;

    fn pin(name: &str, script: &str) -> Pin {
        Pin {
            name: name.to_string(),
            start: vec!["sh".to_string(), "-c".to_string(), script.to_string()],
        }
    }

    #[test]
    fn a_pin_is_fetched_once_on_a_machine_and_one_that_cannot_be_says_what_its_start_printed() {
        let made = std::env::temp_dir().join(format!("arbiter-pins-{}", std::process::id()));
        let _ = fs::remove_dir_all(&made);
        let home = made.join("home");
        let counted = made.join("count");
        fs::create_dir_all(&made).expect("the folder is writable");
        let pins = [
            pin("kept", &format!("echo fetched >> {}", counted.display())),
            pin(
                "lost",
                &format!(
                    "echo fetched >> {}; echo the index is unreachable >&2; exit 2",
                    counted.display()
                ),
            ),
        ];
        let fetches = || {
            fs::read_to_string(&counted)
                .unwrap_or_default()
                .lines()
                .count()
        };

        let first = fetch(&home, &pins);
        assert_eq!(first[0], Ok(()));
        let said = first[1].as_ref().expect_err("its start exited with 2");
        assert!(
            said.contains("the index is unreachable"),
            "what its start printed is told: {said}"
        );
        assert_eq!(fetches(), 2, "each pin is started once");

        let again = fetch(&home, &pins);
        assert_eq!(again[0], Ok(()));
        assert!(again[1].is_err());
        assert_eq!(
            fetches(),
            3,
            "a pin that answered is never fetched again, and one that did not is"
        );
        let _ = fs::remove_dir_all(&made);
    }
}
