use std::path::Path;

use crate::domain::finding::Finding;
use crate::logic::core::git::full_commit;
use crate::logic::packs::rust::language::MANIFEST;
use crate::logic::packs::rust::manifest::dependency_tables;

pub fn instances(parsed: &toml::Value, home: &Path) -> Vec<Finding> {
    let mut findings = Vec::new();
    // The registry, the repository and git at a full commit are the channels
    // a lock holds: a git reference that can move names content the lockfile
    // cannot keep in place.
    for (base, table) in dependency_tables(parsed) {
        for (name, spec) in table {
            if spec.get("git").is_some() {
                let pinned = spec
                    .get("rev")
                    .and_then(toml::Value::as_str)
                    .is_some_and(full_commit);
                if !pinned {
                    findings.push(Finding::dial(
                        home,
                        MANIFEST,
                        "off-channel-dependency",
                        format!(
                            "{base}.{name} comes from git at a reference that can move; \
                             a git dependency is pinned by its full commit hash"
                        ),
                    ));
                }
            } else if spec
                .get("path")
                .and_then(toml::Value::as_str)
                .is_some_and(|path| Path::new(path).is_absolute())
            {
                findings.push(Finding::dial(
                    home,
                    MANIFEST,
                    "off-channel-dependency",
                    format!(
                        "{base}.{name} is an absolute path; \
                         a path dependency stays inside the repository"
                    ),
                ));
            }
        }
    }
    findings
}
