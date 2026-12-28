use std::collections::HashMap;
use std::collections::HashSet;

use tree_sitter::Node;

use crate::logic::core::place::Place;
use crate::logic::core::place::Reach;

// Each place the file reaches by path from where it stands: a path built on
// `__file__` through pathlib or `os.path`, read as far as literals spell
// it, at the line it is used. A name bound once to such a path stands for
// it wherever it is used after; the binding itself reaches nothing. What a
// path is told from in any other way is not read here.
pub fn places(root: Node, source: &str) -> Vec<Place> {
    let rebound = rebound(root, source);
    let mut bound: HashMap<&str, Reach> = HashMap::new();
    let mut found = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if let Some((name, reach)) = binding(node, source, &bound) {
            if !rebound.contains(name) {
                bound.insert(name, reach);
            }
            continue;
        }
        if let Some(reach) = reach(node, source, &bound) {
            found.extend(reach.at(node.start_position().row + 1));
            continue;
        }
        // In the order written, so a name is bound before it is used.
        let mut walker = node.walk();
        let below: Vec<Node> = match node.kind() {
            // The name after the dot and the name of a keyword are no uses
            // of a name bound in the file.
            "attribute" => node.child_by_field_name("object").into_iter().collect(),
            "keyword_argument" => node.child_by_field_name("value").into_iter().collect(),
            _ => node.children(&mut walker).collect(),
        };
        stack.extend(below.into_iter().rev());
    }
    found
}

fn text<'a>(node: Node, source: &'a str) -> &'a str {
    node.utf8_text(source.as_bytes()).unwrap_or("")
}

// A name assigned a path alone, with the path.
fn binding<'a>(
    node: Node,
    source: &'a str,
    bound: &HashMap<&str, Reach>,
) -> Option<(&'a str, Reach)> {
    if node.kind() != "assignment" {
        return None;
    }
    let name = node.child_by_field_name("left")?;
    let reach = reach(node.child_by_field_name("right")?, source, bound)?;
    (name.kind() == "identifier").then(|| (text(name, source), reach))
}

// The names the file binds more than once, or as what a function is given,
// a loop goes over or a definition is called: none stands for one path.
fn rebound<'a>(root: Node, source: &'a str) -> HashSet<&'a str> {
    let mut assigned: HashMap<&str, usize> = HashMap::new();
    let mut rebound = HashSet::new();
    // Each node with whether every name under it is bound there.
    let mut stack = vec![(root, false)];
    while let Some((node, binding)) = stack.pop() {
        if binding && node.kind() == "identifier" {
            rebound.insert(text(node, source));
        }
        let target = match node.kind() {
            "assignment" | "for_statement" | "for_in_clause" => node.child_by_field_name("left"),
            "function_definition" | "class_definition" => node.child_by_field_name("name"),
            _ => None,
        };
        let whole = matches!(
            node.kind(),
            "parameters" | "lambda_parameters" | "as_pattern_target"
        );
        let mut walker = node.walk();
        for child in node.children(&mut walker) {
            let bound = target.is_some_and(|target| target.id() == child.id());
            if bound && node.kind() == "assignment" && child.kind() == "identifier" {
                // One name assigned a value: bound once, it may stand for a path.
                *assigned.entry(text(child, source)).or_default() += 1;
            } else {
                stack.push((child, binding || whole || bound));
            }
        }
    }
    let twice = assigned.into_iter().filter(|(_, times)| *times > 1);
    rebound.extend(twice.map(|(name, _)| name));
    rebound
}

// Where the expression stands, when it builds a path on the file's own.
fn reach(node: Node, source: &str, bound: &HashMap<&str, Reach>) -> Option<Reach> {
    match node.kind() {
        "identifier" => match text(node, source) {
            "__file__" => Some(Reach::file()),
            name => bound.get(name).cloned(),
        },
        "parenthesized_expression" => reach(node.named_child(0)?, source, bound),
        "attribute" => {
            let object = node.child_by_field_name("object")?;
            let name = text(node.child_by_field_name("attribute")?, source);
            (name == "parent").then(|| reach(object, source, bound).map(|reach| reach.above(1)))?
        }
        "subscript" => {
            let parents = node.child_by_field_name("value")?;
            let ending = parents.kind() == "attribute"
                && text(parents.child_by_field_name("attribute")?, source) == "parents";
            let index: usize = text(node.child_by_field_name("subscript")?, source)
                .parse()
                .ok()?;
            let of = reach(parents.child_by_field_name("object")?, source, bound)?;
            ending.then(|| of.above(index + 1))
        }
        "binary_operator" => {
            let divided = text(node.child_by_field_name("operator")?, source) == "/";
            let left = reach(node.child_by_field_name("left")?, source, bound)?;
            let right = node.child_by_field_name("right")?;
            divided.then(|| below(left, right, source))?
        }
        "call" => called(node, source, bound),
        _ => None,
    }
}

