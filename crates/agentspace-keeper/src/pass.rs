//! One pass, with a turn per host (docs/keeper.md, A pass; The hosts of a pass; Before the start;
//! Log lines).

use crate::args::check_ssh_exe;
use crate::hosts::{
    host_of, list_state_folder, read_registry, record_hosts, ssh_log_hosts, turn_order,
};
use crate::lines::Lines;
use crate::log::{
    Logger, pass_line, pass_line_host, rotate_ssh_log, ssh_log_length, start_refused_since,
};
use crate::{Deps, RecordRead};
use agentspace_hosts::HostKey;
use agentspace_keeper_api::{HolderRecord, Matcher, Query, StartRequest, Started, Stopped, Taken};
use agentspace_keeper_files::holder_ssh_log_file_keyed;
use agentspace_launch::exited_at_once;
use agentspace_state::{Record, StoreError};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;

/// What one pass is run with.
#[derive(Debug, Clone, Copy)]
pub struct PassContext<'a> {
    /// The state folder, a full path, which exists.
    pub state_dir: &'a Path,
    /// The keeper's `%USERPROFILE%`, a full path: the holder's working folder, and the folder
    /// under which the host registry is read (keeper.md, Hosts).
    pub profile: &'a Path,
    /// `-SshExe`, or its default.
    pub ssh_exe: &'a Path,
    /// The keeper's own program.
    pub own_exe: &'a Path,
    /// `-Now`, as a Unix time in whole seconds; `None` takes the current UTC second.
    pub now: Option<i64>,
    /// A holder a keeper tracks on one host (keeper.md, Watching): the host's key, and the
    /// holder's PID, creation time, lease ID and alias, as the keeper holds them. `None` in a
    /// one-pass run, which tracks nothing. A keeper's own loop gives the pass every host's tracked
    /// holder through the crate's own entry, and this field then goes unused.
    pub tracked: Option<(&'a HostKey, &'a HolderRecord)>,
}

/// What a pass, or one host's turn, did, by its action line, for the exit code and for a keeper's
/// tracking (keeper.md, Watching, "What each host's turn did").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// `started`: the holder, recorded.
    Started(HolderRecord),
    /// `kept`: the record's holder.
    Kept(HolderRecord),
    /// `stopped`: the record's holder is no longer found.
    Stopped(HolderRecord),
    /// `failed`, from a stop: the record's holder, which a stop was tried on.
    StopFailed(HolderRecord),
    /// `lost`: the tracked holder.
    Lost(HolderRecord),
    /// `idle`; in a keeper, also a host in its hold-off whose turn would have started a holder,
    /// which logs no line.
    Idle,
    /// `skipped`: another pass held `board-holder.lock`.
    Skipped,
    /// `failed`, from a start, the checks before it included; the holder's PID when it started
    /// but could not be recorded.
    StartFailed(Option<u32>),
    /// `failed` before the pass, or a host's turn, decided anything: the lease state or the host
    /// registry could not be read, or another error of the pass or the turn.
    Failed,
}

/// The outcome of a pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassReport {
    /// What the pass did: its first host's turn, or, when the pass took no turn, the pass's own
    /// line (`skipped`, or `failed`), or `idle` for a pass with no host.
    pub action: Action,
    /// The one-pass run's exit code (keeper.md, Exit codes): 0 when the pass ran or was skipped,
    /// 1 when the lease state or the host registry could not be read, the pass or any host's turn
    /// met an error it does not handle, or a line of the pass or of any turn could not be logged.
    pub exit_code: i32,
}

/// One host's turn, as a keeper tracks by it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Turn {
    pub host: HostKey,
    pub action: Action,
    /// The turn could not read the host's record, so it held the turn (D138, K2).
    pub unread: bool,
    /// The length of the host's holder log just before the turn started its holder (D191 F7).
    /// `None` when the turn started none, or the length could not be read.
    pub log_from: Option<u64>,
    /// The turn's start gave a holder that exited at once because the host is not running and its
    /// connection may not start it (D252 A10). Never in a one-pass run.
    pub refused: bool,
    /// The host has a ready lease.
    pub ready: bool,
}

/// From which pass in a row that cannot read a host's record a turn logs its `failed` line
/// (D138, K2).
pub(crate) const UNREAD_PASSES_TO_FAIL: u32 = 3;

/// A pass, whole: what a keeper's loop reads from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Passed {
    /// The pass's own action when it took no turn, else its first host's turn's.
    pub action: Action,
    /// Every host's turn, in order. Empty when the pass took none.
    pub turns: Vec<Turn>,
    /// The hosts of the pass (keeper.md, The hosts of a pass), or `None` when the pass stopped
    /// before it had worked them out (`skipped`, or failed before or in step 7 of a pass). A pass
    /// that found no hosts has `Some` of an empty list.
    pub hosts: Option<Vec<HostKey>>,
    /// The hosts whose holder log this pass rotated, however the pass ended (D191 F7).
    pub rotated: Vec<HostKey>,
    pub exit_code: i32,
}

