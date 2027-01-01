//! Check the entire inventory before the first change. Old and current
//! snapshots can coexist across calls, and a volume may still be there
//! while its snapshot is being made.

use std::collections::{BTreeMap, BTreeSet};

use agentspace_driver_ec2::limits::kept::{self, Snapshot};
use serde_json::{Value, json};

use super::machine::Machine;
use super::volumes::{self, Volume};
use super::{Check, Host, Pause};

const UNCERTAIN: Pause = Pause::Held("The host's kept snapshots could not be verified.");

/// The tag comes from the stopped observation before create-snapshot.
/// A missing tag on a machine needs independent proof from its stop time.
/// A save made with no machine can be reused while it is still gone.
pub(super) fn same_launch(saved: &Snapshot, machine: Option<&Machine>) -> bool {
    match (saved.launch.as_deref(), machine) {
        (Some(witness), Some(current)) => witness == current.launch,
        (None, Some(current)) => current.since.is_some_and(|stop| saved.started > stop),
        (Some(witness), None) => witness == "gone",
        (None, None) => false,
    }
}

#[derive(Default)]
pub(super) struct Disk {
    pub volume: Option<Volume>,
    pub copies: Vec<Snapshot>,
}

impl Disk {
    pub fn before(&self, due: i64) -> bool {
        self.volume
            .as_ref()
            .is_none_or(|v| v.created < due && v.after_end.is_none_or(|at| at < due))
    }

    fn record(&self, name: &str) -> Check<Value> {
        let (gib, became) = match &self.volume {
            Some(volume) => (volume.gib, "there"),
            None => {
                let last = self
                    .copies
                    .iter()
                    .max_by_key(|s| (s.end, s.started))
                    .ok_or(UNCERTAIN)?;
                (
                    last.gib,
                    if last.state == "completed" {
                        "kept"
                    } else {
                        "saving"
                    },
                )
            }
        };
        Ok(json!({"name":name,"gib":gib,"became":became}))
    }

    fn verify(&self, due: i64, machine: Option<&Machine>, retain: bool) -> Check<()> {
        // A disk of a later lease cannot turn a typo in an old release
        // into authority to delete the other disks of that hold.
        if retain && !self.before(due) && !self.copies.iter().any(|s| s.state == "completed") {
            return Err(Pause::Held(
                "A name to keep belongs only to a newer volume.",
            ));
        }
        for saved in &self.copies {
            // A different volume at this name is a successor only if
            // AWS links it to a completed copy of that source.
            if saved.end < due
                && let Some(volume) = &self.volume
                && volume.id != saved.volume
                && !self.copies.iter().any(|s| {
                    s.volume == saved.volume
                        && s.state == "completed"
                        && volume.origin.as_ref() == Some(&s.id)
                        && volume.gib >= s.gib
                })
            {
                return Err(Pause::Held("The disk did not come from its kept snapshot."));
            }
            if saved.end > due || (saved.end < due && saved.started >= due) {
                return Err(Pause::Held("A kept snapshot may belong to a later hold."));
            }
            // A delayed instance answer can make an older launch look
            // current again. Never prune evidence of a later start.
            if let (Some(witness), Some(current)) = (&saved.launch, machine)
                && (if witness == "gone" {
                    saved.started >= kept::aws_time(&current.launch).ok_or(UNCERTAIN)?
                } else {
                    kept::aws_instant(witness).ok_or(UNCERTAIN)?
                        > kept::aws_instant(&current.launch).ok_or(UNCERTAIN)?
                })
            {
                return Err(Pause::Held("A snapshot records a later machine launch."));
            }
            if saved.end == due {
                if !retain {
                    return Err(Pause::Held(
                        "The names to keep disagree with a snapshot of this hold.",
                    ));
                }
                if let Some(volume) = &self.volume
                    && self.before(due)
                    && (saved.volume != volume.id
                        || saved.gib != volume.gib
                        || saved.started < volume.created
                        || (same_launch(saved, machine)
                            && machine
                                .and_then(|m| m.since)
                                .is_some_and(|stop| saved.started <= stop)))
                {
                    return Err(Pause::Held(
                        "A snapshot does not match the stopped host's volume.",
                    ));
                }
            }
        }
        // Z5. An error is never the replacement for another snapshot.
        if !retain
            && self.copies.iter().any(|s| s.state == "error")
            && !self.copies.iter().any(|s| s.state == "completed")
        {
            return Err(Pause::Held(
                "A failed snapshot has no complete replacement.",
            ));
        }
        if self.volume.is_none() {
            let latest = self.copies.iter().map(|s| s.end).max().ok_or(UNCERTAIN)?;
            if !self
                .copies
                .iter()
                .any(|s| s.end == latest && s.state == "completed")
            {
                return Err(Pause::Held(
                    "A kept disk has no volume or complete snapshot of its latest hold.",
                ));
            }
        }
        Ok(())
    }
}

pub(super) fn read(
    host: &Host<'_>,
    machine: Option<&Machine>,
    due: i64,
    keep: &BTreeSet<String>,
    report: &mut Vec<Value>,
) -> Check<BTreeMap<String, Disk>> {
    let snapshots =
        kept::inventory(host.aws, host.region, &host.key.project).map_err(|_| UNCERTAIN)?;
    let volumes = volumes::read(host, machine, &snapshots)?;
    let mut disks = BTreeMap::new();
    let mut source_names = BTreeMap::new();
    for (name, volume) in volumes {
        source_names.insert(volume.id.clone(), name.clone());
        disks.insert(
            name,
            Disk {
                volume: Some(volume),
                copies: Vec::new(),
            },
        );
    }
    for (owner, saved) in snapshots {
        if owner != *host.key {
            continue;
        }
        if source_names
            .entry(saved.volume.clone())
            .or_insert_with(|| saved.name.clone())
            != &saved.name
        {
            return Err(UNCERTAIN);
        }
        disks
            .entry(saved.name.clone())
            .or_default()
            .copies
            .push(saved);
    }
    for (name, disk) in &mut disks {
        // Prune the oldest first. Even an interrupted deletion leaves
        // the newest whole generation until the very last call.
        disk.copies.sort_by_key(|s| {
            (
                s.state == "completed",
                disk.volume.as_ref().and_then(|v| v.origin.as_ref()) == Some(&s.id),
                s.end,
                s.started,
            )
        });
        report.push(disk.record(name)?);
    }
    if !keep.iter().all(|name| disks.contains_key(name)) {
        return Err(Pause::Held(
            "A name to keep has no disk or snapshot on this host.",
        ));
    }
    for (name, disk) in &disks {
        disk.verify(due, machine, keep.contains(name))?;
    }
    Ok(disks)
}
