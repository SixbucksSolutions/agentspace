//! The programs the operator starts: the AWS CLI, ssh and scp (docs/operator.md; D42).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! # Public API
//!
//! - [`Runner`]: built from a pinned [`Context`], by [`Runner::new`] (the seam variables are read
//!   from the real environment) or [`Runner::with_lookup`] (an injectable variable lookup, for
//!   tests). It implements the pinned [`Aws`] and [`Remote`]. [`Runner::passing_ignored_stderr`]
//!   opts in to an [`Output::Ignore`] call's stderr reaching the program's own stderr.
//! - [`prepare_child_env`]: applies the environment rules to any [`std::process::Command`]; later
//!   stories (the push's ssh, the tunnel, `go build`) MUST call it on theirs.
//! - [`note_ready_instance`], [`forget_ready_instance`] and [`ready_instance`]: the instance this
//!   command's own start and wait found ready, which every program started from then on is given in
//!   [`READY_INSTANCE_VAR`] (D172 K13). The note is the calling thread's alone.
//! - [`ssh_program`]: the ssh the push's own pipe-wired ssh MUST be started from (T02).
//! - [`ssh_program_with`]: the same, over an injectable variable lookup.
//! - [`ssh_found`] and [`ssh_found_with`]: the same ssh as a [`Program`], its path with the line a
//!   failed start of it MUST give, for a caller that starts the ssh itself (`bootstrap`, #0227).
//! - [`aws_found_with`]: the AWS CLI a [`Runner`]'s call starts, as a [`Program`], over an injectable
//!   variable lookup, and [`is_sign_in_failure`], the sign-in test of its error text, for a caller
//!   that starts the AWS CLI itself under a bound (the EC2 driver's sign-in check, #0502).
//! - [`seam_program_with`]: the program a test's variable of another command names (`desktop`'s
//!   viewer, #0552), as a [`Program`], by the rules of the three seam variables above.
//! - [`start_guarded`]: starts a caller's own prepared [`std::process::Command`] the way this crate
//!   starts every program, under the same guard against a dialog. **`bootstrap`'s ssh MUST be
//!   started through this** (the architect's ruling P7 for E0.10-T03-S03). The other starts that a
//!   program makes itself outside this crate and `agentspace-launch` (the push's ssh, the tunnel,
//!   `go build`, the task launcher's keeper) are covered by their program's process error mode,
//!   which each program's `main` sets first (#0226); a start that WMI makes gets WMI's own mode.
//! - [`unthrottle_current_process`]: turns Windows' execution-speed power throttling off for this
//!   process (D161 P1). The operator's, the ProxyCommand's and the keeper's `main` MUST call it
//!   first thing, beside the error mode they set (the keeper's: D171 G6).
//! - [`unthrottle_child`]: the same for a started [`std::process::Child`], through its handle.
//!   **Every start the operator or the ProxyCommand makes outside this crate (the push's ssh, the
//!   tunnel, `go build`) MUST call it right after its spawn**, before it waits (D161 P1); every
//!   start of this crate, [`start_guarded`] included, already does. The keeper MUST call it on each
//!   program its proof check starts (D171 G6).
//! - `unthrottle_handle`, on Windows only: the same through a process handle, for a start that has no
//!   [`std::process::Child`]: the holder `agentspace-launch` creates (D171 G6).
//! - [`throttling_of`] and [`Throttling`]: a running child's execution-speed throttling state, read
//!   through its handle, for the checks of the calls above (D161 P2); `throttling_of_handle`, on
//!   Windows only, and [`throttling_of_current_process`] read another process's and this one's.
//!
//! # What this crate guarantees
//!
//! - **Which program runs** (operator.md, Programs it starts, The test seam): the AWS CLI at its
//!   fixed path, else `aws` on `PATH`; Windows OpenSSH's `ssh.exe` and `scp.exe` under
//!   `%SystemRoot%\System32\OpenSSH`, by full path and never through `PATH` (#0027); or the one
//!   path `AGENTSPACE_AWS_CMD`, `AGENTSPACE_SSH_CMD` or `AGENTSPACE_SCP_CMD` names, read each
//!   time a program is about to start. A value that names nothing runnable fails and MUST NOT
//!   fall back to the default.
//! - **No start waits on a person** (#0191): on Windows every program is started with the
//!   starting thread's error mode holding `SEM_FAILCRITICALERRORS` and `SEM_NOOPENFILEERRORBOX`,
//!   and the thread's earlier mode put back after, however the start ended. A file Windows takes
//!   for a 16-bit program (a file named `.exe` that holds no PE image) then fails to start at once
//!   and is answered as one that cannot be run, with the seam's line or "Could not run", where
//!   it would otherwise put a modal "Unsupported 16-Bit Application" dialog on the desktop and
//!   wait for OK, whatever error mode the process inherited.
//! - **No program runs throttled** (D161 P1): on Windows every program started here has
//!   execution-speed power throttling turned off right after its spawn, before its caller waits for
//!   it. A failure to turn it off is ignored silently, and the program runs as it would have.
//! - **The environment at start** (operator.md, Environment variables): every program gets its
//!   environment with every variable whose name ends `_POSIX_FD_STATE` removed (#0026),
//!   `AGENTSPACE_NESTED` set to `1`, and [`READY_INSTANCE_VAR`] set to the noted ready instance, or
//!   removed when none is noted, so that an inherited value never reaches a program.
//! - **Run Command goes through its own profile** (D195 R3): `ssm send-command`, and no other call,
//!   is given `--profile agentspace-run-command` when the AWS CLI's settings file holds that profile,
//!   looked for once at each such call ([`Aws::call_routed`] says whether it was). A role that cannot
//!   be taken fails the call with the CLI's own words, and **there MUST NOT be a fallback to the
//!   plain sign-in**. Nothing read from the settings file reaches a message.
//! - **A stack is changed in a session of the stacks' role** (D215 S2, D252 A7): `cloudformation deploy`,
//!   `cloudformation delete-stack` and `cloudformation continue-update-rollback`, and no other call, run in a
//!   session of the role `agentspace-stacks`, taken anew for each, when the AWS CLI's settings file holds that
//!   profile, looked for as the Run Command profile is. It is asked with `configure get` and `sts assume-role`
//!   right before the call, and given to that one process in its environment.
//!   - **It is never written to disk, printed, logged or put in an error.**
//!   - **A role that cannot be taken fails the call, and there MUST NOT be a fallback to the plain
//!     sign-in**: [`AwsError::Failed`], its text starting
//!     [`ROLE_NOT_TAKEN`](agentspace_operator_api::ROLE_NOT_TAKEN), and the call is not made.
//!   - **For an [`Output::PassThrough`] call, the runner writes that text to stderr itself**, as one
//!     line that starts `agentspace: `, since such a call's caller drops the error's text.
//!   - **A sign-in that `sts assume-role` found lost is [`AwsError::SignIn`] instead**, by the test below
//!     of its stderr alone, with no such text and no such line. The call is not made then either.
//! - **A watched call is the same call** ([`Aws::call_watched`]; D252 A6): its caller's look runs on the
//!   calling thread, first [`LOOK_EVERY`] after the program started and then that long after each look ended,
//!   and MUST NOT begin once the program has been seen to end. A look that is slow delays the answer and
//!   changes nothing of it.
//! - **Standard input** is closed (`/dev/null` or `NUL`) for every program started here.
//! - **CloudFormation alone gets ten attempts per request** (D257 F12), unless the environment
//!   or the selected AWS CLI profile already sets the count. Other programs inherit no change.
//! - **Sign-in test** (#0034): `expired`, `aws login` or `Unable to locate credentials` in the
//!   CLI's error text, whatever the case, is [`AwsError::SignIn`]. **For a call sent through the Run
//!   Command profile, a text that holds `Unable to locate credentials` is [`AwsError::Failed`]
//!   instead**, whatever else it holds: its role could not be taken (D195 R4). **For the stacks' role it is
//!   made of `sts assume-role`'s failure alone: a failed `configure get`, and a call that ran in the
//!   session and failed, are [`AwsError::Failed`] whatever the text holds.**
//! - **The remote command** is one argument, the last, and is refused when it holds a `%`, a
//!   double quote or a control character, or ends in a backslash (gap FA-15).
//!
//! The library writes to stdout and stderr only what the spec passes through: `ssh`'s and `scp`'s
//! streams, a [`Output::PassThrough`] call's streams, and an [`Output::Ignore`] call's stderr when
//! the runner opted in; and, of its own, the one line above for an [`Output::PassThrough`] call whose
//! role could not be taken. An [`Output::Ignore`] call's stdout is never passed.
//!
//! **A program that uses [`Output::PassThrough`] MUST NOT hold its stdout or stderr lock across a
//! command; the passed-through output is written from other threads** (architect, 2026-11-20, for
//! E0.06-T05-S02, #0139). A `StdoutLock` is reentrant only on the thread that holds it, so a copy
//! thread's first write would wait for the lock while the call waits for the copy thread.

#![deny(unsafe_code)]

/// The only module with `unsafe` code: the error mode every start runs under (#0191), and
/// execution-speed throttling turned off (D161 P1).
#[cfg(windows)]
#[expect(unsafe_code, reason = "Windows has no safe call for either")]
mod win;

mod session;

use std::cell::RefCell;
use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use agentspace_operator_api::{
    Aws, AwsError, Call, CallerFailure, Context, Failure, Output, RUN_COMMAND_PROFILE, Remote,
};
use serde_json::Value;

use session::Session;

/// The seam variable that names the AWS CLI.
const AWS_VAR: &str = "AGENTSPACE_AWS_CMD";
/// The seam variable that names `ssh`.
const SSH_VAR: &str = "AGENTSPACE_SSH_CMD";
/// The seam variable that names `scp`.
const SCP_VAR: &str = "AGENTSPACE_SCP_CMD";
/// The variable that names the instance the operator's own start and wait found ready in this
/// command (operator.md, Environment variables; D171 G7, D172 K13). [`prepare_child_env`] sets it
/// to the noted ID, or removes it when none is noted. **A nested `up` MUST read it only when
/// `AGENTSPACE_NESTED` is set.** Its value is an instance ID, so it MUST NOT be printed or logged.
pub const READY_INSTANCE_VAR: &str = "AGENTSPACE_READY_INSTANCE";
/// The AWS CLI v2's fixed path (operator.md, Programs it starts).
const AWS_FIXED_PATH: &str = r"C:\Program Files\Amazon\AWSCLIV2\aws.exe";

