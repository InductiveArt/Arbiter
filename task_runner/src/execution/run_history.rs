use std::collections::HashMap;
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::process;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde::Serialize;

use crate::contract::RunReport;
use crate::contract::TaskAttempt;
use crate::contract::TaskInvocation;
use crate::execution::run_folder::MEASURES_FILE;
use crate::execution::run_folder::RUNS_DIR;
use crate::execution::run_folder::RUN_FILE;
use crate::value::kept_folders::OUTPUTS_DIR;
use crate::value::task_output_store::TaskOutputStore;

// The record of each run kept beside the one given and begun before it, the
// newest first, each read when it is asked for. A run whose record does not
// read is passed over.
pub fn before(record: &RunReport) -> impl Iterator<Item = RunReport> {
    let run = record.dir();
    let beside = run.parent().map(kept).unwrap_or_default();
    beside
        .into_iter()
        .filter(move |folder| *folder < run)
        .filter_map(read)
}

// The folder of each run the folder keeps, the newest first.
fn kept(runs: &Path) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = fs::read_dir(runs)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .collect();
    folders.sort();
    folders.reverse();
    folders
}

// The record a run left in its folder: none while the run is still going.
fn read(folder: PathBuf) -> Option<RunReport> {
    RunReport::read(&folder.join(RUN_FILE)).ok()
}

// What a run measured of an invocation when it ran it: how long it took,
// and how many cores it used meanwhile, the CPU time of its body and of
// every process it ran over the time it took, never less than one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Measure {
    pub took: Duration,
    pub cores: usize,
}

impl Measure {
    // A core is counted once a tenth of it is used: one more for a breath
    // of a helper thread would double what a program of one thread holds.
    fn of(attempt: &TaskAttempt) -> Measure {
        let resources = attempt.resources();
        let processes = resources.processes.iter().map(|process| {
            let usage = process.usage();
            Duration::from_nanos(usage.user_nanos + usage.system_nanos)
        });
        let used = resources.cpu().unwrap_or_default() + processes.sum::<Duration>();
        let took = resources.wall();
        let cores = if took.is_zero() {
            1.0
        } else {
            (used.as_secs_f64() / took.as_secs_f64() - 0.1).ceil()
        };
        Measure {
            took,
            cores: cores.max(1.0) as usize,
        }
    }
}

// What a run in the root last measured of each invocation, by its path: the
// newest attempt at it that was run, never one replayed, which tells
// nothing of what the work takes. The runs the root keeps tell it, and the
// root remembers it of those it keeps no longer.
pub fn measures(root: &Path) -> HashMap<String, Measure> {
    let remembered = fs::read(root.join(MEASURES_FILE)).ok();
    let mut measures: HashMap<String, Measure> = remembered
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let mut told = HashSet::new();
    for earlier in kept(&root.join(RUNS_DIR)).into_iter().filter_map(read) {
        let each = earlier
            .invocations
            .iter()
            .flat_map(|invocation| Some(invocation).into_iter().chain(&invocation.instances));
        for (path, measure) in each.filter_map(ran) {
            if told.insert(path.clone()) {
                measures.insert(path, measure);
            }
        }
    }
    measures
}

// The root remembers what its runs measured, so a measure outlives the
// record it was read from. Written beside and moved into place: a run
// reading meanwhile reads it whole.
pub fn remember(root: &Path) -> io::Result<()> {
    let bytes = serde_json::to_vec(&measures(root)).map_err(io::Error::other)?;
    let beside = root.join(format!("{MEASURES_FILE}.{}", process::id()));
    fs::write(&beside, bytes)?;
    fs::rename(beside, root.join(MEASURES_FILE))
}

fn ran(invocation: &TaskInvocation) -> Option<(String, Measure)> {
    let last = invocation.attempts.last().filter(|last| !last.replayed)?;
    Some((invocation.id().path.clone(), Measure::of(last)))
}

// What the task's last attempt left in the run, read from the outputs kept
// beside the runs: none where it left nothing, where what it left is kept no
// longer, or where it does not read as the type asked for.
pub fn left<T: DeserializeOwned>(record: &RunReport, task: &str) -> Option<T> {
    let root = record.dir().parent()?.parent()?.to_path_buf();
    let hash = record.attempt(task)?.output_hash()?;
    let kept = TaskOutputStore::at(root.join(OUTPUTS_DIR))
        .read(&hash)
        .ok()?;
    kept.decoded().ok()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::Measure;
    use crate::contract::ProcessRecord;
    use crate::contract::Resources;
    use crate::contract::TaskAttempt;
    use crate::contract::Usage;

    // An attempt whose body took the wall and used the CPU time given, with
    // one process for each pair of user and system time.
    fn attempt(wall: u64, body: Option<u64>, processes: &[(u64, u64)]) -> TaskAttempt {
        let millis = |millis: u64| millis * 1_000_000;
        TaskAttempt {
            resources: Some(Resources {
                wall_nanos: millis(wall),
                cpu_nanos: body.map(millis),
                processes: processes
                    .iter()
                    .map(|&(user, system)| ProcessRecord {
                        usage: Some(Usage {
                            user_nanos: millis(user),
                            system_nanos: millis(system),
                            ..Usage::default()
                        }),
                        ..ProcessRecord::default()
                    })
                    .collect(),
            }),
            ..TaskAttempt::default()
        }
    }

    #[test]
    fn an_attempt_used_as_many_cores_as_its_cpu_time_fills_of_the_time_it_took() {
        let cores = |attempt: &TaskAttempt| Measure::of(attempt).cores;
        assert_eq!(
            cores(&attempt(1000, None, &[])),
            1,
            "one that waited used one"
        );
        assert_eq!(cores(&attempt(1000, Some(5), &[(900, 150)])), 1);
        assert_eq!(
            cores(&attempt(1000, Some(5), &[(2500, 700)])),
            4,
            "the user and system time of each process count, over the time the body took"
        );
        assert_eq!(
            cores(&attempt(1000, None, &[(600, 0), (1700, 0)])),
            3,
            "every process the body ran counts"
        );
        assert_eq!(
            cores(&attempt(1000, None, &[(600, 0), (1500, 0)])),
            2,
            "a tenth of a core more is not one more core"
        );
        assert_eq!(
            cores(&attempt(0, None, &[(10, 0)])),
            1,
            "no time taken tells one"
        );
        assert_eq!(
            Measure::of(&attempt(1000, None, &[])).took,
            Duration::from_secs(1)
        );
    }
}
