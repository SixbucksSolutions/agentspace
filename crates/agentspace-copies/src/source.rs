//! A make rechecks its source after flushing. Tags establish ownership.
//! The instance's own device
//! mappings establish that this is an attached data disk, even on a stopped
//! host and even if someone gave its boot disk the same tags.

use std::collections::BTreeSet;
use std::path::Path;

use agentspace_hosts::{CopiesLock, Host, HostKey, host_for_keyed};
use agentspace_operator_api::{Aws, Call, Failure, Output};
use serde_json::Value;

use crate::{
    COPY, HOST, PLATFORM, PROJECT, WINDOWS, boot_tagged, data_disk, document, failure, owner,
    read_hosts, resource_id, supported, tag, unreadable,
};

const LETTER: &str = "agentspace-letter";
const NAME: &str = "agentspace-name";

fn unsafe_source() -> Failure {
    failure(
        "Could not confirm an attached data disk distinct from the boot disk. No copy was made.",
    )
}

fn name_tag(platform: &str) -> &'static str {
    if platform == WINDOWS { LETTER } else { NAME }
}

/// The only value that can make a snapshot. It can be made only by checking
/// the host, its ownership tags and its boot device.
pub struct Source {
    instance: String,
    key: HostKey,
    region: String,
    volume: String,
    disk: String,
    running: bool,
}

impl Source {
    pub fn key(&self) -> &HostKey {
        &self.key
    }

    pub fn running(&self) -> bool {
        self.running
    }

    /// The CLI holds the project copy lock from its count and limit check through
    /// this call. A copy is tagged in the request itself, including when its
    /// maker goes away before reading the answer.
    pub fn make(
        self,
        aws: &(dyn Aws + Sync),
        home: &Path,
        _held: &CopiesLock,
    ) -> Result<Value, Failure> {
        // A release can stop the host while AWS is busy. Only the original
        // volume on the same instance in the same region can be copied.
        let current = source(aws, home, &self.key.project, &self.key.host, &self.disk)?
            .ok_or_else(unsafe_source)?;
        if current.instance != self.instance
            || current.key != self.key
            || current.volume != self.volume
            || current.region != self.region
            || current.running != self.running
        {
            return Err(unsafe_source());
        }
        let tags = snapshot_tags(&self.key, &self.disk);
        let answer = aws
            .call(&Call {
                region: &self.region,
                service: "ec2",
                operation: "create-snapshot",
                args: &["--volume-id", &self.volume, "--tag-specifications", &tags],
                output: Output::Json,
            })
            .map_err(|_| {
                failure(
                    "A copy may have been made. Check 'agentspace copy list' before trying again.",
                )
            })?;
        if answer
            .get("VolumeId")
            .is_some_and(|id| id.as_str() != Some(self.volume.as_str()))
        {
            return Err(unreadable());
        }
        // If EC2 echoes the tags, it cannot contradict the request.
        if answer.get("Tags").is_some()
            && (owner(&answer, &self.key.project).as_ref() != Some(&self.key)
                || tag(&answer, COPY)? != Some(self.disk.as_str()))
        {
            return Err(unreadable());
        }
        let made = document(&answer, &self.key, &self.disk, &self.region)?;
        // Release the project lock only after the next count can see it.
        // A pending snapshot counts. Completion can take hours.
        for attempt in 0..6 {
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
            if let Ok(copies) = crate::in_region(aws, &self.region, &self.key.project)
                && let Some(copy) =
                    crate::find(&copies, made["id"].as_str().ok_or_else(unreadable)?)?
                && copy["host"] == made["host"]
                && copy["disk"] == made["disk"]
                && copy["platform"] == made["platform"]
            {
                return Ok(copy.clone());
            }
        }
        Err(failure(
            "A copy may have been made. Check 'agentspace copy list' before trying again.",
        ))
    }
}

fn snapshot_tags(key: &HostKey, disk: &str) -> String {
    let host_tag = key
        .record_host()
        .map(|name| format!("{{Key={HOST},Value={name}}},"))
        .unwrap_or_default();
    let name = name_tag(&key.platform);
    format!(
        "ResourceType=snapshot,Tags=[{{Key=Name,Value={}-{disk} (copy)}},{{Key={PROJECT},Value={}}},{{Key={PLATFORM},Value={}}},{host_tag}{{Key={name},Value={disk}}},{{Key={COPY},Value={disk}}}]",
        key.host_name(),
        key.project,
        key.platform
    )
}

