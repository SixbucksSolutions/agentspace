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
    matching(all, &machine.id, &machine.launch)
}

pub(super) fn matching<'a>(
    all: &'a [Snapshot],
    instance: &str,
    launch: &str,
) -> Check<Option<&'a Snapshot>> {
    let mut matching = all
        .iter()
        .filter(|s| s.machine == instance && s.launch == launch);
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
    read_attachment(host, m, root, false)
}

fn read_attachment(host: &Host<'_>, m: &Machine, root: &Mapping, tagged: bool) -> Check<Volume> {
    for attempt in 0..60 {
        // The caller uses this exact mapping for snapshot age and cleanup.
        let confirmed = if attempt == 0 {
            true
        } else {
            let now = inspect(host).map_err(|_| UNKNOWN)?;
            if now.launch != m.launch
                || now.state != m.state
                || now.root_name != m.root_name
                || now.zone != m.zone
                || now.root.as_ref().is_some_and(|r| r.id != root.id)
            {
                return Err(CHANGED);
            }
            now.root == m.root
        };
        if let Some(disk) = restore::checked_volume(host, m, &root.id).map_err(|_| UNKNOWN)?
            && confirmed
            && (!tagged || disk.machine.is_some())
            && restore::agrees(&disk, root)
        {
            return Ok(disk);
        }
        restore::pause();
    }
    Err(UNKNOWN)
}

fn save(host: &Host<'_>, m: &Machine, disk: &Volume) -> Check<()> {
    let list = tags(host, &m.id, Some(&m.launch));
    let spec = json!([{"ResourceType":"snapshot","Tags":list}]).to_string();
    same(host, m)?;
    change(
        host,
        "create-snapshot",
        &["--volume-id", &disk.id, "--tag-specifications", &spec],
    )
    .map_err(|_| SNAP)?;
    // A second pass must see this save before it can request another.
    for _ in 0..60 {
        if let Some(saved) = selected(&inventory(host).map_err(|_| SNAP)?, m)? {
            return if saved.source == disk.id && saved.size == disk.size {
                Ok(())
            } else {
                Err(SNAP)
            };
        }
        restore::pause();
    }
    Err(SNAP)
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
    if saved.state != "completed" {
        return Err(SNAP);
    }
    // A return can be interrupted before the start. No new pair then
    // exists. Reusing a snapshot taken before reattachment risks a write
    // made on another machine during a repair.
    // EC2 reports the attachment time separately in each view. A save
    // must postdate both even if those timestamps never become equal.
    let attached_at = root.attached.max(disk.attachments[0].attached);
    if disk.snapshot == saved.id || (saved.source == disk.id && saved.started.0 <= attached_at.0) {
        return Ok((
            Step::Nothing("The disk came back without a start since."),
            0,
        ));
    }
    if saved.source != disk.id || saved.size != disk.size || saved.bytes.is_none() {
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
                &tags(host, &m.id, None).to_string(),
            ],
        )
        .map_err(|_| UNKNOWN)?;
    }
    // A successful delete can still be visible. Only the old rows
    // just deleted may linger beside the same completed snapshot.
    for _ in 0..60 {
        let remaining = inventory(host).map_err(|_| SNAP)?;
        if remaining.as_slice() == std::slice::from_ref(saved) {
            return detach_verified(host, m, disk, saved);
        }
        if !remaining.contains(saved) || remaining.iter().any(|s| !all.contains(s)) {
            return Err(SNAP);
        }
        restore::pause();
    }
    Err(SNAP)
}

fn detach_verified(host: &Host<'_>, m: &Machine, disk: &Volume, saved: &Snapshot) -> Check<()> {
    let fresh = read_attachment(host, m, m.root.as_ref().ok_or(UNKNOWN)?, true)?;
    if fresh.size != saved.size
        || fresh.attachments[0].attached.0 >= saved.started.0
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
        if now.root.as_ref().is_some_and(|r| r.id != disk.id) {
            return Err(CHANGED);
        }
        let source = restore::checked_volume(host, m, &disk.id).map_err(|_| UNKNOWN)?;
        if now.root.is_none()
            && let Some(source) = source
            && source.state == "available"
            && source.attachments.is_empty()
            && source.machine.is_some()
            && source.size == disk.size
        {
            if now.launch == m.launch {
                return Ok(());
            }
            restore::rescue(host, &now, &source)
                .map_err(|_| "The changed boot disk needs reattachment.")?;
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
        // Once deletion has started the source cannot be attached. It
        // can stay visible in that state for over half an hour (D262 S19).
        for _ in 0..60 {
            let Some(seen) = restore::checked_volume(host, m, &disk.id).map_err(|_| UNKNOWN)?
            else {
                return Ok((away, saved.size));
            };
            if !seen.attachments.is_empty()
                || seen.size != disk.size
                || seen.machine != disk.machine
            {
                return Err(CHANGED);
            }
            if matches!(seen.state.as_str(), "deleting" | "deleted") {
                return Ok((away, saved.size));
            }
            restore::pause();
        }
        return Err(CHANGED);
    }
    Ok((away, saved.size))
}
