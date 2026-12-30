//! The read of when the AWS sign-in ends, and the line that says it in time (docs/keeper.md, The
//! sign-in's end; D215 E1 to E3; D216 P7).
//!
//! RFC 2119 keywords in this file's comments, and the capitals are load-bearing.
//!
//! **A keeper reads it at most once in 24 hours**, beside the loop, on a thread of its own, so a
//! read never holds a pass, a look, a wait, the guard's start, a holder or the proof-of-life
//! check, and none of them holds it. The loop only calls [`SignInChecks::start`], just before each
//! pass, and [`SignInChecks::end`] when it ends; a one-pass run does neither.
//!
//! **The calls, in order**, all through the keeper's [`IdleRunner`], with one limit over all of
//! them ([`BOUND`]):
//! 1. `aws configure get source_profile --profile agentspace-stacks`, and the same for
//!    `agentspace-run-command` when the first names none.
//! 2. `aws configure get region`, with `--profile` and that source profile when there is one.
//! 3. `aws signin list-sessions --region <region> --output json`, with no `--profile` (D216 P7).
//!
//! **Only an entry whose `status` is exactly `ACTIVE` counts** (D216 P7 as changed, 2026-12-27),
//! and the newest sign-in is the one of those with the latest `issuedAt`. From 8 days before its
//! end, the day's read writes one line to `idle.log`. The line is written with the read, never from
//! a stored end, so it stops as soon as a new sign-in is listed.
//!
//! **A read that fails is one `idle failed step=sign-in` line, and changes nothing else** (D215
//! E3). It counts as the day's read. A sign-in that could not be read is never said to have ended.
//!
//! **What a line MUST NOT hold:** any of AWS's own text, an ARN, an account, a session, a region,
//! a profile or a path.
//!
//! **The time of the last read** is held in memory, and in [`READ_FILE`] in the state folder, so
//! that a restart within the day does not read again. The file holds that time alone.

use crate::guard::NO_INTERPRETER;
use crate::idle::{
    IdleCall, IdleRun, IdleRunError, IdleRunner, IdleSetup, Step, failed_text, guarded, locked,
    windows_error, write_line,
};
use agentspace_keeper_api::Clock;
use agentspace_operator_api::RUN_COMMAND_PROFILE;
use serde_json::Value;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// The file, in the state folder, that holds the time of the last read.
pub(crate) const READ_FILE: &str = "sign-in-read.json";
/// A read is due once the last one is this many seconds old.
pub(crate) const READ_EVERY_S: i64 = 86_400;
/// A sign-in that ends within this many seconds, 8 days, gets a line. **8 and not 7**: a read is
/// made about once a day, so for a keeper that runs all day the first line comes about 7 to 8 days
/// before the end, and D215 E2 asks for a week's notice. One that did not run that day says it at
/// its next read.
pub(crate) const WARNING_S: i64 = 691_200;
/// The one limit over all the calls of one read.
pub(crate) const BOUND: Duration = Duration::from_secs(60);
/// Every time of the answer MUST be below this, the first second past the year 9999.
const TIME_MAX: i64 = 253_402_300_800;
/// The one `status` of an entry that counts (D216 P7 as changed).
const ACTIVE: &str = "ACTIVE";
/// The longest region name taken.
const REGION_MAX: usize = 64;

/// The profile of the stacks' own role (D216 P1).
const STACKS_PROFILE: &str = "agentspace-stacks";

/// The two commands, as a failed line names them.
const CONFIGURE: &str = "aws configure get";
const LIST: &str = "aws signin list-sessions";

/// The reasons of a failed read (keeper.md, The sign-in's end).
const SEAM_MISSING: &str = "The program that AGENTSPACE_AWS_CMD names does not exist.";
const NOT_INSTALLED: &str = "The AWS CLI is not installed.";
const TOO_LONG: &str = "The read of the AWS sign-in's end did not end within 60 seconds.";
const NO_REGION: &str = "The AWS settings name no region.";
const BAD_REGION: &str = "The region in the AWS settings is not of a region's form.";
const NONE_ACTIVE: &str = "aws signin list-sessions listed no active sign-in.";
const NOT_OF_FORM: &str = "The answer of aws signin list-sessions is not of its form.";

