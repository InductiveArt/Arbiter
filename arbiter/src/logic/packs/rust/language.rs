use std::path::Path;
use std::path::PathBuf;

use tree_sitter::Language;

use crate::logic::core::repository::Repo;
use crate::logic::core::stance::Stance::Held;
use crate::logic::core::stance::Stance::Never;
use crate::logic::core::stance::Stances;

// The stances the language states: a rule held, or never with the reason
// Rust cannot break it. A rule it does not name is open.
pub static STANCES: Stances = Stances(&[
    ("reexport", Held),
    (
        "self-entry",
        Never("a crate reaches its own items as crate::, never through its published name"),
    ),
    (
        "interior-import",
        Never("pub already walls a crate's interior"),
    ),
    ("hidden-name", Held),
    ("crowded-import", Held),
    (
        "private-import",
        Never("the compiler refuses a module reached past its visibility"),
    ),
    ("comment-overreach", Held),
    ("undeclared-dependency", Held),
    ("unused-dependency", Held),
    (
        "undeclared-protocol",
        Never("a trait is nominal; nothing implements invisibly"),
    ),
    (
        "unpinned-image",
        Never("the language names no container images"),
    ),
    ("tautology", Held),
    ("stale-suppression", Held),
    ("unset-dial", Held),
    ("lowered-dial", Held),
    ("off-channel-dependency", Held),
    (
        "remote-generator",
        Never("the proto pack checks every unit's buf.gen.yaml, whatever its language"),
    ),
    (
        "stale-generated",
        Never("the proto pack checks every unit's buf.gen.yaml, whatever its language"),
    ),
    (
        "inter-language-break",
        Never("the proto pack checks every unit's buf.gen.yaml, whatever its language"),
    ),
]);

pub const LABEL: &str = "rust";

pub const MANIFEST: &str = "Cargo.toml";

pub const LOCKFILES: &[&str] = &["Cargo.lock"];

pub const OUTPUTS: &[&str] = &["target"];

// What cargo, rustup, rustfmt and clippy each look for by name up the
// folders; a `Cargo.toml` above a unit is its workspace's.
pub const SETTINGS: &[&str] = &[
    ".cargo/config.toml",
    ".cargo/config",
    "rust-toolchain.toml",
    "rust-toolchain",
    "rustfmt.toml",
    ".rustfmt.toml",
    "clippy.toml",
    ".clippy.toml",
    "Cargo.toml",
];

pub const AXIOMS: &[&str] = &["cargo"];

pub const ADAPTER: &str = include_str!("../../../../packs/rust/ecosystem.toml");

pub const CONVENTIONS: &str = include_str!("../../../../packs/rust/conventions.toml");

// The crates every program reaches without a manifest declaring them.
pub const BUILTIN_CRATES: [&str; 5] = ["std", "core", "alloc", "proc_macro", "test"];

pub fn grammar() -> Language {
    tree_sitter_rust::LANGUAGE.into()
}

pub fn handles(name: &str) -> bool {
    name.ends_with(".rs")
}

// Cargo's compatibility: a version's parts up to its first nonzero one
// name its epoch, so 2.0.119 is 2 and 0.14.6 is 0.14.
pub fn epoch(version: &str) -> String {
    let release = version.split(['-', '+']).next().unwrap_or(version);
    let parts: Vec<&str> = release.split('.').collect();
    let kept = parts
        .iter()
        .position(|part| *part != "0")
        .map_or(parts.len(), |at| at + 1);
    parts[..kept].join(".")
}

// Cargo's convention: a crate's binary entry is src/main.rs beside its manifest.
pub fn roots(repo: &Repo) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for manifest in &repo.manifests {
        if manifest.file_name().is_none_or(|name| name != MANIFEST) {
            continue;
        }
        let folder = manifest.parent().unwrap_or(Path::new(""));
        let entry = folder.join("src").join("main.rs");
        if repo.files.contains(&entry) {
            found.push(entry);
        }
    }
    found
}
