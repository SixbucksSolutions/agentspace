//! The GPU setup of a provisioning run (docs/operator.md, provision, The GPU setup; D206 N2, N3;
//! #0550).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **It checks the platform's three parts, installs what is missing, restarts the host once when an
//!   install asked for it, and checks all three again** ([`set_up`]). A quick start only checks the
//!   driver ([`check_driver`]).
//! - **All three are checked by one command, the platform's look, which runs their checks at the same time**
//!   (#0650). A look that does not give exactly one result for each part gave no answer, of any part.
//! - **A full run sends one command ahead** ([`start_ahead`]; D244 B5), as soon as the host has started: it
//!   fetches what the setup needs while the first sync and the bootstrap still run, and on a host whose record
//!   was not `ready` as the run began it installs it too. It is not waited for, and none of its ends is a
//!   failure: the step checks and installs as it does without it.
//! - **The ahead command's installs go without the lease reads below, since no lease can hold that host.** Only a
//!   host whose record is `ready` can get a `ready` lease (agentspace-driver-ec2, `place` and
//!   `place_pending`), a record becomes `ready` only at a full run's step 8, under the run's lock
//!   (`provision.rs`, `record_ready_for`), and no code takes a `ready` record out of it. No patch run restarts
//!   the host under them either: the run's first `sync` logs in right after the ahead command is sent, and a patch
//!   run restarts nothing once somebody has logged in since the boot (operator.md, The patch run and its restart
//!   rule). The start before has waited for this boot's own patch run, but not on a host that has been up for 20
//!   minutes or more.
//! - **While an ahead command that installs is not known to have ended, the driver is installed first, before any
//!   check.** That install's command waits on the host until no install of the ahead command runs any more, so no
//!   check runs beside one, and the restart cannot fall into one. Known to have ended is its own result 0 alone:
//!   any other result, and a send that AWS may have taken without saying so, count as not known.
//! - **Every command goes by Session Manager's Run Command, never by ssh**, and is the platform
//!   seam's (`HostPlatform::gpu_setup`). A part's own exit code comes back as text, in the one line
//!   `agentspace-result <code> <line>`, since the agent on Windows takes a command that exits 3010 as
//!   an order to restart the host and run the command again.
//! - **Only the boot question's `restarted` ends the wait for the new boot.** The old boot still
//!   answers for some seconds after the restart was asked for, and answers `same-boot`, since it holds
//!   the mark that was made, and read back, before. No answer is never the new boot.
//! - **An install MUST NOT be sent again unless AWS surely did not take it.** A send whose outcome is
//!   not known fails the step instead. What this cannot see, the AWS CLI's own retries and an install a
//!   run left behind, the install's command keeps apart on the host, where one waits for the other.
//! - **There is no second install and no second restart**: what still does not work after the setup
//!   fails the step.
//! - **A host that serves another lease is only checked** ([`Stop::Held`]). An install and a restart end
//!   that lease's work, so the leases are read again right before each install and before the restart.
//! - **AWS's sign-in failure, and a command AWS refused (D195 R4), end the step at once**, from any
//!   call.

use std::time::Duration;

use agentspace_box::Clock;
use agentspace_operator_api::{
    Aws, AwsError, Call, Failure, GpuPart, GpuSetup, HostPlatform, Output, Say,
};
use serde_json::Value;

use crate::patch_wait::{self, PatchOutcome};
use crate::step_failed;

/// The comment every command of the GPU setup is sent with, but for the ahead command.
pub(crate) const GPU_COMMENT: &str = "agentspace provision: gpu";
/// The comment the ahead command is sent with.
pub(crate) const AHEAD_COMMENT: &str = "agentspace provision: gpu ahead";
/// How long Run Command may wait to deliver a command, in seconds, so that one the host never took
/// cannot run later.
pub(crate) const DELIVERY_SECONDS: u64 = 300;
/// The same for the ahead command, the least that AWS takes: one that came later would only be in the way of the
/// step's own installs.
pub(crate) const AHEAD_DELIVERY_SECONDS: u64 = 30;
/// The execution time of a part's check, and of a look at all of them, in seconds.
pub(crate) const CHECK_SECONDS: u64 = 120;
/// The execution time of a part's install, in seconds.
pub(crate) const INSTALL_SECONDS: u64 = 1800;
/// The execution time of the ahead command, in seconds: the 7 minutes in which it begins its work, and that work.
pub(crate) const AHEAD_SECONDS: u64 = 3600;
/// How long the ahead command is tried to be sent, since the run waits meanwhile.
pub(crate) const AHEAD_SEND_LIMIT: Duration = Duration::from_secs(30);
/// The execution time of the mark, the restart and the boot question, in seconds.
pub(crate) const RESTART_SECONDS: u64 = 60;
/// How long past its execution time a command's end is waited for.
pub(crate) const ANSWER_GRACE: Duration = Duration::from_secs(5 * 60);
/// The pause between two of a command's first [`POLL_QUICK`] polls.
pub(crate) const POLL_INTERVAL: Duration = Duration::from_secs(1);
/// How many polls are a second apart.
pub(crate) const POLL_QUICK: u32 = 20;
/// The pause between two polls after those.
pub(crate) const POLL_SLOW_INTERVAL: Duration = Duration::from_secs(5);
/// How long a command that MUST be answered is tried to be sent.
pub(crate) const SEND_LIMIT: Duration = Duration::from_secs(5 * 60);
/// The pause between two of those tries.
pub(crate) const SEND_INTERVAL: Duration = Duration::from_secs(5);
/// How long the new boot is waited for.
pub(crate) const RESTART_LIMIT: Duration = Duration::from_secs(15 * 60);
/// The pause between two boot questions.
pub(crate) const RESTART_INTERVAL: Duration = Duration::from_secs(5);
/// How long the checks after an install are retried, from the first pass.
pub(crate) const RECHECK_LIMIT: Duration = Duration::from_secs(5 * 60);
/// The pause between two passes, each of which is one command.
pub(crate) const RECHECK_INTERVAL: Duration = Duration::from_secs(3);
/// How long the command of a retried pass is waited for, so that one whose end is lost leaves time for
/// another.
pub(crate) const RECHECK_WAIT: Duration = Duration::from_secs(60);
/// How long the quick start's driver check is retried, from the first.
pub(crate) const DRIVER_LIMIT: Duration = Duration::from_secs(2 * 60);

