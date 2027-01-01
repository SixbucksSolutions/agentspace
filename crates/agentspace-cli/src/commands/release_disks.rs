//! A release's disk choice and its notice (D265 H1 to H7, D266 P2 and P3).
//! RFC 2119 keywords apply. Only the record written with the release decides
//! what to keep. The inventory MUST NOT authorize a deletion.

use std::path::Path;

use agentspace_driver_api::DataDisk;
use agentspace_hosts::{HostKey, lease_key};
use agentspace_state::{Ends, Record, ends, parse_time};

use super::support::{flag, flags};
use crate::parse::{RETAIN, SILENT_HOUR};
use crate::{ErrorCode, LeaseError, ParsedCommand, Sub, World};

/// A read before the lease lock, scoped to this project and host. A missing
/// registry entry gives no proof that a host has no disks.
pub(super) fn observe(
    world: &World<'_>,
    home: Option<&Path>,
    record: &Record,
    cmd: &ParsedCommand,
) -> Option<(HostKey, Vec<DataDisk>)> {
    if (!record.disks_end && flag(cmd, RETAIN).is_none())
        || record.state == "unsatisfiable"
        || !agentspace_driver_ec2::is_ec2_lease(record)
        || cmd.sub == Sub::Create
    {
        return None;
    }
    let home = home?;
    let key = lease_key(record);
    let mut registry = agentspace_hosts::read(home).ok()?;
    registry.hosts.retain(|h| h.is_for(&key));
    if registry.hosts.is_empty() {
        return None;
    }
    let ctx = agentspace_operator_api::Context {
        home: home.to_owned(),
        local_app_data: None,
        system_root: Default::default(),
        nested: false,
    };
    let seam = (world.var)("AGENTSPACE_AWS_CMD");
    let path = (world.var)("PATH");
    let aws = agentspace_run::Runner::with_lookup(ctx, move |name| match name {
        "AGENTSPACE_AWS_CMD" => seam.clone(),
        "PATH" => path.clone(),
        _ => None,
    });
    let mut disks =
        agentspace_driver_ec2::limits::data_disks(&aws, &registry, &key.project).ok()?;
    disks.retain(|d| d.host == key.host && d.platform == key.platform);
    disks.sort_by(|a, b| a.name.cmp(&b.name));
    Some((key, disks))
}

fn invalid(why: &str, disks: Option<&[DataDisk]>) -> LeaseError {
    let list = match disks {
        None => "AWS could not confirm the disks.".to_owned(),
        Some([]) => "This host has no data disks.".to_owned(),
        Some(rows) => {
            let names = rows.iter().map(|d| d.name.as_str()).collect::<Vec<_>>();
            format!("This host has {}.", names.join(", "))
        }
    };
    LeaseError {
        code: ErrorCode::InvalidValue,
        message: format!("{why} {list} The lease is unchanged."),
        field: Some(RETAIN.to_owned()),
        lease_id: None,
        state: None,
    }
}

fn names(
    cmd: &ParsedCommand,
    key: &HostKey,
    disks: Option<&[DataDisk]>,
) -> Result<Vec<String>, LeaseError> {
    let mut keep = Vec::new();
    for raw in flags(cmd, RETAIN) {
        let value = raw.to_str().unwrap_or_default().trim();
        let name = if key.platform == "windows/amd64" {
            agentspace_values::disk_letter(value.strip_suffix(':').unwrap_or(value))
                .map(|letter| letter.to_string())
        } else {
            let name = value.to_ascii_lowercase();
            agentspace_values::is_disk_name_form(&name).then_some(name)
        }
        .ok_or_else(|| invalid("Invalid disk name for --retain-data-dir.", disks))?;
        if keep.contains(&name) {
            return Err(invalid("The same disk was named twice.", disks));
        }
        if disks.is_some_and(|rows| !rows.iter().any(|d| d.name == name)) {
            return Err(invalid(&format!("No data disk named {name}."), disks));
        }
        keep.push(name);
    }
    Ok(keep)
}

/// Only an explicit release can replace a silent one. At expiry it
/// is too late, even if the keeper has not yet reached the host.
pub(super) fn choose(
    cmd: &ParsedCommand,
    record: &mut Record,
    disks: Option<&[DataDisk]>,
    now: i64,
) -> Result<bool, LeaseError> {
    let ordinary_pending = record.expires_at.is_none() && record.continues.is_none();
    let silent = flag(cmd, SILENT_HOUR).is_some() || cmd.sub == Sub::Create;
    let expiry = record.expires_at.as_deref().and_then(parse_time);
    let expired = expiry.is_some_and(|at| at <= now);
    if record.state == "released"
        && !(record.silent && !silent && expiry.is_some_and(|at| now < at))
    {
        return Ok(false);
    }
    if !expired && !ordinary_pending {
        record.retain = names(cmd, &lease_key(record), disks)?;
    }
    record.silent = silent;
    record.state = "released".to_owned();
    // Stored UTC times sort in time order. A release dated before its own
    // creation would make even later, unrelated holds unreadable.
    record.released_at = Some(agentspace_state::format_time(now).max(record.created_at.clone()));
    record.ssh = None;
    Ok(true)
}

