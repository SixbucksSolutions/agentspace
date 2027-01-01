//! The manual boot disk command (D268 J8, J10, J16 and D269 P3).
//! RFC 2119 keywords apply. The command MUST hold provision.lock from the
//! lease check through the step. No AWS call MAY hold the lease lock.

use agentspace_hosts::{HostKey, existing_run_lock_keyed, lease_on_host, try_run_lock_keyed};
use agentspace_state::{Ends, ends, is_live};
use agentspace_sync::boot_disk::{self, Back, Host, State, Step};
use agentspace_sync::disks_end;

use crate::commands::{Parts, named_key, resolve};
use crate::{BootDiskAction, Failure, Request, cache, retire::fail, status};

const NEXT: &str = "Run -PutAway again to continue.";

fn held(why: &str) -> Failure {
    fail(format!("Nothing was changed: {why}"))
}

fn unknown() -> Failure {
    held("The host or its stack could not be verified.")
}

/// No missing or partial lease file can authorize a step. A due end
/// belongs to the data disk command even on a manual put-away.
fn check_leases(
    parts: &Parts,
    key: &HostKey,
    state: &std::path::Path,
    dry_run: bool,
    putting_away: bool,
) -> Result<Option<i64>, Failure> {
    let unreadable = || held("The lease file could not be read whole.");
    if dry_run && !state.join("leases.lock").is_file() {
        return Err(held("The lease lock is missing."));
    }
    let _lease_lock = agentspace_state::lock(state).map_err(|_| unreadable())?;
    let bytes =
        agentspace_state::read_state(&state.join("leases.json")).map_err(|_| unreadable())?;
    let file = agentspace_state::parse(&bytes).map_err(|_| unreadable())?;
    let now = status::unix_seconds(parts.clock.utc_now());
    if putting_away {
        if file
            .leases
            .iter()
            .any(|r| lease_on_host(r, key) && is_live(r, now))
        {
            return Err(held("The host has a live lease."));
        }
        if let Ends::Due { end, .. } = ends(&file.leases, key, now)
            && !disks_end::is_done(&parts.ctx.home, key, end)
        {
            return Ok(None);
        }
    }
    Ok(Some(now))
}

pub(crate) fn run(parts: &Parts, request: &Request) -> Result<(), Failure> {
    let key = named_key(request)?;
    let action = request
        .boot_disk
        .as_ref()
        .ok_or_else(|| held("No boot disk action was given."))?;
    let dry_run = match *action {
        BootDiskAction::PutAway { dry_run } | BootDiskAction::BringBack { dry_run } => dry_run,
    };
    let home = &parts.ctx.home;
    let lookup = || {
        cache::read_registry(home)
            .and_then(|r| resolve(&r, &key))
            .map_err(|_| unknown())
    };
    let host = lookup()?;
    let lock = if dry_run {
        existing_run_lock_keyed(home, &key)
    } else {
        try_run_lock_keyed(home, &key)
    };
    let _provision = lock
        .ok()
        .flatten()
        .ok_or_else(|| held("The provisioning lock is missing, busy or unreadable."))?;
    if lookup()? != host || host.stack != key.stack_name() {
        return Err(unknown());
    }
    let state = parts.reach.lease_state_dir(parts.ctx);
    let putting_away = matches!(action, BootDiskAction::PutAway { .. });
    let Some(now) = check_leases(parts, &key, &state, dry_run, putting_away)? else {
        parts.report.report(&format!(
            "Waiting: The data disk end is not complete. {NEXT}"
        ));
        return Ok(());
    };
    // An old cached ID cannot identify a replacement. A return can use a
    // stack that is incomplete, but needs the machine it names today.
    let instance = boot_disk::instance_id(parts.aws, &host.region, &host.stack)
        .map_err(|_| unknown())?
        .ok_or_else(unknown)?;
    let target = Host {
        aws: parts.aws,
        key: &key,
        region: &host.region,
        stack: &host.stack,
        instance: &instance,
        home,
        state_dir: &state,
        now,
        aws_time: &|region| disks_end::ec2_time(region, &parts.ctx.system_root),
    };
    let line = match action {
        BootDiskAction::PutAway { .. } => {
            let step = if dry_run {
                boot_disk::preview(&target, true)
            } else {
                boot_disk::put_away(&target, true)
            };
            put_line(step, dry_run, &|at| parts.reach.clock_time(at))?
        }
        BootDiskAction::BringBack { dry_run: true } => match boot_disk::read(&target) {
            State::Present => PRESENT.into(),
            State::Away { .. } => "Would bring back the boot disk.".into(),
            State::Held(why) => return Err(held(why)),
        },
        BootDiskAction::BringBack { dry_run: false } => match boot_disk::bring_back(&target)
            .map_err(|e| {
                fail(format!(
                    "The boot disk is not back: {}",
                    e.message.trim_start_matches("agentspace: ")
                ))
            })? {
            Back::WasThere => PRESENT.into(),
            Back::Attached => "The boot disk was attached again.".into(),
            Back::Restored { gib } => format!("The boot disk was restored ({gib} GiB)."),
        },
    };
    parts.report.report(&line);
    Ok(())
}

const PRESENT: &str = "The boot disk is already present.";

fn put_line(step: Step, dry_run: bool, time: &dyn Fn(i64) -> String) -> Result<String, Failure> {
    Ok(match step {
        Step::Held(why) if dry_run => return Err(held(why)),
        Step::Held(why) => return Err(fail(format!("The boot disk was not put away: {why}"))),
        Step::Nothing(why) => format!("Nothing to do: {why}"),
        Step::Waiting(why) => format!("Waiting: {why} {NEXT}"),
        Step::Saving if dry_run => "Would save the boot disk.".into(),
        Step::Detaching if dry_run => "Would detach the boot disk.".into(),
        Step::Away { .. } if dry_run => "Would delete the saved boot volume.".into(),
        Step::Saving => format!("Saving the boot disk. {NEXT}"),
        Step::Detaching => format!("Detaching the boot disk. {NEXT}"),
        Step::Away { gib, of, since } => format!(
            "Boot disk put away, {gib:.1} of {of} GiB, since {}.",
            time(since)
        ),
    })
}

#[cfg(test)]
mod tests;
