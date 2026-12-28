use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

use crate::domain::place::REPOSITORY;
use crate::domain::unit::shown;
use crate::logic::core::cone::cone_of;
use crate::logic::core::digest::Digest;
use crate::logic::core::drift::named;
use crate::logic::core::drift::DriftCheck;
use crate::logic::core::files::files_under;
use crate::logic::core::reference::Reference;
use crate::logic::core::repository::is_test;
use crate::logic::core::repository::Repo;
use crate::logic::packs::proto::buf::buf;
use crate::logic::packs::proto::language::handles;
use crate::logic::packs::proto::language::MANIFEST;

const CHECK: &str = "inter-language-break";

// The lock of what the contracts import from outside the unit.
const LOCK: &str = "buf.lock";

// The check holding a unit's contracts to the image the user signed: buf
// telling each break against that image, so a break between languages ships
// only with a new signature. Its cone is the contracts and the image, so the
// same contracts are held to the same image once. A unit with no image yet
// is told how to record one.
pub fn check(root: &Path, folder: &Path, notes: &mut Vec<String>) -> Option<DriftCheck> {
    if !folder.join(MANIFEST).is_file() {
        return None;
    }
    let image = image_path(root, folder);
    if !image.is_file() {
        notes.push(format!(
            "{} has no contracts reference; arbiter ledger sign records today's",
            shown(folder.strip_prefix(root).unwrap_or(folder))
        ));
        return None;
    }
    let cone = cone_of(held(root, &[folder], &image), &[]);
    let unit = folder.strip_prefix(root).unwrap_or(folder);
    Some(DriftCheck {
        check: CHECK,
        subprocess: buf(&["breaking", "--against", &placed(root, &image)]).subprocess(
            named(CHECK, root, folder),
            unit,
            Some(&cone.digest),
        ),
        cone,
        reading: None,
        repair: None,
    })
}

// Each unit's contracts as the image later runs are held to, written by buf
// when the user signs. A unit on a test path is a fixture: data for some
// test, not contracts to record.
pub fn references(root: &Path, repo: &Repo) -> Vec<Reference> {
    let mut references = Vec::new();
    for manifest in &repo.manifests {
        if manifest.file_name().is_none_or(|name| name != MANIFEST) {
            continue;
        }
        let unit = manifest.parent().unwrap_or(Path::new(""));
        if is_test(unit) {
            continue;
        }
        let folder = root.join(unit);
        let image = image_path(root, &folder);
        let what = format!("contracts of {}", shown(unit));
        references.push(Reference {
            file: image.strip_prefix(root).unwrap_or(&image).to_path_buf(),
            subprocess: buf(&["build", "-o", &placed(root, &image)]).subprocess(
                what.clone(),
                unit,
                None,
            ),
            what,
        });
    }
    references
}

// A file of the listed folder as a word handed to a program names it: from
// the word standing for the repository, so the word reads the same wherever
// the repository stands.
fn placed(root: &Path, file: &Path) -> String {
    let named = Path::new(REPOSITORY).join(file.strip_prefix(root).unwrap_or(file));
    named.to_string_lossy().into_owned()
}

// Every file buf reads of the contracts under each folder, and one file read
// beside them: for every folder its module config, its lock and every
// contract under it, then the file beside, each by its path from the listed
// folder and the digest of its content. A file not there is held by its path
// alone.
pub fn held(root: &Path, folders: &[&Path], beside: &Path) -> BTreeMap<PathBuf, String> {
    let read = folders.iter().flat_map(|folder| {
        let contracts = files_under(folder, folder)
            .into_iter()
            .filter(|file| handles(&file.to_string_lossy()));
        [MANIFEST, LOCK]
            .map(PathBuf::from)
            .into_iter()
            .chain(contracts)
            .map(move |file| folder.join(file))
    });
    read.chain([beside.to_path_buf()])
        .map(|file| {
            let content = fs::read(&file).map(|content| Digest::of(&content));
            (
                file.strip_prefix(root).unwrap_or(&file).to_path_buf(),
                content.unwrap_or_default(),
            )
        })
        .collect()
}

