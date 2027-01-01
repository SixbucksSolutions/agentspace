//! A confirmed retire owns every generation of the host's boot disk (D268 J19).
//! RFC 2119 keywords apply. The stack MUST be gone and provision.lock held.
//! A failed read, a doubtful owner or a deletion still in progress MUST leave
//! the host record for a retry. No local observation decides what to delete.

use std::collections::BTreeMap;
use std::time::Duration;

use agentspace_driver_ec2::limits::boot;

use super::{Call, Failure, Host, HostKey, Output, Parts, fail, rerun_line};

fn uncertain(key: &HostKey) -> Failure {
    fail(format!(
        "agentspace: Could not confirm removal of the boot disk and its snapshots for '{}'. The record is kept. Check the boot resources and run '{}' again.",
        key.host_name(),
        rerun_line(key)
    ))
}

fn attached(key: &HostKey) -> Failure {
    fail(format!(
        "agentspace: A boot volume of '{}' is still attached. It and the record are kept. Check the attachment and run '{}' again.",
        key.host_name(),
        rerun_line(key)
    ))
}

/// A source tagged before detach may exist without a snapshot by the time
/// of a retry. List volumes independently of the snapshot inventory.
fn volumes(
    parts: &Parts,
    key: &HostKey,
    record: &Host,
    start: Duration,
) -> Result<BTreeMap<String, bool>, Failure> {
    loop {
        if let Some(disks) = inventory(parts, key, record)? {
            return Ok(disks);
        }
        // Stack deletion can finish while EC2 still reports a root attached.
        if parts.clock.now().saturating_sub(start) >= Duration::from_secs(60) {
            return Err(attached(key));
        }
        parts.clock.sleep(Duration::from_secs(2));
    }
}

fn inventory(
    parts: &Parts,
    key: &HostKey,
    record: &Host,
) -> Result<Option<BTreeMap<String, bool>>, Failure> {
    let host = key.host_name();
    let answer = parts
        .aws
        .call(&Call {
            region: record.region(),
            service: "ec2",
            operation: "describe-volumes",
            args: &[
                "--filters",
                &format!("Name=tag:agentspace-boot,Values={host}"),
            ],
            output: Output::Json,
        })
        .map_err(Failure::from)?;
    let mut ids = BTreeMap::new();
    if !answer["NextToken"].is_null() {
        return Err(uncertain(key));
    }
    for row in answer["Volumes"].as_array().ok_or_else(|| uncertain(key))? {
        let tags = boot::tags(row).ok_or_else(|| uncertain(key))?;
        let id = row["VolumeId"].as_str().ok_or_else(|| uncertain(key))?;
        if !row["Attachments"]
            .as_array()
            .ok_or_else(|| uncertain(key))?
            .is_empty()
        {
            return Ok(None);
        }
        let available = match row["State"].as_str() {
            // EC2 can clear Attachments before the volume state catches up.
            Some("in-use") => return Ok(None),
            Some("available") => true,
            Some("deleting" | "deleted") => false,
            _ => return Err(uncertain(key)),
        };
        if tags.get("agentspace-boot") != Some(&host.as_str())
            || !tags
                .get("agentspace-boot-machine")
                .is_some_and(|id| boot::valid_id(id, "i-"))
            || tags.contains_key("agentspace-boot-launch")
            || !boot::valid_id(id, "vol-")
            || ids.insert(id.to_string(), available).is_some()
            || row["Encrypted"] != true
            || row["VolumeType"] != "gp3"
        {
            return Err(uncertain(key));
        }
    }
    // A deleted disk can remain listed as deleting for over half an hour (D262 S19).
    ids.retain(|_, available| *available);
    Ok(Some(ids))
}

pub(super) fn remove(parts: &Parts, key: &HostKey, record: &Host) -> Result<(), Failure> {
    let region = record.region();
    let start = parts.clock.now();
    let disks = volumes(parts, key, record, start)?;
    let snapshots = boot::read(parts.aws, region, key)?;
    if disks.is_empty() && snapshots.is_empty() {
        return Ok(());
    }
    let delete = |operation: &str, flag: &str, id: &str| {
        parts
            .aws
            .call(&Call {
                region,
                service: "ec2",
                operation,
                args: &[flag, id],
                output: Output::Checked,
            })
            .map_err(Failure::from)
    };
    for id in disks.keys() {
        delete("delete-volume", "--volume-id", id)?;
    }
    for snapshot in &snapshots {
        delete("delete-snapshot", "--snapshot-id", &snapshot.id)?;
    }
    // A successful request is not proof that deletion has finished.
    loop {
        if volumes(parts, key, record, start)?.is_empty()
            && boot::read(parts.aws, region, key)?.is_empty()
        {
            return Ok(());
        }
        if parts.clock.now().saturating_sub(start) >= Duration::from_secs(60) {
            return Err(uncertain(key));
        }
        parts.clock.sleep(Duration::from_secs(2));
    }
}
