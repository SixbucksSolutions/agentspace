//! The proof-of-life check: the keeper's idle backstop as D153 F10, F11 and F13 made it, with the
//! rulings D156 T10 and T11. It keeps D130's runner, seams, bounds, log and cadence.
//!
//! RFC 2119 keywords in this file's comments, and the capitals are load-bearing.
//!
//! **This module decides what a check does; `watch` decides when** (D130, pin P8): at a keeper's
//! first iteration, then every `-IdleIntervalSeconds` from the end of the last check, at the
//! guard's due points, never inside a pass and never in a one-pass run. A check changes no host's
//! state, no hold-off and no exit code.
//!
//! **One check, in order** (D156 T10):
//! 1. `leases.json`, read without a lock; not readable or not valid: one `step=leases` line, and
//!    nothing more.
//! 2. The live leases: stored `ready` with `expires_at` after now, and stored `pending`, resident
//!    or not alike (D153 F10). None: the check ends, with no line and no program.
//! 3. The hosts, in the file's order of first appearance, each with its recorded proof: the newest
//!    `touched_at`, or `created_at` where it is absent, of its live leases (D156 T10). A host whose
//!    recorded proof is under an hour old is kept, with no program started.
//! 4. Only when a host is stale by its records: one `status -All`. Failed: one `step=status` line,
//!    and every stale host is left.
//! 5. Each stale host, in order: reported `stopped`, its proof is its records; reported `running`
//!    on `linux/arm64`, `status -Host` and one ssh read, which sends `AGENTSPACE_NO_PROOF=1` so that
//!    it proves no life (D156 T11), give the newest transcript time and the proof file's time; any
//!    other state, a host not reported, a host off `linux/arm64` or a read that fails: one
//!    `step=host` line, and the host is left. The other hosts are still checked.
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
//! **Every program is started through [`IdleRunner`]**, one of [`crate::Deps`], so no test starts
//! a process unless it means to. The real one is [`ProcessIdleRunner`]: it runs each child in a
//! Windows job object of its own that kills on close, joined before the child can start a process
//! (D138, ruling J1), bounds it, and kills it with its tree at the bound by ending the job, so every
//! descendant ends, a descendant whose parent has already ended included (#0316).
//!
//! **The lines go to `idle.log` in the keeper's state folder (P3)**, never to `board-holder.log`
//! or stdout, and carry UTC times, counts and project, platform or host names only: never a lease
//! ID, an alias or a path.

use crate::Deps;
use crate::args::is_batch;
use crate::guard::{NO_INTERPRETER, full, non_empty};
use crate::log::reason_text;
use agentspace_keeper_api::Clock;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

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

/// D153 F10's hour, in milliseconds: a host whose newest proof is younger is kept, and one whose
/// proof is this old or older has its live leases released. A constant, with no argument (D156
/// T8, T10).
pub const PROOF_HOUR_MS: i64 = 3_600_000;

/// How far back, in minutes, the ssh read looks for a transcript written (D156 T10, S5): a
/// transcript last written longer ago holds no line under an hour old, so twice the hour misses
/// none.
pub const TRANSCRIPT_WINDOW_MINUTES: u32 = 120;

/// The only platform whose hosts the keeper can read (D130): any other reads as unreadable.
const READABLE_PLATFORM: &str = "linux/arm64";

/// The line the remote prints last when it has read the host's proof (P2).
const READ_OK: &str = "read-ok";

/// The ssh read's options, in order, before the alias (D156 T11): batch mode, no forwarding, a
/// 30-second connection, and `AGENTSPACE_NO_PROOF=1`, so the host's `sshrc` does not stamp the
/// proof file for the keeper's own connection.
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

/// An open of `idle.log` that fails is tried up to 5 times, 50 ms apart (P3).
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
}

