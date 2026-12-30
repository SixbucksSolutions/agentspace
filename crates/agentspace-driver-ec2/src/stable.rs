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
//! - **The number of the name a session connects to is read from the project list here** (D194),
//!   which the alias crate never reads. It is read without the host registry lock, which a caller
//!   that holds the lease state lock MUST NOT take for it.

use std::path::Path;

use agentspace_alias::{StableDone, StableLease, StableNumber, StableWhy};
use agentspace_hosts::{platform_place, read_projects};
use agentspace_state::{Record, parse_time};

use crate::NAME;

/// Whether `record` is a lease of this driver, the EC2 driver: its `driver` is `ec2`, or it has
/// none, as a v0 record stored `ready` or `released` (docs/state.md, The lease state file).
pub fn is_ec2_lease(record: &Record) -> bool {
    record.driver.as_deref().is_none_or(|d| d == NAME)
}

/// `record` as the choice of a stable alias reads it ([`agentspace_alias::choose_stable`]), which the
/// operator's `desktop` chooses its lease by too (#0552).
pub fn stable_lease(record: &Record) -> StableLease<'_> {
    StableLease {
        id: &record.id,
        project: &record.project,
        platform: &record.platform,
        host: record.host.as_deref(),
        state: &record.state,
        ec2: is_ec2_lease(record),
        created_at: parse_time(&record.created_at),
        expires_at: record.expires_at.as_deref().and_then(parse_time),
        host_alias: record.ssh.as_ref().map(|s| s.host_alias.as_str()),
    }
}

/// The number of `project`'s stable alias on `platform`, as the project list under `home` gives it. A
/// list that cannot be read or is not valid is [`StableNumber::Unreadable`], and so is one with no
/// `home` to read it under. A missing list lists nothing. A host's name in the EC2 console is given the
/// same number ([`crate::console_name`]).
pub(crate) fn number_in_list(home: Option<&Path>, project: &str, platform: &str) -> StableNumber {
    match home.map(read_projects) {
        Some(Ok(list)) => platform_place(&list, project, platform)
            .map_or(StableNumber::NotListed, StableNumber::Listed),
        Some(Err(_)) | None => StableNumber::Unreadable,
    }
}

/// Writes, leaves alone or removes `project`'s stable alias on `platform` in `ssh_dir`, choosing
/// from `leases`, the records as the caller has just written them, as of `now`, the caller's
/// reading's time under the lock it holds ([`agentspace_alias::keep_stable_alias`]). The project
/// list under `home` is read once, for the number of the name a session connects to, and a list that
/// cannot be read fails nothing (D194). `home` `None` is a home folder that cannot be used.
pub fn keep_stable_alias(
    home: Option<&Path>,
    ssh_dir: &Path,
    leases: &[Record],
    key: &agentspace_hosts::HostKey,
    now: i64,
) -> Result<StableDone, StableWhy> {
    let views: Vec<StableLease<'_>> = leases.iter().map(stable_lease).collect();
    let number = number_in_list(home, &key.project, &key.platform);
    agentspace_alias::keep_stable_alias(ssh_dir, &views, key, number, now)
}
