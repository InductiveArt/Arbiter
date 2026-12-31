use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::process::Stdio;
use std::thread;
use std::time::Duration;
use std::time::Instant;

use task_runner::context::task_context::TaskContext;
use task_runner::declaration::pull::At;
use task_runner::declaration::pull::In;
use task_runner::declaration::task::Task;
use task_runner::kernel::printed::STDERR_FILE;
use task_runner::kernel::printed::STDOUT_FILE;
use task_runner::record::task_failure::TaskFailure;

use crate::digest::Digest;
use crate::file::File;
use crate::place::Place;
use crate::subprocess::Subprocess;
use crate::subprocess::SubprocessExit;
use crate::subprocess::HANDED;
use crate::subprocess::PACK;
use crate::subprocess::STAGED;
use crate::toolchains::command;
use crate::toolchains::lend;

// The folders, in the one kept for a run, holding what its program, its setup
// and its teardown print.
const PROGRAM: &str = "output";
const SETUP: &str = "setup";
const TEARDOWN: &str = "teardown";

// How long a program told to stop has its system torn down for, and how long
// the run asking it to stop allows for that and for telling what it printed.
const TEARDOWN_ONCE_STOPPED: Duration = Duration::from_secs(20);
pub const STOP_GRACE: Duration = Duration::from_secs(30);

pub fn run_subprocess_task() -> Task {
    Task::new(
        "run_subprocess",
        |context: &mut TaskContext, (subprocess, place): (In<Subprocess>, At<Place>)| {
            run_subprocess(context, &subprocess, &place)
        },
    )
    .within(Duration::from_secs(30 * 60))
    .cached_when(SubprocessExit::exited_with_zero)
    .line(
        "starts one program in its folder where the repository stands, the configs it is \
         handed written in its own folder, keeps all it prints as it prints it and tells how it \
         ended, with every file it left in the staging folder it was handed; an exit other than \
         0 is told, never failed, as is one stopped before it ended, and only an exit with 0 is \
         taken from the cache, wherever the repository stood when the program ran",
    )
}

// The program run with what it is handed and all it prints kept in the
// attempt's own folder. A run told to stop still tells its program's exit:
// stopped before it ended, with all it had printed.
fn run_subprocess(
    context: &mut TaskContext,
    subprocess: &Subprocess,
    place: &Place,
) -> Result<SubprocessExit, TaskFailure> {
    let kept = context.dir().to_path_buf();
    let begun = Instant::now();
    run_subprocess_in(context, subprocess, place, &kept).or_else(|failure| {
        if context.checkpoint().is_ok() {
            return Err(failure);
        }
        let exit = stopped(subprocess, place, &kept, begun.elapsed());
        context.note(format!("ended: {}", exit.ended(&subprocess.program)));
        Ok(exit)
    })
}

