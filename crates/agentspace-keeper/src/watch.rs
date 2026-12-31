//! A keeper's loop: `-Watch` (docs/keeper.md, Watching; The keeper's wait; Fast failures and
//! backoff; Release grace; Locks, board-holder-keeper.lock; Log lines, A keeper's own lines).
//!
//! Every duration here is measured on `Clock::monotonic` and waited with `Clock::sleep`, never on
//! local time and never with the standard library's sleep (keeper.md, Times).
//!
//! **The keeper keeps a state for each host, and one host's state never changes another's**: the
//! holder it tracks there, whether that holder is proven, the host's count of fast failures, and
//! the host's hold-off (keeper.md, Watching). With one host there is one host's state, and the
//! loop is v0.06's step for step.
//!
//! **A host that is not running is waited for** (keeper.md, A host that is not running; D252 A10): a
//! holder may not start its host, so one that ended because the host is not running is no fast failure
//! and sets no hold-off. The host is tried again at every pass, with one `waiting` line for the whole
//! wait and a `started` line once a holder is seen alive.
//!
//! **A keeper starts the guard** (keeper.md, Starting the guard; D56, D63): at its first iteration
//! and then once `-GuardIntervalSeconds` have passed since its last attempt, at the first due point
//! of the loop: just before a pass, or once in a wait, which then runs on to the end it had. The
//! time of the last attempt lives in the keeper's process alone. The attempt is never inside a
//! pass, and changes no host's state.
//!
//! **A keeper starts the proof-of-life check** (D130; #0297's pin P8; D153 F13, D156 T10): at its
//! first iteration and then once `-IdleIntervalSeconds` have passed since the end of its last, at
//! the same kinds of point as the guard's start: just before a pass, after the guard's start, or
//! once in a wait, which keeps the end it had. The check runs beside the loop, on a thread of its
//! own (D171 G5; `idle::ThreadIdleChecks`), so no pass and no wait is held by one. While one runs
//! none is due, and no line says so. Where the last check stands lives in the keeper's process
//! alone; a check keeps nothing else between checks. It changes no host's state, hold-off or exit
//! code; a panic in it is logged to `idle.log` as step `check`.
//!
//! **A keeper that ends by `-MaxPasses` ends its check first** (D172 K8), the keeper lock still held:
//! a read under way is ended at once, and a `lease release` under way is waited for.
//!
//! **A keeper reads when the AWS sign-in ends** (D215 E1 to E3): just before each pass, after the
//! check's start, it asks `sign_in` to start a read, which starts one only when one is due, once a
//! day, on a thread of its own. It changes no host's state, hold-off or exit code. A keeper that
//! ends by `-MaxPasses` ends that read before it ends its check.
//!
//! **A keeper looks once a minute at the leases that wait and at the boards** (D252 A1, A19): just
//! after each look at its holders, and before the wait that one may earn, it tells `waiting` which
//! holders it tracks, and the first call starts the looks, on a thread of their own. They change no
//! host's state, hold-off or exit code. A keeper that ends by `-MaxPasses` ends them before it ends its
//! check.
//!
//! **No error ends the loop** (keeper.md, Watching): the look, the guard's start, the pass and the
//! wait each run on their own, and a panic that escapes one is caught, logged as a keeper's
//! `failed` line with the matching reason of keeper.md's Reasons, and the loop goes on as for any
//! other error there
//! (keeper.md, Fast failures and backoff; architect, 2026-11-19, for E0.06-T02-S05). Catching it
//! does not stop the process's panic hook from running, and the default hook writes the panic's
//! message to stderr. A library MUST NOT set the process's hook, so keeping that message off
//! stderr is the binary's (keeper.md, Streams and environment).

use crate::Deps;
use crate::args::WatchOptions;
use crate::guard::{self, GuardSetup, Outcome};
use crate::idle::{self, IdleSetup, IdleState, guarded};
use crate::lines::Lines;
use crate::log::{
    Logger, PORTS_REFUSED_REASON, WAITING_REASON, pass_line, pass_line_host, ports_refused_since,
    start_refused_since,
};
use crate::pass::{Action, PassContext, Tracking, Turn, run_pass_hosts};
use crate::waiting::Board;
use agentspace_hosts::HostKey;
use agentspace_keeper_api::{HolderRecord, Query, Taken};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::time::Duration;

/// What a keeper runs with, beyond the pass's own context.
pub(crate) struct Keeping<'a> {
    pub state_dir: &'a Path,
    pub profile: &'a Path,
    pub ssh_exe: &'a Path,
    pub own_exe: &'a Path,
    pub options: WatchOptions,
    /// The guard's program and environment (keeper.md, Starting the guard).
    pub guard: GuardSetup,
    /// The idle check's programs and folders (D130; #0297's pin P7).
    pub idle: IdleSetup,
}

/// The holder a keeper tracks on a host between passes: one it started, or one it adopted.
struct Tracked {
    /// Its PID, creation time, lease ID and alias, as the keeper holds them.
    record: HolderRecord,
    /// The monotonic time at which the keeper began to track it.
    since: Duration,
    /// Seen alive a look at least `-FastFailureSeconds` after `since`, or adopted.
    proven: bool,
    /// Where this holder's own text begins in its host's holder log: the log's length just before
    /// this keeper started it (D191 F7). `None` for an adopted holder, for a log whose length could
    /// not be read, and once a pass of this keeper has rotated the log: its log is then not read.
    log_from: Option<u64>,
}

impl Tracked {
    /// Why this holder, just found gone, ended, when its own part of its host's log shows it
    /// (keeper.md, The holder's log; D191 F7).
    fn end_reason(&self, state_dir: &Path, host: &HostKey) -> Option<&'static str> {
        self.log_from
            .is_some_and(|from| ports_refused_since(state_dir, host, from))
            .then_some(PORTS_REFUSED_REASON)
    }

    /// Whether this holder, just found gone, ended because its host is not running and it may not
    /// start it, as its own part of its host's log shows (D252 A10).
    fn start_refused(&self, state_dir: &Path, host: &HostKey) -> bool {
        self.log_from
            .is_some_and(|from| start_refused_since(state_dir, host, from))
    }
}

