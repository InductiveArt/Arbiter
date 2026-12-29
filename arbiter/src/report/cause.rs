use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::path::PathBuf;

use task_runner::contract::RunReport;

use crate::domain::cone::Cone;
use crate::domain::read_checks::CheckVerdict;
use crate::domain::unit_check::UnitCheck;
use crate::domain::unit_cone::held;
use crate::domain::unit_cone::UnitCone;
use program_runner::subprocess::Subprocess;

// The task whose record tells the key each program's result is kept under.
const PROGRAMS: &str = "run_subprocess";

// What one gate's checks stood on: each check's program as it was planned,
// with its own cone when it has one, whether the check passed, which a
// check the gate left unasked tells nothing of, and the key its result was
// kept under when the run kept it, and each unit's input cone. Two gates'
// standings tell what moved between them.
pub struct Standing {
    programs: BTreeMap<String, Kept>,
    cones: BTreeMap<PathBuf, UnitCone>,
}

struct Kept {
    subprocess: Subprocess,
    cone: Option<Cone>,
    unit: PathBuf,
    passed: Option<bool>,
    key: Option<String>,
}

// One check whose program ran in a gate: the check, its unit, the time its
// program took, and why no stored result answered for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Ran {
    pub check: String,
    pub unit: PathBuf,
    pub seconds: f64,
    pub cause: Cause,
}

// Why a check's program ran where a stored result might have answered for
// it, told against the gate before.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cause {
    // No gate before planned the check.
    First,
    // What its result stands on moved: what the program is started with, by
    // its parts, the files of its cone, added and removed ones among them,
    // or a cone no gate told the files of.
    Moved {
        parts: Vec<&'static str>,
        files: Vec<PathBuf>,
        unnamed: bool,
    },
    // Everything it stands on is as it was, and what arbiter runs a program
    // by is another build.
    Arbiter,
    // Everything is as it was, and it failed in the gate before: only a
    // check that passed is answered for.
    Failed,
    // Everything is as it was, and the gate before was not asked for it and
    // found no stored result answering.
    Unasked,
    // Everything is as it was, and no stored result answered: the gate was
    // cold, or the gate before left none.
    Unkept,
}

// The checks that ran under each cause, the cause whose checks took the
// longest first.
pub fn by_cause(ran: &[Ran]) -> Vec<(&Cause, Vec<&Ran>)> {
    let mut causes: BTreeMap<&Cause, Vec<&Ran>> = BTreeMap::new();
    for ran in ran {
        causes.entry(&ran.cause).or_default().push(ran);
    }
    let mut causes: Vec<(&Cause, Vec<&Ran>)> = causes.into_iter().collect();
    causes.sort_by(|(_, one), (_, other)| seconds(other).total_cmp(&seconds(one)));
    causes
}

// The time the programs of the checks took together.
pub fn seconds(ran: &[&Ran]) -> f64 {
    ran.iter().map(|ran| ran.seconds).sum()
}

impl Standing {
    // What the run's checks stood on, from the values it left and its
    // record: each check with its verdict, in the order planned.
    pub fn of(
        checks: &[UnitCheck],
        verdicts: &[CheckVerdict],
        cones: Vec<UnitCone>,
        record: &RunReport,
    ) -> Standing {
        let programs = record.invocation(PROGRAMS);
        let key = |name: &str| {
            let path = format!("{}@{name}", programs?.id().path);
            let ran = &programs?.instances;
            let ran = ran.iter().find(|instance| instance.id().path == path)?;
            ran.attempts.last()?.cache_key.clone()
        };
        Standing {
            programs: checks
                .iter()
                .zip(verdicts)
                .map(|(check, verdict)| {
                    let kept = Kept {
                        passed: Some(verdict.passed),
                        key: key(&check.subprocess.name),
                        subprocess: check.subprocess.clone(),
                        cone: check.cone.clone(),
                        unit: check.unit.clone(),
                    };
                    (check.subprocess.name.clone(), kept)
                })
                .collect(),
            cones: cones
                .into_iter()
                .map(|cone| (cone.unit.clone(), cone))
                .collect(),
        }
    }

    // The standing with each check the gate left unasked beside those it
    // judged: planned as they were, with no verdict and no key.
    pub fn leaving(mut self, unasked: &[UnitCheck]) -> Standing {
        for check in unasked {
            let kept = Kept {
                passed: None,
                key: None,
                subprocess: check.subprocess.clone(),
                cone: check.cone.clone(),
                unit: check.unit.clone(),
            };
            self.programs.insert(check.subprocess.name.clone(), kept);
        }
        self
    }

