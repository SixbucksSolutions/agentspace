//! `operator provision -Host <project>` (docs/operator.md, provision; docs/state.md, A host's
//! folder; D46, D48, D52, D54, D55).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **The steps MUST run in operator.md's order**: the record found (and the project list read
//!   only for a project with no record), the log opened, the run lock taken without waiting, the
//!   start recorded, then deploy, start and wait, the host's set-up, the GPU's setup on a host that
//!   has one ([`crate::gpu`]; D206 N3), the record made
//!   `ready`, `place_pending` with the disks its leases ask for, and the sign-in line. The first failure
//!   among steps 4 to 7 ends the run.
//! - **The host's set-up is the platform's** (D244 B3, D245 P2). One whose seam has the set-up row
//!   (`HostPlatform::host_setup`), both Linux ones, is set up over two connections at once
//!   ([`crate::setup`]), logged as `setup`. One without it, `windows/amd64`, takes `sync`, then
//!   `bootstrap`, and after its GPU's setup `resync` (a second `sync`, quiet, D132), whose failure is logged
//!   and ends nothing.
//! - **A lease that asks for a disk MUST be placed only once this run has seen each of its disks ready, and
//!   MUST NOT keep any other lease waiting** ([`place_with_disks`]; [`crate::lease_disks`]; D217 K3): the
//!   leases with no disk are placed first. A disk that fails leaves its lease `pending` and the host
//!   `ready`, and the run exits 0.
//! - **A run MUST NOT take a `ready` record out of `ready`** (D48; P3): on such a record step 3
//!   writes `last_attempt_at` alone, removing `last_success_at`, a failure writes nothing, and step
//!   8 writes only an `instance_id` that differs. `creating` and `failed` are for a host that was
//!   never `ready`.
//! - **Step 3's write MUST remove the record's `last_success_at`** (D77; pin P24), and **the run
//!   MUST write `last_success_at` only at step 9's end, only when it succeeded**: `place_pending`
//!   returned without error and failed or left no lease (pin P22), and no disk of a lease failed. It is
//!   the time the run ended,
//!   written under `hosts.lock` alone; a write that fails is logged `success failed` and changes
//!   nothing else (pin P23).
//! - **The deploy step MUST find its type in step 4's order** (D68, D71; pin P26): the lease state
//!   lock, then `hosts.lock` for the removal of the record's `instance_type` (whether a type is
//!   then passed or none), `hosts.lock` released, the lease state file read under the lease state
//!   lock still held, the type decided, and that lock released before any AWS call. **It passes
//!   no type while a live `ready` lease of the project holds the host**, and never maps a size to
//!   a type itself: the EC2 driver's `resize_target` does (D67).
//! - **Every change to the registry is made under `hosts.lock`**, never held across an AWS call
//!   or an ssh.
//! - **Nothing is made for a project that has no record and is not listed**: no log, no host's
//!   folder, no record. Where the host's folder is there already, the run leaves its note in it.
//! - **The log's lines are the run's own**, one per step, each landing whole at the end of the
//!   file; a line that cannot be written after 5 tries 50 ms apart is dropped and changes nothing.
//!   A reason MUST NOT hold a secret, which no failure message holds.
//! - **Every `done` line says how long its step took**, ` seconds=<n>`, and no other line does (D244 B10;
//!   [`Times`]). The log's writer adds it, and no caller passes it.
//! - **A creation AWS has no host free for goes on in the next zone** ([`end_deploy`]; D206 W7), once
//!   the run has removed the empty stack its own try left, and never before. A stack that is not
//!   certainly that one is left, and ends the run.
//! - **A deploy AWS refused, or whose role could not be taken, ends the run with a cause of its own**,
//!   and no other zone is tried ([`refused_stack`]; D215 R1, R3). A creation's empty stack is removed by the
//!   same rules, and an update removes nothing.
//! - **A run that fails leaves the host's `run-refused` note, with its cause** (D195 R4; from v1.14 for
//!   every cause, D197 W1): `refused` for a step that ended on a command AWS refused, `no-capacity`
//!   for a deploy or a start AWS has no host free for (D206 W7), `stack-refused` for a refused deploy
//!   (D215 R1), and otherwise the step's own word. **A failed `setup` leaves `bootstrap` when its step
//!   on the host was the bootstrap, and `sync` otherwise**, so that a reader meets no new word. A
//!   run whose pending leases could not all be placed leaves `place` and still exits 0, or `disks`, with
//!   each disk that failed, when nothing but those kept a lease waiting. **A run that
//!   finds its lock held MUST leave none**, and a failed `resync`, `quick failed` and `success failed`,
//!   which end nothing, leave none.
//! - **The note MUST stay until a run ends with no failure, which removes it as its last act before
//!   `run done`, or until one fails anew, which writes over it** (D197 W2). A run MUST NOT remove it as
//!   it begins, but for a note that is not older than its own start, which no reader could tell from
//!   its own. A run that is killed leaves the one before.
//! - **A failure before the log is open MUST NOT make the host's folder, or write over a running
//!   run's note**: it leaves its note only where the folder is there and no other run holds the lock.
//! - **A run MUST NOT read its stdin**, and nothing it writes to its stdout or stderr can fail it.
//! - **From v1.06 a run computes its fingerprint once, after its lock and before step 4, and on a
//!   record that was `ready` and holds one MAY make a quick start** (D162; `quick.rs`): start and
//!   wait, record `ready`, place, with no deploy, and no ssh but what a lease's disks need, keeping
//!   `full_run_at` and the fingerprint as read. A quick start that fails is logged `quick failed` and
//!   the same run goes on in full from step 4, but for one AWS has no host free for, which ends the run
//!   (D206 W7).
//! - **When the size alone differs, a resize comes first** (D244 B4): step 4 as in every run, then both
//!   members put back as they were read ([`resized`]), and then the quick start. **The members MUST NOT be
//!   in the record while AWS is called**, so a run killed before they are back leaves neither, and the next
//!   one is a full run. A deploy that left another instance or another type is logged `quick failed`, and
//!   the run goes on in full from step 5. **A run MUST NOT make a second resize.**
//! - **A run on a record that was `ready` whose fingerprint cannot be made MUST log `quick skipped` with
//!   why**, whether or not one is recorded (D162 R3). **A full run
//!   removes both in step 4.2's write, and writes both at its end only when it succeeded and its
//!   set-up logged `setup done`, or its resync `resync done`**, in the write of `last_success_at`; or, when all that is left of it is
//!   leases that wait for a disk, by themselves (D217 K6), so that the next try is a quick start.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use agentspace_ca::CaEnv;
use agentspace_driver_ec2::{PendingPlaced, Unplaced};
use agentspace_hosts::{DiskFault, Fingerprint, Host, HostKey, HostState, RunLock, SetupCause};
use agentspace_operator_api::{
    Aws, CallerLine, Context, Failure, Mode, ROLE_NOT_TAKEN, Remote, Say,
};

use crate::capacity::{self, NotRemoved};
use crate::deploy::{self, Attempt, FailedDeploy, full_home, read_hosts};
use crate::deploy_events::FailedOperation;
use crate::fingerprint::NoFingerprint;
use crate::gpu;
use crate::lease_disks;
use crate::patch_wait::PatchOutcome;
use crate::quick::{Choice, Inputs};
use crate::zone::Creation;
use crate::{Seams, stack_refusal, step_failed};

/// The resync's [`Say`] (D132; Q1's ruling; D138 S1): the run's own, with every progress line
/// suppressed, as `-Quiet` suppresses them, so the second `sync` repeats none of the first's lines.
/// A warning is not printed either, but it is not lost: each is written to the run's log as
/// `resync warning reason=<message>` the moment it is given, so it comes before the step's
/// `resync done` or `resync failed` line, in the order given. Its mode and its detail are the run's.
struct Quieted<'a> {
    say: &'a dyn Say,
    log: &'a Log,
}

impl Say for Quieted<'_> {
    fn mode(&self) -> Mode {
        self.say.mode()
    }

    fn progress(&self, _person: &str, _caller: Option<CallerLine>) {}

    fn warning(&self, person: &str) {
        self.log.line("resync", "warning", Some(person));
    }

    fn detail(&self, text: &str) {
        self.say.detail(text);
    }
}

/// The quick start's [`Say`]: the run's own, with each warning also written to the run's log as `quick
/// warning reason=<message>` the moment it is given, so it comes before the start's `start done`
/// (D195 R5). The one warning its wait gives is of a patch check AWS refused, which the quick start
/// goes on from, so nothing else in the log would say it.
struct QuickLogged<'a> {
    say: &'a dyn Say,
    log: &'a Log,
}

impl Say for QuickLogged<'_> {
    fn mode(&self) -> Mode {
        self.say.mode()
    }

    fn progress(&self, person: &str, caller: Option<CallerLine>) {
        self.say.progress(person, caller);
    }

    fn warning(&self, person: &str) {
        self.log.line("quick", "warning", Some(person));
        self.say.warning(person);
    }

    fn detail(&self, text: &str) {
        self.say.detail(text);
    }
}

/// Step 10's line, the run's last, exactly (operator.md, provision, step 10; pin P20). From v1.10
/// it names gh alone, since Claude Code and Codex need no sign-in on a host, and gh needs one only
/// when the project has no GitHub token stored on the laptop (D181 G1, G5, G6).
pub(crate) const SIGN_IN_LINE: &str = "If the project has no GitHub token stored (agentspace-operator github-token), sign gh in on this host once, by hand, under a lease: see \"Signing in on a new host\" in the agentspace README.";

/// Step 10's line for a `windows/amd64` host, which names README's own procedure for a Windows host
/// (pin P14 of v0.12-T02), exactly as operator.md's step 10 gives it. From v1.10 it names gh alone
/// (D181 G1), and from v1.15 gh needs a sign-in only when the project has no GitHub token stored on
/// the laptop, as on Linux, since the token push puts it on a Windows host too (D206 K; #0551).
pub(crate) const SIGN_IN_LINE_WINDOWS: &str = "If the project has no GitHub token stored (agentspace-operator github-token), sign gh in on this host once, by hand, under a lease: see \"Signing in on a new Windows host\" in the agentspace README.";

/// How many times a log line is tried, and the pause between tries (keeper.md, Log lines).
const LOG_TRIES: u32 = 5;
const LOG_PAUSE: Duration = Duration::from_millis(50);

/// A variable of the run's environment, as the process's environment gives it: `AGENTSPACE_STATE_DIR`,
/// `AGENTSPACE_SSH_DIR` and `AGENTSPACE_PROXY_COMMAND`, which step 9's driver context is built from.
pub(crate) type Env<'a> = &'a dyn Fn(&str) -> Option<OsString>;

/// When the run began and when its last step was closed, on the monotonic clock (D244 B10).
///
/// **A step is closed by every `begun`, `done`, `failed` and `skipped` line, by `quick resize`**, the end of
/// the choice, after which step 4 begins, **and by `tailscale warning`**, the end of a Tailscale step that only
/// warns. No other line closes one: `resync warning` and `quick
/// warning` come in the middle of their step, and `full`, `aws`, `installed` and `restarted` tell of what
/// is still under way.
struct Times {
    begun: Instant,
    closed: Instant,
}

impl Times {
    fn at(now: Instant) -> Times {
        Times {
            begun: now,
            closed: now,
        }
    }

    /// Notes a line of `step` and `outcome` written at `now`. For a `done` line, how long it took, to the
    /// nearest whole second: `run done` since `run begun`, and any other since the line that closed the step
    /// before.
    fn note(&mut self, step: &str, outcome: &str, now: Instant) -> Option<u64> {
        // `sync done; the patch run failed, see the host's journal` is a `done` line too.
        let outcome = outcome.split(';').next().unwrap_or_default();
        let since = if step == "run" {
            self.begun
        } else {
            self.closed
        };
        let took = (outcome == "done").then(|| {
            let half = Duration::from_millis(500);
            (now.saturating_duration_since(since) + half).as_secs()
        });
        if (step, outcome) == ("run", "begun") {
            self.begun = now;
        }
        if matches!(outcome, "begun" | "done" | "failed" | "skipped")
            || matches!(
                (step, outcome),
                ("quick", "resize") | ("tailscale", "warning")
            )
        {
            self.closed = now;
        }
        took
    }
}

/// The run's log, `hosts\<project>\provision.log`, open for append, sharing read, write and delete.
struct Log {
    file: File,
    times: Mutex<Times>,
}

impl Log {
    fn new(file: File) -> Log {
        Log {
            file,
            times: Mutex::new(Times::at(Instant::now())),
        }
    }

    /// Writes `<time> <step> <outcome>[ seconds=<n>][ reason=<reason>]` and one LF, in one write, retried.
    fn line(&self, step: &str, outcome: &str, reason: Option<&str>) {
        self.line_with(step, outcome, None, reason);
    }

    /// [`Log::line`], with `field` (one `name=value` with no space) after the outcome. ` seconds=<n>` is on
    /// a `done` line alone ([`Times::note`]), its last field, before a `reason`, which runs to the line's end.
    fn line_with(&self, step: &str, outcome: &str, field: Option<&str>, reason: Option<&str>) {
        let took = self
            .times
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .note(step, outcome, Instant::now());
        let time = agentspace_state::format_time(agentspace_state::now());
        let mut text = format!("{time} {step} {outcome}");
        if let Some(field) = field {
            text.push(' ');
            text.push_str(field);
        }
        if let Some(took) = took {
            text.push_str(&format!(" seconds={took}"));
        }
        if let Some(reason) = reason {
            text.push_str(" reason=");
            text.push_str(&log_reason(reason));
        }
        text.push('\n');
        for attempt in 0..LOG_TRIES {
            if (&self.file).write_all(text.as_bytes()).is_ok() {
                return;
            }
            if attempt + 1 < LOG_TRIES {
                std::thread::sleep(LOG_PAUSE);
            }
        }
    }

    fn failed(&self, step: &str, failure: &Failure) {
        self.line(step, "failed", Some(&failure.message));
    }
}

/// A failure message as a log line's reason: without its `agentspace: ` prefix, each control
/// character written `?`.
pub(crate) fn log_reason(message: &str) -> String {
    message
        .strip_prefix("agentspace: ")
        .unwrap_or(message)
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// A value as a log line's field: each control character and space written `?`, so the field
/// stays one word.
fn log_field(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_control() || c.is_whitespace() {
                '?'
            } else {
                c
            }
        })
        .collect()
}

/// Opens the log for append, creating the host's folder and the file when missing.
fn open_log(path: &Path) -> Result<Log, Failure> {
    let open = || -> std::io::Result<File> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        // The standard library opens a file sharing read, write and delete, as the log's rules
        // ask; append mode lands each write whole at the end of the file.
        OpenOptions::new().append(true).create(true).open(path)
    };
    open().map(Log::new).map_err(|e| {
        step_failed(&format!(
            "agentspace: Cannot open the provisioning log {}: {}.",
            path.display(),
            error_text(&e)
        ))
    })
}

/// The system's error text, with no final period and no line break. Rust's trailing
/// ` (os error <n>)` MUST be dropped: a message carries the system's own words alone (operator.md,
/// Exit codes).
pub(crate) fn error_text(e: &dyn std::fmt::Display) -> String {
    let text = e.to_string();
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    without_os_error(text.trim())
        .trim()
        .trim_end_matches('.')
        .to_string()
}

/// `text` without one trailing ` (os error <digits>)`, the suffix Rust's `io::Error` adds to an OS
/// error's message. Anything else, a near miss included, is returned as it is.
fn without_os_error(text: &str) -> &str {
    const OPEN: &str = " (os error ";
    if let Some(body) = text.strip_suffix(')')
        && let Some(open) = body.rfind(OPEN)
    {
        let code = &body[open + OPEN.len()..];
        let digits = code.strip_prefix('-').unwrap_or(code);
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            return &text[..open];
        }
    }
    text
}

/// A host's name as the run's messages name it (operator.md, Messages): its project on
/// `linux/arm64`, and `<project>.<os>-<arch>` on every other platform.
pub(crate) fn shown_host(key: &HostKey) -> String {
    key.host_name()
}

/// [`take_run_lock_for`] for `project`'s `linux/arm64` host.
#[cfg(test)]
fn take_run_lock(home: &Path, project: &str, log: &Log) -> Result<RunLock, Failure> {
    take_run_lock_for(home, &HostKey::linux_arm64(project), log)
}

/// Step 2's lock for the host `key`, its own folder's `provision.lock`, taken without waiting; a
/// held lock and any other failure are each logged as `run failed`, and the held lock's message
/// names the host by its host name. **A lock that cannot be opened leaves the note `log`, and a held
/// one leaves none**, since the note is then the running run's (D197 W1).
fn take_run_lock_for(home: &Path, key: &HostKey, log: &Log) -> Result<RunLock, Failure> {
    let (failure, noted) = match agentspace_hosts::try_run_lock_keyed(home, key) {
        Ok(Some(lock)) => return Ok(lock),
        Ok(None) => (
            step_failed(&format!(
                "agentspace: A provisioning run for '{}' is already running.",
                shown_host(key)
            )),
            false,
        ),
        Err(e) => (
            step_failed(&format!(
                "agentspace: Cannot take {}: {}.",
                agentspace_hosts::host_run_lock_path_keyed(home, key).display(),
                error_text(&e)
            )),
            true,
        ),
    };
    log.failed("run", &failure);
    if noted {
        leave_note(home, key, SetupCause::Log, log);
    }
    Err(failure)
}

/// A person's `deploy` takes its host's `provision.lock` the way the run's step 2 does, without
/// waiting, and holds it for its whole life (operator.md, deploy; D67's change note; pins P34 and
/// P36). A lock another program holds refuses the `deploy` with
/// `agentspace: A provisioning run or deploy for '<host name>' is already running; the deploy did not run.`;
/// one that cannot be taken for any other reason fails it with `agentspace: Cannot take <path>:
/// <error>.`. Neither writes a line to `provision.log`, which is the run's alone. The lock is the
/// host `key`'s, in its own folder (D91).
pub(crate) fn take_person_lock_keyed(home: &Path, key: &HostKey) -> Result<RunLock, Failure> {
    match agentspace_hosts::try_run_lock_keyed(home, key) {
        Ok(Some(lock)) => Ok(lock),
        Ok(None) => Err(step_failed(&format!(
            "agentspace: A provisioning run or deploy for '{}' is already running; the deploy did not run.",
            shown_host(key)
        ))),
        Err(e) => Err(step_failed(&format!(
            "agentspace: Cannot take {}: {}.",
            agentspace_hosts::host_run_lock_path_keyed(home, key).display(),
            error_text(&e)
        ))),
    }
}

/// The state folder the run's leases are in: `AGENTSPACE_STATE_DIR` when the run has it set and
/// not empty, made full, else `%USERPROFILE%\.agentspace` (operator.md, Environment variables),
/// the folder whose leases step 9 places.
pub(crate) fn state_dir_for(ctx: &Context, env: Env<'_>) -> Result<PathBuf, Failure> {
    let home = full_home(ctx);
    let home_value = home.clone().into_os_string();
    let var = |name: &str| -> Option<OsString> {
        match name {
            "USERPROFILE" => Some(home_value.clone()),
            "AGENTSPACE_STATE_DIR" => env(name),
            _ => None,
        }
    };
    let cwd = std::env::current_dir().unwrap_or_else(|_| home.clone());
    let paths = agentspace_state::resolve_paths(&var, &cwd)
        .map_err(|_| step_failed("agentspace: The state and ssh folders cannot be found."))?;
    Ok(paths.state_dir.unwrap_or_else(|| home.join(".agentspace")))
}

/// What a text of a lock's or a file's failure shows: no line break, no final period.
fn why_text(why: &str) -> String {
    error_text(&why)
}

/// Step 4.1: the lease state lock, waited for up to its 30 seconds as a lease command that changes
/// leases waits (state.md, The lease state lock). A lock not taken is
/// `agentspace: The lease state lock <path> is held by another program; try again.`, and one that
/// cannot be opened for any other reason `agentspace: Cannot take <path>: <error>.` (pin P35).
fn take_lease_lock(state_dir: &Path) -> Result<agentspace_state::LockGuard, Failure> {
    let path = state_dir.join("leases.lock");
    agentspace_state::lock(state_dir).map_err(|e| match e {
        agentspace_state::StoreError::Busy => step_failed(&format!(
            "agentspace: The lease state lock {} is held by another program; try again.",
            path.display()
        )),
        agentspace_state::StoreError::CannotLock(why)
        | agentspace_state::StoreError::Unreadable(why)
        | agentspace_state::StoreError::NotValid(why)
        | agentspace_state::StoreError::Unwritable(why) => step_failed(&format!(
            "agentspace: Cannot take {}: {}.",
            path.display(),
            why_text(&why)
        )),
    })
}

/// Step 4.3's reading: the lease state file, whole and read-only, under the lease state lock the
/// caller holds. A missing file holds no leases. A file that cannot be read or is not valid fails
/// with `agentspace: The lease state file <path> cannot be read: <reason>.`, as the guard writes it
/// (pin P26).
fn read_leases(state_dir: &Path) -> Result<Vec<agentspace_state::Record>, Failure> {
    agentspace_state::read(state_dir)
        .map(|file| file.leases)
        .map_err(|e| {
            let why = match &e {
                agentspace_state::StoreError::Unreadable(why)
                | agentspace_state::StoreError::NotValid(why)
                | agentspace_state::StoreError::CannotLock(why)
                | agentspace_state::StoreError::Unwritable(why) => why.replace(['\r', '\n'], " "),
                agentspace_state::StoreError::Busy => "the file is in use".to_string(),
            };
            step_failed(&format!(
                "agentspace: The lease state file {} cannot be read: {why}.",
                state_dir.join("leases.json").display()
            ))
        })
}

/// What the run's deploy step decides from the leases at one reading's time (step 4.3), for
/// `project`'s `linux/arm64` host: [`decide_type_for`] of its key.
#[cfg(test)]
pub(crate) fn decide_type(
    leases: &[agentspace_state::Record],
    project: &str,
    now: i64,
) -> Option<&'static str> {
    decide_type_for(leases, &HostKey::linux_arm64(project), now)
}

/// What the run's deploy step decides from the leases at one reading's time (step 4.3) for the
/// host `key`: **no type** when the project holds a live `ready` lease on the host's platform, an
/// unexpired stored `ready` record of the project and platform, so the host keeps its size while a
/// lease holds it (D66, D68's change note; pin P2(a); D91); otherwise the EC2 driver's
/// `resize_target_keyed` of the key, which the run never restates (D67; pin P7).
pub(crate) fn decide_type_for(
    leases: &[agentspace_state::Record],
    key: &HostKey,
    now: i64,
) -> Option<&'static str> {
    if is_held(leases, key, now) {
        return None;
    }
    agentspace_driver_ec2::resize_target_keyed(leases, key)
}

/// Whether a live `ready` lease of the project, on the host's platform, holds the host `key`.
fn is_held(leases: &[agentspace_state::Record], key: &HostKey, now: i64) -> bool {
    leases.iter().any(|l| {
        l.project == key.project
            && l.platform == key.platform
            && l.state == "ready"
            && agentspace_state::is_live(l, now)
    })
}

/// [`is_held`] of the leases as they are now, read under the lease state lock, which is released before
/// the caller's next call to AWS (state.md, The order of the locks).
fn is_held_now(ctx: &Context, env: Env<'_>, key: &HostKey) -> Result<bool, Failure> {
    let state_dir = state_dir_for(ctx, env)?;
    let lease_lock = take_lease_lock(&state_dir)?;
    let leases = read_leases(&state_dir)?;
    drop(lease_lock);
    Ok(is_held(&leases, key, agentspace_state::now()))
}

/// Step 4's first three steps for `project`'s `linux/arm64` host: [`find_type_for`] of its key.
#[cfg(test)]
pub(crate) fn find_type(
    ctx: &Context,
    env: Env<'_>,
    home: &Path,
    project: &str,
) -> Result<Option<&'static str>, Failure> {
    find_type_for(ctx, env, home, &HostKey::linux_arm64(project))
}