/// The `until` of a command the restart can take the end of, the restart itself and the boot question:
/// already past, so its end is waited for only as long as the quick polls take, and a lost end costs
/// some seconds of the wait for the new boot and not minutes.
const QUICK_POLLS_ALONE: Option<Duration> = Some(Duration::ZERO);

/// The warning of a patch run that failed in the boot the restart made, which fails nothing.
const PATCH_FAILED: &str = "The patch run after the GPU setup's restart failed; the setup goes on. See the host's patch log.";

/// What each line of a part's command, and of a look, starts with.
const RESULT_PREFIX: &str = "agentspace-result ";
/// What stands for a part's line when it printed none.
const NO_LINE: &str = "it printed nothing";
/// A command that ended in `Success` with something else on its stdout.
const UNEXPECTED: &str = "an unexpected answer";

/// How a full run's setup ended when not every part works.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Stop {
    /// A part's check failed on a host that serves another lease, or one became `ready` there before an
    /// install or the restart. The leases that wait for its GPU cannot be met while that one is there.
    Held(Failure),
    /// Any other failure, which a later run can put right.
    Failed(Failure),
}

impl Stop {
    /// The failure the run ends with.
    pub(crate) fn failure(self) -> Failure {
        match self {
            Stop::Held(f) | Stop::Failed(f) => f,
        }
    }
}

impl From<Failure> for Stop {
    fn from(f: Failure) -> Stop {
        Stop::Failed(f)
    }
}

/// The host the setup is of, its GPU, and what it is reached and told through.
pub(crate) struct On<'a> {
    pub aws: &'a dyn Aws,
    /// The host's region, which every call names (D183 R2).
    pub region: &'a str,
    pub say: &'a dyn Say,
    pub clock: &'a dyn Clock,
    /// The host's instance ID.
    pub id: &'a str,
    /// The host's operator alias, which the patch wait's hint names.
    pub alias: &'a str,
    pub platform: &'a dyn HostPlatform,
    /// The GPU its recorded type has, `l4` or `l40s`.
    pub gpu: &'a str,
}

/// An ahead command that AWS took, or may have taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Ahead {
    /// Its Run Command's ID; `None` when AWS may have taken it and named none, so its end cannot be asked for.
    command_id: Option<String>,
    /// Whether it installs too.
    installs: bool,
}

/// Sends the ahead command (D244 B5), the one that installs too when `installs`, and does not wait for it.
/// `note` writes the run's one `gpu` line of it: `ahead`, with what it does, or `warning` for any failure, which
/// is never the run's. It is sent again only when AWS surely did not take it, for [`AHEAD_SEND_LIMIT`].
///
/// **One that installs and that AWS may have taken is given as one that is never known to have ended**, since its
/// installs may run. One that only fetches is then given as `None`, as one that was surely not taken is.
///
/// **The caller MUST NOT ask for `installs` unless the host's record was not `ready` as the run began**, and MUST
/// have read that no live `ready` lease holds the host.
pub(crate) fn start_ahead(
    on: &On<'_>,
    note: &dyn Fn(&str, Option<&str>),
    installs: bool,
) -> Option<Ahead> {
    let setup = on.platform.gpu_setup(on.gpu)?;
    let (command, does) = if installs {
        (&setup.ahead_install_command, "Fetching and installing")
    } else {
        (&setup.ahead_fetch_command, "Fetching")
    };
    let started = on.clock.now();
    let why = loop {
        match send(
            on,
            command,
            AHEAD_SECONDS,
            AHEAD_COMMENT,
            AHEAD_DELIVERY_SECONDS,
        ) {
            Ok(Sent::Taken { command_id, .. }) => {
                note("ahead", Some(does));
                return Some(Ahead {
                    command_id: Some(command_id),
                    installs,
                });
            }
            Ok(Sent::Unknown(why)) => {
                note(
                    "warning",
                    Some(&format!(
                        "Whether AWS took the ahead command is not known: {why}"
                    )),
                );
                return installs.then_some(Ahead {
                    command_id: None,
                    installs,
                });
            }
            Ok(Sent::NotTaken(why)) => {
                let elapsed = on.clock.now().saturating_sub(started);
                if elapsed >= AHEAD_SEND_LIMIT {
                    break why;
                }
                on.clock
                    .sleep(SEND_INTERVAL.min(AHEAD_SEND_LIMIT - elapsed));
            }
            Err(f) => break crate::provision::log_reason(&f.message),
        }
    };
    note(
        "warning",
        Some(&format!(
            "The ahead command was not sent, so the GPU setup fetches and installs by itself: {why}"
        )),
    );
    None
}

