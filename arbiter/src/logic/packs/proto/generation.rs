use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

use crate::domain::file::File;
use crate::domain::subprocess::STAGED;
use crate::domain::unit_check::CheckReading;
use crate::logic::core::digest::Digest;
use crate::logic::core::drift::named;
use crate::logic::core::drift::Drift;
use crate::logic::core::drift::DriftCheck;
use crate::logic::core::language::marked_generated;
use crate::logic::packs::proto::buf::buf;
use crate::logic::packs::proto::contracts::cone;
use crate::logic::packs::proto::files::files_under;
use crate::logic::packs::proto::files::under_unread;
use crate::logic::packs::proto::language::MANIFEST;

const CHECK: &str = "stale-generated";

// The config saying which generators run and where their output lands.
pub const GENERATION: &str = "buf.gen.yaml";

// What protobuf code generators name their output, in every language a pack reads.
const GENERATED: [&str; 5] = ["_pb2.py", "_pb2.pyi", "_pb2_grpc.py", "_pb.ts", ".pb.ts"];

// The check holding the committed generated code of a unit with a generation
// config to what its contracts generate now: buf generating into a staging
// folder, read as generated code, and buf generating in place as its repair.
// Its cone is what the generation reads: the contracts of the workspace
// around the unit, any of which a generated one may import, and the
// generation config. A plugin run here is read too, from the files of the
// machine, so the unit's own cone joins it then; plugins all run on a
// registry's servers leave the same contracts never generated twice,
// whatever else the unit holds.
pub fn check(root: &Path, folder: &Path, own_cone: &str) -> Option<DriftCheck> {
    let generation = folder.join(GENERATION);
    let config = fs::read_to_string(&generation).ok()?;
    let name = named(CHECK, root, folder);
    let read = cone(&workspace(root, folder), &generation);
    let cone = if remote_only(&config) {
        read
    } else {
        let mut digest = Digest::new();
        digest.eat(read.as_bytes());
        digest.eat(own_cone.as_bytes());
        digest.hex()
    };
    Some(DriftCheck {
        check: CHECK,
        subprocess: buf(&["generate", "--output", STAGED]).subprocess(
            name.clone(),
            folder,
            Some(&cone),
        ),
        reading: Some(CheckReading::GeneratedCode),
        repair: Some(buf(&["generate"]).subprocess(name, folder, None)),
    })
}

// A plugin a generation config names: the line naming it, counted from
// one, what names it, and whether it runs on a registry's servers.
pub struct Plugin {
    pub line: usize,
    pub named: String,
    pub remote: bool,
}

// Every plugin the config names, in the order written. One under `remote:`,
// or a `plugin:` or `name:` of version 1 naming one by its host, runs on a
// registry's servers; one under `local:`, `protoc_builtin:` or `path:`, or
// named bare, runs here.
pub fn plugins(config: &str) -> Vec<Plugin> {
    let mut plugins = Vec::new();
    for (at, line) in config.lines().enumerate() {
        let entry = line.trim_start();
        let entry = entry.strip_prefix("- ").unwrap_or(entry);
        let Some((key, value)) = entry.split_once(':') else {
            continue;
        };
        let named = value.trim().trim_matches(['"', '\'']).to_string();
        let remote = match key.trim() {
            "remote" => true,
            "plugin" | "name" => named.contains('/'),
            "local" | "protoc_builtin" | "path" => false,
            _ => continue,
        };
        plugins.push(Plugin {
            line: at + 1,
            named,
            remote,
        });
    }
    plugins
}

// Whether every plugin the config names runs on a registry's servers; a
// config naming no plugin is not held to be remote.
fn remote_only(config: &str) -> bool {
    let plugins = plugins(config);
    !plugins.is_empty() && plugins.iter().all(|plugin| plugin.remote)
}

// The folder buf takes as the workspace of a generation started in the
// unit: the nearest one at or above it, within the listed folder, holding a
// buf.yaml, or the unit itself when none does.
fn workspace(root: &Path, folder: &Path) -> PathBuf {
    folder
        .ancestors()
        .take_while(|above| above.starts_with(root))
        .find(|above| above.join(MANIFEST).is_file())
        .unwrap_or(folder)
        .to_path_buf()
}

// How the unit's own generated code differs from what its contracts
// generate now, as staged: every staged file the unit lacks or holds with
// another content, and every file of the unit no contract generates any
// more. The staged files are told by digest, so a generation replayed from
// the cache is compared as a fresh one is.
pub fn drift(staged: &[File], folder: &Path) -> Drift {
    let staged: Vec<&File> = staged
        .iter()
        .filter(|file| !under_unread(&file.path))
        .collect();
    let mut problems = Vec::new();
    for file in &staged {
        match fs::read(folder.join(&file.path)) {
            Err(_) => problems.push(format!(
                "{} is missing; the contracts generate it",
                file.path.to_string_lossy()
            )),
            Ok(ours) if Digest::of(&ours) != file.digest => problems.push(format!(
                "{} drifted from what the contracts generate",
                file.path.to_string_lossy()
            )),
            Ok(_) => {}
        }
    }
    let fresh: HashSet<&Path> = staged.iter().map(|file| file.path.as_path()).collect();
    let orphans = orphans(&fresh, folder);
    for orphan in &orphans {
        problems.push(format!(
            "{} is orphaned; no contract generates it",
            orphan.to_string_lossy()
        ));
    }
    problems.sort();
    Drift { problems, orphans }
}

