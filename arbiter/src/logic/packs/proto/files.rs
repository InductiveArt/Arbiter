use std::fs;
use std::path::Path;
use std::path::PathBuf;

// Folders never read for contracts or generated code: an ecosystem's build
// output, and what it installed.
const BUILT: [&str; 4] = ["node_modules", "dist", "target", "__pycache__"];

// Whether a folder of this name is never read: one named by a leading dot,
// or holding only what an ecosystem built or installed.
fn unread(name: &str) -> bool {
    name.starts_with('.') || BUILT.contains(&name)
}

// Whether a file by this path sits under a folder never read.
pub fn under_unread(file: &Path) -> bool {
    file.parent().is_some_and(|folders| {
        folders
            .components()
            .any(|folder| unread(&folder.as_os_str().to_string_lossy()))
    })
}

// Every file under the folder, by its path from the base, except under a
// folder never read.
pub fn files_under(base: &Path, folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = fs::read_dir(folder) else {
        return found;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            if !unread(&entry.file_name().to_string_lossy()) {
                found.extend(files_under(base, &path));
            }
        } else if kind.is_file() {
            found.push(path.strip_prefix(base).unwrap_or(&path).to_path_buf());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::fs;
    use std::path::Path;
    use std::path::PathBuf;

    use super::files_under;
    use super::under_unread;

    #[test]
    fn a_file_is_listed_by_its_path_from_the_base_unless_a_folder_above_it_is_never_read() {
        let base = env::temp_dir().join(format!("arbiter-proto-files-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        for file in [
            "shop.proto",
            "v1/order.proto",
            ".git/config",
            "node_modules/pkg/index.proto",
            "v1/dist/built.proto",
            "v1/.hidden",
        ] {
            let path = base.join(file);
            fs::create_dir_all(path.parent().expect("a file sits in a folder"))
                .expect("a folder is made");
            fs::write(path, "x").expect("a file is written");
        }
        let mut listed = files_under(&base, &base);
        listed.sort();
        assert_eq!(
            listed,
            ["shop.proto", "v1/.hidden", "v1/order.proto"].map(PathBuf::from),
            "a file named by a leading dot is read; a folder so named is not"
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_path_is_under_a_folder_never_read_only_by_the_folders_above_the_file() {
        assert!(under_unread(Path::new("gen/node_modules/pkg/a_pb.ts")));
        assert!(under_unread(Path::new(".cache/a_pb.ts")));
        assert!(!under_unread(Path::new("gen/a_pb.ts")));
        assert!(!under_unread(Path::new("gen/.hidden_pb.ts")));
        assert!(!under_unread(Path::new("target")));
    }
}
