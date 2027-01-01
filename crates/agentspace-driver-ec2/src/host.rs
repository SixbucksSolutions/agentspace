//! Where a lease is placed, by the host the lease names, and the start of a provisioning
//! run (docs/driver.md, "Where it places a lease", "Starting a provisioning run", "check_pending",
//! "check_project" and "check_setup"; docs/state.md, "The host registry", "The project list" and "The provisioning
//! run's start"; D48, D54, D55, D91, D191 U1).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **Place MUST decide support before it reads any file**, and an unsupported request reads
//!   neither the host registry nor the project list. The CLI asks [`check_project`] before it, and
//!   that check looks at no platform's support (architect, 2026-12-23, for v1.13-T01, pin N3).
//! - **From v1.13, a project with no record on the lease's platform and no entry in the project list
//!   is unknown** (D191 U1): place MUST answer [`Placed::UnknownProject`] for it and write nothing.
//! - **[`check_project`] MUST read the registry, then the project list, and nothing else.** It takes
//!   no lock, writes nothing and makes no AWS call, and it MUST NOT answer `Unknown` when a file it
//!   needed could not be read or was not valid (pin N1).
//! - **A lease's host MUST match its project, platform and hostname** (D259 H5). Other
//!   leases count only when they share that key.
//! - **A new hostname MUST be free across the project, and a Windows host's name on
//!   Tailscale MUST be free across projects. Place and retries MUST check those names
//!   and the project's host limit under the lock that adds the record** (D259 H1, H7, H11).
//! - **A record the driver adds MUST be `agentspace_hosts::Host::new`'s, appended at the end**, and
//!   its writes MUST keep every record's `platform`, or its absence, as they read it (pins P5, P16
//!   and P46).
//! - **Only a run for the original `linux/arm64` host MAY omit `-Platform <platform>`** (D260 P2).
//! - **Place and `check_pending` MUST read the registry under `hosts.lock`, and the lock MUST be
//!   released before a run is started.** The reads that decide come first, then the program, then
//!   the one write, so a failure before the write leaves the registry as it was.
//! - **Every placement MUST read the project list for limits.** Platform approval is
//!   needed only for a new host (D261 G7, D259 H11).
//! - **A `pending` answer from place MUST check the CA first**, and `check_pending` runs no CA check.
//! - **The driver MUST NOT change the `state` of a `ready` record.**
//! - **A run MUST NOT be started while the host's `provision.lock` is held, or when the record's
//!   `last_attempt_at` is under 5 minutes old and the run that started then did not succeed**
//!   (D77): it succeeded when the record's `last_success_at` is present and at or after its
//!   `last_attempt_at`, the two compared as instants. **From v1.20 the 5 minutes are 1 when that run's own
//!   `run-refused` note says that AWS had no host free** (D252 A1; [`spacing_allows`]). The run lock is only
//!   tried, never waited for.
//! - **Every write that sets `last_attempt_at` MUST remove `last_success_at` in the same write**
//!   (D77's change note, pin P24), and the driver MUST NOT write `last_success_at` otherwise.
//! - **`check_pending` MUST NOT wait for `hosts.lock`, write the lease state file or take its lock,
//!   and MUST end within 20 seconds.**
//! - **The driver MUST NOT open or make `provision.log` or `provision.lock`**; the host's folder is
//!   the one thing in it the driver makes.
//! - **From v0.09, place MUST decide a `ready` record by D66's table** (driver.md, "On a `ready`
//!   host"): the size asked for, the record's `instance_type` and the project's leases, read from
//!   the lease state file read-only, under the lease state lock its caller holds, which the driver
//!   MUST NOT take. Place makes no AWS call.
//! - **From v1.05, a lease exactly the `ready` record's size MUST be placed at once only while
//!   another live `ready` lease of the project on the platform holds the host** (D153 F1, D156
//!   T4): with none, place MUST answer `pending` and start the provisioning run it starts today,
//!   `provision -Host <project> [-Platform <os/arch>]`, when one is due. No other answer of the
//!   table changes.
//! - **From v1.16, a lease that asks for memory MUST NOT be `ready` on a host with less** (D217 M2): it is
//!   `pending` while no live `ready` lease holds the host, and `no_capacity` while one does.
//! - **From v1.15, a lease that asks for a GPU MUST NOT be placed at once on a host whose record
//!   holds no `full_run_at`** (D206 N3): it is `pending`, with a run when one is due, since only a
//!   full run that succeeded shows that the host's GPU works. A plain lease's answer MUST NOT depend
//!   on that member.
//! - **From v1.16, a lease that asks for a disk MUST NOT be placed at once** (D217 K3): where the table
//!   would place it, it is `pending`, with a run when one is due, since only a run that saw each disk's
//!   step on the host end well knows that they are there. **While it waits on a host that a live `ready`
//!   lease holds and that it is met by, it MUST NOT keep another lease from being placed.**
//! - **Place MUST decide from `agentspace_hosts::read` under `hosts.lock`, and MUST start every
//!   write of `hosts.json` from what that read gave, under the same hold** (pins P31 and P38). A
//!   missing file reads as no records (D128): a lease on a platform the project list approves for
//!   its project answers `pending`, one of a listed project on any other platform `no_capacity`,
//!   and one of a project that is not listed `UnknownProject`, swimcoach's included until its entry
//!   is in the project list.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use agentspace_credential::{ca_failure_message, check_ca};
use agentspace_detach::Detach;
use agentspace_driver_api::{
    Context, DiskFault, DiskWhy, Failure, LeaseRef, Observation, PendingCheck, PlaceRequest,
    Placed, ProjectCheck, Reason, SetupCause as Cause, SetupCheck,
};
use agentspace_hosts::{
    self as hosts, Host, HostKey, HostState, Hosts, HostsError, HostsLock, RunNote, SetupCause,
};
use agentspace_state::{Record as Lease, format_time, is_live, now, parse_time};

use crate::ops::{self, HostLines};
use crate::reasons::{reasons_of, supported};
use crate::sizes::{
    Asks, gpu_of_type, has_fast_scratch_on, is_mapped_on, is_smaller_on, lease_type_on,
    meets_lease_on, resize_target_keyed,
};
use crate::text::{
    OPERATOR_NAMED_MISSING, OPERATOR_NO_INTERPRETER, OPERATOR_NOT_BESIDE, failure,
    host_lookup_failed, no_capacity_at_size, no_capacity_less_memory, no_capacity_less_than_asked,
    no_capacity_on_platform, no_capacity_without_gpu, no_capacity_without_scratch,
};

/// The detached start the driver holds, shared with the thread that bounds a start.
pub type SharedDetach = Arc<dyn Detach + Send + Sync>;

/// After a run that did not succeed, the next is due only when that one started at least this long
/// before now (D48; D77 keeps it for retries).
const RUN_EVERY_SECONDS: i64 = 5 * 60;

/// The same after a run that AWS had no host free for (D252 A1).
const RUN_EVERY_SECONDS_NO_CAPACITY: i64 = 60;

/// How long place waits for a start to return. `WmiDetach` bounds itself at 10 seconds; this keeps
/// place well under the lease state lock's 30-second wait whatever the start does.
const PLACE_START_BOUND: Duration = Duration::from_secs(15);

/// How long `check_pending` takes at most, the start included: under driver.md's 20 seconds.
const CHECK_BOUND: Duration = Duration::from_secs(18);

/// The operator program's file name beside the CLI (driver.md, The operator program).
const OPERATOR_FILE: &str = "agentspace-operator.exe";

/// Whether the project already has a record, or is listed and gets one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Record {
    Existing,
    New,
}

/// A run to start: the program and its arguments, the command line driver.md gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Run {
    program: PathBuf,
    args: Vec<String>,
}

/// Whether a run is due ([`run_is_due`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Due {
    Yes,
    /// The last one is too recent, or one holds the run lock.
    No,
    /// The last one is old enough, and the run lock cannot be tried for a reason other than its being
    /// held. No run is started.
    NoLock,
}

/// What [`record_run`] decided, once it has written what applies.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Recorded {
    /// A run is due: start it once `hosts.lock` is released.
    Start(Run),
    NotDue,
    /// As [`Due::NoLock`].
    NoLock,
}

/// What became of a start ([`start_run`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StartOutcome {
    /// It was never begun: the host's folder could not be made, or the thread could not be spawned.
    NotBegun,
    /// It was begun, and answered an error.
    Failed,
    /// It was begun, and answered no error within its bound.
    Started,
}

impl StartOutcome {
    /// Whether the start was begun, one that then failed included (D158 U6).
    pub(crate) fn begun(self) -> bool {
        self != StartOutcome::NotBegun
    }
}

pub(crate) fn lookup(why: &str) -> Failure {
    failure(host_lookup_failed(why), Vec::new())
}

/// The `<why>` of a failure of the host registry or its lock, naming the file by what it is.
/// A write or a lock that failed says which step, and the system's error number where it gave one.
pub fn registry_why(e: HostsError) -> String {
    let words = match e {
        HostsError::Busy => "agentspace's host records are in use by another command",
        HostsError::CannotLock(why) => {
            return format!("agentspace's host records could not be locked: {why}");
        }
        HostsError::Unreadable(_) => "agentspace's host records could not be read",
        HostsError::NotValid(_) => "agentspace's host records are not valid",
        HostsError::Unwritable(why) => {
            return format!("agentspace's host records could not be written: {why}");
        }
        HostsError::BadProject => "the project's name is not in its normalized form",
        HostsError::CannotLockRun(_) => "the provisioning run's lock could not be checked",
        HostsError::CannotLockGuard(_) => "the guard's lock could not be checked",
    };
    words.to_string()
}

/// The `<why>` of a failure to read the project list.
fn projects_why(e: HostsError) -> String {
    match e {
        HostsError::Unreadable(_) => "agentspace's project list could not be read".to_string(),
        HostsError::NotValid(_) => "agentspace's project list is not valid".to_string(),
        other => registry_why(other),
    }
}

/// What place answers for a supported request whose project's record is `ready` (driver.md, "On a
/// `ready` host"), before anything is issued or written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OnReady {
    /// Row 3 while another live `ready` lease holds the host, and row 4: placed on the host at once,
    /// unless row 7 applies.
    Ready,
    /// Rows 1, 2 and 6, from v1.05 row 3 while nothing holds the host (D153 F1, D156 T4), from
    /// v1.15 row 7, a GPU lease that rows 3 and 4 would place on a host with no `full_run_at` (D206
    /// N3), and from v1.16 a lease with a disk that any row would place ([`decide_on_ready`]):
    /// `pending`, and a run started when one is due.
    Pending,
    /// Row 5: `unsatisfiable`, with [`no_capacity_held`]'s message.
    Refused,
}

/// The `<why>` of a lease state file that place cannot read, or that does not validate (pin P19).
pub(crate) const LEASES_WHY: &str = "agentspace's lease records could not be read";

/// Whether a live `ready` lease of the host `key` holds it as of `now` (driver.md, "On a `ready`
/// host"; state.md, "Live leases and the lease horizon"; D56, D66, D91): a record stored `ready`,
/// whose host key matches exactly, whose `expires_at` is after
/// `now`. A lease of the project on another platform is on another host and holds nothing here. A
/// lease that is only `pending` holds no host's size, and an expired, `released` or `unsatisfiable`
/// one holds nothing.
pub(crate) fn holds_host(leases: &[Lease], key: &HostKey, now: i64) -> bool {
    leases
        .iter()
        .any(|l| l.state == "ready" && hosts::lease_on_host(l, key) && is_live(l, now))
}

/// D66's table, as driver.md's "On a `ready` host" gives it: the first row that applies, and nothing else.
/// `asks` is what the request asks for, its size normalized and one of `SIZES`; `instance_type` is the
/// record's, and `full_run` is whether the record holds a `full_run_at`; `leases` are the records of the
/// lease state file, read at `now`; `key` is the lease's host, whose types
/// alone judge the host's (pin P28).
///
/// **From v1.15 the host meets a lease by its GPU too** (D206 G5; [`meets_lease_on`]): "smaller" in
/// rows 5 and 6 includes a host with no GPU, or the other model, for a lease that asks for one, and
/// "larger" in rows 4 and 6 a GPU host for a plain lease up to its size. **It meets a lease by its vCPUs
/// and its memory** (D206 G4c, G4f; D217 M2), so "smaller" includes a host with the vCPUs of the lease's
/// size and less memory than the lease, or its class, asks for: such a lease is refused while another holds
/// the host, and otherwise is `pending`, for the run to resize the host.
///
/// **From v1.05, row 3 is split by D153 F1 and D156 T4:** a lease exactly the record's size is
/// placed at once only while another live `ready` lease of the project on the platform holds the
/// host, since only then is the host known to be running and to take SSH; with none, the project's
/// first lease there, it answers `pending`, and place starts the provisioning run it starts today
/// when one is due, which starts the host, waits for it, and places the lease. Place still reads
/// no instance state and makes no AWS call (D21).
///
/// **From v1.15, row 7 takes a GPU lease from rows 3 and 4 while the record holds no `full_run_at`**
/// (D206 N3): it answers `pending`, since only a full run that succeeded writes that member, and a
/// full run that began, or a person's `deploy`, removes it. So the run that follows is a full
/// one, which checks the host's GPU before the lease is met. No other answer reads `full_run`: a GPU
/// lease the held host does not meet is refused all the same, and a plain lease is placed as before.
///
/// **From v1.16, row 1 passes over a `pending` lease that asks for a disk while a live `ready` lease holds
/// the host and the host meets it already** (D217 K3, K6): it can wait hours for AWS to change its disk,
/// and needs nothing else of the host. With nothing holding the host it counts as before.
fn on_ready(
    asks: Asks<'_>,
    instance_type: Option<&str>,
    full_run: bool,
    leases: &[Lease],
    key: &HostKey,
    now: i64,
) -> OnReady {
    let platform = key.platform.as_str();
    let held = holds_host(leases, key, now);
    let waits_for_its_disk = |l: &Lease| {
        let met = |have| meets_lease_on(platform, have, l.into());
        held && l.state == "pending"
            && (l.fast_scratch || !l.disks.is_empty())
            && instance_type.is_some_and(met)
    };
    // Row 1: a `pending` lease a run would place is `resize_target_keyed`'s selection (pins P2,
    // P18 and P20; D91), so the project's every new lease on the platform is `pending` while one
    // exists.
    let counted: Vec<Lease> = leases
        .iter()
        .filter(|l| !waits_for_its_disk(l))
        .cloned()
        .collect();
    if resize_target_keyed(&counted, key).is_some() {
        return OnReady::Pending;
    }
    // Row 2: no type, or one the map does not hold on the platform, whatever other leases hold the
    // host.
    let Some(have) = instance_type.filter(|t| is_mapped_on(platform, t)) else {
        return OnReady::Pending;
    };
    // Row 7, from v1.15: a GPU lease that rows 3 and 4 would place on a held host, while no full run
    // of it is recorded (D206 N3).
    let meets = meets_lease_on(platform, have, asks);
    if held && asks.gpu.is_some() && !full_run && meets {
        return OnReady::Pending;
    }
    // Row 3: exactly. Placed at once while another live `ready` lease holds the host, and
    // `pending` with a run when due while none does: the project's first lease on the platform
    // waits for the host to take SSH (D153 F1, D156 T4).
    if lease_type_on(platform, asks) == Some(have) {
        return if held {
            OnReady::Ready
        } else {
            OnReady::Pending
        };
    }
    match (meets, held) {
        // Row 4: larger, and another live `ready` lease holds the host.
        (true, true) => OnReady::Ready,
        // Row 5: smaller, with less memory, or without the GPU asked for, and another live `ready` lease holds the
        // host.
        (false, true) => OnReady::Refused,
        // Row 6: larger or smaller, and nothing holds the host.
        (_, false) => OnReady::Pending,
    }
}

/// Decides a supported request on a `ready` record: reads the lease state file of the context's
/// state folder, read-only and taking no lock, since the CLI, place's caller, holds the lease
/// state lock (driver.md, "On a `ready` host", the last bullet; Lock order). A missing file is no
/// leases; one that cannot be read or does not validate fails the place with `internal`, before
/// anything is written or started.
///
/// **A lease asking for a disk, including fast scratch, MUST wait for its run** (D217 K3, D257 F6). It is `pending` where the table
/// would place it, and a run makes its disks and places it.
fn decide_on_ready(
    ctx: &Context,
    req: &PlaceRequest,
    host: &Host,
    key: &HostKey,
) -> Result<OnReady, Failure> {
    let file = agentspace_state::read(&ctx.state_dir).map_err(|_| lookup(LEASES_WHY))?;
    let answer = on_ready(
        req.into(),
        host.instance_type.as_deref(),
        host.full_run_at.is_some(),
        &file.leases,
        key,
        now(),
    );
    Ok(match answer {
        OnReady::Ready if req.fast_scratch || !req.disks.is_empty() => OnReady::Pending,
        answer => answer,
    })
}

/// The `no_capacity` message for a lease that a host of `instance_type` on `platform` does not meet
/// while another live `ready` lease holds it: place's row 5 and `place_pending`'s step 3.4 both take
/// it from here. It is D206 G5's when the lease asks for a GPU and the host has none or the other
/// model. A missing fast scratch disk is next (D257 F4).
/// When the host has the vCPUs of its size, so that what it lacks is memory, it is D206 G4f's, which
/// names the class, for a lease that asks for one, and D217 M2's, which names the memory, for one that asks
/// for that. It is D66's otherwise, a GPU lease that is larger than a host of its own model included. A
/// lease that asks for its size alone gets D66's alone, since every host with its vCPUs meets it.
pub(crate) fn no_capacity_held(
    platform: &str,
    instance_type: &str,
    project: &str,
    host: Option<&str>,
    asks: Asks<'_>,
) -> String {
    let size = asks.size;
    let has_the_vcpus = !is_smaller_on(platform, instance_type, size);
    match (asks.gpu, asks.class, asks.memory_gib) {
        (Some(gpu), ..) if gpu_of_type(platform, instance_type) != Some(gpu) => {
            no_capacity_without_gpu(project, host, size, gpu)
        }
        _ if asks.fast_scratch && !has_fast_scratch_on(platform, instance_type) => {
            no_capacity_without_scratch(project, host, size)
        }
        (None, Some(class), _) if has_the_vcpus => {
            no_capacity_less_memory(project, host, size, class)
        }
        (_, None, Some(gib)) if has_the_vcpus => {
            no_capacity_less_than_asked(project, host, size, gib)
        }
        _ => no_capacity_at_size(project, host, size),
    }
}

/// Row 5's answer on `host`: `unsatisfiable`, with one reason, `no_capacity`, and
/// [`no_capacity_held`]'s message. It changes nothing.
fn refused(req: &PlaceRequest, host: &Host) -> Placed {
    // Row 5 is reached only on a host with a type, so the empty text is never judged.
    let instance_type = host.instance_type.as_deref().unwrap_or_default();
    Placed::Unsatisfiable {
        reasons: vec![Reason {
            code: "no_capacity",
            message: no_capacity_held(
                req.platform,
                instance_type,
                req.project,
                req.host,
                req.into(),
            ),
        }],
    }
}

/// The answer for a project with no host on the lease's platform that the project list does not
/// approve for it (driver.md, "Where it places a lease"; D54, D91; pin P3): `no_capacity`, naming
/// the platform, when an entry names the project and does not approve the platform, and from v1.13
/// `UnknownProject` when no entry names it, on any platform (D191 U1; pin N2).
fn not_approved(list: &hosts::Projects, req: &PlaceRequest) -> Placed {
    if !hosts::is_listed(list, req.project) {
        return Placed::UnknownProject;
    }
    Placed::Unsatisfiable {
        reasons: vec![Reason {
            code: "no_capacity",
            message: no_capacity_on_platform(req.project, req.host, req.platform),
        }],
    }
}

/// Why a request cannot use a hostname (D259 H1, H7). The CLI checks before
/// sign-in. Both ways of adding a record check again under the registry lock.
pub fn host_conflict(registry: &Hosts, key: &HostKey) -> Option<String> {
    if let Some(host) = registry
        .hosts
        .iter()
        .find(|h| h.project == key.project && h.hostname() == key.host)
    {
        return (host.platform() != key.platform).then(|| {
            format!(
                "Host '{}' of project '{}' is on platform '{}', not '{}'.",
                key.host,
                key.project,
                host.platform(),
                crate::text::quote(&key.platform)
            )
        });
    }
    // On Tailscale the project and hostname share one label. A hyphen
    // inside either part can give another Windows host the same label.
    if key.platform != "windows/amd64" {
        return None;
    }
    let name = key.tailscale_name();
    let other = registry
        .hosts
        .iter()
        .find(|h| h.platform() == key.platform && h.key().tailscale_name() == name)?;
    Some(format!(
        "The name '{name}' on Tailscale is already taken by host '{}' of project '{}'.",
        other.hostname(),
        other.project
    ))
}

/// Whether agentspace knows `project`, for a lease on `platform` (driver.md, check_project; D191 U1;
/// architect, 2026-12-23, for v1.13-T01, pin N1): `Known` when the registry has its record there, in
/// any state, or the project list has its entry, whatever platforms that approves; `Unknown` when
/// both files were read and neither names it; and `Unsure` with no home, or when a file it needs
/// cannot be read or is not valid. The project list is read only for a project with no record
/// there, so a project with a host is known whatever that file holds.
///
/// It takes no lock: each file is replaced whole when agentspace writes it, and place reads both
/// again, the registry under `hosts.lock`.
pub fn check_project(
    home: Option<&Path>,
    project: &str,
    platform: &str,
    host: Option<&str>,
) -> ProjectCheck {
    let Some(home) = home else {
        return ProjectCheck::Unsure;
    };
    if !hosts::is_normalized_project(project)
        || host.is_some_and(|name| !hosts::is_host_name_form(name))
    {
        return ProjectCheck::Unsure;
    }
    let Ok(registry) = hosts::read(home) else {
        return ProjectCheck::Unsure;
    };
    if hosts::host_for_keyed(&registry, &HostKey::from_parts(project, platform, host)).is_some() {
        return ProjectCheck::Known;
    }
    match hosts::read_projects(home) {
        Ok(list) if hosts::is_listed(&list, project) => ProjectCheck::Known,
        Ok(_) => ProjectCheck::Unknown,
        Err(_) => ProjectCheck::Unsure,
    }
}

/// What a host's `run-refused` note says of its last provisioning run ([`setup_note`]).
enum SetupNote {
    /// The note counts: that run failed, for its cause, at its time.
    Counts(RunNote),
    /// The note is of an earlier run, and a later one has begun since.
    Older(RunNote),
    /// There is none.
    None,
    /// It cannot be told.
    Unsure,
}

/// The host `key`'s `run-refused` note, which its last failed run left (D195 R4, D197 W1), against its
/// record's `last_attempt_at`. **A note older than that time is of an earlier run and MUST NOT
/// count**: a run is recorded before it starts, and leaves an older run's note where it is until it
/// ends (D197 W2). One of the same second counts, since a run can fail in the second it started, and
/// both times are one machine's clock; a run removes one that is not older than its own start as it
/// begins. A note that is not whole or holds an unknown word, no record, or a time that is missing or
/// cannot be read, cannot be told.
fn setup_note(home: &Path, key: &HostKey) -> SetupNote {
    if !hosts::host_run_refused_path_keyed(home, key).exists() {
        return SetupNote::None;
    }
    // The note first, then the record: a run that begins between the two reads makes it old.
    let noted = hosts::read_run_note(home, key);
    let attempt = hosts::read(home).ok().and_then(|registry| {
        let record = hosts::host_for_keyed(&registry, key)?;
        parse_time(record.last_attempt_at.as_deref()?)
    });
    match (noted, attempt) {
        (Some(note), Some(attempt)) if note.at >= attempt => SetupNote::Counts(note),
        (Some(note), Some(_)) => SetupNote::Older(note),
        _ => SetupNote::Unsure,
    }
}

/// The boundary's cause for a note's. **The match MUST NOT hold a wildcard**, so that a cause added to
/// agentspace-hosts' list does not build until it has one here.
fn boundary_cause(cause: SetupCause, at: i64) -> Cause {
    match cause {
        SetupCause::Refused => Cause::Refused,
        SetupCause::NotListed => Cause::NotListed,
        SetupCause::NotApproved => Cause::NotApproved,
        SetupCause::Unreadable => Cause::Unreadable,
        SetupCause::Log => Cause::Log,
        SetupCause::Record => Cause::Record,
        SetupCause::BootDisk => Cause::BootDisk,
        SetupCause::Deploy => Cause::Deploy,
        SetupCause::StackRefused => Cause::StackRefused,
        SetupCause::StackStuck => Cause::StackStuck,
        SetupCause::NoNetwork { region } => Cause::NoNetwork { region },
        SetupCause::StartFailed { code } => Cause::StartFailed { code },
        SetupCause::DiskFull { free_mib } => Cause::DiskFull { free_mib },
        SetupCause::Start => Cause::Start,
        SetupCause::Sync => Cause::Sync,
        SetupCause::Bootstrap => Cause::Bootstrap,
        SetupCause::Gpu => Cause::Gpu,
        SetupCause::Place => Cause::Place,
        SetupCause::NoCapacity {
            instance_type,
            zones,
        } => Cause::NoCapacity {
            instance_type,
            zones,
        },
        SetupCause::Disks(faults) => {
            let fault = |fault| boundary_fault(fault, at);
            Cause::Disks(faults.into_iter().map(fault).collect())
        }
    }
}

/// The boundary's fault of a disk for a note's of the time `at`, under [`boundary_cause`]'s rule.
fn boundary_fault(fault: hosts::DiskFault, at: i64) -> DiskFault {
    DiskFault {
        name: fault.name,
        why: match fault.why {
            hosts::DiskWhy::Failed => DiskWhy::Failed,
            hosts::DiskWhy::Changing => DiskWhy::Changing,
            hosts::DiskWhy::NoMoreChanges => DiskWhy::NoMoreChanges,
        },
        at,
    }
}

/// Why the last failed provisioning run of `project`'s host on `platform` failed (driver.md,
/// check_setup; D195 R4, D197 W1 to W3): `Failed` when its note counts ([`setup_note`]), `Retrying` when
/// a later run has begun since, and `NotFailed` with no note. With no home, or for a host no path is made
/// for, it cannot tell.
///
/// It takes no lock, as [`check_project`] takes none.
pub fn check_setup(
    home: Option<&Path>,
    project: &str,
    platform: &str,
    host: Option<&str>,
) -> SetupCheck {
    let Some(home) = home else {
        return SetupCheck::Unsure;
    };
    let key = HostKey::from_parts(project, platform, host);
    if !key.is_valid() || supported(platform).is_none() {
        return SetupCheck::Unsure;
    }
    match setup_note(home, &key) {
        SetupNote::Counts(note) => SetupCheck::Failed(boundary_cause(note.cause, note.at)),
        SetupNote::Older(note) => SetupCheck::Retrying(boundary_cause(note.cause, note.at)),
        SetupNote::None => SetupCheck::NotFailed,
        SetupNote::Unsure => SetupCheck::Unsure,
    }
}

/// The CA check a `pending` answer makes first: `check_ca` in the product, a stand-in in a unit
/// test, since the CA's access rules can be checked only on Windows (agentspace-credential).
type CaCheck = fn(&Path) -> Result<(), agentspace_credential::CaFailure>;

