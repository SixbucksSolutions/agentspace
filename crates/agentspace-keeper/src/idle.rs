//! The idle backstop: D122's check, as D129 changed it, run by the keeper itself (D130; the pins
//! P0 to P8 of #0297, E1.0-T03-S01, and the architect's ruling R2).
//!
//! RFC 2119 keywords in this file's comments, and the capitals are load-bearing.
//!
//! **This module decides what a check does; `watch` decides when** (P8): at a keeper's first
//! iteration, then every `-IdleIntervalSeconds` from the end of the last check, at the guard's due
//! points, never inside a pass and never in a one-pass run. A check changes no host's state, no
//! hold-off and no exit code.
//!
//! **One check, in order (P6).** Each failing step writes one `idle failed` line and ends the check
//! with nothing done:
//! 1. `leases.json`, read without a lock; not readable or not valid: step `leases`.
//! 2. The turns, from every `*.json` in `<state folder>\milestones\` (P4): step `turns`.
//! 3. The live leases: stored `ready` with `expires_at` after now, and stored `pending`, each
//!    resident (`"resident": true`, D138 R2) or plain. None: the check ends, with no line and no
//!    program, and forgets any warning (R6 of v1.0-T03).
//! 4. Terry's input on the laptop, from `<home>\.claude\projects` (P1): step `laptop`.
//! 5. The gate: nothing more while the deadline is too far off to warn or act before the next check.
//! 6. `status -All` (P7.1): step `status`.
//! 7. Each running host, in the file's order: `status -Host` and the ssh read (P2): step `host`.
//! 8. The deadlines `D = max(L + T, latest end of a running turn)` (P4) and, with a live resident
//!    lease, the resident cap `C = max(L + R, latest end of a running turn)` (D138 R5), and the act
//!    they give: the plain act at `D` while a plain lease is live and `C - W` has not come, else the
//!    whole act at `C` (at `D` with no live resident lease, as before D138).
//! 9. A warning, kept only once its line is written (R4 of v1.0-T03), which stands while no newer
//!    input is found, the deadline moves no later (R5 of v1.0-T03) and the act it was written for
//!    is still the one due.
//! 10. The act, at the later of the deadline and the warning's `acts=` (R5 of v1.0-T03), so never
//!     sooner than `-IdleWarnSeconds` after the warning's line. The whole act: each live lease
//!     released, in file order, then `down -All -Quiet`. The plain act (D138 R4): each live plain
//!     lease released, in file order, then `down -Host <project> -Platform <os/arch> -Quiet` for
//!     each running host that holds no live resident lease, in `status -All`'s order. Then one
//!     `idle acted` line. The warning is forgotten after a whole act, and after a plain act once
//!     every plain release has succeeded, even when a down failed (D138 R4, ruled for #0353).
//!
//! **Every program is started through [`IdleRunner`]**, one of [`crate::Deps`], so no test starts
//! a process unless it means to. The real one is [`ProcessIdleRunner`]: it runs each child in a
//! Windows job object of its own that kills on close, joined before the child can start a process
//! (D138, ruling J1), bounds it, and kills it with its tree at the bound by ending the job, so every
//! descendant ends, a descendant whose parent has already ended included (#0316).
//!
//! **The lines go to `idle.log` in the keeper's state folder (P3)**, never to `board-holder.log`
//! or stdout, and carry UTC times, counts and project or host names only: never a lease ID, an
//! alias or a path.

use crate::Deps;
use crate::args::is_batch;
use crate::guard::{NO_INTERPRETER, full, non_empty};
use crate::log::reason_text;
use agentspace_keeper_api::Clock;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

// ---------------------------------------------------------------------------------------------
// The seams, the files and the bounds.

/// The variable that names a stand-in for the operator, read by the keeper alone (P7).
pub const IDLE_OPERATOR_CMD: &str = "AGENTSPACE_IDLE_OPERATOR_CMD";
/// The variable that names a stand-in for the lease CLI, read by the keeper alone (P7).
pub const IDLE_LEASE_CMD: &str = "AGENTSPACE_IDLE_LEASE_CMD";
/// The variable that names a stand-in for ssh, read by the keeper alone (P7).
pub const IDLE_SSH_CMD: &str = "AGENTSPACE_IDLE_SSH_CMD";

/// The operator's program, beside the keeper's own.
const OPERATOR_FILE: &str = "agentspace-operator.exe";
/// The lease CLI's program, beside the keeper's own.
const LEASE_FILE: &str = "agentspace.exe";

/// The check's log, in the keeper's state folder (P3).
pub(crate) const IDLE_LOG: &str = "idle.log";
/// The folder of the projects' milestone files, in the keeper's state folder (P4).
pub(crate) const MILESTONES: &str = "milestones";

/// `status -All`'s bound (P2).
pub const STATUS_ALL_BOUND: Duration = Duration::from_secs(120);
/// `status -Host`'s bound (P2).
pub const STATUS_HOST_BOUND: Duration = Duration::from_secs(60);
/// The ssh read's bound (P2).
pub const SSH_BOUND: Duration = Duration::from_secs(90);
/// `lease release`'s bound, pinned by the implementer and keeper.md's row 4: lease-api.md gives
/// `release` up to 30 seconds for busy records and at most six connection searches of 10 seconds
/// each, so 120 seconds holds both with room to start the program.
pub const RELEASE_BOUND: Duration = Duration::from_secs(120);
/// `down -All`'s bound, pinned by the implementer: one AWS call per host and no wait for the stop
/// (operator.md, down), so `status -All`'s 120 seconds. `down -Host`'s too (D138 R4): one host's
/// stop, then its alias and a one-hour certificate (operator.md, down), well inside it.
pub const DOWN_BOUND: Duration = Duration::from_secs(120);

/// The platform of a host whose part of `status -All`'s report has no `Platform` line (operator.md,
/// status), which `down -Host` is given as `-Platform` (D138 R4).
const DEFAULT_PLATFORM: &str = "linux/arm64";

/// The exact bytes of a human entry's mark (P1).
pub(crate) const MARK: &[u8] = br#""origin":{"kind":"human"}"#;
/// What starts a timestamp's value in a transcript line (P1).
const TIMESTAMP_KEY: &[u8] = br#""timestamp":""#;
/// The line the remote prints last when it has read the host's transcripts (P2).
const READ_OK: &str = "read-ok";

/// An open of `idle.log` that fails is tried up to 5 times, 50 ms apart (P3).
const OPEN_TRIES: u32 = 5;
const OPEN_GAP: Duration = Duration::from_millis(50);

/// How much a transcript's window reaches past the threshold (P1).
const WINDOW_EXTRA_MS: i64 = 3_600_000;

/// The steps a failed line names (P3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Leases,
    Turns,
    Laptop,
    Status,
    Host,
    Release,
    Down,
    Check,
}

