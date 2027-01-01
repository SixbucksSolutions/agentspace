//! Starting a host and waiting for it, and the instance-ID cache (docs/operator.md; D42).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! This crate is the start-and-wait step that `up`, `sync` and the ProxyCommand's `up` share
//! (operator.md, Starting a host and waiting for it, and What up waits for), and the decisions
//! about the instance-ID cache (operator.md, Laptop files; state.md, Files in the checkout). It
//! works against the pinned [`Aws`], [`Say`] and [`Failure`] of `agentspace-operator-api`, and
//! against a [`Clock`] of its own, so that its waits run at once under a fake clock.
//!
//! **It touches no file.** The cache's bytes come in and go out through [`InstanceIdCache`], which
//! the program implements (T03); reading and atomically replacing the file is that
//! implementation's.
//!
//! **It prints only through [`Say`]**, and every failure is a [`Failure`] whose `caller` picks the
//! caller's line (operator.md, What a caller sees), so that caller mode never shows backend text.
//!
//! # The public API
//!
//! The entry points:
//! - [`start_and_wait`]: `up`'s steps 1 and 2. Reads the instance ID (from the cache, or rebuilt
//!   from the host's `stack`, a parameter), starts the box and waits for it, ending with `Ready: <id>`. Returns the ID.
//!   Every entry point of the step takes the host's operator alias, which the deadline's message
//!   names: `check: ssh <alias> <log command>` (operator.md, Starting a host and waiting for it,
//!   "At the deadline"; D144 C1).
//! - [`start_and_wait_on`]: [`start_and_wait`] on a host's platform, whose patch check and its
//!   messages are the platform's (operator.md, The platform seam). [`start_and_wait_answered_on`] is it
//!   for the quick start, which takes no answer but the check's own. [`start_and_wait`] is it on
//!   `linux/arm64`.
//! - [`start_and_wait_for`]: the shared start-and-wait step alone, for an ID already read;
//!   [`start_and_wait_for_on`], the same on a host's platform.
//!
//!   Each of the four takes a [`StartGate`], its last argument, which the step asks before it starts
//!   the host: the step itself reads no lease (D172 K1).
//!
//!   **Every entry point that makes an AWS call takes the host's region, after the [`Aws`]**, and
//!   every call it makes names it (D183 R2): a host keeps the region it was made in (D183 R1).
//! - [`start_and_wait_known_ready_on`]: [`start_and_wait_on`] for a nested `up`, with the instance
//!   the command that started it has already found ready, which a `running` host is not waited for
//!   again (D171 G7, D172 K13). **This crate reads no environment:** the caller passes the ID.
//! - [`run_command_parameters`]: the `--parameters` value of a Run Command to a host of a
//!   platform, the shorthand on `AWS-RunShellScript` and the JSON value on every other document;
//!   [`run_command_parameters_within`], the JSON value with an execution time.
//! - [`instance_id`]: the instance ID from the cache, or from the given stack's output when the cache
//!   counts as missing, handing the cache's new bytes to [`InstanceIdCache::write`].
//!
//! The cache's decisions, as pure functions:
//! - [`parse_cache`]: the ID in a cache's bytes, or `None` for every case that counts as missing.
//! - [`read_cache`]: the decision on one read of the file: an ID, missing, or FA-16's failure. A
//!   `std::fs::read` result converts into a [`CacheRead`], not found counting as missing.
//! - [`cache_bytes`]: the bytes a cache holding an ID is written as.
//! - [`cache_unreadable`]: FA-16's failure for a cache that cannot be opened.
//! - [`instance_id_from_stack`]: the given stack's `InstanceId` output, through
//!   `cloudformation describe-stacks`, or the "no InstanceId output" failure naming that stack.
//!
//! The guard's calls (operator.md, guard):
//! - [`describe_hosts`]: one `ec2 describe-instances` with a filter naming every host's instance
//!   ID, read into a [`Described`] per ID, in the order given: [`DescribedState::Unknown`],
//!   `Running` with its launch time, `Other`, or `Unexpected` for a member missing.
//! - [`stop_host`]: one `ec2 stop-instances`, asking EC2 to stop the instance and not waiting.
//! - [`send_horizon`]: one `ssm send-command`, with the comment [`HORIZON_COMMENT`], that writes
//!   the lease horizon to `/run/agentspace/lease-horizon` on the host; [`send_horizon_on`], the
//!   same to a host of any platform, with the platform's horizon command and document;
//!   [`read_horizon`], one reading of the command it sent.
//!
//! `status -All`'s reads of one region's hosts (operator.md, Every host at once: -All), each one call
//! about every ID it is given, none for no IDs, returning the answer's elements [`ById`]:
//! - [`instances_by_id`]: one `ec2 describe-instances` with a filter naming every instance ID.
//! - [`volumes_by_id`]: one `ec2 describe-volumes` with a filter naming every volume ID.
//! - [`instance_information_by_id`]: one `ssm describe-instance-information` with a filter naming
//!   every instance ID. An answer with no list is a failure, since an instance in no element is one
//!   Session Manager does not know yet.
//!
//! A command AWS refuses (operator.md, AWS failures; D195 R4): [`refused_in_result`] and
//! [`refused_at_send`] decide it for every program, and [`refused_check`], [`unsent_check`],
//! [`refused_gpu`], [`unsent_gpu`], [`refused_horizon`], [`unsent_horizon`], [`refused_cause`] and
//! [`through`] word it; [`is_refused_check`] knows the first four again.
//!
//! The seams and helpers:
//! - [`Clock`], with [`SystemClock`] the real one.
//! - [`StartGate`]: whether the step may start the host, asked before its wait for `stopped` and
//!   before each `start-instances`; [`AlwaysStart`] allows both.
//! - [`InstanceIdCache`] and [`CacheRead`]: the cache file, as the program reads and writes it.
//! - [`failure_line`]: the one line a [`Failure`] prints in a [`Mode`].
//! - [`PATCH_COMMENT`]: the comment the patch check is sent with. Its question is the platform's
//!   (`HostPlatform::patch_check_command`), and this crate keeps no copy of it.

