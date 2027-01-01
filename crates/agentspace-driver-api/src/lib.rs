//! The boundary between the lease CLI and a driver, as a Rust trait (docs/driver.md; D38).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! The architect committed this crate before v0.05-T03 from the pin on cards #0105 and #0106, so
//! that E0.05-T03-S01 implements it and E0.05-T03-S02 calls it at the same time. A change to it is
//! the architect's. It holds no logic. Last changed 2026-12-27, for E1.16-T02-S02 (#0609; D217).
//!
//! - **A driver MUST NOT read an environment variable, write to stdout or stderr, or prompt**
//!   (driver.md, The boundary). The CLI builds the [`Context`].
//! - **A driver MUST NOT name itself, its backend, a host or a path in any message**
//!   (driver.md, What a driver never exposes; D1).
//! - **The CLI prints every [`Failure`] as `internal`** (driver.md, Failure).

#![forbid(unsafe_code)]

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// What the CLI hands a driver with every operation, so that no driver reads the environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    /// The home folder, made full (docs/state.md, The home folder).
    pub home: PathBuf,
    /// The resolved `<ssh folder>`: `AGENTSPACE_SSH_DIR` when set and not empty, else the home's
    /// `.ssh` (docs/state.md, What moves which files).
    pub ssh_dir: PathBuf,
    /// `AGENTSPACE_PROXY_COMMAND` when set and not empty (lease-api.md, Environment).
    pub proxy_override: Option<String>,
    /// `SystemRoot` when set and not empty, for the `cmd.exe /d /c` form of the default
    /// ProxyCommand (docs/state.md, The alias file, the `<system folder>` row). Added by the
    /// architect, 2026-11-19, for E0.05-T03-S01: the pin had left it out, and a driver reads no
    /// environment variable.
    pub system_root: Option<String>,
    /// The running program's own file, a full path, never its first argument (operator.md, How
    /// each program finds the others).
    pub own_exe: PathBuf,
    /// The resolved state folder, made full (docs/state.md, The home folder): where
    /// `place_pending` reads and writes the lease state file. Added by the architect, 2026-11-20,
    /// before v0.07-T03 (D55, "Changed during T01").
    pub state_dir: PathBuf,
    /// The program a provisioning run starts (driver.md, The operator program): the full path of
    /// `AGENTSPACE_PROVISION_CMD` when set and not empty, else `agentspace-operator.exe` beside
    /// the CLI. `None` until E0.07-T03-S01 resolves it. Added by the architect, 2026-11-20, before
    /// v0.07-T03 (D55).
    pub operator_program: Option<PathBuf>,
    /// `AGENTSPACE_STATE_DIR` made full when the CLI had it set and not empty, else `None`, so the
    /// detached start passes it to the run if and only if the CLI had it (driver.md, The detached
    /// start, C7). Added by the architect, 2026-11-21, during v0.07-T03 (#0150's question).
    pub state_dir_env: Option<PathBuf>,
    /// `AGENTSPACE_SSH_DIR` made full when the CLI had it set and not empty, else `None`, for the
    /// same reason. Added by the architect, 2026-11-21, during v0.07-T03.
    pub ssh_dir_env: Option<PathBuf>,
}

