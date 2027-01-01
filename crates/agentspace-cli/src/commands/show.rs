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
//! - **`--wait` ends before its bound in two cases alone** (D195 R4, D197 W3; #0532): at once when the
//!   driver says that the last try at setting up the lease's host ended because a command, or from v1.16
//!   the host's stack (D215 R2) or a change of a disk the lease asked for (D217 K6), was refused, or from
//!   v1.20 because that stack is stuck or the region for new hosts has no network (D252 A4, A7),
//!   or from v1.25 because the boot disk is full (D265 H24)
//!   (driver.md, check_setup), and when two polls in a row find the same one of a project that is not
//!   listed, a project that is not approved for the platform, and records that cannot be read
//!   (driver.md, check_pending). It then prints the lease as it stands, `pending`, exit 0.
//! - **A `get`, and a `create` with `--wait`, whose lease is still `pending` as the command ends MUST
//!   write one warning line at most, for how things stand then** ([`Heard`]). A lease printed in any
//!   other state gets none, and a command that fails writes its error document alone.
//! - **A lease MUST be told of the disks it asked for alone** ([`of_its_disks`]; D217 K6): a disk that
//!   failed for another lease is no failure of its host's setup for it.
//! - **`--wait` MUST check the sign-in after host authorization but before its first poll, and
//!   again as `sign_in.rs` says** (lease-api.md, The sign-in check, #0502).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::time::Duration;

use agentspace_driver_api::{DiskFault, DiskWhy, LeaseRef, PendingCheck, SetupCause, SetupCheck};
use agentspace_state::{
    OutputKind, Record, is_live, lease_document, list_document, parse_time, read,
};
use serde_json::Value;

use super::sign_in;
use super::support::{
    Paths, Purpose, check_scope, check_value, check_values, checked, context, find_lease, flag,
    flags, lease_id, paths, state_dir, store_error, stored_driver,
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

/// `get <id> [--wait]` checks ownership on every read. A wait also checks ownership before
/// checking sign-in, then polls while the lease is `pending`.
pub fn get(cmd: &ParsedCommand, world: &World<'_>) -> Result<Value, LeaseError> {
    let id = lease_id(cmd)?;
    let begun = (world.now)();
    let paths = paths(world)?;
    let dir = state_dir(&paths, Sub::Get)?;
    if flag(cmd, WAIT).is_none() {
        return show(world, &paths, dir, &id, begun, None, cmd);
    }
    check_scope(cmd, dir, &id)?;
    const UNCHANGED: &str = "The lease is unchanged.";
    sign_in::check(world, &paths, Sub::Get, UNCHANGED)?;
    let checked = (world.now)();
    let wait = Wait {
        begun,
        bound: wait_bound(world),
        checked,
        expired: &|| Err(sign_in::failure(Sub::Get, UNCHANGED)),
    };
    show(world, &paths, dir, &id, checked, Some(&wait), cmd)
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
/// error (lease-api.md, `get`; D153 F2). **What it hears of the host of a lease stored `pending` MAY end
/// it before that** ([`Heard::poll`]), and is told in one warning line as the command ends with the
/// lease still `pending`, by a `get` with no wait too ([`Heard::line`]). The clock is whole seconds, so a read at exactly the bound's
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
    cmd: &ParsedCommand,
) -> Result<Value, LeaseError> {
    let sub = cmd.sub;
    let mut checked = wait.map_or(now, |w| w.checked);
    let mut heard = Heard::default();
    // A wait's first poll alone asks about the last try after its check ([`read_once`]).
    let mut check_first = wait.is_some();
    loop {
        let (doc, answers) = read_once(world, paths, dir, id, now, check_first, cmd)?;
        check_first = false;
        let Some(answers) = answers else {
            return Ok(doc);
        };
        let ends = heard.poll(answers);
        // The wait goes on, or the command ends here with the lease still `pending`.
        let Some(wait) = wait.filter(|w| !ends && now.saturating_sub(w.begun) <= w.bound) else {
            // With a GPU the same machine serves both requests, so leaving the switch out
            // could not help AWS find room (D257 F3).
            let can_drop_scratch = doc.get("fast_scratch").is_some() && doc.get("gpu").is_none();
            if let Some(line) = heard.line(sub, can_drop_scratch) {
                crate::run::warn(line);
            }
            return Ok(doc);
        };
        (world.sleep)(POLL);
        now = (world.now)();
        if now.saturating_sub(checked) >= sign_in::AGAIN {
            check_scope(cmd, dir, id)?;
            if sign_in::expired(world, paths) {
                return (wait.expired)();
            }
            // The time is counted from the check's end, and the read that follows is made as of it.
            now = (world.now)();
            checked = now;
        }
    }
}

/// What a lease's driver answered at one read that found it stored `pending`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Answers {
    /// What the last failed try at its host's setup says (driver.md, check_setup).
    setup: SetupCheck,
    /// What the check did or found (driver.md, check_pending).
    pending: PendingCheck,
}

