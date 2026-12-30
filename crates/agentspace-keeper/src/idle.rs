//! The proof-of-life check: the keeper's idle backstop as D153 F10, F11 and F13 made it, with the
//! rulings D156 T10 and T11. It keeps D130's runner, seams, bounds, log and cadence.
//!
//! RFC 2119 keywords in this file's comments, and the capitals are load-bearing.
//!
//! **This module decides what a check does; `watch` decides when one starts** (D130, pin P8): at a
//! keeper's first iteration, then every `-IdleIntervalSeconds` from the end of the last check, at
//! the guard's due points, never inside a pass and never in a one-pass run. A check changes no
//! host's state, no hold-off and no exit code.
//!
//! **A check runs on a thread of its own, one at a time** (D171 G5, D172 K8; #0470), so no pass and
//! no wait is held by one. The loop starts it, asks where it stands and ends it through
//! [`IdleChecks`], one of [`crate::Deps`]. The real one is [`ThreadIdleChecks`]; the loop's tests
//! give one that stays on their own thread.
//!
//! **A keeper that ends by `-MaxPasses` ends its check** (D172 K8): from then on the check starts no
//! program of any kind, a status or ssh read under way is ended at once with its tree, and a
//! `lease release` under way runs to its end or its bound, since one cut off part way could leave
//! its host's stop unasked. A check cut short writes no line for it: nothing failed.
//!
//! **One check, in order** (D156 T10):
//! 1. `leases.json`, read without a lock; not readable or not valid: one `step=leases` line, and
//!    nothing more.
//! 2. **Each `pending` lease that nobody has touched for an hour is released** (D252 A2), judged by its
//!    own recorded proof alone, `touched_at` or else `created_at`, whatever its host is or does. The
//!    file is read again just before each release, so a touch or a release made meanwhile is not
//!    lost. Then the live leases of what is left: stored `ready` with `expires_at` after now, and stored
//!    `pending`, resident or not alike (D153 F10). None: the check ends, with no more programs.
//! 3. The hosts, in the file's order of first appearance, each with its recorded proof: the newest
//!    `touched_at`, or `created_at` where it is absent, of its live leases (D156 T10). A host whose
//!    recorded proof is under an hour old is kept, with no program started.
//! 4. Only when a host is stale by its records: one `status -All`. **One that exits 1 is judged like
//!    one that exits 0**, since one failed host is enough for it (D191 I4). An expired AWS sign-in,
//!    an exit 1 that names no host, any other exit, or no exit at all: one `step=status` line, and
//!    every stale host is left (D191 I5).
//! 5. Each stale host, in order: reported `stopped`, its proof is its records; reported `running`,
//!    `status -Host` and one ssh read give the newest time a session on it wrote, and its proof
//!    file's time. The read proves no life ([`SSH_OPTIONS`]). **Every platform is read** (D206 W3,
//!    #0554): `linux/arm64` and `linux/amd64` by [`remote_command`], which counts Codex's files too
//!    (D197 L1, L2), and `windows/amd64` by [`WINDOWS_READ`]. Any other state, no state, a host not
//!    reported, a platform that is none of the three, a report that gives the host another platform
//!    or a read that fails: one `step=host` line, and the host is left. The other hosts are still
//!    checked.
//! 6. A host whose newest proof is an hour old or more has `leases.json` read again, just before
//!    its first release, and its live leases and recorded proof worked out again against the
//!    check's time, so a `renew` or `lease touch` made while steps 4 and 5 ran is not lost (#0432's
//!    review). Its recorded proof now fresh, or no live lease left: the host is kept, with no line.
//!    Not readable or not valid: one `step=leases` line, and nothing more is released in the check.
//!    Otherwise every lease still live is released, in the file's order, through
//!    `lease release <id>`, then one `alive acted` line, `of=` counting them. A failed release:
//!    one `step=release` line, and that host's later leases are not tried.
//!
//! **The keeper only releases.** The last release stops the host by D153 F3 once E1.05-T02-S01
//! (#0430) is installed; until then the guard stops a host no live lease explains, within 25
//! minutes of its last lease's end (D56). The check never runs `down`.
//!
//! **Every program is started through [`IdleRunner`]**, so no test starts a process unless it means
//! to. The real one is [`ProcessIdleRunner`]: it runs each child in a
//! Windows job object of its own that kills on close, joined before the child can start a process
//! (D138, ruling J1), bounds it, and kills it with its tree at the bound by ending the job, so every
//! descendant ends, a descendant whose parent has already ended included (#0316). **Each child runs
//! unthrottled** (D161 P1, D171 G6): Windows' execution-speed power throttling is turned off for it
//! while it is still suspended, since a keeper that no foreground app owns, as the installed one is,
//! starts programs that Windows otherwise runs about four times slower.
//!
//! **The lines go to `idle.log` in the keeper's state folder (P3)**, never to `board-holder.log`
//! or stdout, and carry UTC times, counts and project, platform or host names only: never a lease
//! ID, an alias or a path. **A host that no check could read for 15 minutes is also said in
//! `attention.log`** ([`Unreadable`]; D252 A19), whose lines do hold a lease ID.

// The answers dropped here are builders, of a command and of open options: each gives itself again.
#![warn(unused_results)]

use crate::args::is_batch;
use crate::attention::{ATTENTION_AFTER, Attention, Thing, Word};
use crate::guard::{NO_INTERPRETER, full, non_empty};
use crate::log::reason_text;
use crate::waiting::GET_BOUND;
use agentspace_keeper_api::Clock;
use agentspace_operator_api::SIGN_IN_MESSAGE;
use std::any::Any;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------------------------
// The seams, the files and the bounds.

/// The variable that names a stand-in for the operator, read by the keeper alone (P7).
pub const IDLE_OPERATOR_CMD: &str = "AGENTSPACE_IDLE_OPERATOR_CMD";
/// The variable that names a stand-in for the lease CLI, read by the keeper alone (P7).
pub const IDLE_LEASE_CMD: &str = "AGENTSPACE_IDLE_LEASE_CMD";
/// The variable that names a stand-in for ssh, read by the keeper alone (P7).
pub const IDLE_SSH_CMD: &str = "AGENTSPACE_IDLE_SSH_CMD";
/// The variable that names a stand-in for the AWS CLI, as every program of agentspace reads it.
const AWS_CMD: &str = "AGENTSPACE_AWS_CMD";

/// The operator's program, beside the keeper's own.
const OPERATOR_FILE: &str = "agentspace-operator.exe";
/// The lease CLI's program, beside the keeper's own.
const LEASE_FILE: &str = "agentspace.exe";

/// The check's log, in the keeper's state folder (P3).
pub(crate) const IDLE_LOG: &str = "idle.log";

/// `status -All`'s bound (P2).
pub const STATUS_ALL_BOUND: Duration = Duration::from_secs(120);
/// `status -Host`'s bound (P2).
pub const STATUS_HOST_BOUND: Duration = Duration::from_secs(60);
/// The ssh read's bound (P2).
pub const SSH_BOUND: Duration = Duration::from_secs(90);
/// `lease release`'s bound, pinned by the implementer and keeper.md's row 4: lease-api.md gives
/// `release` up to 30 seconds for busy records and at most six connection searches of 10 seconds
/// each, which begin within 20, and from v1.20 a release waits up to 10 seconds more for files that are
/// open. So 120 seconds holds all of it with room to start the program.
pub const RELEASE_BOUND: Duration = Duration::from_secs(120);

/// D153 F10's hour, in milliseconds: a host whose newest proof is younger is kept, and one whose
/// proof is this old or older has its live leases released. A constant, with no argument (D156
/// T8, T10).
pub const PROOF_HOUR_MS: i64 = 3_600_000;

/// How far back, in minutes, the ssh read looks for a transcript or a Codex rollout file written
/// (D156 T10, S5; D197 L1): one last written longer ago holds no line under an hour old, so twice
/// the hour misses none.
pub const TRANSCRIPT_WINDOW_MINUTES: u32 = 120;

