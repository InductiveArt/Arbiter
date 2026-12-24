mod doors;
pub mod imports;
mod reexports;
mod suppressions;
mod tautologies;

use std::collections::HashSet;
use std::path::Path;

use tree_sitter::Tree;

use crate::logic::core::definition::Definition;
use crate::logic::core::prose;
use crate::logic::core::reader::Read;
use crate::logic::core::standing::Standing;
use crate::logic::core::trees;
use crate::logic::core::violation::Kind;
use crate::logic::core::violation::Violation;
use crate::logic::packs::typescript::import_shape::import_shapes;
use crate::logic::packs::typescript::language::grammar;
use crate::logic::packs::typescript::language::scripted;
use crate::logic::packs::typescript::read::doors::doors;
use crate::logic::packs::typescript::read::imports::hidden;
use crate::logic::packs::typescript::read::reexports::forwards;
use crate::logic::packs::typescript::read::reexports::reexports;
use crate::logic::packs::typescript::read::suppressions::suppressions;
use crate::logic::packs::typescript::read::tautologies::tautologies;
use crate::logic::packs::typescript::reading::Import;
use crate::logic::packs::typescript::reading::Reading;

const DEFINITIONS: &str = include_str!("../../../../packs/typescript/definitions.scm");
const MENTIONS: &str = include_str!("../../../../packs/typescript/mentions.scm");
const PROSE: &str = include_str!("../../../../packs/typescript/prose.scm");

// One file read whole: its reading, and the definitions it offers when it is
// a surface. A file the grammar cannot parse leaves nothing.
pub fn read(file: &Path, source: &str, standing: Standing) -> Option<Read<Reading>> {
    let tree = trees::parse(&grammar(file), source)?;
    let mut reading = Reading {
        file: file.to_path_buf(),
        ..Reading::default()
    };
    for (from, name, line, typed) in imports::imports(&tree, source) {
        if typed {
            reading.typed.insert(line);
        }
        reading.imports.push(Import { from, name, line });
    }
    let script = scripted(&file.to_string_lossy());
    let mut violations = Vec::new();
    let suppressions = if script {
        Vec::new()
    } else {
        suppressions(file, &tree, source)
    };
    if !script {
        for (compared, line) in tautologies(tree.root_node(), source) {
            let seen = Kind::Tautology(format!("asserts {compared} equals itself"));
            violations.push(Violation::at(line, seen));
        }
        doors(tree.root_node(), source, &mut reading.doors);
    }
    // Only source passes a name on as its own offer: in any other file a
    // name passed on is a name used. A script is read for its uses alone.
    if script || !standing.judged() {
        for forward in forwards(&tree, source) {
            reading.imports.push(Import {
                from: forward.from,
                name: forward.name,
                line: forward.line,
            });
        }
        let offered = match script || !standing.offers() {
            true => Vec::new(),
            false => {
                let mentions = mentions(&tree, source);
                let read = |(name, line)| Definition::read(name, line, &mentions);
                definitions(&tree, source).into_iter().map(read).collect()
            }
        };
        return Some(Read {
            definitions: offered,
            violations,
            suppressions,
            ..Read::of(reading)
        });
    }
    reading.reexports = reexports(&tree, source);
    reading.forwards = forwards(&tree, source);
    reading.default = trees::texts(DEFINITIONS, &tree, source, "default")
        .into_iter()
        .map(|(name, _)| name)
        .next();
    violations.extend(hidden(&tree, source));
    for shape in import_shapes(&tree, source) {
        let names = usize::from(shape.default.is_some())
            + usize::from(shape.namespace.is_some())
            + shape.named.len();
        if names > 1 {
            let seen = Violation::at(shape.row, Kind::CrowdedImport(names));
            violations.push(seen);
        }
    }
    let mentions = mentions(&tree, source);
    let idents: HashSet<String> = mentions.iter().map(|(name, _)| name.clone()).collect();
    let (comments, quoted) = trees::prose_parts(PROSE, &tree, source);
    for (token, line) in prose::overreaches(&comments, &idents, &quoted) {
        let seen = Violation::at(line, Kind::CommentOverreach(token));
        violations.push(seen);
    }
    let offered = definitions(&tree, source)
        .into_iter()
        .map(|(name, line)| Definition::read(name, line, &mentions))
        .collect();
    Some(Read {
        definitions: offered,
        violations,
        suppressions,
        ..Read::of(reading)
    })
}

pub fn definitions(tree: &Tree, source: &str) -> Vec<(String, usize)> {
    trees::texts(DEFINITIONS, tree, source, "def")
}

fn mentions(tree: &Tree, source: &str) -> Vec<(String, usize)> {
    trees::texts(MENTIONS, tree, source, "mention")
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::read;
    use crate::logic::core::standing::Standing;

    // A story as Storybook reads one: each named export renders JSX, and
    // the words inside an element are text, never a use of a name.
    const STORY: &str = "\
export const Colour = { render: () => <Pairs /> };
export const Skip = {
  render: () => <a href=\"#content\">Skip to content</a>,
};
";

    #[test]
    fn a_file_that_may_hold_jsx_is_read_by_the_grammar_that_reads_jsx() {
        let offered = read(Path::new("Forms.stories.tsx"), STORY, Standing::Source)
            .expect("it parses")
            .definitions;
        let read: Vec<(&str, bool)> = offered
            .iter()
            .map(|definition| (definition.name.as_str(), definition.self_used))
            .collect();
        assert_eq!(read, [("Colour", false), ("Skip", false)]);
    }

    #[test]
    fn a_file_that_never_holds_jsx_may_cast_with_angle_brackets() {
        let source = "export const width = <number>measured();\n";
        let offered = read(Path::new("size.ts"), source, Standing::Source)
            .expect("it parses")
            .definitions;
        let names: Vec<&str> = offered
            .iter()
            .map(|definition| definition.name.as_str())
            .collect();
        assert_eq!(names, ["width"]);
    }

    #[test]
    fn every_exported_declaration_is_offered_a_type_as_a_value_is() {
        let source = "\
export type Fields = { name: string };
export interface Linking { from: string }
export enum Performed { Done }
export abstract class Shape {}
export const area = 1;
type Kept = string;
";
        let offered = read(Path::new("ontology.ts"), source, Standing::Source)
            .expect("it parses")
            .definitions;
        let names: Vec<&str> = offered
            .iter()
            .map(|definition| definition.name.as_str())
            .collect();
        assert_eq!(names, ["Fields", "Linking", "Performed", "Shape", "area"]);
    }
}
