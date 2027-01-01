//! The four callers share one decision under the host's run lock (D265 H13).
//! RFC 2119 keywords apply. No AWS call MAY hold the lease lock.
use std::collections::BTreeSet;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use agentspace_box::Clock;
use agentspace_hosts::{HostKey, host_dir_keyed, lease_on_host};
use agentspace_operator_api::{CallerFailure, Failure};
use agentspace_state::{Ends, Record, ends, ends_before_run, format_time, parse_time};
use serde_json::{Value, json};

use super::{End, Host, Mode, end};

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Caller {
    Guard,
    AfterStop,
    BeforeRun,
    Command,
    DryRun,
    DryRunWithoutLock,
}

/// The report is for display. Only the locked read can decide a hold.
pub struct Outcome {
    pub report: Value,
    pub keep: BTreeSet<String>,
    pub end: Option<i64>,
    pub restore: bool,
    pub warning: Option<String>,
}

/// The guard can skip a completed end. A damaged report grants no authority.
pub fn is_done(home: &Path, key: &HostKey, due: i64) -> bool {
    let path = host_dir_keyed(home, key).join("disks-end.json");
    std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= 16_384)
        && agentspace_state::read_state(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .is_some_and(|r| r["state"] == "done" && r["end"] == format_time(due))
}

fn held(why: &str) -> Failure {
    Failure {
        message: format!("Nothing was ended: {why}"),
        caller: CallerFailure::Same,
    }
}

fn unreadable() -> Failure {
    held("the lease file could not be read whole.")
}

/// An expiry tied with a release still needs EC2's clock. A resize
/// predecessor was released before its expiry and contributes no clock.
fn cause(rows: &[Record], key: &HostKey, due: i64) -> End {
    if rows.iter().any(|r| {
        lease_on_host(r, key)
            && r.expires_at.as_deref().and_then(parse_time) == Some(due)
            && (r.silent
                || r.released_at
                    .as_deref()
                    .and_then(parse_time)
                    .is_none_or(|at| at >= due))
    }) {
        End::Expired(due)
    } else {
        End::Released(due)
    }
}

struct LockedRows {
    rows: Vec<Record>,
    _lock: Option<agentspace_state::LockGuard>,
}

fn read(host: &Host<'_>, caller: Caller) -> Result<LockedRows, Failure> {
    let state = host.state_dir;
    if caller == Caller::BeforeRun {
        let lock = crate::provision::take_lease_lock(state)?;
        return Ok(LockedRows {
            rows: crate::provision::read_before_run(host)?,
            _lock: Some(lock),
        });
    }
    // A dry run MUST NOT create a lock. A pristine installation can
    // establish that nothing is due without ever asking AWS.
    if matches!(caller, Caller::DryRun | Caller::DryRunWithoutLock)
        && !agentspace_state::is_there(&state.join("leases.lock")).map_err(|_| unreadable())?
    {
        let file = agentspace_state::read(state).map_err(|_| unreadable())?;
        if matches!(ends(&file.leases, host.key, host.now), Ends::Due { .. }) {
            return Err(held("the lease lock is missing."));
        }
        return Ok(LockedRows {
            rows: Vec::new(),
            _lock: None,
        });
    }
    let lock = agentspace_state::lock(state).map_err(|_| unreadable())?;
    let bytes =
        agentspace_state::read_state(&state.join("leases.json")).map_err(|_| unreadable())?;
    agentspace_state::parse(&bytes)
        .map(|f| LockedRows {
            rows: f.leases,
            _lock: Some(lock),
        })
        .map_err(|_| unreadable())
}

/// The caller MUST hold provision.lock throughout. The returned end
/// identifies the gap this run has already settled at placement time.
pub fn apply_hold(host: &Host<'_>, caller: Caller) -> Result<Outcome, Failure> {
    let locked = read(host, caller)?;
    let rows = &locked.rows;
    let run = caller == Caller::BeforeRun;
    let decision = if run {
        ends_before_run(rows, host.key, host.now)
    } else {
        ends(rows, host.key, host.now)
    };
    let mut result = Outcome {
        end: None,
        keep: BTreeSet::new(),
        restore: run
            && rows
                .iter()
                .any(|r| lease_on_host(r, host.key) && r.disks_end && !r.retain.is_empty()),
        report: json!({"state":"ahead", "disks":[]}),
        warning: None,
    };
    let Ends::Due { end: due, keep } = decision else {
        return Ok(result);
    };
    let reason = cause(rows, host.key, due);
    drop(locked);
    result.end = Some(due);
    result.keep = keep;
    // W4. A create stamped in the second of the end joins the hold.
    // The next pass reads the whole file again after that second.
    if host.now.saturating_sub(due) < 2 {
        result.report =
            json!({"state":"waiting","why":"The second of the end has not settled.","disks":[]});
        return Ok(result);
    }
    if caller == Caller::Guard && is_done(host.home, host.key, due) {
        result.report = json!({"state":"done","disks":[]});
        return Ok(result);
    }
    let mode = match caller {
        Caller::BeforeRun => Mode::BeforeRun,
        Caller::DryRun => Mode::DryRun,
        Caller::DryRunWithoutLock => return Err(held("the provisioning lock is missing.")),
        Caller::AfterStop | Caller::Guard | Caller::Command => Mode::Real,
    };
    result.report = end(host, reason, &result.keep, mode)?;
    if result.report["state"] == "held" {
        let why = result.report["why"]
            .as_str()
            .unwrap_or("The disk end is uncertain.");
        if !run {
            return Err(held(why));
        }
        result.warning = Some(held(why).message);
    }
    Ok(result)
}

/// A release's stop often returns in the very second of the release.
/// Wait out the tie once, without holding leases.lock.
pub fn after_stop(host: &Host<'_>, clock: &dyn Clock) -> Result<Outcome, Failure> {
    let first = apply_hold(host, Caller::AfterStop)?;
    if let Some(due) = first.end
        && host.now.saturating_sub(due) < 2
    {
        clock.sleep(Duration::from_secs(2));
        return apply_hold(&at_clock(host, clock)?, Caller::AfterStop);
    }
    Ok(first)
}

fn at_clock<'a>(host: &'a Host<'_>, clock: &dyn Clock) -> Result<Host<'a>, Failure> {
    let now = clock
        .utc_now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|t| i64::try_from(t.as_secs()).ok())
        .ok_or_else(|| held("the time could not be read."))?;
    Ok(Host { now, ..*host })
}

/// W5. A run waits out a stop or detach, never a kept snapshot.
/// Each step re-reads the leases, the stack and the disk identities.
pub fn before_run(host: &Host<'_>, clock: &dyn Clock) -> Result<Outcome, Failure> {
    let start = clock.now();
    let mut current = Host { ..*host };
    loop {
        let result = apply_hold(&current, Caller::BeforeRun)?;
        if result.report["state"] != "waiting" || result.report["why"] == super::KEPT_IN_PLACE {
            return Ok(result);
        }
        if clock.now().saturating_sub(start) >= Duration::from_secs(600) {
            return Err(held("the previous hold is still ending."));
        }
        clock.sleep(Duration::from_secs(2));
        current = at_clock(host, clock)?;
    }
}
