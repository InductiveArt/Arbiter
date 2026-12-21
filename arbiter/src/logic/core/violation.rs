use std::path::Path;

use serde::Deserialize;
use serde::Serialize;

use crate::domain::finding::Finding;
use crate::logic::core::repository::is_test;
use crate::logic::core::repository::Repo;

// What a reader saw at a line of a file that a rule forbids: the fact alone,
// which every language reads its own way and the core names and words once.
#[derive(Serialize, Deserialize)]
pub struct Violation {
    pub line: usize,
    pub kind: Kind,
}

// What was seen, with the one thing its sentence names.
#[derive(Serialize, Deserialize)]
pub enum Kind {
    // The name an import binds a symbol under, when it is not the symbol's own.
    Alias(String),
    // A module imported through a value only run time resolves.
    ComputedImport,
    // How many names one import line binds, when more than one.
    CrowdedImport(usize),
    // A name a comment gives that its file neither defines, uses nor quotes.
    CommentOverreach(String),
    // An assertion that holds whatever the code does, by what it asserts.
    Tautology(String),
    // An image a manifest pulls by tag alone.
    FloatingImage(String),
}

impl Violation {
    pub fn at(line: usize, kind: Kind) -> Violation {
        Violation { line, kind }
    }
}

impl Kind {
    // The rule the sight breaks, by the name the matrix gives it.
    fn rule(&self) -> &'static str {
        match self {
            Kind::Alias(_) | Kind::ComputedImport => "hidden-name",
            Kind::CrowdedImport(_) => "crowded-import",
            Kind::CommentOverreach(_) => "comment-overreach",
            Kind::Tautology(_) => "tautology",
            Kind::FloatingImage(_) => "unpinned-image",
        }
    }

    fn reason(&self) -> String {
        match self {
            Kind::Alias(alias) => format!("imported as {alias}; a symbol keeps its own name"),
            Kind::ComputedImport => {
                "imports a module through a computed value; a module is named by a literal"
                    .to_string()
            }
            Kind::CrowdedImport(names) => format!(
                "names {names} symbols in one import; \
                 an import line names one symbol and the module it comes from"
            ),
            Kind::CommentOverreach(token) => format!(
                "a comment names {token}, which nothing in the file defines, uses or quotes"
            ),
            Kind::Tautology(asserted) => {
                format!("{asserted}; an assertion compares the system to an expectation")
            }
            Kind::FloatingImage(image) => format!(
                "{image} is pulled by tag; an image is named by digest, never by a tag alone"
            ),
        }
    }
}

// The finding each violation is, file by file as each was read. A fixture's
// tautologies are some test's data, never findings.
pub fn findings<'read>(
    read: impl IntoIterator<Item = (&'read Path, &'read [Violation])>,
    repo: &Repo,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (file, violations) in read {
        let fixture = is_test(&repo.units[repo.unit_of(file)].path);
        for violation in violations {
            if fixture && matches!(violation.kind, Kind::Tautology(_)) {
                continue;
            }
            findings.push(Finding::integrity(
                file,
                violation.line,
                violation.kind.rule(),
                violation.kind.reason(),
            ));
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::path::PathBuf;

    use super::findings;
    use super::Kind;
    use super::Violation;
    use crate::domain::unit::Unit;
    use crate::logic::core::repository::Repo;

    fn repo(units: &[&str]) -> Repo {
        Repo {
            units: units
                .iter()
                .map(|path| Unit {
                    path: PathBuf::from(path),
                    ..Unit::default()
                })
                .collect(),
            ..Repo::default()
        }
    }

    #[test]
    fn each_kind_is_named_by_its_rule_and_worded_with_what_it_saw() {
        let seen = [
            Violation::at(1, Kind::Alias("np".to_string())),
            Violation::at(2, Kind::ComputedImport),
            Violation::at(3, Kind::CrowdedImport(3)),
            Violation::at(4, Kind::CommentOverreach("ledger".to_string())),
            Violation::at(
                5,
                Kind::Tautology("asserts total equals itself".to_string()),
            ),
            Violation::at(6, Kind::FloatingImage("registry.local/app:1".to_string())),
        ];
        let shown: Vec<String> = findings([(Path::new("app/main.py"), &seen[..])], &repo(&["app"]))
            .iter()
            .map(|finding| {
                format!(
                    "{}:{} {} {}",
                    finding.file.display(),
                    finding.line.unwrap_or(0),
                    finding.rule.as_deref().unwrap_or(""),
                    finding.reason
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                "app/main.py:1 hidden-name imported as np; a symbol keeps its own name",
                "app/main.py:2 hidden-name imports a module through a computed value; \
                 a module is named by a literal",
                "app/main.py:3 crowded-import names 3 symbols in one import; \
                 an import line names one symbol and the module it comes from",
                "app/main.py:4 comment-overreach a comment names ledger, \
                 which nothing in the file defines, uses or quotes",
                "app/main.py:5 tautology asserts total equals itself; \
                 an assertion compares the system to an expectation",
                "app/main.py:6 unpinned-image registry.local/app:1 is pulled by tag; \
                 an image is named by digest, never by a tag alone",
            ]
        );
    }

    #[test]
    fn a_tautology_in_a_unit_of_tests_is_data_and_every_other_sight_there_a_finding() {
        let seen = [
            Violation::at(1, Kind::Tautology("asserts true".to_string())),
            Violation::at(2, Kind::Alias("np".to_string())),
        ];
        let found = findings(
            [(Path::new("tests/fixture/main.py"), &seen[..])],
            &repo(&["app", "tests/fixture"]),
        );
        let rules: Vec<_> = found
            .iter()
            .map(|finding| finding.rule.as_deref())
            .collect();
        assert_eq!(rules, [Some("hidden-name")]);
    }
}
