//! `disk` (docs/operator.md, disk; D206 E2 to E6, D209 X7 to X14, D219, D230 X2): the disks a project
//! adds to its host, and `retire`'s refusal of a host that still has one (D206 E5, D209 X14).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **What makes or raises a disk is [`agentspace_sync::disks`]'s**, which a lease's setup calls too, and
//!   so are the read, the waits and the host's step that the other forms share with it. Here are the
//!   command's own: the list, `-Grow`, `-Rename`, `-Remove` and `retire`'s refusal.
//! - **Everything but the list holds the host's `provision.lock`**, one try, to its end, so it never
//!   runs beside a provisioning run, a deploy, a retire or another `disk`.
//! - **No form but the list changes a disk while the host's stack changes or its machine starts** (D252
//!   A8), which it asks right before its first change, the host's own step among those.
//! - **A grow adds, so one whose host step failed is finished by an add of the size the disk then has**,
//!   and its failure says so.
//! - **A rename is the host's first and AWS's second** (D219 N5), so a volume that AWS calls by the new
//!   name is always one the host has renamed. The mark that goes on it before either changes nothing.
//! - **A delete MUST NOT follow a detach that was not read as finished**, nor a release the host
//!   refused.
//! - **A Linux host looks for work that is only on a disk before it lets go of it** (D209 X13), so a
//!   removal nobody can look for is refused, and `-DiscardWork` alone goes past that, a host that does not
//!   answer included, whose machine it stops when no live lease is on it (D252 A11). Once the host has
//!   looked and let go, every failure says that `-DiscardWork` finishes the removal, since the host
//!   cannot look a second time at a disk that is detached.
//! - **A host is gone when AWS answers that its stack, or the instance its stack names, is not there.** A
//!   read that failed MUST NOT be taken for that, and refuses the removal.

use std::collections::BTreeMap;
use std::time::Duration;

use agentspace_box::instance_id_from_stack;
use agentspace_driver_ec2::limits::kept::{self, Snapshot};
use agentspace_hosts::HostKey;
use agentspace_operator_api::{CallerFailure, DiskStep, Failure};
use agentspace_sync::disk_gate::may_change_disks;
use agentspace_sync::disks::{
    AGAIN, Asked, Disk, HostDisks, Instance, PAUSE, Place, command_line, label, read, remove_line,
};
use agentspace_sync::disks_end::{self, Caller};
use agentspace_values::{disk_letter, disk_max_gib};

use crate::cli::{DiskAction, WINDOWS_AMD64};
use crate::commands::{HostRef, Parts, instance_id, not_built, sign, stop};
use crate::retire::{fail, refuse_a_live_lease, take_run_lock};

/// ssh's own exit code when it could not reach the host or lost it. The host's program never exits with it.
const SSH_FAILED: i32 = 255;
/// The pause before a host that no ssh reached is asked once more.
const ASK_AGAIN: Duration = Duration::from_secs(15);
/// The longest wait for a machine that does not answer to stop, counted from the wait's first read. AWS itself
/// forces a stop that takes its system too long.
const STOP_DEADLINE: Duration = Duration::from_secs(10 * 60);

/// The refusal of a change of the host's disks while its stack changes or its instance, in `state`, starts.
fn may_change(parts: &Parts, host: &HostRef, state: Option<&str>) -> Result<(), Failure> {
    let name = host.host_name();
    may_change_disks(parts.aws, &host.region, &host.stack, &name, state)
}

/// The host's instance, once it is known to be running and its disks may be changed; otherwise the refusal
/// of an add, a grow or a rename, before anything is changed.
fn running(parts: &Parts, host: &HostRef, disks: &HostDisks) -> Result<Instance, Failure> {
    let instance = disks.instance(&instance_id(parts, host)?)?;
    if !matches!(instance.state.as_str(), "running" | "pending") {
        return Err(fail(format!(
            "agentspace: Host '{}' is not running, so no disk was changed; take a lease first, then run this again.",
            host.host_name()
        )));
    }
    may_change(parts, host, Some(&instance.state))?;
    Ok(instance)
}

/// The whole command that adds the disk at `gib` GiB, the size it has or was just grown to.
fn add_line(key: &HostKey, disk: &Disk, gib: i64) -> String {
    format!("{} -Add {} -GiB {gib}", command_line(key), disk.name)
}

