use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

use serde::de::DeserializeOwned;

use crate::contract::RunReport;
use crate::contract::TaskInvocation;
use crate::execution::run_folder::OUTPUTS_DIR;
use crate::execution::run_folder::RUN_FILE;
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

// How long each invocation took when a run the folder keeps last ran it, by
// its path: the newest attempt at it that was run, never one replayed, which
// tells nothing of how long the work takes.
pub fn took(runs: &Path) -> HashMap<String, Duration> {
    let mut took = HashMap::new();
    for earlier in kept(runs).into_iter().filter_map(read) {
        let each = earlier
            .invocations
            .iter()
            .flat_map(|invocation| Some(invocation).into_iter().chain(&invocation.instances));
        for (path, ran) in each.filter_map(ran) {
            took.entry(path).or_insert(ran);
        }
    }
    took
}

fn ran(invocation: &TaskInvocation) -> Option<(String, Duration)> {
    let last = invocation.attempts.last().filter(|last| !last.replayed)?;
    Some((invocation.id().path.clone(), last.resources().wall()))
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
