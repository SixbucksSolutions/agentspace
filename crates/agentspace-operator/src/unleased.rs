//! `down -Unleased` (docs/operator.md, down; docs/decisions.md, D153 F3, D158 U4 and U5, and D175
//! K14): the stop a release asks once it leaves no live lease, which stops the host only when no
//! lease wants it and no provisioning run is making it.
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
//!   held until AWS has answered. A lease made after the read, while the lock is held, is
//!   answered `pending` and never `ready` on the host being stopped (the driver's place, F1 and the
//!   lock check of D77), and a later `get` or `create` that finds the lock free starts the run that
//!   starts the host (D156 T4).
//! - **A stop that is not made exits 0, with one line on stderr saying why, printed whatever
//!   `-Quiet` says.** A lease state file that cannot be read, or a lock that cannot be taken, stops
//!   nothing and fails the command.
//! - **It writes no alias and signs no certificate**: the stop alone, as `down -All` makes it.
//! - **Every run past the command line's checks MUST add one line to `release.log` as it ends**
//!   (D175 K14; [`log_end`]), a failure before the host's record is found included: a release that
//!   asked the stop started it detached, so nobody reads its stderr or its exit code. **The line
//!   MUST NOT change the command**: one that cannot be written is ignored, and a missing state
//!   folder is not made for it.

use std::fs;
use std::io::ErrorKind;

use agentspace_hosts::HostKey;
use agentspace_operator_api::Failure;

use crate::Request;
use crate::cache::read_registry;
use crate::commands::{Parts, named_key, resolve, stop};
use crate::retire::{fail, fragment, take_lease_lock};
use crate::status;

/// How a run that did not fail ended.
enum End {
    /// EC2 took the stop request. The host may still be running: the command does not wait.
    Accepted,
    /// No stop was asked of EC2, and why: the words of the stderr line after `stopped nothing: `,
    /// without its final period.
    NotMade(String),
}

/// The line of a stop that was not made: `agentspace: down -Unleased stopped nothing: <why>.`
fn nothing(why: &str) -> String {
    format!("agentspace: down -Unleased stopped nothing: {why}.")
}

/// `down -Unleased` of the host `request` names, and the line of how it ended.
pub(crate) fn run_unleased(request: &Request, parts: &Parts) -> Result<(), Failure> {
    let key = named_key(request)?;
    let ended = down_unleased(parts, &key);
    log_end(parts, &key, &ended);
    ended.map(|_| ())
}

/// Adds the run's one line to `release.log`, `<UTC time> host=<host name> <text>`, in the state
/// folder the command reads `leases.json` from (docs/state.md, "The release log"; D175 K14).
fn log_end(parts: &Parts, key: &HostKey, ended: &Result<End, Failure>) {
    let text = match ended {
        Ok(End::Accepted) => "stop accepted".to_string(),
        Ok(End::NotMade(why)) => format!("stop not made reason={why}"),
        Err(failure) => format!("stop failed reason={}", one_line(&failure.message)),
    };
    let state_dir = parts.reach.lease_state_dir(parts.ctx);
    agentspace_driver_ec2::append_host_line(&state_dir, key, &text);
}

/// A failure's message as the log holds it: without its `agentspace: ` prefix, each control
/// character written `?`, as `provision.log` and `guard.log` write one.
fn one_line(message: &str) -> String {
    message
        .strip_prefix("agentspace: ")
        .unwrap_or(message)
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// The stop itself (D158 U4), and how it ended.
fn down_unleased(parts: &Parts, key: &HostKey) -> Result<End, Failure> {
    let home = &parts.ctx.home;
    let host = resolve(&read_registry(home)?, key)?;
    // Step 1: the host's `provision.lock`, one try, held until the stop is answered.
    let _run_lock = match agentspace_hosts::try_run_lock_keyed(home, key) {
        Ok(Some(lock)) => lock,
        Ok(None) => {
            let why = format!(
                "a provisioning run or deploy for '{}' is running",
                key.host_name()
            );
            parts.report.report(&nothing(&why));
            return Ok(End::NotMade(why));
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
        let why = format!(
            "project '{}' has a live lease on {}",
            key.project, key.platform
        );
        parts.report.report(&nothing(&why));
        return Ok(End::NotMade(why));
    }

    // Step 4: the stop, as plain `down` makes it, and no alias or certificate after it.
    stop(parts, &host)?;
    Ok(End::Accepted)
}