/// How long a watched call's program runs before the first look, and between one look and the next.
const LOOK_EVERY: Duration = Duration::from_secs(10);
/// How often a watched call asks whether its program has ended.
const END_ASKED_EVERY: Duration = Duration::from_millis(50);

type Lookup = dyn Fn(&str) -> Option<OsString> + Send + Sync;

/// Starts the AWS CLI, ssh and scp. Implements [`Aws`] and [`Remote`].
#[derive(Clone)]
pub struct Runner {
    ctx: Context,
    lookup: Arc<Lookup>,
    /// Whether an [`Output::Ignore`] call's stderr goes to the program's own stderr
    /// ([`Runner::passing_ignored_stderr`]); withheld when `false`, the default.
    pass_ignored_stderr: bool,
    /// [`LOOK_EVERY`], but in a test of this crate.
    look_every: Duration,
}

impl std::fmt::Debug for Runner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Runner")
            .field("ctx", &self.ctx)
            .field("pass_ignored_stderr", &self.pass_ignored_stderr)
            .finish_non_exhaustive()
    }
}

impl Runner {
    /// A runner that reads the seam variables from the real environment, each time a program is
    /// about to start.
    pub fn new(ctx: Context) -> Self {
        Self::with_lookup(ctx, |name| std::env::var_os(name))
    }

    /// A runner that reads the seam variables through `lookup`, which MUST answer for a
    /// variable's name as the process environment would.
    pub fn with_lookup<F>(ctx: Context, lookup: F) -> Self
    where
        F: Fn(&str) -> Option<OsString> + Send + Sync + 'static,
    {
        Self {
            ctx,
            lookup: Arc::new(lookup),
            pass_ignored_stderr: false,
            look_every: LOOK_EVERY,
        }
    }

    /// The same runner, but one that sends an [`Output::Ignore`] call's stderr to the program's
    /// own stderr, as the program wrote it (operator.md, Starting a host and waiting for it,
    /// step 1: what `ec2 wait instance-stopped` writes to stderr passes through in a person's
    /// `up`). Its stdout is never passed, so `up` still writes nothing to stdout.
    ///
    /// **By default that stderr is withheld**, as the ProxyCommand's caller mode requires (What a
    /// caller sees). The operator's program MUST opt in for a person's command, and the
    /// ProxyCommand MUST NOT.
    #[must_use = "It gives back a changed value, and changes nothing by itself"]
    pub fn passing_ignored_stderr(mut self) -> Self {
        self.pass_ignored_stderr = true;
        self
    }

    /// The ssh this runner starts (see [`ssh_program_with`]).
    pub fn ssh_program(&self) -> Result<PathBuf, Failure> {
        ssh_program_with(&self.ctx, &*self.lookup)
    }

    fn aws_program(&self) -> Result<Program, AwsError> {
        aws_found_with(&*self.lookup)
    }

    fn run_remote(&self, program: &Program, args: &[&OsStr]) -> Result<i32, Failure> {
        let mut cmd = command(&program.path);
        cmd.args(args).stdin(Stdio::null());
        match start(&mut cmd).and_then(|mut child| child.wait()) {
            Ok(status) => Ok(exit_code(status)),
            Err(_) => Err(Failure {
                message: program.cannot_start.clone(),
                caller: CallerFailure::CouldNotReach,
            }),
        }
    }
}

/// A program about to be started, with the line its start failing gives: the seam's message for
/// a program a seam variable names, since a file the system cannot start is one that names
/// nothing runnable (operator.md, The test seam), or "Could not run" for a default (Programs it
/// starts, "When a default program cannot be run").
///
/// **A caller that starts the program itself MUST answer a failed start with `cannot_start`**,
/// exactly, and never with a line of its own (#0227): only the finder knows whether a seam
/// variable named the program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    /// The full path to start.
    pub path: PathBuf,
    /// The command's line when the start fails.
    pub cannot_start: String,
}

impl Program {
    /// A default program, found at `path` by its finder: its failed start gives `Could not run`
    /// (operator.md, "When a default program cannot be run").
    pub fn default(path: PathBuf) -> Self {
        let cannot_start = cannot_run_message(&path);
        Self { path, cannot_start }
    }

    fn from_seam(var: &str, value: &OsStr) -> Result<Self, String> {
        let path = runnable(var, value)?;
        Ok(Self {
            path,
            cannot_start: seam_message(var, value),
        })
    }
}

/// The ssh the token push starts, found from the real environment: the program
/// `AGENTSPACE_SSH_CMD` names, or Windows OpenSSH's `ssh.exe` by full path.
///
/// A value that names nothing runnable fails, and MUST NOT fall back to the default.
pub fn ssh_program(ctx: &Context) -> Result<PathBuf, Failure> {
    ssh_program_with(ctx, &|name| std::env::var_os(name))
}

/// [`ssh_program`] over an injectable variable lookup.
pub fn ssh_program_with(
    ctx: &Context,
    lookup: &dyn Fn(&str) -> Option<OsString>,
) -> Result<PathBuf, Failure> {
    ssh_found_with(ctx, lookup).map(|program| program.path)
}

/// The ssh [`ssh_program`] finds, with the line a failed start of it gives: the seam's for a
/// program `AGENTSPACE_SSH_CMD` names, `Could not run` for the default (operator.md, The test
/// seam; Programs it starts).
pub fn ssh_found(ctx: &Context) -> Result<Program, Failure> {
    ssh_found_with(ctx, &|name| std::env::var_os(name))
}

/// [`ssh_found`] over an injectable variable lookup.
pub fn ssh_found_with(
    ctx: &Context,
    lookup: &dyn Fn(&str) -> Option<OsString>,
) -> Result<Program, Failure> {
    program_or_default(ctx, lookup, SSH_VAR, "ssh.exe")
}

/// The program the seam variable `name` names, over an injectable variable lookup, or `None` when it
/// is unset, empty or only whitespace, and the caller then finds its default itself. The value is
/// taken as `AGENTSPACE_SSH_CMD`'s is (operator.md, The test seam): one path, whole, never looked up
/// on `PATH`. A value that names nothing runnable fails, and MUST NOT fall back to the default.
pub fn seam_program_with(
    name: &str,
    lookup: &dyn Fn(&str) -> Option<OsString>,
) -> Result<Option<Program>, Failure> {
    seam(lookup, name)
        .map(|value| Program::from_seam(name, &value))
        .transpose()
        .map_err(|message| Failure {
            message,
            caller: CallerFailure::Same,
        })
}

/// The AWS CLI every call starts, found over an injectable variable lookup: the program
/// `AGENTSPACE_AWS_CMD` names, or the AWS CLI v2 at its fixed path, else `aws` on `PATH`
/// (operator.md, Programs it starts; The test seam). The EC2 driver's sign-in check finds its
/// program through it (docs/driver.md, check_sign_in; #0502).
///
/// A value that names nothing runnable fails, and MUST NOT fall back to the default.
pub fn aws_found_with(lookup: &dyn Fn(&str) -> Option<OsString>) -> Result<Program, AwsError> {
    match seam(lookup, AWS_VAR) {
        Some(value) => Program::from_seam(AWS_VAR, &value).map_err(AwsError::CannotRun),
        None if Path::new(AWS_FIXED_PATH).is_file() => {
            Ok(Program::default(PathBuf::from(AWS_FIXED_PATH)))
        }
        None => find_on_path(lookup)
            .map(Program::default)
            .ok_or_else(|| {
                AwsError::CannotRun(format!(
                    "agentspace: The AWS CLI is not installed: {AWS_FIXED_PATH} is missing and no aws is on PATH."
                ))
            }),
    }
}

/// The seam variable's value, or `None` when it is unset, empty or only whitespace.
fn seam(lookup: &dyn Fn(&str) -> Option<OsString>, name: &str) -> Option<OsString> {
    let value = lookup(name)?;
    if value.to_string_lossy().trim().is_empty() {
        None
    } else {
        Some(value)
    }
}

fn program_or_default(
    ctx: &Context,
    lookup: &dyn Fn(&str) -> Option<OsString>,
    var: &str,
    exe: &str,
) -> Result<Program, Failure> {
    match seam(lookup, var) {
        Some(value) => Program::from_seam(var, &value).map_err(|message| Failure {
            message,
            caller: CallerFailure::CouldNotReach,
        }),
        None => {
            let path = ctx.system_root.join("System32").join("OpenSSH").join(exe);
            if path.is_file() {
                Ok(Program::default(path))
            } else {
                Err(Failure {
                    message: format!(
                        "agentspace: {} is missing; install the Windows OpenSSH client.",
                        path.display()
                    ),
                    caller: CallerFailure::CouldNotReach,
                })
            }
        }
    }
}

/// The `aws` the AWS CLI's fallback finds on `PATH` (read through `lookup`), as a full path.
fn find_on_path(lookup: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let path = lookup("PATH")?;
    let names: &[&str] = if cfg!(windows) {
        &["aws.exe", "aws.cmd", "aws.bat"]
    } else {
        &["aws"]
    };
    std::env::split_paths(&path)
        .filter(|dir| !dir.as_os_str().is_empty())
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|candidate| is_runnable_file(candidate))
}

fn is_runnable_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    let has_execute_bit = {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    };
    #[cfg(not(unix))]
    let has_execute_bit = true;
    meta.is_file() && has_execute_bit
}

/// A seam value taken whole as one path, resolved against the working folder, never looked up on
/// `PATH`. Fails with the spec's message when it names nothing runnable.
fn runnable(var: &str, value: &OsStr) -> Result<PathBuf, String> {
    let fail = || seam_message(var, value);
    let path = std::path::absolute(Path::new(value)).map_err(|_| fail())?;
    if is_runnable_file(&path) {
        Ok(path)
    } else {
        Err(fail())
    }
}

/// The seam's line for a value that names nothing runnable (operator.md, The test seam).
fn seam_message(var: &str, value: &OsStr) -> String {
    format!(
        "agentspace: {var} names {}, which cannot be run.",
        value.to_string_lossy()
    )
}

