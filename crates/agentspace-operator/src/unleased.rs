//! `down -Unleased` (docs/operator.md, down; docs/decisions.md, D153 F3, D158 U4 and U5, and D175
//! K14): the stop a release asks once it leaves no live lease, which stops the host only when no
//! lease wants it and no provisioning run is making it. And the same stop at the end of a
//! provisioning run ([`after_run`]; D252 A9), which a release that came during the run could not make.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **It takes its locks as `retire` does, in the order of the locks** (docs/state.md, "The order
//!   of the locks"): the host's `provision.lock` first, tried for up to a second, then the lease
//!   state lock, waited for up to its 30 seconds.
//! - **A held `provision.lock` stops nothing**: a provisioning run or deploy is making the host, so
//!   a lease made after the release is placed by it, never stopped under it. A run then looks for
//!   itself, once it has let the lock go ([`after_run`]). A deploy, or another command that holds the
//!   lock, does not, and a host that it leaves with no lease is the guard's.
//! - **A live lease (`pending` or `ready`) on this host, read under the lease
//!   state lock, stops nothing**: a lease made between the release and the stop wins.
//! - **When a live lease was read, the `provision.lock` MUST be let go before the lease state lock.** A
//!   release that ends that lease is recorded under the lease state lock, so after the read, and only
//!   then asks its own `down -Unleased`. In this order that one finds the `provision.lock` free. In the
//!   other it could find it still held by the look that had just seen the lease live, and then neither
//!   would stop the host.
//! - **After a run whose boot disk or deploy step failed, the stack is asked first, and a host whose stack AWS is still
//!   changing MUST NOT be stopped** (D252 A6, A7): AWS would go on waiting for a machine that this stopped. Such a
//!   host is left to the guard, and the next lease's run goes on with it. A stack that cannot be read stops nothing.
//! - **The lease state lock MUST be released before any call to AWS**, and the `provision.lock` is
//!   held until AWS has answered. A lease made after the read, while the lock is held, is
//!   answered `pending` and never `ready` on the host being stopped (the driver's place, F1 and the
//!   lock check of D77), and a later `get` or `create` that finds the lock free starts the run that
//!   starts the host (D156 T4).
//! - **A stop of `down -Unleased` that is not made exits 0, with one line on stderr saying why, printed
//!   whatever `-Quiet` says.** A lease state file that cannot be read, or a lock that cannot be taken, stops
//!   nothing and fails the command.
//! - **It writes no alias and signs no certificate**: the stop alone, as `down -All` makes it.
//! - **Every run past the command line's checks MUST add one line to `release.log` as it ends**
//!   (D175 K14; [`log_end`]), a failure before the host's record is found included: a release that
//!   asked the stop started it detached, so nobody reads its stderr or its exit code. **The line
//!   MUST NOT change the command**: one that cannot be written is ignored, and a missing state
//!   folder is not made for it. A provisioning run's end adds the same line, but for a host with no
//!   record and beside a live lease, which is how every run that a lease asked for ends.

use std::cell::OnceCell;
use std::time::Duration;

use agentspace_hosts::{HostKey, HostsError, RunLock, SetupCause, host_for_keyed};
use agentspace_operator_api::{Aws, AwsError, Call, Failure};
use agentspace_sync::disk_gate::change_under_way;
use agentspace_sync::disks_end;
use serde_json::Value;

use crate::Request;
use crate::cache::read_registry;
use crate::commands::{Parts, named_key, resolve, stop_saying_first};
use crate::retire::{fail, fragment, take_lease_lock};
use crate::status;

/// How a run that did not fail ended.
enum End {
    /// EC2 took the stop request. The host may still be running: the command does not wait.
    Accepted,
    /// No stop was asked of EC2, and why: the words of the stderr line after `stopped nothing: `,
    /// without its final period.
    NotMade(String),
    /// The same, because a live lease holds the host.
    Live(String),
}

