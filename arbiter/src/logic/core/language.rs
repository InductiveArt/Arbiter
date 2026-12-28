use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;

use crate::domain::finding::Finding;
use crate::logic::core::drift::Drift;
use crate::logic::core::drift::DriftCheck;
use crate::logic::core::git::locked_version;
use crate::logic::core::reference::Reference;
use crate::logic::core::repository::Repo;
use crate::logic::core::stance::Stances;
use crate::logic::core::trees::Shape;
use program_runner::file::File;

// What a language is and does, with no state: the files it handles, the
// manifest and lockfiles of its ecosystem, its stance on each rule, and the
// work it does on a repository without reading it into the graph.
pub trait Language {
    fn label(&self) -> &'static str;

    fn handles(&self, name: &str) -> bool;

    // The manifest file marking a folder as a unit of this language.
    fn manifest(&self) -> Option<&'static str> {
        None
    }

    // The adapter: the tools that hold a unit of this language to the bar, as TOML.
    fn adapter(&self) -> Option<&'static str> {
        None
    }

    // Configuration files the adapter's tools read, carried by the pack so the bar is
    // the pack's, never a tool's default. A command reaches them where {pack} says.
    fn configs(&self) -> &'static [(&'static str, &'static str)] {
        &[]
    }

    // This pack's stance on every rule a pack holds or declines.
    fn stances(&self) -> &'static Stances;

    // Repairs the pack's own findings in place before the tools run; each note
    // names one file rewritten. Only a fixing run calls it.
    fn mend(&self, root: &Path, repo: &Repo) -> Vec<String> {
        let _ = (root, repo);
        Vec::new()
    }

    // Holds the unit's declared environment to the pack's bar; None where no
    // bar exists yet. Settings may add, never lower: each finding names one
    // dial unset or lowered, placed at the config file home names; a note
    // tells machine trouble the tools will also hit.
    fn dials(&self, home: &Path, folder: &Path) -> Option<(Vec<Finding>, Vec<String>)> {
        let _ = (home, folder);
        None
    }

    // The machine's own executables the pack's checks stand on; a missing one is
    // a broken machine, never a finding.
    fn axioms(&self) -> &'static [&'static str] {
        &[]
    }

    // Each third party's license, read from what the ecosystem materialized, as
    // (place, package, license); a pack with nothing readable answers nothing.
    fn licenses(&self, root: &Path, repo: &Repo) -> Vec<(PathBuf, String, String)> {
        let _ = (root, repo);
        Vec::new()
    }

    // The lockfiles recording what the ecosystem resolved, for holding versions
    // to one; an ecosystem with several lock formats names each.
    fn lockfiles(&self) -> &'static [&'static str] {
        &[]
    }

    // The (name, version) pairs one of the pack's lockfiles records; TOML
    // [[package]] entries are the common shape, so they are the default reading.
    fn locked(&self, name: &str, text: &str) -> Vec<(String, String)> {
        let _ = name;
        toml_locked(text)
    }

    // The epoch a locked version belongs to: versions of one epoch are one
    // third party and converge, and two epochs are two third parties the
    // ecosystem builds side by side. One epoch holds every version unless the
    // ecosystem says otherwise.
    fn epoch(&self, version: &str) -> String {
        let _ = version;
        String::new()
    }

    // Folders holding only the ecosystem's build output, which are never read.
    fn outputs(&self) -> &'static [&'static str] {
        &[]
    }

    // The files the ecosystem's programs look for by name in each folder
    // from the one they are started in upward, each by its path from such a
    // folder: a result stands on every one found above its unit.
    fn settings(&self) -> &'static [&'static str] {
        &[]
    }

    // Whether a file of this name is read for what it uses and judged by
    // nothing, whoever wrote it.
    fn unjudged(&self, name: &str) -> bool {
        let _ = name;
        false
    }

    // The programs telling whether the unit drifted from what it is held to:
    // its generated code from its contracts, or its contracts from the image
    // the user signed. The unit's own cone digests its own files and every
    // lockfile, for a program reading more than its contracts. A note tells a
    // check that cannot be planned yet, and a unit the language holds to
    // nothing returns nothing. Nothing is run here.
    fn drift_checks(
        &self,
        root: &Path,
        folder: &Path,
        own_cone: &str,
        notes: &mut Vec<String>,
    ) -> Vec<DriftCheck> {
        let _ = (root, folder, own_cone, notes);
        Vec::new()
    }

    // How the generated code a unit's drift check holds differs from the
    // files its program staged, each by its path from the listed folder and
    // the digest of its content, given every file the listed folder lists;
    // nothing is rewritten.
    fn drift(&self, staged: &[File], listed: &HashSet<&Path>, root: &Path, folder: &Path) -> Drift {
        let _ = (staged, listed, root, folder);
        Drift {
            problems: Vec::new(),
            orphans: Vec::new(),
        }
    }

    // The folders the language's drift checks hold the generated code of,
    // by their paths from the root: a file a generator wrote there is held
    // to what is generated now, and one written anywhere else is a
    // generator's on its mark's word alone.
    fn generated_into(&self, root: &Path, repo: &Repo) -> Vec<PathBuf> {
        let _ = (root, repo);
        Vec::new()
    }

    // The references `arbiter ledger sign` records through a program, one for
    // each unit the language keeps one of. Nothing is run here.
    fn references(&self, root: &Path, repo: &Repo) -> Vec<Reference> {
        let _ = (root, repo);
        Vec::new()
    }

    // The function-grain shapes of one file, feeding the clone measure; a pack
    // with no function grammar answers nothing.
    fn shapes(&self, file: &Path, source: &str) -> Vec<Shape> {
        let _ = (file, source);
        Vec::new()
    }

    // Every word of the commands a unit runs that the language's own files
    // state, by unit.
    fn commands(&self, root: &Path, repo: &Repo) -> BTreeMap<usize, BTreeSet<String>> {
        let _ = (root, repo);
        BTreeMap::new()
    }

    // Files whose symbols live by being named from outside the repository.
    fn roots(&self, root: &Path, repo: &Repo) -> Vec<PathBuf> {
        let _ = (root, repo);
        Vec::new()
    }

    // The conventions of the libraries the pack knows, as TOML: under each
    // library's name, the packages that declare it and the files it reads
    // unnamed, which are roots in a unit declaring it.
    fn conventions(&self) -> &'static str {
        ""
    }

    // The packages each unit's own manifest declares, by unit.
    fn declared(&self, root: &Path, repo: &Repo) -> HashMap<usize, HashSet<String>> {
        let _ = (root, repo);
        HashMap::new()
    }
}

