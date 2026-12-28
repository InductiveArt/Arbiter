use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

use crate::domain::check_outcome::CheckOutcome;
use program_runner::place::REPOSITORY;

// Every environment the repository's locks prepared before it was judged.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Environments {
    pub prepared: Vec<Prepared>,
}

// One environment as a lock prepared it, told apart from any machine: the
// language, the folder holding the lock, each unit it serves, the variables a
// program run in it is handed, where it links the programs of the packages
// it holds, by a path from a folder it serves or from the word standing for
// a folder of the machine's own, and how its preparation ended, told like
// any check. A unit no lock holds has no such place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prepared {
    pub language: String,
    pub folder: PathBuf,
    pub units: Vec<PathBuf>,
    pub variables: BTreeMap<String, String>,
    pub programs: Option<String>,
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
        self.above(folder)
            .into_iter()
            .flat_map(|prepared| prepared.variables.clone())
            .collect()
    }

    // The folders a program started in the folder finds programs in ahead
    // of the machine's own, each from the word standing for the repository
    // or for a folder of the machine's own: where each environment prepared
    // from a lock in the folder or above it links the programs of its
    // packages, at every folder from the one given up to the lock's, the
    // nearest first and each once. A package manager installing beside the
    // code links a program beside the unit standing on its package or
    // beside the lock, as it sees fit.
    pub fn ahead(&self, folder: &Path) -> Vec<String> {
        let mut ahead = Vec::new();
        for prepared in self.above(folder).into_iter().rev() {
            let Some(programs) = &prepared.programs else {
                continue;
            };
            let served = folder
                .ancestors()
                .take_while(|at| at.starts_with(&prepared.folder));
            for linked in served.map(|at| linked(at, programs)) {
                if !ahead.contains(&linked) {
                    ahead.push(linked);
                }
            }
        }
        ahead
    }

    // Whether every environment a lock in the folder or above it prepares
    // stands: where one does not, what it would hold is not there to find,
    // and its preparation says why.
    pub fn stand(&self, folder: &Path) -> bool {
        let above = self.above(folder);
        above.iter().all(|prepared| prepared.outcome.passed)
    }

    // Each environment prepared from a lock in the folder or above it, the
    // farthest lock first.
    fn above(&self, folder: &Path) -> Vec<&Prepared> {
        let mut above: Vec<&Prepared> = self
            .prepared
            .iter()
            .filter(|prepared| folder.starts_with(&prepared.folder))
            .collect();
        above.sort_by_key(|prepared| prepared.folder.components().count());
        above
    }
}

// Where an environment serving the folder links its programs: beside the
// folder, from the repository, unless a word already stands for a folder of
// the machine's own.
fn linked(served: &Path, programs: &str) -> String {
    if programs.starts_with('{') || Path::new(programs).is_absolute() {
        return programs.to_string();
    }
    let beside = Path::new(REPOSITORY).join(served).join(programs);
    // A folder is one however its path is written.
    let beside: PathBuf = beside.components().collect();
    beside.to_string_lossy().into_owned()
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
            programs: None,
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

    #[test]
    fn a_folder_finds_the_programs_of_each_environment_above_it_from_itself_up_to_the_lock() {
        let linking = |language: &str, folder: &str, programs: &str| Prepared {
            programs: Some(programs.to_string()),
            ..prepared(language, folder, &[])
        };
        let environments = Environments {
            prepared: vec![
                linking("python", "", "{environment python }/bin"),
                linking("typescript", "web", "modules/.bin"),
                prepared("typescript", "web/loose", &[]),
            ],
        };
        let ahead = |folder: &str| environments.ahead(Path::new(folder));
        assert_eq!(
            ahead("web/app/admin"),
            [
                "{repository}/web/app/admin/modules/.bin",
                "{repository}/web/app/modules/.bin",
                "{repository}/web/modules/.bin",
                "{environment python }/bin",
            ],
            "the nearest first, and one of the machine's own once whatever the folder"
        );
        assert_eq!(ahead("services"), ["{environment python }/bin"]);
        assert_eq!(
            ahead("web/."),
            ["{repository}/web/modules/.bin", "{environment python }/bin"],
            "a folder is one however its path is written"
        );
        assert_eq!(
            ahead("web/loose"),
            [
                "{repository}/web/loose/modules/.bin",
                "{repository}/web/modules/.bin",
                "{environment python }/bin",
            ],
            "a unit no lock holds links nothing of its own"
        );
    }
}
