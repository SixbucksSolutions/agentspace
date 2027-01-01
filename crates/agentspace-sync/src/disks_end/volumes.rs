//! A destructive read verifies even the fields sent as filters. A disk in
//! the middle of a rename might be kept under either name (D219 N5).

use std::collections::{BTreeMap, BTreeSet};

use agentspace_driver_ec2::limits::kept::{Snapshot, aws_time};
use agentspace_hosts::HostKey;
use agentspace_operator_api::{Call, Output};
use agentspace_values::{
    FAST_SCRATCH, check_disk_gib, default_host, disk_letter, is_disk_name_form, is_host_name_form,
};
use serde_json::Value;

use super::machine::{Machine, valid_id};
use super::{Check, Host, Pause};

const TAGS: Pause = Pause::Held("A volume's tags do not identify a single data disk.");
const VOLUME: Pause = Pause::Held("The host's volumes could not be verified.");
const ATTACHMENT: Pause =
    Pause::Held("A volume's attachment does not identify this host's data disk.");

pub(super) struct Volume {
    pub id: String,
    pub gib: i64,
    pub created: i64,
    pub after_end: Option<i64>,
    pub attached: bool,
    pub origin: Option<String>,
}

pub(super) fn read(
    host: &Host<'_>,
    machine: Option<&Machine>,
    snapshots: &[(HostKey, Snapshot)],
) -> Check<BTreeMap<String, Volume>> {
    let result = host
        .aws
        .call(&Call {
            region: host.region,
            service: "ec2",
            operation: "describe-volumes",
            args: &[
                "--filters",
                &format!("Name=tag:agentspace-project,Values={}", host.key.project),
                &format!("Name=tag:agentspace-platform,Values={}", host.key.platform),
            ],
            output: Output::Json,
        })
        .map_err(|_| VOLUME)?;
    if !result["NextToken"].is_null() {
        return Err(VOLUME);
    }
    let mut volumes = BTreeMap::new();
    let mut ids = BTreeSet::new();
    for row in result["Volumes"].as_array().ok_or(VOLUME)? {
        if matches!(row["State"].as_str(), Some("deleting" | "deleted")) {
            continue;
        }
        let id = row["VolumeId"]
            .as_str()
            .filter(|v| valid_id(v, "vol-"))
            .ok_or(VOLUME)?;
        if !ids.insert(id) {
            return Err(VOLUME);
        }
        let identity = identity_of(host, row)?;
        // A sibling's resource is normally ignored. A single source
        // claimed on both sides of the host boundary is a contradiction.
        if snapshots
            .iter()
            .any(|(owner, saved)| saved.volume == id && (owner == host.key) != identity.is_some())
        {
            return Err(TAGS);
        }
        let Some((name, after_end)) = identity else {
            continue;
        };
        let created = row["CreateTime"]
            .as_str()
            .and_then(aws_time)
            .ok_or(VOLUME)?;
        let gib = row["Size"].as_i64().ok_or(VOLUME)?;
        let size = i32::try_from(gib).map_err(|_| VOLUME)?;
        check_disk_gib(&host.key.platform, size).map_err(|_| VOLUME)?;
        let attached = attachment(row, id, machine)?;
        let volume = Volume {
            id: id.to_string(),
            gib,
            created,
            after_end,
            attached,
            origin: row["SnapshotId"].as_str().map(String::from),
        };
        if volumes.insert(name.to_string(), volume).is_some() {
            return Err(Pause::Held("Two volumes have the same disk name."));
        }
    }
    // An attached disk with a missing project or platform tag can disappear
    // from a filtered answer. The machine's own list still knows its ID.
    if let Some(machine) = machine
        && machine
            .devices
            .keys()
            .any(|id| !volumes.values().any(|v| v.attached && &v.id == id))
    {
        return Err(ATTACHMENT);
    }
    Ok(volumes)
}

fn identity_of<'a>(host: &Host<'_>, row: &'a Value) -> Check<Option<(&'a str, Option<i64>)>> {
    let mut tags = BTreeMap::new();
    for tag in row["Tags"].as_array().ok_or(TAGS)? {
        let key = tag["Key"].as_str().ok_or(TAGS)?;
        let value = tag["Value"].as_str().ok_or(TAGS)?;
        if tags.insert(key, value).is_some() {
            return Err(TAGS);
        }
    }
    if tags.get("agentspace-project").copied() != Some(host.key.project.as_str())
        || tags.get("agentspace-platform").copied() != Some(host.key.platform.as_str())
    {
        return Err(TAGS);
    }
    let owner = tags.get("agentspace-host").copied();
    if owner.is_some_and(|s| !is_host_name_form(s) || s == default_host(&host.key.platform)) {
        return Err(TAGS);
    }
    if owner != host.key.record_host() {
        return Ok(None);
    }
    // A detached boot disk can still be the only volume to bring back (D268 J9).
    if tags.contains_key("agentspace-boot")
        || tags.contains_key("agentspace-boot-machine")
        || tags.contains_key("agentspace-boot-launch")
        || tags.contains_key("agentspace-new-name")
        || tags.contains_key("agentspace-copy")
        || tags.contains_key("agentspace-kept")
    {
        return Err(TAGS);
    }
    let after_end = tags
        .get("agentspace-made-after")
        .map(|at| agentspace_state::parse_time(at).ok_or(TAGS))
        .transpose()?;
    match (
        host.key.platform.as_str(),
        tags.get("agentspace-name").copied(),
        tags.get("agentspace-letter").copied(),
    ) {
        ("windows/amd64", None, Some(letter))
            if disk_letter(letter).is_some() && letter.bytes().all(|b| b.is_ascii_uppercase()) =>
        {
            Ok(Some((letter, after_end)))
        }
        ("linux/arm64" | "linux/amd64", Some(name), None)
            if is_disk_name_form(name) && name != FAST_SCRATCH =>
        {
            Ok(Some((name, after_end)))
        }
        _ => Err(TAGS),
    }
}

fn attachment(row: &Value, id: &str, machine: Option<&Machine>) -> Check<bool> {
    if machine.and_then(|m| m.root.as_deref()) == Some(id) {
        return Err(ATTACHMENT);
    }
    let list = row["Attachments"].as_array().ok_or(ATTACHMENT)?;
    match (row["State"].as_str(), list.as_slice()) {
        (Some("available"), []) => Ok(false),
        (Some("creating"), []) => Err(Pause::Waiting("A volume is being created.")),
        (Some("in-use"), [entry]) => {
            let machine = machine.ok_or(ATTACHMENT)?;
            if entry["InstanceId"] != machine.id
                || entry["DeleteOnTermination"] != false
                || entry["VolumeId"] != id
            {
                return Err(ATTACHMENT);
            }
            if entry["State"] == "detaching" || entry["State"] == "attaching" {
                return Err(Pause::Waiting("A disk's attachment is changing."));
            }
            let device = entry["Device"].as_str().ok_or(ATTACHMENT)?;
            let slot = device.strip_prefix("/dev/").unwrap_or(device);
            let suffix = slot.strip_prefix("sd").or_else(|| slot.strip_prefix("xvd"));
            if entry["State"] != "attached"
                || machine.devices.get(id).map(String::as_str) != Some(device)
                || !suffix.is_some_and(|s| matches!(s.as_bytes(), [b'f'..=b'p']))
            {
                return Err(ATTACHMENT);
            }
            Ok(true)
        }
        _ => Err(ATTACHMENT),
    }
}
