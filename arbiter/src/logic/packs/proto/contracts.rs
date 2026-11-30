use std::fs;
use std::path::Path;
use std::path::PathBuf;

use crate::logic::core::digest::Digest;
use crate::logic::core::drift::named;
use crate::logic::core::drift::DriftCheck;
use crate::logic::core::reference::Reference;
use crate::logic::core::repository::is_test;
use crate::logic::core::repository::Repo;
use crate::logic::packs::proto::buf::buf;
use crate::logic::packs::proto::files::files_under;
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
        let shown = folder.strip_prefix(root).unwrap_or(folder);
        notes.push(format!(
            "{} has no contracts reference; arbiter ledger sign records today's",
            shown.to_string_lossy()
        ));
        return None;
    }
    let cone = cone(folder, &image);
    Some(DriftCheck {
        check: CHECK,
        subprocess: buf(&["breaking", "--against", &image.to_string_lossy()]).subprocess(
            named(CHECK, root, folder),
            folder,
            Some(&cone),
        ),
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
        let what = format!("contracts of {}", unit.to_string_lossy());
        references.push(Reference {
            file: image.strip_prefix(root).unwrap_or(&image).to_path_buf(),
            subprocess: buf(&["build", "-o", &image.to_string_lossy()]).subprocess(
                what.clone(),
                &folder,
                None,
            ),
            what,
        });
    }
    references
}

// One digest over everything buf reads of a unit's contracts, and one file
// read beside them: the module config, the lock, every contract under the
// folder, then the file beside, each by its path and its content, the
// contracts in the order of their paths. A file not there counts by its path
// alone.
pub fn cone(folder: &Path, beside: &Path) -> String {
    let mut contracts: Vec<PathBuf> = files_under(folder, folder)
        .into_iter()
        .filter(|file| handles(&file.to_string_lossy()))
        .collect();
    contracts.sort();
    let mut digest = Digest::new();
    for file in [MANIFEST, LOCK]
        .map(PathBuf::from)
        .into_iter()
        .chain(contracts)
    {
        eaten(&mut digest, &file, &folder.join(&file));
    }
    eaten(&mut digest, beside, beside);
    digest.hex()
}

// One file fed to the digest: the path it goes by, then its content, each
// closed so no two files read as one.
fn eaten(digest: &mut Digest, named: &Path, file: &Path) {
    digest.eat(named.to_string_lossy().as_bytes());
    digest.eat(&[0]);
    if let Ok(content) = fs::read(file) {
        digest.eat(&content);
    }
    digest.eat(&[0]);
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
    use super::cone;
    use super::references;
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

        let held = check(&root, &root.join("signed"), &mut notes).expect("the unit is held");

        let image = root.join(".arbiter/contracts/signed.binpb");
        assert_eq!(held.check, "inter-language-break");
        assert_eq!(held.subprocess.name, "inter-language-break in signed");
        assert_eq!(held.subprocess.program, "npx");
        assert_eq!(
            held.subprocess.arguments[2..],
            ["breaking", "--against", &image.to_string_lossy()]
        );
        assert_eq!(held.subprocess.folder, root.join("signed"));
        assert_eq!(
            held.subprocess.cone,
            Some(cone(&root.join("signed"), &image))
        );
        assert!(held.reading.is_none(), "how buf exits tells the break");
        assert!(
            held.repair.is_none(),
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
    fn the_cone_moves_with_a_contract_the_lock_or_the_file_beside_and_with_nothing_else() {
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
        let first = cone(&root, &beside);
        assert_eq!(
            cone(&root, &beside),
            first,
            "the same files digest the same"
        );

        fs::write(root.join("gen/shop_pb.ts"), "edited").expect("a file is written");
        assert_eq!(cone(&root, &beside), first, "generated code is not read");

        fs::write(
            root.join("shop.proto"),
            "syntax = \"proto3\";\nmessage A {}\n",
        )
        .expect("a file is written");
        let contract = cone(&root, &beside);
        assert_ne!(contract, first);

        fs::write(root.join("buf.lock"), "deps: []\n").expect("a file is written");
        let lock = cone(&root, &beside);
        assert_ne!(lock, contract);

        fs::write(&beside, "signed again").expect("a file is written");
        assert_ne!(cone(&root, &beside), lock);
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
            units: Vec::new(),
            roots: Default::default(),
            files: Vec::new(),
            manifests: vec![
                PathBuf::from("api/buf.yaml"),
                PathBuf::from("api/Cargo.toml"),
                PathBuf::from("tests/fixture/buf.yaml"),
            ],
            lockfiles: Vec::new(),
            published: Default::default(),
            foreign: Vec::new(),
        };

        let recorded = references(&root, &repo);

        assert_eq!(
            recorded.len(),
            1,
            "a fixture's contracts are never recorded"
        );
        let image = root.join(".arbiter/contracts/api.binpb");
        assert_eq!(recorded[0].what, "contracts of api");
        assert_eq!(recorded[0].file, Path::new(".arbiter/contracts/api.binpb"));
        assert_eq!(recorded[0].subprocess.folder, root.join("api"));
        assert_eq!(
            recorded[0].subprocess.arguments[2..],
            ["build", "-o", &image.to_string_lossy()]
        );
        let _ = fs::remove_dir_all(&root);
    }
}
