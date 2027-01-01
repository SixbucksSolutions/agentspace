//! `deploy`'s stack steps (docs/operator.md, deploy, steps 1 to 5; The stack; Calls by command):
//! a host's, with its existence check, its creation parameters and its update with every previous
//! value.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **No host is sized by `stack-parameters.json`** (P13; D55, D67, D71; pin P6): a stack
//!   `deploy` creates takes only `SubnetId` and `VpcId` from the file, and a stack it updates is
//!   passed no parameter at all, so every one keeps its previous value, but `InstanceType` when a
//!   type is given. The file's `InstanceType` is never read, and `InstanceType=<type>` is passed
//!   only when `-InstanceType` or a provisioning run's deploy step gives one (pin P32).
//! - **`CaPublicKey` MUST carry the CA's public key without its comment** (P8): the comment holds
//!   the computer's name, and a stack parameter is kept and shown by CloudFormation.
//! - **Only a provisioning run clears an earlier creation's empty stack** (D257 F11). It checks
//!   the name again after removal, as it does for another zone after its own failure (D206 W7).
//!   It MUST NOT deploy into a stack that replaced the one removed.
//! - **A deploy that passes `InstanceType` MUST remove the record's `instance_type` under
//!   `hosts.lock` before `cloudformation deploy` runs** (step 4; P11), so a killed or failed
//!   deploy leaves no type that the host might not have.
//! - **The instance ID and the instance type are removed from the host's record in one write
//!   before the deploy's output is read. Only the machine supplies the recorded type** (D261 G11)
//!   (step 5; P11, P23, P30), each under `hosts.lock`. A read-back that fails or is malformed
//!   leaves no type; a stack with no usable `InstanceType` parameter fails the deploy (P22).
//!   `deploy` never sets a `state`.
//! - **A stack this deploy creates is given what its region shares, when there is a usable
//!   `agentspace-shared`** (D244 B1; [`mod@crate::shared`]): one read of it in the region the stack is
//!   made in, after the image's and before the first record write, then both its parameters or
//!   neither. **A stack it updates MUST NOT be given either, and no read is made for it**, so a host
//!   keeps the role and the group it has.
//! - **An update given a GPU type is refused before anything is changed when the host's zone does not
//!   offer it** (D206 G6; [`zone::host_zone_offers`]).
//! - **Every call about a host names its region** (D183 R1, R2, R7): the existence check the
//!   record's ([`Host::region`]); an update every later call the record's too; a creation every
//!   later call the current region, `regions.json`'s `current` ([`creation_regions`]), which step 4's
//!   record write puts in the record before `cloudformation deploy`, so a failed creation leaves it
//!   there and the next existence check looks where the stack was made.
//! - **A provisioning run goes on with the rollback of a stack in `UPDATE_ROLLBACK_FAILED`, once a run**
//!   ([`go_on_with_rollback`]; D252 A7), before anything else of the deploy. **`--resources-to-skip` and
//!   `--force-rollback` MUST NOT be passed**: the stack then no longer says what the host is, and AWS warns
//!   that it can be lost by it. A person's `deploy` makes no such call.
//! - **A provisioning run's update looks at the host's machine while it waits** ([`mod@crate::machine_look`];
//!   D252 A6). A creation, and a person's `deploy`, make no look.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use agentspace_ca::CaEnv;
use agentspace_hosts::{Host, HostKey, Hosts, HostsLock, SetupCause};
use agentspace_operator_api::{
    Aws, AwsError, Call, Context, DEFAULT_REGION, Failure, HostPlatform, Output, ROLE_NOT_TAKEN,
    SIGN_IN_MESSAGE, Say,
};
use agentspace_state::{Regions, RegionsFailure, read_regions, regions_path};
use serde_json::Value;

use crate::capacity::NotRemoved;
use crate::files::{self, Places};
use crate::machine_look::{RunWatch, Wait};
use crate::provision::stack_field;
use crate::zone::{self, Creation, Place};
use crate::{
    Seams, capacity, deploy_events, read_public_key, registry, shared, stack_refusal, step_failed,
    text,
};

/// The status of a stack whose update failed and whose rollback failed too.
const STUCK: &str = "UPDATE_ROLLBACK_FAILED";

/// The pause between two reads of a stack whose rollback goes on, and how long it may take.
const ROLLBACK_READ_EVERY: Duration = Duration::from_secs(10);
const ROLLBACK_LIMIT: Duration = Duration::from_secs(60 * 60);
/// How long [`STUCK`] can still be what the stack was before the call.
const OLD_STATUS_FOR: Duration = Duration::from_secs(60);
/// How many reads in a row may fail before the wait ends.
const READS_FAILED: u32 = 5;

/// What the existence check found (operator.md, deploy).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Existence {
    /// No stack, or `REVIEW_IN_PROGRESS`: create it with the creation parameters.
    Create,
    /// A state an update can start from: update it with every previous value.
    Update,
}

/// One `cloudformation deploy` of a host's stack: what it is given, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Attempt {
    pub region: String,
    pub stack: String,
    /// A stack being updated or a review reused after throttling. No ID crosses a zone change.
    pub stack_id: Option<String>,
    /// The type a creation makes the host at, or the one an update passes, if any.
    pub instance_type: Option<String>,
    /// What only a creation has.
    pub creation: Option<NewStack>,
    /// `None` for no `--parameter-overrides` at all.
    pub overrides: Option<Vec<String>>,
    /// The host's instance as its record named it before the deploy, which a run's update looks at.
    pub machine: Option<String>,
}

impl Attempt {
    /// Moves a creation on to the next of its places, everything else it is given unchanged (D206 W7).
    /// Whether there was one.
    pub(crate) fn go_on(&mut self, reason: &str) -> bool {
        let Some(creation) = self.creation.as_mut().filter(|c| !c.others.is_empty()) else {
            return false;
        };
        self.stack_id = None;
        zone::prefer_available(&mut creation.others, reason);
        let next = creation.others.remove(0);
        creation.zone = next.zone;
        for parameter in self.overrides.iter_mut().flatten() {
            if parameter.starts_with("SubnetId=") {
                *parameter = format!("SubnetId={}", next.subnet);
            }
        }
        true
    }
}

/// What a creation knows of its stack before `cloudformation deploy` is called.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewStack {
    /// The zone it goes in, when it is known.
    pub zone: Option<String>,
    /// The places left to try, in order, when AWS has no host free in this one (D206 W7).
    pub others: Vec<Place>,
}

/// A `cloudformation deploy` AWS refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FailedDeploy {
    /// The step's failure, and all that a person's `deploy` gives.
    pub failure: Failure,
    /// The failed call's own text, which can say that AWS refused the stack (D215 R1).
    pub text: String,
    /// The wall clock's time right before the call, which tells this operation's events from an older
    /// one's.
    pub started: SystemTime,
    pub attempt: Attempt,
}

/// The home folder made full, as every path of the registry is built from it.
pub(crate) fn full_home(ctx: &Context) -> PathBuf {
    std::path::absolute(&ctx.home).unwrap_or_else(|_| ctx.home.clone())
}