/// The three platforms whose running hosts the keeper reads (D206 W3); a host of any other is left.
/// `status -All` gives a host off `linux/arm64` a `Platform` line, and a `linux/arm64` host none.
const LINUX_ARM64: &str = "linux/arm64";
const LINUX_AMD64: &str = "linux/amd64";
const WINDOWS_AMD64: &str = "windows/amd64";

/// The line the remote prints last when it has read the host's proof (P2).
const READ_OK: &str = "read-ok";

/// The ssh read's options, in order, before the alias (D156 T11): batch mode, no forwarding, a
/// 30-second connection, and `AGENTSPACE_NO_PROOF=1`, so a Linux host's `sshrc` does not stamp the
/// proof file for the keeper's own connection. A Windows host is sent it too and does not take it: it
/// has no `sshrc`, and stamps nothing at a connection.
pub(crate) const SSH_OPTIONS: &[&str] = &[
    "-o",
    "BatchMode=yes",
    "-o",
    "ClearAllForwardings=yes",
    "-o",
    "ConnectTimeout=30",
    "-o",
    "SetEnv=AGENTSPACE_NO_PROOF=1",
];

/// What the ssh read alone has in its environment beside the keeper's own (D171 G2, D172 K3):
/// `AGENTSPACE_NO_START=1`, under which the ProxyCommand starts no host, whatever the leases say. A
/// host that is stopped between `status -All` and the read is left stopped, and the read fails. No
/// other program of the check is given it, and the keeper's own environment is never changed.
pub(crate) const SSH_ENV: &[(&str, &str)] = &[("AGENTSPACE_NO_START", "1")];

/// An open of `idle.log` or `attention.log` that fails is tried up to 5 times, 50 ms apart (P3).
const OPEN_TRIES: u32 = 5;
const OPEN_GAP: Duration = Duration::from_millis(50);

/// The steps a failed line names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Leases,
    Status,
    Host,
    Release,
    Check,
    /// The read of the sign-in's end (`sign_in`), whose failed line is this module's form.
    SignIn,
    /// The tries of the leases that wait, and the watch over the boards (`waiting`).
    Waiting,
}

impl Step {
    fn word(self) -> &'static str {
        match self {
            Step::Leases => "leases",
            Step::Status => "status",
            Step::Host => "host",
            Step::Release => "release",
            Step::Check => "check",
            Step::SignIn => "sign-in",
            Step::Waiting => "waiting",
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
    /// The keeper is ending (D172 K8): it was killed with its tree, or never started.
    Ended,
}

/// One run the check asks its [`IdleRunner`] for.
pub struct IdleCall<'a> {
    pub program: &'a Path,
    pub args: &'a [String],
    /// Variables the child has beside the keeper's own environment, which it inherits whole.
    pub env: &'a [(&'a str, &'a str)],
    /// The working folder: the home folder (keeper.md, Its programs).
    pub cwd: &'a Path,
    pub bound: Duration,
    /// Set when the keeper is ending, for a run that MAY be cut short: the run is then killed with
    /// its tree, as at its bound, and answers [`IdleRunError::Ended`]. `None` for a `lease release`,
    /// which a keeper's end MUST NOT cut short (D172 K8).
    pub ending: Option<&'a AtomicBool>,
}