/// `disk`, for the host whose record was found.
pub(crate) fn disk(parts: &Parts, host: &HostRef, action: DiskAction) -> Result<(), Failure> {
    if let DiskAction::End { dry_run } = action {
        return end(parts, host, dry_run);
    }
    let disks = HostDisks {
        after_end: None,
        aws: parts.aws,
        region: &host.region,
        say: parts.say,
        warned: &Default::default(),
        clock: parts.clock,
        remote: parts.remote,
        seam: parts.reach.seam(&host.key.platform).ok_or_else(not_built)?,
        key: &host.key,
        alias: &host.alias,
        sign: &|| sign(parts, host),
    };
    if action == DiskAction::List {
        return list(parts, &disks);
    }
    let _lock = take_run_lock(&parts.ctx.home, &host.key, "no disk was changed")?;
    match &action {
        DiskAction::List | DiskAction::End { .. } => Ok(()),
        DiskAction::Add { name, gib } => {
            let mut instance = running(parts, host, &disks)?;
            let saved = kept::read(parts.aws, &host.region, &host.key)?;
            if !saved.is_empty() {
                let volumes = disks.read()?;
                let away = put_away(&volumes, &saved);
                if away.contains_key(name.as_str()) {
                    return Err(fail(format!(
                        "agentspace: Disk {} is put away. Take a lease to bring it back before an add.",
                        label(name)
                    )));
                }
                if saved.iter().any(|s| s.name == *name) {
                    let Some(disk) = disks.one_of(volumes, name)?.filter(|d| d.verified_tags)
                    else {
                        return Err(fail(format!(
                            "agentspace: Cannot verify the volume of kept disk {}.",
                            label(name)
                        )));
                    };
                    return disks
                        .make_or_raise_existing(&mut instance, &Asked { name, gib: *gib }, &disk.id)
                        .map_err(|e| e.failure);
                }
                if volumes.len() + away.len() >= 4
                    && !volumes
                        .iter()
                        .any(|d| d.name == *name || d.new_name.as_ref() == Some(name))
                {
                    return Err(fail(format!(
                        "agentspace: Host '{}' already has four disks including those put away, so no disk was made.",
                        host.host_name()
                    )));
                }
            }
            disks
                .make_or_raise(&mut instance, &Asked { name, gib: *gib })
                .map_err(|e| e.failure)
        }
        DiskAction::Grow { name, gib } => grow(parts, host, &disks, name, i64::from(*gib)),
        DiskAction::Rename { name, to } => rename(parts, host, &disks, name, to),
        DiskAction::Remove { name, discard_work } => {
            remove(parts, host, &disks, name, *discard_work)
        }
    }
}

pub(crate) fn end_target<'a>(
    parts: &'a Parts,
    host: &'a HostRef,
    state_dir: &'a std::path::Path,
    aws_time: &'a dyn Fn(&str) -> Option<i64>,
) -> disks_end::Host<'a> {
    disks_end::Host {
        aws: parts.aws,
        key: &host.key,
        region: &host.region,
        stack: &host.stack,
        home: &parts.ctx.home,
        state_dir,
        now: crate::status::unix_seconds(parts.clock.utc_now()),
        aws_time,
    }
}

/// D265 H13. The lease check and the entire end share this run lock.
/// An absent lock is harmless for a dry run with no hold. It MUST NOT create one.
fn end(parts: &Parts, host: &HostRef, dry_run: bool) -> Result<(), Failure> {
    let home = &parts.ctx.home;
    let key = &host.key;
    let busy =
        || fail("Nothing was ended: the host's provisioning lock is busy or unreadable.".into());
    let provision = if dry_run {
        agentspace_hosts::existing_run_lock_keyed(home, key).map_err(|_| busy())?
    } else {
        Some(
            agentspace_hosts::try_run_lock_keyed(home, key)
                .map_err(|_| busy())?
                .ok_or_else(busy)?,
        )
    };
    let current =
        crate::cache::read_registry(home).and_then(|hosts| crate::commands::resolve(&hosts, key));
    if current.as_ref().ok() != Some(host) {
        return Err(fail(
            "Nothing was ended: the host record changed or could not be read.".into(),
        ));
    }
    let state_dir = parts.reach.lease_state_dir(parts.ctx);
    let clock = |region: &str| disks_end::ec2_time(region, &parts.ctx.system_root);
    let target = end_target(parts, host, &state_dir, &clock);
    let caller = if provision.is_none() {
        Caller::DryRunWithoutLock
    } else if dry_run {
        Caller::DryRun
    } else {
        Caller::Command
    };
    let outcome = disks_end::apply_hold(&target, caller)?;
    if dry_run {
        for line in disks_end::dry_lines(&target, &outcome.report, &outcome.keep) {
            parts.report.report(&line);
        }
    } else if outcome.end.is_none() {
        parts.say.progress("No disk is due to end.", None);
    } else if let Some(reason) = outcome.report["why"].as_str() {
        parts.say.progress(reason, None);
    } else {
        parts.say.progress("The disk end is complete.", None);
    }
    Ok(())
}

