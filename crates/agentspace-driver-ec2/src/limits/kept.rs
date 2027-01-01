//! Kept data disks (D265 H5, H8 and H22). The limit, operator and disk engine
//! use one interpretation of AWS's tags. A project's own copies are separate.

use std::collections::{BTreeMap, BTreeSet};

use agentspace_hosts::HostKey;
use agentspace_operator_api::{Aws, Call, CallerFailure, Failure, Output};
use agentspace_values::{FAST_SCRATCH, check_disk_gib, disk_letter, is_copy_id, is_disk_name_form};
use serde_json::Value;

/// A generation of a kept disk. Its source is AWS's VolumeId checked against
/// the volume named in the tags, never just a name shared with another disk.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub id: String,
    pub name: String,
    pub volume: String,
    pub gib: i64,
    pub end: i64,
    pub started: i64,
    /// The exact LaunchTime that accompanied the stopped observation.
    pub launch: Option<String>,
    pub state: String,
}

/// AWS gives UTC with either suffix and sometimes fractions of a second.
/// A creation in the same whole second as a cutoff is not before it.
pub fn aws_time(text: &str) -> Option<i64> {
    Some(aws_instant(text)?.0)
}

/// EC2 launch times are compared at their full precision. The tuple
/// keeps whole UTC seconds and nanoseconds in chronological order.
pub fn aws_instant(text: &str) -> Option<(i64, u32)> {
    let utc = text
        .strip_suffix('Z')
        .or_else(|| text.strip_suffix("+00:00"))?;
    let (seconds, nanos) = match utc.split_once('.') {
        None => (utc, 0),
        Some((whole, fraction))
            if (1..=9).contains(&fraction.len())
                && fraction.bytes().all(|b| b.is_ascii_digit()) =>
        {
            (whole, format!("{fraction:0<9}").parse().ok()?)
        }
        _ => return None,
    };
    Some((agentspace_state::parse_time(&format!("{seconds}Z"))?, nanos))
}

fn uncertain() -> Failure {
    Failure {
        message: "agentspace: The kept disks could not be verified. Check their snapshots before trying again.".into(),
        caller: CallerFailure::Same,
    }
}

fn parse(row: &Value, project: &str) -> Option<(HostKey, Snapshot)> {
    let mut tags = BTreeMap::new();
    for tag in row["Tags"].as_array()? {
        if tags
            .insert(tag["Key"].as_str()?, tag["Value"].as_str()?)
            .is_some()
        {
            return None;
        }
    }
    let platform = *tags.get("agentspace-platform")?;
    let host = tags.get("agentspace-host").copied();
    let key = HostKey::from_parts(project, platform, host);
    if !matches!(platform, "windows/amd64" | "linux/arm64" | "linux/amd64")
        || !key.is_valid()
        || key.record_host() != host
        || *tags.get("agentspace-project")? != project
        || tags.contains_key("agentspace-copy")
        || tags.contains_key("agentspace-boot")
        || tags.contains_key("agentspace-boot-machine")
        || tags.contains_key("agentspace-boot-launch")
    {
        return None;
    }
    let name = *tags.get("agentspace-kept")?;
    let valid = if platform == "windows/amd64" {
        disk_letter(name).is_some() && name.bytes().all(|b| b.is_ascii_uppercase())
    } else {
        is_disk_name_form(name) && name != FAST_SCRATCH
    };
    let volume = row["VolumeId"].as_str()?;
    let hex = volume.strip_prefix("vol-")?;
    let id = row["SnapshotId"].as_str()?;
    if !valid
        || !is_copy_id(id)
        || volume != *tags.get("agentspace-kept-volume")?
        || !matches!(hex.len(), 8 | 17)
        || !hex
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return None;
    }
    let gib = i32::try_from(row["VolumeSize"].as_i64()?).ok()?;
    check_disk_gib(platform, gib).ok()?;
    let end = agentspace_state::parse_time(tags.get("agentspace-kept-end")?)?;
    let started = aws_time(row["StartTime"].as_str()?)?;
    let launch = tags.get("agentspace-kept-launch").copied();
    if let Some(time) = launch
        && time != "gone"
        && (time.len() > 64 || aws_time(time)? >= started)
    {
        return None;
    }
    let state = row["State"].as_str()?;
    // The release time comes from the laptop, whereas StartTime comes
    // from EC2. Only EC2 times can establish the order of stop and save.
    if !matches!(state, "pending" | "completed" | "error") {
        return None;
    }
    Some((
        key,
        Snapshot {
            id: id.into(),
            name: name.into(),
            volume: volume.into(),
            gib: gib.into(),
            end,
            started,
            launch: launch.map(str::to_owned),
            state: state.into(),
        },
    ))
}

/// One read per region. A repeated ID or a partial page makes the count unknown.
pub fn inventory(
    aws: &dyn Aws,
    region: &str,
    project: &str,
) -> Result<Vec<(HostKey, Snapshot)>, Failure> {
    if !agentspace_state::is_region(region) || !agentspace_values::is_normalized_project(project) {
        return Err(uncertain());
    }
    let result = aws
        .call(&Call {
            region,
            service: "ec2",
            operation: "describe-snapshots",
            args: &[
                "--owner-ids",
                "self",
                "--filters",
                &format!("Name=tag:agentspace-project,Values={project}"),
                "Name=tag-key,Values=agentspace-kept",
            ],
            output: Output::Json,
        })
        .map_err(|_| uncertain())?;
    if !result["NextToken"].is_null() {
        return Err(uncertain());
    }
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    let mut generations = BTreeMap::new();
    let mut sources = BTreeMap::new();
    for item in result["Snapshots"].as_array().ok_or_else(uncertain)? {
        let (key, snapshot) = parse(item, project).ok_or_else(uncertain)?;
        // A lost response can leave two snapshots of one generation.
        // Neither a rename nor an end can choose between distinct sources.
        let disk = (key.host_name(), snapshot.name.clone());
        let identity = (snapshot.volume.clone(), snapshot.gib);
        if !seen.insert(snapshot.id.clone())
            || generations
                .insert((disk.clone(), snapshot.end), identity.clone())
                .is_some_and(|old| old != identity)
            || sources
                .insert(snapshot.volume.clone(), disk.clone())
                .is_some_and(|old| old != disk)
        {
            return Err(uncertain());
        }
        rows.push((key, snapshot));
    }
    Ok(rows)
}

/// All generations of this host alone. No name is resolved across siblings.
pub fn read(aws: &dyn Aws, region: &str, key: &HostKey) -> Result<Vec<Snapshot>, Failure> {
    if !key.is_valid() {
        return Err(uncertain());
    }
    Ok(inventory(aws, region, &key.project)?
        .into_iter()
        .filter_map(|(owner, disk)| (owner == *key).then_some(disk))
        .collect())
}

#[cfg(test)]
mod tests;
