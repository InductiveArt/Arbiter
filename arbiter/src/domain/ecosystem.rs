use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;

// A language with the tools around it, as its record declares it: the name it
// goes by, the file whose presence in a folder makes that folder one of its
// units, how to tell such a file that only lists members, the programs it
// pins, the tools its units are run through, in the order written, and how a
// lock prepares the environment a tool may need.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ecosystem {
    pub name: String,
    pub marker: String,
    pub members_only: Option<MembersOnly>,
    // A record writes each as one `pin` entry.
    #[serde(default, alias = "pin")]
    pub pins: Vec<Pin>,
    // A record writes each tool as one `check` entry.
    #[serde(default, alias = "check")]
    pub tools: Vec<Tool>,
    // A record writes each as one `environment` entry.
    #[serde(default, alias = "environment")]
    pub environments: Vec<Environment>,
    // Never written in the record: the files sit beside it.
    #[serde(default)]
    pub configs: Vec<Config>,
}

// A marker only lists member units, holding no code of its own, when it has
// every key named first and none named after. A key inside a table is
// written by its path, with dots.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MembersOnly {
    pub has: Vec<String>,
    pub lacks: Vec<String>,
}

// A program started at one version, written once in its record: the name a
// check calls it by, as the word `{name}`, and the words starting it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pin {
    pub name: String,
    pub start: Vec<String>,
}

// One program a unit is run through, as the words that start it, the words
// that repair what it finds when it can, how what it prints is read into
// findings when it is, whether it runs in the unit's prepared environment,
// whether it is the run of the unit's tests, and the words added to its run
// for a unit stating how many workers run its tests, when it takes any. A
// word holding `{pack}` is given the folder the config files are written
// to, and one of the added words holding `{workers}` the number stated.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tool {
    #[serde(rename = "tool")]
    pub name: String,
    pub run: Vec<String>,
    pub fix: Option<Vec<String>>,
    pub findings: Option<FindingsReading>,
    #[serde(default)]
    pub prepared: bool,
    #[serde(default)]
    pub runs_tests: bool,
    pub workers: Option<Vec<String>>,
}

// How the environment a unit's tools run in is prepared from a lock: the lock
// file naming it, found in the unit's folder or the nearest above, the words
// preparing it there, where it then lives, where it links the programs of the
// packages it holds, and the variables a program run in it is handed. A word
// holding `{environment}` is given the folder arbiter's home keeps for it, and
// one holding `{home}` arbiter's home.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Environment {
    pub lock: String,
    pub prepare: Vec<String>,
    pub folder: String,
    pub programs: String,
    #[serde(default)]
    pub variables: BTreeMap<String, String>,
}

// The reader of what a tool's run prints, and the words printing the root
// the paths it prints run from, when that is not the folder the tool is run
// in. A word holding `{pack}` is given the config folder here too.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FindingsReading {
    pub reader: Reader,
    pub root: Option<Vec<String>>,
}

// A format of output arbiter reads into findings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reader {
    // The JSON lines cargo prints with `--message-format=json`, and the root
    // as `cargo locate-project --message-format json` prints it.
    CargoJson,
    // The workflow commands GitHub reads annotations from, one a line, each
    // file whole or from the folder the tool ran in, so no root is read.
    GithubAnnotations,
}

// The word of a config standing for one file a generator wrote.
const GENERATED: &str = "{generated}";

// The word of a tool standing for the number of workers a unit states.
pub const WORKERS: &str = "{workers}";

// A file the tools of an ecosystem read their settings from. A line of it
// holding `{generated}` is written once for each file a generator wrote in
// the unit the tool runs in, a glob matching that file alone in the word's
// place: a tool leaves a generated file out because the file says what it
// is, never for its name or its folder.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Config {
    pub name: String,
    pub content: String,
}

impl Config {
    // Whether a line of the config stands for the generated files.
    pub fn names_generated(&self) -> bool {
        self.content.contains(GENERATED)
    }