/// What a keeper gives its pass: the holder it tracks on each host, and whether a host's
/// hold-off is running (keeper.md, Watching). A one-pass run gives nothing. A host is keyed by its
/// project and its platform (D91).
pub(crate) struct Tracking<'a> {
    pub lines: Option<&'a Lines>,
    pub tracked: &'a HashMap<HostKey, HolderRecord>,
    pub held_off: &'a dyn Fn(&HostKey) -> bool,
    /// The passes in a row before this one whose turn on the host could not read its record
    /// (D138, K2): 0 for a host with none, and always 0 in a one-pass run.
    pub unread: &'a dyn Fn(&HostKey) -> u32,
    /// Whether the host waits until it runs (keeper.md, A host that is not running): its start logs no
    /// `started` line, and none for a holder refused again. `None` in a one-pass run, which has no such
    /// state and never reads a holder's log.
    pub waiting: Option<&'a dyn Fn(&HostKey) -> bool>,
}

/// A decision, with the line that says it; a host in its hold-off logs none.
struct Outcome {
    action: Action,
    exit_code: i32,
    line: Option<String>,
    /// [`Turn::log_from`].
    log_from: Option<u64>,
    /// [`Turn::refused`].
    refused: bool,
}

/// The pass time, fixed when the pass begins: as a Unix time, and as every line writes it.
struct PassTime {
    secs: i64,
    text: String,
}

/// Runs one pass (keeper.md, The order of a pass), logging its lines to `board-holder.log` in
/// the state folder and to `stdout`. `ctx.tracked`, when given, is a holder tracked on its host.
pub fn run_pass(ctx: &PassContext, deps: &Deps, stdout: &mut dyn Write) -> PassReport {
    let mut tracked = HashMap::new();
    if let Some((host, t)) = ctx.tracked {
        tracked.insert(host.clone(), t.clone());
    }
    let never = |_: &HostKey| false;
    // A one-pass run counts its one pass as the first in a row (D138, K2).
    let none = |_: &HostKey| 0;
    let keeping = Tracking {
        lines: None,
        tracked: &tracked,
        held_off: &never,
        unread: &none,
        waiting: None,
    };
    let passed = run_pass_hosts(ctx, &keeping, deps, stdout);
    PassReport {
        action: passed.action,
        exit_code: passed.exit_code,
    }
}

/// Runs one pass for a keeper, or a one-pass run: every host's turn, and what each did.
pub(crate) fn run_pass_hosts(
    ctx: &PassContext,
    keeping: &Tracking,
    deps: &Deps,
    stdout: &mut dyn Write,
) -> Passed {
    // The pass time is fixed when the pass begins, before the lock is taken.
    let secs = ctx
        .now
        .unwrap_or_else(|| deps.clock.utc_now_ms().div_euclid(1000));
    let time = PassTime {
        secs,
        text: agentspace_state::format_time(secs),
    };
    let mut log = Logger::new(ctx.state_dir, deps.clock, stdout);

    // Step 1. A pass that cannot take the lock logs `skipped` and ends. One lock serves every
    // host.
    let guard = match deps.locks.pass(ctx.state_dir) {
        Taken::Held(guard) => guard,
        // The pin gives `Busy` for the keeper lock only; from the pass lock it is another taker
        // holding it, and is read as `Skipped` (architect, 2026-11-19, for E0.06-T01-S06).
        Taken::Skipped | Taken::Busy(_) => {
            let line = pass_line(&time.text, "skipped", "", "", "", Some("locked"));
            return whole(Action::Skipped, 0, &line, &time.text, &mut log);
        }
        Taken::Failed(e) => {
            let line = pass_error(&time.text, &e);
            return whole(Action::Failed, 1, &line, &time.text, &mut log);
        }
    };
    let mut rotated = Vec::new();
    let mut passed = locked_pass(ctx, keeping, deps, &time, &mut log, &mut rotated);
    passed.rotated = rotated;
    // Step 9: the lock is released once every line of the pass is logged.
    drop(guard);
    passed
}

/// A pass that took no turn: its one line, logged. A pass whose own line is dropped ends as a
/// pass that met an error, and tries once to log that in its place.
fn whole(action: Action, exit_code: i32, line: &str, time: &str, log: &mut Logger) -> Passed {
    let exit_code = match log.log(line) {
        Ok(()) => exit_code,
        Err(e) => {
            let reason =
                format!("The pass stopped on an error: board-holder.log could not be written: {e}");
            let _ = log.log(&pass_line(time, "failed", "", "", "", Some(&reason)));
            1
        }
    };
    Passed {
        action,
        turns: Vec::new(),
        hosts: None,
        rotated: Vec::new(),
        exit_code,
    }
}

