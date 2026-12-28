pub mod cpp;
pub mod infra;
pub mod proto;
pub mod python;
pub mod rust;
pub mod typescript;

use std::path::Path;

use crate::domain::environments::Environments;
use crate::domain::found_units::FoundUnits;
use crate::domain::unit::Unit;
use crate::logic::core::cone::cones;
use crate::logic::core::drift::UnitDrift;
use crate::logic::core::graph::graph;
use crate::logic::core::graph::Graph;
use crate::logic::core::language::Language;
use crate::logic::core::pack::Pack;
use crate::logic::core::pack::Packed;
use crate::logic::core::repository::is_test;
use crate::logic::core::units::repo;
use crate::logic::packs::cpp::Cpp;
use crate::logic::packs::infra::Infra;
use crate::logic::packs::proto::Proto;
use crate::logic::packs::python::Python;
use crate::logic::packs::rust::Rust;
use crate::logic::packs::typescript::TypeScript;

// The repository resolved whole: every pack composed into the one graph.
pub fn graphed(asked: &str) -> Option<Graph> {
    graph(asked, all()).ok()
}

// A pack of every language arbiter reads, each with nothing read yet.
pub fn all() -> Vec<Box<dyn Pack>> {
    vec![
        Box::new(Packed::new(&Cpp)),
        Box::new(Packed::new(&Infra)),
        Box::new(Packed::new(&Proto)),
        Box::new(Packed::new(&Python)),
        Box::new(Packed::new(&Rust)),
        Box::new(Packed::new(&TypeScript)),
    ]
}

// Every language arbiter reads, each at its pack's place.
pub fn languages() -> Vec<&'static dyn Language> {
    crate::logic::core::pack::languages(&all())
}

// Every folder name a language keeps its build output under, which no
// listing reads.
pub fn outputs() -> Vec<&'static str> {
    languages()
        .iter()
        .flat_map(|language| language.outputs().iter().copied())
        .collect()
}

// Every folder name a language keeps settings under, which a listing reads
// though a dot leads it.
pub fn settings_folders() -> Vec<&'static str> {
    crate::logic::core::language::settings_folders(&languages())
}

// The language going by the name, when arbiter reads one.
pub fn language(name: &str) -> Option<&'static dyn Language> {
    languages()
        .into_iter()
        .find(|language| language.label() == name)
}