/// The keeper's seam for the idle check's programs (P7): one run of a program, its stdin empty, its
/// stdout and stderr read whole, inheriting the keeper's environment, bounded and killed with its
/// tree when it reaches its bound. The real one is [`ProcessIdleRunner`]; a test gives a fake, which
/// starts nothing.
pub trait IdleRunner {
    fn run(&self, call: &IdleCall) -> Result<IdleRun, IdleRunError>;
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

/// How long the kill waits for the job's processes to have ended. The child is then waited for, by
/// [`agentspace_run::end_or_leave`]: up to 15 seconds in all (keeper.md, When it runs).
const JOB_END_WAIT: Duration = Duration::from_secs(10);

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
/// ran, is killed and reaped, and the run cannot start. The kill's waits are bounded: a child that
/// Windows refuses to end stays suspended, and a wait for its end would hold the check for good.
fn join_job(job: &Job, child: &mut Child) -> Result<(), IdleRunError> {
    #[cfg(windows)]
    {
        if let Err(e) = job.adopt_suspended(child) {
            kill_tree(job, child);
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
        // A process that is left is left, as keeper.md says, and the job's own end tries again.
        let _ = job.terminate(JOB_END_WAIT);
    }
    #[cfg(not(windows))]
    {
        let _ = (job, JOB_END_WAIT);
    }
    agentspace_run::end_or_leave(child);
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
                    // What was read before a failed read is the answer, and each reader of one checks
                    // that it is whole.
                    let _ = s.read_to_end(&mut buf);
                    let _ = tx.send(buf);
                });
            if spawned.is_err() {
                // No thread, no reader: the stream reads as empty. Its sender went with the
                // closure, so a new one answers. Each reader of an answer takes an empty one for a
                // failure.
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

/// Whether the keeper is ending, for a run that MAY be cut short.
fn is_ending(ending: Option<&AtomicBool>) -> bool {
    ending.is_some_and(|e| e.load(Ordering::SeqCst))
}

/// A stream's bytes once it closes, waited for until `deadline`, or why they did not come: the
/// keeper is ending, or the bound was reached. A stream whose reader is gone reads as past the
/// bound.
pub(crate) fn stream_whole(
    stream: &mpsc::Receiver<Vec<u8>>,
    deadline: Instant,
    ending: Option<&AtomicBool>,
) -> Result<Vec<u8>, IdleRunError> {
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match stream.recv_timeout(POLL.min(left)) {
            Ok(bytes) => return Ok(bytes),
            Err(RecvTimeoutError::Disconnected) => return Err(IdleRunError::PastBound),
            Err(RecvTimeoutError::Timeout) if is_ending(ending) => return Err(IdleRunError::Ended),
            Err(RecvTimeoutError::Timeout) if left.is_zero() => {
                return Err(IdleRunError::PastBound);
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

/// Whether a run is `cmd.exe /d /c <batch> ...`, the form [`IdleSetup::program`] gives a `.cmd` or
/// `.bat`.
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
    fn run(&self, call: &IdleCall) -> Result<IdleRun, IdleRunError> {
        let IdleCall { program, args, .. } = *call;
        let mut cmd = Command::new(program);
        let _ = cmd.current_dir(call.cwd).envs(call.env.iter().copied());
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
                let _ = cmd.raw_arg("/d").raw_arg("/c").raw_arg(line);
            }
            #[cfg(not(windows))]
            {
                let _ = line;
                let _ = cmd.args(args);
            }
        } else {
            let _ = cmd.args(args);
        }
        let _ = cmd
            .stdin(Stdio::null())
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
            let _ = cmd.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
        }
        // The job is made first, so a job that cannot be made starts nothing. It is dropped, and
        // its handle closed, when the run returns, which ends any process still in it.
        let job = new_job()?;
        let deadline = Instant::now() + call.bound;
        let mut child = cmd
            .spawn()
            .map_err(|e| IdleRunError::CannotStart(windows_error(&e)))?;
        agentspace_run::unthrottle_child(&child);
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
            if is_ending(call.ending) {
                kill_tree(&job, &mut child);
                return Err(IdleRunError::Ended);
            }
            let now = Instant::now();
            if now >= deadline {
                kill_tree(&job, &mut child);
                return Err(IdleRunError::PastBound);
            }
            std::thread::sleep(POLL.min(deadline - now));
        };
        // A stream a descendant still holds open after the child ended is past the bound too, or
        // cut short by the keeper's end, and that descendant is killed with the job, though its
        // parent has ended (#0316).
        let streams = stream_whole(&out, deadline, call.ending).and_then(|stdout| {
            stream_whole(&err, deadline, call.ending).map(|stderr| (stdout, stderr))
        });
        match streams {
            Ok((stdout, stderr)) => Ok(IdleRun {
                exit,
                stdout,
                stderr,
            }),
            Err(why) => {
                kill_tree(&job, &mut child);
                Err(why)
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The programs (P7).

/// Where one program comes from.
#[derive(Clone)]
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
/// at each use. Opaque outside this crate: it is public only for [`IdleChecks`]'s sake. It has no
/// `Debug`, as the guard's setup has none.
#[derive(Clone)]
pub struct IdleSetup {
    pub(crate) state_dir: PathBuf,
    pub(crate) home: PathBuf,
    operator: Source,
    lease: Source,
    ssh: Source,
    system_root: Option<String>,
    /// What the read of the sign-in's end finds the AWS CLI by (`sign_in`): `AGENTSPACE_AWS_CMD`,
    /// made full, when it is set and not blank, and `PATH`. Neither is ever printed.
    pub(crate) aws: Option<PathBuf>,
    pub(crate) path: Option<OsString>,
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
        let aws = non_empty(var, AWS_CMD)
            .filter(|v| !v.to_string_lossy().trim().is_empty())
            .map(|v| full(PathBuf::from(v), cwd));
        IdleSetup {
            state_dir: state_dir.to_path_buf(),
            home: home.to_path_buf(),
            operator,
            lease,
            ssh,
            system_root,
            aws,
            path: var("PATH"),
        }
    }

    /// The program to start and the arguments before the call's own, or the reason it cannot be
    /// found. A `.cmd` or `.bat` runs through `%SystemRoot%\System32\cmd.exe /d /c`, as the guard's
    /// does.
    fn program(&self, source: &Source) -> Result<Program, String> {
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
        self.through_interpreter(path)
    }

    /// What to start for the program file at `path`: the file itself, or for a `.cmd` or `.bat`
    /// the command interpreter with the file among the arguments before the call's own.
    pub(crate) fn through_interpreter(&self, path: &Path) -> Result<Program, String> {
        if !is_batch(&path.to_string_lossy()) {
            return Ok((path.to_path_buf(), Vec::new()));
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

/// A time truncated to the whole second.
fn whole_second(ms: i64) -> i64 {
    ms.div_euclid(1000) * 1000
}

/// Whether a proof at `proof_ms` holds a host at `now_ms`: strictly under an hour old (D153 F10;
/// D156 T10). A proof that is an hour old, or older, does not.
pub(crate) fn fresh(now_ms: i64, proof_ms: i64) -> bool {
    now_ms.saturating_sub(proof_ms) < PROOF_HOUR_MS
}

// ---------------------------------------------------------------------------------------------
// The lines (P3; D156 T10).

/// Appends one line to `idle.log`, with the current second as its time. Says whether it was written.
pub(crate) fn write_line(state_dir: &Path, clock: &dyn Clock, text: &str) -> bool {
    append(state_dir, IDLE_LOG, clock, &stamped(clock, text))
}

/// A line of either of the check's logs: the current second, a space, `text` and one LF.
pub(crate) fn stamped(clock: &dyn Clock, text: &str) -> String {
    format!("{} {text}\n", time_text(clock.utc_now_ms()))
}

/// Appends `line` to the log named `file` in the state folder: UTF-8 without a byte order mark, all of it
/// in one write at the end of the file, opened sharing read, write and delete, as `guard.log` is. An
/// open that fails is tried 5 times, 50 ms apart, and then the line is dropped. Says whether it was
/// written.
pub(crate) fn append(state_dir: &Path, file: &str, clock: &dyn Clock, line: &str) -> bool {
    let path = state_dir.join(file);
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
    let _ = options.append(true).create(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE.
        let _ = options.share_mode(0x1 | 0x2 | 0x4);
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

/// `alive acted project=<project> platform=<os/arch> last=<time> released=<n> of=<m>`, without its
/// time (D153 F13; D156 T10): one line per host whose live leases were all released, `last=` the
/// newest proof found for it.
pub(crate) fn alive_acted_text(
    project: &str,
    platform: &str,
    last_ms: i64,
    released: usize,
    of: usize,
) -> String {
    format!(
        "alive acted project={project} platform={platform} last={} released={released} of={of}",
        time_text(last_ms)
    )
}

/// The reason of a check that stopped on a panic (P8).
pub(crate) fn panic_reason(message: &str) -> String {
    format!("The check stopped on an error: {message}")
}

// ---------------------------------------------------------------------------------------------
// The host's proof (D153 F11, F12; D156 T10, T11).

/// The remote command of a Linux host's ssh read (D156 T10, S5; D197 L1, L2), whose answer is at
/// most one time line, at most one `alive` line, then `read-ok`:
/// - **The time line** is the latest `"timestamp":"<t>"` of either agent, in the files written in
///   the last [`TRANSCRIPT_WINDOW_MINUTES`]: any line of any transcript under the host user's
///   `~/.claude/projects`, any origin, a subagent's included, and any line of any of Codex's rollout
///   files under `~/.codex/sessions` and `~/.codex/archived_sessions`, a subagent's included.
/// - **The `alive <seconds>` line** is the latest modification time of the proof file and of Codex's
///   thread history, each `~/.codex/thread_history*.sqlite-wal` that is not empty, of those that
///   exist. The main file, `thread_history*.sqlite`, MUST NOT be read: an idle Codex was seen to
///   write it. An empty `-wal` is no proof, since SQLite makes one for a program that only reads.
///
/// **Codex's pattern is the stricter one**: Codex is updated at every host's boot, so a time in a
/// form the keeper does not know MUST count as no proof, where a transcript's makes the host
/// unreadable. A day that its month does not have, such as 31 February, passes the pattern, and
/// makes the host unreadable too. Nothing else under `~/.codex` is read (D197 L4). A host with no
/// `~/.codex` answers as it did before.
///
/// **Each `grep` has `-a`**: a file with a NUL byte in it is one `grep` takes for a binary file, and
/// it then prints a message in place of the times.
///
/// **Each `find` has `-H`**: `~/.claude/projects`, `~/.codex` and Codex's two folders MAY each be a
/// symlink to a folder, as the host's own check reads them. No symlinked folder below them is
/// followed, and of Codex's no symlinked file either. A transcript that is itself a symlink, made
/// within the window, is read, where the host's own check reads none.
///
/// **It MUST hold no `%`** (#0432's review): a batch stand-in for ssh is given its arguments
/// through cmd.exe, which expands a `%` even in quotes, so [`cmd_line`] refuses one and the read
/// could not start. `stat`'s `%Y` is written `$(printf '\045')Y`, which the host's shell makes
/// `%Y` before `stat` sees it.
pub(crate) fn remote_command() -> String {
    format!(
        "{{ find -H ~/.claude/projects -name '*.jsonl' -mmin -{TRANSCRIPT_WINDOW_MINUTES} -print0 \
         2>/dev/null | xargs -0 -r grep -a -h -o '\"timestamp\":\"[^\"]*Z\"'; \
         find -H ~/.codex/sessions ~/.codex/archived_sessions -type f -name '*.jsonl' \
         -mmin -{TRANSCRIPT_WINDOW_MINUTES} -print0 2>/dev/null | xargs -0 -r grep -a -h -o -E \
         '\"timestamp\":\"[0-9]{{4}}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])\
         T([01][0-9]|2[0-3])(:[0-5][0-9]){{2}}(\\.[0-9]{{1,9}})?Z\"'; }} | sort | tail -1; \
         {{ stat -c \"alive $(printf '\\045')Y\" /var/lib/agentspace/alive; \
         find -H ~/.codex -maxdepth 1 -type f -name 'thread_history*.sqlite-wal' -size +0c \
         -exec stat -c \"alive $(printf '\\045')Y\" {{}} +; }} 2>/dev/null \
         | sort -n -k 2 | tail -1; echo read-ok"
    )
}

/// The exit of [`WINDOWS_READ`] when a transcript, or a folder of them, cannot be read. A test holds
/// the script to it. **It means so on a `windows/amd64` host alone**: a Linux remote has no such exit.
pub(crate) const TRANSCRIPT_UNREADABLE_EXIT: i32 = 3;

/// The script of a `windows/amd64` host's read (D206 W3), whose answer has the form of
/// [`remote_command`]'s: at most one time line, at most one `alive` line, then `read-ok`. It writes
/// nothing on the host and stamps nothing. Codex is not on a Windows host, and is not read there.
///
/// It runs under PowerShell 7, by the one line [`windows_remote_command`] makes. Its rules, in its
/// order:
/// - **An error in reading the transcripts or their folder ends it with exit
///   [`TRANSCRIPT_UNREADABLE_EXIT`], and any other error with exit 1** (`$ErrorActionPreference`).
///   Neither prints `read-ok`, so the host is unreadable and is left (D122), and the first prints
///   nothing at all. It MUST NOT pass over an error to print `read-ok`.
/// - **An error's text is plain** (`$PSStyle`; D206 W5a).
/// - **`Test-There` takes only a path with nothing at it as not there.** A missing projects folder or
///   proof file is no proof; one whose attributes cannot be read is an error.
/// - **The projects folder is the login user's own**, by the session's `USERPROFILE`. With none set,
///   or one that names a folder that is not there, it ends with exit 1. A projects path that is not
///   a folder, or a folder below it that cannot be listed, is an error in reading the transcripts. A
///   linked folder below it is not followed, as on Linux and in the host's own check.
/// - **A transcript counts when it was last written in the last [`TRANSCRIPT_WINDOW_MINUTES`]**, by
///   the file's own last write time, asked of each file. The folder's listing MUST NOT be used for
///   it: Windows brings a listing's time up to date only once the file is closed, so a session that
///   holds its transcript open would look idle.
/// - **A file that goes away between the listing and its open is passed over.** Any other file in the
///   window that cannot be read is an error, unlike on Linux, where it is no proof.
/// - **Each file is opened sharing read, write and delete**, so a session that is writing it is
///   neither refused nor held up, and is read line by line, never whole: a transcript of 300 MB took
///   PowerShell 7 1,331 MiB whole and 129 MiB line by line, in the same time (2026-12-26, on Linux).
/// - **The time line is the latest `"timestamp":"<t>"`, compared as ordinal text**, on any line of any
///   origin, a subagent's included. A time in a form the keeper does not know makes the host
///   unreadable, as a transcript's does on Linux ([`parse_remote`]).
/// - **The `alive` line is the proof file's last write time**, in whole seconds.
///
/// The window and the proof file's folder are written out here, so that the script reads whole; a
/// test holds them to [`TRANSCRIPT_WINDOW_MINUTES`] and `agentspace_windows::PROGRAM_DATA`.
pub(crate) const WINDOWS_READ: &str = r#"$ProgressPreference = 'SilentlyContinue'
$PSStyle.OutputRendering = 'PlainText'
$ErrorActionPreference = 'Stop'
function Test-There($p) { try { $null = [IO.File]::GetAttributes($p); $true } catch [IO.FileNotFoundException], [IO.DirectoryNotFoundException] { $false } }
if (-not [IO.Directory]::Exists($env:USERPROFILE)) { throw 'No profile folder.' }
$d = [IO.Path]::Combine($env:USERPROFILE, '.claude', 'projects')
$t = ''
try {
  if (Test-There $d) {
    if (-not [IO.Directory]::Exists($d)) { throw 'Not a folder.' }
    $after = [DateTime]::UtcNow.AddMinutes(-120)
    foreach ($f in Get-ChildItem -LiteralPath $d -Recurse -File -Force -Filter '*.jsonl') {
      try {
        if ([IO.File]::GetLastWriteTimeUtc($f.FullName) -lt $after) { continue }
        $s = [IO.FileStream]::new($f.FullName, 'Open', 'Read', 'ReadWrite, Delete')
      } catch [IO.FileNotFoundException], [IO.DirectoryNotFoundException] { continue }
      try {
        $r = [IO.StreamReader]::new($s)
        while ($null -ne ($x = $r.ReadLine())) {
          foreach ($m in [regex]::Matches($x, '"timestamp":"[^"]*Z"')) { if ([string]::CompareOrdinal($m.Value, $t) -gt 0) { $t = $m.Value } }
        }
      } finally { $s.Dispose() }
    }
  }
} catch { exit 3 }
if ($t) { [Console]::Out.WriteLine($t) }
$a = 'C:\ProgramData\agentspace\alive'
if (Test-There $a) { [Console]::Out.WriteLine('alive ' + [DateTimeOffset]::new([IO.File]::GetLastWriteTimeUtc($a)).ToUnixTimeSeconds()) }
[Console]::Out.WriteLine('read-ok')"#;

/// The remote command of a `windows/amd64` host's read: `script` in the one line that PowerShell 7
/// runs, `pwsh ... -EncodedCommand <base64>`. The line holds no `%` and no quote, so [`cmd_line`]
/// takes it. A script too long for one line is a reason, and the host is left.
pub(crate) fn windows_remote_command(script: &str) -> Result<String, String> {
    agentspace_windows::remote_command_in_pwsh(script).map_err(|_| READ_TOO_LONG.to_string())
}

/// The remote command that reads a host of `platform`, or the reason it cannot be read.
pub(crate) fn remote_for(platform: &str) -> Result<String, String> {
    match platform {
        LINUX_ARM64 | LINUX_AMD64 => Ok(remote_command()),
        WINDOWS_AMD64 => windows_remote_command(WINDOWS_READ),
        _ => Err(UNKNOWN_PLATFORM.to_string()),
    }
}

/// What a host's ssh read found, each in milliseconds, or `None` for none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct HostRead {
    /// The newest time a Claude Code or Codex session wrote, truncated to the second.
    pub time: Option<i64>,
    /// The newest modification time of the proof file and of Codex's thread history, its `-wal`
    /// alone (D197 L2).
    pub alive: Option<i64>,
}

/// The read's reasons (keeper.md, Its log).
const NO_READ_OK: &str = "The read gave no read-ok line.";
const NOT_A_TIME: &str = "The read gave a line that is not a time.";
const BAD_ALIVE: &str = "The read gave an alive line that is not a time.";

/// `alive <decimal epoch seconds>`'s seconds in milliseconds: one to eighteen ASCII digits, and
/// nothing else.
fn alive_ms(rest: &str) -> Option<i64> {
    if rest.is_empty() || rest.len() > 18 || !rest.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    rest.parse::<i64>().ok()?.checked_mul(1000)
}

/// What a host's ssh read printed (D156 T10, S5), or the reason it is unreadable. Split at each
/// LF, a CR before it dropped and an empty piece after the last LF ignored, it MUST be at most one
/// line `"timestamp":"<t>"`, then at most one line `alive <seconds>`, then a last line `read-ok`.
/// No time line and no alive line is a readable host with no host proof.
pub(crate) fn parse_remote(stdout: &[u8]) -> Result<HostRead, String> {
    let text = String::from_utf8_lossy(stdout);
    let lines: Vec<&str> = text.lines().collect();
    let Some((last, before)) = lines.split_last() else {
        return Err(NO_READ_OK.to_string());
    };
    if *last != READ_OK {
        return Err(NO_READ_OK.to_string());
    }
    let mut read = HostRead::default();
    for line in before {
        if let Some(rest) = line.strip_prefix("alive ") {
            // At most one, after any time line.
            if read.alive.is_some() {
                return Err(BAD_ALIVE.to_string());
            }
            read.alive = Some(alive_ms(rest).ok_or_else(|| BAD_ALIVE.to_string())?);
            continue;
        }
        // A time line comes first: one after an alive line, or a second one, is not in the form.
        if read.time.is_some() || read.alive.is_some() {
            return Err(NOT_A_TIME.to_string());
        }
        let time = line
            .strip_prefix("\"timestamp\":\"")
            .and_then(|r| r.strip_suffix('"'))
            .and_then(parse_ms)
            .ok_or_else(|| NOT_A_TIME.to_string())?;
        read.time = Some(whole_second(time));
    }
    Ok(read)
}

// ---------------------------------------------------------------------------------------------
// The hosts (P7.1; D156 T10, S3).

/// A host's state in `status -All`'s report (D156 T10, S3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reported {
    /// A line that is exactly `State     running`.
    Running,
    /// A line that is exactly `State     stopped`.
    Stopped,
    /// Any other state line.
    Other,
    /// No state line. The operator prints a host's state only once every call for that host has
    /// succeeded, so a host whose part failed has none, as one still being created does (D191 I4).
    Missing,
}

/// One host of `status -All`'s report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReportedHost {
    pub name: String,
    /// The `Platform` line's value, when the report gave one (a host off `linux/arm64`).
    pub platform: Option<String>,
    pub state: Reported,
}

/// `status -All`'s hosts, in its order: a host begins at `^Host {6}(\S+) \(`, its platform is an
/// optional `^Platform  (\S+)`, and its state is a line that is exactly `State     running` or
/// `State     stopped`, any other being [`Reported::Other`] and none [`Reported::Missing`] (P7.1;
/// D156 T10, S3; D191 I4). A line that begins `Host      ` and is not of that form belongs to no host,
/// and ends the part of the one before it, which MUST NOT be given a later host's state (D122).
pub(crate) fn parse_status_all(stderr: &[u8]) -> Vec<ReportedHost> {
    let text = String::from_utf8_lossy(stderr);
    let mut hosts: Vec<ReportedHost> = Vec::new();
    // Whether the last `Host` line read is that of the last of `hosts`.
    let mut in_a_part = false;
    for raw in text.lines() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = line.strip_prefix("Host      ") {
            let name: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
            in_a_part = !name.is_empty() && rest[name.len()..].starts_with(" (");
            if in_a_part {
                hosts.push(ReportedHost {
                    name,
                    platform: None,
                    state: Reported::Missing,
                });
            }
            continue;
        }
        let Some(current) = hosts.last_mut().filter(|_| in_a_part) else {
            continue;
        };
        if let Some(rest) = line.strip_prefix("Platform  ") {
            let value: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
            if !value.is_empty() {
                current.platform = Some(value);
            }
        } else if line == "State     running" {
            current.state = Reported::Running;
        } else if line == "State     stopped" {
            current.state = Reported::Stopped;
        } else if line.starts_with("State ") {
            current.state = Reported::Other;
        }
    }
    hosts
}

/// Whether a line of `status -All`'s stderr is the operator's sign-in message, whole: with it the
/// operator ends at the first call an expired AWS sign-in fails (D191 I5).
fn sign_in_expired(stderr: &[u8]) -> bool {
    stderr
        .split(|b| *b == b'\n')
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
        .any(|line| line == SIGN_IN_MESSAGE.as_bytes())
}

/// The hosts a `status -All` that ended lets the check judge, or the reason of the check's one
/// `step=status` line (D191 I4, I5). **Exit 1 is judged like exit 0**, host by host, since one failed
/// host makes the whole command exit 1; but not when its AWS sign-in has expired, whatever it
/// reported before, nor when it names no host. Any other exit code judges none, however good the
/// report looks.
fn judged(run: &IdleRun) -> Result<Vec<ReportedHost>, String> {
    if run.exit == 1 && sign_in_expired(&run.stderr) {
        return Err(SIGN_IN_EXPIRED.to_string());
    }
    let hosts = parse_status_all(&run.stderr);
    match run.exit {
        0 => Ok(hosts),
        1 if !hosts.is_empty() => Ok(hosts),
        code => Err(format!("status -All exited {code}.")),
    }
}

// ---------------------------------------------------------------------------------------------
// The check (D156 T10).

/// The live leases of one host, in the file's order, and their newest recorded proof.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HostLeases {
    /// The host's name (keeper.md, A host's key and name), which `status -All` gives that host.
    pub name: String,
    /// Its project and platform, from its leases' records.
    pub project: String,
    pub platform: String,
    /// Each live lease's ID, which goes to `lease release` and nowhere else.
    pub ids: Vec<String>,
    /// The newest recorded proof of its live leases, in milliseconds: each lease's `touched_at`,
    /// or its `created_at` where it has none (D156 T10, S8). `None` when a record's time cannot
    /// be read, which a valid file never holds.
    pub recorded_ms: Option<i64>,
}

/// One lease's recorded proof: its `touched_at`, or its `created_at` where it has none.
fn recorded_proof(r: &agentspace_state::Record) -> Option<i64> {
    let at = r.touched_at.as_deref().unwrap_or(&r.created_at);
    agentspace_state::parse_time(at).and_then(|s| s.checked_mul(1000))
}

/// Whether a lease has been `pending` with nobody touching it for an hour, by its own record alone
/// (D252 A2). A record whose time cannot be read, which a valid file never holds, is not one.
fn is_untouched(r: &agentspace_state::Record, now_ms: i64) -> bool {
    r.state == "pending" && recorded_proof(r).is_some_and(|p| !fresh(now_ms, p))
}

/// The live leases, `ready` with `expires_at` after `now_ms` or `pending`, resident or not alike
/// (D153 F10), grouped by host in the file's order of first appearance (D156 T10, S2).
pub(crate) fn live_hosts(leases: &[agentspace_state::Record], now_ms: i64) -> Vec<HostLeases> {
    let mut hosts: Vec<HostLeases> = Vec::new();
    let live = leases.iter().filter(|r| match r.state.as_str() {
        "pending" => true,
        "ready" => r
            .expires_at
            .as_deref()
            .and_then(agentspace_state::parse_time)
            .is_some_and(|e| e.saturating_mul(1000) > now_ms),
        _ => false,
    });
    for r in live {
        let name =
            agentspace_hosts::HostKey::new(r.project.as_str(), r.platform.as_str()).host_name();
        let proof = recorded_proof(r);
        let at = match hosts.iter().position(|h| h.name == name) {
            Some(i) => i,
            None => {
                hosts.push(HostLeases {
                    name,
                    project: r.project.clone(),
                    platform: r.platform.clone(),
                    ids: Vec::new(),
                    recorded_ms: Some(i64::MIN),
                });
                hosts.len() - 1
            }
        };
        let host = &mut hosts[at];
        host.ids.push(r.id.clone());
        host.recorded_ms = match (host.recorded_ms, proof) {
            (Some(a), Some(b)) => Some(a.max(b)),
            _ => None,
        };
    }
    hosts
}

/// Why a call of the check gave nothing.
pub(crate) enum NoAnswer {
    /// The keeper is ending: the check stops here, and writes no line for it (D172 K8).
    Ending,
    /// It failed, with the reason its line gives.
    Failed(String),
}

impl From<String> for NoAnswer {
    fn from(reason: String) -> NoAnswer {
        NoAnswer::Failed(reason)
    }
}

/// What a call that gave no run means, with the words its failure is said with.
pub(crate) fn no_answer(what: &str, bound: Duration, e: &IdleRunError) -> NoAnswer {
    match e {
        IdleRunError::CannotStart(why) => {
            NoAnswer::Failed(format!("{what} could not be started: {why}"))
        }
        IdleRunError::PastBound => NoAnswer::Failed(format!(
            "{what} did not end within {} seconds.",
            bound.as_secs()
        )),
        IdleRunError::Ended => NoAnswer::Ending,
    }
}

/// The reason of a host a valid file cannot give: a live lease whose time cannot be read.
const RECORD_TIME: &str = "A lease record's time could not be read.";
/// The reason of a host `status -All` did not report.
const NOT_REPORTED: &str = "The host is not in the status report.";
/// The reason of a host `status -All` reported with no state (D191 I4).
const NO_STATE: &str = "The status report gives no state for the host.";
/// The reason of a `status -All` whose AWS sign-in has expired (D191 I5).
const SIGN_IN_EXPIRED: &str = "status -All exited 1: the AWS sign-in has expired.";
/// The reason of a host reported in a state other than running or stopped.
const NOT_RUNNING_OR_STOPPED: &str = "The host is neither running nor stopped.";
/// The reason of a running host of a platform that is none of the three the keeper reads.
const UNKNOWN_PLATFORM: &str = "The keeper cannot read a host of this platform.";
/// The reason of a running host whose `Platform` line is not its leases' platform.
const OTHER_PLATFORM: &str = "The status report gives another platform for the host.";
/// The reason of a read whose script is too long to send. The keeper's own script is not.
const READ_TOO_LONG: &str = "The read is too long to send to the host as one command.";
/// The reason of a `windows/amd64` host whose read ended with [`TRANSCRIPT_UNREADABLE_EXIT`].
const TRANSCRIPT_UNREADABLE: &str = "A transcript on the host, or its folder, could not be read.";

/// Why a running host MUST NOT be read, before any program is started for it, or `None`: its leases'
/// platform is none of the three, or the report's `Platform` line is not that platform's. The report
/// gives a `linux/arm64` host no such line, so any at all is another platform's.
fn platform_refused(platform: &str, reported: Option<&str>) -> Option<&'static str> {
    let expected = match platform {
        LINUX_ARM64 => None,
        LINUX_AMD64 | WINDOWS_AMD64 => Some(platform),
        _ => return Some(UNKNOWN_PLATFORM),
    };
    (reported != expected).then_some(OTHER_PLATFORM)
}

/// What a check that ended found of the hosts with a live lease.
pub(crate) struct Checked {
    /// The hosts that still have a live lease at the check's end.
    live: Vec<HostLeases>,
    /// Those the check could not read, in its order, each with the reason of its line.
    unread: Vec<(HostLeases, String)>,
}

/// A program to start, and the arguments before a call's own.
type Program = (PathBuf, Vec<String>);

/// The context of a check, and of a look of `waiting`: the setup, the clock and the runner, and whether
/// the keeper is ending.
pub(crate) struct Check<'a> {
    pub setup: &'a IdleSetup,
    pub clock: &'a dyn Clock,
    pub runner: &'a dyn IdleRunner,
    pub ending: &'a AtomicBool,
}

impl Check<'_> {
    fn failed(&self, step: Step, host: Option<&str>, reason: &str) {
        // A line that cannot be written is dropped (keeper.md, The idle backstop).
        let _ = write_line(
            &self.setup.state_dir,
            self.clock,
            &failed_text(step, host, reason),
        );
    }

