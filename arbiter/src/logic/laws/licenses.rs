use std::collections::BTreeSet;

use crate::domain::finding::Finding;
use crate::logic::core::allowlist::LICENSES;
use crate::logic::core::graph::Graph;
use crate::logic::core::pack::languages;
use crate::logic::core::rule;
use crate::logic::core::rule::Law;
use crate::logic::core::rule::Rule;

pub const RULES: &[Rule] = &[rule::record(
    "unallowed-license",
    "third-parties",
    LICENSES.file,
    "a written allowlist holds every third party's license; no list is no policy yet",
)];

pub fn licenses_law() -> Law {
    Law {
        name: "licenses",
        rules: RULES,
        run: instances,
    }
}

// A written allowlist turns the licenses the ecosystems materialized into
// findings; without the file, no license policy exists to hold anything to.
fn instances(found: &Graph) -> Vec<Finding> {
    let allowlist = match LICENSES.read(&found.root) {
        Ok(written) => written.form,
        Err(broken) => return vec![LICENSES.unparsable("licenses", &broken)],
    };
    let Some(allowed) = &allowlist.allow else {
        return Vec::new();
    };
    let allowed: Vec<&str> = allowed.iter().map(String::as_str).collect();
    let mut findings = Vec::new();
    let mut seen = BTreeSet::new();
    for language in languages(&found.packs) {
        for (place, package, license) in language.licenses(&found.root, &found.repo) {
            if permitted(&license, &allowed) {
                continue;
            }
            if !seen.insert((package.clone(), license.clone())) {
                continue;
            }
            findings.push(Finding::by(
                "licenses",
                &place,
                0,
                "unallowed-license",
                format!("{package} is licensed {license}, which the allowlist does not name"),
            ));
        }
    }
    findings
}

// An SPDX expression passes when one OR branch does and every AND side does;
// a common spelling folds to its SPDX name before the match.
fn permitted(license: &str, allowed: &[&str]) -> bool {
    let text = license.trim();
    if text.contains(" OR ") {
        return text.split(" OR ").any(|part| permitted(part, allowed));
    }
    if text.contains(" AND ") {
        return text.split(" AND ").all(|part| permitted(part, allowed));
    }
    let name = folded(text);
    allowed.iter().any(|allow| folded(allow) == name)
}

fn folded(name: &str) -> String {
    let trimmed = name
        .trim()
        .trim_matches(|part: char| part == '(' || part == ')')
        .trim();
    let lower = trimmed.to_ascii_lowercase();
    match lower.as_str() {
        "mit license" | "the mit license" => "mit".to_string(),
        "apache 2.0"
        | "apache license 2.0"
        | "apache license, version 2.0"
        | "apache software license" => "apache-2.0".to_string(),
        "3-clause bsd license" | "bsd 3-clause" | "new bsd license" | "bsd license" => {
            "bsd-3-clause".to_string()
        }
        "2-clause bsd license" | "bsd 2-clause" | "simplified bsd license" => {
            "bsd-2-clause".to_string()
        }
        "isc license" => "isc".to_string(),
        _ => lower,
    }
}

#[cfg(test)]
mod tests {
    use super::permitted;

    #[test]
    fn one_allowed_branch_of_an_or_passes() {
        let allowed = ["Apache-2.0", "MIT"];
        assert!(permitted("Apache-2.0 OR BSD-2-Clause", &allowed));
        assert!(permitted("(MIT OR GPL-3.0-only)", &allowed));
        assert!(!permitted("GPL-3.0-only OR AGPL-3.0-only", &allowed));
        assert!(!permitted("Apache-2.0 AND GPL-3.0-only", &allowed));
        assert!(permitted("Apache-2.0 AND MIT", &allowed));
    }

    #[test]
    fn a_common_spelling_folds_to_its_spdx_name() {
        let allowed = ["BSD-3-Clause", "Apache-2.0"];
        assert!(permitted("3-Clause BSD License", &allowed));
        assert!(permitted("Apache Software License", &allowed));
        assert!(permitted("apache-2.0", &allowed));
        assert!(!permitted("WTFPL", &allowed));
    }
}