impl Step {
    fn word(self) -> &'static str {
        match self {
            Step::Leases => "leases",
            Step::Turns => "turns",
            Step::Laptop => "laptop",
            Step::Status => "status",
            Step::Host => "host",
            Step::Release => "release",
            Step::Down => "down",
            Step::Check => "check",
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The runner seam.

/// What a child gave back: its exit code (`-1` when the system gave none), and its two streams.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IdleRun {
    pub exit: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// Why a child gave no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdleRunError {
    /// It could not be started: `Windows error <n>.`, or another text that names no path.
    CannotStart(String),
    /// It had not ended, or its streams had not closed, by its bound; it was killed with its tree.
    PastBound,
}

/// The keeper's seam for the idle check's programs (P7): one run of `program` with `args` in the
/// working folder `cwd` (the home folder, keeper.md, Its programs), its stdin empty, its stdout and
/// stderr read whole, inheriting the keeper's environment, bounded at `bound` and killed with its
/// tree when it reaches it. The real one is [`ProcessIdleRunner`]; a test gives a fake, which
/// starts nothing.
pub trait IdleRunner {
    fn run(
        &self,
        program: &Path,
        args: &[String],
        cwd: &Path,
        bound: Duration,
    ) -> Result<IdleRun, IdleRunError>;
}

/// The real [`IdleRunner`]: a child started by `std::process`, with no window of its own, in a job
/// object of its own that kills on close (D138, ruling J1), polled until its bound, and killed with
/// its tree by ending that job. A `.cmd` or `.bat` reaches it as `cmd.exe /d /c <path> <args>`,
/// which it passes to cmd.exe with every argument quoted for cmd.
///
/// **The job holds every descendant, whatever its parent did** (#0316): the child is created
/// suspended, put in the job, and only then let run, so it is in the job before it can start a
/// process of its own, and every process it starts, and every process those start, is in the job
/// too. A grandchild whose parent has ended is still in it. The bound's kill ends the job, and the
/// job's handle is closed when the run returns, which ends anything still in it, so no run leaves a
/// process behind. On a target other than Windows, where the keeper never runs (keeper.md, Where it
/// runs), there is no job, and only the child is killed.
#[derive(Debug, Default)]
pub struct ProcessIdleRunner;

impl ProcessIdleRunner {
    /// The runner.
    pub fn new() -> ProcessIdleRunner {
        ProcessIdleRunner
    }
}

/// How long the kill waits for the job's processes to have ended, then for the child to be reaped:
/// up to 15 seconds in all (keeper.md, When it runs).
const JOB_END_WAIT: Duration = Duration::from_secs(10);
const REAP_WAIT: Duration = Duration::from_secs(5);

/// The child's job, on Windows; nothing elsewhere.
#[cfg(windows)]
type Job = agentspace_keeper_win::KillJob;
#[cfg(not(windows))]
struct Job;

/// A new job for one child, before it is started, or the reason the child cannot be started.
fn new_job() -> Result<Job, IdleRunError> {
    #[cfg(windows)]
    {
        agentspace_keeper_win::KillJob::new()
            .map_err(|e| IdleRunError::CannotStart(windows_error(&e)))
    }
    #[cfg(not(windows))]
    {
        Ok(Job)
    }
}

/// Puts the child, created suspended, in its job and lets it run. On an error the child, which never
/// ran, is killed and reaped, and the run cannot start.
fn join_job(job: &Job, child: &mut Child) -> Result<(), IdleRunError> {
    #[cfg(windows)]
    {
        if let Err(e) = job.adopt_suspended(child) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(IdleRunError::CannotStart(windows_error(&e)));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (job, child);
        Ok(())
    }
}

/// Kills the child with its tree: ends its job and waits for every process in it to have ended,
/// then kills the child itself and reaps it, each wait bounded; a process that cannot be ended is
/// left.
fn kill_tree(job: &Job, child: &mut Child) {
    #[cfg(windows)]
    {
        let _ = job.terminate(JOB_END_WAIT);
    }
    #[cfg(not(windows))]
    {
        let _ = (job, JOB_END_WAIT);
    }
    let _ = child.kill();
    let until = Instant::now() + REAP_WAIT;
    while Instant::now() < until {
        if !matches!(child.try_wait(), Ok(None)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// How often the runner looks whether its child has ended.
const POLL: Duration = Duration::from_millis(20);

/// `Windows error <n>.`, the number alone, for an error of the system (P3: no path, no text of the
/// system's own).
pub(crate) fn windows_error(e: &io::Error) -> String {
    match e.raw_os_error() {
        Some(n) => format!("Windows error {n}."),
        None => "Unknown error.".to_string(),
    }
}

/// Reads a stream whole on a thread of its own; the answer comes once the stream closes.
fn read_whole(stream: Option<impl Read + Send + 'static>) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    match stream {
        Some(mut s) => {
            let spawned = std::thread::Builder::new()
                .name("agentspace-keeper-idle-read".to_string())
                .spawn(move || {
                    let mut buf = Vec::new();
                    let _ = s.read_to_end(&mut buf);
                    let _ = tx.send(buf);
                });
            if spawned.is_err() {
                // No thread, no reader: the stream reads as empty. Its sender went with the
                // closure, so a new one answers.
                let (tx, rx) = mpsc::channel();
                let _ = tx.send(Vec::new());
                return rx;
            }
        }
        None => {
            let _ = tx.send(Vec::new());
        }
    }
    rx
}

/// Whether a run is `cmd.exe /d /c <batch> ...`, the form [`Programs`] gives a `.cmd` or `.bat`.
fn is_cmd_form(program: &Path, args: &[String]) -> bool {
    program
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("cmd.exe"))
        && args.len() >= 3
        && args[0] == "/d"
        && args[1] == "/c"
}

/// One argument quoted for cmd.exe: in double quotes, each `"` in it doubled, so cmd's quote state
/// is open across the whole argument and no `|`, `&`, `<`, `>` or `^` in it is ever cmd's. A batch
/// sees the argument with its quotes and its doubled quotes. `None` for an argument cmd cannot be
/// given safely: one holding a `%`, which cmd expands even in quotes, or a control character.
fn cmd_quote(arg: &str) -> Option<String> {
    if arg.contains('%') || arg.chars().any(char::is_control) {
        return None;
    }
    Some(format!("\"{}\"", arg.replace('"', "\"\"")))
}

/// The text after `cmd.exe /d /c`: the batch's path and its arguments, each quoted for cmd, the
/// whole in one more pair of quotes, which cmd strips (its rule for a `/c` line holding more than
/// two quotes).
pub(crate) fn cmd_line(batch_and_args: &[String]) -> Option<String> {
    let mut parts = Vec::with_capacity(batch_and_args.len());
    for a in batch_and_args {
        parts.push(cmd_quote(a)?);
    }
    Some(format!("\"{}\"", parts.join(" ")))
}

impl IdleRunner for ProcessIdleRunner {
    fn run(
        &self,
        program: &Path,
        args: &[String],
        cwd: &Path,
        bound: Duration,
    ) -> Result<IdleRun, IdleRunError> {
        let mut cmd = Command::new(program);
        cmd.current_dir(cwd);
        if is_cmd_form(program, args) {
            let Some(line) = cmd_line(&args[2..]) else {
                return Err(IdleRunError::CannotStart(
                    "An argument holds a percent sign or a control character, which a batch \
                     cannot be given."
                        .to_string(),
                ));
            };
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.raw_arg("/d").raw_arg("/c").raw_arg(line);
            }
            #[cfg(not(windows))]
            {
                let _ = line;
                cmd.args(args);
            }
        } else {
            cmd.args(args);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            /// `CREATE_NO_WINDOW`: a console child of a keeper with no console of its own would
            /// otherwise open a window on the desktop.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            /// `CREATE_SUSPENDED`: the child runs only once it is in its job (J1).
            const CREATE_SUSPENDED: u32 = 0x0000_0004;
            cmd.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
        }
        // The job is made first, so a job that cannot be made starts nothing. It is dropped, and
        // its handle closed, when the run returns, which ends any process still in it.
        let job = new_job()?;
        let deadline = Instant::now() + bound;
        let mut child = cmd
            .spawn()
            .map_err(|e| IdleRunError::CannotStart(windows_error(&e)))?;
        join_job(&job, &mut child)?;
        let out = read_whole(child.stdout.take());
        let err = read_whole(child.stderr.take());
        let exit = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status.code().unwrap_or(-1),
                Ok(None) => {}
                Err(_) => {
                    kill_tree(&job, &mut child);
                    return Err(IdleRunError::PastBound);
                }
            }
            let now = Instant::now();
            if now >= deadline {
                kill_tree(&job, &mut child);
                return Err(IdleRunError::PastBound);
            }
            std::thread::sleep(POLL.min(deadline - now));
        };
        // A stream a descendant still holds open after the child ended is past the bound too, and
        // that descendant is killed with the job, though its parent has ended (#0316).
        let streams = out
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .and_then(|stdout| {
                err.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    .map(|stderr| (stdout, stderr))
            });
        let Ok((stdout, stderr)) = streams else {
            kill_tree(&job, &mut child);
            return Err(IdleRunError::PastBound);
        };
        Ok(IdleRun {
            exit,
            stdout,
            stderr,
        })
    }
}