/// What is known of an ahead command's end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AheadEnd {
    /// It gave the result 0: nothing of it runs any more.
    Ended,
    /// It gave another result, which says nothing of what still runs on the host, such as another install.
    Told,
    /// It has given none.
    Unknown,
}

/// Asks once for the end of `ahead`, and notes its words, `ahead`, when it has given a result. **Only its own
/// result 0 says that nothing of it runs any more**: one that Run Command stopped can leave its install running.
/// With `last` such an end is noted too, since nothing asks again. No answer is a failure, the lost sign-in's
/// either, which the next call meets for itself.
fn end_of(on: &On<'_>, ahead: &Ahead, note: &dyn Fn(&str, Option<&str>), last: bool) -> AheadEnd {
    let Some(command_id) = ahead.command_id.as_deref() else {
        return AheadEnd::Unknown;
    };
    let Ok(invocation) = on.aws.call(&Call {
        region: on.region,
        service: "ssm",
        operation: "get-command-invocation",
        args: &["--command-id", command_id, "--instance-id", on.id],
        output: Output::Json,
    }) else {
        return AheadEnd::Unknown;
    };
    let member = |name: &str| invocation.get(name).and_then(Value::as_str);
    let status = member("Status").unwrap_or_default();
    if status == "Success"
        && let Some(said) = Said::read(member("StandardOutputContent").unwrap_or_default())
    {
        note("ahead", Some(&said.line));
        return if said.code == DONE {
            AheadEnd::Ended
        } else {
            AheadEnd::Told
        };
    }
    if last
        && !matches!(
            status,
            "" | "Pending" | "InProgress" | "Delayed" | "Cancelling"
        )
    {
        note(
            "ahead",
            Some(&format!(
                "It gave no result ({}).",
                crate::provision::error_text(&status)
            )),
        );
    }
    AheadEnd::Unknown
}

