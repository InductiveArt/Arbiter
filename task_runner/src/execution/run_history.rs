use std::fs;
use std::path::PathBuf;

use serde::de::DeserializeOwned;

use crate::contract::RunReport;
use crate::execution::run_folder::OUTPUTS_DIR;
use crate::execution::run_folder::RUN_FILE;
use crate::value::task_output_store::TaskOutputStore;

// The record of each run kept beside the one given and begun before it, the
// newest first, each read when it is asked for. A run whose record does not
// read is passed over.
pub fn before(record: &RunReport) -> impl Iterator<Item = RunReport> {
    let run = record.dir();
    let beside = run.parent().and_then(|runs| fs::read_dir(runs).ok());
    let mut older: Vec<PathBuf> = beside
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|folder| *folder < run)
        .collect();
    older.sort();
    older
        .into_iter()
        .rev()
        .filter_map(|folder| RunReport::read(&folder.join(RUN_FILE)).ok())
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
