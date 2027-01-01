//! A project's data disk terms (D265 H19). A change sets the default for new
//! leases only. Every live lease is reported with the terms it already has.

use agentspace_hosts::lease_key;
use agentspace_state::{OutputKind, is_live, validate_output};
use serde_json::{Value, json};

use super::project_limits::{confirm_change, current, name, refusal, unknown};
use super::support::{failed, flag, home_dir, paths, state_dir, store_error};
use crate::{ErrorCode, LeaseError, ParsedCommand, Sub, World};

const DISKS: Sub = Sub::ProjectDisks;

fn change(cmd: &ParsedCommand, project: &str) -> Result<Option<bool>, LeaseError> {
    let Some(mode) = flag(cmd, "end-with-lease") else {
        if flag(cmd, "confirm").is_some() {
            return Err(refusal(
                ErrorCode::Usage,
                "confirm",
                "Give --end-with-lease on or off with --confirm, or omit both to read the terms.",
            ));
        }
        return Ok(None);
    };
    let mode = mode.to_str().unwrap_or_default().trim();
    let enabled = match mode.to_ascii_lowercase().as_str() {
        "on" => true,
        "off" => false,
        _ => {
            return Err(refusal(
                ErrorCode::InvalidValue,
                "end-with-lease",
                "Use --end-with-lease on or off. Nothing was changed.",
            ));
        }
    };
    confirm_change(
        cmd,
        project,
        "Changing disk terms needs --confirm <project>. Nothing was changed.",
    )?;
    Ok(Some(enabled))
}

pub(super) fn disks(cmd: &ParsedCommand, world: &World<'_>) -> Result<Value, LeaseError> {
    let project = name(cmd)?;
    let update = change(cmd, &project)?;
    let paths = paths(world)?;
    let home = home_dir(&paths, DISKS)?;
    let dir = state_dir(&paths, DISKS)?;

    // Serialize the change and the report with lease creation, in the
    // same lock order. A failed read or an invalid answer changes nothing.
    let _leases = agentspace_state::lock(dir).map_err(store_error)?;
    let held = agentspace_hosts::lock(home).map_err(|e| failed(DISKS, &e.to_string()))?;
    let end_with_lease = if let Some(enabled) = update {
        enabled
    } else {
        current(home, &project, DISKS, None)?.1
    };
    let records = agentspace_state::read(dir).map_err(store_error)?;
    let now = (world.now)();
    let leases: Vec<_> = records
        .leases
        .iter()
        .filter(|r| r.project == project && is_live(r, now))
        .map(|r| {
            json!({
                "id": r.id, "host": lease_key(r).host, "platform": r.platform,
                "state": r.state, "end_with_lease": r.disks_end,
            })
        })
        .collect();
    let doc = json!({
        "project": project, "end_with_lease": end_with_lease,
        "applies_to": "new_leases", "leases": leases,
    });
    if !validate_output(OutputKind::ProjectDisks, &doc) {
        return Err(failed(
            DISKS,
            "The project disk terms document is not valid. Nothing was changed.",
        ));
    }
    if let Some(enabled) = update {
        agentspace_hosts::set_disks_end(home, &project, enabled, &held)
            .map_err(|e| failed(DISKS, &format!("Cannot update the project list. {e}")))?
            .ok_or_else(|| unknown(&project))?;
    }
    Ok(doc)
}
