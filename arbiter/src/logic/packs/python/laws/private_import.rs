use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

use crate::domain::finding::Finding;
use crate::logic::core::repository::Repo;
use crate::logic::packs::python::modules::beside;
use crate::logic::packs::python::modules::dotted;
use crate::logic::packs::python::modules::Modules;
use crate::logic::packs::python::reading::Reading;

// A module or package named with a leading underscore is the interior of the
// package holding it: entered from inside that package, never from beside it.
// The type checker already holds a private name; the module it leaves open.
pub fn instances(readings: &[&Reading], repo: &Repo) -> Vec<Finding> {
    let modules = Modules::of(&repo.files);
    let mut findings = Vec::new();
    for reading in readings {
        let mut seen = BTreeSet::new();
        let imported = reading
            .imports
            .iter()
            .map(|import| (dotted(&import.module, &import.name), import.line))
            .chain(
                reading
                    .plains
                    .iter()
                    .map(|plain| (plain.module.clone(), plain.line)),
            );
        for (path, line) in imported {
            let path = match beside(&path, &reading.file) {
                Some(place) => from_top(&place),
                None => path,
            };
            let Some((module, package)) = closed(&path, &reading.file, &modules) else {
                continue;
            };
            if seen.insert((module.clone(), line)) {
                findings.push(Finding::integrity(
                    &reading.file,
                    line,
                    "private-import",
                    format!(
                        "imports {module}, the interior of {package}; a module named with _ is entered from inside its package"
                    ),
                ));
            }
        }
    }
    findings
}

// A place in the repository as the dotted path from its top.
fn from_top(place: &Path) -> String {
    let segments: Vec<&str> = place.iter().filter_map(|part| part.to_str()).collect();
    segments.join(".")
}

// The private module a dotted path passes through, with its package, when
// the importing file sits outside that package. A path that names no file
// of this repository - a third party's, or a symbol past its module - is
// read up to the longest module it does name.
fn closed(path: &str, importer: &Path, modules: &Modules) -> Option<(String, String)> {
    let segments: Vec<&str> = path.split('.').collect();
    let (count, file) = (1..=segments.len()).rev().find_map(|count| {
        modules
            .file(&segments[..count].join("."))
            .map(|file| (count, file))
    })?;
    let module_path = if file.file_name().is_some_and(|name| name == "__init__.py") {
        file.parent()?.to_path_buf()
    } else {
        file.with_extension("")
    };
    let private = segments[..count]
        .iter()
        .position(|segment| segment.starts_with('_') && !segment.ends_with("__"))?;
    let mut interior: PathBuf = module_path;
    for _ in private + 1..count {
        interior.pop();
    }
    let holder = interior.parent()?;
    if importer.starts_with(holder) {
        return None;
    }
    Some((
        segments[..=private].join("."),
        segments[..private].join("."),
    ))
}