// The exit of a run told to stop, read from what its program had printed, or
// from what its setup had where the program had not begun.
fn stopped(subprocess: &Subprocess, place: &Place, kept: &Path, ran: Duration) -> SubprocessExit {
    let printed = |phase: &str, file: &str| {
        let bytes = fs::read(kept.join(phase).join(file)).unwrap_or_default();
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let read = |phase: &str| SubprocessExit {
        code: None,
        signal: None,
        stdout: printed(phase, STDOUT_FILE),
        stderr: printed(phase, STDERR_FILE),
        staged: Vec::new(),
        repository: fs::canonicalize(&place.repository)
            .unwrap_or_else(|_| place.repository.clone()),
        stopped_after: Some(ran),
    };
    match subprocess.setup.first() {
        Some(setup) if !kept.join(PROGRAM).exists() => SubprocessExit {
            stdout: String::new(),
            stderr: told(SETUP, setup, &read(SETUP)),
            ..read(SETUP)
        },
        _ => read(PROGRAM),
    }
}

// Where a program and what runs around it start on this machine: the folder,
// the folders programs are found in ahead of the machine's own, and the
// repository holding the folder, as the disk resolves it.
struct Stand {
    folder: PathBuf,
    ahead: Vec<PathBuf>,
    repository: PathBuf,
}

impl Stand {
    // The program ready to start there, found as the folders ahead have it.
    fn command(&self, program: &str) -> Result<Command, String> {
        let mut command = command(program, &self.ahead)?;
        command.current_dir(&self.folder);
        Ok(command)
    }
}

// How the program ended is told as it ended: only a program that could not
// be run fails the task. The place gives each folder the program is told
// with its path on this machine. Its configs, all it prints and what it
// stages are kept in the folder given, so nothing changes in the folder the
// program runs in unless the program itself writes there.
pub fn run_subprocess_in(
    context: &mut TaskContext,
    subprocess: &Subprocess,
    place: &Place,
    kept: &Path,
) -> Result<SubprocessExit, TaskFailure> {
    let folder = place.at(&subprocess.folder);
    context.note(format!("folder: {}", folder.display()));
    if !folder.is_dir() {
        return Err(TaskFailure::from(format!(
            "no folder at {}",
            folder.display()
        )));
    }
    let stand = Stand {
        folder,
        ahead: place.folders(&subprocess.ahead),
        repository: fs::canonicalize(&place.repository)
            .map_err(|error| unread(&place.repository, &error))?,
    };
    let arguments = handed(context, subprocess, place, kept)?;
    let mut variables: BTreeMap<String, String> = subprocess
        .variables
        .iter()
        .map(|(name, value)| (name.clone(), place.given(value)))
        .collect();
    let mut beside = Vec::new();
    let mut failed = None;
    if let Some((program, words)) = subprocess.setup.split_first() {
        let file = kept.join("handed");
        fs::write(&file, "").map_err(|error| unwritten(&file, &error))?;
        variables.insert(HANDED.to_string(), file.to_string_lossy().to_string());
        let ended = phase(
            context,
            &stand,
            program,
            words,
            &variables,
            &kept.join(SETUP),
        )
        .inspect_err(|_| torn_down_unheld(&stand, &subprocess.teardown, &variables))?;
        variables.remove(HANDED);
        let written = fs::read_to_string(&file).map_err(|error| unread(&file, &error))?;
        fs::remove_file(&file).map_err(|error| unwritten(&file, &error))?;
        if !ended.exited_with_zero() {
            beside.push(told(SETUP, program, &ended));
            failed = Some((ended.code, ended.signal));
        } else {
            match handed_variables(&written) {
                Ok(more) => variables.extend(more),
                Err(line) => {
                    beside.push(format!(
                        "the setup handed the line `{line}`, which names no variable\n"
                    ));
                    failed = Some((Some(1), None));
                }
            }
        }
    }
    let finished = match failed {
        Some(_) => None,
        None => {
            let mut command = stand
                .command(&subprocess.program)
                .map_err(TaskFailure::from)?;
            lend(&mut command, &subprocess.starts).map_err(TaskFailure::from)?;
            command.args(&arguments).envs(&variables);
            let output = kept.join(PROGRAM);
            for stream in [STDOUT_FILE, STDERR_FILE] {
                context.note(format!("{stream}: {}", output.join(stream).display()));
            }
            let finished = context.command(&mut command, &output).inspect_err(|_| {
                torn_down_unheld(&stand, &subprocess.teardown, &variables);
            })?;
            Some(finished)
        }
    };
    if let Some((program, words)) = subprocess.teardown.split_first() {
        let ended = phase(
            context,
            &stand,
            program,
            words,
            &variables,
            &kept.join(TEARDOWN),
        )?;
        if !ended.exited_with_zero() {
            beside.push(told(TEARDOWN, program, &ended));
            failed = failed.or(Some((ended.code, ended.signal)));
        }
    }
    let (status, stdout, mut stderr) = match finished {
        None => (None, Vec::new(), Vec::new()),
        Some(finished) => (
            Some((finished.status.code(), finished.status.signal())),
            finished.stdout,
            finished.stderr,
        ),
    };
    // The program's own exit is told first when it failed; else what failed
    // beside it; else its exit with 0.
    let (code, signal) = status
        .filter(|ended| *ended != (Some(0), None))
        .or(failed)
        .or(status)
        .unwrap_or((None, None));
    for told in beside {
        stderr.extend(told.into_bytes());
    }
    let staged = if subprocess.stages() {
        let folder = staging_folder(kept);
        staged_files(&folder, &folder).map_err(|error| unread(&folder, &error))?
    } else {
        Vec::new()
    };
    let exit = SubprocessExit {
        code,
        signal,
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
        staged,
        repository: stand.repository,
        stopped_after: None,
    };
    context.note(format!("ended: {}", exit.ended(&subprocess.program)));
    Ok(exit)
}

// The setup or the teardown started where the program is, with the
// variables given, and how it ended with all it printed, kept in the folder
// given.
fn phase(
    context: &mut TaskContext,
    stand: &Stand,
    program: &str,
    words: &[String],
    variables: &BTreeMap<String, String>,
    printed: &Path,
) -> Result<SubprocessExit, TaskFailure> {
    let mut command = stand.command(program).map_err(TaskFailure::from)?;
    command.args(words).envs(variables);
    let finished = context.command(&mut command, printed)?;
    Ok(SubprocessExit {
        code: finished.status.code(),
        signal: finished.status.signal(),
        stdout: String::from_utf8_lossy(&finished.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&finished.stderr).into_owned(),
        staged: Vec::new(),
        repository: stand.repository.clone(),
        stopped_after: None,
    })
}

// The teardown of a run that was stopped: started outside the attempt, which
// would kill it at once, so what the setup may have brought up does not
// outlive the run, and given a time of its own, so the run still tells its
// exit before it is ended by force. How it ends is not told: the run has
// failed already.
fn torn_down_unheld(stand: &Stand, teardown: &[String], variables: &BTreeMap<String, String>) {
    if let Some((program, words)) = teardown.split_first() {
        let started = stand.command(program).ok().and_then(|mut command| {
            command
                .args(words)
                .envs(variables)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok()
        });
        let Some(mut child) = started else {
            return;
        };
        let due = Instant::now() + TEARDOWN_ONCE_STOPPED;
        while matches!(child.try_wait(), Ok(None)) {
            if Instant::now() >= due {
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
            thread::sleep(Duration::from_millis(5));
        }
    }
}

// A setup or a teardown that did not finish, told as its own beside what the
// program printed: how it ended, then all it printed.
fn told(phase: &str, program: &str, ended: &SubprocessExit) -> String {
    format!(
        "the {phase} did not finish: {}\n{}{}",
        ended.ended(program),
        ended.stdout,
        ended.stderr
    )
}

// The variables a setup handed, one `NAME=value` a line; else the first line
// that names none.
fn handed_variables(written: &str) -> Result<BTreeMap<String, String>, String> {
    written
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| match line.split_once('=') {
            Some((name, value)) if !name.trim().is_empty() => {
                Ok((name.trim().to_string(), value.to_string()))
            }
            _ => Err(line.to_string()),
        })
        .collect()
}

// The words handed to the program, each folder a word of the place stands
// for given: the configs written in the folder given, each naming the
// generated files where the place has them, and `{pack}` given where they
// were written, then the staging folder made empty in the folder given and
// handed where a word asks for it.
fn handed(
    context: &mut TaskContext,
    subprocess: &Subprocess,
    place: &Place,
    kept: &Path,
) -> Result<Vec<String>, TaskFailure> {
    let mut words: Vec<String> = subprocess
        .arguments
        .iter()
        .map(|word| place.given(word))
        .collect();
    if !subprocess.configs.is_empty() {
        let folder = kept.join("config");
        fs::create_dir_all(&folder).map_err(|error| unwritten(&folder, &error))?;
        let generated: Vec<PathBuf> = subprocess
            .generated
            .iter()
            .map(|file| place.at(file))
            .collect();
        for config in &subprocess.configs {
            if !plain(&config.name) {
                return Err(TaskFailure::from(format!(
                    "the config {} is not a plain file name",
                    config.name
                )));
            }
            let file = folder.join(&config.name);
            fs::write(&file, config.naming(&generated).content)
                .map_err(|error| unwritten(&file, &error))?;
        }
        context.note(format!("configs: {}", folder.display()));
        words = pointed(&words, PACK, &folder);
    }
    if subprocess.stages() {
        let folder = staging_folder(kept);
        fs::create_dir_all(&folder).map_err(|error| unwritten(&folder, &error))?;
        context.note(format!("staged: {}", folder.display()));
        words = pointed(&words, STAGED, &folder);
    }
    Ok(words)
}

// The words with the folder given wherever one names it.
fn pointed(words: &[String], named: &str, folder: &Path) -> Vec<String> {
    let folder = folder.to_string_lossy();
    words
        .iter()
        .map(|word| word.replace(named, &folder))
        .collect()
}

// Where a program stages the files it is run to produce, in the folder kept
// for its run.
fn staging_folder(kept: &Path) -> PathBuf {
    kept.join("staged")
}

// Every file under the folder, by its path from the base with its size and
// the digest of its content, in the order of their paths. A link is never
// followed, so nothing outside the folder is told.
fn staged_files(base: &Path, folder: &Path) -> io::Result<Vec<File>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_dir() {
            files.extend(staged_files(base, &path)?);
        } else if kind.is_file() {
            let content = fs::read(&path)?;
            files.push(Digest::file(
                path.strip_prefix(base).unwrap_or(&path),
                &content,
            ));
        }
    }
    files.sort_by(|one, other| one.path.cmp(&other.path));
    Ok(files)
}