/// Reads the host registry without its lock, failing with the registry's own message.
pub(crate) fn read_hosts(home: &Path) -> Result<Hosts, Failure> {
    registry::read(home)
}

/// Writes the registry under `held`, failing with `agentspace: Cannot write <path>: <why>.`
pub(crate) fn write_hosts(home: &Path, hosts: &Hosts, held: &HostsLock) -> Result<(), Failure> {
    agentspace_hosts::write(home, hosts, held).map_err(|e| registry::change_failure(home, &e))
}

/// Changes the host `key`'s record under `hosts.lock`, held from before the read the change starts
/// from until after the file is replaced. `change` returns whether it changed anything; nothing
/// is written when it did not. A host with no record fails with the "has no host" message.
pub(crate) fn change_record(
    home: &Path,
    key: &HostKey,
    change: impl FnOnce(&mut Host) -> bool,
) -> Result<(), Failure> {
    let held = registry::lock(home)?;
    let mut hosts = read_hosts(home)?;
    let record = hosts
        .hosts
        .iter_mut()
        .find(|h| h.is_for(key))
        .ok_or_else(|| registry::no_host_keyed(key))?;
    if change(record) {
        write_hosts(home, &hosts, &held)?;
    }
    Ok(())
}

/// Step 4's first act, the deploy's first record write, under `hosts.lock`, before `cloudformation
/// deploy` and before any AWS call that changes anything, **made only when there is something to
/// remove** (D162 R1; pin P30): with an `InstanceType` to pass, the record's `instance_type` is
/// removed, whatever it held (D67's change note; pin P11), and its `full_run_at` and `fingerprint`
/// with it, in the same write (D162 Q2); with no type, the two members alone are removed, and only
/// when `holds_full_run`, the record the existence check read holding either of them. That read
/// holds, since only a run adds them, and a run holds the same `provision.lock` as a deploy does.
/// **Without a type and with neither member, no lock is taken and nothing is written**,
/// as before v1.06, so a person's `deploy` that asks for no change waits on no `hosts.lock` before
/// `cloudformation deploy`, and keeps the type until its own read-back (pin P30). A record that
/// holds none of them is left as it is, and a host with no record fails (D128). A lock not taken,
/// or a write that fails, fails the step with the registry's message, before `cloudformation
/// deploy`.
///
/// **From v1.11, `region` is `Some` for a creation whose record does not already name the current
/// region** (D183 R1, R7): `Some(None)` for us-east-2, which a record names by having no `region`,
/// and `Some(Some(r))` for any other. The record's `region` is then set in this same write, with
/// the removals above, so a creation that fails leaves the region in the record.
fn remove_before_deploy(
    home: &Path,
    key: &HostKey,
    instance_type: Option<&str>,
    holds_full_run: bool,
    region: Option<Option<&str>>,
) -> Result<(), Failure> {
    if let Some(region) = region {
        return change_record(home, key, |h| {
            let before = h.clone();
            h.region = region.map(str::to_string);
            h.full_run_at = None;
            h.fingerprint = None;
            if instance_type.is_some() {
                h.instance_type = None;
            }
            *h != before
        });
    }
    if instance_type.is_some() || holds_full_run {
        registry::remove_full_run_keyed(home, key, instance_type.is_some())?;
    }
    Ok(())
}

/// [`host_stack_keyed`] for `project`'s `linux/arm64` host, which passes `linux/arm64`'s image when
/// it creates the stack (D111) and no other platform parameter.
#[cfg(test)]
pub(crate) fn host_stack(
    ctx: &Context,
    ca_env: &CaEnv,
    project: &str,
    instance_type: Option<&str>,
    say: &dyn Say,
    aws: &dyn Aws,
    seams: &Seams,
) -> Result<String, Failure> {
    host_stack_keyed(
        ctx,
        ca_env,
        &HostKey::linux_arm64(project),
        &agentspace_platforms::LINUX_ARM64,
        instance_type,
        say,
        aws,
        seams,
    )
}

/// A host's existence check and steps 1 to 5 (operator.md, deploy), for the host `key`, on
/// `platform`, its seam. `instance_type` is `-InstanceType`'s value, or a
/// provisioning run's. Returns the instance ID. It is [`host_stack_creating`] with a creation
/// that finds no zone failing with [`NoZone::failure`](crate::zone::NoZone::failure)'s message, and an
/// update its host's zone cannot take with
/// [`HostZone::failure`](crate::zone::HostZone::failure)'s, as a person's `deploy` fails.
///
/// **A stack it creates on a platform whose seam names an image parameter** reads the image with
/// one `ssm get-parameter` after the CA check and before any call that changes anything, and
/// passes `ImageId=<image>` after `CaPublicKey`, then the platform's other creation parameters in
/// order, then `InstanceType=<type>` last: `-InstanceType`'s, or the platform's new stack type
/// (step 3; pins P41 and P43 of v0.12-T01). **A stack it updates is given none of them.** Every
/// platform's seam names an image parameter, `linux/arm64`'s included (D111), so every stack it
/// creates is given `ImageId`.
///
/// **The existence check, and every call of a stack it updates, are made in the host's region**,
/// its record's (D183 R2), and the `ROLLBACK_COMPLETE` message names it. A stack it creates is made
/// in [`DEFAULT_REGION`], its image read there too, and
/// the progress line names the region the deploy acts in.
#[expect(
    clippy::too_many_arguments,
    reason = "Three say which host and of what kind, and a test stands in for the rest. No struct holds either set"
)]
pub(crate) fn host_stack_keyed(
    ctx: &Context,
    ca_env: &CaEnv,
    key: &HostKey,
    platform: &dyn HostPlatform,
    instance_type: Option<&str>,
    say: &dyn Say,
    aws: &dyn Aws,
    seams: &Seams,
) -> Result<String, Failure> {
    let deployed = host_stack_creating(
        ctx,
        ca_env,
        key,
        platform,
        instance_type,
        say,
        &|_| {},
        aws,
        seams,
        None,
    )
    .map_err(Creation::into_failure)?;
    // The host's name in the EC2 console, whose failure warns and fails nothing (D210 Y4).
    let _ = crate::console::name_host(ctx, &crate::PROCESS_ENV, key, say, aws);
    Ok(deployed.id)
}

/// The stack names the machine and the type it intends. Only EC2 tells what the machine is.
#[derive(Debug)]
pub(crate) struct Deployed {
    pub(crate) id: String,
    pub(crate) stack_type: String,
}

