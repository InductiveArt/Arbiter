use tree_sitter::Node;

use crate::logic::core::violation::Kind;
use crate::logic::core::violation::Violation;
use crate::logic::packs::rust::reading::Entry;
use crate::logic::packs::rust::reading::Import;
use crate::logic::packs::rust::reading::Use;
use crate::logic::packs::rust::use_tree::leaves;
use crate::logic::packs::rust::use_tree::BINDING;

// Every path a file writes, by what writing it does: a use declaration binds
// a name to a path or takes all a module offers, and any other path uses the
// name it ends with.
#[derive(Default)]
pub struct Paths {
    pub uses: Vec<Use>,
    pub entries: Vec<Entry>,
    pub imports: Vec<Import>,
    pub globs: Vec<String>,
    // Each use declaration binding more than one name, and each name one
    // binds under another.
    pub violations: Vec<Violation>,
}

pub fn paths(root: Node, source: &str) -> Paths {
    let mut found = Paths::default();
    collect(root, source, 0, &mut found);
    found
}

// Inline is how many modules written inside the file stand around the node.
fn collect(node: Node, source: &str, inline: usize, found: &mut Paths) {
    match node.kind() {
        kind if BINDING.contains(&kind) => return declared(node, source, inline, found),
        // Among a macro's tokens the parser builds no path node.
        "token_tree" => {
            let mut tokens = Vec::new();
            tokens_of(node, &mut tokens);
            return among(&tokens, source, inline, found);
        }
        "scoped_identifier" | "scoped_type_identifier" => {
            let parts = (
                node.child_by_field_name("path"),
                node.child_by_field_name("name"),
            );
            if let (Some(module), Some(name)) = parts {
                found.uses.push(Use {
                    module: from_file(&source[module.byte_range()], inline),
                    name: source[name.byte_range()].to_string(),
                    line: name.start_position().row + 1,
                });
            }
        }
        _ => {}
    }
    let inline = inline + usize::from(node.kind() == "mod_item");
    for index in 0..node.child_count() {
        if let Some(child) = node.child(index) {
            collect(child, source, inline, found);
        }
    }
}

fn declared(node: Node, source: &str, inline: usize, found: &mut Paths) {
    let leaves = leaves(node, source);
    if leaves.len() > 1 {
        let seen = Kind::CrowdedImport(leaves.len());
        let line = node.start_position().row + 1;
        found.violations.push(Violation::at(line, seen));
    }
    for leaf in leaves {
        let path = from_file(&leaf.path, inline);
        let first = path.split("::").next().unwrap_or(&path).to_string();
        found.entries.push(Entry {
            first,
            line: leaf.line,
        });
        if leaf.star {
            found.globs.push(path);
            continue;
        }
        let (module, own) = path.rsplit_once("::").unwrap_or(("", &path));
        if !module.is_empty() {
            found.uses.push(Use {
                module: module.to_string(),
                name: own.to_string(),
                line: leaf.line,
            });
        }
        // Importing a trait as _ brings its methods without any name to hide.
        if let Some(alias) = leaf.alias.as_ref().filter(|alias| *alias != "_") {
            let seen = Kind::Alias(alias.clone());
            found.violations.push(Violation::at(leaf.line, seen));
        }
        found.imports.push(Import {
            name: leaf.alias.unwrap_or_else(|| own.to_string()),
            path,
        });
    }
}

// A path as the file's own module would write it: `super` first climbs out of
// the inline modules around it, and a path from the root namespace, as
// `::name::item` is, names the crate after the colons.
fn from_file(path: &str, inline: usize) -> String {
    let mut segments: Vec<&str> = path
        .split("::")
        .map(str::trim)
        .filter(|segment| !segment.is_empty())
        .collect();
    let climbed = segments
        .iter()
        .take_while(|segment| **segment == "super")
        .count()
        .min(inline);
    if climbed > 0 {
        segments.drain(..climbed);
        if segments.first() != Some(&"super") {
            segments.insert(0, "self");
        }
    }
    segments.join("::")
}

fn tokens_of<'tree>(node: Node<'tree>, tokens: &mut Vec<Node<'tree>>) {
    if node.child_count() == 0 {
        tokens.push(node);
        return;
    }
    for index in 0..node.child_count() {
        if let Some(child) = node.child(index) {
            tokens_of(child, tokens);
        }
    }
}

// Each path in a run of tokens, every level of it, as path nodes give them:
// segments joined by `::`, `$crate` read as the crate defining the macro.
fn among(tokens: &[Node], source: &str, inline: usize, found: &mut Paths) {
    let mut path: Vec<String> = Vec::new();
    let mut joined = false;
    for token in tokens {
        let text = &source[token.byte_range()];
        let segment = match token.kind() {
            "identifier" | "self" | "super" | "crate" => Some(text),
            "metavariable" if text == "$crate" => Some("crate"),
            _ => None,
        };
        match segment {
            Some(segment) => {
                if joined {
                    found.uses.push(Use {
                        module: from_file(&path.join("::"), inline),
                        name: segment.to_string(),
                        line: token.start_position().row + 1,
                    });
                } else {
                    path.clear();
                }
                path.push(segment.to_string());
                joined = false;
            }
            None if token.kind() == "::" && !path.is_empty() && !joined => joined = true,
            None => {
                path.clear();
                joined = false;
            }
        }
    }
}
