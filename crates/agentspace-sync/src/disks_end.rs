//! The end of a hold (D265 H5, H8, H13, H15 and D266 P4, P5).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. The caller MUST hold
//! the host's provision.lock and establish the end under the lease lock.
//! The file records what happened. Only the resources and their tags at AWS
//! decide what to do, including on the first call after an interruption.

mod actions;
mod date;
mod hold;
mod machine;
mod plan;
mod return_disk;
#[cfg(test)]
mod tests;
mod volumes;

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use agentspace_hosts::{HostKey, host_dir_keyed};
use agentspace_operator_api::{Aws, Failure};
use agentspace_state::{format_time, parse_time, write_atomically_within};
use serde_json::{Value, json};

pub use date::ec2_time;
pub use hold::{Caller, Outcome, after_stop, apply_hold, before_run, is_done};
pub use return_disk::bring_back;
pub(crate) use return_disk::bring_back_for_run;

/// The host as recorded, the caller's two folders and the two independent clocks.
pub struct Host<'a> {
    pub aws: &'a dyn Aws,
    pub key: &'a HostKey,
    pub region: &'a str,
    pub stack: &'a str,
    pub home: &'a Path,
    pub state_dir: &'a Path,
    pub now: i64,
    pub aws_time: &'a dyn Fn(&str) -> Option<i64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Real,
    DryRun,
    BeforeRun,
}

/// UTC seconds. An explicit release is certain by itself (D224 T6).
#[derive(Clone, Copy)]
pub enum End {
    Never,
    Released(i64),
    Expired(i64),
}