    /// Leaves a host that cannot be read, with its line.
    fn leave(&self, checked: &mut Checked, host: &HostLeases, reason: &str) {
        self.failed(Step::Host, Some(&host.name), reason);
        checked.unread.push((host.clone(), reason.to_string()));
    }

    /// One read: a `status -All`, a `status -Host`, the ssh read or a `lease get`, with `env` beside
    /// the keeper's own environment. A keeper that is ending ends it at once.
    fn read(
        &self,
        program: &Program,
        args: &[&str],
        env: &[(&str, &str)],
        bound: Duration,
    ) -> Result<IdleRun, IdleRunError> {
        self.run(program, args, env, bound, Some(self.ending))
    }

    /// One program, run to its end or its bound, and cut short by `ending` when it is given. None
    /// is started once the keeper is ending (D172 K8).
    fn run(
        &self,
        program: &Program,
        args: &[&str],
        env: &[(&str, &str)],
        bound: Duration,
        ending: Option<&AtomicBool>,
    ) -> Result<IdleRun, IdleRunError> {
        if self.ending.load(Ordering::SeqCst) {
            return Err(IdleRunError::Ended);
        }
        let mut all = program.1.clone();
        all.extend(args.iter().map(|a| (*a).to_string()));
        self.runner.run(&IdleCall {
            program: &program.0,
            args: &all,
            env,
            cwd: &self.setup.home,
            bound,
            ending,
        })
    }