/// Flushed before cleanup can start a stop. A failure to write stderr cannot
/// undo the lease write. The notice uses the whole hold, including earlier keeps.
pub(super) fn announce(
    world: &World<'_>,
    cmd: &ParsedCommand,
    leases: &[Record],
    index: usize,
    now: i64,
    disks: Option<&[DataDisk]>,
    changed: bool,
) {
    let record = &leases[index];
    if record.state != "released" || cmd.sub == Sub::Create {
        return;
    }
    let say = |line: &str| {
        let _ = world.talk.say(&format!("{line}\n"));
    };
    if !record.disks_end && flag(cmd, RETAIN).is_none() {
        return;
    }
    if disks.is_none() {
        say("AWS could not confirm the data disks. The lease was released.");
    }
    if record.expires_at.is_none() && record.continues.is_none() && flag(cmd, RETAIN).is_some() {
        no_hold(say, leases, &lease_key(record), now);
        if record.disks_end {
            if ends(leases, &lease_key(record), now) == Ends::Live {
                say("Another live lease holds this host. No data disks go yet.");
            }
            return;
        }
    }
    if !record.disks_end {
        say("All data disks stay on this project's terms.");
        return;
    }
    if record
        .expires_at
        .as_deref()
        .and_then(parse_time)
        .is_some_and(|at| at <= now)
    {
        say("This lease's disk rights have ended. It can no longer keep a disk.");
    } else if !changed {
        say("This lease was already released. Its disk choices are unchanged.");
    }
    match ends(leases, &lease_key(record), now) {
        Ends::Never => say("No data disks end under this hold."),
        Ends::Live => say("Another live lease holds this host. No data disks go yet."),
        Ends::At(at) => say(&format!(
            "Data disks stay until {}.",
            super::disk_notice::local_time(at)
        )),
        Ends::Due { keep, .. } => {
            let Some(rows) = disks else {
                return;
            };
            if keep
                .iter()
                .any(|name| !rows.iter().any(|d| &d.name == name))
            {
                say(
                    "A disk marked to keep could not be found. Nothing can be deleted until it is checked.",
                );
                return;
            }
            if rows.is_empty() {
                say("This host has no data disks.");
            }
            for d in rows {
                let action = if keep.contains(&d.name) {
                    "Keep"
                } else {
                    "Delete"
                };
                say(&format!("{action} {} ({} GiB).", d.name, d.gib));
            }
        }
    }
}

/// A clock step backwards can turn two overlapping holds into separate ones,
/// discarding the earlier hold's keeps or its older terms. The decisive read
/// and this check both happen under the lease lock. A tie still overlaps.
pub(super) fn protect(leases: &mut [Record], key: &HostKey, now: i64) -> bool {
    let on_host = |r: &Record| agentspace_hosts::lease_on_host(r, key);
    let future = |r: &Record| {
        std::iter::once(&r.created_at)
            .chain(r.released_at.iter())
            .any(|at| parse_time(at).is_some_and(|t| t > now))
    };
    let reversed = leases.iter().any(|r| on_host(r) && future(r));
    if reversed {
        // A sibling already released may appear to start a separate,
        // later hold once the clock catches up. Protect that hold too.
        for r in leases {
            if on_host(r) && (agentspace_state::is_live(r, now) || future(r)) {
                r.disks_end = false;
            }
        }
    }
    reversed
}

pub(super) fn clock_notice(world: &World<'_>) {
    let _ = world
        .talk
        .say("The clock went back. Data disks stay until a later lease ends.\n");
}

/// A never-ready request has no vote in the hold. Show where a choice
/// still counts, including a lease that the keeper released for silence.
fn no_hold(say: impl Fn(&str), leases: &[Record], key: &HostKey, now: i64) {
    say("This lease never became ready and held no disks. Its disk choices were not recorded.");
    for other in leases {
        if !agentspace_hosts::lease_on_host(other, key)
            || !other.disks_end
            || !(other.state == "ready" || (other.state == "released" && other.silent))
        {
            continue;
        }
        if let Some(at) = other
            .expires_at
            .as_deref()
            .and_then(parse_time)
            .filter(|&at| now < at)
        {
            let when = super::disk_notice::local_time(at);
            say(&format!(
                "Lease {} holds the disks until {when}. To keep them, release that lease before then with --retain-data-dir for each disk.",
                other.id
            ));
        }
    }
}
