use std::fs;
use std::path::Path;

use crate::domain::finding::Finding;
use crate::logic::core::repository::is_test;
use crate::logic::core::repository::Repo;
use crate::logic::packs::proto::generation::plugins;
use crate::logic::packs::proto::generation::GENERATION;

// Each plugin a generation config names on a registry's servers, at the line
// naming it: generating there sends the contracts away, and so does each
// check holding the generated code to them. A config on a test path is
// data for some test.
pub fn instances(root: &Path, repo: &Repo) -> Vec<Finding> {
    let mut findings = Vec::new();
    for file in &repo.files {
        if is_test(file) || file.file_name().is_none_or(|name| name != GENERATION) {
            continue;
        }
        let Ok(config) = fs::read_to_string(root.join(file)) else {
            continue;
        };
        for plugin in plugins(&config).into_iter().filter(|plugin| plugin.remote) {
            findings.push(Finding::integrity(
                file,
                plugin.line,
                "remote-generator",
                format!(
                    "{} generates on a registry's servers, which are sent the contracts; \
                     run a generator the repository holds",
                    plugin.named
                ),
            ));
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::env;
    use std::fs;
    use std::path::PathBuf;

    use super::instances;
    use crate::logic::core::repository::Repo;

    #[test]
    fn each_plugin_on_a_registry_s_servers_is_named_at_its_line_and_a_test_s_config_never() {
        let root = env::temp_dir().join(format!("arbiter-remote-generator-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let configs = [
            (
                "api/buf.gen.yaml",
                "version: v2\nplugins:\n  - remote: buf.build/bufbuild/es\n    out: gen\n  \
                 - local: [\"cargo\", \"run\"]\n    out: src\n",
            ),
            (
                "tests/fixture/buf.gen.yaml",
                "version: v2\nplugins:\n  - remote: buf.build/bufbuild/es\n",
            ),
        ];
        for (file, content) in configs {
            let path = root.join(file);
            fs::create_dir_all(path.parent().expect("a config sits in a folder"))
                .expect("the folder is made");
            fs::write(path, content).expect("the config is written");
        }
        let repo = Repo {
            units: Vec::new(),
            roots: BTreeSet::new(),
            files: configs
                .iter()
                .map(|(file, _)| PathBuf::from(file))
                .collect(),
            manifests: Vec::new(),
            lockfiles: Vec::new(),
            published: BTreeSet::new(),
            foreign: Vec::new(),
        };
        let told: Vec<(String, Option<u32>, String)> = instances(&root, &repo)
            .into_iter()
            .map(|finding| {
                (
                    finding.file.to_string_lossy().into_owned(),
                    finding.line,
                    finding.reason,
                )
            })
            .collect();
        assert_eq!(
            told,
            [(
                "api/buf.gen.yaml".to_string(),
                Some(3),
                "buf.build/bufbuild/es generates on a registry's servers, which are sent the \
                 contracts; run a generator the repository holds"
                    .to_string()
            )]
        );
        let _ = fs::remove_dir_all(&root);
    }
}
