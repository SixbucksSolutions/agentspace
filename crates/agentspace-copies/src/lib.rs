//! Project-requested copies of data disks (D243 S3, D259 H9, D261 G9, D262 P5).
//!
//! RFC 2119 keywords apply. A snapshot MUST belong to this account and carry
//! this project's tags before it is shown, used or deleted. It outlives its
//! host, so neither the host record nor an attachment is needed to use it.
//! Errors MUST NOT include AWS's words, a path, an alias or a resource ID.

#![forbid(unsafe_code)]

mod source;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::path::Path;

use agentspace_hosts::{CopiesLock, HostKey, is_normalized_project};
use agentspace_operator_api::{Aws, Call, CallerFailure, DEFAULT_REGION, Failure, Output};
use agentspace_values::{FAST_SCRATCH, check_disk_gib, disk_letter, is_disk_name_form};
use serde_json::{Value, json};

pub use source::{Source, source};

const PROJECT: &str = "agentspace-project";
const PLATFORM: &str = "agentspace-platform";
const HOST: &str = "agentspace-host";
const COPY: &str = "agentspace-copy";
const WINDOWS: &str = "windows/amd64";
const MISSING: &str = "No such copy belongs to this project in the host's region.";

fn failure(message: &str) -> Failure {
    Failure {
        message: format!("agentspace: {message}"),
        caller: CallerFailure::Same,
    }
}

fn unreadable() -> Failure {
    failure(
        "The answer about the copy was incomplete. Check 'agentspace copy list' before trying again.",
    )
}

fn read_hosts(home: &Path) -> Result<agentspace_hosts::Hosts, Failure> {
    agentspace_hosts::read(home).map_err(|_| failure("The host records could not be read."))
}

fn supported(platform: &str) -> bool {
    matches!(platform, "linux/arm64" | "linux/amd64" | WINDOWS)
}

fn data_disk(platform: &str, disk: &str) -> bool {
    if platform == WINDOWS {
        disk_letter(disk).is_some() && disk.bytes().all(|b| b.is_ascii_uppercase())
    } else {
        is_disk_name_form(disk) && disk != FAST_SCRATCH
    }
}

fn resource_id(value: &str, prefix: &str) -> bool {
    value.strip_prefix(prefix).is_some_and(|s| {
        matches!(s.len(), 8 | 17)
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// A repeated or non-text tag cannot be mistaken for a missing tag, even on
/// an older host whose name would otherwise be inferred from its platform.
fn tag<'a>(item: &'a Value, key: &str) -> Result<Option<&'a str>, Failure> {
    let mut matches = item["Tags"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["Key"] == key);
    let Some(first) = matches.next() else {
        return Ok(None);
    };
    if matches.next().is_some() {
        return Err(unreadable());
    }
    first["Value"].as_str().map(Some).ok_or_else(unreadable)
}

// A boot snapshot or its source is never project data, even if a
// second set of tags also identifies it as such (D268 J14).
fn boot_tagged(item: &Value) -> Result<bool, Failure> {
    Ok(tag(item, "agentspace-boot")?.is_some()
        || tag(item, "agentspace-boot-machine")?.is_some()
        || tag(item, "agentspace-boot-launch")?.is_some())
}

fn owner(item: &Value, project: &str) -> Option<HostKey> {
    if tag(item, PROJECT).ok()?? != project {
        return None;
    }
    let platform = tag(item, PLATFORM).ok()??;
    let host = tag(item, HOST).ok()?;
    let key = HostKey::from_parts(project, platform, host);
    (supported(platform) && key.is_valid() && key.record_host() == host).then_some(key)
}

/// AWS CLI timestamps end in Z or +00:00 and can have a fractional second.
/// Validate before returning the original precision to the caller.
fn valid_time(s: &str) -> bool {
    let Some(utc) = s.strip_suffix('Z').or_else(|| s.strip_suffix("+00:00")) else {
        return false;
    };
    let seconds = match utc.split_once('.') {
        Some((time, digits))
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) =>
        {
            time
        }
        Some(_) => return false,
        None => utc,
    };
    agentspace_state::parse_time(&format!("{seconds}Z")).is_some()
}

/// Only the public fields leave this crate.
fn document(item: &Value, key: &HostKey, disk: &str, region: &str) -> Result<Value, Failure> {
    let id = item["SnapshotId"]
        .as_str()
        .filter(|v| agentspace_values::is_copy_id(v))
        .ok_or_else(unreadable)?;
    let time = item["StartTime"]
        .as_str()
        .filter(|v| valid_time(v))
        .ok_or_else(unreadable)?;
    let gib = item["VolumeSize"]
        .as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .filter(|&n| check_disk_gib(&key.platform, n).is_ok())
        .ok_or_else(unreadable)?;
    let state = item["State"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(unreadable)?;
    Ok(json!({
        "id": id,
        "disk": disk,
        "host": key.host,
        "platform": key.platform,
        "region": region,
        "gib": gib,
        "time": time,
        "complete": state == "completed"
    }))
}

/// Always enumerate the project's own snapshots. A caller's ID is never
/// looked up directly at AWS, even to find out whether the ID exists.
fn in_region(aws: &dyn Aws, region: &str, project: &str) -> Result<Vec<Value>, Failure> {
    if !is_normalized_project(project) || !agentspace_state::is_region(region) {
        return Err(failure("The project or region is invalid."));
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
                &format!("Name=tag:{PROJECT},Values={project}"),
                "Name=tag-key,Values=agentspace-copy",
            ],
            output: Output::Json,
        })
        .map_err(|_| failure("The project's copies could not be read."))?;
    let mut copies = Vec::new();
    for item in answer["Snapshots"].as_array().ok_or_else(unreadable)? {
        if let Some(row) = copy_row(project, region, item)? {
            copies.push(row);
        }
    }
    Ok(copies)
}