// ---------------------------------------------------------------------------------------------
// The programs (P7).

/// Where one program comes from.
enum Source {
    /// Its seam, set and not empty, made full against the keeper's working folder.
    Named { var: &'static str, path: PathBuf },
    /// Beside the keeper's own program, when that has a folder.
    Beside {
        path: Option<PathBuf>,
        missing: &'static str,
    },
    /// The keeper's `-SshExe`.
    SshExe(PathBuf),
}

/// What the keeper resolves once, when its loop starts, for every check: the three programs, the
/// interpreter for a batch, the home folder and the state folder. Each program's file is looked for
/// at each use. It has no `Debug`, as the guard's setup has none.
pub(crate) struct IdleSetup {
    pub(crate) state_dir: PathBuf,
    pub(crate) home: PathBuf,
    operator: Source,
    lease: Source,
    ssh: Source,
    system_root: Option<String>,
}

/// `The operator program is not installed beside this program.`, as the guard's start says it.
const OPERATOR_NOT_BESIDE: &str = "The operator program is not installed beside this program.";
/// The lease CLI, not beside the keeper.
const LEASE_NOT_BESIDE: &str = "The lease program is not installed beside this program.";
/// `-SshExe`, naming no file.
const SSH_MISSING: &str = "The ssh program does not exist.";

impl IdleSetup {
    /// Resolves the programs from the keeper's environment (P7): each seam when it is set and not
    /// empty, else the operator and the lease CLI beside the keeper's own program and ssh at
    /// `-SshExe`.
    pub(crate) fn new(
        var: &dyn Fn(&str) -> Option<OsString>,
        cwd: &Path,
        own_exe: &Path,
        home: &Path,
        state_dir: &Path,
        ssh_exe: &Path,
    ) -> IdleSetup {
        let folder = own_exe
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf);
        let named = |name: &'static str| {
            non_empty(var, name).map(|v| Source::Named {
                var: name,
                path: full(PathBuf::from(v), cwd),
            })
        };
        let operator = named(IDLE_OPERATOR_CMD).unwrap_or(Source::Beside {
            path: folder.as_ref().map(|f| f.join(OPERATOR_FILE)),
            missing: OPERATOR_NOT_BESIDE,
        });
        let lease = named(IDLE_LEASE_CMD).unwrap_or(Source::Beside {
            path: folder.as_ref().map(|f| f.join(LEASE_FILE)),
            missing: LEASE_NOT_BESIDE,
        });
        let ssh = named(IDLE_SSH_CMD).unwrap_or_else(|| Source::SshExe(ssh_exe.to_path_buf()));
        let system_root = non_empty(var, "SystemRoot")
            .map(|v| {
                v.to_string_lossy()
                    .trim_end_matches(['\\', '/'])
                    .to_string()
            })
            .filter(|r| !r.is_empty());
        IdleSetup {
            state_dir: state_dir.to_path_buf(),
            home: home.to_path_buf(),
            operator,
            lease,
            ssh,
            system_root,
        }
    }

    /// The program to start and the arguments before the call's own, or the reason it cannot be
    /// found. A `.cmd` or `.bat` runs through `%SystemRoot%\System32\cmd.exe /d /c`, as the guard's
    /// does.
    fn program(&self, source: &Source) -> Result<(PathBuf, Vec<String>), String> {
        let path = match source {
            Source::Named { var, path } => {
                if !path.is_file() {
                    return Err(format!("The program that {var} names does not exist."));
                }
                path
            }
            Source::Beside { path, missing } => match path {
                Some(p) if p.is_file() => p,
                _ => return Err((*missing).to_string()),
            },
            Source::SshExe(path) => {
                if !path.is_file() {
                    return Err(SSH_MISSING.to_string());
                }
                path
            }
        };
        if !is_batch(&path.to_string_lossy()) {
            return Ok((path.clone(), Vec::new()));
        }
        let Some(root) = self.system_root.as_deref() else {
            return Err(NO_INTERPRETER.to_string());
        };
        let Some(text) = path.to_str() else {
            return Err("The program's path is not text.".to_string());
        };
        Ok((
            PathBuf::from(format!("{root}\\System32\\cmd.exe")),
            vec!["/d".to_string(), "/c".to_string(), text.to_string()],
        ))
    }
}

// ---------------------------------------------------------------------------------------------
// Times.

/// `YYYY-MM-DDTHH:MM:SS[.f]Z` as milliseconds since the Unix epoch, the fraction 1 to 9 digits and
/// truncated to the millisecond; `None` for any other text or a time that is not real.
pub(crate) fn parse_ms(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    if b.len() < 20 || *b.last()? != b'Z' {
        return None;
    }
    let mut whole = String::with_capacity(20);
    whole.push_str(text.get(..19)?);
    whole.push('Z');
    let secs = agentspace_state::parse_time(&whole)?;
    let rest = &text[19..text.len() - 1];
    let ms = if rest.is_empty() {
        0
    } else {
        let digits = rest.strip_prefix('.')?;
        if digits.is_empty() || digits.len() > 9 || !digits.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let mut three: String = digits.chars().take(3).collect();
        while three.len() < 3 {
            three.push('0');
        }
        three.parse::<i64>().ok()?
    };
    secs.checked_mul(1000)?.checked_add(ms)
}

/// A time in milliseconds as a line writes it, `YYYY-MM-DDTHH:MM:SSZ`, truncated to the second.
fn time_text(ms: i64) -> String {
    agentspace_state::format_time(ms.div_euclid(1000))
}