impl Step {
    fn word(self) -> &'static str {
        match self {
            Step::Leases => "leases",
            Step::Status => "status",
            Step::Host => "host",
            Step::Release => "release",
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

/// Appends one line to `idle.log`, with the current second as its time: UTF-8 without a byte
/// order mark, one LF, the whole line in one write at the end of the file, opened sharing read,
/// write and delete, as `guard.log` is. An open that fails is tried 5 times, 50 ms apart, and then
/// the line is dropped. Says whether it was written.
pub(crate) fn write_line(state_dir: &Path, clock: &dyn Clock, text: &str) -> bool {
    let line = format!("{} {text}\n", time_text(clock.utc_now_ms()));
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

/// The remote command of the ssh read (D156 T10, S5): the latest `"timestamp":"<t>"` of any line
/// of any transcript under the host user's `~/.claude/projects` written in the last
/// [`TRANSCRIPT_WINDOW_MINUTES`], any origin, a subagent's included; then the proof file's
/// modification time as `alive <seconds>`, when the file exists; then `read-ok`.
///
/// **It MUST hold no `%`** (#0432's review): a batch stand-in for ssh is given its arguments
/// through cmd.exe, which expands a `%` even in quotes, so [`cmd_line`] refuses one and the read
/// could not start. `stat`'s `%Y` is written `$(printf '\045')Y`, which the host's shell makes
/// `%Y` before `stat` sees it.
pub(crate) fn remote_command() -> String {
    format!(
        "find ~/.claude/projects -name '*.jsonl' -mmin -{TRANSCRIPT_WINDOW_MINUTES} -print0 \
         2>/dev/null | xargs -0 -r grep -h -o '\"timestamp\":\"[^\"]*Z\"' | sort | tail -1; \
         stat -c \"alive $(printf '\\045')Y\" /var/lib/agentspace/alive 2>/dev/null; echo read-ok"
    )
}

/// What a host's ssh read found: its newest transcript time, truncated to the second, and its proof
/// file's modification time, each in milliseconds, or `None` for none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct HostRead {
    pub time: Option<i64>,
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
    /// Any other state line, or none.
    Other,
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
/// `State     stopped`, any other being [`Reported::Other`] (P7.1; D156 T10, S3).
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
                    state: Reported::Other,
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
            current.state = Reported::Running;
        } else if line == "State     stopped" {
            current.state = Reported::Stopped;
        } else if line.starts_with("State ") {
            current.state = Reported::Other;
        }
    }
    hosts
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

/// The words a call's failure is said with.
fn call_reason(what: &str, bound: Duration, e: &IdleRunError) -> String {
    match e {
        IdleRunError::CannotStart(why) => format!("{what} could not be started: {why}"),
        IdleRunError::PastBound => {
            format!("{what} did not end within {} seconds.", bound.as_secs())
        }
    }
}

/// The reason of a host a valid file cannot give: a live lease whose time cannot be read.
const RECORD_TIME: &str = "A lease record's time could not be read.";
/// The reason of a host `status -All` did not report.
const NOT_REPORTED: &str = "The host is not in the status report.";
/// The reason of a host reported in a state other than running or stopped.
const NOT_RUNNING_OR_STOPPED: &str = "The host is neither running nor stopped.";
/// The reason of a host off `linux/arm64` (D130).
const NOT_READABLE_PLATFORM: &str = "The host is not linux/arm64.";

/// The check's context: the setup, the runner and the clock, and the place to log.
struct Check<'a> {
    setup: &'a IdleSetup,
    deps: &'a Deps<'a>,
}

