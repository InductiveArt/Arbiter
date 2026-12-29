use std::collections::BTreeMap;
use std::iter;
use std::path::PathBuf;

use crate::domain::planned_checks::PlannedChecks;
use crate::domain::scope::Scope;
use crate::domain::unit_check::UnitCheck;
use crate::domain::unit_cone::held;
use crate::domain::unit_cone::UnitCone;
use program_runner::subprocess::Subprocess;

// The checks a gate judges among those planned: each one asked for, its
// result standing on a file at or under the path asked about and not a
// unit's tests where the gate is to leave them out, and each other one whose every program has its result kept, which the run answers
// for without starting anything. A check neither asked for nor kept is left
// unasked: the gate says nothing of it. Before repairing, a check no program
// repairs is not planned at all. A check whose cone nobody told
// stands on the path, never passed over.
pub fn asked(
    planned: PlannedChecks,
    scope: &Scope,
    cones: &[UnitCone],
    kept: &dyn Fn(&Subprocess) -> bool,
) -> PlannedChecks {
    let units: BTreeMap<PathBuf, UnitCone> = cones
        .iter()
        .map(|of| (of.unit.clone(), of.clone()))
        .collect();
    let judged = |check: &UnitCheck| {
        let own = check.cone.as_ref();
        let cone = own.or_else(|| units.get(&check.unit).map(|of| &of.cone));
        let tests = check.subprocess.runs_tests;
        let asked = match cone {
            Some(cone) => scope.asks(tests, held(cone, &units).map(|(file, _)| file)),
            None => scope.asks(tests, iter::once(scope.path.as_path())),
        };
        asked || check.subprocesses().into_iter().all(kept)
    };
    let repairable = |check: &UnitCheck| !scope.only_repairable || check.repair.is_some();
    let (checks, unasked) = planned
        .checks
        .into_iter()
        .filter(repairable)
        .partition(judged);
    PlannedChecks {
        checks,
        unasked,
        ..planned
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::Path;
    use std::path::PathBuf;

    use super::asked;
    use crate::domain::cone::Cone;
    use crate::domain::planned_checks::PlannedChecks;
    use crate::domain::scope::Scope;
    use crate::domain::tool_run::ToolRun;
    use crate::domain::unit_check::UnitCheck;
    use crate::domain::unit_cone::UnitCone;
    use program_runner::subprocess::Subprocess;

    fn cone(holds: &[&str], stands_on: &[&str]) -> Cone {
        Cone {
            digest: holds.concat(),
            holds: holds
                .iter()
                .map(|file| (PathBuf::from(file), String::new()))
                .collect::<BTreeMap<PathBuf, String>>(),
            stands_on: stands_on.iter().map(PathBuf::from).collect(),
        }
    }

    fn check(unit: &str, own: Option<Cone>) -> UnitCheck {
        let run = ToolRun {
            program: "tool".to_string(),
            arguments: Vec::new(),
            configs: Vec::new(),
        };
        let name = format!("test in {unit}");
        UnitCheck {
            check: "test".to_string(),
            language: "x".to_string(),
            unit: PathBuf::from(unit),
            subprocess: run.subprocess(name, Path::new(unit), None),
            cone: own,
            reading: None,
            repair: None,
        }
    }

    // The checks of three units, `top` standing on `base` and `apart` on
    // nothing, then one of a unit no cone is told of and one with a cone of
    // its own, asked about the path with the programs named kept.
    fn split(path: &str, kept: &[&str]) -> (Vec<String>, Vec<String>) {
        let scope = Scope {
            path: PathBuf::from(path),
            ..Scope::default()
        };
        judged(&scope, kept, &[])
    }

    // The same split as the scope asks, the checks of the units named
    // running their tests.
    fn judged(scope: &Scope, kept: &[&str], tests: &[&str]) -> (Vec<String>, Vec<String>) {
        let cones = [
            ("base", cone(&["base/lib.x"], &[])),
            ("top", cone(&["top/main.x"], &["base"])),
            ("apart", cone(&["apart/lib.x"], &[])),
        ]
        .map(|(unit, cone)| UnitCone {
            unit: PathBuf::from(unit),
            cone,
        });
        let mut planned = PlannedChecks {
            checks: vec![
                check("base", None),
                check("top", None),
                check("apart", None),
                check("untold", None),
                check("drift", Some(cone(&["base/contract.x"], &[]))),
            ],
            notes: vec!["a note".to_string()],
            unrun: Vec::new(),
            unasked: Vec::new(),
        };
        for check in &mut planned.checks {
            check.subprocess.runs_tests = tests.contains(&check.unit.to_string_lossy().as_ref());
            check.repair = (check.unit == Path::new("top")).then(|| check.subprocess.clone());
        }
        let kept = |program: &Subprocess| kept.contains(&program.name.as_str());
        let judged = asked(planned, scope, &cones, &kept);
        assert_eq!(judged.notes, ["a note"], "what else was planned is kept");
        let named = |checks: &[UnitCheck]| -> Vec<String> {
            let units = checks.iter().map(|check| check.unit.display().to_string());
            units.collect()
        };
        (named(&judged.checks), named(&judged.unasked))
    }

    #[test]
    fn a_gate_judges_the_checks_standing_on_the_path_asked_about_and_those_the_store_answers_for() {
        assert_eq!(
            split("", &[]),
            (
                ["base", "top", "apart", "untold", "drift"]
                    .map(String::from)
                    .to_vec(),
                Vec::new()
            ),
            "the whole folder asks for every check"
        );
        assert_eq!(
            split("base", &[]),
            (
                ["base", "top", "untold", "drift"]
                    .map(String::from)
                    .to_vec(),
                vec!["apart".to_string()]
            ),
            "a unit, each unit standing on it, a check whose own cone holds a file there, and \
             one whose cone nobody told"
        );
        assert_eq!(
            split("top", &[]),
            (
                ["top", "untold"].map(String::from).to_vec(),
                ["base", "apart", "drift"].map(String::from).to_vec()
            ),
            "a unit stood on is not asked for by the one standing on it"
        );
        assert_eq!(
            split("top", &["test in apart"]),
            (
                ["top", "apart", "untold"].map(String::from).to_vec(),
                ["base", "drift"].map(String::from).to_vec()
            ),
            "a check not asked for is judged where its result is kept"
        );
    }

    #[test]
    fn a_gate_without_tests_leaves_each_unit_s_tests_unasked_unless_the_store_answers_for_them() {
        let scope = Scope {
            without_tests: true,
            ..Scope::default()
        };
        let tests = ["base", "top", "untold"];
        assert_eq!(
            judged(&scope, &["test in top"], &tests),
            (
                ["top", "apart", "drift"].map(String::from).to_vec(),
                ["base", "untold"].map(String::from).to_vec()
            ),
            "every check that runs no tests, and the tests whose result is kept"
        );
    }
    #[test]
    fn before_repairing_a_check_no_program_repairs_is_neither_judged_nor_left_unasked() {
        let scope = Scope {
            only_repairable: true,
            ..Scope::default()
        };
        assert_eq!(
            judged(&scope, &["test in base"], &[]),
            (vec!["top".to_string()], Vec::new())
        );
    }
}