/// The same, rounded up to the second, for a time the check will not act before.
fn time_text_up(ms: i64) -> String {
    time_text(up_to_second(ms))
}

/// A time in milliseconds rounded up to the whole second.
fn up_to_second(ms: i64) -> i64 {
    ms.saturating_add(999).div_euclid(1000).saturating_mul(1000)
}

/// A file's last write as milliseconds since the Unix epoch.
fn modified_ms(t: SystemTime) -> i64 {
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_millis()).unwrap_or(i64::MAX),
        Err(e) => -i64::try_from(e.duration().as_millis()).unwrap_or(i64::MAX),
    }
}

// ---------------------------------------------------------------------------------------------
// The lines (P3).

/// Appends one line to `idle.log`, with the current second as its time: UTF-8 without a byte
/// order mark, one LF, the whole line in one write at the end of the file, opened sharing read,
/// write and delete, as `guard.log` is. An open that fails is tried 5 times, 50 ms apart, and then
/// the line is dropped. Says whether it was written.
pub(crate) fn write_line(state_dir: &Path, clock: &dyn Clock, text: &str) -> bool {
    write_line_at(state_dir, clock, clock.utc_now_ms(), text)
}

/// The same, with the line's time, `at_ms`, read by the caller: the warning reads it first, since
/// its `acts=` and the `W` it waits count from the line's own time (R4 of v1.0-T03).
fn write_line_at(state_dir: &Path, clock: &dyn Clock, at_ms: i64, text: &str) -> bool {
    let line = format!("{} {text}\n", time_text(at_ms));
    let path = state_dir.join(IDLE_LOG);
    let mut tries = 0;
    let mut file = loop {
        tries += 1;
        match open_append(&path) {
            Ok(f) => break f,
            Err(_) if tries >= OPEN_TRIES => return false,
            Err(_) => clock.sleep(OPEN_GAP),
        }
    };
    file.write_all(line.as_bytes()).is_ok()
}

fn open_append(path: &Path) -> io::Result<fs::File> {
    let mut options = OpenOptions::new();
    options.append(true).create(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE.
        options.share_mode(0x1 | 0x2 | 0x4);
    }
    options.open(path)
}

/// `idle failed step=<step>[ host=<host name>] reason=<reason>`, without its time.
pub(crate) fn failed_text(step: Step, host: Option<&str>, reason: &str) -> String {
    let host = host.map_or_else(String::new, |h| format!(" host={h}"));
    format!(
        "idle failed step={}{host} reason={}",
        step.word(),
        reason_text(reason)
    )
}

/// `last=<time|none>`'s value.
fn last_text(last: Option<i64>) -> String {
    last.map_or_else(|| "none".to_string(), time_text)
}

/// `idle warning last=<time|none> acts=<time> resident=<n>`, without its time: `resident=` last,
/// the live resident leases the act it warns of leaves (D138 R6; 0 for the whole act).
pub(crate) fn warning_text(last: Option<i64>, acts_ms: i64, resident: usize) -> String {
    format!(
        "idle warning last={} acts={} resident={resident}",
        last_text(last),
        time_text_up(acts_ms)
    )
}

/// `idle acted last=<time|none> released=<n> of=<m> down=<exit> resident=<n>`, without its time:
/// `resident=` last, the live resident leases the act left (D138 R6; 0 for the whole act).
pub(crate) fn acted_text(
    last: Option<i64>,
    released: usize,
    of: usize,
    down: i32,
    resident: usize,
) -> String {
    format!(
        "idle acted last={} released={released} of={of} down={down} resident={resident}",
        last_text(last)
    )
}

/// The reason of a check that stopped on a panic (P8).
pub(crate) fn panic_reason(message: &str) -> String {
    format!("The check stopped on an error: {message}")
}

// ---------------------------------------------------------------------------------------------
// The turns (P4).

/// A running turn's span, in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Turn {
    pub start_ms: i64,
    pub end_ms: i64,
    pub cap_ms: i64,
}

/// Whether a milestone's name is a turn's: `^v\d+\.\d+-T\d+$`, case-sensitive, ASCII digits.
pub(crate) fn is_turn_name(name: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    let Some(rest) = name.strip_prefix('v') else {
        return false;
    };
    let Some((release, turn)) = rest.split_once("-T") else {
        return false;
    };
    let Some((major, minor)) = release.split_once('.') else {
        return false;
    };
    digits(major) && digits(minor) && digits(turn)
}

/// Every turn-shaped milestone of one copy, or `None` when the copy is not valid (P4; state.md,
/// The milestones copies): not UTF-8 JSON (one leading byte order mark allowed), not an object, no
/// `milestones` array, an element that is not an object with a string `name`, or a turn whose
/// `start` is not a time with `Z` or whose `cap_hours` is not a number greater than 0. Any other
/// element is read for its name alone.
pub(crate) fn turns_of(bytes: &[u8]) -> Option<Vec<Turn>> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let doc: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let list = doc.as_object()?.get("milestones")?.as_array()?;
    let mut turns = Vec::new();
    for entry in list {
        let name = entry.as_object()?.get("name")?.as_str()?;
        if !is_turn_name(name) {
            continue;
        }
        let start_ms = parse_ms(entry.get("start")?.as_str()?)?;
        let cap = entry.get("cap_hours")?.as_f64()?;
        if !cap.is_finite() || cap <= 0.0 {
            return None;
        }
        let cap_ms = (cap * 3_600_000.0).round();
        if cap_ms >= i64::MAX as f64 {
            return None;
        }
        let cap_ms = cap_ms as i64;
        turns.push(Turn {
            start_ms,
            end_ms: start_ms.saturating_add(cap_ms),
            cap_ms,
        });
    }
    Some(turns)
}

/// Every turn-shaped milestone in `<state folder>\milestones\*.json` (P4). A missing folder holds
/// none; a folder that cannot be listed, or a file that cannot be read or is not valid, is the
/// reason of step `turns`.
pub(crate) fn read_turns(state_dir: &Path) -> Result<Vec<Turn>, String> {
    let folder = state_dir.join(MILESTONES);
    let entries = match fs::read_dir(&folder) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(format!(
                "The milestones folder could not be listed: {}",
                windows_error(&e)
            ));
        }
    };
    let mut copies = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| {
            format!(
                "The milestones folder could not be listed: {}",
                windows_error(&e)
            )
        })?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.to_ascii_lowercase().ends_with(".json") {
            continue;
        }
        // A folder under it is never read.
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        copies.push((name, entry.path()));
    }
    copies.sort();
    let mut turns = Vec::new();
    for (name, path) in copies {
        // The copy's file name alone, never its path (keeper.md, Its log).
        let bytes = read_shared(&path).map_err(|e| {
            format!(
                "The milestones copy {name} could not be read: {}",
                windows_error(&e)
            )
        })?;
        let Some(found) = turns_of(&bytes) else {
            return Err(format!("The milestones copy {name} is not valid."));
        };
        turns.extend(found);
    }
    Ok(turns)
}

/// Opens a file for reading, sharing read, write and delete (P1), and reads it whole.
fn read_shared(path: &Path) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    open_shared(path)?.read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn open_shared(path: &Path) -> io::Result<fs::File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(0x1 | 0x2 | 0x4);
    }
    options.open(path)
}

