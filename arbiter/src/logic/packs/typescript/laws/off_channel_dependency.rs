use std::path::Path;

use crate::domain::finding::Finding;
use crate::logic::core::git::full_commit;
use crate::logic::packs::typescript::language::MANIFEST;

const DEPENDENCY_SECTIONS: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "peerDependencies",
    "optionalDependencies",
];

const GIT_CHANNELS: [&str; 3] = ["git+", "git:", "github:"];

const OUTSIDE_CHANNELS: [&str; 4] = ["http:", "https:", "file:", "link:"];

// The registry, the workspace and git at a full commit are the channels a
// lock holds: a git reference that can move, a URL or a file names content
// the lockfile cannot keep in place.
pub fn instances(parsed: &serde_json::Value, home: &Path) -> Vec<Finding> {
    let mut findings = Vec::new();
    for section in DEPENDENCY_SECTIONS {
        let Some(table) = parsed.get(section).and_then(serde_json::Value::as_object) else {
            continue;
        };
        for (name, version) in table {
            let spec = version.as_str().unwrap_or("");
            let from = |channels: &[&str]| channels.iter().any(|channel| spec.starts_with(channel));
            if from(&GIT_CHANNELS) {
                let pinned = spec
                    .rsplit_once('#')
                    .is_some_and(|(_, reference)| full_commit(reference));
                if !pinned {
                    findings.push(Finding::dial(
                        home,
                        MANIFEST,
                        "off-channel-dependency",
                        format!(
                            "{section}.{name} is \"{spec}\"; \
                             a git dependency is pinned by its full commit hash"
                        ),
                    ));
                }
            } else if from(&OUTSIDE_CHANNELS) {
                findings.push(Finding::dial(
                    home,
                    MANIFEST,
                    "off-channel-dependency",
                    format!(
                        "{section}.{name} is \"{spec}\"; \
                         a dependency comes from the locked registry or the workspace"
                    ),
                ));
            }
        }
    }
    findings
}
