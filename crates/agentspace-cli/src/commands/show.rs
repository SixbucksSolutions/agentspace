//! `get` and `list` (lease-api.md, `agentspace lease get` and `agentspace lease list`). Neither
//! takes the lease state lock or writes (docs/state.md, The lease state lock). `list` asks no
//! driver, and `get` asks one only to check a pending lease (driver.md, check_pending).
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **`--wait` MUST NOT take the lease state lock**, before, during or after its polls, whether
//!   `get` or `create` gave it (D153 F2): each poll reads the lease state file as `get` does.
//! - **`--wait`'s bound MUST be read through the world's `var` only when `--wait` is given**, and
//!   the clock MUST be read after each sleep to keep it (D156 T6).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::time::Duration;

use agentspace_driver_api::LeaseRef;
use agentspace_state::{OutputKind, Record, lease_document, list_document, read};
use serde_json::Value;

use super::support::{
    Paths, Purpose, check_value, check_values, checked, context, flag, flags, lease_id, not_found,
    paths, state_dir, store_error, stored_driver,
};
use crate::parse::WAIT;
use crate::{LeaseError, ParsedCommand, Sub, World};

/// `--wait`'s poll interval. It is the CLI's own, not a contract value (D156 T6).
pub const POLL: Duration = Duration::from_secs(5);

/// `--wait`'s bound, and its default, in whole seconds: 30 minutes (D153 F2, D156 T6).
pub const WAIT_SECONDS: i64 = 1800;

/// The variable a check sets to shorten `--wait`'s bound (lease-api.md, Environment; D156 T6).
const WAIT_VAR: &str = "AGENTSPACE_WAIT_SECONDS";

/// `--wait`'s bound, in whole seconds: `AGENTSPACE_WAIT_SECONDS` when it is whole seconds from 1
/// to 1800, ASCII digits alone, and 1800 when it is unset or empty (D156 T6). A value that is set
/// but outside 1 to 1800, or not whole seconds in ASCII digits alone, is read as unset, 1800, and
/// is no error (D156 T6; lease-api.md, Environment).
pub fn wait_bound(world: &World<'_>) -> i64 {
    let Some(value) = (world.var)(WAIT_VAR) else {
        return WAIT_SECONDS;
    };
    let Some(text) = value.to_str() else {
        return WAIT_SECONDS;
    };
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return WAIT_SECONDS;
    }
    match text.parse::<u64>() {
        Ok(n) if (1..=WAIT_SECONDS as u64).contains(&n) => n as i64,
        _ => WAIT_SECONDS,
    }
}

/// `get <id> [--wait]`: the ID, then the records (or no home), then `not_found`; with `--wait`,
/// polled while the lease is `pending`.
pub fn get(cmd: &ParsedCommand, world: &World<'_>) -> Result<Value, LeaseError> {
    let id = lease_id(cmd)?;
    let now = (world.now)();
    let paths = paths(world)?;
    let dir = state_dir(&paths, Sub::Get)?;
    let bound = flag(cmd, WAIT).map(|_| wait_bound(world));
    show(world, &paths, dir, &id, (now, now), bound, Sub::Get)
}

/// Shows lease `id` as `get` does, `at` being the command's start and the time of the first read.
/// With a `bound` (`--wait`), while the lease is stored `pending` and no more than `bound` whole
/// seconds have passed since the command's start, it sleeps the poll interval, reads the clock, and
/// reads the lease again; it then prints the lease as it stands, a lease still `pending` at the
/// bound included, which is not an error (lease-api.md, `get`; D153 F2). The clock is whole
/// seconds, so a read at exactly `bound` seconds polls again: the wait MUST NOT end before its
/// bound, and MAY end up to a second and a poll after it (D156 T12). It never takes the lease state
/// lock. `create --wait` polls its new lease through it.
pub fn show(
    world: &World<'_>,
    paths: &Paths,
    dir: &Path,
    id: &str,
    at: (i64, i64),
    bound: Option<i64>,
    sub: Sub,
) -> Result<Value, LeaseError> {
    let (begun, mut now) = at;
    loop {
        let (doc, pending) = read_once(world, paths, dir, id, now, sub)?;
        let Some(bound) = bound else {
            return Ok(doc);
        };
        if !pending || now.saturating_sub(begun) > bound {
            return Ok(doc);
        }
        (world.sleep)(POLL);
        now = (world.now)();
    }
}

/// One read of lease `id`, as `get` makes it: its document as of `now`, and whether it is stored
/// `pending`, in which case its driver is asked to check it once the document is made.
fn read_once(
    world: &World<'_>,
    paths: &Paths,
    dir: &Path,
    id: &str,
    now: i64,
    sub: Sub,
) -> Result<(Value, bool), LeaseError> {
    let file = read(dir).map_err(store_error)?;
    let record = file
        .leases
        .iter()
        .find(|r| r.id == id)
        .ok_or_else(|| not_found(id))?;
    // The document is made from the record as read, before the check, whatever the check does.
    let doc = checked(lease_document(record, now), OutputKind::Lease, sub)?;
    let pending = record.state == "pending";
    if pending {
        check_pending(world, paths, record);
    }
    Ok((doc, pending))
}

/// Asks the stored driver to check a pending lease (driver.md, check_pending). The check changes
/// nothing `get` prints, so a failure of it, of its context, or of finding its driver is dropped:
/// `get` MUST NOT fail, print or write because of it. A pending record with no driver, or with one
/// this program does not have, starts nothing.
///
/// Architect's to confirm: the CLI does not bound the call itself, since a `Driver` is not `Send`
/// and cannot be moved to a thread; the 20 seconds of driver.md's check_pending is the driver's own
/// to keep, and a panic in it is caught and dropped.
fn check_pending(world: &World<'_>, paths: &Paths, record: &Record) {
    if record.driver.is_none() {
        return;
    }
    let Ok(driver) = stored_driver(world, record, Sub::Get) else {
        return;
    };
    let Ok(ctx) = context(world, paths, Sub::Get, Purpose::Place) else {
        return;
    };
    let lease = LeaseRef {
        id: &record.id,
        project: &record.project,
        platform: &record.platform,
    };
    let _ = catch_unwind(AssertUnwindSafe(|| driver.check_pending(&ctx, &lease)));
}

/// `list [--project <name>] [--state <state>]...`: the project, then the states, then the
/// records, every state decided at one instant.
pub fn list(cmd: &ParsedCommand, world: &World<'_>) -> Result<Value, LeaseError> {
    let project = flag(cmd, "project")
        .map(|v| check_value(v, "project", agentspace_values::project))
        .transpose()?;
    let states = check_values(&flags(cmd, "state"), "state", agentspace_values::states)?;
    let now = (world.now)();
    let paths = paths(world)?;
    let dir = state_dir(&paths, Sub::List)?;
    let file = read(dir).map_err(store_error)?;
    checked(
        list_document(&file, project.as_deref(), &states, now),
        OutputKind::LeaseList,
        Sub::List,
    )
}