/// [`host_stack_keyed`], whose creation that finds no zone of the region to put the host in (D183
/// Z2) is told apart from every other failure, as [`Creation::NoZone`], before any call that
/// changes anything, so a provisioning run can answer its leases `unsatisfiable`. **A failed
/// `cloudformation deploy` call is [`Creation::Deploy`]**, with what it was given, so the run can read
/// AWS's reason (D193 X6) and try a creation in another zone ([`Attempt::go_on`], [`make`]; D206 W7).
/// Every other failure is [`Creation::Failed`]. Neither changes a message or an exit.
///
/// **From v1.15 an update given a GPU type first asks whether the host's zone offers it**
/// ([`zone::host_zone_offers`]; D206 G6), after the existence check and before anything is changed,
/// and one whose zone does not is [`Creation::HostZone`], told apart as a creation with no zone is.
/// An update given a plain type, or none, makes neither read.
///
/// **A stack it creates takes its subnet and VPC from [`zone::creation_placement`]** (step 2; D183
/// Z1 to Z3): with no network listed for the current region, `stack-parameters.json`'s, read and
/// checked at the same point and in the same way as before v1.11, with no zone read made.
///
/// **The existence check names the record's region** ([`Host::region`]). An update's later calls
/// name it too; a creation's name the current region, read by [`creation_regions`] right after the
/// existence check and before step 1, the CA check and the image read (D183 R7). A creation checks
/// for boot snapshots in both regions (D268 J12). A run then clears a leftover creation in the
/// recorded region only if empty (D257 F11).
///
/// **`unshared` is given the line that says why a stack it creates makes its own role and group**, beside
/// `say`: a provisioning run's log holds no progress line, and a run that the lease CLI starts prints to
/// nobody.
///
/// **`watch` is a provisioning run's, and `None` for a person's `deploy`.** With it a stack in
/// `UPDATE_ROLLBACK_FAILED` is gone on with first ([`go_on_with_rollback`]) and then updated, and an update
/// looks at the host's machine ([`run_deploy`]). A failure whose cause is known from either has it in
/// [`RunWatch::cause`].
#[expect(
    clippy::too_many_arguments,
    reason = "What `host_stack_keyed` takes, in its order, where the line goes that says why a stack is not shared, and what a run keeps of its deploys"
)]
pub(crate) fn host_stack_creating(
    ctx: &Context,
    ca_env: &CaEnv,
    key: &HostKey,
    platform: &dyn HostPlatform,
    instance_type: Option<&str>,
    say: &dyn Say,
    unshared: &dyn Fn(&str),
    aws: &dyn Aws,
    seams: &Seams,
    watch: Option<&RunWatch<'_>>,
) -> Result<Deployed, Creation> {
    let places = Places::new(ctx);
    let home = full_home(ctx);
    let hosts = read_hosts(&home)?;
    let record = agentspace_hosts::host_for_keyed(&hosts, key)
        .ok_or_else(|| registry::no_host_keyed(key))?;
    let stack = record.stack.clone();
    // Whether the record holds a full run's members, which this deploy then removes (D162 R1).
    let holds_full_run = record.full_run_at.is_some() || record.fingerprint.is_some();
    let machine = record.instance_id.clone();

    // The existence check.
    let found = read_stack(aws, record.region(), &stack)?;
    let existing = match (found.as_ref(), watch) {
        (Some(prior), Some(_))
            if matches!(
                prior.status.as_str(),
                "ROLLBACK_COMPLETE" | "REVIEW_IN_PROGRESS"
            ) =>
        {
            Existence::Create
        }
        (None, _) => Existence::Create,
        (Some(prior), Some(watch)) if prior.status == STUCK => {
            let at = StuckStack {
                region: record.region(),
                stack: &stack,
                machine: machine.as_deref(),
            };
            go_on_with_rollback(watch, &at, say, aws, seams)?;
            Existence::Update
        }
        (Some(prior), watch) => {
            let status = prior.status.as_str();
            if let Some(watch) = watch
                && status.starts_with("UPDATE_")
                && status.ends_with("_IN_PROGRESS")
            {
                watch.keep_the_last_cause();
            }
            decide(status, record.region(), &stack, &registry::host_flags(key))?
        }
    };
    // An update acts in the host's own region; a stack this deploy creates is made in the current
    // region, read with its network from regions.json (D183 R1 to R3, R7). An update reads no such
    // file.
    let regions = match existing {
        Existence::Create => {
            // A creation can change regions. Check both before even removing an empty
            // stack. The host lock covers every later attempt in the same region (J12).
            check_boot_snapshots(aws, key, record.region(), watch)?;
            let regions = creation_regions(&places)?;
            if regions.current != record.region() {
                check_boot_snapshots(aws, key, &regions.current, watch)?;
            }
            if let (Some(prior), Some(watch)) = (&found, watch) {
                check_leftover(aws, watch, record.region(), &stack, prior, false)?;
                // A replacement under the same name is never ours.
                if stack_status(aws, record.region(), &stack)?.is_some() {
                    return Err(left(
                        watch,
                        &stack,
                        NotRemoved::Unsafe(
                            "A stack of that name was made since the last try.".into(),
                        ),
                    )
                    .into());
                }
            }
            regions
        }
        Existence::Update => Regions::default(),
    };
    let region = match existing {
        Existence::Create => regions.current.as_str(),
        Existence::Update => record.region(),
    };
    let (overrides, made_at, creation) = match existing {
        Existence::Create => {
            // Steps 1 and 2.
            let public_key = read_public_key(&places)?;
            // Step 2's subnet and VPC (D183 Z1 to Z3): the current region's chosen zone's, or,
            // with no network listed for it, stack-parameters.json's, with no zone read made.
            let size = zone::size_asked(instance_type, platform.new_stack_instance_type());
            let network = regions.network(region).map(|n| {
                let subnets: Vec<(&str, &str)> = n
                    .subnets
                    .iter()
                    .map(|s| (s.zone.as_str(), s.subnet.as_str()))
                    .collect();
                (n.vpc.as_str(), subnets)
            });
            let (mut places_to_try, vpc) = zone::creation_placement(
                aws,
                region,
                network
                    .as_ref()
                    .map(|(vpc, subnets)| (*vpc, subnets.as_slice())),
                platform.platform(),
                size,
                &places.stack_parameters(),
            )?;
            if let Some(watch) = watch {
                let full = watch.last_full_zones(size);
                places_to_try.sort_by_key(|p| p.zone.as_ref().is_some_and(|z| full.contains(z)));
            }
            // `creation_placement` answers at least one.
            let Place { zone, subnet } = places_to_try.remove(0);
            // Step 3: the CA check, then its public key without its comment.
            (seams.ca_check)(ctx, ca_env)?;
            let ca_key = ca_key_for_stack(&places.ca_public_key())?;
            // Then, for a platform whose seam names one, the image, read once, now (pin P43).
            let image = match platform.image_parameter() {
                Some(parameter) => Some(read_image(aws, region, parameter)?),
                None => None,
            };
            let mut overrides = vec![
                format!("SshPublicKey={public_key}"),
                format!("SubnetId={subnet}"),
                format!("VpcId={vpc}"),
                format!("HostName={stack}"),
                format!("CaPublicKey={ca_key}"),
            ];
            if let Some(image) = image {
                overrides.push(format!("ImageId={image}"));
            }
            overrides.extend(
                platform
                    .new_stack_extra_parameters()
                    .iter()
                    .map(|p| p.to_string()),
            );
            // What the region's new hosts share, or the one line that says why this one does not.
            match shared::for_a_new_host(aws, region, &vpc)? {
                Ok(shared) => overrides.extend(shared.overrides(platform.platform())),
                Err(reason) => {
                    let line = reason.line(region);
                    say.progress(&line, None);
                    unshared(&line);
                }
            }
            // `InstanceType` last: `-InstanceType`'s, or the platform's type for a new stack.
            if let Some(t) = instance_type.or(platform.new_stack_instance_type()) {
                overrides.push(format!("InstanceType={t}"));
            }
            let creation = NewStack {
                zone,
                others: places_to_try,
            };
            (Some(overrides), Some(size), Some(creation))
        }
        Existence::Update => {
            if let Some(t) = instance_type
                && agentspace_driver_ec2::needs_zone_check(&key.platform, t)
            {
                zone::host_zone_offers(aws, region, &stack, t)?;
            }
            let overrides = instance_type.map(|t| vec![format!("InstanceType={t}")]);
            (overrides, instance_type, None)
        }
    };

    // Step 4: the type's and the full run's removal, when there is one to make, with a creation's
    // region when the record does not already name it (D183 R1, R7), then the deploy.
    let member = (region != DEFAULT_REGION).then_some(region);
    let writes_region =
        (existing == Existence::Create && record.region.as_deref() != member).then_some(member);
    remove_before_deploy(&home, key, instance_type, holds_full_run, writes_region)?;
    let stack_id = match existing {
        Existence::Create => None,
        Existence::Update => found.and_then(|s| s.id.ok()),
    };
    let attempt = Attempt {
        region: region.to_string(),
        stack_id,
        stack,
        instance_type: made_at.map(str::to_string),
        creation,
        overrides,
        machine,
    };
    make(ctx, key, attempt, say, aws, seams, watch)
}