/// A `failed` line, with no host, for an error of the whole pass.
fn pass_error(time: &str, error: &str) -> String {
    pass_line(
        time,
        "failed",
        "",
        "",
        "",
        Some(&format!("The pass stopped on an error: {error}")),
    )
}

/// Steps 2 to 8. `rotated` gets each host whose holder log step 3 rotated, whatever ends the pass
/// after it.
fn locked_pass(
    ctx: &PassContext,
    keeping: &Tracking,
    deps: &Deps,
    when: &PassTime,
    log: &mut Logger,
    rotated: &mut Vec<HostKey>,
) -> Passed {
    let time = when.text.as_str();
    let fail = |line: String, log: &mut Logger| whole(Action::Failed, 1, &line, time, log);

    // Step 2: a matcher that fails its own cases trusts nothing, on any host.
    if let Err(cases) = deps.matcher.self_check() {
        // `self_check`'s error is the failing cases alone (`<case>; <case>`), and the pass adds
        // the words before them (architect, 2026-11-19, for E0.06-T01-S06).
        return fail(
            pass_error(
                time,
                &format!("The holder command matcher failed its own checks: {cases}"),
            ),
            log,
        );
    }

    // Step 3: the holders' logs, each host's found by listing the state folder, in the ordinal
    // order of their host names, since the registry is not read yet (keeper.md, The holder's log;
    // pin P46). A failure to rotate, to list, or to log the rotation does not stop the pass.
    if let Ok(names) = list_state_folder(ctx.state_dir) {
        for host in ssh_log_hosts(&names) {
            if rotate_ssh_log(ctx.state_dir, &host) {
                let _ = log.log(&pass_line_host(
                    time,
                    "rotated",
                    "",
                    "",
                    "",
                    Some(&host.host_name()),
                    None,
                ));
                rotated.push(host);
            }
        }
    }

    // Step 4: the lease state, read without a lock. A missing file is no leases.
    let leases = match agentspace_state::read(ctx.state_dir) {
        Ok(file) => file.leases,
        Err(e) => {
            let why = match e {
                StoreError::Unreadable(w)
                | StoreError::NotValid(w)
                | StoreError::CannotLock(w)
                | StoreError::Unwritable(w) => w,
                StoreError::Busy => "the state file is busy".to_string(),
            };
            return fail(
                pass_line(
                    time,
                    "failed",
                    "",
                    "",
                    "",
                    Some(&format!("Lease state could not be read: {why}")),
                ),
                log,
            );
        }
    };

    // Step 5: the host registry, read without its lock, under the keeper's own USERPROFILE. A
    // missing registry is no hosts (D128).
    let registry = match read_registry(ctx.profile) {
        Ok(hosts) => hosts,
        Err(why) => {
            return fail(
                pass_line(
                    time,
                    "failed",
                    "",
                    "",
                    "",
                    Some(&format!("Host registry could not be read: {why}")),
                ),
                log,
            );
        }
    };
    // Step 6: the ready leases, each with its host, by its complete key
    // (keeper.md, Which host a lease is on; D91). A lease on no host, one of a platform other than
    // `linux/arm64` with no `ready` host of its own, is chosen for no host's holder and gets no
    // line (pin P13).
    let ready: Vec<(HostKey, Ready)> = leases
        .iter()
        .filter_map(|r| {
            let lease = Ready::from(r, when.secs)?;
            // A request forward cannot trust a stored alias that the proxy could
            // resolve to somebody else. Exclude it for both adoption and launch.
            if keeping.lines.is_some() && !agentspace_line::unambiguous(&leases, r, when.secs) {
                return None;
            }
            Some((host_of(&registry, agentspace_hosts::lease_key(r))?, lease))
        })
        .collect();

    // Step 7: the hosts of the pass: each host a ready lease is on; each host whose record is in the
    // state folder; and each host a keeper tracks a holder on. The registry's hosts come first, in
    // its file order, then the others in the ordinal order of their host names (pin P46; D128).
    let names = match list_state_folder(ctx.state_dir) {
        Ok(names) => names,
        Err(e) => return fail(pass_error(time, &e), log),
    };
    let mut wanted: Vec<HostKey> = ready.iter().map(|(h, _)| h.clone()).collect();
    wanted.extend(record_hosts(&names));
    wanted.extend(keeping.tracked.keys().cloned());
    let hosts = turn_order(&registry, &wanted);

    // Step 8: each host's turn, one at a time. A turn that fails, or meets an error, ends only
    // that turn.
    if let Some(lines) = keeping.lines {
        lines.begin_pass(|host| ready.iter().any(|(h, _)| h == host));
    }
    let mut turns = Vec::new();
    let mut exit_code = 0;
    for host in &hosts {
        let on_host: Vec<&Ready> = ready
            .iter()
            .filter(|(h, _)| h == host)
            .map(|(_, l)| l)
            .collect();
        let who = Who {
            key: host,
            name: host.host_name(),
            lines: keeping.lines,
        };
        let tracked = keeping.tracked.get(host);
        let (outcome, unread) = turn(
            ctx,
            deps,
            time,
            &who,
            &on_host,
            tracked,
            (keeping.held_off)(host),
            (keeping.unread)(host),
            keeping.waiting.map(|waiting| waiting(host)),
        );
        if let Some(lines) = keeping.lines {
            let serving = matches!(outcome.action, Action::Started(_) | Action::Kept(_))
                || (unread && tracked.is_some() && !on_host.is_empty());
            let tried = matches!(outcome.action, Action::Started(_) | Action::StartFailed(_));
            lines.finish(host, serving, tried);
        }
        if outcome.exit_code != 0 {
            exit_code = 1;
        }
        if let Some(line) = &outcome.line
            && let Err(e) = log.log(line)
        {
            // A turn whose line was dropped ends as a turn that met an error: it tries once to
            // log that, with the host's `host=` field, and the pass goes on (keeper.md, Log
            // lines). What the turn did stands.
            let reason =
                format!("The pass stopped on an error: board-holder.log could not be written: {e}");
            let _ = log.log(&who.line(time, "failed", "", "", "", Some(&reason)));
            exit_code = 1;
        }
        turns.push(Turn {
            host: host.clone(),
            action: outcome.action,
            unread,
            log_from: outcome.log_from,
            refused: outcome.refused,
            ready: !on_host.is_empty(),
        });
    }

    // A pass with no host, such as one on a laptop with no registry and no lease, has nothing to
    // do: it is `idle`, and logs no line (D128).
    let action = turns.first().map_or(Action::Idle, |t| t.action.clone());
    Passed {
        action,
        turns,
        hosts: Some(hosts),
        rotated: Vec::new(),
        exit_code,
    }
}

