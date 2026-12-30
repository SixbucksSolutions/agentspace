//! A provisioning run's look at its host's machine while the stack waits, and the one start it makes when AWS
//! could not start it (docs/decisions.md, D252 A6; docs/operator.md, deploy, "A machine that AWS could not
//! start").
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **A machine that somebody or something stopped MUST NOT be started here.** AWS tells why a machine is
//!   stopped in its `StateReason`, and [`is_failed_launch`] is the whole list of the codes that say a start
//!   failed. Any other code, one that is not known here included, is a machine that was stopped. **AWS's pages are
//!   not to be trusted for the codes:** one that gives `Client.InvalidKMSKey.` and more was met bare on 2026-12-30, so a
//!   code is known by its first two parts, and a new start that ended with a code that nobody here knows is logged.
//! - **A failed launch from before the deploy MUST NOT be started again:** CloudFormation cannot change the
//!   type of a machine that runs. `LaunchTime` moves with every start, so one that is still what it was right
//!   before the deploy, the baseline, tells of an older start. With no baseline there is no look.
//! - **CloudFormation comes first:** the machine is started only once two looks in a row saw the same failed
//!   launch with the stack in the same status, one of [`WAITING`].
//! - **One start a run, whatever came of it**, over every deploy and continued rollback of the run
//!   ([`RunWatch`]). It is noted as made before it is asked for.
//! - **Every read here is best effort, and none changes what the deploy comes to.** One that fails is as if
//!   nothing had been seen.
//! - **CloudFormation's own change MUST NOT be met:** once an update's rollback has begun, it is about to put the
//!   machine's old type back, which it cannot do to one that runs. So the machine is then started only once it has
//!   the type that it had before the deploy.
//! - **The cause of a start that failed for good is left as the run's note at once**, while the stack still
//!   waits, since a stack can wait for more than an hour. The deploy's own failure then ends the run with it. **When the
//!   wait ends well after all, the note goes with the cause**, so that nobody reads it beside a machine that runs.

use std::cell::{Cell, RefCell};

use agentspace_hosts::{SetupCause, is_reason_code};
use agentspace_operator_api::{Aws, Call, Failure, Output, Say};
use serde_json::Value;

use crate::{capacity, deploy, stack_refusal};

/// The statuses of a stack that waits for its machine.
const WAITING: [&str; 2] = ["UPDATE_IN_PROGRESS", "UPDATE_ROLLBACK_IN_PROGRESS"];

/// The code of a start for which AWS had no host free.
const NO_HOST_FREE: &str = "Server.InsufficientInstanceCapacity";

/// Whether `code`, a machine's `StateReason.Code`, says that a start of it failed, by its first two parts. All but
/// the last are of <https://docs.aws.amazon.com/AWSEC2/latest/APIReference/API_StateReason.html>. That one, for a disk
/// whose key is off, was met as it is here (#0678's trial, 2026-12-30).
fn is_failed_launch(code: &str) -> bool {
    let mut parts = code.split('.');
    let first_two = (parts.next(), parts.next());
    is_reason_code(code)
        && matches!(
            first_two,
            (
                Some("Server"),
                Some("InsufficientInstanceCapacity" | "InternalError")
            ) | (
                Some("Client"),
                Some("InternalError" | "VolumeLimitExceeded" | "InvalidSnapshot" | "InvalidKMSKey")
            )
        )
}

/// Whether `code` says that a person, the machine itself or a schedule of AWS's stopped it, by the same page.
fn is_a_stop(code: &str) -> bool {
    matches!(
        code,
        "Client.UserInitiatedShutdown"
            | "Client.UserInitiatedHibernate"
            | "Client.InstanceInitiatedShutdown"
            | "Server.ScheduledStop"
    )
}

/// The cause of a run whose machine AWS could not start, `code` being AWS's own for it.
pub(crate) fn start_failed(code: &str) -> SetupCause {
    SetupCause::StartFailed {
        code: code.to_string(),
    }
}

/// A machine that is stopped, and that nobody and nothing is known to have stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stopped {
    launched: String,
    instance_type: Option<String>,
    code: String,
    /// The code, and AWS's words for it.
    reason: String,
}

/// Writes one `deploy` line of a run's log: its outcome, its field and its reason.
type DeployLine<'a> = dyn Fn(&str, Option<&str>, Option<&str>) + 'a;

