use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;

use crate::logic::packs::rust::layout::CrateLayout;
use crate::logic::packs::rust::layout::Package;
use crate::logic::packs::rust::reading::Import;

// The files that can define what a path's module names, read from its first
// segment as the compiler reads it: a name the file imports stands for the
// path it imports, `crate` is the file's own crate, a crate of the
// repository is that crate's library, `self` and `super` are the file's
// module and the ones above it, and any other name is a module under the
// file's own.
pub fn module_files(
    file: &Path,
    module: &str,
    package: &Package,
    imports: &[Import],
    crates: Option<&HashMap<&str, &Package>>,
) -> Vec<PathBuf> {
    let segments = expanded(module, imports);
    let Some((first, rest)) = segments.split_first() else {
        return Vec::new();
    };
    let layout = CrateLayout::of(package, file);
    let below = |kept: usize, tail: &[String]| -> Vec<String> {
        layout.own[..kept].iter().chain(tail).cloned().collect()
    };
    let path = match first.as_str() {
        "crate" => rest.to_vec(),
        "self" => below(layout.own.len(), rest),
        "super" => {
            let ups = segments
                .iter()
                .take_while(|segment| *segment == "super")
                .count();
            match layout.own.len().checked_sub(ups) {
                Some(kept) => below(kept, &segments[ups..]),
                None => return Vec::new(),
            }
        }
        name => match crates.and_then(|named| named.get(name.replace('_', "-").as_str())) {
            Some(package) => return CrateLayout::library(package).files(rest),
            None => below(layout.own.len(), &segments),
        },
    };
    layout.files(&path)
}

// A module's segments with the first read through the file's imports.
fn expanded(module: &str, imports: &[Import]) -> Vec<String> {
    let mut segments: Vec<String> = module.split("::").map(str::to_string).collect();
    if let Some(import) = imports
        .iter()
        .find(|import| import.name == segments[0] && binds(import))
    {
        let path = import.path.split("::").map(str::to_string);
        segments = path.chain(segments.drain(1..)).collect();
    }
    segments
}

// Whether a name a use declaration binds stands for the path it binds: not
// when that path starts with the name itself, as `use log::log;` does, where
// the first segment is the crate and never the binding.
pub fn binds(import: &Import) -> bool {
    import.path.split("::").next() != Some(import.name.as_str())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::Path;
    use std::path::PathBuf;

    use super::module_files;
    use crate::logic::packs::rust::layout::Package;
    use crate::logic::packs::rust::reading::Import;

    fn shown(files: Vec<PathBuf>) -> Vec<String> {
        files
            .iter()
            .map(|file| file.to_string_lossy().into_owned())
            .collect()
    }

    fn package(folder: &str) -> Package {
        Package {
            folder: PathBuf::from(folder),
            library: None,
            targets: Vec::new(),
        }
    }

    #[test]
    fn a_path_is_read_from_its_first_segment_as_the_compiler_reads_it() {
        let (app, runner) = (package("app"), package("runner"));
        let crates = HashMap::from([("runner", &runner)]);
        let imports = [Import {
            name: "trees".to_string(),
            path: "crate::core::trees".to_string(),
        }];
        let files = |module: &str| {
            shown(module_files(
                Path::new("app/src/tasks/tools.rs"),
                module,
                &app,
                &imports,
                Some(&crates),
            ))
        };
        assert_eq!(
            files("crate::core::task"),
            ["app/src/core/task.rs", "app/src/core/task/mod.rs"]
        );
        assert_eq!(
            files("runner::declaration::task"),
            [
                "runner/src/declaration/task.rs",
                "runner/src/declaration/task/mod.rs"
            ]
        );
        assert_eq!(
            files("trees"),
            ["app/src/core/trees.rs", "app/src/core/trees/mod.rs"],
            "an imported name stands for the path it was imported from"
        );
        assert_eq!(
            files("self::args"),
            [
                "app/src/tasks/tools/args.rs",
                "app/src/tasks/tools/args/mod.rs"
            ]
        );
        assert_eq!(
            files("super::run"),
            ["app/src/tasks/run.rs", "app/src/tasks/run/mod.rs"],
            "super is the module above the file's own"
        );
        assert_eq!(
            files("super::super::gate"),
            ["app/src/gate.rs", "app/src/gate/mod.rs"]
        );
        assert_eq!(
            files("args"),
            [
                "app/src/tasks/tools/args.rs",
                "app/src/tasks/tools/args/mod.rs"
            ],
            "any other name is a module under the file's own"
        );
        assert_eq!(
            files("super"),
            ["app/src/tasks.rs", "app/src/tasks/mod.rs"],
            "super alone is that module itself"
        );
    }
}
