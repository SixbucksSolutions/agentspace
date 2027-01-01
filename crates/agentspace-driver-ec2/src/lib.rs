//! agentspace-driver-ec2 (docs/driver.md, "The EC2 driver"; docs/decisions.md, D38, D48): the one
//! driver v0 has. It places, renews and releases a lease on the caller's machine, from the
//! credential crate and the alias crate, and answers through the pinned `agentspace-driver-api`
//! trait. From v0.07 it places a lease by its project's host, through agentspace-hosts, answers
//! `pending` or `no_capacity` for a project whose host is not `ready`, starts a provisioning run
//! through agentspace-detach, and places the `pending` leases once a run has made the host
//! ([`place_pending`]). From v0.12 it supports three platforms, `linux/arm64`, `linux/amd64` and
//! `windows/amd64`, each with its own profile, login user and column of the size map, and keys a
//! host by its project and its platform (D91, D93, D94, D95). From v1.13 it says when it does not
//! know a project, one with neither a host on the lease's platform nor an entry on the project list
//! (D191 U1).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **The driver MUST NOT read an environment variable, write to stdout or stderr, or prompt.**
//!   Everything it needs comes in the [`Context`], or, for the
//!   sign-in check, through the CLI's own variable lookup.
//! - **A message MUST NOT name the driver, its backend, or a path** (D1), except a home-relative
//!   leftover, or an alias file outside the home folder named as `the host alias file <alias>`.
//! - **A function MUST NOT panic on any input.**
//! - **Place MUST follow state.md's "Creation, in order"**, and a failed place MUST remove what it
//!   made and keep the `Include` line, any backup and `agentspace.d`.

#![forbid(unsafe_code)]

pub mod console_name;
mod host;
pub mod limits;
#[cfg(test)]
#[path = "../tests/common/look.rs"]
mod look;
mod observe;
mod ops;
mod pending;
mod reasons;
#[cfg(test)]
mod release_tests;
mod sign_in;
mod sizes;
mod stable;
mod stop;
mod text;
mod walk;

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use agentspace_detach::Detach;
use agentspace_driver_api::{
    Context, Driver, Failure, LeaseRef, Observation, ObserveRequest, PendingCheck, PlaceRequest,
    Placed, ProjectCheck, Renewal, SetupCheck, SignIn,
};

use crate::walk::Walker;

pub use crate::host::host_conflict;
pub use crate::sizes::{
    Asks, CLASSES, GPUS, SIZES, class_sizes_on, class_type_on, gpu_ladder_on, gpu_of_family_on,
    gpu_of_type, gpu_sizes_on, gpu_type_on, has_fast_scratch_on, instance_type_for,
    instance_type_on, is_latest_family_on, is_mapped_on, latest_families_on, lease_type_on, meets,
    meets_lease_on, meets_on, memory_ladder_on, needs_zone_check, plan_size_on, read_as,
    resize_target, resize_target_keyed, size_of_type, sizes_on, smallest_size_on, types_on,
};
// A project's stable alias (docs/state.md, "A project's stable alias"; D118), which the lease CLI
// keeps for `create`, `renew` and `release` and `place_pending` for a run: not a driver operation.
pub use crate::stable::{is_ec2_lease, keep_stable_alias, stable_lease};
pub use agentspace_alias::{StableDone, StableWhy};
// The one line `agentspace-operator down -Unleased` adds to `release.log` as it ends (docs/state.md,
// "The release log"; D175 K14), through the one writer of that file: not a driver operation.
pub use crate::walk::append_host_line;

use agentspace_hosts::HostKey;

/// The driver's name, which the CLI stores with every lease it places (driver.md, The driver's
/// name). `place_pending` places only the records that carry it.
pub(crate) const NAME: &str = "ec2";

/// The EC2 driver. It holds the detached start it uses for a provisioning run, and two things a test
/// can narrow: where a release walks for clients, and how long the sign-in check may take.
/// Everything else it needs comes with each call.
#[derive(Clone)]
pub struct Ec2Driver {
    detach: Arc<dyn Detach + Send + Sync>,
    walk: Walker,
    sign_in_bound: Duration,
}

/// Prints the type's name alone: the detached start has nothing a reader needs.
impl std::fmt::Debug for Ec2Driver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ec2Driver { .. }")
    }
}

impl Default for Ec2Driver {
    fn default() -> Self {
        Ec2Driver::new()
    }
}

