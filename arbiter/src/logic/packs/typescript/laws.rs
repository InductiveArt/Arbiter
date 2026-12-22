mod compiler_options;
mod entry;
mod off_channel_dependency;
mod phantom_import;
mod reexport;
mod undeclared_dependency;
mod undeclared_protocol;
mod unset_dial;
mod unused_dependency;

use std::path::Path;

use crate::domain::finding::Finding;
use crate::logic::core::repository::Repo;
use crate::logic::core::toolchains::command;
use crate::logic::packs::typescript::language::unjudged;
use crate::logic::packs::typescript::language::MANIFEST;
use crate::logic::packs::typescript::packages::declared_packages;
use crate::logic::packs::typescript::reading::Reading;
use crate::logic::packs::typescript::routes::manifest_routes;
use crate::logic::packs::typescript::surfaces::surface_definitions;

// The compiler, asked for the options a unit's tsconfig resolves to: the
// same pinned one the record checks the unit's types by.
const RESOLVE: [&str; 8] = [
    "npx",
    "--yes",
    "--package",
    "typescript@7.0.2",
    "tsc",
    "--showConfig",
    "-p",
    ".",
];

// Every law the TypeScript pack holds over its readings, in the order they
// are told. A surface holding definitions is at once the offering file and
// the defining file, and every law telling the two roles apart misreads it.
pub fn instances(readings: &[Reading], root: &Path, repo: &Repo) -> Vec<Finding> {
    let routes = manifest_routes(root, repo);
    let defined = surface_definitions(root, &routes.surfaces);
    let mut findings = reexport::instances(readings, repo, &routes, &defined);
    // An unjudged file's imports reach and are held to nothing: the laws
    // judging an import read the judged files, the law counting what is
    // reached reads every one.
    let judged: Vec<&Reading> = readings
        .iter()
        .filter(|reading| !unjudged(&reading.file.to_string_lossy()))
        .collect();
    let declared = declared_packages(root, repo);
    findings.extend(undeclared_dependency::instances(
        &judged, repo, &routes, &declared,
    ));
    findings.extend(phantom_import::instances(&judged, repo, &routes));
    findings.extend(unused_dependency::instances(
        readings, root, repo, &declared,
    ));
    findings.extend(undeclared_protocol::instances(readings, repo, &routes));
    findings.extend(entry::instances(&judged, repo, &routes, &defined));
    findings
}

// The dials of one unit: the compiler options its tsconfig resolves to, then
// its manifest's third parties; a note when the compiler gives no answer.
pub fn dials(home: &Path, folder: &Path) -> (Vec<Finding>, Vec<String>) {
    let finished = command(RESOLVE[0]).and_then(|mut command| {
        command
            .args(&RESOLVE[1..])
            .current_dir(folder)
            .output()
            .map_err(|error| format!("{} did not start: {error}", RESOLVE[0]))
    });
    let output = match finished {
        Ok(output) => output,
        Err(reason) => return (Vec::new(), vec![reason]),
    };
    if !output.status.success() {
        return (vec![unset_dial::missing(home)], Vec::new());
    }
    let Ok(resolved) = serde_json::from_slice::<serde_json::Value>(&output.stdout) else {
        return (
            Vec::new(),
            vec!["tsc --showConfig answered something unreadable".to_string()],
        );
    };
    let options = resolved
        .get("compilerOptions")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let mut found = compiler_options::instances(&options, home);
    if let Ok(manifest) = std::fs::read_to_string(folder.join(MANIFEST)) {
        if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&manifest) {
            found.extend(off_channel_dependency::instances(&parsed, home));
        }
    }
    (found, Vec::new())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::compiler_options;
    use super::off_channel_dependency;
    use super::RESOLVE;
    use crate::domain::ecosystem::Ecosystem;
    use crate::logic::packs::typescript::language::ADAPTER;

    #[test]
    fn the_compiler_asked_for_a_unit_s_options_is_the_one_the_record_checks_its_types_by() {
        let record: Ecosystem = toml::from_str(ADAPTER).expect("the record reads");
        let checked = record
            .tools
            .iter()
            .find(|tool| tool.run.iter().any(|word| word == "tsc"))
            .expect("the record checks types");
        let pinned = RESOLVE
            .iter()
            .position(|word| *word == "tsc")
            .expect("tsc is asked")
            + 1;
        let pin: Vec<&str> = checked
            .run
            .iter()
            .take(pinned)
            .map(String::as_str)
            .collect();
        assert_eq!(
            pin,
            RESOLVE[..pinned],
            "{} runs another compiler than the one asked for the options",
            checked.name
        );
    }

    #[test]
    fn a_dependency_outside_the_registry_or_workspace_is_named() {
        let manifest = serde_json::json!({
            "dependencies": {
                "lodash": "^4.17.21",
                "ui": "workspace:*",
                "forked": "github:x/forked",
                "grabbed": "https://example.com/pkg.tgz"
            },
            "devDependencies": { "linked": "link:../elsewhere" }
        });
        let findings = off_channel_dependency::instances(&manifest, Path::new("u"));
        assert!(findings.iter().any(|finding| finding
            .reason
            .starts_with("dependencies.forked is \"github:x/forked\";")));
        assert!(findings
            .iter()
            .any(|finding| finding.reason.contains("dependencies.grabbed")));
        assert!(findings
            .iter()
            .any(|finding| finding.reason.contains("devDependencies.linked")));
        assert_eq!(findings.len(), 3);
    }

    #[test]
    fn a_git_dependency_is_a_locked_channel_only_at_a_full_commit() {
        let commit = "a80ee0d831a8ee69f1fad5b4673491847975eb26";
        let manifest = serde_json::json!({
            "dependencies": {
                "hosted": format!("github:demo/hosted#{commit}"),
                "plain": format!("git+https://example.com/demo/plain.git#{commit}"),
                "keyed": format!("git+ssh://git@example.com/demo/keyed.git#{commit}"),
                "ranged": "github:demo/ranged#semver:^1.0.0",
                "short": "github:demo/short#a80ee0d",
                "tagged": "git+https://example.com/demo/tagged.git#v1.0.0"
            }
        });
        let reasons: Vec<String> = off_channel_dependency::instances(&manifest, Path::new("u"))
            .into_iter()
            .map(|finding| finding.reason)
            .collect();
        let pin = "a git dependency is pinned by its full commit hash";
        assert_eq!(
            reasons,
            [
                format!("dependencies.ranged is \"github:demo/ranged#semver:^1.0.0\"; {pin}"),
                format!("dependencies.short is \"github:demo/short#a80ee0d\"; {pin}"),
                format!(
                    "dependencies.tagged is \"git+https://example.com/demo/tagged.git#v1.0.0\"; {pin}"
                ),
            ]
        );
    }

    #[test]
    fn the_bar_names_each_unset_option_and_leaves_a_met_one() {
        let options = serde_json::json!({ "strict": true });
        let findings = compiler_options::instances(&options, Path::new("u"));
        assert!(findings
            .iter()
            .any(|finding| finding.reason.contains("noUnusedLocals is unset")));
        assert!(!findings
            .iter()
            .any(|finding| finding.reason.contains("strict is")));
    }

    #[test]
    fn a_lowered_option_is_named_with_its_value() {
        let options = serde_json::json!({ "allowUnreachableCode": true });
        assert!(compiler_options::instances(&options, Path::new("u"))
            .iter()
            .any(|finding| finding.reason
                == "compilerOptions.allowUnreachableCode is true; the bar says false"));
    }
}