/// What a provisioning run's step 4 keeps from one deploy to the next, and tells of them with. A person's
/// `deploy` has none, and so looks at no machine and goes on with no rollback.
pub(crate) struct RunWatch<'a> {
    log: &'a DeployLine<'a>,
    /// The cause of a host that AWS had no machine free for, with its line, or `None` when its type is not
    /// known.
    full: &'a dyn Fn() -> Option<SetupCause>,
    /// Leaves the run's note, or with `None` takes it away again.
    note: &'a dyn Fn(Option<SetupCause>),
    /// Why the last run failed, when it was that AWS did not start the machine.
    last: Option<SetupCause>,
    /// The `LaunchTime` of the failed launch that the run's one start was made from.
    started_from: RefCell<Option<String>>,
    /// Whether the run has gone on with a rollback.
    has_continued: Cell<bool>,
    /// What the wait under way is failing for, when it is known from here.
    cause: RefCell<Option<SetupCause>>,
    /// Whether that cause is in the run's note already.
    is_noted: Cell<bool>,
}

impl<'a> RunWatch<'a> {
    pub(crate) fn new(
        log: &'a DeployLine<'a>,
        full: &'a dyn Fn() -> Option<SetupCause>,
        note: &'a dyn Fn(Option<SetupCause>),
        last: Option<SetupCause>,
    ) -> RunWatch<'a> {
        let is_a_start = |cause: &SetupCause| {
            matches!(
                cause,
                SetupCause::StartFailed { .. } | SetupCause::NoCapacity { .. }
            )
        };
        RunWatch {
            log,
            full,
            note,
            last: last.filter(is_a_start),
            started_from: RefCell::default(),
            has_continued: Cell::default(),
            cause: RefCell::default(),
            is_noted: Cell::default(),
        }
    }

    pub(crate) fn log(&self, outcome: &str, field: Option<&str>, reason: Option<&str>) {
        (self.log)(outcome, field, reason);
    }

    /// The cause a failed deploy ends its run with, when a look or a continued rollback knows one.
    pub(crate) fn cause(&self) -> Option<SetupCause> {
        self.cause.borrow().clone()
    }

    pub(crate) fn set_cause(&self, cause: SetupCause) {
        self.cause.replace(Some(cause));
    }

    /// Forgets the cause, and takes its note away, since the wait it is of ended well after all.
    pub(crate) fn forget_cause(&self) {
        self.cause.replace(None);
        if self.is_noted.take() {
            (self.note)(None);
        }
    }

    /// A shortage is for one machine type. A different request starts with the usual zone order.
    pub(crate) fn last_full_zones(&self, size: &str) -> &[String] {
        match &self.last {
            Some(SetupCause::NoCapacity {
                instance_type,
                zones,
            }) if instance_type == size => zones,
            _ => &[],
        }
    }

    /// Takes over the last run's cause, for a run that finds that run's change of the stack still under way: it has
    /// nothing newer to say of it.
    pub(crate) fn keep_the_last_cause(&self) {
        if let Some(cause) = &self.last {
            self.set_cause(cause.clone());
        }
    }

    /// The cause of a host that AWS had no machine free for, as [`RunWatch::new`]'s `full` gives it.
    pub(crate) fn no_host_free(&self) -> Option<SetupCause> {
        (self.full)()
    }

    /// Whether the run may go on with a rollback, which it may once. Asking uses it up.
    pub(crate) fn may_continue(&self) -> bool {
        !self.has_continued.replace(true)
    }

    /// The look at the machine `id` for `wait`, one deploy or one continued rollback of `stack`, which MUST be
    /// made right before it.
    pub(crate) fn before_a_wait<'w>(
        &'w self,
        aws: &'w dyn Aws,
        say: &'w dyn Say,
        region: &'w str,
        stack: &'w str,
        id: Option<&'w str>,
        wait: Wait,
    ) -> Look<'w> {
        let machine = id.and_then(|id| {
            let machine = read_machine(aws, region, id)?;
            Some(Baseline {
                id,
                launched: member(&machine, "/LaunchTime")?,
                instance_type: member(&machine, "/InstanceType"),
            })
        });
        Look {
            watch: self,
            aws,
            say,
            region,
            stack,
            machine,
            wait,
            seen: None,
            told: None,
            is_over: false,
        }
    }
}