// ---------------------------------------------------------------------------------------------
// Terry's input (P1).

/// Where `needle` first appears in `hay` at or after `from`.
fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() || from > hay.len() - needle.len() {
        return None;
    }
    hay[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

/// The latest `"timestamp":"<time>"` of a line, in milliseconds, among those whose value is a
/// time of P1's form; `None` when it has none.
pub(crate) fn latest_timestamp(line: &[u8]) -> Option<i64> {
    let mut latest: Option<i64> = None;
    let mut at = 0;
    while let Some(p) = find(line, TIMESTAMP_KEY, at) {
        let start = p + TIMESTAMP_KEY.len();
        at = start;
        let Some(len) = line[start..].iter().position(|&c| c == b'"') else {
            break;
        };
        if let Some(t) = std::str::from_utf8(&line[start..start + len])
            .ok()
            .and_then(parse_ms)
        {
            latest = Some(latest.map_or(t, |l| l.max(t)));
        }
    }
    latest
}

/// An input's time, truncated to the whole second (keeper.md, Terry's input).
fn whole_second(ms: i64) -> i64 {
    ms.div_euclid(1000) * 1000
}

/// The latest human input in one transcript: each complete line holding the mark, timed by its
/// latest timestamp, truncated to the second. A last line with no LF is a write in flight, and is
/// not read.
pub(crate) fn latest_in(reader: impl Read) -> io::Result<Option<i64>> {
    let mut reader = BufReader::new(reader);
    let mut line = Vec::new();
    let mut latest: Option<i64> = None;
    loop {
        line.clear();
        let n = reader.read_until(b'\n', &mut line)?;
        if n == 0 || line.last() != Some(&b'\n') {
            return Ok(latest);
        }
        if find(&line, MARK, 0).is_some()
            && let Some(t) = latest_timestamp(&line).map(whole_second)
        {
            latest = Some(latest.map_or(t, |l| l.max(t)));
        }
    }
}

/// The reason of step `laptop` for a link under `<home>\.claude\projects` (R8 of v1.0-T03).
const LINK_FOUND: &str = "A link was found.";

/// Whether `path` is itself a link, a symbolic link or a junction, its own type read without
/// following it. A missing path is not one; it is read_dir's to report.
fn is_link(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) => Ok(m.file_type().is_symlink()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Terry's latest input on the laptop (P1): every `*.jsonl` under `<home>\.claude\projects`, at any
/// depth, whose last write is no older than `window_ms` before `now_ms`. A missing folder, a folder
/// that cannot be listed, a `<home>\.claude` or a folder that is itself a link, an entry whose type
/// cannot be read, a link under the folder, or a file in the window that cannot be opened or read is
/// the reason of step `laptop`; a folder with no human line in the window is no input.
pub(crate) fn read_laptop(home: &Path, now_ms: i64, window_ms: i64) -> Result<Option<i64>, String> {
    let claude = home.join(".claude");
    let root = claude.join("projects");
    let listed =
        |e: io::Error| format!("The transcripts could not be listed: {}", windows_error(&e));
    // `<home>\.claude` itself, then the folder, each read without following it: either one a link
    // fails the step as a link under the folder does (L1 of D138; R9 of v1.0-T03). The home folder
    // itself is not read (L1). `.claude` is read first, so the folder's own type is never read
    // through a linked `.claude`.
    if is_link(&claude).map_err(listed)? {
        return Err(String::from(LINK_FOUND));
    }
    if is_link(&root).map_err(listed)? {
        return Err(String::from(LINK_FOUND));
    }
    let top = match fs::read_dir(&root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err("The folder does not exist.".to_string());
        }
        // A file at its path included (ERROR_DIRECTORY).
        Err(e) => return Err(listed(e)),
    };
    let since = now_ms.saturating_sub(window_ms);
    let mut latest: Option<i64> = None;
    let mut pending = vec![top];
    while let Some(entries) = pending.pop() {
        for entry in entries {
            let entry = entry.map_err(listed)?;
            // An entry whose type cannot be read is one that cannot be listed. A link, a symbolic
            // link or a junction, to a folder or a file, is never followed and never skipped: it
            // fails the step, so that the check acts on nothing rather than miss Terry's input
            // (R8 of v1.0-T03).
            let kind = entry.file_type().map_err(listed)?;
            if kind.is_symlink() {
                return Err(LINK_FOUND.to_string());
            }
            if kind.is_dir() {
                pending.push(fs::read_dir(entry.path()).map_err(listed)?);
                continue;
            }
            if !kind.is_file() {
                continue;
            }
            let name = entry.file_name();
            if !name
                .to_string_lossy()
                .to_ascii_lowercase()
                .ends_with(".jsonl")
            {
                continue;
            }
            let unreadable =
                |e: io::Error| format!("A transcript could not be read: {}", windows_error(&e));
            // The file's own last write time, not its folder's listing, which NTFS may not have
            // brought up to date for a file held open (keeper.md, Terry's input).
            let modified = fs::metadata(entry.path())
                .and_then(|m| m.modified())
                .map_err(unreadable)?;
            if modified_ms(modified) < since {
                continue;
            }
            let file = open_shared(&entry.path()).map_err(unreadable)?;
            if let Some(t) = latest_in(file).map_err(unreadable)? {
                latest = Some(latest.map_or(t, |l| l.max(t)));
            }
        }
    }
    Ok(latest)
}

/// The remote command of the ssh read (P2), for a window of `minutes`.
pub(crate) fn remote_command(minutes: i64) -> String {
    format!(
        "find ~/.claude/projects -name '*.jsonl' -mmin -{minutes} -print0 2>/dev/null | xargs -0 -r \
         grep -h -F '{}' | grep -o '\"timestamp\":\"[^\"]*Z\"' | sort | tail -1; echo read-ok",
        String::from_utf8_lossy(MARK)
    )
}

/// What a host's ssh read printed (P2; keeper.md, A running host's input): `Ok(None)` for no
/// input, `Ok(Some(t))` for its input, truncated to the second, or the reason it is unreadable.
/// Split at each LF, a CR before it dropped and an empty piece after the last LF ignored, it MUST
/// be zero or one line `"timestamp":"<t>"` and then a last line `read-ok`.
pub(crate) fn parse_remote(stdout: &[u8]) -> Result<Option<i64>, String> {
    let text = String::from_utf8_lossy(stdout);
    let lines: Vec<&str> = text.lines().collect();
    let Some((last, before)) = lines.split_last() else {
        return Err(NO_READ_OK.to_string());
    };
    if *last != READ_OK {
        return Err(NO_READ_OK.to_string());
    }
    match before {
        [] => Ok(None),
        [one] => one
            .strip_prefix("\"timestamp\":\"")
            .and_then(|r| r.strip_suffix('"'))
            .and_then(parse_ms)
            .map(|t| Some(whole_second(t)))
            .ok_or_else(|| NOT_A_TIME.to_string()),
        _ => Err(NOT_A_TIME.to_string()),
    }
}

/// The read's reasons (keeper.md, Its log).
const NO_READ_OK: &str = "The read gave no read-ok line.";
const NOT_A_TIME: &str = "The read gave a line that is not a time.";

// ---------------------------------------------------------------------------------------------
// The hosts (P2, P7.1).

/// One host of `status -All`'s report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReportedHost {
    pub name: String,
    /// The `Platform` line's value, when the report gave one (a host off `linux/arm64`).
    pub platform: Option<String>,
    pub running: bool,
}

