use std::fs;
use std::path::Path;
use std::path::PathBuf;

use serde_json::Value;

// Each package installed under the node_modules of a folder, as its own
// manifest reads. A manifest that does not read tells nothing.
pub fn installed(folder: &Path) -> Vec<Value> {
    package_dirs(&folder.join("node_modules"))
        .into_iter()
        .filter_map(|dir| fs::read_to_string(dir.join("package.json")).ok())
        .filter_map(|text| serde_json::from_str(&text).ok())
        .collect()
}

// The installed packages, one folder each; a scope folder holds its own children.
fn package_dirs(modules: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(modules) else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if name.starts_with('@') {
            if let Ok(scoped) = fs::read_dir(entry.path()) {
                dirs.extend(scoped.flatten().map(|child| child.path()));
            }
        } else {
            dirs.push(entry.path());
        }
    }
    dirs
}