/// A volume takes precedence over a snapshot of the same name (D265 H8).
/// List and retire show a disk only once, even during a change of generation.
fn put_away<'a>(volumes: &[Disk], saved: &'a [Snapshot]) -> BTreeMap<&'a str, &'a Snapshot> {
    let mut away = BTreeMap::<&str, &Snapshot>::new();
    for snapshot in saved {
        if volumes.iter().any(|disk| disk.name == snapshot.name) {
            continue;
        }
        let row = away.entry(&snapshot.name).or_insert(snapshot);
        if (snapshot.end, snapshot.started) > (row.end, row.started) {
            *row = snapshot;
        }
    }
    away
}

enum Listed<'a> {
    Volume(&'a Disk),
    Saved(&'a Snapshot),
}

impl Listed<'_> {
    fn name(&self) -> &str {
        match self {
            Self::Volume(disk) => &disk.name,
            Self::Saved(snapshot) => &snapshot.name,
        }
    }
}

fn inventory<'a>(disks: &'a [Disk], saved: &'a [Snapshot]) -> Vec<Listed<'a>> {
    let mut rows: Vec<_> = disks
        .iter()
        .map(Listed::Volume)
        .chain(put_away(disks, saved).into_values().map(Listed::Saved))
        .collect();
    // Letters D to G precede names, including a name that starts with a digit.
    let order = |row: &Listed| disk_letter(row.name()).is_none();
    rows.sort_by(|a, b| order(a).cmp(&order(b)).then_with(|| a.name().cmp(b.name())));
    rows
}

fn saved_state(snapshot: &Snapshot) -> &'static str {
    match snapshot.state.as_str() {
        "completed" => "put away",
        "pending" => "saving",
        _ => "snapshot failed",
    }
}

/// The host's disks on the report's channel, whatever `-Quiet` says, their labels in one column.
fn list(parts: &Parts, host: &HostDisks) -> Result<(), Failure> {
    let disks = host.read()?;
    let saved = kept::read(parts.aws, host.region, host.key)?;
    let rows = inventory(&disks, &saved);
    if rows.is_empty() {
        parts.report.report("Disks     none");
    }
    let labels = rows.iter().map(|row| label(row.name()).len() + 1);
    let width = labels.max().unwrap_or(0).max(10);
    for row in rows {
        let details = match row {
            Listed::Volume(disk) => {
                let state = match disk.state.as_str() {
                    "in-use" => "attached",
                    "available" => "not attached",
                    other => other,
                };
                let iops = disk.iops.map_or(String::new(), |n| format!(", {n} IOPS"));
                let mbps = disk.mbps.map_or(String::new(), |n| format!(", {n} MiB/s"));
                format!(
                    "{} GiB {}{iops}{mbps} ({}), {state}",
                    disk.gib, disk.kind, disk.id
                )
            }
            Listed::Saved(snapshot) => format!("{} GiB, {}", snapshot.gib, saved_state(snapshot)),
        };
        parts
            .report
            .report(&format!("{:<width$}{details}", label(row.name())));
    }
    Ok(())
}

