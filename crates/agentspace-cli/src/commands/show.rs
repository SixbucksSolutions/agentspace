//! `get` and `list` (lease-api.md, `agentspace lease get` and `agentspace lease list`). Neither
//! takes the lease state lock or writes (docs/state.md, The lease state lock). `list` asks no
//! driver, and `get` asks one only to check a pending lease (driver.md, check_pending), and with
//! `--wait` whether the sign-in works (driver.md, check_sign_in).
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **`--wait` MUST NOT take the lease state lock**, before, during or after its polls, whether
//!   `get` or `create` gave it (D153 F2): each poll reads the lease state file as `get` does.
//! - **`--wait`'s bound MUST be read through the world's `var` only when `--wait` is given**, and
//!   the clock MUST be read after each sleep to keep it (D156 T6).
//! - **`--wait` ends before its bound in one case alone**: the driver says that the lease's host is
//!   not ready because a command that sets it up was refused (driver.md, check_setup; D195 R4). It
//!   then prints the lease as it stands, `pending`, exit 0, with [`refused_line`] on stderr.
//! - **`--wait` MUST check the sign-in before its first read, and again as `sign_in.rs` says**
//!   (lease-api.md, The sign-in check; #0502).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::time::Duration;

use agentspace_driver_api::{LeaseRef, SetupCheck};
use agentspace_state::{OutputKind, Record, lease_document, list_document, read};
use serde_json::Value;

use super::sign_in;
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

/// `get <id> [--wait]`: the ID, then the records (or no home), then `not_found`; with `--wait`, the
/// sign-in before the records, and then polled while the lease is `pending`.
pub fn get(cmd: &ParsedCommand, world: &World<'_>) -> Result<Value, LeaseError> {
    let id = lease_id(cmd)?;
    let begun = (world.now)();
    let paths = paths(world)?;
    let dir = state_dir(&paths, Sub::Get)?;
    if flag(cmd, WAIT).is_none() {
        return show(world, &paths, dir, &id, begun, None, Sub::Get);
    }
    const UNCHANGED: &str = "The lease is unchanged.";
    sign_in::check(world, &paths, Sub::Get, UNCHANGED)?;
    let checked = (world.now)();
    let wait = Wait {
        begun,
        bound: wait_bound(world),
        checked,
        expired: &|| Err(sign_in::failure(Sub::Get, UNCHANGED)),
    };
    show(world, &paths, dir, &id, checked, Some(&wait), Sub::Get)
}

/// What a `--wait` keeps to, its times read from the world's clock.
pub struct Wait<'a> {
    /// When the command began, from which its bound is counted.
    pub begun: i64,
    /// The bound, in whole seconds ([`wait_bound`]).
    pub bound: i64,
    /// When the command's own sign-in check, the one before this wait, ended.
    pub checked: i64,
    /// What the wait ends with when the sign-in has expired: the command's to say, and to do.
    pub expired: &'a dyn Fn() -> Result<Value, LeaseError>,
}

/// Shows lease `id` as `get` does, `now` being the time of the first read. With a `wait` (`--wait`),
/// while the lease is stored `pending` and no more than its bound's whole seconds have passed since
/// the command's start, it sleeps the poll interval, reads the clock, checks the sign-in when
/// [`sign_in::AGAIN`] or more have passed since the last check ended, and reads the lease again; it
/// then prints the lease as it stands, a lease still `pending` at the bound included, which is not an
/// error (lease-api.md, `get`; D153 F2). **A lease stored `pending` whose host's setup was refused
/// ends it at once**, with [`refused_line`] as a warning, and a `get` with no wait warns the same
/// (D195 R4). The clock is whole seconds, so a read at exactly the bound's
/// seconds polls again: the wait MUST NOT end before its bound, and MAY end up to a second and a poll
/// after it (D156 T12), and later by a sign-in check just before its last read. It never takes the
/// lease state lock. `create --wait` polls its new lease through it.
pub fn show(
    world: &World<'_>,
    paths: &Paths,
    dir: &Path,
    id: &str,
    mut now: i64,
    wait: Option<&Wait<'_>>,
    sub: Sub,
) -> Result<Value, LeaseError> {
    let mut checked = wait.map_or(now, |w| w.checked);
    // A wait's first poll alone asks about a refusal after its check ([`read_once`]).
    let mut check_first = wait.is_some();
    loop {
        let (doc, stands) = read_once(world, paths, dir, id, now, check_first, sub)?;
        check_first = false;
        if stands == Stands::Refused {
            crate::run::warn(refused_line(sub));
            return Ok(doc);
        }
        let Some(wait) = wait else {
            return Ok(doc);
        };
        if stands == Stands::Settled || now.saturating_sub(wait.begun) > wait.bound {
            return Ok(doc);
        }
        (world.sleep)(POLL);
        now = (world.now)();
        if now.saturating_sub(checked) >= sign_in::AGAIN {
            if sign_in::expired(world, paths) {
                return (wait.expired)();
            }
            // The time is counted from the check's end, and the read that follows is made as of it.
            now = (world.now)();
            checked = now;
        }
    }
}

