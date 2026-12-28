use task_runner::context::task_context::TaskContext;
use task_runner::declaration::task::Task;
use task_runner::record::task_failure::TaskFailure;

use crate::domain::ecosystem::Ecosystem;
use crate::logic::core::ecosystems::ecosystems;

pub fn load_ecosystems_task() -> Task {
    Task::new("load_ecosystems", |context: &mut TaskContext, (): ()| {
        load_and_count_ecosystems(context)
    })
    .line(
        "every ecosystem this binary was built with, as its record declares it: its unit \
         marker, its members-only rule, its tools and the config files they are pointed at",
    )
}

fn load_and_count_ecosystems(context: &mut TaskContext) -> Result<Vec<Ecosystem>, TaskFailure> {
    let ecosystems = load_ecosystems()?;
    let tools: usize = ecosystems
        .iter()
        .map(|ecosystem| ecosystem.tools.len())
        .sum();
    context.measure("ecosystems", ecosystems.len() as f64);
    context.measure("tools", tools as f64);
    Ok(ecosystems)
}

// Every ecosystem this binary was built with, in the order of their names.
pub fn load_ecosystems() -> Result<Vec<Ecosystem>, TaskFailure> {
    ecosystems(&crate::logic::packs::languages()).map_err(TaskFailure::from)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::collections::BTreeSet;
    use std::env;

    use task_runner::context::stop_token::StopToken;
    use task_runner::context::task_context::TaskContext;
    use task_runner::contract::RunId;
    use task_runner::contract::RunRecord;
    use task_runner::contract::TaskAttemptId;

    use super::load_and_count_ecosystems;
    use super::load_ecosystems;
    use super::load_ecosystems_task;
    use crate::domain::ecosystem::Reader;
    use program_runner::subprocess::PACK;

    #[test]
    fn every_record_built_in_loads_its_name_marker_and_rule_as_written() {
        let loaded = load_ecosystems().expect("the records are read");
        let told: Vec<(&str, &str, String)> = loaded
            .iter()
            .map(|ecosystem| {
                let rule = match &ecosystem.members_only {
                    None => "never".to_string(),
                    Some(rule) => format!(
                        "has {}; lacks {}",
                        rule.has.join(", "),
                        rule.lacks.join(", ")
                    ),
                };
                (ecosystem.name.as_str(), ecosystem.marker.as_str(), rule)
            })
            .collect();
        assert_eq!(
            told,
            [
                ("proto", "buf.yaml", "never".to_string()),
                (
                    "python",
                    "pyproject.toml",
                    "has tool.uv.workspace; lacks project".to_string()
                ),
                (
                    "rust",
                    "Cargo.toml",
                    "has workspace; lacks package".to_string()
                ),
                (
                    "typescript",
                    "package.json",
                    "has workspaces; lacks main, exports, bin".to_string()
                ),
            ]
        );
    }

    #[test]
    fn every_record_names_each_of_its_tools_in_the_order_written() {
        let loaded = load_ecosystems().expect("the records are read");
        let told: Vec<(&str, Vec<&str>)> = loaded
            .iter()
            .map(|ecosystem| {
                let tools = ecosystem
                    .tools
                    .iter()
                    .map(|tool| tool.name.as_str())
                    .collect();
                (ecosystem.name.as_str(), tools)
            })
            .collect();
        assert_eq!(
            told,
            [
                ("proto", vec!["format_proto", "lint_proto"]),
                (
                    "python",
                    vec![
                        "format_python",
                        "lint_python",
                        "check_python_types",
                        "test_python"
                    ]
                ),
                ("rust", vec!["format_rust", "lint_rust", "test_rust"]),
                (
                    "typescript",
                    vec![
                        "lint_typescript",
                        "check_typescript_types",
                        "test_typescript"
                    ]
                ),
            ]
        );
        assert_eq!(loaded[2].tools[0].run, ["cargo", "fmt", "--check"]);
    }

    #[test]
    fn every_record_carries_the_config_files_its_tools_are_pointed_at() {
        let loaded = load_ecosystems().expect("the records are read");
        let told: Vec<(&str, Vec<&str>)> = loaded
            .iter()
            .map(|ecosystem| {
                let configs = ecosystem
                    .configs
                    .iter()
                    .map(|config| config.name.as_str())
                    .collect();
                (ecosystem.name.as_str(), configs)
            })
            .collect();
        assert_eq!(
            told,
            [
                ("proto", Vec::new()),
                ("python", vec!["ruff.toml"]),
                ("rust", Vec::new()),
                ("typescript", vec!["biome.jsonc"]),
            ]
        );
        for ecosystem in &loaded {
            let pointed = ecosystem
                .tools
                .iter()
                .any(|tool| tool.run.iter().any(|word| word.contains(PACK)));
            assert_eq!(
                pointed,
                !ecosystem.configs.is_empty(),
                "{} points its tools at config files exactly when it carries some",
                ecosystem.name
            );
            assert!(ecosystem
                .configs
                .iter()
                .all(|config| !config.content.is_empty()));
        }
    }

    #[test]
    fn each_lint_has_its_findings_read_in_the_format_its_tool_prints() {
        let loaded = load_ecosystems().expect("the records are read");
        let read: Vec<(&str, Reader, Option<String>)> = loaded
            .iter()
            .flat_map(|ecosystem| ecosystem.tools.iter())
            .filter_map(|tool| {
                tool.findings.as_ref().map(|reading| {
                    (
                        tool.name.as_str(),
                        reading.reader,
                        reading.root.as_ref().map(|root| root.join(" ")),
                    )
                })
            })
            .collect();
        assert_eq!(
            read,
            [
                ("lint_python", Reader::GithubAnnotations, None),
                (
                    "lint_rust",
                    Reader::CargoJson,
                    Some("cargo locate-project --workspace --message-format json".to_string())
                ),
                ("lint_typescript", Reader::GithubAnnotations, None),
            ]
        );
    }

    // The package a word pins and the version it pins it at, as `name@1.2`,
    // `@scope/name@1.2`, `--package=name@1.2` or `name==1.2` write it.
    fn pinned(word: &str) -> Option<(&str, &str)> {
        let word = word.strip_prefix("--package=").unwrap_or(word);
        let (package, version) = word.split_once("==").or_else(|| word.rsplit_once('@'))?;
        let numbered = version.starts_with(|first: char| first.is_ascii_digit());
        (!package.is_empty() && numbered).then_some((package, version))
    }

    #[test]
    fn every_package_a_check_starts_pinned_is_written_once_as_a_pin_some_check_names() {
        let loaded = load_ecosystems().expect("the records are read");
        let mut versions: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for ecosystem in &loaded {
            let started: Vec<&Vec<String>> = ecosystem
                .tools
                .iter()
                .flat_map(|tool| {
                    let root = tool
                        .findings
                        .as_ref()
                        .and_then(|reading| reading.root.as_ref());
                    [Some(&tool.run), tool.fix.as_ref(), root]
                })
                .flatten()
                .collect();
            for pin in &ecosystem.pins {
                assert!(
                    started.iter().any(|words| words.starts_with(&pin.start)),
                    "no check of {} names its pin {}",
                    ecosystem.name,
                    pin.name
                );
                for (package, version) in pin.start.iter().filter_map(|word| pinned(word)) {
                    versions.entry(package).or_default().insert(version);
                }
            }
            for word in started.iter().flat_map(|words| words.iter()) {
                assert!(
                    pinned(word).is_none()
                        || ecosystem.pins.iter().any(|pin| pin.start.contains(word)),
                    "a check of {} pins {word} itself, apart from the record's pins",
                    ecosystem.name
                );
            }
        }
        assert!(
            versions.contains_key("ruff") && versions.contains_key("@biomejs/biome"),
            "the pins are read: {versions:?}"
        );
        let split: Vec<_> = versions
            .iter()
            .filter(|(_, pinned)| pinned.len() > 1)
            .collect();
        assert!(
            split.is_empty(),
            "pinned at more than one version: {split:?}"
        );
    }

    #[test]
    fn a_pin_is_read_however_a_run_writes_it() {
        assert_eq!(pinned("ruff@0.17.1"), Some(("ruff", "0.17.1")));
        assert_eq!(
            pinned("@biomejs/biome@2.5.15"),
            Some(("@biomejs/biome", "2.5.15"))
        );
        assert_eq!(
            pinned("--package=vitest@4.0.17"),
            Some(("vitest", "4.0.17"))
        );
        assert_eq!(pinned("pytest==9.1.1"), Some(("pytest", "9.1.1")));
        assert_eq!(pinned("@biomejs/biome"), None, "a scope is no version");
        assert_eq!(pinned("--config-path"), None);
        assert_eq!(pinned("clippy::wildcard_imports"), None);
    }

    #[test]
    fn the_task_reads_nothing_leaves_the_ecosystems_and_counts_them() {
        let task = load_ecosystems_task();
        assert!(task.reads.is_empty());
        let mut context = TaskContext::new(
            TaskAttemptId::new(RunId::next(), "load_ecosystems", 1),
            StopToken::new(),
            env::temp_dir(),
        );
        let left = load_and_count_ecosystems(&mut context).expect("the records are read");
        assert_eq!(left, load_ecosystems().expect("the records are read"));
        let attempt = context.finished(RunRecord::passed());
        assert_eq!(attempt.measures.get("ecosystems"), Some(&4.0));
        assert_eq!(attempt.measures.get("tools"), Some(&12.0));
    }
}