/// The reason of a read that stopped on a panic.
fn panic_reason(message: &str) -> String {
    format!("The read of the AWS sign-in's end stopped on an error: {message}")
}

/// The keeper's seam for the read of the sign-in's end: at most one read at a time, beside the
/// loop. The real one is [`ThreadSignInChecks`]; a test of the loop gives one that starts nothing.
pub trait SignInChecks {
    /// Starts one read beside the caller when one is due, and returns at once. Nothing is started
    /// while one runs, nor once the keeper is ending.
    fn start(&self, setup: &IdleSetup);
    /// The keeper is ending: no further program is started, one under way is ended at once with
    /// its tree, and the read under way is waited for. A read cut short writes no line and no
    /// record.
    fn end(&self);
}

/// The real [`SignInChecks`]: each read on a thread of its own, which owns a copy of the setup and
/// shares the runner and the clock.
pub struct ThreadSignInChecks {
    runner: Arc<dyn IdleRunner + Send + Sync>,
    clock: Arc<dyn Clock + Send + Sync>,
    /// The laptop's offset from UTC at an instant, or `None` when the system gives none.
    offset_at: fn(i64) -> Option<i32>,
    limit: Duration,
    ending: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    /// The time of the last read, in Unix seconds, or `None` when none is known.
    last: Arc<Mutex<Option<i64>>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl ThreadSignInChecks {
    /// The keeper's reads over `runner` and `clock`.
    pub fn new(
        runner: Arc<dyn IdleRunner + Send + Sync>,
        clock: Arc<dyn Clock + Send + Sync>,
    ) -> ThreadSignInChecks {
        ThreadSignInChecks {
            runner,
            clock,
            offset_at: agentspace_zone::local_utc_offset,
            limit: BOUND,
            ending: Arc::new(AtomicBool::new(false)),
            running: Arc::new(AtomicBool::new(false)),
            last: Arc::new(Mutex::new(None)),
            thread: Mutex::new(None),
        }
    }

    /// A shorter limit over a read's calls, for a test of the real runner, which runs on Linux.
    #[cfg(all(test, target_os = "linux"))]
    pub(crate) fn set_limit(&mut self, limit: Duration) {
        self.limit = limit;
    }

    /// The zone of a test, in place of the laptop's.
    #[cfg(test)]
    pub(crate) fn set_offset(&mut self, offset_at: fn(i64) -> Option<i32>) {
        self.offset_at = offset_at;
    }

    /// Waits for the read under way, if any, to end by itself.
    #[cfg(test)]
    pub(crate) fn wait(&self) {
        let thread = locked(&self.thread).take();
        if let Some(thread) = thread {
            let _ = thread.join();
        }
    }

    /// Whether a read is under way.
    #[cfg(test)]
    pub(crate) fn is_reading(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    /// Marks a read as under way, as [`Self::start_due`] does just before it starts the thread.
    #[cfg(test)]
    pub(crate) fn mark_reading(&self) {
        self.running.store(true, Ordering::SeqCst);
    }

    /// Starts a read when one is due. The record is read only while memory holds no time.
    fn start_due(&self, setup: &IdleSetup) {
        let now = self.clock.utc_now_ms().div_euclid(1000);
        {
            let mut last = locked(&self.last);
            if last.is_none() {
                *last = read_record(&setup.state_dir);
            }
            if !is_due(*last, now) {
                return;
            }
        }
        self.running.store(true, Ordering::SeqCst);
        let read = Read {
            setup: setup.clone(),
            runner: Arc::clone(&self.runner),
            clock: Arc::clone(&self.clock),
            offset_at: self.offset_at,
            limit: self.limit,
            ending: Arc::clone(&self.ending),
            last: Arc::clone(&self.last),
        };
        let running = Arc::clone(&self.running);
        let started = std::thread::Builder::new()
            .name("agentspace-keeper-sign-in".to_string())
            .spawn(move || {
                let _ = guarded(|| read.run());
                running.store(false, Ordering::SeqCst);
            });
        match started {
            Ok(thread) => *locked(&self.thread) = Some(thread),
            Err(e) => self.not_started(setup, &e),
        }
    }

    /// A read whose thread the system could not start: one line, and it counts as the day's read.
    pub(crate) fn not_started(&self, setup: &IdleSetup, e: &io::Error) {
        self.running.store(false, Ordering::SeqCst);
        let reason = format!(
            "The read of the AWS sign-in's end could not be started: {}",
            windows_error(e)
        );
        let text = failed_text(Step::SignIn, None, &reason);
        finish(&setup.state_dir, &*self.clock, &self.last, Some(text));
    }
}

impl SignInChecks for ThreadSignInChecks {
    fn start(&self, setup: &IdleSetup) {
        if self.ending.load(Ordering::SeqCst) || self.running.load(Ordering::SeqCst) {
            return;
        }
        if let Err(message) = guarded(|| self.start_due(setup)) {
            self.running.store(false, Ordering::SeqCst);
            let text = failed_text(Step::SignIn, None, &panic_reason(&message));
            finish(&setup.state_dir, &*self.clock, &self.last, Some(text));
        }
    }

    fn end(&self) {
        self.ending.store(true, Ordering::SeqCst);
        let thread = locked(&self.thread).take();
        if let Some(thread) = thread {
            let _ = thread.join();
        }
    }
}

/// Whether a read is due at `now`: the last one is not known, is a day old or more, or lies after
/// `now`, as one does once a clock has been set back.
fn is_due(last: Option<i64>, now: i64) -> bool {
    last.is_none_or(|at| at > now || now - at >= READ_EVERY_S)
}

/// The end of a read: its line, then the record, then memory. A line that cannot be written is
/// dropped, and a record that cannot be written changes nothing else.
fn finish(state_dir: &Path, clock: &dyn Clock, last: &Mutex<Option<i64>>, line: Option<String>) {
    if let Some(text) = line {
        let _ = guarded(|| write_line(state_dir, clock, &text));
    }
    let Ok(now) = guarded(|| clock.utc_now_ms().div_euclid(1000)) else {
        return;
    };
    let _ = guarded(|| write_record(state_dir, now));
    *locked(last) = Some(now);
}

/// The record's time, in Unix seconds, or `None` for a file that is missing, cannot be read or is
/// not of its form.
pub(crate) fn read_record(state_dir: &Path) -> Option<i64> {
    let bytes = agentspace_state::read_state(&state_dir.join(READ_FILE)).ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    let object = value.as_object()?;
    if object.len() != 2 || object.get("version")?.as_u64() != Some(0) {
        return None;
    }
    agentspace_state::parse_time(object.get("read_at")?.as_str()?)
}

/// Replaces the record, atomically.
fn write_record(state_dir: &Path, at: i64) -> io::Result<()> {
    let text = format!(
        "{{\"version\":0,\"read_at\":\"{}\"}}\n",
        agentspace_state::format_time(at)
    );
    agentspace_state::write_atomically(&state_dir.join(READ_FILE), text.as_bytes())
}

/// Why a read gave no end.
enum Stop {
    /// The keeper is ending: the read stops here, with no line and no record.
    Cut,
    /// It failed, with the reason its line gives.
    Failed(String),
}

fn failed(reason: &str) -> Stop {
    Stop::Failed(reason.to_string())
}

/// One read, on its own thread.
struct Read {
    setup: IdleSetup,
    runner: Arc<dyn IdleRunner + Send + Sync>,
    clock: Arc<dyn Clock + Send + Sync>,
    offset_at: fn(i64) -> Option<i32>,
    limit: Duration,
    ending: Arc<AtomicBool>,
    last: Arc<Mutex<Option<i64>>>,
}

/// The program a read starts, and the arguments before a call's own.
type Program = (PathBuf, Vec<String>);

impl Read {
    /// The whole read and its end. A panic in it is one line, and it counts as the day's read.
    fn run(&self) {
        let line = match guarded(|| self.line()) {
            Ok(Ok(line)) => line,
            Ok(Err(Stop::Cut)) => return,
            Ok(Err(Stop::Failed(reason))) => Some(failed_text(Step::SignIn, None, &reason)),
            Err(message) => Some(failed_text(Step::SignIn, None, &panic_reason(&message))),
        };
        finish(&self.setup.state_dir, &*self.clock, &self.last, line);
    }

    /// The line the day's read writes, or `None` when the sign-in ends later than a line says.
    fn line(&self) -> Result<Option<String>, Stop> {
        let end = self.newest_end()?;
        let now = self.clock.utc_now_ms().div_euclid(1000);
        Ok(end_line(end, now, self.offset_at))
    }

    /// The end of the newest sign-in, in Unix seconds.
    fn newest_end(&self) -> Result<i64, Stop> {
        let deadline = self.clock.monotonic().saturating_add(self.limit);
        let program = self.program()?;
        let profile = match self.source_profile(&program, deadline, STACKS_PROFILE)? {
            Some(profile) => Some(profile),
            None => self.source_profile(&program, deadline, RUN_COMMAND_PROFILE)?,
        };
        let region = self.region(&program, deadline, profile.as_deref())?;
        let args = [
            "signin",
            "list-sessions",
            "--region",
            &region,
            "--output",
            "json",
        ];
        let run = self.call(&program, deadline, LIST, &args)?;
        if run.exit != 0 {
            let text = String::from_utf8_lossy(&run.stderr);
            return Err(Stop::Failed(if is_expired(&text) {
                format!(
                    "{LIST} exited {}: the AWS sign-in has expired. Run aws login --remote.",
                    run.exit
                )
            } else {
                format!("{LIST} exited {}.", run.exit)
            }));
        }
        newest_end(&run.stdout).map_err(failed)
    }

    /// The AWS CLI: the program `AGENTSPACE_AWS_CMD` names, or the installed one, a batch through
    /// cmd.exe.
    fn program(&self) -> Result<Program, Stop> {
        let lookup = |name: &str| match name {
            "AGENTSPACE_AWS_CMD" => self.setup.aws.clone().map(PathBuf::into_os_string),
            "PATH" => self.setup.path.clone(),
            _ => None,
        };
        let found = agentspace_run::aws_found_with(&lookup).map_err(|_| {
            // The finder's own words name a path, so they are never written.
            failed(if self.setup.aws.is_some() {
                SEAM_MISSING
            } else {
                NOT_INSTALLED
            })
        })?;
        self.setup.through_interpreter(&found.path).map_err(|why| {
            Stop::Failed(if why == NO_INTERPRETER {
                why
            } else {
                format!("{CONFIGURE} could not be started: {why}")
            })
        })
    }

    /// The `source_profile` of the profile `name`, or `None` when the settings give none that can
    /// be passed on: an exit other than 0, no answer, one that starts with `-` or one that holds a
    /// control character.
    fn source_profile(
        &self,
        program: &Program,
        deadline: Duration,
        name: &str,
    ) -> Result<Option<String>, Stop> {
        let args = ["configure", "get", "source_profile", "--profile", name];
        let run = self.call(program, deadline, CONFIGURE, &args)?;
        if run.exit != 0 {
            return Ok(None);
        }
        let value = String::from_utf8_lossy(&run.stdout).trim().to_string();
        let usable =
            !value.is_empty() && !value.starts_with('-') && !value.chars().any(char::is_control);
        Ok(usable.then_some(value))
    }

    /// The region of the profile he signs in to (D216 P7).
    fn region(
        &self,
        program: &Program,
        deadline: Duration,
        profile: Option<&str>,
    ) -> Result<String, Stop> {
        let mut args = vec!["configure", "get", "region"];
        if let Some(profile) = profile {
            args.extend(["--profile", profile]);
        }
        let run = self.call(program, deadline, CONFIGURE, &args)?;
        let region = String::from_utf8_lossy(&run.stdout).trim().to_string();
        if run.exit != 0 || region.is_empty() {
            return Err(failed(NO_REGION));
        }
        if !is_region(&region) {
            return Err(failed(BAD_REGION));
        }
        Ok(region)
    }

    /// One call, bounded by what is left of the read's limit. None is started once the keeper is
    /// ending, or with nothing left.
    fn call(
        &self,
        program: &Program,
        deadline: Duration,
        what: &str,
        args: &[&str],
    ) -> Result<IdleRun, Stop> {
        if self.ending.load(Ordering::SeqCst) {
            return Err(Stop::Cut);
        }
        let left = deadline.saturating_sub(self.clock.monotonic());
        if left.is_zero() {
            return Err(failed(TOO_LONG));
        }
        let mut all = program.1.clone();
        all.extend(args.iter().map(|a| (*a).to_string()));
        self.runner
            .run(&IdleCall {
                program: &program.0,
                args: &all,
                env: &[],
                cwd: &self.setup.home,
                bound: left,
                ending: Some(&self.ending),
            })
            .map_err(|e| match e {
                IdleRunError::CannotStart(why) => {
                    Stop::Failed(format!("{what} could not be started: {why}"))
                }
                IdleRunError::PastBound => failed(TOO_LONG),
                IdleRunError::Ended => Stop::Cut,
            })
    }
}

/// Whether a region's name is of its form: ASCII lowercase letters, digits and `-`, not starting
/// with `-`, at most [`REGION_MAX`] long.
fn is_region(region: &str) -> bool {
    !region.is_empty()
        && region.len() <= REGION_MAX
        && !region.starts_with('-')
        && region
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

/// Whether a failed call's error text says surely that the sign-in has expired or is missing: the
/// operator's own test, but for a text that names a certificate or says `signature expired`, in any
/// case, as the EC2 driver's sign-in check has it.
fn is_expired(text: &str) -> bool {
    let lower = text.to_lowercase();
    agentspace_run::is_sign_in_failure(text)
        && !["certificate", "signature expired"]
            .iter()
            .any(|other| lower.contains(other))
}

/// The end of the newest active sign-in of `aws signin list-sessions`'s answer, or the reason there
/// is none. The newest is the greatest `issuedAt`, and of equal ones the earlier `expiresAt`.
///
/// **Only an entry whose `status` is exactly `ACTIVE` counts.** An entry of another status is passed
/// over whole, its times included, since its shape is not known.
///
/// **An entry with no `status` that is a string, and an active one whose times are not of their
/// form, make the whole answer not of its form**, since the newest can then not be known. So does a
/// `nextToken`, since the answer is then not whole.
pub(crate) fn newest_end(stdout: &[u8]) -> Result<i64, &'static str> {
    if stdout.iter().all(u8::is_ascii_whitespace) {
        return Err(NONE_ACTIVE);
    }
    let value: Value = serde_json::from_slice(stdout).map_err(|_| NOT_OF_FORM)?;
    let object = value.as_object().ok_or(NOT_OF_FORM)?;
    if object.get("nextToken").is_some_and(|t| !t.is_null()) {
        return Err(NOT_OF_FORM);
    }
    let items = object
        .get("items")
        .and_then(Value::as_array)
        .ok_or(NOT_OF_FORM)?;
    let mut newest: Option<(i64, i64)> = None;
    for item in items {
        let status = item.get("status").and_then(Value::as_str);
        if status.ok_or(NOT_OF_FORM)? != ACTIVE {
            continue;
        }
        let time = |name: &str| {
            item.get(name)
                .and_then(Value::as_i64)
                .filter(|t| *t > 0 && *t < TIME_MAX)
        };
        let (Some(issued), Some(expires)) = (time("issuedAt"), time("expiresAt")) else {
            return Err(NOT_OF_FORM);
        };
        if expires <= issued {
            return Err(NOT_OF_FORM);
        }
        let older = newest.is_some_and(|(i, e)| i > issued || (i == issued && e <= expires));
        if !older {
            newest = Some((issued, expires));
        }
    }
    newest.map(|(_, expires)| expires).ok_or(NONE_ACTIVE)
}

/// The line, without its time, for a sign-in that ends at `end`, judged at `now`, both in Unix
/// seconds; `None` when it ends more than 8 days on.
///
/// The end is written in the laptop's zone, with the offset of that instant, cut down to its whole
/// minute. With no offset from the system it is written in UTC, with ` UTC` after it.
pub(crate) fn end_line(
    end: i64,
    now: i64,
    offset_at: impl Fn(i64) -> Option<i32>,
) -> Option<String> {
    let word = if now >= end {
        "ended"
    } else if end - now <= WARNING_S {
        "ends"
    } else {
        return None;
    };
    let minute = end.div_euclid(60) * 60;
    let date = |unix: i64| agentspace_state::format_time(unix)[..10].to_string();
    let at = match offset_at(minute) {
        Some(offset) => format!(
            "{} {}",
            date(minute + i64::from(offset)),
            agentspace_zone::clock_time_at(minute, offset)
        ),
        None => format!(
            "{} {} UTC",
            date(minute),
            agentspace_zone::clock_time_at(minute, 0)
        ),
    };
    Some(format!("sign-in {word} at={at} do=aws login --remote"))
}
