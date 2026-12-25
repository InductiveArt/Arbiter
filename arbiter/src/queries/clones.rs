use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use crate::logic::core::graph::Graph;
use crate::logic::core::pack::languages;
use crate::logic::core::repository::is_test;
use crate::logic::core::standing::Standing;
use crate::logic::packs::graphed;
use crate::queries::query::Query;

// Code clones, questioned: the function shapes repeated in more than one
// place.
pub fn clones_query() -> Query {
    Query {
        name: "clones",
        line: "structurally equal functions, largest first; a measure, never findings",
        run: query,
    }
}

fn query(rest: &[String]) -> ExitCode {
    let asked = rest.first().cloned().unwrap_or_else(|| ".".to_string());
    let Some(found) = graphed(&asked) else {
        eprintln!("find: no folder at {asked}");
        return ExitCode::from(2);
    };
    shown(&found)
}

fn shown(found: &crate::logic::core::graph::Graph) -> ExitCode {
    let groups = clones(found);
    if groups.is_empty() {
        println!("clones: nothing repeats at function grain");
        return ExitCode::SUCCESS;
    }
    let plural = if groups.len() == 1 { "" } else { "s" };
    println!(
        "clones: {} shape{plural} repeated in more than one place",
        groups.len()
    );
    for group in groups {
        let kind = if group.exact { "exact" } else { "renamed" };
        println!();
        println!(
            "{kind}, {} places, {} leaves:",
            group.places.len(),
            group.leaves
        );
        for place in group.places {
            let title = if place.title.is_empty() {
                String::new()
            } else {
                format!(" {}", place.title)
            };
            println!("  {}:{}{}", place.file.to_string_lossy(), place.line, title);
        }
    }
    ExitCode::SUCCESS
}

pub struct Place {
    pub file: PathBuf,
    pub line: usize,
    pub ending: usize,
    pub title: String,
}

// One shape repeated in several places: exact when every place reads the
// same, renamed when the structure matches under other identifiers or
// literals.
pub struct Group {
    pub leaves: usize,
    pub exact: bool,
    pub places: Vec<Place>,
}

pub fn clones(found: &Graph) -> Vec<Group> {
    let languages = languages(&found.packs);
    let mut by_structure: BTreeMap<String, Vec<(Place, String, usize)>> = BTreeMap::new();
    for file in &found.repo.files {
        let name = file
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        let Some(language) = languages.iter().find(|language| language.handles(&name)) else {
            continue;
        };
        // A unit on a test path is a fixture: data for some test, not code to measure.
        let unit = found.repo.unit_of(file);
        let home = found.repo.units[unit].path.clone();
        if is_test(&home) {
            continue;
        }
        let Ok(source) = fs::read_to_string(found.root.join(file)) else {
            continue;
        };
        if !Standing::of(file, &source, *language, &found.repo).offers() {
            continue;
        }
        for shape in language.shapes(file, &source) {
            by_structure.entry(shape.structure).or_default().push((
                Place {
                    file: file.clone(),
                    line: shape.line,
                    ending: shape.ending,
                    title: shape.title,
                },
                shape.text,
                shape.leaves,
            ));
        }
    }
    let mut groups: Vec<Group> = by_structure
        .into_values()
        .filter(|members| members.len() > 1)
        .map(|mut members| {
            members.sort_by(|a, b| (&a.0.file, a.0.line).cmp(&(&b.0.file, b.0.line)));
            let exact = members.iter().all(|(_, text, _)| *text == members[0].1);
            let leaves = members[0].2;
            Group {
                leaves,
                exact,
                places: members.into_iter().map(|(place, _, _)| place).collect(),
            }
        })
        .collect();
    groups.sort_by_key(|group| std::cmp::Reverse((group.leaves, group.places.len())));
    // A shape already inside a reported place everywhere it repeats says nothing new.
    let mut kept: Vec<Group> = Vec::new();
    for group in groups {
        let free = group.places.iter().any(|place| {
            !kept.iter().any(|higher| {
                higher.places.iter().any(|outer| {
                    outer.file == place.file
                        && outer.line <= place.line
                        && place.ending <= outer.ending
                })
            })
        });
        if free {
            kept.push(group);
        }
    }
    kept
}
