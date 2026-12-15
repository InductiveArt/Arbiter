use std::collections::HashMap;

use tree_sitter::Node;

// The attributes each top-level item carries, under the line of the item's
// name and by the path each is written with: an attribute macro may hand
// the item to a library that calls it, and no path then names the item.
pub fn marks(root: Node, source: &str) -> HashMap<usize, Vec<String>> {
    let mut found = HashMap::new();
    for item in (0..root.named_child_count()).filter_map(|index| root.named_child(index)) {
        let Some(name) = item.child_by_field_name("name") else {
            continue;
        };
        let mut carried = Vec::new();
        let mut above = item.prev_named_sibling();
        while let Some(node) = above {
            match node.kind() {
                "attribute_item" => carried.extend(written(node, source)),
                "line_comment" | "block_comment" => {}
                _ => break,
            }
            above = node.prev_named_sibling();
        }
        if !carried.is_empty() {
            found.insert(name.start_position().row + 1, carried);
        }
    }
    found
}

// The path an attribute opens with, its arguments left out.
fn written(attribute_item: Node, source: &str) -> Option<String> {
    let path = attribute_item.named_child(0)?.named_child(0)?;
    Some(source[path.byte_range()].to_string())
}
