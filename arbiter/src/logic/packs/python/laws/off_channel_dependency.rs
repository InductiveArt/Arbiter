use std::path::Path;

use crate::domain::finding::Finding;
use crate::logic::core::git::full_commit;
use crate::logic::packs::python::language::MANIFEST;
use crate::logic::packs::python::laws::lookup;

const MOVING: &str = "from git at a reference that can move; \
                      a git source is pinned by its full commit hash";

// The registry, the repository and git at a full commit are the channels a
// lock holds: a git reference that can move, or a URL, names content the
// lockfile cannot keep in place.
pub fn instances(parsed: &toml::Value, home: &Path) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut lists: Vec<(String, Vec<toml::Value>)> = Vec::new();
    if let Some(list) = lookup(parsed, "project.dependencies").and_then(toml::Value::as_array) {
        lists.push(("project.dependencies".to_string(), list.clone()));
    }
    for path in ["project.optional-dependencies", "dependency-groups"] {
        let Some(groups) = lookup(parsed, path).and_then(toml::Value::as_table) else {
            continue;
        };
        for (group, list) in groups {
            let entries = list.as_array().cloned().unwrap_or_default();
            lists.push((format!("{path}.{group}"), entries));
        }
    }
    for (place, entries) in lists {
        for entry in entries {
            let requirement = entry.as_str().unwrap_or("");
            let name = requirement.split_whitespace().next().unwrap_or(requirement);
            if let Some((_, source)) = requirement.split_once("git+") {
                if !referenced(source).is_some_and(full_commit) {
                    findings.push(Finding::dial(
                        home,
                        MANIFEST,
                        "off-channel-dependency",
                        format!("{place} pulls {name} {MOVING}"),
                    ));
                }
            } else if requirement.contains("://") {
                findings.push(Finding::dial(
                    home,
                    MANIFEST,
                    "off-channel-dependency",
                    format!(
                        "{place} pulls {name} past the registry; \
                         a dependency comes from the locked registry or this repository"
                    ),
                ));
            }
        }
    }
    let Some(sources) = lookup(parsed, "tool.uv.sources").and_then(toml::Value::as_table) else {
        return findings;
    };
    for (name, source) in sources {
        if source.get("git").is_some() {
            let pinned = source
                .get("rev")
                .and_then(toml::Value::as_str)
                .is_some_and(full_commit);
            if !pinned {
                findings.push(Finding::dial(
                    home,
                    MANIFEST,
                    "off-channel-dependency",
                    format!("tool.uv.sources.{name} comes {MOVING}"),
                ));
            }
        } else if source.get("url").is_some() {
            findings.push(Finding::dial(
                home,
                MANIFEST,
                "off-channel-dependency",
                format!(
                    "tool.uv.sources.{name} points past the registry; \
                     a dependency comes from the locked registry or this repository"
                ),
            ));
        } else if source
            .get("path")
            .and_then(toml::Value::as_str)
            .is_some_and(|path| Path::new(path).is_absolute())
        {
            findings.push(Finding::dial(
                home,
                MANIFEST,
                "off-channel-dependency",
                format!(
                    "tool.uv.sources.{name} is an absolute path; \
                     a path source stays inside the repository"
                ),
            ));
        }
    }
    findings
}

// The reference a git requirement names: what follows the last at sign of
// its address, before any fragment or marker. An address naming none is
// taken at its host, which is no commit.
fn referenced(source: &str) -> Option<&str> {
    let address = source.split(['#', ';', ' ']).next()?;
    let (_, reference) = address.rsplit_once('@')?;
    Some(reference)
}