impl Check<'_> {
    fn failed(&self, step: Step, host: Option<&str>, reason: &str) {
        let _ = write_line(
            &self.setup.state_dir,
            self.deps.clock,
            &failed_text(step, host, reason),
        );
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

    /// A running host's read (D156 T10, S4 and S5): `status -Host <name> -Quiet`, which signs the
    /// operator's certificate for it and writes its alias, then one ssh read through that alias.
    /// The reason it is unreadable otherwise.
    fn read_host(
        &self,
        operator: &(PathBuf, Vec<String>),
        host: &HostLeases,
    ) -> Result<HostRead, String> {
        match self.run(
            operator,
            &["status", "-Host", &host.name, "-Quiet"],
            STATUS_HOST_BOUND,
        ) {
            Ok(r) if r.exit == 0 => {}
            Ok(r) => return Err(format!("status -Host exited {}.", r.exit)),
            Err(e) => return Err(call_reason("status -Host", STATUS_HOST_BOUND, &e)),
        }
        let ssh = self.setup.program(&self.setup.ssh)?;
        let alias = format!("agentspace-host.{}", host.name);
        let remote = remote_command();
        let mut args: Vec<&str> = SSH_OPTIONS.to_vec();
        args.push(&alias);
        args.push(&remote);
        match self.run(&ssh, &args, SSH_BOUND) {
            Ok(r) if r.exit == 0 => parse_remote(&r.stdout),
            Ok(r) => Err(format!("ssh exited {}.", r.exit)),
            Err(e) => Err(call_reason("ssh", SSH_BOUND, &e)),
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
    /// when no live lease of it is left, `Err(())` when the file cannot be read, its line written.
    fn host_again(&self, host: &HostLeases, now: i64) -> Result<Option<HostLeases>, ()> {
        let leases = self.read_leases().ok_or(())?;
        Ok(live_hosts(&leases, now)
            .into_iter()
            .find(|h| h.name == host.name))
    }

    /// Releases a stale host's live leases (step 6), `proof` the newest proof the check found for
    /// it. **The records are read again first** (#0432's review), since `status -All` and the read
    /// can take minutes, and a `renew` or `lease touch` made meanwhile MUST NOT be lost: a host whose
    /// recorded proof is now fresh is kept with no line, and only the leases still live are
    /// released, in the file's order, `of=` counting them. A host with none left is passed by with
    /// no line. Each release that fails writes one `step=release` line, and the host's later leases
    /// are not tried, and no `alive acted` line is written for it.
    ///
    /// Says whether the check goes on: a state file that cannot be read at that point writes one
    /// `step=leases` line, and the check releases nothing more (D153 F13: no act on a guess).
    fn release(&self, host: &HostLeases, proof: i64, now: i64) -> bool {
        let current = match self.host_again(host, now) {
            Ok(Some(current)) => current,
            Ok(None) => return true,
            Err(()) => return false,
        };
        let Some(recorded) = current.recorded_ms else {
            self.failed(Step::Host, Some(&host.name), RECORD_TIME);
            return true;
        };
        let last_ms = proof.max(recorded);
        if fresh(now, last_ms) {
            return true;
        }
        let host = &current;
        let cli = match self.setup.program(&self.setup.lease) {
            Ok(p) => p,
            Err(why) => {
                self.failed(Step::Release, Some(&host.name), &why);
                return true;
            }
        };
        let mut released = 0;
        for id in &host.ids {
            let failure = match self.run(&cli, &["lease", "release", id], RELEASE_BOUND) {
                // 3 is `not_found`: nothing left to release (lease-api.md, release).
                Ok(r) if r.exit == 0 || r.exit == 3 => None,
                Ok(r) => Some(format!("lease release exited {}.", r.exit)),
                Err(e) => Some(call_reason("lease release", RELEASE_BOUND, &e)),
            };
            if let Some(why) = failure {
                self.failed(Step::Release, Some(&host.name), &why);
                return true;
            }
            released += 1;
        }
        let _ = write_line(
            &self.setup.state_dir,
            self.deps.clock,
            &alive_acted_text(
                &host.project,
                &host.platform,
                last_ms,
                released,
                host.ids.len(),
            ),
        );
        true
    }

    /// The whole check (D156 T10, S2 to S7).
    fn check(&self) {
        // The check's time: the current UTC second when it begins, read once; every host is
        // judged against it.
        let now = whole_second(self.deps.clock.utc_now_ms());

        // 1. The lease state, read without a lock.
        let Some(leases) = self.read_leases() else {
            return;
        };

        // 2 and 3. The live leases by host. A host whose records prove life within the hour is
        // kept with no program started: records first (D156 T10).
        let stale: Vec<HostLeases> = live_hosts(&leases, now)
            .into_iter()
            .filter(|h| !h.recorded_ms.is_some_and(|r| fresh(now, r)))
            .collect();
        if stale.is_empty() {
            return;
        }

        // 4. One status -All for every stale host. Failed: every stale host is left.
        let operator = match self.setup.program(&self.setup.operator) {
            Ok(p) => p,
            Err(why) => {
                self.failed(Step::Status, None, &why);
                return;
            }
        };
        let reported = match self.run(&operator, &["status", "-All"], STATUS_ALL_BOUND) {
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

        // 5 and 6. Each stale host, in order; one that cannot be judged is left with its line, and
        // the others are still checked.
        for host in &stale {
            let Some(recorded) = host.recorded_ms else {
                self.failed(Step::Host, Some(&host.name), RECORD_TIME);
                continue;
            };
            let Some(report) = reported.iter().find(|r| r.name == host.name) else {
                self.failed(Step::Host, Some(&host.name), NOT_REPORTED);
                continue;
            };
            let read = match report.state {
                // A stopped host has no proof beyond its records (D153 F14's catch-up).
                Reported::Stopped => HostRead::default(),
                Reported::Other => {
                    self.failed(Step::Host, Some(&host.name), NOT_RUNNING_OR_STOPPED);
                    continue;
                }
                Reported::Running => {
                    if host.platform != READABLE_PLATFORM || report.platform.is_some() {
                        self.failed(Step::Host, Some(&host.name), NOT_READABLE_PLATFORM);
                        continue;
                    }
                    match self.read_host(&operator, host) {
                        Ok(read) => read,
                        Err(reason) => {
                            self.failed(Step::Host, Some(&host.name), &reason);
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
            if !self.release(host, proof, now) {
                return;
            }
        }
    }
}

/// One check (D156 T10). It never panics out: the caller catches a panic and logs it as step
/// `check`.
pub(crate) fn check(setup: &IdleSetup, deps: &Deps) {
    Check { setup, deps }.check();
}