// The unit's files named like generated code, or Rust marked as generated,
// that no contract generates any more, in the order of their paths.
fn orphans(fresh: &HashSet<&Path>, folder: &Path) -> Vec<PathBuf> {
    let mut orphans: Vec<PathBuf> = files_under(folder, folder)
        .into_iter()
        .filter(|file| {
            let name = file
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            let rust = name.ends_with(".rs")
                && fs::read_to_string(folder.join(file))
                    .is_ok_and(|source| marked_generated(&source));
            (rust || GENERATED.iter().any(|suffix| name.ends_with(suffix)))
                && !fresh.contains(file.as_path())
        })
        .collect();
    orphans.sort();
    orphans
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::fs;
    use std::path::Path;
    use std::path::PathBuf;

    use super::check;
    use super::drift;
    use super::remote_only;
    use crate::domain::file::File;
    use crate::domain::unit_check::CheckReading;
    use crate::logic::core::digest::Digest;
    use crate::logic::packs::proto::contracts::cone;

    const REMOTE: &str = "version: v2\nplugins:\n  - remote: buf.build/bufbuild/es\n    out: gen\n";

    const LOCAL: &str =
        "version: v2\nplugins:\n  - remote: buf.build/bufbuild/es\n    out: gen\n  \
                         - local: [\"cargo\", \"run\", \"--bin\", \"generate\"]\n    out: src\n";

    fn folder(name: &str) -> PathBuf {
        let base =
            env::temp_dir().join(format!("arbiter-generation-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).expect("a folder is made");
        base.canonicalize().expect("the folder resolves")
    }

    fn planted(base: &Path, file: &str, content: &str) {
        let path = base.join(file);
        fs::create_dir_all(path.parent().expect("a planted file has a folder"))
            .expect("the folder is writable");
        fs::write(path, content).expect("the file is writable");
    }

    // A file as a program's exit tells it staged: by its path and digest.
    fn staged(file: &str, content: &str) -> File {
        File {
            path: PathBuf::from(file),
            bytes: content.len() as u64,
            digest: Digest::of(content.as_bytes()),
        }
    }

    #[test]
    fn a_unit_with_a_generation_config_is_held_by_buf_staging_and_repaired_by_buf_in_place() {
        let root = folder("check");
        planted(&root, "api/buf.yaml", "version: v2\n");
        planted(&root, "api/buf.gen.yaml", REMOTE);
        planted(&root, "api/shop.proto", "syntax = \"proto3\";\n");
        planted(&root, "plain/buf.yaml", "version: v2\n");
        let unit = root.join("api");

        let held = check(&root, &unit, "own").expect("the unit generates");

        assert_eq!(held.check, "stale-generated");
        assert_eq!(held.subprocess.name, "stale-generated in api");
        assert_eq!(held.subprocess.folder, unit);
        assert_eq!(
            held.subprocess.arguments[2..],
            ["generate", "--output", "{staged}"]
        );
        assert!(held.subprocess.stages());
        assert_eq!(
            held.subprocess.cone,
            Some(cone(&unit, &unit.join("buf.gen.yaml"))),
            "the cone of a remote generation is the contracts and config it reads"
        );
        assert_eq!(held.reading, Some(CheckReading::GeneratedCode));
        let repair = held.repair.expect("a generation is repaired in place");
        assert_eq!(repair.name, "stale-generated in api");
        assert_eq!(repair.folder, unit);
        assert_eq!(repair.arguments[2..], ["generate"]);
        assert!(
            repair.cone.is_none(),
            "a repair is never taken from a cache"
        );

        assert!(
            check(&root, &root.join("plain"), "own").is_none(),
            "a unit with no generation config generates nothing"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_generation_inside_a_workspace_reads_every_contract_of_the_workspace() {
        let root = folder("workspace");
        planted(
            &root,
            "buf.yaml",
            "version: v2\nmodules:\n  - path: core/proto\n  - path: shop/proto\n",
        );
        planted(
            &root,
            "core/proto/core/v1/money.proto",
            "syntax = \"proto3\";\n",
        );
        planted(&root, "shop/buf.gen.yaml", REMOTE);
        planted(
            &root,
            "shop/proto/shop/v1/order.proto",
            "syntax = \"proto3\";\n",
        );
        let unit = root.join("shop");
        let cone_now = || {
            check(&root, &unit, "own")
                .expect("the unit generates")
                .subprocess
                .cone
        };

        let before = cone_now();
        planted(
            &root,
            "core/proto/core/v1/money.proto",
            "syntax = \"proto3\";\nmessage Money {}\n",
        );
        assert_ne!(
            cone_now(),
            before,
            "a contract the generation may import from another module chills it"
        );
        let after_contract = cone_now();
        planted(
            &root,
            "buf.yaml",
            "version: v2\nmodules:\n  - path: shop/proto\n",
        );
        assert_ne!(
            cone_now(),
            after_contract,
            "the workspace's config is read too"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_generation_with_a_plugin_run_here_is_held_to_the_unit_s_own_cone_and_a_remote_one_never() {
        let root = folder("local");
        planted(&root, "api/buf.yaml", "version: v2\n");
        planted(&root, "api/shop.proto", "syntax = \"proto3\";\n");
        let unit = root.join("api");
        let cone_with = |config: &str, own: &str| {
            planted(&root, "api/buf.gen.yaml", config);
            check(&root, &unit, own)
                .expect("the unit generates")
                .subprocess
                .cone
        };
        assert_ne!(
            cone_with(LOCAL, "own"),
            cone_with(LOCAL, "own changed"),
            "a plugin run here reads the unit's files and lockfiles"
        );
        assert_eq!(
            cone_with(REMOTE, "own"),
            cone_with(REMOTE, "own changed"),
            "a plugin on a registry's servers reads none of them"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn only_a_config_whose_every_plugin_is_remote_is_remote() {
        assert!(remote_only(REMOTE));
        assert!(!remote_only(LOCAL), "one plugin run here is enough");
        assert!(remote_only(
            "version: v1\nplugins:\n  - plugin: buf.build/protocolbuffers/go\n    out: gen\n"
        ));
        assert!(!remote_only(
            "version: v1\nplugins:\n  - name: go\n    out: gen\n"
        ));
        assert!(!remote_only(
            "version: v2\nplugins:\n  - out: gen\n    protoc_builtin: cpp\n"
        ));
        assert!(!remote_only(
            "version: v2\nplugins:\n  - local:\n      - cargo\n      - run\n    out: gen\n"
        ));
        assert!(
            !remote_only("version: v2\n"),
            "no plugin named, none known remote"
        );
    }

    #[test]
    fn a_missing_a_drifted_and_an_orphaned_file_are_each_named() {
        let committed = folder("compared");
        planted(&committed, "src/gen/same_pb.ts", "same");
        planted(&committed, "src/gen/stale_pb.ts", "old");
        planted(&committed, "src/gen/ghost_pb.ts", "ghost");
        planted(&committed, "src/own.ts", "handwritten");
        let generated = [
            staged("src/gen/same_pb.ts", "same"),
            staged("src/gen/stale_pb.ts", "new"),
            staged("src/gen/fresh_pb.ts", "fresh"),
        ];

        let found = drift(&generated, &committed);

        assert_eq!(
            found.problems,
            [
                "src/gen/fresh_pb.ts is missing; the contracts generate it",
                "src/gen/ghost_pb.ts is orphaned; no contract generates it",
                "src/gen/stale_pb.ts drifted from what the contracts generate",
            ]
        );
        assert_eq!(found.orphans, [PathBuf::from("src/gen/ghost_pb.ts")]);
        let _ = fs::remove_dir_all(&committed);
    }

    #[test]
    fn a_rust_file_marked_generated_that_no_contract_generates_is_orphaned() {
        let committed = folder("orphaned-rust");
        planted(&committed, "src/contract/app.v1.rs", "// @generated\nkept");
        planted(&committed, "src/contract/old.v1.rs", "// @generated\nold");
        planted(
            &committed,
            "src/contract/mod.rs",
            "include!(\"app.v1.rs\");\n",
        );
        let generated = [staged("src/contract/app.v1.rs", "// @generated\nkept")];

        let found = drift(&generated, &committed);

        assert_eq!(
            found.problems,
            ["src/contract/old.v1.rs is orphaned; no contract generates it"]
        );
        assert_eq!(found.orphans, [PathBuf::from("src/contract/old.v1.rs")]);
        let _ = fs::remove_dir_all(&committed);
    }

    #[test]
    fn generated_code_equal_to_what_was_staged_has_not_drifted_and_build_output_is_never_read() {
        let committed = folder("clean");
        planted(&committed, "gen/shop_pb.ts", "generated");
        planted(&committed, "node_modules/dep/dep_pb.ts", "installed");
        let generated = [
            staged("gen/shop_pb.ts", "generated"),
            staged("dist/shop_pb.ts", "built"),
        ];

        let found = drift(&generated, &committed);

        assert!(found.problems.is_empty(), "{:?}", found.problems);
        assert!(found.orphans.is_empty());
        let _ = fs::remove_dir_all(&committed);
    }
}
