use std::collections::HashMap;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::Mutex;
use std::sync::PoisonError;

use streaming_iterator::StreamingIterator;
use tree_sitter::Language;
use tree_sitter::Parser;
use tree_sitter::Query;
use tree_sitter::QueryCursor;
use tree_sitter::Tree;

// Each grammar's queries as compiled, by their text.
type Compiled = HashMap<Language, HashMap<String, Arc<Query>>>;

// Every query compiled so far. Compiling one costs far more than running it
// over a file, and the same few are run over every file read, so each is
// compiled once and kept for the life of the process.
static COMPILED: LazyLock<Mutex<Compiled>> = LazyLock::new(|| Mutex::new(HashMap::new()));

// The query a grammar compiles a text into, compiled the first time it is
// asked for and handed back every time after.
fn compiled(language: &Language, text: &str) -> Arc<Query> {
    let mut kept = COMPILED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(query) = kept.get(language).and_then(|queries| queries.get(text)) {
        return Arc::clone(query);
    }
    let query = Arc::new(Query::new(language, text).expect("a pack's query parses"));
    kept.entry(language.clone())
        .or_default()
        .insert(text.to_string(), Arc::clone(&query));
    query
}

pub struct Capture {
    pub name: String,
    pub text: String,
    pub line: usize,
}

pub fn parse(language: &Language, source: &str) -> Option<Tree> {
    let mut parser = Parser::new();
    parser.set_language(language).ok()?;
    parser.parse(source, None)
}

// The text and line of every capture bearing one name.
pub fn texts(query: &str, tree: &Tree, source: &str, wanted: &str) -> Vec<(String, usize)> {
    matches(query, tree, source)
        .into_iter()
        .flatten()
        .filter(|capture| capture.name == wanted)
        .map(|capture| (capture.text, capture.line))
        .collect()
}

// A file's comments with their lines, and everything it quotes as one text.
pub fn prose_parts(query: &str, tree: &Tree, source: &str) -> (Vec<(String, usize)>, String) {
    let mut comments = Vec::new();
    let mut quoted = String::new();
    for captures in matches(query, tree, source) {
        for capture in captures {
            match capture.name.as_str() {
                "comment" => comments.push((capture.text, capture.line)),
                "quoted" => {
                    quoted.push_str(&capture.text);
                    quoted.push('\n');
                }
                _ => {}
            }
        }
    }
    (comments, quoted)
}

// Every match of the query over the tree, compiled under the grammar that
// parsed the tree, so a query never reads a tree another grammar built.
pub fn matches(query_source: &str, tree: &Tree, source: &str) -> Vec<Vec<Capture>> {
    let query = compiled(&tree.language(), query_source);
    let mut cursor = QueryCursor::new();
    let mut found = Vec::new();
    let mut iterated = cursor.matches(&query, tree.root_node(), source.as_bytes());
    while let Some(matched) = iterated.next() {
        let captures = matched
            .captures
            .iter()
            .map(|capture| Capture {
                name: query.capture_names()[capture.index as usize].to_string(),
                text: capture
                    .node
                    .utf8_text(source.as_bytes())
                    .unwrap_or("")
                    .to_string(),
                line: capture.node.start_position().row + 1,
            })
            .collect();
        found.push(captures);
    }
    found
}

// One function-grain shape: its syntax tree digested with every leaf's text
// erased (structure), and digested again with each leaf's text kept (text).
// Equal structure under unequal text is the same code with renamed
// identifiers or literals.
pub struct Shape {
    pub title: String,
    pub line: usize,
    pub ending: usize,
    pub leaves: usize,
    pub structure: String,
    pub text: String,
}

// Below this, shapes repeat by chance; above it, by hand.
const LEAST_LEAVES: usize = 25;

pub fn shapes(language: &Language, source: &str) -> Vec<Shape> {
    let Some(tree) = parse(language, source) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    collected(tree.root_node(), source, &mut found);
    found
}

fn collected(node: tree_sitter::Node, source: &str, found: &mut Vec<Shape>) {
    if node.kind().contains("function") || node.kind().contains("method") {
        let mut structure = crate::logic::core::digest::Digest::new();
        let mut text = crate::logic::core::digest::Digest::new();
        let leaves = eaten(node, source, &mut structure, &mut text);
        if leaves >= LEAST_LEAVES {
            found.push(Shape {
                title: titled(node, source),
                line: node.start_position().row + 1,
                ending: node.end_position().row + 1,
                leaves,
                structure: structure.hex(),
                text: text.hex(),
            });
        }
    }
    let mut walker = node.walk();
    for child in node.children(&mut walker) {
        collected(child, source, found);
    }
}

// Every node's kind feeds both digests; a leaf's text feeds only the text, so
// a rename moves the text and never the structure. Comments are prose, not
// shape.
fn eaten(
    node: tree_sitter::Node,
    source: &str,
    structure: &mut crate::logic::core::digest::Digest,
    text: &mut crate::logic::core::digest::Digest,
) -> usize {
    if node.kind().contains("comment") {
        return 0;
    }
    structure.eat(node.kind().as_bytes());
    structure.eat(&[0]);
    text.eat(node.kind().as_bytes());
    text.eat(&[0]);
    if node.child_count() == 0 {
        text.eat(node.utf8_text(source.as_bytes()).unwrap_or("").as_bytes());
        text.eat(&[0]);
        return 1;
    }
    let mut walker = node.walk();
    let mut leaves = 0;
    for child in node.children(&mut walker) {
        leaves += eaten(child, source, structure, text);
    }
    leaves
}

// The declared name, or the variable an anonymous function is bound to.
fn titled(node: tree_sitter::Node, source: &str) -> String {
    if let Some(name) = node.child_by_field_name("name") {
        return name.utf8_text(source.as_bytes()).unwrap_or("").to_string();
    }
    if let Some(parent) = node.parent() {
        if parent.kind() == "variable_declarator" {
            if let Some(name) = parent.child_by_field_name("name") {
                return name.utf8_text(source.as_bytes()).unwrap_or("").to_string();
            }
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tree_sitter::Language;

    use super::compiled;
    use super::matches;
    use super::parse;

    const FUNCTIONS: &str = "(function_item name: (identifier) @name)";
    const STRUCTS: &str = "(struct_item name: (type_identifier) @name)";

    fn rust() -> Language {
        tree_sitter_rust::LANGUAGE.into()
    }

    #[test]
    fn a_query_is_compiled_once_and_the_same_one_is_handed_back() {
        let first = compiled(&rust(), FUNCTIONS);
        let again = compiled(&rust(), FUNCTIONS);
        assert!(Arc::ptr_eq(&first, &again));
        let other = compiled(&rust(), STRUCTS);
        assert!(
            !Arc::ptr_eq(&first, &other),
            "another text is another query"
        );
    }

    #[test]
    fn the_same_text_under_another_grammar_is_another_query() {
        let text = "(identifier) @name";
        let rust = compiled(&rust(), text);
        let python = compiled(&tree_sitter_python::LANGUAGE.into(), text);
        assert!(!Arc::ptr_eq(&rust, &python));
    }

    #[test]
    fn a_kept_query_matches_each_file_it_is_run_over() {
        let found = |source: &str| -> Vec<String> {
            let tree = parse(&rust(), source).expect("the source parses");
            matches(FUNCTIONS, &tree, source)
                .into_iter()
                .flatten()
                .map(|capture| capture.text)
                .collect()
        };
        assert_eq!(found("fn one() {}\nfn two() {}\n"), ["one", "two"]);
        assert_eq!(found("struct Held;\nfn three() {}\n"), ["three"]);
    }
}
