// Whether a git reference is a full commit hash, which names one content
// for good: a branch, a tag or a shortened hash can come to name another.
pub fn full_commit(reference: &str) -> bool {
    matches!(reference.len(), 40 | 64) && reference.chars().all(|c| c.is_ascii_hexdigit())
}

// A locked version as it is told from another: one a lockfile resolved from
// git carries its commit, since one version number at two commits is two
// things. Every lockfile writes the commit after the # of the source it
// records, and a version keeps after a plus what does not order it.
pub fn locked_version(version: &str, source: Option<&str>) -> String {
    let commit = source
        .and_then(|source| source.rsplit_once('#'))
        .map(|(_, commit)| commit)
        .filter(|commit| full_commit(commit));
    match commit {
        Some(commit) => format!("{version}+{commit}"),
        None => version.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::full_commit;
    use super::locked_version;

    const COMMIT: &str = "621e4974ca25ce531773def586ba3ed8e736b3fc";

    #[test]
    fn only_a_whole_hash_names_a_commit_for_good() {
        assert!(full_commit(COMMIT));
        assert!(full_commit(&COMMIT.repeat(2)[..64]));
        assert!(!full_commit(&COMMIT[..12]), "a shortened hash can collide");
        assert!(!full_commit("main"));
        assert!(!full_commit("v1.2.0"));
        assert!(!full_commit(""));
    }

    #[test]
    fn a_version_locked_from_git_carries_the_commit_its_source_ends_with() {
        let source = format!("git+https://example.com/demo/kit?rev=main#{COMMIT}");
        assert_eq!(
            locked_version("0.3.0", Some(&source)),
            format!("0.3.0+{COMMIT}")
        );
        assert_eq!(
            locked_version("0.3.0", Some("registry+https://example.com/index")),
            "0.3.0",
            "a registry source names no commit"
        );
        assert_eq!(locked_version("0.3.0", None), "0.3.0");
    }
}