/// What a command has heard of a `pending` lease's host, from its first read to its last.
struct Heard {
    /// The last answer that a try failed, `Failed` or `Retrying`, until one that none did.
    note: Option<SetupCheck>,
    /// Whether the last start of a try failed, as far as this command knows.
    not_started: bool,
    /// The last read's check.
    pending: PendingCheck,
}

impl Default for Heard {
    fn default() -> Heard {
        Heard {
            note: None,
            not_started: false,
            pending: PendingCheck::Nothing,
        }
    }
}

impl Heard {
    /// Takes one read's answers, and says whether they end a `--wait` before its bound (D195 R4, D197
    /// W3). **Two cases alone do:** the last try, its stack (D215 R2) or a change of the lease's own disk
    /// that AWS will not make yet ([`awaits_aws`]), was refused, its stack is stuck or its region has no
    /// network (D252 A4, A7), or its boot disk is full (D265 H24); and this read and
    /// the one before it found the same one of the three things only a person can put right
    /// ([`only_a_person_cures`]). One such read alone MUST NOT end a wait, and any other answer between
    /// two starts the count again. **A note that names one of the three MUST NOT end one either.**
    fn poll(&mut self, answers: Answers) -> bool {
        let Answers { setup, pending } = answers;
        match setup {
            SetupCheck::Failed(_) | SetupCheck::Retrying(_) => self.note = Some(setup.clone()),
            SetupCheck::NotFailed => self.note = None,
            SetupCheck::Unsure => {}
        }
        match pending {
            PendingCheck::NotStarted => self.not_started = true,
            PendingCheck::Started => self.not_started = false,
            // A try has begun and failed since the start that did not.
            _ if matches!(setup, SetupCheck::Failed(_)) => self.not_started = false,
            _ => {}
        }
        let twice = only_a_person_cures(pending) && pending == self.pending;
        self.pending = pending;
        twice
            || awaits_aws(&setup).is_some()
            || matches!(
                setup,
                SetupCheck::Failed(
                    SetupCause::Refused
                        | SetupCause::StackRefused
                        | SetupCause::StackStuck
                        | SetupCause::NoNetwork { .. }
                        | SetupCause::DiskFull { .. }
                )
            )
    }

