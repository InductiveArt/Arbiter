use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;

use crate::domain::found_units::FoundUnits;
use crate::domain::marker::Marker;
use crate::domain::unit::Unit;
use crate::logic::core::ecosystems::ecosystems;
use crate::logic::core::language::settings_folders;
use crate::logic::core::language::Language;
use crate::logic::core::listing::committed::committed;
use crate::logic::core::listing::list;
use crate::logic::core::markers::read_markers;
use crate::logic::core::repository::Repo;
use program_runner::file::File;

// The units under a folder as the languages find them: the files no rule
// keeps out, grouped under the folders their markers make units, and the
// folders below holding a repository of their own.
pub fn find(root: &Path, languages: &[&dyn Language]) -> Result<FoundUnits, String> {
    let outputs: Vec<&str> = languages
        .iter()
        .flat_map(|language| language.outputs().iter().copied())
        .collect();
    let carried = committed(root);
    let listing = list(
        root,
        &outputs,
        &settings_folders(languages),
        &carried,
        &mut || Ok(()),
    )?;
    let markers = read_markers(
        root,
        &listing.files,
        &ecosystems(languages)?,
        &mut || Ok(()),
    )?;
    Ok(FoundUnits {
        units: group_files_by_unit(&listing.files, &markers),
        foreign: listing.foreign,
    })
}

// The repository the graph reads, built from the units found: their files,
// and what a law asks of the files by name: the manifests and the lockfiles.
// A setting is a file ending in a path a language's programs look for.
pub fn repo(found: FoundUnits, languages: &[&dyn Language]) -> Repo {
    let lockfiles: HashSet<&str> = languages
        .iter()
        .flat_map(|language| language.lockfiles().iter().copied())
        .collect();
    let named = |file: &PathBuf, names: &HashSet<&str>| {
        file.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| names.contains(name))
    };
    let mut files: Vec<PathBuf> = found
        .units
        .iter()
        .flat_map(|unit| unit.files.iter().map(|file| file.path.clone()))
        .collect();
    files.sort();
    let manifests: BTreeSet<PathBuf> = found
        .units
        .iter()
        .flat_map(|unit| unit.markers.iter().map(|marker| marker.path.clone()))
        .collect();
    Repo {
        units: found.units,
        roots: BTreeSet::new(),
        lockfiles: files
            .iter()
            .filter(|file| named(file, &lockfiles))
            .cloned()
            .collect(),
        settings: files
            .iter()
            .filter(|file| {
                languages
                    .iter()
                    .flat_map(|language| language.settings())
                    .any(|setting| file.ends_with(setting))
            })
            .cloned()
            .collect(),
        manifests: manifests.into_iter().collect(),
        foreign: found.foreign,
        stated: Vec::new(),
        reads: Vec::new(),
        commands: BTreeMap::new(),
        marked: BTreeMap::new(),
        files,
    }
}

// The repository under a folder, found and built in one go.
pub fn scan(root: &Path, languages: &[&dyn Language]) -> Result<Repo, String> {
    Ok(repo(find(root, languages)?, languages))
}

// Every unit, sorted by path, the listed folder itself first. A unit is the
// listed folder or any folder under it holding a marker, and a file goes to
// the deepest unit above it, so each listed file is under exactly one. No
// disk is touched and no file name is weighed: each marker names its own
// path, so the markers alone say where the units are.
pub fn group_files_by_unit(files: &[File], markers: &[Marker]) -> Vec<Unit> {
    let whole = Path::new("");
    let mut units: BTreeMap<PathBuf, Unit> = BTreeMap::new();
    units.insert(whole.to_path_buf(), unit(whole));
    for marker in markers {
        let folder = marker.path.parent().unwrap_or(whole);
        units
            .entry(folder.to_path_buf())
            .or_insert_with(|| unit(folder))
            .markers
            .push(marker.clone());
    }
    for file in files {
        let folder = file
            .path
            .ancestors()
            .skip(1)
            .find(|above| units.contains_key(*above))
            .unwrap_or(whole);
        if let Some(unit) = units.get_mut(folder) {
            unit.files.push(file.clone());
        }
    }
    units.into_values().collect()
}