/// A request to place a lease (driver.md, Place a lease). Every value is already normalized and
/// checked by the CLI (lease-api.md, Values).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceRequest<'a> {
    /// A new lowercase UUIDv4 whose alias no kept lease uses.
    pub id: &'a str,
    pub project: &'a str,
    pub platform: &'a str,
    /// The requested hostname, absent on leases made before v1.23 (D259 H5).
    pub host: Option<&'a str>,
    pub profile: &'a str,
    pub size: &'a str,
    /// From 60 to 86400; a driver MUST NOT clamp it.
    pub ttl_seconds: u32,
    /// The GPU model asked for, `l4` or `l40s`, or `None` for a lease that asks for no GPU (D206 G1,
    /// G2). A driver MUST NOT answer `ready` for a lease that asks for one on a host without it.
    pub gpu: Option<&'a str>,
    /// The class asked for, `c`, `m` or `r`, or `None` for a lease that asks for none (D206 G4c, G4f). It is
    /// never given with a `gpu`. A driver MUST NOT answer `ready` for a lease on a host with fewer vCPUs or
    /// less memory than the lease's size and class ask.
    pub class: Option<&'a str>,
    /// The memory asked for, in GiB, 1 to 65536, or `None` for a lease that asks for its size's own (D217
    /// M2). It is a minimum, and is never given with a `class`. A driver MUST NOT answer `ready` for a
    /// lease on a host with less; one that has no host of the size with it, or cannot tell, answers
    /// `unsupported_memory`.
    pub memory_gib: Option<u32>,
    /// The disks asked for, in the order they were given, at most 4 and each name once, and empty for a
    /// lease that asks for none (D217 K1). A driver MUST NOT answer `ready` for a lease on a host without
    /// each of them. One that cannot tell at once answers `pending`, and a lease whose host cannot have as many
    /// becomes `unsatisfiable` later, with `unsupported_disk`.
    pub disks: &'a [DiskAsked<'a>],
    /// The machine's own scratch disk, independent of the four data disks (D257 F2, F6).
    pub fast_scratch: bool,
}

/// One disk a lease asks for (lease-api.md, Disk; D219 N1, D230 X2). It has a size alone, within the
/// contract's limits: no lease asks for a speed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskAsked<'a> {
    /// The disk's name, in lower case, or on a Windows platform its letter, `D` to `G`.
    pub name: &'a str,
    pub gib: i32,
    /// A snapshot requested for a new disk. Before observation only, its GiB may be zero.
    pub from: Option<&'a str>,
}

/// What can be looked up before a placement takes either lock (D261 G7, G9, G11).
pub struct ObserveRequest<'a> {
    pub home: &'a Path,
    pub state_dir: &'a Path,
    pub project: &'a str,
    pub platform: &'a str,
    pub host: Option<&'a str>,
    pub disks: &'a [DiskAsked<'a>],
    /// Only a resize checks the zone's offerings before committing (D261 G5).
    pub resize_type: Option<&'a str>,
}

/// The machine is queried only when another lease can allow immediate placement.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MachineState {
    Unchecked,
    Unreadable,
    Running,
    Waiting,
}

/// A machine looked up before placement. The identity is private to the driver and never printed.
pub struct ObservedMachine {
    /// These snapshots distinguish a new lease after an in-place resize of the same instance.
    pub holder: Option<String>,
    pub previous_type: Option<String>,
    pub state: MachineState,
    pub zone: Option<String>,
    pub instance_id: String,
    pub region: String,
    pub instance_type: Option<String>,
}

/// One data disk in the project, including a rename still under way (D261 G7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDisk {
    pub host: String,
    pub platform: String,
    pub name: String,
    pub gib: u64,
    pub new_name: Option<String>,
}

/// Zones offering this replacement type in the host's region.
pub struct ResizeOffer {
    pub region: String,
    pub instance_type: String,
    pub zones: Vec<String>,
}

/// The facts a driver fetched without a lock. Only this placement can use them.
#[derive(Default)]
pub struct Observation {
    pub resize_offer: Option<ResizeOffer>,
    pub machine: Option<ObservedMachine>,
    pub disks: Vec<DataDisk>,
    /// Each disk request of the project, and whether it was live before AWS was asked.
    /// Includes ended leases so a new grow followed by release is visible as well.
    pub disk_history: Vec<(DataDisk, bool)>,

    /// Each requested source and its size or the reason it cannot supply a disk.
    pub copies: Vec<(String, Result<i32, String>)>,
}

/// Why a request cannot be met (lease-api.md, Fields: the reason codes and messages).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reason {
    /// One of `unsupported_platform`, `unsupported_profile`, `unsupported_size`, `unsupported_memory`,
    /// `unsupported_disk`, `no_capacity`.
    pub code: &'static str,
    /// One sentence for a person, naming the value that cannot be met.
    pub message: String,
}