    /// The one warning line for a lease that is still `pending` as the command ends, worded as
    /// lease-api.md's Output gives it, or `None` when there is nothing to say. When more than one thing
    /// applies, the first of these is told: what ends a wait at once ([`Heard::poll`]), what the last read's
    /// check found, a start that failed, and what the last failed try says. **A line that says a later try
    /// comes MUST say who starts it** (D252 A5).
    fn line(&self, sub: Sub, can_drop_scratch: bool) -> Option<String> {
        const AGAIN: &str =
            "The lease stays pending, and agentspace tries again by itself once that is put right.";
        const NOT_YET: &str = "so it does not have what the lease asks yet. The lease stays pending, and agentspace tries again by itself.";
        const BY_ITSELF: &str = "The lease stays pending, and agentspace tries again by itself.";
        const LATER: &str = "agentspace's keeper can say why. The lease stays pending. agentspace tries again by itself every 5 minutes, and agentspace lease get <id> --wait tries too.";
        let found = match self.pending {
            PendingCheck::NotListed => Some("its project is not on agentspace's project list"),
            PendingCheck::NotApproved => {
                Some("its project is not approved for the lease's platform")
            }
            PendingCheck::Unreadable => {
                Some("agentspace's host records or project list could not be read")
            }
            PendingCheck::Nothing | PendingCheck::Started | PendingCheck::NotStarted => None,
        };
        let rest = if self.note == Some(SetupCheck::Failed(SetupCause::Refused)) {
            format!(
                "AWS refused a command that sets it up. agentspace's keeper can say why. {AGAIN}"
            )
        } else if self.note == Some(SetupCheck::Failed(SetupCause::StackRefused)) {
            format!(
                "AWS refused its stack, or the role agentspace makes stacks with could not be taken. agentspace's keeper can put that right: agentspace-operator aws-roles -Check first, then aws login --remote. {AGAIN}"
            )
        } else if self.note == Some(SetupCheck::Failed(SetupCause::StackStuck)) {
            format!(
                "its stack is stuck in AWS, and agentspace could not free it. agentspace's keeper can say why. {BY_ITSELF}"
            )
        } else if let Some(SetupCheck::Failed(SetupCause::NoNetwork { region })) = &self.note {
            format!(
                "the region for new hosts has no network. agentspace's keeper can put that right: agentspace-operator network -Region {region}. {BY_ITSELF}"
            )
        } else if let Some(SetupCheck::Failed(SetupCause::DiskFull { free_mib })) = &self.note {
            format!(
                "its boot disk is full ({free_mib} MiB free for the login user). Free space on the boot disk. Use agentspace lease touch <id> to keep the lease pending. Agentspace tries again every 5 minutes, and agentspace lease get <id> --wait tries too."
            )
        } else if let Some((name, why)) = self.note.as_ref().and_then(awaits_aws) {
            if why == DiskWhy::NoMoreChanges {
                format!(
                    "AWS allows four changes of a disk in 24 hours, and disk '{name}' has had them, {NOT_YET}"
                )
            } else {
                format!(
                    "AWS is still making its last change of disk '{name}', which can take hours, {NOT_YET}"
                )
            }
        } else if let Some(found) = found {
            format!("{found}. agentspace's keeper can put that right. {AGAIN}")
        } else if self.not_started {
            format!("a try at setting it up could not be started. {LATER}")
        } else {
            match self.note.as_ref()? {
                SetupCheck::Failed(cause) if is_step(cause) => {
                    format!("the last try at setting it up {}. {LATER}", how(cause))
                }
                SetupCheck::Failed(cause @ SetupCause::NoCapacity { .. }) => format!(
                    "the last try at setting it up {}. agentspace tries again every minute by itself, for as long as the lease lives, and agentspace lease get <id> --wait tries too. Another size or GPU may have room.{}",
                    how(cause),
                    if can_drop_scratch {
                        " The same lease without --ephemeral-local-nvme may have room."
                    } else {
                        ""
                    }
                ),
                SetupCheck::Failed(cause) => format!(
                    "the last try at setting it up {}. The lease stays pending.",
                    how(cause)
                ),
                SetupCheck::Retrying(SetupCause::Refused) => "AWS refused a command in an earlier try at setting it up, and a new try has begun since. The lease stays pending.".to_owned(),
                SetupCheck::Retrying(SetupCause::StackRefused) => "AWS refused its stack in an earlier try at setting it up, or the role agentspace makes stacks with could not be taken, and a new try has begun since. The lease stays pending.".to_owned(),
                SetupCheck::Retrying(SetupCause::Disks(faults)) => format!(
                    "an earlier try at setting it up could not give it disk '{}', and a new try has begun since. The lease stays pending.",
                    first_disk(faults)
                ),
                SetupCheck::Retrying(cause) => format!(
                    "an earlier try at setting it up {}, and a new try has begun since. The lease stays pending.",
                    how(cause)
                ),
                SetupCheck::NotFailed | SetupCheck::Unsure => return None,
            }
        };
        Some(format!(
            "{}: warning: The lease's host is not ready: {rest}",
            sub.line()
        ))
    }
}

/// Whether the check found one of the three things that no later try cures by itself (D197 W3).
fn only_a_person_cures(pending: PendingCheck) -> bool {
    match pending {
        PendingCheck::NotListed | PendingCheck::NotApproved | PendingCheck::Unreadable => true,
        PendingCheck::Nothing | PendingCheck::Started | PendingCheck::NotStarted => false,
    }
}

/// Whether a cause is one of a try's own steps, and not a refusal, a stack that is stuck, a region with no
/// network, something the try read before its first step, or AWS having no host free. The others MUST NOT be
/// told as a step.
fn is_step(cause: &SetupCause) -> bool {
    match cause {
        SetupCause::Refused
        | SetupCause::StackRefused
        | SetupCause::StackStuck
        | SetupCause::NoNetwork { .. }
        | SetupCause::DiskFull { .. }
        | SetupCause::NotListed
        | SetupCause::NotApproved
        | SetupCause::Unreadable
        | SetupCause::NoCapacity { .. } => false,
        SetupCause::Log
        | SetupCause::Record
        | SetupCause::BootDisk
        | SetupCause::Deploy
        | SetupCause::Start
        | SetupCause::StartFailed { .. }
        | SetupCause::Sync
        | SetupCause::Bootstrap
        | SetupCause::Gpu
        | SetupCause::Place
        | SetupCause::Disks(_) => true,
    }
}