#![forbid(unsafe_code)]

mod answer;
mod cache;
mod clock;
mod failure;
mod gate;
mod guard;
mod launch_time;
mod refused;
mod region_read;
mod run_command;
mod wait;

pub use cache::{
    CacheRead, InstanceIdCache, cache_bytes, cache_unreadable, instance_id, instance_id_from_stack,
    parse_cache, read_cache,
};
pub use clock::{Clock, SystemClock};
pub use failure::failure_line;
pub use gate::{AlwaysStart, StartGate};
pub use guard::{
    Described, DescribedState, HORIZON_COMMENT, Horizon, HorizonRead, describe_hosts,
    describe_hosts_with, read_horizon, send_horizon, send_horizon_on, stop_host,
};
pub use launch_time::{nanos_since_epoch, parse as parse_aws_time};
pub use refused::{
    is_refused_check, refused_at_send, refused_cause, refused_check, refused_gpu, refused_horizon,
    refused_in_result, through, unsent_check, unsent_gpu, unsent_horizon,
};
pub use region_read::{ById, instance_information_by_id, instances_by_id, volumes_by_id};
pub use run_command::parameters as run_command_parameters;
pub use run_command::parameters_within as run_command_parameters_within;
pub use wait::{BootVolume, PATCH_COMMENT, start_and_wait_for, start_and_wait_for_on, would_start};

use agentspace_operator_api::{Aws, Failure, HostPlatform, Say};

#[cfg(doc)]
use agentspace_operator_api::Mode;

