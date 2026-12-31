//! The sign-in check (lease-api.md, The sign-in check; driver.md, check_sign_in; D187, D188;
//! E1.12-T01-S01, #0502).
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **`create`, `renew`, `touch`, `resize` and `get --wait` MUST make it once their values are checked and
//!   their state folder is found, before taking the lease state lock or reading the records,
//!   except for a host's check of project ownership** (D261 G4). A failed check writes nothing.
//! - **`get` without `--wait`, `list` and `release` MUST NOT make it**: a lease can always be seen
//!   and given up.
//! - **A `--wait` MUST make it again after a poll's sleep, before the next poll, once [`AGAIN`] or more
//!   have passed since its last check ended, and never sooner** (the architect's pin P5).
//! - **Only an answer that the sign-in has expired fails a command.** Every other one changes nothing
//!   and says nothing (D187 F3).
//! - **The lease state lock MUST NOT be held during it.**

use std::panic::{AssertUnwindSafe, catch_unwind};

use agentspace_driver_api::SignIn;

use super::support::Paths;
use crate::{ErrorCode, LeaseError, Sub, World};

/// How long after its last check ended a `--wait` checks again, in the clock's whole seconds.
pub const AGAIN: i64 = 20;

/// Whether the driver that would be asked to place a lease says that the sign-in has expired. With
/// no driver there is no check. A panic in it is an answer like any other that is not sure, as one in
/// a driver's `check_pending` is: it MUST NOT fail the command.
pub fn expired(world: &World<'_>, paths: &Paths) -> bool {
    let Some(driver) = world.drivers.first() else {
        return false;
    };
    let answer = catch_unwind(AssertUnwindSafe(|| {
        driver.check_sign_in(paths.home(), world.var)
    }));
    matches!(answer, Ok(SignIn::Expired))
}

/// Before a command takes the lease lock or polls, an expired or missing sign-in yields
/// `sign_in_expired`, with `outcome` as what became of the lease.
pub fn check(world: &World<'_>, paths: &Paths, sub: Sub, outcome: &str) -> Result<(), LeaseError> {
    if expired(world, paths) {
        return Err(failure(sub, outcome));
    }
    Ok(())
}

/// The `sign_in_expired` failure, worded exactly as lease-api.md's Messages rows are (D188 L4), with
/// `outcome` as its sentence on the lease. It carries its code and its message alone (pin P7).
pub fn failure(sub: Sub, outcome: &str) -> LeaseError {
    LeaseError {
        code: ErrorCode::SignInExpired,
        message: format!(
            "agentspace {} {} failed: your AWS sign-in has expired or is missing, and nothing in \
             agentspace works without it. {outcome} Run 'aws login --remote', open its link in a \
             fresh Incognito window, then run this command again.",
            sub.command(),
            sub.name()
        ),
        field: None,
        lease_id: None,
        state: None,
    }
}
