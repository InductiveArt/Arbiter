mod marks;
mod modules;
mod paths;
mod suppressions;
mod tautologies;

use std::collections::HashSet;
use std::path::Path;

use tree_sitter::Tree;

use crate::logic::core::definition::Definition;
use crate::logic::core::language::marked_generated;
use crate::logic::core::prose;
use crate::logic::core::reader::Read;
use crate::logic::core::standing::Standing;
use crate::logic::core::trees;
use crate::logic::core::violation::Kind;
use crate::logic::core::violation::Violation;
use crate::logic::packs::rust::language::grammar;
use crate::logic::packs::rust::read::marks::marks;
use crate::logic::packs::rust::read::modules::includes;
use crate::logic::packs::rust::read::modules::openings;
use crate::logic::packs::rust::read::paths::paths;
use crate::logic::packs::rust::read::suppressions::suppressions;
use crate::logic::packs::rust::read::tautologies::tautologies;
use crate::logic::packs::rust::reading::Reading;
use crate::logic::packs::rust::reading::Reexport;
use crate::logic::packs::rust::reading::Use;

const DEFINITIONS: &str = include_str!("../../../../packs/rust/definitions.scm");
const MENTIONS: &str = include_str!("../../../../packs/rust/mentions.scm");
const PROSE: &str = include_str!("../../../../packs/rust/prose.scm");
const REEXPORTS: &str = include_str!("../../../../packs/rust/reexports.scm");

// One file read whole: its reading, and the definitions it offers when it is
// a surface. A file the grammar cannot parse leaves nothing.
pub fn read(file: &Path, source: &str, standing: Standing) -> Option<Read<Reading>> {
    let tree = trees::parse(&grammar(), source)?;
    let written = paths(tree.root_node(), source);
    let mut reading = Reading {
        file: file.to_path_buf(),
        uses: written.uses,
        entries: written.entries,
        imports: written.imports,
        globs: written.globs,
        ..Reading::default()
    };
    // A glob import binds every name its module offers, so each name the
    // file mentions is a use of that name in that module.
    if !reading.globs.is_empty() {
        let mut seen = HashSet::new();
        for (name, line) in mentions(&tree, source) {
            if seen.insert(name.clone()) {
                for module in &reading.globs {
                    reading.uses.push(Use {
                        module: module.clone(),
                        name: name.clone(),
                        line,
                    });
                }
            }
        }
    }
    reading.openings = openings(tree.root_node(), source);
    let folder = file.parent().unwrap_or(Path::new(""));
    reading.includes = includes(tree.root_node(), source)
        .into_iter()
        .map(|included| folder.join(included))
        .collect();
    // What a generator wrote is its generator's: read for what it uses,
    // no finding lands in it, its suppressions never counted.
    if marked_generated(source) {
        reading.generated = true;
        return Some(Read::of(reading));
    }
    let suppressions = suppressions(file, &tree, source);
    let mut violations = Vec::new();
    for (asserted, line) in tautologies(tree.root_node(), source) {
        let seen = Violation::at(line, Kind::Tautology(asserted));
        violations.push(seen);
    }
    if !standing.offers() {
        return Some(Read {
            violations,
            suppressions,
            ..Read::of(reading)
        });
    }
    let mentions = mentions(&tree, source);
    if standing.judged() {
        for captures in trees::matches(REEXPORTS, &tree, source) {
            for capture in captures {
                reading.reexports.push(Reexport {
                    argument: capture.text,
                    line: capture.line,
                });
            }
        }
        violations.extend(written.violations);
        let idents: HashSet<String> = mentions.iter().map(|(name, _)| name.clone()).collect();
        let (comments, quoted) = trees::prose_parts(PROSE, &tree, source);
        for (token, line) in prose::overreaches(&comments, &idents, &quoted) {
            let seen = Violation::at(line, Kind::CommentOverreach(token));
            violations.push(seen);
        }
    }
    let mut carried = marks(tree.root_node(), source);
    let offered = definitions(&tree, source)
        .into_iter()
        .map(|(name, line)| Definition {
            marks: carried.remove(&line).unwrap_or_default(),
            ..Definition::read(name, line, &mentions)
        })
        .collect();
    Some(Read {
        definitions: offered,
        violations,
        suppressions,
        ..Read::of(reading)
    })
}

fn definitions(tree: &Tree, source: &str) -> Vec<(String, usize)> {
    trees::texts(DEFINITIONS, tree, source, "def")
}

fn mentions(tree: &Tree, source: &str) -> Vec<(String, usize)> {
    trees::texts(MENTIONS, tree, source, "mention")
}