/// Whether agentspace knows a project, for a lease on one platform (driver.md, check_project; D191
/// U1; architect, 2026-12-23, for v1.13-T01, pin N1). There is no failure, and no detail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectCheck {
    /// The project has a host on the platform, or is on the project list, whatever platforms its
    /// entry approves.
    Known,
    /// The project has no host on the platform and is not on the project list. **A driver MUST NOT
    /// answer it unless it read everything that decides it**, since the CLI fails the command.
    Unknown,
    /// The check could not be made, or what decides it could not be read. The CLI goes on as for
    /// `Known`, and says nothing of it: place decides.
    Unsure,
}

/// Why a try at setting up a `pending` lease's host failed (driver.md, check_setup; D197 W1, W3;
/// #0532). It is the boundary's own list, since this crate depends on nothing: a driver maps its own
/// causes onto it. It names no backend, host or path, and [`SetupCause::NoNetwork`],
/// [`SetupCause::StartFailed`], [`SetupCause::DiskFull`], [`SetupCause::NoCapacity`] and [`SetupCause::Disks`] alone carry anything with them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupCause {
    /// The driver's backend refused a command that sets the host up.
    Refused,
    /// The lease's project has no host and is not on the project list.
    NotListed,
    /// The lease's project has no host on the platform, and is not approved for it.
    NotApproved,
    /// The host records or the project list could not be read.
    Unreadable,
    /// The try's log or its lock could not be opened.
    Log,
    /// The host records could not be changed.
    Record,
    /// The boot disk could not be brought back or the host still has a boot snapshot (D268 J11, J12).
    BootDisk,
    /// The deploy step.
    Deploy,
    /// The driver's backend refused what the deploy step asked of it to make or change the host, or
    /// the right to ask it could not be had (D215 R1).
    StackRefused,
    /// What the driver's backend keeps of the host is stuck there, and the try could not free it (D252 A7).
    StackStuck,
    /// `region`, which the driver's backend makes new hosts in, has no network (D252 A4).
    NoNetwork { region: String },
    /// The start and its wait.
    Start,
    /// The driver's backend could not start the host's machine, and gave `code` as its reason (D252 A6).
    StartFailed { code: String },
    /// The boot disk lacked room for setup. The figure excludes blocks reserved for root (D265 H24).
    DiskFull { free_mib: u64 },
    /// The sync step.
    Sync,
    /// The bootstrap step.
    Bootstrap,
    /// The GPU's setup step (D206 N3).
    Gpu,
    /// The host is ready, and a lease could not be placed on it.
    Place,
    /// The driver's backend had no host of `instance_type` free, in each of `zones`, in the order they
    /// were tried (D206 W7). `zones` is empty when the driver does not know where.
    NoCapacity {
        instance_type: String,
        zones: Vec<String>,
    },
    /// The host is ready, and each of these disks is not, so no lease that asks for one was placed (D217
    /// K3, K6). It holds at least one, each name once.
    Disks(Vec<DiskFault>),
}

/// A disk that a try could not make ready ([`SetupCause::Disks`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskFault {
    /// The disk's name, or its letter, as [`DiskAsked::name`] gives it.
    pub name: String,
    pub why: DiskWhy,
    /// When the try said so, in whole seconds since the epoch. **It says nothing of a lease made later**,
    /// which that try has not seen, and which can ask for less.
    pub at: i64,
}

/// Why a disk is not ready ([`DiskFault`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskWhy {
    /// It could not be made, raised or mounted.
    Failed,
    /// The driver's backend is still making its last change of the disk, and MAY take hours.
    Changing,
    /// The disk has had the changes that the driver's backend allows in 24 hours.
    NoMoreChanges,
}

/// What the last failed try at setting up a `pending` lease's host says (driver.md, check_setup;
/// D195 R4, D197 W3). There is no failure, and no detail but [`SetupCause::NoNetwork`]'s,
/// [`SetupCause::StartFailed`]'s, [`SetupCause::DiskFull`]'s, [`SetupCause::NoCapacity`]'s and [`SetupCause::Disks`]'s.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupCheck {
    /// The last try failed, for this cause, and no later one has begun. The CLI says so in one warning
    /// line, and a `--wait` ends on [`SetupCause::Refused`], [`SetupCause::StackRefused`], [`SetupCause::StackStuck`],
    /// [`SetupCause::NoNetwork`], [`SetupCause::DiskFull`] and a disk of the lease's own that the backend will not change yet.
    Failed(SetupCause),
    /// An earlier try failed, for this cause, and a later one has begun since. The CLI says so in one
    /// warning line, and no `--wait` ends on it.
    Retrying(SetupCause),
    /// No try has failed since one last succeeded.
    NotFailed,
    /// The driver cannot tell. The CLI keeps what an earlier answer of the same command said.
    Unsure,
}