// Every language's drift checks in every unit, unit by unit as the units
// stand and language by language. A unit on a test path is a fixture: data
// for some test, never held to anything. Each unit's own cone is its input
// cone before the graph is read: its own files and each setting and lockfile
// in a folder above it, which a fixing run knows before it repairs anything.
// A check's programs start the programs of other languages, a generator
// among them, so each is handed the variables of the environments prepared
// around its unit, and finds the programs they link ahead of the machine's
// own. Each note tells a check a language cannot plan yet.
pub fn drift_checks(
    root: &Path,
    units: &[Unit],
    environments: &Environments,
    notes: &mut Vec<String>,
) -> Vec<UnitDrift> {
    let languages = languages();
    let found_units = FoundUnits {
        units: units.to_vec(),
        foreign: Vec::new(),
    };
    let own_cones = cones(&repo(found_units, &languages), &[], &[]);
    let mut found = Vec::new();
    for (unit, own_cone) in units.iter().zip(&own_cones) {
        if is_test(&unit.path) {
            continue;
        }
        let folder = root.join(&unit.path);
        for language in &languages {
            for mut check in language.drift_checks(root, &folder, &own_cone.cone.digest, notes) {
                let around = environments.around(&unit.path);
                let ahead = environments.ahead(&unit.path);
                if let Some(repair) = &mut check.repair {
                    repair.variables.extend(around.clone());
                    repair.ahead.clone_from(&ahead);
                }
                check.subprocess.variables.extend(around);
                check.subprocess.ahead = ahead;
                found.push(UnitDrift {
                    unit: unit.path.clone(),
                    language: language.label(),
                    check,
                });
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::languages;
    use crate::domain::ecosystem::WORKERS;
    use crate::logic::core::ecosystems::ecosystems;
    use crate::logic::core::rule::PER_LANGUAGE;
    use crate::logic::core::toolchains::provider;

    // A record starts a program only when arbiter provides it from a pinned
    // toolchain or the language names it as what it stands on, so preflight
    // answers for every program a run may start.
    #[test]
    fn every_program_a_record_starts_is_provided_or_named_as_an_axiom() {
        let languages = languages();
        let records = ecosystems(&languages).expect("the records read");
        for language in &languages {
            let Some(record) = records
                .iter()
                .find(|record| record.name == language.label())
            else {
                continue;
            };
            let started = record
                .tools
                .iter()
                .flat_map(|tool| {
                    let root = tool
                        .findings
                        .as_ref()
                        .and_then(|reading| reading.root.as_ref());
                    [Some(&tool.run), tool.fix.as_ref(), root]
                })
                .chain(
                    record
                        .environments
                        .iter()
                        .map(|environment| Some(&environment.prepare)),
                )
                .flatten()
                .filter_map(|words| words.first());
            for program in started {
                let provided = provider(program).expect("the toolchains read");
                assert!(
                    language.axioms().contains(&program.as_str())
                        || provided.is_some_and(|toolchain| {
                            toolchain
                                .programs
                                .iter()
                                .any(|carried| language.axioms().contains(&carried.as_str()))
                        }),
                    "{} starts {program}, which neither a toolchain it stands on provides nor its axioms name",
                    language.label()
                );
            }
        }
    }

    #[test]
    fn every_language_marks_its_units_with_the_manifest_its_record_names() {
        let languages = languages();
        let records = ecosystems(&languages).expect("the records read");
        for language in &languages {
            let record = records
                .iter()
                .find(|record| record.name == language.label());
            assert_eq!(
                language.manifest(),
                record.map(|record| record.marker.as_str()),
                "{}'s manifest and its record's marker differ",
                language.label()
            );
        }
    }

    // Planning hands workers to the run of a unit's tests alone, in the
    // place of the word standing for their number.
    #[test]
    fn a_check_taking_workers_is_the_run_of_the_tests_and_has_a_word_for_their_number() {
        let records = ecosystems(&languages()).expect("the records read");
        let taking: Vec<(&str, &str)> = records
            .iter()
            .flat_map(|record| record.tools.iter().map(move |tool| (record, tool)))
            .filter_map(|(record, tool)| {
                let words = tool.workers.as_ref()?;
                assert!(
                    tool.runs_tests && words.iter().any(|word| word.contains(WORKERS)),
                    "{} of {} takes workers no unit's entry reaches",
                    tool.name,
                    record.name
                );
                Some((record.name.as_str(), tool.name.as_str()))
            })
            .collect();
        assert_eq!(taking, [("python", "test_python")]);
    }

    #[test]
    fn every_record_marks_the_check_named_for_its_tests_as_the_run_of_them_and_no_other() {
        let records = ecosystems(&languages()).expect("the records read");
        for record in &records {
            for tool in &record.tools {
                assert_eq!(
                    tool.runs_tests,
                    tool.name.starts_with("test_"),
                    "{} of {} is named and marked two ways",
                    tool.name,
                    record.name
                );
            }
        }
        let testing = records
            .iter()
            .filter(|record| record.tools.iter().any(|tool| tool.runs_tests));
        assert_eq!(
            testing
                .map(|record| record.name.as_str())
                .collect::<Vec<_>>(),
            ["python", "rust", "typescript"]
        );
    }

    #[test]
    fn every_stance_a_pack_states_is_on_a_rule_a_pack_answers_and_stated_once() {
        for language in languages() {
            let mut stated = HashSet::new();
            for (name, _) in language.stances().0 {
                assert!(
                    PER_LANGUAGE.iter().any(|rule| rule.name == *name),
                    "{} states a stance on {name}, which no pack answers",
                    language.label()
                );
                assert!(
                    stated.insert(name),
                    "{} states its stance on {name} twice",
                    language.label()
                );
            }
        }
    }
}