/// Step 4's first three steps, in the order of the locks (docs/state.md, The order of the locks;
/// operator.md, provision, step 4; pin P26), for the host `key`: takes the lease state lock, then
/// `hosts.lock` for the removal of the record's `instance_type`, `full_run_at` and `fingerprint`
/// in one write (D162 Q2), releases `hosts.lock`, reads the lease state file under the lease
/// state lock still held, decides the type, and releases that lock before any call to AWS. **All
/// three are removed whether a type is then passed or none**, so a run whose deploy step fails or
/// is killed leaves none of them (pin P30). Each failure comes before any call to AWS; the type
/// found, or none, is `Ok`'s.
pub(crate) fn find_type_for(
    ctx: &Context,
    env: Env<'_>,
    home: &Path,
    key: &HostKey,
) -> Result<Option<&'static str>, Failure> {
    let state_dir = state_dir_for(ctx, env)?;
    // 4.1: the lease state lock, then (inside the removal) hosts.lock.
    let lease_lock = take_lease_lock(&state_dir)?;
    // 4.2: removes the type, the full run's time and the fingerprint in one write, then releases
    // hosts.lock (D162 Q2).
    crate::registry::remove_full_run_keyed(home, key, true)?;
    // 4.3: the leases, one reading's time.
    let leases = read_leases(&state_dir)?;
    let found = decide_type_for(&leases, key, agentspace_state::now());
    // 4.4: released before any call to AWS.
    drop(lease_lock);
    Ok(found)
}

/// The quick start's reading (D162 Q4), for the host `key`, made as step 4.1 takes its lock: the
/// lease state lock, then the registry and the lease state file read under it, the type the deploy
/// step would decide, and the lock released before any call to AWS. It writes nothing, and takes
/// no other lock: the registry's read takes no `hosts.lock` (state.md, Replacing a file). The
/// record, or `None` when the key has none, and the type decided, or none. A lease state lock it
/// cannot take fails it with that lock's message.
pub(crate) fn read_choice_for(
    ctx: &Context,
    env: Env<'_>,
    home: &Path,
    key: &HostKey,
) -> Result<(Option<Host>, Option<&'static str>), Failure> {
    let state_dir = state_dir_for(ctx, env)?;
    let lease_lock = take_lease_lock(&state_dir)?;
    let hosts = read_hosts(home)?;
    let record = agentspace_hosts::host_for_keyed(&hosts, key).cloned();
    let leases = read_leases(&state_dir)?;
    let decided = decide_type_for(&leases, key, agentspace_state::now());
    drop(lease_lock);
    Ok((record, decided))
}

/// Step 3 for `project`'s `linux/arm64` host: [`record_start_for`] of its key.
#[cfg(test)]
fn record_start(home: &Path, project: &str, now: &str) -> Result<bool, Failure> {
    record_start_for(home, &HostKey::linux_arm64(project), now)
}

/// Step 3: the run's start, under `hosts.lock`, re-reading the registry, for the host `key`.
/// Returns whether the record was `ready` as the run began. A host with no record is added at the
/// end of the file, its record holding `platform` only off `linux/arm64`, with its own stack's name
/// (D91; pins P16 and P46 of v0.12-T01).
fn record_start_for(home: &Path, key: &HostKey, now: &str) -> Result<bool, Failure> {
    let held = crate::registry::lock(home)?;
    let mut hosts = read_hosts(home)?;
    let was_ready = match hosts.hosts.iter_mut().find(|h| h.is_for(key)) {
        None => {
            let mut record = Host::new(key, HostState::Creating);
            record.last_attempt_at = Some(now.to_string());
            hosts.hosts.push(record);
            false
        }
        Some(record) => {
            record.last_attempt_at = Some(now.to_string());
            // The same write removes `last_success_at`, so a run that has begun never reads as
            // one that succeeded (D77; pin P24).
            record.last_success_at = None;
            if record.state == HostState::Ready {
                true
            } else {
                record.state = HostState::Creating;
                false
            }
        }
    };
    deploy::write_hosts(home, &hosts, &held)?;
    Ok(was_ready)
}

/// [`record_failure_for`] for `project`'s `linux/arm64` host.
#[cfg(test)]
fn record_failure(home: &Path, project: &str, was_ready: bool, log: &Log) {
    record_failure_for(home, &HostKey::linux_arm64(project), was_ready, log);
}

/// The failure of step 4, 5, 6 or 7: logged, and recorded `failed` for a host that was never
/// `ready`, with its `instance_id` kept. A `ready` record is not written at all.
fn record_failure_for(home: &Path, key: &HostKey, was_ready: bool, log: &Log) {
    if was_ready {
        return;
    }
    let result = deploy::change_record(home, key, |record| {
        // A record that another writer made `ready` meanwhile is never taken out of it.
        if record.state == HostState::Ready || record.state == HostState::Failed {
            return false;
        }
        record.state = HostState::Failed;
        true
    });
    if let Err(f) = result {
        log.failed("record", &f);
    }
}

/// [`record_ready_for`] for `project`'s `linux/arm64` host.
#[cfg(test)]
fn record_ready(home: &Path, project: &str, instance_id: &str) -> Result<(), Failure> {
    record_ready_for(home, &HostKey::linux_arm64(project), instance_id)
}

/// Step 8: the host recorded `ready`, with the instance ID step 4 read.
fn record_ready_for(home: &Path, key: &HostKey, instance_id: &str) -> Result<(), Failure> {
    deploy::change_record(home, key, |record| {
        let mut changed = false;
        if record.state != HostState::Ready {
            record.state = HostState::Ready;
            changed = true;
        }
        if record.instance_id.as_deref() != Some(instance_id) {
            record.instance_id = Some(instance_id.to_string());
            changed = true;
        }
        changed
    })
}

/// [`record_ready_for`] with its log line and its progress line, for a full run and a quick start alike.
/// One that fails leaves the note of `record`.
fn record_the_end(
    home: &Path,
    key: &HostKey,
    instance_id: &str,
    log: &Log,
    say: &dyn Say,
) -> Result<(), Failure> {
    record_ready_for(home, key, instance_id).inspect_err(|f| {
        log.failed("record", f);
        leave_note(home, key, SetupCause::Record, log);
    })?;
    log.line("record", "done", None);
    say.progress(
        &format!("Recorded the host of '{}' as ready.", shown_host(key)),
        None,
    );
    Ok(())
}

/// The EC2 driver's `Context` for step 9, built from the run's environment as the lease CLI
/// builds its own (operator.md, Environment variables; P12): `USERPROFILE` is the operator's
/// home, and the state folder, the ssh folder and the ProxyCommand line come from
/// `AGENTSPACE_STATE_DIR`, `AGENTSPACE_SSH_DIR` and `AGENTSPACE_PROXY_COMMAND` when set and not
/// empty, each folder made full against the working folder.
pub(crate) fn driver_context(
    ctx: &Context,
    env: Env<'_>,
) -> Result<agentspace_driver_api::Context, Failure> {
    let home = full_home(ctx);
    let home_value = home.clone().into_os_string();
    let var = |name: &str| -> Option<OsString> {
        match name {
            "USERPROFILE" => Some(home_value.clone()),
            "AGENTSPACE_STATE_DIR" | "AGENTSPACE_SSH_DIR" => env(name),
            _ => None,
        }
    };
    let cwd = std::env::current_dir().unwrap_or_else(|_| home.clone());
    let paths = agentspace_state::resolve_paths(&var, &cwd)
        .map_err(|_| step_failed("agentspace: The state and ssh folders cannot be found."))?;
    let state_dir = paths.state_dir.unwrap_or_else(|| home.join(".agentspace"));
    let ssh_dir = paths.ssh_dir.unwrap_or_else(|| home.join(".ssh"));
    // Each is the variable made full when the run had it set and not empty, else `None`
    // (driver.md, The detached start, C7), as the lease CLI fills its own.
    let is_set = |name: &str| env(name).is_some_and(|v| !v.is_empty());
    let state_dir_env = is_set("AGENTSPACE_STATE_DIR").then(|| state_dir.clone());
    let ssh_dir_env = is_set("AGENTSPACE_SSH_DIR").then(|| ssh_dir.clone());
    let proxy_override =
        match env("AGENTSPACE_PROXY_COMMAND").filter(|v| !v.is_empty()) {
            None => None,
            Some(value) => Some(value.into_string().map_err(|_| {
                step_failed("agentspace: AGENTSPACE_PROXY_COMMAND is not valid text.")
            })?),
        };
    let system_root = Some(ctx.system_root.display().to_string()).filter(|s| !s.is_empty());
    let own_exe = std::env::current_exe().map_err(|e| {
        step_failed(&format!(
            "agentspace: The operator's own program cannot be found: {}.",
            error_text(&e)
        ))
    })?;
    Ok(agentspace_driver_api::Context {
        home,
        ssh_dir,
        proxy_override,
        system_root,
        own_exe,
        state_dir,
        // place_pending starts no provisioning run, so it needs no program for one.
        operator_program: None,
        state_dir_env,
        ssh_dir_env,
    })
}

/// One of the driver's two keyed placing steps, for a host and the leases whose disks are ready. `Err` is a
/// failure of the whole call; one lease's failure is in the result's `unplaced`.
type Place = fn(
    &agentspace_driver_api::Context,
    &HostKey,
    &HashSet<String>,
) -> Result<PendingPlaced, agentspace_driver_api::Failure>;

/// What a placing step came to, once every lease it could place is placed ([`place_with_disks`]).
struct Placement {
    /// The last call's result, which says how each lease that is still `pending` stands.
    placed: Result<PendingPlaced, Failure>,
    /// Each disk that failed.
    faults: Vec<DiskFault>,
    /// Whether a lease that asks for more disks than the host can have could not be answered.
    not_refused: bool,
}

impl Placement {
    /// Whether nothing but a lease's disk kept a lease from being placed or answered.
    fn is_done_but_for_disks(&self) -> bool {
        succeeded(&self.placed) && !self.not_refused
    }

    /// Whether the run succeeded, as far as its placing goes (pin P22).
    fn succeeded(&self) -> bool {
        self.is_done_but_for_disks() && self.faults.is_empty()
    }

    /// The cause of the run's note (D197 W1; D217 K6): `place` when a placement failed for any reason but a
    /// disk, `disks` when a disk did, and none otherwise.
    fn cause(self) -> Option<SetupCause> {
        if placement_failed(&self.placed) || self.not_refused {
            Some(SetupCause::Place)
        } else if self.faults.is_empty() {
            None
        } else {
            Some(SetupCause::Disks(self.faults))
        }
    }
}

/// Places the leases that `place` places on the host `on`, and makes the disks they ask for (D217 K3): a
/// call with no lease's disks ready, then, for as long as a lease this run has not tried waits for a disk,
/// the making of those ([`lease_disks::Progress::make`]), with a call after each disk. **With no lease that waits for
/// one it is the one call.** Neither the lease state lock nor `hosts.lock` is held as a disk is made.
///
/// Each call's result is logged and names the host ([`log_placed`], [`name_placed`]), and a call that fails
/// ends it. Then each lease that still waits on a disk gets one line, `place failed lease=<id> reason=Its
/// disk <name> is not ready on the host.`
fn place_with_disks(
    ctx: &Context,
    env: Env<'_>,
    on: &lease_disks::On<'_>,
    log: &Log,
    place: Place,
) -> Placement {
    let place_now = |ready: &HashSet<String>| {
        let placed = driver_context(ctx, env).and_then(|d| {
            place(&d, on.key, ready).map_err(|f| Failure {
                message: format!("agentspace: {}", f.message),
                caller: agentspace_operator_api::CallerFailure::Same,
            })
        });
        match &placed {
            Ok(placed) => log_placed(log, placed),
            Err(f) => log.failed("place", f),
        }
        // Before the success, which is the last thing a run writes: no program sees it (pin P24).
        name_placed(ctx, env, on.key, on.say, on.aws, log, &placed);
        placed
    };
    let told = lease_disks::Told {
        note: &|outcome, name, reason| {
            let field = format!("disk={}", log_field(name));
            log.line_with("disk", outcome, Some(&field), reason);
        },
        refuse: &|lease_id, message| refuse_disks_for(ctx, env, on.key, log, lease_id, message),
        // What it comes to is in the last call's result.
        place: &|ready| place_now(ready).ok().map(|placed| placed.waiting),
    };
    let mut disks = lease_disks::Progress::default();
    let placed = loop {
        let placed = place_now(disks.ready());
        match &placed {
            Ok(done) if disks.is_due(&done.waiting) => disks.make(on, &told, &done.waiting),
            _ => break placed,
        }
    };
    // A lease released meanwhile waits for nothing; when the last call failed, that is not known.
    let still_waits = |id: &str| {
        let waiting = placed.as_ref().map(|p| &p.waiting);
        waiting.map_or(true, |w| w.iter().any(|l| l.lease_id == id))
    };
    for (id, names) in disks.unready().iter().filter(|(id, _)| still_waits(id)) {
        let field = format!("lease={}", log_field(id));
        let reason = lease_disks::not_ready(names);
        log.line_with("place", "failed", Some(&field), Some(&reason));
    }
    Placement {
        placed,
        faults: disks.faults().to_vec(),
        not_refused: disks.not_refused(),
    }
}

/// The refusal of a lease whose disks are more than its host can have (D219 N3): the EC2 driver's
/// `refuse_disks_keyed`, logged as step 9 logs its own. Whether the lease is answered, or is not `pending`
/// any more.
fn refuse_disks_for(
    ctx: &Context,
    env: Env<'_>,
    key: &HostKey,
    log: &Log,
    lease_id: &str,
    message: &str,
) -> bool {
    let answered = refuse_with(ctx, env, log, |d| {
        agentspace_driver_ec2::refuse_disks_keyed(d, key, lease_id, message)
            .map(|answer| answer.into_iter().collect())
    });
    answered.is_some_and(|a| !a.iter().any(|u| matches!(u, Unplaced::Failed(_))))
}

/// Step 9's lines for a call that returned: `place done placed=<n>`, then, in the order the call
/// tried the leases, one `place failed lease=<id> reason=<message>` per lease whose placement
/// failed, and from v0.09 one `place refused lease=<id>` per lease it answered `unsatisfiable` and
/// one `place left lease=<id>` per lease it left for the next run, neither with a reason. The form
/// is operator.md's, provision, "Its log" (architect, 2026-11-21, for v0.07-T03; pin P37).
fn log_placed(log: &Log, placed: &PendingPlaced) {
    log.line_with(
        "place",
        "done",
        Some(&format!("placed={}", placed.placed)),
        None,
    );
    log_unplaced(log, &placed.unplaced);
    // From v1.0-T00 (pin S-RUNLOG): the project's stable alias could not be written by the call's
    // last write of it, which leaves every lease placed and is no failure of the run.
    if let Some(why) = &placed.stable_alias {
        log.line_with("place alias", "failed", None, Some(why));
    }
}

/// One line per lease in `unplaced`, in its order: `place failed lease=<id> reason=<message>`,
/// `place refused lease=<id>` or `place left lease=<id>` (operator.md, provision, "Its log").
fn log_unplaced(log: &Log, unplaced: &[Unplaced]) {
    for lease in unplaced {
        let id = format!("lease={}", log_field(lease.lease_id()));
        match lease {
            Unplaced::Failed(f) => log.line_with("place", "failed", Some(&id), Some(&f.message)),
            Unplaced::Refused { .. } => log.line_with("place", "refused", Some(&id), None),
            Unplaced::Left { .. } => log.line_with("place", "left", Some(&id), None),
        }
    }
}

/// Step 4's refusal when its creating deploy found no zone for the host (D183 Z2; operator.md,
/// provision, step 4): the EC2 driver's `refuse_unoffered_keyed` for the host `key`, `offered`
/// being every type some zone of the region with a subnet offers, which answers `unsatisfiable`
/// each `pending` lease of the key whose own type, its class's or its memory's included, is not among
/// them. It takes the
/// lease state lock again, since step 4.4 released it before any call to AWS. Each lease it answered is logged
/// `place refused lease=<id>`, and each it could not `place failed lease=<id> reason=<message>`, as
/// step 9 logs them; a failure of the whole call is logged `place failed reason=<message>`. It
/// changes nothing else, and the run's `deploy failed` line follows it.
fn refuse_unoffered_for(ctx: &Context, env: Env<'_>, key: &HostKey, log: &Log, offered: &[String]) {
    refuse_with(ctx, env, log, |d| {
        agentspace_driver_ec2::refuse_unoffered_keyed(d, key, offered)
    });
}

/// [`refuse_unoffered_for`] when the run decided a GPU type (D206 G6): the EC2 driver's
/// `refuse_gpu_unoffered_keyed`, which answers `unsatisfiable` every `pending` lease of the key that
/// asks for the model of `instance_type`, and no other. `host_zone` is the zone the host is in, or
/// `None` when no zone of the region could take a new one. Its lines are the same.
fn refuse_gpu_for(
    ctx: &Context,
    env: Env<'_>,
    key: &HostKey,
    log: &Log,
    instance_type: &str,
    host_zone: Option<&str>,
) {
    refuse_with(ctx, env, log, |d| {
        agentspace_driver_ec2::refuse_gpu_unoffered_keyed(d, key, instance_type, host_zone)
    });
}

/// Makes one of the driver's refusals and writes its lines, for [`refuse_unoffered_for`] and the others
/// beside it. The leases it answered or could not, or `None` when the call as a whole failed.
fn refuse_with(
    ctx: &Context,
    env: Env<'_>,
    log: &Log,
    refuse: impl FnOnce(
        &agentspace_driver_api::Context,
    ) -> Result<Vec<Unplaced>, agentspace_driver_api::Failure>,
) -> Option<Vec<Unplaced>> {
    let refused = driver_context(ctx, env).and_then(|d| {
        refuse(&d).map_err(|f| Failure {
            message: format!("agentspace: {}", f.message),
            caller: agentspace_operator_api::CallerFailure::Same,
        })
    });
    match refused {
        Ok(unplaced) => {
            log_unplaced(log, &unplaced);
            Some(unplaced)
        }
        Err(f) => {
            log.failed("place", &f);
            None
        }
    }
}

/// The refusal of the leases that wait for a GPU on a host another lease holds (D206 N3): the EC2
/// driver's `refuse_gpu_held_keyed`, which answers each `no_capacity` and leaves every plain lease as it
/// is, logged as [`refuse_unoffered_for`] logs its own.
fn refuse_gpu_held_for(ctx: &Context, env: Env<'_>, key: &HostKey, log: &Log) {
    refuse_with(ctx, env, log, |d| {
        agentspace_driver_ec2::refuse_gpu_held_keyed(d, key)
    });
}

/// The placing of the plain leases that wait on a host another lease holds, whose GPU setup failed (D206
/// N3): the EC2 driver's `place_plain_keyed`, logged as step 9 logs its own, and with the disks they ask for
/// made as there ([`place_with_disks`]). **`place_pending` MUST NOT
/// be called here**: it judges by type, and so would place a GPU lease on a GPU that does not work. What
/// comes of it changes nothing of the run, which its GPU's setup has failed.
fn place_plain_for(ctx: &Context, env: Env<'_>, on: &lease_disks::On<'_>, log: &Log) {
    place_with_disks(ctx, env, on, log, agentspace_driver_ec2::place_plain_keyed);
}

/// Names the host in the EC2 console when the placing step made a lease `ready` (D210 Y4). A failure is
/// one warning and [`name_logged`]'s line, and changes nothing of the run.
fn name_placed(
    ctx: &Context,
    env: Env<'_>,
    key: &HostKey,
    say: &dyn Say,
    aws: &dyn Aws,
    log: &Log,
    placed: &Result<PendingPlaced, Failure>,
) {
    if placed.as_ref().is_ok_and(|p| p.placed > 0) {
        name_logged(ctx, env, key, say, aws, log);
    }
}

/// [`crate::console::name_host`] in a run, whose failure is also `name failed reason=<why>` in its log.
fn name_logged(
    ctx: &Context,
    env: Env<'_>,
    key: &HostKey,
    say: &dyn Say,
    aws: &dyn Aws,
    log: &Log,
) {
    if let Err(why) = crate::console::name_host(ctx, env, key, say, aws) {
        log.line("name", "failed", Some(why.text()));
    }
}

/// Where a run's step fails: its host, the home its registry is in, whether the record was `ready`
/// as the run began, its log, the AWS CLI a failed deploy's reason is read with, and what it says.
struct Failing<'a> {
    key: &'a HostKey,
    home: &'a Path,
    was_ready: bool,
    log: &'a Log,
    aws: &'a dyn Aws,
    say: &'a dyn Say,
}

/// Step 4's end (operator.md, provision, step 4), for `deployed`, what its deploy at the type `found`, or
/// at none, came to: the instance's ID, or the failure, logged and recorded by [`deploy_failed`], with the
/// run's cause. `again` makes a creation once more, as its [`Attempt`] then says.
///
/// **A failed `cloudformation deploy` call first reads AWS's reason from the stack's events**
/// ([`deploy_events::read`](crate::deploy_events::read); D193 X6), and when there is one writes `deploy
/// aws reason=<the reason>`. It MUST NOT read them when the role that makes stacks could not be taken: that
/// call was never made, so an operation they tell of is somebody else's. **One that says AWS refused the stack, or a call whose own text does, ends the
/// run `stack-refused`** ([`refused_stack`]; D215 R1), whatever else either says. **One that says AWS has no
/// host of the type free is acted on** (D206 W7), with one `deploy full` line ([`tell_full`]):
/// - **A creation is made again in the next zone**, in the order
///   [`creation_placement`](crate::zone::creation_placement) gave them, once
///   [`capacity::remove_own_stack`] has removed the stack this try left, logged `deploy removed
///   stack=<stack>`, and a new existence check has found none. With every zone full the run ends
///   `no-capacity`, and no stack is left.
/// - **A stack that MUST NOT be removed is left**, logged `deploy kept stack=<stack> reason=<why>`, and
///   one whose removal was asked for and not seen to end is logged `deploy unremoved` in the same form
///   ([`remove_stack`]). No other zone is then tried, and the run ends as for any other failed deploy, or
///   `stack-refused` when the removal is what AWS refused.
/// - An update ends the run `no-capacity`, unless its rollback failed too, which a person MUST put
///   right.
fn end_deploy(
    ctx: &Context,
    env: Env<'_>,
    at: &Failing<'_>,
    found: Option<&str>,
    mut deployed: Result<String, Creation>,
    again: &dyn Fn(Attempt) -> Result<String, Creation>,
) -> Result<String, (Failure, SetupCause)> {
    // A step 4 that failed before it found a type logs no `type` field (pin P24).
    let type_field = found.map(|t| format!("type={}", log_field(t)));
    let end = |failed: Creation, cause: SetupCause| {
        Err((
            deploy_failed(ctx, env, at, type_field.as_deref(), failed),
            cause,
        ))
    };
    let Failing { log, aws, say, .. } = *at;
    let mut full = Vec::new();
    loop {
        let failed = match deployed {
            Ok(instance_id) => {
                log.line_with("deploy", "done", type_field.as_deref(), None);
                return Ok(instance_id);
            }
            Err(Creation::Deploy(failed)) => failed,
            // A call before the deploy that failed, an expired sign-in, or no zone for the host.
            Err(other) => return end(other, SetupCause::Deploy),
        };
        let FailedDeploy {
            failure,
            text,
            started,
            mut attempt,
        } = *failed;
        let failed = Creation::Failed(failure);
        let (region, stack) = (attempt.region.clone(), attempt.stack.clone());
        // With the role not taken the call was never made, so no event can be this try's.
        let operation = if text.starts_with(ROLE_NOT_TAKEN) {
            None
        } else {
            crate::deploy_events::read(aws, &region, &stack, started)
        };
        let reason = operation.as_ref().map(|o| o.reason.as_str());
        let refusal = [Some(text.as_str()), reason]
            .into_iter()
            .flatten()
            .find(|said| stack_refusal::is_stack_refusal(said));
        if let Some(why) = refusal {
            refused_stack(at, &attempt, operation.as_ref(), why);
            let refused = stack_refusal::refused(&stack, why);
            return end(Creation::Failed(refused), SetupCause::StackRefused);
        }
        let Some(operation) = operation else {
            return end(failed, SetupCause::Deploy);
        };
        log.line("deploy", "aws", Some(&operation.reason));
        if !capacity::is_no_capacity(&operation.reason) || operation.rollback_failed {
            return end(failed, SetupCause::Deploy);
        }
        let Some(creation) = &attempt.creation else {
            let cause = full_host(at, "deploy", attempt.instance_type.as_deref());
            return end(failed, cause.unwrap_or(SetupCause::Deploy));
        };
        // A creation always has its type.
        let instance_type = attempt.instance_type.clone().unwrap_or_default();
        tell_full(at, "deploy", &instance_type, creation.zone.as_deref());
        full.extend(creation.zone.clone());
        match remove_stack(at, &attempt, &operation) {
            Ok(()) => {}
            Err(NotRemoved::Unremoved(why)) if stack_refusal::is_stack_refusal(&why) => {
                tell_refused(at, &stack);
                let refused = stack_refusal::refused(&stack, &why);
                return end(Creation::Failed(refused), SetupCause::StackRefused);
            }
            Err(_) => return end(failed, SetupCause::Deploy),
        }
        if !attempt.go_on() {
            let message = format!(
                "agentspace: AWS has no {instance_type} host free in {}; no stack was left.",
                capacity::in_zones(&full)
            );
            let cause = SetupCause::NoCapacity {
                instance_type,
                zones: full,
            };
            return end(Creation::Failed(step_failed(&message)), cause);
        }
        // Somebody else can have made a stack of that name since.
        match deploy::stack_status(aws, &region, &stack) {
            Ok(None) => {}
            Ok(Some(_)) => {
                tell_kept(
                    at,
                    &stack,
                    "A stack of that name was made since the last try.",
                );
                return end(failed, SetupCause::Deploy);
            }
            Err(f) => return end(Creation::Failed(f), SetupCause::Deploy),
        }
        if let Some(zone) = attempt.creation.as_ref().and_then(|c| c.zone.as_deref()) {
            say.progress(&format!("Trying {zone} next..."), None);
        }
        deployed = again(attempt);
    }
}