/// `status -All`'s hosts, in its order: a host begins at `^Host {6}(\S+) \(`, its platform is an
/// optional `^Platform  (\S+)`, and it runs when a line is exactly `State     running` (P7.1).
pub(crate) fn parse_status_all(stderr: &[u8]) -> Vec<ReportedHost> {
    let text = String::from_utf8_lossy(stderr);
    let mut hosts: Vec<ReportedHost> = Vec::new();
    for raw in text.lines() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = line.strip_prefix("Host      ") {
            let name: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
            if !name.is_empty() && rest[name.len()..].starts_with(" (") {
                hosts.push(ReportedHost {
                    name,
                    platform: None,
                    running: false,
                });
            }
            continue;
        }
        let Some(current) = hosts.last_mut() else {
            continue;
        };
        if let Some(rest) = line.strip_prefix("Platform  ") {
            let value: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
            if !value.is_empty() {
                current.platform = Some(value);
            }
        } else if line == "State     running" {
            current.running = true;
        }
    }
    hosts
}

// ---------------------------------------------------------------------------------------------
// The check (P6).

/// The settings of the check (P5): `-IdleSeconds`, `-IdleWarnSeconds`, `-IdleIntervalSeconds` and
/// `-ResidentSeconds` (D138 R5), which is at least `-IdleSeconds`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct IdleOptions {
    pub threshold_secs: u32,
    pub warn_secs: u32,
    pub interval_secs: u32,
    pub resident_secs: u32,
}

/// Which act a deadline is for (D138 R4 and R5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    /// Every live lease released, then `down -All -Quiet`: the act with no live resident lease, as
    /// before D138, and the act past the resident cap.
    Whole,
    /// Every live plain lease released, then `down -Host` for each running host that holds no live
    /// resident lease: the act at `D` while a resident lease is live and the cap is not near.
    Plain,
}

/// The warning a check wrote (P6, step 9): the deadline, the latest input and the act it was
/// written for, and its `acts=` time, whole seconds, as its line gives it. It is kept only once its
/// line is written (R4 of v1.0-T03), and stands while no newer input is found, the deadline is no
/// later than its own (R5 of v1.0-T03) and the act due is still its own (D138 R5). A check that
/// finds no live lease forgets it, as an act does (R6 of v1.0-T03).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Warning {
    deadline_ms: i64,
    last: Option<i64>,
    acts_ms: i64,
    act: Act,
}

/// The check's state between checks, in the keeper's process alone (P6, step 9).
#[derive(Debug, Default)]
pub(crate) struct IdleState {
    warning: Option<Warning>,
}

/// P4's deadline: `max(L + T, the latest end of a running turn)`, in milliseconds. No input
/// anywhere means the window has passed, so with no running turn either it is long past.
pub(crate) fn deadline(last: Option<i64>, t_ms: i64, turn_end: Option<i64>) -> i64 {
    [last.map(|l| l.saturating_add(t_ms)), turn_end]
        .into_iter()
        .flatten()
        .max()
        .unwrap_or(i64::MIN)
}

/// One live lease: its ID, which goes to `lease release` and nowhere else; whether it is resident
/// (D138 R2); and the name of the host it is on, from its project and platform (keeper.md, A
/// host's key and name), which is the name `status -All` gives that host.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Live {
    id: String,
    resident: bool,
    host: String,
}

/// The live leases, in the file's order.
fn live_leases(leases: &[agentspace_state::Record], now_ms: i64) -> Vec<Live> {
    leases
        .iter()
        .filter(|r| match r.state.as_str() {
            "pending" => true,
            "ready" => r
                .expires_at
                .as_deref()
                .and_then(agentspace_state::parse_time)
                .is_some_and(|e| e.saturating_mul(1000) > now_ms),
            _ => false,
        })
        .map(|r| Live {
            id: r.id.clone(),
            resident: r.resident,
            host: agentspace_hosts::HostKey::new(r.project.as_str(), r.platform.as_str())
                .host_name(),
        })
        .collect()
}

/// A running host's `down -Host` arguments (D138 R4): its project, the host name before its first
/// `.` (a project holds none, keeper.md, A host's key and name), and its platform, the report's
/// `Platform` line or `linux/arm64` when it has none.
pub(crate) fn down_host_args(host: &ReportedHost) -> (String, String) {
    let project = host
        .name
        .split_once('.')
        .map_or(host.name.as_str(), |(p, _)| p)
        .to_string();
    let platform = host
        .platform
        .clone()
        .unwrap_or_else(|| DEFAULT_PLATFORM.to_string());
    (project, platform)
}

/// The words a call's failure is said with.
fn call_reason(what: &str, bound: Duration, e: &IdleRunError) -> String {
    match e {
        IdleRunError::CannotStart(why) => format!("{what} could not be started: {why}"),
        IdleRunError::PastBound => {
            format!("{what} did not end within {} seconds.", bound.as_secs())
        }
    }
}

/// What step 7 found.
enum HostsRead {
    Latest(Option<i64>),
    Unreadable { host: String, reason: String },
}

/// The check's context: the setup, the runner and the clock, the options and the place to log.
struct Check<'a> {
    setup: &'a IdleSetup,
    deps: &'a Deps<'a>,
    options: IdleOptions,
}

