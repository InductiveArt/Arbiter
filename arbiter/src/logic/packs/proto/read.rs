use std::path::Path;

use tree_sitter::Tree;

use crate::logic::core::definition::Definition;
use crate::logic::core::reader::Read;
use crate::logic::core::standing::Standing;
use crate::logic::core::suppression::Suppression;
use crate::logic::core::trees;
use crate::logic::packs::proto::language::grammar;
use crate::logic::packs::proto::reading::Reading;
use crate::logic::packs::proto::reading::TypeRef;

const DEFINITIONS: &str = include_str!("../../../../packs/proto/definitions.scm");
const SUPPRESSIONS: &str = include_str!("../../../../packs/proto/suppressions.scm");
const USES: &str = include_str!("../../../../packs/proto/uses.scm");
const MENTIONS: &str = include_str!("../../../../packs/proto/mentions.scm");

// One contract read whole: its reading, and the definitions it offers when it
// is a surface. A contract the grammar cannot parse leaves nothing.
pub fn read(file: &Path, source: &str, standing: Standing) -> Option<Read<Reading>> {
    let tree = trees::parse(&grammar(), source)?;
    let mut reading = Reading {
        file: file.to_path_buf(),
        ..Reading::default()
    };
    for (name, line) in trees::texts(USES, &tree, source, "typeref") {
        reading.typerefs.push(TypeRef { name, line });
    }
    for (path, _) in trees::texts(USES, &tree, source, "import") {
        reading.imports.push(path.trim_matches('"').to_string());
    }
    if !standing.offers() {
        return Some(Read::of(reading));
    }
    let quieted = match standing.held() {
        true => suppressions(file, &tree, source),
        false => Vec::new(),
    };
    let mentions = mentions(&tree, source);
    let offered = definitions(&tree, source)
        .into_iter()
        .map(|(name, line)| Definition::read(name, line, &mentions))
        .collect();
    Some(Read {
        definitions: offered,
        suppressions: quieted,
        ..Read::of(reading)
    })
}

// A buf:lint:ignore comment quiets the rules it names, or all of them.
fn suppressions(file: &Path, tree: &Tree, source: &str) -> Vec<Suppression> {
    trees::matches(SUPPRESSIONS, tree, source)
        .into_iter()
        .flatten()
        .filter_map(|capture| {
            let told = capture.text.trim_start_matches('/').trim().to_string();
            let blanket = told.strip_prefix("buf:lint:ignore")?.trim().is_empty();
            Some(Suppression::written(file, capture.line, told, blanket))
        })
        .collect()
}

fn definitions(tree: &Tree, source: &str) -> Vec<(String, usize)> {
    trees::texts(DEFINITIONS, tree, source, "def")
}

fn mentions(tree: &Tree, source: &str) -> Vec<(String, usize)> {
    trees::texts(MENTIONS, tree, source, "mention")
}
