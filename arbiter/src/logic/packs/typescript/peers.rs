use std::collections::HashMap;
use std::collections::HashSet;
use std::path::Path;

use serde_json::Value;

use crate::logic::core::repository::Repo;
use crate::logic::packs::typescript::lockfiles::peers;
use crate::logic::packs::typescript::package_index::index;

// The packages naming each package as a peer of theirs: a peer is the
// consumer's to provide, so the package naming it is the one using it.
pub fn peered(root: &Path, repo: &Repo) -> HashMap<String, HashSet<String>> {
    index(root, repo, names, peers)
}

// The peers a package's manifest names, each with the package.
fn names(manifest: &Value) -> Vec<(String, String)> {
    let Some(package) = manifest.get("name").and_then(Value::as_str) else {
        return Vec::new();
    };
    let peers = manifest.get("peerDependencies").and_then(Value::as_object);
    peers
        .into_iter()
        .flat_map(|peers| peers.keys())
        .map(|peer| (peer.clone(), package.to_string()))
        .collect()
}
