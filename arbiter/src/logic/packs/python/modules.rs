use std::collections::HashMap;
use std::fs;
use std::iter;
use std::path::Path;
use std::path::PathBuf;

use crate::logic::core::repository::Repo;
use crate::logic::packs::python::language::MANIFEST;

// Every module a manifest names as an entry point is a root.
pub fn roots(root: &Path, repo: &Repo) -> Vec<PathBuf> {
    let modules = Modules::of(&repo.files);
    let mut found = Vec::new();
    for manifest in &repo.manifests {
        if manifest.file_name().is_none_or(|name| name != MANIFEST) {
            continue;
        }
        let Ok(source) = fs::read_to_string(root.join(manifest)) else {
            continue;
        };
        for module in manifest_entries(&source) {
            found.extend(modules.file(&module).cloned());
        }
    }
    found
}

// A name read off a module, as a dotted path; a module of dots alone already
// ends where the name starts.
pub fn dotted(module: &str, name: &str) -> String {
    if module.ends_with('.') {
        format!("{module}{name}")
    } else {
        format!("{module}.{name}")
    }
}

// A dotted path as the module it starts with and the name it ends with.
pub fn parted(path: &str) -> Option<(&str, &str)> {
    let (module, name) = path.rsplit_once('.')?;
    let above = &path[..module.len() + 1];
    let module = if module.is_empty() || module.ends_with('.') {
        above
    } else {
        module
    };
    Some((module, name))
}

// Where a relative module sits: one dot is the importing file's own package,
// and each dot more the one above. None for a module named from the top.
pub fn beside(module: &str, importer: &Path) -> Option<PathBuf> {
    let named = module.trim_start_matches('.');
    let above = (module.len() - named.len()).checked_sub(1)?;
    let mut place = importer.ancestors().nth(above + 1)?.to_path_buf();
    place.extend(named.split('.').filter(|segment| !segment.is_empty()));
    Some(place)
}

pub fn is_module_file(module: &str, file: &Path) -> bool {
    let path = module.replace('.', "/");
    let endings = [format!("{path}.py"), format!("{path}/__init__.py")];
    let shown = file.to_string_lossy();
    endings
        .iter()
        .any(|ending| shown == *ending || shown.ends_with(&format!("/{ending}")))
}

// An entry point is called by name from outside the repository, so its module is a root.
fn manifest_entries(source: &str) -> Vec<String> {
    let Ok(parsed) = source.parse::<toml::Value>() else {
        return Vec::new();
    };
    let Some(project) = parsed.get("project") else {
        return Vec::new();
    };
    let mut tables: Vec<&toml::Value> = Vec::new();
    for name in ["scripts", "gui-scripts"] {
        tables.extend(project.get(name));
    }
    if let Some(groups) = project.get("entry-points").and_then(toml::Value::as_table) {
        tables.extend(groups.values());
    }
    let mut modules = Vec::new();
    for table in tables {
        let Some(table) = table.as_table() else {
            continue;
        };
        for value in table.values() {
            if let Some(reference) = value.as_str() {
                let module = reference.split(':').next().unwrap_or(reference).trim();
                modules.push(module.to_string());
            }
        }
    }
    modules
}

// Each module the files answer for, under every folder a name could start
// from, with the first file answering for it: a law asks once for each
// import, and a search of every file for each would grow with both.
pub struct Modules<'files>(HashMap<String, &'files PathBuf>);

impl<'files> Modules<'files> {
    pub fn of(files: &'files [PathBuf]) -> Self {
        let mut found: HashMap<String, &PathBuf> = HashMap::new();
        for file in files {
            let shown = file.to_string_lossy();
            let answered = [
                shown.strip_suffix(".py"),
                shown.strip_suffix("/__init__.py"),
            ];
            for whole in answered.into_iter().flatten() {
                let starts = whole.match_indices('/').map(|(at, _)| at + 1);
                for start in iter::once(0).chain(starts) {
                    found.entry(whole[start..].to_string()).or_insert(file);
                }
            }
        }
        Modules(found)
    }

    // The file answering for the module, as `is_module_file` tells it.
    pub fn file(&self, module: &str) -> Option<&'files PathBuf> {
        self.0.get(&module.replace('.', "/")).copied()
    }

    // The file of the repository an import lands in: its module's own, or
    // the module a name taken from a package without an init file stands
    // for.
    pub fn landing(&self, module: &str, name: Option<&str>) -> Option<&'files PathBuf> {
        self.file(module)
            .or_else(|| self.file(&dotted(module, name?)))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::path::PathBuf;

    use super::beside;
    use super::dotted;
    use super::is_module_file;
    use super::parted;
    use super::Modules;

    #[test]
    fn a_module_path_reaches_its_file_or_its_package() {
        assert!(is_module_file(
            "used.calc",
            Path::new("libs/used_py/src/used/calc.py")
        ));
        assert!(is_module_file("used", Path::new("src/used/__init__.py")));
    }

    #[test]
    fn a_longer_name_sharing_a_suffix_is_another_module() {
        assert!(!is_module_file(
            "used.calc",
            Path::new("src/used/recalc.py")
        ));
        assert!(!is_module_file("calc", Path::new("src/used/calc.pyi")));
    }

    #[test]
    fn a_module_is_found_in_the_first_file_answering_for_it_as_a_search_of_every_file_finds_it() {
        let files: Vec<PathBuf> = [
            "__init__.py",
            "libs/used_py/src/used/__init__.py",
            "libs/used_py/src/used/calc.py",
            "libs/used_py/src/used/recalc.py",
            "libs/used_py/src/used/calc.pyi",
            "other/used/calc.py",
            "other/used.py",
            "top.py",
            "with.dot/inner.py",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        let modules = Modules::of(&files);
        for module in [
            "used",
            "used.calc",
            "calc",
            "recalc",
            "src.used.calc",
            "libs.used_py.src.used.calc",
            "other.used",
            "top",
            "top.name",
            "__init__",
            "used.__init__",
            "with.dot.inner",
            "inner",
            "",
            ".used",
            "os.path",
        ] {
            assert_eq!(
                modules.file(module),
                files.iter().find(|file| is_module_file(module, file)),
                "{module}"
            );
        }
        assert_eq!(
            modules.file("used.calc"),
            Some(&PathBuf::from("libs/used_py/src/used/calc.py"))
        );
    }

    #[test]
    fn a_relative_module_sits_as_far_above_its_importer_as_it_has_dots() {
        let place = |module: &str| beside(module, Path::new("src/demo/sub/user.py"));
        assert_eq!(place("."), Some("src/demo/sub".into()));
        assert_eq!(place(".deps"), Some("src/demo/sub/deps".into()));
        assert_eq!(place("..held.deps"), Some("src/demo/held/deps".into()));
        assert_eq!(place("demo.deps"), None);
        assert_eq!(place("......far"), None);
    }

    #[test]
    fn a_path_parts_where_it_was_joined() {
        for (module, name) in [
            ("demo.deps", "one"),
            (".", "deps"),
            ("..held", "one"),
            ("..", "a"),
        ] {
            assert_eq!(parted(&dotted(module, name)), Some((module, name)));
        }
        assert_eq!(parted("alone"), None);
    }
}
