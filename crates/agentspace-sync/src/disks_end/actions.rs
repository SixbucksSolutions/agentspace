//! Every write is recoverable from the next read. The source is detached
//! only after the replacement is complete. An older snapshot goes before
//! the source, so an interrupted deletion cannot bring old data back.

use std::collections::{BTreeMap, BTreeSet};

use agentspace_driver_ec2::limits::kept::Snapshot;
use agentspace_operator_api::{Call, Output};
use agentspace_state::format_time;
use serde_json::{Value, json};

use super::machine::Machine;
use super::plan::{Disk, same_launch};
use super::volumes::Volume;
use super::{Check, Host, Pause};

fn change(host: &Host<'_>, operation: &str, args: &[&str]) -> Check<()> {
    host.aws
        .call(&Call {
            region: host.region,
            service: "ec2",
            operation,
            args,
            output: Output::Checked,
        })
        .map(|_| ())
        .map_err(|_| Pause::Held("An EC2 disk change could not be confirmed."))
}

/// The tags go on in the same request that makes the snapshot. An answer
/// lost after AWS accepts it leaves a snapshot the next call can recognize.
fn save(
    host: &Host<'_>,
    machine: Option<&Machine>,
    due: i64,
    name: &str,
    volume: &Volume,
) -> Check<()> {
    let key = host.key;
    let owner = key
        .record_host()
        .map(|name| format!("{{Key=agentspace-host,Value={name}}},"))
        .unwrap_or_default();
    let launch = machine.map_or("gone", |m| m.launch.as_str());
    let tags = format!(
        "ResourceType=snapshot,Tags=[{{Key=agentspace-project,Value={}}},{{Key=agentspace-platform,Value={}}},{owner}{{Key=agentspace-kept-launch,Value={launch}}},{{Key=agentspace-kept,Value={name}}},{{Key=agentspace-kept-volume,Value={}}},{{Key=agentspace-kept-end,Value={}}},{{Key=Name,Value={}-{name} (kept)}}]",
        key.project,
        key.platform,
        volume.id,
        format_time(due),
        key.host_name()
    );
    change(
        host,
        "create-snapshot",
        &["--volume-id", &volume.id, "--tag-specifications", &tags],
    )
}

/// Several generations may coexist. The old one stays until the current
/// one is whole. A retry can have left two copies in the same second.
fn prune(host: &Host<'_>, copies: &[Snapshot], keep: Option<&Snapshot>) -> Check<()> {
    for saved in copies {
        if keep.is_some_and(|s| s.id == saved.id) {
            continue;
        }
        change(host, "delete-snapshot", &["--snapshot-id", &saved.id])?;
    }
    Ok(())
}

pub(super) fn stop(host: &Host<'_>, id: &str) -> Check<()> {
    change(host, "stop-instances", &["--instance-ids", id])
}

pub(super) fn apply(
    host: &Host<'_>,
    machine: Option<&Machine>,
    due: i64,
    keep: &BTreeSet<String>,
    plan: &BTreeMap<String, Disk>,
    lines: &mut [Value],
    starting: bool,
) -> Check<()> {
    let mut waiting = None;
    for ((name, disk), line) in plan.iter().zip(lines) {
        if !disk.before(due) {
            continue;
        }
        let retain = keep.contains(name);
        if starting && retain {
            continue;
        }
        // An already put-away disk can be kept again without a new
        // volume. Nothing about this end changes its contents.
        if retain && disk.volume.is_none() {
            line["became"] = json!("kept");
            continue;
        }
        let mut winner = None;
        if retain && let Some(volume) = &disk.volume {
            // A start between passes invalidates even a pending save.
            // Keep the old copy until its replacement is whole.
            winner = disk
                .copies
                .iter()
                .filter(|s| s.end == due && same_launch(s, machine) && s.state == "completed")
                .max_by_key(|s| (s.started, &s.id));
            if winner.is_none() {
                if !disk
                    .copies
                    .iter()
                    .any(|s| s.end == due && same_launch(s, machine) && s.state == "pending")
                {
                    save(host, machine, due, name, volume)?;
                }
                line["became"] = json!("saving");
                waiting = Some("A kept snapshot is not complete yet.");
                continue;
            }
        }
        prune(host, &disk.copies, winner)?;
        if let Some(volume) = &disk.volume {
            if volume.attached {
                let stopped = machine.ok_or(Pause::Held("The disk has no stopped machine."))?;
                change(
                    host,
                    "detach-volume",
                    &["--volume-id", &volume.id, "--instance-id", &stopped.id],
                )?;
                // A successful detach request is not a detached volume.
                // Only a fresh read of all the evidence can authorize a delete.
                waiting = Some("A data disk is being detached.");
                continue;
            }
            change(host, "delete-volume", &["--volume-id", &volume.id])?;
        }
        line["became"] = if retain {
            json!("kept")
        } else {
            json!("deleted")
        };
    }
    match waiting {
        Some(reason) => Err(Pause::Waiting(reason)),
        None => Ok(()),
    }
}
