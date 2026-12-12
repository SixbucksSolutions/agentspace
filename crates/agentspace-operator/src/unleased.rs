//! `down -Unleased` (docs/operator.md, down; docs/decisions.md, D153 F3 and D158 U4 and U5): the
//! stop a release asks once it leaves no live lease, which stops the host only when no lease wants
//! it and no provisioning run is making it.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **It takes its locks as `retire` does, in the order of the locks** (docs/state.md, "The order
//!   of the locks"): the host's `provision.lock` first, tried once and never waited for, then the
//!   lease state lock, waited for up to its 30 seconds.
//! - **A held `provision.lock` stops nothing**: a provisioning run or deploy is making the host, so
//!   a lease made after the release is placed by it, never stopped under it.
//! - **A live lease (`pending` or `ready`) of the project on the platform, read under the lease
//!   state lock, stops nothing**: a lease made between the release and the stop wins.
//! - **The lease state lock MUST be released before any call to AWS**, and the `provision.lock` is
//!   held for the command's whole life. A lease made after the read, while the lock is held, is
//!   answered `pending` and never `ready` on the host being stopped (the driver's place, F1 and the
//!   lock check of D77), and a later `get` or `create` that finds the lock free starts the run that
//!   starts the host (D156 T4).
//! - **A stop that is not made exits 0, with one line on stderr saying why, printed whatever
//!   `-Quiet` says**, since it is the only record of it. A lease state file that cannot be read, or
//!   a lock that cannot be taken, stops nothing and fails the command.
//! - **It writes no alias and signs no certificate**: the stop alone, as `down -All` makes it.

use std::fs;
use std::io::ErrorKind;

use agentspace_operator_api::Failure;

use crate::commands::{HostRef, Parts, stop};
use crate::retire::{fail, fragment, take_lease_lock};
use crate::status;

/// The line of a stop that was not made: `agentspace: down -Unleased stopped nothing: <why>.`
fn nothing(why: &str) -> String {
    format!("agentspace: down -Unleased stopped nothing: {why}.")
}

/// `down -Unleased` of the host `host` (D158 U4).
pub(crate) fn down_unleased(parts: &Parts, host: &HostRef) -> Result<(), Failure> {
    let home = &parts.ctx.home;
    let key = &host.key;
    // Step 1: the host's `provision.lock`, one try, held until the command ends.
    let _run_lock = match agentspace_hosts::try_run_lock_keyed(home, key) {
        Ok(Some(lock)) => lock,
        Ok(None) => {
            parts.report.report(&nothing(&format!(
                "a provisioning run or deploy for '{}' is running",
                key.host_name()
            )));
            return Ok(());
        }
        Err(e) => {
            return Err(fail(format!(
                "agentspace: Cannot take the provisioning run's lock of '{}': {}.",
                key.host_name(),
                fragment(&e.to_string())
            )));
        }
    };

    // Step 2: a lockless check that the lease state file exists, so that a missing one leaves no
    // `leases.lock` and no state folder behind (as `retire`'s step 4).
    let state_dir = parts.reach.lease_state_dir(parts.ctx);
    if matches!(
        fs::metadata(state_dir.join("leases.json")),
        Err(e) if e.kind() == ErrorKind::NotFound
    ) {
        return Err(fail(status::unreadable_message(
            &state_dir,
            "the file does not exist",
        )));
    }

    // Step 3: the lease state lock, the file read whole under it, and the lock released before any
    // call to AWS.
    let lease_lock = take_lease_lock(&state_dir)?;
    let now = status::unix_seconds(parts.clock.utc_now());
    let view = status::read_leases(&state_dir, now)
        .map_err(|reason| fail(status::unreadable_message(&state_dir, &reason)))?;
    let live = view.live(key);
    drop(lease_lock);
    if live > 0 {
        parts.report.report(&nothing(&format!(
            "project '{}' has a live lease on {}",
            key.project, key.platform
        )));
        return Ok(());
    }

    // Step 4: the stop, as plain `down` makes it, and no alias or certificate after it.
    stop(parts, host)
}