/// Who asks for the stop. It decides what a person reads of it, and nothing else.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Asker {
    /// `down -Unleased`, whose whole work it is: a stop not made says why.
    Down,
    /// A provisioning run that has ended. A person asked it for a host and not for a stop, so a stop
    /// that is made says why, and one that is not made says nothing. `asks_the_stack` is whether AWS can still
    /// be changing it.
    RunsEnd { asks_the_stack: bool },
}

/// Whether a run that failed for `cause` can have left AWS changing the host's stack: every cause that its
/// deploy step has. A failed boot check can precede settlement of an earlier deploy.
fn is_of_the_stack(cause: &SetupCause) -> bool {
    matches!(
        cause,
        SetupCause::BootDisk
            | SetupCause::Deploy
            | SetupCause::StackRefused
            | SetupCause::StackStuck
            | SetupCause::StartFailed { .. }
            | SetupCause::NoCapacity { .. }
    )
}

/// The line of a stop that was not made: `agentspace: down -Unleased stopped nothing: <why>.`
fn nothing(why: &str) -> String {
    format!("agentspace: down -Unleased stopped nothing: {why}.")
}

/// `down -Unleased` of the host `request` names, and the line of how it ended.
pub(crate) fn run_unleased(request: &Request, parts: &Parts) -> Result<(), Failure> {
    let key = named_key(request)?;
    let ended = down_unleased(parts, &key, Asker::Down);
    log_end(parts, &key, &ended);
    ended.map(|_| ())
}

/// What `provision` does once its run of the host `key` has ended as `run`, good or bad, and has let its
/// `provision.lock` go (D252 A9): the stop of `down -Unleased`, with its line in `release.log`, but
/// for the one of a live lease.
///
/// **It MUST be called after the run has returned.** The run holds the lock for its whole life, so a
/// call from inside it would find the lock held and stop nothing.
///
/// **It gives nothing back, so it cannot change how the run ended.** A stop that failed is said when the
/// run succeeded, whatever `-Quiet` says, since the host then runs on and nothing else would tell. After
/// a run that failed only the log has it: the run's own message is what a person needs there. **A host
/// with no record is left alone, with no line**: the run was refused, and made nothing.
pub(crate) fn after_run(parts: &Parts, key: &HostKey, run: &Result<(), Failure>) {
    // A registry that cannot be read goes on, and fails below, so that the log says it.
    if read_registry(&parts.ctx.home).is_ok_and(|hosts| host_for_keyed(&hosts, key).is_none()) {
        return;
    }
    let asks_the_stack = run.is_err()
        && agentspace_hosts::read_run_note(&parts.ctx.home, key)
            .is_some_and(|note| is_of_the_stack(&note.cause));
    let ended = down_unleased(parts, key, Asker::RunsEnd { asks_the_stack });
    // Every run that a lease asked for ends so, and a line for each would hide the others.
    if matches!(ended, Ok(End::Live(_))) {
        return;
    }
    log_end(parts, key, &ended);
    if let (Ok(()), Err(failure)) = (run, &ended) {
        let why = &failure.message;
        parts.report.report(&format!(
            "agentspace: The host was not stopped after its run: {}",
            why.strip_prefix("agentspace: ").unwrap_or(why)
        ));
    }
}

/// Adds the run's one line to `release.log`, `<UTC time> host=<host name> <text>`, in the state
/// folder the command reads `leases.json` from (docs/state.md, "The release log"; D175 K14).
fn log_end(parts: &Parts, key: &HostKey, ended: &Result<End, Failure>) {
    let text = match ended {
        Ok(End::Accepted) => "stop accepted".to_string(),
        Ok(End::NotMade(why) | End::Live(why)) => format!("stop not made reason={why}"),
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

/// The AWS CLI, with the first answer to `cloudformation describe-stacks` kept for every later one: whether AWS is
/// changing the host's stack, and the instance that the stack names for a record that holds none, are of one read.
struct StackReadOnce<'a> {
    aws: &'a dyn Aws,
    answer: OnceCell<Result<Value, AwsError>>,
}

impl StackReadOnce<'_> {
    fn new(aws: &dyn Aws) -> StackReadOnce<'_> {
        StackReadOnce {
            aws,
            answer: OnceCell::new(),
        }
    }
}

