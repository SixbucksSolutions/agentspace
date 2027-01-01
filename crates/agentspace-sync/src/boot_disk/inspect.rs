//! One interpretation of the root mapping and of EC2's independent volume answer.

use agentspace_driver_ec2::limits::{boot, kept::aws_instant};
use agentspace_operator_api::{Call, Failure, Output};
use serde_json::Value;

use super::{Host, UNKNOWN, fail};

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Machine {
    pub id: String,
    pub launch: String,
    pub state: String,
    pub zone: String,
    pub root_name: String,
    pub root: Option<Mapping>,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Mapping {
    pub id: String,
    pub status: String,
    pub delete_on_termination: bool,
    pub attached: (i64, u32),
}

#[derive(PartialEq, Eq)]
pub(super) struct Attachment {
    pub machine: String,
    pub device: String,
    pub status: String,
    pub attached: (i64, u32),
}

#[derive(PartialEq, Eq)]
pub(super) struct Volume {
    pub id: String,
    pub state: String,
    pub zone: String,
    pub snapshot: String,
    pub size: i64,
    pub standard: bool,
    pub machine: Option<String>,
    pub attachments: Vec<Attachment>,
}

pub(super) fn boot_read(host: &Host<'_>, operation: &str, args: &[&str]) -> Result<Value, Failure> {
    let answer = host
        .aws
        .call(&Call {
            region: host.region,
            service: "ec2",
            operation,
            args,
            output: Output::Json,
        })
        .map_err(|_| fail(UNKNOWN))?;
    if !answer["NextToken"].is_null() {
        return Err(fail(UNKNOWN));
    }
    Ok(answer)
}

fn only(array: &Value) -> Option<&Value> {
    let [one] = array.as_array()?.as_slice() else {
        return None;
    };
    Some(one)
}

fn text<'a>(row: &'a Value, key: &str) -> Option<&'a str> {
    row[key].as_str().filter(|s| !s.is_empty())
}

pub(super) fn machine(answer: &Value, id: &str) -> Option<Machine> {
    let row = only(&only(&answer["Reservations"])?["Instances"])?;
    machine_row(row, id)
}

pub(super) fn machine_row(row: &Value, id: &str) -> Option<Machine> {
    let name = text(row, "RootDeviceName")?;
    let launch = text(row, "LaunchTime")?;
    aws_instant(launch)?;
    if row["InstanceId"] != id || row["RootDeviceType"] != "ebs" || !name.starts_with("/dev/") {
        return None;
    }
    let mut root = None;
    for mapping in row["BlockDeviceMappings"].as_array()? {
        if text(mapping, "DeviceName")? != name {
            continue;
        }
        let ebs = &mapping["Ebs"];
        let volume = text(ebs, "VolumeId")?;
        if root.is_some() || !boot::valid_id(volume, "vol-") {
            return None;
        }
        root = Some(Mapping {
            id: volume.into(),
            status: text(ebs, "Status")?.into(),
            delete_on_termination: ebs["DeleteOnTermination"].as_bool()?,
            attached: aws_instant(text(ebs, "AttachTime")?)?,
        });
    }
    Some(Machine {
        id: id.into(),
        launch: launch.into(),
        state: text(&row["State"], "Name")?.into(),
        zone: text(&row["Placement"], "AvailabilityZone")?.into(),
        root_name: name.into(),
        root,
    })
}

pub(super) fn inspect(host: &Host<'_>) -> Result<Machine, Failure> {
    if !host.key.is_valid()
        || !agentspace_state::is_region(host.region)
        || !boot::valid_id(host.instance, "i-")
    {
        return Err(fail(UNKNOWN));
    }
    let answer = boot_read(
        host,
        "describe-instances",
        &["--instance-ids", host.instance],
    )?;
    machine(&answer, host.instance).ok_or_else(|| fail(UNKNOWN))
}

fn parse(row: &Value, owner: &str) -> Option<Volume> {
    let id = text(row, "VolumeId")?;
    let size = row["Size"].as_i64()?;
    if !boot::valid_id(id, "vol-") || !(1..=65536).contains(&size) {
        return None;
    }
    let tags = boot::tags(row)?;
    let machine = match (
        tags.get("agentspace-boot"),
        tags.get("agentspace-boot-machine"),
    ) {
        (None, None) if !tags.contains_key("agentspace-boot-launch") => None,
        (Some(&host), Some(&target)) if host == owner && boot::valid_id(target, "i-") => {
            Some(target.into())
        }
        _ => return None,
    };
    let mut attachments = Vec::new();
    for link in row["Attachments"].as_array()? {
        if link["VolumeId"] != id {
            return None;
        }
        attachments.push(Attachment {
            machine: text(link, "InstanceId")?.into(),
            device: text(link, "Device")?.into(),
            status: text(link, "State")?.into(),
            attached: aws_instant(text(link, "AttachTime")?)?,
        });
    }
    Some(Volume {
        id: id.into(),
        state: text(row, "State")?.into(),
        zone: text(row, "AvailabilityZone")?.into(),
        snapshot: row["SnapshotId"].as_str()?.into(),
        size,
        standard: row["Encrypted"] == true
            && row["VolumeType"] == "gp3"
            && row["Iops"] == 3000
            && row["Throughput"] == 125,
        machine,
        attachments,
    })
}

/// The filter gives an explicit empty array when the source is gone.
/// A failed call is never treated as absence.
pub(super) fn volume(host: &Host<'_>, id: &str) -> Result<Option<Volume>, Failure> {
    let answer = boot_read(
        host,
        "describe-volumes",
        &["--filters", &format!("Name=volume-id,Values={id}")],
    )?;
    match answer["Volumes"].as_array().map(Vec::as_slice) {
        Some([]) => Ok(None),
        Some([one]) if one["VolumeId"] == id => parse(one, &host.key.host_name())
            .map(Some)
            .ok_or_else(|| fail(UNKNOWN)),
        _ => Err(fail(UNKNOWN)),
    }
}

pub(super) fn children(host: &Host<'_>, snapshot: &str) -> Result<Vec<Volume>, Failure> {
    let name = host.key.host_name();
    let answer = boot_read(
        host,
        "describe-volumes",
        &[
            "--filters",
            &format!("Name=tag:agentspace-boot,Values={name}"),
            &format!("Name=snapshot-id,Values={snapshot}"),
        ],
    )?;
    answer["Volumes"]
        .as_array()
        .ok_or_else(|| fail(UNKNOWN))?
        .iter()
        .map(|v| {
            parse(v, &name)
                .filter(|disk| {
                    disk.snapshot == snapshot && disk.machine.as_deref() == Some(host.instance)
                })
                .ok_or_else(|| fail(UNKNOWN))
        })
        .collect()
}
