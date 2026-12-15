use tree_sitter::Tree;

use crate::logic::core::trees;
use crate::logic::packs::typescript::read::imports::module;
use crate::logic::packs::typescript::reading::Forward;
use crate::logic::packs::typescript::reading::Reexport;

const REEXPORTS: &str = include_str!("../../../../../packs/typescript/reexports.scm");
const FORWARDS: &str = include_str!("../../../../../packs/typescript/forwards.scm");

// Each re-export the file writes, one per statement.
pub fn reexports(tree: &Tree, source: &str) -> Vec<Reexport> {
    trees::matches(REEXPORTS, tree, source)
        .into_iter()
        .flatten()
        .map(|capture| Reexport {
            star: capture.name == "star",
            from: module(&capture.text).to_string(),
            line: capture.line,
        })
        .collect()
}

// Each name those statements pass on: a name offered as it is taken unless the
// statement gives it another, and every name where it writes none.
pub fn forwards(tree: &Tree, source: &str) -> Vec<Forward> {
    trees::matches(FORWARDS, tree, source)
        .iter()
        .filter_map(|captures| {
            let text = |wanted: &str| captures.iter().find(|capture| capture.name == wanted);
            let from = text("from")?;
            let name = text("name").map_or("*", |name| name.text.as_str());
            Some(Forward {
                from: module(&from.text).to_string(),
                name: name.to_string(),
                offered: text("offered")
                    .map_or(name, |offered| &offered.text)
                    .to_string(),
                line: text("name").unwrap_or(from).line,
            })
        })
        .collect()
}