/// The line for a default program that exists but cannot be started (operator.md, Programs it
/// starts, "When a default program cannot be run").
fn cannot_run_message(program: &Path) -> String {
    format!("agentspace: Could not run {}.", program.display())
}

fn exit_code(status: ExitStatus) -> i32 {
    if let Some(code) = status.code() {
        return code;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return 128 + signal;
        }
    }
    -1
}

/// Whether `name` is a variable the operator MUST remove before it starts a program (#0026).
fn is_posix_fd_state(name: &OsStr) -> bool {
    let name = name.to_string_lossy();
    const SUFFIX: &str = "_POSIX_FD_STATE";
    if cfg!(windows) {
        // Windows names its variables without regard to case.
        name.to_ascii_uppercase().ends_with(SUFFIX)
    } else {
        name.ends_with(SUFFIX)
    }
}

thread_local! {
    /// The instance noted by [`note_ready_instance`], on this thread alone.
    static READY_INSTANCE: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Notes `id` as the instance this command's own start and wait found ready, in place of any
/// earlier one: every program this thread prepares with [`prepare_child_env`] from now on is given
/// it in [`READY_INSTANCE_VAR`], and its nested `up` does not wait for it again (D171 G7, D172
/// K13). An empty `id` notes nothing, as [`forget_ready_instance`] does.
///
/// - **It MUST be called only after the command's own start-and-wait step, or `sync`'s patch wait,
///   succeeded for `id`**, and [`forget_ready_instance`] MUST be called before anything that can end
///   that: the next start-and-wait step, a stop, another host's part, an install that starts a
///   patch run.
/// - **The note is this thread's alone, on purpose.** A program another thread prepares is given
///   none, so its nested `up` waits as it would have, which is the safe answer; and tests that run
///   side by side in one process do not see each other's. Under `--test-threads=1` every test shares
///   one thread, so a test that notes an instance MUST forget it as it ends, and one that expects
///   none MUST forget first.
pub fn note_ready_instance(id: &str) {
    READY_INSTANCE.set((!id.is_empty()).then(|| id.to_string()));
}

/// Forgets the instance [`note_ready_instance`] noted on this thread: the programs it prepares from
/// now on are given no [`READY_INSTANCE_VAR`], and their nested `up` waits as it always did.
pub fn forget_ready_instance() {
    READY_INSTANCE.set(None);
}

/// The instance noted on this thread, if any: what the next program this thread prepares is given.
/// It is here for the checks of the callers; **its value MUST NOT be printed.**
pub fn ready_instance() -> Option<String> {
    READY_INSTANCE.with_borrow(Clone::clone)
}

/// Gives `cmd` the environment the operator gives everything it starts (operator.md,
/// Environment variables): every variable of the operator's own environment whose name ends
/// `_POSIX_FD_STATE` removed (#0026), `AGENTSPACE_NESTED` set to `1`, and [`READY_INSTANCE_VAR`]
/// set to the instance this thread noted ([`note_ready_instance`]), or removed when it noted none,
/// whether it was inherited or set on `cmd`.
///
/// Every program the operator starts MUST go through this, since the operator cannot change its
/// own environment without `unsafe`.
pub fn prepare_child_env(cmd: &mut Command) {
    // A variable already set on the command with `.env()` is as bad as an inherited one.
    let own: Vec<OsString> = cmd
        .get_envs()
        .map(|(name, _)| name.to_os_string())
        .collect();
    prepare_with_env(
        cmd,
        own.into_iter()
            .chain(std::env::vars_os().map(|(name, _)| name)),
    );
}

fn prepare_with_env(cmd: &mut Command, env_names: impl Iterator<Item = OsString>) {
    for name in env_names {
        if is_posix_fd_state(&name) {
            cmd.env_remove(name);
        }
    }
    cmd.env("AGENTSPACE_NESTED", "1");
    match ready_instance() {
        Some(id) => cmd.env(READY_INSTANCE_VAR, id),
        // An inherited value names an instance this command did not find ready itself.
        None => cmd.env_remove(READY_INSTANCE_VAR),
    };
}

/// A command for `program`, prepared by [`prepare_child_env`].
fn command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    prepare_child_env(&mut cmd);
    cmd
}

/// Starts `cmd`: the one place this crate starts a program, so that every start runs with
/// Windows' error message boxes off for the starting thread (#0191, `win::NoErrorBoxes`). A
/// caller waits for the child itself, after the thread's error mode is back as it was.
///
/// The child has execution-speed throttling turned off right after its start, before this
/// returns (D161 P1, [`unthrottle_child`]).
fn start(cmd: &mut Command) -> std::io::Result<Child> {
    #[cfg(windows)]
    let _quiet = win::NoErrorBoxes::new();
    let child = cmd.spawn()?;
    unthrottle_child(&child);
    Ok(child)
}

/// Turns Windows' execution-speed power throttling off for this process (D161 P1; D171 G6): the
/// operator's, the ProxyCommand's and the keeper's `main` MUST call it first thing, beside the error
/// mode they set. A
/// process tree that no foreground app owns, such as the detached provisioning run, otherwise runs
/// throttled; `aws --version` took 1.71 to 2.02 s there against 0.38 to 0.43 s by hand.
///
/// A failure to set it is ignored silently: the program runs as it would have, and nothing is
/// written. It does nothing on other systems.
pub fn unthrottle_current_process() {
    #[cfg(windows)]
    win::unthrottle_current();
}

/// Turns Windows' execution-speed power throttling off for `child`, through its handle (D161 P1).
/// The state is not inherited, so every program the operator and the ProxyCommand start MUST have
/// this called on it right after its spawn, before the caller waits for it; [`start_guarded`] and
/// every start of this crate already do.
///
/// A failure to set it is ignored silently: the child runs as it would have, and nothing is
/// written. It does nothing on other systems.
pub fn unthrottle_child(child: &Child) {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsHandle;
        unthrottle_handle(child.as_handle());
    }
    #[cfg(not(windows))]
    let _ = child;
}

/// [`unthrottle_child`] for a process known by its handle alone, which MUST have the right to set
/// its information, as the handle `CreateProcessW` gives has (D171 G6). The holder's creator in
/// `agentspace-launch` MUST call it while the holder is still suspended.
#[cfg(windows)]
pub fn unthrottle_handle(process: std::os::windows::io::BorrowedHandle<'_>) {
    use std::os::windows::io::AsRawHandle;
    win::unthrottle(process.as_raw_handle());
}

/// A process's execution-speed throttling state, as Windows reports it (D161 P2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Throttling {
    /// The bits the process controls itself (`ControlMask`).
    pub control_mask: u32,
    /// The bits set among them (`StateMask`): a bit set is throttling on.
    pub state_mask: u32,
}

impl Throttling {
    /// `PROCESS_POWER_THROTTLING_EXECUTION_SPEED`.
    pub const EXECUTION_SPEED: u32 = 1;

    /// Whether execution-speed throttling is off under the process's own control:
    /// [`Throttling::EXECUTION_SPEED`] set in the control mask and clear in the state mask.
    pub fn execution_speed_off(self) -> bool {
        self.control_mask & Self::EXECUTION_SPEED != 0
            && self.state_mask & Self::EXECUTION_SPEED == 0
    }
}

/// `child`'s execution-speed throttling state, read through its handle while it runs (a process
/// that has exited reads as all clear), or `None` when it cannot be read and on other systems. For
/// checks of [`unthrottle_child`] and [`unthrottle_current_process`].
pub fn throttling_of(child: &Child) -> Option<Throttling> {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsHandle;
        throttling_of_handle(child.as_handle())
    }
    #[cfg(not(windows))]
    {
        let _ = child;
        None
    }
}

/// [`throttling_of`] for a process known by its handle alone, which MUST have the right to query
/// its information. For checks of [`unthrottle_handle`].
#[cfg(windows)]
pub fn throttling_of_handle(
    process: std::os::windows::io::BorrowedHandle<'_>,
) -> Option<Throttling> {
    use std::os::windows::io::AsRawHandle;
    state_of(win::throttling(process.as_raw_handle()))
}

/// This process's own execution-speed throttling state, or `None` when it cannot be read and on
/// other systems: what a stand-in reports of itself to a check whose program's handle the check
/// cannot have.
pub fn throttling_of_current_process() -> Option<Throttling> {
    #[cfg(windows)]
    {
        state_of(win::throttling_current())
    }
    #[cfg(not(windows))]
    None
}

/// The two masks Windows gave, as a [`Throttling`].
#[cfg(windows)]
fn state_of(masks: Option<(u32, u32)>) -> Option<Throttling> {
    masks.map(|(control_mask, state_mask)| Throttling {
        control_mask,
        state_mask,
    })
}

