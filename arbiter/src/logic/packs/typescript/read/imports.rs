use tree_sitter::Tree;

use crate::logic::core::trees;
use crate::logic::core::violation::Kind;
use crate::logic::core::violation::Violation;

const USES: &str = include_str!("../../../../../packs/typescript/uses.scm");

pub fn imports(tree: &Tree, source: &str) -> Vec<(String, String, usize, bool)> {
    trees::matches(USES, tree, source)
        .into_iter()
        .filter_map(|captures| {
            // A dynamic literal import and a namespace import take names only
            // run time resolves: the star stands for every name the module offers.
            if let Some(dynamic) = captures.iter().find(|capture| capture.name == "dynamic") {
                return Some((dynamic.text.clone(), "*".to_string(), dynamic.line, false));
            }
            let typed = captures.iter().any(|capture| capture.name == "typemark");
            if captures.iter().any(|capture| capture.name == "namespace") {
                let from = captures.iter().find(|capture| capture.name == "source")?;
                return Some((from.text.clone(), "*".to_string(), from.line, typed));
            }
            // A default import takes what the module offers as its default, under
            // a word no declaration can carry.
            if captures.iter().any(|capture| capture.name == "default") {
                let from = captures.iter().find(|capture| capture.name == "source")?;
                return Some((from.text.clone(), "default".to_string(), from.line, typed));
            }
            // A bare import binds nothing at all; the empty name matches no definition.
            if let Some(bare) = captures.iter().find(|capture| capture.name == "bare") {
                return Some((bare.text.clone(), String::new(), bare.line, false));
            }
            let from = captures.iter().find(|capture| capture.name == "source")?;
            let name = captures.iter().find(|capture| capture.name == "name")?;
            Some((from.text.clone(), name.text.clone(), name.line, typed))
        })
        .map(|(from, name, line, typed)| (module(&from).to_string(), name, line, typed))
        .collect()
}

// The module a specifier names, less the query a bundler reads after a `?`:
// `./tokens.css?raw` is the file `./tokens.css`, loaded as text.
pub fn module(specifier: &str) -> &str {
    specifier
        .split_once('?')
        .map_or(specifier, |(module, _)| module)
}

// Each import hiding what it names: a name bound under another name, or a
// module reached through a value only run time resolves.
pub fn hidden(tree: &Tree, source: &str) -> Vec<Violation> {
    let mut found = Vec::new();
    for captures in trees::matches(USES, tree, source) {
        for capture in captures {
            let kind = match capture.name.as_str() {
                "aliased" => {
                    let alias = capture.text.rsplit(" as ").next().unwrap_or("");
                    Kind::Alias(alias.trim().to_string())
                }
                "computed" => Kind::ComputedImport,
                _ => continue,
            };
            found.push(Violation::at(capture.line, kind));
        }
    }
    found
}
