//! Putting away a stopped machine's boot disk (D268, D269 P2).
//!
//! RFC 2119 keywords apply. Callers MUST hold the host's provision.lock.
//! Before a put-away the caller MUST also check under the lease lock that
//! no lease is live and that every due data disk end has been settled.
//! Only AWS identifies the disk and its snapshot. The local observation
//! starts the delay and records progress. It never selects a resource.
//! Only agentspace MAY change these volumes between passes because EC2
//! inventory cannot reveal an offline write on another machine.

mod stack;
pub use agentspace_driver_ec2::limits::boot::regional;
pub use stack::instance_id;

use std::path::Path;

use agentspace_hosts::HostKey;
use agentspace_operator_api::{Aws, Failure};

/// The caller supplies the instance ID even for an incomplete stack (J10).
pub struct Host<'a> {
    pub aws: &'a dyn Aws,
    pub key: &'a HostKey,
    pub region: &'a str,
    pub stack: &'a str,
    pub instance: &'a str,
    pub home: &'a Path,
    pub state_dir: &'a Path,
    pub now: i64,
    pub aws_time: &'a dyn Fn(&str) -> Option<i64>,
}

/// Snapshot use in GiB, provisioned GiB and the snapshot's UTC start second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Nothing(&'static str),
    Saving,
    Detaching,
    Away { gib: f64, of: i64, since: i64 },
    Waiting(&'static str),
    Held(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Back {
    WasThere,
    Attached,
    Restored { gib: i64 },
}

/// A read-only view for status. A missing root alone is no proof of a save.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Present,
    Away { gib: f64, of: i64, since: i64 },
    Held(&'static str),
}

const UNKNOWN: &str = "The boot disk could not be verified.";

/// No missing or partial lease file can authorize a step. A due end
/// belongs to the data disk command even on a manual put-away.
pub fn check_leases(
    home: &Path,
    state: &Path,
    key: &HostKey,
    dry_run: bool,
    putting_away: bool,
    now: impl FnOnce() -> i64,
) -> Result<Option<i64>, &'static str> {
    use agentspace_hosts::lease_on_host;
    use agentspace_state::{Ends, ends, is_live};

    let unreadable = || "The lease file could not be read whole.";
    if dry_run && !state.join("leases.lock").is_file() {
        return Err("The lease lock is missing.");
    }
    let _lease_lock = agentspace_state::lock(state).map_err(|_| unreadable())?;
    let bytes =
        agentspace_state::read_state(&state.join("leases.json")).map_err(|_| unreadable())?;
    let file = agentspace_state::parse(&bytes).map_err(|_| unreadable())?;
    let now = now();
    if putting_away {
        if file
            .leases
            .iter()
            .any(|r| lease_on_host(r, key) && is_live(r, now))
        {
            return Err("The host has a live lease.");
        }
        if let Ends::Due { end, .. } = ends(&file.leases, key, now)
            && !crate::disks_end::is_done(home, key, end)
        {
            return Ok(None);
        }
    }
    Ok(Some(now))
}

/// Takes at most one step. A manual request skips only the delay.
pub fn put_away(host: &Host<'_>, by_hand: bool) -> Step {
    put::run(host, by_hand, false, true)
}

/// The same decision without writing files, tags or resources.
pub fn preview(host: &Host<'_>, by_hand: bool) -> Step {
    put::run(host, by_hand, true, true)
}

fn log(host: &Host<'_>, state: &str, gib: i64) {
    agentspace_driver_ec2::append_host_line(
        host.state_dir,
        host.key,
        &format!("boot-disk {state} gib={gib}"),
    );
}

/// Only a completely attached root needs no further work. An interrupted
/// attachment still needs the engine's attribute check (J13).
pub(crate) fn ready_root(answer: &Value, id: &str) -> bool {
    inspect::machine(answer, id).is_some_and(|m| {
        !matches!(m.state.as_str(), "shutting-down" | "terminated")
            && m.root
                .is_some_and(|r| r.status == "attached" && r.delete_on_termination)
    })
}

pub(crate) fn begin_return(host: &Host<'_>) -> Result<(), Failure> {
    if !host.key.is_valid() || !note::save(host, None, "returning") {
        return Err(fail("The boot disk observation could not be reset."));
    }
    Ok(())
}

/// Returns once the root is present and any attachment by us is verified.
/// Invalidate the stopped observation even if the attempt fails (J5).
pub fn bring_back(host: &Host<'_>) -> Result<Back, Failure> {
    begin_return(host)?;
    let back = restore::back(host)?;
    if back != Back::WasThere {
        let gib = match back {
            Back::Restored { gib } => gib,
            _ => {
                let machine = inspect(host)?;
                let root = machine.root.as_ref().ok_or_else(|| fail(UNKNOWN))?;
                put::attached(host, &machine, root).map_err(fail)?.size
            }
        };
        log(host, "back", gib);
    }
    finish_return(host)?;
    Ok(back)
}

pub(crate) fn finish_return(host: &Host<'_>) -> Result<(), Failure> {
    if !note::save(host, None, "back") {
        return Err(fail("The boot disk return could not be recorded."));
    }
    Ok(())
}

pub fn read(host: &Host<'_>) -> State {
    let Ok(machine) = inspect(host) else {
        return State::Held(UNKNOWN);
    };
    if let Some(root) = machine.root {
        return if root.status == "attached" {
            State::Present
        } else {
            State::Held(UNKNOWN)
        };
    }
    if machine.state == "stopped"
        && let Ok(items) = inventory(host)
    {
        return saved_state(&items, &machine.id, &machine.launch);
    }
    State::Held(UNKNOWN)
}

/// Match a stopped machine with an empty root slot against a batch inventory.
/// The caller has already checked the root device and the machine's state.
pub fn saved_state(items: &[Snapshot], instance: &str, launch: &str) -> State {
    if let Ok(Some(saved)) = put::matching(items, instance, launch)
        && saved.state == "completed"
        && let Ok(gib) = put::usage(saved)
    {
        return State::Away {
            gib,
            of: saved.size,
            since: saved.started.0,
        };
    }
    State::Held(UNKNOWN)
}

/// Whether a successful run and initialization allowed deletion (J15).
/// The caller supplies the last successful run's UTC end second.
pub fn cleanup(host: &Host<'_>, last_success: i64) -> Result<bool, Failure> {
    let machine = inspect(host)?;
    let Some(root) = &machine.root else {
        return Ok(false);
    };
    if root.status != "attached"
        || !root.delete_on_termination
        || last_success <= root.attached.0
        || last_success > host.now
    {
        return Ok(false);
    }
    let disk = put::attached(host, &machine, root).map_err(fail)?;
    // EC2's volume and instance views can report different attachment times.
    if last_success <= disk.attachments[0].attached.0 {
        return Ok(false);
    }
    let items = inventory(host)?;
    let launch = agentspace_driver_ec2::limits::kept::aws_instant(&machine.launch)
        .ok_or_else(|| fail(UNKNOWN))?;
    if last_success <= launch.0 {
        return Ok(false);
    }
    // A lease arriving during the save can leave the original root in
    // place. Once it has booted successfully, its old save is redundant.
    for saved in &items {
        if saved.machine != machine.id
            || saved.state != "completed"
            || saved.size > disk.size
            || saved.started >= launch
        {
            continue;
        }
        let source = saved.source == disk.id;
        let restored = saved.id == disk.snapshot
            && disk.machine.as_ref() == Some(&machine.id)
            && saved.started.0 < root.attached.0
            && initialized(host, &disk.id)?;
        if !source && !restored {
            continue;
        }
        if inspect(host)? != machine
            || put::attached(host, &machine, root).map_err(fail)? != disk
            || !inventory(host)?.contains(saved)
        {
            return Err(fail(UNKNOWN));
        }
        put::change(host, "delete-snapshot", &["--snapshot-id", &saved.id])?;
        log(host, "cleaned", saved.size);
        return Ok(true);
    }
    Ok(false)
}

fn initialized(host: &Host<'_>, id: &str) -> Result<bool, Failure> {
    let answer = inspect::boot_read(host, "describe-volume-status", &["--volume-ids", id])?;
    let Some([one]) = answer["VolumeStatuses"].as_array().map(Vec::as_slice) else {
        return Err(fail(UNKNOWN));
    };
    if one["VolumeId"] != id {
        return Err(fail(UNKNOWN));
    }
    let Some(details) = one["VolumeStatus"]["Details"].as_array() else {
        return Ok(false);
    };
    let mut state = details
        .iter()
        .filter(|v| v["Name"] == "initialization-state");
    Ok(state.next().is_some_and(|v| v["Status"] == "completed")
        && state.next().is_none()
        && one["InitializationStatusDetails"]["Progress"] == 100)
}

mod inspect;
mod note;
pub use note::Observation;
mod put;
mod restore;
#[cfg(test)]
mod search;
#[cfg(test)]
mod tests;

use agentspace_driver_ec2::limits::boot::{self, Snapshot};
use inspect::{Machine, Mapping, Volume, children, inspect, volume};
use serde_json::{Value, json};

fn fail(why: &'static str) -> Failure {
    crate::step_failed(&format!("agentspace: {why}"))
}

fn inventory(host: &Host<'_>) -> Result<Vec<Snapshot>, Failure> {
    boot::read(host.aws, host.region, host.key)
}

/// A caller making a new stack checks for boot snapshots first (J12).
pub fn has_snapshot(aws: &dyn Aws, key: &HostKey, region: &str) -> Result<bool, Failure> {
    boot::read(aws, region, key).map(|items| !items.is_empty())
}

fn tags(host: &Host<'_>, machine: &str, launch: Option<&str>) -> Value {
    let name = host.key.host_name();
    let mut values = vec![
        json!({"Key":"agentspace-boot","Value":name}),
        json!({"Key":"agentspace-boot-machine","Value":machine}),
    ];
    let suffix = if let Some(time) = launch {
        values.push(json!({"Key":"agentspace-boot-launch","Value":time}));
        " (away)"
    } else {
        ""
    };
    values.push(json!({"Key":"Name","Value":format!("{name}-boot{suffix}")}));
    Value::Array(values)
}