/// One host's state, which lives only in the keeper's process (keeper.md, Watching).
#[derive(Default)]
struct HostState {
    tracked: Option<Tracked>,
    /// Fast failures in a row, on this host alone.
    failures: u32,
    /// The monotonic time at which the host's hold-off ends; while it runs, no pass of this
    /// keeper starts a holder on the host.
    hold_until: Option<Duration>,
    /// The passes in a row whose turn on this host could not read its record (D138, K2). A turn
    /// that read it, or a pass that worked out its hosts (step 7 of a pass, keeper.md, The order
    /// of a pass) and took no turn on this host, sets it to 0; a pass that stopped before it had
    /// worked out its hosts leaves it as it is.
    unread: u32,
    /// The host waits until it runs: a holder of this keeper ended because the host is not running, and
    /// none has been seen alive since (keeper.md, A host that is not running; D252 A10).
    waiting: bool,
}

impl HostState {
    /// Ends the host's wait until it runs, and says whether there was one.
    fn end_wait(&mut self) -> bool {
        std::mem::take(&mut self.waiting)
    }

    /// A holder was refused, since the host is not running: the host waits, with its line when this
    /// begins the wait. Its count of fast failures and its hold-off stay as they are. The holder had no
    /// session on the host, so nothing holds the ports there.
    fn refused(&mut self) -> Option<Next> {
        let already = std::mem::replace(&mut self.waiting, true);
        (!already).then_some(Next::Waiting)
    }

    /// The tracked holder is gone, by a look or by a pass that logged `lost`: it is no longer tracked.
    /// Refused, the host waits. Otherwise a holder that was never proven is a fast failure on this
    /// host, a proven one leaves the count as it is, and the hold-off is [`ended_wait`]'s.
    fn holder_gone(
        &mut self,
        options: &WatchOptions,
        state_dir: &Path,
        key: &HostKey,
    ) -> Option<Next> {
        let gone = self.tracked.take();
        if gone
            .as_ref()
            .is_some_and(|t| t.start_refused(state_dir, key))
        {
            return self.refused();
        }
        let _ = self.end_wait();
        let proven = gone.as_ref().is_some_and(|t| t.proven);
        if !proven {
            self.failures = self.failures.saturating_add(1);
        }
        let reason = gone.and_then(|t| t.end_reason(state_dir, key));
        Some(Next::Hold(
            ended_wait(options, !proven, self.failures),
            reason,
        ))
    }
}

/// The keeper's state. A host is keyed by its project and its platform (D91).
struct State {
    hosts: HashMap<HostKey, HostState>,
    /// The hosts of the keeper's last pass, or none before its first pass (keeper.md, The keeper's
    /// wait; D128).
    keeper_hosts: Vec<HostKey>,
    /// The monotonic time at the end of the keeper's last attempt of the guard's start, `None`
    /// before its first, so a new keeper's first iteration starts the guard (keeper.md, When the
    /// keeper starts it).
    guard_last: Option<Duration>,
    /// The monotonic time at which a check was due that could not be started for an error of the
    /// loop's own, such as a clock that could not be read. It counts as a check that ended then, so
    /// the next is due an interval later. `None` while there has been none. Where the checks
    /// themselves stand is `IdleChecks`'s.
    idle_failed: Option<Duration>,
}

impl State {
    fn host(&mut self, key: &HostKey) -> &mut HostState {
        self.hosts.entry(key.clone()).or_default()
    }

    /// Whether `key`'s hold-off is still running at `now`.
    fn held_off(&self, key: &HostKey, now: Duration) -> bool {
        self.hosts
            .get(key)
            .and_then(|h| h.hold_until)
            .is_some_and(|until| until > now)
    }

    /// When the first of the keeper's hosts that is in a hold-off is due, or `None` when one of
    /// them has no hold-off running at `now`, and so is due at once after a look, and an interval
    /// after a pass.
    fn all_held_until(&self, now: Duration) -> Option<Duration> {
        let mut first: Option<Duration> = None;
        for key in &self.keeper_hosts {
            match self.hosts.get(key).and_then(|h| h.hold_until) {
                Some(until) if until > now => {
                    first = Some(first.map_or(until, |f| f.min(until)));
                }
                _ => return None,
            }
        }
        first
    }

    /// Drops the state of a host that has nothing left in it: no tracked holder, no count, no wait
    /// until it runs and no hold-off running. Such a state is the same as none.
    fn prune(&mut self, now: Duration) {
        self.hosts.retain(|_, h| {
            h.tracked.is_some()
                || h.failures > 0
                || h.unread > 0
                || h.waiting
                || h.hold_until.is_some_and(|u| u > now)
        });
    }

    /// The passes in a row before the next whose turn on `key` could not read its record.
    fn unread(&self, key: &HostKey) -> u32 {
        self.hosts.get(key).map_or(0, |h| h.unread)
    }
}

/// Which line a hold-off is logged with.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Word {
    Grace,
    Backoff,
}

/// A hold-off, as the keeper's tables give it.
#[derive(Clone, Copy)]
struct Wait {
    word: Word,
    seconds: u64,
}