/// Place, by the project's host on the lease's platform (driver.md, Where it places a lease).
pub fn place(ctx: &Context, req: &PlaceRequest, detach: &SharedDetach) -> Result<Placed, Failure> {
    place_checked(ctx, req, detach, check_ca)
}

/// [`place`], with the CA check a `pending` answer makes given.
fn place_checked(
    ctx: &Context,
    req: &PlaceRequest,
    detach: &SharedDetach,
    ca: CaCheck,
) -> Result<Placed, Failure> {
    place_with(ctx, req, detach, ca, None)?.ok_or_else(|| lookup(LEASES_WHY))
}

/// A resize checks the same limits as placement, excluding the outgoing
/// lease. Even on a ready host it defers the run to check_pending after
/// the lease file has been replaced (D261 G5).
pub(crate) fn replace(
    ctx: &Context,
    req: &PlaceRequest<'_>,
    old_id: &str,
    seen: &Observation,
) -> Result<Option<Placed>, Failure> {
    replace_checked(ctx, req, old_id, seen, check_ca)
}

fn replace_checked(
    ctx: &Context,
    req: &PlaceRequest<'_>,
    old_id: &str,
    seen: &Observation,
    ca: CaCheck,
) -> Result<Option<Placed>, Failure> {
    let unmet = reasons_of(req);
    if !unmet.is_empty() {
        return Ok(Some(Placed::Unsatisfiable { reasons: unmet }));
    }
    let key = HostKey::from_parts(req.project, req.platform, req.host);
    if !key.is_valid() {
        return Err(lookup(&registry_why(HostsError::BadProject)));
    }
    let _held = hosts::lock(&ctx.home).map_err(|e| lookup(&registry_why(e)))?;
    let registry = hosts::read(&ctx.home).map_err(|e| lookup(&registry_why(e)))?;
    let host = hosts::host_for_keyed(&registry, &key);
    if !crate::observe::matches_host(seen, host) {
        return Ok(None);
    }
    let list = hosts::read_projects(&ctx.home).map_err(|e| lookup(&projects_why(e)))?;
    if host.is_none() {
        if let Some(message) = host_conflict(&registry, &key) {
            return Ok(Some(Placed::InvalidHost { message }));
        }
        if !hosts::is_approved(&list, req.project, req.platform) {
            return Ok(Some(not_approved(&list, req)));
        }
    }
    if let Some(refusal) =
        crate::limits::check_lease(ctx, req, &registry, &list, &seen.disks, Some(old_id))?
    {
        return Ok(Some(refusal));
    }
    if !resize_offered(ctx, req, host, seen)? {
        return Ok(Some(Placed::Unsatisfiable {
            reasons: vec![Reason {
                code: "no_capacity",
                message: "No eligible zone of this host offers the requested machine type. Choose another size or host.".to_owned(),
            }],
        }));
    }
    operator_run(ctx, &key)?;
    ca(&ctx.home).map_err(|f| failure(ca_failure_message(f).to_string(), Vec::new()))?;
    Ok(Some(Placed::Pending))
}

/// A host with a machine keeps its zone. Before the first machine
/// exists, only a zone with a subnet in the selected region can serve it.
/// A missing answer is an error, never evidence that a resize will work.
fn resize_offered(
    ctx: &Context,
    req: &PlaceRequest,
    host: Option<&Host>,
    seen: &Observation,
) -> Result<bool, Failure> {
    let unknown = || {
        failure(
            "The host's zone or its available machine types could not be checked. The lease is unchanged.".to_owned(),
            Vec::new(),
        )
    };
    let offer = seen.resize_offer.as_ref().ok_or_else(unknown)?;
    if lease_type_on(req.platform, req.into()) != Some(offer.instance_type.as_str()) {
        return Err(unknown());
    }
    if let Some(machine) = &seen.machine {
        let zone = machine.zone.as_ref().ok_or_else(unknown)?;
        if machine.region != offer.region {
            return Err(unknown());
        }
        return Ok(offer.zones.contains(zone));
    }
    if host.is_some_and(|h| h.state == HostState::Ready) {
        return Err(unknown());
    }
    let regions = agentspace_state::read_regions(&ctx.home).map_err(|_| unknown())?;
    let region = host.map_or(regions.current.as_str(), |h| h.region());
    if offer.region != region {
        return Err(unknown());
    }
    let network = regions.network(region).ok_or_else(unknown)?;
    Ok(network
        .subnets
        .iter()
        .any(|subnet| offer.zones.contains(&subnet.zone)))
}

/// Placement after the CLI has made its observation outside the locks.
pub(crate) fn place_observed(
    ctx: &Context,
    req: &PlaceRequest<'_>,
    detach: &SharedDetach,
    seen: &Observation,
) -> Result<Option<Placed>, Failure> {
    place_with(ctx, req, detach, check_ca, Some(seen))
}

/// A different instance or a new holder needs a fresh observation outside both locks.
/// A run removes the type while changing it. Only that run can fill the gap (D68).
fn apply_observation(
    ctx: &Context,
    key: &HostKey,
    registry: &mut Hosts,
    lock: &HostsLock,
    seen: &Observation,
) -> Result<bool, Failure> {
    use agentspace_driver_api::MachineState;

    let host = registry.hosts.iter_mut().find(|h| h.is_for(key));
    if !crate::observe::matches_host(seen, host.as_deref()) {
        return Ok(false);
    }
    let (Some(machine), Some(host)) = (&seen.machine, host) else {
        return Ok(true);
    };
    if host.state != HostState::Ready || host.instance_type.is_none() {
        return Ok(true);
    }
    let file = agentspace_state::read(&ctx.state_dir).map_err(|_| lookup(LEASES_WHY))?;
    let at = now();
    if !holds_host(&file.leases, key, at) {
        return Ok(true);
    }
    if machine.state == MachineState::Unchecked
        || !file.leases.iter().any(|l| {
            Some(&l.id) == machine.holder.as_ref() && holds_host(std::slice::from_ref(l), key, at)
        })
    {
        return Ok(false);
    }
    if machine.state == MachineState::Unreadable || machine.instance_type.is_none() {
        return Err(lookup(
            "EC2 did not confirm the host's instance type and state",
        ));
    }
    if host.instance_type != machine.instance_type {
        let gpu = |ty: &Option<String>| {
            ty.as_deref()
                .and_then(|t| crate::sizes::gpu_of_family_on(&key.platform, t))
        };
        if gpu(&host.instance_type) != gpu(&machine.instance_type) {
            host.full_run_at = None;
            host.fingerprint = None;
        }
        host.instance_type.clone_from(&machine.instance_type);
        hosts::write(&ctx.home, registry, lock).map_err(|e| lookup(&registry_why(e)))?;
    }
    Ok(true)
}

fn place_with(
    ctx: &Context,
    req: &PlaceRequest<'_>,
    detach: &SharedDetach,
    ca: CaCheck,
    seen: Option<&Observation>,
) -> Result<Option<Placed>, Failure> {
    let unmet = reasons_of(req);
    if !unmet.is_empty() {
        return Ok(Some(Placed::Unsatisfiable { reasons: unmet }));
    }
    let key = HostKey::from_parts(req.project, req.platform, req.host);
    if !key.is_valid() {
        return Err(lookup(&registry_why(HostsError::BadProject)));
    }
    let key_name = key.host_key_name();

    // Step 1: the reads that decide, under `hosts.lock`, waited for up to 30 seconds. A missing
    // file reads as no records (D128), so every project, swimcoach's included, has no host in it.
    let held = hosts::lock(&ctx.home).map_err(|e| lookup(&registry_why(e)))?;
    let mut placing = hosts::read(&ctx.home).map_err(|e| lookup(&registry_why(e)))?;
    let existing = hosts::host_for_keyed(&placing, &key);
    if seen.is_some_and(|s| !crate::observe::matches_host(s, existing)) {
        return Ok(None);
    }
    if existing.is_none()
        && let Some(message) = host_conflict(&placing, &key)
    {
        return Ok(Some(Placed::InvalidHost { message }));
    }
    let list = hosts::read_projects(&ctx.home).map_err(|e| lookup(&projects_why(e)))?;
    if existing.is_none() && !hosts::is_approved(&list, req.project, req.platform) {
        return Ok(Some(not_approved(&list, req)));
    }
    let at = agentspace_state::now();
    if let Some(seen) = seen
        && !req.disks.is_empty()
        && seen.disk_history != crate::limits::disk_history(&ctx.state_dir, req.project, at)?
    {
        return Ok(None);
    }
    let disks = seen.map_or(&[][..], |o| o.disks.as_slice());
    if let Some(refusal) =
        crate::limits::check_lease_at(ctx, req, &placing, &list, disks, None, at)?
    {
        return Ok(Some(refusal));
    }
    if let Some(seen) = seen
        && !apply_observation(ctx, &key, &mut placing, &held, seen)?
    {
        return Ok(None);
    }
    let host = hosts::host_for_keyed(&placing, &key);
    let record = match host {
        Some(host) if host.state == HostState::Ready => {
            let choice = if seen.is_some_and(|s| {
                s.machine
                    .as_ref()
                    .is_none_or(|m| m.state != agentspace_driver_api::MachineState::Running)
            }) {
                OnReady::Pending
            } else {
                decide_on_ready(ctx, req, host, &key)?
            };
            match choice {
                OnReady::Ready => {
                    // The observation has already been recorded.
                    let lines = HostLines(&key_name);
                    drop(held);
                    return ops::issue_ready(ctx, req, lines).map(Some);
                }
                OnReady::Refused => return Ok(Some(refused(req, host))),
                OnReady::Pending => Record::Existing,
            }
        }
        Some(_) => Record::Existing,
        None => Record::New,
    };

    // A `pending` answer checks the CA first, and reads only (pin P14.1).
    ca(&ctx.home).map_err(|f| failure(ca_failure_message(f).to_string(), Vec::new()))?;

    // Steps 2 to 4, then step 5: the lock is released before any run is started. The write starts
    // from the read that decided, under the same hold (pins P31 and P38).
    let mut registry = placing;
    let recorded = record_run(ctx, &key, &mut registry, record, &held)?;
    drop(held);
    if let Recorded::Start(run) = recorded {
        // The lease is `pending` whatever the start answers.
        start_run(ctx, &key, run, detach, PLACE_START_BOUND);
    }
    Ok(Some(Placed::Pending))
}

/// `check_pending` (driver.md, check_pending; Starting a provisioning run, "From `check_pending`"). What
/// stopped it is in its answer alone, with no detail (D197 W3, W4).
pub fn check_pending(ctx: &Context, lease: &LeaseRef, detach: &SharedDetach) -> PendingCheck {
    let begun = Instant::now();
    // No host's path is made from such a name, so no run is due for it. The lease state file holds
    // none, since a record's project is checked as it is read.
    let key = HostKey::from_parts(lease.project, lease.platform, lease.host);
    if !key.is_valid() {
        return PendingCheck::Nothing;
    }
    // The host of the lease's project on the platform stored in its record at place, which the CLI
    // passes in `lease.platform` and which is never read again from the lease state file (pins
    // P32 and, for v0.12-T03, P11).
    let platform = lease.platform;
    // A `pending` record on a platform the driver does not support, which only a hand edit makes,
    // has no host a run could make or size, so it starts nothing. For the dev lead: driver.md does
    // not name this case; this reading starts no run, as for any lease no run would place.
    if supported(platform).is_none() {
        return PendingCheck::Nothing;
    }
    // One try, never a wait: a held lock starts nothing, and the next `get` checks again.
    let held = match hosts::try_lock(&ctx.home) {
        Ok(Some(held)) => held,
        Ok(None) => return PendingCheck::Nothing,
        Err(_) => return PendingCheck::NotStarted,
    };
    let Ok(mut registry) = hosts::read(&ctx.home) else {
        return PendingCheck::Unreadable;
    };
    // A record in any state is treated by steps 2 to 5; a `ready` one keeps its `state` (pin P3).
    let record = if hosts::host_for_keyed(&registry, &key).is_some() {
        Record::Existing
    } else {
        let Ok(list) = hosts::read_projects(&ctx.home) else {
            return PendingCheck::Unreadable;
        };
        // A registry or list changed by hand since the `create`: nothing is written or started, and
        // `get` never makes a lease `unsatisfiable`.
        if !hosts::is_listed(&list, &key.project) {
            return PendingCheck::NotListed;
        }
        if !hosts::is_approved(&list, &key.project, &key.platform) {
            return PendingCheck::NotApproved;
        }
        // A retry cannot reclaim a name or a place taken since creation.
        if host_conflict(&registry, &key).is_some()
            || crate::limits::excess_hosts(&registry, &key.project, &list.limits(&key.project))
                .is_some()
        {
            return PendingCheck::NotStarted;
        }
        Record::New
    };
    // It fails for an operator program that cannot be found or a registry that cannot be written.
    let Ok(recorded) = record_run(ctx, &key, &mut registry, record, &held) else {
        return PendingCheck::NotStarted;
    };
    drop(held);
    match recorded {
        Recorded::NotDue => PendingCheck::Nothing,
        Recorded::NoLock => PendingCheck::NotStarted,
        Recorded::Start(run) => {
            let bound = CHECK_BOUND.saturating_sub(begun.elapsed());
            match start_run(ctx, &key, run, detach, bound) {
                StartOutcome::Started => PendingCheck::Started,
                StartOutcome::NotBegun | StartOutcome::Failed => PendingCheck::NotStarted,
            }
        }
    }
}

/// Steps 2 to 4 of "When the driver starts a run": decides whether a run is due, by reads alone,
/// finds the program only when one is, and writes the registry once, and only what applies.
/// Returns the run to start once `hosts.lock` is released, or why there is none.
fn record_run(
    ctx: &Context,
    key: &HostKey,
    registry: &mut Hosts,
    record: Record,
    held: &HostsLock,
) -> Result<Recorded, Failure> {
    let now = now();
    // A record that step 4 is about to add has neither time.
    let (attempt, success) = match record {
        Record::New => (None, None),
        Record::Existing => hosts::host_for_keyed(registry, key).map_or((None, None), |h| {
            (h.last_attempt_at.clone(), h.last_success_at.clone())
        }),
    };
    // Step 3: a program that cannot be found fails before anything is written.
    let recorded = match run_is_due(&ctx.home, key, attempt.as_deref(), success.as_deref(), now) {
        Due::Yes => Recorded::Start(operator_run(ctx, key)?),
        Due::No => Recorded::NotDue,
        Due::NoLock => Recorded::NoLock,
    };
    let due = matches!(recorded, Recorded::Start(_));

    // Step 4.
    let stamp = format_time(now);
    let changed = match record {
        Record::New => {
            // The host's record: its project, its `platform` only off `linux/arm64`, and its stack
            // by D91's table (pins P1, P5 and P16), appended at the end, so the file's order is the
            // order its hosts were made in (pin P46).
            let mut host = Host::new(key, HostState::Creating);
            host.last_attempt_at = due.then(|| stamp.clone());
            registry.hosts.push(host);
            true
        }
        Record::Existing if due => {
            if let Some(host) = registry.hosts.iter_mut().find(|h| h.is_for(key)) {
                host.last_attempt_at = Some(stamp);
                // The same write removes `last_success_at`, so a start in the second the run
                // before it succeeded never reads as a run that has succeeded (pin P24).
                host.last_success_at = None;
                // A `ready` record never has its `state` changed by the driver (D48).
                if host.state != HostState::Ready {
                    host.state = HostState::Creating;
                }
            }
            true
        }
        Record::Existing => false,
    };
    if changed {
        hosts::write(&ctx.home, registry, held).map_err(|e| lookup(&registry_why(e)))?;
    }
    Ok(recorded)
}

/// Step 2 (D77, D252 A1): a run is due when no run holds the host's `provision.lock`, and the
/// record's times and the host's `run-refused` note allow it ([`spacing_allows`]). The lock is the host's
/// own, in `hosts\<host name>\` (D91; pins P1 and P12), tried once and let go at once; a missing folder or
/// lock file is a lock nobody holds, and the try makes neither.
fn run_is_due(
    home: &Path,
    key: &HostKey,
    attempt: Option<&str>,
    success: Option<&str>,
    now: i64,
) -> Due {
    let note = hosts::read_run_note(home, key);
    if !spacing_allows(attempt, success, note.as_ref(), now) {
        return Due::No;
    }
    // QUESTION: driver.md does not say what place does when the run lock cannot be opened for a
    // reason other than its being held (state.md: "not a free lock ... starts or runs nothing").
    // Interim: nothing is started and the lease is `pending`. From #0532 `check_pending` answers that a
    // run could not be started.
    match hosts::run_is_running_keyed(home, key) {
        Ok(false) => Due::Yes,
        Ok(true) => Due::No,
        Err(_) => Due::NoLock,
    }
}

/// The time between two runs, from the record's two times, the host's `run-refused` `note` and `now`, and
/// nothing else (D77, D252 A1): `last_attempt_at` absent, or long enough before `now`, or the run that started
/// then succeeded, which is `last_success_at` present and at or after `last_attempt_at`, compared as instants,
/// so equal seconds read as a success. A `last_attempt_at` that is not a time reads as absent, as it did
/// before D77; a `last_success_at` that is not a time is no success.
///
/// **Long enough is 1 minute when the run that started then left a note that AWS had no host free, and 5
/// minutes otherwise**: with a note of any other cause, with none or one that cannot be read, and with one
/// older than `last_attempt_at`, which is an earlier run's, as [`setup_note`] says.
fn spacing_allows(
    attempt: Option<&str>,
    success: Option<&str>,
    note: Option<&RunNote>,
    now: i64,
) -> bool {
    let Some(attempt) = attempt.and_then(parse_time) else {
        return true;
    };
    let no_capacity = note.is_some_and(|note| {
        note.at >= attempt && matches!(note.cause, SetupCause::NoCapacity { .. })
    });
    let every = if no_capacity {
        RUN_EVERY_SECONDS_NO_CAPACITY
    } else {
        RUN_EVERY_SECONDS
    };
    if now.saturating_sub(attempt) >= every {
        return true;
    }
    success
        .and_then(parse_time)
        .is_some_and(|success| success >= attempt)
}

/// Whether `program` is agentspace's own operator beside the CLI, as the CLI resolves it with
/// `AGENTSPACE_PROVISION_CMD` unset or empty.
fn is_default_operator(ctx: &Context, program: &Path) -> bool {
    let named = program
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(OPERATOR_FILE));
    let folder = |p: &Path| p.parent().map(|f| f.to_string_lossy().to_lowercase());
    named && folder(program).is_some() && folder(program) == folder(&ctx.own_exe)
}

/// A `.cmd` or `.bat` program, its extension compared without regard to case.
fn needs_interpreter(program: &Path) -> bool {
    program.extension().is_some_and(|e| {
        let e = e.to_string_lossy();
        e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat")
    })
}

/// A host command omits the platform only for the original Linux arm64 host (D260 P2).
pub(crate) fn host_args(command: &str, key: &HostKey) -> Vec<String> {
    let mut args = vec![
        command.to_string(),
        "-Host".to_string(),
        key.operator_host(),
    ];
    if !key.is_default() || !key.is_linux_arm64() {
        args.extend(["-Platform".to_string(), key.platform.clone()]);
    }
    args
}

fn provision_args(key: &HostKey) -> Vec<String> {
    host_args("provision", key)
}

/// Step 3 and the operator program (driver.md, The operator program): the run's command line for
/// the host `key`, or the failure of a program that cannot be found.
fn operator_run(ctx: &Context, key: &HostKey) -> Result<Run, Failure> {
    operator_command(ctx, provision_args(key))
}

/// The command line of the operator program with `tail` after it, by the program of the context:
/// the provisioning run's own (`AGENTSPACE_PROVISION_CMD`, else `agentspace-operator` beside the
/// CLI), a `.cmd` or `.bat` one through `cmd.exe`. A release's stop (D158 U2) starts the same
/// program, with `down`'s arguments.
pub(crate) fn operator_command(ctx: &Context, tail: Vec<String>) -> Result<Run, Failure> {
    let missing = |message: &str| failure(message.to_string(), Vec::new());
    // Architect's to confirm: a context with no operator program (the CLI could not make the path
    // full) is read as agentspace's own operator not being installed beside the CLI.
    let Some(program) = ctx.operator_program.as_deref() else {
        return Err(missing(OPERATOR_NOT_BESIDE));
    };
    if !program.is_file() {
        // Architect's to confirm: the context does not say whether the path came from
        // AGENTSPACE_PROVISION_CMD, so the default's place beside the CLI chooses the message.
        return Err(missing(if is_default_operator(ctx, program) {
            OPERATOR_NOT_BESIDE
        } else {
            OPERATOR_NAMED_MISSING
        }));
    }
    if !needs_interpreter(program) {
        return Ok(Run {
            program: program.to_path_buf(),
            args: tail,
        });
    }
    let root = ctx
        .system_root
        .as_deref()
        .map(|r| r.trim_end_matches(['\\', '/']))
        .filter(|r| !r.is_empty());
    let Some(root) = root else {
        return Err(missing(OPERATOR_NO_INTERPRETER));
    };
    // The program is an argument of cmd.exe, which a command line carries only as text.
    let Some(text) = program.to_str() else {
        return Err(missing(OPERATOR_NAMED_MISSING));
    };
    let mut args = vec!["/d".to_string(), "/c".to_string(), text.to_string()];
    args.extend(tail);
    Ok(Run {
        program: PathBuf::from(format!("{root}\\System32\\cmd.exe")),
        args,
    })
}

fn full(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The run's four variables (driver.md, The detached start; state.md, The provisioning run's
/// start). An empty value makes the variable absent from the run's environment, so
/// `AGENTSPACE_STATE_DIR` and `AGENTSPACE_SSH_DIR` reach the run if and only if the CLI had them
/// set and not empty, which the context's `state_dir_env` and `ssh_dir_env` say (the T03 pin as
/// amended, ce0967f), each made full.
fn run_environment(ctx: &Context, home: &Path) -> Vec<(&'static str, OsString)> {
    let folder = |value: &Option<PathBuf>| {
        value
            .as_deref()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| full(p).into_os_string())
            .unwrap_or_default()
    };
    let proxy = ctx
        .proxy_override
        .as_deref()
        .filter(|c| !c.is_empty())
        .map(OsString::from)
        .unwrap_or_default();
    vec![
        ("USERPROFILE", home.as_os_str().to_os_string()),
        ("AGENTSPACE_STATE_DIR", folder(&ctx.state_dir_env)),
        ("AGENTSPACE_SSH_DIR", folder(&ctx.ssh_dir_env)),
        // A command line, passed exactly as the CLI had it, never made full.
        ("AGENTSPACE_PROXY_COMMAND", proxy),
    ]
}

/// Step 5: makes the host's folder when it is missing, then starts the run detached, in the home
/// folder, and waits for the start, never for the run, at most `bound`. A start that fails, or
/// does not return within `bound`, changes nothing more and fails nothing. **It answers what became of
/// the start**: `NotBegun` only when the host's folder could not be made or the start's thread could
/// not be spawned (D158 U6 writes its log line only for a start begun), `Failed` when the start
/// answered an error or panicked, and `Started` otherwise, one that has not returned within `bound`
/// included.
///
/// The start MUST always be begun once step 4 has written `last_attempt_at`, or the record would
/// say a run was started when none was, and none would start for 5 minutes (driver.md, a start
/// counts as made because it was begun). So a `bound` already used up waits a floor of one second
/// rather than skipping the start; check_pending's whole call still ends within its 20 seconds.
pub(crate) fn start_run(
    ctx: &Context,
    key: &HostKey,
    run: Run,
    detach: &SharedDetach,
    bound: Duration,
) -> StartOutcome {
    let bound = bound.max(Duration::from_secs(1));
    let home = full(&ctx.home);
    // The host's own folder, `hosts\<host name>\` (D91; pin P12). A failure to make it is a start
    // that fails.
    if fs::create_dir_all(hosts::host_dir_keyed(&home, key)).is_err() {
        return StartOutcome::NotBegun;
    }
    let env = run_environment(ctx, &home);
    let detach = Arc::clone(detach);
    let (answer, receive) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("agentspace-driver-start".to_string())
        .spawn(move || {
            let args: Vec<&str> = run.args.iter().map(String::as_str).collect();
            let env: Vec<(&str, &OsStr)> = env.iter().map(|(n, v)| (*n, v.as_os_str())).collect();
            // Nobody reads the answer of a start that outlived its bound.
            let _ = answer.send(detach.start(&run.program, &args, &home, &env));
        });
    if spawned.is_err() {
        return StartOutcome::NotBegun;
    }
    match receive.recv_timeout(bound) {
        Ok(Ok(())) | Err(RecvTimeoutError::Timeout) => StartOutcome::Started,
        // The thread ended with no answer: the start panicked.
        Ok(Err(_)) | Err(RecvTimeoutError::Disconnected) => StartOutcome::Failed,
    }
}

#[cfg(test)]
#[path = "../../agentspace-hosts/tests/common/free_within.rs"]
mod free_within;

#[cfg(test)]
mod tests {
    use super::free_within::{FREE_WITHIN, free_within};
    use super::*;
    use crate::sizes::{SIZES, instance_type_for};
    use std::sync::Mutex;

    /// One start a fake detach was asked for. The environment is kept by name, and a test
    /// compares values it set itself.
    #[derive(Clone)]
    struct Started {
        program: PathBuf,
        args: Vec<String>,
        cwd: PathBuf,
        env: Vec<(String, OsString)>,
    }

    #[derive(Default)]
    struct Fake {
        starts: Mutex<Vec<Started>>,
        refuse: bool,
        hang: Option<Duration>,
    }

    impl Detach for Fake {
        fn start(
            &self,
            program: &Path,
            args: &[&str],
            cwd: &Path,
            env: &[(&str, &OsStr)],
        ) -> Result<(), String> {
            if let Some(d) = self.hang {
                std::thread::sleep(d);
            }
            self.starts.lock().unwrap().push(Started {
                program: program.to_path_buf(),
                args: args.iter().map(|a| a.to_string()).collect(),
                cwd: cwd.to_path_buf(),
                env: env
                    .iter()
                    .map(|(n, v)| (n.to_string(), v.to_os_string()))
                    .collect(),
            });
            if self.refuse {
                Err("Refused.".to_string())
            } else {
                Ok(())
            }
        }
    }

    struct Fx {
        _tmp: tempfile::TempDir,
        ctx: Context,
        fake: Arc<Fake>,
        detach: SharedDetach,
    }