    /// One `status -All`: the operator it was asked of, and the hosts it reports.
    pub(crate) fn status_all(&self) -> Result<(Program, Vec<ReportedHost>), NoAnswer> {
        let operator = self.setup.program(&self.setup.operator)?;
        match self.read(&operator, &["status", "-All"], &[], STATUS_ALL_BOUND) {
            Ok(r) => Ok((operator, judged(&r)?)),
            Err(e) => Err(no_answer("status -All", STATUS_ALL_BOUND, &e)),
        }
    }

    /// One `lease get <id>`, which starts a try at the lease's host when one is due.
    pub(crate) fn lease_get(&self, id: &str) -> Result<IdleRun, NoAnswer> {
        let cli = self.setup.program(&self.setup.lease)?;
        self.read(&cli, &["lease", "get", id], &[], GET_BOUND)
            .map_err(|e| no_answer("lease get", GET_BOUND, &e))
    }

    /// One `lease release <id>`, which a keeper's end never cuts short (D172 K8).
    fn release_lease(&self, id: &str) -> Result<(), NoAnswer> {
        let cli = self.setup.program(&self.setup.lease)?;
        match self.run(&cli, &["lease", "release", id], &[], RELEASE_BOUND, None) {
            // 3 is `not_found`: nothing left to release (lease-api.md, release).
            Ok(r) if r.exit == 0 || r.exit == 3 => Ok(()),
            Ok(r) => Err(format!("lease release exited {}.", r.exit).into()),
            Err(e) => Err(no_answer("lease release", RELEASE_BOUND, &e)),
        }
    }

