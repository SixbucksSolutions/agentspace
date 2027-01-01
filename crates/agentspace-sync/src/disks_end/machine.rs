//! The stack names the current machine. A cache or the registry can still
//! name its predecessor after a replacement.

use std::collections::{BTreeMap, BTreeSet};

use agentspace_driver_ec2::limits::kept::aws_time;
use agentspace_operator_api::{AwsError, Call, Output};
use serde_json::Value;

use super::{Check, Host, Pause};

const STACK: Pause = Pause::Held("The host's stack could not be verified.");
const INSTANCE: Pause = Pause::Held("The host's machine could not be verified.");

/// The machine's data mappings by volume. Only a stopped machine can
/// have its boot volume put away (D268 J20).
#[derive(PartialEq, Eq)]
pub(super) struct Machine {
    pub id: String,
    pub root: Option<String>,
    pub devices: BTreeMap<String, String>,
    pub since: Option<i64>,
    pub launch: String,
}

pub(super) fn valid_id(text: &str, prefix: &str) -> bool {
    text.strip_prefix(prefix).is_some_and(|digits| {
        matches!(digits.len(), 8 | 17)
            && digits
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

fn only(array: &Value) -> Option<&Value> {
    let [one] = array.as_array()?.as_slice() else {
        return None;
    };
    Some(one)
}

/// A stack in the middle of a change can have an old instance in its outputs.
/// One answer gives both the status and the ID so they cannot be from two reads.
pub(super) fn stopped(host: &Host<'_>) -> Check<Option<Machine>> {
    inspect(host, false).map(|(machine, _)| machine)
}

pub(super) fn inspect(host: &Host<'_>, for_run: bool) -> Check<(Option<Machine>, bool)> {
    let response = match host.aws.call(&Call {
        region: host.region,
        service: "cloudformation",
        operation: "describe-stacks",
        args: &["--stack-name", host.stack],
        output: Output::Json,
    }) {
        Ok(answer) if answer["NextToken"].is_null() => answer,
        Err(AwsError::Failed(error))
            if error
                .trim_end()
                .ends_with(&format!("Stack with id {} does not exist", host.stack)) =>
        {
            return Ok((None, false));
        }
        _ => return Err(STACK),
    };
    let stack = only(&response["Stacks"]).ok_or(STACK)?;
    if !stack["StackName"].is_null() && stack["StackName"] != host.stack {
        return Err(STACK);
    }
    match stack["StackStatus"].as_str() {
        Some(
            "CREATE_COMPLETE"
            | "UPDATE_COMPLETE"
            | "UPDATE_ROLLBACK_COMPLETE"
            | "IMPORT_COMPLETE"
            | "IMPORT_ROLLBACK_COMPLETE",
        ) => (),
        Some(state) if state.ends_with("_IN_PROGRESS") => {
            return Err(Pause::Waiting("The host's stack is changing."));
        }
        _ => return Err(STACK),
    }
    let outputs = stack["Outputs"].as_array().ok_or(STACK)?;
    let mut ids = outputs
        .iter()
        .filter(|row| row["OutputKey"] == "InstanceId");
    let id = ids
        .next()
        .and_then(|row| row["OutputValue"].as_str())
        .filter(|id| valid_id(id, "i-"))
        .ok_or(STACK)?;
    if ids.next().is_some() {
        return Err(STACK);
    }
    let response = match host.aws.call(&Call {
        region: host.region,
        service: "ec2",
        operation: "describe-instances",
        args: &["--instance-ids", id],
        output: Output::Json,
    }) {
        Ok(answer) if answer["NextToken"].is_null() => answer,
        Err(AwsError::Failed(error))
            if error.contains("(InvalidInstanceID.NotFound)")
                && error
                    .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
                    .any(|word| word == id) =>
        {
            return Ok((None, false));
        }
        _ => return Err(INSTANCE),
    };
    let instance = only(&response["Reservations"])
        .and_then(|row| only(&row["Instances"]))
        .filter(|row| row["InstanceId"] == id)
        .ok_or(INSTANCE)?;
    match instance["State"]["Name"].as_str() {
        Some("terminated") => Ok((None, false)),
        Some("stopped") => Ok((Some(read_machine(instance, id).ok_or(INSTANCE)?), false)),
        Some("running") if for_run => Ok((Some(read_machine(instance, id).ok_or(INSTANCE)?), true)),
        Some("stopping" | "shutting-down") => {
            Err(Pause::Waiting("The host's machine is stopping."))
        }
        Some("pending" | "running") => Err(Pause::Held("The host's machine is not stopped.")),
        _ => Err(INSTANCE),
    }
}

fn read_machine(instance: &Value, id: &str) -> Option<Machine> {
    let root_name = instance["RootDeviceName"]
        .as_str()
        .filter(|s| !s.trim().is_empty())?;
    let mut devices = BTreeMap::new();
    let mut root = None;
    let mut names = BTreeSet::new();
    for mapping in instance["BlockDeviceMappings"].as_array()? {
        let device = mapping["DeviceName"]
            .as_str()
            .filter(|s| !s.trim().is_empty())?;
        if !names.insert(device) {
            return None;
        }
        let volume = mapping["Ebs"]["VolumeId"]
            .as_str()
            .filter(|v| valid_id(v, "vol-"))?;
        if device == root_name {
            if root.replace(volume.to_string()).is_some() {
                return None;
            }
        } else if mapping["Ebs"]["DeleteOnTermination"] != false
            || devices
                .insert(volume.to_string(), device.to_string())
                .is_some()
        {
            return None;
        }
    }
    match &root {
        Some(volume) if devices.contains_key(volume) => return None,
        None if instance["State"]["Name"] != "stopped" => return None,
        _ => (),
    }
    // The tag preserves fractions exactly, even across starts in one second.
    let launch = instance["LaunchTime"].as_str().filter(|t| t.len() <= 64)?;
    let launched = aws_time(launch)?;
    // A guest shutdown returned "User initiated" with no timestamp.
    // An absent time is not evidence of a stop. The launch tag is.
    let since = instance["StateTransitionReason"].as_str().and_then(|s| {
        let (_, stamp) = s.rsplit_once('(')?;
        let utc = stamp.strip_suffix(" GMT)")?.replace(' ', "T");
        agentspace_state::parse_time(&format!("{utc}Z"))
    });
    if since.is_some_and(|stopped| stopped < launched) {
        return None;
    }
    Some(Machine {
        id: id.to_owned(),
        root,
        devices,
        since,
        launch: launch.to_owned(),
    })
}