/// A missing stack is no proof that the old host had nothing to keep. A snapshot
/// or an uncertain inventory leaves a lease pending with the same cause as a failed return.
fn check_boot_snapshots(
    aws: &dyn Aws,
    key: &HostKey,
    region: &str,
    watch: Option<&RunWatch<'_>>,
) -> Result<(), Failure> {
    let aws = &crate::boot_return::Lookup(aws);
    let failure = match crate::boot_disk::has_snapshot(aws, key, region) {
        Ok(false) => return Ok(()),
        Ok(true) => step_failed("agentspace: The host has a boot snapshot. No new stack was made."),
        Err(failure) => failure,
    };
    if let Some(watch) = watch {
        watch.set_cause(SetupCause::BootDisk);
    }
    Err(failure)
}

/// A prior stack that cannot be cleared or reused. Read errors stay retryable. Evidence of
/// something left in the stack asks the keeper to look (D257 F11).
fn left(watch: &RunWatch<'_>, stack: &str, problem: NotRemoved) -> Failure {
    let field = stack_field(stack);
    let why = match problem {
        NotRemoved::Unremoved(why) => {
            watch.log("unremoved", Some(&field), Some(&why));
            if stack_refusal::is_stack_refusal(&why) {
                watch.log("refused", Some(&field), None);
                watch.set_cause(SetupCause::StackRefused);
                return stack_refusal::refused(stack, &why);
            }
            return step_failed(&format!(
                "agentspace: Stack '{stack}' was not seen removed: {why}"
            ));
        }
        NotRemoved::Unsafe(why) => {
            watch.set_cause(SetupCause::StackStuck);
            why
        }
        NotRemoved::Kept(why) => why,
    };
    watch.log("kept", Some(&field), Some(&why));
    step_failed(&format!("agentspace: Left stack '{stack}' as it is: {why}"))
}

fn check_leftover(
    aws: &dyn Aws,
    watch: &RunWatch<'_>,
    region: &str,
    stack: &str,
    prior: &StackRead,
    reuse_review: bool,
) -> Result<(), Failure> {
    capacity::check_leftover(
        aws,
        region,
        stack,
        prior
            .id
            .as_deref()
            .map_err(|e| left(watch, stack, e.clone()))?,
        &prior.status,
        reuse_review,
    )
    .map_err(|problem| left(watch, stack, problem))?;
    if !reuse_review {
        watch.log("removed", Some(&stack_field(stack)), None);
    }
    Ok(())
}

/// A CloudFormation throttling error from the deploy CLI. No raw CLI text goes to the log.
pub(crate) fn throttled(text: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| {
            matches!(
                word,
                "Throttling"
                    | "ThrottlingException"
                    | "RequestLimitExceeded"
                    | "TooManyRequestsException"
            )
        })
        || text.contains("Rate exceeded")
}

/// A throttled CLI can have failed before or after it asked AWS to make the change. Space out
/// retries by host and then check again. A creation can start only from absence or its empty
/// review. An update can retry only against the same stack, in a state it can update.
pub(crate) fn after_throttle(
    attempt: &mut Attempt,
    aws: &dyn Aws,
    watch: &RunWatch<'_>,
    seams: &Seams,
    started: SystemTime,
    text: &str,
) -> Result<(), Failure> {
    let stack = attempt.stack.as_str();
    let region = attempt.region.as_str();
    let delay = 1000 + RandomState::new().hash_one(stack) % 2000;
    seams.clock.sleep(Duration::from_millis(delay));
    let now = read_stack(aws, region, stack)?;
    match (attempt.creation.is_some(), now) {
        (true, None) => Ok(()),
        (true, Some(prior)) if prior.status == "REVIEW_IN_PROGRESS" => {
            // A throttle before change-set creation cannot have left a review. An older
            // review or one with no timestamp is no evidence of this try's ownership.
            if !text.contains("DescribeChangeSet")
                || prior
                    .created
                    .is_none_or(|at| at < agentspace_box::nanos_since_epoch(started))
            {
                return Err(left(
                    watch,
                    stack,
                    NotRemoved::Kept("The review could not be tied to this deploy.".into()),
                ));
            }
            check_leftover(aws, watch, region, stack, &prior, true)?;
            attempt.stack_id = prior.id.ok();
            Ok(())
        }
        (false, Some(prior))
            if prior.id.is_ok()
                && prior.id.as_ref().ok() == attempt.stack_id.as_ref()
                && updatable(&prior.status) =>
        {
            Ok(())
        }
        _ => Err(step_failed(
            "agentspace: AWS answered too many calls and the stack changed. The deploy was not repeated.",
        )),
    }
}

