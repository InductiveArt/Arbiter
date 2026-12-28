use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashSet;
use std::fs;
use std::iter::once;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;

use crate::domain::file::File;
use crate::domain::subprocess::STAGED;
use crate::domain::unit_check::CheckReading;
use crate::logic::core::cone::cone_of;
use crate::logic::core::digest::Digest;
use crate::logic::core::drift::named;
use crate::logic::core::drift::Drift;
use crate::logic::core::drift::DriftCheck;
use crate::logic::core::files::files_under;
use crate::logic::core::files::under_unread;
use crate::logic::core::generated::wrote;
use crate::logic::core::repository::is_test;
use crate::logic::core::repository::Repo;
use crate::logic::packs::proto::buf::buf;
use crate::logic::packs::proto::contracts::held;
use crate::logic::packs::proto::language::MANIFEST;

const CHECK: &str = "stale-generated";

// The config saying which generators run and where their output lands.
pub const GENERATION: &str = "buf.gen.yaml";

// The check holding the committed generated code of a unit with a generation
// config to what its contracts generate now: buf generating into a staging
// folder, read as generated code, and buf generating in place as its repair.
// The code is staged where the unit sits in the listed folder, so an `out`
// climbing to a sibling of the unit lands inside the staging and is compared
// as any other. Its cone is what the generation reads: the contracts of each
// workspace it reads from, any of which a generated one may import, and the
// generation config. A plugin run here is read too, from the files of the
// machine, so the cone stands on the unit then, by the digest of the unit's
// own cone; plugins all run on a registry's servers leave the same
// contracts never generated twice, whatever else the unit holds.
pub fn check(root: &Path, folder: &Path, own_cone: &str) -> Option<DriftCheck> {
    let generation = folder.join(GENERATION);
    let config = fs::read_to_string(&generation).ok()?;
    let name = named(CHECK, root, folder);
    let unit = folder.strip_prefix(root).unwrap_or(folder);
    let workspaces = workspaces(root, unit, &config);
    let read = held(
        root,
        &workspaces.iter().map(PathBuf::as_path).collect::<Vec<_>>(),
        &generation,
    );
    let cone = if remote_only(&config) {
        cone_of(read, &[])
    } else {
        cone_of(read, &[(unit, own_cone)])
    };
    let staging = Path::new(STAGED).join(unit);
    let generating = |words: &[&str], cone: Option<&str>| {
        let mut generating = buf(words).subprocess(name.clone(), unit, cone);
        generating.starts = programs(&config);
        generating
    };
    Some(DriftCheck {
        check: CHECK,
        subprocess: generating(
            &["generate", "--output", &staging.to_string_lossy()],
            Some(&cone.digest),
        ),
        cone,
        reading: Some(CheckReading::GeneratedCode),
        repair: Some(generating(&["generate"], None)),
    })
}

// A plugin a generation config names: the line naming it, counted from
// one, what names it, and whether it runs on a registry's servers.
pub struct Plugin {
    pub line: usize,
    pub named: String,
    pub remote: bool,
}

// Each line of the config saying `key: value`, the dash of a list dropped:
// the line, counted from one, the key and the value without its quotes.
fn entries(config: &str) -> impl Iterator<Item = (usize, &str, &str)> {
    config.lines().enumerate().filter_map(|(at, line)| {
        let entry = line.trim_start();
        let entry = entry.strip_prefix("- ").unwrap_or(entry);
        let (key, value) = entry.split_once(':')?;
        Some((at + 1, key.trim(), value.trim().trim_matches(['"', '\''])))
    })
}

// Every value the config gives one key, in the order written.
fn values<'config>(config: &'config str, key: &'config str) -> impl Iterator<Item = &'config str> {
    entries(config)
        .filter(move |(_, named, _)| *named == key)
        .map(|(_, _, value)| value)
}

// Every plugin the config names, in the order written. One under `remote:`,
// or a `plugin:` or `name:` of version 1 naming one by its host, runs on a
// registry's servers; one under `local:`, `protoc_builtin:` or `path:`, or
// named bare, runs here.
pub fn plugins(config: &str) -> Vec<Plugin> {
    entries(config)
        .filter_map(|(line, key, named)| {
            let remote = match key {
                "remote" => true,
                "plugin" | "name" => named.contains('/'),
                "local" | "protoc_builtin" | "path" => false,
                _ => return None,
            };
            Some(Plugin {
                line,
                named: named.to_string(),
                remote,
            })
        })
        .collect()
}

