//! Putting away a stopped machine's boot disk (D268, D269 P2).
//!
//! RFC 2119 keywords apply. Callers MUST hold the host's provision.lock.
//! Before a put-away the caller MUST also check under the lease lock that
//! no lease is live and that every due data disk end has been settled.
//! Only AWS identifies the disk and its snapshot. The local observation
//! starts the delay and records progress. It never selects a resource.

mod stack;
pub use stack::instance_id;

use std::path::Path;

use agentspace_hosts::HostKey;
use agentspace_operator_api::{Aws, Failure};

/// The caller supplies the instance ID even for an incomplete stack (J10).
pub struct Host<'a> {
    pub aws: &'a dyn Aws,
    pub key: &'a HostKey,
    pub region: &'a str,
    pub stack: &'a str,
    pub instance: &'a str,
    pub home: &'a Path,
    pub state_dir: &'a Path,
    pub now: i64,
    pub aws_time: &'a dyn Fn(&str) -> Option<i64>,
}

/// Snapshot use in GiB, provisioned GiB and the snapshot's UTC start second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Nothing(&'static str),
    Saving,
    Detaching,
    Away { gib: f64, of: i64, since: i64 },
    Waiting(&'static str),
    Held(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Back {
    WasThere,
    Attached,
    Restored { gib: i64 },
}

/// A read-only view for status. A missing root alone is no proof of a save.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Present,
    Away { gib: f64, of: i64, since: i64 },
    Held(&'static str),
}

const UNKNOWN: &str = "The boot disk could not be verified.";

/// Takes at most one step. A manual request skips only the delay.
pub fn put_away(host: &Host<'_>, _by_hand: bool) -> Step {
    if stack::complete(host).is_err() {
        return Step::Held(UNKNOWN);
    }
    Step::Held(UNKNOWN)
}

/// The same decision without writing files, tags or resources.
pub fn preview(_host: &Host<'_>, _by_hand: bool) -> Step {
    Step::Held(UNKNOWN)
}

/// Returns once the root is present and any attachment by us is verified.
pub fn bring_back(_host: &Host<'_>) -> Result<Back, Failure> {
    Err(crate::step_failed(
        "agentspace: The boot disk could not be verified.",
    ))
}

pub fn read(_host: &Host<'_>) -> State {
    State::Held(UNKNOWN)
}

/// Whether a successful run and initialization allowed deletion (J15).
pub fn cleanup(_host: &Host<'_>, _last_success: i64) -> Result<bool, Failure> {
    Ok(false)
}