/// The lines of a deploy AWS refused, or whose role could not be taken (D215 R1, R3; operator.md, provision,
/// "A refused stack"): `deploy aws reason=<why>`, `why` being the text that is the refusal, `deploy refused
/// stack=<stack>`, and for a creation whose events were read what became of the stack it left
/// ([`remove_stack`]). An update's stack is left, whatever its events say.
fn refused_stack(
    at: &Failing<'_>,
    attempt: &Attempt,
    operation: Option<&FailedOperation>,
    why: &str,
) {
    let stack = attempt.stack.as_str();
    let why = stack_refusal::without_ids(why, stack);
    at.log.line("deploy", "aws", Some(&why));
    tell_refused(at, stack);
    if attempt.creation.is_some()
        && let Some(operation) = operation
    {
        // Whatever becomes of it, no other zone is tried and the run ends on the refusal.
        let _ = remove_stack(at, attempt, operation);
    }
}

/// [`capacity::remove_own_stack`] for the stack `attempt`, a creation that failed, left, with its one line:
/// `deploy removed stack=<stack>`, or `deploy kept` or `deploy unremoved` with `reason=<why>`, which are said
/// too.
fn remove_stack(
    at: &Failing<'_>,
    attempt: &Attempt,
    operation: &FailedOperation,
) -> Result<(), NotRemoved> {
    let stack = attempt.stack.as_str();
    let removed = capacity::remove_own_stack(at.aws, at.say, attempt, operation);
    let field = stack_field(stack);
    match &removed {
        Ok(()) => at.log.line_with("deploy", "removed", Some(&field), None),
        Err(NotRemoved::Kept(why)) => tell_kept(at, stack, why),
        Err(NotRemoved::Unremoved(why)) => {
            at.log
                .line_with("deploy", "unremoved", Some(&field), Some(why));
            let said = format!("Stack '{stack}' was not seen removed: {why}");
            at.say.progress(&said, None);
        }
    }
    removed
}

/// Logs `deploy refused stack=<stack>`. The run's failure says what to do, so nothing is printed here.
fn tell_refused(at: &Failing<'_>, stack: &str) {
    at.log
        .line_with("deploy", "refused", Some(&stack_field(stack)), None);
}

/// Logs `deploy kept stack=<stack> reason=<why>`, and says it, for a stack that MUST NOT be removed.
fn tell_kept(at: &Failing<'_>, stack: &str, why: &str) {
    at.log
        .line_with("deploy", "kept", Some(&stack_field(stack)), Some(why));
    at.say
        .progress(&format!("Left stack '{stack}' as it is: {why}"), None);
}

/// The `stack` field of a log line, which holds the stack's name and never its ID.
fn stack_field(stack: &str) -> String {
    format!("stack={}", log_field(stack))
}

/// Logs `<step> full type=<type>[ zone=<zone>]`, and says it, for a deploy or a start AWS had no host of
/// `instance_type` free for (D206 W7).
fn tell_full(at: &Failing<'_>, step: &str, instance_type: &str, zone: Option<&str>) {
    let mut fields = format!("type={}", log_field(instance_type));
    if let Some(zone) = zone {
        fields.push_str(&format!(" zone={}", log_field(zone)));
    }
    at.log.line_with(step, "full", Some(&fields), None);
    let zones: Vec<String> = zone.map(str::to_string).into_iter().collect();
    at.say.progress(
        &format!(
            "AWS has no {instance_type} host free in {}.",
            capacity::in_zones(&zones)
        ),
        None,
    );
}

/// The cause of `step`'s failure on a host that exists, whose update or start AWS had no host free for
/// (D206 W7), with [`tell_full`]'s line. Its type is `passed`, the one an update passed, or else the
/// instance's own, as one read of it says, or else the record's; its zone is the instance's. **The read
/// is best effort**: one that fails leaves the zone out and MUST NOT change the failure. `None`, and no
/// line, when no type is known, so the step stays the cause.
fn full_host(at: &Failing<'_>, step: &str, passed: Option<&str>) -> Option<SetupCause> {
    let hosts = read_hosts(at.home).ok()?;
    let record = agentspace_hosts::host_for_keyed(&hosts, at.key)?;
    let read = crate::zone::host_place(at.aws, record.region(), &record.stack);
    let (zone, own_type) = read.ok().flatten().unzip();
    // Only what the note can hold.
    let zone = zone.filter(|z| agentspace_hosts::is_zone_name(z));
    let own_type = own_type.flatten().filter(|t| deploy::is_instance_type(t));
    let instance_type = passed
        .map(str::to_string)
        .or(own_type)
        .or_else(|| record.instance_type.clone())?;
    tell_full(at, step, &instance_type, zone.as_deref());
    Some(SetupCause::NoCapacity {
        instance_type,
        zones: zone.into_iter().collect(),
    })
}

/// [`full_host`] for a start and its wait that failed with `failure`, or `None` when that is not for
/// want of a free host.
fn full_start(at: &Failing<'_>, failure: &Failure) -> Option<SetupCause> {
    capacity::is_no_capacity(&failure.message)
        .then(|| full_host(at, "start", None))
        .flatten()
}

/// Step 4's end for a deploy that failed (operator.md, provision, step 4): **a creation with no
/// zone for the host (D183 Z2) first answers `unsatisfiable` each `pending` lease whose type no
/// zone offers** ([`refuse_unoffered_for`], one `place` line each), and no stack was made. **From
/// v1.15 one at a GPU type, and an update whose host's zone does not offer its GPU type, answer every
/// `pending` lease of that model and no other** ([`refuse_gpu_for`]; D206 G6). Then, for every
/// failure, `deploy failed[ type=<type>] reason=<message>` and the record's failure, as
/// before v1.11. Returns the failure the run ends with: a no zone's is
/// [`NoZone::failure`](crate::zone::NoZone::failure)'s, and a host zone's
/// [`HostZone::failure`](crate::zone::HostZone::failure)'s.
fn deploy_failed(
    ctx: &Context,
    env: Env<'_>,
    at: &Failing<'_>,
    type_field: Option<&str>,
    failed: Creation,
) -> Failure {
    match &failed {
        Creation::NoZone(no_zone) => {
            let asked = no_zone.instance_type.as_str();
            if agentspace_driver_ec2::gpu_of_type(&at.key.platform, asked).is_some() {
                refuse_gpu_for(ctx, env, at.key, at.log, asked, None);
            } else {
                refuse_unoffered_for(ctx, env, at.key, at.log, &no_zone.offered);
            }
        }
        Creation::HostZone(at_zone) => refuse_gpu_for(
            ctx,
            env,
            at.key,
            at.log,
            &at_zone.instance_type,
            Some(&at_zone.zone),
        ),
        Creation::Failed(_) | Creation::Deploy(_) => {}
    }
    let f = failed.into_failure();
    at.log
        .line_with("deploy", "failed", type_field, Some(&f.message));
    record_failure_for(at.home, at.key, at.was_ready, at.log);
    f
}

/// [`place_and_record_for`] for `project`'s `linux/arm64` host.
#[cfg(test)]
fn place_and_record(
    ctx: &Context,
    env: Env<'_>,
    home: &Path,
    project: &str,
    say: &dyn Say,
    aws: &dyn Aws,
    log: &Log,
) {
    let key = HostKey::linux_arm64(project);
    lease_disks::tests::with_no_host(&key, say, aws, |on| {
        place_and_record_for(ctx, env, home, on, log, None);
    });
}

/// Step 9 and its end, called by the run with `provision.lock` held: places the pending leases of
/// `on`'s host, its project's on its platform, with the disks they ask for ([`place_with_disks`]); a
/// failure of the call as a whole
/// leaves the host ready and the leases pending, warns, and the run still exits 0. Then, when the
/// run succeeded, it records the success (D77; pins P22, P23 and P24), and otherwise writes
/// nothing. `full` is the fingerprint of a full run whose set-up logged `setup done`, or whose resync
/// `resync done`, which the success records with it (D162 Q2), and `None` for a quick start or any other run. **With `full`, a run
/// that did everything but a lease's disk records it without a success** (D217 K6), so that the next try is
/// a quick start. The cause of the run's note ([`Placement::cause`]).
fn place_and_record_for(
    ctx: &Context,
    env: Env<'_>,
    home: &Path,
    on: &lease_disks::On<'_>,
    log: &Log,
    full: Option<&Fingerprint>,
) -> Option<SetupCause> {
    let key = on.key;
    let placement = place_with_disks(
        ctx,
        env,
        on,
        log,
        agentspace_driver_ec2::place_pending_with_disks_keyed,
    );
    if let Err(f) = &placement.placed {
        on.say.warning(&format!(
            "agentspace: The pending leases of '{}' could not be placed: {}; the next run places them.",
            shown_host(key),
            log_reason(&f.message).trim_end_matches('.')
        ));
    }
    if placement.succeeded() {
        record_success_for(home, key, log, full);
    } else if let Some(print) = full.filter(|_| placement.is_done_but_for_disks()) {
        record_full_run_alone(home, key, log, print);
    }
    placement.cause()
}

/// Step 9 of a full run and its end (D162 Q2): [`place_and_record_for`], whose success records
/// `full_run_at` and the fingerprint computed at the run's start, `now_print`, with
/// `last_success_at` in one write, only when there is one and the run's set-up logged `setup done`, or its
/// resync `resync done` (`resynced`). Otherwise a success records `last_success_at` alone. The cause of the run's note,
/// as [`place_and_record_for`] answers it.
fn finish_full_run(
    ctx: &Context,
    env: Env<'_>,
    home: &Path,
    on: &lease_disks::On<'_>,
    log: &Log,
    now_print: &Result<Fingerprint, NoFingerprint>,
    resynced: bool,
) -> Option<SetupCause> {
    let full = now_print.as_ref().ok().filter(|_| resynced);
    place_and_record_for(ctx, env, home, on, log, full)
}

/// Whether step 9 failed, by its result, for the run's note (D197 W1): the call as a whole, or the
/// placing of one lease. **A lease answered `unsatisfiable` or left for the next run is not a
/// failure**, though the latter keeps the run from having [`succeeded`].
fn placement_failed(placed: &Result<PendingPlaced, Failure>) -> bool {
    placed.as_ref().map_or(true, |p| {
        p.unplaced.iter().any(|u| matches!(u, Unplaced::Failed(_)))
    })
}

/// Whether the run succeeded, by step 9's result (D77's change note, pin P22): the call returned
/// without error and no lease was failed or left. A lease the call placed or answered
/// `unsatisfiable` (`place refused`) is not a failure, and one that waits for a disk is not named here: its
/// disk's failure is [`Placement`]'s.
fn succeeded(placed: &Result<PendingPlaced, Failure>) -> bool {
    placed.as_ref().is_ok_and(|p| {
        p.unplaced
            .iter()
            .all(|u| matches!(u, Unplaced::Refused { .. }))
    })
}

/// [`record_success_for`] for `project`'s `linux/arm64` host.
#[cfg(test)]
fn record_success(home: &Path, project: &str, log: &Log) {
    record_success_for(home, &HostKey::linux_arm64(project), log, None);
}

/// Step 9's end for a run that succeeded (D77; pins P23 and P24): `last_success_at` set to the
/// time the run ended, in UTC in state.md's timestamp form, under `hosts.lock` alone, and nothing
/// else. With `full`, a full run's fingerprint (D162 Q2), the same write sets `full_run_at` to that
/// same string and `fingerprint` to `full`; without it both are kept as read. A write that fails
/// is logged as `success failed` with the registry's message, and changes nothing else: no
/// warning, no change to the run's exit.
fn record_success_for(home: &Path, key: &HostKey, log: &Log, full: Option<&Fingerprint>) {
    let ended = agentspace_state::format_time(agentspace_state::now());
    let written = match full {
        Some(print) => crate::registry::set_full_run_keyed(home, key, &ended, print),
        None => crate::registry::set_last_success_at_keyed(home, key, &ended),
    };
    if let Err(f) = written {
        log.failed("success", &f);
    }
}

/// The end of a full run that did everything but a lease's disk (D217 K6): `full_run_at` and `fingerprint`
/// set to now and `print`, and `last_success_at` left as it is, which since the run's start is none. A write
/// that fails is logged as [`record_success_for`] logs one.
fn record_full_run_alone(home: &Path, key: &HostKey, log: &Log, print: &Fingerprint) {
    let ended = agentspace_state::format_time(agentspace_state::now());
    if let Err(f) = crate::registry::set_full_run_alone_keyed(home, key, &ended, print) {
        log.failed("success", &f);
    }
}

/// Step 6's line for a `sync` that succeeded: `sync done`, or, when its patch wait ended on
/// `failed`, `sync done; the patch run failed, see the host's journal`, exactly, with no other
/// field but every `done` line's `seconds` (operator.md, provision, Its log; pin P27).
fn log_sync_done(log: &Log, outcome: PatchOutcome) {
    match outcome {
        PatchOutcome::Patched => log.line("sync", "done", None),
        PatchOutcome::Failed => log.line(
            "sync",
            "done; the patch run failed, see the host's journal",
            None,
        ),
    }
}

/// The run, steps 1 to 10, for `project`'s `linux/arm64` host: [`run_keyed`] of its key.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run(
    ctx: &Context,
    ca_env: &CaEnv,
    project: &str,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
    seams: &Seams,
    env: Env<'_>,
) -> Result<(), Failure> {
    run_keyed(
        ctx,
        ca_env,
        &HostKey::linux_arm64(project),
        say,
        aws,
        remote,
        seams,
        env,
    )
}

/// The run, steps 1 to 10, for the host `key` (operator.md, provision; D91): every step acts on
/// that host alone, its record, its folder's log and lock, its stack, its leases on its platform,
/// and the steps its platform's seam supplies.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_keyed(
    ctx: &Context,
    ca_env: &CaEnv,
    key: &HostKey,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
    seams: &Seams,
    env: Env<'_>,
) -> Result<(), Failure> {
    let home = full_home(ctx);
    let project = key.project.as_str();
    // The operator gives a normalized project; anything else makes no path (state.md).
    if !agentspace_hosts::is_normalized_project(project) {
        return Err(step_failed(&format!(
            "agentspace: -Host MUST be a project name of 1 to 32 letters, digits and '-' that starts and ends with a letter or digit, not '{}'.",
            log_reason(project)
        )));
    }
    // A platform agentspace has no seam for makes no host, and is refused before anything.
    let platform = crate::seam_for(&key.platform)?;

    // Step 1: the record, and the project list only for a host with no record, which the list
    // MUST approve on the host's platform (D54, D91). Each failure here leaves its note only where
    // the host's folder is there already (D197 W1).
    let early = |cause: SetupCause| leave_early_note(&home, key, cause);
    let hosts = read_hosts(&home).inspect_err(|_| early(SetupCause::Unreadable))?;
    if agentspace_hosts::host_for_keyed(&hosts, key).is_none() {
        let list_path = agentspace_hosts::projects_path(&home);
        let projects = agentspace_hosts::read_projects(&home).map_err(|e| {
            early(SetupCause::Unreadable);
            step_failed(&format!(
                "agentspace: The project list {} cannot be read: {}.",
                list_path.display(),
                error_text(&e)
                    .trim_start_matches("The file is not valid: ")
                    .trim_start_matches("The file could not be read: ")
            ))
        })?;
        if !agentspace_hosts::is_listed(&projects, project) {
            early(SetupCause::NotListed);
            return Err(step_failed(&format!(
                "agentspace: Project '{project}' has no host and is not in {}, so no host is made for it.",
                list_path.display()
            )));
        }
        if !agentspace_hosts::is_approved(&projects, project, &key.platform) {
            early(SetupCause::NotApproved);
            return Err(step_failed(&format!(
                "agentspace: Project '{project}' has no host on {}, and {} does not approve that platform for it, so no host is made for it.",
                key.platform,
                list_path.display()
            )));
        }
    }

    // Step 2: the log, then the lock, both in the host's own folder.
    let log = open_log(&agentspace_hosts::host_log_path_keyed(&home, key))
        .inspect_err(|_| early(SetupCause::Log))?;
    let _run_lock = take_run_lock_for(&home, key, &log)?;

    // Step 3.
    let started = agentspace_state::now();
    let now = agentspace_state::format_time(started);
    let was_ready = record_start_for(&home, key, &now).inspect_err(|f| {
        log.failed("run", f);
        leave_note(&home, key, SetupCause::Record, &log);
    })?;
    log.line("run", "begun", None);
    drop_note_as_new(&home, key, started, &log);
    say.progress(
        &format!("Provisioning the host of '{}'...", shown_host(key)),
        None,
    );

    let at = Failing {
        key,
        home: &home,
        was_ready,
        log: &log,
        aws,
        say,
    };
    // Each step's name in the log is its cause's word, but for the set-up's.
    let fail = |step: SetupCause, f: Failure| fail_step(&at, step.word(), step, f);

    // The fingerprint, computed once, after step 2's lock and before step 4 (D162 Q3), and the
    // quick start's choice (D162 Q4, Q5). A quick start that succeeds ends the run here, and so does
    // one AWS has no host free for (D206 W7); any other that fails is logged and the run goes on in
    // full from step 4, under the same lock (D162 Q6). A resize goes on to step 4 too, with the record
    // its choice was made from.
    let now_print = crate::fingerprint::compute(ctx, ca_env, platform, seams);
    // What a lease's disks are reached with, in a quick start and in a full run.
    let tools = lease_disks::Tools {
        remote,
        clock: seams.clock,
        seam: platform,
        sign: &|| lease_disks::prepare(ctx, ca_env, key, platform, seams),
    };
    let mut resizing = match quick_start(
        ctx, env, &home, key, was_ready, &now_print, say, aws, seams, &tools, &log,
    )? {
        Quick::Ended => return Ok(()),
        Quick::InFull => None,
        Quick::Resize(chosen) => Some(chosen),
    };

    // Step 4, twice only when a resize's quick start failed: that run goes on in full from here (D162
    // Q6), with no resize left to try (D244 B4).
    let instance_id = loop {
        // Its type found in steps 4.1 to 4.4, then deploy's existence check and steps 1 to 5 (never its
        // `sync`) with `-InstanceType` when a type was found, and none otherwise (D68, D71; pin P26).
        let found = find_type_for(ctx, env, &home, key).map_err(|f| fail(SetupCause::Deploy, f))?;
        let unshared = |line: &str| log.line("deploy", "unshared", Some(line));
        let deployed = deploy::host_stack_creating(
            ctx, ca_env, key, platform, found, say, &unshared, aws, seams,
        );
        let again = |attempt: Attempt| deploy::make(ctx, key, attempt, say, aws, seams);
        let instance_id =
            end_deploy(ctx, env, &at, found, deployed, &again).map_err(|(f, cause)| {
                leave_note(&home, key, cause, &log);
                f
            })?;
        name_logged(ctx, env, key, say, aws, &log);

        let Some(chosen) = resizing.take() else {
            break instance_id;
        };
        // A resize that did not leave the host as it was but for its size goes on in full from step 5.
        let record = match resized(&home, key, &chosen, found) {
            Ok(record) => record,
            Err(f) => {
                log.failed("quick", &f);
                break instance_id;
            }
        };
        if start_quickly(ctx, env, &home, key, &record, say, aws, seams, &tools, &log)? {
            return Ok(());
        }
    };

    // Step 5: start and wait, with no push, on the host's platform. A host's deadline hint names
    // its own operator alias, which the step is given (operator.md, From the command line, "What a
    // command takes from its host"; D144 C1).
    let alias = key.operator_alias();
    // In the host's region, its record's as the deploy left it (D183 R2).
    let region = host_region(&home, key).map_err(|f| fail(SetupCause::Start, f))?;
    agentspace_run::forget_ready_instance();
    agentspace_box::start_and_wait_for_on(
        aws,
        &region,
        say,
        seams.clock,
        &instance_id,
        &alias,
        platform,
        &crate::LoggedStart::operator(ctx, key),
    )
    .map_err(|f| fail(SetupCause::Start, f))?;
    // The programs from here on do not wait for the instance again (D172 K13).
    agentspace_run::note_ready_instance(&instance_id);
    log.line("start", "done", None);
    let gpu_ahead = start_gpu_ahead(ctx, env, &at, &tools, &instance_id);

    // Steps 6 and 7: the host's set-up, over two connections where the platform has that row (D244 B3).
    let setup = platform
        .host_setup()
        .map_err(|f| fail(SetupCause::Sync, f))?;
    match &setup {
        Some(setup) => {
            let sign = tools.sign;
            set_host_up(
                ctx,
                &at,
                seams,
                platform,
                setup,
                &instance_id,
                &region,
                sign,
            )?;
        }
        None => {
            // Step 6: sync, its patch wait and its forced push included. A wait that ended on `failed`
            // is recorded in the step's line, since a detached run's warning reaches no one (pin P27).
            let outcome = crate::syncing::sync_key(ctx, ca_env, key, say, aws, remote, seams)
                .map_err(|f| fail(SetupCause::Sync, f))?;
            log_sync_done(&log, outcome);

            // Step 7: bootstrap.
            crate::bootstrap_keyed_using(ctx, ca_env, key, say, aws, remote, seams)
                .map_err(|f| fail(SetupCause::Bootstrap, f))?;
            log.line("bootstrap", "done", None);
        }
    }

    // Step 7's GPU setup (D206 N3) and its Tailscale (D208 S11), on a host whose type has a GPU: after the
    // bootstrap and before the resync, so that nothing is recorded and no lease placed unless every part of
    // the setup works. Tailscale's own failure is a warning; what fails the run is a desktop that no longer
    // works after it.
    let reach = GpuReach {
        aws,
        say,
        seams,
        platform,
        disks: &tools,
    };
    crate::tailscale::with_real_tools(ctx, env, &home, |tailscale| {
        let host = GpuHost {
            home: &home,
            key,
            id: &instance_id,
            reach: &reach,
            log: &log,
        };
        set_desktop_up(ctx, env, &host, gpu_ahead.as_ref(), tailscale)
    })
    .map_err(|f| fail(SetupCause::Gpu, f))?;

    // Step 7's resync, on a platform with no set-up row. A set-up that is done needs none.
    let resynced =
        setup.is_some() || resync(ctx, ca_env, &home, key, say, aws, remote, seams, &log);

    // Steps 8 and 9.
    let cause = record_and_finish(
        ctx,
        env,
        &at,
        &tools,
        &instance_id,
        &region,
        &now_print,
        resynced,
    )?;

    // Step 10: the sign-in line, only for a host that was not ready. From v0.08 a host runs only
    // while its project holds a live lease (D56), so the sign-ins are made under one (pin P20). A
    // Windows host's names its own procedure (pin P14 of v0.12-T02).
    if !was_ready {
        say.progress(sign_in_line(&key.platform), None);
    }
    settle_note(&home, key, cause, &log);
    log.line("run", "done", None);
    Ok(())
}

