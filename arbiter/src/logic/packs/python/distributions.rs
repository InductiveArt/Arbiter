use std::collections::BTreeSet;
use std::collections::HashMap;
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::sync::LazyLock;

use serde::Deserialize;

use crate::logic::core::repository::Repo;
use crate::logic::packs::python::installed::installed;
use crate::logic::packs::python::language::LOCKFILES;
use crate::logic::packs::python::language::MANIFEST;

// The import names of the standard library, one per line.
const STDLIB: &str = include_str!("../../../../packs/python/stdlib.txt");

// The distribution of each module and program named otherwise than it is.
#[derive(Deserialize)]
struct Installed {
    imports: HashMap<String, String>,
    programs: HashMap<String, String>,
}

static INSTALLED: LazyLock<Installed> = LazyLock::new(|| {
    toml::from_str(include_str!("../../../../packs/python/distributions.toml"))
        .expect("the pack's record of distributions reads")
});

// Whether the standard library answers for a module's first name.
pub fn standard(top: &str) -> bool {
    static NAMES: LazyLock<HashSet<&str>> = LazyLock::new(|| STDLIB.lines().collect());
    NAMES.contains(top)
}

// Distribution names as PEP 503 reads them: lowercased, runs of separators as one dash.
pub fn normalized(name: &str) -> String {
    name.to_lowercase()
        .replace(['_', '.'], "-")
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<&str>>()
        .join("-")
}

// What the distributions installed in the environments prepared from the
// repository's locks install, as the account each keeps of its own files
// says: every module by its dotted path and every program by its name, with
// the distributions answering for it. One installing no file of its own is
// there to pull others, and answers for all that those it requires install.
// Before any environment is prepared nothing is known, and the pack's
// record or the name alone is the guess.
#[derive(Default)]
pub struct Installs {
    modules: HashMap<String, BTreeSet<String>>,
    programs: HashMap<String, BTreeSet<String>>,
}

// One installed distribution: its name, the modules and programs its
// account lists, and the distributions it pulls to answer for: those it
// requires, when its account lists no file outside the account's own
// folder. A package of the repository installed where it is written lists
// the file pointing there, and pulls nothing.
struct Account {
    name: String,
    modules: Vec<String>,
    programs: Vec<String>,
    pulls: Vec<String>,
}

impl Installs {
    pub fn read(home: &Path, root: &Path, repo: &Repo) -> Installs {
        let locks = repo.lockfiles.iter().filter(|lock| {
            let name = lock.file_name().map(|name| name.to_string_lossy());
            name.is_some_and(|name| LOCKFILES.contains(&name.as_ref()))
        });
        let accounts: Vec<Account> = locks
            .map(|lock| root.join(lock.parent().unwrap_or(Path::new(""))))
            .flat_map(|locked| installed(home, &locked))
            .filter_map(|folder| account(&folder))
            .collect();
        let named: HashMap<&str, &Account> = accounts
            .iter()
            .map(|account| (account.name.as_str(), account))
            .collect();
        let mut installs = Installs::default();
        for account in &accounts {
            let mut answered = HashSet::new();
            let mut pulled = vec![account];
            while let Some(installing) = pulled.pop() {
                if !answered.insert(installing.name.as_str()) {
                    continue;
                }
                for module in &installing.modules {
                    let answering = installs.modules.entry(module.clone()).or_default();
                    answering.insert(account.name.clone());
                }
                for program in &installing.programs {
                    let answering = installs.programs.entry(program.clone()).or_default();
                    answering.insert(account.name.clone());
                }
                let required = installing.pulls.iter();
                pulled.extend(required.filter_map(|name| named.get(name.as_str())));
            }
        }
        installs
    }

    // The distributions answering for the module an import names: those
    // installing it, or the nearest module above it; else the one the
    // pack's record names for its first name, or the one named as it is.
    pub fn of_module(&self, module: &str) -> BTreeSet<String> {
        let mut above = module;
        loop {
            if let Some(installing) = self.modules.get(above) {
                return installing.clone();
            }
            match above.rsplit_once('.') {
                Some((parent, _)) => above = parent,
                None => break,
            }
        }
        let named = INSTALLED.imports.get(above).map_or(above, String::as_str);
        BTreeSet::from([normalized(named)])
    }

    // The distributions answering for the program a command names: those
    // installing it; else the one the pack's record names for it, or the
    // one named as it is.
    pub fn of_program(&self, program: &str) -> BTreeSet<String> {
        if let Some(installing) = self.programs.get(program) {
            return installing.clone();
        }
        let named = INSTALLED.programs.get(program);
        BTreeSet::from([normalized(named.map_or(program, String::as_str))])
    }
}

