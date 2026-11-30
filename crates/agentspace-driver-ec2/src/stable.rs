//! A project's stable alias from the lease state file's records (docs/state.md, "A project's stable
//! alias"; D118; pins S-WHO and S-DRIVER, ruled as proposed in P11 for v1.0-T00b).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **This is not a driver operation** (pin S-WHO): the lease CLI calls it for `create`, `renew` and
//!   `release`, and [`crate::place_pending`] for a provisioning run, each under the lease state lock
//!   it already holds. driver.md's boundary does not change.
//! - **Only a lease of this driver is chosen, and only a change to one makes a write** (pin
//!   S-DRIVER): a record whose `driver` is `ec2`, or a stored `ready` or `released` record with no
//!   `driver`, which the v0 default driver renews and releases. The alias files it copies are this
//!   driver's.

use std::path::Path;

use agentspace_alias::{StableDone, StableLease, StableWhy};
use agentspace_state::{Record, parse_time};

use crate::NAME;

/// Whether `record` is a lease of this driver, the EC2 driver: its `driver` is `ec2`, or it has
/// none, as a v0 record stored `ready` or `released` (docs/state.md, The lease state file).
pub fn is_ec2_lease(record: &Record) -> bool {
    record.driver.as_deref().is_none_or(|d| d == NAME)
}

fn view(record: &Record) -> StableLease<'_> {
    StableLease {
        id: &record.id,
        project: &record.project,
        platform: &record.platform,
        state: &record.state,
        ec2: is_ec2_lease(record),
        created_at: parse_time(&record.created_at),
        expires_at: record.expires_at.as_deref().and_then(parse_time),
        host_alias: record.ssh.as_ref().map(|s| s.host_alias.as_str()),
    }
}

/// Writes, leaves alone or removes `project`'s stable alias on `platform` in `ssh_dir`, choosing
/// from `leases`, the records as the caller has just written them, as of `now`, the caller's
/// reading's time under the lock it holds ([`agentspace_alias::keep_stable_alias`]).
pub fn keep_stable_alias(
    ssh_dir: &Path,
    leases: &[Record],
    project: &str,
    platform: &str,
    now: i64,
) -> Result<StableDone, StableWhy> {
    let views: Vec<StableLease<'_>> = leases.iter().map(view).collect();
    agentspace_alias::keep_stable_alias(ssh_dir, &views, project, platform, now)
}