/// Steps 8 and 9 of a full run on the host whose instance is `id`: its record made `ready`, then
/// [`finish_full_run`], whose cause for the run's note is the answer.
#[allow(clippy::too_many_arguments)]
fn record_and_finish(
    ctx: &Context,
    env: Env<'_>,
    at: &Failing<'_>,
    tools: &lease_disks::Tools<'_>,
    id: &str,
    region: &str,
    now_print: &Result<Fingerprint, NoFingerprint>,
    resynced: bool,
) -> Result<Option<SetupCause>, Failure> {
    record_the_end(at.home, at.key, id, at.log, at.say)?;
    let on = lease_disks::On {
        tools,
        aws: at.aws,
        say: at.say,
        key: at.key,
        id,
        region,
    };
    Ok(finish_full_run(
        ctx, env, at.home, &on, at.log, now_print, resynced,
    ))
}

/// The end of a run whose step `word` failed with `f`: the log's line, the record's failure, and the note of
/// `step`'s cause.
fn fail_step(at: &Failing<'_>, word: &str, step: SetupCause, f: Failure) -> Failure {
    let full = (step == SetupCause::Start)
        .then(|| full_start(at, &f))
        .flatten();
    at.log.failed(word, &f);
    record_failure_for(at.home, at.key, at.was_ready, at.log);
    let cause = full.unwrap_or_else(|| cause_of(step, &f));
    leave_note(at.home, at.key, cause, at.log);
    f
}

/// Steps 6 and 7 on a platform with the set-up row ([`crate::setup::set_up`]), each of its lines a `setup`
/// line of the run's log, and its failure logged, recorded and noted. `sign` is what makes the host's access
/// good, and `id` its instance, which is noted ready.
#[allow(clippy::too_many_arguments)]
fn set_host_up(
    ctx: &Context,
    at: &Failing<'_>,
    seams: &Seams,
    platform: &dyn agentspace_operator_api::HostPlatform,
    setup: &agentspace_operator_api::HostSetup,
    id: &str,
    region: &str,
    sign: &dyn Fn() -> Result<(), Failure>,
) -> Result<(), Failure> {
    let on = crate::setup::On {
        ctx,
        aws: at.aws,
        say: at.say,
        seams,
        platform,
        key: at.key,
        id,
        region,
        sign,
        note: &|outcome, field, reason| at.log.line_with("setup", outcome, field, reason),
    };
    crate::setup::set_up(&on, setup)
        .map_err(|stopped| fail_step(at, "setup", stopped.cause, stopped.failure))
}

/// Steps 6 and 7 on a platform with the set-up row, then [`record_and_finish`] and the note, as [`run_keyed`] puts them
/// together, on the host `key` whose instance `id` was found ready. **It is for tests/two_connections.rs alone**, which
/// starts programs and so is a binary of its own (D162 R2), and which cannot run the whole of [`run_keyed`]
/// off Windows, where no host's access can be made: `sign` stands in for that.
#[doc(hidden)]
#[allow(clippy::too_many_arguments)]
pub fn set_up_and_finish(
    ctx: &Context,
    key: &HostKey,
    platform: &dyn agentspace_operator_api::HostPlatform,
    id: &str,
    print: &Fingerprint,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
    seams: &Seams,
    sign: &dyn Fn() -> Result<(), Failure>,
) -> Result<(), Failure> {
    let home = full_home(ctx);
    let log = open_log(&agentspace_hosts::host_log_path_keyed(&home, key))?;
    let region = host_region(&home, key)?;
    let at = Failing {
        key,
        home: &home,
        was_ready: false,
        log: &log,
        aws,
        say,
    };
    agentspace_run::note_ready_instance(id);
    let setup = platform.host_setup()?;
    let setup = setup.ok_or_else(|| step_failed("agentspace: The platform has no set-up row."))?;
    set_host_up(ctx, &at, seams, platform, &setup, id, &region, sign)?;
    let tools = lease_disks::Tools {
        remote,
        clock: seams.clock,
        seam: platform,
        sign,
    };
    let print = Ok(print.clone());
    let cause = record_and_finish(ctx, &|_| None, &at, &tools, id, &region, &print, true)?;
    settle_note(&home, key, cause, &log);
    Ok(())
}

/// Step 7's resync (D132; Q1's ruling): a second `sync`, after the bootstrap and before the record, run as
/// `sync -Quiet` runs. Its failure is logged as `resync failed` and changes nothing else: the host is usable,
/// step 8 still records it `ready`, and the run's exit code is what it would have been. Its install's
/// warnings are read back from the host and logged before its last line (D138 S1, "Ruled a third time for
/// #0350"). Whether it logged `resync done`.
#[allow(clippy::too_many_arguments)]
fn resync(
    ctx: &Context,
    ca_env: &CaEnv,
    home: &Path,
    key: &HostKey,
    say: &dyn Say,
    aws: &dyn Aws,
    remote: &dyn Remote,
    seams: &Seams,
    log: &Log,
) -> bool {
    let quieted = Quieted { say, log };
    let copy = install_warnings_copy(home, key);
    let line = |line: &[u8]| log_install_warning(log, line);
    let unread = || log_unread_warnings(log);
    let watch = crate::syncing::InstallWatch {
        copy: &copy,
        line: &line,
        unread: &unread,
    };
    let outcome = crate::syncing::sync_key_watching(
        ctx,
        ca_env,
        key,
        &quieted,
        aws,
        remote,
        seams,
        Some(&watch),
    );
    log_resync_end(log, outcome)
}

/// The host's region, its record's as it stands now (D183 R1, R2): read after the deploy, which
/// made or updated the stack there. A host with no record fails with the "has no host" message.
fn host_region(home: &Path, key: &HostKey) -> Result<String, Failure> {
    let hosts = read_hosts(home)?;
    agentspace_hosts::host_for_keyed(&hosts, key)
        .map(|record| record.region().to_string())
        .ok_or_else(|| crate::registry::no_host_keyed(key))
}

/// What a GPU's setup or check reaches its host through.
struct GpuReach<'a> {
    aws: &'a dyn Aws,
    say: &'a dyn Say,
    seams: &'a Seams<'a>,
    platform: &'a dyn agentspace_operator_api::HostPlatform,
    /// What the disks of the plain leases are made with, on a host whose GPU cannot be set up.
    disks: &'a lease_disks::Tools<'a>,
}

impl GpuReach<'_> {
    /// `act` on the host `id` of `key` in `region`, whose GPU is `gpu`.
    fn on<E>(
        &self,
        key: &HostKey,
        id: &str,
        region: &str,
        gpu: &str,
        act: impl FnOnce(&gpu::On<'_>) -> Result<(), E>,
    ) -> Result<(), E> {
        act(&gpu::On {
            aws: self.aws,
            region,
            say: self.say,
            clock: self.seams.clock,
            id,
            alias: &key.operator_alias(),
            platform: self.platform,
            gpu,
        })
    }
}

/// The host a full run sets a GPU up on, and what it does it with.
struct GpuHost<'a> {
    home: &'a Path,
    key: &'a HostKey,
    /// The host's instance ID.
    id: &'a str,
    reach: &'a GpuReach<'a>,
    log: &'a Log,
}

/// A full run's ahead command ([`gpu::start_ahead`]; D244 B5), right after the host has started: what it was
/// taken as, or `None` when none was sent. **It is sent to a host whose recorded type has a GPU and that no live
/// `ready` lease holds, and to no other**; leases that cannot be read count as one that holds it, and a type
/// that is not recorded is the `gpu` step's to fail. It installs too when the record was not `ready` as the run
/// began, since no lease can then hold the host before the run records it `ready`. **Nothing here fails the
/// run.**
fn start_gpu_ahead(
    ctx: &Context,
    env: Env<'_>,
    at: &Failing<'_>,
    tools: &lease_disks::Tools<'_>,
    id: &str,
) -> Option<gpu::Ahead> {
    let (gpu, region) = gpu_due(at.home, at.key, id, tools.seam).ok()??;
    if is_held_now(ctx, env, at.key).unwrap_or(true) {
        return None;
    }
    let on = gpu::On {
        aws: at.aws,
        region: &region,
        say: at.say,
        clock: tools.clock,
        id,
        alias: &at.key.operator_alias(),
        platform: tools.seam,
        gpu,
    };
    let note = |outcome: &str, reason: Option<&str>| at.log.line("gpu", outcome, reason);
    gpu::start_ahead(&on, &note, !at.was_ready)
}

/// A full run's `gpu` and `tailscale` steps, each once: Tailscale's before the restart when the GPU setup makes
/// one (D244 B5), so that the restart is the last thing that disturbs the desktop, and after the setup when it
/// makes none. `ahead` is what [`start_gpu_ahead`] gave.
fn set_desktop_up(
    ctx: &Context,
    env: Env<'_>,
    host: &GpuHost<'_>,
    ahead: Option<&gpu::Ahead>,
    tailscale: &crate::tailscale::Tools<'_>,
) -> Result<(), Failure> {
    let was_set_up = std::cell::Cell::new(false);
    set_gpu_up(ctx, env, host, ahead, &|| {
        was_set_up.set(true);
        set_tailscale_up(ctx, env, host, tailscale, true)
    })?;
    if was_set_up.get() {
        return Ok(());
    }
    set_tailscale_up(ctx, env, host, tailscale, false)
}

/// A full run's GPU setup (D206 N3): on a host whose recorded type, read after the deploy, has a GPU,
/// `gpu begun gpu=<model>`, [`gpu::set_up`], whose own lines come next, and `gpu done`. **A host with
/// no GPU gets no `gpu` line and no call.** The caller logs a failure.
///
/// A setup that another lease on the host stopped ([`gpu::Stop::Held`]) first answers the leases that
/// wait for its GPU ([`refuse_gpu_held_for`]), one `place` line each, then places the plain ones that wait
/// ([`place_plain_for`]), so that none of either waits for ever. It records no success. On a host that no
/// lease holds, neither is done: a plain lease placed there would hold it and stop the next run from
/// setting it up.
///
/// `ahead` and `before_restart` are [`gpu::set_up`]'s.
fn set_gpu_up(
    ctx: &Context,
    env: Env<'_>,
    host: &GpuHost<'_>,
    ahead: Option<&gpu::Ahead>,
    before_restart: &dyn Fn() -> Result<(), Failure>,
) -> Result<(), Failure> {
    let &GpuHost {
        home,
        key,
        id,
        reach,
        log,
    } = host;
    let Some((gpu, region)) = gpu_due(home, key, id, reach.platform)? else {
        return Ok(());
    };
    log.line_with("gpu", "begun", Some(&format!("gpu={gpu}")), None);
    let note = |outcome: &str, reason: Option<&str>| log.line("gpu", outcome, reason);
    let held = || is_held_now(ctx, env, key);
    let set = reach.on(key, id, &region, gpu, |on| {
        gpu::set_up(on, &note, &held, ahead, before_restart)
    });
    if let Err(stop) = set {
        if matches!(stop, gpu::Stop::Held(_)) {
            refuse_gpu_held_for(ctx, env, key, log);
            let on = lease_disks::On {
                tools: reach.disks,
                aws: reach.aws,
                say: reach.say,
                key,
                id,
                region: &region,
            };
            place_plain_for(ctx, env, &on, log);
        }
        return Err(stop.failure());
    }
    log.line("gpu", "done", None);
    Ok(())
}

/// A full run's `tailscale` step ([`crate::tailscale::set_up`]; D208 S11), on the hosts that
/// [`set_gpu_up`] sets up and no other: **a host with no GPU gets no line and no call.** The caller logs a
/// failure. With `restart_comes` it does not check the viewer again, since the GPU setup's restart comes next and
/// its checks after it.
fn set_tailscale_up(
    ctx: &Context,
    env: Env<'_>,
    host: &GpuHost<'_>,
    tools: &crate::tailscale::Tools<'_>,
    restart_comes: bool,
) -> Result<(), Failure> {
    let &GpuHost {
        home,
        key,
        id,
        reach,
        log,
    } = host;
    let Some((gpu, region)) = gpu_due(home, key, id, reach.platform)? else {
        return Ok(());
    };
    let told = crate::tailscale::Told {
        say: reach.say,
        note: &|outcome, reason| log.line("tailscale", outcome, reason),
        held: &|| is_held_now(ctx, env, key),
    };
    crate::tailscale::set_up(tools, &told, key, &|| {
        if restart_comes {
            return Ok(());
        }
        reach.on(key, id, &region, gpu, gpu::check_viewer)
    })
}

/// The GPU due on the host `key`, by the family of its record's `instance_type` as the deploy left it
/// and never by the size map (D206 G4b), with the host's region; `None` for a type with none. **A type
/// that is not recorded MUST NOT read as no GPU**
/// on a platform that has a GPU setup: a deploy that succeeded leaves one, so none there is a failure.
/// On a platform with no GPU setup, both Linux ones, nothing fails here.
fn gpu_due(
    home: &Path,
    key: &HostKey,
    id: &str,
    platform: &dyn agentspace_operator_api::HostPlatform,
) -> Result<Option<(&'static str, String)>, Failure> {
    let sets_gpus_up = platform.gpu_setup("l4").is_some();
    let hosts = match read_hosts(home) {
        Ok(hosts) => hosts,
        Err(_) if !sets_gpus_up => return Ok(None),
        Err(f) => return Err(f),
    };
    let record = agentspace_hosts::host_for_keyed(&hosts, key);
    match record.and_then(|r| r.instance_type.as_deref().map(|t| (r, t))) {
        Some((record, instance_type)) => Ok(agentspace_driver_ec2::gpu_of_family_on(
            &key.platform,
            instance_type,
        )
        .map(|gpu| (gpu, record.region().to_string()))),
        None if !sets_gpus_up => Ok(None),
        None => Err(step_failed(&format!(
            "agentspace: The GPU setup of {id} failed: the host's type is not recorded."
        ))),
    }
}

/// The quick start's check of the GPU's driver ([`gpu::check_driver`]; D206 N3), on a host whose type,
/// in the `record` its choice was made from, is of a GPU's family. A host with none is asked nothing.
fn check_gpu_driver(
    record: &Host,
    key: &HostKey,
    id: &str,
    reach: &GpuReach<'_>,
) -> Result<(), Failure> {
    let instance_type = record.instance_type.as_deref().unwrap_or_default();
    match agentspace_driver_ec2::gpu_of_family_on(&key.platform, instance_type) {
        None => Ok(()),
        Some(gpu) => reach.on(key, id, record.region(), gpu, gpu::check_driver),
    }
}

/// What [`quick_start`] leaves the run to do.
enum Quick {
    /// Nothing: the quick start ended it.
    Ended,
    /// Every step from step 4 on.
    InFull,
    /// Step 4 at another size, then the quick start ([`resized`]), with the record as the choice read it.
    Resize(Box<Host>),
}

/// The record of the host `key` once a resize's deploy is done, with `full_run_at` and `fingerprint` put
/// back exactly as `chosen`, the record its choice was made from, held them (D244 B4). `found` is the type
/// step 4.3 passed.
///
/// **The record MUST be judged and written under one hold of `hosts.lock`, and written only when** it is
/// `ready`; holds the instance `chosen` did, since a new one was never set up; is at the type `found`, or
/// at the one `chosen` had when none was passed, with the GPU `chosen` had, since step 4.3 reads the leases
/// again and can decide another type than the choice did, or none; and holds neither member, since one
/// that is there was written by somebody else after step 4.2. **Any other record MUST be left as it is**,
/// and is a failure, as one that cannot be read or written is.
fn resized(
    home: &Path,
    key: &HostKey,
    chosen: &Host,
    found: Option<&str>,
) -> Result<Host, Failure> {
    let had = chosen.instance_type.as_deref();
    let expected = found.or(had);
    let keeps_its_gpu = expected
        .zip(had)
        .is_some_and(|(now, then)| crate::quick::is_same_gpu(&key.platform, now, then));
    let mut put_back = None;
    deploy::change_record(home, key, |record| {
        let is_as_expected = keeps_its_gpu
            && record.state == HostState::Ready
            && chosen.instance_id.is_some()
            && record.instance_id == chosen.instance_id
            && record.instance_type.as_deref() == expected
            && record.full_run_at.is_none()
            && record.fingerprint.is_none();
        if is_as_expected {
            record.full_run_at = chosen.full_run_at.clone();
            record.fingerprint = chosen.fingerprint.clone();
            put_back = Some(record.clone());
        }
        is_as_expected
    })?;
    put_back
        .ok_or_else(|| step_failed("agentspace: The deploy left another instance or another type."))
}

/// The quick start (D162 Q4 to Q6), between step 3 and step 4 of the run on the host `key`: the
/// choice, read under the lease state lock, and its `quick` line. **[`Quick::Ended`] when the quick start
/// ended the run**, its steps logged `quick begun`, `start done`, `record done`, step 9's lines and
/// `run done`, with no deploy, no ssh but what a lease's disks need, no sign-in line, and the fingerprint
/// and its time kept as read. **[`Quick::Resize`] when the size alone differs** (D244 B4), logged `quick
/// resize type=<the type decided>`, with nothing done yet. [`Quick::InFull`] when the run goes on in full:
/// no choice to make, `quick skipped` with its reason, or `quick failed` with the start-and-wait's message, or, from v1.15 and after `start done`,
/// with the GPU driver's check's ([`check_gpu_driver`]). **A start AWS has no host free for is `Err`, and
/// ends the run** `no-capacity`, since a full run would only ask AWS for the same start again (D206 W7).
/// A patch check AWS refused fails
/// nothing here: the host is taken as ready, no note is left, and its warning is one `quick warning`
/// line after `quick begun` (D195 R5). A record that was not `ready` gets
/// no `quick` line; one that was `ready` and holds no fingerprint gets `quick skipped` only when
/// the fingerprint could not be made, and takes no lock for it (D162 R3); a registry that cannot be
/// read at that first look counts as holding none, so it too gets `quick skipped` when the
/// fingerprint could not be made. On a record that holds a fingerprint, a failure of the choice's
/// own reading under the lease state lock writes no `quick` line, and the run goes on in full,
/// whose step 4 reads the same files. A record that cannot be made `ready` ends the run as step 8
/// does.
#[allow(clippy::too_many_arguments)]
fn quick_start(
    ctx: &Context,
    env: Env<'_>,
    home: &Path,
    key: &HostKey,
    was_ready: bool,
    now_print: &Result<Fingerprint, NoFingerprint>,
    say: &dyn Say,
    aws: &dyn Aws,
    seams: &Seams,
    tools: &lease_disks::Tools<'_>,
    log: &Log,
) -> Result<Quick, Failure> {
    // No choice to make, and no lock taken for one, on a record that was not `ready`: such a run
    // is logged as every run before v1.06 was.
    if !was_ready {
        return Ok(Quick::InFull);
    }
    // Nor on a `ready` record that holds no fingerprint, which is logged `quick skipped` only when
    // the fingerprint could not be made, so a run kept full by it always says why (D162 R3).
    let holds_print = read_hosts(home).is_ok_and(|hosts| {
        agentspace_hosts::host_for_keyed(&hosts, key).is_some_and(|h| h.fingerprint.is_some())
    });
    if !holds_print {
        if let Some(reason) = crate::quick::unmade(now_print) {
            log.line("quick", "skipped", Some(&reason));
        }
        return Ok(Quick::InFull);
    }
    let Ok((record, decided)) = read_choice_for(ctx, env, home, key) else {
        return Ok(Quick::InFull);
    };
    let choice = crate::quick::choose(&Inputs {
        was_ready,
        record: record.as_ref(),
        decided,
        now_print,
        now: agentspace_state::now(),
    });
    let record = match (choice, record) {
        (Choice::Quick, Some(record)) => record,
        (Choice::Resize, Some(record)) => {
            let field = decided.map(|t| format!("type={}", log_field(t)));
            log.line_with("quick", "resize", field.as_deref(), None);
            return Ok(Quick::Resize(Box::new(record)));
        }
        (Choice::Full(Some(reason)), _) => {
            log.line("quick", "skipped", Some(&reason));
            return Ok(Quick::InFull);
        }
        _ => return Ok(Quick::InFull),
    };
    let ended = start_quickly(ctx, env, home, key, &record, say, aws, seams, tools, log)?;
    Ok(if ended { Quick::Ended } else { Quick::InFull })
}

/// The quick start once its choice is made, from its `quick begun` line, on the host `key` whose
/// `record` the choice was made from, or, after a resize, as [`resized`] left it. **`Ok(true)` when it ended
/// the run, and `Ok(false)` when the run goes on in full**; it fails as [`quick_start`] does. `tools` is what
/// a lease's disks are reached with, and holds the host's platform.
#[allow(clippy::too_many_arguments)]
fn start_quickly(
    ctx: &Context,
    env: Env<'_>,
    home: &Path,
    key: &HostKey,
    record: &Host,
    say: &dyn Say,
    aws: &dyn Aws,
    seams: &Seams,
    tools: &lease_disks::Tools<'_>,
    log: &Log,
) -> Result<bool, Failure> {
    let platform = tools.seam;
    log.line("quick", "begun", None);
    // Start and wait with no push, as `sync`'s start step does, through the record's instance ID
    // cache (D153 F1's ready: running, with its boot patch run finished).
    let cache = crate::registry::RegistryCache::new(home, record);
    let alias = key.operator_alias();
    agentspace_run::forget_ready_instance();
    let started = agentspace_box::start_and_wait_on(
        aws,
        record.region(),
        &QuickLogged { say, log },
        seams.clock,
        &cache,
        &record.stack,
        &alias,
        platform,
        &crate::LoggedStart::operator(ctx, key),
    );
    let instance_id = match started {
        Ok(id) => id,
        Err(f) => {
            // A quick start is made only on a host that was `ready`.
            let at = Failing {
                key,
                home,
                was_ready: true,
                log,
                aws,
                say,
            };
            let full = full_start(&at, &f);
            log.line("quick", "failed", Some(&f.message));
            let Some(cause) = full else {
                return Ok(false);
            };
            leave_note(home, key, cause, log);
            return Err(f);
        }
    };
    agentspace_run::note_ready_instance(&instance_id);
    log.line("start", "done", None);
    // A GPU whose driver does not work makes a full run, which sets it up (D206 N3). An expired sign-in
    // or a refused command there makes one too, which then meets it for itself.
    let reach = GpuReach {
        aws,
        say,
        seams,
        platform,
        disks: tools,
    };
    if let Err(f) = check_gpu_driver(record, key, &instance_id, &reach) {
        agentspace_run::forget_ready_instance();
        log.line("quick", "failed", Some(&f.message));
        return Ok(false);
    }
    record_the_end(home, key, &instance_id, log, say)?;
    let on = lease_disks::On {
        tools,
        aws,
        say,
        key,
        id: &instance_id,
        region: record.region(),
    };
    let cause = place_and_record_for(ctx, env, home, &on, log, None);
    settle_note(home, key, cause, log);
    log.line("run", "done", None);
    Ok(true)
}

/// [`start_quickly`] for the test's `record` of the host `key`, with a log of its own opened as a run
/// opens it: the quick start past its choice, which [`crate::quick`] makes and tests by itself.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn start_quickly_of(
    ctx: &Context,
    key: &HostKey,
    record: &Host,
    say: &dyn Say,
    aws: &dyn Aws,
    seams: &Seams,
    tools: &lease_disks::Tools<'_>,
    env: Env<'_>,
) -> Result<bool, Failure> {
    let home = full_home(ctx);
    let log = open_log(&agentspace_hosts::host_log_path_keyed(&home, key))?;
    start_quickly(ctx, env, &home, key, record, say, aws, seams, tools, &log)
}