/// A full run's step (D206 N3): every part checked once, each one that does not work installed in
/// order, one restart when any install asked for it, and then every part checked again until all work
/// in one pass. With all three working at the first check it installs nothing and restarts nothing.
///
/// `ahead` is what [`start_ahead`] gave. It is asked for its end once before the checks. **While one that
/// installs is not known to have ended, the driver is installed before the parts are checked**, since that waits
/// for its installs, and not again after, whatever the check says of it. One that has given no result is asked
/// once more, after that install, or after the last one when it only fetches.
///
/// `before_restart` is called once when a restart is due, after the last install and before the leases are read
/// for the restart, for work that MUST NOT come after it. Its failure ends the step, with no restart.
///
/// `note(outcome, reason)` writes one `gpu <outcome>` line of the run's log: `installing` and
/// `installed`, each `<part>: <its line>`, then `restarting`, `warning` and `restarted`. The step's
/// `begun`, `done` and `failed` lines are the run's own.
///
/// `held` says whether a live `ready` lease holds the host now. **While one does, nothing is installed
/// and nothing is restarted**: it is asked once a check has failed, right before each install, and right
/// before the restart.
///
/// It forgets the ready instance before the restart, and notes it again once the new boot's patch run
/// has ended.
pub(crate) fn set_up(
    on: &On<'_>,
    note: &dyn Fn(&str, Option<&str>),
    held: &dyn Fn() -> Result<bool, Failure>,
    ahead: Option<&Ahead>,
    before_restart: &dyn Fn() -> Result<(), Failure>,
) -> Result<(), Stop> {
    let setup = setup_of(on)?;
    on.say
        .progress(&format!("Checking the GPU setup of {}...", on.id), None);
    let end = ahead.map(|ahead| (ahead, end_of(on, ahead, note, false)));
    // One that has given a result has no other to give.
    let mut unasked = end.and_then(|(ahead, end)| (end == AheadEnd::Unknown).then_some(ahead));
    let mut restart = false;
    // The driver is the first part.
    let driver = setup
        .parts
        .first()
        .filter(|_| end.is_some_and(|(ahead, end)| ahead.installs && end != AheadEnd::Ended));
    if let Some(driver) = driver {
        let installed = install(on, driver, AHEAD_UNENDED, note, held);
        // Asked before a failure of that install ends the step, since the ahead command's words may say why.
        if let Some(ahead) = unasked.take() {
            end_of(on, ahead, note, true);
        }
        restart |= installed?;
    }
    let looked = send_until_taken(on, &setup.look_command, CHECK_SECONDS, None, Resend::Always)?
        .results(setup.parts.len())
        .map_err(|why| no_answer(on, unanswered(&setup.parts), &why))?;
    let mut due: Vec<(&GpuPart, String)> = Vec::new();
    let mut all_work = true;
    for (n, (part, said)) in setup.parts.iter().zip(looked).enumerate() {
        all_work &= said.code == WORKS;
        match said.code.as_str() {
            WORKS => {}
            // There is no second install of it.
            DOES_NOT_WORK if n == 0 && driver.is_some() => {}
            DOES_NOT_WORK => due.push((part, said.line)),
            _ if held()? => return Err(held_at(on, part.name, NOT_INSTALLED, &said.line)),
            _ => return Err(ended(on, part.name, "check", &said).into()),
        }
    }
    if all_work && !restart {
        return Ok(());
    }

    for (part, line) in due {
        restart |= install(on, part, &line, note, held)?;
    }
    if let Some(ahead) = unasked {
        end_of(on, ahead, note, true);
    }
    if restart {
        before_restart()?;
        if held()? {
            return Err(held_at(
                on,
                "restart",
                "it is not restarted",
                "What was installed needs a restart.",
            ));
        }
        restart_once(on, &setup, note)?;
    }

    until_working(on, &setup.look_command, &setup.parts, RECHECK_LIMIT, None)?.map_err(|bad| {
        Stop::Failed(failed_at(
            on,
            bad.part,
            &format!("it still does not work after its setup: {}", bad.line()),
        ))
    })
}

/// One install of `part`, which `line` says why it is due, with its two lines of the log, and whether it asked for
/// a restart. The leases are read right before it, and while one holds the host nothing is installed.
fn install(
    on: &On<'_>,
    part: &GpuPart,
    line: &str,
    note: &dyn Fn(&str, Option<&str>),
    held: &dyn Fn() -> Result<bool, Failure>,
) -> Result<bool, Stop> {
    if held()? {
        return Err(held_at(on, part.name, NOT_INSTALLED, line));
    }
    note("installing", Some(&format!("{}: {line}", part.name)));
    on.say.progress(
        &format!(
            "Installing the {} of the GPU setup of {}...",
            part.name, on.id
        ),
        None,
    );
    let said = result_of(
        on,
        part,
        &part.install_command,
        INSTALL_SECONDS,
        Resend::OnlyWhenNotTaken,
    )?;
    let restart = match said.code.as_str() {
        DONE => false,
        NEEDS_RESTART => true,
        _ => return Err(ended(on, part.name, "install", &said).into()),
    };
    note("installed", Some(&format!("{}: {}", part.name, said.line)));
    Ok(restart)
}

/// The quick start's check: the driver's alone, retried for [`DRIVER_LIMIT`], since its license can
/// take a moment after a start. It installs nothing and restarts nothing.
pub(crate) fn check_driver(on: &On<'_>) -> Result<(), Failure> {
    let setup = setup_of(on)?;
    on.say
        .progress(&format!("Checking the GPU driver of {}...", on.id), None);
    // The driver is the first part.
    let Some(driver) = setup.parts.first() else {
        return Ok(());
    };
    let checked = until_working(
        on,
        &driver.check_command,
        std::slice::from_ref(driver),
        DRIVER_LIMIT,
        None,
    )?;
    checked.map_err(|bad| match &bad.last {
        Ok(said) => ended(on, bad.part, "check", said),
        Err(why) => no_answer(on, bad.part, why),
    })
}

/// The check of the `viewer` part alone, after something else than the setup could have stopped it: the
/// host's Tailscale (D208 S11). It is retried for [`RECHECK_LIMIT`], since Amazon DCV takes a moment to
/// come back. It installs nothing and restarts nothing.
pub(crate) fn check_viewer(on: &On<'_>, env: crate::provision::Env<'_>) -> Result<(), Failure> {
    let setup = setup_of(on)?;
    let viewer = setup.parts.iter().find(|part| part.name == "viewer");
    // A setup with no part of that name has every part checked, so that none is passed over.
    let (command, parts) = viewer.map_or((&setup.look_command, &setup.parts[..]), |viewer| {
        (&viewer.check_command, std::slice::from_ref(viewer))
    });
    until_working(on, command, parts, RECHECK_LIMIT, Some(env))?.map_err(|bad| {
        failed_at(
            on,
            bad.part,
            &format!(
                "it still does not work after Tailscale was set up: {}",
                bad.line()
            ),
        )
    })
}