/// What [`Driver::check_pending`] did or found (driver.md, check_pending; D197 W3, W4; #0532). There
/// is no failure, no detail and no message: none of it fails a command, and the CLI words each itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingCheck {
    /// Nothing to say: no try is due, one is under way, the host records are in use by another
    /// command, or the driver does not support the platform.
    Nothing,
    /// This call started a try. A start that has not returned within its bound counts as this.
    Started,
    /// A try was due, and this call could not start it.
    NotStarted,
    /// The project has no host on the platform, and is not on the project list.
    NotListed,
    /// The project has no host on the platform, and is on the project list without the platform.
    NotApproved,
    /// The host records, or the project list when it is needed, cannot be read or are not valid.
    Unreadable,
}

/// What a place answers (driver.md, Place a lease, "The result").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Placed {
    /// The credential and alias are in place. `expires_at` is the certificate's valid-before
    /// time, in Unix seconds: its issue time plus the TTL exactly.
    Ready {
        host_alias: String,
        user: String,
        expires_at: i64,
    },
    /// Accepted and not yet ready; no credential was issued. The v0 driver never answers it.
    Pending,
    /// The request cannot be met as asked; nothing was issued. 1 to 6 reasons, each code once, in
    /// lease-api.md's order.
    Unsatisfiable { reasons: Vec<Reason> },
    /// The project has no host on the platform and is not on the project list (D191 U1; architect,
    /// 2026-12-23, for v1.13-T01, pin N2). Nothing was issued or written, and the CLI records no
    /// lease: it fails the `create` as [`ProjectCheck::Unknown`] does.
    UnknownProject,
    /// The requested host conflicts with a registered name (D259 H1, H7).
    /// The CLI reports `invalid_value` on `host` and records no lease.
    InvalidHost { message: String },
}

/// The lease a renew, a release check or a release is about (driver.md, Renew a lease, Release a
/// lease).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeaseRef<'a> {
    /// The lease's normalized ID.
    pub id: &'a str,
    /// The project stored at place, from which the alias is built.
    pub project: &'a str,
    /// The platform stored at place: the lease's normalized platform, which the CLI passes to
    /// renew and `check_pending` as it passes its `project`, and never re-derives (driver.md,
    /// Renew a lease and `check_pending`, the Platform rows; architect, 2026-11-26, for v0.12-T01,
    /// pins P25 and P32). A lease whose record has none is `linux/arm64`'s, as state.md says
    /// (architect, 2026-11-26, for v0.12-T03, pin P11).
    pub platform: &'a str,
    /// The requested hostname, absent on leases made before v1.23 (D259 H5).
    pub host: Option<&'a str>,
}

/// A failure at the boundary (driver.md, Failure).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// A message in agentspace's own words, without the `agentspace lease <sub> failed: ` prefix,
    /// which the CLI adds. It MUST NOT be empty or start with a space, and MUST meet lease-api.md's
    /// rules for an `internal` message.
    pub message: String,
    /// Each file or folder a failed operation could not remove, as lease-api.md's Concurrency and
    /// atomicity names it: home-relative under the home folder, or by what it is and its name
    /// outside it.
    pub leftovers: Vec<String>,
}

/// What a driver's check of its backend's sign-in found (driver.md, check_sign_in; D187). There is
/// no failure, and no detail: what the check read can name an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignIn {
    /// The sign-in works.
    Works,
    /// The backend's own tool said that the sign-in has expired or is missing. **A driver MUST NOT
    /// answer it for a failure it is not sure of**, since the CLI fails the command.
    Expired,
    /// The check could not be made, or failed for any other reason. The CLI goes on as for `Works`,
    /// and says nothing of it (D187 F3).
    Unknown,
}