/// The host name alone never selects a disk. D259 H9's tags and both sides
/// of the attachment have to agree with the registry.
pub fn source(
    aws: &(dyn Aws + Sync),
    home: &Path,
    project: &str,
    hostname: &str,
    disk: &str,
) -> Result<Option<Source>, Failure> {
    let records = read_hosts(home)?;
    let Some(host) = records
        .hosts
        .iter()
        .find(|h| h.project == project && h.hostname() == hostname)
    else {
        return Ok(None);
    };
    let key = host.key();
    if !key.is_valid() || !supported(&key.platform) || !data_disk(&key.platform, disk) {
        return Ok(None);
    }
    // A retire or a replacement may have finished since the first read.
    let current = read_hosts(home)?;
    let Some(host) = host_for_keyed(&current, &key) else {
        return Ok(None);
    };
    let id = host
        .instance_id
        .as_deref()
        .filter(|id| resource_id(id, "i-"))
        .ok_or_else(unsafe_source)?;
    let (volume, answer) = std::thread::scope(|scope| {
        let volumes = scope.spawn(|| volume_for(aws, host, &key, id, disk));
        let instance = aws.call(&Call {
            region: host.region(),
            service: "ec2",
            operation: "describe-instances",
            args: &["--instance-ids", id],
            output: Output::Json,
        });
        (volumes.join(), instance)
    });
    let Some(volume) = volume.map_err(|_| unsafe_source())?? else {
        return Ok(None);
    };
    let running = check_mapping(&answer.map_err(|_| unsafe_source())?, id, &volume)?;
    Ok(Some(Source {
        instance: id.to_owned(),
        key,
        region: host.region().to_owned(),
        volume,
        disk: disk.to_owned(),
        running,
    }))
}

fn volume_for(
    aws: &dyn Aws,
    host: &Host,
    key: &HostKey,
    id: &str,
    disk: &str,
) -> Result<Option<String>, Failure> {
    let answer = aws
        .call(&Call {
            region: host.region(),
            service: "ec2",
            operation: "describe-volumes",
            args: &[
                "--filters",
                &format!("Name=tag:{PROJECT},Values={}", key.project),
                &format!("Name=tag:{PLATFORM},Values={}", key.platform),
            ],
            output: Output::Json,
        })
        .map_err(|_| failure("The host's data disks could not be read."))?;
    let mut found = None;
    for item in answer["Volumes"].as_array().ok_or_else(unsafe_source)? {
        if owner(item, &key.project).as_ref() != Some(key)
            || tag(item, name_tag(&key.platform))? != Some(disk)
        {
            continue;
        }
        let [attachment] = item["Attachments"]
            .as_array()
            .ok_or_else(unsafe_source)?
            .as_slice()
        else {
            return Err(unsafe_source());
        };
        if boot_tagged(item)?
            || found.is_some()
            || item["State"] != "in-use"
            || attachment["InstanceId"] != id
            || attachment["State"] != "attached"
        {
            return Err(unsafe_source());
        }
        let volume = item["VolumeId"]
            .as_str()
            .filter(|v| resource_id(v, "vol-"))
            .ok_or_else(unsafe_source)?;
        found = Some(volume.to_owned());
    }
    Ok(found)
}

