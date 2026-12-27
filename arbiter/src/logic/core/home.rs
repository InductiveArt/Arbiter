use std::env;
use std::path::Path;
use std::path::PathBuf;

use crate::domain::place::Place;
use crate::logic::core::digest::Digest;

// Arbiter's own home on this machine, apart from the user's: the toolchains it
// provides, their caches, and the environments it prepares. `ARBITER_HOME`
// moves it.
pub fn home() -> PathBuf {
    if let Some(moved) = env::var_os("ARBITER_HOME") {
        return PathBuf::from(moved);
    }
    env::var_os("HOME")
        .map_or_else(env::temp_dir, PathBuf::from)
        .join(".arbiter")
}

// What one language's environment, prepared from the lock in the folder, is
// known by in the home: the folder it lives in when arbiter holds it, and the
// stamp telling what it was last prepared from. The folder is known by its
// steps, so one name stands for it however its path is written.
pub fn environment(home: &Path, language: &str, folder: &Path) -> PathBuf {
    let mut key = Digest::new();
    key.eat(language.as_bytes());
    key.eat(b"\0");
    key.eat(folder.components().as_path().to_string_lossy().as_bytes());
    home.join("environments").join(key.hex())
}

// Where the repository in the root stands on this machine, with the folder
// the home keeps for each environment named: its language, and the folder
// holding its lock, told from the repository.
pub fn place<'named>(
    home: &Path,
    root: &Path,
    environments: impl IntoIterator<Item = (&'named str, &'named Path)>,
) -> Place {
    Place {
        repository: root.to_path_buf(),
        home: home.to_path_buf(),
        environments: environments
            .into_iter()
            .map(|(language, folder)| {
                let kept = environment(home, language, &root.join(folder));
                (Place::environment(language, folder), kept)
            })
            .collect(),
    }
}

// The nearest folder from the one given up to the root that holds one of the
// locks, the first named winning within a folder: the lock a unit's
// environment is prepared from, its own or its workspace's.
pub fn locked_by(root: &Path, folder: &Path, locks: &[String]) -> Option<(PathBuf, String)> {
    folder
        .ancestors()
        .take_while(|above| above.starts_with(root))
        .find_map(|above| {
            locks
                .iter()
                .find(|lock| above.join(lock).is_file())
                .map(|lock| (above.to_path_buf(), lock.clone()))
        })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::environment;
    use super::locked_by;

    #[test]
    fn a_unit_is_prepared_from_its_own_lock_or_else_its_workspace_s_and_never_one_outside_the_root()
    {
        let made = std::env::temp_dir().join(format!("arbiter-locks-{}", std::process::id()));
        let _ = fs::remove_dir_all(&made);
        let root = made.join("repo");
        fs::create_dir_all(root.join("system/dataset")).expect("the folder is writable");
        fs::create_dir_all(root.join("web")).expect("the folder is writable");
        fs::write(made.join("uv.lock"), "").expect("the folder is writable");
        fs::write(root.join("system/uv.lock"), "").expect("the folder is writable");
        fs::write(root.join("web/pnpm-lock.yaml"), "").expect("the folder is writable");
        fs::write(root.join("web/package-lock.json"), "").expect("the folder is writable");
        let locks = |named: &[&str]| {
            named
                .iter()
                .map(|lock| lock.to_string())
                .collect::<Vec<_>>()
        };

        let python = locks(&["uv.lock"]);
        let node = locks(&["package-lock.json", "pnpm-lock.yaml"]);
        assert_eq!(
            locked_by(&root, &root.join("system/dataset"), &python),
            Some((root.join("system"), "uv.lock".to_string()))
        );
        assert_eq!(locked_by(&root, &root.join("web"), &python), None);
        assert_eq!(
            locked_by(&root, &root.join("web"), &node),
            Some((root.join("web"), "package-lock.json".to_string()))
        );
        let _ = fs::remove_dir_all(&made);
    }

    #[test]
    fn each_language_and_lock_folder_has_an_environment_of_its_own() {
        let home = Path::new("/home");
        let one = environment(home, "python", Path::new("/repo/system"));
        assert_eq!(one, environment(home, "python", Path::new("/repo/system")));
        assert_eq!(
            one,
            environment(home, "python", &Path::new("/repo/system").join("")),
            "a folder is one however its path is written"
        );
        assert_ne!(one, environment(home, "python", Path::new("/repo/web")));
        assert_ne!(
            one,
            environment(home, "typescript", Path::new("/repo/system"))
        );
        assert!(one.starts_with("/home/environments"));
    }
}