    fn fx_with(fake: Fake) -> Fx {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        let home = root.join("home");
        let bin = root.join("bin");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&bin).unwrap();
        let operator = bin.join(OPERATOR_FILE);
        fs::write(&operator, b"").unwrap();
        let ctx = Context {
            home: home.clone(),
            ssh_dir: home.join(".ssh"),
            proxy_override: None,
            system_root: Some("C:\\Windows".to_string()),
            own_exe: bin.join("agentspace.exe"),
            state_dir: home.join(".agentspace"),
            operator_program: Some(operator),
            state_dir_env: None,
            ssh_dir_env: None,
        };
        let fake = Arc::new(fake);
        let detach: SharedDetach = fake.clone();
        Fx {
            _tmp: tmp,
            ctx,
            fake,
            detach,
        }
    }

    fn fx() -> Fx {
        fx_with(Fake::default())
    }

    impl Fx {
        fn starts(&self) -> Vec<Started> {
            self.fake.starts.lock().unwrap().clone()
        }
        fn write(&self, name: &str, text: &str) {
            let dir = self.ctx.home.join(".agentspace");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(name), text).unwrap();
        }
        fn list(&self, project: &str) {
            self.write(
                "projects.json",
                &format!(
                    r#"{{"version":0,"projects":[{{"name":"{project}","approved":"2026-11-20"}}]}}"#
                ),
            );
        }
        fn registry(&self) -> Option<Vec<u8>> {
            fs::read(self.ctx.home.join(".agentspace").join("hosts.json")).ok()
        }
        fn host(&self, project: &str) -> Option<Host> {
            hosts::host_for(&hosts::read(&self.ctx.home).unwrap(), project).cloned()
        }
        fn seed_with(&self, record: &str) {
            self.write(
                "hosts.json",
                &format!(
                    r#"{{"version":0,"hosts":[{{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready"}},{record}]}}"#
                ),
            );
        }
        fn check(&self, project: &str) -> PendingCheck {
            self.check_on(project, "linux/arm64")
        }
        /// `check_pending` for a lease whose stored platform, which the CLI passes, is `platform`.
        fn check_on(&self, project: &str, platform: &str) -> PendingCheck {
            let lease = LeaseRef {
                id: "3f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90",
                project,
                platform,
                host: None,
            };
            check_pending(&self.ctx, &lease, &self.detach)
        }
        fn place(&self, project: &str) -> Result<Placed, Failure> {
            place(&self.ctx, &request(project), &self.detach)
        }
    }

    fn request(project: &str) -> PlaceRequest<'_> {
        PlaceRequest {
            id: "3f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90",
            project,
            platform: "linux/arm64",
            host: None,
            profile: "agent-linux",
            size: "m",
            ttl_seconds: 3600,
            gpu: None,
            class: None,
            memory_gib: None,
            disks: &[],
            fast_scratch: false,
        }
    }

    fn ago(seconds: i64) -> String {
        format_time(now() - seconds)
    }

    #[test]
    fn an_unsupported_request_answers_before_any_file_is_read_or_made() {
        let f = fx();
        f.write("hosts.json", "not json");
        // From v0.12 windows/amd64 is supported; windows/arm64 stays unsupported (D98), and a
        // profile that is not the platform's own is unsupported too (D93).
        for (platform, profile, size, want) in [
            (
                "windows/arm64",
                "agent-linux",
                "xxl",
                &["unsupported_platform", "unsupported_size"][..],
            ),
            (
                "windows/amd64",
                "agent-linux",
                "xl",
                &["unsupported_profile"][..],
            ),
            (
                "linux/amd64",
                "agent-windows",
                "m",
                &["unsupported_profile"][..],
            ),
        ] {
            let mut r = request("other");
            r.platform = platform;
            r.profile = profile;
            r.size = size;
            let Placed::Unsatisfiable { reasons } = place(&f.ctx, &r, &f.detach).unwrap() else {
                panic!("Not unsatisfiable");
            };
            let codes: Vec<&str> = reasons.iter().map(|r| r.code).collect();
            assert_eq!(codes, want, "{platform} {profile} {size}");
        }
        // The GPU asked is judged with them (D206 G3): `linux/arm64` at `xl` has no reason without it.
        let mut r = request("other");
        r.size = "xl";
        r.gpu = Some("l4");
        assert_eq!(
            place(&f.ctx, &r, &f.detach).unwrap(),
            Placed::Unsatisfiable {
                reasons: vec![Reason {
                    code: "unsupported_platform",
                    message: "Platform 'linux/arm64' has no GPU 'l4'; a GPU lease is for windows/amd64 alone. Ask for one with --platform windows/amd64.".to_string(),
                }]
            }
        );
        // And so are more memory than the size can have (D217 M3). A disk is no reason.
        let asks = [agentspace_driver_api::DiskAsked {
            name: "git-repo",
            from: None,
            gib: 64,
        }];
        for (memory_gib, disks, want) in [
            (Some(64), &[][..], &["unsupported_memory"][..]),
            (Some(64), &asks[..], &["unsupported_memory"][..]),
        ] {
            let mut r = request("other");
            r.memory_gib = memory_gib;
            r.disks = disks;
            let Placed::Unsatisfiable { reasons } = place(&f.ctx, &r, &f.detach).unwrap() else {
                panic!("Not unsatisfiable");
            };
            let codes: Vec<&str> = reasons.iter().map(|r| r.code).collect();
            assert_eq!(codes, want);
        }
        assert!(!f.ctx.home.join(".agentspace").join("hosts.lock").exists());
        assert!(f.starts().is_empty());
    }

    #[test]
    fn a_project_with_no_host_and_not_listed_is_unknown_and_writes_nothing() {
        let f = fx();
        assert_eq!(f.place("other").unwrap(), Placed::UnknownProject);
        assert_eq!(f.registry(), None);
        assert!(f.starts().is_empty());
        assert!(!f.ctx.home.join(".agentspace").join("leases").exists());
    }

    #[test]
    fn a_registry_or_list_that_is_not_valid_fails_the_place_and_writes_nothing() {
        let f = fx();
        f.write("hosts.json", "{}");
        let e = f.place("other").unwrap_err();
        assert_eq!(
            e.message,
            "The lease's host could not be looked up: agentspace's host records are not valid. Nothing was recorded."
        );
        let f = fx();
        f.write("projects.json", "{}");
        let e = f.place("other").unwrap_err();
        assert_eq!(
            e.message,
            "The lease's host could not be looked up: agentspace's project list is not valid. Nothing was recorded."
        );
        assert_eq!(f.registry(), None);
        // An existing host still needs a readable list for its limits (D261 G7).
        f.write("hosts.json", SWIMCOACH_READY);
        assert_eq!(f.place("swimcoach").unwrap_err().message, e.message);
    }

    /// D128: with no registry, swimcoach has no host, and until its entry is in the project list
    /// it is unknown, as any unlisted project is (D191 U1); nothing is written or started.
    #[test]
    fn a_swimcoach_lease_with_no_registry_and_no_entry_is_an_unknown_projects() {
        let f = fx();
        assert_eq!(f.place("swimcoach").unwrap(), Placed::UnknownProject);
        assert_eq!(f.registry(), None);
        assert!(f.starts().is_empty());
    }

    #[test]
    fn a_pending_answer_checks_the_ca_first_and_writes_and_starts_nothing_without_one() {
        let f = fx();
        f.list("other");
        let e = f.place("other").unwrap_err();
        assert_eq!(
            e.message,
            "agentspace's certificate authority has not been set up, so no certificate can be issued. Nothing was changed; the operator sets it up."
        );
        assert_eq!(f.registry(), None);
        assert!(f.starts().is_empty());
    }

    #[test]
    fn check_pending_for_a_listed_project_adds_the_record_and_starts_one_run() {
        let f = fx();
        f.list("other");
        let t0 = now();
        assert_eq!(f.check("other"), PendingCheck::Started);
        let t1 = now();
        let host = f.host("other").unwrap();
        assert_eq!(host.state, HostState::Creating);
        assert_eq!(host.stack, "agentspace-host-other");
        assert_eq!(host.last_success_at, None);
        // Bracketed by the clock read before and after the call, not by a margin from now.
        let at = parse_time(host.last_attempt_at.as_deref().unwrap()).unwrap();
        assert!(t0 <= at && at <= t1);
        // With no registry the record is the file's only one (D128).
        let all = hosts::read(&f.ctx.home).unwrap();
        assert_eq!(all.hosts.len(), 1);
        let starts = f.starts();
        assert_eq!(starts.len(), 1);
        assert_eq!(starts[0].program, f.ctx.operator_program.clone().unwrap());
        assert_eq!(starts[0].args, ["provision", "-Host", "other"]);
        assert_eq!(starts[0].cwd, f.ctx.home);
        assert!(
            f.ctx
                .home
                .join(".agentspace")
                .join("hosts")
                .join("other")
                .is_dir()
        );
        assert!(
            !f.ctx
                .home
                .join(".agentspace")
                .join("hosts")
                .join("other")
                .join("provision.lock")
                .exists()
        );
        // Within 5 minutes, nothing more.
        let before = f.registry();
        assert_eq!(f.check("other"), PendingCheck::Nothing);
        assert_eq!(f.starts().len(), 1);
        assert_eq!(f.registry(), before);
        // Nothing of the lease state file.
        assert!(!f.ctx.state_dir.join("leases.json").exists());
        assert!(!f.ctx.state_dir.join("leases.lock").exists());
    }

    #[test]
    fn the_run_gets_the_four_variables_and_only_those_the_cli_set() {
        let f = fx();
        f.list("other");
        assert_eq!(f.check("other"), PendingCheck::Started);
        let env = &f.starts()[0].env;
        let get = |name: &str| env.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone());
        assert_eq!(
            get("USERPROFILE"),
            Some(f.ctx.home.clone().into_os_string())
        );
        assert_eq!(get("AGENTSPACE_STATE_DIR"), Some(OsString::new()));
        assert_eq!(get("AGENTSPACE_SSH_DIR"), Some(OsString::new()));
        assert_eq!(get("AGENTSPACE_PROXY_COMMAND"), Some(OsString::new()));
        assert_eq!(env.len(), 4);

        let mut f = fx();
        let elsewhere = f.ctx.home.parent().unwrap().join("state");
        let ssh = f.ctx.home.parent().unwrap().join("ssh");
        f.ctx.state_dir = elsewhere.clone();
        f.ctx.ssh_dir = ssh.clone();
        f.ctx.state_dir_env = Some(elsewhere.clone());
        f.ctx.ssh_dir_env = Some(ssh.clone());
        f.ctx.proxy_override = Some("relative\\proxy.cmd %h".to_string());
        f.list("other");
        assert_eq!(f.check("other"), PendingCheck::Started);
        let env = &f.starts()[0].env;
        let get = |name: &str| env.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone());
        assert_eq!(
            get("AGENTSPACE_STATE_DIR"),
            Some(elsewhere.into_os_string())
        );
        assert_eq!(get("AGENTSPACE_SSH_DIR"), Some(ssh.into_os_string()));
        assert_eq!(
            get("AGENTSPACE_PROXY_COMMAND"),
            Some(OsString::from("relative\\proxy.cmd %h"))
        );
    }

    #[test]
    fn a_ready_host_keeps_ready_and_only_its_last_attempt_changes() {
        let f = fx();
        f.seed_with(
            r#"{"project":"other","stack":"agentspace-host-other","state":"ready","instance_id":"i-1234567890abcdef0"}"#,
        );
        assert_eq!(f.check("other"), PendingCheck::Started);
        let host = f.host("other").unwrap();
        assert_eq!(host.state, HostState::Ready);
        assert_eq!(host.instance_id.as_deref(), Some("i-1234567890abcdef0"));
        assert!(host.last_attempt_at.is_some());
        assert_eq!(f.starts().len(), 1);
    }

    /// #0189: the exact 5-minute boundary is decided against a fixed `now`, never the clock. The
    /// test before this one seeded `ago(299)` and let `check_pending` read the clock again, at
    /// second resolution: whenever a whole second ticked over between the two reads, the record
    /// was 300 seconds old and due, so it failed alone too, about as often as the fixture's own
    /// time is a fraction of a second. Through `check_pending` the margins are now a minute each
    /// way, which no parallel build closes.
    #[test]
    fn a_failed_record_five_minutes_old_runs_again_and_a_newer_one_does_not() {
        let at = |s: i64| format_time(NOW - s);
        assert!(!spacing_allows(Some(&at(299)), None, None, NOW));
        assert!(spacing_allows(Some(&at(300)), None, None, NOW));
        assert!(spacing_allows(Some(&at(301)), None, None, NOW));

        let f = fx();
        f.seed_with(&format!(
            r#"{{"project":"other","stack":"agentspace-host-other","state":"failed","last_attempt_at":"{}"}}"#,
            ago(240)
        ));
        let before = f.registry();
        assert_eq!(f.check("other"), PendingCheck::Nothing);
        assert!(f.starts().is_empty());
        assert_eq!(f.registry(), before);

        let f = fx();
        f.seed_with(&format!(
            r#"{{"project":"other","stack":"agentspace-host-other","state":"failed","last_attempt_at":"{}"}}"#,
            ago(360)
        ));
        assert_eq!(f.check("other"), PendingCheck::Started);
        assert_eq!(f.starts().len(), 1);
        let host = f.host("other").unwrap();
        assert_eq!(host.state, HostState::Creating);
    }

    // ---- v0.10: D77, a run due at once after one that succeeded ---------------------------------

    #[test]
    fn spacing_is_due_at_once_after_a_success_at_or_after_the_attempt() {
        let at = |s: i64| format_time(NOW - s);
        // The run that started 10 seconds ago succeeded: at a later second, and in the same one.
        assert!(spacing_allows(Some(&at(10)), Some(&at(2)), None, NOW));
        assert!(spacing_allows(Some(&at(10)), Some(&at(10)), None, NOW));
        assert!(spacing_allows(Some(&at(0)), Some(&at(0)), None, NOW));
        // No attempt at all is due, whatever the success says.
        assert!(spacing_allows(None, None, None, NOW));
        assert!(spacing_allows(None, Some(&at(10)), None, NOW));
    }

    #[test]
    fn spacing_waits_five_minutes_after_a_failure_a_death_or_a_start_not_yet_locked() {
        let at = |s: i64| format_time(NOW - s);
        // A failed run, or one whose placing failed or left a lease: the success is an earlier
        // run's, before this attempt.
        assert!(!spacing_allows(Some(&at(10)), Some(&at(11)), None, NOW));
        assert!(!spacing_allows(Some(&at(10)), Some(&at(299)), None, NOW));
        // A run that died, or a start whose run has not yet taken its lock: no success at all,
        // since every start removes it.
        assert!(!spacing_allows(Some(&at(10)), None, None, NOW));
        assert!(!spacing_allows(Some(&at(0)), None, None, NOW));
        // A success that is not a time is no success.
        assert!(!spacing_allows(
            Some(&at(10)),
            Some("not a time"),
            None,
            NOW
        ));
        // The 5 minutes still end the wait.
        assert!(spacing_allows(Some(&at(300)), Some(&at(400)), None, NOW));
    }

    /// A note of `cause` left `ago` seconds before `NOW`.
    fn note(ago: i64, cause: SetupCause) -> RunNote {
        RunNote {
            at: NOW - ago,
            cause,
        }
    }

    fn no_capacity() -> SetupCause {
        SetupCause::NoCapacity {
            instance_type: "g6e.4xlarge".to_string(),
            zones: vec!["us-east-2a".to_string()],
        }
    }

    /// Every cause but a host AWS had none free for.
    fn other_causes() -> impl Iterator<Item = SetupCause> {
        let region = "us-east-1".to_string();
        let code = "Client.InternalError".to_string();
        let disk = hosts::DiskFault {
            name: "git-repo".to_string(),
            why: hosts::DiskWhy::Failed,
        };
        SetupCause::ALL.into_iter().chain([
            SetupCause::NoNetwork { region },
            SetupCause::StartFailed { code },
            SetupCause::DiskFull { free_mib: 0 },
            SetupCause::Disks(vec![disk]),
        ])
    }

    /// D252 A1: after a run that AWS had no host free for, the next is due 1 minute after that one began,
    /// and after any other 5 minutes after it. 59 and 299 seconds are not due, 60 and 300 are.
    #[test]
    fn spacing_is_one_minute_after_a_run_aws_had_no_host_free_for_and_five_after_any_other() {
        let due = |attempt: i64, note: Option<RunNote>| {
            let attempt = format_time(NOW - attempt);
            spacing_allows(Some(&attempt), None, note.as_ref(), NOW)
        };
        // The last run's own note, of the second it began in and of a later one.
        for left in [59, 30, 0] {
            assert!(!due(59, Some(note(left, no_capacity()))), "{left}");
        }
        for left in [60, 59, 0] {
            assert!(due(60, Some(note(left, no_capacity()))), "{left}");
        }
        assert!(due(299, Some(note(299, no_capacity()))));
        assert!(due(300, Some(note(10, no_capacity()))));
        // An earlier run's, by one second and by an hour.
        for older in [1, 3600] {
            for (attempt, want) in [(59, false), (60, false), (299, false), (300, true)] {
                let left = Some(note(attempt + older, no_capacity()));
                assert_eq!(due(attempt, left), want, "{attempt} {older}");
            }
        }
        // Another cause's, and none.
        for (attempt, want) in [(59, false), (60, false), (299, false), (300, true)] {
            for cause in other_causes() {
                let left = Some(note(attempt, cause.clone()));
                assert_eq!(due(attempt, left), want, "{attempt} {cause:?}");
            }
            assert_eq!(due(attempt, None), want, "{attempt}");
        }
        // A run that succeeded is no retry, whatever note stands.
        let at = |s: i64| format_time(NOW - s);
        let left = note(10, no_capacity());
        assert!(spacing_allows(
            Some(&at(10)),
            Some(&at(2)),
            Some(&left),
            NOW
        ));
        assert!(spacing_allows(None, None, Some(&left), NOW));
    }

    /// The same as the run's start reads it, from the host's `run-refused` file: a note that is whole, one
    /// that cannot be read and none; and a run that holds the lock, beside which none is due at any age.
    #[test]
    fn a_run_is_due_by_the_hosts_own_note_and_never_beside_a_run() {
        let f = fx();
        let key = HostKey::linux_arm64("other");
        let home = &f.ctx.home;
        fs::create_dir_all(hosts::host_dir_keyed(home, &key)).unwrap();
        let due = |attempt: i64| {
            let attempt = format_time(NOW - attempt);
            run_is_due(home, &key, Some(&attempt), None, NOW)
        };
        let ages = [59, 60, 299, 300];
        let in_five = [Due::No, Due::No, Due::No, Due::Yes];
        assert_eq!(ages.map(due), in_five, "No note");
        hosts::write_run_note(home, &key, SetupCause::Deploy, NOW - 10).unwrap();
        assert_eq!(ages.map(due), in_five, "Another cause's");
        hosts::write_run_note(home, &key, no_capacity(), NOW - 10).unwrap();
        assert_eq!(ages.map(due), [Due::No, Due::Yes, Due::Yes, Due::Yes]);
        let path = hosts::host_run_refused_path_keyed(home, &key);
        let whole = fs::read_to_string(&path).unwrap();
        fs::write(&path, &whole[..whole.len() - 2]).unwrap();
        assert_eq!(ages.map(due), in_five, "A note cut short");
        hosts::write_run_note(home, &key, no_capacity(), NOW - 10).unwrap();
        let _held = hosts::try_run_lock_keyed(home, &key).unwrap().unwrap();
        assert_eq!(ages.map(due), [Due::No; 4], "A run holds the lock");
    }

    /// `check_pending` goes by that rule: beside a no-capacity note a try 90 seconds old is followed by
    /// another, whose own start then makes the note an earlier run's; beside another cause's it is not.
    #[test]
    fn check_pending_starts_a_run_a_minute_after_one_aws_had_no_host_free_for() {
        for (cause, want) in [
            (no_capacity(), PendingCheck::Started),
            (SetupCause::Start, PendingCheck::Nothing),
        ] {
            let f = fx();
            f.seed_with(&ran("failed", 90, None));
            let key = HostKey::linux_arm64("other");
            fs::create_dir_all(hosts::host_dir_keyed(&f.ctx.home, &key)).unwrap();
            hosts::write_run_note(&f.ctx.home, &key, cause.clone(), now() - 80).unwrap();
            assert_eq!(f.check("other"), want, "{cause:?}");
            let starts = usize::from(want == PendingCheck::Started);
            assert_eq!(f.starts().len(), starts, "{cause:?}");
            assert_eq!(f.check("other"), PendingCheck::Nothing, "{cause:?}");
            assert_eq!(f.starts().len(), starts, "{cause:?}");
        }
    }

    /// A record whose last run, started `attempt` seconds ago, ended `success` seconds ago.
    fn ran(state: &str, attempt: i64, success: Option<i64>) -> String {
        let success = success
            .map(|s| format!(r#","last_success_at":"{}""#, ago(s)))
            .unwrap_or_default();
        format!(
            r#"{{"project":"other","stack":"agentspace-host-other","state":"{state}","instance_id":"i-1234567890abcdef0","last_attempt_at":"{}"{success}}}"#,
            ago(attempt)
        )
    }

    #[test]
    fn a_run_is_due_at_once_after_one_that_succeeded_and_the_start_removes_the_success() {
        let f = fx();
        f.seed_with(&ran("ready", 30, Some(20)));
        let t0 = now();
        assert_eq!(f.check("other"), PendingCheck::Started);
        let t1 = now();
        assert_eq!(f.starts().len(), 1, "A run that succeeded is not a retry");
        let host = f.host("other").unwrap();
        assert_eq!(host.state, HostState::Ready);
        let at = parse_time(host.last_attempt_at.as_deref().unwrap()).unwrap();
        assert!(
            t0 <= at && at <= t1,
            "last_attempt_at is the start's own time"
        );
        assert_eq!(
            host.last_success_at, None,
            "The write that sets last_attempt_at removes last_success_at"
        );
        assert_eq!(host.instance_id.as_deref(), Some("i-1234567890abcdef0"));
        // The start after that one waits its 5 minutes, unless that run succeeds in turn.
        let before = f.registry();
        assert_eq!(f.check("other"), PendingCheck::Nothing);
        assert_eq!(f.starts().len(), 1);
        assert_eq!(f.registry(), before);
    }

    #[test]
    fn a_success_in_the_same_second_as_its_attempt_is_a_success() {
        let f = fx();
        f.seed_with(&ran("ready", 30, Some(30)));
        assert_eq!(f.check("other"), PendingCheck::Started);
        assert_eq!(f.starts().len(), 1);
    }

    #[test]
    fn no_run_within_five_minutes_of_a_failure_or_a_run_that_died() {
        // A failed run on a `ready` host: the success is the run before it.
        for record in [
            ran("ready", 30, Some(400)),
            ran("ready", 30, None),
            ran("creating", 30, None),
            ran("failed", 30, Some(31)),
        ] {
            let f = fx();
            f.seed_with(&record);
            let before = f.registry();
            assert_eq!(f.check("other"), PendingCheck::Nothing);
            assert!(f.starts().is_empty(), "{record}");
            assert_eq!(f.registry(), before, "{record}");
        }
    }

    #[test]
    fn a_held_run_lock_starts_nothing_even_after_a_success() {
        let f = fx();
        f.seed_with(&ran("ready", 30, Some(20)));
        let held = hosts::try_run_lock(&f.ctx.home, "other").unwrap().unwrap();
        let before = f.registry();
        assert_eq!(f.check("other"), PendingCheck::Nothing);
        assert!(f.starts().is_empty());
        assert_eq!(f.registry(), before, "Nothing is written, the success kept");
        drop(held);
        assert_eq!(f.check("other"), PendingCheck::Started);
        assert_eq!(f.starts().len(), 1);
        assert_eq!(f.host("other").unwrap().last_success_at, None);
    }

    #[cfg(windows)]
    #[test]
    fn place_starts_a_run_at_once_after_a_success_and_removes_it() {
        let f = fx_ca();
        f.seed_with(&format!(
            r#"{{"project":"other","stack":"agentspace-host-other","state":"ready","instance_type":"m9g.4xlarge","last_attempt_at":"{}","last_success_at":"{}"}}"#,
            ago(30),
            ago(20)
        ));
        assert_eq!(f.place_size("other", "m").unwrap(), Placed::Pending);
        assert_eq!(f.starts().len(), 1);
        let host = f.host("other").unwrap();
        assert_eq!(host.last_success_at, None);
        assert_eq!(host.state, HostState::Ready);
        assert_eq!(host.instance_type.as_deref(), Some("m9g.4xlarge"));
        // And the next place within 5 minutes starts nothing.
        let before = f.registry();
        assert_eq!(f.place_size("other", "m").unwrap(), Placed::Pending);
        assert_eq!(f.starts().len(), 1);
        assert_eq!(f.registry(), before);
    }

    #[test]
    fn a_held_run_lock_starts_nothing_and_writes_nothing() {
        let f = fx();
        f.seed_with(r#"{"project":"other","stack":"agentspace-host-other","state":"creating"}"#);
        let held = hosts::try_run_lock(&f.ctx.home, "other").unwrap().unwrap();
        let before = f.registry();
        assert_eq!(f.check("other"), PendingCheck::Nothing);
        assert!(f.starts().is_empty());
        assert_eq!(f.registry(), before);
        drop(held);
        assert_eq!(f.check("other"), PendingCheck::Started);
        assert_eq!(f.starts().len(), 1);
    }

    #[test]
    fn a_held_registry_lock_makes_check_pending_return_at_once() {
        let f = fx();
        f.list("other");
        let held = hosts::lock(&f.ctx.home).unwrap();
        let begun = Instant::now();
        assert_eq!(f.check("other"), PendingCheck::Nothing);
        // Well under the lock's 30-second wait, which is what a wait would take, and wide enough
        // that a parallel build does not reach it.
        assert!(begun.elapsed() < Duration::from_secs(10));
        assert!(f.starts().is_empty());
        drop(held);
        assert_eq!(f.registry(), None);
    }

    #[test]
    fn check_pending_for_a_project_not_listed_and_without_a_record_does_nothing() {
        let f = fx();
        assert_eq!(f.check("other"), PendingCheck::NotListed);
        assert_eq!(f.registry(), None);
        assert!(f.starts().is_empty());
        let f = fx();
        f.write("hosts.json", "{}");
        assert_eq!(f.check("other"), PendingCheck::Unreadable);
        assert!(f.starts().is_empty());
    }

    /// `check_pending` says that the run could not be started, and the message, which place prints, is
    /// the program's own.
    #[test]
    fn a_program_that_cannot_be_found_fails_and_writes_nothing() {
        let why = |f: &Fx| {
            assert_eq!(f.check("other"), PendingCheck::NotStarted);
            let run = operator_run(&f.ctx, &HostKey::linux_arm64("other"));
            run.unwrap_err().message
        };
        let mut f = fx();
        f.list("other");
        f.ctx.operator_program = Some(f.ctx.own_exe.with_file_name(OPERATOR_FILE));
        fs::remove_file(f.ctx.operator_program.as_ref().unwrap()).unwrap();
        assert_eq!(why(&f), OPERATOR_NOT_BESIDE);
        f.ctx.operator_program = Some(f.ctx.home.join("stand-in.exe"));
        assert_eq!(why(&f), OPERATOR_NAMED_MISSING);
        f.ctx.operator_program = None;
        assert_eq!(why(&f), OPERATOR_NOT_BESIDE);
        let cmd = f.ctx.home.join("stand-in.CMD");
        fs::write(&cmd, b"").unwrap();
        f.ctx.operator_program = Some(cmd.clone());
        f.ctx.system_root = Some(String::new());
        assert_eq!(why(&f), OPERATOR_NO_INTERPRETER);
        assert_eq!(f.registry(), None);
        assert!(f.starts().is_empty());

        f.ctx.system_root = Some("C:\\Windows\\".to_string());
        assert_eq!(f.check("other"), PendingCheck::Started);
        let start = &f.starts()[0];
        assert_eq!(
            start.program,
            PathBuf::from("C:\\Windows\\System32\\cmd.exe")
        );
        assert_eq!(
            start.args,
            [
                "/d",
                "/c",
                cmd.to_str().unwrap(),
                "provision",
                "-Host",
                "other"
            ]
        );
    }

    #[test]
    fn a_run_that_is_not_due_needs_no_program() {
        let mut f = fx();
        f.seed_with(&format!(
            r#"{{"project":"other","stack":"agentspace-host-other","state":"creating","last_attempt_at":"{}"}}"#,
            ago(10)
        ));
        f.ctx.operator_program = None;
        assert_eq!(f.check("other"), PendingCheck::Nothing);
        assert!(f.starts().is_empty());
    }

    #[test]
    fn a_start_that_fails_or_hangs_changes_nothing_more_and_is_bounded() {
        let f = fx_with(Fake {
            refuse: true,
            ..Fake::default()
        });
        f.list("other");
        assert_eq!(f.check("other"), PendingCheck::NotStarted);
        assert_eq!(f.host("other").unwrap().state, HostState::Creating);
        assert_eq!(f.starts().len(), 1);

        let f = fx_with(Fake {
            hang: Some(Duration::from_secs(25)),
            ..Fake::default()
        });
        f.list("other");
        let begun = Instant::now();
        assert_eq!(f.check("other"), PendingCheck::Started);
        assert!(begun.elapsed() < Duration::from_secs(20));
        assert!(f.host("other").unwrap().last_attempt_at.is_some());
    }

    #[test]
    fn a_run_lock_that_cannot_be_tried_starts_nothing() {
        // A file where the hosts folder belongs: the run lock is not a free lock, so no run is
        // due, and the record is added without `last_attempt_at`.
        let f = fx();
        f.list("other");
        f.write("hosts", "a file");
        assert_eq!(f.check("other"), PendingCheck::NotStarted);
        assert!(f.starts().is_empty());
        let host = f.host("other").unwrap();
        assert_eq!(host.state, HostState::Creating);
        assert_eq!(host.last_attempt_at, None);
    }

    #[test]
    fn a_folder_that_cannot_be_made_is_a_start_that_fails() {
        let f = fx();
        f.list("other");
        let home = f.ctx.home.clone();
        let detach = f.detach.clone();
        let run = operator_run(&f.ctx, &HostKey::linux_arm64("other")).unwrap();
        // The host's folder's place holds a file: the start makes nothing and starts nothing.
        fs::create_dir_all(hosts::hosts_dir(&home)).unwrap();
        fs::write(hosts::host_dir(&home, "other"), b"x").unwrap();
        let start = start_run(
            &f.ctx,
            &HostKey::linux_arm64("other"),
            run,
            &detach,
            Duration::from_secs(5),
        );
        assert_eq!(start, StartOutcome::NotBegun);
        assert!(!start.begun());
        assert!(f.starts().is_empty());
    }

    /// What `stop.rs` is told is as before #0532: a start that was begun counts as begun, one that then
    /// failed, panicked or has not returned included.
    #[test]
    fn a_start_that_was_begun_and_then_failed_still_counts_as_begun() {
        struct Panics;
        impl Detach for Panics {
            fn start(
                &self,
                _: &Path,
                _: &[&str],
                _: &Path,
                _: &[(&str, &OsStr)],
            ) -> Result<(), String> {
                panic!("The start panics")
            }
        }
        let refuse = Fake {
            refuse: true,
            ..Fake::default()
        };
        let hang = Fake {
            hang: Some(Duration::from_secs(5)),
            ..Fake::default()
        };
        let detaches: [(SharedDetach, StartOutcome); 4] = [
            (Arc::new(Fake::default()), StartOutcome::Started),
            (Arc::new(hang), StartOutcome::Started),
            (Arc::new(refuse), StartOutcome::Failed),
            (Arc::new(Panics), StartOutcome::Failed),
        ];
        for (n, (detach, want)) in detaches.into_iter().enumerate() {
            let f = fx();
            let key = HostKey::linux_arm64("other");
            let run = operator_run(&f.ctx, &key).unwrap();
            let bound = Duration::from_secs(if n == 1 { 1 } else { 60 });
            let start = start_run(&f.ctx, &key, run, &detach, bound);
            assert_eq!(start, want, "Start {n}");
            assert!(start.begun(), "Start {n}");
        }
    }

    /// A bound already used up still begins the start, since step 4 has written
    /// `last_attempt_at` and a record MUST NOT say a run was started when none was.
    #[test]
    fn a_bound_already_used_up_still_begins_the_start() {
        let f = fx();
        f.list("other");
        let detach = f.detach.clone();
        let run = operator_run(&f.ctx, &HostKey::linux_arm64("other")).unwrap();
        start_run(
            &f.ctx,
            &HostKey::linux_arm64("other"),
            run,
            &detach,
            Duration::ZERO,
        );
        assert_eq!(f.starts().len(), 1);
    }

    #[test]
    fn a_project_that_is_not_normalized_makes_no_path() {
        let f = fx();
        assert_eq!(f.check(".."), PendingCheck::Nothing);
        assert!(f.place("..").is_err());
        assert!(f.starts().is_empty());
    }

    // ---- v1.14: what `check_pending` answers (D197 W3, W4; #0532) ------------------------------

    /// A registry or a list that is not valid, or is a folder, is `Unreadable`; the list is read, and
    /// so can be `Unreadable`, only for a project with no record.
    #[test]
    fn check_pending_answers_unreadable_for_a_registry_or_a_list_it_needs() {
        for name in ["hosts.json", "projects.json"] {
            for text in [Some("not json"), Some("{}"), Some(""), None] {
                let f = fx();
                f.list("other");
                let path = f.ctx.home.join(".agentspace").join(name);
                match text {
                    Some(text) => fs::write(&path, text).unwrap(),
                    None => {
                        let _ = fs::remove_file(&path);
                        fs::create_dir(&path).unwrap();
                    }
                }
                assert_eq!(
                    f.check("other"),
                    PendingCheck::Unreadable,
                    "{name} {text:?}"
                );
                assert!(f.starts().is_empty(), "{name} {text:?}");
            }
        }
        let f = fx();
        f.seed_with(r#"{"project":"other","stack":"agentspace-host-other","state":"creating"}"#);
        f.write("projects.json", "not json");
        assert_eq!(f.check("other"), PendingCheck::Started);
    }

    /// With no record on the platform, a project the list does not name is `NotListed`, and one whose
    /// entry does not approve the platform `NotApproved`; one with a record is neither. Neither writes
    /// or starts anything.
    #[test]
    fn check_pending_answers_not_listed_and_not_approved_and_writes_nothing() {
        for platform in [ARM, AMD, WIN] {
            for listed in [false, true] {
                let f = fx();
                let other = if platform == ARM { AMD } else { ARM };
                if listed {
                    f.list_platforms(&[other]);
                } else {
                    f.list("another");
                }
                // A host on another platform is another host.
                f.hosts_with(&[&failed_on(other, "")]);
                let before = f.registry();
                let want = if listed {
                    PendingCheck::NotApproved
                } else {
                    PendingCheck::NotListed
                };
                assert_eq!(f.check_on("other", platform), want, "{platform}");
                assert!(f.starts().is_empty(), "{platform}");
                assert_eq!(f.registry(), before, "{platform}");
                f.hosts_with(&[&failed_on(platform, "")]);
                comes_free(&f.ctx.home);
                let with_record = f.check_on("other", platform);
                assert_eq!(with_record, PendingCheck::Started, "{platform}");
            }
        }
    }

    /// Each thing that keeps a due run from starting is `NotStarted`: the registry's lock, which is a
    /// folder here, the operator program, the run lock and a start that answers an error. The registry's
    /// own write and the host's folder are the next two tests'. (The thread that cannot be spawned has no
    /// test: nothing here can make it fail.)
    #[test]
    fn check_pending_answers_not_started_for_a_due_run_it_cannot_start() {
        const DUE: &str =
            r#"{"project":"other","stack":"agentspace-host-other","state":"creating"}"#;
        let at = |f: &Fx, name: &str| f.ctx.home.join(".agentspace").join(name);

        let f = fx();
        f.seed_with(DUE);
        fs::create_dir(at(&f, "hosts.lock")).unwrap();
        assert_eq!(f.check("other"), PendingCheck::NotStarted, "The lock");
        assert!(f.starts().is_empty());

        let mut f = fx();
        f.seed_with(DUE);
        f.ctx.operator_program = None;
        assert_eq!(f.check("other"), PendingCheck::NotStarted, "The program");

        // The host's folder is a file, so its run lock cannot be tried.
        let f = fx();
        f.seed_with(DUE);
        fs::create_dir(at(&f, "hosts")).unwrap();
        fs::write(at(&f, "hosts").join("other"), b"").unwrap();
        let before = f.registry();
        assert_eq!(f.check("other"), PendingCheck::NotStarted, "The run lock");
        assert_eq!(f.registry(), before);
        assert!(f.starts().is_empty());
        // With a run too recent to be due there is nothing to say of the same lock.
        f.seed_with(&ran("creating", 30, None));
        comes_free(&f.ctx.home);
        assert_eq!(f.check("other"), PendingCheck::Nothing, "Not due");

        let f = fx_with(Fake {
            refuse: true,
            ..Fake::default()
        });
        f.seed_with(DUE);
        assert_eq!(f.check("other"), PendingCheck::NotStarted, "The start");
        assert_eq!(f.starts().len(), 1);
        // Its attempt is recorded all the same, so the next is not due.
        assert_eq!(f.check("other"), PendingCheck::Nothing);
    }

    /// The registry's own words follow a write and a lock that failed, the system's number among them.
    #[test]
    fn a_registry_that_is_not_locked_or_not_written_says_why() {
        use hosts::Failure as Why;
        let code = if cfg!(windows) {
            "Windows error 5"
        } else {
            "error 5"
        };
        assert_eq!(
            registry_why(HostsError::Unwritable(Why::CannotMakeFolder(Some(5)))),
            format!(
                "agentspace's host records could not be written: the folder could not be made: {code}"
            )
        );
        assert_eq!(
            registry_why(HostsError::CannotLock(Why::CannotOpenLock)),
            "agentspace's host records could not be locked: the lock file could not be opened"
        );
    }

    /// The system refuses the write: a folder that takes no new file, or on Windows a registry that is
    /// read-only. The lease's failure says the step and the number that a direct call gets.
    #[test]
    fn a_registry_that_the_system_does_not_let_a_run_write_says_the_number() {
        /// The permissions that a path had, put back when this is dropped.
        struct AsBefore(PathBuf, fs::Permissions);
        impl Drop for AsBefore {
            fn drop(&mut self) {
                // A panic here would end the program when the test is already failing.
                let _ = fs::set_permissions(&self.0, self.1.clone());
            }
        }
        let f = fx();
        f.list("other");
        f.seed_with(r#"{"project":"third","stack":"agentspace-host-third","state":"ready"}"#);
        let before = f.registry();
        // The lock's file is there already, so that the write alone is refused.
        drop(hosts::lock(&f.ctx.home).unwrap());
        comes_free(&f.ctx.home);
        let dir = f.ctx.home.join(".agentspace");
        let closed = if cfg!(windows) {
            dir.join("hosts.json")
        } else {
            dir.clone()
        };
        let was = fs::metadata(&closed).unwrap().permissions();
        let mut now = was.clone();
        now.set_readonly(true);
        fs::set_permissions(&closed, now).unwrap();
        let _closed = AsBefore(closed, was);
        let (step, direct) = if cfg!(windows) {
            let direct = fs::OpenOptions::new()
                .write(true)
                .open(dir.join("hosts.json"));
            ("the file could not be replaced: Windows error", direct)
        } else {
            let direct = fs::File::create_new(dir.join("probe"));
            ("the temporary file could not be made: error", direct)
        };
        let Err(refusal) = direct else {
            println!("Skipped: the system refuses this user nothing, as root");
            return;
        };
        let code = refusal.raw_os_error().unwrap();
        // Past the CA, which only Windows can check, a place's run is recorded by this.
        let held = hosts::lock(&f.ctx.home).unwrap();
        let mut registry = hosts::read(&f.ctx.home).unwrap();
        let key = HostKey::linux_arm64("other");
        let Err(failure) = record_run(&f.ctx, &key, &mut registry, Record::New, &held) else {
            panic!("The write was let through");
        };
        assert_eq!(
            failure.message,
            host_lookup_failed(&format!(
                "agentspace's host records could not be written: {step} {code}"
            ))
        );
        assert_eq!(f.registry(), before);
        assert!(f.starts().is_empty());
    }

    /// A registry that can be read and not written.
    #[cfg(unix)]
    #[test]
    fn check_pending_answers_not_started_for_a_registry_it_cannot_write() {
        use std::os::unix::fs::PermissionsExt;
        let f = fx();
        f.list("other");
        // The lock's file is there already, so that the folder's mode stops the write alone.
        drop(hosts::lock(&f.ctx.home).unwrap());
        comes_free(&f.ctx.home);
        let dir = f.ctx.home.join(".agentspace");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();
        // Another user's rules, such as root's, MAY let the write through; then there is nothing to show.
        let writable = fs::write(dir.join("probe"), b"").is_ok();
        let answer = f.check("other");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        if !writable {
            assert_eq!(answer, PendingCheck::NotStarted);
            assert!(f.starts().is_empty());
            assert_eq!(f.registry(), None);
        }
    }

    /// A host's folder that cannot be made, though its run lock is free: the registry already says that a
    /// run began, and none did.
    #[cfg(unix)]
    #[test]
    fn check_pending_answers_not_started_for_a_folder_it_cannot_make() {
        use std::os::unix::fs::PermissionsExt;
        let f = fx();
        f.list("other");
        let dir = hosts::hosts_dir(&f.ctx.home);
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();
        // As above, another user's rules MAY let the folder be made.
        let writable = fs::write(dir.join("probe"), b"").is_ok();
        let answer = f.check("other");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        if !writable {
            assert_eq!(answer, PendingCheck::NotStarted);
            assert!(f.starts().is_empty());
            assert!(f.host("other").unwrap().last_attempt_at.is_some());
        }
    }

    /// Waits for a `hosts.lock` that was let go to be free (see [`free_within`]).
    fn comes_free(home: &Path) {
        let is_free = free_within(FREE_WITHIN, || hosts::try_lock(home).unwrap().is_some());
        assert!(is_free, "Still held");
    }

    // ---- v0.09: D66's table (driver.md, "On a `ready` host") ----------------------------------

    const NOW: i64 = 1_800_000_000;

    fn lease(state: &str, project: &str, driver: Option<&str>, size: &str) -> Lease {
        Lease {
            sized_for: None,
            plan: None,
            plan_source: None,
            resident: false,
            gpu: None,
            class: None,
            memory_gib: None,
            disks: Vec::new(),
            fast_scratch: false,
            for_project: None,
            label: None,
            touched_at: None,
            disks_end: false,
            retain: Vec::new(),
            silent: false,
            continues: None,
            id: "5f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90".to_string(),
            project: project.to_string(),
            state: state.to_string(),
            platform: "linux/arm64".to_string(),
            host: None,
            profile: "agent-linux".to_string(),
            size: size.to_string(),
            ttl_seconds: 3600,
            created_at: format_time(NOW - 600),
            expires_at: (state == "ready").then(|| format_time(NOW + 600)),
            released_at: None,
            ssh: (state == "ready").then(|| agentspace_state::Ssh {
                host_alias: format!("agentspace-{project}-5f2a9c1e"),
                user: "ubuntu".to_string(),
            }),
            reasons: None,
            driver: driver.map(str::to_string),
        }
    }

    /// A live `ready` lease of `project`, which holds its host.
    fn holding(project: &str) -> Lease {
        lease("ready", project, Some("ec2"), "m")
    }

    /// A `pending` lease of `project` that a run would place.
    fn waiting(project: &str, size: &str) -> Lease {
        lease("pending", project, Some("ec2"), size)
    }

    /// What a lease of `size` asks for, with `gpu` or `class`, and no memory.
    fn wants<'a>(size: &'a str, gpu: Option<&'a str>, class: Option<&'a str>) -> Asks<'a> {
        Asks {
            gpu,
            class,
            ..Asks::plain(size)
        }
    }

    /// The decision for a lease that asks for its size alone, as every test before v1.15 asks it, **which MUST
    /// NOT depend on whether the record holds a `full_run_at`** (D206 N3): each such test shows it.
    fn on_ready(
        size: &str,
        instance_type: Option<&str>,
        leases: &[Lease],
        key: &HostKey,
        now: i64,
    ) -> OnReady {
        let [with, without] = [true, false].map(|full_run| {
            let asks = Asks::plain(size);
            super::on_ready(asks, instance_type, full_run, leases, key, now)
        });
        assert_eq!(with, without, "A plain lease's answer follows full_run_at");
        without
    }

    fn decide(size: &str, instance_type: Option<&str>, leases: &[Lease]) -> OnReady {
        on_ready(size, instance_type, leases, &HostKey::linux_arm64("p"), NOW)
    }

    #[test]
    fn row_1_a_pending_lease_a_run_would_place_holds_every_new_lease_pending() {
        // Exactly, larger and smaller all answer `pending` while it exists.
        for (size, have) in [
            ("m", "m9g.xlarge"),
            ("s", "m9g.xlarge"),
            ("xl", "m9g.xlarge"),
        ] {
            let leases = [holding("p"), waiting("p", "l")];
            assert_eq!(
                decide(size, Some(have), &leases),
                OnReady::Pending,
                "{size}"
            );
        }
        // Only a run's lease counts: another driver's, none, a size outside SIZES, another
        // project's and a `ready` one do not hold the place `pending`. From v1.05 a live `ready`
        // lease of the project stands beside them, or row 3 would answer `pending` for want of one
        // (D153 F1).
        let not_a_runs = [
            holding("p"),
            lease("pending", "p", Some("x"), "l"),
            lease("pending", "p", None, "l"),
            lease("pending", "p", Some("ec2"), "xxl"),
            lease("pending", "q", Some("ec2"), "l"),
        ];
        assert_eq!(decide("m", Some("m9g.xlarge"), &not_a_runs), OnReady::Ready);
    }

    /// `lease`, with a disk asked.
    fn with_a_disk(mut lease: Lease) -> Lease {
        lease.disks = vec![agentspace_state::Disk {
            name: "git-repo".to_string(),
            from: None,
            gib: 100,
            iops: None,
            mbps: None,
        }];
        lease
    }

    /// D217 K3 and K6: a lease that waits for a disk on a host it is met by, which a live `ready` lease
    /// holds, keeps no other lease waiting. It counts for row 1 as before when nothing holds the host, and
    /// when the host does not meet it; and a lease with no disk beside it counts all the same.
    #[test]
    fn row_1_passes_over_a_lease_that_only_waits_for_its_disk() {
        let has = Some("m9g.xlarge");
        for size in ["s", "m"] {
            let waits = with_a_disk(waiting("p", size));
            let held = [holding("p"), waits.clone()];
            assert_eq!(decide("m", has, &held), OnReady::Ready, "{size}");
            assert_eq!(decide("s", has, &held), OnReady::Ready, "{size}");
            assert_eq!(decide("l", has, &held), OnReady::Refused, "{size}");
            // Row 2 is as it was.
            assert_eq!(decide("m", None, &held), OnReady::Pending, "{size}");
            assert_eq!(
                decide("m", has, std::slice::from_ref(&waits)),
                OnReady::Pending
            );
            let expired = Lease {
                expires_at: Some(format_time(NOW - 1)),
                ..holding("p")
            };
            assert_eq!(
                decide("m", has, &[expired, waits.clone()]),
                OnReady::Pending
            );
            let and_plain = [holding("p"), waits, waiting("p", "s")];
            assert_eq!(decide("m", has, &and_plain), OnReady::Pending);
        }
        // The host does not meet it, so a run would resize the host for it.
        let larger = [holding("p"), with_a_disk(waiting("p", "l"))];
        assert_eq!(decide("m", has, &larger), OnReady::Pending);
        // Another project's holder holds nothing here.
        let other = [holding("q"), with_a_disk(waiting("p", "m"))];
        assert_eq!(decide("m", has, &other), OnReady::Pending);
    }

    /// D217 K3: a lease that asks for a disk is never placed at once, and is otherwise answered as one that
    /// asks for none.
    #[test]
    fn a_lease_that_asks_for_a_disk_is_never_placed_at_once() {
        let asks = [agentspace_driver_api::DiskAsked {
            name: "git-repo",
            from: None,
            gib: 64,
        }];
        let f = fx();
        let mut host = Host::new(&HostKey::linux_arm64("other"), HostState::Ready);
        host.instance_type = Some("m9g.xlarge".to_string());
        let key = host.key();
        let live = |mut lease: Lease| {
            lease.expires_at = Some(ago(-600));
            lease
        };
        for (leases, size, plain, with_disk) in [
            (
                vec![live(holding("other"))],
                "m",
                OnReady::Ready,
                OnReady::Pending,
            ),
            (
                vec![live(holding("other"))],
                "s",
                OnReady::Ready,
                OnReady::Pending,
            ),
            (
                vec![live(holding("other"))],
                "l",
                OnReady::Refused,
                OnReady::Refused,
            ),
            (vec![], "m", OnReady::Pending, OnReady::Pending),
        ] {
            let file = agentspace_state::StateFile { leases };
            let text = agentspace_state::serialize(&file).unwrap();
            f.write("leases.json", std::str::from_utf8(&text).unwrap());
            for (disks, want) in [(&[][..], plain), (&asks[..], with_disk)] {
                let mut req = request("other");
                req.size = size;
                req.disks = disks;
                let got = decide_on_ready(&f.ctx, &req, &host, &key).unwrap();
                assert_eq!(got, want, "{size}, {} disks", disks.len());
            }
        }
    }

    #[test]
    fn fast_scratch_waits_for_a_disk_check_even_on_a_held_twin() {
        let f = fx();
        let key = HostKey::linux_arm64("other");
        let mut host = Host::new(&key, HostState::Ready);
        host.instance_type = Some("c9gd.xlarge".to_string());
        let held = Lease {
            expires_at: Some(ago(-600)),
            ..holding("other")
        };
        let file = agentspace_state::StateFile { leases: vec![held] };
        let text = agentspace_state::serialize(&file).unwrap();
        f.write("leases.json", std::str::from_utf8(&text).unwrap());
        let mut req = request("other");
        assert_eq!(
            decide_on_ready(&f.ctx, &req, &host, &key).unwrap(),
            OnReady::Ready
        );
        req.fast_scratch = true;
        assert_eq!(
            decide_on_ready(&f.ctx, &req, &host, &key).unwrap(),
            OnReady::Pending
        );
        host.instance_type = Some("m9g.xlarge".to_string());
        assert_eq!(
            decide_on_ready(&f.ctx, &req, &host, &key).unwrap(),
            OnReady::Refused
        );
        assert_eq!(
            no_capacity_held("linux/arm64", "m9g.xlarge", "other", None, (&req).into()),
            "No capacity for project 'other' at size 'm' with fast scratch. Its host is serving other leases without a fast scratch disk. Release them first."
        );
        // The disk check alone does not keep a second ordinary lease waiting on a held host.
        let waits = Lease {
            fast_scratch: true,
            ..waiting("p", "m")
        };
        let pair = [holding("p"), waits];
        assert_eq!(decide("m", Some("m9gd.xlarge"), &pair), OnReady::Ready);
        assert_eq!(decide("m", Some("m9g.xlarge"), &pair), OnReady::Pending);
    }

    /// D217 M2 and K3 together: a lease that asks for memory and a disk is refused for the memory on a held
    /// host without it, before any disk is thought of, and is `pending` for its disk on one that has it. One
    /// that waits on a held host keeps a new lease `pending` only when the host has not its memory.
    #[test]
    fn a_lease_with_memory_and_a_disk_is_judged_by_its_memory_first() {
        let asks = [agentspace_driver_api::DiskAsked {
            name: "git-repo",
            from: None,
            gib: 64,
        }];
        let f = fx();
        let key = HostKey::linux_arm64("other");
        let live = |mut lease: Lease| {
            lease.expires_at = Some(ago(-600));
            lease
        };
        let decide = |has: &str, leases: &[Lease], memory: Option<u32>, disks| {
            let mut host = Host::new(&key, HostState::Ready);
            host.instance_type = Some(has.to_string());
            let file = agentspace_state::StateFile {
                leases: leases.to_vec(),
            };
            let text = agentspace_state::serialize(&file).unwrap();
            f.write("leases.json", std::str::from_utf8(&text).unwrap());
            let mut req = request("other");
            (req.size, req.memory_gib, req.disks) = ("m", memory, disks);
            decide_on_ready(&f.ctx, &req, &host, &key).unwrap()
        };
        let held = [live(holding("other"))];
        // 8 GiB, 16 and 32, each with the size's 4 vCPUs.
        for (has, held_answer) in [
            ("c9g.xlarge", OnReady::Refused),
            ("m9g.xlarge", OnReady::Pending),
            ("r9g.xlarge", OnReady::Pending),
        ] {
            assert_eq!(
                decide(has, &held, Some(16), &asks[..]),
                held_answer,
                "{has}"
            );
            assert_eq!(
                decide(has, &[], Some(16), &asks[..]),
                OnReady::Pending,
                "{has}"
            );
            let mut waits = with_a_disk(waiting("other", "m"));
            waits.memory_gib = Some(16);
            waits.id = "9f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90".to_string();
            let and_it = [held[0].clone(), waits];
            let plain = match held_answer {
                OnReady::Refused => OnReady::Pending,
                _ => OnReady::Ready,
            };
            assert_eq!(decide(has, &and_it, None, &[][..]), plain, "{has}");
        }
    }

    #[test]
    fn row_2_no_type_or_one_outside_the_map_is_pending_never_no_capacity() {
        let leases = [holding("p")];
        assert_eq!(decide("xl", None, &leases), OnReady::Pending);
        assert_eq!(decide("m", None, &[]), OnReady::Pending);
        assert_eq!(
            decide("xl", Some("m9g.24xlarge"), &leases),
            OnReady::Pending
        );
        assert_eq!(decide("s", Some("M9G.large"), &leases), OnReady::Pending);
    }

    /// Row 3, as v1.05 splits it (D153 F1, D156 T4): exactly the size is `ready` while another
    /// live `ready` lease of the project on the platform holds the host, and `pending` while none
    /// does. Until v1.05 this test was `row_3_exactly_is_ready_whatever_holds_the_host`, and its
    /// first assertion, `ready` with no lease at all, is now `pending`. (plant P-a)
    #[test]
    fn row_3_exactly_is_ready_only_while_another_live_ready_lease_holds_the_host() {
        for size in SIZES {
            let have = instance_type_for(size);
            assert_eq!(decide(size, have, &[]), OnReady::Pending, "{size}");
            assert_eq!(
                decide(size, have, &[holding("p")]),
                OnReady::Ready,
                "{size}"
            );
        }
    }

    /// A live `ready` lease of the project on the platform holds the host whatever its driver:
    /// another driver's, such as the lease-cli lane's `conformance-holder`, and one with no
    /// driver, hold it as the EC2 driver's own does, for rows 3 to 5 (driver.md, "On a `ready`
    /// host"; D56's live lease names no driver). The lane's holder lease relies on it. (plant P-h:
    /// `holds_host` counting the driver `ec2` alone, which answers these `pending`)
    #[test]
    fn a_live_ready_lease_of_any_driver_holds_the_host() {
        for driver in [Some("conformance-holder"), Some("x"), None] {
            let leases = [lease("ready", "p", driver, "m")];
            assert!(
                holds_host(&leases, &HostKey::linux_arm64("p"), NOW),
                "{driver:?}"
            );
            assert_eq!(
                decide("m", Some("m9g.xlarge"), &leases),
                OnReady::Ready,
                "{driver:?}"
            );
            assert_eq!(
                decide("s", Some("m9g.xlarge"), &leases),
                OnReady::Ready,
                "{driver:?}"
            );
            assert_eq!(
                decide("l", Some("m9g.xlarge"), &leases),
                OnReady::Refused,
                "{driver:?}"
            );
        }
    }

    #[test]
    fn rows_4_and_5_a_live_ready_lease_places_on_a_larger_host_and_refuses_a_smaller_one() {
        let leases = [holding("p")];
        assert_eq!(decide("m", Some("m9g.2xlarge"), &leases), OnReady::Ready);
        assert_eq!(decide("s", Some("m9g.4xlarge"), &leases), OnReady::Ready);
        assert_eq!(decide("l", Some("m9g.xlarge"), &leases), OnReady::Refused);
        assert_eq!(decide("xl", Some("m9g.large"), &leases), OnReady::Refused);
    }

    /// D193: `2xl` is above `xl`, so beside a live `ready` lease it is refused on any smaller host,
    /// as `xl` is on a smaller one, and an 8xlarge host takes every size.
    #[test]
    fn a_2xl_lease_is_placed_on_an_8xlarge_host_and_refused_beside_a_lease_on_a_smaller_one() {
        let leases = [holding("p")];
        assert_eq!(decide("2xl", Some("m9g.8xlarge"), &leases), OnReady::Ready);
        assert_eq!(decide("xl", Some("m9g.8xlarge"), &leases), OnReady::Ready);
        assert_eq!(decide("s", Some("m9g.8xlarge"), &leases), OnReady::Ready);
        assert_eq!(
            decide("2xl", Some("m9g.4xlarge"), &leases),
            OnReady::Refused
        );
        assert_eq!(decide("2xl", Some("m9g.4xlarge"), &[]), OnReady::Pending);
        assert_eq!(decide("2xl", Some("m9g.8xlarge"), &[]), OnReady::Pending);
    }

    /// D206 G4d: `4xl` is above `2xl` in the same way, and a 16xlarge host takes every size.
    #[test]
    fn a_4xl_lease_is_placed_on_a_16xlarge_host_and_refused_beside_a_lease_on_a_smaller_one() {
        let leases = [holding("p")];
        for size in ["xs", "s", "m", "l", "xl", "2xl", "4xl"] {
            assert_eq!(
                decide(size, Some("m9g.16xlarge"), &leases),
                OnReady::Ready,
                "{size}"
            );
        }
        for have in ["m9g.8xlarge", "m9g.4xlarge", "c9g.large"] {
            assert_eq!(
                decide("4xl", Some(have), &leases),
                OnReady::Refused,
                "{have}"
            );
            assert_eq!(decide("4xl", Some(have), &[]), OnReady::Pending, "{have}");
        }
        assert_eq!(decide("4xl", Some("m9g.16xlarge"), &[]), OnReady::Pending);
    }

    #[test]
    fn row_6_with_nothing_holding_the_host_a_resize_either_way_is_pending() {
        assert_eq!(decide("m", Some("m9g.4xlarge"), &[]), OnReady::Pending);
        assert_eq!(decide("xl", Some("m9g.xlarge"), &[]), OnReady::Pending);
        // None of these holds the host: expired, released, unsatisfiable, another project's
        // `ready` lease, and a `pending` lease no run would place.
        let mut expired = holding("p");
        expired.expires_at = Some(format_time(NOW));
        let mut released = lease("released", "p", Some("ec2"), "m");
        released.released_at = Some(format_time(NOW - 60));
        let nothing_holds = [
            expired,
            released,
            lease("unsatisfiable", "p", Some("ec2"), "m"),
            holding("q"),
            lease("pending", "p", Some("ec2"), "xxl"),
        ];
        assert_eq!(
            decide("xl", Some("m9g.xlarge"), &nothing_holds),
            OnReady::Pending
        );
        assert_eq!(
            decide("s", Some("m9g.xlarge"), &nothing_holds),
            OnReady::Pending
        );
        // A `ready` lease one second before it expires still holds the host.
        let mut last_second = holding("p");
        last_second.expires_at = Some(format_time(NOW + 1));
        assert_eq!(
            decide("xl", Some("m9g.xlarge"), &[last_second]),
            OnReady::Refused
        );
    }

    // ---- v1.0: xs, a resident lease's size (D131) --------------------------------------------

    #[test]
    fn xs_on_a_held_c9g_large_host_is_ready_at_once_and_on_one_nothing_holds_is_pending() {
        // Row 3: exactly. From v1.05 it is `ready` only while another live `ready` lease holds the
        // host (D153 F1); until then this test was `xs_on_a_c9g_large_host_is_ready_at_once`, and
        // asserted `ready` with no lease at all. (plant P-a)
        assert_eq!(
            decide("xs", Some("c9g.large"), &[holding("p")]),
            OnReady::Ready
        );
        assert_eq!(decide("xs", Some("c9g.large"), &[]), OnReady::Pending);
    }

    #[test]
    fn xs_on_a_held_s_or_larger_host_is_placed_at_once() {
        // Row 4: a resize between classes is a resize like any other (D66, D68), so a larger M type
        // meets xs, and a host another live lease holds takes it at once.
        for have in [
            "m9g.large",
            "m9g.xlarge",
            "m9g.2xlarge",
            "m9g.4xlarge",
            "m9g.8xlarge",
            "m9g.16xlarge",
        ] {
            assert_eq!(
                decide("xs", Some(have), &[holding("p")]),
                OnReady::Ready,
                "{have}"
            );
        }
    }

    #[test]
    fn xs_on_an_s_or_larger_host_nothing_holds_is_pending_for_a_resize_down() {
        // Row 6: larger, and nothing holds the host.
        assert_eq!(decide("xs", Some("m9g.large"), &[]), OnReady::Pending);
    }

    #[test]
    fn xs_on_a_host_of_a_type_outside_the_map_is_pending() {
        // Row 2: a T class type, an older generation, or another column's type.
        for have in ["t4g.medium", "c8g.large", "c8a.large"] {
            assert_eq!(
                decide("xs", Some(have), &[holding("p")]),
                OnReady::Pending,
                "{have}"
            );
        }
    }

    #[test]
    fn a_c9g_large_host_another_lease_holds_takes_s_and_refuses_m() {
        // Row 3 for s, which is that machine too (D217 M1), and row 5 for m.
        assert_eq!(
            decide("s", Some("c9g.large"), &[holding("p")]),
            OnReady::Ready
        );
        assert_eq!(
            decide("m", Some("c9g.large"), &[holding("p")]),
            OnReady::Refused
        );
    }

    #[test]
    fn a_c9g_large_host_nothing_holds_is_pending_for_s_and_stays_c9g_large() {
        // Row 3 with nothing holding the host, then the run's target: the type the host has (D217 M1).
        assert_eq!(decide("s", Some("c9g.large"), &[]), OnReady::Pending);
        let pending = [waiting("p", "s")];
        assert_eq!(
            resize_target_keyed(&pending, &HostKey::linux_arm64("p")),
            Some("c9g.large")
        );
    }

    #[test]
    fn a_pending_xs_lease_holds_every_new_lease_pending() {
        // Row 1 counts an xs lease a run would place, as any other size.
        let leases = [holding("p"), waiting("p", "xs")];
        assert_eq!(decide("m", Some("m9g.xlarge"), &leases), OnReady::Pending);
    }

    /// Makes the CA in the fixture's throwaway home with the operator's own `ca`, run in process,
    /// as the integration tests do: the context names the throwaway home and a made-up user and
    /// computer, and nothing of the real profile.
    #[cfg(windows)]
    fn make_ca(home: &Path) {
        struct Quiet;
        impl agentspace_operator_api::Say for Quiet {
            fn mode(&self) -> agentspace_operator_api::Mode {
                agentspace_operator_api::Mode::Person
            }
            fn progress(&self, _: &str, _: Option<agentspace_operator_api::CallerLine>) {}
            fn warning(&self, _: &str) {}
            fn detail(&self, _: &str) {}
        }
        let ctx = agentspace_operator_api::Context {
            home: home.to_path_buf(),
            local_app_data: None,
            system_root: PathBuf::from(
                std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string()),
            ),
            nested: false,
        };
        let env = agentspace_ca::CaEnv {
            user_name: Some("someone".to_string()),
            computer_name: Some("EXAMPLEPC".to_string()),
            ..agentspace_ca::CaEnv::default()
        };
        assert!(
            agentspace_ca::ca(&ctx, &env, &Quiet).is_ok(),
            "The throwaway CA could not be made"
        );
    }

    #[cfg(windows)]
    fn fx_ca() -> Fx {
        let f = fx();
        make_ca(&f.ctx.home);
        f
    }

    impl Fx {
        fn leases(&self, records: &[Lease]) {
            let file = agentspace_state::StateFile {
                leases: records.to_vec(),
            };
            let bytes = agentspace_state::serialize(&file).unwrap();
            fs::create_dir_all(&self.ctx.state_dir).unwrap();
            fs::write(self.ctx.state_dir.join("leases.json"), bytes).unwrap();
        }
        fn place_size(&self, project: &str, size: &str) -> Result<Placed, Failure> {
            let mut r = request(project);
            r.size = size;
            place(&self.ctx, &r, &self.detach)
        }
    }

    /// A live lease, by the real clock, for a fixture's lease state file.
    fn live(mut l: Lease) -> Lease {
        l.created_at = ago(600);
        if l.state == "ready" {
            l.expires_at = Some(format_time(now() + 3600));
        }
        l
    }

    const OTHER_READY_XLARGE: &str = r#"{"project":"other","stack":"agentspace-host-other","state":"ready","instance_id":"i-1234567890abcdef0","instance_type":"m9g.xlarge"}"#;

    fn seen_with(f: &Fx, platform: &str, ty: &str) -> Observation {
        let host = f.host_on(platform).unwrap();
        Observation {
            machine: Some(agentspace_driver_api::ObservedMachine {
                region: host.region().to_string(),
                instance_id: host.instance_id.unwrap(),
                holder: Some(ID6.to_owned()),
                previous_type: host.instance_type,
                instance_type: Some(ty.to_owned()),
                state: agentspace_driver_api::MachineState::Running,
                zone: None,
            }),
            ..Observation::default()
        }
    }

    #[test]
    fn a_same_id_resize_cannot_reuse_a_previous_holders_observation() {
        let f = fx();
        let platform = "linux/arm64";
        f.seed_with(OTHER_READY_XLARGE);
        f.leases(&[holder(ID6, "other", platform)]);
        let seen = seen_with(&f, platform, "m9g.xlarge");
        let place = || place_observed(&f.ctx, &request("other"), &f.detach, &seen);
        f.leases(&[holder(ID2, "other", platform)]);
        assert!(place().unwrap().is_none());
        f.leases(&[holder(ID6, "other", platform)]);
        f.seed_with(&OTHER_READY_XLARGE.replace("m9g.xlarge", "c9g.large"));
        assert!(place().unwrap().is_none());
        assert_eq!(
            f.host("other").unwrap().instance_type.as_deref(),
            Some("c9g.large")
        );
    }

    #[test]
    fn a_new_gpu_cannot_use_the_plain_machines_setup() {
        let f = fx();
        let host = ready_m_host(WIN).strip_suffix('}').unwrap().to_string()
            + r#","full_run_at":"2026-12-25T00:00:00Z"}"#;
        f.hosts_with(&[&host]);
        f.leases(&[holder(ID6, "other", WIN)]);
        let seen = seen_with(&f, WIN, "g6.4xlarge");
        let mut req = request("other");
        req.platform = WIN;
        req.profile = the_profile(WIN);
        req.size = "xl";
        req.gpu = Some("l4");
        let got = place_with(&f.ctx, &req, &f.detach, ca_passes, Some(&seen));
        assert!(matches!(got, Ok(Some(Placed::Pending))));
        assert!(f.host_on(WIN).unwrap().full_run_at.is_none());
    }

    #[test]
    fn resize_checks_capacity_without_starting_work_or_issuing_a_credential() {
        let f = fx();
        f.seed_with(OTHER_READY_XLARGE);
        f.list("other");
        let before = f.registry();
        let host = f.host("other").unwrap();
        let mut req = request("other");
        let zone = format!("{}a", host.region());
        let mut seen = Observation {
            machine: Some(agentspace_driver_api::ObservedMachine {
                holder: Some(holding("other").id),
                previous_type: host.instance_type.clone(),
                state: agentspace_driver_api::MachineState::Running,
                zone: Some(zone.clone()),
                instance_id: host.instance_id.clone().unwrap(),
                region: host.region().to_owned(),
                instance_type: host.instance_type.clone(),
            }),
            resize_offer: Some(agentspace_driver_api::ResizeOffer {
                region: host.region().to_owned(),
                instance_type: lease_type_on(req.platform, (&req).into())
                    .unwrap()
                    .to_owned(),
                zones: vec![zone],
            }),
            ..Observation::default()
        };
        let old = live(holding("other"));
        let mut leases = vec![old.clone()];
        for n in 1..64 {
            let mut other = live(waiting("other", "m"));
            other.id.replace_range(..8, &format!("{n:08x}"));
            other.host = Some(format!("worker-{n}"));
            leases.push(other);
        }
        f.leases(&leases);
        let _lock = agentspace_state::lock(&f.ctx.state_dir).unwrap();
        let preflight = |r: &PlaceRequest, id: &str, observation: &Observation| {
            replace_checked(&f.ctx, r, id, observation, ca_passes).unwrap()
        };
        assert!(preflight(&req, &old.id, &Observation::default()).is_none());
        assert!(matches!(
            preflight(&req, &old.id, &seen),
            Some(Placed::Pending)
        ));
        assert!(
            matches!(preflight(&req, req.id, &seen), Some(Placed::Unsatisfiable { reasons }) if reasons[0].code == "no_capacity")
        );
        let mut missing = f.ctx.clone();
        missing.operator_program = None;
        assert!(replace_checked(&missing, &req, &old.id, &seen, ca_passes).is_err());
        req.fast_scratch = true;
        let offer = seen.resize_offer.as_mut().unwrap();
        offer.instance_type = lease_type_on(req.platform, (&req).into())
            .unwrap()
            .to_owned();
        offer.zones = vec![format!("{}b", host.region())];
        assert!(
            matches!(preflight(&req, &old.id, &seen), Some(Placed::Unsatisfiable { reasons }) if reasons[0].code == "no_capacity")
        );
        seen.machine.as_mut().unwrap().zone = None;
        assert!(replace_checked(&f.ctx, &req, &old.id, &seen, ca_passes).is_err());
        req.fast_scratch = false;
        req.size = "xxl";
        assert!(
            matches!(preflight(&req, &old.id, &seen), Some(Placed::Unsatisfiable { reasons }) if reasons[0].code == "unsupported_size")
        );
        assert!(f.registry() == before);
        assert!(f.starts().is_empty());
        f.nothing_issued();
    }

    #[test]
    fn a_held_machine_smaller_than_its_record_refuses_immediate_placement() {
        use agentspace_driver_api::{MachineState, ObservedMachine};
        let f = fx();
        f.seed_with(OTHER_READY_XLARGE);
        f.leases(&[live(holding("other"))]);
        let host = f.host("other").unwrap();
        let id = host.instance_id.clone().unwrap();
        let mut seen = Observation {
            machine: Some(ObservedMachine {
                instance_id: id.clone(),
                holder: Some(holding("other").id),
                previous_type: host.instance_type.clone(),
                region: host.region().to_owned(),
                instance_type: Some("c9g.large".into()),
                state: MachineState::Running,
                zone: None,
            }),
            ..Observation::default()
        };
        let place = |s: &Observation| place_observed(&f.ctx, &request("other"), &f.detach, s);
        let before = f.registry();
        assert!(place(&Observation::default()).unwrap().is_none());
        seen.machine.as_mut().unwrap().instance_id = "another".into();
        assert!(place(&seen).unwrap().is_none());
        seen.machine.as_mut().unwrap().instance_id = id;
        seen.machine.as_mut().unwrap().state = MachineState::Unchecked;
        assert!(place(&seen).unwrap().is_none());
        seen.machine.as_mut().unwrap().state = MachineState::Unreadable;
        assert!(place(&seen).is_err());
        assert!(f.registry() == before);
        seen.machine.as_mut().unwrap().state = MachineState::Running;
        let Ok(Some(Placed::Unsatisfiable { reasons })) = place(&seen) else {
            panic!("A held smaller machine must refuse the lease");
        };
        assert_eq!(reasons[0].code, "no_capacity");
        assert_eq!(
            f.host("other").unwrap().instance_type.as_deref(),
            Some("c9g.large")
        );
        assert!(f.starts().is_empty());
    }

    #[test]
    fn row_5_through_place_answers_d66s_message_and_writes_and_starts_nothing() {
        let f = fx();
        f.seed_with(OTHER_READY_XLARGE);
        f.leases(&[live(holding("other"))]);
        let before = f.registry();
        let Placed::Unsatisfiable { reasons } = f.place_size("other", "l").unwrap() else {
            panic!("Not unsatisfiable");
        };
        assert_eq!(reasons.len(), 1);
        assert_eq!(reasons[0].code, "no_capacity");
        assert_eq!(
            reasons[0].message,
            "No capacity can be found for project 'other' at size 'l': its host is serving other leases at a smaller size. Release them, or ask for a size they fit."
        );
        assert_eq!(f.registry(), before);
        assert!(f.starts().is_empty());
        assert!(!f.ctx.home.join(".agentspace").join("leases").exists());
        assert!(!hosts::host_dir(&f.ctx.home, "other").exists());
    }

    #[cfg(windows)]
    #[test]
    fn a_lease_state_file_that_cannot_be_read_fails_a_ready_hosts_place_and_writes_nothing() {
        let f = fx_ca();
        f.seed_with(OTHER_READY_XLARGE);
        f.write("leases.json", "{");
        let before = f.registry();
        let e = f.place_size("other", "m").unwrap_err();
        assert_eq!(
            e.message,
            "The lease's host could not be looked up: agentspace's lease records could not be read. Nothing was recorded."
        );
        assert_eq!(f.registry(), before);
        assert!(f.starts().is_empty());
        assert!(!f.ctx.home.join(".agentspace").join("leases").exists());
    }

    #[cfg(windows)]
    #[test]
    fn a_creating_host_requires_a_readable_live_lease_count() {
        // D261 G7 applies the live cap even before a host is ready.
        let f = fx_ca();
        f.seed_with(r#"{"project":"other","stack":"agentspace-host-other","state":"creating"}"#);
        f.write("leases.json", "{");
        let before = f.registry();
        let failure = f.place_size("other", "m").unwrap_err();
        assert!(failure.message.contains("lease records could not be read"));
        assert_eq!(f.registry(), before);
        assert!(f.starts().is_empty());
    }

    /// D128: with no registry a listed project's create writes its own record alone, with no
    /// type, and no box record.
    #[cfg(windows)]
    #[test]
    fn a_create_of_a_listed_project_with_no_registry_writes_its_record_alone() {
        let f = fx_ca();
        f.list("other");
        assert_eq!(f.registry(), None);
        assert_eq!(f.place_size("other", "m").unwrap(), Placed::Pending);
        let bytes = String::from_utf8(f.registry().unwrap()).unwrap();
        assert!(!bytes.contains("instance_type"), "{bytes}");
        let all = hosts::read(&f.ctx.home).unwrap();
        assert_eq!(all.hosts.len(), 1);
        assert_eq!(all.hosts[0].project, "other");
        assert_eq!(all.hosts[0].state, HostState::Creating);
        assert_eq!(f.starts().len(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn row_1_through_place_is_pending_starts_a_due_run_and_keeps_ready_and_the_type() {
        let f = fx_ca();
        f.seed_with(OTHER_READY_XLARGE);
        f.leases(&[live(waiting("other", "l"))]);
        assert_eq!(f.place_size("other", "m").unwrap(), Placed::Pending);
        let host = f.host("other").unwrap();
        assert_eq!(host.state, HostState::Ready);
        assert_eq!(host.instance_type.as_deref(), Some("m9g.xlarge"));
        assert_eq!(host.instance_id.as_deref(), Some("i-1234567890abcdef0"));
        assert!(host.last_attempt_at.is_some());
        let starts = f.starts();
        assert_eq!(starts.len(), 1);
        assert_eq!(starts[0].args, ["provision", "-Host", "other"]);
        // Within 5 minutes, no second run and no write.
        let before = f.registry();
        assert_eq!(f.place_size("other", "m").unwrap(), Placed::Pending);
        assert_eq!(f.starts().len(), 1);
        assert_eq!(f.registry(), before);
    }

    #[cfg(windows)]
    #[test]
    fn row_2_through_place_is_pending_even_while_a_lease_holds_the_host() {
        let f = fx_ca();
        f.seed_with(r#"{"project":"other","stack":"agentspace-host-other","state":"ready"}"#);
        f.leases(&[live(holding("other"))]);
        assert_eq!(f.place_size("other", "xl").unwrap(), Placed::Pending);
        assert_eq!(f.starts().len(), 1);
        let host = f.host("other").unwrap();
        assert_eq!(host.state, HostState::Ready);
        assert_eq!(host.instance_type, None);
    }

    #[cfg(windows)]
    #[test]
    fn row_6_through_place_starts_a_resizing_run_only_when_one_is_due() {
        let f = fx_ca();
        f.seed_with(r#"{"project":"other","stack":"agentspace-host-other","state":"ready","instance_type":"m9g.4xlarge"}"#);
        assert_eq!(f.place_size("other", "m").unwrap(), Placed::Pending);
        assert_eq!(f.starts().len(), 1);
        assert_eq!(
            f.host("other").unwrap().instance_type.as_deref(),
            Some("m9g.4xlarge")
        );

        let f = fx_ca();
        f.seed_with(&format!(
            r#"{{"project":"other","stack":"agentspace-host-other","state":"ready","instance_type":"m9g.4xlarge","last_attempt_at":"{}"}}"#,
            ago(10)
        ));
        let before = f.registry();
        assert_eq!(f.place_size("other", "m").unwrap(), Placed::Pending);
        assert!(f.starts().is_empty());
        assert_eq!(f.registry(), before);
    }

    /// D128: once swimcoach's entry is in the project list, its first lease with no registry
    /// makes its ordinary host, `agentspace-host-swimcoach`, as any listed project's does.
    #[cfg(windows)]
    #[test]
    fn a_listed_swimcoach_lease_with_no_registry_makes_its_ordinary_host() {
        let f = fx_ca();
        f.list("swimcoach");
        assert_eq!(f.place_size("swimcoach", "m").unwrap(), Placed::Pending);
        let all = hosts::read(&f.ctx.home).unwrap();
        assert_eq!(all.hosts.len(), 1);
        assert_eq!(all.hosts[0].project, "swimcoach");
        assert_eq!(all.hosts[0].stack, "agentspace-host-swimcoach");
        assert_eq!(all.hosts[0].state, HostState::Creating);
        assert_eq!(f.starts().len(), 1);
        assert_eq!(f.starts()[0].args, ["provision", "-Host", "swimcoach"]);
    }

    /// swimcoach's record alone, `ready`.
    const SWIMCOACH_READY: &str = r#"{"version":0,"hosts":[{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready"}]}"#;

    // ---- v0.12: a host per project and platform (D91, D93, D94, D95) -------------------------

    const AMD: &str = "linux/amd64";
    const WIN: &str = "windows/amd64";
    const ID2: &str = "4f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";

    /// A record of `other`'s host on `platform`, off `linux/arm64`, in `state`, with `extra`
    /// members after its state.
    fn rec(platform: &str, state: &str, extra: &str) -> String {
        format!(
            r#"{{"project":"other","platform":"{platform}","stack":"agentspace-{}-host-other","state":"{state}"{extra}}}"#,
            platform.replace('/', "-")
        )
    }

    const ARM_READY_XLARGE: &str = r#"{"project":"other","stack":"agentspace-host-other","state":"ready","instance_type":"m9g.xlarge"}"#;

    fn the_profile(platform: &str) -> &'static str {
        if platform == WIN {
            "agent-windows"
        } else {
            "agent-linux"
        }
    }

    /// A size every lease of a test MAY ask on `platform` alike: `m`, or `xl` on `windows/amd64`, which
    /// takes no `m` (D249 W1) and gives no GPU a smaller one (D206 G4b).
    fn the_size(platform: &str) -> &'static str {
        if platform == WIN { "xl" } else { "m" }
    }

    /// The type of [`the_size`] on `platform`.
    fn the_type(platform: &str) -> &'static str {
        lease_type_on(platform, Asks::plain(the_size(platform))).unwrap()
    }

    /// A lease of `other` on `platform`, with that platform's profile.
    fn lease_on(platform: &str, l: Lease) -> Lease {
        let mut l = l;
        l.platform = platform.to_string();
        l.profile = the_profile(platform).to_string();
        l
    }

    impl Fx {
        fn place_on(&self, platform: &str, size: &str) -> Result<Placed, Failure> {
            self.place_as(ID2, platform, size)
        }
        fn place_as(&self, id: &str, platform: &str, size: &str) -> Result<Placed, Failure> {
            let mut r = request("other");
            r.id = id;
            r.platform = platform;
            r.profile = the_profile(platform);
            r.size = size;
            place(&self.ctx, &r, &self.detach)
        }
        fn hosts_with(&self, records: &[&str]) {
            let mut all = vec![
                r#"{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready"}"#,
            ];
            all.extend_from_slice(records);
            self.write(
                "hosts.json",
                &format!(r#"{{"version":0,"hosts":[{}]}}"#, all.join(",")),
            );
        }
        // These cases exercise placement on every supported machine (D206).
        fn permit_all_sizes(&self) {
            self.write(
                "projects.json",
                r#"{"version":0,"projects":[{"name":"other","approved":"2026-11-20","largest_size":"4xl","gpus":["l4","l40s"],"platforms":[{"platform":"windows/amd64","approved":"2026-11-26"},{"platform":"linux/amd64","approved":"2026-11-26"}]}]}"#,
            );
        }

        fn list_platforms(&self, platforms: &[&str]) {
            let items: Vec<String> = platforms
                .iter()
                .map(|p| format!(r#"{{"platform":"{p}","approved":"2026-11-26"}}"#))
                .collect();
            self.write(
                "projects.json",
                &format!(
                    r#"{{"version":0,"projects":[{{"name":"other","approved":"2026-11-20","platforms":[{}]}}]}}"#,
                    items.join(",")
                ),
            );
        }
        fn host_on(&self, platform: &str) -> Option<Host> {
            hosts::host_for_keyed(
                &hosts::read(&self.ctx.home).unwrap(),
                &HostKey::new("other", platform),
            )
            .cloned()
        }
        #[cfg(windows)]
        fn alias_text(&self, id: &str) -> String {
            let alias = format!("agentspace-other-{}", &id[..8]);
            fs::read_to_string(self.ctx.ssh_dir.join("agentspace.d").join(alias)).unwrap()
        }
    }

    fn no_capacity_message(placed: Placed) -> String {
        let Placed::Unsatisfiable { reasons } = placed else {
            panic!("Not unsatisfiable");
        };
        assert_eq!(reasons.len(), 1);
        assert_eq!(reasons[0].code, "no_capacity");
        reasons[0].message.clone()
    }

    fn five(platform: &str) -> [String; 5] {
        ["provision", "-Host", "other", "-Platform", platform].map(str::to_string)
    }

    #[cfg(windows)]
    #[test]
    fn m1_a_ready_host_on_each_new_platform_places_with_its_user_and_its_host_key_name() {
        let mut f = fx_ca();
        f.ctx.proxy_override = Some("proxy %h".to_string());
        f.hosts_with(&[
            &rec(AMD, "ready", r#","instance_type":"m8a.xlarge""#),
            &rec(WIN, "ready", r#","instance_type":"m8a.4xlarge""#),
        ]);
        // From v1.05 a lease exactly the size is placed at once only beside another live `ready`
        // lease of the project on its platform (D153 F1), so each host is held by one.
        f.leases(&[holder(ID6, "other", AMD), holder(ID7, "other", WIN)]);
        let before = f.registry();
        for (id, platform, user, name) in [
            (ID2, WIN, "agent", "agentspace-host.other.windows-amd64"),
            (
                "5f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90",
                AMD,
                "ubuntu",
                "agentspace-host.other.linux-amd64",
            ),
        ] {
            let placed = f.place_as(id, platform, the_size(platform)).unwrap();
            let Placed::Ready { user: got, .. } = placed else {
                panic!("Not ready: {platform}");
            };
            assert_eq!(got, user, "{platform}");
            let text = f.alias_text(id);
            assert!(text.contains(&format!("\n  User {user}\n")), "{platform}");
            assert!(
                text.contains(&format!("\n  HostKeyAlias {name}\n  UserKnownHostsFile ")),
                "{platform}"
            );
        }
        assert_eq!(f.registry(), before);
        assert!(f.starts().is_empty());
    }

    #[test]
    fn m4_a_platform_the_entry_does_not_approve_with_a_host_on_another_is_the_v012_message() {
        let f = fx();
        f.seed_with(ARM_READY_XLARGE);
        f.list("other");
        let before = f.registry();
        assert_eq!(
            no_capacity_message(f.place_on(AMD, "m").unwrap()),
            "No capacity can be found for project 'other' on platform 'linux/amd64': it has no host there and is not approved for that platform on agentspace's project list."
        );
        assert_eq!(f.registry(), before);
        assert!(f.starts().is_empty());
        assert!(!f.ctx.home.join(".agentspace").join("leases").exists());
        // With no entry for the project it is unknown there, whatever its other host (D191 U1).
        fs::remove_file(f.ctx.home.join(".agentspace").join("projects.json")).unwrap();
        assert_eq!(f.place_on(AMD, "m").unwrap(), Placed::UnknownProject);
        assert_eq!(f.registry(), before);
    }

    #[test]
    fn m5_an_entry_whose_platforms_omit_linux_arm64_does_not_approve_it() {
        let f = fx();
        f.list_platforms(&[AMD]);
        assert_eq!(
            no_capacity_message(f.place("other").unwrap()),
            "No capacity can be found for project 'other' on platform 'linux/arm64': it has no host there and is not approved for that platform on agentspace's project list."
        );
        assert_eq!(f.registry(), None);
        // No entry: unknown on every platform (D191 U1).
        fs::remove_file(f.ctx.home.join(".agentspace").join("projects.json")).unwrap();
        assert_eq!(f.place("other").unwrap(), Placed::UnknownProject);
        assert_eq!(f.place_on(WIN, "xl").unwrap(), Placed::UnknownProject);
        assert_eq!(f.registry(), None);
        assert!(f.starts().is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn m6_a_platform_the_list_approves_appends_its_record_and_starts_a_run_with_five_arguments() {
        let f = fx_ca();
        f.seed_with(ARM_READY_XLARGE);
        f.list_platforms(&[WIN]);
        let before = hosts::read(&f.ctx.home).unwrap();
        let t0 = now();
        assert_eq!(f.place_on(WIN, "xl").unwrap(), Placed::Pending);
        let t1 = now();
        let after = hosts::read(&f.ctx.home).unwrap();
        assert_eq!(after.hosts.len(), 3);
        assert_eq!(after.hosts[..2], before.hosts[..]);
        let added = &after.hosts[2];
        assert_eq!(added.project, "other");
        assert_eq!(added.platform.as_deref(), Some(WIN));
        assert_eq!(added.stack, "agentspace-windows-amd64-host-other");
        assert_eq!(added.state, HostState::Creating);
        assert_eq!(added.instance_type, None);
        let at = parse_time(added.last_attempt_at.as_deref().unwrap()).unwrap();
        assert!(t0 <= at && at <= t1);
        let bytes = String::from_utf8(f.registry().unwrap()).unwrap();
        assert!(
            bytes.contains(r#""project":"other","stack":"agentspace-host-other""#),
            "The linux/arm64 record keeps no platform: {bytes}"
        );
        let hosts_dir = hosts::hosts_dir(&f.ctx.home);
        assert!(hosts_dir.join("other.windows-amd64").is_dir());
        assert!(!hosts_dir.join("other").exists());
        let starts = f.starts();
        assert_eq!(starts.len(), 1);
        assert_eq!(starts[0].args, five(WIN));
    }

    #[cfg(windows)]
    #[test]
    fn m7_leases_on_another_platform_hold_nothing_and_hold_no_lease_pending() {
        let f = fx_ca();
        f.hosts_with(&[
            ARM_READY_XLARGE,
            &rec(AMD, "ready", r#","instance_type":"m8a.xlarge""#),
        ]);
        f.leases(&[live(holding("other"))]);
        assert_eq!(f.place_on(AMD, "l").unwrap(), Placed::Pending);
        assert_eq!(f.starts().len(), 1);
        assert_eq!(f.starts()[0].args, five(AMD));
        assert_eq!(
            no_capacity_message(f.place_size("other", "l").unwrap()),
            no_capacity_at_size("other", None, "l")
        );
        assert_eq!(f.starts().len(), 1);

        let mut f = fx_ca();
        f.ctx.proxy_override = Some("proxy %h".to_string());
        f.hosts_with(&[
            ARM_READY_XLARGE,
            &rec(AMD, "ready", r#","instance_type":"m8a.xlarge""#),
        ]);
        // From v1.05 the linux/amd64 host is held by a lease of its own, or row 3 would answer
        // `pending` for want of one (D153 F1).
        f.leases(&[live(waiting("other", "l")), holder(ID6, "other", AMD)]);
        assert!(matches!(
            f.place_on(AMD, "m").unwrap(),
            Placed::Ready { .. }
        ));
        assert!(f.starts().is_empty());
        // The linux/arm64 host's own new lease is still held `pending` by it.
        assert_eq!(f.place_size("other", "m").unwrap(), Placed::Pending);
    }

    #[cfg(windows)]
    #[test]
    fn m8_the_m8a_column_decides_a_linux_amd64_host() {
        let mut f = fx_ca();
        f.ctx.proxy_override = Some("proxy %h".to_string());
        f.hosts_with(&[&rec(AMD, "ready", r#","instance_type":"m8a.2xlarge""#)]);
        f.leases(&[live(lease_on(AMD, holding("other")))]);
        assert!(matches!(
            f.place_on(AMD, "m").unwrap(),
            Placed::Ready { .. }
        ));
        assert_eq!(
            no_capacity_message(
                f.place_as("6f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90", AMD, "xl")
                    .unwrap()
            ),
            no_capacity_at_size("other", None, "xl")
        );
        assert!(f.starts().is_empty());

        let f = fx_ca();
        f.hosts_with(&[&rec(AMD, "ready", r#","instance_type":"m8a.4xlarge""#)]);
        assert_eq!(f.place_on(AMD, "m").unwrap(), Placed::Pending);
        assert_eq!(f.starts().len(), 1);
        assert_eq!(f.starts()[0].args, five(AMD));
    }

    #[cfg(windows)]
    #[test]
    fn m9_a_type_of_another_column_meets_no_size() {
        for held in [false, true] {
            let f = fx_ca();
            f.hosts_with(&[&rec(AMD, "ready", r#","instance_type":"m9g.xlarge""#)]);
            if held {
                f.leases(&[live(lease_on(AMD, holding("other")))]);
            }
            assert_eq!(
                f.place_on(AMD, "m").unwrap(),
                Placed::Pending,
                "held {held}"
            );
            assert_eq!(f.starts().len(), 1, "held {held}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn m10_each_host_has_its_own_run_lock() {
        let f = fx_ca();
        f.hosts_with(&[ARM_READY_XLARGE, &rec(AMD, "creating", "")]);
        let arm = hosts::try_run_lock(&f.ctx.home, "other").unwrap().unwrap();
        assert_eq!(f.place_on(AMD, "m").unwrap(), Placed::Pending);
        assert_eq!(f.starts().len(), 1);
        assert_eq!(f.starts()[0].args, five(AMD));
        drop(arm);

        let f = fx_ca();
        f.hosts_with(&[ARM_READY_XLARGE, &rec(AMD, "creating", "")]);
        let amd = hosts::try_run_lock_keyed(&f.ctx.home, &HostKey::new("other", AMD))
            .unwrap()
            .unwrap();
        let before = f.registry();
        assert_eq!(f.place_on(AMD, "m").unwrap(), Placed::Pending);
        assert!(f.starts().is_empty());
        assert_eq!(f.registry(), before);
        drop(amd);
    }

    #[test]
    fn m11_check_pending_starts_the_run_of_the_platform_stored_at_place() {
        let f = fx();
        f.hosts_with(&[
            ARM_READY_XLARGE,
            &rec(WIN, "ready", r#","instance_type":"m8a.4xlarge""#),
        ]);
        let mut stored = lease_on(WIN, waiting("other", "xl"));
        stored.id = "3f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90".to_string();
        f.leases(&[live(stored)]);
        let leases_before = fs::read(f.ctx.state_dir.join("leases.json")).unwrap();
        assert_eq!(f.check_on("other", WIN), PendingCheck::Started);
        let starts = f.starts();
        assert_eq!(starts.len(), 1);
        assert_eq!(starts[0].args, five(WIN));
        assert!(f.host_on(WIN).unwrap().last_attempt_at.is_some());
        assert_eq!(f.host_on("linux/arm64").unwrap().last_attempt_at, None);
        assert_eq!(
            fs::read(f.ctx.state_dir.join("leases.json")).unwrap(),
            leases_before
        );
        assert!(
            hosts::hosts_dir(&f.ctx.home)
                .join("other.windows-amd64")
                .is_dir()
        );
    }

    #[test]
    fn check_pending_on_an_unsupported_platform_starts_nothing_even_when_the_list_approves_it() {
        // Pin P11 (architect, 2026-11-26, for v0.12-T03): a `pending` record of a platform the
        // driver does not support starts nothing. The project list MAY approve such a platform, and
        // approving it has no effect (state.md, The project list), so the list here approves it.
        for platform in ["windows/arm64", "linux/amd64/v3"] {
            let f = fx();
            f.list_platforms(&[platform]);
            assert_eq!(f.check_on("other", platform), PendingCheck::Nothing);
            assert!(f.starts().is_empty(), "{platform}");
            assert_eq!(f.registry(), None, "{platform}");
            assert!(!hosts::hosts_dir(&f.ctx.home).exists(), "{platform}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn m13_a_list_that_cannot_be_read_blocks_held_and_new_hosts() {
        let mut f = fx_ca();
        f.ctx.proxy_override = Some("proxy %h".to_string());
        f.seed_with(ARM_READY_XLARGE);
        f.write("projects.json", "{}");
        // The Linux host is held but the driver cannot check its limits.
        f.leases(&[holder(ID6, "other", "linux/arm64")]);
        let before = f.registry();
        let existing = f.place_size("other", "m").unwrap_err();
        let e = f.place_on(AMD, "m").unwrap_err();
        assert_eq!(existing.message, e.message);
        assert!(f.starts().is_empty());
        assert_eq!(
            e.message,
            "The lease's host could not be looked up: agentspace's project list is not valid. Nothing was recorded."
        );
        assert_eq!(f.registry(), before);
    }

    #[test]
    fn m14_swimcoach_off_linux_arm64_with_no_files_is_unknown() {
        let f = fx();
        let mut r = request("swimcoach");
        r.platform = AMD;
        let placed = place(&f.ctx, &r, &f.detach).unwrap();
        assert_eq!(placed, Placed::UnknownProject);
        assert_eq!(f.registry(), None);
        assert!(f.starts().is_empty());
    }

    #[test]
    fn a_cmd_program_off_linux_arm64_gets_the_platform_after_the_three() {
        let mut f = fx();
        let cmd = f.ctx.home.join("stand-in.cmd");
        fs::write(&cmd, b"").unwrap();
        f.ctx.operator_program = Some(cmd.clone());
        let run = operator_run(&f.ctx, &HostKey::new("other", WIN)).unwrap();
        assert_eq!(
            run.args,
            [
                "/d",
                "/c",
                cmd.to_str().unwrap(),
                "provision",
                "-Host",
                "other",
                "-Platform",
                WIN
            ]
        );
        let run = operator_run(&f.ctx, &HostKey::linux_arm64("other")).unwrap();
        assert_eq!(run.args.len(), 6);
    }

    #[test]
    fn a_resize_counts_the_projects_leases_on_its_platform_alone() {
        // Row 1 for linux/amd64 sees only linux/amd64's pending leases, and rows 3 to 6 only its
        // `ready` ones. From v1.05 row 3 needs a live `ready` lease of the platform's own to answer
        // `ready` (D153 F1), so the linux/amd64 lease that holds the host stands beside the
        // linux/arm64 pending one.
        let key = HostKey::new("p", AMD);
        let arm_pending = waiting("p", "l");
        let amd_holding = lease_on(AMD, holding("p"));
        assert_eq!(
            on_ready(
                "m",
                Some("m8a.xlarge"),
                &[arm_pending.clone(), amd_holding.clone()],
                &key,
                NOW
            ),
            OnReady::Ready
        );
        assert_eq!(
            on_ready(
                "m",
                Some("m8a.xlarge"),
                &[lease_on(AMD, arm_pending)],
                &key,
                NOW
            ),
            OnReady::Pending
        );
        assert_eq!(
            on_ready("l", Some("m8a.xlarge"), &[holding("p")], &key, NOW),
            OnReady::Pending
        );
        assert_eq!(
            on_ready("l", Some("m8a.xlarge"), &[amd_holding], &key, NOW),
            OnReady::Refused
        );
    }

    // ---- v1.05: a lease is `ready` only when its host takes SSH (D153 F1, D156 T4) -----------
    //
    // These place through `place_checked` with a CA check that passes, since the CA's access
    // rules can be checked only on Windows: what place does after the check is then shown on every
    // platform. A `ready` answer goes on to issue, which fails for want of a CA in the fixture's
    // home, on Windows and elsewhere alike; that failure is how these tests see the `ready` path
    // was taken, and nothing of it is started or written to the registry.

    const ID6: &str = "6f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";
    /// Used by m1 alone, a test that runs only on Windows.
    #[cfg(windows)]
    const ID7: &str = "7f2a9c1e-5b7d-4a60-8c11-0d2e4f6a8b90";

    /// A live `ready` lease `id` of `project` on `platform`, by the real clock, which holds that
    /// host.
    fn holder(id: &str, project: &str, platform: &str) -> Lease {
        let mut l = lease_on(platform, live(holding(project)));
        l.size = the_size(platform).to_string();
        l.id = id.to_string();
        l.ssh = Some(agentspace_state::Ssh {
            host_alias: format!("agentspace-{project}-{}", &id[..8]),
            user: "ubuntu".to_string(),
        });
        l
    }

    /// The CA check, passing.
    fn ca_passes(_: &Path) -> Result<(), agentspace_credential::CaFailure> {
        Ok(())
    }

    impl Fx {
        /// Place lease `id` of `other` on `platform` at `size`, its CA check passing.
        fn place_past_ca(&self, id: &str, platform: &str, size: &str) -> Result<Placed, Failure> {
            let mut r = request("other");
            r.id = id;
            r.platform = platform;
            r.profile = the_profile(platform);
            r.size = size;
            place_checked(&self.ctx, &r, &self.detach, ca_passes)
        }
        fn nothing_issued(&self) {
            assert!(!self.ctx.home.join(".agentspace").join("leases").exists());
            assert!(!self.ctx.ssh_dir.join("agentspace.d").exists());
            assert!(!self.ctx.ssh_dir.join("config").exists());
        }
    }

    /// `other`'s `ready` host on `platform` at [`the_type`], `m`'s on Linux and `xl`'s on
    /// `windows/amd64`, its last run having succeeded, with an instance ID: a host that may be stopped.
    fn ready_m_host(platform: &str) -> String {
        let ty = the_type(platform);
        let extra = if platform == "linux/arm64" {
            String::new()
        } else {
            format!(r#","platform":"{platform}""#)
        };
        let stack = if platform == "linux/arm64" {
            "agentspace-host-other".to_string()
        } else {
            format!("agentspace-{}-host-other", platform.replace('/', "-"))
        };
        format!(
            r#"{{"project":"other"{extra},"stack":"{stack}","state":"ready","instance_id":"i-1234567890abcdef0","instance_type":"{ty}","last_attempt_at":"{}","last_success_at":"{}"}}"#,
            ago(3600),
            ago(3500)
        )
    }

    fn args_for(platform: &str) -> Vec<String> {
        if platform == "linux/arm64" {
            ["provision", "-Host", "other"].map(str::to_string).to_vec()
        } else {
            five(platform).to_vec()
        }
    }

    /// (i) A project's first lease, exactly its `ready` host's size, with no other lease at all:
    /// `pending`, one start of today's provisioning run, `provision -Host other` with
    /// `-Platform` only off `linux/arm64`; `last_attempt_at` written and `last_success_at` removed
    /// in the same write; the record still `ready` with its type and instance ID; no credential,
    /// alias or lease record made. (plant P-a)
    #[test]
    fn f1_a_first_lease_exactly_the_size_on_a_ready_host_is_pending_and_starts_one_run() {
        for platform in ["linux/arm64", AMD, WIN] {
            let f = fx();
            f.hosts_with(&[&ready_m_host(platform)]);
            let t0 = now();
            assert_eq!(
                f.place_past_ca(ID2, platform, the_size(platform)).unwrap(),
                Placed::Pending,
                "{platform}"
            );
            let t1 = now();
            let starts = f.starts();
            assert_eq!(starts.len(), 1, "{platform}");
            assert_eq!(starts[0].args, args_for(platform), "{platform}");
            assert_eq!(
                starts[0].program,
                f.ctx.operator_program.clone().unwrap(),
                "{platform}"
            );
            let host = f.host_on(platform).unwrap();
            assert_eq!(host.state, HostState::Ready, "{platform}");
            let want_type = match platform {
                "linux/arm64" => "c9g.xlarge",
                AMD => "c8a.xlarge",
                _ => "m8a.4xlarge",
            };
            assert_eq!(host.instance_type.as_deref(), Some(want_type), "{platform}");
            assert_eq!(
                host.instance_id.as_deref(),
                Some("i-1234567890abcdef0"),
                "{platform}"
            );
            let at = parse_time(host.last_attempt_at.as_deref().unwrap()).unwrap();
            assert!(t0 <= at && at <= t1, "{platform}");
            assert_eq!(host.last_success_at, None, "{platform}");
            f.nothing_issued();
            assert!(!f.ctx.state_dir.join("leases.json").exists(), "{platform}");
        }
    }

    /// A GPU lease this driver can meet, each model on `windows/amd64` at each size a GPU lease takes, is
    /// `pending` and starts one provisioning run, as a plain lease of that size is (D206 G3), for a
    /// listed project with no host and for one whose host is `ready` and held by no lease, a plain one
    /// or one already of the lease's own GPU type (D206 G5). No credential, alias or lease record is made.
    ///
    /// It does not show that the run would make a host with a GPU: the request's model reaches no part of
    /// the registry or the run's command line, and the run reads it from the lease's record.
    #[test]
    fn a_gpu_lease_on_windows_at_a_gpu_size_is_pending_and_starts_one_run() {
        for gpu in ["l4", "l40s"] {
            for size in ["xl", "2xl"] {
                let own = lease_type_on(WIN, wants(size, Some(gpu), None)).unwrap();
                for host_type in [None, Some("m8a.4xlarge"), Some(own)] {
                    let what = format!("{gpu} at {size}, a ready host: {host_type:?}");
                    let f = fx();
                    f.permit_all_sizes();
                    if let Some(have) = host_type {
                        f.hosts_with(&[&ready_m_host(WIN).replace("m8a.4xlarge", have)]);
                    }
                    let mut r = request("other");
                    r.id = ID2;
                    r.platform = WIN;
                    r.profile = the_profile(WIN);
                    r.size = size;
                    r.gpu = Some(gpu);
                    assert_eq!(
                        place_checked(&f.ctx, &r, &f.detach, ca_passes).unwrap(),
                        Placed::Pending,
                        "{what}"
                    );
                    let starts = f.starts();
                    assert_eq!(starts.len(), 1, "{what}");
                    assert_eq!(starts[0].args, five(WIN).to_vec(), "{what}");
                    let host = f.host_on(WIN).unwrap();
                    let state = if host_type.is_some() {
                        HostState::Ready
                    } else {
                        HostState::Creating
                    };
                    assert_eq!(host.state, state, "{what}");
                    f.nothing_issued();
                    assert!(!f.ctx.state_dir.join("leases.json").exists(), "{what}");
                }
            }
        }
    }

    /// (ii) With another live `ready` lease of the project on the platform, the same lease is
    /// placed at once, as before v1.05: it goes on to issue (which fails here for want of a CA),
    /// and starts nothing and writes nothing to the registry. No plant is named for it: P-b and P-c
    /// count more leases as holding the host, and this case already has one that does.
    #[test]
    fn f1_beside_another_live_ready_lease_of_the_project_on_the_platform_it_is_ready_at_once() {
        for platform in ["linux/arm64", AMD, WIN] {
            let f = fx();
            f.hosts_with(&[&ready_m_host(platform)]);
            f.leases(&[holder(ID6, "other", platform)]);
            let before = f.registry();
            let leases_before = fs::read(f.ctx.state_dir.join("leases.json")).unwrap();
            let e = f
                .place_past_ca(ID2, platform, the_size(platform))
                .unwrap_err();
            assert!(
                e.message.starts_with("agentspace's certificate authority"),
                "{platform}: the ready path issues"
            );
            assert!(f.starts().is_empty(), "{platform}");
            assert_eq!(f.registry(), before, "{platform}");
            assert_eq!(
                fs::read(f.ctx.state_dir.join("leases.json")).unwrap(),
                leases_before,
                "{platform}"
            );
            // And the table's own answer.
            let key = HostKey::new("other", platform);
            let leases = [holder(ID6, "other", platform)];
            let (size, ty) = (the_size(platform), the_type(platform));
            assert_eq!(
                on_ready(size, Some(ty), &leases, &key, now()),
                OnReady::Ready,
                "{platform}"
            );
        }
    }

    /// D158 U5 (b): a lease made after `down -Unleased` read the lease state file, while it holds
    /// the host's `provision.lock`, MUST NOT be answered `ready` on the host being stopped: with the
    /// project's last lease released it is `pending`, starts no run while the lock is held and
    /// writes nothing to the registry, and a later `check_pending` (a `get`) that finds the lock
    /// free starts the run that starts the host (D156 T4). (plants st11, st12)
    #[test]
    fn u5b_a_lease_made_while_the_stop_holds_the_run_lock_stays_pending_until_the_lock_is_free() {
        for platform in ["linux/arm64", AMD, WIN] {
            let f = fx();
            f.hosts_with(&[&ready_m_host(platform)]);
            // The project's last lease was just released: the file holds it `released` and nothing
            // live.
            let mut gone = lease_on(platform, live(holding("other")));
            gone.id = ID6.to_string();
            gone.state = "released".to_string();
            gone.released_at = Some(ago(5));
            gone.expires_at = None;
            gone.ssh = None;
            f.leases(&[gone]);
            let held = hosts::try_run_lock_keyed(&f.ctx.home, &HostKey::new("other", platform))
                .unwrap()
                .unwrap();
            let before = f.registry();
            assert_eq!(
                f.place_past_ca(ID2, platform, the_size(platform)).unwrap(),
                Placed::Pending,
                "{platform}: never ready on the host being stopped"
            );
            assert!(
                f.starts().is_empty(),
                "{platform}: no run while the lock is held"
            );
            assert_eq!(f.registry(), before, "{platform}: nothing written");
            f.nothing_issued();
            // The lease is recorded `pending` by the CLI; a later `get` finds the lock free.
            drop(held);
            let lease = LeaseRef {
                id: ID2,
                project: "other",
                platform,
                host: None,
            };
            assert_eq!(
                check_pending(&f.ctx, &lease, &f.detach),
                PendingCheck::Started
            );
            let starts = f.starts();
            assert_eq!(
                starts.len(),
                1,
                "{platform}: the run starts once the lock is free"
            );
            assert_eq!(starts[0].args, args_for(platform), "{platform}");
        }
    }

    /// (iii) Only a live `ready` lease of the project on the platform holds the host: an expired,
    /// `released`, `pending` or `unsatisfiable` lease of it, a live `ready` lease of it on another
    /// platform, and one of another project each leave the first lease `pending`, with one run
    /// started. (plants P-b for another platform, P-c for an expired lease)
    #[test]
    fn f1_only_a_live_ready_lease_of_the_project_on_the_platform_holds_the_host() {
        let mut expired = holder(ID6, "other", "linux/arm64");
        expired.expires_at = Some(ago(1));
        let mut released = holder(ID6, "other", "linux/arm64");
        released.state = "released".to_string();
        released.released_at = Some(ago(60));
        released.ssh = None;
        let mut pending = live(lease("pending", "other", None, "m"));
        pending.id = ID6.to_string();
        let mut unsatisfiable = live(lease("unsatisfiable", "other", Some("ec2"), "m"));
        unsatisfiable.id = ID6.to_string();
        unsatisfiable.reasons = Some(vec![agentspace_state::Reason {
            code: "no_capacity".to_string(),
            message: no_capacity_at_size("other", None, "m"),
        }]);
        let on_amd = holder(ID6, "other", AMD);
        let another_project = holder(ID6, "q", "linux/arm64");
        for (what, other) in [
            ("expired", expired),
            ("released", released),
            ("pending", pending),
            ("unsatisfiable", unsatisfiable),
            ("another platform", on_amd),
            ("another project", another_project),
        ] {
            let f = fx();
            f.hosts_with(&[&ready_m_host("linux/arm64")]);
            f.leases(std::slice::from_ref(&other));
            assert_eq!(
                f.place_past_ca(ID2, "linux/arm64", "m").unwrap(),
                Placed::Pending,
                "{what}"
            );
            assert_eq!(f.starts().len(), 1, "{what}");
            assert_eq!(f.starts()[0].args, args_for("linux/arm64"), "{what}");
            f.nothing_issued();
            assert_eq!(
                on_ready(
                    "m",
                    Some("m9g.xlarge"),
                    &[other],
                    &HostKey::linux_arm64("other"),
                    now()
                ),
                OnReady::Pending,
                "{what}"
            );
        }
    }

    /// (iv) A start that fails leaves the lease `pending` and the record as step 4 wrote it, and a
    /// second create within 5 minutes starts nothing and writes nothing: the failure is retried as
    /// a provisioning run's is (D77). (plant P-a)
    #[test]
    fn f1_a_start_that_fails_leaves_the_lease_pending_and_is_retried_as_a_runs_failure() {
        let f = fx_with(Fake {
            refuse: true,
            ..Fake::default()
        });
        f.hosts_with(&[&ready_m_host("linux/arm64")]);
        assert_eq!(
            f.place_past_ca(ID2, "linux/arm64", "m").unwrap(),
            Placed::Pending
        );
        assert_eq!(f.starts().len(), 1, "The start was begun, and refused");
        let host = f.host_on("linux/arm64").unwrap();
        assert_eq!(host.state, HostState::Ready);
        assert!(host.last_attempt_at.is_some());
        assert_eq!(host.last_success_at, None);
        let before = f.registry();
        assert_eq!(
            f.place_past_ca(ID6, "linux/arm64", "m").unwrap(),
            Placed::Pending
        );
        assert_eq!(f.starts().len(), 1);
        assert_eq!(f.registry(), before);
        f.nothing_issued();
    }

    /// (v) A run that is not due starts nothing: the host's run lock held, or a failed attempt
    /// under 5 minutes old. The first lease is still `pending`, and the registry is unchanged.
    /// (plant P-a)
    #[test]
    fn f1_a_run_that_is_not_due_leaves_the_first_lease_pending_and_starts_nothing() {
        let f = fx();
        f.hosts_with(&[&ready_m_host("linux/arm64")]);
        let held = hosts::try_run_lock(&f.ctx.home, "other").unwrap().unwrap();
        let before = f.registry();
        assert_eq!(
            f.place_past_ca(ID2, "linux/arm64", "m").unwrap(),
            Placed::Pending
        );
        assert!(f.starts().is_empty());
        assert_eq!(f.registry(), before);
        drop(held);

        let f = fx();
        f.hosts_with(&[&format!(
            r#"{{"project":"other","stack":"agentspace-host-other","state":"ready","instance_type":"m9g.xlarge","last_attempt_at":"{}"}}"#,
            ago(60)
        )]);
        let before = f.registry();
        assert_eq!(
            f.place_past_ca(ID2, "linux/arm64", "m").unwrap(),
            Placed::Pending
        );
        assert!(f.starts().is_empty());
        assert_eq!(f.registry(), before);
        f.nothing_issued();
    }

    /// The other rows are unchanged by F1 (D156 T4): through place, row 4 still places a smaller
    /// lease at once beside a holder, and row 5 still refuses a larger one. No plant is named.
    #[test]
    fn f1_changes_no_answer_but_row_3s() {
        let f = fx();
        f.hosts_with(&[ARM_READY_XLARGE]);
        f.leases(&[holder(ID6, "other", "linux/arm64")]);
        let e = f.place_past_ca(ID2, "linux/arm64", "s").unwrap_err();
        assert!(e.message.starts_with("agentspace's certificate authority"));
        assert_eq!(
            no_capacity_message(f.place_past_ca(ID2, "linux/arm64", "l").unwrap()),
            no_capacity_at_size("other", None, "l")
        );
        assert!(f.starts().is_empty());
    }

    // ---- v1.15: a lease that asks for a GPU (D206 G5; #0545) ----------------------------------

    /// What place decides on `p`'s `windows/amd64` host of `have`, whose record holds a `full_run_at`
    /// as `full_run` says, for a lease of `size` asking `gpu`.
    fn on_windows_after(
        size: &str,
        gpu: Option<&str>,
        have: &str,
        full_run: bool,
        leases: &[Lease],
    ) -> OnReady {
        let key = HostKey::new("p", WIN);
        let asks = wants(size, gpu, None);
        super::on_ready(asks, Some(have), full_run, leases, &key, NOW)
    }

    /// The same on a host whose last full run succeeded.
    fn on_windows(size: &str, gpu: Option<&str>, have: &str, leases: &[Lease]) -> OnReady {
        on_windows_after(size, gpu, have, true, leases)
    }

    fn with_gpu(mut l: Lease, gpu: &str) -> Lease {
        l.gpu = Some(gpu.to_string());
        l
    }

    #[test]
    fn a_held_gpu_host_takes_a_plain_lease_up_to_its_size_and_a_gpu_lease_of_its_own_model() {
        use OnReady::{Ready, Refused};
        let held = [lease_on(WIN, holding("p"))];
        for (have, size, gpu, want) in [
            // A plain lease, by its size alone, on either model.
            ("g6.4xlarge", "xl", None, Ready),
            ("g6.8xlarge", "xl", None, Ready),
            ("g6.4xlarge", "2xl", None, Refused),
            ("g6e.4xlarge", "xl", None, Ready),
            ("g6e.4xlarge", "2xl", None, Refused),
            // A GPU lease on its own model: exactly, larger, smaller.
            ("g6.8xlarge", "2xl", Some("l4"), Ready),
            ("g6.8xlarge", "xl", Some("l4"), Ready),
            ("g6.4xlarge", "2xl", Some("l4"), Refused),
            ("g6e.4xlarge", "xl", Some("l40s"), Ready),
            // At `4xl`, with a GPU and without (D206 G4d).
            ("g6.16xlarge", "4xl", Some("l4"), Ready),
            ("g6.16xlarge", "xl", Some("l4"), Ready),
            ("g6.16xlarge", "4xl", None, Ready),
            ("g6.8xlarge", "4xl", Some("l4"), Refused),
            ("g6.8xlarge", "4xl", None, Refused),
            ("g6e.16xlarge", "4xl", Some("l40s"), Ready),
            ("g6e.16xlarge", "4xl", Some("l4"), Refused),
            ("m8a.16xlarge", "4xl", None, Ready),
            ("m8a.16xlarge", "xl", Some("l4"), Refused),
            // The other model never meets it, however large, nor does a plain host.
            ("g6.8xlarge", "xl", Some("l40s"), Refused),
            ("g6e.8xlarge", "xl", Some("l4"), Refused),
            ("m8a.8xlarge", "xl", Some("l4"), Refused),
        ] {
            assert_eq!(
                on_windows(size, gpu, have, &held),
                want,
                "{size} {gpu:?} on {have}"
            );
            // With nothing holding the host, each is `pending`, with a run when one is due.
            assert_eq!(
                on_windows(size, gpu, have, &[]),
                OnReady::Pending,
                "{size} {gpu:?} on {have}, not held"
            );
        }
    }

    #[test]
    fn rows_1_and_2_hold_for_a_gpu_lease_and_a_gpu_type() {
        let held = lease_on(WIN, holding("p"));
        // Row 1: a pending GPU lease a run would place holds a plain one it would meet, and the other
        // way round.
        let gpu_waits = with_gpu(lease_on(WIN, waiting("p", "xl")), "l4");
        let plain_waits = lease_on(WIN, waiting("p", "xl"));
        for waits in [gpu_waits, plain_waits] {
            for gpu in [None, Some("l4")] {
                assert_eq!(
                    on_windows("xl", gpu, "g6.4xlarge", &[held.clone(), waits.clone()]),
                    OnReady::Pending
                );
            }
        }
        // One that no run could place, by a hand edit or of a size no longer taken, holds nothing.
        for (size, gpu) in [
            ("xs", "l4"),
            ("s", "l4"),
            ("m", "l4"),
            ("l", "l4"),
            ("xl", "a10g"),
        ] {
            let odd = with_gpu(lease_on(WIN, waiting("p", size)), gpu);
            assert_eq!(
                on_windows("xl", None, "g6.4xlarge", &[held.clone(), odd]),
                OnReady::Ready,
                "{size} {gpu}"
            );
        }
        let on_linux = with_gpu(waiting("p", "m"), "l4");
        assert_eq!(
            decide("m", Some("m9g.xlarge"), &[holding("p"), on_linux]),
            OnReady::Ready
        );
        // Row 2: a GPU type is one the map holds on windows/amd64, and on no Linux platform.
        assert_eq!(
            on_windows("xl", Some("l4"), "g6.12xlarge", std::slice::from_ref(&held)),
            OnReady::Pending
        );
        assert_eq!(
            super::on_ready(
                Asks::plain("m"),
                Some("g6.4xlarge"),
                true,
                &[lease_on(AMD, holding("p"))],
                &HostKey::new("p", AMD),
                NOW
            ),
            OnReady::Pending
        );
    }

    /// Row 5 through place, byte for byte, which writes and starts nothing: a host with no GPU and one
    /// with the other model say so, and every other refusal is D66's text.
    #[test]
    fn a_refused_gpu_lease_says_whether_the_gpu_or_the_size_is_why() {
        let without = |size: &str, gpu: &str| {
            format!(
                "No capacity can be found for project 'other' at size '{size}' with GPU '{gpu}': its host is serving other leases without that GPU. Release them first."
            )
        };
        let smaller = |size: &str| {
            format!(
                "No capacity can be found for project 'other' at size '{size}': its host is serving other leases at a smaller size. Release them, or ask for a size they fit."
            )
        };
        for (have, size, gpu, want) in [
            ("m8a.8xlarge", "xl", Some("l4"), without("xl", "l4")),
            ("m8a.4xlarge", "2xl", Some("l40s"), without("2xl", "l40s")),
            ("g6.8xlarge", "xl", Some("l40s"), without("xl", "l40s")),
            ("g6e.4xlarge", "2xl", Some("l4"), without("2xl", "l4")),
            ("g6.4xlarge", "2xl", Some("l4"), smaller("2xl")),
            ("g6.8xlarge", "4xl", Some("l4"), smaller("4xl")),
            ("m8a.16xlarge", "4xl", Some("l40s"), without("4xl", "l40s")),
            ("g6.4xlarge", "2xl", None, smaller("2xl")),
            ("m8a.4xlarge", "2xl", None, smaller("2xl")),
        ] {
            let f = fx();
            f.permit_all_sizes();
            f.hosts_with(&[&ready_m_host(WIN).replace("m8a.4xlarge", have)]);
            f.leases(&[holder(ID6, "other", WIN)]);
            let leases = f.ctx.state_dir.join("leases.json");
            let before = (f.registry(), fs::read(&leases).unwrap());
            let mut r = request("other");
            r.id = ID2;
            r.platform = WIN;
            r.profile = the_profile(WIN);
            r.size = size;
            r.gpu = gpu;
            let placed = place_checked(&f.ctx, &r, &f.detach, ca_passes).unwrap();
            assert_eq!(no_capacity_message(placed), want, "{have} {size} {gpu:?}");
            assert!(f.starts().is_empty());
            f.nothing_issued();
            assert_eq!((f.registry(), fs::read(&leases).unwrap()), before);
        }
    }

    /// D206 G4c on place's table: what a held `windows/amd64` host answers each lease with no GPU, by its
    /// vCPUs and its memory, on a type of each kind. With nothing holding the host each is `pending`, and
    /// the run gives the host what the lease asks. No GPU is asked, so `full_run_at` changes no answer.
    #[test]
    fn a_held_host_takes_a_lease_with_no_gpu_by_its_vcpus_and_its_memory() {
        use OnReady::{Pending, Ready, Refused};
        let key = HostKey::new("p", WIN);
        let held = [lease_on(WIN, holding("p"))];
        for (have, size, class, want) in [
            ("c8a.8xlarge", "2xl", Some("c"), Ready),
            ("c8a.8xlarge", "xl", None, Ready),
            ("c8a.8xlarge", "xl", Some("m"), Ready),
            ("c8a.8xlarge", "2xl", None, Ready),
            ("c8a.8xlarge", "2xl", Some("m"), Refused),
            ("c8a.8xlarge", "xl", Some("r"), Refused),
            ("m8a.4xlarge", "2xl", Some("c"), Refused),
            ("m8a.8xlarge", "2xl", Some("c"), Ready),
            ("m8a.8xlarge", "2xl", Some("m"), Ready),
            ("g6.4xlarge", "2xl", Some("c"), Refused),
            ("g6e.4xlarge", "2xl", Some("c"), Refused),
            ("g6.8xlarge", "2xl", Some("c"), Ready),
            ("g6e.8xlarge", "2xl", Some("c"), Ready),
            // Class r asks for 128 GiB at xl and 256 at 2xl (D206 G4f): an M host has that of the size
            // below, never of its own.
            ("m8a.4xlarge", "xl", Some("r"), Refused),
            ("m8a.8xlarge", "xl", Some("r"), Ready),
            ("m8a.8xlarge", "2xl", Some("r"), Refused),
            ("m8a.16xlarge", "2xl", Some("r"), Ready),
            ("m8a.16xlarge", "4xl", Some("r"), Refused),
            ("r8a.4xlarge", "xl", None, Ready),
            ("r8a.4xlarge", "xl", Some("m"), Ready),
            ("r8a.4xlarge", "xl", Some("r"), Ready),
            ("r8a.4xlarge", "2xl", None, Refused),
            ("r8a.4xlarge", "2xl", Some("c"), Refused),
            ("r8a.16xlarge", "4xl", Some("r"), Ready),
            ("g6.4xlarge", "xl", Some("r"), Refused),
            ("g6.8xlarge", "2xl", Some("m"), Ready),
            ("g6e.4xlarge", "xl", Some("r"), Ready),
            ("g6e.8xlarge", "2xl", Some("r"), Ready),
            // At `4xl` (D206 G4d, G4f): 64 vCPUs, and 128 GiB for class c against 256 for m.
            ("c8a.16xlarge", "4xl", Some("c"), Ready),
            ("c8a.16xlarge", "2xl", Some("c"), Ready),
            ("c8a.16xlarge", "2xl", None, Ready),
            ("c8a.16xlarge", "2xl", Some("m"), Ready),
            ("c8a.16xlarge", "xl", None, Ready),
            ("c8a.16xlarge", "4xl", None, Ready),
            ("c8a.16xlarge", "4xl", Some("m"), Refused),
            ("c8a.8xlarge", "4xl", Some("c"), Refused),
            ("m8a.8xlarge", "4xl", Some("c"), Refused),
            ("m8a.16xlarge", "4xl", Some("c"), Ready),
            ("g6.16xlarge", "4xl", Some("c"), Ready),
            ("g6e.8xlarge", "4xl", Some("c"), Refused),
        ] {
            for full_run in [true, false] {
                let decide = |leases: &[Lease]| {
                    let asks = wants(size, None, class);
                    super::on_ready(asks, Some(have), full_run, leases, &key, NOW)
                };
                let what = format!("{size} {class:?} on {have}, full run {full_run}");
                assert_eq!(decide(&held), want, "{what}");
                assert_eq!(decide(&[]), Pending, "{what}, not held");
            }
        }
        // A GPU lease is never met by a host of class c or r.
        for have in ["c8a.8xlarge", "c8a.16xlarge", "r8a.16xlarge"] {
            assert_eq!(on_windows("xl", Some("l4"), have, &held), Refused);
        }
        // Row 1: a class lease that waits holds back the next lease, a plain one it leaves room for too.
        let mut waits = lease_on(WIN, waiting("p", "2xl"));
        waits.class = Some("c".to_string());
        assert_eq!(
            on_windows("xl", None, "c8a.8xlarge", &[held[0].clone(), waits.clone()]),
            Pending
        );
        // One at a size its class has no type for, which no run could place, holds nothing back.
        waits.size = "xl".to_string();
        assert_eq!(
            on_windows("xl", None, "c8a.8xlarge", &[held[0].clone(), waits]),
            Ready
        );
    }

    /// Row 5's message for a lease with no GPU, through place, byte for byte, which writes and starts
    /// nothing: less memory than the class asks, and a smaller size (D206 G4f, D66).
    #[test]
    fn a_refused_lease_with_no_gpu_says_whether_the_memory_or_the_size_is_why() {
        let memory = |size: &str, class: &str| {
            format!(
                "No capacity can be found for project 'other' at size '{size}' with class '{class}': its host is serving other leases with less memory. Release them, or ask for less memory: a smaller size, another class, or no class."
            )
        };
        let smaller = |size: &str| {
            format!(
                "No capacity can be found for project 'other' at size '{size}': its host is serving other leases at a smaller size. Release them, or ask for a size they fit."
            )
        };
        for (platform, have, size, class, want) in [
            (WIN, "c8a.8xlarge", "2xl", Some("m"), memory("2xl", "m")),
            (WIN, "c8a.8xlarge", "2xl", Some("r"), memory("2xl", "r")),
            (WIN, "c8a.8xlarge", "xl", Some("r"), memory("xl", "r")),
            (WIN, "c8a.16xlarge", "4xl", Some("m"), memory("4xl", "m")),
            (WIN, "m8a.4xlarge", "xl", Some("r"), memory("xl", "r")),
            (WIN, "m8a.8xlarge", "2xl", Some("r"), memory("2xl", "r")),
            (WIN, "g6.16xlarge", "4xl", Some("r"), memory("4xl", "r")),
            // Fewer vCPUs than the size asks comes first, whatever the class.
            (WIN, "r8a.4xlarge", "2xl", None, smaller("2xl")),
            (WIN, "m8a.4xlarge", "2xl", Some("r"), smaller("2xl")),
            (WIN, "r8a.4xlarge", "2xl", Some("m"), smaller("2xl")),
            (WIN, "c8a.8xlarge", "4xl", None, smaller("4xl")),
            (WIN, "c8a.8xlarge", "4xl", Some("c"), smaller("4xl")),
            (ARM, "m9g.8xlarge", "4xl", None, smaller("4xl")),
            (WIN, "m8a.4xlarge", "2xl", None, smaller("2xl")),
            (WIN, "m8a.4xlarge", "2xl", Some("c"), smaller("2xl")),
            (WIN, "g6e.4xlarge", "2xl", Some("c"), smaller("2xl")),
            (AMD, "c8a.large", "m", None, smaller("m")),
        ] {
            let f = fx();
            f.permit_all_sizes();
            let host = ready_m_host(platform);
            let was = the_type(platform);
            assert!(host.contains(was), "{host}");
            f.hosts_with(&[&host.replace(was, have)]);
            f.leases(&[holder(ID6, "other", platform)]);
            let before = f.registry();
            let mut r = request("other");
            r.id = ID2;
            r.platform = platform;
            r.profile = the_profile(platform);
            r.size = size;
            r.class = class;
            let placed = place_checked(&f.ctx, &r, &f.detach, ca_passes).unwrap();
            assert_eq!(no_capacity_message(placed), want, "{have} {size} {class:?}");
            assert!(f.starts().is_empty());
            f.nothing_issued();
            assert_eq!(f.registry(), before);
        }
    }

    // ---- v1.16: a lease that asks for memory (D217 M2, M3; #0608) ------------------------------

    /// What a lease of `size` asks for, with `gpu` and `gib` GiB of memory.
    fn with_memory<'a>(size: &'a str, gpu: Option<&'a str>, gib: u32) -> Asks<'a> {
        Asks {
            memory_gib: Some(gib),
            ..wants(size, gpu, None)
        }
    }

    /// D217 M2 on place's table: what a held host answers a lease with each memory, by its vCPUs and its
    /// memory, on every platform. **One with too little memory never answers `ready`**, held or not: with
    /// nothing holding the host each is `pending`, and the run resizes it.
    #[test]
    fn a_held_host_takes_a_lease_by_the_memory_it_asks_for() {
        use OnReady::{Pending, Ready, Refused};
        for (platform, have, size, gpu, gib, want) in [
            // Its own type's memory or less, exactly on it, and one GiB more.
            (ARM, "c9g.xlarge", "m", None, 1, Ready),
            (ARM, "c9g.xlarge", "m", None, 8, Ready),
            (ARM, "c9g.xlarge", "m", None, 9, Refused),
            (ARM, "m9g.xlarge", "m", None, 9, Ready),
            (ARM, "m9g.xlarge", "m", None, 16, Ready),
            (ARM, "m9g.xlarge", "m", None, 17, Refused),
            (ARM, "r9g.xlarge", "m", None, 32, Ready),
            // More vCPUs count for nothing beside too little memory, and enough of both meets it.
            (ARM, "c9g.2xlarge", "m", None, 16, Ready),
            (ARM, "c9g.2xlarge", "m", None, 17, Refused),
            (ARM, "c9g.4xlarge", "m", None, 32, Ready),
            // And more memory for nothing beside too few vCPUs.
            (ARM, "r9g.large", "m", None, 16, Refused),
            (AMD, "c8a.large", "s", None, 5, Refused),
            (AMD, "m8a.large", "s", None, 5, Ready),
            (AMD, "m8a.large", "xs", None, 8, Ready),
            (AMD, "c8a.16xlarge", "2xl", None, 129, Refused),
            (AMD, "m8a.16xlarge", "2xl", None, 256, Ready),
            (WIN, "m8a.4xlarge", "xl", None, 16, Ready),
            (WIN, "m8a.4xlarge", "xl", None, 65, Refused),
            (WIN, "r8a.4xlarge", "xl", None, 128, Ready),
            (WIN, "c8a.8xlarge", "2xl", None, 65, Refused),
            (WIN, "g6.4xlarge", "xl", None, 65, Refused),
            (WIN, "g6e.4xlarge", "xl", None, 128, Ready),
            // A GPU's memory is its machine's.
            (WIN, "g6.4xlarge", "xl", Some("l4"), 64, Ready),
            (WIN, "g6e.4xlarge", "xl", Some("l40s"), 128, Ready),
            (WIN, "g6e.8xlarge", "xl", Some("l40s"), 128, Ready),
            (WIN, "g6.4xlarge", "2xl", Some("l4"), 128, Refused),
        ] {
            let key = HostKey::new("p", platform);
            let held = [lease_on(platform, holding("p"))];
            let asks = with_memory(size, gpu, gib);
            let what = format!("{platform} {asks:?} on {have}");
            let decide =
                |leases: &[Lease]| super::on_ready(asks, Some(have), true, leases, &key, NOW);
            assert_eq!(decide(&held), want, "{what}");
            assert_eq!(decide(&[]), Pending, "{what}, not held");
            assert!(lease_type_on(platform, asks).is_some(), "{what}");
        }
        // Row 1: one that waits holds back the next lease, and one with more memory than its size can have,
        // which no run could place, does not.
        for (gib, want) in [(16, Pending), (33, Ready)] {
            let waits = Lease {
                memory_gib: Some(gib),
                ..waiting("p", "m")
            };
            assert_eq!(
                decide("s", Some("c9g.xlarge"), &[holding("p"), waits]),
                want,
                "{gib}"
            );
        }
    }

    /// Row 5 through place, byte for byte, which writes and starts nothing: a held host with the vCPUs and
    /// less memory than asked says so, one with fewer vCPUs keeps D66's message whatever its memory, and one
    /// without the GPU D206's.
    #[test]
    fn a_refused_lease_that_asks_for_memory_says_whether_the_memory_is_why() {
        let memory = |size: &str, gib: u32| {
            format!(
                "No capacity can be found for project 'other' at size '{size}' with {gib} GiB of memory: its host is serving other leases with less memory. Release them, or ask for less memory."
            )
        };
        let smaller = |size: &str| {
            format!(
                "No capacity can be found for project 'other' at size '{size}': its host is serving other leases at a smaller size. Release them, or ask for a size they fit."
            )
        };
        let no_gpu = "No capacity can be found for project 'other' at size 'xl' with GPU 'l40s': its host is serving other leases without that GPU. Release them first.";
        for (platform, have, size, gpu, gib, want) in [
            (ARM, "c9g.xlarge", "m", None, 16, memory("m", 16)),
            (ARM, "c9g.2xlarge", "m", None, 32, memory("m", 32)),
            (ARM, "c9g.large", "s", None, 5, memory("s", 5)),
            (AMD, "m8a.xlarge", "m", None, 17, memory("m", 17)),
            (WIN, "m8a.4xlarge", "xl", None, 128, memory("xl", 128)),
            (WIN, "g6.4xlarge", "xl", None, 65, memory("xl", 65)),
            // Fewer vCPUs, with less memory and with more than asked.
            (ARM, "c9g.large", "m", None, 16, smaller("m")),
            (ARM, "r9g.large", "m", None, 16, smaller("m")),
            (WIN, "r8a.4xlarge", "2xl", None, 65, smaller("2xl")),
            (WIN, "g6.4xlarge", "2xl", Some("l4"), 128, smaller("2xl")),
            (WIN, "g6.8xlarge", "xl", Some("l40s"), 128, no_gpu.into()),
        ] {
            let f = fx();
            f.permit_all_sizes();
            let host = ready_m_host(platform).replace(the_type(platform), have);
            assert!(host.contains(have), "{host}");
            f.hosts_with(&[&host]);
            f.leases(&[holder(ID6, "other", platform)]);
            let leases = f.ctx.state_dir.join("leases.json");
            let before = (f.registry(), fs::read(&leases).unwrap());
            let mut r = request("other");
            r.id = ID2;
            r.platform = platform;
            r.profile = the_profile(platform);
            r.size = size;
            r.gpu = gpu;
            r.memory_gib = Some(gib);
            let placed = place_checked(&f.ctx, &r, &f.detach, ca_passes).unwrap();
            assert_eq!(no_capacity_message(placed), want, "{have} {size} {gib}");
            assert!(f.starts().is_empty());
            f.nothing_issued();
            assert_eq!((f.registry(), fs::read(&leases).unwrap()), before);
        }
    }

    /// Through place on `linux/arm64`: with nothing holding a host with too little memory the lease is
    /// `pending` with one run started, on a held host that has it the lease goes on to issue, and more than
    /// its size can have is refused before any file is read.
    #[test]
    fn a_lease_that_asks_for_memory_starts_a_run_is_issued_or_is_unsatisfiable() {
        let ask = |f: &Fx, gib| {
            let mut r = request("other");
            r.id = ID2;
            r.memory_gib = Some(gib);
            place_checked(&f.ctx, &r, &f.detach, ca_passes)
        };
        let f = fx();
        f.hosts_with(&[&ready_m_host(ARM)]);
        assert_eq!(ask(&f, 16).unwrap(), Placed::Pending);
        assert_eq!(f.starts().len(), 1);
        assert_eq!(f.starts()[0].args, args_for(ARM));
        f.nothing_issued();

        let f = fx();
        f.hosts_with(&[&ready_m_host(ARM).replace("c9g.xlarge", "m9g.xlarge")]);
        f.leases(&[holder(ID6, "other", ARM)]);
        // There is no CA here, so a lease on its way to `ready` fails as it is issued.
        let e = ask(&f, 16).unwrap_err();
        assert!(e.message.starts_with("agentspace's certificate authority"));
        assert!(f.starts().is_empty());

        let f = fx();
        f.write("hosts.json", "not json");
        let Placed::Unsatisfiable { reasons } = ask(&f, 33).unwrap() else {
            panic!("33 GiB at m was not refused");
        };
        assert_eq!(reasons.len(), 1);
        assert_eq!(reasons[0].code, "unsupported_memory");
        assert!(f.starts().is_empty());
    }

    /// A class lease on a host nothing holds is `pending`, with one run started, and one its platform or
    /// size has no type for is refused before any file is read (D206 G4c).
    #[test]
    fn a_class_lease_starts_a_run_on_windows_and_is_unsatisfiable_elsewhere() {
        let ask = |f: &Fx, platform: &'static str, size: &'static str| {
            let mut r = request("other");
            r.id = ID2;
            r.platform = platform;
            r.profile = the_profile(platform);
            r.size = size;
            r.class = Some("c");
            place_checked(&f.ctx, &r, &f.detach, ca_passes).unwrap()
        };
        let f = fx();
        f.hosts_with(&[&ready_m_host(WIN)]);
        assert_eq!(ask(&f, WIN, "2xl"), Placed::Pending);
        assert_eq!(f.starts().len(), 1);
        for (platform, size, codes) in [
            (WIN, "xl", &["unsupported_size"][..]),
            (ARM, "2xl", &["unsupported_platform"][..]),
            (AMD, "m", &["unsupported_platform", "unsupported_size"][..]),
        ] {
            let f = fx();
            f.write("hosts.json", "not json");
            let Placed::Unsatisfiable { reasons } = ask(&f, platform, size) else {
                panic!("{platform} {size} was not refused");
            };
            let got: Vec<&str> = reasons.iter().map(|r| r.code).collect();
            assert_eq!(got, codes, "{platform} {size}");
            assert!(f.starts().is_empty());
        }
    }

    /// D206 N3 as the table: a GPU lease that a held host meets, exactly or as a larger one, is
    /// `pending` while the record holds no `full_run_at` and `ready` once it does. Every other answer,
    /// a plain lease's on a GPU host or a plain one and a refused GPU lease's, is the same either way.
    #[test]
    fn a_gpu_lease_a_held_host_meets_waits_for_a_full_run_and_no_other_answer_does() {
        use OnReady::{Pending, Ready, Refused};
        let held = [lease_on(WIN, holding("p"))];
        for (have, size, gpu, without, with) in [
            // Exactly, then larger, on each model.
            ("g6.8xlarge", "2xl", Some("l4"), Pending, Ready),
            ("g6.8xlarge", "xl", Some("l4"), Pending, Ready),
            ("g6e.4xlarge", "xl", Some("l40s"), Pending, Ready),
            ("g6e.8xlarge", "xl", Some("l40s"), Pending, Ready),
            // Too small, the other model, and no GPU: refused at once.
            ("g6.4xlarge", "2xl", Some("l4"), Refused, Refused),
            ("g6.4xlarge", "xl", Some("l40s"), Refused, Refused),
            ("m8a.4xlarge", "xl", Some("l4"), Refused, Refused),
            // A plain lease, exactly, larger and smaller.
            ("g6.8xlarge", "2xl", None, Ready, Ready),
            ("g6.8xlarge", "xl", None, Ready, Ready),
            ("g6.4xlarge", "2xl", None, Refused, Refused),
            ("m8a.8xlarge", "2xl", None, Ready, Ready),
            ("m8a.8xlarge", "xl", None, Ready, Ready),
            ("m8a.4xlarge", "2xl", None, Refused, Refused),
        ] {
            for (full_run, want) in [(false, without), (true, with)] {
                assert_eq!(
                    on_windows_after(size, gpu, have, full_run, &held),
                    want,
                    "{size} {gpu:?} on {have}, full run {full_run}"
                );
                // With nothing holding the host, each is `pending` as before.
                assert_eq!(
                    on_windows_after(size, gpu, have, full_run, &[]),
                    Pending,
                    "{size} {gpu:?} on {have}, full run {full_run}, not held"
                );
            }
        }
    }

    /// The types a Windows host made before D206 G4b can have, which the map no longer holds.
    const NO_LONGER_MAPPED: [&str; 6] = [
        "m8a.large",
        "m8a.xlarge",
        "g6.xlarge",
        "g6.2xlarge",
        "g6e.xlarge",
        "g6e.2xlarge",
    ];

    /// D206 G4b: a Windows host of a type the map no longer holds meets no lease, so every new lease on
    /// it is `pending` by row 2, and never refused, whether or not a live `ready` lease holds it. Once
    /// the lease waits, the run's target is the type it asks for.
    #[test]
    fn a_windows_host_of_a_type_no_longer_mapped_answers_every_lease_pending() {
        // The lease that holds it was made before the rule, at a size no longer taken.
        let held = [lease_on(WIN, holding("p"))];
        for have in NO_LONGER_MAPPED {
            for size in ["xl", "2xl", "4xl"] {
                for gpu in [None, Some("l4"), Some("l40s")] {
                    let what = format!("{size} {gpu:?} on {have}");
                    for leases in [&held[..], &[]] {
                        for full_run in [true, false] {
                            assert_eq!(
                                on_windows_after(size, gpu, have, full_run, leases),
                                OnReady::Pending,
                                "{what}, held {}",
                                !leases.is_empty()
                            );
                        }
                    }
                    let mut waits = lease_on(WIN, waiting("p", size));
                    waits.gpu = gpu.map(str::to_string);
                    assert_eq!(
                        resize_target_keyed(&[held[0].clone(), waits], &HostKey::new("p", WIN)),
                        lease_type_on(WIN, wants(size, gpu, None)),
                        "{what}"
                    );
                }
            }
        }
    }

    /// The same through place: `pending`, with one run started, the record's type left for the run to
    /// change, and nothing issued.
    #[test]
    fn place_on_a_windows_host_of_a_type_no_longer_mapped_is_pending_and_starts_one_run() {
        for have in NO_LONGER_MAPPED {
            for is_held in [true, false] {
                let what = format!("{have}, held {is_held}");
                let f = fx();
                f.hosts_with(&[&ready_m_host(WIN).replace("m8a.4xlarge", have)]);
                if is_held {
                    f.leases(&[holder(ID6, "other", WIN)]);
                }
                assert_eq!(
                    f.place_past_ca(ID2, WIN, "xl").unwrap(),
                    Placed::Pending,
                    "{what}"
                );
                let starts = f.starts();
                assert_eq!(starts.len(), 1, "{what}");
                assert_eq!(starts[0].args, five(WIN), "{what}");
                let after = f.host_on(WIN).unwrap();
                assert_eq!(after.state, HostState::Ready, "{what}");
                assert_eq!(after.instance_type.as_deref(), Some(have), "{what}");
                f.nothing_issued();
            }
        }
    }

    /// D206 N3 through place, from the record's own `full_run_at`, on both models: with none, a GPU
    /// lease the held host meets is `pending` and starts one run, a plain one goes on to issue, and one
    /// the host does not meet is refused. With one, each it meets goes on to issue. No answer writes
    /// or starts anything else. A lease that goes on to issue is seen here by the CA it then lacks; that
    /// it ends `ready` is a test only Windows runs (tests/platforms.rs).
    #[test]
    fn place_starts_a_run_for_a_gpu_lease_on_a_held_host_with_no_full_run() {
        enum Want {
            Issues,
            Waits,
            Refused(&'static str),
        }
        use Want::{Issues, Refused, Waits};
        let full_run = r#","full_run_at":"2026-12-25T00:00:00Z"}"#;
        for (family, gpu, other) in [("g6", "l4", "l40s"), ("g6e", "l40s", "l4")] {
            for (of, size, asked, without, with) in [
                ("8xlarge", "2xl", Some(gpu), Waits, Issues),
                ("8xlarge", "xl", Some(gpu), Waits, Issues),
                ("8xlarge", "2xl", None, Issues, Issues),
                ("8xlarge", "xl", None, Issues, Issues),
                (
                    "4xlarge",
                    "2xl",
                    Some(gpu),
                    Refused("at a smaller size."),
                    Refused("at a smaller size."),
                ),
                (
                    "8xlarge",
                    "xl",
                    Some(other),
                    Refused("without that GPU."),
                    Refused("without that GPU."),
                ),
            ] {
                let have = format!("{family}.{of}");
                for (recorded, want) in [(false, without), (true, with)] {
                    let what = format!("{size} {asked:?} on {have}, full run {recorded}");
                    let f = fx();
                    f.permit_all_sizes();
                    let mut host = ready_m_host(WIN).replace("m8a.4xlarge", &have);
                    if recorded {
                        host = host.strip_suffix('}').unwrap().to_string() + full_run;
                    }
                    f.hosts_with(&[&host]);
                    f.leases(&[holder(ID6, "other", WIN)]);
                    let leases = f.ctx.state_dir.join("leases.json");
                    let before = (f.registry(), fs::read(&leases).unwrap());
                    let mut r = request("other");
                    r.id = ID2;
                    r.platform = WIN;
                    r.profile = the_profile(WIN);
                    r.size = size;
                    r.gpu = asked;
                    let got = place_checked(&f.ctx, &r, &f.detach, ca_passes);
                    f.nothing_issued();
                    assert_eq!(fs::read(&leases).unwrap(), before.1, "{what}");
                    if let Waits = want {
                        assert_eq!(got.unwrap(), Placed::Pending, "{what}");
                        let starts = f.starts();
                        assert_eq!(starts.len(), 1, "{what}");
                        assert_eq!(starts[0].args, five(WIN), "{what}");
                        let after = f.host_on(WIN).unwrap();
                        assert_eq!(after.state, HostState::Ready, "{what}");
                        assert_eq!(after.instance_type.as_deref(), Some(&*have), "{what}");
                        assert_eq!(after.last_success_at, None, "{what}");
                        // A second one is not due, so it waits too and starts nothing.
                        let again = place_checked(&f.ctx, &r, &f.detach, ca_passes);
                        assert_eq!(again.unwrap(), Placed::Pending, "{what}");
                        assert_eq!(f.starts().len(), 1, "{what}");
                        continue;
                    }
                    match want {
                        Refused(why) => {
                            let message = no_capacity_message(got.unwrap());
                            assert!(message.contains(why), "{what}: {message}");
                        }
                        _ => assert!(
                            got.unwrap_err()
                                .message
                                .starts_with("agentspace's certificate authority"),
                            "{what}: the ready path issues"
                        ),
                    }
                    assert!(f.starts().is_empty(), "{what}");
                    assert_eq!(f.registry(), before.0, "{what}");
                }
            }
        }
    }

    // ---- v1.13: whether a project is known (D191 U1; #0515) ------------------------------------

    const ARM: &str = "linux/arm64";

    /// Every file and folder under the home, with each file's bytes.
    fn tree(f: &Fx) -> Vec<(PathBuf, Option<Vec<u8>>)> {
        let mut found = Vec::new();
        let mut folders = vec![f.ctx.home.clone()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    found.push((path.clone(), None));
                    folders.push(path);
                } else {
                    let bytes = fs::read(&path).unwrap();
                    found.push((path, Some(bytes)));
                }
            }
        }
        found.sort();
        found
    }

    /// The driver's own answer for `other` on `platform`, which starts nothing and leaves every file
    /// under the home as it was, and makes none.
    #[track_caller]
    fn known(f: &Fx, platform: &str) -> ProjectCheck {
        use agentspace_driver_api::Driver;
        let before = tree(f);
        let driver = crate::Ec2Driver::with_detach(f.detach.clone());
        let answer = driver.check_project(Some(&f.ctx.home), "other", platform, None);
        assert!(tree(f) == before, "The check made or changed a file");
        assert!(f.starts().is_empty(), "The check started a run");
        answer
    }

    /// A missing file names nothing, and is not one that cannot be read. (no plant: no fault of the
    /// table reads a missing file otherwise.)
    #[test]
    fn a_project_with_no_files_at_all_is_unknown() {
        for platform in [ARM, AMD, WIN] {
            assert_eq!(known(&fx(), platform), ProjectCheck::Unknown, "{platform}");
        }
    }

    /// (no plant: the plain case, which none of the table's faults in the driver changes.)
    #[test]
    fn a_project_the_list_does_not_name_is_unknown_and_one_it_names_is_known() {
        let f = fx();
        f.list("another");
        assert_eq!(known(&f, ARM), ProjectCheck::Unknown);
        f.list("other");
        assert_eq!(known(&f, ARM), ProjectCheck::Known);
    }

    /// Plant up7: a listed project is known on a platform its entry does not approve, one agentspace
    /// does not support included.
    #[test]
    fn a_listed_project_is_known_whatever_platforms_its_entry_approves() {
        let f = fx();
        f.list("other");
        for platform in [AMD, WIN, "windows/arm64", "linux/amd64/v3"] {
            assert_eq!(known(&f, platform), ProjectCheck::Known, "{platform}");
        }
        f.list_platforms(&[AMD]);
        assert_eq!(known(&f, ARM), ProjectCheck::Known);
    }

    /// Plant up4: a host on the platform makes its project known, in any state, with no list and
    /// with one that is not valid, which is then not read.
    #[test]
    fn a_project_with_a_host_on_the_platform_is_known_whatever_the_list_holds() {
        for list in [None, Some("{}")] {
            for state in ["ready", "creating", "failed"] {
                let f = fx();
                f.hosts_with(&[&rec(AMD, state, "")]);
                if let Some(text) = list {
                    f.write("projects.json", text);
                }
                assert_eq!(known(&f, AMD), ProjectCheck::Known, "{state} {list:?}");
            }
        }
    }

    /// Plant up5: a host on another platform does not make its project known on this one.
    #[test]
    fn a_host_on_another_platform_alone_does_not_make_a_project_known() {
        let f = fx();
        f.hosts_with(&[ARM_READY_XLARGE]);
        assert_eq!(known(&f, ARM), ProjectCheck::Known);
        assert_eq!(known(&f, AMD), ProjectCheck::Unknown);
        assert_eq!(known(&f, WIN), ProjectCheck::Unknown);
    }

    /// Plant up6: a file the answer needs and cannot read, or that is not valid, is `Unsure`, and so
    /// is no home at all and a name that is not normalized.
    #[test]
    fn what_cannot_be_read_is_unsure_and_never_unknown() {
        for name in ["hosts.json", "projects.json"] {
            for text in ["not json", "{}", ""] {
                let f = fx();
                f.write(name, text);
                assert_eq!(known(&f, ARM), ProjectCheck::Unsure, "{name} {text:?}");
            }
            // A folder at the file's path cannot be read, whatever the system.
            let f = fx();
            fs::create_dir_all(f.ctx.home.join(".agentspace").join(name)).unwrap();
            assert_eq!(known(&f, ARM), ProjectCheck::Unsure, "{name}, a folder");
        }
        // A registry that is not valid is `Unsure` even for a listed project: place answers it.
        let f = fx();
        f.list("other");
        f.write("hosts.json", "{}");
        assert_eq!(known(&f, ARM), ProjectCheck::Unsure);
        // `.agentspace` is a file.
        let f = fx();
        fs::write(f.ctx.home.join(".agentspace"), b"").unwrap();
        assert_eq!(known(&f, ARM), ProjectCheck::Unsure);

        assert_eq!(
            check_project(None, "other", ARM, None),
            ProjectCheck::Unsure
        );
        let f = fx();
        assert_eq!(
            check_project(Some(&f.ctx.home), "Not Normalized", ARM, None),
            ProjectCheck::Unsure
        );
    }

    // ---- v1.13: why a host's setup failed (D195 R4, #0509; every cause from D197 W3, #0532) -----

    /// The driver's own answer for `other` on `platform`, which starts nothing and leaves every
    /// file under the home as it was.
    #[track_caller]
    fn setup(f: &Fx, platform: &str) -> SetupCheck {
        use agentspace_driver_api::Driver;
        let before = tree(f);
        let driver = crate::Ec2Driver::with_detach(f.detach.clone());
        let answer = driver.check_setup(Some(&f.ctx.home), "other", platform, None);
        assert!(tree(f) == before, "The check made or changed a file");
        assert!(f.starts().is_empty(), "The check started a run");
        answer
    }

    /// A `failed` record of `other` on `platform`, with `extra` members.
    fn failed_on(platform: &str, extra: &str) -> String {
        if platform == ARM {
            format!(
                r#"{{"project":"other","stack":"agentspace-host-other","state":"failed"{extra}}}"#
            )
        } else {
            rec(platform, "failed", extra)
        }
    }

    /// A `failed` host of `other` on `platform` last tried at `attempt`, and its note of `noted`, of a
    /// refused run.
    fn tried(platform: &str, attempt: &str, noted: &str) -> Fx {
        tried_for(platform, attempt, noted, SetupCause::Refused)
    }

    /// [`tried`], its note of `cause`.
    fn tried_for(platform: &str, attempt: &str, noted: &str, cause: SetupCause) -> Fx {
        let f = fx();
        f.hosts_with(&[&failed_on(
            platform,
            &format!(r#","last_attempt_at":"{attempt}""#),
        )]);
        let key = HostKey::new("other", platform);
        let path = hosts::host_run_refused_path_keyed(&f.ctx.home, &key);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        hosts::write_run_note(&f.ctx.home, &key, cause, parse_time(noted).unwrap()).unwrap();
        f
    }

    /// A note as new as the record's last start counts, a tie included, and an older one is of the run
    /// before.
    #[test]
    fn a_note_counts_unless_a_later_run_has_started() {
        const ATTEMPT: &str = "2026-12-24T09:00:00Z";
        for platform in [ARM, AMD, WIN] {
            for (noted, want) in [
                ("2026-12-24T09:12:00Z", SetupCheck::Failed(Cause::Refused)),
                (ATTEMPT, SetupCheck::Failed(Cause::Refused)),
                ("2026-12-24T08:59:59Z", SetupCheck::Retrying(Cause::Refused)),
            ] {
                let f = tried(platform, ATTEMPT, noted);
                assert_eq!(setup(&f, platform), want, "{platform} {noted}");
            }
            // Another platform's host has a note of its own, or none.
            let f = tried(platform, ATTEMPT, ATTEMPT);
            let other = if platform == ARM { AMD } else { ARM };
            assert_eq!(setup(&f, other), SetupCheck::NotFailed);
        }
    }

    /// Every cause of a note, with the boundary's own beside it, written out.
    const CAUSES: [(SetupCause, Cause); 15] = [
        (SetupCause::Refused, Cause::Refused),
        (SetupCause::NotListed, Cause::NotListed),
        (SetupCause::NotApproved, Cause::NotApproved),
        (SetupCause::Unreadable, Cause::Unreadable),
        (SetupCause::Log, Cause::Log),
        (SetupCause::Record, Cause::Record),
        (SetupCause::BootDisk, Cause::BootDisk),
        (SetupCause::Deploy, Cause::Deploy),
        (SetupCause::StackRefused, Cause::StackRefused),
        (SetupCause::StackStuck, Cause::StackStuck),
        (SetupCause::Start, Cause::Start),
        (SetupCause::Sync, Cause::Sync),
        (SetupCause::Bootstrap, Cause::Bootstrap),
        (SetupCause::Gpu, Cause::Gpu),
        (SetupCause::Place, Cause::Place),
    ];

    /// D197 W1 to W3: a note of every cause is that cause's own at the boundary, `Failed` when it is as
    /// new as the record's last start and `Retrying` when it is older.
    #[test]
    fn a_note_of_every_cause_is_that_causes_own_answer() {
        const ATTEMPT: &str = "2026-12-24T09:00:00Z";
        assert_eq!(CAUSES.map(|(noted, _)| noted), SetupCause::ALL);
        for (cause, at_the_boundary) in CAUSES {
            for noted in ["2026-12-24T09:12:00Z", ATTEMPT, "2026-12-24T08:59:59Z"] {
                let f = tried_for(ARM, ATTEMPT, noted, cause.clone());
                let want = if noted >= ATTEMPT {
                    SetupCheck::Failed(at_the_boundary.clone())
                } else {
                    SetupCheck::Retrying(at_the_boundary.clone())
                };
                assert_eq!(setup(&f, ARM), want, "{} {noted}", cause.word());
            }
        }
    }

    /// D252 A6: a start-failed note's code reaches the boundary as it is.
    #[test]
    fn a_start_failed_note_carries_its_code_to_the_boundary() {
        const ATTEMPT: &str = "2026-12-24T09:00:00Z";
        let code = "Client.InternalError".to_string();
        let noted = SetupCause::StartFailed { code: code.clone() };
        let want = Cause::StartFailed { code };
        let f = tried_for(ARM, ATTEMPT, ATTEMPT, noted.clone());
        assert_eq!(setup(&f, ARM), SetupCheck::Failed(want.clone()));
        let f = tried_for(ARM, ATTEMPT, "2026-12-24T08:59:59Z", noted);
        assert_eq!(setup(&f, ARM), SetupCheck::Retrying(want));
    }

    /// D252 A4: a no-network note's region reaches the boundary as it is.
    #[test]
    fn a_no_network_note_carries_its_region_to_the_boundary() {
        const ATTEMPT: &str = "2026-12-24T09:00:00Z";
        let region = "us-east-1".to_string();
        let noted = SetupCause::NoNetwork {
            region: region.clone(),
        };
        let want = Cause::NoNetwork { region };
        let f = tried_for(ARM, ATTEMPT, ATTEMPT, noted.clone());
        assert_eq!(setup(&f, ARM), SetupCheck::Failed(want.clone()));
        let f = tried_for(ARM, ATTEMPT, "2026-12-24T08:59:59Z", noted);
        assert_eq!(setup(&f, ARM), SetupCheck::Retrying(want));
    }

    /// D206 W7: a no-capacity note's type and zones reach the boundary as they are, in their order, and
    /// so does a note that names no zone.
    #[test]
    fn a_no_capacity_note_carries_its_type_and_zones_to_the_boundary() {
        const ATTEMPT: &str = "2026-12-24T09:00:00Z";
        for zones in [&["us-east-2c", "us-east-2a"][..], &[]] {
            let zones: Vec<String> = zones.iter().map(|z| z.to_string()).collect();
            let noted = SetupCause::NoCapacity {
                instance_type: "g6e.4xlarge".to_string(),
                zones: zones.clone(),
            };
            let want = Cause::NoCapacity {
                instance_type: "g6e.4xlarge".to_string(),
                zones,
            };
            let f = tried_for(WIN, ATTEMPT, ATTEMPT, noted.clone());
            assert_eq!(setup(&f, WIN), SetupCheck::Failed(want.clone()));
            let f = tried_for(WIN, ATTEMPT, "2026-12-24T08:59:59Z", noted);
            assert_eq!(setup(&f, WIN), SetupCheck::Retrying(want));
        }
    }

    /// D217 K6: a disks note's names and words reach the boundary as they are, in their order.
    #[test]
    fn a_disks_note_carries_each_disk_and_its_why_to_the_boundary() {
        const ATTEMPT: &str = "2026-12-24T09:00:00Z";
        let whys = [
            ("git-repo", hosts::DiskWhy::Changing, DiskWhy::Changing),
            ("9876-scratch", hosts::DiskWhy::Failed, DiskWhy::Failed),
            ("D", hosts::DiskWhy::NoMoreChanges, DiskWhy::NoMoreChanges),
        ];
        let noted = SetupCause::Disks(
            whys.map(|(name, why, _)| hosts::DiskFault {
                name: name.to_string(),
                why,
            })
            .to_vec(),
        );
        let want = |at: &str| {
            let at = parse_time(at).unwrap();
            Cause::Disks(
                whys.map(|(name, _, why)| DiskFault {
                    name: name.to_string(),
                    why,
                    at,
                })
                .to_vec(),
            )
        };
        const NOTED: &str = "2026-12-24T09:12:00Z";
        let f = tried_for(ARM, ATTEMPT, NOTED, noted.clone());
        assert_eq!(setup(&f, ARM), SetupCheck::Failed(want(NOTED)));
        const EARLIER: &str = "2026-12-24T08:59:59Z";
        let f = tried_for(ARM, ATTEMPT, EARLIER, noted);
        assert_eq!(setup(&f, ARM), SetupCheck::Retrying(want(EARLIER)));
    }

    /// The note's cause and time are what [`setup_note`] gives of one that counts.
    #[test]
    fn a_counting_note_gives_its_cause_and_its_time() {
        const ATTEMPT: &str = "2026-12-24T09:00:00Z";
        const NOTED: &str = "2026-12-24T09:12:00Z";
        for cause in SetupCause::ALL {
            let f = tried_for(ARM, ATTEMPT, NOTED, cause.clone());
            let (at, word) = (parse_time(NOTED).unwrap(), cause.word());
            let want = RunNote { at, cause };
            assert!(
                matches!(
                    setup_note(&f.ctx.home, &HostKey::linux_arm64("other")),
                    SetupNote::Counts(note) if note == want
                ),
                "{word}"
            );
        }
    }

    /// With no note no run failed, whatever else is there; a time that is missing or cannot
    /// be read, on either side, is `Unsure`, and so are no home and a name that is not normalized.
    #[test]
    fn a_missing_note_is_no_failure_and_a_time_that_cannot_be_read_is_unsure() {
        const AT: &str = "2026-12-24T09:00:00Z";
        assert_eq!(setup(&fx(), ARM), SetupCheck::NotFailed);
        let f = fx();
        f.hosts_with(&[ARM_READY_XLARGE]);
        assert_eq!(setup(&f, ARM), SetupCheck::NotFailed);

        // The note is not whole, or holds a word that is not on the list.
        for text in [
            "x".to_string(),
            format!("{AT} AWS refused a command that sets this host up."),
            format!("{AT} This host's setup failed: another.\n"),
        ] {
            let f = tried(ARM, AT, AT);
            let key = HostKey::linux_arm64("other");
            fs::write(hosts::host_run_refused_path_keyed(&f.ctx.home, &key), &text).unwrap();
            assert_eq!(setup(&f, ARM), SetupCheck::Unsure, "{text:?}");
        }
        // The record has no start.
        let f = tried(ARM, AT, AT);
        f.hosts_with(&[&failed_on(ARM, "")]);
        assert_eq!(setup(&f, ARM), SetupCheck::Unsure);
        // There is no record, or no registry that can be read.
        for text in [r#"{"version":0,"hosts":[]}"#, "not json"] {
            let f = tried(ARM, AT, AT);
            f.write("hosts.json", text);
            assert_eq!(setup(&f, ARM), SetupCheck::Unsure, "{text}");
        }
        assert_eq!(check_setup(None, "other", ARM, None), SetupCheck::Unsure);
        let f = fx();
        assert_eq!(
            check_setup(Some(&f.ctx.home), "Not Normalized", ARM, None),
            SetupCheck::Unsure
        );
    }

    /// The check takes neither lock: with another command holding `hosts.lock` it answers at once.
    /// (no plant: up9 is the CLI's order.)
    #[test]
    fn the_check_does_not_wait_for_hosts_lock() {
        let f = fx();
        f.list("another");
        let held = hosts::lock(&f.ctx.home).unwrap();
        let begun = Instant::now();
        assert_eq!(
            check_project(Some(&f.ctx.home), "other", ARM, None),
            ProjectCheck::Unknown
        );
        assert!(begun.elapsed() < Duration::from_secs(10));
        drop(held);
    }

    /// The check and place read the same rule: whenever the check says `Unknown`, place does too, and
    /// whenever it says `Known`, place does not. Plant up2 breaks place's half, and up4, up5 and up7
    /// the check's.
    #[test]
    fn the_check_and_place_agree() {
        let worlds: [fn(&Fx); 6] = [
            |_| {},
            |f| f.list("another"),
            |f| f.list("other"),
            |f| f.list_platforms(&[WIN]),
            |f| f.hosts_with(&[ARM_READY_XLARGE]),
            |f| f.hosts_with(&[&rec(AMD, "creating", "")]),
        ];
        for (n, seed) in worlds.iter().enumerate() {
            for platform in [ARM, AMD, WIN] {
                let f = fx();
                seed(&f);
                let checked = known(&f, platform);
                let placed = f.place_on(platform, the_size(platform));
                assert_eq!(
                    checked == ProjectCheck::Unknown,
                    placed == Ok(Placed::UnknownProject),
                    "World {n}, {platform}: {checked:?} and {placed:?}"
                );
                assert_ne!(checked, ProjectCheck::Unsure, "World {n}, {platform}");
            }
        }
    }

    include!("named_host_host.rs");
}