/// A part's exit codes (D206 N2), as its command's one line gives them.
const WORKS: &str = "0";
const DOES_NOT_WORK: &str = "10";
const DONE: &str = "0";
const NEEDS_RESTART: &str = "3010";

/// Why the driver is installed before any check.
const AHEAD_UNENDED: &str =
    "The ahead command is not known to have ended, so its end is waited for.";

/// The platform's GPU setup for the host's GPU. A platform with none fails: a GPU is due, and nothing
/// can set it up.
fn setup_of(on: &On<'_>) -> Result<GpuSetup, Failure> {
    on.platform.gpu_setup(on.gpu).ok_or_else(|| {
        step_failed(&format!(
            "agentspace: The GPU setup of {} failed: agentspace has no setup of the GPU {} on {}.",
            on.id,
            on.gpu,
            on.platform.platform()
        ))
    })
}

/// The one restart (D206 N3): the mark, the restart, the new boot, and that boot's patch run, which
/// every boot starts and which can restart the host once more.
fn restart_once(
    on: &On<'_>,
    setup: &GpuSetup,
    note: &dyn Fn(&str, Option<&str>),
) -> Result<(), Failure> {
    let marked = send_until_taken(
        on,
        &setup.mark_command,
        RESTART_SECONDS,
        None,
        Resend::Always,
    )?;
    if !marked.is("marked") {
        return Err(failed_at(
            on,
            "restart",
            "the restart could not be marked, so none was asked.",
        ));
    }
    // The programs from here on wait for the instance again, until it is back.
    agentspace_run::forget_ready_instance();
    note("restarting", None);
    on.say
        .progress(&format!("Restarting {} for its GPU setup...", on.id), None);
    // Its result is not judged, since the restart can end the command that asked for it. Only one that
    // was surely never taken fails, since the host then keeps its boot.
    if let Tried::NotTaken(why) = send_until_taken(
        on,
        &setup.restart_command,
        RESTART_SECONDS,
        QUICK_POLLS_ALONE,
        Resend::OnlyWhenNotTaken,
    )? {
        return Err(no_answer(on, "restart", &why));
    }
    wait_for_new_boot(on, &setup.boot_command)?;
    let patched = patch_wait::wait_on(
        on.aws,
        on.region,
        on.say,
        on.clock,
        on.id,
        on.alias,
        on.platform,
    )?;
    if patched == PatchOutcome::Failed {
        on.say.warning(&format!("agentspace: {PATCH_FAILED}"));
        note("warning", Some(PATCH_FAILED));
    }
    agentspace_run::note_ready_instance(on.id);
    note("restarted", None);
    Ok(())
}

/// Asks the boot question until it answers `restarted`, for [`RESTART_LIMIT`]. A host that still
/// answers `same-boot` at the last question did not restart; any other end is a host that did not come
/// back.
fn wait_for_new_boot(on: &On<'_>, question: &str) -> Result<(), Failure> {
    let started = on.clock.now();
    loop {
        let tried = try_once(on, question, RESTART_SECONDS, QUICK_POLLS_ALONE)?;
        if tried.is("restarted") {
            return Ok(());
        }
        let elapsed = on.clock.now().saturating_sub(started);
        if elapsed >= RESTART_LIMIT {
            let why = if tried.is("same-boot") {
                "the host did not restart within 15 minutes."
            } else {
                "the host did not come back within 15 minutes."
            };
            return Err(failed_at(on, "restart", why));
        }
        // The last pause never runs past the deadline, so the last question is asked at it.
        on.clock
            .sleep(RESTART_INTERVAL.min(RESTART_LIMIT - elapsed));
    }
}

/// The part that a message names when a look at `parts` gave no answer, which says nothing of any one of
/// them: the first, since the others need it.
fn unanswered(parts: &[GpuPart]) -> &'static str {
    parts.first().map_or("checks", |part| part.name)
}

/// The first part that did not work in a retried check's last pass, and what its check came to: its
/// result, or why there was none, which is then the whole pass's and is given to the first part.
struct NotWorking {
    part: &'static str,
    last: Result<Said, String>,
}

impl NotWorking {
    /// Its line, for a message.
    fn line(&self) -> String {
        match &self.last {
            Ok(said) => said.line.clone(),
            Err(why) => format!("its command got no answer ({why})."),
        }
    }
}