// The account an installed distribution keeps in the folder: none when the
// folder is not named as one is.
fn account(folder: &Path) -> Option<Account> {
    let own = folder.file_name()?.to_string_lossy();
    let (name, _) = own.strip_suffix(".dist-info")?.rsplit_once('-')?;
    let listed = fs::read_to_string(folder.join("RECORD")).unwrap_or_default();
    let files = || listed.lines().filter_map(|line| line.split(',').next());
    let outside = files().any(|file| file.split('/').next() != Some(own.as_ref()));
    let metadata = if outside {
        String::new()
    } else {
        fs::read_to_string(folder.join("METADATA")).unwrap_or_default()
    };
    // The headers end at the first blank line; the description follows.
    let headers = metadata.lines().take_while(|line| !line.is_empty());
    let required = headers.filter_map(|line| line.strip_prefix("Requires-Dist: "));
    Some(Account {
        name: normalized(name),
        modules: files().filter_map(module).collect(),
        programs: files().filter_map(program).map(str::to_string).collect(),
        pulls: required.map(requirement_name).collect(),
    })
}

// The module a file an account lists is imported as, by its dotted path:
// a file python loads, where packages are installed.
fn module(file: &str) -> Option<String> {
    let (folders, last) = file.rsplit_once('/').unwrap_or(("", file));
    let (stem, ending) = last.split_once('.')?;
    let loaded = ["py", "pyi", "so", "pyd"].contains(&ending.rsplit('.').next()?);
    let apart = file.starts_with("..") || folders.split('/').any(|folder| folder.contains('.'));
    if !loaded || apart {
        return None;
    }
    let path = folders.split('/').filter(|folder| !folder.is_empty());
    let named = path.chain((stem != "__init__").then_some(stem));
    Some(named.collect::<Vec<&str>>().join("."))
}

// The program a file an account lists is started as: one installed where
// the environment keeps its programs, outside its packages.
fn program(file: &str) -> Option<&str> {
    let (folder, name) = file.rsplit_once('/')?;
    (file.starts_with("..") && folder.ends_with("/bin")).then_some(name)
}

// One unit's declarations, the lists that ship kept apart from the dependency
// groups: a test import may lean on either, shipped code on the first alone.
#[derive(Default)]
pub struct Declared {
    pub manifest: PathBuf,
    // The distribution the unit is, as its manifest names it: what another
    // unit declares to use it, whatever its packages are called.
    pub name: Option<String>,
    pub shipped: HashSet<String>,
    pub dev: HashSet<String>,
}

pub fn declared_distributions(root: &Path, repo: &Repo) -> HashMap<usize, Declared> {
    let mut declared: HashMap<usize, Declared> = HashMap::new();
    for manifest in &repo.manifests {
        if manifest.file_name().is_none_or(|name| name != MANIFEST) {
            continue;
        }
        let Ok(text) = fs::read_to_string(root.join(manifest)) else {
            continue;
        };
        let Ok(parsed) = text.parse::<toml::Value>() else {
            continue;
        };
        let entry = declared.entry(repo.unit_of(manifest)).or_default();
        entry.manifest = manifest.clone();
        entry.name = parsed
            .get("project")
            .and_then(|project| project.get("name"))
            .and_then(toml::Value::as_str)
            .map(normalized);
        let mut ships: Vec<&toml::Value> = Vec::new();
        ships.extend(
            parsed
                .get("project")
                .and_then(|project| project.get("dependencies")),
        );
        if let Some(table) = parsed
            .get("project")
            .and_then(|project| project.get("optional-dependencies"))
            .and_then(toml::Value::as_table)
        {
            ships.extend(table.values());
        }
        for list in ships {
            for name in requirement_names(list) {
                entry.shipped.insert(name.clone());
                entry.dev.insert(name);
            }
        }
        if let Some(table) = parsed
            .get("dependency-groups")
            .and_then(toml::Value::as_table)
        {
            for list in table.values() {
                for name in requirement_names(list) {
                    entry.dev.insert(name);
                }
            }
        }
    }
    declared
}

fn requirement_names(list: &toml::Value) -> Vec<String> {
    let Some(entries) = list.as_array() else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(toml::Value::as_str)
        .map(requirement_name)
        .collect()
}

// The distribution a requirement names, before what it asks of it.
fn requirement_name(requirement: &str) -> String {
    let name: String = requirement
        .chars()
        .take_while(|part| part.is_ascii_alphanumeric() || matches!(part, '-' | '_' | '.'))
        .collect();
    normalized(&name)
}

