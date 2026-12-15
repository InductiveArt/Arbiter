use std::path::Path;
use std::path::PathBuf;

use crate::logic::core::conventions;
use crate::logic::core::repository::Repo;
use crate::logic::packs::typescript::packages::declared_packages;

const CONVENTIONS: &str = include_str!("../../../../packs/typescript/conventions.toml");

// The files a library a unit declares reads by its own convention.
pub fn roots(root: &Path, repo: &Repo) -> Vec<PathBuf> {
    let declared = declared_packages(root, repo);
    let names = declared
        .iter()
        .map(|(unit, entry)| (*unit, &entry.dev))
        .collect();
    conventions::roots(CONVENTIONS, &names, repo)
}