/// The disk that AWS will not change yet, and which of its two refusals it is, when that is what the last try
/// failed for ([`of_its_disks`]). An earlier try's is none, since a later one can have cured it.
fn awaits_aws(setup: &SetupCheck) -> Option<(&str, DiskWhy)> {
    match setup {
        SetupCheck::Failed(SetupCause::Disks(faults)) => faults
            .first()
            .filter(|fault| fault.why != DiskWhy::Failed)
            .map(|fault| (fault.name.as_str(), fault.why)),
        _ => None,
    }
}

/// The name of the one disk a lease is told of ([`of_its_disks`]).
fn first_disk(faults: &[DiskFault]) -> &str {
    faults.first().map_or("", |fault| fault.name.as_str())
}

/// What the last failed try says to the lease `record` (D217 K6): of a try that failed for disks alone, the
/// one of its own that says the most, which is one AWS will not change again today, then one it is still
/// changing, then any other. **When it asked for none of them, or was made after the try said so, the try
/// has not failed for it**: a lease made later can ask for less, and its own try is still to come.
fn of_its_disks(setup: SetupCheck, record: &Record) -> SetupCheck {
    let told = |faults: Vec<DiskFault>| {
        let made = parse_time(&record.created_at);
        let its = |fault: &&DiskFault| {
            (record.disks.iter().any(|d| d.name == fault.name)
                || record.fast_scratch && fault.name == agentspace_values::FAST_SCRATCH)
                && made.is_none_or(|made| made <= fault.at)
        };
        let of = |why| faults.iter().filter(its).find(|fault| fault.why == why);
        of(DiskWhy::NoMoreChanges)
            .or_else(|| of(DiskWhy::Changing))
            .or_else(|| of(DiskWhy::Failed))
            .map(|fault| SetupCause::Disks(vec![fault.clone()]))
    };
    match setup {
        SetupCheck::Failed(SetupCause::Disks(faults)) => {
            told(faults).map_or(SetupCheck::NotFailed, SetupCheck::Failed)
        }
        SetupCheck::Retrying(SetupCause::Disks(faults)) => {
            told(faults).map_or(SetupCheck::NotFailed, SetupCheck::Retrying)
        }
        other => other,
    }
}

/// What became of a try that failed for `cause`, as the end of a sentence about it (lease-api.md,
/// Output). [`Heard::line`] words a refusal itself, and what the last try says of a stack that is stuck and
/// of a region with no network.
fn how(cause: &SetupCause) -> String {
    let fixed = match cause {
        SetupCause::NoCapacity {
            instance_type,
            zones,
        } => {
            return format!(
                "found that AWS has no {instance_type} host free in {}",
                in_zones(zones)
            );
        }
        SetupCause::DiskFull { free_mib } => {
            return format!("found its boot disk full ({free_mib} MiB free for the login user)");
        }
        SetupCause::StartFailed { code } => {
            return format!("found that AWS could not start its machine, with the reason {code}");
        }
        SetupCause::Disks(faults) => {
            return format!("could not make or mount disk '{}'", first_disk(faults));
        }
        SetupCause::Refused | SetupCause::StackRefused => "was refused by AWS",
        SetupCause::StackStuck => "found its stack stuck in AWS",
        SetupCause::NoNetwork { .. } => "found that the region for new hosts has no network",
        SetupCause::NotListed => "found that its project is not on agentspace's project list",
        SetupCause::NotApproved => {
            "found that its project is not approved for the lease's platform"
        }
        SetupCause::Unreadable => "could not read agentspace's host records or project list",
        SetupCause::Log => "failed at its log step",
        SetupCause::Record => "failed at its record step",
        SetupCause::BootDisk => "could not bring back its boot disk (boot-disk)",
        SetupCause::Deploy => "failed at its deploy step",
        SetupCause::Start => "failed at its start step",
        SetupCause::Sync => "failed at its sync step",
        SetupCause::Bootstrap => "failed at its bootstrap step",
        SetupCause::Gpu => "failed at its gpu step",
        SetupCause::Place => "failed at its place step",
    };
    fixed.to_owned()
}

/// `zones` as a sentence names them: `a`, `a and b`, or `a, b and c`, and `the host's zone` when none
/// is known, as the operator's own message does.
fn in_zones(zones: &[String]) -> String {
    match zones {
        [] => "the host's zone".to_owned(),
        [zone] => zone.clone(),
        [zones @ .., last] => format!("{} and {last}", zones.join(", ")),
    }
}