// A name that stays inside the folder it is joined to.
fn plain(name: &str) -> bool {
    Path::new(name).file_name().and_then(OsStr::to_str) == Some(name)
}

fn unwritten(path: &Path, error: &io::Error) -> TaskFailure {
    TaskFailure::from(format!("{} could not be written: {error}", path.display()))
}

fn unread(path: &Path, error: &io::Error) -> TaskFailure {
    TaskFailure::from(format!("{} could not be read: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::env;
    use std::fs;
    use std::path::Path;
    use std::path::PathBuf;
    use std::thread;
    use std::time::Duration;

    use task_runner::context::stop_token::StopToken;
    use task_runner::context::task_context::TaskContext;
    use task_runner::contract::RunId;
    use task_runner::contract::RunRecord;
    use task_runner::contract::TaskAttemptId;
    use task_runner::record::task_failure::TaskFailure;

    use crate::config::Config;
    use crate::digest::Digest;
    use crate::place::Place;
    use crate::subprocess::Subprocess;
    use crate::subprocess::SubprocessExit;

    // A place of its own per test: the files written under `work`, beside the
    // attempt's own folder.
    fn ground(name: &str, written: &[(&str, &str)]) -> PathBuf {
        let root = env::temp_dir().join(format!(
            "arbiter-subprocess-{name}-{}-{}",
            std::process::id(),
            RunId::next()
        ));
        fs::create_dir_all(root.join("work")).expect("the folder is made");
        fs::create_dir_all(root.join("attempt")).expect("the folder is made");
        for (path, content) in written {
            let file = root.join("work").join(path);
            fs::create_dir_all(file.parent().expect("a file sits in a folder"))
                .expect("the folder is made");
            fs::write(file, content).expect("the file is written");
        }
        root
    }

    fn context(root: &Path, cancel: StopToken) -> TaskContext {
        TaskContext::new(
            TaskAttemptId::new(RunId::next(), "run_subprocess", 1),
            cancel,
            root.join("attempt"),
        )
    }

    // The program run where the test's files are written: `work`, beside the
    // attempt's folder, is the repository.
    fn run_subprocess(
        context: &mut TaskContext,
        subprocess: &Subprocess,
    ) -> Result<SubprocessExit, TaskFailure> {
        let place = Place {
            repository: context.dir().with_file_name("work"),
            ..Place::default()
        };
        super::run_subprocess(context, subprocess, &place)
    }

    // A program started in a folder under `work`, by its words.
    fn subprocess(folder: &str, words: &[&str]) -> Subprocess {
        Subprocess {
            name: "probe".to_string(),
            program: words[0].to_string(),
            arguments: words[1..].iter().map(|word| word.to_string()).collect(),
            folder: PathBuf::from(folder),
            configs: Vec::new(),
            generated: Vec::new(),
            cone: None,
            variables: BTreeMap::new(),
            ahead: Vec::new(),
            starts: Vec::new(),
            setup: Vec::new(),
            teardown: Vec::new(),
            workers: None,
            runs_tests: false,
        }
    }

    fn script(script: &str) -> Vec<String> {
        vec!["sh".to_string(), "-c".to_string(), script.to_string()]
    }

    #[test]
    fn a_program_runs_between_its_setup_and_its_teardown_with_what_it_was_given_and_what_the_setup_handed(
    ) {
        let root = ground("around", &[("a/x", "")]);
        let mut context = context(&root, StopToken::new());
        let mut told = subprocess("a", &["sh", "-c", "echo $URL $TOKEN; echo ran >> log"]);
        told.variables = BTreeMap::from([("URL".to_string(), "http://local".to_string())]);
        told.setup =
            script("echo up $URL >> log; echo TOKEN=minted >> \"$ARBITER_ENVIRONMENT_VARIABLES\"");
        told.teardown = script("echo down $TOKEN >> log");

        let exit = run_subprocess(&mut context, &told).expect("the program ran");

        assert_eq!(
            (exit.code, exit.stdout.as_str()),
            (Some(0), "http://local minted\n")
        );
        assert_eq!(
            fs::read_to_string(root.join("work/a/log")).expect("each wrote"),
            "up http://local\nran\ndown minted\n"
        );
        let kept: Vec<String> = fs::read_dir(root.join("attempt"))
            .expect("the attempt's folder is read")
            .map(|entry| {
                entry
                    .expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .to_string()
            })
            .collect();
        assert!(
            !kept.contains(&"handed".to_string()),
            "what the setup handed is not kept past the run: {kept:?}"
        );
        let attempt = context.finished(RunRecord::passed());
        assert_eq!(
            attempt.resources().processes.len(),
            3,
            "each of the three has its account"
        );
        let _ = fs::remove_dir_all(&root);
    }

    // The machine's own uname runs no script; the one linked is a shell,
    // which goes by any name.
    #[test]
    fn a_program_and_each_it_starts_are_found_in_the_folders_ahead_before_the_machine_s_own() {
        let root = ground("ahead", &[("a/x", "")]);
        let linked = root.join("work/linked");
        fs::create_dir_all(&linked).expect("the folder is made");
        std::os::unix::fs::symlink("/bin/sh", linked.join("uname")).expect("a link is made");
        let linked = "{repository}/linked".to_string();
        let mut context = context(&root, StopToken::new());
        let mut named = subprocess("a", &["uname", "-c", "echo named bare"]);
        named.ahead = vec![linked.clone()];
        named.setup = ["uname", "-c", "echo set up >> log"]
            .map(str::to_string)
            .to_vec();
        let mut starting = subprocess("a", &["sh", "-c", "uname -c 'echo in turn'"]);
        starting.ahead = vec![linked];

        let named = run_subprocess(&mut context, &named).expect("the program ran");
        let starting = run_subprocess(&mut context, &starting).expect("the program ran");

        assert_eq!(
            (named.code, named.stdout.as_str()),
            (Some(0), "named bare\n"),
            "{}",
            named.stderr
        );
        assert_eq!(
            fs::read_to_string(root.join("work/a/log")).expect("the setup wrote"),
            "set up\n"
        );
        assert_eq!(
            (starting.code, starting.stdout.as_str()),
            (Some(0), "in turn\n")
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_program_told_apart_from_the_machine_is_started_where_the_place_has_each_folder() {
        let root = ground("placed", &[("a/x", "")]);
        let kept = Place::environment("python", Path::new("a"));
        let place = Place {
            repository: root.join("work"),
            home: root.join("home"),
            environments: [(kept.clone(), root.join("home/environments/7"))].into(),
        };
        let mut context = context(&root, StopToken::new());
        let mut told = subprocess(
            "a",
            &["sh", "-c", "ls; echo $ENVIRONMENT; cat {pack}/tool.toml"],
        );
        told.variables = BTreeMap::from([("ENVIRONMENT".to_string(), format!("{kept}/bin"))]);
        told.configs = vec![Config {
            name: "tool.toml".to_string(),
            content: "\"{generated}\"\n".to_string(),
        }];
        told.generated = vec![PathBuf::from("a/made.py")];

        let exit = super::run_subprocess(&mut context, &told, &place).expect("the program ran");

        assert_eq!(
            exit.stdout,
            format!(
                "x\n{}\n\"{}\"\n",
                root.join("home/environments/7/bin").display(),
                root.join("work/a/made.py").display()
            ),
            "the folder, a variable's word and a generated file are each where the place has them"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_setup_that_fails_starts_no_program_and_is_told_as_its_own_and_the_teardown_still_runs() {
        let root = ground("no-setup", &[("a/x", "")]);
        let mut context = context(&root, StopToken::new());
        let mut told = subprocess("a", &["sh", "-c", "echo ran >> log"]);
        told.setup = script("echo the port is taken >&2; exit 4");
        told.teardown = script("echo down >> log");

        let exit = run_subprocess(&mut context, &told).expect("the setup ran");

        assert_eq!(exit.code, Some(4));
        assert!(
            exit.stderr
                .starts_with("the setup did not finish: sh exited with 4\n")
                && exit.stderr.contains("the port is taken"),
            "the failure is the setup's, with what it printed: {}",
            exit.stderr
        );
        assert_eq!(
            fs::read_to_string(root.join("work/a/log")).expect("the teardown wrote"),
            "down\n"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_teardown_that_fails_fails_a_program_that_passed() {
        let root = ground("no-teardown", &[("a/x", "")]);
        let mut context = context(&root, StopToken::new());
        let mut told = subprocess("a", &["true"]);
        told.teardown = script("echo still up >&2; exit 5");

        let exit = run_subprocess(&mut context, &told).expect("the program ran");

        assert_eq!(exit.code, Some(5));
        assert!(
            exit.stderr
                .contains("the teardown did not finish: sh exited with 5\nstill up"),
            "{}",
            exit.stderr
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_line_the_setup_hands_that_names_no_variable_fails_the_run() {
        let root = ground("mishanded", &[("a/x", "")]);
        let mut context = context(&root, StopToken::new());
        let mut told = subprocess("a", &["true"]);
        told.setup = script("echo minted >> \"$ARBITER_ENVIRONMENT_VARIABLES\"");

        let exit = run_subprocess(&mut context, &told).expect("the setup ran");

        assert_eq!(exit.code, Some(1));
        assert!(
            exit.stderr
                .contains("handed the line `minted`, which names no variable"),
            "{}",
            exit.stderr
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_program_is_started_in_its_folder_and_all_it_prints_is_handed_back_and_kept_each_stream_in_a_file(
    ) {
        let root = ground("printed", &[("a/name", "first\n")]);
        let mut context = context(&root, StopToken::new());
        let told = subprocess("a", &["sh", "-c", "cat name; echo warned >&2"]);
        let exit = run_subprocess(&mut context, &told).expect("the program ran");
        let output = root.join("attempt").join("output");
        assert_eq!(
            exit,
            SubprocessExit {
                code: Some(0),
                signal: None,
                stdout: "first\n".to_string(),
                stderr: "warned\n".to_string(),
                staged: Vec::new(),
                repository: fs::canonicalize(root.join("work")).expect("the folder resolves"),
                stopped_after: None,
            },
            "with where the repository stood, as the disk resolves it"
        );
        assert_eq!(
            fs::read_to_string(output.join("stdout")).expect("kept"),
            "first\n"
        );
        assert_eq!(
            fs::read_to_string(output.join("stderr")).expect("kept"),
            "warned\n"
        );
        let attempt = context.finished(RunRecord::passed());
        assert_eq!(
            attempt.evidence,
            [
                format!("folder: {}", root.join("work").join("a").display()),
                format!("stdout: {}", output.join("stdout").display()),
                format!("stderr: {}", output.join("stderr").display()),
                "ended: sh exited with 0".to_string(),
            ]
        );
        assert_eq!(
            attempt.resources().processes.len(),
            1,
            "the program's account is kept"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_exit_other_than_0_is_told_and_never_fails_the_task() {
        let root = ground("non-zero", &[("a/x", "")]);
        let mut context = context(&root, StopToken::new());
        let exit = run_subprocess(&mut context, &subprocess("a", &["sh", "-c", "exit 3"]))
            .expect("the program ran");
        assert_eq!((exit.code, exit.signal), (Some(3), None));
        let attempt = context.finished(RunRecord::passed());
        assert_eq!(
            attempt.evidence.last().map(String::as_str),
            Some("ended: sh exited with 3")
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_configs_handed_are_written_in_the_attempt_s_folder_where_a_word_holding_pack_points() {
        let root = ground("configs", &[("a/x", "")]);
        let mut context = context(&root, StopToken::new());
        let mut told = subprocess("a", &["cat", "{pack}/ruff.toml"]);
        told.configs = vec![Config {
            name: "ruff.toml".to_string(),
            content: "line-length = 100\n".to_string(),
        }];
        let exit = run_subprocess(&mut context, &told).expect("the program ran");
        assert_eq!(exit.stdout, "line-length = 100\n");
        let written = root.join("attempt").join("config");
        assert!(
            !root.join("work").join("a").join("config").exists(),
            "nothing is written in the folder the program runs in"
        );
        let attempt = context.finished(RunRecord::passed());
        assert!(attempt
            .evidence
            .contains(&format!("configs: {}", written.display())));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn every_file_left_in_the_staging_folder_is_told_by_path_size_and_digest_in_path_order() {
        let root = ground("staged", &[("a/x", "")]);
        let mut context = context(&root, StopToken::new());
        let told = subprocess(
            "a",
            &[
                "sh",
                "-c",
                "mkdir -p {staged}/gen && printf two > {staged}/gen/b_pb.ts \
                 && printf one > {staged}/a_pb.ts && ln -s /etc {staged}/linked",
            ],
        );
        let exit = run_subprocess(&mut context, &told).expect("the program ran");
        let staged = root.join("attempt").join("staged");
        assert_eq!(
            exit.staged,
            [
                Digest::file(Path::new("a_pb.ts"), b"one"),
                Digest::file(Path::new("gen/b_pb.ts"), b"two"),
            ],
            "a link is never followed"
        );
        assert!(
            !root.join("work").join("a").join("staged").exists(),
            "nothing is staged in the folder the program runs in"
        );
        let attempt = context.finished(RunRecord::passed());
        assert!(attempt
            .evidence
            .contains(&format!("staged: {}", staged.display())));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_program_handed_no_staging_folder_is_given_none_and_tells_no_file() {
        let root = ground("unstaged", &[("a/x", "")]);
        let mut context = context(&root, StopToken::new());
        let exit =
            run_subprocess(&mut context, &subprocess("a", &["true"])).expect("the program ran");
        assert!(exit.staged.is_empty());
        assert!(!root.join("attempt").join("staged").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_config_named_as_a_path_is_refused_and_nothing_runs() {
        let root = ground("escape", &[("a/x", "")]);
        let mut told = subprocess("a", &["touch", "ran"]);
        told.configs = vec![Config {
            name: "../escape.toml".to_string(),
            content: "x".to_string(),
        }];
        let failed = run_subprocess(&mut context(&root, StopToken::new()), &told)
            .expect_err("a config is written nowhere but in the attempt's folder");
        assert_eq!(
            failed.reason,
            "the config ../escape.toml is not a plain file name"
        );
        assert!(!root.join("attempt").join("escape.toml").exists());
        assert!(!root.join("work").join("a").join("ran").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_program_ended_by_a_signal_is_told_with_the_signal() {
        let root = ground("signal", &[("a/x", "")]);
        let mut context = context(&root, StopToken::new());
        let exit = run_subprocess(&mut context, &subprocess("a", &["sh", "-c", "kill -9 $$"]))
            .expect("the program ran");
        assert_eq!((exit.code, exit.signal), (None, Some(9)));
        assert_eq!(exit.ended("sh"), "sh was ended by signal 9");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_program_that_cannot_be_started_fails_naming_the_program() {
        let root = ground("absent", &[("a/x", "")]);
        let failed = run_subprocess(
            &mut context(&root, StopToken::new()),
            &subprocess("a", &["arbiter-no-such-program"]),
        )
        .expect_err("nothing ran");
        assert!(
            failed
                .reason
                .starts_with("arbiter-no-such-program could not be started: "),
            "the reason names the program: {}",
            failed.reason
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_folder_that_is_not_there_fails_naming_the_folder() {
        let root = ground("nowhere", &[("a/x", "")]);
        let failed = run_subprocess(
            &mut context(&root, StopToken::new()),
            &subprocess("missing", &["cat", "x"]),
        )
        .expect_err("nothing ran");
        assert_eq!(
            failed.reason,
            format!(
                "no folder at {}",
                root.join("work").join("missing").display()
            )
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_attempt_told_to_stop_still_tears_down_what_its_setup_may_have_brought_up() {
        let root = ground("stopped-up", &[("a/x", "")]);
        let token = StopToken::new();
        token.stop();
        let mut context = context(&root, token);
        let mut told = subprocess("a", &["sleep", "5"]);
        told.teardown = script("echo down >> log");
        told.setup = script("echo pulling; sleep 5");
        let exit = run_subprocess(&mut context, &told).expect("its exit is told all the same");
        assert!(!exit.exited_with_zero());
        assert!(
            exit.stderr
                .starts_with("the setup did not finish: sh was stopped after 0 s"),
            "the program never began: {}",
            exit.stderr
        );
        assert_eq!(
            fs::read_to_string(root.join("work/a/log")).expect("the teardown wrote"),
            "down\n"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_attempt_told_to_stop_kills_the_program_and_tells_what_it_had_printed() {
        let root = ground("stopped", &[("a/x", "")]);
        let token = StopToken::new();
        let mut context = context(&root, token.clone());
        // Told to stop once the program has printed, which it is seen to do
        // while it runs.
        let printed = root.join("attempt/output/stderr");
        thread::spawn(move || {
            while fs::read_to_string(&printed).unwrap_or_default().is_empty() {
                thread::sleep(Duration::from_millis(5));
            }
            token.stop();
        });
        let exit = run_subprocess(
            &mut context,
            &subprocess("a", &["sh", "-c", "echo began; echo waiting >&2; sleep 5"]),
        )
        .expect("its exit is told all the same");
        assert_eq!(
            (exit.stdout.as_str(), exit.stderr.as_str()),
            ("began\n", "waiting\n")
        );
        assert!(!exit.exited_with_zero());
        assert_eq!(
            exit.ended("sh"),
            "sh was stopped after 0 s, before it ended"
        );
        let attempt = context.finished(RunRecord::cancelled());
        assert!(
            attempt.resources().processes[0].killed,
            "the program was killed"
        );
        let _ = fs::remove_dir_all(&root);
    }
}