/// Ends `child` and waits for its end, for at most 5 seconds. One that the system refuses to end is
/// left. **A plain wait after [`Child::kill`] MUST NOT stand in for this:** on Windows that call gives
/// `Ok` for a process that Windows refused to end and that still runs, and the wait then has no end
/// (#0672).
pub fn end_or_leave(child: &mut Child) {
    #[expect(
        clippy::disallowed_methods,
        reason = "Its answer is not relied on, and the wait has an end"
    )]
    let _ = child.kill();
    let until = Instant::now() + Duration::from_secs(5);
    while matches!(child.try_wait(), Ok(None)) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Starts `cmd`, a command its caller has prepared (its arguments, its streams, and the
/// environment [`prepare_child_env`] gives), as this crate starts every program: on Windows with
/// the starting thread's error mode holding `SEM_FAILCRITICALERRORS` and `SEM_NOOPENFILEERRORBOX`
/// for the start, and the thread's earlier mode put back after, however the start ended (#0191,
/// #0225). A file Windows takes for a 16-bit program then fails to start at once, with error 216,
/// and never waits at a modal dialog, whatever error mode the thread had. The child has
/// execution-speed throttling turned off before this returns (D161 P1).
///
/// The caller waits for the child itself, after the thread's error mode is back as it was, and
/// answers a failed start with its own line ([`Program::cannot_start`] for a program the finder
/// found).
pub fn start_guarded(cmd: &mut Command) -> std::io::Result<Child> {
    start(cmd)
}

/// Whether a call passes `--output json` (operator.md, AWS failures; Calls by command): every
/// call but `cloudformation deploy` and `ec2 wait instance-stopped` does, whether or not its
/// output is read. The tunnel is not started here. The call's shape decides, not its [`Output`]:
/// an [`Output::Ignore`], [`Output::PassThrough`] or [`Output::Checked`] call of any other shape
/// still passes it.
fn passes_output_json(call: &Call) -> bool {
    let deploy = call.service == "cloudformation" && call.operation == "deploy";
    let wait_stopped = call.service == "ec2"
        && call.operation == "wait"
        && call.args.first() == Some(&"instance-stopped");
    !(deploy || wait_stopped)
}

/// Whether `call` is `ssm send-command`, the one call that goes through [`RUN_COMMAND_PROFILE`]
/// (D195 R3). Reading a command's result, `ssm get-command-invocation`, MUST NOT: the role may send
/// and nothing else, and the plain sign-in reads at any age (D195 R1).
fn is_run_command(call: &Call) -> bool {
    call.service == "ssm" && call.operation == "send-command"
}

/// The AWS CLI's settings file: `AWS_CONFIG_FILE` when it is set, else `.aws/config` in the home
/// folder, `USERPROFILE` on Windows and `HOME` elsewhere. `None` when `AWS_CONFIG_FILE` is set and
/// empty, or no home is set. A leading `~` and variables are not expanded, so a value that holds
/// one names no file here.
fn settings_file(lookup: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if let Some(named) = lookup("AWS_CONFIG_FILE") {
        return (!named.is_empty()).then(|| PathBuf::from(named));
    }
    let home = lookup(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    (!home.is_empty()).then(|| Path::new(&home).join(".aws").join("config"))
}

/// Whether the AWS CLI's settings file holds the profile `name` now. A file that is missing or cannot be
/// read holds none, and nothing read from it leaves this function.
fn has_profile(name: &str, lookup: &dyn Fn(&str) -> Option<OsString>) -> bool {
    settings_file(lookup)
        .and_then(|path| std::fs::read(path).ok())
        .is_some_and(|bytes| {
            String::from_utf8_lossy(&bytes)
                .split(['\n', '\r'])
                .any(|line| is_profile_header(line, name))
        })
}

/// Whether a line of the settings file is the header of the profile `name`, as the AWS CLI's own
/// parser takes one: `[` in column one, then the text up to the line's last `]`, which holds
/// `profile` and the name alone, `profile` right after the `[`, with any spaces and tabs between them
/// and after the name, the name in one pair of single or double quotes or in none. What follows that
/// `]` is not looked at. An indented header is a value's next line to that parser, and a section
/// whose text starts with a blank is no profile to it, so neither is one here.
fn is_profile_header(line: &str, name: &str) -> bool {
    const BLANK: [char; 2] = [' ', '\t'];
    let header = line
        .strip_prefix('[')
        .and_then(|rest| rest.rfind(']').map(|end| &rest[..end]));
    let Some(rest) = header.and_then(|h| h.trim_end_matches(BLANK).strip_prefix("profile")) else {
        return false;
    };
    let given = rest.trim_start_matches(BLANK);
    if given.len() == rest.len() {
        // Nothing parts the two words.
        return false;
    }
    let unquoted = ['"', '\'']
        .iter()
        .find_map(|&quote| given.strip_prefix(quote)?.strip_suffix(quote));
    unquoted.unwrap_or(given) == name
}

/// CloudFormation can throttle a wave of hosts at DescribeChangeSet. Give its CLI time to
/// retry, without making an EC2 start wait longer for capacity. Leave the retry mode alone.
/// The environment takes precedence over the settings file, so check both before setting it.
fn set_stack_attempts(cmd: &mut Command, call: &Call, lookup: &Lookup) {
    if call.service != "cloudformation" || lookup("AWS_MAX_ATTEMPTS").is_some() {
        return;
    }
    if let Some(path) = settings_file(lookup) {
        match std::fs::read_to_string(path) {
            Ok(settings) => {
                let profile = lookup("AWS_DEFAULT_PROFILE")
                    .or_else(|| lookup("AWS_PROFILE"))
                    .unwrap_or_else(|| OsString::from("default"));
                if profile_sets_attempts(&settings, &profile.to_string_lossy()) {
                    return;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            // An unreadable file may hold a setting. Leave it to the CLI.
            Err(_) => return,
        }
    }
    cmd.env("AWS_MAX_ATTEMPTS", "10");
}

/// Whether the selected section of the AWS CLI settings sets max_attempts. The AWS CLI
/// accepts both INI separators and compares option names without regard to case.
fn profile_sets_attempts(settings: &str, profile: &str) -> bool {
    let mut selected = false;
    for line in settings.lines() {
        if line.starts_with('[') {
            selected = (profile == "default" && line.starts_with("[default]"))
                || is_profile_header(line, profile);
        } else if selected
            && let Some((name, _)) = line.split_once(['=', ':'])
            && name.trim().eq_ignore_ascii_case("max_attempts")
        {
            return true;
        }
    }
    false
}

/// The AWS CLI's arguments, in gap FB-07's order, with `--profile agentspace-run-command` right
/// after `--output json` when `through_profile`, which only an `ssm send-command` is ever given. On
/// the command line it wins over an `AWS_PROFILE` of the environment.
fn aws_args(call: &Call, through_profile: bool) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![call.service.into(), call.operation.into()];
    args.extend(["--region", call.region].map(OsString::from));
    if passes_output_json(call) {
        args.extend(["--output", "json"].map(OsString::from));
    }
    if through_profile {
        args.extend(["--profile", RUN_COMMAND_PROFILE].map(OsString::from));
    }
    args.extend(call.args.iter().map(OsString::from));
    args
}

/// The sign-in test (#0034): whether an AWS CLI's error text says that the sign-in has expired or is
/// missing. It is the operator's, and `expired` alone passes it, whatever expired: a caller that
/// MUST be sure, as the EC2 driver's sign-in check is, sets the other texts aside itself.
pub fn is_sign_in_failure(error_text: &str) -> bool {
    let text = error_text.to_lowercase();
    ["expired", "aws login", "unable to locate credentials"]
        .iter()
        .any(|phrase| text.contains(phrase))
}

/// Whether an AWS CLI's error text, of a call sent through [`RUN_COMMAND_PROFILE`], says that it found
/// no credentials (D195 R4). The profile is then there and names no role, or none it can use: that is
/// a role that cannot be taken, and never the lost sign-in, though AWS CLI v2 goes on to name
/// `aws login` in the same text.
fn is_profile_without_credentials(error_text: &str) -> bool {
    error_text
        .to_lowercase()
        .contains("unable to locate credentials")
}

/// The failure for an AWS CLI's error text and exit status, `through_profile` when the call was sent
/// through [`RUN_COMMAND_PROFILE`], `in_session` when it ran in a session of the stacks' role. Such a
/// call does not use the sign-in, so its failure is never the lost sign-in, whatever its words hold.
fn aws_failure(
    stderr: &[u8],
    stdout: &[u8],
    status: ExitStatus,
    through_profile: bool,
    in_session: bool,
) -> AwsError {
    let mut text = String::from_utf8_lossy(stderr).trim().to_string();
    if text.is_empty() {
        text = String::from_utf8_lossy(stdout).trim().to_string();
    }
    // Tested before the sign-in test, which the same text would pass.
    if through_profile && is_profile_without_credentials(&text) {
        return AwsError::Failed(text);
    }
    if !in_session && is_sign_in_failure(&text) {
        return AwsError::SignIn;
    }
    if text.is_empty() {
        text = format!("The AWS CLI failed with exit code {}.", exit_code(status));
    }
    AwsError::Failed(text)
}

/// An answer's JSON text, without a byte order mark and the blanks around it.
fn json_text(text: &str) -> &str {
    text.trim_start_matches('\u{feff}').trim()
}

impl Aws for Runner {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        self.call_routed(call).0
    }

    /// The settings file is looked at for this answer here, once a call and only for `ssm
    /// send-command`, so the answer and the call's arguments are one decision (D195 R3).
    fn call_routed(&self, call: &Call) -> (Result<Value, AwsError>, bool) {
        let through_profile = self.is_through_profile(call);
        (self.call_with(call, through_profile, None), through_profile)
    }

    fn call_watched(&self, call: &Call, look: &mut dyn FnMut()) -> Result<Value, AwsError> {
        self.call_with(call, self.is_through_profile(call), Some(look))
    }
}

impl Runner {
    /// Whether `call` goes through [`RUN_COMMAND_PROFILE`], as the settings file is now.
    fn is_through_profile(&self, call: &Call) -> bool {
        is_run_command(call) && has_profile(RUN_COMMAND_PROFILE, &*self.lookup)
    }

    /// One call of the AWS CLI, through [`RUN_COMMAND_PROFILE`] when `through_profile`, and in a new
    /// session of the stacks' role when the call takes one ([`Session::for_call`]). `look` is
    /// [`Aws::call_watched`]'s.
    fn call_with(
        &self,
        call: &Call,
        through_profile: bool,
        look: Option<&mut dyn FnMut()>,
    ) -> Result<Value, AwsError> {
        let program = self.aws_program()?;
        let cannot_run = || AwsError::CannotRun(program.cannot_start.clone());
        let session = Session::for_call(call, &program, &*self.lookup).inspect_err(|error| {
            if let (Output::PassThrough, AwsError::Failed(text)) = (call.output, error) {
                let _ = std::io::stderr().write_all(session::failure_line(text).as_bytes());
            }
        })?;
        let in_session = session.is_some();
        let mut cmd = command(&program.path);
        cmd.args(aws_args(call, through_profile))
            .stdin(Stdio::null());
        set_stack_attempts(&mut cmd, call, &*self.lookup);
        if call.service == "ec2" && call.operation == "create-snapshot" {
            // There is no idempotency token. An automatic retry after a lost
            // reply could charge for a second copy beyond the project's limit.
            cmd.env("AWS_MAX_ATTEMPTS", "1");
        }
        if let Some(session) = session {
            // From here on `cmd` MUST NOT be formatted: its `Debug` prints the session.
            session.give_to(&mut cmd);
        }
        match call.output {
            Output::Json | Output::Checked => {
                let out = start(cmd.stdout(Stdio::piped()).stderr(Stdio::piped()))
                    .and_then(|child| self.output_of(child, look))
                    .map_err(|_| cannot_run())?;
                if !out.status.success() {
                    return Err(aws_failure(
                        &out.stderr,
                        &out.stdout,
                        out.status,
                        through_profile,
                        in_session,
                    ));
                }
                if call.output == Output::Checked {
                    // The answer is not read beyond the exit code (operator.md, The AWS side).
                    return Ok(Value::Null);
                }
                let text = String::from_utf8_lossy(&out.stdout);
                let text = json_text(&text);
                if text.is_empty() {
                    return Ok(Value::Null);
                }
                serde_json::from_str(text).map_err(|_| {
                    AwsError::Failed(format!(
                        "Unexpected answer from {} {}: not JSON.",
                        call.service, call.operation
                    ))
                })
            }
            Output::PassThrough => {
                let mut child = start(cmd.stdout(Stdio::piped()).stderr(Stdio::piped()))
                    .map_err(|_| cannot_run())?;
                // Both streams pass through as written, and are kept for the error text.
                let out = tee(child.stdout.take(), std::io::stdout);
                let err = tee(child.stderr.take(), std::io::stderr);
                let status = self.wait_for(&mut child, look).map_err(|_| cannot_run())?;
                let (out, err) = (out.join(), err.join());
                if status.success() {
                    return Ok(Value::Null);
                }
                Err(aws_failure(&err, &out, status, through_profile, in_session))
            }
            Output::Ignore => {
                // The exit code is not checked: the call after it is the check. The stdout is
                // never passed; the stderr only when the runner was built to pass it.
                let stderr = if self.pass_ignored_stderr {
                    Stdio::inherit()
                } else {
                    Stdio::null()
                };
                start(cmd.stdout(Stdio::null()).stderr(stderr))
                    .and_then(|mut child| self.wait_for(&mut child, look))
                    .map_err(|_| cannot_run())?;
                Ok(Value::Null)
            }
        }
    }

    /// Waits for `child` to end, with `look` run as [`Aws::call_watched`] says.
    fn wait_for(
        &self,
        child: &mut Child,
        look: Option<&mut dyn FnMut()>,
    ) -> std::io::Result<ExitStatus> {
        let Some(look) = look else {
            return child.wait();
        };
        let mut since = Instant::now();
        loop {
            if let Some(status) = child.try_wait()? {
                return Ok(status);
            }
            if since.elapsed() >= self.look_every {
                look();
                since = Instant::now();
            } else {
                std::thread::sleep(END_ASKED_EVERY);
            }
        }
    }

    /// [`Child::wait_with_output`], with `look` as in [`Runner::wait_for`].
    fn output_of(
        &self,
        mut child: Child,
        look: Option<&mut dyn FnMut()>,
    ) -> std::io::Result<std::process::Output> {
        if look.is_none() {
            return child.wait_with_output();
        }
        // Read as they are written, or a program that fills one never ends.
        let out = tee(child.stdout.take(), std::io::sink);
        let err = tee(child.stderr.take(), std::io::sink);
        let status = self.wait_for(&mut child, look)?;
        Ok(std::process::Output {
            status,
            stdout: out.join(),
            stderr: err.join(),
        })
    }
}

/// A thread that copies one of a child's streams to the operator's own, as it is written, and
/// keeps a copy.
struct Tee(Option<std::thread::JoinHandle<Vec<u8>>>);

impl Tee {
    fn join(self) -> Vec<u8> {
        self.0.and_then(|h| h.join().ok()).unwrap_or_default()
    }
}

fn tee<R, W>(stream: Option<R>, sink: fn() -> W) -> Tee
where
    R: Read + Send + 'static,
    W: Write + 'static,
{
    Tee(stream.map(|mut stream| {
        std::thread::spawn(move || {
            let mut kept = Vec::new();
            let mut buf = [0u8; 4096];
            while let Ok(n) = stream.read(&mut buf) {
                if n == 0 {
                    break;
                }
                kept.extend_from_slice(&buf[..n]);
                let mut out = sink();
                let _ = out.write_all(&buf[..n]);
                let _ = out.flush();
            }
            kept
        })
    }))
}

/// Gap FA-15's rule: no `%`, no double quote, no control character, no trailing backslash.
fn check_remote_command(command: &str) -> Result<(), Failure> {
    let reason = if command.contains('%') {
        "it holds a percent sign"
    } else if command.contains('"') {
        "it holds a double quote"
    } else if command.chars().any(char::is_control) {
        "it holds a control character"
    } else if command.ends_with('\\') {
        "it ends in a backslash"
    } else {
        return Ok(());
    };
    Err(Failure {
        message: format!("agentspace: The remote command cannot be sent: {reason}."),
        caller: CallerFailure::CouldNotReach,
    })
}

impl Remote for Runner {
    fn ssh(&self, options: &[&str], remote_command: Option<&str>) -> Result<i32, Failure> {
        if let Some(remote) = remote_command {
            check_remote_command(remote)?;
        }
        let program = program_or_default(&self.ctx, &*self.lookup, SSH_VAR, "ssh.exe")?;
        // The remote command is one argument, the last. On Windows `Command` quotes each argument
        // to the C runtime's rules in full (quotes around one with a space or a tab, a double
        // quote escaped, and the backslashes before one doubled), and for a `.cmd` stand-in to
        // `cmd.exe`'s; a command that passed the check above holds nothing either quoting cannot
        // give back whole.
        let args: Vec<&OsStr> = options
            .iter()
            .copied()
            .chain(remote_command)
            .map(OsStr::new)
            .collect();
        self.run_remote(&program, &args)
    }

    fn scp(&self, args: &[&str]) -> Result<i32, Failure> {
        let program = program_or_default(&self.ctx, &*self.lookup, SCP_VAR, "scp.exe")?;
        let args: Vec<&OsStr> = args.iter().copied().map(OsStr::new).collect();
        self.run_remote(&program, &args)
    }
}

/// D161 P2: a program this crate starts runs with execution-speed throttling off, read through the
/// child's handle while it waits. The stand-in is Windows' own `PING.EXE` by full path, which waits
/// about a second a ping; each test ends it by its handle. A process that has exited reads as all
/// clear, so the state is read while it runs.
///
/// Each stand-in runs with `USERPROFILE`, `HOME`, `LOCALAPPDATA` and `APPDATA` moved into a
/// throwaway home under the temp folder, and `TMP` and `TEMP` kept (AGENTS.md, Terry's real files
/// in a review). The home is removed once its child has ended.
#[cfg(all(test, windows))]
mod throttling_tests {
    use super::*;

    /// Ends the child by its own handle when the test leaves, whatever the outcome, and then
    /// removes its throwaway home.
    struct EndOnDrop {
        child: Child,
        /// Held only to be removed, after `drop` below has ended the child.
        _home: tempfile::TempDir,
    }

    impl EndOnDrop {
        fn new(child: Child, home: tempfile::TempDir) -> Self {
            Self { child, _home: home }
        }
    }

    impl Drop for EndOnDrop {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    /// A stand-in that waits: 30 pings of the loopback address, with its streams closed, and the
    /// throwaway home its environment points at.
    fn waiting_stand_in() -> (Command, tempfile::TempDir) {
        let home = tempfile::Builder::new()
            .prefix("agentspace-run-throttling-")
            .tempdir()
            .expect("The throwaway home is made");
        let local = home.path().join("local");
        let roaming = home.path().join("roaming");
        for folder in [&local, &roaming] {
            std::fs::create_dir_all(folder).expect("A folder of the throwaway home is made");
        }
        let root = std::env::var_os("SystemRoot").expect("SystemRoot is set");
        let mut cmd = Command::new(Path::new(&root).join("System32").join("PING.EXE"));
        cmd.args(["-n", "30", "127.0.0.1"])
            .env("USERPROFILE", home.path())
            .env("HOME", home.path())
            .env("LOCALAPPDATA", &local)
            .env("APPDATA", &roaming)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        prepare_child_env(&mut cmd);
        (cmd, home)
    }

    /// The child's state, read while it still runs.
    fn state_while_running(child: &mut Child) -> Throttling {
        let state = throttling_of(child).expect("The child's throttling state reads");
        assert_eq!(
            child.try_wait().expect("The child can be waited for"),
            None,
            "The stand-in ended before its state was read"
        );
        state
    }

    fn assert_off(state: Throttling) {
        assert_ne!(
            state.control_mask & Throttling::EXECUTION_SPEED,
            0,
            "EXECUTION_SPEED is not in the child's ControlMask: {state:?}"
        );
        assert_eq!(
            state.state_mask & Throttling::EXECUTION_SPEED,
            0,
            "EXECUTION_SPEED is set in the child's StateMask: {state:?}"
        );
        assert!(state.execution_speed_off());
    }

    #[test]
    fn a_start_turns_execution_speed_throttling_off_for_its_child() {
        let (mut cmd, home) = waiting_stand_in();
        let mut child = EndOnDrop::new(start(&mut cmd).expect("The stand-in starts"), home);
        assert_off(state_while_running(&mut child.child));
    }

    #[test]
    fn a_guarded_start_turns_execution_speed_throttling_off_for_its_child() {
        let (mut cmd, home) = waiting_stand_in();
        let mut child = EndOnDrop::new(start_guarded(&mut cmd).expect("The stand-in starts"), home);
        assert_off(state_while_running(&mut child.child));
    }

    /// The probe tells the two apart: a child started plainly reads with nothing under its control.
    #[test]
    fn a_plain_spawn_reads_throttling_under_the_system_s_control() {
        let (mut cmd, home) = waiting_stand_in();
        let mut child = EndOnDrop::new(cmd.spawn().expect("The stand-in starts"), home);
        let state = state_while_running(&mut child.child);
        assert_eq!(state.control_mask & Throttling::EXECUTION_SPEED, 0);
        assert!(!state.execution_speed_off());
    }

    #[test]
    fn the_judge_rejects_planted_states() {
        let off = Throttling {
            control_mask: 1,
            state_mask: 0,
        };
        assert!(off.execution_speed_off());
        for bad in [(0, 0), (1, 1), (0, 1), (4, 0)] {
            let planted = Throttling {
                control_mask: bad.0,
                state_mask: bad.1,
            };
            assert!(!planted.execution_speed_off(), "{planted:?}");
        }
        assert_eq!(
            Throttling::EXECUTION_SPEED,
            windows_sys::Win32::System::Threading::PROCESS_POWER_THROTTLING_EXECUTION_SPEED
        );
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::os::unix::fs::PermissionsExt;

    // A script written in one thread can be "text file busy" when another thread forks while its
    // file is open for writing, so the tests that start programs run one at a time.
    fn serial() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A throwaway folder under the temp folder, removed when it drops.
    struct Tmp(tempfile::TempDir);

    impl std::ops::Deref for Tmp {
        type Target = Path;
        fn deref(&self) -> &Path {
            self.0.path()
        }
    }

    fn temp_dir() -> Tmp {
        Tmp(tempfile::Builder::new()
            .prefix("agentspace-run-unit-")
            .tempdir()
            .unwrap())
    }

    fn ctx(dir: &Path) -> Context {
        Context {
            home: dir.join("home"),
            local_app_data: None,
            system_root: dir.join("root"),
            nested: false,
        }
    }

    fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn runner(dir: &Path, vars: &[(&str, &Path)]) -> Runner {
        let map: HashMap<String, OsString> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.as_os_str().to_os_string()))
            .collect();
        Runner::with_lookup(ctx(dir), move |name| map.get(name).cloned())
    }

    #[test]
    fn aws_arguments_follow_fb07_order() {
        let _serial = serial();
        let dir = temp_dir();
        let aws = script(
            &dir,
            "aws",
            "printf '%s\\n' \"$@\" > \"$0.args\"; echo '{\"a\":1}'",
        );
        let r = runner(&dir, &[(AWS_VAR, &aws)]);
        let call = Call {
            region: agentspace_operator_api::DEFAULT_REGION,
            service: "ec2",
            operation: "describe-instances",
            args: &["--instance-ids", "i-0123456789abcdef0"],
            output: Output::Json,
        };
        let v = r.call(&call).unwrap();
        assert_eq!(v["a"], 1);
        let got = std::fs::read_to_string(dir.join("aws.args")).unwrap();
        let want = "ec2\ndescribe-instances\n--region\nus-east-2\n--output\njson\n--instance-ids\ni-0123456789abcdef0\n";
        assert_eq!(got, want);
    }

    /// D252 A6: a watched call's look runs again and again while the program does, on the calling thread, and
    /// never once it has ended; and the call is the same call, its arguments, its answer and its failure. The
    /// stand-in waits for a file that the third look makes, so it has ended only after a look.
    #[test]
    fn a_watched_call_looks_while_its_program_runs_and_answers_as_the_call_does() {
        let _serial = serial();
        for output in [
            Output::Json,
            Output::Checked,
            Output::Ignore,
            Output::PassThrough,
        ] {
            for code in [0, 7] {
                let dir = temp_dir();
                let aws = script(
                    &dir,
                    "aws",
                    &format!(
                        "echo \"$*\" >> \"$0.args\"\nn=0\nwhile [ ! -e \"${{0%/*}}/go\" ] && [ $n -lt 500 ]\ndo sleep 0.02; n=$((n+1))\ndone\necho '{{\"a\":1}}'\necho boom >&2\nexit {code}"
                    ),
                );
                let mut r = runner(&dir, &[(AWS_VAR, &aws)]);
                r.look_every = Duration::from_millis(20);
                let call = Call {
                    region: agentspace_operator_api::DEFAULT_REGION,
                    service: "cloudformation",
                    operation: "deploy",
                    args: &["--stack-name", "agentspace-host-made-up"],
                    output,
                };
                let (mut looks, here) = (0, std::thread::current().id());
                let watched = r.call_watched(&call, &mut || {
                    assert_eq!(std::thread::current().id(), here);
                    looks += 1;
                    if looks == 3 {
                        std::fs::write(dir.join("go"), "").unwrap();
                    }
                });
                assert!(looks >= 3, "{output:?} {code}: {looks}");
                assert_eq!(watched, r.call(&call), "{output:?} {code}");
                if code != 0 && output != Output::Ignore {
                    assert_eq!(watched, Err(AwsError::Failed("boom".to_string())));
                }
                let sent = std::fs::read_to_string(dir.join("aws.args")).unwrap();
                let sent: Vec<&str> = sent.lines().collect();
                assert!(sent.len() == 2 && sent[0] == sent[1], "{sent:?}");
            }
        }
    }

    /// The operator's own runner looks first after about 10 seconds, so a call that ends at once has no look,
    /// and a program that writes more than a pipe holds still ends.
    #[test]
    fn a_watched_call_that_ends_at_once_has_no_look() {
        let _serial = serial();
        let dir = temp_dir();
        let aws = script(
            &dir,
            "aws",
            "head -c 300000 /dev/zero | tr '\\0' ' '; echo '{}'",
        );
        let r = runner(&dir, &[(AWS_VAR, &aws)]);
        assert_eq!(r.look_every, Duration::from_secs(10));
        let call = Call {
            region: agentspace_operator_api::DEFAULT_REGION,
            service: "ec2",
            operation: "describe-instances",
            args: &[],
            output: Output::Json,
        };
        let answer = r.call_watched(&call, &mut || panic!("There was nothing to look at"));
        assert_eq!(answer, Ok(serde_json::json!({})));
    }

    /// A stand-in `aws` that keeps each call's arguments, one line a call, and whether it was given
    /// `AWS_PROFILE`; a runner whose home holds `config` as its settings file, when given.
    fn profiled(dir: &Path, config: Option<&str>) -> (Runner, PathBuf) {
        let aws = script(dir, "aws", "echo \"$*\" >> \"$0.args\"; echo '{}'");
        let home = dir.join("home");
        std::fs::create_dir_all(home.join(".aws")).unwrap();
        if let Some(text) = config {
            std::fs::write(home.join(".aws").join("config"), text).unwrap();
        }
        let other = Path::new("other-profile");
        let r = runner(
            dir,
            &[(AWS_VAR, &aws), ("HOME", &home), ("AWS_PROFILE", other)],
        );
        (r, dir.join("aws.args"))
    }

    /// The four calls of a patch check and the guard's stop, through `r`, and whether each says it
    /// was sent through the profile.
    fn routed(r: &Runner) -> Vec<bool> {
        [
            ("ssm", "describe-instance-information"),
            ("ssm", "send-command"),
            ("ssm", "get-command-invocation"),
            ("ec2", "stop-instances"),
        ]
        .iter()
        .map(|(service, operation)| {
            let (answer, through) = r.call_routed(&Call {
                region: agentspace_operator_api::DEFAULT_REGION,
                service,
                operation,
                args: &["--x", "y"],
                output: Output::Json,
            });
            assert!(answer.is_ok());
            through
        })
        .collect()
    }

    /// D195 R3: with the profile there, `ssm send-command` alone carries it, whatever `AWS_PROFILE`
    /// names. **This fails if `get-command-invocation` ever carries the profile.**
    #[test]
    fn only_send_command_carries_the_profile_and_only_when_it_is_there() {
        let _serial = serial();
        let line = |operation: &str, profile: &str| {
            format!("{operation} --region us-east-2 --output json{profile} --x y\n")
        };
        let all = |profile: &str| {
            [
                line("ssm describe-instance-information", ""),
                line("ssm send-command", profile),
                line("ssm get-command-invocation", ""),
                line("ec2 stop-instances", ""),
            ]
            .concat()
        };
        let dir = temp_dir();
        let (r, log) = profiled(&dir, Some("[profile agentspace-run-command]\n"));
        assert_eq!(routed(&r), [false, true, false, false]);
        assert_eq!(
            std::fs::read_to_string(&log).unwrap(),
            all(" --profile agentspace-run-command")
        );
        for config in [None, Some("[profile other]\n")] {
            let dir = temp_dir();
            let (r, log) = profiled(&dir, config);
            assert_eq!(routed(&r), [false; 4]);
            assert_eq!(std::fs::read_to_string(&log).unwrap(), all(""));
        }
    }

    /// The file is read at each send, so a profile made or removed while a program runs counts from
    /// the next one.
    #[test]
    fn the_settings_file_is_read_again_at_each_send() {
        let _serial = serial();
        let dir = temp_dir();
        let (r, _) = profiled(&dir, None);
        let config = dir.join("home").join(".aws").join("config");
        assert_eq!(routed(&r), [false; 4]);
        std::fs::write(&config, "[profile agentspace-run-command]\n").unwrap();
        assert_eq!(routed(&r), [false, true, false, false]);
        std::fs::remove_file(&config).unwrap();
        assert_eq!(routed(&r), [false; 4]);
    }

    /// A role that cannot be taken fails the one call, with the CLI's own words, and nothing is
    /// sent with the plain sign-in in its place.
    #[test]
    fn a_role_that_cannot_be_taken_fails_with_no_second_call() {
        let _serial = serial();
        let dir = temp_dir();
        let (r, log) = profiled(&dir, Some("[profile agentspace-run-command]\n"));
        script(
            &dir,
            "aws",
            "echo \"$*\" >> \"$0.args\"; echo 'The source profile \"x\" must have credentials.' >&2; exit 253",
        );
        let send = Call {
            region: agentspace_operator_api::DEFAULT_REGION,
            service: "ssm",
            operation: "send-command",
            args: &[],
            output: Output::Json,
        };
        let words = "The source profile \"x\" must have credentials.";
        assert_eq!(
            r.call_routed(&send),
            (Err(AwsError::Failed(words.into())), true)
        );
        assert_eq!(std::fs::read_to_string(&log).unwrap().lines().count(), 1);
        assert_eq!(r.call(&send), Err(AwsError::Failed(words.into())));
    }

    /// A profile with no `role_arn` under its header: AWS CLI v2 says that it found no credentials and
    /// names `aws login`. Through the profile that is a role that cannot be taken, with the CLI's own
    /// words; with no profile it is the lost sign-in, as every other sign-in text is either way.
    #[test]
    fn no_credentials_through_the_profile_is_no_lost_sign_in() {
        let _serial = serial();
        const NONE: &str =
            "Unable to locate credentials. You can configure credentials by running \"aws login\".";
        const LOST: &str = "Your session has expired. Please reauthenticate using 'aws login'.";
        let coded = format!("An error occurred (NoCredentials): {NONE}");
        let upper = NONE.to_uppercase();
        let both = format!("{NONE} {LOST}");
        let with = Some("[profile agentspace-run-command]\nregion = us-east-2\n");
        let answer = |config: Option<&str>, text: &str, operation: &str| {
            let dir = temp_dir();
            let (r, _) = profiled(&dir, config);
            std::fs::write(dir.join("words"), format!("\n{text}\n")).unwrap();
            script(&dir, "aws", "cat \"${0%/*}/words\" >&2; exit 253");
            r.call(&Call {
                region: agentspace_operator_api::DEFAULT_REGION,
                service: "ssm",
                operation,
                args: &[],
                output: Output::Json,
            })
        };
        for text in [NONE, &coded, &upper, &both] {
            assert_eq!(
                answer(with, text, "send-command"),
                Err(AwsError::Failed(text.to_string()))
            );
            assert_eq!(answer(None, text, "send-command"), Err(AwsError::SignIn));
            // A call that is never sent through the profile keeps the sign-in test beside one.
            assert_eq!(
                answer(with, text, "get-command-invocation"),
                Err(AwsError::SignIn)
            );
        }
        for config in [with, None] {
            assert_eq!(answer(config, LOST, "send-command"), Err(AwsError::SignIn));
        }
    }

    #[test]
    fn sign_in_phrases_in_any_case() {
        for phrase in [
            "Your Token Has EXPIRED",
            "Run AWS LOGIN",
            "unable to locate CREDENTIALS",
        ] {
            assert!(is_sign_in_failure(phrase), "{phrase}");
        }
        assert!(!is_sign_in_failure("Access denied"));
    }

    #[test]
    fn other_failure_gives_trimmed_text() {
        let _serial = serial();
        let dir = temp_dir();
        let aws = script(&dir, "aws", "echo '  boom  ' >&2; exit 254");
        let r = runner(&dir, &[(AWS_VAR, &aws)]);
        let call = Call {
            region: agentspace_operator_api::DEFAULT_REGION,
            service: "ec2",
            operation: "x",
            args: &[],
            output: Output::Json,
        };
        assert_eq!(r.call(&call), Err(AwsError::Failed("boom".into())));
    }

    #[test]
    fn sign_in_failure_and_ignore_unchecked_exit() {
        let _serial = serial();
        let dir = temp_dir();
        let aws = script(
            &dir,
            "aws",
            "echo 'The SSO session has expired' >&2; exit 255",
        );
        let r = runner(&dir, &[(AWS_VAR, &aws)]);
        let mut call = Call {
            region: agentspace_operator_api::DEFAULT_REGION,
            service: "ec2",
            operation: "x",
            args: &[],
            output: Output::Json,
        };
        assert_eq!(r.call(&call), Err(AwsError::SignIn));
        call.output = Output::PassThrough;
        assert_eq!(r.call(&call), Err(AwsError::SignIn));
        call.output = Output::Ignore;
        assert_eq!(r.call(&call), Ok(Value::Null));
    }

    #[test]
    fn seam_names_nothing_runnable_never_falls_back() {
        let _serial = serial();
        let dir = temp_dir();
        let missing = dir.join("missing");
        let r = runner(
            &dir,
            &[(AWS_VAR, &missing), (SSH_VAR, &dir), (SCP_VAR, &missing)],
        );
        let call = Call {
            region: agentspace_operator_api::DEFAULT_REGION,
            service: "ec2",
            operation: "x",
            args: &[],
            output: Output::Json,
        };
        let want = format!(
            "agentspace: {AWS_VAR} names {}, which cannot be run.",
            missing.display()
        );
        assert_eq!(r.call(&call), Err(AwsError::CannotRun(want)));
        let f = r.ssh(&[], None).unwrap_err();
        assert_eq!(
            f.message,
            format!(
                "agentspace: {SSH_VAR} names {}, which cannot be run.",
                dir.display()
            )
        );
        assert!(r.scp(&[]).is_err());
        let plain = dir.join("plain");
        std::fs::write(&plain, "x").unwrap();
        assert!(runnable(SSH_VAR, plain.as_os_str()).is_err());
    }

    #[test]
    fn blank_seam_means_default() {
        let _serial = serial();
        let dir = temp_dir();
        let blank = Runner::with_lookup(ctx(&dir), |_| Some(OsString::from("  \t ")));
        let want = dir.join("root/System32/OpenSSH/ssh.exe");
        std::fs::create_dir_all(want.parent().unwrap()).unwrap();
        std::fs::write(&want, "x").unwrap();
        assert_eq!(blank.ssh_program().unwrap(), want);
        assert_eq!(ssh_program_with(&ctx(&dir), &|_| None).unwrap(), want);
    }

    #[test]
    fn path_with_spaces_taken_whole() {
        let _serial = serial();
        let tmp = temp_dir();
        let dir = tmp.join("a folder");
        std::fs::create_dir_all(&dir).unwrap();
        let ssh = script(&dir, "my ssh", "exit 7");
        let r = runner(&dir, &[(SSH_VAR, &ssh)]);
        assert_eq!(r.ssh(&["-o", "X=y"], Some("echo hi")).unwrap(), 7);
    }

    #[test]
    fn remote_command_is_one_last_argument() {
        let _serial = serial();
        let dir = temp_dir();
        let ssh = script(
            &dir,
            "ssh",
            "printf '%s\\n' \"$#\" \"$@\" > \"$0.args\"; exit 0",
        );
        let r = runner(&dir, &[(SSH_VAR, &ssh)]);
        let code = r
            .ssh(&["-o", "BatchMode=yes", "devbox"], Some("cat a & echo b"))
            .unwrap();
        assert_eq!(code, 0);
        let got = std::fs::read_to_string(dir.join("ssh.args")).unwrap();
        assert_eq!(got, "4\n-o\nBatchMode=yes\ndevbox\ncat a & echo b\n");
    }

    #[test]
    fn remote_command_refusals() {
        let _serial = serial();
        let dir = temp_dir();
        let ssh = script(&dir, "ssh", "exit 0");
        let r = runner(&dir, &[(SSH_VAR, &ssh)]);
        for bad in ["a%b", "a\"b", "a\nb", "a\tb", "a\u{7f}b", "ends\\"] {
            assert!(r.ssh(&[], Some(bad)).is_err(), "{bad:?}");
        }
        assert_eq!(r.ssh(&[], Some("a & b | c < d > e ^ f ! g")).unwrap(), 0);
    }

    #[test]
    fn stdin_is_closed_and_environment_is_set() {
        let _serial = serial();
        let dir = temp_dir();
        let ssh = script(
            &dir,
            "ssh",
            "if read x; then echo read > \"$0.out\"; else echo eof > \"$0.out\"; fi; \
             echo \"$AGENTSPACE_NESTED\" >> \"$0.out\"",
        );
        let r = runner(&dir, &[(SSH_VAR, &ssh)]);
        r.ssh(&[], None).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("ssh.out")).unwrap(),
            "eof\n1\n"
        );
    }

    #[test]
    fn posix_fd_state_variables_are_removed() {
        let names = ["PATH", "c28f_POSIX_FD_STATE", "X_POSIX_FD_STATEX"].map(OsString::from);
        let mut cmd = Command::new("x");
        prepare_with_env(&mut cmd, names.into_iter());
        let envs: HashMap<_, _> = cmd.get_envs().collect();
        assert_eq!(envs[OsStr::new("c28f_POSIX_FD_STATE")], None);
        assert!(!envs.contains_key(OsStr::new("PATH")));
        assert!(!envs.contains_key(OsStr::new("X_POSIX_FD_STATEX")));
        assert_eq!(envs[OsStr::new("AGENTSPACE_NESTED")], Some(OsStr::new("1")));
    }
}