fn grow(
    parts: &Parts,
    host: &HostRef,
    disks: &HostDisks,
    which: &str,
    more: i64,
) -> Result<(), Failure> {
    let (name, label) = (host.host_name(), label(which));
    let instance = running(parts, host, disks)?;
    let Some(disk) = disks.find(which)? else {
        // No new Linux disk gets a letter (D219 N4).
        let add = if host.key.platform != WINDOWS_AMD64 && disk_letter(which).is_some() {
            "disk -Add makes one, by a name"
        } else {
            &format!("disk -Add {which} makes one")
        };
        return Err(fail(format!(
            "agentspace: Host '{name}' has no disk {label}; {add}."
        )));
    };
    if disk.place(&instance.id) != Place::AttachedHere {
        return Err(fail(format!(
            "agentspace: Disk {label} of '{name}' is not attached to it, so it was not grown; run '{}' first.",
            add_line(&host.key, &disk, disk.gib)
        )));
    }
    let total = disk.gib + more;
    let max = disk_max_gib(&host.key.platform);
    if total > i64::from(max) {
        return Err(fail(format!(
            "agentspace: Disk {label} is {} GiB and would be {total} GiB, more than the {max} GiB a disk can be; nothing was changed.",
            disk.gib
        )));
    }
    parts.say.progress(
        &format!("Growing disk {label} from {} to {total} GiB...", disk.gib),
        None,
    );
    // The last change can be this growth, whose answer was lost, and the same line would add again.
    let once_finished = format!(
        "that change may be this growth, so see the disk's size with '{}' once it has finished, before you grow it again",
        command_line(&host.key)
    );
    disks
        .modify(&disk, &["--size", &total.to_string()], &once_finished)
        .map_err(|e| e.failure)?;
    // The volume has grown, so a second -Grow would add again: every failure from here on ends in the
    // line that says so, the cause's own line, when there is one, before it.
    let not_grown = Failure {
        message: format!(
            "agentspace: Disk {label} is already {total} GiB, but its file system was not grown; do not grow it again. Run '{}' to finish.",
            add_line(&host.key, &disk, total)
        ),
        caller: CallerFailure::CouldNotReach,
    };
    match disks.set_up(&disk, total) {
        Ok(0) => {}
        Ok(_) => return Err(not_grown),
        Err(cause) => {
            parts.report.failure(&cause);
            return Err(not_grown);
        }
    }
    parts
        .say
        .progress(&format!("Disk {label} is ready on '{name}'."), None);
    Ok(())
}

/// `-Rename` of a Linux host's disk from `old`, a letter or a name, to the name `to` (D219 N5). Each step
/// finds its work done or does it, so a run that stopped is finished by the same command.
fn rename(
    parts: &Parts,
    host: &HostRef,
    disks: &HostDisks,
    old: &str,
    to: &str,
) -> Result<(), Failure> {
    let saved = kept::read(parts.aws, &host.region, &host.key)?;
    if saved.iter().any(|s| s.name == old || s.name == to) {
        return rename_saved(parts, host, disks, old, to, saved);
    }
    let (name, label) = (host.host_name(), label(old));
    let instance = running(parts, host, disks)?;
    let read = disks.read()?;
    let marked = read
        .iter()
        .find(|disk| disk.name != old && disk.new_name.as_deref() == Some(to))
        .map(Disk::label);
    let from = disks.one_of(read.clone(), old)?;
    let tagged = match (from, disks.one_of(read, to)?) {
        (Some(_), Some(_)) => {
            return Err(fail(format!(
                "agentspace: Host '{name}' already has a disk {to}, so disk {label} was not renamed and nothing was changed."
            )));
        }
        (None, None) => {
            return Err(fail(format!(
                "agentspace: Host '{name}' has no disk {label}, so nothing was renamed."
            )));
        }
        // AWS calls it by its new name, so the host has done its part. Its own mark says that the old
        // tags are still there; one for yet another name is a later rename's.
        (None, Some(disk)) => {
            if disk.new_name.as_deref() != Some(to) {
                parts.say.progress(
                    &format!(
                        "Host '{name}' has no disk {label} and has a disk {to} already; there is nothing to rename."
                    ),
                    None,
                );
                return Ok(());
            }
            disks.drop_old_tags(&disk, old, to)
        }
        (Some(disk), None) => {
            if let Some(other) = marked {
                return Err(fail(format!(
                    "agentspace: Disk {other} of '{name}' is being renamed to {to}, so disk {label} was not renamed and nothing was changed."
                )));
            }
            // A mark MUST NOT be replaced while it is the one thing that finds the disk by that name. One for
            // the name it has already finds nothing more.
            if let Some(other) = &disk.new_name
                && other != to
                && *other != disk.name
            {
                return Err(fail(format!(
                    "agentspace: Disk {label} of '{name}' is being renamed to {other}, so it was not given another name. Run '{}' first, then rename it again.",
                    disks.rename_line(old, other)
                )));
            }
            if disk.place(&instance.id) != Place::AttachedHere {
                // An add of a marked disk's new name attaches it wherever its rename stopped. The host
                // may have renamed it, and would then refuse the old name.
                let mut disk = disk;
                if let Some(mark) = disk.new_name.take() {
                    disk.name = mark;
                }
                return Err(fail(format!(
                    "agentspace: Disk {label} of '{name}' is not attached to it, so it was not renamed; run '{}' first.",
                    add_line(&host.key, &disk, disk.gib)
                )));
            }
            disks.mark(&disk, to)?;
            parts.say.progress(
                &format!("Renaming disk {label} to {to} on the host..."),
                None,
            );
            let step = DiskStep::Rename {
                volume: &disk.id,
                to,
            };
            if disks.on_the_host(step, None)? != 0 {
                return Err(Failure {
                    message: format!(
                        "agentspace: The host did not rename disk {label}, so it is still called that. The lines above say why; running the same command again goes on from there."
                    ),
                    caller: CallerFailure::CouldNotReach,
                });
            }
            disks.name_as_the_host_does(&disk, to)
        }
    };
    tagged.map_err(|e| {
        parts.report.failure(&e.cause);
        e.finish
    })?;
    parts.say.progress(
        &format!("Disk {label} of '{name}' is {to} now, at /data/{to}."),
        None,
    );
    parts.say.progress(
        &format!(
            "Change what still names /data/{}: each checkout with linked worktrees ('git worktree repair <path of each>'), the folder of a saved connection, and scripts.",
            old.to_lowercase()
        ),
        None,
    );
    Ok(())
}