/// [`start_gpu_ahead`] for the host `key`, with a log of its own opened as a run opens it.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn start_gpu_ahead_of(
    ctx: &Context,
    key: &HostKey,
    id: &str,
    was_ready: bool,
    say: &dyn Say,
    aws: &dyn Aws,
    tools: &lease_disks::Tools<'_>,
) -> Option<gpu::Ahead> {
    let home = full_home(ctx);
    let log = open_log(&agentspace_hosts::host_log_path_keyed(&home, key)).unwrap();
    let at = Failing {
        key,
        home: &home,
        was_ready,
        log: &log,
        aws,
        say,
    };
    start_gpu_ahead(ctx, &|_: &str| None, &at, tools, id)
}

/// [`set_desktop_up`] for the host `key`, with no ahead command, with `tailscale`'s tools and a log of its own
/// opened as a run opens it.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn set_desktop_up_of(
    ctx: &Context,
    key: &HostKey,
    id: &str,
    say: &dyn Say,
    aws: &dyn Aws,
    seams: &Seams,
    disks: &lease_disks::Tools<'_>,
    tailscale: &crate::tailscale::Tools<'_>,
) -> Result<(), Failure> {
    let home = full_home(ctx);
    let log = open_log(&agentspace_hosts::host_log_path_keyed(&home, key))?;
    let host = GpuHost {
        home: &home,
        key,
        id,
        reach: &GpuReach {
            aws,
            say,
            seams,
            platform: disks.seam,
            disks,
        },
        log: &log,
    };
    set_desktop_up(ctx, &|_: &str| None, &host, None, tailscale)
}

/// [`set_gpu_up`] for the host `key`, with no ahead command and nothing to do before a restart, with a log of its
/// own opened as a run opens it.
#[cfg(test)]
pub(crate) fn set_gpu_up_of(
    ctx: &Context,
    key: &HostKey,
    id: &str,
    say: &dyn Say,
    aws: &dyn Aws,
    seams: &Seams,
    disks: &lease_disks::Tools<'_>,
) -> Result<(), Failure> {
    let home = full_home(ctx);
    let log = open_log(&agentspace_hosts::host_log_path_keyed(&home, key))?;
    let reach = GpuReach {
        aws,
        say,
        seams,
        platform: disks.seam,
        disks,
    };
    let env = |_: &str| None;
    let host = GpuHost {
        home: &home,
        key,
        id,
        reach: &reach,
        log: &log,
    };
    set_gpu_up(ctx, &env, &host, None, &|| Ok(()))
}

/// [`set_tailscale_up`] for the host `key`, with `tools` and a log of its own opened as a run opens it.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn set_tailscale_up_of(
    ctx: &Context,
    key: &HostKey,
    id: &str,
    say: &dyn Say,
    aws: &dyn Aws,
    seams: &Seams,
    disks: &lease_disks::Tools<'_>,
    tools: &crate::tailscale::Tools<'_>,
) -> Result<(), Failure> {
    let home = full_home(ctx);
    let log = open_log(&agentspace_hosts::host_log_path_keyed(&home, key))?;
    let reach = GpuReach {
        aws,
        say,
        seams,
        platform: disks.seam,
        disks,
    };
    let env = |_: &str| None;
    let host = GpuHost {
        home: &home,
        key,
        id,
        reach: &reach,
        log: &log,
    };
    set_tailscale_up(ctx, &env, &host, tools, false)
}

/// [`finish_full_run`] and the note after it, as [`run_keyed`] puts them together, with a log of its own
/// opened as a run opens it.
#[cfg(test)]
pub(crate) fn finish_full_run_of(
    ctx: &Context,
    on: &lease_disks::On<'_>,
    print: &Fingerprint,
    resynced: bool,
    env: Env<'_>,
) -> Result<(), Failure> {
    let home = full_home(ctx);
    let log = open_log(&agentspace_hosts::host_log_path_keyed(&home, on.key))?;
    let cause = finish_full_run(ctx, env, &home, on, &log, &Ok(print.clone()), resynced);
    settle_note(&home, on.key, cause, &log);
    Ok(())
}

/// The cause of a run that `failure` ended at `step` (D195 R4, D197 W1): `refused` when it is a patch
/// check, or a command of the GPU setup, that AWS refused, at its send or in its result, whatever the
/// step, and the step itself otherwise. What AWS has no host free for is [`end_deploy`]'s and
/// [`full_host`]'s to say, and a refused stack [`end_deploy`]'s.
fn cause_of(step: SetupCause, failure: &Failure) -> SetupCause {
    if agentspace_box::is_refused_check(&failure.message) {
        SetupCause::Refused
    } else {
        step
    }
}

/// Leaves the host's `run-refused` note of `cause`, as of now, over the one before, so that a lease
/// command can say why its lease stays `pending` (D197 W1; `agentspace_hosts::write_run_note`). A
/// note that cannot be written changes nothing but the run's log.
fn leave_note(home: &Path, key: &HostKey, cause: SetupCause, log: &Log) {
    if let Err(e) = agentspace_hosts::write_run_note(home, key, cause, agentspace_state::now()) {
        log_note_failed(log, &e);
    }
}

/// [`leave_note`] for a run that fails before it has its log and its lock, so nothing says it when
/// the note cannot be written. **It MUST leave one only where the host's folder is there already,
/// and MUST NOT make the folder**, and MUST write nothing while another run holds the host's
/// `provision.lock`, which it tries once, without waiting, and holds as it writes.
fn leave_early_note(home: &Path, key: &HostKey, cause: SetupCause) {
    if !agentspace_hosts::host_dir_keyed(home, key).is_dir() {
        return;
    }
    let lock = agentspace_hosts::try_run_lock_keyed(home, key);
    if matches!(lock, Ok(None)) {
        return;
    }
    let _ = agentspace_hosts::write_run_note(home, key, cause, agentspace_state::now());
}

/// As a run begins, removes a note that is not older than the run's own start, `started`, the
/// second step 3 recorded: one of the same second, or one from after it when the clock has stepped
/// back. A reader takes such a note as this run's own (driver.md, check_setup). **Every other note
/// MUST stay until the run ends** (D197 W2).
fn drop_note_as_new(home: &Path, key: &HostKey, started: i64, log: &Log) {
    let as_new = agentspace_hosts::read_run_note(home, key).is_some_and(|n| n.at >= started);
    if as_new && let Err(e) = agentspace_hosts::remove_run_note(home, key) {
        log_note_failed(log, &e);
    }
}

/// The note as a run that reached its end leaves it, the last thing before its `run done` line
/// (D197 W1, W2): `cause` when a pending lease could not be placed, and none, whatever run left it, when
/// nothing failed.
fn settle_note(home: &Path, key: &HostKey, cause: Option<SetupCause>, log: &Log) {
    if let Some(cause) = cause {
        leave_note(home, key, cause, log);
    } else if let Err(e) = agentspace_hosts::remove_run_note(home, key) {
        log_note_failed(log, &e);
    }
}

/// The one line of a `run-refused` note that could not be written or removed.
fn log_note_failed(log: &Log, error: &std::io::Error) {
    log.line("note", "failed", Some(&error_text(error)));
}

/// What `install.sh`, and `install.ps1` on a Windows host (#0551), start a warning's line with, on
/// their stderr and in their warnings file (D138 S1, "Ruled again for #0350" and "Ruled a third time
/// for #0350").
const INSTALL_WARNING_PREFIXES: [&[u8]; 2] = [b"install.sh: warning: ", b"install.ps1: warning: "];

/// The local copy of the host's install warnings file: `install-warnings` in the host's own folder,
/// beside its `provision.log` (D138 S1, "Ruled a third time for #0350").
fn install_warnings_copy(home: &Path, key: &HostKey) -> PathBuf {
    agentspace_hosts::host_log_path_keyed(home, key).with_file_name("install-warnings")
}

/// The one line a read-back that failed gives, as its reason (D138 S1, "Ruled a third time for
/// #0350").
const WARNINGS_UNREAD: &str = "The install's warnings could not be read back from the host.";

/// One line of the resync's install warnings file, as the read-back copied it: a line that starts
/// with one of [`INSTALL_WARNING_PREFIXES`] is written as `resync warning reason=<the rest of the
/// line>`, masked as every reason is; any other line, one that only holds the prefix further along
/// included, is not logged. A byte that is not UTF-8 is written as U+FFFD.
fn log_install_warning(log: &Log, line: &[u8]) {
    if let Some(rest) = INSTALL_WARNING_PREFIXES
        .iter()
        .find_map(|prefix| line.strip_prefix(*prefix))
    {
        log.line("resync", "warning", Some(&String::from_utf8_lossy(rest)));
    }
}

/// A read-back of the resync's install warnings that failed: one `resync warning reason=` line
/// with [`WARNINGS_UNREAD`], and nothing printed (D138 S1, "Ruled a third time for #0350").
fn log_unread_warnings(log: &Log) {
    log.line("resync", "warning", Some(WARNINGS_UNREAD));
}

/// The resync's closing line, after any `resync warning` lines its sync gave (D138 S1): `resync
/// done`, or `resync failed` with the failure's message as its reason. Whether it logged `resync
/// done`, which a full run's fingerprint is recorded only after (D162 Q2).
fn log_resync_end<T>(log: &Log, outcome: Result<T, Failure>) -> bool {
    match outcome {
        Ok(_) => {
            log.line("resync", "done", None);
            true
        }
        Err(f) => {
            log.failed("resync", &f);
            false
        }
    }
}

/// Step 10's line for a host of `platform`: [`SIGN_IN_LINE`] on both Linux platforms, byte for
/// byte, and [`SIGN_IN_LINE_WINDOWS`] on `windows/amd64` (pin P14 of v0.12-T02).
pub(crate) fn sign_in_line(platform: &str) -> &'static str {
    if platform == "windows/amd64" {
        SIGN_IN_LINE_WINDOWS
    } else {
        SIGN_IN_LINE
    }
}

