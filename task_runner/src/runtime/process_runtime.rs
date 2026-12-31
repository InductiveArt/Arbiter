use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::path::PathBuf;
use std::process::Child;
use std::process::Command;
use std::process::Stdio;
use std::time::Duration;

use crate::kernel::child::exited;
use crate::kernel::child::kill;
use crate::kernel::child::own_group;
use crate::kernel::child::reap;
use crate::kernel::child::terminate;
use crate::kernel::printed::STDERR_FILE;
use crate::kernel::printed::STDOUT_FILE;
use crate::kernel::pump::Pump;
use crate::protocol::attempt_environment::SLOTS_HELD;
use crate::protocol::attempt_folder::STARTED_FILE;
use crate::record::refusal::RefusalReason;
use crate::runtime::ended::Ended;
use crate::runtime::task_runtime::TaskRuntime;

// Attempts as processes of the task executable: each is handed the words
// given, then its folder, leads a process group of its own, so what it starts
// is stopped with it, has its output pumped to disk up to the cap, and its
// pumps are given this long to drain once it ended.
pub struct ProcessRuntime {
    task_executable: PathBuf,
    arguments: Vec<String>,
    cap: u64,
    drain: Duration,
}

impl ProcessRuntime {
    pub fn new(
        task_executable: PathBuf,
        arguments: Vec<String>,
        cap: u64,
        drain: Duration,
    ) -> ProcessRuntime {
        ProcessRuntime {
            task_executable,
            arguments,
            cap,
            drain,
        }
    }
}

// One attempt out as a process: the child, its folder, and the pumps carrying
// its output to disk.
pub struct ProcessHandle {
    child: Child,
    dir: PathBuf,
    stdout: Pump,
    stderr: Pump,
}

impl TaskRuntime for ProcessRuntime {
    type TaskHandle = ProcessHandle;

    fn verify(&self) -> Vec<RefusalReason> {
        let reason = match fs::metadata(&self.task_executable) {
            Ok(meta) if !meta.is_file() => Some("it is not a file".to_string()),
            Ok(meta) if meta.permissions().mode() & 0o111 == 0 => {
                Some("it is not executable".to_string())
            }
            Ok(_) => None,
            Err(error) => Some(error.to_string()),
        };
        reason
            .map(|reason| RefusalReason::NoTaskExecutable {
                path: self.task_executable.clone(),
                reason,
            })
            .into_iter()
            .collect()
    }

    fn start(&mut self, dir: &Path, slots_held: Option<&Path>) -> Result<ProcessHandle, String> {
        let mut command = Command::new(&self.task_executable);
        command
            .args(&self.arguments)
            .arg(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(folder) = slots_held {
            command.env(SLOTS_HELD, folder);
        }
        own_group(&mut command);
        let mut child = command.spawn().map_err(|error| error.to_string())?;
        let stdout = Pump::new(child.stdout.take(), dir.join(STDOUT_FILE), self.cap);
        let stderr = Pump::new(child.stderr.take(), dir.join(STDERR_FILE), self.cap);
        Ok(ProcessHandle {
            child,
            dir: dir.to_path_buf(),
            stdout,
            stderr,
        })
    }

    fn started(&self, handle: &ProcessHandle) -> bool {
        handle.dir.join(STARTED_FILE).exists()
    }

    fn stop(&mut self, handle: &ProcessHandle) {
        let _ = terminate(&handle.child, true);
    }

    fn force(&mut self, handle: &ProcessHandle) {
        let _ = kill(&handle.child, true);
    }

    // A group leader that ended is seen before it is reaped, while its pid is
    // still held, so what it left behind in its group is ended with it.
    fn poll(&mut self, handle: &mut ProcessHandle) -> Option<Ended> {
        let result = match exited(&handle.child) {
            Ok(true) => {
                let _ = kill(&handle.child, true);
                reap(&mut handle.child, true)
            }
            Ok(false) => reap(&mut handle.child, false),
            Err(error) => Err(error),
        };
        let (reaped, fault) = match result {
            Ok(None) => return None,
            Ok(Some(reaped)) => (Some(reaped), None),
            Err(error) => (
                None,
                Some(format!("the task process could not be reaped: {error}")),
            ),
        };
        let stdout = handle.stdout.finish(self.drain);
        let stderr = handle.stderr.finish(self.drain);
        Some(Ended {
            program: self.task_executable.display().to_string(),
            args: vec![handle.dir.display().to_string()],
            exit_code: reaped.as_ref().and_then(|reaped| reaped.exit_code),
            signal: reaped.as_ref().and_then(|reaped| reaped.signal),
            usage: reaped.map(|reaped| reaped.usage).unwrap_or_default(),
            stdout,
            stderr,
            fault,
        })
    }
}
