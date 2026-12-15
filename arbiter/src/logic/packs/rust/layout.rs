use std::path::Path;
use std::path::PathBuf;

// The folders Cargo makes a crate of each file in.
const TARGET_FOLDERS: [&str; 3] = ["tests", "examples", "benches"];

// A package as its manifest lays it out: its folder, and the files it names as
// the root of a crate, its library's apart.
pub struct Package {
    pub folder: PathBuf,
    pub library: Option<PathBuf>,
    pub targets: Vec<PathBuf>,
}

impl Package {
    // The folder a target the manifest names finds its modules in, when the
    // file sits in one Cargo would not have looked in by itself.
    fn named_home(&self, file: &Path) -> Option<&Path> {
        self.library
            .iter()
            .chain(&self.targets)
            .filter_map(|target| target.parent())
            .filter(|home| file.starts_with(home) && !self.conventional(home))
            .max_by_key(|home| home.components().count())
    }

    fn conventional(&self, home: &Path) -> bool {
        home.strip_prefix(&self.folder).is_ok_and(|inside| {
            inside == Path::new("src")
                || inside.starts_with("src/bin")
                || TARGET_FOLDERS
                    .iter()
                    .any(|folder| inside.starts_with(folder))
        })
    }
}

// Where a crate finds its modules, as Cargo lays a package out: the library
// and the main binary under src, every other binary, test, example and bench
// a crate of its own; and the file it was read for, as a module path from
// that crate's root.
pub struct CrateLayout {
    pub dir: PathBuf,
    // The files that can be the crate's root module.
    pub roots: Vec<PathBuf>,
    pub own: Vec<String>,
}

impl CrateLayout {
    pub fn of(package: &Package, file: &Path) -> CrateLayout {
        if let Some(home) = package.named_home(file) {
            let roots: Vec<PathBuf> = package
                .library
                .iter()
                .chain(&package.targets)
                .filter(|target| target.parent() == Some(home))
                .cloned()
                .collect();
            let own = if roots.iter().any(|root| root == file) {
                Vec::new()
            } else {
                module_path(&names(file, home))
            };
            return CrateLayout {
                dir: home.to_path_buf(),
                roots,
                own,
            };
        }
        let unit = package.folder.as_path();
        let parts = names(file, unit);
        match parts.as_slice() {
            ["src", "bin", _] => CrateLayout {
                dir: unit.join("src").join("bin"),
                roots: vec![file.to_path_buf()],
                own: Vec::new(),
            },
            ["src", "bin", binary, rest @ ..] => {
                let dir = unit.join("src").join("bin").join(binary);
                CrateLayout {
                    roots: vec![dir.join("main.rs")],
                    own: module_path(rest),
                    dir,
                }
            }
            ["src", rest @ ..] => {
                let dir = unit.join("src");
                CrateLayout {
                    roots: vec![dir.join("lib.rs"), dir.join("main.rs")],
                    own: module_path(rest),
                    dir,
                }
            }
            [folder, _] if TARGET_FOLDERS.contains(folder) => CrateLayout {
                dir: unit.join(folder),
                roots: vec![file.to_path_buf()],
                own: Vec::new(),
            },
            // A module the folder's crates share, as tests/common/mod.rs is.
            [folder, rest @ ..] if TARGET_FOLDERS.contains(folder) => CrateLayout {
                dir: unit.join(folder),
                roots: Vec::new(),
                own: module_path(rest),
            },
            _ => CrateLayout {
                dir: file.parent().map(Path::to_path_buf).unwrap_or_default(),
                roots: vec![file.to_path_buf()],
                own: Vec::new(),
            },
        }
    }

    // A crate of the repository as another reaches it by name: its library.
    pub fn library(package: &Package) -> CrateLayout {
        let root = package
            .library
            .clone()
            .unwrap_or_else(|| package.folder.join("src").join("lib.rs"));
        CrateLayout {
            dir: root.parent().map(Path::to_path_buf).unwrap_or_default(),
            roots: vec![root],
            own: Vec::new(),
        }
    }