// Where the signed contracts of the unit live, named by the unit's own path.
fn image_path(root: &Path, folder: &Path) -> PathBuf {
    let unit = folder.strip_prefix(root).unwrap_or(folder);
    let flat = if unit.as_os_str().is_empty() {
        "root".to_string()
    } else {
        unit.to_string_lossy().replace(['/', '\\'], "-")
    };
    root.join(".arbiter")
        .join("contracts")
        .join(format!("{flat}.binpb"))
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::fs;
    use std::path::Path;
    use std::path::PathBuf;

    use super::check;
    use super::held;
    use super::references;
    use crate::logic::core::cone::cone_of;
    use crate::logic::core::repository::Repo;

    fn repository(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let root = env::temp_dir().join(format!("arbiter-contracts-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (file, content) in files {
            let path = root.join(file);
            fs::create_dir_all(path.parent().expect("a file sits in a folder"))
                .expect("a folder is made");
            fs::write(path, content).expect("a file is written");
        }
        root.canonicalize().expect("the repository resolves")
    }

    #[test]
    fn a_unit_with_a_signed_image_is_held_to_it_by_buf_and_one_without_is_told_how_to_sign() {
        let root = repository(
            "check",
            &[
                ("signed/buf.yaml", "version: v2\n"),
                ("signed/shop.proto", "syntax = \"proto3\";\n"),
                (".arbiter/contracts/signed.binpb", "image"),
                ("unsigned/buf.yaml", "version: v2\n"),
                ("plain/readme.md", "no contracts here\n"),
            ],
        );
        let mut notes = Vec::new();

        let checked = check(&root, &root.join("signed"), &mut notes).expect("the unit is held");

        let image = root.join(".arbiter/contracts/signed.binpb");
        assert_eq!(checked.check, "inter-language-break");
        assert_eq!(checked.subprocess.name, "inter-language-break in signed");
        assert_eq!(checked.subprocess.program, "npx");
        assert_eq!(
            checked.subprocess.arguments[2..],
            [
                "breaking",
                "--against",
                "{repository}/.arbiter/contracts/signed.binpb"
            ],
            "the image is named from the repository, wherever it stands"
        );
        assert_eq!(checked.subprocess.folder, Path::new("signed"));
        assert_eq!(
            checked.cone,
            cone_of(held(&root, &[&root.join("signed")], &image), &[]),
            "its cone is the contracts and the image, and no unit's files"
        );
        assert_eq!(
            checked.cone.holds.keys().collect::<Vec<_>>(),
            [
                Path::new(".arbiter/contracts/signed.binpb"),
                Path::new("signed/buf.lock"),
                Path::new("signed/buf.yaml"),
                Path::new("signed/shop.proto"),
            ],
            "each file is told by its path from the listed folder"
        );
        assert_eq!(checked.subprocess.cone, Some(checked.cone.digest.clone()));
        assert!(checked.reading.is_none(), "how buf exits tells the break");
        assert!(
            checked.repair.is_none(),
            "only the user's signature repairs it"
        );
        assert!(notes.is_empty());

        assert!(check(&root, &root.join("unsigned"), &mut notes).is_none());
        assert!(check(&root, &root.join("plain"), &mut notes).is_none());
        assert_eq!(
            notes,
            ["unsigned has no contracts reference; arbiter ledger sign records today's"],
            "a folder with no contracts is told nothing"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn what_is_held_moves_with_a_contract_the_lock_or_the_file_beside_and_with_nothing_else() {
        let root = repository(
            "cone",
            &[
                ("buf.yaml", "version: v2\n"),
                ("shop.proto", "syntax = \"proto3\";\n"),
                ("gen/shop_pb.ts", "generated"),
                ("image.binpb", "image"),
            ],
        );
        let beside = root.join("image.binpb");
        let first = held(&root, &[&root], &beside);
        assert_eq!(
            held(&root, &[&root], &beside),
            first,
            "the same files are held the same"
        );

        fs::write(root.join("gen/shop_pb.ts"), "edited").expect("a file is written");
        assert_eq!(
            held(&root, &[&root], &beside),
            first,
            "generated code is not read"
        );

        fs::write(
            root.join("shop.proto"),
            "syntax = \"proto3\";\nmessage A {}\n",
        )
        .expect("a file is written");
        let contract = held(&root, &[&root], &beside);
        assert_ne!(contract, first);

        fs::write(root.join("buf.lock"), "deps: []\n").expect("a file is written");
        let lock = held(&root, &[&root], &beside);
        assert_ne!(lock, contract);

        fs::write(&beside, "signed again").expect("a file is written");
        assert_ne!(held(&root, &[&root], &beside), lock);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn each_unit_of_contracts_is_recorded_as_its_image_by_buf_and_a_fixture_never() {
        let root = repository(
            "references",
            &[
                ("api/buf.yaml", "version: v2\n"),
                ("api/shop.proto", "syntax = \"proto3\";\n"),
                ("tests/fixture/buf.yaml", "version: v2\n"),
            ],
        );
        let repo = Repo {
            manifests: vec![
                PathBuf::from("api/buf.yaml"),
                PathBuf::from("api/Cargo.toml"),
                PathBuf::from("tests/fixture/buf.yaml"),
            ],
            ..Repo::default()
        };

        let recorded = references(&root, &repo);

        assert_eq!(
            recorded.len(),
            1,
            "a fixture's contracts are never recorded"
        );
        assert_eq!(recorded[0].what, "contracts of api");
        assert_eq!(recorded[0].file, Path::new(".arbiter/contracts/api.binpb"));
        assert_eq!(recorded[0].subprocess.folder, Path::new("api"));
        assert_eq!(
            recorded[0].subprocess.arguments[2..],
            ["build", "-o", "{repository}/.arbiter/contracts/api.binpb"]
        );
        let _ = fs::remove_dir_all(&root);
    }
}
