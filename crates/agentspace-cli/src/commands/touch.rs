//! `touch` (lease-api.md, `agentspace lease touch`; docs/state.md, What a recorded touch adds;
//! D153 F11, D156 T10; E1.05-T01-S03, #0432).
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **It records proof of life for a live lease's host**, as the record's `touched_at`, the time
//!   it runs, read once the lease state lock is held, in the record's form, as `created_at` is.
//! - **It MUST change nothing else on this machine**: it asks a driver nothing but whether the sign-in
//!   works (`sign_in.rs`; #0502), issues no certificate, and leaves every other member of the record,
//!   and every other record, as it read them.
//! - **A `ready` lease's host is then reached over ssh, once, with the lock freed**
//!   (`reach.rs`; E1.08-T01-S02, #0469; D206 W4a), so that the host has the proof too. A host that cannot be
//!   reached is a warning, and the lease is still touched.
//! - **A live lease is a stored `ready` one not past its `expires_at`, or a stored `pending` one.**
//!   Any other state, `expired` included, is `invalid_state`, and changes nothing.
//! - **Its document is the lease document, which never holds `touched_at`** (contract v3; D153 F7).

use agentspace_state::{
    NotValid, StoreError, format_time, lease_document, lock, read, serialize, write,
};
use serde_json::Value;

use super::sign_in;
use super::support::{
    check_scope, find_lease, lease_document_is_valid, lease_id, not_valid_document, paths,
    state_dir, store_error,
};
use crate::{ErrorCode, LeaseError, ParsedCommand, Sub, World};

/// `invalid_state` for a lease that is not live (lease-api.md, Messages).
fn invalid_state(id: &str, state: &str) -> LeaseError {
    let advice = match state {
        "expired" => "Create a new lease.".to_owned(),
        other => format!("The {other} state is final."),
    };
    LeaseError {
        code: ErrorCode::InvalidState,
        message: format!(
            "Lease '{id}' is {state}, and only a ready or pending lease can be touched. {advice}"
        ),
        field: None,
        lease_id: Some(id.to_owned()),
        state: Some(state.to_owned()),
    }
}

/// `touch <id>`: the ID, then the sign-in (or no home), the records under the lock, `not_found`,
/// `invalid_state`, the record's `touched_at`, its checks, the write, and, once the lock is freed,
/// the one connection to the lease's host.
pub fn touch(cmd: &ParsedCommand, world: &World<'_>) -> Result<Value, LeaseError> {
    let id = lease_id(cmd)?;
    let paths = paths(world)?;
    let dir = state_dir(&paths, Sub::Touch)?;
    check_scope(cmd, dir, &id)?;
    sign_in::check(world, &paths, Sub::Touch, "The lease was not touched.")?;
    let held = lock(dir).map_err(store_error)?;
    // The clock is read once the lock is held, so a touch that waited on it decides expiry, and
    // records its time, as of when it reads the lease.
    let now = (world.now)();
    let file = read(dir).map_err(store_error)?;
    let index = find_lease(&file.leases, &id, cmd.asked_by.as_ref())?;
    let record = &file.leases[index];
    // The state as of now: a stored `ready` past its expiry is `expired`, and is not live.
    let current = lease_document(record, now);
    let state = current
        .get("state")
        .and_then(Value::as_str)
        .unwrap_or(&record.state);
    if state != "ready" && state != "pending" {
        return Err(invalid_state(&id, state));
    }
    let mut next = file.clone();
    next.leases[index].touched_at = Some(format_time(now));
    // The records' own check first, then the document's, then the write, as `release` does.
    if let Err(NotValid(why)) = serialize(&next) {
        return Err(store_error(StoreError::Unwritable(why)));
    }
    let doc = lease_document(&next.leases[index], now);
    if !lease_document_is_valid(&doc) {
        return Err(not_valid_document(Sub::Touch));
    }
    write(dir, &next, &held).map_err(store_error)?;
    drop(held);
    super::reach::reach(Sub::Touch, &next.leases[index], world);
    super::disk_notice::notice(record.disks_end, &doc);
    Ok(doc)
}
