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

pub(super) fn first(host: &Host<'_>, machine: &Machine) -> Option<i64> {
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
        .then_some(first)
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
