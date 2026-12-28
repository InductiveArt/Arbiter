use std::env;
use std::path::PathBuf;

// Arbiter's own home on this machine, apart from the user's: the toolchains it
// provides, their caches, and the environments it prepares. `ARBITER_HOME`
// moves it.
pub fn home() -> PathBuf {
    if let Some(moved) = env::var_os("ARBITER_HOME") {
        return PathBuf::from(moved);
    }
    env::var_os("HOME")
        .map_or_else(env::temp_dir, PathBuf::from)
        .join(".arbiter")
}
