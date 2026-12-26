use std::collections::BTreeMap;
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

use serde::Deserialize;

use crate::logic::core::home::home;
use crate::logic::core::sha256;

const RECORD: &str = include_str!("../../../packs/toolchains.toml");

// The variable a machine names more inherited variables in, apart by spaces.
const MORE: &str = "ARBITER_INHERITS";

#[derive(Deserialize)]
struct Record {
    inherited: Vec<String>,
    toolchain: Vec<Toolchain>,
}

// One toolchain arbiter provides: its name and pinned version, the programs
// it carries, where its archive is published and the folder inside the
// archive holding those programs, the words leading every start of a program
// it names, the variables every program of it is run with, and for each
// machine the archive's name and its published digest.
#[derive(Clone, Debug, Deserialize)]
pub struct Toolchain {
    pub name: String,
    pub version: String,
    pub programs: Vec<String>,
    url: String,
    root: String,
    bin: String,
    #[serde(default)]
    arguments: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    variables: BTreeMap<String, String>,
    targets: BTreeMap<String, Target>,
}

#[derive(Clone, Debug, Deserialize)]
struct Target {
    target: String,
    sha256: String,
}

fn record() -> Result<Record, String> {
    toml::from_str::<Record>(RECORD).map_err(|error| {
        format!("the built-in record packs/toolchains.toml does not read: {error}")
    })
}

// Every toolchain the built-in record declares.
pub fn toolchains() -> Result<Vec<Toolchain>, String> {
    record().map(|record| record.toolchain)
}

