//! `place_pending`: places every `pending` lease of one host, a project's on one platform, once
//! the host is `ready` (docs/driver.md, place_pending and Lock order; docs/state.md, The lease state
//! file and Creation, in order; D48, D91).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **From v0.12 it MUST touch only the project's leases on the host's platform** (D91): a
//!   `pending` lease of the project on another platform is left as it was, for its own host's run,
//!   and a live `ready` lease of the project on another platform holds nothing here.
//! - **It MUST read the host record holding `hosts.lock` for that read alone**, and no lease state
//!   lock, and MUST place nothing when the record is not `ready`.
//! - **It MUST take the lease state lock once per lease, and re-read the lease state file in each
//!   hold**, so a lease released or changed meanwhile is seen as it now stands and never placed.
//! - **It MUST remove a killed placement's leftover alias and lease folder before it issues**, and
//!   a removal that fails is a failure of that lease alone.
//! - **One lease's failure MUST NOT stop the others**, and leaves that lease `pending` with every
//!   file this call made for it removed.
//! - **It MUST NOT change any member of a record but `state`, `expires_at` and `ssh`** when it
//!   places a lease, **and `state` and `reasons`** when it answers one `unsatisfiable`, nor any
//!   other record, nor the host registry; it starts nothing and makes no call to AWS.
//! - **From v0.09 it MUST place only the leases the host meets**, by the record's `instance_type`
//!   read in step 1, and kept for the whole call (D68; pin P1).
//! - **A `pending` lease the host does not meet MUST become `unsatisfiable`, with a
//!   `no_capacity`, only when a live `ready` lease of the project holds the host**, judged in a
//!   hold of its own of the lease state lock after every lease the host meets has been placed, and
//!   MUST stay `pending` when none does. A lease whose size has no type there is neither placed nor
//!   answered (pin P20), nor is one that asks for a GPU no run could place (D206 G5) or for more memory
//!   than its size can have (D217 M3).
//! - **From v1.15 the host MUST meet a lease by its GPU and its class too** (D206 G4c, G5), **and from v1.16
//!   by its memory** (D217 M2), so a lease is never placed on a host with less than it asks for. The message
//!   is the one place gives for the same lease and host, from the same function.
//! - **It MUST NOT ask whether the record holds a `full_run_at`, as place does for a GPU lease** (D206
//!   N3): a run calls it before that run's end writes the member, so asking here would leave every
//!   host's first GPU lease unplaced. The run has checked the host's GPU by then.
//! - **[`place_plain`] is the same call for the leases that ask for no GPU** (D206 N3), and MUST leave
//!   every lease that asks for one as it is, unplaced, unanswered and unnamed.
//! - **From v1.16, a lease that asks for a disk MUST be placed only when the caller says that its disks are
//!   ready** (D217 K3), and is otherwise passed over: its record and its files are left as they are, and it
//!   is in the result's `waiting`, not in `unplaced`. This module knows nothing of the disks themselves,
//!   and answers a lease that asks for more than the host can have through [`refuse_disks`] alone.
//! - **A record with no `instance_type`, or with one the map does not hold, MUST leave every lease
//!   it does not meet `pending`, written nothing, whatever leases hold the host**, since it is not
//!   known to be smaller than any lease (architect, 2026-11-23, for v0.09-T03, pin P40).
//! - **Its result MUST name every lease it did not place `ready` in one list, in the order the call
//!   tried them** (D71's pin, PR #139).
//! - **From v1.0-T00, once a lease's `ready` record is written, it MUST write the project's stable
//!   alias for the platform in the same hold** (D118; docs/state.md, "A project's stable alias"),
//!   and a failure of that write MUST leave the lease placed and be named in the result's
//!   `stable_alias` (pin S-RUNLOG).

use std::collections::HashSet;

use agentspace_driver_api::{Context, DiskAsked, Failure, LeaseRef, PlaceRequest, Placed};
use agentspace_hosts::{self as hosts, HostKey, HostState, HostsError};
use agentspace_state::{Reason, Record, Ssh, StoreError, format_time, now};

use crate::host::{holds_host, no_capacity_held, registry_why};
use crate::ops::{self, HostLines};
use crate::sizes::{
    asks_past_its_own_memory, gpu_of_type, has_fast_scratch_on, is_mapped_on, is_runs,
    lease_type_on, meets_lease_on, size_of_type,
};
use crate::text::{
    failure, no_capacity_gpu_host_zone, no_capacity_gpu_no_zone, no_capacity_no_place,
    no_capacity_no_place_for_memory, no_capacity_scratch_zone, no_capacity_without_gpu,
    with_leftovers,
};
use crate::{DiskLease, PendingFailure, PendingPlaced, Unplaced};

/// The reason of every refusal here but [`refuse_disks`]'s.
const NO_CAPACITY: &str = "no_capacity";

/// What follows a failure of the whole call: what it placed before stays `ready`.
const REST_STAY: &str = "The leases not yet placed stay pending.";

fn whole(message: String) -> Failure {
    failure(message, Vec::new())
}

fn host_failure(key: &HostKey, why: &str) -> Failure {
    // An invalid key MUST NOT be echoed.
    let host = if key.is_valid() {
        format!("Host '{}' of project '{}'", key.host, key.project)
    } else {
        "The requested host".to_owned()
    };
    whole(format!(
        "{host} could not be looked up: {why}. Every pending lease stays pending."
    ))
}

/// The `<why>` of a host key whose platform is not a registry record's form, from which no path is
/// made.
const BAD_PLATFORM_WHY: &str = "the platform is not in its normalized form";

/// A failure to lock or read the lease state file, in lease-api.md's words for the records.
fn store_failure(e: StoreError) -> Failure {
    whole(match e {
        StoreError::Busy => format!(
            "The lease records are busy: another agentspace lease command held them for 30 seconds. {REST_STAY}"
        ),
        StoreError::CannotLock(why) => {
            format!("The lease records could not be locked: {why}. {REST_STAY}")
        }
        StoreError::Unreadable(why) | StoreError::NotValid(why) => {
            format!("The lease records could not be read: {why}. {REST_STAY}")
        }
        StoreError::Unwritable(why) => {
            format!("The lease records could not be written: {why}. {REST_STAY}")
        }
    })
}

/// Steps 4 and 5 for one lease, under the lease state lock: the leftovers of a killed placement
/// removed as release removes them, then the credential and the alias, as `create` places one,
/// with the record's platform and so its login user (pin P19).
fn place_one(
    ctx: &Context,
    record: &Record,
    host: HostLines,
) -> Result<(String, String, i64), Failure> {
    let lease = LeaseRef {
        id: &record.id,
        project: &record.project,
        platform: &record.platform,
        host: record.host.as_deref(),
    };
    ops::remove_files(ctx, &lease)?;
    let ttl_seconds = u32::try_from(record.ttl_seconds)
        .ok()
        .filter(|t| (60..=86_400).contains(t))
        .ok_or_else(|| {
            whole("The lease's TTL is not one a certificate can be issued for.".to_string())
        })?;
    // The host has the memory the lease asks for, since step 2 takes no other ([`meets_lease_on`]; D217
    // M2), and one that asks for a disk is here only once its disks are ready ([`place_those`]; D217 K3).
    let disks: Vec<DiskAsked<'_>> = record
        .disks
        .iter()
        .map(|d| DiskAsked {
            name: &d.name,
            from: d.from.as_deref(),
            gib: d.gib,
        })
        .collect();
    let req = PlaceRequest {
        id: &record.id,
        project: &record.project,
        platform: &record.platform,
        host: record.host.as_deref(),
        profile: &record.profile,
        size: &record.size,
        ttl_seconds,
        gpu: record.gpu.as_deref(),
        class: record.class.as_deref(),
        memory_gib: record.memory_gib,
        disks: &disks,
        fast_scratch: record.fast_scratch,
    };
    match ops::issue_ready(ctx, &req, host)? {
        Placed::Ready {
            host_alias,
            user,
            expires_at,
        } => Ok((host_alias, user, expires_at)),
        // `issue_ready` answers `ready` or fails; anything else is never written.
        _ => Err(whole(
            "The lease could not be placed on its host.".to_string(),
        )),
    }
}

/// What a lease that could not be placed reports for the run's log. Place's own messages end
/// `No lease was recorded.`, which is `create`'s ending: here the lease is recorded and stays
/// `pending`, so that ending is said so.
fn lease_failure(lease_id: String, f: Failure) -> PendingFailure {
    const CREATE_END: &str = "No lease was recorded.";
    const PENDING_END: &str = "The lease stays pending.";
    let message = match f.message.rfind(CREATE_END) {
        Some(at) => format!(
            "{}{PENDING_END}{}",
            &f.message[..at],
            &f.message[at + CREATE_END.len()..]
        ),
        None => f.message,
    };
    PendingFailure { lease_id, message }
}

/// driver.md's place_pending, steps 1 to 3, for the host `key`, its project on its platform (D91).
/// The call as a whole fails only at step 1, or at a hold's lock or read; a lease that cannot be
/// placed or answered stays `pending`, is named in `unplaced`, and the others go on. `ready` holds the ID
/// of each lease whose disks are ready; any other lease with a disk that the host meets is in `waiting`.
pub fn place_pending(
    ctx: &Context,
    key: &HostKey,
    ready: &HashSet<String>,
) -> Result<PendingPlaced, Failure> {
    place_those(ctx, key, ready, None, &|_| true)
}

/// D206 N3 in a provisioning run (v1.15; driver.md, place_pending): [`place_pending`] for the leases
/// that ask for no GPU, one that asks for a class included, by the same steps. A run that cannot set the
/// host's GPU up while another lease
/// is `ready` there calls it, so that a plain lease does not wait for a setup that cannot be done yet.
///
/// A lease that asks for a GPU is passed over at step 2 and at step 3, whether or not the host meets
/// it: its record and its files are left as they are, and it is not in the result.
pub fn place_plain(
    ctx: &Context,
    key: &HostKey,
    ready: &HashSet<String>,
) -> Result<PendingPlaced, Failure> {
    place_plain_after_end(ctx, key, ready, None)
}

pub(super) fn place_plain_after_end(
    ctx: &Context,
    key: &HostKey,
    ready: &HashSet<String>,
    end: Option<i64>,
) -> Result<PendingPlaced, Failure> {
    place_those(ctx, key, ready, end, &|r| r.gpu.is_none())
}

/// [`place_pending`]'s steps 1 to 3, for the `pending` leases of the host `key` that `takes` takes.
/// Any other lease is passed over at both steps.
pub(super) fn place_those(
    ctx: &Context,
    key: &HostKey,
    ready: &HashSet<String>,
    settled: Option<i64>,
    takes: &dyn Fn(&Record) -> bool,
) -> Result<PendingPlaced, Failure> {
    if !hosts::is_normalized_project(&key.project) {
        return Err(host_failure(key, &registry_why(HostsError::BadProject)));
    }
    if !key.is_valid() {
        return Err(host_failure(key, BAD_PLATFORM_WHY));
    }
    let project = key.project.as_str();
    let platform = key.platform.as_str();
    // Step 1: the record of the project's host on the platform, read holding `hosts.lock` for that
    // read alone. A missing file reads as no records (D128), so no lease is placed; the call never
    // writes the registry.
    let record = {
        let held = hosts::lock(&ctx.home).map_err(|err| host_failure(key, &registry_why(err)))?;
        let registry =
            hosts::read(&ctx.home).map_err(|err| host_failure(key, &registry_why(err)))?;
        drop(held);
        hosts::host_for_keyed(&registry, key).cloned()
    };
    let Some(record) = record.filter(|h| h.state == HostState::Ready) else {
        return Ok(PendingPlaced::default());
    };
    let key_name = key.host_key_name();
    let host = HostLines(&key_name);
    // The type step 1 read, kept for the whole call, judged by the platform's types alone (pin
    // P28). A record with none meets nothing.
    let instance_type = record.instance_type;
    let met = |r: &Record| {
        instance_type
            .as_deref()
            .is_some_and(|t| meets_lease_on(platform, t, r.into()))
    };
    // Only a type the map holds on the platform is known not to meet a lease; with none, or one the
    // map does not hold, step 3 answers nothing (architect, 2026-11-23, for v0.09-T03, pin P40).
    let typed = instance_type
        .as_deref()
        .filter(|t| is_mapped_on(platform, t));

    let waits = |r: &Record| (r.fast_scratch || !r.disks.is_empty()) && !ready.contains(&r.id);

    // Step 2: the leases the host meets, one per hold of the lease state lock. The last hold, which finds
    // none left to try, reads the ones that wait for a disk.
    let mut tried = HashSet::new();
    let mut result = PendingPlaced::default();
    loop {
        let guard = agentspace_state::lock(&ctx.state_dir).map_err(store_failure)?;
        let mut file = agentspace_state::read(&ctx.state_dir).map_err(store_failure)?;
        // D265 H13. A release and a new request can both arrive during
        // setup. Test in the same hold that writes ready, before even
        // handing a disk request to the run. A later run settles the gap.
        if let agentspace_state::Ends::Due { end, .. } =
            agentspace_state::ends_before_run(&file.leases, key, now())
            && Some(end) != settled
            && file.leases.iter().any(|r| is_runs(r, key))
        {
            return Err(whole(format!("A hold ended during setup. {REST_STAY}")));
        }
        let Some(index) = file.leases.iter().position(|r| {
            is_runs(r, key) && takes(r) && met(r) && !waits(r) && !tried.contains(&r.id)
        }) else {
            let waiting = |r: &&Record| is_runs(r, key) && takes(r) && met(r) && waits(r);
            result.waiting = file
                .leases
                .iter()
                .filter(waiting)
                .map(|r| {
                    // The run alone sees this last entry (D258 P4). It is never a data volume.
                    let mut disks = r.disks.clone();
                    if r.fast_scratch {
                        disks.push(agentspace_state::Disk {
                            name: "fast-scratch".to_string(),
                            from: None,
                            gib: 0,
                            iops: None,
                            mbps: None,
                        });
                    }
                    DiskLease {
                        lease_id: r.id.clone(),
                        disks,
                    }
                })
                .collect();
            break;
        };
        let id = file.leases[index].id.clone();
        let lease_platform = file.leases[index].platform.clone();
        tried.insert(id.clone());
        // A lease that fails here has had every file this call made for it removed already.
        match place_one(ctx, &file.leases[index], host) {
            Err(f) => result.unplaced.push(Unplaced::Failed(lease_failure(id, f))),
            Ok((host_alias, user, expires_at)) => {
                let lease = &mut file.leases[index];
                lease.state = "ready".to_string();
                lease.expires_at = Some(format_time(expires_at));
                lease.ssh = Some(Ssh { host_alias, user });
                match agentspace_state::write(&ctx.state_dir, &file, &guard) {
                    Ok(()) => {
                        result.placed += 1;
                        // From v1.0-T00, in the same hold, once the record is written: the
                        // project's stable alias for the platform, chosen from the file as just
                        // written, as of one reading of the clock for this hold (docs/state.md,
                        // "A project's stable alias", Its writers, 2; driver.md, place_pending,
                        // step 2.6). A failure leaves the lease placed, and is named in the result.
                        result.stable_alias = crate::stable::keep_stable_alias(
                            Some(&ctx.home),
                            &ctx.ssh_dir,
                            &file.leases,
                            key,
                            now(),
                        )
                        .err()
                        .map(|why| why.text().to_string());
                    }
                    Err(e) => {
                        // The lease stays `pending`, so its files go as release removes them; what
                        // cannot be removed is named, and goes with the next placement's leftovers
                        // or the lease's release.
                        let left = ops::remove_files(
                            ctx,
                            &LeaseRef {
                                id: &id,
                                project,
                                platform: &lease_platform,
                                host: file.leases[index].host.as_deref(),
                            },
                        )
                        .err()
                        .map(|f| f.leftovers)
                        .unwrap_or_default();
                        result
                            .unplaced
                            .push(Unplaced::Failed(write_failure(id, &e, &left)));
                    }
                }
            }
        }
        drop(guard);
    }

    // Step 3: the leases that some run could place and that the host does not meet, one per hold of
    // the lease state lock, each judged by the file read in its own hold (pin P1). A lease at a size
    // with no type there, a plain one, its class's, its GPU's or its memory's, is not among them (D206 G4b,
    // G4c, G5; D217 M3).
    let answerable = |r: &Record| takes(r) && lease_type_on(platform, r.into()).is_some();
    let mut judged = HashSet::new();
    loop {
        let guard = agentspace_state::lock(&ctx.state_dir).map_err(store_failure)?;
        let mut file = agentspace_state::read(&ctx.state_dir).map_err(store_failure)?;
        let at = now();
        let Some(index) = file
            .leases
            .iter()
            .position(|r| is_runs(r, key) && answerable(r) && !met(r) && !judged.contains(&r.id))
        else {
            break;
        };
        let id = file.leases[index].id.clone();
        judged.insert(id.clone());
        let Some(have) = typed.filter(|_| holds_host(&file.leases, key, at)) else {
            // A host of no known type, or one nothing holds: the next run records the type, or
            // resizes the host to what the `pending` leases ask, and decides the lease then.
            result.unplaced.push(Unplaced::Left { lease_id: id });
            drop(guard);
            continue;
        };
        result.unplaced.push(refuse(
            ctx,
            project,
            &mut file,
            index,
            &guard,
            NO_CAPACITY,
            &|r| no_capacity_held(platform, have, &r.project, r.host.as_deref(), r.into()),
        ));
        drop(guard);
    }
    Ok(result)
}