/// How a lease stands at one read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stands {
    /// Not stored `pending`.
    Settled,
    /// Stored `pending`.
    Pending,
    /// Stored `pending`, and its driver says that a command that sets its host up was refused.
    Refused,
}

/// The warning for a lease that stays `pending` because its host's setup was refused, worded as
/// lease-api.md's Output gives it (D195 R4): no word of the backend's, and what it means for the
/// lease.
fn refused_line(sub: Sub) -> String {
    format!(
        "{}: warning: The lease's host is not ready: AWS refused a command that sets it up. agentspace's keeper can say why. The lease stays pending; ask again once that is put right.",
        sub.line()
    )
}

/// One read of lease `id`, as `get` makes it: its document as of `now`, and how it stands. A lease
/// stored `pending` has its driver asked to check it once the document is made, which MAY start a
/// new try at its host's setup, and asked whether the last try was refused. **With `check_first`,
/// which a wait's first poll alone gives, that is asked after the check, and otherwise before it**
/// (D195 R4; driver.md, check_setup):
/// - The first poll of a wait would otherwise end it on the try before the one it has just started.
/// - A later poll would otherwise miss a try that was refused 5 minutes or more after it began: the
///   check then starts a new one, and the refusal no longer counts. One that counts before a later
///   poll's check came after the first poll, unless the driver could not tell at the first.
/// - An agent that asks with `get` now and then would otherwise start a try each time and never be
///   told.
fn read_once(
    world: &World<'_>,
    paths: &Paths,
    dir: &Path,
    id: &str,
    now: i64,
    check_first: bool,
    sub: Sub,
) -> Result<(Value, Stands), LeaseError> {
    let file = read(dir).map_err(store_error)?;
    let record = file
        .leases
        .iter()
        .find(|r| r.id == id)
        .ok_or_else(|| not_found(id))?;
    // The document is made from the record as read, before the check, whatever the check does.
    let doc = checked(lease_document(record, now), OutputKind::Lease, sub)?;
    if record.state != "pending" {
        return Ok((doc, Stands::Settled));
    }
    let refused = if check_first {
        check_pending(world, paths, record);
        setup_refused(world, paths, record)
    } else {
        let refused = setup_refused(world, paths, record);
        check_pending(world, paths, record);
        refused
    };
    let stands = if refused {
        Stands::Refused
    } else {
        Stands::Pending
    };
    Ok((doc, stands))
}

/// Whether the stored driver says that the last try at setting up a pending lease's host was refused
/// (driver.md, check_setup). As for [`check_pending`], a record with no driver, or with one this
/// program does not have, and a panic in the driver, are an answer that is not sure.
fn setup_refused(world: &World<'_>, paths: &Paths, record: &Record) -> bool {
    if record.driver.is_none() {
        return false;
    }
    let Ok(driver) = stored_driver(world, record, Sub::Get) else {
        return false;
    };
    let answer = catch_unwind(AssertUnwindSafe(|| {
        driver.check_setup(paths.home(), &record.project, &record.platform)
    }));
    matches!(answer, Ok(SetupCheck::Refused))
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