// The folders the languages keep settings in: the first name of each setting
// told with a folder, which a listing reads though a dot leads it.
pub fn settings_folders(languages: &[&dyn Language]) -> Vec<&'static str> {
    languages
        .iter()
        .flat_map(|language| language.settings().iter())
        .filter_map(|setting| setting.split_once('/'))
        .map(|(folder, _)| folder)
        .collect()
}

// The packages the adapter itself pins and runs: a unit never declares the
// pack's toolchain, and a unit-written version would not even be the one run.
pub fn pinned(adapter: &str) -> HashSet<String> {
    let mut provided = HashSet::new();
    let tokens = adapter.split(|c: char| c.is_whitespace() || matches!(c, '"' | ',' | '[' | ']'));
    for raw in tokens {
        let token = raw.trim_start_matches("--package=");
        let (name, version) = match token.split_once("==") {
            Some(parts) => parts,
            None => match token.rfind('@') {
                Some(at) if at > 0 => (&token[..at], &token[at + 1..]),
                _ => continue,
            },
        };
        if !name.is_empty() && version.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            provided.insert(name.to_string());
        }
    }
    provided
}

// The (name, version) pairs of a lockfile's TOML [[package]] entries. A
// package locked from git carries its commit beside its version, one number
// at two commits being two things; the source is a table where uv writes
// it and a string where cargo does.
pub fn toml_locked(text: &str) -> Vec<(String, String)> {
    let Ok(parsed) = text.parse::<toml::Value>() else {
        return Vec::new();
    };
    let Some(packages) = parsed.get("package").and_then(toml::Value::as_array) else {
        return Vec::new();
    };
    packages
        .iter()
        .filter_map(|entry| {
            let name = entry.get("name")?.as_str()?;
            let version = entry.get("version")?.as_str()?;
            let source = entry
                .get("source")
                .and_then(|source| source.get("git").or(Some(source)))
                .and_then(toml::Value::as_str);
            Some((name.to_string(), locked_version(version, source)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::toml_locked;

    #[test]
    fn a_package_locked_from_git_is_told_by_its_commit_beside_its_version() {
        let commit = "621e4974ca25ce531773def586ba3ed8e736b3fc";
        let lock = format!(
            "[[package]]\n\
             name = \"indexed\"\n\
             version = \"0.6\"\n\
             source = {{ registry = \"https://example.com/simple\" }}\n\n\
             [[package]]\n\
             name = \"tabled\"\n\
             version = \"4.0.0\"\n\
             source = {{ git = \"https://example.com/demo/tabled?rev=main#{commit}\" }}\n\n\
             [[package]]\n\
             name = \"worded\"\n\
             version = \"1.0.19\"\n\
             source = \"git+https://example.com/demo/worded?rev=main#{commit}\"\n\n\
             [[package]]\n\
             name = \"crated\"\n\
             version = \"2.0.1\"\n\
             source = \"registry+https://example.com/index\"\n"
        );
        assert_eq!(
            toml_locked(&lock),
            [
                ("indexed".to_string(), "0.6".to_string()),
                ("tabled".to_string(), format!("4.0.0+{commit}")),
                ("worded".to_string(), format!("1.0.19+{commit}")),
                ("crated".to_string(), "2.0.1".to_string()),
            ],
            "two commits of one version are two things, in the lock uv writes and in cargo's"
        );
    }
}