/// The note of the ready instance, on every platform (D172 K13). An assertion names what it found as
/// none, the noted one or another, never the value.
#[cfg(test)]
mod ready_instance_tests {
    use super::*;

    /// Made up, as every ID here is.
    const ID: &str = "i-0123456789abcdef0";
    const OTHER: &str = "i-0fedcba9876543210";

    /// Forgets the note as a test begins and as it ends, however it ends: under `--test-threads=1`
    /// every test runs on one thread.
    struct Clean;

    impl Clean {
        fn start() -> Clean {
            forget_ready_instance();
            Clean
        }
    }

    impl Drop for Clean {
        fn drop(&mut self) {
            forget_ready_instance();
        }
    }

    /// What a command prepared now would carry: `Some("removed")` when the variable is taken away
    /// from what it would inherit, and `None` when the command says nothing about it.
    fn carried(cmd: &Command) -> Option<&'static str> {
        cmd.get_envs()
            .find(|(name, _)| *name == OsStr::new(READY_INSTANCE_VAR))
            .map(|(_, value)| match value {
                None => "removed",
                Some(value) if value == OsStr::new(ID) => "the first",
                Some(value) if value == OsStr::new(OTHER) => "the other",
                Some(_) => "something else",
            })
    }

    fn prepared() -> Command {
        let mut cmd = Command::new("x");
        prepare_child_env(&mut cmd);
        cmd
    }

    /// (plant ri1-never-set)
    #[test]
    fn a_noted_instance_reaches_the_next_command_and_a_new_note_replaces_it() {
        let _clean = Clean::start();
        note_ready_instance(ID);
        assert_eq!(carried(&prepared()), Some("the first"));
        assert!(ready_instance().as_deref() == Some(ID));
        note_ready_instance(OTHER);
        assert_eq!(carried(&prepared()), Some("the other"));
        assert!(ready_instance().as_deref() == Some(OTHER));
    }

    /// (plant ri2-inherited-kept)
    #[test]
    fn with_none_noted_the_variable_is_removed_inherited_or_set_on_the_command() {
        let _clean = Clean::start();
        // `removed` is what takes an inherited value away: a command that said nothing would pass
        // it on.
        assert_eq!(carried(&prepared()), Some("removed"));
        let mut cmd = Command::new("x");
        cmd.env(READY_INSTANCE_VAR, OTHER);
        prepare_child_env(&mut cmd);
        assert_eq!(carried(&cmd), Some("removed"));
    }

    #[test]
    fn a_forgotten_or_an_empty_instance_is_none() {
        let _clean = Clean::start();
        note_ready_instance(ID);
        forget_ready_instance();
        assert!(ready_instance().is_none());
        assert_eq!(carried(&prepared()), Some("removed"));
        note_ready_instance(ID);
        note_ready_instance("");
        assert!(ready_instance().is_none());
        assert_eq!(carried(&prepared()), Some("removed"));
    }

    #[test]
    fn another_thread_sees_none() {
        let _clean = Clean::start();
        note_ready_instance(ID);
        let there = std::thread::spawn(|| (ready_instance().is_none(), carried(&prepared())))
            .join()
            .unwrap();
        assert!(there.0, "Another thread read this thread's note");
        assert_eq!(there.1, Some("removed"));
        assert_eq!(carried(&prepared()), Some("the first"));
    }
}

