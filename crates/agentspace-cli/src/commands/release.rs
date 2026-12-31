//! `release` (lease-api.md, `agentspace lease release`; driver.md, Release a lease; docs/state.md,
//! Release, and what it leaves).

use agentspace_driver_api::LeaseRef;
use agentspace_hosts::{HostKey, lease_key, lease_on_host};
use agentspace_state::{
    NotValid, Record, StoreError, format_time, is_live, lease_document, lock, read, serialize,
    write,
};
use serde_json::Value;

use super::support::{
    Purpose, check_scope, confirm_stop, context, driver_failure, failed, find_lease, keep_stable,
    lease_document_is_valid, lease_id, not_valid_document, paths, state_dir, store_error,
    stored_driver,
};
use crate::{LeaseError, ParsedCommand, Sub, World};

/// `release <id>`: the ID, then [`release_id`]. It makes no sign-in check (D188 L2).
pub fn release(cmd: &ParsedCommand, world: &World<'_>) -> Result<Value, LeaseError> {
    release_id(&lease_id(cmd)?, world, cmd)
}

/// Releases the lease `id`, a normalized ID, for `release`, and for a `create --wait` whose sign-in
/// expired (lease-api.md, The sign-in check): the records under the lock (or no home), `not_found`,
/// and then by the stored state, as lease-api.md's table says:
/// - `unsatisfiable`: nothing changes, and the lease is printed as it is.
/// - `pending` with no driver stored: the record is written `released`; no driver is asked and no
///   file is touched.
/// - `pending` that carries a driver, `ready` (which includes `expired`) and `released`: the
///   driver's `check_release`, then the record written `released` unless it already is, then the
///   driver's `release`. A failed delete leaves the record `released`, and a retry finishes the
///   job. So a placement killed partway leaves no key, certificate or alias once its lease is
///   released (lease-api.md, `release`; card #0150). A driver this build lacks fails the release
///   as for a `ready` lease; with no home folder, a `pending` lease's driver is not asked, and the
///   record is written `released` all the same.
pub fn release_id(id: &str, world: &World<'_>, cmd: &ParsedCommand) -> Result<Value, LeaseError> {
    let paths = paths(world)?;
    let dir = state_dir(&paths, Sub::Release)?;
    check_scope(cmd, dir, id)?;
    let held = lock(dir).map_err(store_error)?;
    // The clock is read once the lock is held, never before a wait on it.
    let now = (world.now)();
    let file = read(dir).map_err(store_error)?;
    let index = find_lease(&file.leases, id, cmd.asked_by.as_ref())?;
    let record = &file.leases[index];

    let mut next = file.clone();
    let changed = match record.state.as_str() {
        "unsatisfiable" | "released" => false,
        "pending" | "ready" => {
            let r = &mut next.leases[index];
            r.state = "released".to_owned();
            r.released_at = Some(format_time(now));
            r.ssh = None;
            true
        }
        // The schema allows no other stored state.
        _ => {
            return Err(failed(
                Sub::Release,
                "The lease's recorded state is not one release knows. Nothing was changed.",
            ));
        }
    };
    let key = lease_key(record);
    let allow_stop = record.state != "unsatisfiable" && may_stop(cmd, &key, &next.leases, now)?;
    // The change and its document are checked before anything changes, so a failed check changes
    // nothing: the records' own check first, as `create` and `renew` do.
    if changed && let Err(NotValid(why)) = serialize(&next) {
        return Err(store_error(StoreError::Unwritable(why)));
    }
    let doc = lease_document(&next.leases[index], now);
    if !lease_document_is_valid(&doc) {
        return Err(not_valid_document(Sub::Release));
    }

    let driver_has_it = match record.state.as_str() {
        "ready" | "released" => true,
        "pending" => record.driver.is_some(),
        _ => false,
    };
    let driver = if driver_has_it {
        Some(stored_driver(world, record, Sub::Release)?)
    } else {
        None
    };
    // A `pending` lease needs no file, so with no home folder its driver's cleanup is skipped and
    // the release still succeeds (driver.md, Release a lease, pin P16; lease-api.md, Exit codes
    // and errors, step 5). A later release of the `released` lease, with the home set, removes
    // what is left.
    let driver = driver.filter(|_| record.state != "pending" || paths.has_home());
    if let Some(driver) = driver {
        let ctx = context(world, &paths, Sub::Release, Purpose::Release)?;
        let lease = LeaseRef {
            id,
            project: &record.project,
            platform: &record.platform,
            host: record.host.as_deref(),
        };
        driver
            .check_release(&ctx, &lease)
            .map_err(|f| driver_failure(cmd, &f))?;
        if changed {
            write(dir, &next, &held).map_err(store_error)?;
        }
        // From v1.0-T00, for a lease stored `ready` or `released`, once the record is `released`
        // and before the driver ends its connections and deletes its alias file: the project's
        // stable alias for the platform, so it moves to another `ready` lease, or goes, while this
        // lease's files are still there (docs/state.md, Release, and what it leaves, step 2; pin
        // S-RELEASE). Its failure fails no `release`.
        if matches!(record.state.as_str(), "ready" | "released") {
            keep_stable(
                Sub::Release,
                cmd.asked_by.is_some(),
                paths.home(),
                Some(&ctx.ssh_dir),
                &next.leases,
                &next.leases[index],
                now,
            );
        }
        if cmd.asked_by.as_ref() == Some(&key) {
            driver.release_self(&ctx, &lease, allow_stop)
        } else if allow_stop {
            driver.release(&ctx, &lease)
        } else {
            driver.release_without_stop(&ctx, &lease)
        }
        .map_err(|f| driver_failure(cmd, &f))?;
    } else if changed {
        write(dir, &next, &held).map_err(store_error)?;
    }
    drop(held);
    Ok(doc)
}

/// Even a retry of a released lease can ask for a stop. A sibling lease
/// MUST be ready to prevent a provisioning run resizing the host to the
/// remaining pending requests. Even that lease can expire during cleanup,
/// so an unconfirmed self-release skips the stop in the driver too
/// (D261 G5).
fn may_stop(
    cmd: &ParsedCommand,
    key: &HostKey,
    remaining: &[Record],
    now: i64,
) -> Result<bool, LeaseError> {
    let Err(refusal) = confirm_stop(cmd, key) else {
        return Ok(true);
    };
    if remaining
        .iter()
        .any(|r| r.state == "ready" && lease_on_host(r, key) && is_live(r, now))
    {
        Ok(false)
    } else {
        Err(refusal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_release_yes_confirms_the_last_self_release() {
        let key = HostKey::named("sample", "linux/arm64", "builder");
        let mut cmd = ParsedCommand {
            sub: Sub::Release,
            asked_by: Some(key.clone()),
            flags: vec![],
            id: None,
        };
        assert!(may_stop(&cmd, &key, &[], 0).is_err());
        cmd.flags
            .push((crate::parse::YES.to_owned(), Default::default()));
        assert!(may_stop(&cmd, &key, &[], 0).unwrap());
        cmd.sub = Sub::Create;
        assert!(may_stop(&cmd, &key, &[], 0).is_err());
    }
}
