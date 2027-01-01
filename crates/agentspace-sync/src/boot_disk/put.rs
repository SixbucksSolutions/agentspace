//! Each pass does just one row of D268 J8, including its read-backs.

use agentspace_operator_api::{Call, Failure, Output};
use serde_json::json;

use super::{
    Host, Machine, Mapping, Snapshot, Step, UNKNOWN, Volume, children, fail, inspect, inventory,
    note, restore, stack, tags, volume,
};

const CHANGED: &str = "The machine or its boot disk changed.";
const SNAP: &str = "The boot snapshot could not be verified.";
const FILE: &str = "The boot disk observation could not be recorded.";
const CLOCK: &str = "The two clocks could not be verified within five minutes.";

pub(super) fn clock(host: &Host<'_>) -> bool {
    (host.aws_time)(host.region).is_some_and(|now| now.abs_diff(host.now) <= 300)
}

pub(super) fn run(host: &Host<'_>, by_hand: bool, dry: bool, record: bool) -> Step {
    if !clock(host) {
        return Step::Held(CLOCK);
    }
    if stack::complete(host).is_err() {
        return Step::Held("The stack is incomplete or its machine changed.");
    }
    let Ok(machine) = inspect(host) else {
        return Step::Held(UNKNOWN);
    };
    let write = record && !dry;
    if machine.state != "stopped" {
        if write && !note::save(host, None, "active") {
            return Step::Held(FILE);
        }
        return Step::Nothing("The machine is not stopped.");
    }
    let first = if record {
        note::first(host, &machine).unwrap_or(host.now)
    } else {
        host.now
    };
    let seen = Some((&machine, first));
    let (step, gib) = if !by_hand && host.now.saturating_sub(first) < 86_400 {
        (
            Step::Nothing("The machine has not been stopped for a day."),
            0,
        )
    } else {
        advance(host, &machine, dry).unwrap_or_else(|why| (Step::Held(why), 0))
    };
    if write {
        let state = match step {
            Step::Nothing(_) => "observed",
            Step::Saving => "saving",
            Step::Detaching => "detached",
            Step::Away { .. } => "away",
            Step::Waiting(_) => "waiting",
            Step::Held(_) => "held",
        };
        if matches!(step, Step::Saving | Step::Detaching | Step::Away { .. }) && gib > 0 {
            super::log(host, state, gib);
        }
        if !note::save(host, seen, state) {
            return Step::Held(FILE);
        }
    }
    step
}

type Check<T> = Result<T, &'static str>;

pub(super) fn change(host: &Host<'_>, operation: &str, args: &[&str]) -> Result<(), Failure> {
    host.aws
        .call(&Call {
            region: host.region,
            service: "ec2",
            operation,
            args,
            output: Output::Checked,
        })
        .map(|_| ())
        .map_err(|_| fail("The boot disk change could not be confirmed."))
}

pub(super) fn selected<'a>(all: &'a [Snapshot], machine: &Machine) -> Check<Option<&'a Snapshot>> {
    let mut matching = all
        .iter()
        .filter(|s| s.machine == machine.id && s.launch == machine.launch);
    let item = matching.next();
    if matching.next().is_some() {
        return Err(SNAP);
    }
    Ok(item)
}

fn same(host: &Host<'_>, machine: &Machine) -> Check<()> {
    stack::complete(host).map_err(|_| CHANGED)?;
    if inspect(host).map_err(|_| CHANGED)? != *machine {
        return Err(CHANGED);
    }
    Ok(())
}

pub(super) fn attached(host: &Host<'_>, m: &Machine, root: &Mapping) -> Check<Volume> {
    let disk = volume(host, &root.id)
        .map_err(|_| UNKNOWN)?
        .ok_or(UNKNOWN)?;
    let [link] = disk.attachments.as_slice() else {
        return Err(UNKNOWN);
    };
    if !disk.standard
        || disk.zone != m.zone
        || disk.state != "in-use"
        || disk.machine.as_ref().is_some_and(|id| id != &m.id)
        || link.machine != m.id
        || link.device != m.root_name
        || link.status != "attached"
        || link.attached != root.attached
    {
        return Err(UNKNOWN);
    }
    Ok(disk)
}

fn save(host: &Host<'_>, m: &Machine, disk: &Volume) -> Check<()> {
    let mut list = tags(host, &m.id);
    let tags = list.as_array_mut().ok_or(UNKNOWN)?;
    tags.push(json!({"Key":"agentspace-boot-launch","Value":m.launch}));
    tags.push(json!({"Key":"Name","Value":format!("agentspace - {} - boot",host.key.host_name())}));
    let spec = json!([{"ResourceType":"snapshot","Tags":list}]).to_string();
    same(host, m)?;
    change(
        host,
        "create-snapshot",
        &["--volume-id", &disk.id, "--tag-specifications", &spec],
    )
    .map_err(|_| SNAP)
}