impl Ec2Driver {
    /// A new driver, which starts a provisioning run through WMI's `Win32_Process.Create` on
    /// Windows (`WmiDetach`), and starts none elsewhere (`NoDetach`).
    pub fn new() -> Self {
        #[cfg(windows)]
        let detach: Arc<dyn Detach + Send + Sync> = Arc::new(agentspace_detach::WmiDetach);
        #[cfg(not(windows))]
        let detach: Arc<dyn Detach + Send + Sync> = Arc::new(agentspace_detach::NoDetach);
        Ec2Driver::with_detach(detach)
    }

    /// A driver that starts a provisioning run through `detach`: the seam through which a test
    /// stands in a fake start.
    pub fn with_detach(detach: Arc<dyn Detach + Send + Sync>) -> Ec2Driver {
        Ec2Driver {
            detach,
            walk: Walker::default(),
            sign_in_bound: sign_in::BOUND,
        }
    }

    /// TEST-ONLY. The same driver, whose release walks for the alias's clients through
    /// `agentspace_connections::end_alias_clients_under`: a process is a client only when its
    /// executable is inside `dir`, besides every rule of driver.md's section. A test that releases
    /// a lease MUST use it, over a throwaway folder and with a lease ID drawn at random for the run
    /// (driver.md, "How it is checked"). The product never calls it.
    #[doc(hidden)]
    #[must_use = "It gives back a changed value, and changes nothing by itself"]
    pub fn with_walk_under(mut self, dir: impl Into<std::path::PathBuf>) -> Ec2Driver {
        self.walk = self.walk.scoped_to(dir.into());
        self
    }

    /// TEST-ONLY. The same driver, whose release gives `seen` what each of its walks gave back, as it
    /// returns, so that a test that fails can say what the walks did. `seen` MUST NOT print a process
    /// ID, a path or an environment value. The product never calls it.
    #[doc(hidden)]
    #[must_use = "It gives back a changed value, and changes nothing by itself"]
    pub fn with_walks_seen(
        mut self,
        seen: impl Fn(&agentspace_connections::Walked) + Send + Sync + 'static,
    ) -> Ec2Driver {
        self.walk = self.walk.seen_by(Arc::new(seen));
        self
    }

    /// TEST-ONLY. The same driver, whose sign-in check is ended after `bound` in place of 20 seconds,
    /// so that a test of a call that hangs need not wait them. The product never calls it.
    #[doc(hidden)]
    #[must_use = "It gives back a changed value, and changes nothing by itself"]
    pub fn with_sign_in_bound(mut self, bound: Duration) -> Ec2Driver {
        self.sign_in_bound = bound;
        self
    }
}

impl Driver for Ec2Driver {
    fn name(&self) -> &'static str {
        NAME
    }

    fn place(&self, ctx: &Context, req: &PlaceRequest) -> Result<Placed, Failure> {
        host::place(ctx, req, &self.detach)
    }

    fn observe(
        &self,
        req: &ObserveRequest<'_>,
        var: &dyn Fn(&str) -> Option<OsString>,
    ) -> Result<Observation, Failure> {
        observe::observe(req, var)
    }

    fn place_observed(
        &self,
        ctx: &Context,
        req: &PlaceRequest<'_>,
        seen: &Observation,
    ) -> Result<Option<Placed>, Failure> {
        host::place_observed(ctx, req, &self.detach, seen)
    }

    fn replace(
        &self,
        ctx: &Context,
        req: &PlaceRequest,
        old_id: &str,
        seen: &Observation,
    ) -> Result<Option<Placed>, Failure> {
        host::replace(ctx, req, old_id, seen)
    }

    fn renew(
        &self,
        ctx: &Context,
        lease: &LeaseRef,
        ttl_seconds: u32,
    ) -> Result<Box<dyn Renewal>, Failure> {
        ops::renew(ctx, lease, ttl_seconds)
    }

    fn check_release(&self, ctx: &Context, lease: &LeaseRef) -> Result<(), Failure> {
        ops::check_release(ctx, lease)
    }

    /// The same for a `ready`, `expired`, `released` or `pending` lease: the owner mark checked,
    /// the alias's clients ended, the alias file deleted, the clients ended again, one line logged
    /// to `release.log`, then the lease's folder deleted, a missing one being no failure, so a
    /// placement that was killed part way leaves nothing once its lease is released.
    ///
    /// **From v1.05, after a release step that succeeded** it asks the host's stop when no live
    /// lease of the project on the platform remains and the host's record is `ready` (D153 F3,
    /// D158 U1 to U3): `agentspace-operator down -Host <project> [-Platform <os/arch>] -Unleased
    /// -Quiet`, started detached and never waited for, and one more line in `release.log` (U6).
    /// The answer of the release does not change, and a release that failed asks nothing.
    fn release(&self, ctx: &Context, lease: &LeaseRef) -> Result<(), Failure> {
        self.release_without_stop(ctx, lease)?;
        stop::ask_after_release(ctx, lease, &self.detach);
        Ok(())
    }

    fn release_without_stop(&self, ctx: &Context, lease: &LeaseRef) -> Result<(), Failure> {
        ops::release(ctx, lease, &self.walk).inspect_err(|f| stop::log_failed(ctx, lease, f))
    }

    fn release_self(
        &self,
        ctx: &Context,
        lease: &LeaseRef,
        allow_stop: bool,
    ) -> Result<(), Failure> {
        ops::release_self(ctx, lease).inspect_err(|f| stop::log_failed(ctx, lease, f))?;
        if allow_stop {
            stop::ask_after_release(ctx, lease, &self.detach);
        }
        Ok(())
    }

    fn check_pending(&self, ctx: &Context, lease: &LeaseRef) -> PendingCheck {
        host::check_pending(ctx, lease, &self.detach)
    }

    fn check_sign_in(&self, home: Option<&Path>, var: &dyn Fn(&str) -> Option<OsString>) -> SignIn {
        sign_in::check(home, var, self.sign_in_bound)
    }

    fn check_project(
        &self,
        home: Option<&Path>,
        project: &str,
        platform: &str,
        host: Option<&str>,
    ) -> ProjectCheck {
        host::check_project(home, project, platform, host)
    }

    fn check_setup(
        &self,
        home: Option<&Path>,
        project: &str,
        platform: &str,
        host: Option<&str>,
    ) -> SetupCheck {
        host::check_setup(home, project, platform, host)
    }
}