/// Checks `parts` by `command`, which gives one result for each of them in their order, until every one
/// works in the same pass, for `limit` from the first pass. Any other answer, or none, is a part that does
/// not work yet; the outer failure is one that ends the step at once.
fn until_working(
    on: &On<'_>,
    command: &str,
    parts: &[GpuPart],
    limit: Duration,
    viewer_env: Option<crate::provision::Env<'_>>,
) -> Result<Result<(), NotWorking>, Failure> {
    // The viewer-broken conformance case uses a real clock. Only a debug build with a stand-in
    // AWS CLI and the case's explicit request stops after five failures. Driver and full setup
    // checks keep their usual waits. The fake-clock test exercises the full five minutes.
    #[cfg(not(debug_assertions))]
    let _ = viewer_env;
    #[cfg(debug_assertions)]
    let mut test_passes_left = viewer_env
        .is_some_and(|env| {
            matches!(parts, [part] if part.name == "viewer")
                && env("AGENTSPACE_VIEWER_TEST_FIVE").is_some_and(|value| value == "1")
                && env("AGENTSPACE_AWS_CMD")
                    .is_some_and(|cmd| !cmd.to_string_lossy().trim().is_empty())
        })
        .then_some(5);
    let started = on.clock.now();
    loop {
        let tried = try_once(
            on,
            command,
            CHECK_SECONDS,
            Some((started + limit).min(on.clock.now() + RECHECK_WAIT)),
        )?;
        let bad = match tried.results(parts.len()) {
            Ok(looked) => parts
                .iter()
                .zip(looked)
                .find(|(_, said)| said.code != WORKS)
                .map(|(part, said)| NotWorking {
                    part: part.name,
                    last: Ok(said),
                }),
            Err(why) => Some(NotWorking {
                part: unanswered(parts),
                last: Err(why),
            }),
        };
        let Some(bad) = bad else {
            return Ok(Ok(()));
        };
        let elapsed = on.clock.now().saturating_sub(started);
        if elapsed >= limit {
            return Ok(Err(bad));
        }
        #[cfg(debug_assertions)]
        if let Some(left) = &mut test_passes_left {
            *left -= 1;
            if *left == 0 {
                return Ok(Err(bad));
            }
        }
        // The last pause never runs past the deadline, so the last pass begins at it.
        on.clock.sleep(RECHECK_INTERVAL.min(limit - elapsed));
    }
}

/// What a part's script answered: its exit code, or `none` when it did not start, and its last line.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Said {
    code: String,
    line: String,
}

impl Said {
    /// The result in a command's stdout, whose one line that is not blank MUST be
    /// `agentspace-result <code> <line>`; `None` for anything else.
    fn read(stdout: &str) -> Option<Said> {
        Said::read_all(stdout, 1)?.pop()
    }

    /// The `count` results in a command's stdout, whose lines that are not blank MUST each be one, and be
    /// as many; `None` for anything else.
    fn read_all(stdout: &str, count: usize) -> Option<Vec<Said>> {
        let lines = stdout.lines().filter(|line| !line.trim().is_empty());
        let said: Vec<Said> = lines.map(Said::of_line).collect::<Option<_>>()?;
        (said.len() == count).then_some(said)
    }

    /// The result in one line.
    fn of_line(line: &str) -> Option<Said> {
        let rest = line.strip_prefix(RESULT_PREFIX)?;
        let (code, line) = rest.split_once(' ').unwrap_or((rest, ""));
        let code = code.trim();
        if code != "none" && code.parse::<i64>().is_err() {
            return None;
        }
        let line: String = line
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        let line = line.trim();
        Some(Said {
            code: code.to_string(),
            line: if line.is_empty() { NO_LINE } else { line }.to_string(),
        })
    }
}

/// What one try of a command came to, when it did not end the step.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Tried {
    /// It ended in `Success`, with this on its stdout.
    Answered(String),
    /// AWS surely did not take it, for this cause: the host was not `Online`, or the send failed in a
    /// way that says so.
    NotTaken(String),
    /// Its send failed in a way that does not say whether AWS took it.
    Unknown(String),
    /// AWS took it, and it ended in this status, or did not end in its time.
    NoAnswer(String),
}

impl Tried {
    /// Whether it answered `word`, and nothing else.
    fn is(&self, word: &str) -> bool {
        matches!(self, Tried::Answered(stdout) if stdout.trim() == word)
    }

    /// What it answered, as `read` reads it, or why there is no answer.
    fn read<T>(self, read: impl Fn(&str) -> Option<T>) -> Result<T, String> {
        match self {
            Tried::Answered(stdout) => read(&stdout).ok_or_else(|| UNEXPECTED.to_string()),
            Tried::NotTaken(why) | Tried::Unknown(why) | Tried::NoAnswer(why) => Err(why),
        }
    }

    /// A part's result, or why there is none.
    fn result(self) -> Result<Said, String> {
        self.read(Said::read)
    }

    /// The results of a command that gives `count` of them, or why there is none.
    fn results(self, count: usize) -> Result<Vec<Said>, String> {
        self.read(|stdout| Said::read_all(stdout, count))
    }
}

/// When a command that was not answered is sent again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Resend {
    /// After any failed send: running it twice changes nothing.
    Always,
    /// Only when AWS surely did not take it: an install and the restart, which MUST NOT run twice.
    OnlyWhenNotTaken,
}

