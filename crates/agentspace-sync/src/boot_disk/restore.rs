//! Return to the stopped machine, independently of its stack (D268 J9, J10).
//! An interrupted creation is identified by its snapshot. An interrupted
//! attachment is identified by the mapping at the machine's root device.

use std::time::Duration;

use agentspace_driver_ec2::limits::boot::valid_id;
use agentspace_operator_api::{AwsError, Call, Output};
use serde_json::json;

use super::{
    Back, Failure, Host, Machine, Mapping, Snapshot, Volume, children, fail, inspect, inventory,
    tags, volume,
};

const CHANGED: &str = "The machine or its boot disk changed during the return.";
const DOUBT: &str = "The boot disk and its snapshot could not be verified.";
const SETTING: &str = "The boot disk's DeleteOnTermination setting could not be verified.";

pub(super) fn pause() {
    if !cfg!(test) {
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn wait<T>(
    reason: &'static str,
    mut look: impl FnMut() -> Result<Option<T>, Failure>,
) -> Result<T, Failure> {
    for _ in 0..60 {
        if let Some(found) = look()? {
            return Ok(found);
        }
        pause();
    }
    Err(fail(reason))
}

pub(super) fn back(host: &Host<'_>) -> Result<Back, Failure> {
    let machine = inspect(host)?;
    if let Some(root) = &machine.root {
        if root.status == "attached" {
            if machine.state != "stopped" && root.delete_on_termination {
                return Ok(Back::WasThere);
            }
            // A stopped, tagged root can be a stale mapping after a lost
            // detach reply. Reconfirm it through finish even if set.
            if let Some(disk) = volume(host, &root.id)? {
                if !same_target(&disk, &machine)
                    || disk.machine.as_ref().is_some_and(|id| id != &machine.id)
                {
                    return Err(fail(CHANGED));
                }
                if disk.machine.is_none() && agrees(&disk, root) {
                    return Ok(Back::WasThere);
                }
            }
        }
        // A cut between attachment and the attribute change leaves a root
        // mapping. Only a boot volume of ours may have its setting changed.
        if machine.state != "stopped" || !matches!(root.status.as_str(), "attaching" | "attached") {
            return Err(fail("The boot disk is changing."));
        }
        finish(host, &machine, &root.id, None)?;
        return Ok(Back::WasThere);
    }
    if machine.state != "stopped" {
        return Err(fail("The machine is not stopped."));
    }
    let saved = current(host, &machine)?;
    let id = match candidate(host, &machine, &saved)? {
        Some(disk) if joining(&disk) => {
            finish(host, &machine, &disk.id, Some(saved.size))?;
            return Ok(Back::WasThere);
        }
        Some(disk) => disk.id,
        None => create(host, &machine, &saved)?,
    };

    // A fresh inventory binds even a lost or delayed CreateVolume answer
    // to the sole volume AWS shows for this generation. Never switch IDs.
    let in_progress = wait("The boot volume did not become available.", || {
        let Some(disk) = candidate(host, &machine, &saved)? else {
            return Ok(None);
        };
        if disk.id != id {
            return Err(fail(CHANGED));
        }
        // A lost reply can become visible on any read, even after
        // the first inventory showed an available source.
        if joining(&disk) {
            return Ok(Some(true));
        }
        match disk.state.as_str() {
            "creating" | "in-use" => Ok(None),
            "available" if disk.attachments.is_empty() => Ok(Some(false)),
            _ => Err(fail("The boot volume is not available.")),
        }
    })?;
    if current(host, &machine)? != saved {
        return Err(fail(CHANGED));
    }
    if in_progress {
        finish(host, &machine, &id, Some(saved.size))?;
        return Ok(Back::WasThere);
    }
    attach(host, &machine, &id, saved.size)?;
    if id == saved.source {
        Ok(Back::Attached)
    } else {
        Ok(Back::Restored { gib: saved.size })
    }
}

fn current(host: &Host<'_>, machine: &Machine) -> Result<Snapshot, Failure> {
    let mut matching = inventory(host)?
        .into_iter()
        .filter(|s| s.machine == machine.id && s.launch == machine.launch);
    let saved = matching.next().ok_or_else(|| fail(DOUBT))?;
    if matching.next().is_some() || saved.state != "completed" {
        return Err(fail(DOUBT));
    }
    Ok(saved)
}

fn belongs(disk: &Volume, machine: &Machine) -> bool {
    disk.machine.as_deref() == Some(machine.id.as_str())
        && disk.zone == machine.zone
        && disk.standard
}

fn joining(disk: &Volume) -> bool {
    matches!(disk.attachments.as_slice(), [link] if matches!(link.status.as_str(), "attaching" | "attached"))
}

fn same_target(disk: &Volume, machine: &Machine) -> bool {
    disk.attachments.len() <= 1
        && disk
            .attachments
            .iter()
            .all(|link| link.machine == machine.id && link.device == machine.root_name)
}

fn candidate(
    host: &Host<'_>,
    machine: &Machine,
    saved: &Snapshot,
) -> Result<Option<Volume>, Failure> {
    // A deleted source can remain visible for over half an hour (D262
    // S19). It cannot be attached again. An attachment or a conflicting
    // identity still holds the host, even when the state says deleting.
    let source = volume(host, &saved.source)?.filter(|disk| {
        !(matches!(disk.state.as_str(), "deleting" | "deleted")
            && disk.attachments.is_empty()
            && belongs(disk, machine)
            && disk.size == saved.size)
    });
    let mut copies = children(host, &saved.id)?.into_iter();
    let disk = match (source, copies.next()) {
        (None, None) => return Ok(None),
        (Some(original), None) if original.id == saved.source => original,
        (None, Some(copy)) if copies.next().is_none() && copy.snapshot == saved.id => copy,
        _ => return Err(fail(DOUBT)),
    };
    if !belongs(&disk, machine) || disk.size != saved.size || !same_target(&disk, machine) {
        return Err(fail(DOUBT));
    }
    Ok(Some(disk))
}

/// A separate token for each rate, stable through lost answers and retries.
/// A transport error is no evidence that AWS refused the first request.
fn create(host: &Host<'_>, machine: &Machine, saved: &Snapshot) -> Result<String, Failure> {
    let size = saved.size.to_string();
    let spec = json!([{"ResourceType":"volume","Tags":tags(host, &machine.id, None)}]).to_string();
    for rate in ["300", "default"] {
        if rate == "default"
            && (current(host, machine)? != *saved || candidate(host, machine, saved)?.is_some())
        {
            return Err(fail(CHANGED));
        }
        if inspect(host)? != *machine {
            return Err(fail(CHANGED));
        }
        let token = crate::fingerprint::sha256_hex(format!("boot:{}:{rate}", saved.id).as_bytes());
        let mut args = vec![
            "--availability-zone",
            &machine.zone,
            "--volume-type",
            "gp3",
            "--size",
            &size,
            "--iops",
            "3000",
            "--throughput",
            "125",
            "--encrypted",
            "--snapshot-id",
            &saved.id,
            "--tag-specifications",
            &spec,
            "--client-token",
            &token,
        ];
        if rate != "default" {
            args.extend(["--volume-initialization-rate", rate]);
        }
        match host.aws.call(&Call {
            region: host.region,
            service: "ec2",
            operation: "create-volume",
            args: &args,
            output: Output::Json,
        }) {
            Ok(answer) => {
                // Used only for comparison with a validated inventory ID.
                return answer["VolumeId"]
                    .as_str()
                    .filter(|id| valid_id(id, "vol-") && *id != saved.source)
                    .map(str::to_owned)
                    .ok_or_else(|| fail(DOUBT));
            }
            Err(AwsError::Failed(text)) if rate != "default" && rate_refused(&text) => (),
            Err(_) => break,
        }
    }
    Err(fail("The boot volume could not be made from its snapshot."))
}

// A service rejection can be specific to the requested rate without
// naming it. An outage, throttling or a lost reply may hide a creation.
pub(super) fn rate_refused(text: &str) -> bool {
    let Some((before, _)) = text.split_once(") when calling the CreateVolume operation") else {
        return false;
    };
    let Some((_, code)) = before.rsplit_once("An error occurred (") else {
        return false;
    };
    !code.is_empty()
        && !matches!(
            code,
            "InternalError"
                | "InternalFailure"
                | "ServiceUnavailable"
                | "Unavailable"
                | "RequestLimitExceeded"
                | "RequestTimeout"
                | "RequestTimeoutException"
        )
        && !code.starts_with("Throttling")
}

/// If the launch changed during detach, the only safe disk is the exact
/// source identified immediately before that detach, never its snapshot.
pub(super) fn rescue(host: &Host<'_>, machine: &Machine, source: &Volume) -> Result<(), Failure> {
    // after_detach has just checked this volume against the pre-detach
    // source and seen the empty root. attach rechecks the machine last.
    attach(host, machine, &source.id, source.size)
}

fn attach(host: &Host<'_>, machine: &Machine, id: &str, size: i64) -> Result<(), Failure> {
    if machine.state != "stopped" || machine.root.is_some() || inspect(host)? != *machine {
        return Err(fail(CHANGED));
    }
    host.aws
        .call(&Call {
            region: host.region,
            service: "ec2",
            operation: "attach-volume",
            args: &[
                "--volume-id",
                id,
                "--instance-id",
                &machine.id,
                "--device",
                &machine.root_name,
            ],
            output: Output::Checked,
        })
        .map_err(|_| fail("The boot volume could not be attached."))?;
    finish(host, machine, id, Some(size))
}

/// Either EC2 view can lead. A missing row or a transitional state is
/// inconclusive. A different owner or attachment target is a conflict.
pub(super) fn checked_volume(
    host: &Host<'_>,
    machine: &Machine,
    id: &str,
) -> Result<Option<Volume>, Failure> {
    let Some(disk) = volume(host, id)? else {
        return Ok(None);
    };
    if !disk.standard
        || disk.zone != machine.zone
        || disk
            .machine
            .as_ref()
            .is_some_and(|owner| owner != &machine.id)
        || !same_target(&disk, machine)
    {
        return Err(fail(CHANGED));
    }
    Ok(Some(disk))
}

pub(super) fn agrees(disk: &Volume, root: &Mapping) -> bool {
    disk.id == root.id
        && disk.state == "in-use"
        && root.status == "attached"
        && matches!(disk.attachments.as_slice(), [link] if link.status == "attached")
}

fn mapping(host: &Host<'_>, machine: &Machine, id: &str) -> Result<Option<Mapping>, Failure> {
    let now = inspect(host)?;
    if now.state != "stopped"
        || now.id != machine.id
        || now.launch != machine.launch
        || now.root_name != machine.root_name
        || now.zone != machine.zone
        || now.root.as_ref().is_some_and(|root| root.id != id)
    {
        return Err(fail(CHANGED));
    }
    Ok(now.root)
}

fn attached(
    host: &Host<'_>,
    machine: &Machine,
    id: &str,
    size: Option<i64>,
) -> Result<Option<Mapping>, Failure> {
    let root = mapping(host, machine, id)?;
    let Some(disk) = checked_volume(host, machine, id)? else {
        return Ok(None);
    };
    if size.is_some_and(|expected| disk.size != expected) {
        return Err(fail(CHANGED));
    }
    Ok(root.filter(|root| disk.machine.is_some() && agrees(&disk, root)))
}

fn finish(host: &Host<'_>, machine: &Machine, id: &str, size: Option<i64>) -> Result<(), Failure> {
    let root = wait("The boot volume did not finish attaching.", || {
        let Some(root) = attached(host, machine, id, size)? else {
            return Ok(None);
        };
        // The attribute write addresses a device, so verify its mapping last.
        Ok(mapping(host, machine, id)?.filter(|seen| seen == &root))
    })?;
    if root.delete_on_termination {
        return Ok(());
    }
    let change = json!([{"DeviceName":machine.root_name, "Ebs":{"DeleteOnTermination":true}}]);
    host.aws
        .call(&Call {
            region: host.region,
            service: "ec2",
            operation: "modify-instance-attribute",
            args: &[
                "--instance-id",
                &machine.id,
                "--block-device-mappings",
                &change.to_string(),
            ],
            output: Output::Checked,
        })
        .map_err(|_| fail(SETTING))?;
    wait(SETTING, || {
        let Some(seen) = attached(host, machine, id, size)? else {
            return Ok(None);
        };
        if seen.attached != root.attached {
            return Err(fail(CHANGED));
        }
        Ok(seen.delete_on_termination.then_some(()))
    })
}