impl Aws for StackReadOnce<'_> {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        if (call.service, call.operation) == ("cloudformation", "describe-stacks") {
            return self.answer.get_or_init(|| self.aws.call(call)).clone();
        }
        self.aws.call(call)
    }
}

/// How often a held `provision.lock` is tried again, and the time between two tries: a second in all.
const LOCK_TRIES: u32 = 20;
const LOCK_GAP: Duration = Duration::from_millis(50);

/// The host's `provision.lock`, tried for up to a second. A program that only asks whether a run is
/// running takes it for an instant ([`agentspace_hosts::run_is_running_keyed`]), as every poll of a
/// lease does. One try that met such a look would leave the host running.
fn take_run_lock(parts: &Parts, key: &HostKey) -> Result<Option<RunLock>, HostsError> {
    for _ in 0..LOCK_TRIES {
        if let Some(lock) = agentspace_hosts::try_run_lock_keyed(&parts.ctx.home, key)? {
            return Ok(Some(lock));
        }
        parts.clock.sleep(LOCK_GAP);
    }
    agentspace_hosts::try_run_lock_keyed(&parts.ctx.home, key)
}

/// The stop itself (D158 U4), and how it ended.
fn down_unleased(parts: &Parts, key: &HostKey, asker: Asker) -> Result<End, Failure> {
    let say_why = |why: &str| {
        if asker == Asker::Down {
            parts.report.report(&nothing(why));
        }
    };
    let home = &parts.ctx.home;
    resolve(&read_registry(home)?, key)?;
    // Step 1: the host's `provision.lock`, held until the stop is answered.
    let run_lock = match take_run_lock(parts, key) {
        Ok(Some(lock)) => lock,
        Ok(None) => {
            let why = format!(
                "a provisioning run or deploy for '{}' is running",
                key.host_name()
            );
            say_why(&why);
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

    // A retire and replacement could have changed the host while we waited.
    let host = resolve(&read_registry(home)?, key)?;

    // Step 2: a lockless check that the lease state file exists, so that a missing one leaves no
    // `leases.lock` and no state folder behind (as `retire`'s step 4).
    let state_dir = parts.reach.lease_state_dir(parts.ctx);
    if matches!(
        agentspace_state::is_there(&state_dir.join("leases.json")),
        Ok(false)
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
    if live > 0 {
        // In this order, so that the stop that this lease's release asks finds the `provision.lock` free.
        drop(run_lock);
        drop(lease_lock);
        let why = if key.is_default() {
            format!(
                "project '{}' has a live lease on {}",
                key.project, key.platform
            )
        } else {
            format!(
                "host '{}' has a live lease on {}",
                key.host_name(),
                key.platform
            )
        };
        say_why(&why);
        return Ok(End::Live(why));
    }
    drop(lease_lock);

    // Step 4: the stop, as plain `down` makes it, and no alias or certificate after it. The
    // `provision.lock` is held until it is answered.
    let why = format!(
        "No lease is live for '{}', so it is stopped.",
        key.host_name()
    );
    let first = matches!(asker, Asker::RunsEnd { .. }).then_some(why.as_str());
    let aws = StackReadOnce::new(parts.aws);
    let stopping = &Parts {
        aws: &aws,
        ..*parts
    };
    // A machine that AWS is changing is left to it.
    if asker
        == (Asker::RunsEnd {
            asks_the_stack: true,
        })
        && let Some(status) = change_under_way(stopping.aws, &host.region, &host.stack)?
    {
        let host = key.host_name();
        return Ok(End::NotMade(format!(
            "the stack of '{host}' is changing ({status})"
        )));
    }
    stop_saying_first(stopping, &host, first)?;

    // D265 H13. Recheck the leases under their lock, since one can
    // arrive during the stop. A held disk does not undo an accepted stop.
    let clock = |region: &str| disks_end::ec2_time(region, &parts.ctx.system_root);
    let target = crate::disk::end_target(parts, &host, &state_dir, &clock);
    if let Err(f) = disks_end::after_stop(&target, parts.clock) {
        parts.report.report(&f.message);
    }
    drop(run_lock);
    Ok(End::Accepted)
}