/// Step 4's `cloudformation deploy` of `attempt`, and step 5 after it. A provisioning run calls it for
/// each zone after the first, once it has removed the stack its last try left and has found none there.
pub(crate) fn make(
    ctx: &Context,
    key: &HostKey,
    attempt: Attempt,
    say: &dyn Say,
    aws: &dyn Aws,
    seams: &Seams,
    watch: Option<&RunWatch<'_>>,
) -> Result<Deployed, Creation> {
    let (region, stack) = (attempt.region.clone(), attempt.stack.clone());
    say.progress(&format!("Deploying stack '{stack}' in {region}..."), None);
    run_deploy(&Places::new(ctx), attempt, say, aws, seams, watch)?;
    let deployed = refresh_instance(ctx, key, &region, &stack, aws)?;
    // A run gets the type from its start step, including after a resize (D261 G11).
    let machine = if watch.is_none() {
        // A new instance can be absent from EC2's first answer. Sync still uses the ID.
        crate::machine_look::Machine::read(aws, &region, &deployed.id).ok()
    } else {
        None
    };
    // A person's successful deploy publishes both members in one write. A failed read
    // leaves the ID alone, as does a run until its start step has read EC2.
    registry::set_instance_keyed(
        &full_home(ctx),
        key,
        Some(&deployed.id),
        machine.as_ref().map(|m| m.instance_type.as_str()),
    )?;
    say.progress(&format!("Instance: {}", deployed.id), None);
    Ok(deployed)
}

/// A stack in `UPDATE_ROLLBACK_FAILED`, and the host's instance as its record names it.
struct StuckStack<'a> {
    region: &'a str,
    stack: &'a str,
    machine: Option<&'a str>,
}

/// Goes on with the rollback of the stack `at`, once a run, and waits until it is `UPDATE_ROLLBACK_COMPLETE`,
/// which an update can start from (D252 A7; operator.md, deploy, "A stack that is stuck"), with the look at the
/// host's machine as in [`run_deploy`]. A run that is ended at any point leaves AWS going on with it, and the
/// next run meets the stack as AWS then has it.
///
/// **One that fails is [`rollback_failed`]'s**, but for an expired sign-in and a program that cannot be run,
/// which are every call's.
fn go_on_with_rollback(
    watch: &RunWatch<'_>,
    at: &StuckStack<'_>,
    say: &dyn Say,
    aws: &dyn Aws,
    seams: &Seams,
) -> Result<(), Failure> {
    let &StuckStack {
        region,
        stack,
        machine,
    } = at;
    if !watch.may_continue() {
        let why = "This run has gone on with its rollback once already.";
        return Err(stuck(watch, stack, STUCK, why));
    }
    let mut look = watch.before_a_wait(aws, say, region, stack, machine, Wait::Rollback);
    let field = stack_field(stack);
    watch.log("continue", Some(&field), None);
    say.progress(
        &format!("Going on with the rollback of stack '{stack}'..."),
        None,
    );
    let called = seams.clock.utc_now();
    let asked = aws.call(&Call {
        region,
        service: "cloudformation",
        operation: "continue-update-rollback",
        args: &["--stack-name", stack],
        output: Output::Checked,
    });
    let ended = match asked {
        Ok(_) => wait_for_rollback(at, aws, seams, &mut || look.look())?,
        Err(AwsError::Failed(text)) => Rollback::Failed(STUCK.to_string(), Some(text)),
        Err(other) => return Err(Failure::from(other)),
    };
    match ended {
        Rollback::Done => {
            watch.forget_cause();
            watch.log("continued", Some(&field), None);
            Ok(())
        }
        Rollback::Failed(status, why) => Err(rollback_failed(watch, at, aws, called, &status, why)),
        Rollback::Unknown(status, why) => {
            watch.log("unended", Some(&field), Some(&why));
            Err(step_failed(&format!(
                "agentspace: Stack '{stack}' was last read as {}, and how its rollback ends is not known: {} The next run looks again.",
                printable(&status),
                sentence(&why)
            )))
        }
    }
}

/// `text` as one sentence, with its last mark.
fn sentence(text: &str) -> String {
    let text = text.strip_prefix("agentspace: ").unwrap_or(text).trim();
    format!("{}.", text.trim_end_matches('.'))
}

/// What became of a rollback that was gone on with.
enum Rollback {
    /// The stack is `UPDATE_ROLLBACK_COMPLETE`.
    Done,
    /// It did not end well: the stack's status, and the call's own text when the call failed.
    Failed(String, Option<String>),
    /// The wait for it ended first: the last status read, and why. **AWS can be going on with it**, so this MUST NOT
    /// be told as a stack that is stuck.
    Unknown(String, String),
}

/// Reads the stack `at` until its rollback has ended, with `look` after each read that says it has not. **[`STUCK`]
/// counts only once the stack was seen to change, or after [`OLD_STATUS_FOR`].** An expired sign-in fails at once.
fn wait_for_rollback(
    at: &StuckStack<'_>,
    aws: &dyn Aws,
    seams: &Seams,
    look: &mut dyn FnMut(),
) -> Result<Rollback, Failure> {
    let began = seams.clock.now();
    let (mut status, mut has_moved, mut failed) = (STUCK.to_string(), false, 0);
    loop {
        let waited = seams.clock.now().saturating_sub(began);
        match stack_status(aws, at.region, at.stack) {
            Err(f) if f.message == SIGN_IN_MESSAGE => return Err(f),
            Err(f) => {
                failed += 1;
                if failed == READS_FAILED {
                    let why = stack_refusal::without_ids(&f.message, at.stack);
                    return Ok(Rollback::Unknown(status, why));
                }
            }
            Ok(found) => {
                failed = 0;
                // Only a stack that was deleted meanwhile is not found.
                status = found.unwrap_or_else(|| "DELETE_COMPLETE".to_string());
                if status == "UPDATE_ROLLBACK_COMPLETE" {
                    return Ok(Rollback::Done);
                }
                has_moved |= status.ends_with("_IN_PROGRESS");
                let is_old = status == STUCK && !has_moved && waited < OLD_STATUS_FOR;
                if !status.ends_with("_IN_PROGRESS") && !is_old {
                    return Ok(Rollback::Failed(status, None));
                }
            }
        }
        if waited >= ROLLBACK_LIMIT {
            let why = "Its rollback did not end in 60 minutes.";
            return Ok(Rollback::Unknown(status, why.to_string()));
        }
        look();
        seams.clock.sleep(ROLLBACK_READ_EVERY);
    }
}

/// The failure of a rollback that was gone on with at `called` and did not end well, with its lines and its
/// cause: AWS refused it, it has no host free for it, which a later run can cure, or the stack is stuck, which
/// agentspace's keeper is to look at. `why` is the call's own text, when it failed. **The events are
/// not read when the role was not taken**: the call was then not made, so no event is its own.
fn rollback_failed(
    watch: &RunWatch<'_>,
    at: &StuckStack<'_>,
    aws: &dyn Aws,
    called: SystemTime,
    status: &str,
    why: Option<String>,
) -> Failure {
    let stack = at.stack;
    let was_made = !why.as_ref().is_some_and(|w| w.starts_with(ROLE_NOT_TAKEN));
    let said = was_made
        .then(|| deploy_events::rollback_reason(aws, at.region, stack, called))
        .flatten();
    let either = [why.as_deref(), said.as_deref()];
    let aws_line = |why: &str| {
        let why = stack_refusal::without_ids(why, stack);
        watch.log("aws", None, Some(&why));
    };
    let find = |is: fn(&str) -> bool| either.into_iter().flatten().find(|text| is(text));
    if let Some(refusal) = find(stack_refusal::is_stack_refusal) {
        aws_line(refusal);
        watch.log("refused", Some(&stack_field(stack)), None);
        watch.set_cause(SetupCause::StackRefused);
        return stack_refusal::refused(stack, refusal);
    }
    let known = watch.cause().filter(is_full);
    let full = find(capacity::is_no_capacity);
    if known.is_some() || full.is_some() {
        if let Some(why) = full {
            aws_line(why);
        }
        if let Some(cause) = known.or_else(|| watch.no_host_free()) {
            watch.set_cause(cause);
        }
        return step_failed(&format!(
            "agentspace: Stack '{stack}' is still {}, since AWS has no host free for it.",
            printable(status)
        ));
    }
    let reason = said.or(why);
    let reason = reason.as_deref().unwrap_or("AWS gave no reason.");
    stuck(watch, stack, status, reason)
}

