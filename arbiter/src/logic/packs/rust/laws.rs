mod lowered_dial;
mod off_channel_dependency;
mod reexport;
mod undeclared_dependency;
mod unset_dial;
mod unused_dependency;

use std::path::Path;

use crate::domain::finding::Finding;
use crate::logic::core::repository::Repo;
use crate::logic::packs::rust::language::MANIFEST;
use crate::logic::packs::rust::manifest::declared_crates;
use crate::logic::packs::rust::reading::Reading;

// Every law the Rust pack holds over its readings, in the order they are told.
pub fn instances(readings: &[Reading], root: &Path, repo: &Repo) -> Vec<Finding> {
    // What a generated file imports is reached all the same: the law judging
    // an import reads what people wrote, the law counting what is reached
    // reads every file.
    let written: Vec<&Reading> = readings
        .iter()
        .filter(|reading| !reading.generated)
        .collect();
    let mut findings = reexport::instances(readings);
    let declared = declared_crates(root, repo);
    findings.extend(undeclared_dependency::instances(&written, repo, &declared));
    findings.extend(unused_dependency::instances(
        readings, root, repo, &declared,
    ));
    findings
}

// The dials of one unit, read from the manifest in its folder.
pub fn dials(home: &Path, folder: &Path) -> Vec<Finding> {
    match std::fs::read_to_string(folder.join(MANIFEST)) {
        Ok(manifest) => manifest_dials(&manifest, home),
        Err(_) => vec![unset_dial::missing(home)],
    }
}

// The dials one manifest sets: every one unreadable when it does not parse,
// else each lint it lowers and each third party it takes off the channel.
fn manifest_dials(manifest: &str, home: &Path) -> Vec<Finding> {
    let Ok(parsed) = manifest.parse::<toml::Value>() else {
        return vec![unset_dial::unparsable(home)];
    };
    let mut findings = lowered_dial::instances(&parsed, home);
    findings.extend(off_channel_dependency::instances(&parsed, home));
    findings
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::manifest_dials;

    #[test]
    fn a_git_or_absolute_path_dependency_is_named() {
        let manifest = "[dependencies]\nserde = \"1\"\n\
                        forked = { git = \"https://github.com/x/forked\" }\n\
                        patched = { path = \"/abs/patched\" }\nlocal = { path = \"../local\" }\n";
        let findings = manifest_dials(manifest, Path::new("u"));
        assert!(findings.iter().any(|finding| finding
            .reason
            .starts_with("dependencies.forked comes from git at a reference that can move;")));
        assert!(findings.iter().any(|finding| finding
            .reason
            .starts_with("dependencies.patched is an absolute path;")));
        assert_eq!(findings.len(), 2);
    }

    #[test]
    fn a_dependency_one_target_builds_with_is_held_to_the_channel() {
        let manifest = "[target.'cfg(unix)'.dependencies]\nlibc = \"0.2\"\n\
                        forked = { git = \"https://github.com/x/forked\" }\n";
        let findings = manifest_dials(manifest, Path::new("u"));
        assert_eq!(findings.len(), 1);
        assert!(findings[0].reason.starts_with(
            "target.cfg(unix).dependencies.forked comes from git at a reference that can move;"
        ));
    }

    #[test]
    fn a_lint_turned_to_allow_is_named_in_either_form() {
        let manifest = "[lints.clippy]\ncmp_owned = \"allow\"\n\
                        [workspace.lints.rust]\ndead_code = { level = \"allow\", priority = 1 }\n";
        let findings = manifest_dials(manifest, Path::new("u"));
        assert!(findings.iter().any(|finding| finding
            .reason
            .starts_with("lints.clippy.cmp_owned is allow;")));
        assert!(findings.iter().any(|finding| finding
            .reason
            .starts_with("workspace.lints.rust.dead_code is allow;")));
    }

    #[test]
    fn a_lint_raised_to_deny_passes_the_dials() {
        let manifest = "[lints.clippy]\nunwrap_used = \"deny\"\n";
        assert!(manifest_dials(manifest, Path::new("u")).is_empty());
    }

    #[test]
    fn a_git_dependency_is_a_locked_channel_only_at_a_full_commit() {
        let commit = "9339ca99a43c550b5ee36e2afe524d1c90413461";
        let manifest = format!(
            "[dependencies]\n\
             branch = {{ git = \"https://example.com/demo/branch\", branch = \"main\" }}\n\
             loose = {{ git = \"https://example.com/demo/loose\" }}\n\
             pinned = {{ git = \"https://example.com/demo/pinned\", rev = \"{commit}\" }}\n\
             short = {{ git = \"https://example.com/demo/short\", rev = \"9339ca9\" }}\n\
             tagged = {{ git = \"https://example.com/demo/tagged\", tag = \"v1.0.0\" }}\n"
        );
        let reasons: Vec<String> = manifest_dials(&manifest, Path::new("u"))
            .into_iter()
            .map(|finding| finding.reason)
            .collect();
        let moving = "comes from git at a reference that can move; \
                      a git dependency is pinned by its full commit hash";
        assert_eq!(
            reasons,
            [
                format!("dependencies.branch {moving}"),
                format!("dependencies.loose {moving}"),
                format!("dependencies.short {moving}"),
                format!("dependencies.tagged {moving}"),
            ]
        );
    }
}
