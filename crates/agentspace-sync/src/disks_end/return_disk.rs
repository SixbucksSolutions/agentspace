//! A kept data disk returns on the next hold (D265 H8).
use std::collections::{BTreeMap, BTreeSet};

use agentspace_driver_ec2::limits::kept::{self, Snapshot};
use agentspace_operator_api::Failure;
use agentspace_values::check_disk_gib;

use crate::disks::{Asked, Disk, HostDisks, Instance, Restore};

fn uncertain() -> Failure {
    crate::step_failed("agentspace: The kept disk and its source could not be verified.")
}

/// A pending save still has its source. If the volume is gone, only a
/// complete snapshot of the latest generation can stand for it.
fn latest(rows: &[Snapshot]) -> Result<&Snapshot, Failure> {
    rows.iter()
        .max_by_key(|s| (s.end, s.state == "completed", s.started, &s.id))
        .ok_or_else(uncertain)
}

/// The caller MUST hold the run lock (RFC 2119). A put-away disk
/// reserves its name even if its return is interrupted.
pub fn bring_back(
    disks: &HostDisks<'_>,
    instance: &mut Instance,
    asked: &[Asked<'_>],
) -> Result<Vec<Disk>, Failure> {
    bring_back_for_run(disks, instance, asked, &BTreeSet::new(), |_| {})
}

/// Report the volumes actually mounted, so a later lease in this run
/// can grow one without ever asking for a fresh disk at the same name.
pub(crate) fn bring_back_for_run(
    disks: &HostDisks<'_>,
    instance: &mut Instance,
    asked: &[Asked<'_>],
    keep: &BTreeSet<String>,
    mut mounted: impl FnMut(&Disk),
) -> Result<Vec<Disk>, Failure> {
    let mut by_name: BTreeMap<String, Vec<Snapshot>> = BTreeMap::new();
    for row in kept::read(disks.aws, disks.region, disks.key)? {
        by_name.entry(row.name.clone()).or_default().push(row);
    }
    let there = disks.read()?;
    if by_name.is_empty() && keep.is_empty() {
        return Ok(there);
    }
    if instance.state != "running" {
        return Err(uncertain());
    }
    crate::disk_gate::may_change_disks(
        disks.aws,
        disks.region,
        &disks.key.stack_name(),
        &disks.key.host_name(),
        Some(&instance.state),
    )?;
    let mut names = BTreeSet::new();
    for disk in &there {
        if !names.insert(&disk.name)
            || disk
                .new_name
                .as_ref()
                .is_some_and(|name| by_name.contains_key(name))
        {
            return Err(uncertain());
        }
    }
    let mut plan = Vec::new();
    let mut sources = BTreeSet::new();
    // A lease can arrive before the first snapshot request. The
    // verified source then has no snapshot tag to identify it. Bind
    // the return to this volume before placing even a plain lease.
    for name in keep.iter().filter(|name| !by_name.contains_key(*name)) {
        let disk = there
            .iter()
            .find(|d| d.name == *name)
            .ok_or_else(uncertain)?;
        if !disk.verified_tags || disk.new_name.is_some() || !sources.insert(&disk.id) {
            return Err(uncertain());
        }
        let mut gib = i32::try_from(disk.gib).map_err(|_| uncertain())?;
        for request in asked.iter().filter(|a| a.name == name) {
            check_disk_gib(&disks.key.platform, request.gib).map_err(|_| uncertain())?;
            gib = gib.max(request.gib);
        }
        plan.push((Asked { name, gib }, None, Some(disk.id.as_str())));
    }
    for (name, rows) in &by_name {
        names.insert(name);
        let last = latest(rows)?;
        if names.len() > 4
            || !sources.insert(&last.volume)
            || there.iter().any(|d| d.id == last.volume && &d.name != name)
        {
            return Err(uncertain());
        }
        let existing = there.iter().find(|d| &d.name == name);
        let mut gib = i32::try_from(last.gib).map_err(|_| uncertain())?;
        if let Some(disk) = existing {
            if !disk.verified_tags || disk.new_name.is_some() || disk.gib < last.gib {
                return Err(uncertain());
            }
            gib = i32::try_from(disk.gib).map_err(|_| uncertain())?;
        }
        for request in asked.iter().filter(|a| a.name == name) {
            check_disk_gib(&disks.key.platform, request.gib).map_err(|_| uncertain())?;
            gib = gib.max(request.gib);
        }
        let (restore, original) = if existing.is_some_and(|d| d.id == last.volume) {
            (None, Some(last.volume.as_str()))
        } else {
            if last.state != "completed" {
                return Err(uncertain());
            }
            // A second copy can become visible after a successful
            // return. Match the exact copy within this generation.
            let restore = if let Some(disk) = existing {
                rows.iter()
                    .filter(|s| s.end == last.end && s.state == "completed")
                    .map(|s| Restore::kept(&s.id, existing))
                    .find(|restore| restore.check(disk).is_ok())
                    .ok_or_else(uncertain)?
            } else {
                Restore::kept(&last.id, None)
            };
            (Some(restore), None)
        };
        plan.push((Asked { name, gib }, restore, original));
    }
    for (request, restore, original) in &plan {
        disks
            .make_disk(instance, request, restore.as_ref(), *original)
            .map_err(|e| e.failure)?;
    }
    let after = disks.read()?;
    for (request, restore, original) in plan {
        let mut matches = after.iter().filter(|d| d.name == request.name);
        let disk = matches.next().ok_or_else(uncertain)?;
        if matches.next().is_some()
            || !disk.verified_tags
            || disk.gib < i64::from(request.gib)
            || disk.place(&instance.id) != crate::disks::Place::AttachedHere
            || original.is_some_and(|id| disk.id != id)
        {
            return Err(uncertain());
        }
        if let Some(copy) = restore {
            copy.check(disk)?;
        }
        mounted(disk);
    }
    Ok(after)
}