    // Why the check's program ran in this gate, told against the gate
    // before, when there was one.
    pub fn cause(&self, earlier: Option<&Standing>, name: &str) -> Cause {
        let (Some(now), Some(earlier)) = (self.programs.get(name), earlier) else {
            return Cause::First;
        };
        let Some(then) = earlier.programs.get(name) else {
            return Cause::First;
        };
        // A cone telling no file was kept by an arbiter that told none.
        let untold = |of: &UnitCone| of.cone.holds.is_empty();
        if earlier.cones.get(&then.unit).is_some_and(untold) {
            return Cause::Arbiter;
        }
        let parts = parts(&then.subprocess, &now.subprocess);
        let (files, unnamed) = if then.subprocess.cone == now.subprocess.cone {
            (Vec::new(), false)
        } else {
            match (earlier.held_under(then), self.held_under(now)) {
                (Some(was), Some(is)) => {
                    let files = moved(&was, &is);
                    let unnamed = files.is_empty();
                    (files, unnamed)
                }
                _ => (Vec::new(), true),
            }
        };
        if !parts.is_empty() || !files.is_empty() || unnamed {
            return Cause::Moved {
                parts,
                files,
                unnamed,
            };
        }
        match (&then.key, &now.key) {
            (Some(then), Some(now)) if then != now => Cause::Arbiter,
            (None, _) if then.passed == Some(false) => Cause::Failed,
            (None, _) if then.passed.is_none() => Cause::Unasked,
            _ => Cause::Unkept,
        }
    }

    // Every file the program's result stands on: the files of the check's
    // own cone, or of its unit's input cone when it has none of its own. A
    // program carrying the digest of neither names none.
    fn held_under<'held>(
        &'held self,
        kept: &'held Kept,
    ) -> Option<BTreeMap<&'held Path, &'held str>> {
        let cone = match &kept.cone {
            Some(own) => own,
            None => &self.cones.get(&kept.unit)?.cone,
        };
        (Some(&cone.digest) == kept.subprocess.cone.as_ref())
            .then(|| held(cone, &self.cones).collect())
    }
}

// The parts of what a program is started with that differ between two
// plannings of it: the words starting it and the programs around it, the
// config files it is handed, and the environment it is started in.
fn parts(then: &Subprocess, now: &Subprocess) -> Vec<&'static str> {
    let words = |subprocess: &Subprocess| {
        (
            subprocess.program.clone(),
            subprocess.arguments.clone(),
            subprocess.folder.clone(),
            subprocess.starts.clone(),
            subprocess.setup.clone(),
            subprocess.teardown.clone(),
        )
    };
    let configs =
        |subprocess: &Subprocess| (subprocess.configs.clone(), subprocess.generated.clone());
    let environment =
        |subprocess: &Subprocess| (subprocess.variables.clone(), subprocess.ahead.clone());
    let mut parts = Vec::new();
    if words(then) != words(now) {
        parts.push("words");
    }
    if configs(then) != configs(now) {
        parts.push("configs");
    }
    if environment(then) != environment(now) {
        parts.push("environment");
    }
    parts
}

// Each file one holding has with another content than the other, or alone.
fn moved(was: &BTreeMap<&Path, &str>, is: &BTreeMap<&Path, &str>) -> Vec<PathBuf> {
    let mut moved: Vec<PathBuf> = was
        .iter()
        .filter(|(file, digest)| is.get(*file) != Some(digest))
        .chain(is.iter().filter(|(file, _)| !was.contains_key(*file)))
        .map(|(file, _)| file.to_path_buf())
        .collect();
    moved.sort();
    moved.dedup();
    moved
}

