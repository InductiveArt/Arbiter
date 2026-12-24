use crate::domain::ecosystem::Ecosystem;
use crate::domain::ecosystem::Pin;
use crate::gate::pins::fetch;
use crate::logic::core::home::home;
use crate::logic::core::repository::is_test;
use crate::logic::core::toolchains::provider;
use std::path::Path;
use std::process::Command;

// The machine's own gaps: every axiom a present pack stands on that arbiter
// could not provide or the machine does not answer, then every program a
// present pack pins that could not be fetched. A toolchain arbiter provides
// is unpacked into its home now, once, and a pin fetched now, once, so no
// run waits on either. A gap is a broken machine, so the caller stops before
// running anything.
pub fn preflight(root: &Path) -> Vec<String> {
    let languages = crate::logic::packs::languages();
    // A folder that cannot be read leaves no gap to name: the run says why.
    let Ok(repo) = root
        .canonicalize()
        .map_err(|error| error.to_string())
        .and_then(|root| crate::logic::core::units::scan(&root, &languages))
    else {
        return Vec::new();
    };
    let mut needed: std::collections::BTreeMap<&str, Vec<&str>> = Default::default();
    let mut pinned: Vec<(&str, Pin)> = Vec::new();
    for language in &languages {
        let Some(manifest) = language.manifest() else {
            continue;
        };
        // A manifest on a test path is a fixture's: its language demands nothing.
        let present = repo.manifests.iter().any(|path| {
            if path.file_name().is_none_or(|name| name != manifest) {
                return false;
            }
            let unit = repo.unit_of(path);
            let home = repo.units[unit].path.clone();
            !is_test(&home)
        });
        if !present {
            continue;
        }
        for binary in language.axioms() {
            needed.entry(binary).or_default().push(language.label());
        }
        // A record that does not read leaves no pin to fetch: the run says why.
        if let Some(Ok(record)) = language.adapter().map(Ecosystem::read) {
            pinned.extend(record.pins.into_iter().map(|pin| (language.label(), pin)));
        }
    }
    let home = home();
    let mut missing = Vec::new();
    for (binary, labels) in needed {
        let gap = match provider(binary) {
            Err(reason) => Some(reason),
            Ok(Some(toolchain)) => {
                if !toolchain.present(&home) {
                    eprintln!(
                        "arbiter: providing {} {} in {}",
                        toolchain.name,
                        toolchain.version,
                        home.display()
                    );
                }
                toolchain.provided(&home).err()
            }
            Ok(None) if answers(binary) => None,
            Ok(None) => Some(format!("{binary} is not on this machine")),
        };
        if let Some(gap) = gap {
            missing.push(format!(
                "{gap}, and {} units stand on it",
                labels.join(" and ")
            ));
        }
    }
    missing.dedup();
    // A pin is fetched by a toolchain: with one missing, its gap is the gap.
    if missing.is_empty() {
        let pins: Vec<Pin> = pinned.iter().map(|(_, pin)| pin.clone()).collect();
        for ((label, pin), fetched) in pinned.iter().zip(fetch(&home, &pins)) {
            if let Err(reason) = fetched {
                missing.push(format!(
                    "{} could not be fetched, and {label} units stand on it: {reason}",
                    pin.name
                ));
            }
        }
    }
    missing
}

// Whether the binary exists and answers; --version is the one flag they all take.
fn answers(binary: &str) -> bool {
    Command::new(binary)
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

#[cfg(test)]
mod tests {
    use super::answers;

    #[test]
    fn an_absent_binary_does_not_answer_and_a_present_one_does() {
        assert!(answers("true"));
        assert!(!answers("surely-no-machine-carries-this-binary"));
    }
}