/// The region a call passes, on every platform (D183 R2, D184 L4): its own [`Call::region`], in
/// gap FB-07's place, whatever region it names.
#[cfg(test)]
mod region_tests {
    use super::*;

    fn passed(region: &str) -> Vec<String> {
        let call = Call {
            region,
            service: "ec2",
            operation: "describe-instances",
            args: &["--instance-ids", "i-0123456789abcdef0"],
            output: Output::Json,
        };
        aws_args(&call, false)
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn a_call_passes_its_own_region() {
        for region in [
            agentspace_operator_api::DEFAULT_REGION,
            "eu-west-3",
            "ap-south-2",
        ] {
            assert_eq!(
                passed(region),
                [
                    "ec2",
                    "describe-instances",
                    "--region",
                    region,
                    "--output",
                    "json",
                    "--instance-ids",
                    "i-0123456789abcdef0",
                ]
            );
        }
    }
}

/// The two profiles the runner looks for (D195 R2, R3; D215 S1, S2), on every platform: the header
/// forms, which file is read, and the arguments. Every settings file is a made-up one in a throwaway
/// folder.
#[cfg(test)]
mod profile_tests {
    use super::*;
    use agentspace_operator_api::STACKS_PROFILE;
    use std::collections::HashMap;

    /// The home variable the settings file is found under on this system, and the other one.
    const HOME: (&str, &str) = if cfg!(windows) {
        ("USERPROFILE", "HOME")
    } else {
        ("HOME", "USERPROFILE")
    };