/// One part's result, outside a retried pass, where a command with no answer fails the step.
fn result_of(
    on: &On<'_>,
    part: &GpuPart,
    command: &str,
    seconds: u64,
    resend: Resend,
) -> Result<Said, Failure> {
    send_until_taken(on, command, seconds, None, resend)?
        .result()
        .map_err(|why| no_answer(on, part.name, &why))
}

/// Tries `command` until AWS takes it, every [`SEND_INTERVAL`] for [`SEND_LIMIT`], and gives its last
/// try. One that was taken is never sent again. `until` is [`try_once`]'s.
fn send_until_taken(
    on: &On<'_>,
    command: &str,
    seconds: u64,
    until: Option<Duration>,
    resend: Resend,
) -> Result<Tried, Failure> {
    let started = on.clock.now();
    loop {
        let tried = try_once(on, command, seconds, until)?;
        let again = match tried {
            Tried::NotTaken(_) => true,
            Tried::Unknown(_) => resend == Resend::Always,
            Tried::Answered(_) | Tried::NoAnswer(_) => false,
        };
        let elapsed = on.clock.now().saturating_sub(started);
        if !again || elapsed >= SEND_LIMIT {
            return Ok(tried);
        }
        on.clock.sleep(SEND_INTERVAL.min(SEND_LIMIT - elapsed));
    }
}

/// One try of `command`: Session Manager's agent, then, when it is `Online`, the send, then its end.
///
/// `until` is when a retried pass stops waiting for the command's end, but never before its quick polls
/// are made, so that a check that hangs neither carries the pass far past its deadline nor uses it up.
fn try_once(
    on: &On<'_>,
    command: &str,
    seconds: u64,
    until: Option<Duration>,
) -> Result<Tried, Failure> {
    match send(on, command, seconds, GPU_COMMENT, DELIVERY_SECONDS)? {
        Sent::Taken {
            command_id,
            through_profile,
        } => wait_for_end(on, &command_id, seconds, until, through_profile),
        Sent::NotTaken(why) => Ok(Tried::NotTaken(why)),
        Sent::Unknown(why) => Ok(Tried::Unknown(why)),
    }
}

/// What one send came to, when it did not end the step.
enum Sent {
    /// AWS took it, as this command.
    Taken {
        command_id: String,
        /// Whether it went through the Run Command role's profile.
        through_profile: bool,
    },
    /// AWS surely did not take it, for this cause.
    NotTaken(String),
    /// It failed in a way that does not say whether AWS took it.
    Unknown(String),
}

/// One send of `command`, with `comment`, once Session Manager's agent is `Online`. A command that the host has not
/// taken within `delivery` seconds never runs.
fn send(
    on: &On<'_>,
    command: &str,
    seconds: u64,
    comment: &str,
    delivery: u64,
) -> Result<Sent, Failure> {
    if let Some(why) = not_online(on)? {
        return Ok(Sent::NotTaken(why));
    }
    let parameters = agentspace_box::run_command_parameters_within(command, seconds);
    let (sent, through_profile) = on.aws.call_routed(&Call {
        region: on.region,
        service: "ssm",
        operation: "send-command",
        args: &[
            "--instance-ids",
            on.id,
            "--document-name",
            on.platform.ssm_document(),
            "--comment",
            comment,
            "--timeout-seconds",
            &delivery.to_string(),
            "--parameters",
            &parameters,
        ],
        output: Output::Json,
    });
    let sent = match sent {
        Ok(sent) => sent,
        Err(AwsError::SignIn) => return Err(AwsError::SignIn.into()),
        Err(error) if agentspace_box::refused_at_send(&error, through_profile) => {
            return Err(step_failed(&agentspace_box::unsent_gpu(
                on.id,
                through_profile,
                &error,
            )));
        }
        Err(error) if surely_not_taken(&error) => return Ok(Sent::NotTaken(cause(&error))),
        Err(error) => return Ok(Sent::Unknown(cause(&error))),
    };
    let Some(command_id) = sent.pointer("/Command/CommandId").and_then(Value::as_str) else {
        return Ok(Sent::Unknown("AWS named no command".to_string()));
    };
    Ok(Sent::Taken {
        command_id: command_id.to_string(),
        through_profile,
    })
}