fn advance(host: &Host<'_>, m: &Machine, dry: bool) -> Check<(Step, i64)> {
    let all = inventory(host).map_err(|_| SNAP)?;
    let current = selected(&all, m)?;
    let Some(root) = &m.root else {
        return remove(host, m, current.ok_or(SNAP)?, &all, dry);
    };
    if matches!(root.status.as_str(), "attaching" | "detaching") {
        return Ok((Step::Waiting("The boot disk attachment is changing."), 0));
    }
    if root.status != "attached" || !root.delete_on_termination {
        return Err(UNKNOWN);
    }
    let disk = attached(host, m, root)?;
    let Some(saved) = current else {
        if !dry {
            save(host, m, &disk)?;
        }
        return Ok((Step::Saving, disk.size));
    };
    if saved.state == "pending" {
        return Ok((Step::Waiting("The boot snapshot is not complete."), 0));
    }
    if saved.state != "completed" || saved.size != disk.size {
        return Err(SNAP);
    }
    // A return can be interrupted before the start. No new pair then
    // exists. Reusing a snapshot taken before reattachment risks a write
    // made on another machine during a repair.
    if disk.snapshot == saved.id || (saved.source == disk.id && saved.started.0 <= root.attached.0)
    {
        return Ok((
            Step::Nothing("The disk came back without a start since."),
            0,
        ));
    }
    if saved.source != disk.id || saved.bytes.is_none() {
        return Err(SNAP);
    }
    if all
        .iter()
        .any(|s| s.id != saved.id && (s.started >= saved.started || s.machine != m.id))
    {
        return Err(SNAP);
    }
    if !dry {
        detach(host, m, &disk, saved, &all)?;
    }
    Ok((Step::Detaching, disk.size))
}

fn detach(
    host: &Host<'_>,
    m: &Machine,
    disk: &Volume,
    saved: &Snapshot,
    all: &[Snapshot],
) -> Check<()> {
    for old in all.iter().filter(|s| s.id != saved.id) {
        same(host, m)?;
        change(host, "delete-snapshot", &["--snapshot-id", &old.id]).map_err(|_| SNAP)?;
    }
    if disk.machine.is_none() {
        change(
            host,
            "create-tags",
            &[
                "--resources",
                &disk.id,
                "--tags",
                &tags(host, &m.id).to_string(),
            ],
        )
        .map_err(|_| UNKNOWN)?;
    }
    let fresh = attached(host, m, m.root.as_ref().ok_or(UNKNOWN)?)?;
    if fresh.machine.as_ref() != Some(&m.id)
        || fresh.size != saved.size
        || inventory(host).map_err(|_| SNAP)?.as_slice() != std::slice::from_ref(saved)
        || !children(host, &saved.id).map_err(|_| UNKNOWN)?.is_empty()
    {
        return Err(SNAP);
    }
    same(host, m)?;
    change(
        host,
        "detach-volume",
        &[
            "--volume-id",
            &disk.id,
            "--instance-id",
            &m.id,
            "--device",
            &m.root_name,
        ],
    )
    .map_err(|_| CHANGED)?;
    after_detach(host, m, disk)
}

fn after_detach(host: &Host<'_>, m: &Machine, disk: &Volume) -> Check<()> {
    for _ in 0..60 {
        let now = inspect(host).map_err(|_| CHANGED)?;
        if now.state != "stopped" || now.root_name != m.root_name || now.zone != m.zone {
            return Err(CHANGED);
        }
        if now.root.is_none() {
            if now.launch == m.launch {
                return Ok(());
            }
            let source = volume(host, &disk.id)
                .map_err(|_| UNKNOWN)?
                .ok_or(UNKNOWN)?;
            if source.state == "available" {
                restore::rescue(host, &now, disk)
                    .map_err(|_| "The changed boot disk needs reattachment.")?;
                return Err(CHANGED);
            }
        } else if now.root.as_ref().is_some_and(|r| r.id != disk.id) {
            return Err(CHANGED);
        }
        restore::pause();
    }
    Err(CHANGED)
}

#[warn(clippy::cast_precision_loss, clippy::float_arithmetic)]
pub(super) fn usage(saved: &Snapshot) -> Check<f64> {
    let bytes = saved.bytes.ok_or(SNAP)?;
    #[expect(
        clippy::cast_precision_loss,
        clippy::float_arithmetic,
        reason = "The inventory bounds EBS volume sizes below 2^53 bytes"
    )]
    Ok(bytes as f64 / 1_073_741_824.0)
}

fn remove(
    host: &Host<'_>,
    m: &Machine,
    saved: &Snapshot,
    all: &[Snapshot],
    dry: bool,
) -> Check<(Step, i64)> {
    if all.len() != 1 || saved.state != "completed" {
        return Err(SNAP);
    }
    let gib = usage(saved)?;
    let away = Step::Away {
        gib,
        of: saved.size,
        since: saved.started.0,
    };
    let source = volume(host, &saved.source).map_err(|_| UNKNOWN)?;
    let copies = children(host, &saved.id).map_err(|_| UNKNOWN)?;
    if source.is_none() && copies.len() == 1 {
        return Ok((Step::Nothing("A boot disk return is under way."), 0));
    }
    if !copies.is_empty() {
        return Err(UNKNOWN);
    }
    let Some(disk) = source else {
        return Ok((
            if dry {
                Step::Nothing("The boot disk is already away.")
            } else {
                away
            },
            0,
        ));
    };
    if disk.machine.as_ref() != Some(&m.id)
        || !disk.standard
        || disk.zone != m.zone
        || disk.size != saved.size
    {
        return Err(UNKNOWN);
    }
    if matches!(disk.state.as_str(), "deleting" | "in-use")
        && disk
            .attachments
            .iter()
            .all(|link| link.status == "detaching")
    {
        return Ok((Step::Waiting("The boot disk is changing."), 0));
    }
    if disk.state != "available" || !disk.attachments.is_empty() {
        return Err(UNKNOWN);
    }
    if !dry {
        if inventory(host).map_err(|_| SNAP)? != all
            || volume(host, &disk.id).map_err(|_| UNKNOWN)?.as_ref() != Some(&disk)
        {
            return Err(CHANGED);
        }
        same(host, m)?;
        change(host, "delete-volume", &["--volume-id", &disk.id]).map_err(|_| UNKNOWN)?;
    }
    Ok((away, saved.size))
}
