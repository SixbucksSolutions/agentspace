//! Only the delay depends on this file. An unreadable record grants no time.

use std::fs;

use agentspace_hosts::host_dir_keyed;
use agentspace_state::{format_time, parse_time, write_atomically};
use serde::Deserialize;
use serde_json::json;

use super::{Host, Machine};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    machine: String,
    launch: String,
    stopped: String,
    at: String,
    state: String,
}

/// The regional read only selects a host. The engine re-reads the
/// machine, the stack, the volumes and the snapshots before acting.
pub struct Observation(Machine);

impl Observation {
    pub fn from_row(row: &serde_json::Value, instance: &str) -> Option<Self> {
        if !agentspace_driver_ec2::limits::boot::valid_id(instance, "i-") {
            return None;
        }
        super::inspect::machine_row(row, instance).map(Self)
    }

    pub fn instance(&self) -> &str {
        &self.0.id
    }

    pub fn stopped(&self) -> bool {
        self.0.state == "stopped"
    }

    /// Only a run after attachment and launch can make a snapshot redundant.
    pub fn cleanup_launch(&self, last_success: i64) -> Option<(i64, u32)> {
        let root = self.0.root.as_ref()?;
        let launch = agentspace_driver_ec2::limits::kept::aws_instant(&self.0.launch)?;
        (matches!(self.0.state.as_str(), "running" | "stopped")
            && root.status == "attached"
            && root.delete_on_termination
            && last_success > root.attached.0
            && last_success > launch.0)
            .then_some(launch)
    }

    /// Start the wait on the first matching stopped observation. An old
    /// note can defer work but never authorize a disk operation.
    pub fn due(&self, host: &Host<'_>, attempt: Option<i64>) -> Result<bool, &'static str> {
        if !self.stopped() || self.instance() != host.instance {
            return Ok(false);
        }
        if let Some((first, state)) = recorded(host, &self.0)
            && attempt.is_none_or(|when| when <= first)
        {
            return Ok(state != "away" && host.now.saturating_sub(first) >= 86_400);
        }
        // A clock corrected after a bad first observation could
        // otherwise grant a day that never passed.
        if !super::put::clock(host) {
            return Err("The two clocks could not be verified within five minutes.");
        }
        if !save(host, Some((&self.0, host.now)), "observed") {
            return Err("The boot disk observation could not be recorded.");
        }
        Ok(false)
    }
}

pub(super) fn first(host: &Host<'_>, machine: &Machine) -> Option<i64> {
    recorded(host, machine).map(|(first, _)| first)
}

fn recorded(host: &Host<'_>, machine: &Machine) -> Option<(i64, String)> {
    let path = host_dir_keyed(host.home, host.key).join("boot-disk.json");
    let meta = fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > 4096 {
        return None;
    }
    let record: Record = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    let first = parse_time(&record.stopped)?;
    let last = parse_time(&record.at)?;
    let (launch, _) = agentspace_driver_ec2::limits::kept::aws_instant(&machine.launch)?;
    (record.machine == machine.id
        && record.launch == machine.launch
        && matches!(
            record.state.as_str(),
            "observed" | "saving" | "detached" | "away" | "waiting" | "held"
        )
        && launch <= first
        && first <= last
        && last <= host.now)
        .then_some((first, record.state))
}

pub(super) fn save(host: &Host<'_>, seen: Option<(&Machine, i64)>, state: &str) -> bool {
    let dir = host_dir_keyed(host.home, host.key);
    let path = dir.join("boot-disk.json");
    if fs::symlink_metadata(&path).is_ok_and(|m| !m.is_file()) {
        return false;
    }
    let data = json!({"machine":host.instance,"launch":seen.map(|(m,_)|&m.launch),
        "stopped":seen.map(|(_,t)|format_time(t)),"state":state,"at":format_time(host.now)});
    fs::create_dir_all(&dir).is_ok() && write_atomically(&path, data.to_string().as_bytes()).is_ok()
}
