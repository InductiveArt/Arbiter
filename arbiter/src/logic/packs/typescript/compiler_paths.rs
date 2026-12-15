use std::collections::HashMap;
use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;

use serde_json::Map;
use serde_json::Value;
use tree_sitter::Node;

use crate::logic::core::paths::normalized;
use crate::logic::core::trees;
use crate::logic::packs::typescript::aliases::Alias;
use crate::logic::packs::typescript::language::grammar;

pub const CONFIG: &str = "tsconfig.json";

// What a configuration says of where specifiers lead, its own words standing
// over those of the ones it extends.
#[derive(Clone, Default)]
struct Paths {
    // The folder a specifier that is neither relative nor aliased is looked
    // for in, and the one every place is written from.
    base: Option<PathBuf>,
    // The patterns with their places, and the folder of the file writing them.
    written: Option<(PathBuf, Map<String, Value>)>,
}

// The aliases one folder's compiler configuration declares, with those of the
// configurations it splits itself into beside it. Packages gives the folder
// of each package of the repository, which a configuration may extend.
pub fn aliases(config: &Path, root: &Path, packages: &HashMap<String, PathBuf>) -> Vec<Alias> {
    let mut found = declared(&paths(config, root, packages, &mut HashSet::new()));
    let references = read(&root.join(config)).and_then(|parsed| {
        let references = parsed.get("references")?.as_array()?;
        Some(
            references
                .iter()
                .filter_map(|reference| Some(reference.get("path")?.as_str()?.to_string()))
                .collect::<Vec<String>>(),
        )
    });
    let folder = config.parent().unwrap_or(Path::new(""));
    for reference in references.unwrap_or_default() {
        let beside = normalized(&folder.join(reference));
        if beside.parent() == Some(folder) && beside.extension().is_some() {
            let split = paths(&beside, root, packages, &mut HashSet::new());
            found.extend(declared(&split));
        }
    }
    found
}

fn declared(paths: &Paths) -> Vec<Alias> {
    let mut found: Vec<Alias> = Vec::new();
    if let Some((writer, patterns)) = &paths.written {
        let from = paths.base.as_ref().unwrap_or(writer);
        for (pattern, places) in patterns {
            let places: Vec<PathBuf> = places
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|place| normalized(&from.join(place)))
                // A place among the installed packages is a package all the same.
                .filter(|place| !place.iter().any(|part| part == "node_modules"))
                .collect();
            if !places.is_empty() {
                found.push(Alias {
                    pattern: pattern.clone(),
                    places,
                });
            }
        }
    }
    if let Some(base) = &paths.base {
        found.push(Alias {
            pattern: "*".to_string(),
            places: vec![base.join("*")],
        });
    }
    found
}

// Seen holds each configuration on the way, since one may extend itself.
fn paths(
    config: &Path,
    root: &Path,
    packages: &HashMap<String, PathBuf>,
    seen: &mut HashSet<PathBuf>,
) -> Paths {
    if !seen.insert(config.to_path_buf()) {
        return Paths::default();
    }
    let Some(parsed) = read(&root.join(config)) else {
        return Paths::default();
    };
    let folder = config.parent().unwrap_or(Path::new(""));
    let mut found = Paths::default();
    let extended = match parsed.get("extends") {
        Some(Value::Array(several)) => several.iter().filter_map(Value::as_str).collect(),
        Some(Value::String(one)) => vec![one.as_str()],
        _ => Vec::new(),
    };
    for name in extended {
        if let Some(place) = extends(name, folder, root, packages) {
            let above = paths(&place, root, packages, seen);
            found.base = above.base.or(found.base);
            found.written = above.written.or(found.written);
        }
    }
    let options = parsed.get("compilerOptions");
    let option = |name: &str| options.and_then(|options| options.get(name));
    if let Some(base) = option("baseUrl").and_then(Value::as_str) {
        found.base = Some(normalized(&folder.join(base)));
    }
    if let Some(patterns) = option("paths").and_then(Value::as_object) {
        found.written = Some((folder.to_path_buf(), patterns.clone()));
    }
    found
}

