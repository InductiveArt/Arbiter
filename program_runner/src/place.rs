use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

// The word standing for the folder holding the repository.
pub const REPOSITORY: &str = "{repository}";

// The word standing for arbiter's home.
pub const HOME: &str = "{home}";

// Where a repository stands on one machine: the folder holding it, arbiter's
// home, and each folder the home keeps for an environment of it, by the word
// standing for that folder. What is told of a repository apart from any
// machine names a folder by its path from the repository or by one of these
// words, and reads the same in every copy of the repository; the place gives
// each its path here.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub repository: PathBuf,
    pub home: PathBuf,
    pub environments: BTreeMap<String, PathBuf>,
}

impl Place {
    // The word standing for the folder the home keeps for the language's
    // environment, prepared from the lock in the folder told from the
    // repository.
    pub fn environment(language: &str, folder: &Path) -> String {
        format!("{{environment {language} {}}}", folder.display())
    }

    // A folder told from the repository, by its path here.
    pub fn at(&self, folder: &Path) -> PathBuf {
        self.repository.join(folder)
    }

    // Each folder told from a word, by its path here.
    pub fn folders(&self, told: &[String]) -> Vec<PathBuf> {
        told.iter()
            .map(|folder| PathBuf::from(self.given(folder)))
            .collect()
    }

    // The text with each word given the path of the folder it stands for.
    pub fn given(&self, text: &str) -> String {
        let mut given = text
            .replace(REPOSITORY, &self.repository.to_string_lossy())
            .replace(HOME, &self.home.to_string_lossy());
        for (word, folder) in &self.environments {
            given = given.replace(word, &folder.to_string_lossy());
        }
        given
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::path::PathBuf;

    use super::Place;

    #[test]
    fn a_text_is_given_the_path_of_each_folder_its_words_stand_for() {
        let kept = Place::environment("python", Path::new("services"));
        let place = Place {
            repository: PathBuf::from("/checkout"),
            home: PathBuf::from("/home/.arbiter"),
            environments: [(kept.clone(), PathBuf::from("/home/.arbiter/environments/7"))].into(),
        };

        assert_eq!(place.at(Path::new("web")), Path::new("/checkout/web"));
        assert_eq!(place.at(Path::new("")), Path::new("/checkout"));
        assert_eq!(
            place.given(&format!("{{repository}}/web:{kept}/bin:{{home}}/cache")),
            "/checkout/web:/home/.arbiter/environments/7/bin:/home/.arbiter/cache"
        );
        assert_eq!(
            place.given(&Place::environment("python", Path::new("web"))),
            "{environment python web}",
            "a word of an environment not prepared here stands as written"
        );
        assert_eq!(place.given("plain"), "plain");
    }
}
