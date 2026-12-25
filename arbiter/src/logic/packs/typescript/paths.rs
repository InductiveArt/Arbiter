use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;

// The file a module specifier reaches among the repository's files: itself,
// the source it is compiled from, with a TypeScript extension, the script it
// names without its extension, or the index of the folder it names.
pub fn existing(path: &Path, present: &HashSet<&PathBuf>) -> Option<PathBuf> {
    let shown = path.to_string_lossy();
    let source = [".js", ".jsx"]
        .iter()
        .find_map(|compiled| shown.strip_suffix(compiled))
        .unwrap_or(&shown);
    for candidate in [
        shown.to_string(),
        format!("{source}.ts"),
        format!("{source}.tsx"),
        format!("{shown}.js"),
        format!("{shown}.jsx"),
        format!("{shown}/index.ts"),
        format!("{shown}/index.tsx"),
    ] {
        let candidate = PathBuf::from(candidate);
        if present.contains(&candidate) {
            return Some(candidate);
        }
    }
    None
}
