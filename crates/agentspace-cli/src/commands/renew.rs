//! `renew` (lease-api.md, `agentspace lease renew`; driver.md, Renew a lease; docs/state.md,
//! Renewal).

use agentspace_driver_api::LeaseRef;
use agentspace_state::{NotValid, format_time, lease_document, lock, read, serialize, write};
use serde_json::Value;

use super::sign_in;
use super::support::{
    Purpose, check_scope, check_value, context, driver_failure, failed, find_lease, flag,
    keep_stable, lease_document_is_valid, lease_id, paths, stable_ssh_dir, state_dir, store_error,
    stored_driver, unwritable_why,
};
use crate::{ErrorCode, LeaseError, ParsedCommand, Sub, World};

/// `invalid_state` for a lease that is not `ready` (lease-api.md, Messages).
fn invalid_state(id: &str, state: &str) -> LeaseError {
    let advice = match state {
        "expired" => "Create a new lease.".to_owned(),
        "pending" => "Wait for it to be ready.".to_owned(),
        other => format!("The {other} state is final."),
    };
    LeaseError {
        code: ErrorCode::InvalidState,
        message: format!(
            "Lease '{id}' is {state}, and only a ready lease can be renewed. {advice}"
        ),
        field: None,
        lease_id: Some(id.to_owned()),
        state: Some(state.to_owned()),
    }
}

/// `renew <id> [--ttl <duration>]`: the ID, then the TTL, then the sign-in (or no home), the records
/// under the lock, `not_found`, `invalid_state`, the driver, the context, the renewal, the record, and
/// then `commit()` once the write succeeded or `rollback()` when it failed. A renewed lease's host
/// is then reached over ssh, once, with the lock freed (`reach.rs`; E1.08-T01-S02, #0469; D206 W4a).
pub fn renew(cmd: &ParsedCommand, world: &World<'_>) -> Result<Value, LeaseError> {
    let id = lease_id(cmd)?;
    let ttl = flag(cmd, "ttl")
        .map(|v| check_value(v, "ttl", agentspace_values::ttl))
        .transpose()?;
    let paths = paths(world)?;
    let dir = state_dir(&paths, Sub::Renew)?;
    check_scope(cmd, dir, &id)?;
    sign_in::check(world, &paths, Sub::Renew, "The lease was not renewed.")?;
    let held = lock(dir).map_err(store_error)?;
    // The clock is read once the lock is held, so a renew that waited on it decides expiry with
    // the time it reads the lease at (lease-api.md, States; driver.md, Renew a lease).
    let now = (world.now)();
    let file = read(dir).map_err(store_error)?;
    let index = find_lease(&file.leases, &id, cmd.asked_by.as_ref())?;
    let record = &file.leases[index];
    // The state as of now: a stored `ready` past its expiry is `expired`, refused before any
    // driver is asked (driver.md, Ordering and concurrency).
    let current = lease_document(record, now);
    let state = current
        .get("state")
        .and_then(Value::as_str)
        .unwrap_or(&record.state);
    if state != "ready" {
        return Err(invalid_state(&id, state));
    }
    let ttl_seconds = match ttl {
        Some(t) => t,
        None => u32::try_from(record.ttl_seconds).map_err(|_| {
            failed(
                Sub::Renew,
                "The lease's recorded TTL cannot be used. Nothing was changed.",
            )
        })?,
    };
    let driver = stored_driver(world, record, Sub::Renew)?;
    let ctx = context(world, &paths, Sub::Renew, Purpose::Renew)?;
    let lease = LeaseRef {
        id: &id,
        project: &record.project,
        platform: &record.platform,
        host: record.host.as_deref(),
    };
    // The renewal is bound to a name and held, under the lock, until it is committed or rolled
    // back: dropped without either, it puts the previous certificate back (card #0106's ruling).
    let renewal = driver
        .renew(&ctx, &lease, ttl_seconds)
        .map_err(|f| driver_failure(cmd, &f))?;
    let mut next = file.clone();
    next.leases[index].expires_at = Some(format_time(renewal.expires_at()));
    next.leases[index].ttl_seconds = i64::from(ttl_seconds);
    next.leases[index].touched_at = Some(format_time(now));
    let doc = lease_document(&next.leases[index], now);
    // The records' own check first, then the document's, then the write (as `create` does).
    let written = match serialize(&next) {
        Err(NotValid(why)) => Err(why),
        Ok(_) if !lease_document_is_valid(&doc) => {
            Err("the lease's document is not valid".to_owned())
        }
        Ok(_) => write(dir, &next, &held).map_err(|e| unwritable_why(&e).to_owned()),
    };
    let renewed = match written {
        Ok(()) => {
            renewal.commit();
            // From v1.0-T00, still under the lock: the project's stable alias for the lease's
            // platform, which a later `expires_at` can move to this lease, in the folder `release`
            // uses (docs/state.md, Renewal, step 9; pin S-RENEW-SSH). Its failure fails no `renew`.
            let ssh_dir = stable_ssh_dir(&paths, Sub::Renew);
            keep_stable(
                Sub::Renew,
                cmd.asked_by.is_some(),
                paths.home(),
                ssh_dir.as_deref(),
                &next.leases,
                &next.leases[index],
                now,
            );
            drop(held);
            Ok(doc)
        }
        Err(why) => {
            let first = format!("The lease records could not be written: {why}.");
            let error = match renewal.rollback() {
                Ok(()) => LeaseError::internal(format!("{first} Nothing was changed.")),
                // lease-api.md, Messages, "Records unwritable (`renew`), and the previous
                // certificate not put back" (architect, 2026-11-19).
                Err(_) => failed(
                    Sub::Renew,
                    &format!(
                        "{first} Its previous certificate could not be put back; renew the lease \
                         again."
                    ),
                ),
            };
            drop(held);
            Err(error)
        }
    };
    // The stable alias warning still comes before the reach warning and disk notice.
    if let Ok(doc) = &renewed {
        super::reach::reach(Sub::Renew, &next.leases[index], world);
        super::disk_notice::notice(record.disks_end, doc);
    }
    renewed
}
