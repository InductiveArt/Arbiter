use std::path::PathBuf;

use task_runner::context::task_context::TaskContext;
use task_runner::declaration::pull::In;
use task_runner::declaration::task::Task;
use task_runner::record::task_failure::TaskFailure;

use crate::domain::environments::Environments;
use crate::domain::folder::Folder;
use crate::domain::found_units::FoundUnits;
use crate::domain::unit::Unit;
use program_runner::subprocess::Subprocess;

pub fn list_regenerations_task() -> Task {
    Task::new(
        "list_regenerations",
        |context: &mut TaskContext,
         (folder, found, environments): (In<Folder>, In<FoundUnits>, In<Environments>)| {
            let staging: Vec<Subprocess> = regenerations(&folder, &found.units, &environments)
                .into_iter()
                .map(|regeneration| regeneration.staging)
                .collect();
            context.measure("regenerations", staging.len() as f64);
            Ok::<Vec<Subprocess>, TaskFailure>(staging)
        },
    )
    .line(
        "the program staging what a unit's contracts generate now, for each drift check a \
         program repairs, unit by unit, as the gate runs the same check; a fixture is never \
         regenerated, and it starts nothing",
    )
}

// One unit's generated code a fixing run writes again when it drifted: the
// check holding it, the unit, the language comparing it, the program staging
// what is generated now, and the program writing it in place.
pub struct Regeneration {
    pub check: &'static str,
    pub unit: PathBuf,
    pub language: &'static str,
    pub staging: Subprocess,
    pub repair: Subprocess,
}

// Every drift check a program repairs, unit by unit as the units stand. A
// check a language cannot plan yet is the gate's to tell, never a repair's.
pub fn regenerations(
    folder: &Folder,
    units: &[Unit],
    environments: &Environments,
) -> Vec<Regeneration> {
    let mut untold = Vec::new();
    crate::logic::packs::drift_checks(&folder.path, units, environments, &mut untold)
        .into_iter()
        .filter_map(|drift| {
            let repair = drift.check.repair?;
            Some(Regeneration {
                check: drift.check.check,
                unit: drift.unit,
                language: drift.language,
                staging: drift.check.subprocess,
                repair,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::fs;
    use std::path::PathBuf;

    use super::regenerations;
    use crate::domain::check_outcome::CheckOutcome;
    use crate::domain::environments::Environments;
    use crate::domain::environments::Prepared;
    use crate::domain::folder::Folder;
    use crate::domain::unit::Unit;

    #[test]
    fn only_a_drift_a_program_repairs_is_regenerated_and_a_fixture_never() {
        let root = env::temp_dir().join(format!("arbiter-regenerations-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (file, content) in [
            ("api/buf.yaml", "version: v2\n"),
            ("api/buf.gen.yaml", "version: v2\n"),
            (".arbiter/contracts/api.binpb", "image"),
            ("plain/buf.yaml", "version: v2\n"),
            ("tests/fixture/buf.gen.yaml", "version: v2\n"),
        ] {
            let path = root.join(file);
            fs::create_dir_all(path.parent().expect("a file sits in a folder"))
                .expect("a folder is made");
            fs::write(path, content).expect("a file is written");
        }
        let units: Vec<Unit> = ["api", "plain", "tests/fixture"]
            .iter()
            .map(|path| Unit {
                path: PathBuf::from(path),
                ..Unit::default()
            })
            .collect();

        let environments = Environments {
            prepared: vec![Prepared {
                language: "python".to_string(),
                folder: PathBuf::new(),
                units: Vec::new(),
                variables: [("UV_PROJECT_ENVIRONMENT".to_string(), "kept".to_string())].into(),
                programs: Some("{environment python }/bin".to_string()),
                outcome: CheckOutcome {
                    check: "prepare_python".to_string(),
                    unit: PathBuf::new(),
                    language: "python".to_string(),
                    passed: true,
                    seconds: 0.0,
                    output: String::new(),
                    warm: false,
                    set_up: false,
                },
            }],
        };

        let found = regenerations(&Folder { path: root.clone() }, &units, &environments);

        assert_eq!(
            found.len(),
            1,
            "a break against the signed image is no program's to repair"
        );
        assert_eq!(found[0].check, "stale-generated");
        assert_eq!(found[0].unit, PathBuf::from("api"));
        assert_eq!(found[0].language, "proto");
        assert_eq!(found[0].staging.name, "stale-generated in api");
        assert!(found[0].staging.stages());
        assert!(
            found[0].staging.cone.is_some(),
            "the gate replays the staging"
        );
        assert_eq!(found[0].repair.folder, PathBuf::from("api"));
        assert!(!found[0].repair.stages(), "the repair writes in place");
        for program in [&found[0].staging, &found[0].repair] {
            assert_eq!(
                program
                    .variables
                    .get("UV_PROJECT_ENVIRONMENT")
                    .map(String::as_str),
                Some("kept"),
                "{} starts its generators where their packages are installed",
                program.name
            );
            assert_eq!(
                program.ahead,
                ["{environment python }/bin"],
                "{} finds a generator named bare where its environment links it",
                program.name
            );
        }
        let _ = fs::remove_dir_all(&root);
    }
}