    fn temp() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("agentspace-run-profile-")
            .tempdir()
            .unwrap()
    }

    /// Whether the profile is found with exactly these variables set.
    fn found(vars: &[(&str, &Path)]) -> bool {
        let map: HashMap<String, OsString> = vars
            .iter()
            .map(|(name, value)| (name.to_string(), value.as_os_str().to_os_string()))
            .collect();
        has_profile(RUN_COMMAND_PROFILE, &|name| map.get(name).cloned())
    }

    /// A home whose `.aws/config` holds `text`.
    fn home_with(text: &[u8]) -> tempfile::TempDir {
        let home = temp();
        std::fs::create_dir(home.path().join(".aws")).unwrap();
        std::fs::write(home.path().join(".aws").join("config"), text).unwrap();
        home
    }

    const HEADER: &[u8] = b"[profile agentspace-run-command]\n";

    /// Each profile's name, with `line`, written with the Run Command profile's name, for it.
    fn for_each_name(line: &str) -> [(&'static str, String); 2] {
        [RUN_COMMAND_PROFILE, STACKS_PROFILE]
            .map(|name| (name, line.replace(RUN_COMMAND_PROFILE, name)))
    }

    #[test]
    fn each_header_form_of_the_aws_cli_is_found() {
        for line in [
            "[profile agentspace-run-command]",
            "[profile   agentspace-run-command]",
            "[profile\tagentspace-run-command]",
            "[profile agentspace-run-command ]",
            "[profile \t agentspace-run-command\t]",
            "[profile \"agentspace-run-command\"]",
            "[profile 'agentspace-run-command']",
            "[profile 'agentspace-run-command' ]",
            "[profile agentspace-run-command] # Made up",
            "[profile agentspace-run-command]; text",
            "[profile agentspace-run-command]text",
        ] {
            for (name, line) in for_each_name(line) {
                assert!(is_profile_header(&line, name), "{line:?}");
            }
        }
    }

    #[test]
    fn every_other_line_is_a_miss() {
        for line in [
            "",
            "[",
            "]",
            "[]",
            "[profile]",
            "[profile ]",
            "[agentspace-run-command]",
            "[profile agentspace-run-command",
            "profile agentspace-run-command]",
            " [profile agentspace-run-command]",
            "\t[profile agentspace-run-command]",
            "[ profile agentspace-run-command]",
            "[\tprofile agentspace-run-command]",
            "[ profile agentspace-run-command ]",
            "#[profile agentspace-run-command]",
            "; [profile agentspace-run-command]",
            "\u{feff}[profile agentspace-run-command]",
            "[profileagentspace-run-command]",
            "[profile\"agentspace-run-command\"]",
            "[Profile agentspace-run-command]",
            "[profile Agentspace-Run-Command]",
            "[profile agentspace-run-command-2]",
            "[profile my-agentspace-run-command]",
            "[profile agentspace-run-command more]",
            "[profile agentspace-run-command] [x]",
            "[profile agentspace-run-command]]",
            "[profile \"agentspace-run-command]",
            "[profile agentspace-run-command\"]",
            "[profile \"agentspace-run-command']",
            "[profile \"\"agentspace-run-command\"\"]",
            "[profile \" agentspace-run-command\"]",
            "[profiles agentspace-run-command]",
            "[sso-session agentspace-run-command]",
            "role_arn = [profile agentspace-run-command]",
        ] {
            for (name, line) in for_each_name(line) {
                assert!(!is_profile_header(&line, name), "{line:?}");
            }
        }
    }

    /// One test serves both names, so each profile's header, and the file that holds it, is no other's.
    #[test]
    fn neither_profile_is_taken_for_the_other() {
        for (held, asked) in [
            (RUN_COMMAND_PROFILE, STACKS_PROFILE),
            (STACKS_PROFILE, RUN_COMMAND_PROFILE),
        ] {
            let line = format!("[profile {held}]");
            assert!(!is_profile_header(&line, asked), "{line:?}");
            let home = home_with(line.as_bytes());
            let lookup =
                |name: &str| (name == HOME.0).then(|| home.path().as_os_str().to_os_string());
            assert!(has_profile(held, &lookup), "{line:?}");
            assert!(!has_profile(asked, &lookup), "{line:?}");
        }
    }

    #[test]
    fn the_header_is_found_among_other_lines_whatever_ends_them() {
        for text in [
            "[default]\nregion = us-east-2\n\n[profile agentspace-run-command]\nregion = x\n",
            "[default]\r\nregion = us-east-2\r\n[profile agentspace-run-command]\r\n",
            "[default]\n[profile agentspace-run-command]",
        ] {
            let home = home_with(text.as_bytes());
            assert!(found(&[(HOME.0, home.path())]), "{text:?}");
        }
        // Bytes that are not UTF-8 elsewhere in the file change nothing.
        let mut bytes = b"[default]\nx = \xff\xfe\n".to_vec();
        bytes.extend_from_slice(HEADER);
        assert!(found(&[(HOME.0, home_with(&bytes).path())]));
        let without = home_with(b"[default]\nregion = us-east-2\n[profile other]\n");
        assert!(!found(&[(HOME.0, without.path())]));
    }

    #[test]
    fn the_settings_file_is_the_variables_else_the_homes() {
        let home = home_with(HEADER);
        assert!(found(&[(HOME.0, home.path())]));
        // The other system's home variable is not read.
        assert!(!found(&[(HOME.1, home.path())]));
        assert!(!found(&[]));
        assert!(!found(&[(HOME.0, Path::new(""))]));
        // The variable wins, whether or not its file holds the profile or is there at all.
        let (with, without) = (home.path().join("with"), home.path().join("without"));
        std::fs::write(&with, HEADER).unwrap();
        std::fs::write(&without, "[default]\n").unwrap();
        let empty = temp();
        assert!(found(&[("AWS_CONFIG_FILE", &with), (HOME.0, empty.path())]));
        for named in [
            without.as_path(),
            &home.path().join("missing"),
            // A folder cannot be read as a file.
            home.path(),
            // Set and empty is no profile, and nothing is expanded.
            Path::new(""),
            Path::new("~/.aws/config"),
        ] {
            let vars = [("AWS_CONFIG_FILE", named), (HOME.0, home.path())];
            assert!(!found(&vars), "{named:?}");
        }
    }

    fn call<'a>(service: &'a str, operation: &'a str, args: &'a [&'a str]) -> Call<'a> {
        Call {
            region: agentspace_operator_api::DEFAULT_REGION,
            service,
            operation,
            args,
            output: Output::Json,
        }
    }

    #[test]
    fn only_the_selected_profile_sets_the_count() {
        let settings = "[default]\n# max_attempts = 3\n[profile 'busy']\nMAX_ATTEMPTS : 6\n[profile quiet]\nretry_mode = standard\n";
        assert!(profile_sets_attempts(settings, "busy"));
        assert!(!profile_sets_attempts(settings, "default"));
        assert!(!profile_sets_attempts(settings, "quiet"));
        assert!(profile_sets_attempts(
            "[default]\nmax_attempts=5",
            "default"
        ));
    }

    #[test]
    fn the_profile_follows_output_json() {
        let send = call("ssm", "send-command", &["--instance-ids", "x"]);
        let shown = |through: bool| -> Vec<String> {
            aws_args(&send, through)
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect()
        };
        let plain = "ssm send-command --region us-east-2 --output json --instance-ids x";
        assert_eq!(shown(false).join(" "), plain);
        assert_eq!(
            shown(true).join(" "),
            "ssm send-command --region us-east-2 --output json --profile agentspace-run-command \
             --instance-ids x"
        );
    }

    /// The profile is `ssm send-command`'s alone (D195 R3), the reading of a command's result
    /// above all.
    #[test]
    fn only_send_command_is_a_run_command() {
        assert!(is_run_command(&call("ssm", "send-command", &[])));
        for (service, operation) in [
            ("ssm", "get-command-invocation"),
            ("ssm", "describe-instance-information"),
            ("ssm", "start-session"),
            ("ec2", "describe-instances"),
            ("ec2", "stop-instances"),
            ("cloudformation", "deploy"),
            ("other", "send-command"),
        ] {
            assert!(
                !is_run_command(&call(service, operation, &[])),
                "{service} {operation}"
            );
        }
    }
}