/// D183 Z2 in a provisioning run (v1.11; driver.md, "Unsatisfiable requests"): answers `unsatisfiable` each
/// `pending` lease of the host `key`, its project on its platform, placed by this driver, whose own type,
/// its class and its memory included ([`lease_type_on`]; D206 G4c, D217 M2), is one that `offered` does not
/// hold, with exactly one reason, `no_capacity`, and [`no_capacity_no_place`]'s message for its project and
/// its size, or, when it asks for more memory than its size's own type has,
/// [`no_capacity_no_place_for_memory`]'s. `offered` is every instance type that some zone of the current
/// region with a subnet in agentspace's network offers, compared exactly. The run calls it when no such
/// zone offers the type its creating deploy asked for, so no stack is made.
///
/// - **It takes the lease state lock once per lease, and re-reads the lease state file in each
///   hold**, as step 3 does; the run released that lock before any call to AWS (operator.md,
///   provision, step 4), so it takes it again here.
/// - **Each lease is refused as step 3.4 refuses one**: its leftover files removed as release
///   removes them, then only its `state` and `reasons` written. A removal or a write that fails
///   leaves it `pending`, named as a failure, and stops no other.
/// - **A lease whose type is offered, or that has no type on the platform, is left as it is**,
///   and so is every other record. It reads no host record, starts nothing and calls no backend.
/// - **A lease that asks for a GPU or fast scratch stays pending** (D206 G6, D257 F4). This run
///   decided an ordinary type before that lease arrived and never asked for its type. The
///   run asks for every ordinary type, so a class lease, or one that asks for
///   memory, that came after is judged.
///
/// The result names each lease it answered or could not answer, in the order it judged them. The
/// call fails as a whole only for a key that is not valid, or at a hold's lock or read.
pub fn refuse_unoffered(
    ctx: &Context,
    key: &HostKey,
    offered: &[String],
) -> Result<Vec<Unplaced>, Failure> {
    let platform = key.platform.as_str();
    let unoffered = |r: &Record| {
        r.gpu.is_none()
            && !r.fast_scratch
            && lease_type_on(platform, r.into()).is_some_and(|t| !offered.iter().any(|o| o == t))
    };
    refuse_each(ctx, key, &unoffered, &|r| match r
        .memory_gib
        .filter(|_| asks_past_its_own_memory(platform, r.into()))
    {
        Some(gib) => no_capacity_no_place_for_memory(&r.project, &r.size, gib),
        None => no_capacity_no_place(&r.project, &r.size),
    })
}

/// D206 G6 in a provisioning run (v1.15; driver.md, "Unsatisfiable requests"): answers
/// `unsatisfiable` **every `pending` lease of the host `key` that asks for the model of
/// `instance_type`, whatever its size, and no other**, with exactly one reason, `no_capacity`.
/// `instance_type` is the GPU type the run decided, which no zone of the current region offers, or,
/// with `host_zone`, which the zone the host is in does not offer. The message names the size of
/// that type, since it, and not the lease's own, is what was asked for.
///
/// A plain lease stays `pending`, and so does one of the other model, and the next run judges those.
/// So does a lease no run could place. For a non-GPU NVMe target the same rule applies to
/// non-GPU leases that ask for fast scratch (D257 F4). Each lease is answered as
/// [`refuse_unoffered`] answers one, and the call fails as a whole as it does.
pub fn refuse_gpu_unoffered(
    ctx: &Context,
    key: &HostKey,
    instance_type: &str,
    host_zone: Option<&str>,
) -> Result<Vec<Unplaced>, Failure> {
    let platform = key.platform.as_str();
    if gpu_of_type(platform, instance_type).is_none()
        && has_fast_scratch_on(platform, instance_type)
    {
        let asks = |r: &Record| {
            r.fast_scratch && r.gpu.is_none() && lease_type_on(platform, r.into()).is_some()
        };
        return refuse_each(ctx, key, &asks, &|r| {
            no_capacity_scratch_zone(&r.project, r.host.as_deref(), &r.size, host_zone)
        });
    }
    let (Some(gpu), Some(asked)) = (
        gpu_of_type(platform, instance_type),
        size_of_type(platform, instance_type),
    ) else {
        return Ok(Vec::new());
    };
    let of_model =
        |r: &Record| r.gpu.as_deref() == Some(gpu) && lease_type_on(platform, r.into()).is_some();
    refuse_each(ctx, key, &of_model, &|r| match host_zone {
        None => no_capacity_gpu_no_zone(&r.project, &r.size, gpu, asked),
        Some(zone) => {
            no_capacity_gpu_host_zone(&r.project, r.host.as_deref(), &r.size, gpu, zone, asked)
        }
    })
}

/// Refuses each `pending` lease of the host `key` that `which` takes, with `message`'s text for it,
/// one per hold of the lease state lock, for [`refuse_unoffered`] and [`refuse_gpu_unoffered`].
fn refuse_each(
    ctx: &Context,
    key: &HostKey,
    which: &dyn Fn(&Record) -> bool,
    message: &dyn Fn(&Record) -> String,
) -> Result<Vec<Unplaced>, Failure> {
    refuse_each_while(ctx, key, &|_| true, which, NO_CAPACITY, message)
}

/// D219 N3 in a provisioning run (v1.16; driver.md, "Unsatisfiable requests"): answers the one `pending`
/// lease `lease_id` of the host `key` `unsatisfiable`, with exactly one reason, `unsupported_disk`, and
/// `message`, as [`refuse_unoffered`] answers one. `None` when it is not `pending` there any more, and then
/// nothing is written. The call fails as a whole as that one does.
pub fn refuse_disks(
    ctx: &Context,
    key: &HostKey,
    lease_id: &str,
    message: &str,
) -> Result<Option<Unplaced>, Failure> {
    let its = |r: &Record| r.id == lease_id;
    let text = |_: &Record| message.to_string();
    refuse_each_while(ctx, key, &|_| true, &its, "unsupported_disk", &text)
        .map(|mut refused| refused.pop())
}

/// D206 N3 in a provisioning run (v1.15; driver.md, "Unsatisfiable requests"): answers
/// `unsatisfiable` every `pending` lease of the host `key` that asks for a GPU, of either model, with
/// exactly one reason, `no_capacity`, and [`no_capacity_without_gpu`]'s message for its own project,
/// size and GPU. The run calls it when the host's GPU setup is not done and cannot be, since it would
/// end the work of another lease that is `ready` there.
///
/// **A lease is refused only while a live `ready` lease holds the host** ([`holds_host`]) in the file
/// read in that lease's own hold of the lease state lock, so once the last such lease is released or
/// has expired the rest stay `pending`, and the next run sets the GPU up. A plain lease and a lease no
/// run could place are left. Each lease is answered as [`refuse_unoffered`] answers one, and the call
/// fails as a whole as it does.
pub fn refuse_gpu_held(ctx: &Context, key: &HostKey) -> Result<Vec<Unplaced>, Failure> {
    let platform = key.platform.as_str();
    let held = |leases: &[Record]| holds_host(leases, key, now());
    let asks_gpu = |r: &Record| r.gpu.is_some() && lease_type_on(platform, r.into()).is_some();
    refuse_each_while(ctx, key, &held, &asks_gpu, NO_CAPACITY, &|r| {
        no_capacity_without_gpu(
            &r.project,
            r.host.as_deref(),
            &r.size,
            r.gpu.as_deref().unwrap_or_default(),
        )
    })
}

/// [`refuse_each`] with the reason `code`, for as long as `still` holds. `still` is asked of the file's records as read in each
/// hold, before a lease is taken in it, and the first hold in which it is false ends the call, with
/// nothing refused there.
fn refuse_each_while(
    ctx: &Context,
    key: &HostKey,
    still: &dyn Fn(&[Record]) -> bool,
    which: &dyn Fn(&Record) -> bool,
    code: &str,
    message: &dyn Fn(&Record) -> String,
) -> Result<Vec<Unplaced>, Failure> {
    if !hosts::is_normalized_project(&key.project) {
        return Err(host_failure(key, &registry_why(HostsError::BadProject)));
    }
    if !key.is_valid() {
        return Err(host_failure(key, BAD_PLATFORM_WHY));
    }
    let mut judged = HashSet::new();
    let mut out = Vec::new();
    loop {
        let guard = agentspace_state::lock(&ctx.state_dir).map_err(store_failure)?;
        let mut file = agentspace_state::read(&ctx.state_dir).map_err(store_failure)?;
        if !still(&file.leases) {
            break;
        }
        let Some(index) = file
            .leases
            .iter()
            .position(|r| is_runs(r, key) && which(r) && !judged.contains(&r.id))
        else {
            break;
        };
        judged.insert(file.leases[index].id.clone());
        out.push(refuse(
            ctx,
            &key.project,
            &mut file,
            index,
            &guard,
            code,
            message,
        ));
        drop(guard);
    }
    Ok(out)
}

/// Step 3.4's refusal of one lease, under the hold `guard` proves: its leftover files removed as
/// release removes them (pin P21), then its record written `unsatisfiable`, with exactly one
/// reason, `code`, and `message`'s text for it. Only `state` and `reasons` change. A removal
/// or a write that fails leaves it `pending`, named as a failure.
fn refuse(
    ctx: &Context,
    project: &str,
    file: &mut agentspace_state::StateFile,
    index: usize,
    guard: &agentspace_state::LockGuard,
    code: &str,
    message: &dyn Fn(&Record) -> String,
) -> Unplaced {
    let id = file.leases[index].id.clone();
    let platform = file.leases[index].platform.clone();
    let lease = LeaseRef {
        id: &id,
        project,
        platform: &platform,
        host: file.leases[index].host.as_deref(),
    };
    if let Err(f) = ops::remove_files(ctx, &lease) {
        return Unplaced::Failed(lease_failure(id, f));
    }
    let lease = &mut file.leases[index];
    lease.state = "unsatisfiable".to_string();
    lease.reasons = Some(vec![Reason {
        code: code.to_string(),
        message: message(lease),
    }]);
    match agentspace_state::write(&ctx.state_dir, file, guard) {
        Ok(()) => Unplaced::Refused { lease_id: id },
        Err(e) => Unplaced::Failed(write_failure(id, &e, &[])),
    }
}

