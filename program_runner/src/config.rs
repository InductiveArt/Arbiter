use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

// The word of a config standing for one file a generator wrote.
const GENERATED: &str = "{generated}";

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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::Config;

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
}
