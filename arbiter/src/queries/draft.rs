use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

use crate::logic::core::graph::Graph;

// The folder grain of `.arbiter/units.toml` drafted from today's imports:
// one inner entry per child of the folder, naming what the child uses and
// who uses it. Each end is named where the two paths part - the sibling
// both sit beside - and another unit by its folder from the root. Every
// entry holds today, so what is left to decide is what to take away.
pub fn drafted(found: &Graph, scope: &Path) -> Vec<String> {
    let unit = found.repo.unit_of(scope);
    let home = &found.repo.units[unit].path;
    let child = |file: &Path| -> Option<PathBuf> {
        let first = file.strip_prefix(scope).ok()?.components().next()?;
        Some(scope.join(first))
    };
    let named = |near: &Path, far: &Path, far_unit: usize| -> String {
        if far_unit != unit {
            let path = found.repo.units[far_unit]
                .path
                .to_string_lossy()
                .to_string();
            return if path.is_empty() {
                "//*".to_string()
            } else {
                format!("//{path}")
            };
        }
        let shared = near
            .components()
            .zip(far.components())
            .take_while(|(a, b)| a == b)
            .count();
        let parted: PathBuf = far.components().take(shared + 1).collect();
        relative(home, &parted)
    };
    let mut uses: BTreeMap<PathBuf, BTreeSet<String>> = BTreeMap::new();
    let mut users: BTreeMap<PathBuf, BTreeSet<String>> = BTreeMap::new();
    for edge in found.source_edges() {
        let def = &found.defs[edge.def];
        if edge.unit == unit {
            if let Some(near) = child(&edge.file).filter(|near| !def.file.starts_with(near)) {
                let far = named(&near, &def.file, def.unit);
                uses.entry(near.clone()).or_default().insert(far);
                users.entry(near).or_default();
            }
        }
        if def.unit == unit {
            if let Some(near) = child(&def.file).filter(|near| !edge.file.starts_with(near)) {
                let far = named(&near, &edge.file, edge.unit);
                users.entry(near.clone()).or_default().insert(far);
                uses.entry(near).or_default();
            }
        }
    }
    let listed = |set: &BTreeSet<String>| {
        set.iter()
            .map(|entry| toml::Value::String(entry.clone()).to_string())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let name = toml::Value::String(found.repo.unit_name(unit)).to_string();
    let mut lines = Vec::new();
    for (near, used) in &uses {
        let key = toml::Value::String(relative(home, near)).to_string();
        lines.push(format!("[units.{name}.inner.{key}]"));
        lines.push(format!("visibility = [{}]", listed(&users[near])));
        lines.push(format!("deps = [{}]", listed(used)));
        lines.push(String::new());
    }
    lines.pop();
    lines
}

fn relative(home: &Path, path: &Path) -> String {
    path.strip_prefix(home)
        .unwrap_or(path)
        .to_string_lossy()
        .to_string()
}