/// Whether `cause` is that AWS has no host free.
fn is_full(cause: &SetupCause) -> bool {
    matches!(cause, SetupCause::NoCapacity { .. })
}

/// The failure of a stack that AWS could not free, with its line and its cause.
fn stuck(watch: &RunWatch<'_>, stack: &str, status: &str, reason: &str) -> Failure {
    let reason = stack_refusal::without_ids(reason, stack);
    watch.log("stuck", Some(&stack_field(stack)), Some(&reason));
    watch.set_cause(SetupCause::StackStuck);
    step_failed(&format!(
        "agentspace: Stack '{stack}' is stuck in {}, and AWS could not go on with its rollback. agentspace's keeper is needed: docs/operator.md, \"A stack that is stuck\".",
        printable(status)
    ))
}

/// The current region and the networks a stack `deploy` creates reads (D183 R3, R7): the laptop's
/// `regions.json` in the home `stack-parameters.json` is found in, a missing file reading as
/// current us-east-2 with no network listed. A file that cannot be read fails with
/// `agentspace: Cannot read <path>.`, one that is not valid with `agentspace: <path> is not
/// valid.`, `<path>` its full path; and **a current region other than us-east-2 with no network
/// listed is refused** with `agentspace: Region '<region>' has no network; run
/// 'agentspace-operator network -Region <region>' first.` Each fails `deploy` with exit 1, writes
/// nothing, and comes before step 1, the CA check, the image read and any call that changes
/// anything. With us-east-2 current and no network, the file's pair is used (Z3). **The refusal of a region
/// with no network is [`Creation::NoNetwork`]**, so that a provisioning run can say so (D252 A4), and each of
/// the others [`Creation::Failed`].
fn creation_regions(places: &Places) -> Result<Regions, Creation> {
    let path = || regions_path(places.home()).display().to_string();
    let regions = read_regions(places.home()).map_err(|e| match e {
        RegionsFailure::NotValid => step_failed(&format!("agentspace: {} is not valid.", path())),
        RegionsFailure::Unreadable | RegionsFailure::Unwritable(_) => {
            step_failed(&format!("agentspace: Cannot read {}.", path()))
        }
    })?;
    let current = regions.current.as_str();
    if current != DEFAULT_REGION && regions.network(current).is_none() {
        return Err(Creation::NoNetwork {
            region: current.to_string(),
            failure: step_failed(&format!(
                "agentspace: Region '{current}' has no network; run 'agentspace-operator network -Region {current}' first."
            )),
        });
    }
    Ok(regions)
}

/// Step 3's image read (operator.md, deploy, step 3; Calls by command; pins P43 and P59 of
/// v0.12-T01): one `ssm get-parameter --name <parameter>` (JSON) in `region`, the region the stack
/// is created in, since an image ID exists in one region only, whose `Parameter.Value` MUST be a
/// string of the form `^ami-[0-9a-f]{8}([0-9a-f]{9})?\z`. A failed call fails under AWS failures,
/// #0034's sign-in message first; an answer with no such value fails with `agentspace: Unexpected
/// answer from ssm get-parameter: no Parameter.Value.`, which holds no part of the answer. **The
/// image ID is never put in a message**: it reaches `cloudformation deploy`'s arguments alone. The
/// read is made in `region`, the region the stack is made in.
pub(crate) fn read_image(aws: &dyn Aws, region: &str, parameter: &str) -> Result<String, Failure> {
    let answer = aws
        .call(&Call {
            region,
            service: "ssm",
            operation: "get-parameter",
            args: &["--name", parameter],
            output: Output::Json,
        })
        .map_err(Failure::from)?;
    answer
        .pointer("/Parameter/Value")
        .and_then(Value::as_str)
        .filter(|value| is_image_id(value))
        .map(str::to_string)
        .ok_or_else(|| {
            step_failed("agentspace: Unexpected answer from ssm get-parameter: no Parameter.Value.")
        })
}