// The words of the command the config starts a plugin by, in the order
// written: beside the plugin's key, or in the lines under it up to the next
// key, the dash of a list dropped.
fn command<'config>(
    config: &'config str,
    plugin: &'config Plugin,
) -> impl Iterator<Item = &'config str> {
    let under = config
        .lines()
        .skip(plugin.line)
        .take_while(|line| !line.contains(": ") && !line.trim_end().ends_with(':'));
    once(plugin.named.as_str()).chain(under).flat_map(|line| {
        line.split([' ', ',', '[', ']', '"', '\''])
            .filter(|word| !word.is_empty() && *word != "-")
            .take_while(|word| !word.starts_with('#'))
    })
}

// The program starting each plugin the config runs here, each once, in the
// order written: what a generation starts in turn.
fn programs(config: &str) -> Vec<String> {
    let mut programs: Vec<String> = Vec::new();
    for plugin in plugins(config).iter().filter(|plugin| !plugin.remote) {
        if let Some(program) = command(config, plugin).next() {
            if !programs.iter().any(|known| known == program) {
                programs.push(program.to_string());
            }
        }
    }
    programs
}

// Each generation config of the repository something runs, with the unit
// holding it. A config on a test path is data for some test, and nothing
// runs it.
fn generations<'repo>(
    root: &'repo Path,
    repo: &'repo Repo,
) -> impl Iterator<Item = (usize, String)> + 'repo {
    let named = |file: &&PathBuf| file.file_name().is_some_and(|name| name == GENERATION);
    let run = repo
        .files
        .iter()
        .filter(|file| !is_test(file))
        .filter(named);
    run.filter_map(move |file| {
        Some((
            repo.unit_of(file),
            fs::read_to_string(root.join(file)).ok()?,
        ))
    })
}

// Every word of the commands each unit's generation config starts a plugin
// by here: the config is the unit's holding it, and the unit runs a plugin
// as it runs a script of its own.
pub fn commands(root: &Path, repo: &Repo) -> BTreeMap<usize, BTreeSet<String>> {
    let mut commands: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    for (unit, config) in generations(root, repo) {
        let words = commands.entry(unit).or_default();
        for plugin in plugins(&config).iter().filter(|plugin| !plugin.remote) {
            words.extend(command(&config, plugin).map(str::to_string));
        }
    }
    commands
}

// Every folder a generation of the repository writes into, by its path from
// the listed folder: where the check holds each generated file to what the
// contracts generate now.
pub fn generated_into(root: &Path, repo: &Repo) -> Vec<PathBuf> {
    generations(root, repo)
        .flat_map(|(unit, config)| {
            let outputs = values(&config, "out");
            let landed: Vec<PathBuf> = outputs
                .filter_map(|out| landed(&repo.units[unit].path, out))
                .collect();
            landed
        })
        .collect()
}

// Whether every plugin the config names runs on a registry's servers; a
// config naming no plugin is not held to be remote.
fn remote_only(config: &str) -> bool {
    let plugins = plugins(config);
    !plugins.is_empty() && plugins.iter().all(|plugin| plugin.remote)
}

// Where a path the unit's config names lands, by its path from the listed
// folder; nowhere when it climbs out of the listed folder or starts at the
// machine's own root.
fn landed(unit: &Path, named: &str) -> Option<PathBuf> {
    let mut landing = unit.to_path_buf();
    for component in Path::new(named).components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !landing.pop() {
                    return None;
                }
            }
            Component::Normal(part) => landing.push(part),
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(landing)
}

// The workspaces the generation of a unit reads contracts from, each once:
// the one around every directory its config names as an input, or around
// the unit when it names none. A directory outside the listed folder holds
// no contract of the repository.
fn workspaces(root: &Path, unit: &Path, config: &str) -> BTreeSet<PathBuf> {
    let inputs: Vec<PathBuf> = values(config, "directory")
        .filter_map(|input| landed(unit, input))
        .collect();
    let read = if inputs.is_empty() {
        vec![unit.to_path_buf()]
    } else {
        inputs
    };
    read.iter()
        .map(|input| workspace(root, &root.join(input)))
        .collect()
}