fn check_mapping(answer: &Value, id: &str, volume: &str) -> Result<bool, Failure> {
    let [reservation] = answer["Reservations"]
        .as_array()
        .ok_or_else(unsafe_source)?
        .as_slice()
    else {
        return Err(unsafe_source());
    };
    let [instance] = reservation["Instances"]
        .as_array()
        .ok_or_else(unsafe_source)?
        .as_slice()
    else {
        return Err(unsafe_source());
    };
    if instance["InstanceId"] != id {
        return Err(unsafe_source());
    }
    let root = instance["RootDeviceName"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(unsafe_source)?;
    let mappings = instance["BlockDeviceMappings"]
        .as_array()
        .ok_or_else(unsafe_source)?;
    let mut boot = None;
    let mut data = None;
    let mut devices = BTreeSet::new();
    for mapping in mappings {
        let device = mapping["DeviceName"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(unsafe_source)?;
        if !devices.insert(device) {
            return Err(unsafe_source());
        }
        let mapped = &mapping["Ebs"]["VolumeId"];
        if (device == root || mapped == volume)
            && mapping["Ebs"]
                .get("Status")
                .is_some_and(|state| state != "attached")
        {
            return Err(unsafe_source());
        }
        if device == root {
            boot = Some(mapped);
        }
        if mapped == volume && data.replace(device).is_some() {
            return Err(unsafe_source());
        }
    }
    // A missing mapping on a stopped machine is allowed (D268 J20).
    // A mapping without a valid, distinct volume is still a doubt.
    if let Some(mapped) = boot {
        let root_id = mapped
            .as_str()
            .filter(|v| resource_id(v, "vol-"))
            .ok_or_else(unsafe_source)?;
        if root_id == volume {
            return Err(unsafe_source());
        }
    }
    if data.is_none() {
        return Err(unsafe_source());
    }
    match instance["State"]["Name"].as_str() {
        Some("running") if boot.is_some() => Ok(true),
        Some("stopped") => Ok(false),
        _ => Err(unsafe_source()),
    }
}

#[cfg(test)]
mod tests {
    use agentspace_hosts::HostKey;
    use serde_json::{Value, json};

    use super::{check_mapping, snapshot_tags};

    #[test]
    fn snapshot_tags_preserve_named_and_default_hosts() {
        let default = HostKey::from_parts("demo", "linux/amd64", None);
        let tags = snapshot_tags(&default, "build-cache");
        assert!(tags.contains("{Key=Name,Value=demo.linux-amd64-build-cache (copy)}"));
        assert!(!tags.contains("agentspace-host"));
        assert!(tags.contains("Key=agentspace-copy,Value=build-cache"));
        assert!(tags.contains("Key=agentspace-name,Value=build-cache"));
        let named = HostKey::from_parts("demo", "windows/amd64", Some("test-runner"));
        let tags = snapshot_tags(&named, "G");
        assert!(tags.contains("{Key=Name,Value=demo.windows-amd64.test-runner-G (copy)}"));
        assert!(tags.contains("Key=agentspace-host,Value=test-runner"));
        assert!(tags.contains("Key=agentspace-letter,Value=G"));
        assert!(tags.contains("Key=agentspace-copy,Value=G"));
    }

    #[test]
    fn a_missing_boot_mapping_is_allowed_only_when_stopped_with_a_known_root_name() {
        let id = format!("i-{:017x}", 1);
        let disk = format!("vol-{:017x}", 2);
        let mut answer = json!({"Reservations":[{"Instances":[{
            "InstanceId":id, "State":{"Name":"stopped"}, "RootDeviceName":"boot",
            "BlockDeviceMappings":[{"DeviceName":"data","Ebs":{"VolumeId":disk}}]
        }]}]});
        assert!(!check_mapping(&answer, &id, &disk).unwrap());
        assert!(check_mapping(&answer, &id, "other").is_err());
        for state in ["running", "stopping", "pending"] {
            answer["Reservations"][0]["Instances"][0]["State"]["Name"] = json!(state);
            assert!(check_mapping(&answer, &id, &disk).is_err());
        }
        answer["Reservations"][0]["Instances"][0]["State"]["Name"] = json!("stopped");
        let mut ambiguous = answer.clone();
        ambiguous["Reservations"][0]["Instances"][0]["BlockDeviceMappings"]
            .as_array_mut()
            .unwrap()
            .push(json!({"DeviceName":"data","Ebs":{"VolumeId":format!("vol-{:017x}",3)}}));
        assert!(check_mapping(&ambiguous, &id, &disk).is_err());
        for name in [Value::Null, json!("  ")] {
            answer["Reservations"][0]["Instances"][0]["RootDeviceName"] = name;
            assert!(check_mapping(&answer, &id, &disk).is_err());
        }
    }

    #[test]
    fn only_a_distinct_attached_volume_on_a_stable_instance_is_eligible() {
        let id = format!("i-{:017x}", 1);
        let root = format!("vol-{:017x}", 2);
        let disk = format!("vol-{:017x}", 3);
        let mut answer = json!({"Reservations":[{"Instances":[{
            "InstanceId": id, "State":{"Name":"running"}, "RootDeviceName":"boot",
            "BlockDeviceMappings":[
                {"DeviceName":"boot","Ebs":{"VolumeId": root}},
                {"DeviceName":"data","Ebs":{"VolumeId": disk}}
            ]
        }]}]});
        assert!(check_mapping(&answer, &id, &disk).unwrap());
        assert!(check_mapping(&answer, &id, &root).is_err());
        assert!(check_mapping(&answer, "other", &disk).is_err());
        assert!(check_mapping(&answer, &id, "other").is_err());
        answer["Reservations"][0]["Instances"][0]["State"]["Name"] = json!("stopping");
        assert!(check_mapping(&answer, &id, &disk).is_err());
        answer["Reservations"][0]["Instances"][0]["State"]["Name"] = json!("stopped");
        assert!(!check_mapping(&answer, &id, &disk).unwrap());
        answer["Reservations"][0]["Instances"][0]["BlockDeviceMappings"][0]["Ebs"]["VolumeId"] =
            Value::Null;
        assert!(check_mapping(&answer, &id, &disk).is_err());
    }
}