/// One read of lease `id`, as `get` makes it: its document as of `now`, and, for a lease stored
/// `pending` alone, its driver's two answers. The driver is asked to check the lease once the document
/// is made, which MAY start a new try at its host's setup, and asked why the last failed try failed.
/// **With `check_first`, which a wait's first poll alone gives, that is asked after the check, and
/// otherwise before it** (D195 R4; driver.md, check_setup):
/// - The first poll of a wait would otherwise end it on a refusal of the try before the one it has just
///   started.
/// - A later poll would otherwise miss a try that was refused 5 minutes or more after it began: the
///   check then starts a new one, and the refusal is an earlier try's. One that counts before a later
///   poll's check came after the first poll, unless the driver could not tell at the first.
/// - An agent that asks with `get` now and then would otherwise start a try each time and never be
///   told of a refusal.
fn read_once(
    world: &World<'_>,
    paths: &Paths,
    dir: &Path,
    id: &str,
    now: i64,
    check_first: bool,
    cmd: &ParsedCommand,
) -> Result<(Value, Option<Answers>), LeaseError> {
    let sub = cmd.sub;
    let file = read(dir).map_err(store_error)?;
    let index = find_lease(&file.leases, id, cmd.asked_by.as_ref())?;
    let record = &file.leases[index];
    // The document is made from the record as read, before the check, whatever the check does.
    let doc = checked(lease_document(record, now), OutputKind::Lease, sub)?;
    if record.state != "pending" {
        return Ok((doc, None));
    }
    let answers = if check_first {
        let pending = check_pending(world, paths, record);
        let setup = check_setup(world, paths, record);
        Answers { setup, pending }
    } else {
        let setup = check_setup(world, paths, record);
        let pending = check_pending(world, paths, record);
        Answers { setup, pending }
    };
    Ok((doc, Some(answers)))
}

/// What the stored driver says of the last failed try at setting up a pending lease's host (driver.md,
/// check_setup). As for [`check_pending`], a record with no driver, or with one this program does not
/// have, and a panic in the driver, are an answer that is not sure. Its answer is for the host, and this one
/// for the lease ([`of_its_disks`]).
fn check_setup(world: &World<'_>, paths: &Paths, record: &Record) -> SetupCheck {
    if record.driver.is_none() {
        return SetupCheck::Unsure;
    }
    let Ok(driver) = stored_driver(world, record, Sub::Get) else {
        return SetupCheck::Unsure;
    };
    let setup = catch_unwind(AssertUnwindSafe(|| {
        driver.check_setup(
            paths.home(),
            &record.project,
            &record.platform,
            record.host.as_deref(),
        )
    }))
    .unwrap_or(SetupCheck::Unsure);
    of_its_disks(setup, record)
}

/// Asks the stored driver to check a pending lease (driver.md, check_pending). The check changes
/// nothing `get` prints on stdout, and `get` MUST NOT fail or write a file because of it. A pending
/// record with no driver, or with one this program does not have, starts nothing. That, a context that
/// cannot be made and a panic in the driver are each [`PendingCheck::Nothing`]: nothing to say.
///
/// Architect's to confirm: the CLI does not bound the call itself, since a `Driver` is not `Send`
/// and cannot be moved to a thread; the 20 seconds of driver.md's check_pending is the driver's own
/// to keep, and a panic in it is caught and dropped.
fn check_pending(world: &World<'_>, paths: &Paths, record: &Record) -> PendingCheck {
    if record.driver.is_none() {
        return PendingCheck::Nothing;
    }
    let Ok(driver) = stored_driver(world, record, Sub::Get) else {
        return PendingCheck::Nothing;
    };
    let Ok(ctx) = context(world, paths, Sub::Get, Purpose::Place) else {
        return PendingCheck::Nothing;
    };
    let lease = LeaseRef {
        id: &record.id,
        project: &record.project,
        platform: &record.platform,
        host: record.host.as_deref(),
    };
    catch_unwind(AssertUnwindSafe(|| driver.check_pending(&ctx, &lease)))
        .unwrap_or(PendingCheck::Nothing)
}

/// `list` shows live leases unless the caller asks for all or names states.
/// The default and explicit filters use the same instant as the printed states.
pub fn list(cmd: &ParsedCommand, world: &World<'_>) -> Result<Value, LeaseError> {
    let project = flag(cmd, "project")
        .map(|v| check_value(v, "project", agentspace_values::project))
        .transpose()?;
    let states = check_values(&flags(cmd, "state"), "state", agentspace_values::states)?;
    let now = (world.now)();
    let paths = paths(world)?;
    let dir = state_dir(&paths, Sub::List)?;
    let mut file = read(dir).map_err(store_error)?;
    if states.is_empty() && flag(cmd, "all").is_none() {
        file.leases.retain(|lease| is_live(lease, now));
    }
    checked(
        list_document(&file, project.as_deref(), &states, now),
        OutputKind::LeaseList,
        Sub::List,
    )
}
