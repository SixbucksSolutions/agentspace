//! Account-owned boot snapshots of one whole host name (D268 J7, J14).
//! The inventory is separate from a project's copies and kept data disks.

use std::collections::{BTreeMap, BTreeSet};

use agentspace_hosts::HostKey;
use agentspace_operator_api::{Aws, AwsError, Call, CallerFailure, Failure, Output};
use serde_json::Value;

use super::kept::aws_instant;

#[derive(Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub id: String,
    pub machine: String,
    pub launch: String,
    pub source: String,
    pub state: String,
    pub size: i64,
    pub started: (i64, u32),
    pub bytes: Option<u64>,
}

pub fn valid_id(text: &str, prefix: &str) -> bool {
    text.strip_prefix(prefix).is_some_and(|digits| {
        matches!(digits.len(), 8 | 17)
            && digits
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}

/// Reject duplicate keys and any resource claimed by data disk machinery.
pub fn tags(row: &Value) -> Option<BTreeMap<&str, &str>> {
    let mut tags = BTreeMap::new();
    if let Some(list) = row.get("Tags") {
        for tag in list.as_array()? {
            let name = tag["Key"].as_str()?;
            if matches!(
                name,
                "agentspace-project" | "agentspace-kept" | "agentspace-copy"
            ) || tags.insert(name, tag["Value"].as_str()?).is_some()
            {
                return None;
            }
        }
    }
    Some(tags)
}

fn parse(row: &Value, host: &str) -> Option<Snapshot> {
    let tags = tags(row)?;
    let machine = *tags.get("agentspace-boot-machine")?;
    let launch = *tags.get("agentspace-boot-launch")?;
    let started = aws_instant(row["StartTime"].as_str()?)?;
    let id = row["SnapshotId"].as_str()?;
    let source = row["VolumeId"].as_str()?;
    let size = row["VolumeSize"].as_i64()?;
    let state = row["State"].as_str()?;
    if *tags.get("agentspace-boot")? != host
        || !valid_id(machine, "i-")
        || !agentspace_values::is_copy_id(id)
        || !valid_id(source, "vol-")
        || !(1..=65536).contains(&size)
        || aws_instant(launch)? >= started
        || !matches!(state, "completed" | "pending" | "error")
        || row["Encrypted"] != true
        || row.get("StorageTier").is_some_and(|v| v != "standard")
    {
        return None;
    }
    let bytes = match row.get("FullSnapshotSizeInBytes") {
        Some(value) => Some(value.as_u64().filter(|n| *n <= (size as u64) << 30)?),
        None => None,
    };
    Some(Snapshot {
        id: id.into(),
        machine: machine.into(),
        launch: launch.into(),
        source: source.into(),
        state: state.into(),
        size,
        started,
        bytes,
    })
}

fn inventory_failure(error: AwsError) -> Failure {
    match error {
        AwsError::SignIn => Failure::from(error),
        _ => uncertain(),
    }
}

fn uncertain() -> Failure {
    Failure {
        message: "agentspace: The boot snapshots could not be verified.".into(),
        caller: CallerFailure::Same,
    }
}

/// Return every generation, including those on an older machine. An
/// incomplete answer cannot establish absence or uniqueness.
pub fn read(aws: &dyn Aws, region: &str, key: &HostKey) -> Result<Vec<Snapshot>, Failure> {
    if !key.is_valid() || !agentspace_state::is_region(region) {
        return Err(uncertain());
    }
    let host = key.host_name();
    let answer = aws
        .call(&Call {
            region,
            service: "ec2",
            operation: "describe-snapshots",
            args: &[
                "--owner-ids",
                "self",
                "--filters",
                &format!("Name=tag:agentspace-boot,Values={host}"),
            ],
            output: Output::Json,
        })
        .map_err(inventory_failure)?;
    if !answer["NextToken"].is_null() {
        return Err(uncertain());
    }
    let mut seen = BTreeSet::new();
    answer["Snapshots"]
        .as_array()
        .ok_or_else(uncertain)?
        .iter()
        .map(|row| {
            let snapshot = parse(row, &host).ok_or_else(uncertain)?;
            if !seen.insert(snapshot.id.clone()) {
                return Err(uncertain());
            }
            Ok(snapshot)
        })
        .collect()
}

/// A read for selection and status only. An operation on a snapshot
/// always goes back to AWS for the single host under its run lock.
pub type Regional = BTreeMap<String, Result<Vec<Snapshot>, Failure>>;

/// One region's boot snapshots. A malformed snapshot fails its own
/// host's report. An answer that cannot be partitioned fails the read.
pub fn regional(aws: &dyn Aws, region: &str) -> Result<Regional, Failure> {
    if !agentspace_state::is_region(region) {
        return Err(uncertain());
    }
    let answer = aws
        .call(&Call {
            region,
            service: "ec2",
            operation: "describe-snapshots",
            args: &[
                "--owner-ids",
                "self",
                "--filters",
                "Name=tag-key,Values=agentspace-boot",
            ],
            output: Output::Json,
        })
        .map_err(inventory_failure)?;
    if !answer["NextToken"].is_null() {
        return Err(uncertain());
    }
    let mut result = Regional::new();
    let mut seen = BTreeSet::new();
    for row in answer["Snapshots"].as_array().ok_or_else(uncertain)? {
        let host = row["Tags"]
            .as_array()
            .and_then(|tags| tags.iter().find(|tag| tag["Key"] == "agentspace-boot"))
            .and_then(|tag| tag["Value"].as_str())
            .ok_or_else(uncertain)?;
        let entry = result.entry(host.into()).or_insert_with(|| Ok(Vec::new()));
        if let Some(snapshot) = parse(row, host) {
            if !seen.insert(snapshot.id.clone()) {
                return Err(uncertain());
            }
            if let Ok(items) = entry {
                items.push(snapshot);
            }
        } else {
            *entry = Err(uncertain());
        }
    }
    Ok(result)
}