impl Check<'_> {
    fn now(&self) -> i64 {
        self.deps.clock.utc_now_ms()
    }

    fn log(&self, text: &str) -> bool {
        write_line(&self.setup.state_dir, self.deps.clock, text)
    }

    fn log_at(&self, at_ms: i64, text: &str) -> bool {
        write_line_at(&self.setup.state_dir, self.deps.clock, at_ms, text)
    }

    fn failed(&self, step: Step, host: Option<&str>, reason: &str) {
        let _ = self.log(&failed_text(step, host, reason));
    }

    fn run(
        &self,
        program: &(PathBuf, Vec<String>),
        args: &[&str],
        bound: Duration,
    ) -> Result<IdleRun, IdleRunError> {
        let mut all = program.1.clone();
        all.extend(args.iter().map(|a| (*a).to_string()));
        self.deps
            .idle
            .run(&program.0, &all, &self.setup.home, bound)
    }

    /// Step 7: each running host, in the report's order; the first that cannot be read ends it.
    fn read_hosts(
        &self,
        operator: &(PathBuf, Vec<String>),
        hosts: &[ReportedHost],
        window_ms: i64,
    ) -> HostsRead {
        let mut latest: Option<i64> = None;
        let minutes = (window_ms + 59_999).div_euclid(60_000);
        for host in hosts.iter().filter(|h| h.running) {
            let unreadable = |reason: String| HostsRead::Unreadable {
                host: host.name.clone(),
                reason,
            };
            // R2: a running host off linux/arm64, one whose part holds a Platform line, cannot be
            // read, so the check acts on nothing.
            if host.platform.is_some() {
                return unreadable("The host is not linux/arm64.".to_string());
            }
            match self.run(
                operator,
                &["status", "-Host", &host.name, "-Quiet"],
                STATUS_HOST_BOUND,
            ) {
                Ok(r) if r.exit == 0 => {}
                Ok(r) => return unreadable(format!("status -Host exited {}.", r.exit)),
                Err(e) => return unreadable(call_reason("status -Host", STATUS_HOST_BOUND, &e)),
            }
            let ssh = match self.setup.program(&self.setup.ssh) {
                Ok(p) => p,
                Err(why) => return unreadable(why),
            };
            let alias = format!("agentspace-host.{}", host.name);
            let remote = remote_command(minutes);
            let read = self.run(
                &ssh,
                &[
                    "-o",
                    "BatchMode=yes",
                    "-o",
                    "ClearAllForwardings=yes",
                    "-o",
                    "ConnectTimeout=30",
                    &alias,
                    &remote,
                ],
                SSH_BOUND,
            );
            match read {
                Ok(r) if r.exit == 0 => match parse_remote(&r.stdout) {
                    Ok(Some(t)) => latest = Some(latest.map_or(t, |l| l.max(t))),
                    Ok(None) => {}
                    Err(reason) => return unreadable(reason),
                },
                Ok(r) => return unreadable(format!("ssh exited {}.", r.exit)),
                Err(e) => return unreadable(call_reason("ssh", SSH_BOUND, &e)),
            }
        }
        HostsRead::Latest(latest)
    }

    /// The whole check, steps 1 to 10.
    fn check(&self, state: &mut IdleState) {
        let t_ms = i64::from(self.options.threshold_secs) * 1000;
        // R, at least T (D138 R5; args.rs refuses less).
        let r_ms = i64::from(self.options.resident_secs)
            .max(i64::from(self.options.threshold_secs))
            * 1000;
        let w_ms = i64::from(self.options.warn_secs) * 1000;
        let i_ms = i64::from(self.options.interval_secs) * 1000;

        // The check's time: the current UTC second when step 1 begins, read once; every step
        // compares against it (keeper.md, A check).
        let now = whole_second(self.now());

        // 1. The lease state, read without a lock.
        let leases = match agentspace_state::read(&self.setup.state_dir) {
            Ok(file) => file.leases,
            Err(e) => {
                use agentspace_state::StoreError;
                let why = match e {
                    StoreError::Unreadable(w)
                    | StoreError::CannotLock(w)
                    | StoreError::Unwritable(w) => w,
                    // The validator's own words could name a lease; the line says only this.
                    StoreError::NotValid(_) => "the state file is not valid".to_string(),
                    StoreError::Busy => "the state file is busy".to_string(),
                };
                self.failed(
                    Step::Leases,
                    None,
                    &format!("Lease state could not be read: {why}"),
                );
                return;
            }
        };

        // 2. The turns.
        let turns = match read_turns(&self.setup.state_dir) {
            Ok(t) => t,
            Err(reason) => {
                self.failed(Step::Turns, None, &reason);
                return;
            }
        };

        // 3. The live leases. None: nothing, no line, no program, and the warning is forgotten, as
        // an act forgets it: a warning is about the leases it would release, so a lease made later
        // gets a warning of its own and its own W (R6 of v1.0-T03).
        let live = live_leases(&leases, now);
        if live.is_empty() {
            state.warning = None;
            return;
        }
        // The live resident and plain leases (D138 R4).
        let residents = live.iter().filter(|l| l.resident).count();
        let plains = live.len() - residents;
        let running: Vec<Turn> = turns
            .into_iter()
            .filter(|t| t.start_ms <= now && now < t.end_ms)
            .collect();
        let turn_end = running.iter().map(|t| t.end_ms).max();
        // The effective threshold: T, or R while a resident lease is live, since its cap counts
        // from an input up to R old (D138 R5), or the longest cap of a running turn (D129), and
        // the transcripts' window an hour past it (P1).
        let base = if residents > 0 { r_ms } else { t_ms };
        let threshold = running.iter().map(|t| t.cap_ms).fold(base, i64::max);
        let window_ms = threshold.saturating_add(WINDOW_EXTRA_MS);

        // 4. The laptop's transcripts; no program has started yet.
        let laptop = match read_laptop(&self.setup.home, now, window_ms) {
            Ok(l) => l,
            Err(reason) => {
                self.failed(Step::Laptop, None, &reason);
                return;
            }
        };

        // 5. The gate: the deadline is at least max(L_laptop + T, the latest turn end), since a
        // host's input can only move it later; with resident leases alone live, the deadline is the
        // cap's, at least max(L_laptop + R, the latest turn end) (D138 R5). While a warning cannot
        // fall due before the next check, nothing more is read.
        let gate_ms = if residents > 0 && plains == 0 {
            r_ms
        } else {
            t_ms
        };
        let lower = [laptop.map(|l| l.saturating_add(gate_ms)), turn_end]
            .into_iter()
            .flatten()
            .max();
        if let Some(lower) = lower
            && now < lower.saturating_sub(w_ms).saturating_sub(i_ms)
        {
            return;
        }

        // 6. status -All.
        let operator = match self.setup.program(&self.setup.operator) {
            Ok(p) => p,
            Err(why) => {
                self.failed(Step::Status, None, &why);
                return;
            }
        };
        let hosts = match self.run(&operator, &["status", "-All"], STATUS_ALL_BOUND) {
            Ok(r) if r.exit == 0 => parse_status_all(&r.stderr),
            // An expired AWS sign-in included.
            Ok(r) => {
                self.failed(
                    Step::Status,
                    None,
                    &format!("status -All exited {}.", r.exit),
                );
                return;
            }
            Err(e) => {
                self.failed(
                    Step::Status,
                    None,
                    &call_reason("status -All", STATUS_ALL_BOUND, &e),
                );
                return;
            }
        };

        // 7. Each running host.
        let hosts_latest = match self.read_hosts(&operator, &hosts, window_ms) {
            HostsRead::Latest(l) => l,
            HostsRead::Unreadable { host, reason } => {
                self.failed(Step::Host, Some(&host), &reason);
                return;
            }
        };

        // 8. The deadlines and the act due. Every step compares against the check's one time, `now`.
        // With no live resident lease: the whole act at D, as before D138. With one: the plain act
        // at D while a plain lease is live and the cap's warning is not yet due, else the whole act
        // at the cap C (D138 R4, R5). R >= T, so C >= D.
        let last = [laptop, hosts_latest].into_iter().flatten().max();
        let plain_deadline = deadline(last, t_ms, turn_end);
        let (deadline, act) = if residents == 0 {
            (plain_deadline, Act::Whole)
        } else {
            let cap = deadline(last, r_ms, turn_end);
            if plains > 0 && now < cap.saturating_sub(w_ms) {
                (plain_deadline, Act::Plain)
            } else {
                (cap, Act::Whole)
            }
        };
        // The live resident leases the act leaves (D138 R6).
        let leaves = match act {
            Act::Plain => residents,
            Act::Whole => 0,
        };

        // 9. The warning (R5 of v1.0-T03). A warning stands while there is no newer input and the
        // deadline is no later than the one it was written for: a turn that ends, or a milestone
        // file that drops one, brings the deadline sooner, and an input that has left the window is
        // older, not newer; the warning already written covers both, with its acts= time. A newer
        // input, or a later deadline, lapses it, and it is forgotten: a new one is due at the new
        // deadline less W. `None`, no input, is older than any input. A warning of another act than
        // the one now due lapses too (D138 R5), so an act never comes on a warning that announced
        // another.
        let standing = state
            .warning
            .filter(|w| last <= w.last && deadline <= w.deadline_ms && w.act == act);
        state.warning = standing;
        let Some(warned) = standing else {
            if now >= deadline.saturating_sub(w_ms) {
                // The W it waits counts from the line's own time, read as it is written (R4 of
                // v1.0-T03), and acts= is a whole second, as the line gives it.
                let at = whole_second(self.now());
                let acts = up_to_second(deadline.max(at.saturating_add(w_ms)));
                // A warning counts only once its line is written (R4 of v1.0-T03): a dropped line
                // is no warning, and the next check tries again, so the act never comes before a
                // warning Terry could see, and never while idle.log cannot be written.
                let written = self.log_at(at, &warning_text(last, acts, leaves));
                if written {
                    state.warning = Some(Warning {
                        deadline_ms: deadline,
                        last,
                        acts_ms: acts,
                        act,
                    });
                }
            }
            return;
        };

        // 10. The act, at the later of the deadline and the warning's acts= (R5 of v1.0-T03): never
        // sooner than the time Terry was told, a deadline that moved earlier included, and so
        // never sooner than W after the warning's line.
        if now < deadline.max(warned.acts_ms) {
            return;
        }
        // After a whole act the keeper forgets its warning, so a lease made later gets a warning
        // of its own (keeper.md, A check, step 10). After the plain act it MUST forget it once
        // every plain release has succeeded, even when a down failed (D138 R4, ruled for #0353):
        // a plain lease made later then gets a warning of its own, a full W ahead, and is never
        // released on the old one. Any other failed step leaves the warning as it was.
        let forget = match act {
            Act::Whole => self.act_whole(&live, last),
            Act::Plain => self.act_plain(&live, &hosts, last),
        };
        if forget {
            state.warning = None;
        }
    }

    /// Releases each of `leases`, in order, through the lease CLI. Says how many were released, or
    /// `None` when one failed, its `step=release` line written and no further release made.
    fn release(&self, leases: &[&Live]) -> Option<usize> {
        let cli = match self.setup.program(&self.setup.lease) {
            Ok(p) => p,
            Err(why) => {
                self.failed(Step::Release, None, &why);
                return None;
            }
        };
        let mut released = 0;
        for lease in leases {
            match self.run(&cli, &["lease", "release", &lease.id], RELEASE_BOUND) {
                // 3 is `not_found`: nothing left to release (lease-api.md, release).
                Ok(r) if r.exit == 0 || r.exit == 3 => released += 1,
                Ok(r) => {
                    self.failed(
                        Step::Release,
                        None,
                        &format!("lease release exited {}.", r.exit),
                    );
                    return None;
                }
                Err(e) => {
                    self.failed(
                        Step::Release,
                        None,
                        &call_reason("lease release", RELEASE_BOUND, &e),
                    );
                    return None;
                }
            }
        }
        Some(released)
    }

    /// One `down` with `args`, named `what` in its reason: `None` when it exited 0, else the
    /// reason its `step=down` line gives. It writes no line.
    fn down_failure(&self, args: &[&str], what: &str) -> Option<String> {
        match self.setup.program(&self.setup.operator) {
            Ok(op) => match self.run(&op, args, DOWN_BOUND) {
                Ok(r) if r.exit == 0 => None,
                Ok(r) => Some(format!("{what} exited {}.", r.exit)),
                Err(e) => Some(call_reason(what, DOWN_BOUND, &e)),
            },
            Err(why) => Some(why),
        }
    }

    /// One `down` with `args`, named `what` in its reason. Says whether it exited 0; otherwise its
    /// `step=down` line is written.
    fn down(&self, args: &[&str], what: &str) -> bool {
        // A down that fails fails the check at step down, with no acted line (keeper.md, Its log:
        // an acted line carries down=0); the releases already made stand.
        match self.down_failure(args, what) {
            Some(why) => {
                self.failed(Step::Down, None, &why);
                false
            }
            None => true,
        }
    }

    /// The whole act: every live lease released, in the file's order, then `down -All -Quiet`,
    /// then the `acted` line with `resident=0`. Says whether it wrote the `acted` line's act whole,
    /// every release and the down.
    fn act_whole(&self, live: &[Live], last: Option<i64>) -> bool {
        let all: Vec<&Live> = live.iter().collect();
        let Some(released) = self.release(&all) else {
            return false;
        };
        if !self.down(&["down", "-All", "-Quiet"], "down -All") {
            return false;
        }
        let _ = self.log(&acted_text(last, released, all.len(), 0, 0));
        true
    }

    /// The plain act (D138 R4): every live plain lease released, in the file's order, then
    /// `down -Host <project> -Platform <os/arch> -Quiet` for each running host of `hosts`, in its
    /// order, that no live resident lease is on, then the `acted` line with `resident=` the live
    /// resident leases it leaves. A down that fails does not stop the others: every host chosen is
    /// downed, and then, when any failed, one `step=down` line names the first failure and no
    /// `acted` line is written (D138 R5, ruled for #0353). A host whose down failed is not downed
    /// again on the same warning, since its plain leases are then released: it is left to the guard
    /// (D56), and is downed again only by a later act on a warning of its own. Says whether every
    /// plain release succeeded, the downs aside, so that the check forgets the warning (D138 R4,
    /// ruled for #0353); a failed release says `false`, and the warning stands for the next check.
    fn act_plain(&self, live: &[Live], hosts: &[ReportedHost], last: Option<i64>) -> bool {
        let plain: Vec<&Live> = live.iter().filter(|l| !l.resident).collect();
        let kept: Vec<&str> = live
            .iter()
            .filter(|l| l.resident)
            .map(|l| l.host.as_str())
            .collect();
        let Some(released) = self.release(&plain) else {
            return false;
        };
        let mut first_failure: Option<String> = None;
        for host in hosts
            .iter()
            .filter(|h| h.running && !kept.contains(&h.name.as_str()))
        {
            let (project, platform) = down_host_args(host);
            let args = [
                "down",
                "-Host",
                project.as_str(),
                "-Platform",
                platform.as_str(),
                "-Quiet",
            ];
            if let Some(why) = self.down_failure(&args, "down -Host") {
                first_failure.get_or_insert(why);
            }
        }
        if let Some(why) = first_failure {
            // Every plain release succeeded, so the warning is forgotten all the same.
            self.failed(Step::Down, None, &why);
            return true;
        }
        let _ = self.log(&acted_text(
            last,
            released,
            plain.len(),
            0,
            live.len() - plain.len(),
        ));
        true
    }
}

/// One check (P6). It never panics out: the caller catches a panic and logs it as step `check`.
pub(crate) fn check(setup: &IdleSetup, deps: &Deps, options: IdleOptions, state: &mut IdleState) {
    Check {
        setup,
        deps,
        options,
    }
    .check(state);
}