/// The host a turn is about: its key, which names its files, and its host name, which its lines
/// name (keeper.md, A host's key and name; pin P12).
struct Who<'a> {
    key: &'a HostKey,
    name: String,
    lines: Option<&'a Lines>,
}

impl Who<'_> {
    /// A line of this host's turn (keeper.md, A pass's line): `host=<host name>` on every line.
    fn line(
        &self,
        time: &str,
        action: &str,
        lease: &str,
        alias: &str,
        pid: &str,
        reason: Option<&str>,
    ) -> String {
        pass_line_host(time, action, lease, alias, pid, Some(&self.name), reason)
    }

    fn holder_line(
        &self,
        time: &str,
        action: &str,
        r: &HolderRecord,
        reason: Option<&str>,
    ) -> String {
        self.line(
            time,
            action,
            &r.lease_id,
            &r.alias,
            &r.pid.to_string(),
            reason,
        )
    }
}

/// One host's turn (keeper.md, The order of a pass, step 8): v0.06's pass for that host alone,
/// on its record and its leases, and whether it could not read the record. `unread_before` is the
/// passes in a row before this one that could not read it (D138, K2). `waiting` is
/// [`Tracking::waiting`]'s answer for the host.
#[expect(
    clippy::too_many_arguments,
    reason = "One host's turn needs all that the pass has found out about it"
)]
fn turn(
    ctx: &PassContext,
    deps: &Deps,
    time: &str,
    who: &Who,
    ready: &[&Ready],
    tracked: Option<&HolderRecord>,
    held_off: bool,
    unread_before: u32,
    waiting: Option<bool>,
) -> (Outcome, bool) {
    match deps.records.read_host(ctx.state_dir, who.key) {
        // R3: a record that could not be read may be a valid record held open for a moment, so it
        // is never removed. K2 (D138, #0340): it holds the turn, and the next pass reads it again.
        RecordRead::Unreadable(error) => (
            held(
                time,
                who,
                ready,
                tracked,
                unread_before.saturating_add(1),
                &error,
            ),
            true,
        ),
        read => (
            decide(
                ctx, deps, time, who, ready, tracked, held_off, waiting, read,
            ),
            false,
        ),
    }
}

