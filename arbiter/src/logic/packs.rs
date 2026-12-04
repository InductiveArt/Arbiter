pub mod cpp;
pub mod infra;
pub mod proto;
pub mod python;
pub mod rust;
pub mod typescript;

use std::path::Path;

use crate::domain::found_units::FoundUnits;
use crate::domain::unit::Unit;
use crate::logic::core::cone::cones;
use crate::logic::core::drift::UnitDrift;
use crate::logic::core::graph::graph;
use crate::logic::core::graph::Graph;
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

// Every language arbiter reads.
pub fn all() -> Vec<Box<dyn Pack>> {
    vec![
        Box::new(Packed::new(Cpp)),
        Box::new(Packed::new(Infra)),
        Box::new(Packed::new(Proto)),
        Box::new(Packed::new(Python)),
        Box::new(Packed::new(Rust)),
        Box::new(Packed::new(TypeScript)),
    ]
}

// Every folder name a language keeps its build output under, which no
// listing reads.
pub fn outputs() -> Vec<&'static str> {
    all()
        .iter()
        .flat_map(|language| language.outputs().iter().copied())
        .collect()
}

// The language going by the name, when arbiter reads one.
pub fn language(name: &str) -> Option<Box<dyn Pack>> {
    all().into_iter().find(|pack| pack.label() == name)
}

// Every language's drift checks in every unit, unit by unit as the units
// stand and language by language. A unit on a test path is a fixture: data
// for some test, never held to anything. Each unit's own cone is its input
// cone before the graph is read: its own files and every lockfile, which a
// fixing run knows before it repairs anything. Each note tells a check a
// language cannot plan yet.
pub fn drift_checks(root: &Path, units: &[Unit], notes: &mut Vec<String>) -> Vec<UnitDrift> {
    let languages = all();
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
            for check in language.drift_checks(root, &folder, &own_cone.digest, notes) {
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
    use super::all;
    use crate::logic::core::ecosystems::ecosystems;
    use crate::logic::core::rule::PER_LANGUAGE;

    #[test]
    fn every_language_marks_its_units_with_the_manifest_its_record_names() {
        let languages = all();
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

    #[test]
    fn every_pack_states_its_stance_on_every_rule_a_pack_answers() {
        for pack in all() {
            for rule in PER_LANGUAGE {
                assert!(
                    pack.stances().of(rule.name).is_some(),
                    "{} gives no stance on {}",
                    pack.label(),
                    rule.name
                );
            }
        }
    }
}
