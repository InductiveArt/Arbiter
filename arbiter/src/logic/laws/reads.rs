use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

use crate::domain::finding::Finding;
use crate::logic::core::cone::cones;
use crate::logic::core::declarations::said;
use crate::logic::core::declarations::DECLARATIONS;
use crate::logic::core::graph::Graph;
use crate::logic::core::repository::Repo;
use crate::logic::core::rule;
use crate::logic::core::rule::Law;
use crate::logic::core::rule::Rule;
use crate::logic::core::stated_read::stated_path;
use crate::logic::core::word::Word;

pub const RULES: &[Rule] = &[rule::facts(
    "undeclared-read",
    "units",
    "a file a unit reaches by path is in the unit's cone: the unit's own, one of a unit it stands on, or under a path its entry says it reads; a file beyond the cone changes and the unit's checks stay warm",
)];

pub fn reads_law() -> Law {
    Law {
        name: "reads",
        rules: RULES,
        run: instances,
    }
}

// Each place a file reaches by path with a listed file under it that the
// cone of the file's unit does not hold, and each path a unit's entry says
// it reads that adds nothing to the cone. A place the entry states a path
// under is taken on that word: of what lies there, the unit reads what is
// stated.
fn instances(found: &Graph) -> Vec<Finding> {
    let repo = &found.repo;
    let cones = cones(repo, &found.defs, &found.edges);
    let own = |unit: usize, file: &Path| cones[unit].cone.holds.contains_key(file);
    // Held by a unit the one given stands on.
    let stood_on = |unit: usize, file: &Path| {
        let on = &cones[unit].cone.stands_on;
        cones
            .iter()
            .filter(|other| on.contains(&other.unit))
            .any(|other| other.cone.holds.contains_key(file))
    };
    let mut findings = Vec::new();
    let mut named = BTreeSet::new();
    for (file, places) in found.packs.iter().flat_map(|pack| pack.places()) {
        let unit = repo.unit_of(file);
        for place in places {
            let Some(reached) = place.reached_from(file) else {
                continue;
            };
            let beyond =
                under(repo, &reached).any(|listed| !own(unit, listed) && !stood_on(unit, listed));
            let narrowed = repo
                .reads
                .iter()
                .any(|read| read.unit == unit && read.path.starts_with(&reached));
            if beyond && !narrowed && named.insert((file, place.line, reached.clone())) {
                let into = if place.open { "into " } else { "" };
                findings.push(Finding::integrity(
                    file,
                    place.line,
                    "undeclared-read",
                    format!(
                        "reaches {into}{} by path, which the cone of {} does not hold: a change there leaves its checks warm",
                        reached.display(),
                        repo.unit_name(unit)
                    ),
                ));
            }
        }
    }
    for said in said(&found.root, Word::Reads) {
        // What a declaration of no unit says is not weighed: the unit graph's law names it.
        let Some(unit) = (0..repo.units.len()).find(|unit| repo.unit_name(*unit) == said.unit)
        else {
            continue;
        };
        let path = stated_path(&repo.units[unit].path, &said.what);
        let lack = if under(repo, &path).next().is_none() {
            " and nothing is listed there"
        } else if under(repo, &path).all(|listed| repo.unit_of(listed) == unit) {
            ", which the unit holds itself"
        } else if under(repo, &path).all(|listed| stood_on(unit, listed)) {
            ", which a unit it stands on holds"
        } else {
            continue;
        };
        findings.push(Finding::integrity(
            Path::new(DECLARATIONS.file),
            said.line,
            "stale-unit-declaration",
            format!("{} says it reads {}{lack}", said.unit, said.what),
        ));
    }
    findings
}

// Each listed file at the path or under it.
fn under<'a>(repo: &'a Repo, path: &'a Path) -> impl Iterator<Item = &'a PathBuf> {
    repo.files.iter().filter(move |file| file.starts_with(path))
}