// The file a configuration extends: by path, or inside a package of the
// repository. A published package's is not the repository's to read.
fn extends(
    name: &str,
    folder: &Path,
    root: &Path,
    packages: &HashMap<String, PathBuf>,
) -> Option<PathBuf> {
    let place = if name.starts_with('.') {
        folder.join(name)
    } else {
        packages.iter().find_map(|(package, home)| {
            let inside = name.strip_prefix(package.as_str())?;
            match inside.strip_prefix('/') {
                Some(file) => Some(home.join(file)),
                None => inside.is_empty().then(|| home.join(CONFIG)),
            }
        })?
    };
    let shown = normalized(&place).to_string_lossy().into_owned();
    [shown.clone(), format!("{shown}.json")]
        .into_iter()
        .map(PathBuf::from)
        .find(|file| root.join(file).is_file())
}

// A configuration read as the compiler reads it: a JSON object that may hold
// comments and trailing commas, which is an object of the language itself.
fn read(config: &Path) -> Option<Value> {
    let source = format!("({}\n)", std::fs::read_to_string(config).ok()?);
    let tree = trees::parse(&grammar(Path::new("config.ts")), &source)?;
    value(tree.root_node(), &source)
}

fn value(node: Node, source: &str) -> Option<Value> {
    let mut walker = node.walk();
    let mut inside = node
        .named_children(&mut walker)
        .filter(|child| !child.is_extra());
    match node.kind() {
        "program" | "expression_statement" | "parenthesized_expression" => {
            inside.find_map(|child| value(child, source))
        }
        "object" => Some(Value::Object(
            inside
                .filter_map(|pair| {
                    let key = value(pair.child_by_field_name("key")?, source)?;
                    let held = value(pair.child_by_field_name("value")?, source)?;
                    Some((key.as_str()?.to_string(), held))
                })
                .collect(),
        )),
        "array" => Some(Value::Array(
            inside.filter_map(|child| value(child, source)).collect(),
        )),
        _ => serde_json::from_str(&source[node.byte_range()]).ok(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use super::aliases;

    // Each alias a folder's configuration declares, with its places.
    fn declared(name: &str, files: &[(&str, &str)]) -> Vec<(String, Vec<PathBuf>)> {
        let root = std::env::temp_dir().join(format!("arbiter-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (file, content) in files {
            let at = root.join(file);
            std::fs::create_dir_all(at.parent().expect("in a folder")).expect("writable");
            std::fs::write(at, content).expect("writable");
        }
        let packages = HashMap::from([("@repo/config".to_string(), PathBuf::from("config"))]);
        let found = aliases(&PathBuf::from("web/tsconfig.json"), &root, &packages)
            .into_iter()
            .map(|alias| (alias.pattern, alias.places))
            .collect();
        let _ = std::fs::remove_dir_all(&root);
        found
    }

    #[test]
    fn a_configuration_s_own_paths_stand_over_those_it_extends() {
        let found = declared(
            "extended",
            &[
                (
                    "config/base.json",
                    r#"{ "compilerOptions": { "paths": { "kept/*": ["./*"], } } } // ends"#,
                ),
                ("web/tsconfig.json", r#"{ "extends": "@repo/config/base" }"#),
            ],
        );
        assert_eq!(
            found,
            [("kept/*".to_string(), vec![PathBuf::from("config/*")])],
            "a place is written from the file declaring it"
        );
        let found = declared(
            "overridden",
            &[
                (
                    "web/base.json",
                    r#"{ "extends": "./tsconfig.json", "compilerOptions": { "paths": { "lost/*": ["./*"] } } }"#,
                ),
                (
                    "web/tsconfig.json",
                    r#"{ "extends": "./base.json", "compilerOptions": { "paths": { "@/*": ["./src/*"], "lib": ["./node_modules/lib"] } } }"#,
                ),
            ],
        );
        assert_eq!(
            found,
            [("@/*".to_string(), vec![PathBuf::from("web/src/*")])]
        );
    }

    #[test]
    fn a_configuration_split_beside_itself_declares_what_its_parts_do() {
        let found = declared(
            "split",
            &[
                (
                    "web/tsconfig.json",
                    r#"{ "files": [], "references": [{ "path": "./tsconfig.app.json" }, { "path": "../other" }] }"#,
                ),
                (
                    "web/tsconfig.app.json",
                    r#"{ "compilerOptions": { "baseUrl": "./src", "paths": { "@/*": ["./*"] } } }"#,
                ),
                (
                    "other/tsconfig.json",
                    r#"{ "compilerOptions": { "paths": { "theirs/*": ["./*"] } } }"#,
                ),
            ],
        );
        assert_eq!(
            found,
            [
                ("@/*".to_string(), vec![PathBuf::from("web/src/*")]),
                ("*".to_string(), vec![PathBuf::from("web/src/*")]),
            ]
        );
    }
}