    /// The `alive acted` line of a host. A line that cannot be written is dropped (keeper.md, The idle
    /// backstop).
    fn acted(&self, host: &HostLeases, last_ms: i64, released: usize, of: usize) {
        let text = alive_acted_text(&host.project, &host.platform, last_ms, released, of);
        let _ = write_line(&self.setup.state_dir, self.clock, &text);
    }

    /// A running host's read (D156 T10, S4 and S5; D206 W3): `status -Host <project> -Quiet`, with
    /// `-Platform <os/arch>` before `-Quiet` off `linux/arm64`, which signs the operator's
    /// certificate for the host and writes its alias, then one ssh read through that alias. **The
    /// `-Host` value MUST be the project, never the host's name**: the operator refuses one that
    /// holds a `.`, as the name of every host off `linux/arm64` does. The ssh read alone has
    /// [`SSH_ENV`], so it starts no host (D171 G2). The reason the host is unreadable otherwise, or
    /// that the keeper is ending.
    fn read_host(&self, operator: &Program, host: &HostLeases) -> Result<HostRead, NoAnswer> {
        let remote = remote_for(&host.platform)?;
        let mut status = vec!["status", "-Host", &host.project];
        if host.platform != LINUX_ARM64 {
            status.extend(["-Platform", &host.platform]);
        }
        status.push("-Quiet");
        match self.read(operator, &status, &[], STATUS_HOST_BOUND) {
            Ok(r) if r.exit == 0 => {}
            Ok(r) => return Err(format!("status -Host exited {}.", r.exit).into()),
            Err(e) => return Err(no_answer("status -Host", STATUS_HOST_BOUND, &e)),
        }
        let ssh = self.setup.program(&self.setup.ssh)?;
        let alias = format!("agentspace-host.{}", host.name);
        let mut args: Vec<&str> = SSH_OPTIONS.to_vec();
        args.push(&alias);
        args.push(&remote);
        match self.read(&ssh, &args, SSH_ENV, SSH_BOUND) {
            Ok(r) if r.exit == 0 => Ok(parse_remote(&r.stdout)?),
            Ok(r) if r.exit == TRANSCRIPT_UNREADABLE_EXIT && host.platform == WINDOWS_AMD64 => {
                Err(TRANSCRIPT_UNREADABLE.to_string().into())
            }
            Ok(r) => Err(format!("ssh exited {}.", r.exit).into()),
            Err(e) => Err(no_answer("ssh", SSH_BOUND, &e)),
        }
    }