/// Whether `text` is an image ID as `deploy` takes one: `ami-`, then 8 or 17 lowercase hex digits,
/// and nothing after them, a line break included.
pub(crate) fn is_image_id(text: &str) -> bool {
    text.strip_prefix("ami-").is_some_and(|hex| {
        (hex.len() == 8 || hex.len() == 17)
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// The existence check's read: `cloudformation describe-stacks --stack-name <stack>` in `region`, the
/// host's (D183 R2), read for `Stacks[0].StackStatus` alone (operator.md, deploy; P17 and P19), or
/// `None` for no stack.
pub(crate) fn stack_status(
    aws: &dyn Aws,
    region: &str,
    stack: &str,
) -> Result<Option<String>, Failure> {
    Ok(read_stack(aws, region, stack)?.map(|s| s.status))
}

/// Only provisioning uses the ID, and only to act on an existing stack.
struct StackRead {
    status: String,
    id: Result<String, NotRemoved>,
    created: Option<i128>,
}

fn read_stack(aws: &dyn Aws, region: &str, stack: &str) -> Result<Option<StackRead>, Failure> {
    let answer = match aws.call(&Call {
        region,
        service: "cloudformation",
        operation: "describe-stacks",
        args: &["--stack-name", stack],
        output: Output::Json,
    }) {
        Ok(answer) => answer,
        Err(AwsError::Failed(text)) if text.to_lowercase().contains("does not exist") => {
            return Ok(None);
        }
        Err(e) => return Err(Failure::from(e)),
    };
    match answer
        .pointer("/Stacks/0/StackStatus")
        .and_then(Value::as_str)
    {
        Some(status) => Ok(Some(StackRead {
            status: status.to_string(),
            id: capacity::verified_id(&answer, region, stack).map(str::to_string),
            created: answer
                .pointer("/Stacks/0/CreationTime")
                .and_then(Value::as_str)
                .and_then(agentspace_box::parse_aws_time),
        })),
        None => Err(step_failed(
            "agentspace: Unexpected answer from cloudformation describe-stacks: no Stacks[0].StackStatus.",
        )),
    }
}

/// The same settled states admit an update both on the first try and after a throttle.
fn updatable(status: &str) -> bool {
    matches!(
        status,
        "CREATE_COMPLETE"
            | "UPDATE_COMPLETE"
            | "UPDATE_ROLLBACK_COMPLETE"
            | "IMPORT_COMPLETE"
            | "IMPORT_ROLLBACK_COMPLETE"
    )
}

/// What a `StackStatus` makes `deploy` do (operator.md, deploy). `region` is the stack's, which the
/// `ROLLBACK_COMPLETE` message's `delete-stack` names, and `project` is what its and the
/// `UPDATE_ROLLBACK_FAILED` message's `provision -Host` takes: the project, then ` -Platform <platform>` for a host not on `linux/arm64` (Messages; pins P12
/// and P44 of v0.12-T01).
pub(crate) fn decide(
    status: &str,
    region: &str,
    stack: &str,
    project: &str,
) -> Result<Existence, Failure> {
    match status {
        "REVIEW_IN_PROGRESS" => Ok(Existence::Create),
        s if updatable(s) => Ok(Existence::Update),
        s if s.ends_with("_IN_PROGRESS") => Err(step_failed(&format!(
            "agentspace: Stack '{stack}' is {s}; try again once that operation has finished."
        ))),
        "ROLLBACK_COMPLETE" => Err(step_failed(&format!(
            "agentspace: Stack '{stack}' is ROLLBACK_COMPLETE, which no update can start from. Look at its events, delete it with 'aws cloudformation delete-stack --region {region} --stack-name {stack}', then run 'agentspace-operator provision -Host {project}' again."
        ))),
        s => {
            // A provisioning run does, and a person's `deploy` MUST NOT (D252 A7).
            let next = if s == STUCK {
                format!(
                    " A lease on the host, or 'agentspace-operator provision -Host {project}', goes on with it."
                )
            } else {
                String::new()
            };
            Err(step_failed(&format!(
                "agentspace: Stack '{stack}' is {}, which no update can start from. Look at its events; it can still hold the host's instance and disk, so do not delete it unless nothing on the host is to be kept.{next}",
                printable(s)
            )))
        }
    }
}

/// A status as it is shown in a message: each control character written `?`, so the message
/// stays one line.
pub(crate) fn printable(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// The CA's public key as the stack's `CaPublicKey` takes it (P8; state.md, The CA): the line
/// trimmed of ASCII whitespace, up to its first line break, its first two words split at runs of
/// spaces and tabs, joined by one space, with no comment and no line ending.
pub(crate) fn ca_key_for_stack(path: &Path) -> Result<String, Failure> {
    let cannot_read = || step_failed(&format!("agentspace: Cannot read {}.", path.display()));
    let bytes = std::fs::read(path).map_err(|_| cannot_read())?;
    let text = std::str::from_utf8(&bytes).map_err(|_| cannot_read())?;
    ca_key_from_text(text).ok_or_else(cannot_read)
}

fn ca_key_from_text(text: &str) -> Option<String> {
    let trimmed = text.trim_matches(|c: char| c.is_ascii_whitespace() || c == '\u{b}');
    let line = trimmed
        .split(['\n', '\r', '\u{b}', '\u{c}'])
        .next()
        .unwrap_or_default();
    let mut words = line.split([' ', '\t']).filter(|w| !w.is_empty());
    let (kind, key) = (words.next()?, words.next()?);
    Some(format!("{kind} {key}"))
}

/// Step 4's `cloudformation deploy`: the template written into the command's folder just before
/// the call, its output passed through, and its error text scanned for the sign-in test.
/// A call AWS refused is [`Creation::Deploy`]; every other failure is [`Creation::Failed`].
///
/// **With `watch`, an update looks at the host's machine while AWS works** ([`mod@crate::machine_look`]; D252
/// A6). The look's baseline is read right before the call, and nothing the look does changes the call's answer.
fn run_deploy(
    places: &Places,
    attempt: Attempt,
    say: &dyn Say,
    aws: &dyn Aws,
    seams: &Seams,
    watch: Option<&RunWatch<'_>>,
) -> Result<(), Creation> {
    let stack = attempt.stack.as_str();
    let folder = seams.folder.path(places)?;
    let template = text(&files::write_template(places, &folder)?);
    let tag = format!("project={stack}");
    let mut args: Vec<&str> = vec![
        "--stack-name",
        stack,
        "--template-file",
        &template,
        "--capabilities",
        "CAPABILITY_IAM",
        "--no-fail-on-empty-changeset",
        "--tags",
        &tag,
    ];
    if let Some(overrides) = &attempt.overrides {
        args.push("--parameter-overrides");
        args.extend(overrides.iter().map(String::as_str));
    }
    let mut look = watch.filter(|_| attempt.creation.is_none()).map(|watch| {
        let machine = attempt.machine.as_deref();
        watch.before_a_wait(aws, say, &attempt.region, stack, machine, Wait::Update)
    });
    // Taken right before the call: a stack event begun well before it is an older operation's.
    let started = seams.clock.utc_now();
    let call = Call {
        region: &attempt.region,
        service: "cloudformation",
        operation: "deploy",
        args: &args,
        output: Output::PassThrough,
    };
    let answer = match &mut look {
        Some(look) => aws.call_watched(&call, &mut || look.look()),
        None => aws.call(&call),
    };
    match answer {
        Ok(_) => {
            // What fails after it is not the machine's or the stack's.
            if let Some(watch) = watch {
                watch.forget_cause();
            }
            Ok(())
        }
        Err(AwsError::Failed(text)) => Err(Creation::Deploy(Box::new(FailedDeploy {
            failure: step_failed(
                "agentspace: Stack deploy failed; see the stack events in the console.",
            ),
            text,
            started,
            attempt,
        }))),
        // #0034's message, or the whole message for a program that cannot be run.
        Err(other) => Err(Creation::Failed(Failure::from(other))),
    }
}

/// Step 5 (operator.md, deploy; docs/state.md, The instance type; pins P11, P22, P23 and P30): the
/// instance ID **and the instance type** removed from the record in one write, then one
/// `describe-stacks` read for both. The caller publishes the ID with any observed type (D261 G11).
///
/// - **`InstanceId` is checked first**: a stack with no usable `InstanceId` output fails with its
///   message and writes nothing, so the record holds neither.
/// - **A missing, repeated, non-string or malformed `InstanceType` parameter** fails the deploy
///   with `agentspace: Stack '<stack>' has no InstanceType parameter.` after the instance ID is
///   written alone, so the record is left with no type.
/// - A failed call, lock or write leaves no instance ID and no type in the record.
///
/// `region` is the stack's, which the read names.
fn refresh_instance(
    ctx: &Context,
    key: &HostKey,
    region: &str,
    stack: &str,
    aws: &dyn Aws,
) -> Result<Deployed, Failure> {
    let home = full_home(ctx);
    registry::set_instance_keyed(&home, key, None, None)?;
    let answer = aws
        .call(&Call {
            region,
            service: "cloudformation",
            operation: "describe-stacks",
            args: &["--stack-name", stack],
            output: Output::Json,
        })
        .map_err(Failure::from)?;
    // The one answer is read for both, through the same reading of `InstanceId` as every command's.
    let instance_id = agentspace_box::instance_id_from_stack(&Answer(&answer), region, stack)?;
    let Some(stack_type) = instance_type_parameter(&answer) else {
        registry::set_instance_keyed(&home, key, Some(&instance_id), None)?;
        return Err(step_failed(&format!(
            "agentspace: Stack '{stack}' has no InstanceType parameter."
        )));
    };
    Ok(Deployed {
        id: instance_id,
        stack_type,
    })
}

/// An [`Aws`] that answers every call with one answer already read, so the instance ID is read from
/// the answer `deploy` also reads the type from, with no second call.
struct Answer<'a>(&'a Value);

impl Aws for Answer<'_> {
    fn call(&self, _: &Call) -> Result<Value, AwsError> {
        Ok(self.0.clone())
    }
}

/// The value of `Stacks[0].Parameters`' one element whose `ParameterKey` is `InstanceType`, when
/// there is exactly one, its `ParameterValue` is a string, and the string is of the form the host
/// registry gives `instance_type` (pin P22); `None` otherwise.
fn instance_type_parameter(answer: &Value) -> Option<String> {
    let parameters = answer.pointer("/Stacks/0/Parameters")?.as_array()?;
    let mut named = parameters
        .iter()
        .filter(|p| p.get("ParameterKey").and_then(Value::as_str) == Some("InstanceType"));
    let (first, second) = (named.next()?, named.next());
    if second.is_some() {
        return None;
    }
    let value = first.get("ParameterValue")?.as_str()?;
    is_instance_type(value).then(|| value.to_string())
}

/// Whether `text` is of the host registry's `instance_type` form (docs/state.md, The host
/// registry): `^[a-z0-9][a-z0-9-]*\.[a-z0-9][a-z0-9-]*$`, at most 64 characters, with no line
/// break after it.
pub(crate) fn is_instance_type(text: &str) -> bool {
    let part = |s: &str| {
        let mut bytes = s.bytes();
        bytes
            .next()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    text.len() <= 64
        && text
            .split_once('.')
            .is_some_and(|(family, size)| part(family) && part(size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_status_takes_its_path() {
        let s = "agentspace-host-example";
        assert_eq!(
            decide("REVIEW_IN_PROGRESS", DEFAULT_REGION, s, "example"),
            Ok(Existence::Create)
        );
        for update in [
            "CREATE_COMPLETE",
            "UPDATE_COMPLETE",
            "UPDATE_ROLLBACK_COMPLETE",
            "IMPORT_COMPLETE",
            "IMPORT_ROLLBACK_COMPLETE",
        ] {
            assert_eq!(
                decide(update, DEFAULT_REGION, s, "example"),
                Ok(Existence::Update),
                "{update}"
            );
        }
        for busy in ["CREATE_IN_PROGRESS", "UPDATE_ROLLBACK_IN_PROGRESS"] {
            assert_eq!(
                decide(busy, DEFAULT_REGION, s, "example")
                    .unwrap_err()
                    .message,
                format!(
                    "agentspace: Stack '{s}' is {busy}; try again once that operation has finished."
                )
            );
        }
        let m = decide("ROLLBACK_COMPLETE", DEFAULT_REGION, s, "example")
            .unwrap_err()
            .message;
        assert!(m.contains("delete-stack --region us-east-2 --stack-name agentspace-host-example"));
        assert!(m.ends_with("'agentspace-operator provision -Host example' again."));
        // It names the stack's own region, the one it was looked for in (D183 R2).
        let m = decide("ROLLBACK_COMPLETE", "us-east-1", s, "example")
            .unwrap_err()
            .message;
        assert!(m.contains("delete-stack --region us-east-1 --stack-name agentspace-host-example"));
        let m = decide("UPDATE_ROLLBACK_FAILED", DEFAULT_REGION, s, "example")
            .unwrap_err()
            .message;
        assert!(m.starts_with(
            "agentspace: Stack 'agentspace-host-example' is UPDATE_ROLLBACK_FAILED, which no update"
        ));
        assert!(!m.contains("delete-stack"));
        assert!(m.ends_with(
            " A lease on the host, or 'agentspace-operator provision -Host example', goes on with it."
        ));
        // No run goes on with any other status, so no other message says so.
        let m = decide("UPDATE_FAILED", DEFAULT_REGION, s, "example")
            .unwrap_err()
            .message;
        assert!(m.ends_with("unless nothing on the host is to be kept."));
        // A stack in another region is deleted in it (D183 R2).
        let m = decide("ROLLBACK_COMPLETE", "eu-west-3", s, "example")
            .unwrap_err()
            .message;
        assert!(m.contains("delete-stack --region eu-west-3 --stack-name agentspace-host-example"));
    }

    #[test]
    fn the_ca_key_drops_its_comment_and_line_ending() {
        assert_eq!(
            ca_key_from_text("ssh-ed25519 AAAAC3Nz agentspace-ca NAME 2026-11-20\r\n").unwrap(),
            "ssh-ed25519 AAAAC3Nz"
        );
        assert_eq!(
            ca_key_from_text(" \tssh-ed25519\t  AAAAC3Nz\n").unwrap(),
            "ssh-ed25519 AAAAC3Nz"
        );
        assert_eq!(ca_key_from_text("ssh-ed25519\nAAAAC3Nz"), None);
        assert_eq!(ca_key_from_text(""), None);
    }

    #[test]
    fn a_rollback_complete_hosts_command_names_its_platform_off_linux_arm64() {
        let key = HostKey::new("example", "linux/amd64");
        let m = decide(
            "ROLLBACK_COMPLETE",
            DEFAULT_REGION,
            &key.stack_name(),
            &registry::host_flags(&key),
        )
        .unwrap_err()
        .message;
        assert!(m.contains(
            "delete-stack --region us-east-2 --stack-name agentspace-linux-amd64-host-example"
        ));
        assert!(m.ends_with(
            "'agentspace-operator provision -Host example -Platform linux/amd64' again."
        ));
        assert_eq!(
            registry::host_flags(&HostKey::linux_arm64("example")),
            "example"
        );
    }

    #[test]
    fn an_image_id_is_ami_and_8_or_17_lowercase_hex_digits_alone() {
        for ok in ["ami-0a0a0a0a", "ami-0123456789abcdef0"] {
            assert!(is_image_id(ok), "{ok}");
        }
        for bad in [
            "",
            "ami-",
            "ami-0a0a0a0",
            "ami-0a0a0a0a0",
            "ami-0A0A0A0A",
            "ami-0a0a0a0g",
            "ami-0a0a0a0a\n",
            " ami-0a0a0a0a",
            "ami-0123456789abcdef01",
            "i-0a0a0a0a",
        ] {
            assert!(!is_image_id(bad), "{bad:?}");
        }
    }
}