/// A renewal whose new certificate is in place (docs/state.md, Renewal, steps 1 to 5). The CLI
/// writes the record, then commits, or rolls back when the write failed (steps 6 to 8; driver.md
/// Q4). It MUST be bound to a name and held, under the lease state lock, until one of the two is
/// called.
pub trait Renewal {
    /// The new certificate's valid-before time, in Unix seconds.
    fn expires_at(&self) -> i64;
    /// The record is written: the renewal's temporary files are removed.
    fn commit(self: Box<Self>);
    /// The record could not be written: the previous certificate is put back byte for byte, or
    /// the new one deleted when there was none.
    fn rollback(self: Box<Self>) -> Result<(), Failure>;
}

/// A driver (driver.md, The operations).
pub trait Driver {
    /// The driver's name, which the CLI stores with every lease it places and never prints
    /// (driver.md, The driver's name). The v0 driver's is `ec2`.
    fn name(&self) -> &'static str;

    /// Places a lease (driver.md, Place a lease). A failure MUST leave nothing this call made
    /// but what docs/state.md, Creation in order, lets stay.
    fn place(&self, ctx: &Context, req: &PlaceRequest) -> Result<Placed, Failure>;

    /// Reads what placing needs from the backend before either lock is taken.
    fn observe(
        &self,
        _req: &ObserveRequest<'_>,
        _var: &dyn Fn(&str) -> Option<OsString>,
    ) -> Result<Observation, Failure> {
        Ok(Observation::default())
    }

    /// Places with the facts just read. None means a race. Nothing was made, and the
    /// caller MUST release the locks before trying once more from the observation.
    fn place_observed(
        &self,
        ctx: &Context,
        req: &PlaceRequest<'_>,
        _seen: &Observation,
    ) -> Result<Option<Placed>, Failure> {
        self.place(ctx, req).map(Some)
    }

    /// Checks a replacement while the CLI holds the lease lock. The sole
    /// live lease on this host is `old_id`. The driver MUST NOT start work
    /// or issue credentials before the CLI commits the swap (D261 G5).
    /// A successful check answers pending, and the CLI then asks check_pending.
    fn replace(
        &self,
        _ctx: &Context,
        _req: &PlaceRequest,
        _old_id: &str,
        _seen: &Observation,
    ) -> Result<Option<Placed>, Failure> {
        Err(Failure {
            message: "This driver cannot resize a lease.".to_owned(),
            leftovers: Vec::new(),
        })
    }

    /// Gives a `ready` lease a new certificate (driver.md, Renew a lease).
    fn renew(
        &self,
        ctx: &Context,
        lease: &LeaseRef,
        ttl_seconds: u32,
    ) -> Result<Box<dyn Renewal>, Failure>;

    /// Release's step 1 (docs/state.md, Release, and what it leaves): checks the alias file's
    /// owner mark, and changes nothing.
    fn check_release(&self, ctx: &Context, lease: &LeaseRef) -> Result<(), Failure>;

    /// Deletes the alias file, then the lease folder. A missing one is not a failure. It MUST work
    /// for a lease just placed that has no record (driver.md, Ordering and concurrency).
    fn release(&self, ctx: &Context, lease: &LeaseRef) -> Result<(), Failure>;

    /// Cleans up without stopping the host. A driver that stops hosts
    /// in release MUST override this for replacement and shared self-release.
    fn release_without_stop(&self, ctx: &Context, lease: &LeaseRef) -> Result<(), Failure> {
        self.release(ctx, lease)
    }

    /// Cleans up a lease on the host that asked for its own release or resize.
    /// A driver that ends clients MUST override this to keep the connection
    /// carrying the answer open. Only a confirmed release allows a stop.
    fn release_self(
        &self,
        ctx: &Context,
        lease: &LeaseRef,
        allow_stop: bool,
    ) -> Result<(), Failure> {
        if allow_stop {
            self.release(ctx, lease)
        } else {
            self.release_without_stop(ctx, lease)
        }
    }

