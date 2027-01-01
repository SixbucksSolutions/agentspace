//! The five limits of one project (D261 G7). Only a confirmed change takes the writer's lock.

use std::path::Path;

use agentspace_driver_ec2::{GPUS, SIZES};
use agentspace_hosts::{Hosts, ProjectLimits};
use agentspace_state::{OutputKind, validate_output};
use serde_json::{Map, Value, json};

use super::support::{check_value, failed, flag, home_dir, paths, state_dir};
use crate::{ErrorCode, LeaseError, ParsedCommand, Sub, World};

const LIMITS: Sub = Sub::ProjectLimits;

pub(super) fn name(cmd: &ParsedCommand) -> Result<String, LeaseError> {
    check_value(
        cmd.id.as_deref().unwrap_or_default(),
        "project",
        agentspace_values::project,
    )
}

pub(super) fn refusal(code: ErrorCode, field: &str, message: &str) -> LeaseError {
    LeaseError {
        code,
        message: message.to_owned(),
        field: Some(field.to_owned()),
        lease_id: None,
        state: None,
    }
}

pub(super) fn unknown(project: &str) -> LeaseError {
    refusal(
        ErrorCode::UnknownProject,
        "project",
        &format!("Project '{project}' is not listed. Check the name or add the project first."),
    )
}

pub(super) fn registry(home: &Path, sub: Sub) -> Result<Hosts, LeaseError> {
    agentspace_hosts::read(home).map_err(|e| failed(sub, &e.to_string()))
}

pub(super) fn current(
    home: &Path,
    project: &str,
    sub: Sub,
    hosts: Option<&Hosts>,
) -> Result<(ProjectLimits, bool), LeaseError> {
    let list = agentspace_hosts::read_projects(home)
        .map_err(|e| failed(sub, &format!("Cannot read the project list. {e}")))?;
    if let Some(entry) = list.projects.into_iter().find(|p| p.name == project) {
        return Ok((entry.limits, entry.disks_end));
    }
    // A project with an older host can still lease it even if the list has no entry.
    let read;
    let hosts = match hosts {
        Some(hosts) => hosts,
        None => {
            read = registry(home, sub)?;
            &read
        }
    };
    if hosts.hosts.iter().any(|h| h.project == project) {
        Ok((ProjectLimits::defaults(), false))
    } else {
        Err(unknown(project))
    }
}

fn limit_value(field: &str, text: &str) -> Result<Value, LeaseError> {
    let value = text.trim().to_ascii_lowercase();
    let invalid = |why| refusal(ErrorCode::InvalidValue, field, why);
    match field {
        "largest-size" => {
            if !SIZES.contains(&value.as_str()) {
                return Err(invalid("Use --largest-size xs, s, m, l, xl, 2xl or 4xl."));
            }
            Ok(value.into())
        }
        "gpus" => {
            let mut gpus = Vec::new();
            if value != "none" {
                for gpu in value.split(',').map(str::trim) {
                    if !GPUS.contains(&gpu) || gpus.contains(&gpu) {
                        return Err(invalid(
                            "Use --gpus none, l4, l40s or l4,l40s. Give each GPU once.",
                        ));
                    }
                    gpus.push(gpu);
                }
            }
            Ok(json!(gpus))
        }
        _ => {
            let why = if field == "most-hosts" {
                "Give --most-hosts a whole number from 1 to 500."
            } else if field == "most-disk-gib" {
                "Give --most-disk-gib a whole number from 0 to 4294967295."
            } else {
                "Give --most-copies a whole number from 0 to 4294967295."
            };
            let number = value.parse::<u32>().map_err(|_| invalid(why))?;
            if !value.bytes().all(|b| b.is_ascii_digit())
                || (field == "most-hosts" && !(1..=500).contains(&number))
            {
                return Err(invalid(why));
            }
            Ok(number.into())
        }
    }
}

fn changes(cmd: &ParsedCommand, project: &str) -> Result<Map<String, Value>, LeaseError> {
    let mut changes = Map::new();
    for (field, raw) in &cmd.flags {
        if field != "confirm" {
            let value = limit_value(field, raw.to_str().unwrap_or_default())?;
            changes.insert(field.replace('-', "_"), value);
        }
    }
    if changes.is_empty() {
        return Err(refusal(
            ErrorCode::Usage,
            "confirm",
            "Give a limit to change with --confirm, or leave out --confirm to read the limits.",
        ));
    }
    confirm_change(
        cmd,
        project,
        "Changing a limit needs --confirm <project>. Nothing was changed.",
    )?;
    Ok(changes)
}

pub(super) fn confirm_change(
    cmd: &ParsedCommand,
    project: &str,
    missing: &str,
) -> Result<(), LeaseError> {
    let confirm =
        flag(cmd, "confirm").ok_or_else(|| refusal(ErrorCode::Usage, "confirm", missing))?;
    if confirm
        .to_str()
        .and_then(|v| agentspace_values::project(v).ok())
        .as_deref()
        != Some(project)
    {
        return Err(refusal(
            ErrorCode::InvalidValue,
            "confirm",
            "Give the same project name after --confirm. Nothing was changed.",
        ));
    }
    Ok(())
}

pub(super) fn limits(cmd: &ParsedCommand, world: &World<'_>) -> Result<Value, LeaseError> {
    let project = name(cmd)?;
    let update = (!cmd.flags.is_empty())
        .then(|| changes(cmd, &project))
        .transpose()?;
    let paths = paths(world)?;
    let home = home_dir(&paths, LIMITS)?;
    let limits = if let Some(changes) = update {
        agentspace_hosts::set_limits(home, state_dir(&paths, LIMITS)?, &project, &changes)
            .map_err(|e| failed(LIMITS, &format!("Cannot update the project list. {e}")))?
            .ok_or_else(|| unknown(&project))?
    } else {
        current(home, &project, LIMITS, None)?.0
    };
    let doc = json!({"project": project, "limits": limits.json()});
    if !validate_output(OutputKind::ProjectLimits, &doc) {
        return Err(failed(
            LIMITS,
            "The project limits document is not valid. Read the limits before trying again.",
        ));
    }
    Ok(doc)
}