/// A foreign snapshot is absent. Ambiguous project tags leave the count
/// unknown, so a broken inventory cannot authorize an additional copy.
pub fn copy_row(project: &str, region: &str, item: &Value) -> Result<Option<Value>, Failure> {
    tag(item, PROJECT)?;
    let Some(key) = owner(item, project) else {
        return Ok(None);
    };
    let Some(disk) = tag(item, COPY)?.filter(|name| data_disk(&key.platform, name)) else {
        return Ok(None);
    };
    if boot_tagged(item)? {
        return Err(unreadable());
    }
    document(item, &key, disk, region).map(Some)
}

/// All regions known to the settings and registry, even for a project that
/// has retired every host. The original region always has a fallback network.
fn regions(home: &Path, registry: &agentspace_hosts::Hosts) -> Result<BTreeSet<String>, Failure> {
    let settings = agentspace_state::read_regions(home)
        .map_err(|_| failure("The regions could not be read."))?;
    let mut known = BTreeSet::from([DEFAULT_REGION.to_owned(), settings.current]);
    known.extend(settings.networks.into_iter().map(|net| net.region));
    known.extend(registry.hosts.iter().map(|host| host.region().to_owned()));
    Ok(known)
}

/// The CLI supplies its own AWS program seam.
pub fn list_with(
    aws: &(dyn Aws + Sync),
    home: &Path,
    project: &str,
) -> Result<Vec<Value>, Failure> {
    list_for_hosts(aws, home, project, &read_hosts(home)?)
}

/// A project inventory uses the same host records for every part of its answer.
pub fn list_for_hosts(
    aws: &(dyn Aws + Sync),
    home: &Path,
    project: &str,
    registry: &agentspace_hosts::Hosts,
) -> Result<Vec<Value>, Failure> {
    // Join in region order so the answer stays stable. An unreadable
    // region MUST fail the whole count, even if others already answered.
    let known = regions(home, registry)?;
    std::thread::scope(|scope| {
        let reads: Vec<_> = known
            .iter()
            .map(|region| scope.spawn(move || in_region(aws, region, project)))
            .collect();
        let mut copies = Vec::new();
        for read in reads {
            copies.extend(read.join().map_err(|_| unreadable())??);
        }
        Ok(copies)
    })
}

fn find<'a>(copies: &'a [Value], id: &str) -> Result<Option<&'a Value>, Failure> {
    let mut matches = copies.iter().filter(|item| item["id"] == id);
    let first = matches.next();
    if matches.next().is_some() {
        return Err(failure(
            "More than one copy has that ID. Nothing was changed.",
        ));
    }
    Ok(first)
}

/// Repeated by the run before it makes the new volume. Linux's two
/// architectures use the same file system. No other pair can exchange disks.
pub fn restore_size(
    aws: &dyn Aws,
    region: &str,
    project: &str,
    platform: &str,
    id: &str,
) -> Result<i32, Failure> {
    if !agentspace_values::is_copy_id(id) {
        return Err(failure(MISSING));
    }
    size_of_copy(&in_region(aws, region, project)?, platform, id)
}

/// A missing or unusable copy is a refusal of that disk's request. Failure
/// to read the inventory is a failure of the observation as a whole.
pub type RestoreSize = (String, Result<i32, String>);

/// One regional inventory answers every disk in a single lease request.
pub fn restore_sizes(
    aws: &dyn Aws,
    region: &str,
    project: &str,
    platform: &str,
    ids: &[&str],
) -> Result<Vec<RestoreSize>, Failure> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let copies = in_region(aws, region, project)?;
    Ok(ids
        .iter()
        .map(|&id| {
            let result = size_of_copy(&copies, platform, id).map_err(|e| {
                e.message
                    .strip_prefix("agentspace: ")
                    .unwrap_or(&e.message)
                    .to_owned()
            });
            (id.to_owned(), result)
        })
        .collect())
}

fn size_of_copy(copies: &[Value], platform: &str, id: &str) -> Result<i32, Failure> {
    let item = find(copies, id)?.ok_or_else(|| failure(MISSING))?;
    if item["complete"] != true {
        return Err(failure(
            "The copy is not complete. Check 'agentspace copy list' before trying again.",
        ));
    }
    if !supported(platform) || (item["platform"] == WINDOWS) != (platform == WINDOWS) {
        return Err(failure(
            "A copy can only be used on the same operating system.",
        ));
    }
    item["gib"]
        .as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .ok_or_else(unreadable)
}

/// The CLI MUST have received an explicit yes. Serialize with the count and
/// creation of a copy and target the ID and region returned by AWS alone.
pub fn delete(
    aws: &(dyn Aws + Sync),
    home: &Path,
    project: &str,
    id: &str,
    _held: &CopiesLock,
) -> Result<Option<Value>, Failure> {
    if !agentspace_values::is_copy_id(id) {
        return Ok(None);
    }
    let copies = list_with(aws, home, project)?;
    let Some(item) = find(&copies, id)? else {
        return Ok(None);
    };
    let found = item["id"].as_str().ok_or_else(unreadable)?;
    aws.call(&Call {
        region: item["region"].as_str().ok_or_else(unreadable)?,
        service: "ec2",
        operation: "delete-snapshot",
        args: &["--snapshot-id", found],
        output: Output::Checked,
    })
    .map_err(|_| {
        failure("The copy could not be deleted. Check 'agentspace copy list' before trying again.")
    })?;
    Ok(Some(json!({"id": found, "deleted": true})))
}