    /// The lease state file, read without a lock, or `None` with its `step=leases` line written.
    fn read_leases(&self) -> Option<Vec<agentspace_state::Record>> {
        match agentspace_state::read(&self.setup.state_dir) {
            Ok(file) => Some(file.leases),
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
                None
            }
        }
    }

    /// `host` as the lease state file holds it now, judged against the check's `now`: `Ok(None)`
    /// when no live lease of it is left, `Err(())` when the file cannot be read, its line written. A
    /// `pending` lease that step 2 was to release is not one of them, as in the steps before.
    fn host_again(&self, host: &HostLeases, now: i64) -> Result<Option<HostLeases>, ()> {
        let mut leases = self.read_leases().ok_or(())?;
        leases.retain(|r| !is_untouched(r, now));
        Ok(live_hosts(&leases, now)
            .into_iter()
            .find(|h| h.name == host.name))
    }

    /// Releases each `pending` lease that nobody has touched for an hour (step 2; D252 A2), host by host
    /// in the file's order of first appearance, and gives the leases that are left to judge. A release
    /// that fails writes one `step=release` line, and that host's later ones are not tried. What was
    /// released on a host has one `alive acted` line, `of=` counting the same leases.
    ///
    /// `None` when the check ends here: the keeper is ending, or the lease state file could not be read
    /// just before a release, its line written.
    fn release_untouched(
        &self,
        mut leases: Vec<agentspace_state::Record>,
        now: i64,
    ) -> Option<Vec<agentspace_state::Record>> {
        let untouched: Vec<agentspace_state::Record> = leases
            .iter()
            .filter(|r| is_untouched(r, now))
            .cloned()
            .collect();
        for host in live_hosts(&untouched, now) {
            let mut proofs: Vec<i64> = Vec::new();
            let mut ends = false;
            for id in &host.ids {
                let Some(again) = self.read_leases() else {
                    ends = true;
                    break;
                };
                leases = again;
                let still = leases.iter().find(|r| r.id == *id && is_untouched(r, now));
                let Some(proof) = still.and_then(recorded_proof) else {
                    continue;
                };
                match self.release_lease(id) {
                    Ok(()) => proofs.push(proof),
                    Err(NoAnswer::Ending) => {
                        ends = true;
                        break;
                    }
                    Err(NoAnswer::Failed(why)) => {
                        self.failed(Step::Release, Some(&host.name), &why);
                        break;
                    }
                }
            }
            if let Some(last) = proofs.iter().max() {
                self.acted(&host, *last, proofs.len(), proofs.len());
            }
            if ends {
                return None;
            }
        }
        // One whose release failed goes too: a lease that nobody waits for MUST NOT hold its host's
        // other leases.
        leases.retain(|r| !is_untouched(r, now));
        Some(leases)
    }

    /// Releases a stale host's live leases (step 6), `proof` the newest proof the check found for
    /// it. **The records are read again first** (#0432's review), since `status -All` and the read
    /// can take minutes, and a `renew` or `lease touch` made meanwhile MUST NOT be lost: a host whose
    /// recorded proof is now fresh is kept with no line, and only the leases still live are
    /// released, in the file's order, `of=` counting them. A host with none left is passed by with
    /// no line. Each release that fails writes one `step=release` line, and the host's later leases
    /// are not tried, and no `alive acted` line is written for it.
    ///
    /// **A keeper that is ending never cuts a release short** (D172 K8): the one under way runs to
    /// its end or its bound, and no later one is started. One that failed has its line as ever, and
    /// a host whose last live lease it released has its `alive acted` line. A host that still has
    /// leases has none: the releases that ended stand, and the next keeper's check finds the rest.
    ///
    /// Says whether the check goes on: it does not once the keeper is ending, nor past a state file
    /// that cannot be read at that point, which writes one `step=leases` line, and the check
    /// releases nothing more (D153 F13: no act on a guess).
    fn release(&self, checked: &mut Checked, host: &HostLeases, proof: i64, now: i64) -> bool {
        let current = match self.host_again(host, now) {
            Ok(Some(current)) => current,
            Ok(None) => {
                checked.live.retain(|h| h.name != host.name);
                return true;
            }
            Err(()) => return false,
        };
        let Some(recorded) = current.recorded_ms else {
            self.leave(checked, host, RECORD_TIME);
            return true;
        };
        let last_ms = proof.max(recorded);
        if fresh(now, last_ms) {
            return true;
        }
        for id in &current.ids {
            match self.release_lease(id) {
                Ok(()) => {}
                Err(NoAnswer::Ending) => return false,
                Err(NoAnswer::Failed(why)) => {
                    self.failed(Step::Release, Some(&host.name), &why);
                    return true;
                }
            }
        }
        checked.live.retain(|h| h.name != host.name);
        self.acted(&current, last_ms, current.ids.len(), current.ids.len());
        true
    }

    /// The whole check (D156 T10, S2 to S7; D252 A2). `None` when it did not come to its end: the lease
    /// state file could not be read, or the keeper is ending.
    fn check(&self) -> Option<Checked> {
        // The check's time: the current UTC second when it begins, read once; every host is
        // judged against it.
        let now = whole_second(self.clock.utc_now_ms());

        // 1. The lease state, read without a lock.
        let leases = self.read_leases()?;

        // 2. The leases that wait and that nobody has touched for an hour, whatever their host does.
        let leases = self.release_untouched(leases, now)?;

        // 2 and 3. The live leases by host. A host whose records prove life within the hour is
        // kept with no program started: records first (D156 T10).
        let mut checked = Checked {
            live: live_hosts(&leases, now),
            unread: Vec::new(),
        };
        let stale: Vec<HostLeases> = checked
            .live
            .iter()
            .filter(|h| !h.recorded_ms.is_some_and(|r| fresh(now, r)))
            .cloned()
            .collect();
        if stale.is_empty() {
            return Some(checked);
        }

        // 4. One status -All for every stale host. One that gives no report to judge: every stale host
        // is left.
        let (operator, reported) = match self.status_all() {
            Ok(answer) => answer,
            Err(NoAnswer::Ending) => return None,
            Err(NoAnswer::Failed(why)) => {
                self.failed(Step::Status, None, &why);
                checked.unread = stale.into_iter().map(|h| (h, why.clone())).collect();
                return Some(checked);
            }
        };

        // 5 and 6. Each stale host, in order; one that cannot be judged is left with its line, and
        // the others are still checked.
        for host in &stale {
            let Some(recorded) = host.recorded_ms else {
                self.leave(&mut checked, host, RECORD_TIME);
                continue;
            };
            let Some(report) = reported.iter().find(|r| r.name == host.name) else {
                self.leave(&mut checked, host, NOT_REPORTED);
                continue;
            };
            let read = match report.state {
                // A stopped host has no proof beyond its records (D153 F14's catch-up).
                Reported::Stopped => HostRead::default(),
                Reported::Missing => {
                    self.leave(&mut checked, host, NO_STATE);
                    continue;
                }
                Reported::Other => {
                    self.leave(&mut checked, host, NOT_RUNNING_OR_STOPPED);
                    continue;
                }
                Reported::Running => {
                    if let Some(why) = platform_refused(&host.platform, report.platform.as_deref())
                    {
                        self.leave(&mut checked, host, why);
                        continue;
                    }
                    match self.read_host(&operator, host) {
                        Ok(read) => read,
                        Err(NoAnswer::Ending) => return None,
                        Err(NoAnswer::Failed(reason)) => {
                            self.leave(&mut checked, host, &reason);
                            continue;
                        }
                    }
                }
            };
            let proof = [Some(recorded), read.time, read.alive]
                .into_iter()
                .flatten()
                .max()
                .unwrap_or(recorded);
            if fresh(now, proof) {
                continue;
            }
            // 6. Its records again, then its releases; a state file unreadable there ends the check.
            if !self.release(&mut checked, host, proof, now) {
                return None;
            }
        }
        Some(checked)
    }
}

/// One check (D156 T10), on the calling thread, until it ends or `ending` is set (D172 K8), and what it
/// found when it came to its end. A panic in it escapes: [`run_check`] catches it and logs it as step
/// `check`.
pub(crate) fn check(
    setup: &IdleSetup,
    clock: &dyn Clock,
    runner: &dyn IdleRunner,
    ending: &AtomicBool,
) -> Option<Checked> {
    Check {
        setup,
        clock,
        runner,
        ending,
    }
    .check()
}

// ---------------------------------------------------------------------------------------------
// The hosts that no check could read (D252 A19).

