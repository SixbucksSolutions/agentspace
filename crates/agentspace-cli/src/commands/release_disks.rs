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
        || record.driver.as_deref().is_some_and(|name| name != "ec2")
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
    let silent = flag(cmd, SILENT_HOUR).is_some() || cmd.sub == Sub::Create;
    let expiry = record.expires_at.as_deref().and_then(parse_time);
    let expired = expiry.is_some_and(|at| at <= now);
    if record.state == "released"
        && !(record.silent && !silent && expiry.is_some_and(|at| now < at))
    {
        return Ok(false);
    }
    if !expired {
        record.retain = names(cmd, &lease_key(record), disks)?;
    }
    record.silent = silent;
    record.state = "released".to_owned();
    record.released_at = Some(agentspace_state::format_time(now));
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