/// A snapshot has no host step to release its files. A machine starting or
/// running may already be bringing the disk back, so only a stopped or gone
/// machine allows a change of a put-away disk.
fn check_put_away(parts: &Parts, host: &HostRef, disk: Option<&Disk>) -> Result<(), Failure> {
    let state_dir = parts.reach.lease_state_dir(parts.ctx);
    disks_end::check_stopped(&end_target(parts, host, &state_dir, &|_| None), disk)
}

/// Oldest first. After a cut the latest generation is still the one that
/// comes back, or no generation remains and the removal is finished.
fn generations(mut saved: Vec<Snapshot>, which: &str) -> Vec<Snapshot> {
    saved.retain(|s| s.name == which);
    saved.sort_by_key(|s| (s.end, s.started));
    saved
}

fn delete_saved(disks: &HostDisks, saved: &[Snapshot]) -> Result<(), Failure> {
    for snapshot in saved {
        disks.change("delete-snapshot", &["--snapshot-id", &snapshot.id])
            .map_err(|_| fail(format!(
                "agentspace: AWS did not confirm removal of a snapshot of disk {}. Run the same command again.",
                label(&snapshot.name)
            )))?;
    }
    Ok(())
}

/// Only one tag changes. A name on a volume as well as a snapshot would
/// need two separate writes, leaving a different disk at each name on a cut.
fn rename_saved(
    parts: &Parts,
    host: &HostRef,
    disks: &HostDisks,
    old: &str,
    to: &str,
    saved: Vec<Snapshot>,
) -> Result<(), Failure> {
    let volumes = disks.read()?;
    let reserved = |name: &str| {
        volumes
            .iter()
            .any(|d| d.name == name || d.new_name.as_deref() == Some(name))
    };
    let name = host.host_name();
    let already = saved.iter().any(|s| s.name == to);
    if reserved(to) || (already && (reserved(old) || saved.iter().any(|s| s.name == old))) {
        return Err(fail(format!(
            "agentspace: Host '{name}' already has a disk named or marked for {to}, so nothing was renamed."
        )));
    }
    if reserved(old) {
        return Err(fail(format!(
            "agentspace: Disk {} of '{name}' still has a volume. Finish putting it away before renaming it.",
            label(old)
        )));
    }
    let from = generations(saved, old);
    let Some((latest, older)) = from.split_last() else {
        // The one retag may already have succeeded before a lost reply.
        parts.say.progress(
            &format!("Host '{name}' already has a disk {to}. There is nothing to rename."),
            None,
        );
        return Ok(());
    };
    if latest.state != "completed"
        || older
            .iter()
            .any(|s| s.state == "pending" || s.started >= latest.started)
    {
        return Err(fail(format!(
            "agentspace: Disk {} of '{name}' has no certain latest completed snapshot, so nothing was renamed.",
            label(old)
        )));
    }
    check_put_away(parts, host, None)?;
    delete_saved(disks, older)?;
    disks
        .change(
            "create-tags",
            &[
                "--resources",
                &latest.id,
                "--tags",
                &format!("Key=agentspace-kept,Value={to}"),
            ],
        )
        .map_err(|_| {
            fail(format!(
                "agentspace: AWS did not confirm the new name {to}. Run the same command again."
            ))
        })?;
    parts.say.progress(
        &format!("Disk {} of '{name}' is put away as {to} now.", label(old)),
        None,
    );
    Ok(())
}

