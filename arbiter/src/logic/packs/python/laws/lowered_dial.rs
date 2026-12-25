use std::fs;
use std::path::Path;

use crate::domain::finding::Finding;
use crate::logic::core::files::files_under;
use crate::logic::core::generated::wrote;
use crate::logic::core::glob::matches;
use crate::logic::packs::python::language::BAR;
use crate::logic::packs::python::language::MANIFEST;
use crate::logic::packs::python::laws::lookup;

const CHECKERS: [&str; 2] = ["basedpyright", "pyright"];

const MODES: [&str; 3] = ["strict", "recommended", "all"];

// Each setting a manifest lowers the bar with: one the bar refuses outright,
// and a type checker's mode, rule or exclude set below it. The unit's folder
// tells what an exclude hides.
pub fn instances(parsed: &toml::Value, home: &Path, folder: &Path) -> Vec<Finding> {
    let mut findings = refused(parsed, home);
    findings.extend(checker(parsed, home, folder));
    findings
}

fn refused(parsed: &toml::Value, home: &Path) -> Vec<Finding> {
    let bar = BAR.parse::<toml::Value>().expect("a pack's bar parses");
    let Some(refused) = bar.get("refused").and_then(toml::Value::as_table) else {
        return Vec::new();
    };
    let mut findings = Vec::new();
    for (path, reason) in refused {
        if lookup(parsed, path).is_some() {
            findings.push(Finding::dial(
                home,
                MANIFEST,
                "lowered-dial",
                format!("{path} is set; {}", reason.as_str().unwrap_or("")),
            ));
        }
    }
    findings
}

fn checker(parsed: &toml::Value, home: &Path, folder: &Path) -> Vec<Finding> {
    let mut findings = Vec::new();
    for checker in CHECKERS {
        let table = parsed
            .get("tool")
            .and_then(|tool| tool.get(checker))
            .and_then(toml::Value::as_table);
        let Some(table) = table else {
            continue;
        };
        for (name, value) in table {
            if name == "typeCheckingMode" {
                let mode = value.as_str().unwrap_or("");
                if !MODES.contains(&mode) {
                    findings.push(Finding::dial(
                        home,
                        MANIFEST,
                        "lowered-dial",
                        format!(
                            "tool.{checker}.typeCheckingMode is {mode}; the bar starts at strict"
                        ),
                    ));
                }
            } else if name.starts_with("report") && !is_error(value) {
                findings.push(Finding::dial(
                    home,
                    MANIFEST,
                    "lowered-dial",
                    format!(
                        "tool.{checker}.{name} is lowered; a rule reports an error or stays unset"
                    ),
                ));
            } else if name == "exclude" {
                let excludes = value.as_array().into_iter().flatten();
                for exclude in excludes.filter_map(toml::Value::as_str) {
                    if hides_a_person_s(folder, exclude) {
                        findings.push(Finding::dial(
                            home,
                            MANIFEST,
                            "lowered-dial",
                            format!("tool.{checker}.exclude hides {exclude}; only generated code leaves the checker's sight"),
                        ));
                    }
                }
            }
        }
    }
    findings
}

// Whether an exclude hides a source of the unit a person wrote something in.
// What a generator wrote is told by the file, never by how the exclude is
// spelled, and a source stating nothing, as the marker of a generated
// package, holds nothing for a checker to read.
fn hides_a_person_s(folder: &Path, exclude: &str) -> bool {
    files_under(folder, folder).iter().any(|file| {
        let shown = file.to_string_lossy();
        let written = folder.join(file);
        (shown.ends_with(".py") || shown.ends_with(".pyi"))
            && hidden(exclude, &shown)
            && !wrote(&written)
            && fs::read_to_string(&written).is_ok_and(|source| states(&source))
    })
}

// Whether a source states anything past its comments and the language
// features it asks for.
fn states(source: &str) -> bool {
    source.lines().map(str::trim).any(|line| {
        !line.is_empty() && !line.starts_with('#') && !line.starts_with("from __future__ import")
    })
}

// Whether an exclude hides the file: it hides what it fits, and all under it.
fn hidden(exclude: &str, file: &str) -> bool {
    let exclude = exclude.trim_end_matches('/');
    file.match_indices('/')
        .map(|(at, _)| at)
        .chain([file.len()])
        .any(|end| matches(exclude, &file[..end]))
}

fn is_error(value: &toml::Value) -> bool {
    value.as_str() == Some("error") || value.as_bool() == Some(true)
}