/// What the stack is at while the machine is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wait {
    /// An update, and its rollback when it fails.
    Update,
    /// A rollback that the run goes on with. The machine can have either type as it begins.
    Rollback,
}

/// The machine as it was right before the wait.
#[derive(Debug, Clone)]
struct Baseline<'w> {
    id: &'w str,
    launched: String,
    instance_type: Option<String>,
}

/// The looks at one machine during one wait for its stack.
pub(crate) struct Look<'w> {
    watch: &'w RunWatch<'w>,
    aws: &'w dyn Aws,
    say: &'w dyn Say,
    region: &'w str,
    stack: &'w str,
    /// `None` when there is nothing to look at.
    machine: Option<Baseline<'w>>,
    wait: Wait,
    /// What the last look saw: the failed launch's `LaunchTime` and the stack's status.
    seen: Option<(String, String)>,
    /// What was last logged of a machine that was not started.
    told: Option<String>,
    /// Whether the machine failed to start a second time, so that nothing is left to see.
    is_over: bool,
}

impl Look<'_> {
    /// One look, and what comes of it.
    pub(crate) fn look(&mut self) {
        let Some(baseline) = self.machine.clone().filter(|_| !self.is_over) else {
            return;
        };
        let last = self.seen.take();
        let read = read_machine(self.aws, self.region, baseline.id);
        let Some(mut failed) = read.and_then(|m| stopped(&m)) else {
            return;
        };
        failed.reason = stack_refusal::without_ids(&failed.reason, self.stack);
        let is_new = failed.launched != baseline.launched;
        if !is_failed_launch(&failed.code) {
            // A code that AWS words otherwise than its pages do is to be seen.
            if is_new {
                self.tell_not_started(&failed, "agentspace does not know this reason of a stop.");
            }
            return;
        }
        if !is_new {
            self.tell_not_started(&failed, "That start was before this deploy.");
            return;
        }
        let started_from = self.watch.started_from.borrow().clone();
        if let Some(from) = started_from {
            // The same one is what the start was made from: AWS has not begun it yet.
            if failed.launched != from {
                self.is_over = true;
                self.watch.log("start-failed", None, Some(&failed.reason));
                self.give_up(&failed.code, false);
            }
            return;
        }
        let read = deploy::stack_status(self.aws, self.region, self.stack);
        let Some(status) = read.ok().flatten() else {
            return;
        };
        if !WAITING.contains(&status.as_str()) {
            self.tell_not_started(&failed, &format!("Its stack is {status}."));
            return;
        }
        if self.wait == Wait::Update
            && status == "UPDATE_ROLLBACK_IN_PROGRESS"
            && failed.instance_type != baseline.instance_type
        {
            self.tell_not_started(&failed, "AWS has yet to put its old type back.");
            return;
        }
        let now = (failed.launched.clone(), status);
        if last.as_ref() != Some(&now) {
            self.seen = Some(now);
            return;
        }
        self.start(baseline.id, &failed);
    }

    /// Logs why a machine is left stopped, once for each reason in a row.
    fn tell_not_started(&mut self, stopped: &Stopped, why: &str) {
        let line = format!("{}; {why}", stopped.reason.trim_end_matches('.'));
        if self.told.as_ref() != Some(&line) {
            self.watch.log("not-started", None, Some(&line));
            self.told = Some(line);
        }
    }

    /// The run's one start.
    fn start(&self, id: &str, failed: &Stopped) {
        self.watch
            .started_from
            .replace(Some(failed.launched.clone()));
        self.watch.log("start-again", None, Some(&failed.reason));
        self.say.progress(
            &format!(
                "AWS could not start the machine ({}), so it is started once more...",
                failed.code
            ),
            None,
        );
        let started = self.aws.call(&Call {
            region: self.region,
            service: "ec2",
            operation: "start-instances",
            args: &["--instance-ids", id],
            output: Output::Checked,
        });
        if let Err(e) = started {
            let text = Failure::from(e).message;
            let why = stack_refusal::without_ids(&text, self.stack);
            self.watch.log("start-refused", None, Some(&why));
            self.give_up(&failed.code, capacity::is_no_capacity(&text));
        }
    }

    /// Leaves the cause of a machine that does not start, whose last failed launch has `code`. `is_full` is
    /// whether the start call said that AWS has no host free. After a refused start a second failure can come
    /// too, and then a cause that says no host free stays as it is.
    fn give_up(&self, code: &str, is_full: bool) {
        let full = match self.watch.cause() {
            Some(cause @ SetupCause::NoCapacity { .. }) => Some(cause),
            _ if is_full || code == NO_HOST_FREE => self.watch.no_host_free(),
            _ => None,
        };
        let cause = full.unwrap_or_else(|| start_failed(code));
        self.watch.set_cause(cause.clone());
        self.watch.is_noted.set(true);
        (self.watch.note)(Some(cause));
    }
}