// A call that keeps or moves the path it is given: pathlib's `Path`, its
// `resolve`, `absolute` and `joinpath`, and of `os.path` the `abspath`,
// `realpath`, `dirname` and `join`.
fn called(node: Node, source: &str, bound: &HashMap<&str, Reach>) -> Option<Reach> {
    let function = node.child_by_field_name("function")?;
    let arguments = node.child_by_field_name("arguments")?;
    let mut walker = arguments.walk();
    let given: Vec<Node> = arguments.named_children(&mut walker).collect();
    let first = |given: &[Node]| reach(*given.first()?, source, bound);
    // The first part with each part after it joined below.
    let joined = |given: &[Node]| {
        let (from, rest) = given.split_first()?;
        rest.iter()
            .try_fold(reach(*from, source, bound)?, |reach, part| {
                below(reach, *part, source)
            })
    };
    let (object, name) = match function.kind() {
        "identifier" => (None, text(function, source)),
        "attribute" => (
            function.child_by_field_name("object"),
            text(function.child_by_field_name("attribute")?, source),
        ),
        _ => return None,
    };
    let of_os = object.is_some_and(|object| text(object, source).ends_with("path"));
    match name {
        "Path" => joined(&given),
        "resolve" | "absolute" => reach(object?, source, bound),
        "joinpath" => {
            let from = reach(object?, source, bound)?;
            given
                .iter()
                .try_fold(from, |reach, part| below(reach, *part, source))
        }
        "abspath" | "realpath" if of_os => first(&given),
        "dirname" if of_os => first(&given).map(|reach| reach.above(1)),
        "join" if of_os => joined(&given),
        _ => None,
    }
}

// The path with a part joined below: a string no value is set into spells
// it; anything else leaves the tail unspelled. A part from the machine's
// root starts another path, which is none of the file's.
fn below(reach: Reach, part: Node, source: &str) -> Option<Reach> {
    let mut walker = part.walk();
    let spelled = part.kind() == "string"
        && part.named_children(&mut walker).all(|piece| {
            matches!(
                piece.kind(),
                "string_start" | "string_content" | "string_end"
            )
        });
    if !spelled {
        return Some(reach.below(None));
    }
    let mut walker = part.walk();
    let path: String = part
        .named_children(&mut walker)
        .filter(|piece| piece.kind() == "string_content")
        .map(|piece| text(piece, source))
        .collect();
    (!path.starts_with('/')).then(|| reach.below(Some(&path)))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::places;
    use crate::logic::core::trees;
    use crate::logic::packs::python::language::grammar;

    // Each place the source reaches from `unit/tests/test_it.py`, by its
    // line, with a star after one whose tail nothing spells.
    fn reached(source: &str) -> Vec<(usize, String)> {
        let tree = trees::parse(&grammar(), source).expect("the source parses");
        places(tree.root_node(), source)
            .into_iter()
            .filter_map(|place| {
                let path = place.reached_from(Path::new("unit/tests/test_it.py"))?;
                let open = if place.open { "/*" } else { "" };
                Some((place.line, format!("{}{open}", path.display())))
            })
            .collect()
    }

    #[test]
    fn a_path_built_on_the_file_s_own_is_read_where_it_is_used_as_far_as_literals_spell_it() {
        let source = "\
import os
from pathlib import Path

ROOT = Path(__file__).parents[2]
HERE = os.path.dirname(os.path.abspath(__file__))


def test_it(tmp_path, each):
    read(ROOT / \"sdk\")
    read(ROOT.parent / \"web\" / \"lock.json\", tmp_path / \"web\")
    read(ROOT / \"tables\" / f\"{each}.csv\")
    read(os.path.join(HERE, \"..\", \"..\", \"notes\", \"told.txt\"))
    read(Path(__file__).resolve().parent.joinpath(\"data\", \"own.txt\"))
    read(cwd=ROOT)
";
        assert_eq!(
            reached(source),
            [
                (9, "sdk".to_string()),
                (11, "tables/*".to_string()),
                (12, "notes/told.txt".to_string()),
                (13, "unit/tests/data/own.txt".to_string()),
            ],
            "the place above the repository is none of it, and a folder no name follows \
             is what paths are told from"
        );
    }

    #[test]
    fn a_name_stands_for_a_path_only_where_the_file_binds_it_once_and_to_nothing_else() {
        let source = "\
from pathlib import Path

data = Path(__file__).parent / \"data\"
lab = Path(__file__).parent / \"lab\"
lab = other()


def test_it(data):
    read(data / \"given.txt\")
    read(lab / \"rebound.txt\")
    holder.data = 1
    read(Path(\"/etc\") / \"hosts\", str(Path(__file__)))
";
        assert_eq!(
            reached(source),
            [],
            "what a function is given and what is bound twice name no one path"
        );
    }
}