/// A path's text, for the tests.
#[cfg(test)]
fn shown(path: &Path) -> String {
    path.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Scratch, said};

    /// swimcoach's project, whose ready record [`legacy`] writes.
    const BOX_PROJECT: &str = "swimcoach";

    /// Writes swimcoach's record alone into `home`, `ready` (D128).
    fn legacy(home: &Path) {
        let held = agentspace_hosts::lock(home).unwrap();
        let hosts = agentspace_hosts::Hosts {
            hosts: vec![Host {
                project: BOX_PROJECT.to_string(),
                platform: None,
                region: None,
                stack: "agentspace-host-swimcoach".to_string(),
                state: HostState::Ready,
                instance_id: None,
                instance_type: None,
                last_attempt_at: None,
                last_success_at: None,
                full_run_at: None,
                fingerprint: None,
            }],
        };
        agentspace_hosts::write(home, &hosts, &held).unwrap();
    }

    /// Step 10's line is today's, byte for byte, on both Linux platforms, and names README's
    /// Windows procedure on `windows/amd64` (pin P14 of v0.12-T02).
    #[test]
    fn the_sign_in_line_names_the_windows_procedure_for_a_windows_host_alone() {
        for platform in ["linux/arm64", "linux/amd64"] {
            assert_eq!(sign_in_line(platform), SIGN_IN_LINE, "{platform}");
        }
        assert_eq!(
            sign_in_line("windows/amd64"),
            "If the project has no GitHub token stored (agentspace-operator github-token), sign gh in on this host once, by hand, under a lease: see \"Signing in on a new Windows host\" in the agentspace README."
        );
        assert_ne!(SIGN_IN_LINE_WINDOWS, SIGN_IN_LINE);
    }

    /// A host's records are its own: a run's start for `linux/amd64` adds a record of its own at
    /// the end of the file, with `platform` and its own stack, and leaves the project's
    /// `linux/arm64` record as it was (D91; pins P16 and P46 of v0.12-T01).
    #[test]
    fn a_runs_start_on_another_platform_adds_that_hosts_own_record() {
        let dir = Scratch::new("provision-records-keyed");
        let home = dir.path().to_path_buf();
        legacy(&home);
        assert!(!record_start(&home, "example", "2026-11-21T10:00:00Z").unwrap());
        let amd = HostKey::new("example", "linux/amd64");
        assert!(!record_start_for(&home, &amd, "2026-11-21T10:05:00Z").unwrap());
        let hosts = read_hosts(&home).unwrap();
        assert_eq!(hosts.hosts.len(), 3);
        let arm = &hosts.hosts[1];
        assert_eq!(arm.platform, None);
        assert_eq!(arm.stack, "agentspace-host-example");
        assert_eq!(arm.last_attempt_at.as_deref(), Some("2026-11-21T10:00:00Z"));
        let last = &hosts.hosts[2];
        assert_eq!(last.platform.as_deref(), Some("linux/amd64"));
        assert_eq!(last.stack, "agentspace-linux-amd64-host-example");
        assert_eq!(last.state, HostState::Creating);
        // Step 8 on the amd64 host changes its record alone.
        record_ready_for(&home, &amd, "i-1234567890abcdef0").unwrap();
        let after = read_hosts(&home).unwrap();
        assert_eq!(after.hosts[1], hosts.hosts[1]);
        assert_eq!(after.hosts[2].state, HostState::Ready);
    }

    /// A held run lock names the host by its host name off `linux/arm64` (Messages).
    #[test]
    fn a_held_lock_names_the_host_by_its_host_name() {
        let dir = Scratch::new("provision-lock-keyed");
        let home = dir.path().to_path_buf();
        let amd = HostKey::new("example", "linux/amd64");
        let held = agentspace_hosts::try_run_lock_keyed(&home, &amd)
            .unwrap()
            .unwrap();
        let log = open_log(&home.join("log")).unwrap();
        assert_eq!(
            take_run_lock_for(&home, &amd, &log).unwrap_err().message,
            "agentspace: A provisioning run for 'example.linux-amd64' is already running."
        );
        assert_eq!(
            take_person_lock_keyed(&home, &amd).unwrap_err().message,
            "agentspace: A provisioning run or deploy for 'example.linux-amd64' is already running; the deploy did not run."
        );
        drop(held);
        // The project's linux/arm64 host's lock is another file, free all along.
        assert!(take_person_lock_keyed(&home, &HostKey::linux_arm64("example")).is_ok());
    }

    /// The decision counts the leases of the host's own platform alone, and a host on any
    /// platform is sized by the driver's `resize_target_keyed` of its key (pin P7).
    #[test]
    fn the_type_decision_counts_the_hosts_own_platform() {
        let lease = |platform: &str, state: &str| agentspace_state::Record {
            sized_for: None,
            plan: None,
            plan_source: None,
            resident: false,
            gpu: None,
            class: None,
            memory_gib: None,
            disks: Vec::new(),
            label: None,
            touched_at: None,
            id: "8d41b6a2-0c3e-4f57-a1d9-2e6b7c8f9a01".to_string(),
            project: "example".to_string(),
            state: state.to_string(),
            platform: platform.to_string(),
            profile: "agent-linux".to_string(),
            size: "l".to_string(),
            ttl_seconds: 3600,
            created_at: "2026-11-24T10:00:00Z".to_string(),
            expires_at: Some("2099-01-01T00:00:00Z".to_string()),
            released_at: None,
            ssh: Some(agentspace_state::Ssh {
                host_alias: "agentspace-example-8d41b6a2".to_string(),
                user: "ubuntu".to_string(),
            }),
            reasons: None,
            driver: Some("ec2".to_string()),
        };
        let now = agentspace_state::now();
        let arm = HostKey::linux_arm64("example");
        // A ready lease on linux/amd64 does not hold the linux/arm64 host, so its pending lease
        // sizes it; a ready lease on linux/arm64 does.
        let other = [
            lease("linux/amd64", "ready"),
            lease("linux/arm64", "pending"),
        ];
        let sized = decide_type_for(&other, &arm, now);
        assert!(sized.is_some());
        assert_eq!(
            sized,
            agentspace_driver_ec2::resize_target(&other, "example")
        );
        let held = [
            lease("linux/arm64", "ready"),
            lease("linux/arm64", "pending"),
        ];
        assert_eq!(decide_type_for(&held, &arm, now), None);
        // The linux/amd64 host is sized from its own column by its own pending lease, which the
        // linux/arm64 host's ready lease does not hold.
        let amd = HostKey::new("example", "linux/amd64");
        let mixed = [
            lease("linux/arm64", "ready"),
            lease("linux/amd64", "pending"),
        ];
        let amd_sized = decide_type_for(&mixed, &amd, now);
        assert!(amd_sized.is_some());
        assert_eq!(
            amd_sized,
            agentspace_driver_ec2::resize_target_keyed(&mixed, &amd)
        );
        assert_ne!(amd_sized, sized);
    }

    #[test]
    fn a_reason_loses_its_prefix_and_control_characters() {
        assert_eq!(
            log_reason("agentspace: Stack 'x' is A\nB."),
            "Stack 'x' is A?B."
        );
        assert_eq!(log_reason("No prefix\t."), "No prefix?.");
    }

    #[test]
    fn a_log_line_has_the_time_the_step_and_the_reason() {
        let dir = Scratch::new("provision-log");
        let path = dir.path().join("hosts").join("p").join("provision.log");
        let log = open_log(&path).unwrap();
        log.line("run", "begun", None);
        log.failed(
            "deploy",
            &step_failed("agentspace: Stack deploy failed; see the stack events in the console."),
        );
        drop(log);
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.split_terminator('\n').collect();
        assert_eq!(lines.len(), 2);
        assert!(text.ends_with('\n') && !text.contains('\r'));
        let (time, rest) = lines[0].split_once(' ').unwrap();
        assert!(agentspace_state::parse_time(time).is_some());
        assert_eq!(rest, "run begun");
        assert!(lines[1].ends_with(
            " deploy failed reason=Stack deploy failed; see the stack events in the console."
        ));
        // A second open appends.
        open_log(&path).unwrap().line("run", "done", None);
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 3);
    }

    /// The log's seconds, on a clock of the test's own (D244 B10): what a `done` line counts from, and
    /// what closes a step.
    #[test]
    fn a_done_line_counts_from_the_line_that_closed_the_step_before() {
        let start = Instant::now();
        let mut times = Times::at(start);
        // Each line: when it is written, in milliseconds, and the seconds it gets.
        let lines = [
            (1_000, "run", "begun", None),
            // `quick resize` ends the choice, so the deploy's time does not hold it. `quick warning` closes
            // nothing.
            (2_000, "quick", "resize", None),
            (3_000, "quick", "warning", None),
            // Nor does what tells of a step under way.
            (4_000, "deploy", "aws", None),
            (5_000, "deploy", "full", None),
            (6_000, "deploy", "removed", None),
            (40_499, "deploy", "done", Some(38)),
            (41_500, "quick", "begun", None),
            (42_999, "start", "done", Some(1)),
            (43_600, "quick", "failed", None),
            (45_700, "start", "done", Some(2)),
            (
                50_700,
                "sync",
                "done; the patch run failed, see the host's journal",
                Some(5),
            ),
            (60_000, "gpu", "begun", None),
            (61_000, "gpu", "installing", None),
            (62_000, "gpu", "installed", None),
            (63_000, "gpu", "restarting", None),
            (64_000, "gpu", "restarted", None),
            (70_000, "gpu", "done", Some(10)),
            (71_000, "tailscale", "begun", None),
            (80_000, "tailscale", "skipped", None),
            (81_000, "tailscale", "done", Some(1)),
            // The one warning that ends its step.
            (90_000, "tailscale", "warning", None),
            (91_000, "resync", "warning", None),
            (95_000, "resync", "done", Some(5)),
            (95_100, "record", "done", Some(0)),
            (95_200, "place", "done", Some(0)),
            (97_200, "disk", "begun", None),
            (99_300, "disk", "done", Some(2)),
            (99_400, "place", "refused", None),
            (99_500, "place", "left", None),
            (101_300, "place", "done", Some(2)),
            // The whole run, from its own `begun`.
            (101_600, "run", "done", Some(101)),
        ];
        for (at, step, outcome, seconds) in lines {
            assert_eq!(
                times.note(step, outcome, start + Duration::from_millis(at)),
                seconds,
                "{step} {outcome} at {at}"
            );
        }
    }

    /// The log's own instants, set back by so much, as if that long had passed.
    fn set_back(log: &Log, run: u64, step: u64) {
        let mut times = log.times.lock().unwrap();
        let back = |at: Instant, by| at.checked_sub(Duration::from_secs(by)).unwrap();
        times.begun = back(times.begun, run);
        times.closed = back(times.closed, step);
    }

    /// Where the seconds go in a line, and that no line but a `done` one has them. A slow machine can add
    /// some, so a line's own is read as at least what was set back.
    #[test]
    fn seconds_are_the_last_field_of_a_done_line_and_of_no_other() {
        let dir = Scratch::new("provision-seconds");
        let path = dir.path().join("provision.log");
        let log = open_log(&path).unwrap();
        log.line("run", "begun", None);
        set_back(&log, 50, 7);
        log.line("tailscale", "done", Some("It joined, seconds=1 of it."));
        set_back(&log, 50, 7);
        log.line_with("deploy", "done", Some("type=m9g.2xlarge"), None);
        set_back(&log, 50, 7);
        log_sync_done(&log, PatchOutcome::Failed);
        set_back(&log, 50, 7);
        log.line_with("disk", "done", Some("disk=git-repo"), None);
        set_back(&log, 50, 7);
        log_placed(&log, &PendingPlaced::default());
        for (step, outcome) in [
            ("quick", "begun"),
            ("quick", "resize"),
            ("quick", "skipped"),
            ("quick", "failed"),
            ("quick", "warning"),
            ("tailscale", "warning"),
            ("resync", "warning"),
            ("deploy", "aws"),
            ("deploy", "full"),
            ("place", "left"),
        ] {
            log.line_with(step, outcome, Some("type=t"), Some("Why."));
        }
        set_back(&log, 50, 7);
        log.line("run", "done", None);
        drop(log);
        let text = std::fs::read_to_string(&path).unwrap();
        let rests: Vec<&str> = text.lines().map(|l| l.split_once(' ').unwrap().1).collect();
        let took = |line: &str, head: &str, tail: &str| -> u64 {
            line.strip_prefix(head)
                .and_then(|l| l.strip_prefix(" seconds="))
                .and_then(|l| l.strip_suffix(tail))
                .unwrap_or_else(|| panic!("{line}"))
                .parse()
                .unwrap()
        };
        assert_eq!(rests[0], "run begun");
        for (line, head, tail) in [
            (
                rests[1],
                "tailscale done",
                " reason=It joined, seconds=1 of it.",
            ),
            (rests[2], "deploy done type=m9g.2xlarge", ""),
            (
                rests[3],
                "sync done; the patch run failed, see the host's journal",
                "",
            ),
            (rests[4], "disk done disk=git-repo", ""),
            (rests[5], "place done placed=0", ""),
        ] {
            let took = took(line, head, tail);
            assert!((7..50).contains(&took), "{line}");
        }
        let others = &rests[6..rests.len() - 1];
        assert_eq!(others.len(), 10);
        for line in others {
            assert!(line.ends_with(" type=t reason=Why."), "{line}");
            assert!(!line.contains("seconds="), "{line}");
        }
        // The whole run: each of the six times its start was set back.
        assert!(took(rests[rests.len() - 1], "run done", "") >= 300);
    }

    /// Lines from several threads each land whole, and each `done` one has its seconds.
    #[test]
    fn the_log_takes_lines_from_more_than_one_thread() {
        let dir = Scratch::new("provision-threads");
        let path = dir.path().join("provision.log");
        let log = open_log(&path).unwrap();
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for _ in 0..25 {
                        log.line("disk", "done", None);
                    }
                });
            }
        });
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            text.lines().map(said).collect::<Vec<_>>(),
            ["disk done"; 100]
        );
    }

    #[test]
    fn step_6s_line_records_a_patch_run_that_failed() {
        let dir = Scratch::new("provision-sync-line");
        let path = dir.path().join("provision.log");
        let log = open_log(&path).unwrap();
        log_sync_done(&log, PatchOutcome::Patched);
        log_sync_done(&log, PatchOutcome::Failed);
        drop(log);
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.split_terminator('\n').collect();
        assert_eq!(lines.len(), 2);
        let rests: Vec<String> = lines.iter().map(|l| said(l)).collect();
        assert_eq!(
            rests,
            [
                "sync done",
                "sync done; the patch run failed, see the host's journal"
            ]
        );
    }

    #[test]
    fn the_sign_in_line_sends_a_person_to_a_lease_first() {
        assert_eq!(
            SIGN_IN_LINE,
            "If the project has no GitHub token stored (agentspace-operator github-token), sign gh in on this host once, by hand, under a lease: see \"Signing in on a new host\" in the agentspace README."
        );
        assert!(!SIGN_IN_LINE.contains("status -Host"));
    }

    #[test]
    fn a_folder_at_the_logs_path_fails_with_its_name() {
        let dir = Scratch::new("provision-log-folder");
        let path = dir.path().join("provision.log");
        std::fs::create_dir_all(&path).unwrap();
        let message = open_log(&path).err().unwrap().message;
        assert!(message.starts_with(&format!(
            "agentspace: Cannot open the provisioning log {}: ",
            shown(&path)
        )));
        assert!(message.ends_with('.') && !message.ends_with(".."));
        // The system's own words alone: Rust's ` (os error <n>)` is dropped.
        assert!(
            !message.contains("os error"),
            "The message MUST NOT carry Rust's os error suffix"
        );
        assert_eq!(
            error_text(&"Access is denied. (os error 5)"),
            "Access is denied"
        );
        assert_eq!(
            error_text(&"A near miss (os error 12a)"),
            "A near miss (os error 12a)"
        );
    }

    #[test]
    fn the_driver_context_takes_the_runs_variables_and_the_operators_home() {
        let dir = Scratch::new("provision-driver-ctx");
        let ctx = crate::tests::ctx_in(dir.path());
        let none = |_: &str| None;
        let d = driver_context(&ctx, &none).unwrap();
        let home = full_home(&ctx);
        assert_eq!(d.home, home);
        assert_eq!(d.state_dir, home.join(".agentspace"));
        assert_eq!(d.ssh_dir, home.join(".ssh"));
        assert_eq!(d.proxy_override, None);
        assert_eq!(d.operator_program, None);
        assert_eq!(d.state_dir_env, None);
        assert_eq!(d.ssh_dir_env, None);
        // Set but empty is the same as unset.
        let empty = |name: &str| match name {
            "AGENTSPACE_STATE_DIR" | "AGENTSPACE_SSH_DIR" => Some(OsString::new()),
            _ => None,
        };
        let d = driver_context(&ctx, &empty).unwrap();
        assert_eq!((d.state_dir_env, d.ssh_dir_env), (None, None));
        assert_eq!(d.state_dir, home.join(".agentspace"));
        let state = dir.path().join("state");
        let ssh = dir.path().join("ssh");
        let (s, h) = (state.clone(), ssh.clone());
        let set = move |name: &str| match name {
            "AGENTSPACE_STATE_DIR" => Some(s.clone().into_os_string()),
            "AGENTSPACE_SSH_DIR" => Some(h.clone().into_os_string()),
            "AGENTSPACE_PROXY_COMMAND" => Some(OsString::from("proxy %h")),
            "USERPROFILE" => Some(OsString::from("elsewhere")),
            _ => None,
        };
        let d = driver_context(&ctx, &set).unwrap();
        assert_eq!(d.home, home);
        assert_eq!(d.state_dir, state);
        assert_eq!(d.ssh_dir, ssh);
        assert_eq!(d.proxy_override.as_deref(), Some("proxy %h"));
        // Each variable the run had is passed on, made full, so the driver's detached start passes
        // it on if and only if the run had it (driver.md, C7).
        assert_eq!(d.state_dir_env.as_deref(), Some(state.as_path()));
        assert_eq!(d.ssh_dir_env.as_deref(), Some(ssh.as_path()));
        // A relative value is made full against the working folder.
        let relative = |name: &str| match name {
            "AGENTSPACE_STATE_DIR" => Some(OsString::from("rel-state")),
            _ => None,
        };
        let d = driver_context(&ctx, &relative).unwrap();
        let made = d.state_dir_env.expect("the state folder variable was set");
        assert!(made.is_absolute() && made.ends_with("rel-state"));
        assert_eq!(made, d.state_dir);
        assert_eq!(d.ssh_dir_env, None);
    }

    #[test]
    fn place_pendings_result_is_logged_as_a_count_then_one_line_per_lease_it_left() {
        let dir = Scratch::new("provision-placed");
        let path = dir.path().join("provision.log");
        let log = open_log(&path).unwrap();
        log_placed(
            &log,
            &PendingPlaced {
                placed: 2,
                unplaced: vec![
                    Unplaced::Failed(agentspace_driver_ec2::PendingFailure {
                        lease_id: "8d41b6a2-0c3e-4f57-a1d9-2e6b7c8f9a01".to_string(),
                        message: "agentspace: The CA failed its check.\nThe lease stays pending."
                            .to_string(),
                    }),
                    Unplaced::Refused {
                        lease_id: "5c6d7e8f-9a0b-4c1d-8e2f-3a4b5c6d7e8f".to_string(),
                    },
                    Unplaced::Failed(agentspace_driver_ec2::PendingFailure {
                        lease_id: "1f2e3d4c-5b6a-4978-8a1b-2c3d4e5f6a7b".to_string(),
                        message: "The alias file is not agentspace's.".to_string(),
                    }),
                    Unplaced::Left {
                        lease_id: "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d".to_string(),
                    },
                ],
                stable_alias: None,
                waiting: Vec::new(),
            },
        );
        log_placed(&log, &PendingPlaced::default());
        drop(log);
        let text = std::fs::read_to_string(&path).unwrap();
        let rests: Vec<String> = text.lines().map(said).collect();
        assert_eq!(
            rests,
            [
                "place done placed=2",
                "place failed lease=8d41b6a2-0c3e-4f57-a1d9-2e6b7c8f9a01 reason=The CA failed its check.?The lease stays pending.",
                "place refused lease=5c6d7e8f-9a0b-4c1d-8e2f-3a4b5c6d7e8f",
                "place failed lease=1f2e3d4c-5b6a-4978-8a1b-2c3d4e5f6a7b reason=The alias file is not agentspace's.",
                "place left lease=0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d",
                "place done placed=0",
            ]
        );
        assert_eq!(log_field("a b\tc"), "a?b?c");
    }

    /// Pin S-RUNLOG (v1.0-T00): a failed last write of the project's stable alias is one more
    /// line after the leases' lines, `place alias failed reason=<why>`. Meant to fail on a build that
    /// logs nothing for it.
    #[test]
    fn a_failed_stable_alias_write_is_logged_after_the_leases_lines() {
        let dir = Scratch::new("provision-stable");
        let path = dir.path().join("provision.log");
        let log = open_log(&path).unwrap();
        log_placed(
            &log,
            &PendingPlaced {
                placed: 1,
                unplaced: vec![Unplaced::Left {
                    lease_id: "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d".to_string(),
                }],
                stable_alias: Some(
                    "something at its place is not a file, so a person has to move it".to_string(),
                ),
                waiting: Vec::new(),
            },
        );
        drop(log);
        let text = std::fs::read_to_string(&path).unwrap();
        let rests: Vec<String> = text.lines().map(said).collect();
        assert_eq!(
            rests,
            [
                "place done placed=1",
                "place left lease=0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d",
                "place alias failed reason=something at its place is not a file, so a person has to move it",
            ]
        );
    }

    /// A throwaway home with the folder of `example`'s `linux/arm64` host in it, and its log open.
    fn noting(name: &str) -> (Scratch, PathBuf, HostKey, Log) {
        let dir = Scratch::new(name);
        let home = dir.path().to_path_buf();
        let key = HostKey::linux_arm64("example");
        let log = open_log(&agentspace_hosts::host_log_path_keyed(&home, &key)).unwrap();
        (dir, home, key, log)
    }

    fn note_cause(home: &Path, key: &HostKey) -> Option<SetupCause> {
        agentspace_hosts::read_run_note(home, key).map(|n| n.cause)
    }

    fn log_text(home: &Path, key: &HostKey) -> String {
        std::fs::read_to_string(agentspace_hosts::host_log_path_keyed(home, key)).unwrap()
    }

    /// D195 R4, D197 W1: a failure that is a refused patch check, at its send or in its result, is
    /// `refused` whatever the step it ended; any other failure is its step's own cause, one that
    /// only names an access denial included.
    #[test]
    fn a_refused_check_is_the_cause_whatever_the_step_and_nothing_else_is() {
        const ID: &str = "i-1234567890abcdef0";
        let denied = agentspace_operator_api::AwsError::Failed("(AccessDenied)".to_string());
        let refused = [
            agentspace_box::refused_check(ID, false),
            agentspace_box::refused_check(ID, true),
            agentspace_box::unsent_check(ID, false, &denied),
            agentspace_box::unsent_check(ID, true, &denied),
        ];
        let other = [
            "agentspace: AccessDenied".to_string(),
            "agentspace: The toolchain bootstrap failed on the instance.".to_string(),
            agentspace_operator_api::SIGN_IN_MESSAGE.to_string(),
        ];
        for step in [
            SetupCause::Deploy,
            SetupCause::Start,
            SetupCause::Sync,
            SetupCause::Bootstrap,
            SetupCause::Gpu,
        ] {
            for message in &refused {
                let cause = cause_of(step.clone(), &step_failed(message));
                assert_eq!(cause, SetupCause::Refused);
            }
            for message in &other {
                let cause = cause_of(step.clone(), &step_failed(message));
                assert_eq!(cause, step, "{message}");
            }
        }
    }

    /// Every cause is left as itself, as of now, over the note before, with no line in the log.
    #[test]
    fn a_note_is_left_over_the_one_before_and_logs_nothing() {
        let (_dir, home, key, log) = noting("provision-note");
        for cause in SetupCause::ALL {
            let before = agentspace_state::now();
            leave_note(&home, &key, cause.clone(), &log);
            let note = agentspace_hosts::read_run_note(&home, &key).unwrap();
            assert_eq!(note.cause, cause);
            assert!(note.at >= before && note.at <= agentspace_state::now());
        }
        drop(log);
        assert_eq!(log_text(&home, &key), "");
    }

    /// A note that cannot be written, or removed at a run's end, here for a folder in its place, is
    /// one line of the log each.
    #[test]
    fn a_note_that_cannot_be_written_or_removed_is_one_line_of_the_log() {
        let (_dir, home, key, log) = noting("provision-note-stuck");
        std::fs::create_dir(agentspace_hosts::host_run_refused_path_keyed(&home, &key)).unwrap();
        leave_note(&home, &key, SetupCause::Sync, &log);
        settle_note(&home, &key, Some(SetupCause::Place), &log);
        settle_note(&home, &key, None, &log);
        // Before the log is open there is none to say it in.
        leave_early_note(&home, &key, SetupCause::Log);
        drop(log);
        let text = log_text(&home, &key);
        assert_eq!(text.lines().count(), 3, "{text}");
        assert!(
            text.lines().all(|l| l.contains(" note failed reason=")),
            "{text}"
        );
    }

    /// As a run begins, a note of its own second or of a later one goes, and an older one stays,
    /// whatever its cause; one that cannot be read stays too, since it has no time (D197 W2).
    #[test]
    fn a_run_drops_a_note_not_older_than_its_start_and_no_other() {
        const START: i64 = 1_795_075_954;
        let (_dir, home, key, log) = noting("provision-note-as-new");
        let full = SetupCause::NoCapacity {
            instance_type: "m9g.xlarge".to_string(),
            zones: vec!["us-east-2a".to_string()],
        };
        for cause in SetupCause::ALL.into_iter().chain([full]) {
            for (at, stays) in [
                (START - 3600, true),
                (START - 1, true),
                (START, false),
                (START + 1, false),
                (START + 86_400, false),
            ] {
                agentspace_hosts::write_run_note(&home, &key, cause.clone(), at).unwrap();
                drop_note_as_new(&home, &key, START, &log);
                let left = agentspace_hosts::read_run_note(&home, &key).map(|n| n.at);
                assert_eq!(left, stays.then_some(at), "{} {at}", cause.word());
            }
        }
        let path = agentspace_hosts::host_run_refused_path_keyed(&home, &key);
        std::fs::write(&path, "half a no").unwrap();
        drop_note_as_new(&home, &key, START, &log);
        assert!(path.exists());
        drop(log);
        assert_eq!(log_text(&home, &key), "");
    }

    /// Which placement results are a failure for the note: the whole call's, or one lease's. One
    /// answered or left is none, though a lease left keeps the run from having succeeded.
    #[test]
    fn a_lease_answered_or_left_is_no_failed_placement() {
        let id = "8d41b6a2-0c3e-4f57-a1d9-2e6b7c8f9a01".to_string();
        let refused = || Unplaced::Refused {
            lease_id: id.clone(),
        };
        let left = || Unplaced::Left {
            lease_id: id.clone(),
        };
        let failed = || {
            Unplaced::Failed(agentspace_driver_ec2::PendingFailure {
                lease_id: id.clone(),
                message: "The alias file is not agentspace's.".to_string(),
            })
        };
        for (unplaced, want) in [
            (vec![], false),
            (vec![refused()], false),
            (vec![left()], false),
            (vec![left(), refused()], false),
            (vec![failed()], true),
            (vec![left(), refused(), failed()], true),
        ] {
            let count = unplaced.len();
            let placed = Ok(PendingPlaced {
                placed: 1,
                unplaced,
                stable_alias: Some("It could not be written".to_string()),
                waiting: Vec::new(),
            });
            assert_eq!(placement_failed(&placed), want, "{count} not placed");
        }
        assert!(placement_failed(&Err(step_failed("agentspace: Not read."))));
    }

    /// A full run's step 9 and its end, as `run_keyed` puts them together: a run whose leases were
    /// placed, answered or left removes the note of the run before, its resync failed or not, and
    /// one that could not place a lease leaves `place`. A whole full run ends only on Windows
    /// (`tests/platform_provision.rs`, `tests/provision_failures.rs`).
    #[test]
    fn a_full_runs_end_removes_the_note_unless_a_placement_failed() {
        let cases: [(&str, Vec<agentspace_state::Record>, Option<&str>, bool); 5] = [
            ("none", vec![], Some("m9g.xlarge"), false),
            (
                "answered",
                vec![box_lease(1, "ready", "m"), box_lease(2, "pending", "l")],
                Some("m9g.xlarge"),
                false,
            ),
            ("left", vec![box_lease(1, "pending", "m")], None, false),
            (
                "failed",
                vec![box_lease(1, "pending", "m")],
                Some("m9g.xlarge"),
                true,
            ),
            (
                "both",
                vec![box_lease(1, "pending", "l"), box_lease(2, "pending", "m")],
                Some("m9g.xlarge"),
                true,
            ),
        ];
        for (name, leases, instance_type, fails) in cases {
            for resynced in [true, false] {
                let dir = Scratch::new(&format!("note-full-end-{name}"));
                let ctx = crate::tests::ctx_in(dir.path());
                let home = full_home(&ctx);
                legacy(&home);
                let key = HostKey::linux_arm64(BOX_PROJECT);
                agentspace_hosts::set_instance_type(&home, BOX_PROJECT, instance_type).unwrap();
                let bytes = agentspace_state::serialize(&agentspace_state::StateFile {
                    leases: leases.clone(),
                })
                .unwrap();
                std::fs::write(home.join(".agentspace").join("leases.json"), bytes).unwrap();
                let log = open_log(&agentspace_hosts::host_log_path_keyed(&home, &key)).unwrap();
                agentspace_hosts::write_run_note(&home, &key, SetupCause::Sync, 1_795_075_954)
                    .unwrap();
                let say = Warnings::default();
                let cause = lease_disks::tests::with_no_host(&key, &say, &NoCall, |on| {
                    finish_full_run(&ctx, &no_env, &home, on, &log, &Ok(full_print()), resynced)
                });
                // Still the run before's while anything of this run is left to do.
                assert_eq!(note_cause(&home, &key), Some(SetupCause::Sync), "{name}");
                settle_note(&home, &key, cause, &log);
                let want = fails.then_some(SetupCause::Place);
                assert_eq!(note_cause(&home, &key), want, "{name}, resync {resynced}");
                assert!(!log_text(&home, &key).contains(" note "), "{name}");
            }
        }
    }

    /// Pin S-RUNLOG: a failed stable alias write leaves every lease placed, so it is no failure of
    /// the run, which still records its success.
    #[test]
    fn a_failed_stable_alias_write_does_not_make_the_run_fail() {
        assert!(succeeded(&Ok(PendingPlaced {
            placed: 1,
            unplaced: Vec::new(),
            stable_alias: Some("it could not be written".to_string()),
            waiting: Vec::new(),
        })));
    }

    #[test]
    fn the_start_and_the_outcome_are_recorded_by_the_ready_host_rule() {
        let dir = Scratch::new("provision-records");
        let home = dir.path().to_path_buf();
        legacy(&home);
        // No record: added as creating, with the start's time.
        assert!(!record_start(&home, "example", "2026-11-21T10:00:00Z").unwrap());
        let hosts = read_hosts(&home).unwrap();
        let r = agentspace_hosts::host_for(&hosts, "example").unwrap();
        assert_eq!(r.state, HostState::Creating);
        assert_eq!(r.stack, "agentspace-host-example");
        assert_eq!(r.last_attempt_at.as_deref(), Some("2026-11-21T10:00:00Z"));
        // A failure records failed, and a new start makes it creating again.
        let log = open_log(&home.join("log")).unwrap();
        record_failure(&home, "example", false, &log);
        let hosts = read_hosts(&home).unwrap();
        assert_eq!(
            agentspace_hosts::host_for(&hosts, "example").unwrap().state,
            HostState::Failed
        );
        assert!(!record_start(&home, "example", "2026-11-21T10:10:00Z").unwrap());
        record_ready(&home, "example", "i-1234567890abcdef0").unwrap();
        let hosts = read_hosts(&home).unwrap();
        let r = agentspace_hosts::host_for(&hosts, "example").unwrap();
        assert_eq!(r.state, HostState::Ready);
        assert_eq!(r.instance_id.as_deref(), Some("i-1234567890abcdef0"));
        assert_eq!(r.last_attempt_at.as_deref(), Some("2026-11-21T10:10:00Z"));
        // A ready record: the start writes last_attempt_at alone, a failure writes nothing.
        assert!(record_start(&home, "example", "2026-11-21T11:00:00Z").unwrap());
        record_failure(&home, "example", true, &log);
        let hosts = read_hosts(&home).unwrap();
        let r = agentspace_hosts::host_for(&hosts, "example").unwrap();
        assert_eq!(r.state, HostState::Ready);
        assert_eq!(r.last_attempt_at.as_deref(), Some("2026-11-21T11:00:00Z"));
        // swimcoach's record stays ready throughout.
        assert!(record_start(&home, "swimcoach", "2026-11-21T12:00:00Z").unwrap());
    }

    #[test]
    fn a_run_has_succeeded_only_when_no_lease_was_failed_or_left() {
        let id = "8d41b6a2-0c3e-4f57-a1d9-2e6b7c8f9a01".to_string();
        let with = |unplaced: Vec<Unplaced>| -> Result<PendingPlaced, Failure> {
            Ok(PendingPlaced {
                placed: 1,
                unplaced,
                stable_alias: None,
                waiting: Vec::new(),
            })
        };
        assert!(succeeded(&Ok(PendingPlaced::default())));
        assert!(succeeded(&with(vec![])));
        // A lease answered `unsatisfiable` is not a failure.
        assert!(succeeded(&with(vec![Unplaced::Refused {
            lease_id: id.clone()
        }])));
        assert!(!succeeded(&with(vec![Unplaced::Left {
            lease_id: id.clone()
        }])));
        assert!(!succeeded(&with(vec![
            Unplaced::Refused {
                lease_id: id.clone()
            },
            Unplaced::Failed(agentspace_driver_ec2::PendingFailure {
                lease_id: id.clone(),
                message: "The alias file is not agentspace's.".to_string(),
            }),
        ])));
        assert!(!succeeded(&Err(step_failed(
            "agentspace: The lease records could not be read."
        ))));
    }

    #[test]
    fn every_start_removes_the_success_and_nothing_else_writes_one() {
        let dir = Scratch::new("provision-success-removed");
        let home = dir.path().to_path_buf();
        legacy(&home);
        for (project, ready) in [("swimcoach", true), ("example", false)] {
            if project == "example" {
                assert!(!record_start(&home, project, "2026-11-24T09:00:00Z").unwrap());
            }
            agentspace_hosts::set_last_success_at(&home, project, "2026-11-24T09:30:00Z").unwrap();
            assert_eq!(
                record_start(&home, project, "2026-11-24T10:00:00Z").unwrap(),
                ready
            );
            let hosts = read_hosts(&home).unwrap();
            let r = agentspace_hosts::host_for(&hosts, project).unwrap();
            assert_eq!(r.last_success_at, None, "{project}");
            assert_eq!(r.last_attempt_at.as_deref(), Some("2026-11-24T10:00:00Z"));
            // Neither a failure nor step 8 writes a success.
            let log = open_log(&home.join("log")).unwrap();
            record_failure(&home, project, ready, &log);
            record_ready(&home, project, "i-1234567890abcdef0").unwrap();
            let hosts = read_hosts(&home).unwrap();
            let r = agentspace_hosts::host_for(&hosts, project).unwrap();
            assert_eq!(r.last_success_at, None, "{project}");
        }
    }

    #[test]
    fn a_success_is_written_alone_and_a_write_that_fails_is_one_log_line() {
        let dir = Scratch::new("provision-success-write");
        let home = dir.path().to_path_buf();
        legacy(&home);
        assert!(!record_start(&home, "example", "2026-11-24T10:00:00Z").unwrap());
        let before = read_hosts(&home).unwrap();
        let path = home.join("log");
        let log = open_log(&path).unwrap();
        let t0 = agentspace_state::now();
        record_success(&home, "example", &log);
        let t1 = agentspace_state::now();
        let after = read_hosts(&home).unwrap();
        let r = agentspace_hosts::host_for(&after, "example").unwrap();
        let at = agentspace_state::parse_time(r.last_success_at.as_deref().unwrap()).unwrap();
        assert!(t0 <= at && at <= t1);
        // Nothing else of any record changed.
        let mut expected = before.clone();
        expected.hosts[1].last_success_at = r.last_success_at.clone();
        assert_eq!(after, expected);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "");

        // A registry that cannot be read: one line, the registry's message as its reason, and the
        // file as it was.
        std::fs::write(agentspace_hosts::hosts_path(&home), "not json").unwrap();
        record_success(&home, "example", &log);
        drop(log);
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 1);
        let (time, rest) = lines[0].split_once(' ').unwrap();
        assert!(agentspace_state::parse_time(time).is_some());
        assert!(
            rest.starts_with(&format!(
                "success failed reason=The host registry {} cannot be read: ",
                shown(&agentspace_hosts::hosts_path(&home))
            )),
            "{rest}"
        );
        assert_eq!(
            std::fs::read(agentspace_hosts::hosts_path(&home)).unwrap(),
            b"not json"
        );
    }

    /// Records the warnings step 9 gives; nothing else of its words matters here.
    #[derive(Default)]
    struct Warnings(std::cell::RefCell<Vec<String>>);

    impl Say for Warnings {
        fn mode(&self) -> agentspace_operator_api::Mode {
            agentspace_operator_api::Mode::Person
        }
        fn progress(&self, _: &str, _: Option<agentspace_operator_api::CallerLine>) {}
        fn warning(&self, person: &str) {
            self.0.borrow_mut().push(person.to_string());
        }
        fn detail(&self, _: &str) {}
    }

    fn no_env(_: &str) -> Option<OsString> {
        None
    }

    /// A resync's log lines without their times, after its sync gave `warnings` through a
    /// [`Quieted`] over a run's own `Say`, and then `outcome`; and the warnings the run's own `Say`
    /// was given.
    fn resync_lines(
        name: &str,
        warnings: &[&str],
        outcome: Result<(), Failure>,
    ) -> (Vec<String>, Vec<String>) {
        let dir = Scratch::new(name);
        let path = dir.path().join("provision.log");
        let log = open_log(&path).unwrap();
        let run_say = Warnings::default();
        {
            let quieted = Quieted {
                say: &run_say,
                log: &log,
            };
            for w in warnings {
                quieted.warning(w);
            }
            quieted.progress("A progress line.", None);
        }
        log_resync_end(&log, outcome);
        drop(log);
        let lines = std::fs::read_to_string(&path)
            .unwrap()
            .lines()
            .map(said)
            .collect();
        (lines, run_say.0.into_inner())
    }

    /// D138 S1: each warning the resync's sync gives is a line of its own, before `resync done`, in
    /// the order given, its message masked as every reason is. (plant resync-warn-dropped)
    #[test]
    fn a_resyncs_warnings_are_logged_before_resync_done_in_order() {
        let (lines, _) = resync_lines(
            "resync-warn-done",
            &["agentspace: First warning.", "agentspace: Second warning."],
            Ok(()),
        );
        assert_eq!(
            lines,
            [
                "resync warning reason=First warning.",
                "resync warning reason=Second warning.",
                "resync done",
            ]
        );
    }

    /// D138 S1: a warning given before the resync fails is not lost: its line comes before
    /// `resync failed`. (plant resync-warn-dropped)
    #[test]
    fn a_resyncs_warning_is_logged_before_resync_failed() {
        let (lines, _) = resync_lines(
            "resync-warn-failed",
            &["agentspace: The patch run failed."],
            Err(step_failed("agentspace: Install on the instance failed.")),
        );
        assert_eq!(
            lines,
            [
                "resync warning reason=The patch run failed.",
                "resync failed reason=Install on the instance failed.",
            ]
        );
    }

    /// D138 S1: a warning's message is masked as every reason is: each control character is written
    /// `?`, so the warning stays one line. (plant resync-warn-dropped)
    #[test]
    fn a_resync_warning_with_control_characters_is_masked_as_every_reason_is() {
        let (lines, _) = resync_lines(
            "resync-warn-mask",
            &["agentspace: A\u{7}B\nC\u{1b}[0m"],
            Ok(()),
        );
        assert_eq!(lines, ["resync warning reason=A?B?C?[0m", "resync done"]);
    }

    /// D138 S1: the resync stays quiet on screen: no warning reaches the run's own `Say`, and no
    /// progress line either. (plant resync-warn-printed)
    #[test]
    fn a_resyncs_warnings_are_not_printed() {
        let (lines, printed) =
            resync_lines("resync-warn-quiet", &["agentspace: A warning."], Ok(()));
        assert_eq!(printed, Vec::<String>::new());
        assert_eq!(lines.len(), 2, "{lines:?}");
    }

    /// A resync that gave no warning logs `resync done` alone. (no plant: the case guards the log's grammar)
    #[test]
    fn a_resync_without_warnings_logs_resync_done_alone() {
        let (lines, printed) = resync_lines("resync-no-warn", &[], Ok(()));
        assert_eq!(lines, ["resync done"]);
        assert!(printed.is_empty());
    }

    const SWAP_WARNING: &str = "install.sh: warning: the swap file is not as pinned: no room left; the host is usable, and the next sync tries again";
    const SWAP_REASON: &str = "the swap file is not as pinned: no room left; the host is usable, and the next sync tries again";
    const CW_WARNING: &str = "install.sh: warning: the CloudWatch agent was not set up: the download failed; memory is not reported, the host is usable, and the next sync tries again";
    const CW_REASON: &str = "the CloudWatch agent was not set up: the download failed; memory is not reported, the host is usable, and the next sync tries again";
    /// The unread line, as the log holds it without its time (D138 S1, "Ruled a third time for
    /// #0350"; pin P7 of E1.2-T03-S01).
    const UNREAD_LINE: &str =
        "resync warning reason=The install's warnings could not be read back from the host.";
    const RB_ALIAS: &str = "agentspace-host.demo";

    /// What the read-back's `scp` does: exit with a code, writing the served bytes to its local
    /// path when it exits 0 and has some to serve; or fail to start.
    enum Copy {
        Exits(i32, Option<Vec<u8>>),
        CannotStart,
    }

    /// An ssh and scp for the read-back's cases: each call recorded as one line, `ssh <options> |
    /// <remote command>` or `scp <args>`; every ssh exits `install`, and every scp does as `copy`
    /// says.
    struct ReadBackRemote {
        calls: std::cell::RefCell<Vec<String>>,
        install: i32,
        copy: Copy,
    }

    impl ReadBackRemote {
        fn new(install: i32, copy: Copy) -> ReadBackRemote {
            ReadBackRemote {
                calls: std::cell::RefCell::default(),
                install,
                copy,
            }
        }

        /// A remote whose install exits 0 and whose scp serves `bytes`.
        fn serving(bytes: &[u8]) -> ReadBackRemote {
            ReadBackRemote::new(0, Copy::Exits(0, Some(bytes.to_vec())))
        }
    }

    impl Remote for ReadBackRemote {
        fn ssh(&self, options: &[&str], remote_command: Option<&str>) -> Result<i32, Failure> {
            self.calls.borrow_mut().push(format!(
                "ssh {} | {}",
                options.join(" "),
                remote_command.unwrap_or("<none>")
            ));
            Ok(self.install)
        }
        fn scp(&self, args: &[&str]) -> Result<i32, Failure> {
            self.calls
                .borrow_mut()
                .push(format!("scp {}", args.join(" ")));
            match &self.copy {
                Copy::CannotStart => Err(step_failed(
                    "agentspace: AGENTSPACE_SCP_CMD names x, which cannot be run.",
                )),
                Copy::Exits(code, served) => {
                    if let (0, Some(bytes)) = (code, served) {
                        std::fs::write(args.last().unwrap(), bytes).unwrap();
                    }
                    Ok(*code)
                }
            }
        }
    }

    /// The `linux/arm64` seam's sync row.
    fn linux_rows() -> agentspace_operator_api::SyncPlan {
        use agentspace_operator_api::HostPlatform;
        agentspace_platforms::LINUX_ARM64.sync_plan().unwrap()
    }

    /// What one staged install did with the resync's hook (or without it, when `hooked` is false):
    /// the log's lines without their times, its `resync done` or `resync failed` last; the ssh and
    /// scp calls; and whether the local copy was there after it.
    struct ReadBack {
        lines: Vec<String>,
        calls: Vec<String>,
        copy_left: bool,
        copy: PathBuf,
    }

    /// Runs `sync`'s step 5 over `remote` with `rows`, as a resync runs it when `hooked`, with the
    /// local copy in a throwaway host folder, `stale` written there first when given; then logs
    /// the step's end as the resync does.
    fn read_back_with(
        name: &str,
        remote: &ReadBackRemote,
        rows: &agentspace_operator_api::SyncPlan,
        hooked: bool,
        stale: Option<&[u8]>,
    ) -> ReadBack {
        let dir = Scratch::new(name);
        let path = dir.path().join("provision.log");
        let log = open_log(&path).unwrap();
        let copy = path.with_file_name("install-warnings");
        if let Some(stale) = stale {
            std::fs::write(&copy, stale).unwrap();
        }
        let line = |line: &[u8]| log_install_warning(&log, line);
        let unread = || log_unread_warnings(&log);
        let watch = crate::syncing::InstallWatch {
            copy: &copy,
            line: &line,
            unread: &unread,
        };
        let outcome =
            crate::syncing::install_step(remote, RB_ALIAS, rows, hooked.then_some(&watch));
        log_resync_end(&log, outcome);
        drop(log);
        let lines = std::fs::read_to_string(&path)
            .unwrap()
            .lines()
            .map(said)
            .collect();
        ReadBack {
            lines,
            calls: remote.calls.borrow().clone(),
            copy_left: copy.exists(),
            copy,
        }
    }

    /// [`read_back_with`] on `linux/arm64`, hooked, with no stale copy.
    fn read_back(name: &str, remote: &ReadBackRemote) -> ReadBack {
        read_back_with(name, remote, &linux_rows(), true, None)
    }

    /// The install's ssh, as [`ReadBackRemote`] records it.
    fn install_call(rows: &agentspace_operator_api::SyncPlan) -> String {
        format!(
            "ssh -o ClearAllForwardings=yes {RB_ALIAS} | {}",
            rows.install_command
        )
    }

    /// D138 S1, ruled a third time for #0350: each `install.sh: warning: ` line of the copied file
    /// is logged as `resync warning reason=<the rest>`, in file order, before `resync done`; a line
    /// that is not one, one holding the prefix further along, another `install.sh:` prefix and the
    /// prefix with no space after it included, is not logged; and the local copy is gone after.
    /// (plants rb-none, rb-all-lines, rb-copy-kept, resync-swap-not-logged)
    #[test]
    fn the_copied_warnings_are_logged_in_file_order_and_other_lines_are_not() {
        let file = format!(
            "{SWAP_WARNING}\nReading package lists...\nnote: {SWAP_WARNING}\ninstall.sh: error: it broke\n  install.sh: warning: indented\ninstall.sh: warning:no space\n\n{CW_WARNING}\n"
        );
        let got = read_back("rb-order", &ReadBackRemote::serving(file.as_bytes()));
        assert_eq!(
            got.lines,
            [
                format!("resync warning reason={SWAP_REASON}"),
                format!("resync warning reason={CW_REASON}"),
                "resync done".to_string(),
            ]
        );
        assert!(
            !got.copy_left,
            "The local copy MUST be removed after it is read"
        );
    }

    /// P6: after the install's ssh, exactly one scp, `-o ClearAllForwardings=yes -q
    /// <alias>:/var/lib/agentspace/install-warnings <the local copy's full path>`, and nothing
    /// else; the copy is `install-warnings` beside the host's `provision.log`. (plant rb-none)
    #[test]
    fn the_read_back_is_one_scp_with_exactly_its_arguments_after_the_install() {
        let rows = linux_rows();
        let got = read_back("rb-args", &ReadBackRemote::serving(b""));
        assert_eq!(
            got.calls,
            [
                install_call(&rows),
                format!(
                    "scp -o ClearAllForwardings=yes -q {RB_ALIAS}:/var/lib/agentspace/install-warnings {}",
                    got.copy.display()
                ),
            ]
        );
        assert!(got.copy.is_absolute());
        assert_eq!(got.lines, ["resync done"]);
    }

    /// P7: an scp that exits 1 logs the one unread line, before `resync done`, and nothing else;
    /// the step does not fail. (plants rb-none, rb-unread-silent)
    #[test]
    fn a_failed_copy_logs_the_one_unread_line_and_the_resync_is_done() {
        let got = read_back("rb-scp-1", &ReadBackRemote::new(0, Copy::Exits(1, None)));
        assert_eq!(got.lines, [UNREAD_LINE, "resync done"]);
        assert_eq!(got.calls.len(), 2);
        assert!(!got.copy_left);
    }

    /// P7: an scp that cannot be started is a failed copy too. (plants rb-none, rb-unread-silent)
    #[test]
    fn an_scp_that_cannot_start_logs_the_one_unread_line() {
        let got = read_back("rb-scp-start", &ReadBackRemote::new(0, Copy::CannotStart));
        assert_eq!(got.lines, [UNREAD_LINE, "resync done"]);
    }

    /// P7: an scp that exits 0 but leaves no copy to read logs the one unread line.
    /// (plants rb-none, rb-unread-silent)
    #[test]
    fn a_copy_that_cannot_be_read_logs_the_one_unread_line() {
        let got = read_back("rb-no-copy", &ReadBackRemote::new(0, Copy::Exits(0, None)));
        assert_eq!(got.lines, [UNREAD_LINE, "resync done"]);
    }

    /// P6: a local copy left by an earlier run is removed before the scp, so it is never read as
    /// this run's, and the copy is gone after. (plants rb-none, rb-unread-silent, rb-stale-read)
    #[test]
    fn a_stale_local_copy_is_removed_before_the_copy_and_never_read() {
        let stale = format!("{SWAP_WARNING}\n");
        let got = read_back_with(
            "rb-stale",
            &ReadBackRemote::new(0, Copy::Exits(0, None)),
            &linux_rows(),
            true,
            Some(stale.as_bytes()),
        );
        assert_eq!(got.lines, [UNREAD_LINE, "resync done"]);
        assert!(!got.copy_left, "The local copy MUST NOT be left");
    }

    /// P5: a failed install copies nothing back: `resync failed`, and no scp.
    /// (plant rb-after-failed-install)
    #[test]
    fn a_failed_install_copies_nothing_back() {
        let rows = linux_rows();
        let got = read_back(
            "rb-install-1",
            &ReadBackRemote::new(
                1,
                Copy::Exits(0, Some(format!("{SWAP_WARNING}\n").into_bytes())),
            ),
        );
        assert_eq!(got.calls, [install_call(&rows)]);
        assert_eq!(
            got.lines,
            ["resync failed reason=Install on the instance failed."]
        );
    }

    /// The Windows warning a failed gh or git step prints (#0551), as install.ps1 writes it.
    const GH_REASON: &str = "git was not set to ask gh for github.com's credentials: git config exited 3 (no); git may not use the project's GitHub token, the host is usable, and the next sync tries again";

    /// P4, P5, from v1.15 on `windows/amd64` too (#0551): its resync copies install.ps1's warnings
    /// file back with one scp and logs each `install.ps1: warning: ` line, and no other
    /// `install.ps1:` line. (plants wi-no-path, wi-no-prefix)
    #[test]
    fn windows_amd64s_resync_copies_its_warnings_back_and_logs_them() {
        let rows = agentspace_platforms::for_platform("windows/amd64")
            .unwrap()
            .sync_plan()
            .unwrap();
        let file = format!(
            "install.ps1: warning: {GH_REASON}\ninstall.ps1: agentspace_ca.pub is missing\nnote: install.ps1: warning: {GH_REASON}\n"
        );
        let got = read_back_with(
            "rb-windows",
            &ReadBackRemote::serving(file.as_bytes()),
            &rows,
            true,
            None,
        );
        assert_eq!(
            got.calls,
            [
                install_call(&rows),
                format!(
                    "scp -o ClearAllForwardings=yes -q {RB_ALIAS}:C:/ProgramData/agentspace/install-warnings {}",
                    got.copy.display()
                ),
            ]
        );
        assert_eq!(
            got.lines,
            [
                format!("resync warning reason={GH_REASON}"),
                "resync done".to_string(),
            ]
        );
    }

    /// P4, P5: a platform whose install keeps no warnings file copies nothing back and logs no
    /// warning.
    #[test]
    fn a_platform_with_no_warnings_file_copies_nothing_back() {
        let mut rows = linux_rows();
        rows.install_warnings_path = None;
        let got = read_back_with(
            "rb-no-file",
            &ReadBackRemote::serving(format!("{SWAP_WARNING}\n").as_bytes()),
            &rows,
            true,
            None,
        );
        assert_eq!(got.calls, [install_call(&rows)]);
        assert_eq!(got.lines, ["resync done"]);
    }

    /// P5: an install given no hook (step 6's `sync`, `sync`, `sync -All`, `deploy`) copies nothing
    /// back.
    #[test]
    fn an_install_without_the_resyncs_hook_copies_nothing_back() {
        let rows = linux_rows();
        let got = read_back_with(
            "rb-unhooked",
            &ReadBackRemote::serving(format!("{SWAP_WARNING}\n").as_bytes()),
            &rows,
            false,
            None,
        );
        assert_eq!(got.calls, [install_call(&rows)]);
        assert_eq!(got.lines, ["resync done"]);
    }

    /// P6: the copy is split at each line feed, a carriage return before one dropped, and a last
    /// line with no line feed kept; an empty file has no line. (plant rb-cr-kept)
    #[test]
    fn the_copied_file_is_split_into_lines_as_pinned() {
        use crate::syncing::warning_file_lines;
        let none: [&[u8]; 0] = [];
        assert_eq!(warning_file_lines(b""), none);
        assert_eq!(warning_file_lines(b"a\n"), [b"a" as &[u8]]);
        assert_eq!(
            warning_file_lines(b"a\r\nb\n\nc"),
            [b"a" as &[u8], b"b", b"", b"c"]
        );
        assert_eq!(warning_file_lines(b"\n"), [b"" as &[u8]]);
        assert_eq!(warning_file_lines(b"x\ry\n"), [b"x\ry" as &[u8]]);
        assert_eq!(warning_file_lines(b"z\r"), [b"z\r" as &[u8]]);
    }

    /// Bytes that are not UTF-8 are read, a CRLF line is one line, and a last warning with no line
    /// feed is logged. (plants rb-none, rb-all-lines, resync-swap-not-logged, rb-cr-kept)
    #[test]
    fn non_utf8_bytes_crlf_and_an_unterminated_last_warning_are_read() {
        let mut file = b"caf\xe9 \xff\xfe\r\n".to_vec();
        file.extend_from_slice(b"install.sh: warning: the swap file is not as pinned: no room\r\n");
        file.extend_from_slice(b"install.sh: warning: last");
        let got = read_back("rb-bytes", &ReadBackRemote::serving(&file));
        assert_eq!(
            got.lines,
            [
                "resync warning reason=the swap file is not as pinned: no room",
                "resync warning reason=last",
                "resync done",
            ]
        );
    }

    /// An install warning's text is masked as every reason is: a control character is written `?`.
    /// (plants rb-none, resync-swap-not-logged)
    #[test]
    fn an_install_warning_with_control_characters_is_masked_as_every_reason_is() {
        let got = read_back(
            "rb-mask",
            &ReadBackRemote::serving(b"install.sh: warning: a\x07b\x1b[0m\n"),
        );
        assert_eq!(got.lines, ["resync warning reason=a?b?[0m", "resync done"]);
    }

    /// A `swimcoach` lease for step 9's lease state file, in the throwaway home's state folder.
    fn box_lease(n: u32, state: &str, size: &str) -> agentspace_state::Record {
        let ready = state == "ready";
        agentspace_state::Record {
            sized_for: None,
            plan: None,
            plan_source: None,
            touched_at: None,
            resident: false,
            gpu: None,
            class: None,
            memory_gib: None,
            disks: Vec::new(),
            label: None,
            id: format!("8d41b6a2-0c3e-4f57-a1d9-2e6b7c8f90{n:02x}"),
            project: BOX_PROJECT.to_string(),
            state: state.to_string(),
            platform: "linux/arm64".to_string(),
            profile: "agent-linux".to_string(),
            size: size.to_string(),
            ttl_seconds: 3600,
            created_at: "2026-11-24T10:00:00Z".to_string(),
            expires_at: ready.then(|| "2099-01-01T00:00:00Z".to_string()),
            released_at: None,
            ssh: ready.then(|| agentspace_state::Ssh {
                host_alias: "agentspace-swimcoach-8d41b6a2".to_string(),
                user: "ubuntu".to_string(),
            }),
            reasons: None,
            driver: Some("ec2".to_string()),
        }
    }

    /// Step 9 and its end, run over swimcoach's record in a throwaway home after a run's start, with
    /// `leases` in its lease state file and `instance_type` as the type step 4 recorded. Returns
    /// the record's `last_success_at`, step 9's log lines without their times, and the warnings.
    fn step_9(
        name: &str,
        instance_type: Option<&str>,
        leases: Vec<agentspace_state::Record>,
    ) -> (Option<String>, Vec<String>, Vec<String>) {
        let dir = Scratch::new(name);
        let ctx = crate::tests::ctx_in(dir.path());
        let home = full_home(&ctx);
        legacy(&home);
        agentspace_hosts::set_last_success_at(&home, BOX_PROJECT, "2026-01-01T00:00:00Z").unwrap();
        assert!(
            record_start(
                &home,
                BOX_PROJECT,
                &agentspace_state::format_time(agentspace_state::now())
            )
            .unwrap()
        );
        agentspace_hosts::set_instance_type(&home, BOX_PROJECT, instance_type).unwrap();
        let state = home.join(".agentspace");
        let bytes = agentspace_state::serialize(&agentspace_state::StateFile { leases }).unwrap();
        std::fs::write(state.join("leases.json"), bytes).unwrap();
        let path = dir.path().join("provision.log");
        let log = open_log(&path).unwrap();
        let say = Warnings::default();
        place_and_record(&ctx, &no_env, &home, BOX_PROJECT, &say, &NoCall, &log);
        drop(log);
        let hosts = read_hosts(&home).unwrap();
        let record = agentspace_hosts::host_for(&hosts, BOX_PROJECT)
            .unwrap()
            .clone();
        if let Some(success) = &record.last_success_at {
            let success = agentspace_state::parse_time(success).unwrap();
            let attempt =
                agentspace_state::parse_time(record.last_attempt_at.as_deref().unwrap()).unwrap();
            assert!(success >= attempt, "A success is at or after its attempt");
        }
        let lines = std::fs::read_to_string(&path)
            .unwrap()
            .lines()
            .map(said)
            .collect();
        (record.last_success_at, lines, say.0.into_inner())
    }

    #[test]
    fn step_9_records_a_success_when_every_pending_lease_was_placed_or_answered() {
        // Nothing to place.
        let (success, lines, warnings) = step_9("success-none", Some("m9g.xlarge"), vec![]);
        assert!(success.is_some(), "{lines:?}");
        assert_eq!(lines, ["place done placed=0"], "A success adds no line");
        assert!(warnings.is_empty());
        // A lease answered `unsatisfiable`, since a live `ready` lease holds the smaller host.
        let (success, lines, _) = step_9(
            "success-refused",
            Some("m9g.xlarge"),
            vec![box_lease(1, "ready", "m"), box_lease(2, "pending", "l")],
        );
        assert!(success.is_some(), "{lines:?}");
        assert!(lines[1].starts_with("place refused lease="), "{lines:?}");
    }

    /// D183 Z2 in a run: a creation with no zone answers `unsatisfiable` each pending lease whose
    /// type no zone offers, one `place refused` line each, then ends `deploy failed` with the
    /// operator's message; a lease whose type is offered stays `pending`. A record that was not
    /// `ready` is recorded `failed`, as for every deploy failure.
    #[test]
    fn a_creation_with_no_zone_refuses_the_unoffered_leases_then_fails_the_deploy() {
        let dir = Scratch::new("no-zone");
        let ctx = crate::tests::ctx_in(dir.path());
        let home = full_home(&ctx);
        legacy(&home);
        let key = HostKey::linux_arm64(BOX_PROJECT);
        // A host being made: `creating`, which a failure records `failed`.
        deploy::change_record(&home, &key, |r| {
            r.state = HostState::Creating;
            true
        })
        .unwrap();
        let state = home.join(".agentspace");
        let leases = vec![
            box_lease(1, "pending", "l"),
            box_lease(2, "pending", "s"),
            box_lease(3, "pending", "xl"),
        ];
        let bytes = agentspace_state::serialize(&agentspace_state::StateFile { leases }).unwrap();
        std::fs::write(state.join("leases.json"), bytes).unwrap();
        let path = dir.path().join("provision.log");
        let log = open_log(&path).unwrap();
        let no_zone = crate::zone::NoZone {
            region: "us-east-1".to_string(),
            instance_type: "m9g.4xlarge".to_string(),
            offered: ["c9g.large", "m9g.large", "m9g.xlarge"]
                .map(str::to_string)
                .to_vec(),
        };
        let at = Failing {
            key: &key,
            home: &home,
            was_ready: false,
            log: &log,
            aws: &Events::none(),
            say: &Unheard,
        };
        let f = deploy_failed(
            &ctx,
            &no_env,
            &at,
            Some("type=m9g.4xlarge"),
            Creation::NoZone(no_zone),
        );
        drop(log);
        assert_eq!(
            f.message,
            "agentspace: No zone of region 'us-east-1' offers instance type 'm9g.4xlarge'; no stack was made."
        );
        let lines: Vec<String> = std::fs::read_to_string(&path)
            .unwrap()
            .lines()
            .map(said)
            .collect();
        assert_eq!(
            lines,
            [
                format!("place refused lease={}", box_lease(1, "pending", "l").id),
                format!("place refused lease={}", box_lease(3, "pending", "xl").id),
                "deploy failed type=m9g.4xlarge reason=No zone of region 'us-east-1' offers instance type 'm9g.4xlarge'; no stack was made.".to_string(),
            ]
        );
        let after = agentspace_state::read(&state).unwrap().leases;
        let states: Vec<&str> = after.iter().map(|r| r.state.as_str()).collect();
        assert_eq!(states, ["unsatisfiable", "pending", "unsatisfiable"]);
        assert_eq!(
            after[0].reasons.as_ref().unwrap()[0].message,
            "No capacity for project 'swimcoach' at size 'l': no zone of agentspace's current region offers it."
        );
        // The record was `creating`: it is now `failed`.
        let hosts = read_hosts(&home).unwrap();
        assert_eq!(
            agentspace_hosts::host_for(&hosts, BOX_PROJECT)
                .unwrap()
                .state,
            HostState::Failed
        );
    }

    /// A [`Say`] that keeps nothing.
    struct Unheard;

    impl Say for Unheard {
        fn mode(&self) -> Mode {
            Mode::Person
        }
        fn progress(&self, _: &str, _: Option<CallerLine>) {}
        fn warning(&self, _: &str) {}
        fn detail(&self, _: &str) {}
    }

    /// An `aws` that no part under test may call: where no lease becomes `ready`, no host is named.
    struct NoCall;

    impl Aws for NoCall {
        fn call(
            &self,
            call: &agentspace_operator_api::Call,
        ) -> Result<serde_json::Value, agentspace_operator_api::AwsError> {
            panic!("No call was expected: {} {}", call.service, call.operation);
        }
    }

    /// The placing step names its host when it made a lease `ready`, and only then (D210 Y4): not when it
    /// placed none, answered or left every one, or failed as a whole. A whole run that places a lease
    /// needs a certificate authority, so it is checked in tests/provision_success.rs, on Windows.
    #[test]
    fn placing_names_the_host_only_when_a_lease_became_ready() {
        let placed = |placed| {
            Ok(PendingPlaced {
                placed,
                unplaced: Vec::new(),
                stable_alias: None,
                waiting: Vec::new(),
            })
        };
        let failed = Err(Failure {
            message: "agentspace: No.".to_string(),
            caller: agentspace_operator_api::CallerFailure::Same,
        });
        for (what, result, named) in [
            ("One lease", placed(1), true),
            ("Three leases", placed(3), true),
            ("None", placed(0), false),
            ("Failed", failed, false),
        ] {
            for answer in [
                Ok(serde_json::Value::Null),
                Err(agentspace_operator_api::AwsError::Failed("No.".to_string())),
            ] {
                let dir = Scratch::new("name-placed");
                let ctx = crate::tests::ctx_in(dir.path());
                let home = full_home(&ctx);
                legacy(&home);
                agentspace_hosts::set_instance(
                    &home,
                    BOX_PROJECT,
                    Some("i-1234567890abcdef0"),
                    Some("m9g.xlarge"),
                )
                .unwrap();
                let path = dir.path().join("provision.log");
                let log = open_log(&path).unwrap();
                let say = Warnings::default();
                let fails = answer.is_err();
                let aws = Events {
                    answer,
                    calls: std::cell::RefCell::default(),
                };
                let key = HostKey::linux_arm64(BOX_PROJECT);
                name_placed(&ctx, &no_env, &key, &say, &aws, &log, &result);
                drop(log);
                let calls = aws.calls.into_inner();
                assert_eq!(calls.len(), usize::from(named), "{what}: {calls:?}");
                assert!(calls.iter().all(|c| c.contains("create-tags")), "{calls:?}");
                let lines: Vec<String> = std::fs::read_to_string(&path)
                    .unwrap()
                    .lines()
                    .map(said)
                    .collect();
                let warnings = say.0.into_inner();
                if named && fails {
                    assert_eq!(lines, ["name failed reason=AWS refused the call"], "{what}");
                    assert_eq!(warnings.len(), 1, "{what}");
                } else {
                    assert!(lines.is_empty() && warnings.is_empty(), "{what}: {lines:?}");
                }
            }
        }
    }

    /// D210 Y9: a run that made a lease `ready` names the host by what the leases say then, its label, a
    /// ticket or a keyword, or the number without one. Leases that cannot be read leave the `Name`.
    #[test]
    fn a_run_names_the_host_by_the_label_of_the_lease_it_placed() {
        for (label, tag) in [
            (Some("#0553"), Some("#0553")),
            (Some("security_test"), Some("security_test")),
            (None, Some("host-001")),
            (Some("not a label"), None),
        ] {
            let dir = Scratch::new("name-label");
            let ctx = crate::tests::ctx_in(dir.path());
            let home = full_home(&ctx);
            legacy(&home);
            agentspace_hosts::set_instance(
                &home,
                BOX_PROJECT,
                Some("i-1234567890abcdef0"),
                Some("m9g.xlarge"),
            )
            .unwrap();
            let folder = home.join(".agentspace");
            std::fs::write(
                folder.join("projects.json"),
                r#"{"version":0,"projects":[{"name":"swimcoach","approved":"2026-11-20"}]}"#,
            )
            .unwrap();
            // The state folder of the run's own variable, which is not the home's.
            let state = dir.path().join("elsewhere");
            std::fs::create_dir_all(&state).unwrap();
            let mut lease = box_lease(1, "ready", "m");
            lease.label = Some("#0001".to_string());
            let bytes = agentspace_state::serialize(&agentspace_state::StateFile {
                leases: vec![lease],
            })
            .unwrap();
            let text = String::from_utf8(bytes).unwrap().replace(
                "\"label\":\"#0001\",",
                &label.map_or(String::new(), |l| format!("\"label\":\"{l}\",")),
            );
            std::fs::write(state.join("leases.json"), text).unwrap();
            let env = |name: &str| {
                (name == "AGENTSPACE_STATE_DIR").then(|| state.clone().into_os_string())
            };
            let log = open_log(&dir.path().join("provision.log")).unwrap();
            let aws = Args::default();
            let placed = Ok(PendingPlaced {
                placed: 1,
                unplaced: Vec::new(),
                stable_alias: None,
                waiting: Vec::new(),
            });
            let (key, say) = (HostKey::linux_arm64(BOX_PROJECT), Warnings::default());
            name_placed(&ctx, &env, &key, &say, &aws, &log, &placed);
            let mut want = vec!["--resources", "i-1234567890abcdef0", "--tags"];
            let name = tag.map(|last| {
                format!("Key=Name,Value=agentspace - project: swimcoach - Linux/arm64 - {last}")
            });
            want.extend(name.as_deref());
            want.push("Key=agentspace,Value=true");
            assert_eq!(aws.0.into_inner(), [want], "{label:?}");
            assert!(say.0.into_inner().is_empty(), "{label:?}");
        }
    }

    /// An `aws` whose every call works, and which records each one's arguments, each whole.
    #[derive(Default)]
    struct Args(std::cell::RefCell<Vec<Vec<String>>>);

    impl Aws for Args {
        fn call(
            &self,
            call: &agentspace_operator_api::Call,
        ) -> Result<serde_json::Value, agentspace_operator_api::AwsError> {
            let args = call.args.iter().map(|a| (*a).to_string()).collect();
            self.0.borrow_mut().push(args);
            Ok(serde_json::Value::Null)
        }
    }

    /// An `aws` that answers every call with `answer` and records each.
    struct Events {
        answer: Result<serde_json::Value, agentspace_operator_api::AwsError>,
        calls: std::cell::RefCell<Vec<String>>,
    }

    impl Events {
        /// One whose every call fails, so no reason is read.
        fn none() -> Events {
            Events::answering(Err(agentspace_operator_api::AwsError::Failed(
                "No events".to_string(),
            )))
        }

        fn answering(
            answer: Result<serde_json::Value, agentspace_operator_api::AwsError>,
        ) -> Events {
            Events {
                answer,
                calls: Default::default(),
            }
        }
    }

    impl Aws for Events {
        fn call(
            &self,
            call: &agentspace_operator_api::Call,
        ) -> Result<serde_json::Value, agentspace_operator_api::AwsError> {
            self.calls.borrow_mut().push(format!(
                "{} {} {}",
                call.service, call.operation, call.region
            ));
            self.answer.clone()
        }
    }

    /// Step 4's end for a refused `cloudformation deploy` call (D193 X6): AWS's reason is read in
    /// the region the deploy acted in and written just before `deploy failed`, whose line, and the
    /// failure the run ends with, are as before. No reason writes no line, and a failure that was
    /// not the call's own makes no read.
    #[test]
    fn a_refused_deploy_logs_awss_reason_just_before_the_failure() {
        let dir = Scratch::new("deploy-reason");
        let ctx = crate::tests::ctx_in(dir.path());
        let home = full_home(&ctx);
        legacy(&home);
        let key = HostKey::linux_arm64(BOX_PROJECT);
        let failed =
            step_failed("agentspace: Stack deploy failed; see the stack events in the console.");
        let refused = || {
            Creation::Deploy(Box::new(FailedDeploy {
                failure: failed.clone(),
                text: "boom".to_string(),
                started: std::time::SystemTime::now(),
                attempt: Attempt {
                    region: "us-east-1".to_string(),
                    stack: "agentspace-host-example".to_string(),
                    instance_type: Some("m9g.8xlarge".to_string()),
                    creation: None,
                    overrides: None,
                },
            }))
        };
        let events = |reason: &str| {
            let after = agentspace_state::format_time(agentspace_state::now() + 600);
            serde_json::json!({"StackEvents": [
                {"ResourceStatus": "UPDATE_FAILED", "ResourceStatusReason": reason},
                {"ResourceStatus": "UPDATE_IN_PROGRESS", "ResourceType": "AWS::CloudFormation::Stack",
                 "StackId": "made-up", "PhysicalResourceId": "made-up", "Timestamp": after},
            ]})
        };
        let run = |name: &str, aws: &Events, failed: Creation| -> (Failure, Vec<String>) {
            let path = dir.path().join(format!("{name}.log"));
            let log = open_log(&path).unwrap();
            let at = Failing {
                key: &key,
                home: &home,
                was_ready: true,
                log: &log,
                aws,
                say: &Unheard,
            };
            let again = |_: Attempt| panic!("An update is not made again");
            let (f, cause) =
                end_deploy(&ctx, &no_env, &at, Some("m9g.8xlarge"), Err(failed), &again)
                    .unwrap_err();
            assert_eq!(cause, SetupCause::Deploy);
            drop(log);
            let lines = std::fs::read_to_string(&path)
                .unwrap()
                .lines()
                .map(said)
                .collect();
            (f, lines)
        };
        let failed_line = "deploy failed type=m9g.8xlarge reason=Stack deploy failed; see the stack events in the console.";

        let aws = Events::answering(Ok(events("Too many\r\nvCPUs.")));
        let (f, lines) = run("read", &aws, refused());
        assert_eq!(f, failed);
        assert_eq!(lines, ["deploy aws reason=Too many??vCPUs.", failed_line]);
        assert_eq!(
            *aws.calls.borrow(),
            ["cloudformation describe-stack-events us-east-1"]
        );

        // The read fails: the failure's line alone.
        let aws = Events::none();
        let (f, lines) = run("unread", &aws, refused());
        assert_eq!(f, failed);
        assert_eq!(lines, [failed_line]);
        assert_eq!(aws.calls.borrow().len(), 1);

        // A failure that is not the deploy call's own refusal reads nothing.
        let aws = Events::answering(Ok(events("Not read")));
        let (_, lines) = run("other", &aws, Creation::Failed(failed.clone()));
        assert_eq!(lines, [failed_line]);
        assert!(aws.calls.borrow().is_empty());
    }

    /// Any other deploy failure refuses nothing and logs as before v1.11; a whole refusal call that
    /// fails is one `place failed` line before the deploy's.
    #[test]
    fn another_deploy_failure_refuses_nothing_and_a_failed_refusal_is_logged() {
        let dir = Scratch::new("no-zone-other");
        let ctx = crate::tests::ctx_in(dir.path());
        let home = full_home(&ctx);
        legacy(&home);
        let key = HostKey::linux_arm64(BOX_PROJECT);
        let state = home.join(".agentspace");
        let leases = vec![box_lease(1, "pending", "l")];
        let bytes = agentspace_state::serialize(&agentspace_state::StateFile { leases }).unwrap();
        std::fs::write(state.join("leases.json"), &bytes).unwrap();
        let path = dir.path().join("provision.log");
        let log = open_log(&path).unwrap();
        let at = Failing {
            key: &key,
            home: &home,
            was_ready: true,
            log: &log,
            aws: &Events::none(),
            say: &Unheard,
        };
        let failed =
            step_failed("agentspace: Stack deploy failed; see the stack events in the console.");
        let f = deploy_failed(&ctx, &no_env, &at, None, Creation::Failed(failed.clone()));
        assert_eq!(f, failed);
        assert_eq!(std::fs::read(state.join("leases.json")).unwrap(), bytes);
        // A lease state file that cannot be read: the refusal fails as a whole.
        std::fs::write(state.join("leases.json"), b"{").unwrap();
        let no_zone = crate::zone::NoZone {
            region: "us-east-2".to_string(),
            instance_type: "m9g.xlarge".to_string(),
            offered: Vec::new(),
        };
        deploy_failed(&ctx, &no_env, &at, None, Creation::NoZone(no_zone));
        drop(log);
        let lines: Vec<String> = std::fs::read_to_string(&path)
            .unwrap()
            .lines()
            .map(said)
            .collect();
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert_eq!(
            lines[0],
            "deploy failed reason=Stack deploy failed; see the stack events in the console."
        );
        assert!(
            lines[1].starts_with("place failed reason=The lease records could not be read: "),
            "{lines:?}"
        );
        assert_eq!(
            lines[2],
            "deploy failed reason=No zone of region 'us-east-2' offers instance type 'm9g.xlarge'; no stack was made."
        );
        assert_eq!(std::fs::read(state.join("leases.json")).unwrap(), b"{");
        // A record that was `ready` as the run began stays `ready`.
        let hosts = read_hosts(&home).unwrap();
        assert_eq!(
            agentspace_hosts::host_for(&hosts, BOX_PROJECT)
                .unwrap()
                .state,
            HostState::Ready
        );
    }

    #[test]
    fn step_9_records_no_success_when_a_lease_failed_or_was_left() {
        // A lease the host meets, with no CA to issue it: `place failed lease=<id>`.
        let (success, lines, _) = step_9(
            "failed-lease",
            Some("m9g.xlarge"),
            vec![box_lease(1, "pending", "m")],
        );
        assert!(
            lines.iter().any(|l| l.starts_with("place failed lease=")),
            "{lines:?}"
        );
        assert_eq!(success, None, "{lines:?}");
        // A host of no known type: the lease is left for the next run.
        let (success, lines, _) = step_9("left-lease", None, vec![box_lease(1, "pending", "m")]);
        assert!(
            lines.iter().any(|l| l.starts_with("place left lease=")),
            "{lines:?}"
        );
        assert_eq!(success, None, "{lines:?}");
    }

    /// A fingerprint of every part's form, as a full run computes at its start.
    fn full_print() -> Fingerprint {
        Fingerprint {
            system: "1".repeat(64),
            ca: format!("SHA256:{}", "B".repeat(43)),
            claude_md: "absent".to_string(),
            localswim: "absent".to_string(),
            operator: "2".repeat(64),
        }
    }

    /// A full run's step 9 and its end over swimcoach's record, after a run's start that found it
    /// holding an older full run, with `leases` in its lease state file, the fingerprint
    /// `now_print` computed at the run's start and `resynced` its resync's outcome. Returns the
    /// record and step 9's log lines without their times.
    fn full_end(
        name: &str,
        leases: Vec<agentspace_state::Record>,
        now_print: Result<Fingerprint, NoFingerprint>,
        resynced: bool,
    ) -> (Host, Vec<String>) {
        let dir = Scratch::new(name);
        let ctx = crate::tests::ctx_in(dir.path());
        let home = full_home(&ctx);
        legacy(&home);
        let mut older = full_print();
        older.system = "3".repeat(64);
        agentspace_hosts::set_full_run_keyed(
            &home,
            &HostKey::linux_arm64(BOX_PROJECT),
            "2026-01-01T00:00:00Z",
            &older,
        )
        .unwrap();
        assert!(
            record_start(
                &home,
                BOX_PROJECT,
                &agentspace_state::format_time(agentspace_state::now())
            )
            .unwrap()
        );
        // Step 4.2 removed both, as a full run's does.
        crate::registry::remove_full_run_keyed(&home, &HostKey::linux_arm64(BOX_PROJECT), true)
            .unwrap();
        agentspace_hosts::set_instance_type(&home, BOX_PROJECT, Some("m9g.xlarge")).unwrap();
        let state = home.join(".agentspace");
        let bytes = agentspace_state::serialize(&agentspace_state::StateFile { leases }).unwrap();
        std::fs::write(state.join("leases.json"), bytes).unwrap();
        let path = dir.path().join("provision.log");
        let log = open_log(&path).unwrap();
        let (key, say) = (HostKey::linux_arm64(BOX_PROJECT), Warnings::default());
        lease_disks::tests::with_no_host(&key, &say, &NoCall, |on| {
            finish_full_run(&ctx, &no_env, &home, on, &log, &now_print, resynced)
        });
        drop(log);
        let hosts = read_hosts(&home).unwrap();
        let record = agentspace_hosts::host_for(&hosts, BOX_PROJECT)
            .unwrap()
            .clone();
        let lines = std::fs::read_to_string(&path)
            .unwrap()
            .lines()
            .map(said)
            .collect();
        (record, lines)
    }

    /// Step 3 removes the success alone: a run's start keeps the full run and its fingerprint,
    /// which only step 4.2 removes (D162 Q2). A failure and step 8 keep them too.
    #[test]
    fn a_runs_start_its_failure_and_step_8_keep_the_full_run_as_read() {
        let dir = Scratch::new("provision-start-keeps-full-run");
        let home = dir.path().to_path_buf();
        legacy(&home);
        let key = HostKey::linux_arm64(BOX_PROJECT);
        agentspace_hosts::set_full_run_keyed(&home, &key, "2026-11-24T09:30:00Z", &full_print())
            .unwrap();
        assert!(record_start(&home, BOX_PROJECT, "2026-11-24T10:00:00Z").unwrap());
        let log = open_log(&home.join("log")).unwrap();
        record_failure(&home, BOX_PROJECT, true, &log);
        record_ready(&home, BOX_PROJECT, "i-1234567890abcdef0").unwrap();
        let hosts = read_hosts(&home).unwrap();
        let r = agentspace_hosts::host_for(&hosts, BOX_PROJECT).unwrap();
        assert_eq!(r.last_success_at, None);
        assert_eq!(r.full_run_at.as_deref(), Some("2026-11-24T09:30:00Z"));
        assert_eq!(r.fingerprint, Some(full_print()));
    }

    #[test]
    fn a_full_run_that_succeeded_and_resynced_records_its_fingerprint_with_its_success() {
        let (r, lines) = full_end("full-recorded", vec![], Ok(full_print()), true);
        assert_eq!(lines, ["place done placed=0"], "No line of its own");
        assert!(r.last_success_at.is_some());
        assert_eq!(
            r.full_run_at, r.last_success_at,
            "One time, the same string"
        );
        assert_eq!(
            r.fingerprint,
            Some(full_print()),
            "The run's start's, not the older one"
        );
    }

    /// The run's own chain from its resync to its end (`run_keyed`: `log_resync_end`'s answer is
    /// `finish_full_run`'s `resynced`; D162 Q2): a resync that fails is logged `resync failed`, and
    /// the full run that otherwise succeeded records its success alone, with neither `full_run_at`
    /// nor the fingerprint; one logged `resync done` records both. A whole run to its end cannot be
    /// made in the library's tests on Linux, whose sync needs `ssh-keygen.exe`; the Windows test
    /// `a_failed_resync_is_logged_and_the_host_is_still_recorded_ready` makes one.
    #[test]
    fn a_failed_resync_leaves_a_full_run_that_succeeded_with_neither_member() {
        let dir = Scratch::new("resync-end-chain");
        let path = dir.path().join("provision.log");
        let log = open_log(&path).unwrap();
        let failed = log_resync_end(
            &log,
            Err::<(), _>(step_failed("agentspace: Install on the instance failed.")),
        );
        let done = log_resync_end(&log, Ok::<(), Failure>(()));
        drop(log);
        let lines: Vec<String> = std::fs::read_to_string(&path)
            .unwrap()
            .lines()
            .map(said)
            .collect();
        assert_eq!(
            lines,
            [
                "resync failed reason=Install on the instance failed.",
                "resync done"
            ]
        );
        assert!(!failed && done);
        let (r, _) = full_end("resync-failed-end", vec![], Ok(full_print()), failed);
        assert!(r.last_success_at.is_some());
        assert_eq!((r.full_run_at, r.fingerprint), (None, None));
        let (r, _) = full_end("resync-done-end", vec![], Ok(full_print()), done);
        assert_eq!(r.full_run_at, r.last_success_at);
        assert_eq!(r.fingerprint, Some(full_print()));
    }

    #[test]
    fn a_full_run_records_no_fingerprint_without_a_resync_done_a_fingerprint_or_a_success() {
        // The resync failed: the success alone.
        let (r, _) = full_end("full-no-resync", vec![], Ok(full_print()), false);
        assert!(r.last_success_at.is_some());
        assert_eq!((r.full_run_at, r.fingerprint), (None, None));
        // No fingerprint could be made at the run's start.
        for why in [
            NoFingerprint::Uncommitted,
            NoFingerprint::Failed("agentspace: No git is on PATH.".to_string()),
        ] {
            let (r, _) = full_end("full-no-print", vec![], Err(why), true);
            assert!(r.last_success_at.is_some());
            assert_eq!((r.full_run_at, r.fingerprint), (None, None));
        }
        // The run did not succeed by D77: a lease failed.
        let (r, lines) = full_end(
            "full-not-succeeded",
            vec![box_lease(1, "pending", "m")],
            Ok(full_print()),
            true,
        );
        assert!(
            lines.iter().any(|l| l.starts_with("place failed lease=")),
            "{lines:?}"
        );
        assert_eq!(
            (r.last_success_at, r.full_run_at, r.fingerprint),
            (None, None, None)
        );
    }

    #[test]
    fn step_9_records_no_success_when_the_call_failed_as_a_whole() {
        // A lease state file that is not valid fails the call itself: `place failed reason=...`,
        // one warning, and still no success.
        let dir = Scratch::new("failed-call");
        let ctx = crate::tests::ctx_in(dir.path());
        let home = full_home(&ctx);
        legacy(&home);
        assert!(record_start(&home, BOX_PROJECT, "2026-11-24T10:00:00Z").unwrap());
        std::fs::write(home.join(".agentspace").join("leases.json"), "{").unwrap();
        let path = dir.path().join("provision.log");
        let log = open_log(&path).unwrap();
        let say = Warnings::default();
        place_and_record(&ctx, &no_env, &home, BOX_PROJECT, &say, &NoCall, &log);
        drop(log);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(" place failed reason="), "{text}");
        assert_eq!(say.0.borrow().len(), 1);
        let hosts = read_hosts(&home).unwrap();
        assert_eq!(
            agentspace_hosts::host_for(&hosts, BOX_PROJECT)
                .unwrap()
                .last_success_at,
            None
        );
    }

    #[test]
    fn a_held_run_lock_logs_one_line_and_fails() {
        let dir = Scratch::new("provision-lock");
        let home = dir.path().to_path_buf();
        let held = agentspace_hosts::try_run_lock(&home, "example")
            .unwrap()
            .unwrap();
        let log = open_log(&agentspace_hosts::host_log_path(&home, "example")).unwrap();
        let f = take_run_lock(&home, "example", &log).unwrap_err();
        assert_eq!(
            f.message,
            "agentspace: A provisioning run for 'example' is already running."
        );
        drop(held);
        let text =
            std::fs::read_to_string(agentspace_hosts::host_log_path(&home, "example")).unwrap();
        assert_eq!(text.lines().count(), 1);
        assert!(text.ends_with(
            " run failed reason=A provisioning run for 'example' is already running.\n"
        ));
        assert!(!agentspace_hosts::hosts_path(&home).exists());
        assert_eq!(note_cause(&home, &HostKey::linux_arm64("example")), None);
    }
}