// The folder buf takes as the workspace of contracts read from a folder:
// the nearest one at or above it, within the listed folder, holding a
// buf.yaml, or the folder itself when none does.
fn workspace(root: &Path, folder: &Path) -> PathBuf {
    folder
        .ancestors()
        .take_while(|above| above.starts_with(root))
        .find(|above| above.join(MANIFEST).is_file())
        .unwrap_or(folder)
        .to_path_buf()
}

// How the generated code a unit's generation commits differs from what its
// contracts generate now, as staged, every file by its path from the listed
// folder: each staged file not committed or committed with another content,
// each one on the machine that the listed folder does not list, each
// committed file no contract generates any more, and each `out` leaving
// the listed folder, where nothing is staged and nothing compared. The
// staged files are told by digest, so a generation replayed from the cache
// is compared as a fresh one is.
pub fn drift(staged: &[File], listed: &HashSet<&Path>, root: &Path, folder: &Path) -> Drift {
    let config = fs::read_to_string(folder.join(GENERATION)).unwrap_or_default();
    let unit = folder.strip_prefix(root).unwrap_or(folder);
    let staged: Vec<&File> = staged
        .iter()
        .filter(|file| !under_unread(&file.path))
        .collect();
    let mut problems = Vec::new();
    let mut outputs = Vec::new();
    for out in values(&config, "out") {
        match landed(unit, out) {
            Some(output) => outputs.push(output),
            None => problems.push(format!(
                "out: {out} leaves the repository; nothing holds what is generated there"
            )),
        }
    }
    for file in &staged {
        match fs::read(root.join(&file.path)) {
            Err(_) => problems.push(format!(
                "{} is missing; the contracts generate it",
                file.path.to_string_lossy()
            )),
            Ok(ours) if Digest::of(&ours) != file.digest => problems.push(format!(
                "{} drifted from what the contracts generate",
                file.path.to_string_lossy()
            )),
            // What git ignores no checkout holds, and no law reads: the
            // contract's own definitions would read as used by nobody.
            Ok(_) if !listed.contains(file.path.as_path()) => problems.push(format!(
                "{} is kept out of the repository, as git ignores it; generated code is \
                 committed, or nothing here reads it",
                file.path.to_string_lossy()
            )),
            Ok(_) => {}
        }
    }
    let fresh: HashSet<&Path> = staged.iter().map(|file| file.path.as_path()).collect();
    let orphans = orphans(&fresh, root, &outputs);
    for orphan in &orphans {
        problems.push(format!(
            "{} is orphaned; no contract generates it",
            orphan.to_string_lossy()
        ));
    }
    problems.sort();
    Drift { problems, orphans }
}