fn remove(
    parts: &Parts,
    host: &HostRef,
    disks: &HostDisks,
    which: &str,
    discard_work: bool,
) -> Result<(), Failure> {
    let (name, label) = (host.host_name(), label(which));
    let volumes = disks.read()?;
    let saved = generations(kept::read(parts.aws, &host.region, &host.key)?, which);
    if !saved.is_empty() {
        if volumes
            .iter()
            .any(|d| d.name != which && d.new_name.as_deref() == Some(which))
        {
            return Err(fail(format!(
                "agentspace: A disk is being renamed to {label}, so nothing was removed."
            )));
        }
        if host.key.platform != WINDOWS_AMD64 && !discard_work {
            return Err(fail(format!(
                "agentspace: Disk {label} of '{name}' has a kept snapshot and cannot be checked for work. Give -DiscardWork to delete it with no look."
            )));
        }
        let volume = disks.one_of(volumes, which)?;
        check_put_away(parts, host, volume.as_ref())?;
        if let Some(disk) = volume {
            return delete(disks, &disk, &saved, AGAIN);
        }
        delete_saved(disks, &saved)?;
        parts
            .say
            .progress(&format!("Disk {label} of '{name}' is gone."), None);
        return Ok(());
    }
    let Some(disk) = disks.one_of(volumes, which)? else {
        parts.say.progress(
            &format!("Host '{name}' has no disk {label}; there is nothing to remove."),
            None,
        );
        return Ok(());
    };
    if host.key.platform != WINDOWS_AMD64 {
        let_go_on_linux(parts, host, disks, &disk, discard_work)?;
        if discard_work {
            return delete(disks, &disk, &[], AGAIN);
        }
        // The host has looked, and has let go: what it looked at cannot be looked at again, so the same
        // command would be refused, and no line may say that it goes on.
        return delete(disks, &disk, &[], "").map_err(|cause| {
            parts.report.failure(&cause);
            Failure {
                message: format!(
                    "agentspace: The host found no work in git that is only on disk {label} of '{name}', and let go of it, but it is not deleted. Finish with {}.",
                    remove_line(&host.key, which, true)
                ),
                caller: CallerFailure::CouldNotReach,
            }
        });
    }
    let held = disk.attachment.as_ref().filter(|a| !a.leaving());
    let state = held.map(|a| disks.instance(&a.instance)).transpose()?;
    let state = state.map(|instance| instance.state);
    let runs = state.as_deref() == Some("running");
    // This host's step cannot make another instance let go of it.
    if let Some(attachment) = held.filter(|_| runs || state.as_deref() == Some("pending"))
        && attachment.instance != instance_id(parts, host)?
    {
        return Err(held_elsewhere(&name, &label));
    }
    may_change(parts, host, state.as_deref())?;
    if runs {
        let step = DiskStep::Release {
            volume: &disk.id,
            name: which,
            discard_work,
        };
        if disks.on_the_host(step, None)? != 0 {
            return Err(Failure {
                message: format!(
                    "agentspace: The host did not let go of disk {label}, so it was not removed. Stop the host with down, then run this again."
                ),
                caller: CallerFailure::CouldNotReach,
            });
        }
    }
    delete(disks, &disk, &[], AGAIN)
}

/// The refusal of a disk that another instance has, which runs or is about to.
fn held_elsewhere(name: &str, label: &str) -> Failure {
    fail(format!(
        "agentspace: Disk {label} of '{name}' is attached to another instance, which is running, so it was not removed; detach it from that one first."
    ))
}

/// What a read answers, or `None` when AWS answered it in `words`, which say that what was asked for is
/// not there. Every other failure stays one.
fn unless_gone<T>(read: Result<T, Failure>, words: &str) -> Result<Option<T>, Failure> {
    match read {
        Ok(answer) => Ok(Some(answer)),
        Err(cause) if cause.message.contains(words) => Ok(None),
        Err(cause) => Err(cause),
    }
}