/// The reason of an `unreadable over` line whose host has a live lease.
const READABLE: &str = "The host is no longer unreadable.";
/// The reason of one whose host has none.
const NO_LEASE: &str = "The host has no live lease any more.";

/// Since when each host has been left unread by every check, and what `attention.log` says of it. The
/// first lives in the keeper's process alone, so a new keeper counts from its own first check.
pub(crate) struct Unreadable {
    /// The end of the first check of the run of checks that left the host unread, by the host's name.
    since: HashMap<String, Duration>,
    said: Attention,
}

impl Unreadable {
    pub(crate) fn new() -> Unreadable {
        Unreadable {
            since: HashMap::new(),
            said: Attention::new(&[Word::Unreadable]),
        }
    }

    /// Takes what a check that ended at `at`, on the monotonic clock, found.
    fn note(&mut self, state_dir: &Path, clock: &dyn Clock, checked: &Checked, at: Duration) {
        let known = self.said.load(state_dir);
        let is_unread = |name: &str| checked.unread.iter().any(|(h, _)| h.name == name);
        self.since.retain(|name, _| is_unread(name));
        for thing in self.said.open(Word::Unreadable) {
            if !is_unread(&thing.host) {
                let is_live = checked.live.iter().any(|h| h.name == thing.host);
                let why = if is_live { READABLE } else { NO_LEASE };
                self.said
                    .over(state_dir, clock, Word::Unreadable, &thing.host, why);
            }
        }
        for (host, reason) in &checked.unread {
            let since = *self.since.entry(host.name.clone()).or_insert(at);
            if !known || at.saturating_sub(since) < ATTENTION_AFTER {
                continue;
            }
            let thing = Thing {
                word: Word::Unreadable,
                lease: host.ids.first().cloned().unwrap_or_default(),
                project: host.project.clone(),
                host: host.name.clone(),
            };
            self.said.begin(state_dir, clock, &thing, reason);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The check's thread (D171 G5, D172 K8).

/// The `<error>` of a reason, for a panic whose payload is neither a `&str` nor a `String`.
const NO_MESSAGE: &str = "The panic carried no message.";

/// A panic's message: its payload when that is a `&str` or a `String`, else a fixed text.
pub(crate) fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        NO_MESSAGE.to_string()
    }
}

/// Runs `f`, and gives its value, or the message of a panic that escaped it.
pub(crate) fn guarded<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|payload| panic_message(&*payload))
}

/// `idle failed step=check reason=<reason>`, dropped when it cannot be logged, a panic while it is
/// logged included (pin P8).
pub(crate) fn check_failed(state_dir: &Path, clock: &dyn Clock, reason: &str) {
    let _ = guarded(|| write_line(state_dir, clock, &failed_text(Step::Check, None, reason)));
}

/// One whole check, as its thread runs it: [`check`], a panic in it caught and logged as one line of
/// step `check`, then what it found given to `unreadable`; then the monotonic time of its end, or of its
/// beginning when the clock cannot be read at its end. A check that did not come to its end changes
/// nothing in `unreadable`, which is locked only once every program has ended.
pub(crate) fn run_check(
    setup: &IdleSetup,
    clock: &dyn Clock,
    runner: &dyn IdleRunner,
    ending: &AtomicBool,
    unreadable: &Mutex<Unreadable>,
) -> Duration {
    let began = guarded(|| clock.monotonic()).unwrap_or_default();
    let noted = guarded(|| {
        let checked = check(setup, clock, runner, ending);
        if let (Some(checked), Ok(at)) = (checked, guarded(|| clock.monotonic())) {
            locked(unreadable).note(&setup.state_dir, clock, &checked, at);
        }
    });
    if let Err(message) = noted {
        check_failed(&setup.state_dir, clock, &panic_reason(&message));
    }
    guarded(|| clock.monotonic()).unwrap_or(began)
}

/// Where a keeper's check stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleState {
    /// No check has been started.
    Never,
    /// One is under way.
    Running,
    /// None is under way, and the last one ended at this time of the keeper's monotonic clock.
    Ended(Duration),
}

/// The keeper's seam for its check's thread (D171 G5): at most one check at a time, beside the
/// loop. Nothing else of [`crate::Deps`] leaves the loop's thread. The real one is
/// [`ThreadIdleChecks`]; a test of the loop gives one that runs or scripts a check inside
/// [`IdleChecks::start`].
pub trait IdleChecks {
    /// Starts one check beside the caller, and returns at once. Nothing is started while one runs,
    /// nor once the keeper is ending.
    fn start(&self, setup: &IdleSetup);
    /// Where the check stands.
    fn state(&self) -> IdleState;
    /// The keeper is ending (D172 K8): no further program is started, a read under way is ended, and
    /// the check under way is waited for, a `lease release` in it to its end or its bound. With no
    /// check under way it returns at once.
    fn end(&self);
}

/// The real [`IdleChecks`]: each check on a thread of its own, which owns a copy of the setup and
/// shares the runner and the clock. The thread logs a panic in the check itself, so the loop only
/// ever reads where the check stands.
pub struct ThreadIdleChecks {
    runner: Arc<dyn IdleRunner + Send + Sync>,
    /// The keeper's clock: its monotonic time is the loop's.
    clock: Arc<dyn Clock + Send + Sync>,
    ending: Arc<AtomicBool>,
    state: Arc<Mutex<IdleState>>,
    unreadable: Arc<Mutex<Unreadable>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

/// A lock's value, whatever a thread that held it did: no code here panics while it holds one.
pub(crate) fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ThreadIdleChecks {
    /// The keeper's checks over `runner` and `clock`, which MUST be the clock the loop waits on.
    pub fn new(
        runner: Arc<dyn IdleRunner + Send + Sync>,
        clock: Arc<dyn Clock + Send + Sync>,
    ) -> ThreadIdleChecks {
        ThreadIdleChecks {
            runner,
            clock,
            ending: Arc::new(AtomicBool::new(false)),
            state: Arc::new(Mutex::new(IdleState::Never)),
            unreadable: Arc::new(Mutex::new(Unreadable::new())),
            thread: Mutex::new(None),
        }
    }

    /// Whether [`IdleChecks::end`] has been called.
    pub(crate) fn is_ending(&self) -> bool {
        self.ending.load(Ordering::SeqCst)
    }

    /// A check whose thread the system could not start: one line of step `check`, which names no
    /// path, and it counts as a check that has ended, so the next is due an interval later.
    pub(crate) fn not_started(&self, setup: &IdleSetup, e: &io::Error) {
        let reason = format!("The check could not be started: {}", windows_error(e));
        check_failed(&setup.state_dir, &*self.clock, &reason);
        let at = guarded(|| self.clock.monotonic()).unwrap_or_default();
        *locked(&self.state) = IdleState::Ended(at);
    }
}

impl IdleChecks for ThreadIdleChecks {
    fn start(&self, setup: &IdleSetup) {
        if self.is_ending() || self.state() == IdleState::Running {
            return;
        }
        *locked(&self.state) = IdleState::Running;
        let own = setup.clone();
        let (runner, clock) = (Arc::clone(&self.runner), Arc::clone(&self.clock));
        let (ending, state) = (Arc::clone(&self.ending), Arc::clone(&self.state));
        let unreadable = Arc::clone(&self.unreadable);
        let started = std::thread::Builder::new()
            .name("agentspace-keeper-idle-check".to_string())
            .spawn(move || {
                let at = run_check(&own, &*clock, &*runner, &ending, &unreadable);
                *locked(&state) = IdleState::Ended(at);
            });
        match started {
            // A thread that ran before has ended, or is past its last act: its handle goes.
            Ok(thread) => *locked(&self.thread) = Some(thread),
            Err(e) => self.not_started(setup, &e),
        }
    }

    fn state(&self) -> IdleState {
        *locked(&self.state)
    }

    fn end(&self) {
        self.ending.store(true, Ordering::SeqCst);
        let thread = locked(&self.thread).take();
        if let Some(thread) = thread {
            let _ = thread.join();
        }
    }
}
