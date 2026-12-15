use tree_sitter::Node;

// The declarations binding a name to a path.
pub const BINDING: [&str; 2] = ["use_declaration", "extern_crate_declaration"];

// One name a declaration binds: the path it stands for as written, any
// list around it folded in, and the name it goes by when that is another. A
// star binds every name of the module its path names.
pub struct Leaf {
    pub path: String,
    pub alias: Option<String>,
    pub star: bool,
    pub line: usize,
}

impl Leaf {
    // The leaf as a declaration of its own would write it.
    pub fn written(&self) -> String {
        match &self.alias {
            Some(alias) => format!("{} as {alias}", self.path),
            None if self.star => format!("{}::*", self.path),
            None => self.path.clone(),
        }
    }
}

// Every name a declaration binds, in the order it is written: an extern crate
// binds the crate's own name, or the alias it is taken under.
pub fn leaves(declaration: Node, source: &str) -> Vec<Leaf> {
    if let Some(name) = declaration.child_by_field_name("name") {
        let text = |node: Node| source[node.byte_range()].to_string();
        return vec![Leaf {
            path: text(name),
            alias: declaration.child_by_field_name("alias").map(text),
            star: false,
            line: name.start_position().row + 1,
        }];
    }
    declaration
        .child_by_field_name("argument")
        .map(|argument| below("", argument, source))
        .unwrap_or_default()
}

fn below(prefix: &str, node: Node, source: &str) -> Vec<Leaf> {
    let text = |node: Node| source[node.byte_range()].to_string();
    let glued = |tail: Option<Node>| match tail {
        Some(tail) if prefix.is_empty() => text(tail),
        Some(tail) if tail.kind() == "self" => prefix.to_string(),
        Some(tail) => format!("{prefix}::{}", text(tail)),
        None => prefix.to_string(),
    };
    let leaf = |path: String| Leaf {
        path,
        alias: None,
        star: false,
        line: node.start_position().row + 1,
    };
    match node.kind() {
        "use_list" => (0..node.named_child_count())
            .filter_map(|index| node.named_child(index))
            .filter(|child| !child.is_extra())
            .flat_map(|child| below(prefix, child, source))
            .collect(),
        "scoped_use_list" => {
            let deeper = glued(node.child_by_field_name("path"));
            node.child_by_field_name("list")
                .map(|list| below(&deeper, list, source))
                .unwrap_or_default()
        }
        "use_as_clause" => vec![Leaf {
            alias: node.child_by_field_name("alias").map(text),
            ..leaf(glued(node.child_by_field_name("path")))
        }],
        "use_wildcard" => vec![Leaf {
            star: true,
            ..leaf(glued(node.named_child(0)))
        }],
        _ => vec![leaf(glued(Some(node)))],
    }
}
