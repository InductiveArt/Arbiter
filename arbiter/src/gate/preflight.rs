use crate::logic::core::home::home;
use crate::logic::core::repository::is_test;
use crate::logic::core::toolchains::provider;
use std::path::Path;
use std::process::Command;

// The machine's own gaps: every axiom a present pack stands on that arbiter
// could not provide or the machine does not answer. A toolchain arbiter
// provides is unpacked into its home now, once, so no run waits on it. A gap
// is a broken machine, so the caller stops before running anything.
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