// PyPI treats hyphens, underscores and case as one name; so does this reading.
pub fn normalized_name(name: &str) -> String {
    name.to_lowercase().replace('-', "_")
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::PathBuf;

    use super::Installs;
    use crate::logic::core::home::environment;
    use crate::logic::core::repository::Repo;

    #[test]
    fn a_module_and_a_program_are_answered_for_by_the_distributions_installed_listing_them() {
        let made = std::env::temp_dir().join(format!("arbiter-installs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&made);
        fs::create_dir_all(made.join("repo/system")).expect("writable");
        let root = made
            .join("repo")
            .canonicalize()
            .expect("the folder resolves");
        let home = made.join("home");
        let site =
            environment(&home, "python", &root.join("system")).join("lib/python3.13/site-packages");
        for (account, record, metadata) in [
            (
                "tokens_kit-2.0.dist-info",
                "tok/__init__.py,sha256=a,1\ntok/reading.py,sha256=a,1\ntok/py.typed,,\n\
                 tok/_fast.cpython-313-darwin.so,sha256=a,1\n../../../bin/tok-mint,sha256=a,1\n\
                 tokens_kit-2.0.dist-info/METADATA,sha256=a,1\n",
                "Name: tokens-kit\nRequires-Dist: wide-cloud\n\nIt reads tokens.\n",
            ),
            (
                "wide_cloud-1.0.dist-info",
                "wide/cloud/__init__.py,sha256=a,1\nwide/cloud/store.py,sha256=a,1\n",
                "Name: wide-cloud\n",
            ),
            (
                "wide_wire-1.0.dist-info",
                "wide/wire/message.py,sha256=a,1\n",
                "Name: wide-wire\n",
            ),
            (
                "wire-3.0.dist-info",
                "wire-3.0.dist-info/METADATA,sha256=a,1\nwire-3.0.dist-info/RECORD,,\n",
                "Name: wire\nRequires-Dist: wire-pure==3.0\nRequires-Dist: absent ; extra == 'x'\n",
            ),
            (
                "wire_pure-3.0.dist-info",
                "wirelib/__init__.py,sha256=a,1\n",
                "Name: wire-pure\nRequires-Dist: wide-wire\n",
            ),
            (
                "ours-0.1.dist-info",
                "_ours.pth,sha256=a,1\nours-0.1.dist-info/METADATA,sha256=a,1\n",
                "Name: ours\nRequires-Dist: wide-cloud\n",
            ),
        ] {
            let folder = site.join(account);
            fs::create_dir_all(&folder).expect("writable");
            fs::write(folder.join("RECORD"), record).expect("writable");
            fs::write(folder.join("METADATA"), metadata).expect("writable");
        }
        let repo = |locks: &[&str]| Repo {
            lockfiles: locks.iter().map(PathBuf::from).collect(),
            ..Repo::default()
        };
        let answering = |names: &[&str]| -> BTreeSet<String> {
            names.iter().map(|name| name.to_string()).collect()
        };

        let installs = Installs::read(
            &home,
            &root,
            &repo(&["system/uv.lock", "web/pnpm-lock.yaml"]),
        );
        assert_eq!(installs.of_module("tok"), answering(&["tokens-kit"]));
        assert_eq!(
            installs.of_module("tok.reading.deep"),
            answering(&["tokens-kit"]),
            "a name a module holds is its module's"
        );
        assert_eq!(installs.of_module("tok._fast"), answering(&["tokens-kit"]));
        assert_eq!(
            (
                installs.of_module("wide.cloud.store"),
                installs.of_module("wide.wire.message")
            ),
            (answering(&["wide-cloud"]), answering(&["wide-wire"])),
            "a first name several share names none of them; the module does, \
             and a package installed where it is written pulls nothing"
        );
        assert_eq!(
            installs.of_module("wirelib"),
            answering(&["wire", "wire-pure"]),
            "one installing no file of its own answers for what it requires, and no further"
        );
        assert_eq!(installs.of_program("tok-mint"), answering(&["tokens-kit"]));
        assert_eq!(
            (
                installs.of_module("yaml.nodes"),
                installs.of_module("tok_absent"),
                installs.of_program("protoc-gen-mypy"),
                installs.of_program("tok-absent"),
            ),
            (
                answering(&["pyyaml"]),
                answering(&["tok-absent"]),
                answering(&["mypy-protobuf"]),
                answering(&["tok-absent"]),
            ),
            "what no environment holds is the pack's record's to name, or goes by its own name"
        );

        let unprepared = Installs::read(&home, &root, &repo(&["uv.lock"]));
        assert_eq!(
            unprepared.of_module("tok"),
            answering(&["tok"]),
            "before its environment is prepared, a lock says nothing"
        );
        let _ = fs::remove_dir_all(&made);
    }
}