// The names this machine adds to those the record lets through.
pub fn machine_inherits() -> Vec<String> {
    env::var(MORE)
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

// Whether a variable is among the names, whole or by the start a star ends.
fn let_through(names: &[String], variable: &str) -> bool {
    names.iter().any(|name| match name.strip_suffix('*') {
        Some(start) => variable.starts_with(start),
        None => name == variable,
    })
}

// The program to start with nothing of the machine's environment but what
// the record and the machine let through, and the folders given ahead of
// the machine's own on its PATH.
fn apart(program: impl AsRef<OsStr>, ahead: &[PathBuf]) -> Result<Command, String> {
    let mut names = record()?.inherited;
    names.extend(machine_inherits());
    let mut command = Command::new(program);
    command
        .env_clear()
        .envs(env::vars_os().filter(|(variable, _)| {
            variable
                .to_str()
                .is_some_and(|variable| let_through(&names, variable))
        }));
    put_ahead(&mut command, ahead)?;
    Ok(command)
}

// The folders put ahead of what the command sees on its PATH, where it is
// found when named bare and where its children find theirs.
fn put_ahead(command: &mut Command, folders: &[PathBuf]) -> Result<(), String> {
    if folders.is_empty() {
        return Ok(());
    }
    let seen = command
        .get_envs()
        .find(|(name, _)| *name == "PATH")
        .and_then(|(_, value)| value)
        .map(OsStr::to_os_string)
        .unwrap_or_default();
    let path = env::join_paths(folders.iter().cloned().chain(env::split_paths(&seen)))
        .map_err(|error| format!("{folders:?} cannot stand on a PATH: {error}"))?;
    command.env("PATH", path);
    Ok(())
}

// The toolchain carrying the program, when arbiter provides it.
pub fn provider(program: &str) -> Result<Option<Toolchain>, String> {
    Ok(toolchains()?
        .into_iter()
        .find(|toolchain| toolchain.programs.iter().any(|carried| carried == program)))
}

// The program ready to start: from the toolchain carrying it, in arbiter's
// home; else the first of its name in the folders given, where the
// environments around the unit it runs for link their programs; else the
// machine's own. What it starts in turn finds programs in the same order.
pub fn command(program: &str, ahead: &[PathBuf]) -> Result<Command, String> {
    match provider(program)? {
        Some(toolchain) => toolchain.started(&home(), program, ahead),
        None => apart(program, ahead),
    }
}

// The command handed each program named that a toolchain carries, for what
// it starts in turn: a program a config of the repository names is then the
// one arbiter provides, on every machine, and never one the machine happens
// to hold. A program no toolchain carries stays the machine's own.
pub fn lend(command: &mut Command, programs: &[String]) -> Result<(), String> {
    let home = home();
    for program in programs {
        if let Some(toolchain) = provider(program)? {
            toolchain.lent(&home, command)?;
        }
    }
    Ok(())
}

// A word of the record with the home and its empty folder written in.
fn at_home(home: &Path, word: &str) -> String {
    word.replace("{empty}", &home.join("empty").to_string_lossy())
        .replace("{home}", &home.to_string_lossy())
}

impl Toolchain {
    // One of its programs ready to start: the toolchain unpacked into the
    // home first when it is not yet, the program led by the words the
    // toolchain gives it, an empty folder of the home made for a word naming
    // it, its folder ahead of the folders given and those ahead of the
    // machine's on the PATH its children see, and its variables set.
    pub fn started(
        &self,
        home: &Path,
        program: &str,
        ahead: &[PathBuf],
    ) -> Result<Command, String> {
        let empty = home.join("empty");
        let bin = self.provided(home)?;
        fs::create_dir_all(&empty)
            .map_err(|error| format!("{} could not be made: {error}", empty.display()))?;
        let mut command = apart(bin.join(program), ahead)?;
        if let Some(leading) = self.arguments.get(program) {
            command.args(leading.iter().map(|word| at_home(home, word)));
        }
        self.lent(home, &mut command)?;
        Ok(command)
    }

    // The toolchain handed to a command: unpacked into the home first when
    // it is not yet, its folder ahead on the PATH the command and its
    // children see, and its variables set.
    pub fn lent(&self, home: &Path, command: &mut Command) -> Result<(), String> {
        put_ahead(command, &[self.provided(home)?])?;
        for (name, value) in &self.variables {
            command.env(name, at_home(home, value));
        }
        Ok(())
    }

    // Whether the toolchain is already unpacked in the home.
    pub fn present(&self, home: &Path) -> bool {
        self.folder(home).is_dir()
    }

    // The folder its programs sit in, the toolchain unpacked there first when
    // it is not yet. An archive is unpacked beside the home's toolchains and
    // moved in whole, so a folder present is a toolchain complete, and two
    // runs unpacking at once leave one.
    pub fn provided(&self, home: &Path) -> Result<PathBuf, String> {
        let folder = self.folder(home);
        if !folder.is_dir() {
            let partial = home.join("toolchains").join(format!(
                ".{}-{}-{}",
                self.name,
                self.version,
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&partial);
            let unpacked = self.unpacked(&partial, &folder);
            let _ = fs::remove_dir_all(&partial);
            unpacked.map_err(|reason| {
                format!(
                    "{} {} could not be provided: {reason}",
                    self.name, self.version
                )
            })?;
        }
        Ok(folder.join(&self.bin))
    }

    fn folder(&self, home: &Path) -> PathBuf {
        home.join("toolchains")
            .join(format!("{}-{}", self.name, self.version))
    }

    // The archive for this machine fetched into the partial folder, held to
    // its published digest, unpacked there, and its root moved to the folder.
    fn unpacked(&self, partial: &Path, folder: &Path) -> Result<(), String> {
        let machine = format!("{}-{}", env::consts::OS, env::consts::ARCH);
        let target = self
            .targets
            .get(&machine)
            .ok_or_else(|| format!("no archive is published for {machine}"))?;
        let named = |text: &str| text.replace("{target}", &target.target);
        let url = named(&self.url);
        let unpacking = partial.join("unpacked");
        fs::create_dir_all(&unpacking)
            .map_err(|error| format!("{} could not be made: {error}", unpacking.display()))?;
        let archive = partial.join("archive.tar.gz");
        ran(Command::new("curl")
            .args(["--fail", "--silent", "--show-error", "--location"])
            .args(["--retry", "2", "--output"])
            .arg(&archive)
            .arg(&url))
        .map_err(|reason| format!("{url} could not be fetched: {reason}"))?;
        let bytes = fs::read(&archive).map_err(|error| format!("{url} was not kept: {error}"))?;
        let digest = sha256::hex(&bytes);
        if digest != target.sha256 {
            return Err(format!(
                "{url} is not what its publisher printed: its sha256 is {digest}, the record's {}",
                target.sha256
            ));
        }
        ran(Command::new("tar")
            .arg("-xzf")
            .arg(&archive)
            .arg("-C")
            .arg(&unpacking))
        .map_err(|reason| format!("{url} could not be unpacked: {reason}"))?;
        let root = unpacking.join(named(&self.root));
        match fs::rename(&root, folder) {
            Ok(()) => Ok(()),
            Err(_) if folder.is_dir() => Ok(()),
            Err(error) => Err(format!(
                "{} could not be moved to {}: {error}",
                root.display(),
                folder.display()
            )),
        }
    }
}

// The program run to its end, refused with what it printed unless it exited with 0.
fn ran(command: &mut Command) -> Result<(), String> {
    let program = command.get_program().to_string_lossy().to_string();
    let output = command
        .output()
        .map_err(|error| format!("{program} did not start: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::env;
    use std::fs;
    use std::process::Command;

    use super::command;
    use super::let_through;
    use super::provider;
    use super::toolchains;
    use super::Target;
    use super::Toolchain;
    use crate::logic::core::sha256;

    #[test]
    fn the_record_pins_each_toolchain_for_every_machine_by_a_published_digest() {
        let toolchains = toolchains().expect("the record reads");
        assert_eq!(
            toolchains
                .iter()
                .map(|toolchain| toolchain.name.as_str())
                .collect::<Vec<_>>(),
            ["uv", "node"]
        );
        for toolchain in &toolchains {
            assert_eq!(
                toolchain.targets.keys().collect::<Vec<_>>(),
                [
                    "linux-aarch64",
                    "linux-x86_64",
                    "macos-aarch64",
                    "macos-x86_64"
                ],
                "{} is published for every machine arbiter runs on",
                toolchain.name
            );
            for target in toolchain.targets.values() {
                assert!(
                    target.sha256.len() == 64
                        && target.sha256.chars().all(|c| c.is_ascii_hexdigit()),
                    "{} names a sha256 for {}",
                    toolchain.name,
                    target.target
                );
            }
            assert!(toolchain.url.starts_with("https://"));
        }
        assert_eq!(
            provider("uvx").expect("the record reads").map(|t| t.name),
            Some("uv".into())
        );
        assert_eq!(
            provider("npx").expect("the record reads").map(|t| t.name),
            Some("node".into())
        );
        assert!(provider("cargo").expect("the record reads").is_none());
    }

    // curl fetched each toolchain trusting the machine's certificate store,
    // so the store is good wherever a toolchain stands, and a machine whose
    // network answers under its organization's own root needs no setting.
    #[test]
    fn each_toolchain_trusts_the_certificates_the_machine_trusts() {
        let toolchains = toolchains().expect("the record reads");
        let set = |name: &str, variable: &str| {
            toolchains
                .iter()
                .find(|toolchain| toolchain.name == name)
                .and_then(|toolchain| toolchain.variables.get(variable))
                .map(String::as_str)
        };
        assert_eq!(set("uv", "UV_SYSTEM_CERTS"), Some("true"));
        assert_eq!(
            set("uv", "UV_NATIVE_TLS"),
            Some("true"),
            "the older name, which a machine has seen work where the newer did not"
        );
        assert_eq!(set("node", "NODE_USE_SYSTEM_CA"), Some("1"));
    }

    // The test binary itself is started by cargo with CARGO_PKG_NAME set, a
    // name the record never lets through, and with the machine's HOME.
    #[test]
    fn a_program_is_started_with_what_the_record_lets_through_of_the_machine_and_nothing_else() {
        let printed = command("sh", &[])
            .expect("the record reads")
            .args(["-c", "echo \"${CARGO_PKG_NAME-gone} ${HOME-gone}\""])
            .output()
            .expect("sh starts");
        assert_eq!(
            String::from_utf8_lossy(&printed.stdout),
            format!(
                "gone {}\n",
                env::var("HOME").expect("the machine has a home")
            )
        );
    }

    #[test]
    fn a_name_is_let_through_whole_or_by_the_start_a_star_ends() {
        let names = ["HOME".to_string(), "CARGO_NET_*".to_string()];
        assert!(let_through(&names, "HOME"));
        assert!(let_through(&names, "CARGO_NET_OFFLINE"));
        assert!(!let_through(&names, "HOMEBREW_PREFIX"));
        assert!(!let_through(&names, "CARGO_HOME"));
    }

    // A toolchain published as a local archive: provided once, held to its
    // digest, and a wrong digest leaves nothing behind.
    #[test]
    fn a_toolchain_is_unpacked_into_the_home_once_and_only_when_its_digest_holds() {
        let made = env::temp_dir().join(format!("arbiter-toolchain-{}", std::process::id()));
        let _ = fs::remove_dir_all(&made);
        let machine = format!("{}-{}", env::consts::OS, env::consts::ARCH);
        let published = made.join("published");
        fs::create_dir_all(published.join("hello-here/bin")).expect("the folder is writable");
        fs::write(published.join("hello-here/bin/hello"), "hi\n").expect("the folder is writable");
        let archive = made.join("hello.tar.gz");
        let packed = Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(&published)
            .arg("hello-here")
            .status()
            .expect("tar starts");
        assert!(packed.success());
        let digest = sha256::hex(&fs::read(&archive).expect("the archive is written"));
        let toolchain = |sha256: &str| Toolchain {
            name: "hello".to_string(),
            version: "1.0".to_string(),
            programs: vec!["hello".to_string()],
            arguments: BTreeMap::new(),
            url: format!("file://{}", made.join("hello.tar.gz").display()),
            root: "hello-{target}".to_string(),
            bin: "bin".to_string(),
            variables: BTreeMap::new(),
            targets: BTreeMap::from([(
                machine.clone(),
                Target {
                    target: "here".to_string(),
                    sha256: sha256.to_string(),
                },
            )]),
        };
        let home = made.join("home");

        let refused = toolchain(&"0".repeat(64)).provided(&home);
        assert!(
            refused
                .as_ref()
                .is_err_and(|reason| reason.contains("not what its publisher printed")),
            "{refused:?}"
        );
        assert!(!toolchain(&digest).present(&home));
        assert_eq!(
            fs::read_dir(home.join("toolchains"))
                .map(|entries| entries.count())
                .unwrap_or(0),
            0,
            "a refused archive leaves nothing in the home"
        );

        let bin = toolchain(&digest)
            .provided(&home)
            .expect("the archive holds");
        assert_eq!(bin, home.join("toolchains/hello-1.0/bin"));
        assert_eq!(
            fs::read_to_string(bin.join("hello")).ok().as_deref(),
            Some("hi\n")
        );
        fs::remove_file(&archive).expect("the archive is removable");
        assert_eq!(
            toolchain(&digest).provided(&home),
            Ok(bin.clone()),
            "a toolchain present is never fetched again"
        );

        let mut dressed = toolchain(&digest);
        dressed.arguments = BTreeMap::from([(
            "hello".to_string(),
            vec!["--prefix".to_string(), "{empty}".to_string()],
        )]);
        dressed.variables =
            BTreeMap::from([("HELLO_CACHE".to_string(), "{home}/cache".to_string())]);
        let linked = made.join("linked");
        let started = dressed
            .started(&home, "hello", std::slice::from_ref(&linked))
            .expect("the toolchain is present");
        assert_eq!(started.get_program(), bin.join("hello"));
        assert_eq!(
            started.get_args().collect::<Vec<_>>(),
            ["--prefix", &format!("{}/empty", home.display())]
        );
        assert!(
            home.join("empty").is_dir(),
            "the empty folder handed is made"
        );
        let envs: BTreeMap<String, Option<String>> = started
            .get_envs()
            .map(|(name, value)| {
                (
                    name.to_string_lossy().to_string(),
                    value.map(|value| value.to_string_lossy().to_string()),
                )
            })
            .collect();
        assert_eq!(
            envs["HELLO_CACHE"],
            Some(format!("{}/cache", home.display()))
        );
        assert!(
            envs["PATH"]
                .as_deref()
                .is_some_and(|path| path.starts_with(&format!(
                    "{}:{}:",
                    bin.display(),
                    linked.display()
                ))),
            "the toolchain's programs first, then those the folders given hold, then the machine's"
        );

        let mut other = Command::new("other");
        other.env("PATH", "/machine");
        dressed
            .lent(&home, &mut other)
            .expect("the toolchain is present");
        let handed = |name: &str| -> Option<String> {
            other
                .get_envs()
                .find(|(variable, _)| *variable == name)
                .and_then(|(_, value)| value)
                .map(|value| value.to_string_lossy().to_string())
        };
        assert_eq!(
            handed("PATH"),
            Some(format!("{}:/machine", bin.display())),
            "what the command starts in turn finds the toolchain's programs first"
        );
        assert_eq!(
            handed("HELLO_CACHE"),
            Some(format!("{}/cache", home.display()))
        );
        let _ = fs::remove_dir_all(&made);
    }
}