// The files under the folders a generation writes into that a generator
// wrote and no contract generates any more, in the order of their paths.
fn orphans(fresh: &HashSet<&Path>, root: &Path, outputs: &[PathBuf]) -> Vec<PathBuf> {
    let written: BTreeSet<PathBuf> = outputs
        .iter()
        .flat_map(|output| files_under(root, &root.join(output)))
        .collect();
    written
        .into_iter()
        .filter(|file| !fresh.contains(file.as_path()) && wrote(&root.join(file)))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::env;
    use std::fs;
    use std::path::Path;
    use std::path::PathBuf;

    use super::check;
    use super::commands;
    use super::drift;
    use super::remote_only;
    use crate::domain::file::File;
    use crate::domain::unit::Unit;
    use crate::domain::unit_check::CheckReading;
    use crate::logic::core::cone::cone_of;
    use crate::logic::core::digest::Digest;
    use crate::logic::core::drift::Drift;
    use crate::logic::core::files::files_under;
    use crate::logic::core::repository::Repo;
    use crate::logic::packs::proto::contracts::held;

    const REMOTE: &str = "version: v2\nplugins:\n  - remote: buf.build/bufbuild/es\n    out: gen\n";

    const LOCAL: &str =
        "version: v2\nplugins:\n  - remote: buf.build/bufbuild/es\n    out: gen\n  \
                         - local: [\"cargo\", \"run\", \"--bin\", \"generate\"]\n    out: src\n";

    // A plugin run here written each way a config may write one, one of them
    // twice, and one run on a registry's servers.
    const EVERY_WAY: &str = "version: v2\nplugins:\n  \
        - local: node_modules/.bin/protoc-gen-es # never protoc-gen-ts\n    out: a\n  \
        - local: [\"uv\", \"run\", \"protoc-gen-py\"]\n    out: b\n  \
        - local:\n    - npx\n    # never protoc-gen-js\n    - \"protoc-gen-listed\"\n    \
        out: c\n  \
        - out: d\n    local: [\n      protoc-gen-wrapped,\n    ]\n  \
        - local: [\"uv\", \"run\", \"protoc-gen-other\"]\n    out: e\n  \
        - remote: buf.build/bufbuild/es\n    out: f\n";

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

    // The drift of a unit in a folder listing every file it holds.
    fn drifted(staged: &[File], root: &Path, folder: &Path) -> Drift {
        let held = files_under(root, root);
        let listed: HashSet<&Path> = held.iter().map(PathBuf::as_path).collect();
        drift(staged, &listed, root, folder)
    }

    // A file as a program's exit tells it staged: by its path and digest.
    fn staged(file: &str, content: &str) -> File {
        Digest::file(Path::new(file), content.as_bytes())
    }

    #[test]
    fn a_unit_with_a_generation_config_is_held_by_buf_staging_and_repaired_by_buf_in_place() {
        let root = folder("check");
        planted(&root, "api/buf.yaml", "version: v2\n");
        planted(&root, "api/buf.gen.yaml", REMOTE);
        planted(&root, "api/shop.proto", "syntax = \"proto3\";\n");
        planted(&root, "plain/buf.yaml", "version: v2\n");
        let unit = root.join("api");

        let checked = check(&root, &unit, "own").expect("the unit generates");

        assert_eq!(checked.check, "stale-generated");
        assert_eq!(checked.subprocess.name, "stale-generated in api");
        assert_eq!(checked.subprocess.folder, Path::new("api"));
        assert_eq!(
            checked.subprocess.arguments[2..],
            ["generate", "--output", "{staged}/api"],
            "the code is staged where the unit sits in the listed folder"
        );
        assert!(checked.subprocess.stages());
        assert_eq!(
            checked.cone,
            cone_of(held(&root, &[&unit], &unit.join("buf.gen.yaml")), &[]),
            "the cone of a remote generation is the contracts and config it reads"
        );
        assert_eq!(checked.subprocess.cone, Some(checked.cone.digest.clone()));
        assert_eq!(checked.reading, Some(CheckReading::GeneratedCode));
        let repair = checked.repair.expect("a generation is repaired in place");
        assert_eq!(repair.name, "stale-generated in api");
        assert_eq!(repair.folder, Path::new("api"));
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
            check(&root, &unit, own).expect("the unit generates").cone
        };
        assert_ne!(
            cone_with(LOCAL, "own").digest,
            cone_with(LOCAL, "own changed").digest,
            "a plugin run here reads the unit's files and lockfiles"
        );
        assert_eq!(
            cone_with(LOCAL, "own").stands_on,
            [Path::new("api")],
            "which its cone tells by standing on the unit"
        );
        assert_eq!(
            cone_with(REMOTE, "own"),
            cone_with(REMOTE, "own changed"),
            "a plugin on a registry's servers reads none of them"
        );
        assert!(cone_with(REMOTE, "own").stands_on.is_empty());
        assert_eq!(
            cone_with(LOCAL, "own").holds.keys().collect::<Vec<_>>(),
            [
                Path::new("api/buf.gen.yaml"),
                Path::new("api/buf.lock"),
                Path::new("api/buf.yaml"),
                Path::new("api/shop.proto"),
            ],
            "each file the generation reads is told by its path from the listed folder"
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
    fn a_plugin_run_here_is_a_command_of_the_unit_holding_the_config_however_it_is_written() {
        let root = folder("commands");
        planted(&root, "api/gen/buf.gen.yaml", EVERY_WAY);
        planted(&root, "web/buf.gen.yaml", REMOTE);
        planted(&root, "tests/data/buf.gen.yaml", LOCAL);
        let unit = |path: &str| Unit {
            path: PathBuf::from(path),
            ..Unit::default()
        };
        let repo = Repo {
            units: vec![unit(""), unit("api"), unit("web")],
            files: [
                "api/gen/buf.gen.yaml",
                "tests/data/buf.gen.yaml",
                "web/buf.gen.yaml",
            ]
            .map(PathBuf::from)
            .to_vec(),
            ..Repo::default()
        };

        let found = commands(&root, &repo);

        let mut generators: Vec<&str> = found[&1]
            .iter()
            .map(String::as_str)
            .filter(|word| word.contains("protoc-gen-"))
            .collect();
        generators.sort_unstable();
        assert_eq!(
            generators,
            [
                "node_modules/.bin/protoc-gen-es",
                "protoc-gen-listed",
                "protoc-gen-other",
                "protoc-gen-py",
                "protoc-gen-wrapped",
            ]
        );
        assert!(found[&2].is_empty(), "a registry runs its own plugins");
        assert!(!found.contains_key(&0), "nothing runs a test's data");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_generation_names_the_program_starting_each_plugin_run_here_once_to_stage_and_to_repair() {
        let root = folder("starts");
        planted(&root, "api/buf.yaml", "version: v2\n");
        planted(&root, "api/buf.gen.yaml", EVERY_WAY);

        let held = check(&root, &root.join("api"), "own").expect("the unit generates");

        let programs = [
            "node_modules/.bin/protoc-gen-es",
            "uv",
            "npx",
            "protoc-gen-wrapped",
        ];
        assert_eq!(held.subprocess.starts, programs);
        assert_eq!(
            held.repair.expect("a generation is repaired").starts,
            programs
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_generation_reading_a_folder_beside_the_unit_is_chilled_by_its_contracts() {
        let root = folder("beside");
        planted(&root, "contracts/buf.yaml", "version: v2\n");
        planted(&root, "contracts/shop.proto", "syntax = \"proto3\";\n");
        planted(
            &root,
            "server/buf.gen.yaml",
            "version: v2\ninputs:\n  - directory: ../contracts\nplugins:\n  \
             - remote: buf.build/bufbuild/es\n    out: gen\n",
        );
        let unit = root.join("server");
        let cone_now = || {
            check(&root, &unit, "own")
                .expect("the unit generates")
                .subprocess
                .cone
        };

        let before = cone_now();
        planted(
            &root,
            "contracts/shop.proto",
            "syntax = \"proto3\";\nmessage Order {}\n",
        );

        assert_ne!(
            cone_now(),
            before,
            "a contract read from a named input chills the generation"
        );
        let _ = fs::remove_dir_all(&root);
    }

    // A generation config naming no plugin of its own, writing where told.
    fn writing(outs: &[&str]) -> String {
        let plugins: String = outs
            .iter()
            .map(|out| format!("  - remote: buf.build/bufbuild/es\n    out: {out}\n"))
            .collect();
        format!("version: v2\nplugins:\n{plugins}")
    }

    #[test]
    fn a_missing_a_drifted_and_an_orphaned_file_are_each_named() {
        let root = folder("compared");
        planted(&root, "web/buf.gen.yaml", &writing(&["src/gen"]));
        planted(&root, "web/src/gen/same_pb.ts", "// @generated\nsame");
        planted(&root, "web/src/gen/stale_pb.ts", "// @generated\nold");
        planted(&root, "web/src/gen/ghost_pb.ts", "// @generated\nghost");
        planted(&root, "web/src/gen/own.ts", "handwritten");
        planted(&root, "web/src/marked.ts", "// @generated\nelsewhere");
        let generated = [
            staged("web/src/gen/same_pb.ts", "// @generated\nsame"),
            staged("web/src/gen/stale_pb.ts", "// @generated\nnew"),
            staged("web/src/gen/fresh_pb.ts", "// @generated\nfresh"),
        ];

        let found = drifted(&generated, &root, &root.join("web"));

        assert_eq!(
            found.problems,
            [
                "web/src/gen/fresh_pb.ts is missing; the contracts generate it",
                "web/src/gen/ghost_pb.ts is orphaned; no contract generates it",
                "web/src/gen/stale_pb.ts drifted from what the contracts generate",
            ],
            "a person's file where generators write, and a marked one where none does, \
             are no orphans"
        );
        assert_eq!(found.orphans, [PathBuf::from("web/src/gen/ghost_pb.ts")]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn code_written_into_a_sibling_of_the_unit_is_compared_where_it_lands() {
        let root = folder("sibling");
        planted(
            &root,
            "contracts/buf.gen.yaml",
            &writing(&["../server/gen", "../client/gen"]),
        );
        planted(
            &root,
            "server/gen/shop_pb.py",
            "# DO NOT EDIT\nedited by hand",
        );
        planted(&root, "server/gen/old_pb.py", "# DO NOT EDIT\nold");
        planted(&root, "client/gen/shop_pb.ts", "// @generated\nsame");
        let generated = [
            staged("server/gen/shop_pb.py", "# DO NOT EDIT\ngenerated"),
            staged("client/gen/shop_pb.ts", "// @generated\nsame"),
        ];

        let found = drifted(&generated, &root, &root.join("contracts"));

        assert_eq!(
            found.problems,
            [
                "server/gen/old_pb.py is orphaned; no contract generates it",
                "server/gen/shop_pb.py drifted from what the contracts generate",
            ]
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_out_leaving_the_repository_is_told_since_nothing_staged_there_is_compared() {
        let root = folder("leaving");
        planted(
            &root,
            "api/buf.gen.yaml",
            &writing(&["../../far", "/tmp/far", "gen"]),
        );

        let found = drifted(&[], &root, &root.join("api"));

        assert_eq!(
            found.problems,
            [
                "out: ../../far leaves the repository; nothing holds what is generated there",
                "out: /tmp/far leaves the repository; nothing holds what is generated there",
            ]
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_file_with_no_mark_is_orphaned_with_the_marked_one_sharing_its_name() {
        let root = folder("orphaned-stub");
        planted(&root, "buf.gen.yaml", &writing(&["src"]));
        planted(&root, "src/shop/old_pb2.py", "# DO NOT EDIT!\nold");
        planted(&root, "src/shop/old_pb2.pyi", "class Old: ...");
        planted(&root, "src/shop/own.py", "handwritten");
        planted(&root, "src/shop/own.pyi", "class Own: ...");

        let found = drifted(&[], &root, &root);

        assert_eq!(
            found.orphans,
            [
                PathBuf::from("src/shop/old_pb2.py"),
                PathBuf::from("src/shop/old_pb2.pyi"),
            ]
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn generated_code_the_repository_does_not_list_is_told_since_nothing_reads_it() {
        let root = folder("unlisted");
        planted(&root, "buf.gen.yaml", &writing(&["gen"]));
        planted(&root, "gen/shop_pb.ts", "// @generated\nsame");
        planted(&root, "gen/kept_pb.ts", "// @generated\nsame");
        let generated = [
            staged("gen/shop_pb.ts", "// @generated\nsame"),
            staged("gen/kept_pb.ts", "// @generated\nsame"),
            staged("gen/fresh_pb.ts", "// @generated\nfresh"),
        ];
        let listed = HashSet::from([Path::new("gen/kept_pb.ts")]);

        let found = drift(&generated, &listed, &root, &root);

        assert_eq!(
            found.problems,
            [
                "gen/fresh_pb.ts is missing; the contracts generate it",
                "gen/shop_pb.ts is kept out of the repository, as git ignores it; \
                 generated code is committed, or nothing here reads it",
            ]
        );
        assert!(found.orphans.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn generated_code_equal_to_what_was_staged_has_not_drifted_and_build_output_is_never_read() {
        let root = folder("clean");
        planted(&root, "buf.gen.yaml", &writing(&["gen", "."]));
        planted(&root, "gen/shop_pb.ts", "// @generated\nsame");
        planted(
            &root,
            "node_modules/dep/dep_pb.ts",
            "// @generated\ninstalled",
        );
        let generated = [
            staged("gen/shop_pb.ts", "// @generated\nsame"),
            staged("dist/shop_pb.ts", "// @generated\nbuilt"),
        ];

        let found = drifted(&generated, &root, &root);

        assert!(found.problems.is_empty(), "{:?}", found.problems);
        assert!(found.orphans.is_empty());
        let _ = fs::remove_dir_all(&root);
    }
}