// The cause in one line, its first files named and the others counted.
impl fmt::Display for Cause {
    fn fmt(&self, line: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Cause::First => write!(line, "no gate before planned it"),
            Cause::Arbiter => write!(line, "what arbiter runs a program by is another build"),
            Cause::Failed => write!(line, "it failed in the gate before"),
            Cause::Unasked => write!(
                line,
                "the gate before was not asked for it, and no stored result answered"
            ),
            Cause::Unkept => write!(
                line,
                "no stored result answered: the gate was cold, or the gate before left none"
            ),
            Cause::Moved {
                parts,
                files,
                unnamed,
            } => {
                let mut told = Vec::new();
                if !parts.is_empty() {
                    told.push(format!("its {} changed", parts.join(" and ")));
                }
                let named: Vec<String> = files
                    .iter()
                    .take(2)
                    .map(|file| file.to_string_lossy().into_owned())
                    .collect();
                match files.len() {
                    0 => {}
                    1 | 2 => told.push(format!("{} changed", named.join(" and "))),
                    3 => told.push(format!("{} and 1 more file changed", named.join(", "))),
                    count => told.push(format!(
                        "{} and {} more files changed",
                        named.join(", "),
                        count - 2
                    )),
                }
                if *unnamed {
                    told.push("what it stands on changed".to_string());
                }
                write!(line, "{}", told.join("; "))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use task_runner::contract::RunReport;
    use task_runner::contract::TaskAttempt;
    use task_runner::contract::TaskInvocation;
    use task_runner::contract::TaskInvocationId;

    use super::Cause;
    use super::Standing;
    use crate::domain::cone::Cone;
    use crate::domain::read_checks::CheckVerdict;
    use crate::domain::unit_check::UnitCheck;
    use crate::domain::unit_cone::UnitCone;
    use program_runner::subprocess::Subprocess;

    fn cone(unit: &str, digest: &str, holds: &[(&str, &str)], stands_on: &[&str]) -> UnitCone {
        UnitCone {
            unit: PathBuf::from(unit),
            cone: Cone {
                digest: digest.to_string(),
                holds: holds
                    .iter()
                    .map(|(file, digest)| (PathBuf::from(file), digest.to_string()))
                    .collect(),
                stands_on: stands_on.iter().map(PathBuf::from).collect(),
            },
        }
    }

    fn check(unit: &str, cone: &str, words: &[&str]) -> UnitCheck {
        UnitCheck {
            check: "test".to_string(),
            language: "x".to_string(),
            unit: PathBuf::from(unit),
            subprocess: Subprocess {
                name: format!("test in {unit}"),
                program: "run".to_string(),
                arguments: words.iter().map(|word| word.to_string()).collect(),
                folder: PathBuf::from(unit),
                configs: Vec::new(),
                generated: Vec::new(),
                cone: Some(cone.to_string()),
                variables: BTreeMap::new(),
                ahead: Vec::new(),
                starts: Vec::new(),
                setup: Vec::new(),
                teardown: Vec::new(),
                workers: None,
                runs_tests: false,
            },
            cone: None,
            reading: None,
            repair: None,
        }
    }

    // A record whose programs each had their result kept under the key
    // given, or not kept where no key is.
    fn record(keys: &[(&str, Option<&str>)]) -> RunReport {
        let instances = keys
            .iter()
            .map(|(name, key)| TaskInvocation {
                id: Some(TaskInvocationId {
                    path: format!("gate/run_subprocess@{name}"),
                    ..TaskInvocationId::default()
                }),
                attempts: vec![TaskAttempt {
                    cache_key: key.map(str::to_string),
                    ..TaskAttempt::default()
                }],
                ..TaskInvocation::default()
            })
            .collect();
        RunReport {
            invocations: vec![TaskInvocation {
                task: "run_subprocess".to_string(),
                id: Some(TaskInvocationId {
                    path: "gate/run_subprocess".to_string(),
                    ..TaskInvocationId::default()
                }),
                instances,
                ..TaskInvocation::default()
            }],
            ..RunReport::default()
        }
    }

    fn verdict(passed: bool) -> [CheckVerdict; 1] {
        [CheckVerdict {
            passed,
            output: String::new(),
        }]
    }

    // The unit `app` standing on `lib`, each holding one file.
    fn standing(app: &str, lib: &str, words: &[&str], key: Option<&str>) -> Standing {
        let digest = format!("{app}{lib}");
        Standing::of(
            &[check("app", &digest, words)],
            &verdict(true),
            vec![
                cone("app", &digest, &[("app/main.x", app)], &["lib"]),
                cone("lib", lib, &[("lib/lib.x", lib)], &[]),
            ],
            &record(&[("test in app", key)]),
        )
    }

    fn told(earlier: Option<&Standing>, now: &Standing) -> String {
        now.cause(earlier, "test in app").to_string()
    }

    #[test]
    fn a_check_ran_for_the_file_that_moved_in_its_cone_wherever_the_file_stands() {
        let before = standing("a1", "l1", &[], Some("k1"));
        assert_eq!(
            told(Some(&before), &standing("a2", "l1", &[], Some("k2"))),
            "app/main.x changed"
        );
        assert_eq!(
            told(Some(&before), &standing("a1", "l2", &[], Some("k2"))),
            "lib/lib.x changed",
            "a file of a unit it stands on is a file of its cone"
        );
        assert_eq!(
            told(Some(&before), &standing("a2", "l2", &[], Some("k2"))),
            "app/main.x and lib/lib.x changed"
        );
    }

    #[test]
    fn a_check_ran_for_what_it_is_started_with_when_that_moved() {
        let before = standing("a1", "l1", &[], Some("k1"));
        assert_eq!(
            told(
                Some(&before),
                &standing("a1", "l1", &["-n", "4"], Some("k2"))
            ),
            "its words changed"
        );
        assert_eq!(
            told(
                Some(&before),
                &standing("a2", "l1", &["-n", "4"], Some("k2"))
            ),
            "its words changed; app/main.x changed"
        );
    }

    #[test]
    fn a_check_nothing_moved_under_ran_for_another_arbiter_or_for_no_result_kept() {
        let before = standing("a1", "l1", &[], Some("k1"));
        assert_eq!(
            now_against(&before, Some("k2")),
            Cause::Arbiter,
            "the same program over the same files is kept under another key by another build"
        );
        assert_eq!(now_against(&before, Some("k1")), Cause::Unkept);
        let failed = Standing::of(
            &[check("app", "a1l1", &[])],
            &verdict(false),
            vec![
                cone("app", "a1l1", &[("app/main.x", "a1")], &["lib"]),
                cone("lib", "l1", &[("lib/lib.x", "l1")], &[]),
            ],
            &record(&[("test in app", None)]),
        );
        assert_eq!(
            now_against(&failed, None),
            Cause::Failed,
            "only a check that passed is answered for"
        );
        let unfinished = standing("a1", "l1", &[], None);
        assert_eq!(now_against(&unfinished, Some("k1")), Cause::Unkept);
        assert_eq!(
            standing("a1", "l1", &[], Some("k1")).cause(None, "test in app"),
            Cause::First
        );
    }

    fn now_against(before: &Standing, key: Option<&str>) -> Cause {
        standing("a1", "l1", &[], key).cause(Some(before), "test in app")
    }

    #[test]
    fn many_files_are_told_by_the_first_two_and_a_count() {
        let cause = Cause::Moved {
            parts: Vec::new(),
            files: ["a", "b", "c", "d"].map(PathBuf::from).to_vec(),
            unnamed: false,
        };
        assert_eq!(cause.to_string(), "a, b and 2 more files changed");
    }

    #[test]
    fn a_gate_before_whose_cones_told_no_file_was_another_arbiter_s() {
        let cones = vec![
            cone("app", "a1l1", &[("app/main.x", "a1")], &["lib"]),
            cone("lib", "l1", &[("lib/lib.x", "l1")], &[]),
        ];
        let unasked =
            Standing::of(&[], &[], cones, &record(&[])).leaving(&[check("app", "a1l1", &[])]);
        assert_eq!(
            told(Some(&unasked), &standing("a1", "l1", &[], Some("k1"))),
            "the gate before was not asked for it, and no stored result answered"
        );
        assert_eq!(
            told(Some(&unasked), &standing("a2", "l1", &[], Some("k1"))),
            "app/main.x changed",
            "a check left unasked still tells what moved since"
        );
        let untold = Standing::of(
            &[check("app", "old", &[])],
            &verdict(true),
            vec![cone("app", "old", &[], &[])],
            &record(&[("test in app", Some("k1"))]),
        );
        assert_eq!(
            standing("a1", "l1", &[], Some("k2")).cause(Some(&untold), "test in app"),
            Cause::Arbiter
        );
    }

    #[test]
    fn a_check_standing_on_a_cone_of_its_own_ran_for_the_file_that_moved_in_it() {
        // The check of `app` standing on one contract, and on the unit's
        // files where its cone stands on the unit.
        let stood = |digest: &str, contract: &str, app: &str, stands_on: &[&str]| {
            let own = cone("", digest, &[("api/shop.proto", contract)], stands_on).cone;
            let held = UnitCheck {
                cone: Some(own),
                ..check("app", digest, &[])
            };
            Standing::of(
                &[held],
                &verdict(true),
                vec![cone("app", app, &[("app/main.x", app)], &[])],
                &record(&[("test in app", Some("k"))]),
            )
        };
        assert_eq!(
            told(
                Some(&stood("d1", "c1", "a1", &[])),
                &stood("d2", "c2", "a2", &[])
            ),
            "api/shop.proto changed",
            "a file of its unit is none of its cone"
        );
        assert_eq!(
            told(
                Some(&stood("d1", "c1", "a1", &["app"])),
                &stood("d2", "c1", "a2", &["app"])
            ),
            "app/main.x changed",
            "a file of a unit its cone stands on is a file of its cone"
        );
    }

    #[test]
    fn a_cone_no_unit_s_cone_names_is_told_as_what_the_check_stands_on() {
        let stood = |digest: &str| {
            Standing::of(
                &[check("app", digest, &[])],
                &verdict(true),
                vec![cone("app", "another", &[("app/main.x", "a1")], &[])],
                &record(&[("test in app", Some("k"))]),
            )
        };
        assert_eq!(
            told(Some(&stood("c1")), &stood("c2")),
            "what it stands on changed"
        );
    }
}