/// What a lease whose `ready` record could not be written reports: the records' why, then what
/// the release of its files could not remove, then that it stays `pending`.
fn write_failure(lease_id: String, e: &StoreError, left: &[String]) -> PendingFailure {
    let why = match e {
        StoreError::Busy => "the lease records are busy",
        StoreError::CannotLock(why)
        | StoreError::Unreadable(why)
        | StoreError::NotValid(why)
        | StoreError::Unwritable(why) => why.as_str(),
    };
    let message = with_leftovers(
        format!("The lease records could not be written: {why}."),
        left,
    );
    PendingFailure {
        lease_id,
        message: format!("{message} The lease stays pending."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::{Path, PathBuf};

    const A: &str = "3f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";
    const B: &str = "4f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";

    /// The `linux/arm64` call these tests were written for, as `crate::place_pending` makes it.
    fn place_pending(c: &Context, project: &str) -> Result<PendingPlaced, Failure> {
        super::place_pending(c, &HostKey::linux_arm64(project), &HashSet::new())
    }

    // ---- v0.12: one host, a project's on one platform (D91) -----------------------------------

    const AMD: &str = "linux/amd64";

    fn on(platform: &str, record: String) -> String {
        record.replace(
            r#""platform":"linux/arm64""#,
            &format!(r#""platform":"{platform}""#),
        )
    }

    /// The registry with `other`'s `linux/arm64` host `ready` at `m9g.xlarge`, and its `linux/amd64`
    /// host `ready` with `instance_type` when one is given.
    fn other_amd_ready(c: &Context, instance_type: Option<&str>) {
        let member = instance_type
            .map(|t| format!(r#","instance_type":"{t}""#))
            .unwrap_or_default();
        fs::create_dir_all(c.home.join(".agentspace")).unwrap();
        fs::write(
            c.home.join(".agentspace").join("hosts.json"),
            format!(
                r#"{{"version":0,"hosts":[{{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready"}},{{"project":"other","stack":"agentspace-host-other","state":"ready","instance_type":"m9g.xlarge"}},{{"project":"other","platform":"linux/amd64","stack":"agentspace-linux-amd64-host-other","state":"ready"{member}}}]}}"#
            ),
        )
        .unwrap();
    }

    fn amd(c: &Context) -> Result<PendingPlaced, Failure> {
        super::place_pending(c, &HostKey::new("other", AMD), &HashSet::new())
    }

    #[test]
    fn a_host_tries_only_its_platforms_pending_leases() {
        // No CA, so a lease that is tried fails; the other platform's lease is never tried, and
        // the file is never written.
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        other_amd_ready(&c, Some("m8a.xlarge"));
        let path = write_state(
            &c,
            &[
                pending_sized(A, "other", Some("ec2"), "m"),
                on(AMD, pending_sized(B, "other", Some("ec2"), "m")),
            ],
        );
        let before = fs::read(&path).unwrap();
        let done = amd(&c).unwrap();
        assert_eq!(kinds(&done), [("failed", B)]);
        assert_eq!(fs::read(&path).unwrap(), before);
        // And the linux/arm64 host's run tries only A.
        let done = place_pending(&c, "other").unwrap();
        assert_eq!(kinds(&done), [("failed", A)]);
    }

    #[test]
    fn a_live_ready_lease_on_another_platform_holds_nothing_here() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        other_amd_ready(&c, Some("m8a.xlarge"));
        let path = write_state(
            &c,
            &[
                on(AMD, pending_sized(A, "other", Some("ec2"), "l")),
                ready(HELD, "other", 3600),
            ],
        );
        let before = fs::read(&path).unwrap();
        let done = amd(&c).unwrap();
        assert_eq!(kinds(&done), [("left", A)]);
        assert_eq!(fs::read(&path).unwrap(), before);

        // A live `ready` lease on the host's own platform holds it, so the lease is refused.
        let path = write_state(
            &c,
            &[
                on(AMD, pending_sized(A, "other", Some("ec2"), "l")),
                on(AMD, ready(HELD, "other", 3600)),
            ],
        );
        let done = amd(&c).unwrap();
        assert_eq!(kinds(&done), [("refused", A)]);
        let after = records(&path);
        assert_eq!(after[0].state, "unsatisfiable");
        assert_eq!(after[0].platform, AMD);
        assert_eq!(
            after[0].reasons.as_ref().unwrap()[0].message,
            "No capacity can be found for project 'other' at size 'l': its host is serving other leases at a smaller size. Release them, or ask for a size they fit."
        );
    }

    #[test]
    fn a_type_of_another_column_meets_nothing_and_answers_nothing() {
        // Pin P28: m9g.4xlarge on a linux/amd64 host is a type its column does not hold.
        for held in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let c = ctx(dir.path());
            other_amd_ready(&c, Some("m9g.4xlarge"));
            let mut leases = vec![on(AMD, pending_sized(A, "other", Some("ec2"), "s"))];
            if held {
                leases.push(on(AMD, ready(HELD, "other", 3600)));
            }
            let path = write_state(&c, &leases);
            let before = fs::read(&path).unwrap();
            let done = amd(&c).unwrap();
            assert_eq!(kinds(&done), [("left", A)], "held {held}");
            assert_eq!(fs::read(&path).unwrap(), before, "held {held}");
        }
    }

    // ---- v1.0: xs, a resident lease's size (D131) -----------------------------------------------
    //
    // No CA, so a lease the host meets is tried and fails: "failed" is how these tests see a lease
    // step 2 would place.

    #[test]
    fn a_pending_xs_lease_is_tried_on_an_s_or_larger_host() {
        for have in ["m8a.large", "m8a.4xlarge"] {
            let dir = tempfile::tempdir().unwrap();
            let c = ctx(dir.path());
            other_amd_ready(&c, Some(have));
            write_state(&c, &[on(AMD, pending_sized(A, "other", Some("ec2"), "xs"))]);
            let done = amd(&c).unwrap();
            assert_eq!(kinds(&done), [("failed", A)], "{have}");
        }
    }

    #[test]
    fn a_pending_xs_or_s_lease_is_tried_on_a_c8a_large_host() {
        for size in ["xs", "s"] {
            let dir = tempfile::tempdir().unwrap();
            let c = ctx(dir.path());
            other_amd_ready(&c, Some("c8a.large"));
            write_state(&c, &[on(AMD, pending_sized(A, "other", Some("ec2"), size))]);
            let done = amd(&c).unwrap();
            assert_eq!(kinds(&done), [("failed", A)], "{size}");
        }
    }

    #[test]
    fn a_pending_m_lease_on_a_c8a_large_host_nothing_holds_is_left_for_a_resize() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        other_amd_ready(&c, Some("c8a.large"));
        let path = write_state(&c, &[on(AMD, pending_sized(A, "other", Some("ec2"), "m"))]);
        let before = fs::read(&path).unwrap();
        let done = amd(&c).unwrap();
        assert_eq!(kinds(&done), [("left", A)]);
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    #[test]
    fn a_pending_m_lease_on_a_held_c8a_large_host_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        other_amd_ready(&c, Some("c8a.large"));
        let path = write_state(
            &c,
            &[
                on(AMD, pending_sized(A, "other", Some("ec2"), "m")),
                on(AMD, ready(HELD, "other", 3600)),
            ],
        );
        let done = amd(&c).unwrap();
        assert_eq!(kinds(&done), [("refused", A)]);
        assert_eq!(records(&path)[0].state, "unsatisfiable");
    }

    #[test]
    fn a_platform_with_no_record_places_nothing_and_a_bad_one_makes_no_path() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        other_ready(&c, Some("m9g.xlarge"));
        let path = write_state(
            &c,
            &[on(
                "windows/amd64",
                pending_sized(A, "other", Some("ec2"), "xl"),
            )],
        );
        let before = fs::read(&path).unwrap();
        assert_eq!(
            super::place_pending(&c, &HostKey::new("other", "windows/amd64"), &HashSet::new()),
            Ok(PendingPlaced::default())
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        let f = super::place_pending(
            &c,
            &HostKey::new("other", "linux/amd64/v3"),
            &HashSet::new(),
        )
        .unwrap_err();
        assert_eq!(
            f.message,
            "The requested host could not be looked up: the platform is not in its normalized form. Every pending lease stays pending."
        );
    }

    fn ctx(root: &Path) -> Context {
        let home = root.join("home");
        Context {
            home: home.clone(),
            ssh_dir: home.join(".ssh"),
            proxy_override: Some("proxy %h".to_string()),
            system_root: None,
            own_exe: root.join("bin").join("agentspace-operator.exe"),
            state_dir: home.join(".agentspace"),
            operator_program: None,
            state_dir_env: None,
            ssh_dir_env: None,
        }
    }

    fn pending(id: &str, project: &str, driver: Option<&str>) -> String {
        pending_sized(id, project, driver, "m")
    }

    fn pending_sized(id: &str, project: &str, driver: Option<&str>, size: &str) -> String {
        let driver = driver
            .map(|d| format!(r#","driver":"{d}""#))
            .unwrap_or_default();
        format!(
            r#"{{"id":"{id}","project":"{project}","state":"pending","platform":"linux/arm64","profile":"agent-linux","size":"{size}","ttl_seconds":3600,"created_at":"2026-11-20T00:00:00Z"{driver}}}"#
        )
    }

    /// A `ready` lease of `project` whose `expires_at` is `expires_at` seconds from now.
    fn ready(id: &str, project: &str, expires_in: i64) -> String {
        format!(
            r#"{{"id":"{id}","project":"{project}","state":"ready","platform":"linux/arm64","profile":"agent-linux","size":"m","ttl_seconds":3600,"created_at":"2026-11-20T00:00:00Z","expires_at":"{}","ssh":{{"host_alias":"agentspace-{project}-{}","user":"ubuntu"}},"driver":"ec2"}}"#,
            format_time(now() + expires_in),
            &id[..8]
        )
    }

    const C: &str = "6f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";
    const HELD: &str = "8f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";

    /// The registry with `other`'s host `ready`, with `instance_type` when one is given.
    fn other_ready(c: &Context, instance_type: Option<&str>) {
        let member = instance_type
            .map(|t| format!(r#","instance_type":"{t}""#))
            .unwrap_or_default();
        fs::create_dir_all(c.home.join(".agentspace")).unwrap();
        fs::write(
            c.home.join(".agentspace").join("hosts.json"),
            format!(
                r#"{{"version":0,"hosts":[{{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready"}},{{"project":"other","stack":"agentspace-host-other","state":"ready"{member}}}]}}"#
            ),
        )
        .unwrap();
    }

    fn records(path: &Path) -> Vec<Record> {
        agentspace_state::parse(&fs::read(path).unwrap())
            .unwrap()
            .leases
    }

    fn kinds(done: &PendingPlaced) -> Vec<(&str, &str)> {
        done.unplaced
            .iter()
            .map(|u| {
                let kind = match u {
                    Unplaced::Failed(_) => "failed",
                    Unplaced::Refused { .. } => "refused",
                    Unplaced::Left { .. } => "left",
                };
                (kind, u.lease_id())
            })
            .collect()
    }

    #[test]
    fn a_lease_the_host_does_not_meet_is_refused_while_a_live_ready_lease_holds_it() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        other_ready(&c, Some("m9g.xlarge"));
        let path = write_state(
            &c,
            &[
                pending_sized(A, "other", Some("ec2"), "l"),
                ready(HELD, "other", 3600),
            ],
        );
        let before = records(&path);
        let done = place_pending(&c, "other").unwrap();
        assert_eq!(done.placed, 0);
        assert_eq!(kinds(&done), [("refused", A)]);
        let after = records(&path);
        // Only `state` and `reasons` change, and the other record not at all.
        let mut expected = before[0].clone();
        expected.state = "unsatisfiable".to_string();
        expected.reasons = Some(vec![Reason {
            code: "no_capacity".to_string(),
            message: "No capacity can be found for project 'other' at size 'l': its host is serving other leases at a smaller size. Release them, or ask for a size they fit.".to_string(),
        }]);
        assert_eq!(after[0], expected);
        assert_eq!(after[1], before[1]);
    }

    /// A run keeps the GPU a lease asked for exactly as it read it (state.md, What a GPU lease adds;
    /// D206 G2), for a lease it refuses and for one whose placement fails, which stays `pending`. One it
    /// places is `tests/pending_by_platform.rs`'s, since that needs a CA.
    #[test]
    fn a_run_keeps_the_gpu_of_a_lease_it_refuses_and_of_one_that_fails() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        other_windows(&c, "g6.4xlarge");
        let path = write_state(
            &c,
            &[
                waits(A, "2xl", Some("l40s")),
                waits(C, "xl", Some("l4")),
                holds_windows(),
            ],
        );
        let before = records(&path);
        assert_eq!(before[0].gpu.as_deref(), Some("l40s"));
        assert_eq!(before[1].gpu.as_deref(), Some("l4"));
        // There is no CA, so the one the host meets fails.
        let done = super::place_pending(&c, &HostKey::new("other", WIN), &HashSet::new()).unwrap();
        assert_eq!(done.placed, 0);
        assert_eq!(kinds(&done), [("failed", C), ("refused", A)]);
        let after = records(&path);
        let mut refused = before[0].clone();
        refused.state = "unsatisfiable".to_string();
        refused.reasons = after[0].reasons.clone();
        assert_eq!(after[0], refused, "Only state and reasons change");
        assert_eq!(after[1], before[1], "It stays pending, as it was");
    }

    #[test]
    fn a_lease_the_host_does_not_meet_is_left_pending_while_nothing_holds_the_host() {
        // An expired `ready` lease, another project's and a released one hold nothing.
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        other_ready(&c, Some("m9g.xlarge"));
        let path = write_state(
            &c,
            &[
                pending_sized(A, "other", Some("ec2"), "xl"),
                ready(HELD, "other", -1),
                ready(C, "swimcoach", 3600),
            ],
        );
        let before = fs::read(&path).unwrap();
        let done = place_pending(&c, "other").unwrap();
        assert_eq!(kinds(&done), [("left", A)]);
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    #[test]
    fn a_size_outside_sizes_is_neither_placed_nor_answered() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        other_ready(&c, Some("m9g.4xlarge"));
        let path = write_state(
            &c,
            &[
                pending_sized(A, "other", Some("ec2"), "xxl"),
                ready(HELD, "other", 3600),
            ],
        );
        let before = fs::read(&path).unwrap();
        assert_eq!(place_pending(&c, "other"), Ok(PendingPlaced::default()));
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    #[test]
    fn the_leases_the_host_meets_are_tried_first_and_the_result_keeps_that_order() {
        // C comes first in the file but the host does not meet it, so step 2 tries A (which
        // fails here for want of a CA) before step 3 answers C. Another driver's lease is neither.
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        other_ready(&c, Some("m9g.xlarge"));
        let path = write_state(
            &c,
            &[
                pending_sized(C, "other", Some("ec2"), "l"),
                pending_sized(B, "other", Some("x"), "l"),
                pending_sized(A, "other", Some("ec2"), "s"),
                ready(HELD, "other", 3600),
            ],
        );
        let done = place_pending(&c, "other").unwrap();
        assert_eq!(kinds(&done), [("failed", A), ("refused", C)]);
        let after = records(&path);
        assert_eq!(after[0].state, "unsatisfiable");
        assert_eq!(after[1].state, "pending");
        assert_eq!(after[2].state, "pending");
    }

    #[test]
    fn a_record_with_no_type_or_one_the_map_does_not_hold_leaves_every_lease_whatever_holds_it() {
        // Pin P40 (architect, 2026-11-23, for v0.09-T03): such a record meets nothing, so nothing
        // is tried, and it is not known to be smaller than any lease, so nothing is answered, even
        // while a live `ready` lease of the project holds the host.
        for instance_type in [None, Some("m9g.24xlarge"), Some("c7g.large")] {
            for held in [false, true] {
                let dir = tempfile::tempdir().unwrap();
                let c = ctx(dir.path());
                other_ready(&c, instance_type);
                let mut leases = vec![pending_sized(A, "other", Some("ec2"), "s")];
                if held {
                    leases.push(ready(HELD, "other", 3600));
                }
                let path = write_state(&c, &leases);
                let before = fs::read(&path).unwrap();
                let done = place_pending(&c, "other").unwrap();
                // Tried, it would have failed for want of a CA; it is left for the next run instead.
                assert_eq!(
                    kinds(&done),
                    [("left", A)],
                    "type {instance_type:?}, held {held}"
                );
                assert_eq!(
                    fs::read(&path).unwrap(),
                    before,
                    "type {instance_type:?}, held {held}"
                );
            }
        }
    }

    #[test]
    fn a_refusal_removes_a_killed_placements_leftovers_first() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        other_ready(&c, Some("m9g.large"));
        write_state(
            &c,
            &[
                pending_sized(A, "other", Some("ec2"), "m"),
                ready(HELD, "other", 3600),
            ],
        );
        let folder = c.home.join(".agentspace").join("leases").join(A);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("id_ed25519"), b"k").unwrap();
        let aliases = c.ssh_dir.join("agentspace.d");
        fs::create_dir_all(&aliases).unwrap();
        let alias = aliases.join("agentspace-other-3f2a9c1e");
        fs::write(&alias, format!("# agentspace lease {A}; x\nHost y\n")).unwrap();
        let done = place_pending(&c, "other").unwrap();
        assert_eq!(kinds(&done), [("refused", A)]);
        assert!(!folder.exists());
        assert!(!alias.exists());
    }

    #[test]
    fn a_refusal_whose_leftovers_cannot_go_leaves_the_lease_pending() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        other_ready(&c, Some("m9g.large"));
        let path = write_state(
            &c,
            &[
                pending_sized(A, "other", Some("ec2"), "m"),
                ready(HELD, "other", 3600),
            ],
        );
        let before = fs::read(&path).unwrap();
        let aliases = c.ssh_dir.join("agentspace.d");
        fs::create_dir_all(&aliases).unwrap();
        let alias = aliases.join("agentspace-other-3f2a9c1e");
        fs::write(&alias, b"# a person's file\n").unwrap();
        let done = place_pending(&c, "other").unwrap();
        assert_eq!(kinds(&done), [("failed", A)]);
        assert_eq!(done.unplaced[0].message(), Some(crate::text::FOREIGN_ALIAS));
        assert!(alias.exists());
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    fn write_state(c: &Context, records: &[String]) -> PathBuf {
        fs::create_dir_all(&c.state_dir).unwrap();
        let path = c.state_dir.join("leases.json");
        fs::write(
            &path,
            format!(r#"{{"version":0,"leases":[{}]}}"#, records.join(",")),
        )
        .unwrap();
        path
    }

    #[test]
    fn a_places_ending_becomes_pendings_even_before_its_leftovers() {
        let f = failure(
            "It failed. No lease was recorded.".to_string(),
            vec!["~/x".to_string()],
        );
        let p = lease_failure(A.to_string(), f);
        assert_eq!(
            p.message,
            "It failed. The lease stays pending. Still there: ~/x."
        );
        let f = failure("It failed. No lease was recorded.".to_string(), Vec::new());
        assert_eq!(
            lease_failure(A.to_string(), f).message,
            "It failed. The lease stays pending."
        );
    }

    #[test]
    fn a_write_failure_names_the_why_and_the_leftovers_and_ends_pending() {
        let e = StoreError::Unwritable("the state folder is a file".to_string());
        let p = write_failure(A.to_string(), &e, &["~/x".to_string()]);
        assert_eq!(p.lease_id, A);
        assert_eq!(
            p.message,
            "The lease records could not be written: the state folder is a file. Still there: ~/x. The lease stays pending."
        );
    }

    #[test]
    fn a_host_that_is_not_ready_or_has_no_record_places_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let path = write_state(&c, &[pending(A, "other", Some("ec2"))]);
        let before = fs::read(&path).unwrap();
        assert_eq!(place_pending(&c, "other"), Ok(PendingPlaced::default()));
        fs::write(
            c.home.join(".agentspace").join("hosts.json"),
            r#"{"version":0,"hosts":[{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready"},{"project":"other","stack":"agentspace-host-other","state":"creating"}]}"#,
        )
        .unwrap();
        assert_eq!(place_pending(&c, "other"), Ok(PendingPlaced::default()));
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    #[test]
    fn a_registry_that_is_not_valid_fails_the_call() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        fs::create_dir_all(c.home.join(".agentspace")).unwrap();
        fs::write(c.home.join(".agentspace").join("hosts.json"), "{}").unwrap();
        let f = place_pending(&c, "swimcoach").unwrap_err();
        assert_eq!(
            f.message,
            "Host 'architect' of project 'swimcoach' could not be looked up: agentspace's host records are not valid. Every pending lease stays pending."
        );
    }

    #[test]
    fn a_state_file_that_is_not_valid_fails_the_call_and_is_not_written() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        swimcoach_host(&c);
        fs::create_dir_all(&c.state_dir).unwrap();
        fs::write(c.state_dir.join("leases.json"), "{").unwrap();
        let f = place_pending(&c, "swimcoach").unwrap_err();
        assert!(
            f.message
                .starts_with("The lease records could not be read: ")
        );
        assert_eq!(fs::read(c.state_dir.join("leases.json")).unwrap(), b"{");
    }

    #[test]
    fn every_lease_is_tried_once_and_a_failure_leaves_it_pending() {
        // No CA: each of the project's two leases fails, and the call goes on and succeeds with
        // none placed; the other project's and another driver's are never tried, and the file is
        // never written. The loop ends, so each lease was tried once.
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        swimcoach_host(&c);
        let path = write_state(
            &c,
            &[
                pending(A, "swimcoach", Some("ec2")),
                pending("5f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90", "other", Some("ec2")),
                pending(
                    "6f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90",
                    "swimcoach",
                    Some("x"),
                ),
                pending("7f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90", "swimcoach", None),
                pending(B, "swimcoach", Some("ec2")),
            ],
        );
        let before = fs::read(&path).unwrap();
        let done = place_pending(&c, "swimcoach").unwrap();
        assert_eq!(done.placed, 0);
        // swimcoach's record, at `m9g.xlarge`, meets `m`: both are tried, and fail.
        assert_eq!(kinds(&done), [("failed", A), ("failed", B)]);
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    #[test]
    fn a_killed_placements_leftovers_are_removed_before_issuing() {
        // No CA, so the lease fails at issue; its leftovers went first all the same.
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        swimcoach_host(&c);
        write_state(&c, &[pending(A, "swimcoach", Some("ec2"))]);
        let folder = c.home.join(".agentspace").join("leases").join(A);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("id_ed25519"), b"k").unwrap();
        let aliases = c.ssh_dir.join("agentspace.d");
        fs::create_dir_all(&aliases).unwrap();
        let alias = aliases.join("agentspace-swimcoach-3f2a9c1e");
        fs::write(&alias, format!("# agentspace lease {A}; x\nHost y\n")).unwrap();
        let done = place_pending(&c, "swimcoach").unwrap();
        assert_eq!(done.placed, 0);
        assert_eq!(done.unplaced.len(), 1);
        assert_eq!(done.unplaced[0].lease_id(), A);
        assert!(!folder.exists());
        assert!(!alias.exists());
    }

    #[test]
    fn a_foreign_alias_at_the_leases_place_is_a_failure_of_that_lease_and_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        swimcoach_host(&c);
        write_state(&c, &[pending(A, "swimcoach", Some("ec2"))]);
        let aliases = c.ssh_dir.join("agentspace.d");
        fs::create_dir_all(&aliases).unwrap();
        let alias = aliases.join("agentspace-swimcoach-3f2a9c1e");
        fs::write(&alias, b"# a person's file\n").unwrap();
        let done = place_pending(&c, "swimcoach").unwrap();
        assert_eq!(done.placed, 0);
        assert_eq!(done.unplaced.len(), 1);
        assert_eq!(done.unplaced[0].lease_id(), A);
        assert_eq!(done.unplaced[0].message(), Some(crate::text::FOREIGN_ALIAS));
        assert!(alias.exists());
    }

    // ---- v1.16: a lease that asks for a disk (D217 K3, D219 N3) -------------------------------

    /// `record`, asking for disks of 100 GiB by `names`.
    fn asking(record: String, names: &[&str]) -> String {
        let disks: Vec<String> = names
            .iter()
            .map(|name| format!(r#"{{"name":"{name}","gib":100}}"#))
            .collect();
        let disks = format!(r#","disks":[{}],"ttl_seconds""#, disks.join(","));
        record.replace(r#","ttl_seconds""#, &disks)
    }

    fn waiting(done: &PendingPlaced) -> Vec<(&str, Vec<&str>)> {
        done.waiting
            .iter()
            .map(|l| {
                let names = l.disks.iter().map(|d| d.name.as_str()).collect();
                (l.lease_id.as_str(), names)
            })
            .collect()
    }

    /// With no CA a lease that is tried fails, so "failed" is one the call would place. One that waits is
    /// neither tried nor named in `unplaced`, and nothing of it is written, its leftovers included.
    #[test]
    fn a_lease_that_asks_for_a_disk_is_tried_only_when_its_disks_are_said_to_be_ready() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        other_ready(&c, Some("m9g.xlarge"));
        let path = write_state(
            &c,
            &[
                asking(pending(C, "other", Some("ec2")), &["git-repo", "a-cache"]),
                pending(A, "other", Some("ec2")),
                asking(pending(B, "other", Some("ec2")), &["git-repo"]),
                // Of another driver, and of another project: never this host's.
                asking(pending(HELD, "other", Some("x")), &["git-repo"]),
                asking(
                    pending(
                        "9f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90",
                        "swimcoach",
                        Some("ec2"),
                    ),
                    &["git-repo"],
                ),
            ],
        );
        let before = fs::read(&path).unwrap();
        let folder = c.home.join(".agentspace").join("leases").join(C);
        fs::create_dir_all(&folder).unwrap();
        let key = HostKey::linux_arm64("other");
        let place = |ready: &[&str]| {
            let ready = ready.iter().map(|id| id.to_string()).collect();
            super::place_pending(&c, &key, &ready).unwrap()
        };
        let done = place(&[]);
        assert_eq!(kinds(&done), [("failed", A)]);
        let both = (C, vec!["git-repo", "a-cache"]);
        assert_eq!(waiting(&done), [both.clone(), (B, vec!["git-repo"])]);
        assert!(folder.exists());
        let done = place(&[B]);
        assert_eq!(kinds(&done), [("failed", A), ("failed", B)]);
        assert_eq!(waiting(&done), [both]);
        let done = place(&[B, C]);
        assert_eq!(kinds(&done), [("failed", C), ("failed", A), ("failed", B)]);
        assert!(waiting(&done).is_empty() && !folder.exists());
        assert_eq!(fs::read(&path).unwrap(), before);
        // The call every other caller makes has no lease whose disks are ready.
        assert_eq!(crate::place_pending_keyed(&c, &key).unwrap(), place(&[]));
    }

    /// Step 3 judges it as any other: one the host does not meet is left while nothing holds the host, and
    /// refused `no_capacity` while a live `ready` lease does, and never waits for its disk.
    #[test]
    fn a_lease_with_a_disk_that_the_host_does_not_meet_is_left_or_refused_as_any_other() {
        for held in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let c = ctx(dir.path());
            other_ready(&c, Some("m9g.xlarge"));
            let mut leases = vec![asking(
                pending_sized(A, "other", Some("ec2"), "l"),
                &["git-repo"],
            )];
            leases.extend(held.then(|| ready(HELD, "other", 3600)));
            let path = write_state(&c, &leases);
            let done = place_pending(&c, "other").unwrap();
            assert!(done.waiting.is_empty());
            assert_eq!(kinds(&done), [(if held { "refused" } else { "left" }, A)]);
            let after = &records(&path)[0];
            let code = after.reasons.as_ref().map(|r| r[0].code.as_str());
            assert_eq!(code, held.then_some("no_capacity"));
            assert_eq!(after.disks.len(), 1);
        }
    }

    /// A lease that asks for memory and a disk (D217 M2, K3): a host with the memory leaves it only its disk
    /// to wait for, and one without refuses it for the memory while another lease holds it, or leaves it for
    /// a run that changes the host, and then no disk of it is asked for.
    #[test]
    fn a_lease_with_memory_and_a_disk_waits_for_its_disk_only_on_a_host_with_the_memory() {
        for (host, held, want) in [
            ("m9g.xlarge", false, "waiting"),
            ("m9g.xlarge", true, "waiting"),
            // More than it asks.
            ("r9g.2xlarge", true, "waiting"),
            // The vCPUs of the size, and 8 GiB.
            ("c9g.xlarge", false, "left"),
            ("c9g.xlarge", true, "refused"),
        ] {
            let what = format!("{host} {held}");
            let dir = tempfile::tempdir().unwrap();
            let c = ctx(dir.path());
            other_ready(&c, Some(host));
            let lease = with_memory(pending(A, "other", Some("ec2")), 16);
            let lease = asking(lease, &["git-repo"]);
            let mut leases = vec![lease];
            leases.extend(held.then(|| ready(HELD, "other", 3600)));
            let path = write_state(&c, &leases);
            let done = place_pending(&c, "other").unwrap();
            if want == "waiting" {
                assert_eq!(waiting(&done), [(A, vec!["git-repo"])], "{what}");
                assert!(kinds(&done).is_empty(), "{what}");
                let set = HashSet::from([A.to_string()]);
                let done = super::place_pending(&c, &HostKey::linux_arm64("other"), &set).unwrap();
                assert_eq!(kinds(&done), [("failed", A)], "{what}");
                continue;
            }
            assert!(waiting(&done).is_empty(), "{what}");
            assert_eq!(kinds(&done), [(want, A)], "{what}");
            let after = &records(&path)[0];
            assert_eq!((after.memory_gib, after.disks.len()), (Some(16), 1));
            let reasons = after.reasons.as_ref().map(|r| {
                assert_eq!(r.len(), 1);
                (r[0].code.as_str(), r[0].message == less_than_asked("m", 16))
            });
            assert_eq!(reasons, held.then_some(("no_capacity", true)), "{what}");
        }
    }

    /// The plain call takes the set too, and passes over a lease that asks for a GPU whatever its disks.
    #[test]
    fn the_plain_call_waits_for_a_plain_leases_disk_alone() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        other_windows(&c, "g6.4xlarge");
        write_state(
            &c,
            &[
                asking(waits(A, "xl", Some("l4")), &["D"]),
                asking(waits(B, "xl", None), &["E"]),
                holds_windows(),
            ],
        );
        let key = HostKey::new("other", WIN);
        let done = place_plain(&c, &key, &HashSet::new()).unwrap();
        assert!(done.unplaced.is_empty());
        assert_eq!(waiting(&done), [(B, vec!["E"])]);
        let ready = [A, B].map(str::to_string).into();
        let done = place_plain(&c, &key, &ready).unwrap();
        assert_eq!(kinds(&done), [("failed", B)]);
        assert!(done.waiting.is_empty());
    }

    /// D219 N3: the one lease is answered with `unsupported_disk` and the message, its leftovers gone and
    /// nothing else of any record changed; one that is not `pending` there is none of the call's.
    #[test]
    fn one_lease_is_refused_for_its_disks_with_the_message_given() {
        const MESSAGE: &str = "Disk 'git-repo' cannot be added.";
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let path = write_state(
            &c,
            &[
                asking(pending(B, "other", Some("ec2")), &["git-repo"]),
                asking(pending(A, "other", Some("ec2")), &["git-repo"]),
                ready(HELD, "other", 3600),
            ],
        );
        let folder = c.home.join(".agentspace").join("leases").join(A);
        fs::create_dir_all(&folder).unwrap();
        let before = records(&path);
        let key = HostKey::linux_arm64("other");
        let refuse = |key: &HostKey, id: &str| crate::refuse_disks_keyed(&c, key, id, MESSAGE);
        for (key, id) in [
            (&key, HELD),
            (&key, C),
            (&HostKey::new("other", AMD), A),
            (&HostKey::linux_arm64("swimcoach"), A),
        ] {
            assert_eq!(refuse(key, id), Ok(None));
        }
        assert_eq!(records(&path), before);
        let refused = Unplaced::Refused {
            lease_id: A.to_string(),
        };
        assert_eq!(refuse(&key, A), Ok(Some(refused)));
        assert!(!folder.exists());
        let after = records(&path);
        let mut want = before.clone();
        want[1].state = "unsatisfiable".to_string();
        want[1].reasons = Some(vec![Reason {
            code: "unsupported_disk".to_string(),
            message: MESSAGE.to_string(),
        }]);
        assert_eq!(after, want);
        // It is answered once.
        assert_eq!(refuse(&key, A), Ok(None));
    }

    // ---- v1.11: no zone offers the type (D183 Z2) ---------------------------------------------

    /// What [`refuse_unoffered`] answered, as (kind, lease) pairs, in its order.
    fn answered(done: &[Unplaced]) -> Vec<(&str, &str)> {
        done.iter()
            .map(|u| {
                let kind = match u {
                    Unplaced::Failed(_) => "failed",
                    Unplaced::Refused { .. } => "refused",
                    Unplaced::Left { .. } => "left",
                };
                (kind, u.lease_id())
            })
            .collect()
    }

    /// Every `linux/arm64` type but `c9g.2xlarge`, `l`'s.
    fn all_but_l() -> Vec<String> {
        [
            "c9g.large",
            "c9g.xlarge",
            "c9g.4xlarge",
            "c9g.8xlarge",
            "c9g.16xlarge",
            "m9g.large",
            "m9g.xlarge",
            "m9g.2xlarge",
            "m9g.4xlarge",
            "m9g.8xlarge",
            "m9g.16xlarge",
            "r9g.large",
            "r9g.xlarge",
            "r9g.2xlarge",
            "r9g.4xlarge",
            "r9g.8xlarge",
            "r9g.16xlarge",
        ]
        .map(str::to_string)
        .to_vec()
    }

    #[test]
    fn only_the_keys_pending_leases_whose_type_is_unoffered_are_refused() {
        const E: &str = "5f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";
        const F: &str = "7f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";
        const G: &str = "9f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let path = write_state(
            &c,
            &[
                // Refused: the key's, this driver's, `l` is c9g.2xlarge, which is not offered.
                pending_sized(A, "other", Some("ec2"), "l"),
                // Left: `s` is c9g.large, which is offered.
                pending_sized(B, "other", Some("ec2"), "s"),
                // Left: another driver's, another platform's, another project's.
                pending_sized(C, "other", Some("x"), "l"),
                on(AMD, pending_sized(E, "other", Some("ec2"), "l")),
                pending_sized(F, "swimcoach", Some("ec2"), "l"),
                // Left: not pending, and a size outside SIZES.
                ready(HELD, "other", 3600),
                pending_sized(G, "other", Some("ec2"), "xxl"),
            ],
        );
        let before = records(&path);
        let done = refuse_unoffered(&c, &HostKey::linux_arm64("other"), &all_but_l()).unwrap();
        assert_eq!(answered(&done), [("refused", A)]);
        let after = records(&path);
        // Only the refused lease's `state` and `reasons` change, and no other record at all.
        let mut expected = before[0].clone();
        expected.state = "unsatisfiable".to_string();
        expected.reasons = Some(vec![Reason {
            code: "no_capacity".to_string(),
            message: "No capacity for project 'other' at size 'l': no zone of agentspace's current region offers it.".to_string(),
        }]);
        assert_eq!(after[0], expected);
        assert_eq!(after[1..], before[1..]);
    }

    #[test]
    fn every_unoffered_lease_is_refused_and_its_leftovers_removed() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let path = write_state(
            &c,
            &[
                pending_sized(A, "other", Some("ec2"), "l"),
                pending_sized(B, "other", Some("ec2"), "xl"),
            ],
        );
        let folder = c.home.join(".agentspace").join("leases").join(A);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("id_ed25519"), b"k").unwrap();
        let aliases = c.ssh_dir.join("agentspace.d");
        fs::create_dir_all(&aliases).unwrap();
        let alias = aliases.join("agentspace-other-3f2a9c1e");
        fs::write(&alias, format!("# agentspace lease {A}; x\nHost y\n")).unwrap();
        let done = refuse_unoffered(&c, &HostKey::linux_arm64("other"), &[]).unwrap();
        assert_eq!(answered(&done), [("refused", A), ("refused", B)]);
        assert!(!folder.exists());
        assert!(!alias.exists());
        let after = records(&path);
        assert!(after.iter().all(|r| r.state == "unsatisfiable"));
        assert_eq!(
            after[1].reasons.as_ref().unwrap()[0].message,
            "No capacity for project 'other' at size 'xl': no zone of agentspace's current region offers it."
        );
        // A second call finds nothing pending, and writes nothing.
        let written = fs::read(&path).unwrap();
        assert!(
            refuse_unoffered(&c, &HostKey::linux_arm64("other"), &[])
                .unwrap()
                .is_empty()
        );
        assert_eq!(fs::read(&path).unwrap(), written);
    }

    #[test]
    fn an_unoffered_lease_whose_leftovers_cannot_go_stays_pending_and_the_rest_go_on() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let path = write_state(
            &c,
            &[
                pending_sized(A, "other", Some("ec2"), "l"),
                pending_sized(B, "other", Some("ec2"), "l"),
            ],
        );
        let aliases = c.ssh_dir.join("agentspace.d");
        fs::create_dir_all(&aliases).unwrap();
        let alias = aliases.join("agentspace-other-3f2a9c1e");
        fs::write(&alias, b"# a person's file\n").unwrap();
        let done = refuse_unoffered(&c, &HostKey::linux_arm64("other"), &all_but_l()).unwrap();
        assert_eq!(answered(&done), [("failed", A), ("refused", B)]);
        assert_eq!(done[0].message(), Some(crate::text::FOREIGN_ALIAS));
        assert!(alias.exists());
        let after = records(&path);
        assert_eq!(after[0].state, "pending");
        assert_eq!(after[0].reasons, None);
        assert_eq!(after[1].state, "unsatisfiable");
    }

    #[test]
    fn a_size_with_no_type_in_the_column_is_never_refused() {
        // windows/amd64 has no type under `l` (D249 W1), so nothing offered or not can refuse one.
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let win = "windows/amd64";
        let path = write_state(
            &c,
            &[
                on(win, pending_sized(A, "other", Some("ec2"), "xs")),
                on(win, pending_sized(B, "other", Some("ec2"), "xl")),
                on(win, pending_sized(C, "other", Some("ec2"), "m")),
            ],
        );
        let done = refuse_unoffered(&c, &HostKey::new("other", win), &[]).unwrap();
        assert_eq!(answered(&done), [("refused", B)]);
        let after = records(&path);
        assert_eq!(after[0].state, "pending");
        assert_eq!(after[1].state, "unsatisfiable");
        assert_eq!(after[2].state, "pending");
        // On linux/amd64 `s` is c8a.large, offered here, so it is left.
        let path = write_state(&c, &[on(AMD, pending_sized(A, "other", Some("ec2"), "s"))]);
        let before = fs::read(&path).unwrap();
        let done =
            refuse_unoffered(&c, &HostKey::new("other", AMD), &["c8a.large".to_string()]).unwrap();
        assert!(done.is_empty());
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    #[test]
    fn a_key_that_is_not_valid_refuses_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let path = write_state(&c, &[pending_sized(A, "other", Some("ec2"), "l")]);
        let before = fs::read(&path).unwrap();
        let f = refuse_unoffered(&c, &HostKey::new("other", "linux/amd64/v3"), &[]).unwrap_err();
        assert_eq!(
            f.message,
            "The requested host could not be looked up: the platform is not in its normalized form. Every pending lease stays pending."
        );
        assert!(refuse_unoffered(&c, &HostKey::new("Other", "linux/arm64"), &[]).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    /// The architect's ruling A on D183 Z2 (2026-12-18): a lease refused for no zone is never tried
    /// again by what the driver does for pending leases. It is `unsatisfiable`, so
    /// `resize_target_keyed`, which a run's deploy step sizes by, no longer selects it;
    /// `place_pending`, a run's step 9, passes over it while it tries a lease still `pending`; and a
    /// second refusal finds nothing. `check_pending` is asked by the lease CLI's `get` for a lease
    /// stored `pending` alone (agentspace-cli's show.rs), so it is never asked for this one.
    #[test]
    fn a_lease_refused_for_no_zone_is_never_tried_again() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        // A host that meets both sizes, with no CA: a lease placement tries fails, and stays
        // `pending`, so a lease it tries is seen in its result.
        other_ready(&c, Some("m9g.4xlarge"));
        let path = write_state(
            &c,
            &[
                pending_sized(A, "other", Some("ec2"), "l"),
                pending_sized(B, "other", Some("ec2"), "m"),
            ],
        );
        let key = HostKey::linux_arm64("other");
        assert_eq!(
            crate::sizes::resize_target_keyed(&records(&path), &key),
            Some("c9g.2xlarge")
        );
        let done = refuse_unoffered(&c, &key, &all_but_l()).unwrap();
        assert_eq!(answered(&done), [("refused", A)]);
        let after = records(&path);
        assert_eq!(after[0].state, "unsatisfiable");
        // Only `m`'s type is selected now.
        assert_eq!(
            crate::sizes::resize_target_keyed(&after, &key),
            Some("c9g.xlarge")
        );
        let written = fs::read(&path).unwrap();
        let placed = place_pending(&c, "other").unwrap();
        assert_eq!(placed.placed, 0);
        assert_eq!(kinds(&placed), [("failed", B)]);
        assert_eq!(fs::read(&path).unwrap(), written);
        assert!(refuse_unoffered(&c, &key, &all_but_l()).unwrap().is_empty());
        assert_eq!(fs::read(&path).unwrap(), written);
    }

    // ---- v1.15: a lease that asks for a GPU (D206 G5, G6) -------------------------------------
    //
    // A lease the host meets is seen as `failed`: it was tried, and there is no CA here to issue
    // from. That one is then `ready` is a test only Windows runs (tests/pending_by_platform.rs).

    const WIN: &str = "windows/amd64";
    const E: &str = "5f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";
    const G: &str = "9f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";

    /// A `pending` lease of `other` on `windows/amd64`, asking for `gpu` when one is given.
    fn waits(id: &str, size: &str, gpu: Option<&str>) -> String {
        let record = on(WIN, pending_sized(id, "other", Some("ec2"), size))
            .replace("agent-linux", "agent-windows");
        match gpu {
            Some(g) => record.replace(
                r#","ttl_seconds""#,
                &format!(r#","gpu":"{g}","ttl_seconds""#),
            ),
            None => record,
        }
    }

    /// `other`'s `windows/amd64` host, `ready` at `instance_type`.
    fn other_windows(c: &Context, instance_type: &str) {
        fs::create_dir_all(c.home.join(".agentspace")).unwrap();
        fs::write(
            c.home.join(".agentspace").join("hosts.json"),
            format!(
                r#"{{"version":0,"hosts":[{{"project":"other","platform":"windows/amd64","stack":"agentspace-windows-amd64-host-other","state":"ready","instance_type":"{instance_type}"}}]}}"#
            ),
        )
        .unwrap();
    }

    fn holds_windows() -> String {
        on(WIN, ready(HELD, "other", 3600))
            .replace("agent-linux", "agent-windows")
            .replace(r#""user":"ubuntu""#, r#""user":"agent""#)
    }

    /// `before` with the leases of `refused` answered `no_capacity` with their messages, and no
    /// other member of any record changed.
    fn answered_with(before: &[Record], refused: &[(&str, &str)]) -> Vec<Record> {
        let mut expected = before.to_vec();
        for (id, message) in refused {
            let lease = expected.iter_mut().find(|r| r.id == *id).unwrap();
            lease.state = "unsatisfiable".to_string();
            lease.reasons = Some(vec![Reason {
                code: "no_capacity".to_string(),
                message: message.to_string(),
            }]);
        }
        expected
    }

    #[test]
    fn a_held_gpu_host_tries_what_it_meets_and_refuses_the_rest_with_places_messages() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        other_windows(&c, "g6.4xlarge");
        let path = write_state(
            &c,
            &[
                holds_windows(),
                waits(A, "2xl", None),
                waits(B, "xl", Some("l4")),
                waits(C, "xl", Some("l40s")),
                waits(E, "2xl", Some("l4")),
                waits(G, "xl", None),
            ],
        );
        let before = records(&path);
        let done = super::place_pending(&c, &HostKey::new("other", WIN), &HashSet::new()).unwrap();
        assert_eq!(
            kinds(&done),
            [
                ("failed", B),
                ("failed", G),
                ("refused", A),
                ("refused", C),
                ("refused", E)
            ]
        );
        assert_eq!(
            records(&path),
            answered_with(
                &before,
                &[
                    (
                        A,
                        "No capacity can be found for project 'other' at size '2xl': its host is serving other leases at a smaller size. Release them, or ask for a size they fit."
                    ),
                    (
                        C,
                        "No capacity can be found for project 'other' at size 'xl' with GPU 'l40s': its host is serving other leases without that GPU. Release them first."
                    ),
                    (
                        E,
                        "No capacity can be found for project 'other' at size '2xl': its host is serving other leases at a smaller size. Release them, or ask for a size they fit."
                    ),
                ]
            )
        );
    }

    #[test]
    fn a_gpu_lease_on_a_plain_host_is_refused_when_it_is_held_and_left_when_it_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        other_windows(&c, "m8a.8xlarge");
        let key = HostKey::new("other", WIN);
        let path = write_state(&c, &[waits(A, "xl", Some("l4"))]);
        let written = fs::read(&path).unwrap();
        let done = super::place_pending(&c, &key, &HashSet::new()).unwrap();
        assert_eq!(kinds(&done), [("left", A)]);
        assert_eq!(fs::read(&path).unwrap(), written);

        let path = write_state(&c, &[holds_windows(), waits(A, "xl", Some("l4"))]);
        let before = records(&path);
        let done = super::place_pending(&c, &key, &HashSet::new()).unwrap();
        assert_eq!(kinds(&done), [("refused", A)]);
        assert_eq!(
            records(&path),
            answered_with(
                &before,
                &[(
                    A,
                    "No capacity can be found for project 'other' at size 'xl' with GPU 'l4': its host is serving other leases without that GPU. Release them first."
                )]
            )
        );
    }

    /// A GPU lease that no run could place, which a hand edit makes, or an older build at a size no
    /// longer taken (D206 G4b), is neither placed nor answered, by `place_pending` or by a refusal of
    /// its model.
    #[test]
    fn a_gpu_lease_no_run_could_place_is_neither_placed_nor_answered() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        for have in ["g6.8xlarge", "m8a.8xlarge"] {
            other_windows(&c, have);
            let odd = [
                holds_windows(),
                waits(A, "xs", Some("l4")),
                waits(B, "s", Some("l4")),
                waits(C, "m", Some("l4")),
                waits(E, "l", Some("l4")),
            ];
            let path = write_state(&c, &odd);
            let written = fs::read(&path).unwrap();
            let key = HostKey::new("other", WIN);
            assert!(kinds(&super::place_pending(&c, &key, &HashSet::new()).unwrap()).is_empty());
            for zone in [None, Some("us-east-2a")] {
                assert!(
                    refuse_gpu_unoffered(&c, &key, "g6.4xlarge", zone)
                        .unwrap()
                        .is_empty()
                );
            }
            assert_eq!(fs::read(&path).unwrap(), written, "{have}");
        }
    }

    /// As above for a lease that asks for no GPU, which an older build could leave `pending` at a size
    /// `windows/amd64` does not take (D249 W1), beside a lease that the host does not meet and one
    /// it does: a run answers those two and says nothing of the first, held or not.
    #[test]
    fn a_plain_lease_at_a_size_with_no_type_there_is_neither_placed_nor_answered() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        other_windows(&c, "m8a.4xlarge");
        let key = HostKey::new("other", WIN);
        for size in ["xs", "s", "m"] {
            for (held, second) in [(true, "refused"), (false, "left")] {
                let mut leases = vec![waits(A, size, None), waits(B, "2xl", None)];
                if held {
                    leases.push(holds_windows());
                }
                let path = write_state(&c, &leases);
                let done = super::place_pending(&c, &key, &HashSet::new()).unwrap();
                assert_eq!(kinds(&done), [(second, B)], "{size}, held {held}");
                let after = records(&path);
                assert_eq!(after[0].state, "pending", "{size}, held {held}");
                assert!(after[0].reasons.is_none(), "{size}, held {held}");
            }
        }
    }

    /// D206 G4b: a run that finds a Windows host of a type the map no longer holds places nothing on it
    /// and refuses nothing, whether or not a live `ready` lease holds it: every lease waits for the run
    /// that resizes the host.
    #[test]
    fn a_windows_host_of_a_type_no_longer_mapped_leaves_every_lease_pending() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let key = HostKey::new("other", WIN);
        for have in [
            "m8a.large",
            "m8a.xlarge",
            "g6.xlarge",
            "g6.2xlarge",
            "g6e.xlarge",
            "g6e.2xlarge",
        ] {
            for held in [true, false] {
                other_windows(&c, have);
                let mut leases = vec![
                    waits(A, "xl", None),
                    waits(B, "xl", Some("l4")),
                    waits(C, "2xl", Some("l40s")),
                ];
                if held {
                    leases.push(holds_windows());
                }
                let path = write_state(&c, &leases);
                let written = fs::read(&path).unwrap();
                let done = super::place_pending(&c, &key, &HashSet::new()).unwrap();
                assert_eq!(
                    kinds(&done),
                    [("left", A), ("left", B), ("left", C)],
                    "{have}, held {held}"
                );
                assert_eq!(fs::read(&path).unwrap(), written, "{have}, held {held}");
            }
        }
    }

    /// A plain type was decided and is offered nowhere: a GPU lease made after that decision stays as
    /// it is, though its own type is in no list (D206 G6).
    #[test]
    fn a_refusal_for_a_plain_type_leaves_every_gpu_lease() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let path = write_state(
            &c,
            &[
                waits(A, "2xl", Some("l4")),
                waits(B, "2xl", None),
                waits(C, "xl", None),
            ],
        );
        let before = records(&path);
        let done = refuse_unoffered(
            &c,
            &HostKey::new("other", WIN),
            &["m8a.4xlarge".to_string()],
        )
        .unwrap();
        assert_eq!(answered(&done), [("refused", B)]);
        assert_eq!(
            records(&path),
            answered_with(
                &before,
                &[(
                    B,
                    "No capacity for project 'other' at size '2xl': no zone of agentspace's current region offers it."
                )]
            )
        );
    }

    /// A GPU type was decided and cannot be had: every lease of its model is refused, whatever its
    /// size, with the size that was asked for, and no other lease, project, platform or driver.
    #[test]
    fn a_refusal_for_a_gpu_type_refuses_its_model_whole_and_no_other() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        const OTHERS: &str = "af2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";
        const DRIVERS: &str = "bf2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";
        let seed = [
            holds_windows(),
            waits(A, "xl", Some("l4")),
            waits(B, "xl", None),
            waits(C, "2xl", Some("l40s")),
            waits(E, "2xl", Some("l4")),
            waits(G, "2xl", None),
            waits(OTHERS, "xl", Some("l4")).replace(r#""other""#, r#""another""#),
            waits(DRIVERS, "xl", Some("l4")).replace(r#""driver":"ec2""#, r#""driver":"x""#),
        ];
        let key = HostKey::new("other", WIN);
        for (zone, middle) in [
            (
                None,
                "no zone of agentspace's current region offers that GPU at size '2xl', the largest the waiting leases ask.",
            ),
            (
                Some("us-east-2b"),
                "its host is in zone 'us-east-2b', which does not offer that GPU at size '2xl', the largest the waiting leases ask.",
            ),
        ] {
            let path = write_state(&c, &seed);
            let before = records(&path);
            let done = refuse_gpu_unoffered(&c, &key, "g6.8xlarge", zone).unwrap();
            assert_eq!(answered(&done), [("refused", A), ("refused", E)]);
            let text = |size: &str| {
                format!("No capacity for project 'other' at size '{size}' with GPU 'l4': {middle}")
            };
            assert_eq!(
                records(&path),
                answered_with(&before, &[(A, &text("xl")), (E, &text("2xl"))])
            );
        }
        // A plain type, and one of the table on a Linux platform, name no model.
        let path = write_state(&c, &seed);
        let written = fs::read(&path).unwrap();
        for (on, instance_type) in [
            (WIN, "m8a.4xlarge"),
            (WIN, "g6.12xlarge"),
            (WIN, "g6.2xlarge"),
            (AMD, "g6.4xlarge"),
        ] {
            let key = HostKey::new("other", on);
            assert!(
                refuse_gpu_unoffered(&c, &key, instance_type, None)
                    .unwrap()
                    .is_empty()
            );
        }
        assert_eq!(fs::read(&path).unwrap(), written);
    }

    #[test]
    fn a_zone_that_lacks_a_twin_refuses_only_the_leases_that_need_it() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let key = HostKey::new("other", WIN);
        let fast = |lease: String| {
            lease.replace(r#""ttl_seconds""#, r#""fast_scratch":true,"ttl_seconds""#)
        };
        let seed = [
            waits(A, "xl", None),
            fast(waits(B, "xl", None)),
            fast(waits(E, "xl", Some("l4"))),
        ];
        for (zone, why) in [
            (
                None,
                "No zone of agentspace's current region offers the requested machine with fast scratch.",
            ),
            (
                Some("us-east-2a"),
                "Its host is in zone 'us-east-2a', which does not offer the requested machine with fast scratch.",
            ),
        ] {
            let path = write_state(&c, &seed);
            let before = records(&path);
            // A run that looked for ordinary types only knows nothing about the other two.
            assert!(
                refuse_unoffered(&c, &key, &["m8a.4xlarge".to_string()])
                    .unwrap()
                    .is_empty()
            );
            let done = refuse_gpu_unoffered(&c, &key, "m8id.4xlarge", zone).unwrap();
            assert!(matches!(done.as_slice(), [Unplaced::Refused { lease_id }] if lease_id == B));
            let message =
                format!("No capacity for project 'other' at size 'xl' with fast scratch. {why}");
            assert!(records(&path) == answered_with(&before, &[(B, &message)]));
        }
    }

    /// The architect's P3 case, through two decisions: a plain `2xl` beside an `l4` `xl` asks for
    /// `g6.8xlarge`; with that offered nowhere the `l4` lease alone is refused, and the plain one,
    /// still `pending`, then asks for `c8a.8xlarge`.
    #[test]
    fn a_plain_lease_beside_a_refused_gpu_lease_gets_a_plain_host_next() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let key = HostKey::new("other", WIN);
        let path = write_state(&c, &[waits(A, "2xl", None), waits(B, "xl", Some("l4"))]);
        let before = records(&path);
        let first = crate::sizes::resize_target_keyed(&before, &key).unwrap();
        assert_eq!(first, "g6.8xlarge");
        let done = refuse_gpu_unoffered(&c, &key, first, None).unwrap();
        assert_eq!(answered(&done), [("refused", B)]);
        let after = records(&path);
        assert_eq!(after[0], before[0]);
        assert_eq!(
            crate::sizes::resize_target_keyed(&after, &key),
            Some("c8a.8xlarge")
        );
    }

    // ---- v1.15: a lease that asks for a class (D206 G4c) ----------------------------------------

    /// As [`waits`], asking for `class`.
    fn of_class(id: &str, size: &str, class: &str) -> String {
        waits(id, size, None).replace(
            r#","ttl_seconds""#,
            &format!(r#","class":"{class}","ttl_seconds""#),
        )
    }

    /// The message of a lease of `class` at `size` that a held host has too little memory for (D206 G4f).
    fn less_memory(size: &str, class: &str) -> String {
        format!(
            "No capacity can be found for project 'other' at size '{size}' with class '{class}': its host is serving other leases with less memory. Release them, or ask for less memory: a smaller size, another class, or no class."
        )
    }

    /// What a run does with each kind of waiting lease on a `c8a.8xlarge` host: it tries those the host has
    /// the vCPUs and the memory for, and answers the rest with place's message while a lease holds it, or
    /// leaves them while none does. A record it does not place keeps its `class`.
    #[test]
    fn a_class_c_host_tries_what_fits_its_memory_and_refuses_the_rest_only_while_it_is_held() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let key = HostKey::new("other", WIN);
        other_windows(&c, "c8a.8xlarge");
        let seed = [
            waits(A, "2xl", None),
            of_class(B, "2xl", "c"),
            of_class(C, "2xl", "m"),
            of_class(E, "xl", "m"),
            of_class(G, "xl", "r"),
        ];
        let path = write_state(&c, &seed);
        let before = records(&path);
        assert_eq!(before[1].class.as_deref(), Some("c"));
        let done = super::place_pending(&c, &key, &HashSet::new()).unwrap();
        assert_eq!(
            kinds(&done),
            [
                ("failed", A),
                ("failed", B),
                ("failed", E),
                ("left", C),
                ("left", G)
            ]
        );
        assert_eq!(records(&path), before);

        let held: Vec<String> = seed.iter().cloned().chain([holds_windows()]).collect();
        let path = write_state(&c, &held);
        let before = records(&path);
        // The plain leases' own call judges a class lease as `place_pending` does.
        let done = place_plain(&c, &key, &HashSet::new()).unwrap();
        assert_eq!(
            kinds(&done),
            [
                ("failed", A),
                ("failed", B),
                ("failed", E),
                ("refused", C),
                ("refused", G)
            ]
        );
        assert_eq!(
            records(&path),
            answered_with(
                &before,
                &[(C, &less_memory("2xl", "m")), (G, &less_memory("xl", "r"))]
            )
        );
    }

    /// A class `c` lease that came while the run gave the host an `xl` type is refused as any larger one is
    /// once that host is held, and tried on every `2xl` host, a GPU one included. One at a size its class
    /// has no type for is neither tried nor answered.
    #[test]
    fn a_class_c_lease_is_tried_on_every_2xl_host_and_on_no_smaller_one() {
        for (have, want) in [
            ("m8a.8xlarge", "failed"),
            ("g6.8xlarge", "failed"),
            ("g6e.8xlarge", "failed"),
            ("m8a.4xlarge", "refused"),
            ("g6.4xlarge", "refused"),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let c = ctx(dir.path());
            other_windows(&c, have);
            let path = write_state(
                &c,
                &[
                    holds_windows(),
                    of_class(A, "2xl", "c"),
                    of_class(B, "xl", "c"),
                ],
            );
            let before = records(&path);
            let done =
                super::place_pending(&c, &HostKey::new("other", WIN), &HashSet::new()).unwrap();
            assert_eq!(kinds(&done), [(want, A)], "{have}");
            let smaller = "No capacity can be found for project 'other' at size '2xl': its host is serving other leases at a smaller size. Release them, or ask for a size they fit.";
            let refused = [(A, smaller)];
            let refused = if want == "refused" { &refused[..] } else { &[] };
            assert_eq!(records(&path), answered_with(&before, refused), "{have}");
        }
    }

    /// [`refuse_unoffered`] judges a class lease by its own type (D206 G4c, G4f), each way round: a plain
    /// `2xl` goes with class `c`'s, and class `m`'s and class `r`'s each by their own.
    #[test]
    fn an_unoffered_type_refuses_the_leases_that_ask_for_it_and_not_those_of_another_class() {
        const F: &str = "7f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";
        const NONE: &str = "No capacity for project 'other' at size '2xl': no zone of agentspace's current region offers it.";
        for (offered, refused) in [
            (
                &["m8a.4xlarge", "c8a.8xlarge"][..],
                &[(C, NONE), (F, NONE)][..],
            ),
            (
                &["m8a.4xlarge", "m8a.8xlarge", "r8a.8xlarge"][..],
                &[(A, NONE), (B, NONE)][..],
            ),
            (
                &["m8a.4xlarge", "m8a.8xlarge", "c8a.8xlarge", "r8a.8xlarge"][..],
                &[][..],
            ),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let c = ctx(dir.path());
            let path = write_state(
                &c,
                &[
                    of_class(A, "2xl", "c"),
                    waits(B, "2xl", None),
                    of_class(C, "2xl", "m"),
                    of_class(E, "xl", "m"),
                    // No type at its size, so never refused here.
                    of_class(G, "xl", "c"),
                    of_class(F, "2xl", "r"),
                ],
            );
            let before = records(&path);
            let offered: Vec<String> = offered.iter().map(|t| t.to_string()).collect();
            let done = refuse_unoffered(&c, &HostKey::new("other", WIN), &offered).unwrap();
            let ids: Vec<(&str, &str)> = refused.iter().map(|(id, _)| ("refused", *id)).collect();
            assert_eq!(answered(&done), ids, "{offered:?}");
            assert_eq!(records(&path), answered_with(&before, refused));
        }
    }

    /// A run at `4xl` (D206 G4d, G4f): a held `c8a.16xlarge` host is tried for every lease with no GPU but
    /// class `m`'s `4xl`, which it has too little memory for; and where no zone offers `c8a.16xlarge`, a
    /// plain `4xl` and class `c`'s are refused.
    #[test]
    fn a_c8a_16xlarge_host_tries_all_but_class_ms_4xl_and_one_unoffered_refuses_two_4xls() {
        const F: &str = "7f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";
        const NONE: &str = "No capacity for project 'other' at size '4xl': no zone of agentspace's current region offers it.";
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let key = HostKey::new("other", WIN);
        other_windows(&c, "c8a.16xlarge");
        let waiting = [
            waits(A, "4xl", None),
            of_class(B, "4xl", "c"),
            of_class(C, "4xl", "m"),
            of_class(E, "2xl", "c"),
            waits(F, "2xl", None),
        ];
        let held: Vec<String> = waiting.iter().cloned().chain([holds_windows()]).collect();
        let path = write_state(&c, &held);
        let before = records(&path);
        let done = super::place_pending(&c, &key, &HashSet::new()).unwrap();
        assert_eq!(
            kinds(&done),
            [
                ("failed", A),
                ("failed", B),
                ("failed", E),
                ("failed", F),
                ("refused", C)
            ]
        );
        assert_eq!(
            records(&path),
            answered_with(&before, &[(C, &less_memory("4xl", "m"))])
        );

        let path = write_state(&c, &waiting);
        let before = records(&path);
        let offered =
            ["m8a.4xlarge", "m8a.8xlarge", "m8a.16xlarge", "c8a.8xlarge"].map(str::to_string);
        let done = refuse_unoffered(&c, &key, &offered).unwrap();
        assert_eq!(answered(&done), [("refused", A), ("refused", B)]);
        assert_eq!(
            records(&path),
            answered_with(&before, &[(A, NONE), (B, NONE)])
        );
    }

    // ---- v1.16: a lease that asks for memory (D217 M2, M3; #0608) -------------------------------

    /// `record`, asking for `gib` GiB of memory.
    fn with_memory(record: String, gib: u32) -> String {
        record.replace(
            r#","ttl_seconds""#,
            &format!(r#","memory_gib":{gib},"ttl_seconds""#),
        )
    }

    /// The message of a lease of `size` that asks for `gib` GiB, which a held host has too little of.
    fn less_than_asked(size: &str, gib: u32) -> String {
        format!(
            "No capacity can be found for project 'other' at size '{size}' with {gib} GiB of memory: its host is serving other leases with less memory. Release them, or ask for less memory."
        )
    }

    /// What a run does with each kind of waiting lease on a host of `c9g.xlarge`, 4 vCPUs and 8 GiB: it tries
    /// those the host has the memory for, and **never one it has too little for**, which it answers with
    /// place's message while a lease holds the host and leaves while none does. A lease with more memory
    /// than its size can have, which only a hand edit makes, is neither tried nor answered.
    #[test]
    fn a_run_tries_only_the_leases_whose_memory_the_host_has() {
        const F: &str = "7f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        other_ready(&c, Some("c9g.xlarge"));
        let sized = |id, size| pending_sized(id, "other", Some("ec2"), size);
        let seed = [
            with_memory(sized(A, "m"), 16),
            with_memory(sized(B, "m"), 8),
            with_memory(sized(C, "s"), 8),
            with_memory(sized(E, "s"), 9),
            with_memory(sized(F, "l"), 8),
            with_memory(sized(G, "m"), 33),
        ];
        let path = write_state(&c, &seed);
        let before = records(&path);
        assert_eq!(before[0].memory_gib, Some(16));
        let done = place_pending(&c, "other").unwrap();
        assert_eq!(done.placed, 0);
        assert_eq!(
            kinds(&done),
            [
                ("failed", B),
                ("failed", C),
                ("left", A),
                ("left", E),
                ("left", F)
            ]
        );
        assert_eq!(records(&path), before, "Each keeps its memory");

        let held: Vec<String> = seed
            .iter()
            .cloned()
            .chain([ready(HELD, "other", 3600)])
            .collect();
        let path = write_state(&c, &held);
        let before = records(&path);
        let done = place_pending(&c, "other").unwrap();
        assert_eq!(
            kinds(&done),
            [
                ("failed", B),
                ("failed", C),
                ("refused", A),
                ("refused", E),
                ("refused", F)
            ]
        );
        let smaller = "No capacity can be found for project 'other' at size 'l': its host is serving other leases at a smaller size. Release them, or ask for a size they fit.";
        assert_eq!(
            records(&path),
            answered_with(
                &before,
                &[
                    (A, &less_than_asked("m", 16)),
                    (E, &less_than_asked("s", 9)),
                    (F, smaller)
                ]
            )
        );
    }

    /// Once a run has given the host the type the waiting leases ask for, it tries every one of them: the
    /// record passes through the run whole.
    #[test]
    fn the_type_a_run_gives_for_a_memory_meets_every_lease_that_set_it() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let path = write_state(
            &c,
            &[
                with_memory(pending_sized(A, "other", Some("ec2"), "m"), 32),
                pending_sized(B, "other", Some("ec2"), "l"),
            ],
        );
        let key = HostKey::linux_arm64("other");
        let target = crate::sizes::resize_target_keyed(&records(&path), &key);
        assert_eq!(target, Some("m9g.2xlarge"));
        other_ready(&c, target);
        let before = records(&path);
        let done = place_pending(&c, "other").unwrap();
        assert_eq!(kinds(&done), [("failed", A), ("failed", B)]);
        assert_eq!(records(&path), before);
    }

    /// A GPU lease's memory is its machine's: on a held host of its own model it is tried when the host has
    /// it, and one past its GPU's type at its size is neither tried nor answered, though a larger host of
    /// the model has the memory. The refusal for a held host whose GPU cannot be set up passes over it too.
    #[test]
    fn a_gpu_leases_memory_is_judged_too() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let key = HostKey::new("other", WIN);
        other_windows(&c, "g6.8xlarge");
        let seed = [
            with_memory(waits(A, "xl", Some("l4")), 64),
            with_memory(waits(B, "xl", Some("l4")), 65),
            with_memory(waits(C, "2xl", Some("l4")), 128),
            with_memory(waits(E, "xl", None), 128),
            with_memory(waits(G, "2xl", None), 129),
            holds_windows(),
        ];
        let path = write_state(&c, &seed);
        let before = records(&path);
        let done = super::place_pending(&c, &key, &HashSet::new()).unwrap();
        assert_eq!(
            kinds(&done),
            [("failed", A), ("failed", C), ("failed", E), ("refused", G)]
        );
        let less = less_than_asked("2xl", 129);
        assert_eq!(records(&path), answered_with(&before, &[(G, &less)]));

        write_state(&c, &seed);
        let done = refuse_gpu_held(&c, &key).unwrap();
        assert_eq!(answered(&done), [("refused", A), ("refused", C)]);
        write_state(&c, &seed);
        let done = refuse_gpu_unoffered(&c, &key, "g6.8xlarge", None).unwrap();
        assert_eq!(answered(&done), [("refused", A), ("refused", C)]);
    }

    /// [`refuse_unoffered`] judges a lease by its own type, its memory included (D217 M2): one whose memory's
    /// type no zone offers is refused with its memory named, beside a plain one of its size that is offered,
    /// and the other way round. A memory its size's own type has is that lease's own, and keeps that message.
    #[test]
    fn an_unoffered_memorys_type_refuses_the_leases_that_ask_for_it_and_no_other() {
        let with_16 = "No capacity for project 'other' at size 'm' with 16 GiB of memory: no zone of agentspace's current region offers it.";
        let plain = "No capacity for project 'other' at size 'm': no zone of agentspace's current region offers it.";
        for (offered, refused) in [
            (&["c9g.xlarge", "r9g.xlarge"][..], &[(A, with_16)][..]),
            (
                &["m9g.xlarge", "r9g.xlarge"][..],
                &[(B, plain), (C, plain)][..],
            ),
            (&["c9g.xlarge", "m9g.xlarge", "r9g.xlarge"][..], &[][..]),
            (
                &["m9g.large", "c9g.2xlarge"][..],
                &[
                    (A, with_16),
                    (B, plain),
                    (C, plain),
                    (
                        E,
                        "No capacity for project 'other' at size 'm' with 32 GiB of memory: no zone of agentspace's current region offers it.",
                    ),
                ][..],
            ),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let c = ctx(dir.path());
            let m = |id| pending_sized(id, "other", Some("ec2"), "m");
            let path = write_state(
                &c,
                &[
                    with_memory(m(A), 16),
                    m(B),
                    with_memory(m(C), 8),
                    with_memory(m(E), 32),
                    // No type at its size, so never refused here.
                    with_memory(m(G), 33),
                ],
            );
            let before = records(&path);
            let offered: Vec<String> = offered.iter().map(|t| t.to_string()).collect();
            let done = refuse_unoffered(&c, &HostKey::linux_arm64("other"), &offered).unwrap();
            let ids: Vec<(&str, &str)> = refused.iter().map(|(id, _)| ("refused", *id)).collect();
            assert_eq!(answered(&done), ids, "{offered:?}");
            assert_eq!(records(&path), answered_with(&before, refused));
        }
    }

    /// The two refusals of GPU leases leave every class lease.
    #[test]
    fn a_refusal_of_gpu_leases_leaves_a_class_lease() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let key = HostKey::new("other", WIN);
        let path = write_state(
            &c,
            &[
                holds_windows(),
                of_class(A, "2xl", "c"),
                waits(B, "2xl", Some("l4")),
            ],
        );
        let before = records(&path);
        let done = refuse_gpu_unoffered(&c, &key, "g6.8xlarge", None).unwrap();
        assert_eq!(answered(&done), [("refused", B)]);
        assert_eq!(records(&path)[1], before[1]);
        let path = write_state(
            &c,
            &[
                holds_windows(),
                of_class(A, "2xl", "c"),
                waits(B, "2xl", Some("l4")),
            ],
        );
        let done = refuse_gpu_held(&c, &key).unwrap();
        assert_eq!(answered(&done), [("refused", B)]);
        assert_eq!(records(&path)[1], before[1]);
    }

    /// D206 N3's rule is place's alone: a run places a GPU lease on a host whose record holds no
    /// `full_run_at`, as every host's does until its first full run ends.
    #[test]
    fn a_gpu_lease_is_tried_on_a_host_with_no_full_run_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let key = HostKey::new("other", WIN);
        for held in [false, true] {
            other_windows(&c, "g6.8xlarge");
            let registry = hosts::read(&c.home).unwrap();
            assert_eq!(registry.hosts[0].full_run_at, None);
            let mut leases = vec![waits(A, "2xl", Some("l4")), waits(B, "xl", Some("l4"))];
            if held {
                leases.push(holds_windows());
            }
            write_state(&c, &leases);
            let done = super::place_pending(&c, &key, &HashSet::new()).unwrap();
            assert_eq!(kinds(&done), [("failed", A), ("failed", B)], "held {held}");
        }
    }

    /// T1, contract and driver.md's bytes.
    fn without_that_gpu(size: &str, gpu: &str) -> String {
        format!(
            "No capacity can be found for project 'other' at size '{size}' with GPU '{gpu}': its host is serving other leases without that GPU. Release them first."
        )
    }

    /// The lease state file's text from each record's ID to the next one's, in order.
    fn record_texts(path: &Path) -> Vec<String> {
        let text = fs::read_to_string(path).unwrap();
        let mark = ["\"id\": \"", "\"id\":\""]
            .into_iter()
            .find(|m| text.contains(m))
            .unwrap();
        text.split(mark).skip(1).map(str::to_string).collect()
    }

    /// Writes the lease state file again as the program writes it, so that a record left alone keeps
    /// its bytes when another one changes.
    fn as_the_program_writes_it(c: &Context) {
        let guard = agentspace_state::lock(&c.state_dir).unwrap();
        let file = agentspace_state::read(&c.state_dir).unwrap();
        agentspace_state::write(&c.state_dir, &file, &guard).unwrap();
    }

    /// D206 N3: while another live `ready` lease holds the host, every `pending` GPU lease of the key
    /// that a run could place is refused, of either model, each with its own size and GPU, whatever the
    /// host's record says, and every other record is left byte for byte.
    #[test]
    fn a_held_host_whose_gpu_cannot_be_set_up_refuses_every_gpu_lease_and_no_other() {
        const OTHERS: &str = "af2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";
        const DRIVERS: &str = "bf2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";
        const LINUX: &str = "cf2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";
        const ODD: &str = "df2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let path = write_state(
            &c,
            &[
                holds_windows(),
                waits(A, "2xl", Some("l4")),
                waits(B, "xl", None),
                waits(C, "2xl", Some("l40s")),
                on(AMD, pending_sized(LINUX, "other", Some("ec2"), "m")),
                waits(ODD, "xs", Some("l4")),
                waits(OTHERS, "xl", Some("l4")).replace(r#""other""#, r#""another""#),
                waits(DRIVERS, "xl", Some("l4")).replace(r#""driver":"ec2""#, r#""driver":"x""#),
                waits(E, "xl", Some("l4")),
            ],
        );
        as_the_program_writes_it(&c);
        let before = records(&path);
        let bytes_before = record_texts(&path);
        // No host record exists at all, so none is read.
        let key = HostKey::new("other", WIN);
        let done = refuse_gpu_held(&c, &key).unwrap();
        let bytes_after = record_texts(&path);
        assert_eq!(bytes_before.len(), 9);
        for (was, is) in bytes_before.iter().zip(&bytes_after) {
            let refused = [A, C, E].iter().any(|id| was.starts_with(id));
            assert_eq!(was != is, refused, "{was} became {is}");
        }
        assert_eq!(
            answered(&done),
            [("refused", A), ("refused", C), ("refused", E)]
        );
        assert_eq!(
            records(&path),
            answered_with(
                &before,
                &[
                    (A, &without_that_gpu("2xl", "l4")),
                    (C, &without_that_gpu("2xl", "l40s")),
                    (E, &without_that_gpu("xl", "l4")),
                ]
            )
        );
        assert!(!c.home.join(".agentspace").join("hosts.json").exists());
        // A second call finds none left, and writes nothing.
        let written = fs::read(&path).unwrap();
        assert!(refuse_gpu_held(&c, &key).unwrap().is_empty());
        assert_eq!(fs::read(&path).unwrap(), written);
    }

    /// The function's public name does the same, for the run that calls it (#0550).
    #[test]
    fn the_public_refusal_for_a_held_host_is_this_one() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let path = write_state(&c, &[holds_windows(), waits(A, "xl", Some("l40s"))]);
        let before = records(&path);
        let done = crate::refuse_gpu_held_keyed(&c, &HostKey::new("other", WIN)).unwrap();
        assert_eq!(answered(&done), [("refused", A)]);
        assert_eq!(
            records(&path),
            answered_with(&before, &[(A, &without_that_gpu("xl", "l40s"))])
        );
    }

    /// Nothing is refused, and no byte written, while no live `ready` lease of the project on the
    /// platform holds the host: with none at all, an expired one, a `pending` one, and one of another
    /// platform or another project.
    #[test]
    fn a_gpu_lease_is_not_refused_while_no_live_ready_lease_holds_the_host() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let expired = on(WIN, ready(HELD, "other", -1));
        let another_platform = ready(HELD, "other", 3600);
        let another_project = on(WIN, ready(HELD, "another", 3600));
        for (what, other) in [
            ("none", None),
            ("expired", Some(expired)),
            ("pending", Some(waits(HELD, "xl", None))),
            ("another platform's", Some(another_platform)),
            ("another project's", Some(another_project)),
        ] {
            let mut leases = vec![waits(A, "xl", Some("l4")), waits(C, "2xl", Some("l40s"))];
            leases.extend(other);
            let path = write_state(&c, &leases);
            let written = fs::read(&path).unwrap();
            let done = refuse_gpu_held(&c, &HostKey::new("other", WIN)).unwrap();
            assert!(done.is_empty(), "{what}");
            assert_eq!(fs::read(&path).unwrap(), written, "{what}");
        }
    }

    /// Each lease is judged by the file read in its own hold: once the lease that held the host is gone
    /// between two holds, the leases not yet judged stay `pending`. The first lease's own files cannot
    /// go, so its hold writes nothing over the file changed meanwhile.
    #[test]
    fn a_hold_that_finds_the_host_no_longer_held_refuses_nothing_more() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let key = HostKey::new("other", WIN);
        let waiting = [waits(A, "xl", Some("l4")), waits(C, "xl", Some("l40s"))];
        let [a, b] = waiting.clone();
        let path = write_state(&c, &[holds_windows(), a, b]);
        let aliases = c.ssh_dir.join("agentspace.d");
        fs::create_dir_all(&aliases).unwrap();
        fs::write(
            aliases.join("agentspace-other-3f2a9c1e"),
            b"# a person's file\n",
        )
        .unwrap();
        let asks_gpu_as_the_holder_goes = |r: &Record| {
            // The first hold has read the file by now, and the next one reads it again.
            write_state(&c, &waiting);
            r.gpu.is_some()
        };
        let done = refuse_each_while(
            &c,
            &key,
            &|leases| holds_host(leases, &key, now()),
            &asks_gpu_as_the_holder_goes,
            NO_CAPACITY,
            &|_| "Why.".to_string(),
        )
        .unwrap();
        assert_eq!(answered(&done), [("failed", A)]);
        assert!(records(&path).iter().all(|r| r.state == "pending"));
        assert_eq!(records(&path).len(), 2);
    }

    /// Its leftovers and failures are [`refuse_unoffered`]'s: a killed placement's files go first, one
    /// that cannot go leaves that lease `pending` and stops no other, and a key that is not valid
    /// refuses nothing.
    #[test]
    fn a_held_hosts_refusal_removes_leftovers_and_one_failure_stops_no_other() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let path = write_state(
            &c,
            &[
                holds_windows(),
                waits(A, "xl", Some("l4")),
                waits(B, "xl", Some("l4")),
            ],
        );
        let before = records(&path);
        let aliases = c.ssh_dir.join("agentspace.d");
        fs::create_dir_all(&aliases).unwrap();
        let foreign = aliases.join("agentspace-other-3f2a9c1e");
        fs::write(&foreign, b"# a person's file\n").unwrap();
        let folder = c.home.join(".agentspace").join("leases").join(B);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("id_ed25519"), b"k").unwrap();
        let done = refuse_gpu_held(&c, &HostKey::new("other", WIN)).unwrap();
        assert_eq!(answered(&done), [("failed", A), ("refused", B)]);
        assert_eq!(done[0].message(), Some(crate::text::FOREIGN_ALIAS));
        assert!(foreign.exists());
        assert!(!folder.exists());
        assert_eq!(
            records(&path),
            answered_with(&before, &[(B, &without_that_gpu("xl", "l4"))])
        );
        let written = fs::read(&path).unwrap();
        for key in [
            HostKey::new("other", "windows/amd64/v3"),
            HostKey::new("Other", WIN),
        ] {
            assert!(refuse_gpu_held(&c, &key).is_err());
        }
        assert_eq!(fs::read(&path).unwrap(), written);
    }

    /// A killed placement's key for the lease `id`, which a placement that tries the lease removes.
    fn leftover_key(c: &Context, id: &str) -> PathBuf {
        let folder = c.home.join(".agentspace").join("leases").join(id);
        fs::create_dir_all(&folder).unwrap();
        let key = folder.join("id_ed25519");
        fs::write(&key, b"k").unwrap();
        key
    }

    /// D206 N3, step 2: on a GPU host that meets both, `place_plain` tries the plain lease alone, and the
    /// GPU lease keeps its record and its files and is not named, whether or not another lease holds the
    /// host. `place_pending` on the same state tries both.
    #[test]
    fn placing_the_plain_leases_never_tries_a_gpu_lease_the_host_meets() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let key = HostKey::new("other", WIN);
        for held in [true, false] {
            other_windows(&c, "g6.8xlarge");
            let mut leases = vec![waits(A, "xl", Some("l4")), waits(B, "xl", None)];
            if held {
                leases.push(holds_windows());
            }
            let path = write_state(&c, &leases);
            let written = fs::read(&path).unwrap();
            let (of_gpu, of_plain) = (leftover_key(&c, A), leftover_key(&c, B));
            let done = place_plain(&c, &key, &HashSet::new()).unwrap();
            assert_eq!(kinds(&done), [("failed", B)], "held {held}");
            assert!(of_gpu.exists(), "held {held}");
            assert!(!of_plain.exists(), "held {held}");
            assert_eq!(fs::read(&path).unwrap(), written, "held {held}");
            let done = super::place_pending(&c, &key, &HashSet::new()).unwrap();
            assert_eq!(kinds(&done), [("failed", A), ("failed", B)], "held {held}");
            assert!(!of_gpu.exists(), "held {held}");
        }
    }

    /// D206 N3, step 3: a plain lease too large for a held GPU host is refused with place's message, and
    /// one of a host nothing holds is left for the next run. A GPU lease the host does not meet, by its
    /// size or by its model, keeps every byte of its record and is not named, where `place_pending`
    /// answers it.
    #[test]
    fn placing_the_plain_leases_never_answers_a_gpu_lease_the_host_does_not_meet() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        let key = HostKey::new("other", WIN);
        for held in [true, false] {
            other_windows(&c, "g6.4xlarge");
            let mut leases = vec![
                waits(A, "2xl", Some("l4")),
                waits(B, "2xl", None),
                waits(C, "xl", Some("l40s")),
            ];
            if held {
                leases.push(holds_windows());
            }
            let path = write_state(&c, &leases);
            as_the_program_writes_it(&c);
            let before = records(&path);
            let bytes_before = record_texts(&path);
            let kind = if held { "refused" } else { "left" };
            let done = place_plain(&c, &key, &HashSet::new()).unwrap();
            assert_eq!(kinds(&done), [(kind, B)], "held {held}");
            let bytes_after = record_texts(&path);
            assert_eq!(bytes_before.len(), leases.len());
            for (was, is) in bytes_before.iter().zip(&bytes_after) {
                assert_eq!(was != is, held && was.starts_with(B), "{was} became {is}");
            }
            let too_large = "No capacity can be found for project 'other' at size '2xl': its host is serving other leases at a smaller size. Release them, or ask for a size they fit.";
            let refused: &[(&str, &str)] = if held { &[(B, too_large)] } else { &[] };
            assert_eq!(records(&path), answered_with(&before, refused));

            write_state(&c, &leases);
            let done = super::place_pending(&c, &key, &HashSet::new()).unwrap();
            assert_eq!(
                kinds(&done),
                [(kind, A), (kind, B), (kind, C)],
                "held {held}"
            );
        }
    }

    /// The function's public name does the same, for the run that calls it (#0550), and a key that is
    /// not valid fails it.
    #[test]
    fn the_public_placing_of_the_plain_leases_is_this_one() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        other_windows(&c, "g6.4xlarge");
        let path = write_state(
            &c,
            &[
                holds_windows(),
                waits(A, "xl", Some("l4")),
                waits(B, "xl", None),
                waits(C, "xl", Some("l40s")),
                waits(E, "2xl", None),
            ],
        );
        let done =
            crate::place_plain_keyed(&c, &HostKey::new("other", WIN), &HashSet::new()).unwrap();
        assert_eq!(kinds(&done), [("failed", B), ("refused", E)]);
        let written = fs::read(&path).unwrap();
        assert!(
            crate::place_plain_keyed(&c, &HostKey::new("Other", WIN), &HashSet::new()).is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), written);
    }

    /// swimcoach's record alone, `ready` at `m9g.xlarge`.
    fn swimcoach_host(c: &Context) {
        fs::create_dir_all(c.home.join(".agentspace")).unwrap();
        fs::write(
            c.home.join(".agentspace").join("hosts.json"),
            r#"{"version":0,"hosts":[{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready","instance_type":"m9g.xlarge"}]}"#,
        )
        .unwrap();
    }
}