/// K2 (D138, #0340): the turn of a host whose record could not be read, the `n`-th pass in a row.
/// It starts nothing, stops nothing, removes nothing and logs no `lost`, since the record may name
/// a holder that runs. Before the third pass in a row it logs only the `idle` a host with no ready
/// lease and no tracked holder logs; from the third, one `failed` line in place of it.
fn held(
    time: &str,
    who: &Who,
    ready: &[&Ready],
    tracked: Option<&HolderRecord>,
    n: u32,
    error: &str,
) -> Outcome {
    if n >= UNREAD_PASSES_TO_FAIL {
        return Outcome {
            action: Action::Failed,
            exit_code: 0,
            log_from: None,
            refused: false,
            line: Some(who.line(
                time,
                "failed",
                "",
                "",
                "",
                Some(&format!(
                    "The holder record could not be read in {n} passes in a row: {error}"
                )),
            )),
        };
    }
    let line =
        (tracked.is_none() && ready.is_empty()).then(|| who.line(time, "idle", "", "", "", None));
    Outcome {
        action: Action::Idle,
        exit_code: 0,
        log_from: None,
        refused: false,
        line,
    }
}

/// The turn of a host whose record was read: missing, not valid or valid.
#[expect(
    clippy::too_many_arguments,
    reason = "It is the second half of `turn`, with the record that was read added"
)]
fn decide(
    ctx: &PassContext,
    deps: &Deps,
    time: &str,
    who: &Who,
    ready: &[&Ready],
    tracked: Option<&HolderRecord>,
    held_off: bool,
    waiting: Option<bool>,
    read: RecordRead,
) -> Outcome {
    // Step 8.1: a record that names no trusted holder is removed, and its process left alone; a
    // record that could not be read is [`held`] (keeper.md, Trusting the record; D134; D138, K2).
    let trusted = match read {
        RecordRead::Missing => None,
        // Taken by `turn` before this is called.
        RecordRead::Unreadable(_) => None,
        // R2 and R4: a record read whole and not valid names no process, so nothing is opened or
        // stopped. It is removed, with no line of its own, and the turn goes on as with no holder.
        // A removal that fails is not tried again in this pass and changes neither the turn's
        // line nor the exit: the next pass tries again.
        RecordRead::NotValid => {
            let _ = deps.records.remove_host(ctx.state_dir, who.key);
            None
        }
        RecordRead::Valid(record) => {
            if is_trusted(&record, ctx.ssh_exe, deps) {
                Some(record)
            } else {
                if let Err(e) = deps.records.remove_host(ctx.state_dir, who.key) {
                    // A valid record that fails items 2 to 4 and cannot be removed is an error
                    // the pass does not handle: it ends this host's turn with this line, and the
                    // run exits 1 (keeper.md, Exit codes; The order of a pass).
                    return Outcome {
                        action: Action::Failed,
                        exit_code: 1,
                        log_from: None,
                        refused: false,
                        line: Some(who.line(
                            time,
                            "failed",
                            "",
                            "",
                            "",
                            Some(&format!(
                                "The pass stopped on an error: The record could not be removed: {e}"
                            )),
                        )),
                    };
                }
                None
            }
        }
    };

    // Step 8.2: the first row that applies.
    if let Some(record) = trusted {
        // The record's lease_id is compared with a lease's ID without regard to ASCII case
        // (state.md, The holder record; architect, 2026-11-19); the alias is compared exactly.
        // Only the host's own ready leases count: a lease ready on another host stops it.
        let keep = ready
            .iter()
            .any(|l| l.id.eq_ignore_ascii_case(&record.lease_id) && l.alias == record.alias);
        // A one-pass run cannot drain a different process's listener.
        // Leave that holder to the watcher that can (#0738).
        let serving = if keep {
            who.lines
                .is_none_or(|lines| lines.keep(who.key, record.port))
        } else {
            who.lines.is_none() && record.port.is_some() && deps.locks.watching(ctx.state_dir)
        };
        if serving {
            return Outcome {
                line: Some(who.holder_line(time, "kept", &record, None)),
                action: Action::Kept(record),
                exit_code: 0,
                log_from: None,
                refused: false,
            };
        }
        if let Some(lines) = who.lines {
            lines.drain(who.key, record.port);
        }
        return stop(ctx, deps, time, who, record);
    }
    if let Some(t) = tracked {
        return Outcome {
            line: Some(who.holder_line(time, "lost", t, None)),
            action: Action::Lost(t.clone()),
            exit_code: 0,
            log_from: None,
            refused: false,
        };
    }
    match choose(ready) {
        None => Outcome {
            action: Action::Idle,
            exit_code: 0,
            log_from: None,
            refused: false,
            line: Some(who.line(time, "idle", "", "", "", None)),
        },
        // A host in a keeper's hold-off starts nothing, and its turn logs no line.
        Some(_) if held_off => Outcome {
            action: Action::Idle,
            exit_code: 0,
            log_from: None,
            refused: false,
            line: None,
        },
        Some(lease) => start(ctx, deps, time, who, lease, waiting),
    }
}

/// A ready lease: stored `ready`, and `expires_at` strictly after the pass time.
struct Ready<'a> {
    id: &'a str,
    alias: &'a str,
    expires_at: i64,
}