/// What [`place_pending`] did: how many leases it placed, and each it did not place `ready`, with
/// what became of it (driver.md, place_pending: its result names each lease it placed, could not
/// place, answered `unsatisfiable` and left `pending`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PendingPlaced {
    /// How many `pending` leases it placed and wrote `ready`.
    pub placed: usize,
    /// Each lease it did not place `ready`, in the order it tried them, so that the run logs them
    /// in that order (operator.md, provision, step 9's lines; architect, 2026-11-23, for
    /// v0.09-T03, pinned before the turn on pin P37).
    pub unplaced: Vec<Unplaced>,
    /// From v1.0-T00: the `<why>` of the project's stable alias's last write in this call, when
    /// that write failed (docs/state.md, "A project's stable alias"; driver.md, place_pending, step
    /// 2.6; pin S-RUNLOG). `None` when the last write succeeded or the call placed no lease. A
    /// failed write leaves the lease placed, and the next write repairs it, so only the last one is
    /// named. The run logs it as operator.md, provision, step 9 says.
    pub stable_alias: Option<String>,
    /// From v1.16 (D217 K3): each `pending` lease that the host meets, asks for a disk, and was not in the
    /// caller's set of leases whose disks are ready, in the file's order. It was neither tried nor changed,
    /// and is not in [`PendingPlaced::unplaced`].
    pub waiting: Vec<DiskLease>,
}

/// A `pending` lease that waits for its disks ([`PendingPlaced::waiting`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskLease {
    /// The lease's normalized ID.
    pub lease_id: String,
    /// The disks it asked for, as it asked for them.
    pub disks: Vec<agentspace_state::Disk>,
}

/// One lease [`place_pending`] did not place `ready`, and what became of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unplaced {
    /// Its placement failed, and it stays `pending` for the next run (D48). The run logs
    /// `place failed lease=<id> reason=<message>`.
    Failed(PendingFailure),
    /// From v0.09: its host does not meet its size while a live `ready` lease of the project holds
    /// the host, so it is now `unsatisfiable` with `no_capacity` (D68; pin P1). The run logs
    /// `place refused lease=<id>`.
    Refused {
        /// The lease's normalized ID.
        lease_id: String,
    },
    /// From v0.09: its host does not meet its size and no live `ready` lease holds the host, so it
    /// stays `pending` for the next run, which resizes the host to it (D68; pin P1). The run logs
    /// `place left lease=<id>`.
    Left {
        /// The lease's normalized ID.
        lease_id: String,
    },
}

impl Unplaced {
    /// The lease's normalized ID, whatever became of it.
    pub fn lease_id(&self) -> &str {
        match self {
            Unplaced::Failed(f) => &f.lease_id,
            Unplaced::Refused { lease_id } | Unplaced::Left { lease_id } => lease_id,
        }
    }

    /// Why its placement failed, for [`Unplaced::Failed`] alone.
    pub fn message(&self) -> Option<&str> {
        match self {
            Unplaced::Failed(f) => Some(&f.message),
            Unplaced::Refused { .. } | Unplaced::Left { .. } => None,
        }
    }
}