/// `up`'s steps 1 and 2 (operator.md, up): reads the instance ID from the cache, or from the
/// output of `stack`, the host's stack, when the cache counts as missing,
/// writing the cache then; then starts the box
/// and waits for it, ending with `Ready: <id>` (the caller's `The host is ready.` in caller mode).
///
/// Returns the instance ID once the box is ready. Every failure ends the step at once, with
/// nothing after it run.
///
/// It is `linux/arm64`'s: [`start_and_wait_on`] with `agentspace_platforms::LINUX_ARM64`.
///
/// `alias` is the host's operator alias, `agentspace-host.<project>`, which the deadline's message
/// names (operator.md, Starting a host and waiting for it, "At the deadline"; D144 C1).
///
/// `gate` is asked whether the host may be started, before the wait for a `stopping` host and
/// before each `start-instances`. Its refusal ends the step with nothing started (D172 K1).
///
/// `region` is the host's region, its record's (`agentspace_hosts::Host::region`), which every AWS
/// call of the step names (D183 R2).
#[expect(
    clippy::too_many_arguments,
    reason = "A test stands in for five of them, and the other three name one host. No struct holds either set"
)]
pub fn start_and_wait(
    aws: &dyn Aws,
    region: &str,
    say: &dyn Say,
    clock: &dyn Clock,
    cache: &dyn InstanceIdCache,
    stack: &str,
    alias: &str,
    gate: &dyn StartGate,
) -> Result<String, Failure> {
    start_and_wait_on(
        aws,
        region,
        say,
        clock,
        cache,
        stack,
        alias,
        &agentspace_platforms::LINUX_ARM64,
        gate,
    )
}

/// [`start_and_wait`] for a host of `platform` (operator.md, The platform seam): its patch check
/// sends [`HostPlatform::patch_check_command`] through [`HostPlatform::ssm_document`], and its
/// phase message and deadline are worded with [`HostPlatform::patch_messages`]. On both Linux
/// platforms every call and line is [`start_and_wait`]'s, byte for byte (`--parameters
/// commands=<question>`); on a platform whose document is not `AWS-RunShellScript`, such as
/// `AWS-RunPowerShellScript`, the parameters are the JSON value `{"commands":["<question>"]}`,
/// never the shorthand (pins P17 and P18 of v0.12-T02). A platform whose patch check fails ends
/// the step with that failure before any call, the instance ID's read included.
///
/// `alias` is the host's operator alias, `agentspace-host.<project>`, or
/// `agentspace-host.<project>.<os>-<arch>` off `linux/arm64`, which the deadline's message names
/// (operator.md, Starting a host and waiting for it, "At the deadline"; D144 C1). It is never the
/// lease alias a connection was made through. `gate` is asked before each start, as in
/// [`start_and_wait`].
#[expect(
    clippy::too_many_arguments,
    reason = "What `start_and_wait` takes, in its order, and the platform whose patch check is asked"
)]
pub fn start_and_wait_on(
    aws: &dyn Aws,
    region: &str,
    say: &dyn Say,
    clock: &dyn Clock,
    cache: &dyn InstanceIdCache,
    stack: &str,
    alias: &str,
    platform: &dyn HostPlatform,
    gate: &dyn StartGate,
) -> Result<String, Failure> {
    start_and_wait_known_ready_on(
        aws, region, say, clock, cache, stack, alias, platform, gate, None,
    )
}

/// [`start_and_wait_on`] for a caller that sends the host nothing after it, so that nothing of the
/// host's own would be missed: a provisioning run's quick start (operator.md, The quick start; #0672).
/// **Three answers in a row of the patch check that are none of its own fail the step**, where
/// [`start_and_wait_on`] takes the first for ready. One alone can be a sound host's that restarts. On Windows that check runs under PowerShell 7, as the idle check, the patch run
/// and the board's ports do, so a host whose PowerShell 7 is gone gives none. A check that AWS refused
/// counts as ready here too. A host that has been running for 20 minutes is not asked.
#[expect(
    clippy::too_many_arguments,
    reason = "What `start_and_wait_on` takes, in its order"
)]
pub fn start_and_wait_answered_on(
    aws: &dyn Aws,
    region: &str,
    say: &dyn Say,
    clock: &dyn Clock,
    cache: &dyn InstanceIdCache,
    stack: &str,
    alias: &str,
    platform: &dyn HostPlatform,
    gate: &dyn StartGate,
) -> Result<String, Failure> {
    let mut check = wait::PatchCheck::of(platform)?;
    check.own_answers_alone = true;
    let id = instance_id(aws, region, cache, stack)?;
    wait::start_and_wait_with(aws, region, say, clock, &id, alias, &check, gate, None)?;
    Ok(id)
}

