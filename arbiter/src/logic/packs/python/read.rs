mod doors;
mod imports;
mod places;
mod suppressions;
mod tautologies;

use std::collections::HashMap;
use std::collections::HashSet;
use std::path::Path;

use tree_sitter::Tree;

use crate::logic::core::definition::Definition;
use crate::logic::core::generated::contract;
use crate::logic::core::prose;
use crate::logic::core::reader::Read;
use crate::logic::core::standing::Standing;
use crate::logic::core::trees;
use crate::logic::core::violation::Kind;
use crate::logic::core::violation::Violation;
use crate::logic::packs::python::language::grammar;
use crate::logic::packs::python::read::doors::doors;
use crate::logic::packs::python::read::imports::allowed_aliases;
use crate::logic::packs::python::read::imports::bindings;
use crate::logic::packs::python::read::imports::captured;
use crate::logic::packs::python::read::imports::imports;
use crate::logic::packs::python::read::imports::loaded;
use crate::logic::packs::python::read::places::places;
use crate::logic::packs::python::read::suppressions::suppressions;
use crate::logic::packs::python::read::tautologies::tautologies;
use crate::logic::packs::python::reading::Chain;
use crate::logic::packs::python::reading::Import;
use crate::logic::packs::python::reading::InitImport;
use crate::logic::packs::python::reading::Plain;
use crate::logic::packs::python::reading::Reading;

const DEFINITIONS: &str = include_str!("../../../../packs/python/definitions.scm");
const MENTIONS: &str = include_str!("../../../../packs/python/mentions.scm");
const PROSE: &str = include_str!("../../../../packs/python/prose.scm");

// One file read whole: its reading, the definitions it offers where its
// standing lets it offer, and what it breaks of the laws its standing holds
// it to. A file the grammar cannot parse leaves nothing.
pub fn read(file: &Path, source: &str, standing: Standing) -> Option<Read<Reading>> {
    let judged = standing.judged();
    let tree = trees::parse(&grammar(), source)?;
    let mut reading = Reading {
        file: file.to_path_buf(),
        held: standing.held(),
        contract: contract(source).map(str::to_string),
        ..Reading::default()
    };
    let mut violations = Vec::new();
    let in_init = file.file_name().is_some_and(|name| name == "__init__.py");
    for (module, name, line) in imports(&tree, source) {
        if judged && in_init {
            reading.init_imports.push(InitImport {
                name: name.clone(),
                line,
            });
        }
        reading.imports.push(Import { module, name, line });
    }
    // A star import binds every name its module offers: the module is
    // reached, and each name the file mentions is taken from it.
    let starred = captured(&tree, source, "star");
    if !starred.is_empty() {
        let mut seen = HashSet::new();
        let named: Vec<(String, usize)> = mentions(&tree, source)
            .into_iter()
            .filter(|(name, _)| seen.insert(name.clone()))
            .collect();
        for (module, line) in starred {
            for (name, at) in &named {
                reading.imports.push(Import {
                    module: module.clone(),
                    name: name.clone(),
                    line: *at,
                });
            }
            reading.imports.push(Import {
                module,
                name: "*".to_string(),
                line,
            });
        }
    }
    for (module, line) in captured(&tree, source, "plain") {
        reading.plains.push(Plain { module, line });
    }
    for (module, line) in loaded(&tree, source) {
        match module {
            Some(module) => reading.plains.push(Plain { module, line }),
            // A module named by data from outside has no literal to become,
            // and an entry point is where that name arrives: only the other
            // files are held to one.
            None if judged => {
                let seen = Violation::at(line, Kind::ComputedImport);
                violations.push(seen);
            }
            None => {}
        }
    }
    reading.bindings = bindings(&tree, source);
    for (chain, line) in captured(&tree, source, "chain") {
        reading.chains.push(Chain { chain, line });
    }
    doors(tree.root_node(), source, &mut reading.doors);
    let places = places(tree.root_node(), source);
    if !standing.offers() {
        return Some(Read {
            places,
            ..Read::of(reading)
        });
    }
    let mut quieted = Vec::new();
    if reading.held {
        quieted = suppressions(file, &tree, source);
        for (asserted, line) in tautologies(tree.root_node(), source) {
            let seen = Violation::at(line, Kind::Tautology(asserted));
            violations.push(seen);
        }
    }
    let mentions = mentions(&tree, source);
    if judged {
        let allowed = allowed_aliases();
        for (text, line) in captured(&tree, source, "alias") {
            let alias = text.rsplit(" as ").next().unwrap_or("").trim().to_string();
            if !allowed.contains(&alias) {
                violations.push(Violation::at(line, Kind::Alias(alias)));
            }
        }
        let idents: HashSet<String> = mentions.iter().map(|(name, _)| name.clone()).collect();
        let (comments, quoted) = trees::prose_parts(PROSE, &tree, source);
        for (token, line) in prose::overreaches(&comments, &idents, &quoted) {
            let seen = Violation::at(line, Kind::CommentOverreach(token));
            violations.push(seen);
        }
    }
    let handed = handed(&tree, source, &reading);
    let mut carried = marks(&tree, source);
    let offered = definitions(&tree, source)
        .into_iter()
        .map(|(name, line)| {
            let place = (name, line);
            let marks = carried.remove(&place).unwrap_or_default();
            let handed = handed.contains(&place);
            let read = Definition::read(place.0, line, &mentions);
            Definition {
                self_used: read.self_used || handed,
                marks,
                ..read
            }
        })
        .collect();
    Some(Read {
        definitions: offered,
        violations,
        suppressions: quieted,
        places,
        ..Read::of(reading)
    })
}

fn definitions(tree: &Tree, source: &str) -> Vec<(String, usize)> {
    trees::texts(DEFINITIONS, tree, source, "def")
        .into_iter()
        .filter(|(name, _)| !name.starts_with('_'))
        .collect()
}

// Each definition the file hands over by decorating it: an object keeps what
// its method is given, as a router keeps a route, and calls it unnamed. A
// function of a module imported whole only wraps what it is given.
fn handed(tree: &Tree, source: &str, reading: &Reading) -> HashSet<(String, usize)> {
    trees::matches(DEFINITIONS, tree, source)
        .into_iter()
        .filter_map(|captures| {
            let holder = captures.iter().find(|capture| capture.name == "holder")?;
            let handed = captures.iter().find(|capture| capture.name == "handed")?;
            let (object, _) = holder.text.rsplit_once('.')?;
            let wrapped = reading.plains.iter().any(|plain| plain.module == object)
                || reading
                    .bindings
                    .iter()
                    .any(|binding| binding.whole && binding.name == object);
            (!wrapped).then(|| (handed.text.clone(), handed.line))
        })
        .collect()
}

// The decorators each definition carries: a library may take what one of
// its decorators is put on, and call it where no import names it.
fn marks(tree: &Tree, source: &str) -> HashMap<(String, usize), Vec<String>> {
    let mut found: HashMap<(String, usize), Vec<String>> = HashMap::new();
    for captures in trees::matches(DEFINITIONS, tree, source) {
        let named = |wanted: &str| captures.iter().find(|capture| capture.name == wanted);
        if let (Some(mark), Some(marked)) = (named("mark"), named("marked")) {
            found
                .entry((marked.text.clone(), marked.line))
                .or_default()
                .push(mark.text.clone());
        }
    }
    found
}

fn mentions(tree: &Tree, source: &str) -> Vec<(String, usize)> {
    trees::texts(MENTIONS, tree, source, "mention")
}
