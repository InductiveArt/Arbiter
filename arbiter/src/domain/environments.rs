use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

use crate::domain::check_outcome::CheckOutcome;

// Every environment the repository's locks prepared before it was judged.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Environments {
    pub prepared: Vec<Prepared>,
}

// One environment as a lock prepared it: the language, the folder holding the
// lock, each unit it serves, the variables a program run in it is handed, and
// how its preparation ended, told like any check.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prepared {
    pub language: String,
    pub folder: PathBuf,
    pub units: Vec<PathBuf>,
    pub variables: BTreeMap<String, String>,
    pub outcome: CheckOutcome,
}

impl Environments {
    // The environment serving the unit in the language, when a lock prepared one.
    pub fn serving(&self, language: &str, unit: &Path) -> Option<&Prepared> {
        self.prepared.iter().find(|prepared| {
            prepared.language == language && prepared.units.iter().any(|served| served == unit)
        })
    }

    // The variables of each environment prepared from a lock in the folder
    // or above it, the nearest lock winning a name: what a program started
    // there is handed when it starts programs of other languages, which
    // then run where their packages are already installed.
    pub fn around(&self, folder: &Path) -> BTreeMap<String, String> {
        let mut above: Vec<&Prepared> = self
            .prepared
            .iter()
            .filter(|prepared| folder.starts_with(&prepared.folder))
            .collect();
        above.sort_by_key(|prepared| prepared.folder.components().count());
        above
            .into_iter()
            .flat_map(|prepared| prepared.variables.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::Path;
    use std::path::PathBuf;

    use super::Environments;
    use super::Prepared;
    use crate::domain::check_outcome::CheckOutcome;

    fn prepared(language: &str, folder: &str, variables: &[(&str, &str)]) -> Prepared {
        Prepared {
            language: language.to_string(),
            folder: PathBuf::from(folder),
            units: Vec::new(),
            variables: variables
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect(),
            outcome: CheckOutcome {
                check: format!("prepare_{language}"),
                unit: PathBuf::from(folder),
                language: language.to_string(),
                passed: true,
                seconds: 0.0,
                output: String::new(),
                warm: false,
                set_up: false,
            },
        }
    }

    #[test]
    fn a_folder_is_handed_the_variables_of_each_environment_above_it_the_nearest_winning() {
        let environments = Environments {
            prepared: vec![
                prepared("python", "", &[("ENVIRONMENT", "root"), ("INDEX", "kept")]),
                prepared("python", "services", &[("ENVIRONMENT", "services")]),
                prepared("typescript", "web", &[("MODULES", "web")]),
            ],
        };
        let around =
            |folder: &str| -> BTreeMap<String, String> { environments.around(Path::new(folder)) };
        let handed = |variables: &[(&str, &str)]| -> BTreeMap<String, String> {
            variables
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect()
        };
        assert_eq!(
            around("services/api"),
            handed(&[("ENVIRONMENT", "services"), ("INDEX", "kept")])
        );
        assert_eq!(
            around("web"),
            handed(&[
                ("ENVIRONMENT", "root"),
                ("INDEX", "kept"),
                ("MODULES", "web")
            ])
        );
        assert_eq!(
            around(""),
            handed(&[("ENVIRONMENT", "root"), ("INDEX", "kept")])
        );
    }
}