    // The files a module path can live in: the crate's root for no path,
    // otherwise the file its last segment names or that folder's mod.rs.
    pub fn files(&self, path: &[String]) -> Vec<PathBuf> {
        if path.is_empty() {
            return self.roots.clone();
        }
        let folder = path
            .iter()
            .fold(self.dir.clone(), |at, segment| at.join(segment));
        vec![folder.with_extension("rs"), folder.join("mod.rs")]
    }
}

// A file's path from a folder above it, name by name.
fn names<'file>(file: &'file Path, folder: &Path) -> Vec<&'file str> {
    file.strip_prefix(folder)
        .unwrap_or(file)
        .iter()
        .filter_map(|part| part.to_str())
        .collect()
}

// A file's module path from the folder its crate finds modules in: a mod.rs
// names its folder's module, and a crate's root file names none.
fn module_path(inside: &[&str]) -> Vec<String> {
    match inside {
        [] | ["lib.rs"] | ["main.rs"] => Vec::new(),
        [folders @ .., last] => {
            let mut path: Vec<String> = folders.iter().map(|folder| folder.to_string()).collect();
            if *last != "mod.rs" {
                path.push(last.trim_end_matches(".rs").to_string());
            }
            path
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::path::PathBuf;

    use super::CrateLayout;
    use super::Package;

    fn package(library: Option<&str>, targets: &[&str]) -> Package {
        Package {
            folder: PathBuf::from("app"),
            library: library.map(PathBuf::from),
            targets: targets.iter().map(PathBuf::from).collect(),
        }
    }

    // Each file by its crate's module folder and its own module path.
    fn read(package: &Package, file: &str) -> (String, String) {
        let layout = CrateLayout::of(package, Path::new(file));
        (
            layout.dir.to_string_lossy().into_owned(),
            layout.own.join("::"),
        )
    }

    fn shown(files: Vec<PathBuf>) -> Vec<String> {
        files
            .iter()
            .map(|file| file.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn a_file_s_crate_and_module_path_follow_cargo_s_layout() {
        for (file, dir, own) in [
            ("app/src/lib.rs", "app/src", ""),
            ("app/src/core/task.rs", "app/src", "core::task"),
            ("app/src/core/mod.rs", "app/src", "core"),
            ("app/src/bin/tool.rs", "app/src/bin", ""),
            ("app/src/bin/tool/main.rs", "app/src/bin/tool", ""),
            ("app/src/bin/tool/args.rs", "app/src/bin/tool", "args"),
            ("app/tests/runs.rs", "app/tests", ""),
            ("app/tests/common/mod.rs", "app/tests", "common"),
            ("app/build.rs", "app", ""),
        ] {
            assert_eq!(
                read(&package(None, &[]), file),
                (dir.to_string(), own.to_string()),
                "{file}"
            );
        }
        let library = CrateLayout::library(&package(None, &[]));
        assert_eq!(shown(library.files(&[])), ["app/src/lib.rs"]);
        assert_eq!(
            shown(library.files(&["core".to_string(), "task".to_string()])),
            ["app/src/core/task.rs", "app/src/core/task/mod.rs"]
        );
    }
    #[test]
    fn a_target_its_manifest_names_is_a_crate_of_the_folder_it_sits_in() {
        let named = package(Some("app/lib/root.rs"), &["app/crates/core/main.rs"]);
        for (file, dir, own) in [
            ("app/crates/core/main.rs", "app/crates/core", ""),
            (
                "app/crates/core/flags/parse.rs",
                "app/crates/core",
                "flags::parse",
            ),
            ("app/lib/root.rs", "app/lib", ""),
            ("app/lib/shapes.rs", "app/lib", "shapes"),
            ("app/src/bin/tool.rs", "app/src/bin", ""),
        ] {
            assert_eq!(
                read(&named, file),
                (dir.to_string(), own.to_string()),
                "{file}"
            );
        }
        assert_eq!(
            shown(CrateLayout::library(&named).files(&["shapes".to_string()])),
            ["app/lib/shapes.rs", "app/lib/shapes/mod.rs"]
        );
    }
}