impl<'a> Ready<'a> {
    fn from(r: &'a Record, pass_time: i64) -> Option<Ready<'a>> {
        if r.state != "ready" {
            return None;
        }
        let expires_at = agentspace_state::parse_time(r.expires_at.as_deref()?)?;
        let ssh = r.ssh.as_ref()?;
        (expires_at > pass_time).then_some(Ready {
            id: &r.id,
            alias: &ssh.host_alias,
            expires_at,
        })
    }
}

/// The ready lease with the latest `expires_at`, ties going to the lowest ID in ordinal order
/// (keeper.md, Which lease), among one host's.
fn choose<'a, 'b>(ready: &[&'b Ready<'a>]) -> Option<&'b Ready<'a>> {
    ready.iter().copied().min_by(|a, b| {
        b.expires_at
            .cmp(&a.expires_at)
            .then_with(|| a.id.as_bytes().cmp(b.id.as_bytes()))
    })
}

/// Items 2 to 4 of Trusting the record: the process runs and can be queried, its creation time
/// equals the record's, and its command line is the holder command for this `-SshExe` and the
/// record's alias. Item 1 is the record trait's.
fn is_trusted(record: &HolderRecord, ssh_exe: &Path, deps: &Deps) -> bool {
    match deps.processes.query(record.pid) {
        Query::Running(info) => {
            info.process_started_at == record.process_started_at
                && info
                    .command_line
                    .as_deref()
                    .is_some_and(|cl| deps.matcher.matches_record(cl, ssh_exe, record))
        }
        Query::Gone | Query::CannotOpen(_) => false,
    }
}

/// Stops a trusted holder whose lease is not one of its host's ready leases, or whose alias
/// changed, and starts nothing on that host (keeper.md, Stopping a holder). The record is removed
/// only when the stop no longer finds the holder, or the holder stopped and only some of its tree
/// did not.
fn stop(ctx: &PassContext, deps: &Deps, time: &str, who: &Who, record: HolderRecord) -> Outcome {
    let found = deps.processes.stop(&record, ctx.ssh_exe, deps.matcher);
    let (remove, reason) = match found {
        Stopped::All | Stopped::Gone => (true, None),
        Stopped::CannotOpenToStop(n) => (
            false,
            Some(format!(
                "The holder could not be opened to stop it: Windows error {n}."
            )),
        ),
        Stopped::NotStopped(why) => (
            false,
            Some(format!(
                "The holder could not be stopped: {why}, but the holder is still running."
            )),
        ),
        Stopped::Error(e) => (false, Some(format!("The holder could not be stopped: {e}"))),
        Stopped::StillRunning => (
            false,
            Some("The holder is still running after it was stopped.".to_string()),
        ),
        Stopped::TreeLeft(pids) => {
            let list: Vec<String> = pids.iter().map(u32::to_string).collect();
            (
                true,
                Some(format!(
                    "The holder stopped, but these processes of its tree did not: {}.",
                    list.join(",")
                )),
            )
        }
    };
    if remove {
        // After a stop a failed removal is not reported, and the line stays as it is: the next
        // pass removes the record, which then names no running holder (keeper.md, Exit codes;
        // architect, 2026-11-19, for E0.06-T01-S06).
        let _ = deps.records.remove_host(ctx.state_dir, who.key);
    }
    match reason {
        None => Outcome {
            line: Some(who.holder_line(time, "stopped", &record, None)),
            action: Action::Stopped(record),
            exit_code: 0,
            log_from: None,
            refused: false,
        },
        Some(r) => Outcome {
            line: Some(who.holder_line(time, "failed", &record, Some(&r))),
            action: Action::StopFailed(record),
            exit_code: 0,
            log_from: None,
            refused: false,
        },
    }
}

/// A host alias (keeper.md, Before the start): `\A[A-Za-z0-9][A-Za-z0-9._-]{0,127}\z`,
/// case-sensitively.
fn is_host_alias(alias: &str) -> bool {
    let b = alias.as_bytes();
    !b.is_empty()
        && b.len() <= 128
        && b[0].is_ascii_alphanumeric()
        && b[1..]
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
}

/// The checks of Before the start: the form checks of usage row 5, then the table's rows in
/// order. The first that fails is the `<why>`.
fn refusal(ctx: &PassContext, alias: &str) -> Option<String> {
    refusal_before_start(ctx.state_dir, ctx.own_exe, ctx.ssh_exe, alias)
}

/// The refusal of keeper.md's "Before the start" table for a start through `alias`, the `<why>`
/// after `The holder could not be started: `, or `None` when the start may go on. It is not
/// public API (architect, 2026-11-19, for E0.06-T01-S06): a pass is its only caller.
pub(crate) fn refusal_before_start(
    state_dir: &Path,
    own_exe: &Path,
    ssh_exe: &Path,
    alias: &str,
) -> Option<String> {
    let ssh = ssh_exe.to_string_lossy();
    if let Some(form) = check_ssh_exe(&ssh) {
        return Some(form);
    }
    if !ssh_exe.is_file() {
        return Some(format!("SshExe '{ssh}' does not exist."));
    }
    let state = state_dir.to_string_lossy();
    if state.contains('"') {
        return Some(format!("The state folder '{state}' holds a quote."));
    }
    let own = own_exe.to_string_lossy();
    if own.contains('"') {
        return Some(format!("This program's path '{own}' holds a quote."));
    }
    if !is_host_alias(alias) {
        return Some(format!("Alias '{alias}' is not a host alias."));
    }
    None
}

/// Starts a holder on the turn's host through the chosen lease (keeper.md, Starting a holder),
/// records it in that host's record, and only then says `started`. On a host that waits until it runs
/// that line comes later, once a look has found the holder alive, and a holder refused again has none
/// (keeper.md, A host that is not running).
fn start(
    ctx: &PassContext,
    deps: &Deps,
    time: &str,
    who: &Who,
    lease: &Ready,
    waiting: Option<bool>,
) -> Outcome {
    let failed = |pid: Option<u32>, reason: &str| Outcome {
        action: Action::StartFailed(pid),
        exit_code: 0,
        log_from: None,
        refused: false,
        line: Some(who.line(
            time,
            "failed",
            lease.id,
            lease.alias,
            &pid.map(|p| p.to_string()).unwrap_or_default(),
            Some(reason),
        )),
    };
    if let Some(why) = refusal(ctx, lease.alias) {
        return failed(None, &format!("The holder could not be started: {why}"));
    }
    // The holder's log is its host's (keeper.md, The handshake, steps 1 and 7; architect,
    // 2026-11-21, for v0.07-T03): every host's start MUST name `board-holder-ssh.<host name>.log`
    // in the state folder (pin P12; D128).
    let host_log = Some(ctx.state_dir.join(holder_ssh_log_file_keyed(who.key)));
    let req = StartRequest {
        state_dir: ctx.state_dir,
        profile: ctx.profile,
        ssh_exe: ctx.ssh_exe,
        lease_id: lease.id,
        alias: lease.alias,
        own_exe: ctx.own_exe,
        log: host_log.as_deref(),
    };
    // What the log holds already is an earlier holder's, so a keeper that reads it for this one reads
    // from here (keeper.md, The holder's log; D191 F7).
    let log_from = ssh_log_length(ctx.state_dir, who.key);
    let forwarded;
    let matcher: &dyn Matcher = if let Some(lines) = who.lines {
        let Ok(m) = lines.start(who.key) else {
            return failed(
                None,
                "The holder could not be started: Its listener could not be opened.",
            );
        };
        forwarded = m;
        &forwarded
    } else {
        deps.matcher
    };
    let holder = match deps.starter.start(&req, matcher) {
        Started::Holder(h) => h,
        // `Started::Failed` is the whole `reason=` text, `The holder could not be started: `
        // included; only the refusals above add that prefix themselves (architect, 2026-11-19,
        // for E0.06-T01-S06).
        Started::Failed(reason) => {
            let mut outcome = failed(None, &reason);
            outcome.refused = waiting.is_some()
                && exited_at_once(&reason)
                && log_from.is_some_and(|from| start_refused_since(ctx.state_dir, who.key, from));
            if outcome.refused && waiting == Some(true) {
                outcome.line = None;
            }
            return outcome;
        }
    };
    if let Err(e) = deps.records.write_host(ctx.state_dir, who.key, &holder) {
        // An unrecorded holder could never be stopped later, so it is stopped at once. A stop
        // that found `All`, `Gone` or `TreeLeft` counts as the holder gone; after anything else
        // it runs unrecorded (architect, 2026-11-19, for E0.06-T01-S06).
        let gone = matches!(
            deps.processes.stop(&holder, ctx.ssh_exe, deps.matcher),
            Stopped::All | Stopped::Gone | Stopped::TreeLeft(_)
        );
        let reason = if gone {
            format!(
                "The record could not be written, so the holder was stopped, or had exited: {e}"
            )
        } else {
            format!(
                "The record could not be written, and the holder could not be stopped, so it runs unrecorded: {e}"
            )
        };
        return failed(Some(holder.pid), &reason);
    }
    Outcome {
        line: (waiting != Some(true)).then(|| {
            who.line(
                time,
                "started",
                lease.id,
                lease.alias,
                &holder.pid.to_string(),
                None,
            )
        }),
        action: Action::Started(holder),
        exit_code: 0,
        log_from,
        refused: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_refusals_before_a_start_come_in_their_order() {
        let base = std::env::temp_dir().join(format!(
            "agentspace-keeper-unit-refusal-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&base).unwrap();
        let ssh = base.join("ssh.exe");
        std::fs::write(&ssh, b"stand-in").unwrap();
        let missing = base.join("missing.exe");
        let quoted = base.join("a\"b");
        let own = base.join("keeper.exe");
        let own_quoted = base.join("k\"eeper.exe");
        let ctx = |ssh_exe: &'static Path, state: &'static Path, own: &'static Path| PassContext {
            state_dir: state,
            profile: state,
            ssh_exe,
            own_exe: own,
            now: None,
            tracked: None,
        };
        let leak = |p: &Path| -> &'static Path { Box::leak(p.to_path_buf().into_boxed_path()) };
        let (ssh, missing, quoted, own, own_quoted, base_p) = (
            leak(&ssh),
            leak(&missing),
            leak(&quoted),
            leak(&own),
            leak(&own_quoted),
            leak(&base),
        );
        let rel = leak(Path::new("ssh.exe"));
        assert_eq!(
            refusal(&ctx(rel, quoted, own_quoted), "-bad"),
            Some("SshExe 'ssh.exe' is not a full path.".to_string())
        );
        assert_eq!(
            refusal(&ctx(missing, quoted, own_quoted), "-bad"),
            Some(format!("SshExe '{}' does not exist.", missing.display()))
        );
        assert_eq!(
            refusal(&ctx(ssh, quoted, own_quoted), "-bad"),
            Some(format!(
                "The state folder '{}' holds a quote.",
                quoted.display()
            ))
        );
        assert_eq!(
            refusal(&ctx(ssh, base_p, own_quoted), "-bad"),
            Some(format!(
                "This program's path '{}' holds a quote.",
                own_quoted.display()
            ))
        );
        assert_eq!(
            refusal(&ctx(ssh, base_p, own), "-bad"),
            Some("Alias '-bad' is not a host alias.".to_string())
        );
        assert_eq!(
            refusal(&ctx(ssh, base_p, own), "agentspace-demo-11111111"),
            None
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The alias refusal alone, with every other check passing: a state folder and a program
    /// path with no quote, and an `-SshExe` that is a file. No lease state that passes its schema
    /// reaches this refusal, so it is tested here (architect, 2026-11-19, for E0.06-T01-S06; the
    /// cases are the test author's, moved from `tests/start_refusals.rs`).
    fn alias_refusal(alias: &str) -> Option<String> {
        let tmp = tempfile::Builder::new()
            .prefix("agentspace-keeper-unit-alias-")
            .tempdir()
            .expect("A throwaway folder can be made");
        let root = tmp
            .path()
            .canonicalize()
            .expect("The throwaway folder has a full path");
        let state = root.join("state");
        std::fs::create_dir_all(&state).unwrap();
        let ssh = root.join("ssh-stub");
        std::fs::write(&ssh, b"stub").unwrap();
        let own_exe = root.join("bin").join("agentspace-keeper");
        refusal_before_start(&state, &own_exe, &ssh, alias)
    }

    #[test]
    fn an_alias_that_matches_the_pattern_is_not_refused() {
        let longest = format!("a{}", "b".repeat(127));
        assert_eq!(longest.len(), 128);
        for alias in [
            "a",
            "A",
            "0",
            "agentspace-demo-3f2a9c1e",
            "a.b_c-d",
            "Z9",
            longest.as_str(),
        ] {
            assert_eq!(alias_refusal(alias), None, "for {alias:?}");
        }
    }

    #[test]
    fn an_alias_that_does_not_match_is_refused_with_its_own_text() {
        let too_long = format!("a{}", "b".repeat(128));
        assert_eq!(too_long.len(), 129);
        for alias in [
            "",
            "-x",
            ".x",
            "_x",
            "a b",
            "a/b",
            "a:b",
            "a\"b",
            "\u{e9}x",
            "x\u{e9}",
            "ab\n",
            "\nab",
            too_long.as_str(),
        ] {
            let got = alias_refusal(alias).unwrap_or_else(|| panic!("{alias:?} was not refused"));
            assert!(
                got.ends_with(&format!("Alias '{alias}' is not a host alias.")),
                "for {alias:?}: {got:?}"
            );
        }
    }

    #[test]
    fn a_host_alias_is_keeper_mds_pattern() {
        assert!(is_host_alias("agentspace-swimcoach-0b6f4c1e"));
        assert!(is_host_alias("A"));
        assert!(is_host_alias(&format!("a{}", "b".repeat(127))));
        assert!(!is_host_alias(&format!("a{}", "b".repeat(128))));
        assert!(!is_host_alias(""));
        assert!(!is_host_alias("-a"));
        assert!(!is_host_alias(".a"));
        assert!(!is_host_alias("a b"));
        assert!(!is_host_alias("a\n"));
        assert!(!is_host_alias("ä"));
    }
}
