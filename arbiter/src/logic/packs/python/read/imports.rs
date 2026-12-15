use tree_sitter::Tree;

use crate::logic::core::trees;
use crate::logic::packs::python::language::BAR;
use crate::logic::packs::python::modules::dotted;
use crate::logic::packs::python::reading::Binding;

const USES: &str = include_str!("../../../../../packs/python/uses.scm");

pub fn captured(tree: &Tree, source: &str, wanted: &str) -> Vec<(String, usize)> {
    trees::texts(USES, tree, source, wanted)
}

pub fn imports(tree: &Tree, source: &str) -> Vec<(String, String, usize)> {
    trees::matches(USES, tree, source)
        .into_iter()
        .filter_map(|captures| {
            let module = captures.iter().find(|capture| capture.name == "module")?;
            let name = captures.iter().find(|capture| capture.name == "name")?;
            Some((module.text.clone(), name.text.clone(), name.line))
        })
        .collect()
}

// Each name an import binds: an import statement binds the first segment of
// its module, or an alias for the whole of it.
pub fn bindings(tree: &Tree, source: &str) -> Vec<Binding> {
    trees::matches(USES, tree, source)
        .into_iter()
        .filter_map(|captures| {
            let text = |wanted: &str| {
                let capture = captures.iter().find(|capture| capture.name == wanted)?;
                Some(capture.text.clone())
            };
            let bound = text("bound");
            if let Some(module) = text("plain") {
                let first = module.split('.').next().unwrap_or(&module).to_string();
                return Some(Binding {
                    path: bound.as_ref().map_or(first.clone(), |_| module),
                    name: bound.unwrap_or(first),
                    whole: true,
                });
            }
            let name = text("name")?;
            Some(Binding {
                path: dotted(&text("module")?, &name),
                name: bound.unwrap_or(name),
                whole: false,
            })
        })
        .collect()
}

// Run-time imports: Some(module) when the call names a literal, None when
// the value only run time resolves.
pub fn loaded(tree: &Tree, source: &str) -> Vec<(Option<String>, usize)> {
    trees::matches(USES, tree, source)
        .into_iter()
        .filter_map(|captures| {
            let loader = captures.iter().find(|capture| capture.name == "loader")?;
            let importer = matches!(
                loader.text.as_str(),
                "__import__" | "import_module" | "importlib.import_module"
            );
            if !importer {
                return None;
            }
            if let Some(dynamic) = captures.iter().find(|capture| capture.name == "dynamic") {
                return Some((literal_module(&dynamic.text), dynamic.line));
            }
            captures
                .iter()
                .find(|capture| capture.name == "computed")
                .map(|computed| (None, computed.line))
        })
        .collect()
}

// A plain or raw literal names its module; an f-string resolves at run time.
fn literal_module(text: &str) -> Option<String> {
    let trimmed = text.trim();
    let at = trimmed.find(['"', '\''])?;
    let (prefix, quoted) = trimmed.split_at(at);
    if prefix.to_ascii_lowercase().contains('f') {
        return None;
    }
    let inner = quoted.trim_matches(['"', '\'']);
    (!inner.is_empty()).then(|| inner.to_string())
}

pub fn allowed_aliases() -> Vec<String> {
    let Ok(bar) = BAR.parse::<toml::Value>() else {
        return Vec::new();
    };
    bar.get("aliases")
        .and_then(|aliases| aliases.get("allowed"))
        .and_then(toml::Value::as_array)
        .map(|allowed| {
            allowed
                .iter()
                .filter_map(|name| name.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}