fn unit(folder: &Path) -> Unit {
    Unit {
        path: folder.to_path_buf(),
        ..Unit::default()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::group_files_by_unit;
    use crate::domain::marker::Marker;
    use crate::domain::unit::Unit;
    use program_runner::file::File;

    fn list(paths: &[&str]) -> Vec<File> {
        paths
            .iter()
            .map(|path| File {
                path: PathBuf::from(path),
                bytes: path.len() as u64,
                digest: format!("digest of {path}"),
            })
            .collect()
    }

    // Each marker by its path and the ecosystem it marks for.
    fn markers(told: &[(&str, &str)]) -> Vec<Marker> {
        told.iter()
            .map(|(path, ecosystem)| Marker {
                path: PathBuf::from(path),
                ecosystem: ecosystem.to_string(),
                ..Marker::default()
            })
            .collect()
    }

    // Each unit as its path, the ecosystems of its markers and its files'
    // paths.
    fn told(units: &[Unit]) -> Vec<(String, Vec<String>, Vec<String>)> {
        units
            .iter()
            .map(|unit| {
                (
                    unit.path.to_string_lossy().into_owned(),
                    unit.markers
                        .iter()
                        .map(|marker| marker.ecosystem.clone())
                        .collect(),
                    unit.files
                        .iter()
                        .map(|file| file.path.to_string_lossy().into_owned())
                        .collect(),
                )
            })
            .collect()
    }

    fn unit(path: &str, ecosystems: &[&str], files: &[&str]) -> (String, Vec<String>, Vec<String>) {
        (
            path.to_string(),
            ecosystems.iter().map(|name| name.to_string()).collect(),
            files.iter().map(|file| file.to_string()).collect(),
        )
    }

    #[test]
    fn the_listed_folder_is_a_unit_even_with_no_marker_and_holds_what_no_other_takes() {
        let units = group_files_by_unit(&list(&["README.md", "docs/a.md"]), &markers(&[]));
        assert_eq!(told(&units), [unit("", &[], &["README.md", "docs/a.md"])]);
        let empty = group_files_by_unit(&list(&[]), &markers(&[]));
        assert_eq!(told(&empty), [unit("", &[], &[])]);
    }

    #[test]
    fn a_folder_holding_a_marker_is_a_unit_and_its_files_leave_the_one_above() {
        let listed = list(&[
            "README.md",
            "libs/a/Cargo.toml",
            "libs/a/src/lib.rs",
            "libs/b.txt",
        ]);
        let units = group_files_by_unit(&listed, &markers(&[("libs/a/Cargo.toml", "rust")]));
        assert_eq!(
            told(&units),
            [
                unit("", &[], &["README.md", "libs/b.txt"]),
                unit(
                    "libs/a",
                    &["rust"],
                    &["libs/a/Cargo.toml", "libs/a/src/lib.rs"]
                ),
            ]
        );
        assert_eq!(
            units[1].files[1], listed[2],
            "a file keeps its size and digest"
        );
    }

    #[test]
    fn a_file_goes_to_the_deepest_unit_above_it() {
        let listed = list(&[
            "Cargo.toml",
            "src/lib.rs",
            "tools/x/Cargo.toml",
            "tools/x/inner/a.py",
            "tools/x/inner/pyproject.toml",
            "tools/x/src/main.rs",
        ]);
        let marked = markers(&[
            ("Cargo.toml", "rust"),
            ("tools/x/Cargo.toml", "rust"),
            ("tools/x/inner/pyproject.toml", "python"),
        ]);
        let units = group_files_by_unit(&listed, &marked);
        assert_eq!(
            told(&units),
            [
                unit("", &["rust"], &["Cargo.toml", "src/lib.rs"]),
                unit(
                    "tools/x",
                    &["rust"],
                    &["tools/x/Cargo.toml", "tools/x/src/main.rs"]
                ),
                unit(
                    "tools/x/inner",
                    &["python"],
                    &["tools/x/inner/a.py", "tools/x/inner/pyproject.toml"]
                ),
            ]
        );
        let held: usize = units.iter().map(|unit| unit.files.len()).sum();
        assert_eq!(held, listed.len(), "each file is under exactly one");
    }

    #[test]
    fn a_folder_holding_two_markers_is_one_unit_holding_both() {
        let marked = markers(&[("app/Cargo.toml", "rust"), ("app/pyproject.toml", "python")]);
        let units = group_files_by_unit(&list(&["app/Cargo.toml", "app/pyproject.toml"]), &marked);
        assert_eq!(
            told(&units),
            [
                unit("", &[], &[]),
                unit(
                    "app",
                    &["rust", "python"],
                    &["app/Cargo.toml", "app/pyproject.toml"]
                ),
            ]
        );
    }

    #[test]
    fn a_unit_holds_each_of_its_markers_whole() {
        let only_lists = Marker {
            path: PathBuf::from("ws/Cargo.toml"),
            ecosystem: "rust".to_string(),
            members_only: true,
        };
        let marked = vec![only_lists.clone()];
        let units = group_files_by_unit(&list(&["ws/Cargo.toml"]), &marked);
        assert_eq!(units.len(), 2);
        assert_eq!(units[1].markers, [only_lists]);
    }

    #[test]
    fn a_file_named_as_a_marker_makes_no_unit_when_no_marker_tells_it() {
        let units = group_files_by_unit(&list(&["a/Cargo.toml", "a/src/lib.rs"]), &markers(&[]));
        assert_eq!(
            told(&units),
            [unit("", &[], &["a/Cargo.toml", "a/src/lib.rs"])]
        );
    }
}