/// One lease [`place_pending`] could not place. It stays `pending`, for the next run (D48).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingFailure {
    /// The lease's normalized ID.
    pub lease_id: String,
    /// Why, in agentspace's own words, as a [`Failure`]'s message is: no path outside the home,
    /// no backend name (D1), never a secret. The run writes it to its log.
    pub message: String,
}

/// Places every `pending` lease of `project` that this driver placed and whose size the host's
/// recorded `instance_type` meets, under the lease state lock, and writes each `ready`; then, from
/// v0.09, answers each `pending` lease the host does not meet: `unsatisfiable`, with `no_capacity`,
/// while a live `ready` lease of the project holds the host, and left `pending` for the next run
/// while none does (driver.md, place_pending; D68; pin P1). The provisioning run calls it as its
/// last step and logs each lease in [`PendingPlaced::unplaced`] (operator.md, provision). `Err` is
/// a failure of the whole call, such as a lease state file that cannot be read; one lease's
/// failure is in [`PendingPlaced::unplaced`] and stops no other.
///
/// Each lease is placed or answered under a hold of its own of the lease state lock. A host record
/// that is not `ready`, or none, places nothing and answers no failure. The call fails as a whole
/// only when the host record, the lease state lock or the lease state file cannot be had; what it
/// placed or answered before stays as it was written. A lease that cannot be placed stays
/// `pending`, with every file this call made for it removed. It starts nothing.
///
/// From v0.12 it means `project`'s `linux/arm64` host, and keeps its signature (D101; the dev
/// lead's pin P7): it is [`place_pending_keyed`] of `HostKey::linux_arm64(project)`, so a `pending`
/// lease of the project on another platform is left as it was.
pub fn place_pending(ctx: &Context, project: &str) -> Result<PendingPlaced, Failure> {
    place_pending_keyed(ctx, &HostKey::linux_arm64(project))
}

/// [`place_pending`] for the host `key`, its project on its platform (driver.md, place_pending;
/// D91): it reads that host's record, places and answers only the project's `pending` leases on
/// the key's platform, judges each type in the platform's column alone, and counts only the
/// project's live `ready` leases on that platform as holding the host. The run that calls it passes
/// its own platform, `linux/arm64` when it had no `-Platform` (pin P9). A lease that asks for a disk is
/// passed over ([`PendingPlaced::waiting`]): it is [`place_pending_with_disks_keyed`] with no lease whose
/// disks are ready.
pub fn place_pending_keyed(ctx: &Context, key: &HostKey) -> Result<PendingPlaced, Failure> {
    place_pending_with_disks_keyed(ctx, key, &HashSet::new())
}

/// [`place_pending_keyed`], which places a lease that asks for a disk too when its ID is in `ready`
/// (v1.16; driver.md, place_pending; D217 K3). **The caller MUST put a lease there only once it has seen
/// each of its disks set up on the host in the same run**, since nothing here looks at a disk.
pub fn place_pending_with_disks_keyed(
    ctx: &Context,
    key: &HostKey,
    ready: &HashSet<String>,
) -> Result<PendingPlaced, Failure> {
    pending::place_pending(ctx, key, ready)
}

/// D219 N3 in a provisioning run (v1.16; driver.md, "Unsatisfiable requests"): answers the `pending` lease
/// `lease_id` of the host `key` `unsatisfiable`, with exactly one reason, `unsupported_disk`, and `message`.
/// The run calls it for a lease whose disks are more than its host can have, before it makes anything for
/// it. `None` when the lease is not `pending` there any more. It is answered, and the call fails, as
/// [`refuse_unoffered_keyed`]'s.
pub fn refuse_disks_keyed(
    ctx: &Context,
    key: &HostKey,
    lease_id: &str,
    message: &str,
) -> Result<Option<Unplaced>, Failure> {
    pending::refuse_disks(ctx, key, lease_id, message)
}