/// What a look or a turn calls for on its host.
enum Next {
    /// A hold-off: its wait, and the reason its line gives, if any.
    Hold(Wait, Option<&'static str>),
    /// The line of a wait until the host runs, which begins now. It holds nothing off.
    Waiting,
}

/// The keeper's own line, for the current second.
fn log_own(deps: &Deps, state_dir: &Path, stdout: &mut dyn Write, text: &str) {
    let mut log = Logger::new(state_dir, deps.clock, stdout);
    // A keeper's own line that is dropped ends nothing (keeper.md, Log lines).
    let _ = log.log(text);
}

/// `<time> <text>`, with the time the current second, as a keeper's own lines have it.
fn own_line(deps: &Deps, text: &str) -> String {
    let secs = deps.clock.utc_now_ms().div_euclid(1000);
    format!("{} {text}", agentspace_state::format_time(secs))
}

/// A keeper's `failed lease=- alias=- pid=- reason=<reason>` line, with the pass line's grammar
/// and the current second as its time. It is dropped when it cannot be logged, a panic while it
/// is logged included, and a dropped `failed` line leaves the loop running (keeper.md, Log lines).
fn log_failed(deps: &Deps, state_dir: &Path, stdout: &mut dyn Write, reason: &str) {
    let _ = guarded(|| {
        let secs = deps.clock.utc_now_ms().div_euclid(1000);
        let line = pass_line(
            &agentspace_state::format_time(secs),
            "failed",
            "",
            "",
            "",
            Some(reason),
        );
        log_own(deps, state_dir, stdout, &line);
    });
}

/// The backoff after the `failures`-th fast failure in a row:
/// `min(BackoffMaxSeconds, BackoffBaseSeconds * 2^(n-1))` (keeper.md, Fast failures and backoff).
fn backoff_seconds(options: &WatchOptions, failures: u32) -> u64 {
    let max = u64::from(options.backoff_max_seconds);
    let base = u64::from(options.backoff_base_seconds);
    // 2^(n-1) passes any limit of 86400 long before 2^40.
    let exponent = failures.saturating_sub(1).min(40);
    base.saturating_mul(1u64 << exponent).min(max)
}

/// The hold-off after a stop, or a tried stop: the release grace, and at least
/// `-IntervalSeconds`.
fn grace_wait(options: &WatchOptions) -> Wait {
    Wait {
        word: Word::Grace,
        seconds: u64::from(options.release_grace_seconds.max(options.interval_seconds)),
    }
}

/// The hold-off after a failed start: the backoff for the host's count, and at least
/// `-IntervalSeconds`.
fn backoff_wait(options: &WatchOptions, failures: u32) -> Wait {
    Wait {
        word: Word::Backoff,
        seconds: backoff_seconds(options, failures).max(u64::from(options.interval_seconds)),
    }
}

/// The hold-off after a holder that ended: the longer of the grace and, for an unproven holder,
/// the backoff for the host's new count, never their sum, and at least `-IntervalSeconds`. The
/// line says `backoff` when the backoff is at least the grace, else `grace` (keeper.md, Release
/// grace).
fn ended_wait(options: &WatchOptions, unproven: bool, failures: u32) -> Wait {
    let grace = u64::from(options.release_grace_seconds);
    let (word, longer) = if unproven {
        let backoff = backoff_seconds(options, failures);
        if backoff >= grace {
            (Word::Backoff, backoff)
        } else {
            (Word::Grace, grace)
        }
    } else {
        (Word::Grace, grace)
    };
    Wait {
        word,
        seconds: longer.max(u64::from(options.interval_seconds)),
    }
}

/// Sets a host's hold-off and logs its line: `grace seconds=<n>` or `backoff seconds=<n>`, with
/// ` host=<host name>` and, when `reason` is given, ` reason=<reason>` (keeper.md, A keeper's own
/// lines). The reason changes nothing but the line. The hold-off replaces any running there, and is
/// counted from when its line has been written, so the line's `<n>` is the whole seconds it has left
/// then. A line that cannot be logged changes nothing; a panic while it is logged is the wait's error
/// (keeper.md, Reasons), and the hold-off is set all the same.
fn hold_off(
    deps: &Deps,
    state_dir: &Path,
    stdout: &mut dyn Write,
    state: &mut State,
    key: &HostKey,
    w: Wait,
    reason: Option<&str>,
) {
    let word = match w.word {
        Word::Grace => "grace",
        Word::Backoff => "backoff",
    };
    let mut fields = format!(" host={}", key.host_name());
    if let Some(reason) = reason {
        fields.push_str(" reason=");
        fields.push_str(reason);
    }
    let logged = guarded(|| {
        let line = own_line(deps, &format!("{word} seconds={}{fields}", w.seconds));
        log_own(deps, state_dir, stdout, &line);
    });
    if let Err(message) = logged {
        log_failed(
            deps,
            state_dir,
            stdout,
            &format!("The wait stopped on an error: {message}"),
        );
    }
    // Architect's to confirm: the hold-off counts from just after its line, not from the end of
    // the pass or the look itself, which keeps v0.06's wait of exactly `<n>` seconds after the
    // line even when the line's write was retried; the two differ by the line's write alone.
    let from = guarded(|| deps.clock.monotonic()).unwrap_or_default();
    state.host(key).hold_until = Some(from.saturating_add(Duration::from_secs(w.seconds)));
}

/// Does what a look or a turn calls for on `key`'s host: sets the hold-off with its line, or logs the
/// `waiting` line, byte for byte (keeper.md, A keeper's own lines). Says whether it set a hold-off. A
/// `waiting` line that cannot be logged changes nothing, and a panic while it is logged is the wait's
/// error.
fn go_on(
    deps: &Deps,
    state_dir: &Path,
    stdout: &mut dyn Write,
    state: &mut State,
    key: &HostKey,
    next: Next,
) -> bool {
    match next {
        Next::Hold(w, reason) => {
            hold_off(deps, state_dir, stdout, state, key, w, reason);
            true
        }
        Next::Waiting => {
            let logged = guarded(|| {
                let text = format!("waiting host={} reason={WAITING_REASON}", key.host_name());
                log_own(deps, state_dir, stdout, &own_line(deps, &text));
            });
            if let Err(message) = logged {
                log_failed(
                    deps,
                    state_dir,
                    stdout,
                    &format!("The wait stopped on an error: {message}"),
                );
            }
            false
        }
    }
}

/// The `started` line of the holder whose host has waited until it runs, once a look has found it
/// alive, with the time of now (keeper.md, A host that is not running). A line that cannot be logged
/// changes nothing, and a panic while it is logged is the look's error.
fn log_started(
    deps: &Deps,
    state_dir: &Path,
    stdout: &mut dyn Write,
    key: &HostKey,
    holder: &HolderRecord,
) {
    let logged = guarded(|| {
        let secs = deps.clock.utc_now_ms().div_euclid(1000);
        let line = pass_line_host(
            &agentspace_state::format_time(secs),
            "started",
            &holder.lease_id,
            &holder.alias,
            &holder.pid.to_string(),
            Some(&key.host_name()),
            None,
        );
        log_own(deps, state_dir, stdout, &line);
    });
    if let Err(message) = logged {
        log_failed(
            deps,
            state_dir,
            stdout,
            &format!("The look at the holder stopped on an error: {message}"),
        );
    }
}

/// Waits `d` on the keeper's clock. A wait whose `Clock::sleep` panics ends there, its error is
/// logged, and the loop goes on to its next pass (keeper.md, Fast failures and backoff;
/// architect, 2026-11-19, for E0.06-T02-S05). The pinned clock is the only way a keeper waits.
fn sleep(deps: &Deps, state_dir: &Path, stdout: &mut dyn Write, d: Duration) {
    if let Err(message) = guarded(|| deps.clock.sleep(d)) {
        log_failed(
            deps,
            state_dir,
            stdout,
            &format!("The wait stopped on an error: {message}"),
        );
    }
}

/// The monotonic time now, or `None` when reading it panicked, which is logged as the wait's
/// error.
fn now(deps: &Deps, state_dir: &Path, stdout: &mut dyn Write) -> Option<Duration> {
    match guarded(|| deps.clock.monotonic()) {
        Ok(t) => Some(t),
        Err(message) => {
            log_failed(
                deps,
                state_dir,
                stdout,
                &format!("The wait stopped on an error: {message}"),
            );
            None
        }
    }
}

/// The look's check of one holder: is it alive, by PID, creation time and command line, against
/// the keeper's `-SshExe` and the alias it was started or adopted with? It reads the process only,
/// never the record. A process that cannot be opened to query it, or that cannot be checked, is
/// not found.
fn alive(deps: &Deps, ssh_exe: &Path, holder: &HolderRecord) -> bool {
    match deps.processes.query(holder.pid) {
        Query::Running(info) => {
            info.process_started_at == holder.process_started_at
                && info
                    .command_line
                    .as_deref()
                    .is_some_and(|cl| deps.matcher.matches_record(cl, ssh_exe, holder))
        }
        Query::Gone | Query::CannotOpen(_) => false,
    }
}

/// Runs a keeper: the keeper lock once, then passes until `-MaxPasses` have run, and the exit
/// code (keeper.md, Watching; Exit codes).
pub(crate) fn watch(keeping: &Keeping, deps: &Deps, stdout: &mut dyn Write) -> i32 {
    let state_dir = keeping.state_dir;
    let options = keeping.options;

    // The keeper lock, taken once, before the first pass, and held for the keeper's whole life:
    // the guard lives until this function returns (keeper.md, Locks).
    let _keeper_lock = match deps.locks.keeper(state_dir) {
        Taken::Held(guard) => guard,
        Taken::Busy(pid) => return another_keeper(deps, state_dir, stdout, pid),
        // `Skipped` is the pass lock's in the pin; from the keeper lock it is read as `Busy(None)`
        // (architect, 2026-11-19, for E0.06-T02-S05, ruling 1).
        Taken::Skipped => return another_keeper(deps, state_dir, stdout, None),
        Taken::Failed(error) => {
            log_failed(
                deps,
                state_dir,
                stdout,
                &format!("The keeper lock could not be taken: {error}"),
            );
            return 1;
        }
    };

    let lines = deps
        .matcher
        .system_folder()
        .map(|system| Lines::new(state_dir, system, keeping.own_exe));
    let mut state = State {
        hosts: HashMap::new(),
        keeper_hosts: Vec::new(),
        guard_last: None,
        idle_failed: None,
    };
    let mut passes: u32 = 0;
    loop {
        // 1. The look, before the pass, at each host the keeper tracks a holder on, and the wait
        // it may earn at once.
        let set_any = look(keeping, deps, stdout, &mut state);
        if let Some(lines) = &lines {
            lines.retain(|key| state.hosts.get(key).is_some_and(|h| h.tracked.is_some()));
        }

        // 1a. The looks at the leases that wait and at the boards, which run on beside the loop (D252
        // A1, A19). The first call starts them, and each one tells them which holders are tracked now. It
        // MUST come before the wait, which can take minutes: a holder that the look found gone would be
        // taken for a board connection all that time. A panic in the call ends nothing.
        let _ = guarded(|| deps.waiting.start(&keeping.idle, &boards(&state)));
        if set_any {
            wait_after_look(keeping, deps, stdout, &mut state);
        }

        // 2. The guard's start, when it is due: just before the pass, after the look and any wait
        // after it, and before the pass time is taken.
        guard_before_pass(keeping, deps, stdout, &mut state);

        // 2a. The idle check's start, when it is due: just before the pass, after the guard's start
        // (#0297's pin P8). The check runs on beside the pass (D171 G5).
        idle_before_pass(keeping, deps, &mut state);

        // 2b. The read of the sign-in's end, just before the pass, after the idle check's start. It
        // starts one only when one is due, and it runs on beside the pass (D215 E1). A panic in the
        // start ends nothing: the real one logs its own.
        let _ = guarded(|| deps.sign_in.start(&keeping.idle));

        // 3. The pass, with the pass time taken now. It counts whether or not it ran to the end.
        // The monotonic time is read in the same guard: a holder this pass started or adopted is
        // tracked from the end of the pass.
        let tracked: HashMap<HostKey, HolderRecord> = state
            .hosts
            .iter()
            .filter_map(|(k, h)| h.tracked.as_ref().map(|t| (k.clone(), t.record.clone())))
            .collect();
        let ran = {
            let state = &state;
            let held_off = |key: &HostKey| state.held_off(key, deps.clock.monotonic());
            let unread = |key: &HostKey| state.unread(key);
            let waiting = |key: &HostKey| state.hosts.get(key).is_some_and(|h| h.waiting);
            guarded(|| {
                let ctx = PassContext {
                    state_dir,
                    profile: keeping.profile,
                    ssh_exe: keeping.ssh_exe,
                    own_exe: keeping.own_exe,
                    now: None,
                    tracked: None,
                };
                let tracking = Tracking {
                    lines: lines.as_ref(),
                    tracked: &tracked,
                    held_off: &held_off,
                    unread: &unread,
                    waiting: Some(&waiting),
                };
                let passed = run_pass_hosts(&ctx, &tracking, deps, stdout);
                (passed, deps.clock.monotonic())
            })
        };
        passes = passes.saturating_add(1);

        // 4. What each host's turn did, for tracking there, and what it calls for. A pass
        // that stopped on a panic is a pass that failed before any turn: nothing changes.
        // Architect's to confirm: a panic is caught for the whole pass, as in v0.06, so a panic
        // in one host's turn ends the turns after it in that pass too; the code panics on no
        // input, so only a fake can raise one.
        let mut nexts: Vec<(HostKey, Next)> = Vec::new();
        match ran {
            Ok((passed, ended)) => {
                // Architect's to confirm: a pass that stopped before it had worked out its hosts
                // (`skipped`, or failed before or in step 7 of a pass) leaves the keeper's hosts
                // those of the pass before it.
                let reached_turns = passed.hosts.is_some();
                if let Some(hosts) = passed.hosts {
                    state.keeper_hosts = hosts;
                }
                // K2 (D138, as amended 2026-12-03): a pass that worked out its hosts (step 7 of a
                // pass, keeper.md, The order of a pass) counts each host's passes in a row that
                // could not read its record, and sets every other host's count to 0, whether it
                // took turns on other hosts or found no hosts at all. A pass that stopped before it
                // had worked out its hosts MUST NOT count or reset.
                // A host with no turn has no ready lease, so a wait until it runs ends there too.
                if reached_turns {
                    for (key, h) in &mut state.hosts {
                        if !passed.turns.iter().any(|t| &t.host == key) {
                            h.unread = 0;
                            let _ = h.end_wait();
                        }
                    }
                }
                // A log rotated under a holder is no longer the file that holder began in, so its
                // start there is forgotten before any turn's own result, which may be a new start
                // (D191 F7).
                for key in &passed.rotated {
                    if let Some(t) = state.hosts.get_mut(key).and_then(|h| h.tracked.as_mut()) {
                        t.log_from = None;
                    }
                }
                for turn in passed.turns {
                    let key = turn.host.clone();
                    let host = state.host(&key);
                    host.unread = if turn.unread {
                        host.unread.saturating_add(1)
                    } else {
                        0
                    };
                    if let Some(next) = track(host, turn, ended, &options, state_dir) {
                        nexts.push((key, next));
                    }
                }
            }
            Err(message) => {
                log_failed(
                    deps,
                    state_dir,
                    stdout,
                    &format!("The pass stopped on an error: {message}"),
                );
            }
        }

        // 5. `-MaxPasses` passes have run. The read of the sign-in's end is ended first, then the looks
        // at the leases that wait, then the check: a read or a `lease get` under way at once, a lease
        // release under way at its own end or bound (D172 K8).
        if options.max_passes.is_some_and(|max| passes >= max) {
            let _ = guarded(|| deps.sign_in.end());
            let _ = guarded(|| deps.waiting.end());
            let _ = guarded(|| deps.idle.end());
            return 0;
        }

        // 6. The hold-offs the pass set and the waits it began, in the order of the turns.
        for (key, next) in nexts {
            let _ = go_on(deps, state_dir, stdout, &mut state, &key, next);
        }

        // 7. The wait. Every iteration waits at least `-IntervalSeconds`, on every path.
        wait_after_pass(keeping, deps, stdout, &mut state, options.interval_seconds);
    }
}

/// The holders the keeper tracks now, one a host, for the looks at the boards.
fn boards(state: &State) -> Vec<Board> {
    state
        .hosts
        .iter()
        .filter_map(|(key, h)| {
            h.tracked.as_ref().map(|t| Board {
                host: key.host_name(),
                since: t.since,
            })
        })
        .collect()
}

/// The wait after a look that set a hold-off (keeper.md, The keeper's wait): until the first of
/// the keeper's hosts is due, which is at once while any of them has no hold-off running. With
/// one host, it waits out that host's hold-off, as v0.06's wait after the look did.
fn wait_after_look(keeping: &Keeping, deps: &Deps, stdout: &mut dyn Write, state: &mut State) {
    let Some(start) = now(deps, keeping.state_dir, stdout) else {
        return;
    };
    if let Some(until) = state.all_held_until(start) {
        wait(
            keeping,
            deps,
            stdout,
            state,
            start,
            until.saturating_sub(start),
        );
    }
}

/// The wait after a pass (keeper.md, The keeper's wait): until the first of the keeper's hosts is
/// due, a host with no hold-off running being due `-IntervalSeconds` after the wait began, and
/// never shorter than `-IntervalSeconds`. With one host, it is v0.06's: that host's hold-off when
/// the pass set one, else `-IntervalSeconds`.
fn wait_after_pass(
    keeping: &Keeping,
    deps: &Deps,
    stdout: &mut dyn Write,
    state: &mut State,
    interval: u32,
) {
    let state_dir = keeping.state_dir;
    let interval = Duration::from_secs(u64::from(interval));
    let Some(start) = now(deps, state_dir, stdout) else {
        // A clock that cannot be read still gives the floor (D14).
        sleep(deps, state_dir, stdout, interval);
        return;
    };
    state.prune(start);
    let d = state
        .all_held_until(start)
        .map_or(interval, |until| until.saturating_sub(start).max(interval));
    wait(keeping, deps, stdout, state, start, d);
}

/// A wait of `d` from `start`, in which the guard's start is made once when it falls due before
/// the wait's end: at that moment, or at the wait's beginning when it is already due (keeper.md,
/// When the keeper starts it, point 2). The wait then runs on to the end it had, neither sooner
/// nor later for it; a start that finds `guard.lock` held is not tried again in the same wait.
///
/// The idle check is started the same way, once, when it falls due before the wait's end (#0297's
/// pin P8); when both fall due at one moment the guard's start comes first. The check runs beside
/// the wait, whose end never moves for it. While a check runs none is due: one that ends during
/// this wait is seen at the next due point after it (D171 G5).
fn wait(
    keeping: &Keeping,
    deps: &Deps,
    stdout: &mut dyn Write,
    state: &mut State,
    start: Duration,
    d: Duration,
) {
    let state_dir = keeping.state_dir;
    let end = start.saturating_add(d);
    let mut guard_done = false;
    let mut idle_done = false;
    // The time the last event of this wait began, which stands in for the clock when it cannot be
    // read after it.
    let mut at = start;
    let mut any = false;
    loop {
        let guard_at = (!guard_done)
            .then(|| guard_due_at(keeping, state).max(start))
            .filter(|t| *t < end);
        let idle_at = (!idle_done)
            .then(|| idle_due_at(keeping, deps, state))
            .flatten()
            .map(|t| t.max(start))
            .filter(|t| *t < end);
        let (due_at, is_guard) = match (guard_at, idle_at) {
            (None, None) => break,
            (Some(g), Some(i)) if i < g => (i, false),
            (Some(g), _) => (g, true),
            (None, Some(i)) => (i, false),
        };
        if any {
            let t = now(deps, state_dir, stdout).unwrap_or(at);
            if due_at > t {
                sleep(deps, state_dir, stdout, due_at - t);
            }
        } else if due_at > start {
            sleep(deps, state_dir, stdout, due_at - start);
        }
        any = true;
        at = due_at;
        if is_guard {
            guard_attempt(keeping, deps, stdout, state, due_at);
            guard_done = true;
        } else {
            idle_attempt(keeping, deps, state, due_at);
            idle_done = true;
        }
    }
    if !any {
        sleep(deps, state_dir, stdout, d);
        return;
    }
    // The rest of the wait, to the end it had. A clock that cannot be read here leaves the part of
    // the wait that was planned after the last event, so the wait keeps its floor (D14).
    let rest = match now(deps, state_dir, stdout) {
        Some(t) => end.saturating_sub(t),
        None => end.saturating_sub(at),
    };
    if !rest.is_zero() {
        sleep(deps, state_dir, stdout, rest);
    }
}

/// When the idle check is next due, on the keeper's monotonic clock: at once (zero) before the
/// keeper's first check, then `-IdleIntervalSeconds` after the end of its last (pin P8). `None`
/// while one runs (D171 G5).
fn idle_due_at(keeping: &Keeping, deps: &Deps, state: &State) -> Option<Duration> {
    let interval = Duration::from_secs(u64::from(keeping.options.idle_interval_seconds));
    let ended = match deps.idle.state() {
        IdleState::Never => None,
        IdleState::Running => return None,
        IdleState::Ended(at) => Some(at),
    };
    Some(
        ended
            .max(state.idle_failed)
            .map_or(Duration::ZERO, |last| last.saturating_add(interval)),
    )
}

/// The idle check's start just before a pass, when it is due (pin P8).
fn idle_before_pass(keeping: &Keeping, deps: &Deps, state: &mut State) {
    let Some(due_at) = idle_due_at(keeping, deps, state) else {
        return;
    };
    match guarded(|| deps.clock.monotonic()) {
        Ok(t) if t >= due_at => idle_attempt(keeping, deps, state, t),
        Ok(_) => {}
        // A clock that cannot be read is an error of the check: logged as one, and it counts as a
        // check, so the next is due `-IdleIntervalSeconds` after the time this one was due.
        Err(message) => idle_not_started(keeping, deps, state, due_at, &message),
    }
}

/// A check that an error of the loop's own kept from starting: one line of step `check`, and it
/// counts as a check that ended at `at` (pin P8).
fn idle_not_started(keeping: &Keeping, deps: &Deps, state: &mut State, at: Duration, why: &str) {
    idle::check_failed(
        &keeping.idle.state_dir,
        deps.clock,
        &idle::panic_reason(why),
    );
    state.idle_failed = Some(at);
}

/// The start of one proof-of-life check (D130; #0297's pin P8; D156 T10), which then runs beside
/// the loop (D171 G5). `at` is the monotonic time now. It changes no host's state, hold-off or exit
/// code.
fn idle_attempt(keeping: &Keeping, deps: &Deps, state: &mut State, at: Duration) {
    if let Err(message) = guarded(|| deps.idle.start(&keeping.idle)) {
        idle_not_started(keeping, deps, state, at, &message);
    }
}

/// When the guard's start is next due, on the keeper's monotonic clock: at once (zero) before the
/// keeper's first attempt, then `-GuardIntervalSeconds` after the end of its last.
fn guard_due_at(keeping: &Keeping, state: &State) -> Duration {
    let interval = Duration::from_secs(u64::from(keeping.options.guard_interval_seconds));
    state
        .guard_last
        .map_or(Duration::ZERO, |last| last.saturating_add(interval))
}

/// The guard's start just before a pass, when it is due (keeper.md, When the keeper starts it,
/// point 1).
fn guard_before_pass(keeping: &Keeping, deps: &Deps, stdout: &mut dyn Write, state: &mut State) {
    let due_at = guard_due_at(keeping, state);
    match guarded(|| deps.clock.monotonic()) {
        Ok(t) if t >= due_at => guard_attempt(keeping, deps, stdout, state, t),
        Ok(_) => {}
        // A clock that cannot be read is an error that escaped the start: logged as the start's,
        // and it counts as an attempt (keeper.md, The keeper's wait). With no reading to mark its
        // end, the time it was due stands in for it, so the next one is due `-GuardIntervalSeconds`
        // after that and a counted attempt always moves `guard_last`.
        Err(message) => {
            log_failed(
                deps,
                keeping.state_dir,
                stdout,
                &guard::failed_reason(&guard::escaped(&message)),
            );
            state.guard_last = Some(due_at);
        }
    }
}

/// One attempt of the guard's start, or its try (keeper.md, How the keeper starts it): try
/// `guard.lock`, find the program, start it detached, and log one line. A lock found held logs
/// nothing and is not an attempt, so the start stays due. Otherwise the attempt counts, whatever
/// its line, and the next is due `-GuardIntervalSeconds` after its end, once its line has been
/// written or dropped. `began` is the monotonic time at its beginning, which stands in for its end
/// when the clock cannot be read after it. It changes no host's state.
fn guard_attempt(
    keeping: &Keeping,
    deps: &Deps,
    stdout: &mut dyn Write,
    state: &mut State,
    began: Duration,
) {
    let state_dir = keeping.state_dir;
    let outcome = guarded(|| guard::attempt(&keeping.guard, deps.guard))
        .unwrap_or_else(|message| Outcome::Failed(guard::escaped(&message)));
    match &outcome {
        Outcome::Held => return,
        Outcome::Started(_) => {
            let text = outcome.text().unwrap_or_default();
            // A line that cannot be logged is dropped, and the attempt stands; a panic while it is
            // logged is an error that escaped the start.
            let logged = guarded(|| {
                let line = own_line(deps, &text);
                log_own(deps, state_dir, stdout, &line);
            });
            if let Err(message) = logged {
                log_failed(
                    deps,
                    state_dir,
                    stdout,
                    &guard::failed_reason(&guard::escaped(&message)),
                );
            }
        }
        Outcome::Failed(why) => {
            log_failed(deps, state_dir, stdout, &guard::failed_reason(why));
        }
    }
    state.guard_last = Some(guarded(|| deps.clock.monotonic()).unwrap_or(began));
}

/// A second keeper's one line, and its exit 0, with no pass and no wait.
fn another_keeper(deps: &Deps, state_dir: &Path, stdout: &mut dyn Write, pid: Option<u32>) -> i32 {
    let pid = pid.map_or_else(|| "-".to_string(), |p| p.to_string());
    let _ = guarded(|| {
        let line = own_line(deps, &format!("another keeper is running pid={pid}"));
        log_own(deps, state_dir, stdout, &line);
    });
    0
}

/// What a look found.
enum Seen {
    /// Alive; `proven` when tracked for at least `-FastFailureSeconds`.
    Alive { proven: bool },
    /// Gone, no longer the same process, or the check itself failed.
    Ended,
}

/// The hosts a look walks, each that the keeper tracks a holder on, in the order their turns took
/// in the keeper's last pass, which is `hosts.json`'s file order
/// (keeper.md, Watching, step 1; architect, 2026-11-26, for v0.12-T01, pin P46). The look reads no
/// file for that order. A holder is tracked only through a turn, so every tracked host was in the
/// last pass; were one not, it would come last, in the ordinal order of its host name.
fn look_order(state: &State) -> Vec<HostKey> {
    let tracked = |k: &HostKey| state.hosts.get(k).is_some_and(|h| h.tracked.is_some());
    let mut keys: Vec<HostKey> = state
        .keeper_hosts
        .iter()
        .filter(|k| tracked(k))
        .cloned()
        .collect();
    let mut rest: Vec<HostKey> = state
        .hosts
        .iter()
        .filter(|(k, h)| h.tracked.is_some() && !keys.contains(k))
        .map(|(k, _)| k.clone())
        .collect();
    rest.sort_by_key(HostKey::host_name);
    keys.extend(rest);
    keys
}

/// Step 1 of an iteration: the look at each host's tracked holder, in [`look_order`]. A holder
/// found ended sets its host's hold-off, counted from the look, and logs its line, or lets its host
/// wait until it runs. One found alive ends such a wait. Says whether the look set any hold-off.
fn look(keeping: &Keeping, deps: &Deps, stdout: &mut dyn Write, state: &mut State) -> bool {
    let options = &keeping.options;
    let proof = Duration::from_secs(u64::from(options.fast_failure_seconds));
    let keys = look_order(state);
    let mut set_any = false;
    for key in keys {
        let Some(tracked) = state.host(&key).tracked.as_ref() else {
            continue;
        };
        let seen = guarded(|| {
            if alive(deps, keeping.ssh_exe, &tracked.record) {
                let age = deps.clock.monotonic().saturating_sub(tracked.since);
                Seen::Alive {
                    proven: age >= proof,
                }
            } else {
                Seen::Ended
            }
        })
        .unwrap_or_else(|message| {
            // A look that stopped on an error is a check that failed: the holder is no longer
            // tracked, as when it is gone (keeper.md, Watching, step 1).
            log_failed(
                deps,
                keeping.state_dir,
                stdout,
                &format!("The look at the holder stopped on an error: {message}"),
            );
            Seen::Ended
        });

        let host = state.host(&key);
        // The holder of a host that waited until it runs is alive: the wait is over, and the line its
        // start did not log comes now, before the pass says `kept`.
        let up = if matches!(seen, Seen::Alive { .. }) && host.end_wait() {
            host.tracked.as_ref().map(|t| t.record.clone())
        } else {
            None
        };
        match seen {
            // Alive, and tracked for at least `-FastFailureSeconds`: proven, and the host's count
            // goes to 0. An adopted holder is under the same rule (architect, 2026-11-19, ruling
            // 2).
            Seen::Alive { proven: true } => {
                if let Some(t) = host.tracked.as_mut() {
                    t.proven = true;
                }
                host.failures = 0;
            }
            // Alive and younger: nothing changes.
            Seen::Alive { proven: false } => {}
            Seen::Ended => {
                if let Some(next) = host.holder_gone(options, keeping.state_dir, &key) {
                    set_any |= go_on(deps, keeping.state_dir, stdout, state, &key, next);
                }
            }
        }
        if let Some(holder) = up {
            log_started(deps, keeping.state_dir, stdout, &key, &holder);
        }
    }
    set_any
}

/// Step 3 of an iteration, for one host: what its turn did, for tracking there (keeper.md,
/// Watching), and what it calls for. `ended` is the monotonic time at the end of the pass.
/// `None` sets no hold-off; one running there runs on. A wait until the host runs ends at every turn
/// that logs a line, but for the refusal itself, and on a host with no ready lease.
fn track(
    host: &mut HostState,
    turn: Turn,
    ended: Duration,
    options: &WatchOptions,
    state_dir: &Path,
) -> Option<Next> {
    if !turn.ready {
        let _ = host.end_wait();
    }
    match turn.action {
        // Tracked, unproven, from the end of this pass. A wait until the host runs goes on: only a
        // look that finds this holder alive ends it.
        Action::Started(holder) => {
            host.tracked = Some(Tracked {
                record: holder,
                since: ended,
                proven: false,
                log_from: turn.log_from,
            });
            None
        }
        Action::Kept(holder) => {
            let already = host.tracked.as_ref().is_some_and(|t| {
                t.record.pid == holder.pid
                    && t.record.process_started_at == holder.process_started_at
            });
            if !already {
                // Adopted: tracked from the end of this pass, proven, in place of any holder
                // tracked there before. The count and the hold-off are unchanged, and no grace
                // follows.
                host.tracked = Some(Tracked {
                    record: holder,
                    since: ended,
                    proven: true,
                    log_from: None,
                });
            }
            let _ = host.end_wait();
            None
        }
        // The pass found no trusted holder there, and started nothing: the grace, or the longer
        // backoff if the holder was never proven (card #0068).
        Action::Lost(_) => host.holder_gone(options, state_dir, &turn.host),
        // The holder exited at once, since its host is not running.
        Action::StartFailed(_) if turn.refused => {
            host.tracked = None;
            host.refused()
        }
        // A start that did not give a live holder: a fast failure, and the backoff alone. A
        // holder stopped because its record could not be written gets no grace either.
        Action::StartFailed(_) => {
            host.tracked = None;
            let _ = host.end_wait();
            host.failures = host.failures.saturating_add(1);
            Some(Next::Hold(backoff_wait(options, host.failures), None))
        }
        // A holder stopped, or a stop tried: the count goes to 0, and the release grace follows.
        Action::Stopped(_) | Action::StopFailed(_) => {
            host.tracked = None;
            let _ = host.end_wait();
            host.failures = 0;
            Some(Next::Hold(grace_wait(options), None))
        }
        // The turn's own `failed` line.
        Action::Failed => {
            let _ = host.end_wait();
            None
        }
        // Nothing changes.
        Action::Idle | Action::Skipped => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(pid: u32) -> HolderRecord {
        HolderRecord {
            port: None,
            pid,
            process_started_at: "2026-11-19T10:00:01.000Z".to_string(),
            lease_id: "0a0a0a0a-1111-4222-a333-444455556666".to_string(),
            alias: "agentspace-demo-0a0a0a0a".to_string(),
        }
    }

    /// A wait until the host runs, after one turn: every action that comes with a line of its own ends it,
    /// and so does any turn of a host with no ready lease. The turns of the loop's own tests are not all
    /// that a pass can take.
    #[test]
    fn a_wait_ends_at_a_line_of_the_turn_and_with_the_last_ready_lease() {
        let options = WatchOptions {
            interval_seconds: 30,
            max_passes: None,
            backoff_base_seconds: 30,
            backoff_max_seconds: 300,
            fast_failure_seconds: 60,
            release_grace_seconds: 95,
            guard_interval_seconds: 300,
            idle_interval_seconds: 300,
        };
        let after = |action: Action, ready: bool| {
            let mut host = HostState {
                waiting: true,
                ..HostState::default()
            };
            let turn = Turn {
                host: HostKey::linux_arm64("demo"),
                action,
                unread: false,
                log_from: None,
                refused: false,
                ready,
            };
            let state_dir = Path::new("/nowhere");
            let _ = track(&mut host, turn, Duration::ZERO, &options, state_dir);
            host.waiting
        };
        for action in [Action::Started(record(7)), Action::Idle] {
            assert!(after(action.clone(), true), "{action:?}");
            assert!(!after(action.clone(), false), "{action:?}, no ready lease");
        }
        for action in [
            Action::Kept(record(7)),
            Action::Stopped(record(7)),
            Action::StopFailed(record(7)),
            Action::Lost(record(7)),
            Action::StartFailed(None),
            Action::Failed,
        ] {
            assert!(!after(action.clone(), true), "{action:?}");
        }
    }
}
