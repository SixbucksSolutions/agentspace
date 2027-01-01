//! The warning's inventory only. No name or observation here authorizes
//! any disk change. The engine verifies the host and its disks anew.

use std::collections::{BTreeMap, BTreeSet};

use agentspace_hosts::HostKey;
use agentspace_operator_api::{Aws, AwsError, Call, Failure, Output};
use agentspace_values::{FAST_SCRATCH, is_disk_name_form};
use serde_json::Value;

use super::failure;

fn disk(volume: &Value) -> Option<(HostKey, &str)> {
    if matches!(volume["State"].as_str()?, "deleting" | "deleted") {
        return None;
    }
    let mut tags = BTreeMap::new();
    for tag in volume["Tags"].as_array()? {
        if tags
            .insert(tag["Key"].as_str()?, tag["Value"].as_str()?)
            .is_some()
        {
            return None;
        }
    }
    let host = tags.get("agentspace-host").copied();
    let key = HostKey::from_parts(
        tags.get("agentspace-project")?,
        tags.get("agentspace-platform")?,
        host,
    );
    if !key.is_valid() || key.record_host() != host {
        return None;
    }
    let name = if key.platform == "windows/amd64" {
        tags.get("agentspace-letter")
            .copied()
            .filter(|v| matches!(*v, "D" | "E" | "F" | "G"))?
    } else {
        tags.get("agentspace-name")
            .copied()
            .filter(|v| *v != FAST_SCRATCH && is_disk_name_form(v))?
    };
    Some((key, name))
}

/// One read for all the hosts in this region still owed a warning.
pub(super) fn read(
    aws: &dyn Aws,
    region: &str,
    projects: &BTreeSet<&str>,
) -> Result<BTreeMap<String, BTreeSet<String>>, Failure> {
    let filter = format!(
        "Name=tag:agentspace-project,Values={}",
        projects.iter().copied().collect::<Vec<_>>().join(",")
    );
    let bad = || failure("The disks for the two-hour warning could not be read.".into());
    let answer = aws
        .call(&Call {
            service: "ec2",
            operation: "describe-volumes",
            region,
            args: &["--filters", &filter],
            output: Output::Json,
        })
        .map_err(|error| match error {
            AwsError::SignIn => Failure::from(error),
            _ => bad(),
        })?;
    if !answer["NextToken"].is_null() {
        return Err(bad());
    }
    let mut inventory = BTreeMap::<String, BTreeSet<String>>::new();
    for (key, name) in answer["Volumes"]
        .as_array()
        .ok_or_else(bad)?
        .iter()
        .filter_map(disk)
    {
        inventory
            .entry(key.host_name())
            .or_default()
            .insert(name.to_string());
    }
    Ok(inventory)
}