/// A doubt leaves all disks alone. Waiting tells the caller to try again.
enum Pause {
    Held(&'static str),
    Waiting(&'static str),
}

type Check<T> = Result<T, Pause>;

/// Carries out as much of one hold's end as is safe now. A dry run reports
/// the same decisions and issues only reads.
pub fn end(
    host: &Host<'_>,
    end: End,
    keep: &BTreeSet<String>,
    mode: Mode,
) -> Result<Value, Failure> {
    let at = format_time(host.now);
    let (End::Released(due) | End::Expired(due)) = end else {
        return Ok(json!({"end":null,"state":"ahead","why":null,"disks":[],"at":at}));
    };
    let when = format_time(due);
    if !host.key.is_valid() || parse_time(&when) != Some(due) || parse_time(&at) != Some(host.now) {
        return Err(crate::step_failed(
            "agentspace: Invalid host or time for a disk end.",
        ));
    }
    let mut disks = Vec::new();
    let (state, why) = if host.now < due {
        ("ahead", None)
    } else {
        match advance(
            host,
            due,
            matches!(end, End::Expired(_)),
            keep,
            mode,
            &mut disks,
        ) {
            Ok(()) => ("done", None),
            Err(Pause::Waiting(reason)) => ("waiting", Some(reason)),
            Err(Pause::Held(reason)) => ("held", Some(reason)),
        }
    };
    let path = host_dir_keyed(host.home, host.key).join("disks-end.json");
    if mode != Mode::DryRun {
        remember_deletions(&path, &host.key.platform, &when, &mut disks);
    }
    let report = json!({"end":when,"state":state,"why":why,"disks":disks,"at":at});
    if mode != Mode::DryRun {
        let note = why
            .map(|reason| format!(" reason={reason}"))
            .unwrap_or_default();
        agentspace_driver_ec2::append_host_line(
            host.state_dir,
            host.key,
            &format!("disks {state} end={when} disks={}{note}", report["disks"]),
        );
        write_atomically_within(&path, report.to_string().as_bytes(), Duration::from_secs(5))
            .map_err(|err| {
                crate::step_failed(&format!(
                    "agentspace: Could not write disks-end.json: {err}."
                ))
            })?;
    }
    Ok(report)
}

/// A later pass no longer sees a volume AWS deleted. Carry the outcome
/// forward only for this exact end and only after all decisions are made.
/// A live observation at the same name always wins.
fn remember_deletions(path: &Path, platform: &str, when: &str, disks: &mut Vec<Value>) {
    use agentspace_values::{FAST_SCRATCH, check_disk_gib, disk_letter, is_disk_name_form};
    use std::fs;

    if !fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() <= 16_384) {
        return;
    }
    let Some(previous) = fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
    else {
        return;
    };
    if previous["end"] != when {
        return;
    }
    for row in previous["disks"].as_array().into_iter().flatten() {
        let (Some(name), Some(gib)) = (row["name"].as_str(), row["gib"].as_i64()) else {
            continue;
        };
        let valid = if platform == "windows/amd64" {
            disk_letter(name).is_some() && name.bytes().all(|b| b.is_ascii_uppercase())
        } else {
            is_disk_name_form(name) && name != FAST_SCRATCH
        };
        if valid
            && row["became"] == "deleted"
            && i32::try_from(gib).is_ok_and(|n| check_disk_gib(platform, n).is_ok())
            && !disks.iter().any(|d| d["name"] == name)
        {
            disks.push(json!({"name":name,"gib":gib,"became":"deleted"}));
        }
    }
}

const KEPT_IN_PLACE: &str = "The new lease takes over the kept disks.";

fn advance(
    host: &Host<'_>,
    due: i64,
    expired: bool,
    keep: &BTreeSet<String>,
    mode: Mode,
    disks: &mut Vec<Value>,
) -> Check<()> {
    if host.key.stack_name() != host.stack || !agentspace_state::is_region(host.region) {
        return Err(Pause::Held("The host's stack or region is uncertain."));
    }
    if expired {
        let aws = (host.aws_time)(host.region)
            .ok_or(Pause::Held("The second clock could not be read."))?;
        if aws.abs_diff(host.now) > 300 {
            return Err(Pause::Held(
                "The two clocks are more than five minutes apart.",
            ));
        }
        if aws < due {
            return Err(Pause::Waiting("The second clock has not reached the end."));
        }
    }
    let starting = mode == Mode::BeforeRun;
    let (machine, running) = machine::inspect(host, starting)?;
    let plan = plan::read(host, machine.as_ref(), due, keep, disks)?;
    // Recheck the machine after both inventories, including when
    // the new run itself must stop it to discard an old volume.
    if mode != Mode::DryRun && !plan.is_empty() {
        let (fresh, now_running) = machine::inspect(host, starting)?;
        if fresh != machine || now_running != running {
            return Err(Pause::Held("The machine changed during the disk checks."));
        }
    }
    if starting {
        // A run uses the same complete plan as a dry run. Only a
        // verified discard warrants stopping a running machine (W5).
        let discard = plan
            .iter()
            .any(|(name, disk)| disk.before(due) && !keep.contains(name));
        if running && discard {
            let id = &machine
                .as_ref()
                .ok_or(Pause::Held("The machine is unknown."))?
                .id;
            actions::stop(host, id)?;
            return Err(Pause::Waiting("The host's machine is stopping."));
        }
        if discard {
            actions::apply(host, machine.as_ref(), due, keep, &plan, disks, true)?;
        }
        if !keep.is_empty() {
            return Err(Pause::Waiting(KEPT_IN_PLACE));
        }
        return Ok(());
    }
    if mode != Mode::DryRun {
        return actions::apply(host, machine.as_ref(), due, keep, &plan, disks, false);
    }
    for ((name, disk), line) in plan.iter().zip(disks) {
        if disk.before(due) {
            line["became"] = if keep.contains(name) {
                json!("kept")
            } else {
                json!("deleted")
            };
        }
    }
    Ok(())
}

/// The one line per disk and the count of a dry run (D266 L4).
pub fn dry_lines(host: &Host<'_>, report: &Value, keep: &BTreeSet<String>) -> Vec<String> {
    let mut lines = Vec::new();
    let mut deleted = 0;
    for disk in report["disks"].as_array().into_iter().flatten() {
        let Some(name) = disk["name"].as_str() else {
            continue;
        };
        let Some(gib) = disk["gib"].as_i64() else {
            continue;
        };
        let action = if report["state"] != "done" || disk["became"] == "there" {
            "stays"
        } else if keep.contains(name) {
            "would be kept"
        } else if disk["became"] == "deleted" {
            deleted += 1;
            "would be deleted"
        } else {
            "stays"
        };
        lines.push(format!(
            "{} {} {name} {gib}: {action}",
            host.key.operator_host(),
            host.key.platform
        ));
    }
    lines.push(if deleted == 0 {
        "Nothing would be deleted.".to_owned()
    } else {
        format!("{deleted} disks would be deleted.")
    });
    if let (Some(state), Some(why)) = (report["state"].as_str(), report["why"].as_str()) {
        match state {
            "waiting" => lines.push(format!("Waiting: {why}")),
            "held" => lines.push(format!("Held: {why}")),
            _ => {}
        }
    }
    lines
}

/// A manual change to a saved generation needs the current stack's machine,
/// even if the registry still names the one it replaced. Check the volume
/// against that machine, including its root device, before a removal.
pub fn check_stopped(host: &Host<'_>, disk: Option<&crate::disks::Disk>) -> Result<(), Failure> {
    let uncertain = || {
        crate::step_failed("agentspace: The stopped host and its kept disks could not be verified.")
    };
    if !host.key.is_valid()
        || host.key.stack_name() != host.stack
        || !agentspace_state::is_region(host.region)
    {
        return Err(uncertain());
    }
    let machine = machine::stopped(host).map_err(|_| uncertain())?;
    if let Some(disk) = disk {
        let snapshots = agentspace_driver_ec2::limits::kept::inventory(
            host.aws,
            host.region,
            &host.key.project,
        )?;
        let volumes = volumes::read(host, machine.as_ref(), &snapshots).map_err(|_| uncertain())?;
        let found = volumes.get(&disk.name).ok_or_else(uncertain)?;
        if !disk.verified_tags
            || found.id != disk.id
            || found.gib != disk.gib
            || found.attached != disk.attachment.is_some()
        {
            return Err(uncertain());
        }
    }
    Ok(())
}