/// [`start_and_wait_on`] with the instance a nested `up` was told is ready (operator.md, Starting a
/// host and waiting for it, step 2; D171 G7, D172 K13).
///
/// `known_ready` is the instance that the command which started this program has itself started and
/// waited for, or `None`. **For that instance alone, and only when the state this step has just read
/// is `running`, the step makes no launch-time read and no wait**, and prints `Ready: <id>` as
/// always. Any other instance or state goes exactly as [`start_and_wait_on`], `gate`'s questions
/// included. An empty ID MUST be passed as `None`.
///
/// **A caller MUST pass one only when it is nested** (`AGENTSPACE_NESTED`), since only then was the
/// value given by the command that made the wait.
#[expect(
    clippy::too_many_arguments,
    reason = "What `start_and_wait_on` takes, in its order, and the instance that needs no wait"
)]
pub fn start_and_wait_known_ready_on(
    aws: &dyn Aws,
    region: &str,
    say: &dyn Say,
    clock: &dyn Clock,
    cache: &dyn InstanceIdCache,
    stack: &str,
    alias: &str,
    platform: &dyn HostPlatform,
    gate: &dyn StartGate,
    known_ready: Option<&str>,
) -> Result<String, Failure> {
    // The platform's patch check is read first: a row that fails ends the step before any call.
    let check = wait::PatchCheck::of(platform)?;
    let id = instance_id(aws, region, cache, stack)?;
    wait::start_and_wait_with(
        aws,
        region,
        say,
        clock,
        &id,
        alias,
        &check,
        gate,
        known_ready,
    )?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::path::Path;

    use agentspace_operator_api::{AwsError, Call, CallerLine, Mode};

    use super::*;
    use crate::run_command::fake::{self, TestPlatform};

    /// An AWS CLI that records each call and refuses it.
    #[derive(Default)]
    struct Refusing(RefCell<Vec<String>>);

    impl Aws for Refusing {
        fn call(&self, call: &Call) -> Result<serde_json::Value, AwsError> {
            self.0
                .borrow_mut()
                .push(format!("{} {}", call.service, call.operation));
            Err(AwsError::Failed("refused by the test".to_string()))
        }
    }

    /// A cache that counts its reads and writes, and is missing.
    #[derive(Default)]
    struct Counted(Cell<usize>);

    impl InstanceIdCache for Counted {
        fn path(&self) -> &Path {
            Path::new("instance-id.json")
        }
        fn read(&self) -> CacheRead {
            self.0.set(self.0.get() + 1);
            CacheRead::Missing
        }
        fn write(&self, _: &[u8]) -> Result<(), Failure> {
            self.0.set(self.0.get() + 1);
            Ok(())
        }
    }

    /// Records every line.
    #[derive(Default)]
    struct Lines(RefCell<Vec<String>>);

    impl Say for Lines {
        fn mode(&self) -> Mode {
            Mode::Person
        }
        fn progress(&self, person: &str, _: Option<CallerLine>) {
            self.0.borrow_mut().push(person.to_string());
        }
        fn warning(&self, person: &str) {
            self.0.borrow_mut().push(person.to_string());
        }
        fn detail(&self, text: &str) {
            self.0.borrow_mut().push(text.to_string());
        }
    }

    /// A platform whose patch check fails ends `start_and_wait_on` with that failure before the
    /// cache is read or any call is made; a platform whose check succeeds goes on to read the
    /// cache and the stack, which this test's AWS refuses.
    #[test]
    fn a_failed_patch_check_ends_start_and_wait_on_before_the_cache_or_any_call() {
        let (aws, cache, say) = (Refusing::default(), Counted::default(), Lines::default());
        let clock = SystemClock::new();
        let failing = TestPlatform {
            document: "AWS-RunPowerShellScript",
            fails: true,
        };
        let failure = start_and_wait_on(
            &aws,
            agentspace_operator_api::DEFAULT_REGION,
            &say,
            &clock,
            &cache,
            "agentspace-host-swimcoach",
            "agentspace-host.swimcoach.windows-amd64",
            &failing,
            &AlwaysStart,
        )
        .unwrap_err();
        assert_eq!(failure.message, fake::FAILED);
        assert_eq!(cache.0.get(), 0);
        assert!(aws.0.borrow().is_empty());
        assert!(say.0.borrow().is_empty());

        let failure = start_and_wait_on(
            &aws,
            agentspace_operator_api::DEFAULT_REGION,
            &say,
            &clock,
            &cache,
            "agentspace-host-swimcoach",
            "agentspace-host.swimcoach.windows-amd64",
            &TestPlatform::powershell(),
            &AlwaysStart,
        )
        .unwrap_err();
        assert_ne!(failure.message, fake::FAILED);
        assert!(cache.0.get() > 0);
        assert!(!aws.0.borrow().is_empty());
    }

    /// An AWS CLI whose one instance is `running` and launched a moment before the real clock, and
    /// which refuses every other call.
    #[derive(Default)]
    struct YoungAndRunning(RefCell<Vec<String>>);

    const ID: &str = "i-0123456789abcdef0";

    impl Aws for YoungAndRunning {
        fn call(&self, call: &Call) -> Result<serde_json::Value, AwsError> {
            self.0
                .borrow_mut()
                .push(format!("{} {}", call.service, call.operation));
            match call.operation {
                "describe-instances" => Ok(serde_json::json!({"Reservations":[{"Instances":[{
                    "State": {"Name": "running"}, "LaunchTime": "9999-01-01T00:00:00Z"}]}]})),
                _ => Err(AwsError::Failed("refused by the test".to_string())),
            }
        }
    }

    /// A cache that holds [`ID`].
    struct Held;

    impl InstanceIdCache for Held {
        fn path(&self) -> &Path {
            Path::new("instance-id.json")
        }
        fn read(&self) -> CacheRead {
            CacheRead::Bytes(cache_bytes(ID))
        }
        fn write(&self, _: &[u8]) -> Result<(), Failure> {
            panic!("The cache is not written")
        }
    }

    /// The new entry point hands its instance to the step, and `start_and_wait_on` hands none.
    #[test]
    fn the_known_instance_reaches_the_step_and_start_and_wait_on_gives_none() {
        let run = |known: Option<Option<&str>>| {
            let (aws, say, clock) = (
                YoungAndRunning::default(),
                Lines::default(),
                SystemClock::new(),
            );
            let platform = &agentspace_platforms::LINUX_ARM64;
            let (stack, alias) = ("agentspace-host-swimcoach", "agentspace-host.swimcoach");
            let result = match known {
                Some(known) => start_and_wait_known_ready_on(
                    &aws,
                    agentspace_operator_api::DEFAULT_REGION,
                    &say,
                    &clock,
                    &Held,
                    stack,
                    alias,
                    platform,
                    &AlwaysStart,
                    known,
                ),
                None => start_and_wait_on(
                    &aws,
                    agentspace_operator_api::DEFAULT_REGION,
                    &say,
                    &clock,
                    &Held,
                    stack,
                    alias,
                    platform,
                    &AlwaysStart,
                ),
            };
            (result.is_ok(), aws.0.into_inner())
        };
        assert_eq!(
            run(Some(Some(ID))),
            (true, vec!["ec2 describe-instances".to_string()])
        );
        // Told nothing, the young host is waited for, and this test's AWS refuses the wait's call.
        for (ok, calls) in [run(Some(None)), run(None)] {
            assert!(!ok);
            assert_eq!(calls.len(), 3, "{calls:?}");
            assert_eq!(calls[2], "ssm describe-instance-information");
        }
    }
}