/// Polls the command `command_id` until it ends: at once, each second for its first [`POLL_QUICK`]
/// polls, and then every [`POLL_SLOW_INTERVAL`], until its execution time and [`ANSWER_GRACE`] are past.
fn wait_for_end(
    on: &On<'_>,
    command_id: &str,
    seconds: u64,
    until: Option<Duration>,
    through_profile: bool,
) -> Result<Tried, Failure> {
    let started = on.clock.now();
    let mut limit = Duration::from_secs(seconds) + ANSWER_GRACE;
    if let Some(until) = until {
        let quick = POLL_INTERVAL * (POLL_QUICK - 1);
        limit = limit.min(until.saturating_sub(started).max(quick));
    }
    let mut polls = 0;
    loop {
        // A failed poll is polled again: an invocation is often not readable for a moment after its
        // send, and a host that restarts takes none of its answer away.
        let why = match on.aws.call(&Call {
            region: on.region,
            service: "ssm",
            operation: "get-command-invocation",
            args: &["--command-id", command_id, "--instance-id", on.id],
            output: Output::Json,
        }) {
            Err(AwsError::SignIn) => return Err(AwsError::SignIn.into()),
            Err(error) => cause(&error),
            Ok(invocation) => match invocation.get("Status").and_then(Value::as_str) {
                None => "no status".to_string(),
                Some(status @ ("Pending" | "InProgress" | "Delayed" | "Cancelling")) => {
                    status.to_string()
                }
                Some("Success") => {
                    let stdout = invocation
                        .get("StandardOutputContent")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    return Ok(Tried::Answered(stdout.to_string()));
                }
                Some(_) if agentspace_box::refused_in_result(&invocation) => {
                    return Err(step_failed(&agentspace_box::refused_gpu(
                        on.id,
                        through_profile,
                    )));
                }
                Some(status) => return Ok(Tried::NoAnswer(status.to_string())),
            },
        };
        polls += 1;
        let elapsed = on.clock.now().saturating_sub(started);
        if elapsed >= limit {
            return Ok(Tried::NoAnswer(why));
        }
        let pause = if polls < POLL_QUICK {
            POLL_INTERVAL
        } else {
            POLL_SLOW_INTERVAL
        };
        on.clock.sleep(pause.min(limit - elapsed));
    }
}

/// Why no command can be sent to the host now: `ssm describe-instance-information` does not say
/// `Online`, or failed. `None` when it is `Online`. Only the lost sign-in ends the step here.
fn not_online(on: &On<'_>) -> Result<Option<String>, Failure> {
    let filter = format!("Key=InstanceIds,Values={}", on.id);
    let answer = match on.aws.call(&Call {
        region: on.region,
        service: "ssm",
        operation: "describe-instance-information",
        args: &["--filters", &filter],
        output: Output::Json,
    }) {
        Ok(answer) => answer,
        Err(AwsError::SignIn) => return Err(AwsError::SignIn.into()),
        Err(error) => return Ok(Some(cause(&error))),
    };
    let status = answer
        .pointer("/InstanceInformationList/0/PingStatus")
        .and_then(Value::as_str);
    Ok(match status {
        Some("Online") => None,
        _ => Some("Session Manager does not reach the host".to_string()),
    })
}

/// Whether a failed send says that AWS did not take the command: the CLI never ran, never reached AWS,
/// or names an error AWS answered with that is not one of AWS's own faults. Anything else, a lost
/// answer or one that is not JSON among them, can be a command that AWS took.
fn surely_not_taken(error: &AwsError) -> bool {
    let words = match error {
        AwsError::CannotRun(_) => return true,
        AwsError::SignIn => return false,
        AwsError::Failed(words) => words.to_lowercase(),
    };
    let holds = |texts: &[&str]| texts.iter().any(|text| words.contains(text));
    holds(&[
        "an error occurred (",
        "invalidinstanceid",
        "could not connect to the endpoint url",
    ]) && !holds(&[
        "(internal",
        "(serviceunavailable",
        "(requesttimeout",
        "(unknown",
        "(5",
    ])
}

/// An AWS CLI failure's words as one line with no final period, for a message's parentheses.
fn cause(error: &AwsError) -> String {
    let words = match error {
        AwsError::Failed(words) | AwsError::CannotRun(words) => words.as_str(),
        AwsError::SignIn => "",
    };
    let words = words.strip_prefix("agentspace: ").unwrap_or(words);
    crate::provision::error_text(&words)
}

/// The step's failure at `part`, or at `restart`.
fn failed_at(on: &On<'_>, part: &str, what: &str) -> Failure {
    step_failed(&format!(
        "agentspace: The GPU setup of {} failed at its {part}: {what}",
        on.id
    ))
}

/// What a host that serves another lease is spared when a part does not work.
const NOT_INSTALLED: &str = "nothing is installed on it and it is not restarted";

/// A part that does not work, or a restart that is due, on a host that serves another lease; `spared` is
/// what is not done there, and `line` is the part's own, or says why the restart is due.
fn held_at(on: &On<'_>, part: &str, spared: &str, line: &str) -> Stop {
    Stop::Held(failed_at(
        on,
        part,
        &format!("the host is serving other leases, so {spared}. Release them first. {line}"),
    ))
}

/// A part's `check` or `install` that ended with a code that fails the step.
fn ended(on: &On<'_>, part: &str, what: &str, said: &Said) -> Failure {
    failed_at(
        on,
        part,
        &format!("its {what} ended with {}: {}", said.code, said.line),
    )
}

/// A command with no answer.
fn no_answer(on: &On<'_>, part: &str, why: &str) -> Failure {
    failed_at(on, part, &format!("its command got no answer ({why})."))
}