/// The state of the host's own instance, or `None` when the host is gone: its stack does not exist, or
/// the instance the stack names is not there or is terminated. The ID in the host's record can be older
/// than the stack's instance, so that it is not there proves nothing until the stack is asked.
fn own_state(parts: &Parts, host: &HostRef, disks: &HostDisks) -> Result<Option<String>, Failure> {
    let no_stack = format!("Stack with id {} does not exist", host.stack);
    let state = |id: &str| -> Result<Option<String>, Failure> {
        let read = unless_gone(disks.instance(id), "(InvalidInstanceID.NotFound)")?;
        Ok(read
            .map(|instance| instance.state)
            .filter(|s| s != "terminated"))
    };
    let Some(noted) = unless_gone(instance_id(parts, host), &no_stack)? else {
        return Ok(None);
    };
    if let Some(state) = state(&noted)? {
        return Ok(Some(state));
    }
    let named = instance_id_from_stack(parts.aws, &host.region, &host.stack);
    match unless_gone(named, &no_stack)? {
        Some(id) if id != noted => state(&id),
        _ => Ok(None),
    }
}

/// A Linux host's part of a removal (D209 X13): it looks for work that is only on the disk and lets go
/// of it. A disk that nobody can look at is refused before any change. With `discard_work` nobody looks,
/// and the step runs on a running host whether or not the disk is attached to it, so that the host's own
/// record of the disk goes; with the host not running, or gone, there is no step. A host that runs and does not
/// answer is stopped first ([`stop_a_host_that_does_not_answer`]).
fn let_go_on_linux(
    parts: &Parts,
    host: &HostRef,
    disks: &HostDisks,
    disk: &Disk,
    discard_work: bool,
) -> Result<(), Failure> {
    let (name, label) = (host.host_name(), disk.label());
    let not_attached = || {
        fail(format!(
            "agentspace: Disk {label} of '{name}' is not attached to it, so nobody can look for work on it and it was not removed. Take a lease and run '{}', then remove it again; or give -DiscardWork to delete it with no look.",
            add_line(&host.key, disk, disk.gib)
        ))
    };
    let held = disk.attachment.as_ref().filter(|a| !a.leaving());
    if held.is_none() && !discard_work {
        return Err(not_attached());
    }
    let state = if discard_work && disk.detached() {
        // Only a disk that nothing has can be one whose host is gone.
        let Some(state) = own_state(parts, host, disks)? else {
            may_change(parts, host, None)?;
            parts.say.progress(
                &format!("Host '{name}' has no instance any more, so nothing was asked of it."),
                None,
            );
            return Ok(());
        };
        state
    } else {
        let own = instance_id(parts, host)?;
        if let Some(other) = held.filter(|a| a.instance != own) {
            let state = disks.instance(&other.instance)?.state;
            if matches!(state.as_str(), "running" | "pending") {
                return Err(held_elsewhere(&name, &label));
            }
            if !discard_work {
                return Err(not_attached());
            }
        }
        disks.instance(&own)?.state
    };
    if !discard_work && !matches!(state.as_str(), "running" | "pending") {
        return Err(fail(format!(
            "agentspace: Host '{name}' is not running, so nobody can look for work on disk {label} and it was not removed. Take a lease, then run this again; or give -DiscardWork to delete it with no look."
        )));
    }
    may_change(parts, host, Some(&state))?;
    if state != "running" {
        return Ok(());
    }
    let step = DiskStep::Release {
        volume: &disk.id,
        name: &disk.name,
        discard_work,
    };
    let exit = if discard_work {
        let_go_with_no_look(parts, disks, step)?
    } else {
        disks.on_the_host(step, None)?
    };
    match exit {
        0 => Ok(()),
        SSH_FAILED if discard_work => stop_a_host_that_does_not_answer(parts, host, disks, &label),
        _ => Err(Failure {
            message: format!(
                "agentspace: The host did not let go of disk {label}, so it was not removed. The lines above say why."
            ),
            caller: CallerFailure::CouldNotReach,
        }),
    }
}