/// D183 Z2 in a provisioning run (v1.11; driver.md, "Unsatisfiable requests"; operator.md,
/// provision, step 4): answers `unsatisfiable`, with exactly one reason, `no_capacity`, each
/// `pending` lease of the host `key` placed by this driver whose size's type in the key's platform's
/// column is not in `offered`, the instance types that some zone of the current region with a subnet
/// in agentspace's network offers. The run calls it when no such zone offers the type its creating
/// deploy asked for, and logs each lease in the result as step 9 logs one, `place refused
/// lease=<id>` for a lease it answered and `place failed lease=<id> reason=<message>` for one it
/// could not, which stays `pending`.
///
/// Each lease is answered under a hold of its own of the lease state lock, its leftover files
/// removed first, and only its `state` and `reasons` written, as [`place_pending`] answers one.
/// A lease whose type is offered is left as it is, as is one that asks for a GPU or fast scratch
/// ([`refuse_gpu_unoffered_keyed`]'s; D206 G6). `Err` is a failure of the whole call: a key that
/// is not valid, or a lease state lock or file that cannot be had; what it answered before stays
/// as it was written.
pub fn refuse_unoffered_keyed(
    ctx: &Context,
    key: &HostKey,
    offered: &[String],
) -> Result<Vec<Unplaced>, Failure> {
    pending::refuse_unoffered(ctx, key, offered)
}

/// D206 G6 in a provisioning run (v1.15; driver.md, "Unsatisfiable requests"; operator.md,
/// provision, step 4), beside [`refuse_unoffered_keyed`]: the run decided `instance_type`, a GPU
/// type, for the host `key`, and no zone of the current region offers it, or, with `host_zone`, the
/// zone the host is in does not. It answers `unsatisfiable`, with exactly one reason, `no_capacity`,
/// every `pending` lease of the key placed by this driver that asks for that type's model, whatever
/// its size, and no other: a plain lease and one of the other model stay `pending` for the next run.
/// `host_zone` is named in the message (D206 G6's exception to D1), and an instance type never is.
///
/// For a non-GPU NVMe target (D257 F4), only non-GPU leases asking for fast scratch are
/// refused. An ordinary target refuses nothing. Each lease is answered, and the call fails,
/// as for [`refuse_unoffered_keyed`].
pub fn refuse_gpu_unoffered_keyed(
    ctx: &Context,
    key: &HostKey,
    instance_type: &str,
    host_zone: Option<&str>,
) -> Result<Vec<Unplaced>, Failure> {
    pending::refuse_gpu_unoffered(ctx, key, instance_type, host_zone)
}

/// D206 N3 in a provisioning run (v1.15; driver.md, "Unsatisfiable requests"), beside
/// [`refuse_unoffered_keyed`]: the GPU setup of the host `key` is not done, and doing it would end the
/// work of another lease that is `ready` there. It answers `unsatisfiable`, with exactly one reason,
/// `no_capacity`, which says to release the other leases first, every `pending` lease of the key placed
/// by this driver that asks for a GPU, of either model. A plain lease stays as it is.
///
/// **A lease is refused only while a live `ready` lease of the key holds the host**, judged by the
/// lease state file as read in that lease's own hold of the lease state lock. With none, the lease
/// stays `pending` and is not in the result, and the next run MAY set the GPU up. It reads no host
/// record. Each lease is answered, and the call fails, as [`refuse_unoffered_keyed`]'s.
pub fn refuse_gpu_held_keyed(ctx: &Context, key: &HostKey) -> Result<Vec<Unplaced>, Failure> {
    pending::refuse_gpu_held(ctx, key)
}

/// D206 N3 in a provisioning run (v1.15; driver.md, place_pending), beside [`refuse_gpu_held_keyed`]:
/// [`place_pending_with_disks_keyed`] for the `pending` leases of the host `key` that ask for no GPU, and for no
/// other. A run that cannot set the host's GPU up while another lease is `ready` there calls it, so
/// that a plain lease does not wait for that setup.
///
/// A `pending` lease that asks for a GPU is neither placed nor answered, whether or not the host meets
/// it: its record is left as it is, and it is not in the result. Each other lease is placed or
/// answered, and the call fails, as [`place_pending_with_disks_keyed`]'s, `ready` meaning what it means
/// there.
pub fn place_plain_keyed(
    ctx: &Context,
    key: &HostKey,
    ready: &HashSet<String>,
) -> Result<PendingPlaced, Failure> {
    pending::place_plain(ctx, key, ready)
}

/// As [`place_pending_with_disks_keyed`], with the end the run already
/// settled. A later end leaves the new requests for their own run.
pub fn place_pending_after_end(
    ctx: &Context,
    key: &HostKey,
    ready: &HashSet<String>,
    end: Option<i64>,
) -> Result<PendingPlaced, Failure> {
    pending::place_those(ctx, key, ready, end, &|_| true)
}

/// As [`place_plain_keyed`], with the same hold check as [`place_pending_after_end`].
pub fn place_plain_after_end(
    ctx: &Context,
    key: &HostKey,
    ready: &HashSet<String>,
    end: Option<i64>,
) -> Result<PendingPlaced, Failure> {
    pending::place_those(ctx, key, ready, end, &|r| r.gpu.is_none())
}