/// The machine `id`, as one `ec2 describe-instances` tells it, or `None` when that fails or tells of none.
fn read_machine(aws: &dyn Aws, region: &str, id: &str) -> Option<Value> {
    let mut answer = aws
        .call(&Call {
            region,
            service: "ec2",
            operation: "describe-instances",
            args: &["--instance-ids", id],
            output: Output::Json,
        })
        .ok()?;
    answer
        .pointer_mut("/Reservations/0/Instances/0")
        .map(Value::take)
}

/// Why `machine` is stopped, when it is, unless a person, the machine or a schedule stopped it or AWS gives no code.
fn stopped(machine: &Value) -> Option<Stopped> {
    if member(machine, "/State/Name")? != "stopped" {
        return None;
    }
    let launched = member(machine, "/LaunchTime")?;
    let code = member(machine, "/StateReason/Code").filter(|c| !c.is_empty() && !is_a_stop(c))?;
    let message = member(machine, "/StateReason/Message").unwrap_or_default();
    // AWS's message begins with the code, which is said once.
    let words = message.strip_prefix(&code).unwrap_or(&message);
    let words = words.trim_start_matches(':').trim();
    let reason = if words.is_empty() {
        code.clone()
    } else {
        format!("{code}: {words}")
    };
    Some(Stopped {
        launched,
        instance_type: member(machine, "/InstanceType"),
        code,
        reason,
    })
}

/// The string at `pointer` in `value`, or `None`.
fn member(value: &Value, pointer: &str) -> Option<String> {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The whole list, and beside it every other code that AWS documents and what only looks like one of it.
    #[test]
    fn only_a_code_of_a_start_that_failed_is_one() {
        for code in [
            "Server.InsufficientInstanceCapacity",
            "Server.InternalError",
            "Client.InternalError",
            "Client.VolumeLimitExceeded",
            "Client.InvalidSnapshot.NotFound",
            "Client.InvalidSnapshot",
            "Server.InternalError.Made.Up",
            // As AWS gave it on 2026-12-30, and as its page of launch errors gives it.
            "Client.InvalidKMSKey",
            "Client.InvalidKMSKey.InvalidState",
            "Client.InvalidKMSKey.DisabledException",
        ] {
            assert!(is_failed_launch(code), "{code}");
        }
        for code in [
            "Client.UserInitiatedShutdown",
            "Client.UserInitiatedHibernate",
            "Client.InstanceInitiatedShutdown",
            "Client.InstanceTerminated",
            "Server.ScheduledStop",
            "Server.SpotInstanceShutdown",
            "Server.SpotInstanceTermination",
            "Server.InternalErrors",
            "server.internalerror",
            "Client.InvalidKMSKeys",
            "Client.InvalidKMSKey.",
            "Client.InvalidKMSKey.a b",
            "Server.InvalidKMSKey",
            "InvalidKMSKey",
            "Server.",
            "",
        ] {
            assert!(!is_failed_launch(code), "{code}");
        }
    }

    /// The reason says the code once, whether AWS's message begins with it, says something else or is not there.
    #[test]
    fn a_failed_launchs_reason_says_its_code_once() {
        const CODE: &str = "Server.InternalError";
        for (message, reason) in [
            (
                json!("Server.InternalError: Internal error on launch"),
                "Server.InternalError: Internal error on launch",
            ),
            (
                json!("Internal error"),
                "Server.InternalError: Internal error",
            ),
            (json!("Server.InternalError"), CODE),
            (json!(""), CODE),
            (json!(null), CODE),
        ] {
            let machine = json!({"State": {"Name": "stopped"}, "LaunchTime": "b",
                                 "StateReason": {"Code": CODE, "Message": message}});
            let failed = stopped(&machine).unwrap();
            assert_eq!(failed.reason, reason);
            assert_eq!(
                (failed.code.as_str(), failed.launched.as_str()),
                (CODE, "b")
            );
        }
    }
}