    // The config as the tools of one unit read it, the files given by their
    // absolute paths.
    pub fn naming(&self, generated: &[PathBuf]) -> Config {
        let mut content = String::new();
        for line in self.content.split_inclusive('\n') {
            if line.contains(GENERATED) {
                for file in generated {
                    content.push_str(&line.replace(GENERATED, &alone(file)));
                }
            } else {
                content.push_str(line);
            }
        }
        Config {
            name: self.name.clone(),
            content,
        }
    }
}

// The glob matching one path alone, as a quoted string of a config holds it:
// each character a glob reads as more than itself is escaped for the glob,
// then each a quoted string does for the string.
fn alone(file: &Path) -> String {
    let mut glob = String::new();
    for character in file.to_string_lossy().chars() {
        match character {
            '*' | '?' | '[' | ']' | '{' | '}' => glob.push_str("\\\\"),
            '\\' => glob.push_str("\\\\\\"),
            '"' => glob.push('\\'),
            _ => {}
        }
        glob.push(character);
    }
    glob
}

impl Ecosystem {
    // The ecosystem a record declares, each word of a check that names a pin
    // read as the words starting it, so nothing after the record knows a pin
    // from a program written out.
    pub fn read(record: &str) -> Result<Ecosystem, toml::de::Error> {
        let mut ecosystem: Ecosystem = toml::from_str(record)?;
        let pins = ecosystem.pins.clone();
        let started = |words: &mut Vec<String>| {
            *words = words
                .iter()
                .flat_map(|word| {
                    pins.iter()
                        .find(|pin| *word == format!("{{{}}}", pin.name))
                        .map_or_else(|| vec![word.clone()], |pin| pin.start.clone())
                })
                .collect();
        };
        for tool in &mut ecosystem.tools {
            started(&mut tool.run);
            tool.fix.iter_mut().for_each(&started);
            tool.workers.iter_mut().for_each(&started);
            tool.findings
                .iter_mut()
                .filter_map(|reading| reading.root.as_mut())
                .for_each(&started);
        }
        Ok(ecosystem)
    }
}

impl MembersOnly {
    pub fn fits(&self, marker: &Value) -> bool {
        self.has.iter().all(|key| holds(marker, key))
            && !self.lacks.iter().any(|key| holds(marker, key))
    }
}

