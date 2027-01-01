//! `up`'s step 1a (operator.md, up; D138, O1; #0342): the host's `provision.lock` is tried, without
//! waiting, before a stopped host is started.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **Both `up`s MUST call it**: `operator up` and the ProxyCommand's own `up`
//!   (`agentspace-ssh-proxy`), each before the shared start-and-wait step.
//! - **The shared start-and-wait step MUST NOT call it** and MUST NOT try the lock itself: a
//!   provisioning run's own start runs there, under the lock the run holds.
//! - **It holds nothing**: the try is the guard's ([`agentspace_hosts::run_is_running_keyed`]), which
//!   lets the lock go at once and creates neither the file nor the host's folder.

use std::path::Path;

use agentspace_box::{InstanceIdCache, instance_id, would_start};
use agentspace_hosts::{HostKey, HostsError, host_run_lock_path_keyed, run_is_running_keyed};
use agentspace_operator_api::{Aws, CallerFailure, Failure};

/// Step 1a. `Ok` when `up` may go on to start the host: the lock is free, or it is held and the host
/// is in no state the shared step starts it from (`running`, `pending`, or any other).
///
/// A held lock with a `stopped` or `stopping` host starts nothing: it is the failure
/// `agentspace: A provisioning run or resize for '<project>' is under way; the host was not
/// started.`, which a caller sees as it is (it names no backend). A lock that cannot be tried for
/// any other reason is not a free lock: `agentspace: Cannot take <path>: <error>.`, which a caller
/// sees as the "could not reach" line.
///
/// `cache` and `stack` give the host's instance ID as step 1 does, and are read only when the lock
/// is held. Its calls are made in `region`, the host's (D183 R2).
pub fn refuse_while_a_run_holds_the_lock(
    aws: &dyn Aws,
    region: &str,
    home: &Path,
    key: &HostKey,
    cache: &dyn InstanceIdCache,
    stack: &str,
) -> Result<(), Failure> {
    match run_is_running_keyed(home, key) {
        Ok(false) => Ok(()),
        Ok(true) => {
            let id = instance_id(aws, region, cache, stack)?;
            if would_start(aws, region, &id)? {
                return Err(Failure {
                    message: format!(
                        "agentspace: A provisioning run or resize for '{}' is under way; the host was not started.",
                        key.operator_host()
                    ),
                    caller: CallerFailure::Same,
                });
            }
            Ok(())
        }
        Err(error) => Err(cannot_take(home, key, &error)),
    }
}

/// An unreadable lock is a refusal at both the return and the start gate.
pub(crate) fn cannot_take(home: &Path, key: &HostKey, error: &HostsError) -> Failure {
    Failure {
        message: format!(
            "agentspace: Cannot take {}: {}.",
            host_run_lock_path_keyed(home, key).display(),
            error_text(error)
        ),
        caller: CallerFailure::CouldNotReach,
    }
}

/// The `<error>` of `Cannot take <path>: <error>.`: the host registry library's own text for the
/// error, with each control character a space and the one final period dropped, as the guard's
/// step 6 writes it.
fn error_text(error: &HostsError) -> String {
    let text: String = error
        .to_string()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    text.trim().trim_end_matches('.').to_string()
}
