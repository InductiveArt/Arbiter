// How a root is laid out on disk: one folder per run, beside the folders
// holding what outlives them.
pub const RUNS_DIR: &str = "runs";
// What the root's runs measured of each invocation, remembered past them.
pub(crate) const MEASURES_FILE: &str = "measures.json";
// Inside a run: the seeds as files, the pid of the run while it goes, and the
// whole report once it ended.
pub(crate) const SEEDS_DIR: &str = "seeds";
pub const RUNNING_FILE: &str = "running";
pub const RUN_FILE: &str = "run.json";