    /// Asked by `get` for a lease whose stored state is `pending` (driver.md, check_pending). It
    /// MUST NOT write the lease state file or take its lock, MUST end within 20 seconds, and MAY
    /// start work that outlives `get`. Nothing it answers fails the command. The default does nothing
    /// and answers [`PendingCheck::Nothing`], for a driver that never answers `pending`. Added by the
    /// architect, 2026-11-20, before v0.07-T03 (D55); E0.07-T03-S01 builds the EC2 driver's. Its answer
    /// is [`PendingCheck`] from E1.14-T02-S03 (#0532).
    ///
    /// - **It MUST answer [`PendingCheck::NotListed`], [`PendingCheck::NotApproved`] or
    ///   [`PendingCheck::Unreadable`] only from what it read in this call**, since a `--wait` ends when
    ///   two polls in a row find the same one.
    fn check_pending(&self, ctx: &Context, lease: &LeaseRef) -> PendingCheck {
        let _ = (ctx, lease);
        PendingCheck::Nothing
    }

    /// Whether the caller's sign-in to the driver's backend works (driver.md, check_sign_in; D187,
    /// D188; E1.12-T01-S01, #0502). `create`, `renew`, `touch` and `get --wait` ask it before they
    /// take the lease state lock or read the records, and a `--wait` asks it again while it waits.
    ///
    /// - `home` is the home folder made full, when the CLI has one, where a driver MAY read its own
    ///   settings. `var` is the CLI's own lookup of an environment variable, since a driver MUST NOT
    ///   read the environment itself.
    /// - It MUST end within about 20 seconds whatever its backend does, and answer
    ///   [`SignIn::Unknown`] when it had to end the check itself.
    /// - It MUST NOT print, log, store or return what it read, not even masked, and MUST NOT take
    ///   the lease state lock or touch the lease state file.
    ///
    /// The default answers [`SignIn::Unknown`], since a driver that makes no check cannot say that
    /// the sign-in works.
    fn check_sign_in(&self, home: Option<&Path>, var: &dyn Fn(&str) -> Option<OsString>) -> SignIn {
        let _ = (home, var);
        SignIn::Unknown
    }

    /// Whether agentspace knows `project` for a lease on `platform` and `host` (driver.md,
    /// check_project; D191 U1; E1.13-T01-S07, #0515). `create` alone asks it, before its sign-in
    /// check, the lease state lock and the records.
    ///
    /// - `home` is the home folder made full, when the CLI has one.
    /// - It MUST NOT write anything, take a lock or call its backend, so a project agentspace does
    ///   not know fails at once and leaves nothing.
    /// - It MUST answer [`ProjectCheck::Unsure`] when it cannot read what decides it.
    ///
    /// The default answers [`ProjectCheck::Unsure`], since a driver that makes no check cannot say
    /// that a project is unknown.
    fn check_project(
        &self,
        home: Option<&Path>,
        project: &str,
        platform: &str,
        host: Option<&str>,
    ) -> ProjectCheck {
        let _ = (home, project, platform, host);
        ProjectCheck::Unsure
    }

    /// Why the last failed try at setting up `host` of `project` on `platform` failed, and
    /// whether a later one has begun (driver.md, check_setup; D195 R4; E1.13-T01-S05, #0509; for every
    /// cause from E1.14-T02-S03, #0532). `get`, and `create` with `--wait`, ask it for a lease stored `pending` alone.
    ///
    /// - `home` is the home folder made full, when the CLI has one.
    /// - It MUST NOT write anything, take a lock or call its backend.
    /// - It MUST NOT answer [`SetupCheck::Failed`] of a try that a later one has followed, since a
    ///   `--wait` can end on that answer: that is [`SetupCheck::Retrying`].
    /// - It answers for the host, so [`SetupCause::Disks`] MAY name disks the lease did not ask for. The CLI
    ///   tells a lease of its own alone.
    ///
    /// The default answers [`SetupCheck::Unsure`], since a driver that keeps no such record cannot
    /// tell.
    fn check_setup(
        &self,
        home: Option<&Path>,
        project: &str,
        platform: &str,
        host: Option<&str>,
    ) -> SetupCheck {
        let _ = (home, project, platform, host);
        SetupCheck::Unsure
    }
}