fn holds(document: &Value, key: &str) -> bool {
    key.split('.')
        .try_fold(document, |at, name| at.get(name))
        .is_some()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::json;

    use super::Config;
    use super::Ecosystem;
    use super::FindingsReading;
    use super::MembersOnly;
    use super::Pin;
    use super::Reader;
    use super::Tool;

    fn rule(has: &[&str], lacks: &[&str]) -> MembersOnly {
        MembersOnly {
            has: has.iter().map(|key| key.to_string()).collect(),
            lacks: lacks.iter().map(|key| key.to_string()).collect(),
        }
    }

    #[test]
    fn a_config_line_standing_for_the_generated_files_is_written_once_for_each_as_a_glob_matching_it_alone(
    ) {
        let config = Config {
            name: "tool.toml".to_string(),
            content: "exclude = [\n  \"kept\",\n  \"!{generated}\",\n]\nwidth = 100\n".to_string(),
        };
        assert!(config.names_generated());
        let generated = [
            "/repository/app/src/made.py",
            "/repository/app/src/[id]/a{b}/w?y*.py",
            "/repository/app/src/q\"t\\s.py",
        ]
        .map(PathBuf::from);

        let named = config.naming(&generated);

        assert_eq!(named.name, "tool.toml");
        let read: toml::Value = toml::from_str(&named.content).expect("the config still reads");
        let globs: Vec<&str> = read["exclude"]
            .as_array()
            .expect("the list stays one")
            .iter()
            .filter_map(toml::Value::as_str)
            .collect();
        assert_eq!(
            globs,
            [
                "kept",
                "!/repository/app/src/made.py",
                r"!/repository/app/src/\[id\]/a\{b\}/w\?y\*.py",
                r#"!/repository/app/src/q"t\\s.py"#,
            ],
            "what a glob reads as more than itself is escaped, a quote for the string alone"
        );
        assert_eq!(read["width"].as_integer(), Some(100));
        assert_eq!(
            config.naming(&[]).content,
            "exclude = [\n  \"kept\",\n]\nwidth = 100\n",
            "a unit holding no generated file is handed the line for none"
        );
        let plain = Config {
            name: "plain.toml".to_string(),
            content: "width = 100\n".to_string(),
        };
        assert!(!plain.names_generated());
        assert_eq!(plain.naming(&generated), plain);
    }

    #[test]
    fn a_record_reads_as_an_ecosystem_with_each_check_entry_one_of_its_tools() {
        let record = "name = \"rust\"\nmarker = \"Cargo.toml\"\n\
                      [members_only]\nhas = [\"workspace\"]\nlacks = [\"package\"]\n\
                      [[check]]\ntool = \"format_rust\"\n\
                      run = [\"cargo\", \"fmt\", \"--check\"]\nfix = [\"cargo\", \"fmt\"]\n\
                      workers = [\"--jobs\", \"{workers}\"]\n";
        let read: Ecosystem = toml::from_str(record).expect("the record is read");
        assert_eq!(
            read,
            Ecosystem {
                name: "rust".to_string(),
                marker: "Cargo.toml".to_string(),
                members_only: Some(rule(&["workspace"], &["package"])),
                tools: vec![Tool {
                    name: "format_rust".to_string(),
                    run: vec![
                        "cargo".to_string(),
                        "fmt".to_string(),
                        "--check".to_string()
                    ],
                    fix: Some(vec!["cargo".to_string(), "fmt".to_string()]),
                    findings: None,
                    prepared: false,
                    runs_tests: false,
                    workers: Some(vec!["--jobs".to_string(), "{workers}".to_string()]),
                }],
                pins: Vec::new(),
                environments: Vec::new(),
                configs: Vec::new(),
            }
        );
    }

    #[test]
    fn a_word_naming_a_pin_is_read_as_the_words_starting_it_wherever_a_check_writes_it() {
        let record = "name = \"x\"\nmarker = \"x.toml\"\n\
                      [[pin]]\nname = \"lint\"\nstart = [\"fetch\", \"lint@1.2\"]\n\
                      [[check]]\ntool = \"lint_x\"\n\
                      run = [\"{lint}\", \"check\", \"{pack}\"]\n\
                      fix = [\"{lint}\", \"--fix\"]\n\
                      findings = { reader = \"cargo_json\", root = [\"{lint}\", \"root\"] }\n";
        let read = Ecosystem::read(record).expect("the record is read");
        assert_eq!(
            read.pins,
            [Pin {
                name: "lint".to_string(),
                start: vec!["fetch".to_string(), "lint@1.2".to_string()],
            }]
        );
        let tool = &read.tools[0];
        assert_eq!(tool.run, ["fetch", "lint@1.2", "check", "{pack}"]);
        assert_eq!(
            tool.fix.as_deref(),
            Some(&["fetch", "lint@1.2", "--fix"].map(String::from)[..])
        );
        assert_eq!(
            tool.findings
                .as_ref()
                .and_then(|reading| reading.root.as_deref()),
            Some(&["fetch", "lint@1.2", "root"].map(String::from)[..]),
            "a word in braces naming no pin is left as written"
        );
    }

    #[test]
    fn a_check_entry_may_name_the_reader_of_what_its_run_prints_and_its_root() {
        let record = "name = \"rust\"\nmarker = \"Cargo.toml\"\n\
                      [[check]]\ntool = \"lint_rust\"\n\
                      run = [\"cargo\", \"clippy\", \"--message-format=json\"]\n\
                      findings = { reader = \"cargo_json\", \
                      root = [\"cargo\", \"locate-project\"] }\n";
        let read: Ecosystem = toml::from_str(record).expect("the record is read");
        assert_eq!(
            read.tools[0].findings,
            Some(FindingsReading {
                reader: Reader::CargoJson,
                root: Some(vec!["cargo".to_string(), "locate-project".to_string()]),
            })
        );
    }

    #[test]
    fn a_reading_may_leave_its_root_out() {
        let record = "name = \"x\"\nmarker = \"x.toml\"\n[[check]]\ntool = \"lint_x\"\n\
                      run = [\"x\"]\nfindings = { reader = \"cargo_json\" }\n";
        let read: Ecosystem = toml::from_str(record).expect("the record is read");
        assert_eq!(
            read.tools[0].findings.as_ref().map(|reading| &reading.root),
            Some(&None)
        );
    }

    #[test]
    fn a_reader_arbiter_does_not_have_does_not_read() {
        let record = "name = \"x\"\nmarker = \"x.toml\"\n[[check]]\ntool = \"lint_x\"\n\
                      run = [\"x\"]\nfindings = { reader = \"x_json\" }\n";
        let refused = toml::from_str::<Ecosystem>(record).expect_err("no such reader");
        assert!(
            refused.message().contains("x_json"),
            "the refusal names the reader: {}",
            refused.message()
        );
    }

    #[test]
    fn a_check_entry_naming_no_tool_does_not_read() {
        let record = "name = \"x\"\nmarker = \"x.toml\"\n[[check]]\nrun = [\"x\"]\n";
        let refused = toml::from_str::<Ecosystem>(record).expect_err("the entry names no tool");
        assert!(
            refused.message().contains("tool"),
            "the refusal names what is missing: {}",
            refused.message()
        );
    }

    #[test]
    fn the_ecosystems_written_for_a_run_read_back_equal() {
        let ecosystems = vec![Ecosystem {
            name: "python".to_string(),
            marker: "pyproject.toml".to_string(),
            tools: vec![Tool {
                name: "lint_python".to_string(),
                run: vec!["ruff".to_string(), "check".to_string()],
                ..Tool::default()
            }],
            configs: vec![Config {
                name: "ruff.toml".to_string(),
                content: "line-length = 100\n".to_string(),
            }],
            ..Ecosystem::default()
        }];
        let written = serde_json::to_vec(&ecosystems).expect("the ecosystems encode");
        let back: Vec<Ecosystem> = serde_json::from_slice(&written).expect("the ecosystems decode");
        assert_eq!(back, ecosystems);
    }

    #[test]
    fn a_rule_fits_a_marker_holding_every_key_it_asks_for_and_none_it_bars() {
        let rule = rule(&["workspace"], &["package"]);
        assert!(rule.fits(&json!({"workspace": {"members": ["a"]}})));
        assert!(
            !rule.fits(&json!({"workspace": {}, "package": {"name": "a"}})),
            "a barred key is held"
        );
        assert!(
            !rule.fits(&json!({"package": {"name": "a"}})),
            "the key asked for is missing"
        );
        assert!(!rule.fits(&json!({})));
    }

    #[test]
    fn a_rule_barring_nothing_asks_only_for_its_keys() {
        let rule = rule(&["modules"], &[]);
        assert!(rule.fits(&json!({"modules": [], "package": {}})));
        assert!(!rule.fits(&json!({"package": {}})));
    }

    #[test]
    fn a_key_inside_a_table_is_reached_by_its_path() {
        let rule = rule(&["tool.uv.workspace"], &["project"]);
        assert!(rule.fits(&json!({"tool": {"uv": {"workspace": {"members": []}}}})));
        assert!(!rule.fits(&json!({"tool": {"uv": {"sources": {}}}})));
        assert!(
            !rule.fits(&json!({"tool": "uv"})),
            "a value that is no table holds no key"
        );
        assert!(
            !rule.fits(&json!({"tool.uv.workspace": {}})),
            "one key spelled with dots is another key"
        );
    }
}