/// The host's release of a disk with `-DiscardWork`: its exit code, asked a second time after a pause when no ssh
/// reached the host, since one that failed can be the laptop's own fault.
fn let_go_with_no_look(
    parts: &Parts,
    disks: &HostDisks,
    step: DiskStep<'_>,
) -> Result<i32, Failure> {
    let first = disks.on_the_host(step, None)?;
    if first != SSH_FAILED {
        return Ok(first);
    }
    parts.clock.sleep(ASK_AGAIN);
    disks.on_the_host(step, None)
}

/// What a removal with `-DiscardWork` does when no ssh reaches a host whose machine runs (D252 A11): it says so
/// once, stops the machine as `down` does, and waits until it has stopped, so that nothing there still writes to the
/// disk. **A host with a live lease MUST be left running:** sessions MAY work on it, and an ssh that failed twice is
/// no proof that they do not.
fn stop_a_host_that_does_not_answer(
    parts: &Parts,
    host: &HostRef,
    disks: &HostDisks,
    label: &str,
) -> Result<(), Failure> {
    let name = host.host_name();
    let outcome = format!(
        "was not stopped, though it does not answer, and disk {label} was not removed; release the lease first"
    );
    // The lease state lock is let go of before the first call to AWS, as every other command does.
    drop(refuse_a_live_lease(parts, &host.key, &outcome)?);
    parts.say.progress(
        &format!(
            "Host '{name}' does not answer, so its machine is being stopped, and disk {label} is removed with no look."
        ),
        None,
    );
    stop(parts, host)?;
    let id = instance_id(parts, host)?;
    let start = parts.clock.now();
    loop {
        let state = disks.instance(&id)?.state;
        if state == "stopped" || state == "terminated" {
            return Ok(());
        }
        let waited = parts.clock.now().saturating_sub(start);
        if waited >= STOP_DEADLINE {
            return Err(fail(format!(
                "agentspace: Waited 10 minutes for host '{name}' to stop, and it has not, so disk {label} was not removed{AGAIN}."
            )));
        }
        parts.clock.sleep(PAUSE.min(STOP_DEADLINE - waited));
    }
}

/// Detaches the volume, waits until it is read as detached, and deletes it. `then` ends the wait's own
/// failure, as [`HostDisks::wait`] says.
fn delete(disks: &HostDisks, disk: &Disk, saved: &[Snapshot], then: &str) -> Result<(), Failure> {
    let (name, label) = (disks.key.host_name(), disk.label());
    disks.say.progress(
        &format!("Removing disk {label} and everything on it..."),
        None,
    );
    if disk.attachment.as_ref().is_some_and(|a| !a.leaving()) {
        disks.change("detach-volume", &["--volume-id", &disk.id])?;
    }
    if !disk.detached() {
        // By its ID, so that what is deleted is what was read as detached.
        disks.wait(&disk.name, ("detached", then), |now| {
            Ok(now.id == disk.id && now.detached())
        })?;
    }
    // After a cut, a surviving volume still wins over every older snapshot.
    delete_saved(disks, saved)?;
    disks.change("delete-volume", &["--volume-id", &disk.id])?;
    disks
        .say
        .progress(&format!("Disk {label} of '{name}' is gone."), None);
    Ok(())
}

/// `retire`'s own read of the host's disks (D206 E5): a host that has one is refused, naming each, and
/// so is one whose disks cannot be read, with the read's own failure.
pub(crate) fn refuse_a_host_with_disks(
    parts: &Parts,
    key: &HostKey,
    region: &str,
) -> Result<(), Failure> {
    let disks = read(parts.aws, region, key, parts.say)?;
    let saved = kept::read(parts.aws, region, key)?;
    let rows = inventory(&disks, &saved);
    let named: Vec<String> = rows
        .iter()
        .map(|row| match row {
            Listed::Volume(disk) => format!("{} ({} GiB)", disk.label(), disk.gib),
            Listed::Saved(disk) => format!(
                "{} ({} GiB, {})",
                label(&disk.name),
                disk.gib,
                saved_state(disk)
            ),
        })
        .collect();
    let (Some(first), Some((last, rest))) = (rows.first(), named.split_last()) else {
        return Ok(());
    };
    let name = key.host_name();
    let still = if rest.is_empty() {
        format!("disk {last}")
    } else {
        format!("disks {} and {last}", rest.join(", "))
    };
    Err(fail(format!(
        "agentspace: Host '{name}' still has {still}, so it is not retired. Remove it first with {}.",
        remove_line(key, first.name(), false)
    )))
}

#[cfg(test)]
mod tests;
