//! The disks of the leases a run places (docs/operator.md, provision, step 9; D217 K3 to K6, D219 N3):
//! which of them the host can have, and the making or raising of each, over [`crate::disks`].
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **The caller MUST hold the host's `provision.lock`, and neither the lease state lock nor
//!   `hosts.lock`**, since everything here calls AWS or the host.
//! - **A disk is ready only when the host's own step for it exited 0 in this run**: it finds the volume by
//!   its serial, sees its size and mounts it at its place. Nothing else says so, AWS's answer included.
//! - **A disk that cannot be made ready changes nothing it already is**: its lease waits, and no volume,
//!   attachment or file system is undone. The next run goes on from there.
//! - **Nothing here removes, detaches, shrinks or slows a disk**, whoever stops asking for it (D217 K4).
//! - **Leases that ask for one EBS name share the disk, at the largest GiB any of them asks**, in one
//!   change, since AWS takes four in 24 hours.
//! - **The host checks its own scratch disk once per run**, after the EBS disks needed by leases that did
//!   not ask for scratch. The check costs no EBS slot and makes no AWS call (D257 F6, D258 P4).

use std::collections::{HashMap, HashSet};

use agentspace_box::Clock;
use agentspace_ca::CaEnv;
use agentspace_driver_ec2::DiskLease;
use agentspace_hosts::{DiskFault, DiskWhy, HostKey};
use agentspace_operator_api::{Aws, CallerFailure, Context, Failure, HostPlatform, Remote, Say};

use crate::Seams;
use crate::disk_gate::may_change_disks;
use crate::disks::{Asked, Disk, DiskCause, HostDisks, Instance, Restore};
use crate::files::Places;
use crate::scratch::NAME as FAST_SCRATCH;

/// The most EBS data disks a host can have (D219 N3).
const MOST_DISKS: usize = 4;

/// D258 P4. A disk of this name with a positive size in an older lease is still an EBS request.
/// The marker stays out of every EBS calculation, including the largest size for a shared name.
struct Request {
    lease_id: String,
    disks: Vec<agentspace_state::Disk>,
    scratch: bool,
    failed: Vec<String>,
}

impl From<&DiskLease> for Request {
    fn from(lease: &DiskLease) -> Self {
        let disks: Vec<_> = lease
            .disks
            .iter()
            .filter(|d| d.name != FAST_SCRATCH || d.gib != 0)
            .cloned()
            .collect();
        Self {
            lease_id: lease.lease_id.clone(),
            scratch: disks.len() != lease.disks.len(),
            disks,
            failed: Vec::new(),
        }
    }
}

/// The host's disk and an older EBS volume may have the same name (D257 R5).
enum Step {
    Volume(String),
    Scratch,
}

/// D257 R4. A shared volume goes before scratch if even one lease needs it without
/// scratch. After that check, every remaining request is for volumes alone.
fn next_step(waiting: &[Request]) -> Option<Step> {
    if let Some(disk) = waiting
        .iter()
        .filter(|r| !r.scratch)
        .find_map(|r| r.disks.first())
    {
        Some(Step::Volume(disk.name.clone()))
    } else if waiting.iter().any(|r| r.scratch) {
        Some(Step::Scratch)
    } else {
        None
    }
}

/// What the step reaches the host with. A test gives its own.
pub(crate) struct Tools<'a> {
    /// Which hold the run settled before it started the machine.
    pub end: Option<i64>,
    /// Names confirmed to have a disk or a snapshot. An empty set still
    /// returns earlier snapshots. None skips the inventory on old terms.
    pub restore: Option<&'a std::collections::BTreeSet<String>>,
    /// The driver's placement call, which returns each waiting lease with its disks.
    pub place: crate::provision::Place,
    pub remote: &'a dyn Remote,
    pub clock: &'a dyn Clock,
    /// The host's platform's rows.
    pub seam: &'a dyn HostPlatform,
    /// Makes the host's operator alias good: [`prepare`] in a real run.
    pub sign: &'a dyn Fn() -> Result<(), Failure>,
    /// Asks the host to make its own disk ready (D257 F6).
    pub scratch: &'a dyn Fn() -> Result<(), Failure>,
}

/// `sync`'s first steps, which every connection of the step's needs: the CA checked, then the operator's
/// key, a fresh certificate and the alias for the host `key`.
pub(crate) fn prepare(
    ctx: &Context,
    ca_env: &CaEnv,
    key: &HostKey,
    platform: &dyn HostPlatform,
    seams: &Seams,
) -> Result<(), Failure> {
    (seams.ca_check)(ctx, ca_env)?;
    crate::host::prepare_keyed(ctx, &Places::new(ctx), key, platform, seams)
}

/// The host whose disks they are, and what it is reached through.
#[derive(Clone, Copy)]
pub(crate) struct On<'a> {
    pub tools: &'a Tools<'a>,
    pub aws: &'a dyn Aws,
    pub say: &'a dyn Say,
    pub key: &'a HostKey,
    /// Its instance, and its region.
    pub id: &'a str,
    pub region: &'a str,
    /// The stack in this host's registry record.
    pub stack: &'a str,
}

impl On<'_> {
    fn host_disks<'a>(
        &'a self,
        alias: &'a str,
        warned: &'a std::cell::Cell<bool>,
    ) -> HostDisks<'a> {
        HostDisks {
            after_end: self.tools.end,
            warned,
            aws: self.aws,
            region: self.region,
            say: self.say,
            clock: self.tools.clock,
            remote: self.tools.remote,
            seam: self.tools.seam,
            key: self.key,
            alias,
            sign: self.tools.sign,
        }
    }

    pub(crate) fn restore_kept(
        &self,
        asked: &[Asked<'_>],
        keep: &std::collections::BTreeSet<String>,
    ) -> Result<Progress, Failure> {
        let warned = std::cell::Cell::new(false);
        let alias = self.key.operator_alias();
        let disks = self.host_disks(&alias, &warned);
        let mut instance = disks.instance(self.id)?;
        let mut progress = Progress::default();
        crate::disks_end::bring_back_for_run(&disks, &mut instance, asked, keep, |disk| {
            progress.returned.insert(disk.name.clone(), disk.clone());
        })?;
        progress.warned = warned.get();
        Ok(progress)
    }
}

/// How the step tells the run's log and the lease records what it did.
pub(crate) struct Told<'a> {
    /// Writes one `disk` line: its outcome, the disk's name, and the reason.
    pub note: &'a dyn Fn(&str, &str, Option<&str>),
    /// Answers a lease `unsatisfiable` with a message, and says whether that could be done.
    pub refuse: &'a dyn Fn(&str, &str) -> bool,
    /// Places every lease that waits for no disk but these leases' ready ones, between two disks, and gives
    /// the leases that still wait, or `None` when that cannot be told.
    pub place: &'a dyn Fn(&HashSet<String>) -> Option<Vec<DiskLease>>,
}

/// What a run has done for its leases' disks so far.
#[derive(Default)]
pub(crate) struct Progress {
    tried: HashSet<String>,
    /// Whether an earlier batch of this run warned about an invalid volume host tag.
    warned: bool,
    /// One host check per run, shared even by leases that arrive while other disks are made.
    scratch_ready: Option<bool>,
    /// The leases whose every disk is ready.
    ready: HashSet<String>,
    /// Each lease with a disk that is not, and the names of those.
    unready: Vec<(String, Vec<String>)>,
    /// The names a lease was granted that the host had no disk of, whether or not they could be made.
    granted: Vec<String>,
    /// Even a failed restore reserves its name for this run. A late plain request
    /// MUST NOT make an empty disk in its place (D261 G9).
    restoring: HashSet<String>,
    restores: HashMap<String, Restore>,
    /// A kept disk already mounted in this run, by name, volume and GiB.
    returned: HashMap<String, Disk>,
    faults: Vec<DiskFault>,
    /// Whether a lease that had to be refused could not be.
    not_refused: bool,
}

impl Progress {
    /// One warning per run, even when several batches encountered bad tags.
    pub(crate) fn warned(&self) -> bool {
        self.warned
    }

    /// The IDs of the leases whose every disk this run has seen ready.
    pub(crate) fn ready(&self) -> &HashSet<String> {
        &self.ready
    }

    pub(crate) fn unready(&self) -> &[(String, Vec<String>)] {
        &self.unready
    }

    /// Each disk that failed, its name once.
    pub(crate) fn faults(&self) -> &[DiskFault] {
        &self.faults
    }

    pub(crate) fn not_refused(&self) -> bool {
        self.not_refused
    }

    /// Whether `waiting` holds a lease this run has not tried.
    pub(crate) fn is_due(&self, waiting: &[DiskLease]) -> bool {
        waiting.iter().any(|l| !self.tried.contains(&l.lease_id))
    }

    /// Makes the disks of each lease in `waiting` that this run has not tried. Only EBS disks need a read
    /// of the instance. A lease that asks for more than the host can have is refused before anything
    /// is made for it. Every other live lease is ready or in [`Progress::unready`] after it.
    ///
    /// **Between two disks it has the leases placed that can be** ([`Told::place`]), so that neither one whose
    /// own disks are done nor one that came meanwhile and asks for none waits for the rest. **A lease that was
    /// released by then has no more disks made**, since each is paid for until it is removed. The caller places
    /// again after the last.
    pub(crate) fn make(&mut self, on: &On<'_>, told: &Told<'_>, waiting: &[DiskLease]) {
        let new: Vec<_> = waiting
            .iter()
            .filter(|l| self.tried.insert(l.lease_id.clone()))
            .map(Request::from)
            .collect();
        let alias = on.key.operator_alias();
        let warned = std::cell::Cell::new(self.warned);
        let disks = on.host_disks(&alias, &warned);
        let needs_ebs = new.iter().any(|l| !l.disks.is_empty());
        let (mut granted, mut instance, there) =
            match needs_ebs.then(|| look(&disks, on.id, on.stack)) {
                None => (new, None, Vec::new()),
                Some(Ok((instance, there))) => {
                    (self.grant(&disks, &there, told, new), Some(instance), there)
                }
                Some(Err(f)) => {
                    // A lease that needs only the host's disk can go on even if AWS failed.
                    let (local, others): (Vec<_>, Vec<_>) =
                        new.into_iter().partition(|l| l.disks.is_empty());
                    let mut seen = HashSet::new();
                    for lease in others {
                        let mut failed = Vec::new();
                        for disk in lease.disks {
                            if disk.from.is_some() {
                                self.restoring.insert(disk.name.clone());
                            }
                            if seen.insert(disk.name.clone()) {
                                (told.note)("begun", &disk.name, None);
                                (told.note)("failed", &disk.name, Some(&f.message));
                                self.fault(&disk.name, DiskWhy::Failed);
                            }
                            failed.push(disk.name);
                        }
                        self.unready.push((lease.lease_id, failed));
                    }
                    (local, None, Vec::new())
                }
            };
        while let Some(step) = next_step(&granted) {
            match step {
                Step::Volume(name) => {
                    #[expect(
                        clippy::expect_used,
                        reason = "Without an instance only scratch requests reach this loop"
                    )]
                    let host = instance.as_mut().expect("EBS requests have an instance");
                    for (at, ok) in self.make_one(&disks, host, told, &name, &granted) {
                        let lease = &mut granted[at];
                        lease.disks.retain(|disk| disk.name != name);
                        if !ok {
                            lease.failed.push(name.clone());
                        }
                    }
                }
                Step::Scratch => {
                    let ok = self.check_scratch(on.tools, told);
                    for lease in granted.iter_mut().filter(|l| l.scratch) {
                        lease.scratch = false;
                        if !ok {
                            lease.failed.push(FAST_SCRATCH.to_string());
                        }
                    }
                }
            }
            granted.retain_mut(|lease| {
                if !lease.disks.is_empty() || lease.scratch {
                    return true;
                }
                if lease.failed.is_empty() {
                    self.ready.insert(lease.lease_id.clone());
                } else {
                    self.unready
                        .push((lease.lease_id.clone(), std::mem::take(&mut lease.failed)));
                }
                false
            });
            if !granted.is_empty()
                && let Some(waiting) = (told.place)(&self.ready)
            {
                granted.retain(|l| waiting.iter().any(|w| w.lease_id == l.lease_id));
                // Grant all arrivals in lease order before choosing the next step.
                // A later EBS-only lease MUST NOT wait through scratch or take the
                // last slot ahead of an earlier mixed lease.
                if granted.iter().any(|l| l.scratch) {
                    let arrivals = waiting
                        .iter()
                        .filter(|l| self.tried.insert(l.lease_id.clone()))
                        .map(Request::from)
                        .collect();
                    granted.extend(self.grant(&disks, &there, told, arrivals));
                }
            }
        }
        self.warned = warned.get();
    }

    /// Checks the host's disk once, with the same log and fault as a failed EBS disk.
    fn check_scratch(&mut self, tools: &Tools<'_>, told: &Told<'_>) -> bool {
        if let Some(ready) = self.scratch_ready {
            return ready;
        }
        (told.note)("begun", FAST_SCRATCH, None);
        let ready = match (tools.sign)().and_then(|()| (tools.scratch)()) {
            Ok(()) => {
                (told.note)("done", FAST_SCRATCH, None);
                true
            }
            Err(f) => {
                (told.note)("failed", FAST_SCRATCH, Some(&f.message));
                self.fault(FAST_SCRATCH, DiskWhy::Failed);
                false
            }
        };
        self.scratch_ready = Some(ready);
        ready
    }

    /// The leases of `new` that the host has room for, in their order; each other one is refused (D219
    /// N3). A name the host has, or that an earlier lease was granted, takes no more room. **A disk that a
    /// rename was giving a new name has both names** (D219 N5): it is one disk, by whichever it is asked for.
    fn grant(
        &mut self,
        disks: &HostDisks<'_>,
        there: &[Disk],
        told: &Told<'_>,
        new: Vec<Request>,
    ) -> Vec<Request> {
        let is_there = |name: &String| {
            let mut disks = there.iter();
            disks.any(|disk| disk.name == *name || disk.new_name.as_ref() == Some(name))
        };
        // The host's disks, and those it is to have.
        let mut names: Vec<String> = there.iter().map(|disk| disk.name.clone()).collect();
        names.extend(self.granted.iter().filter(|name| !is_there(name)).cloned());
        let mut granted = Vec::new();
        for lease in new {
            let more: Vec<String> = lease
                .disks
                .iter()
                .map(|d| d.name.clone())
                .filter(|name| !is_there(name) && !names.contains(name))
                .collect();
            if !more.is_empty() && names.len() + more.len() > MOST_DISKS {
                let message = no_room(&more, &names);
                self.not_refused |= !(told.refuse)(&lease.lease_id, &message);
                continue;
            }
            // Validate every copy first. No other disk of this lease is made
            // when even one copy cannot be used, or its name was already given out.
            let mut failed = Vec::new();
            for disk in &lease.disks {
                let name = &disk.name;
                let conflict = self.restoring.contains(name)
                    || (disk.from.is_some()
                        && (self.granted.contains(name) || self.returned.contains_key(name)));
                if disk.from.is_some() && !self.returned.contains_key(name) {
                    self.restoring.insert(name.clone());
                }
                let result = if conflict {
                    Err("Another request already needs the disk at this name.".to_string())
                } else if let Some(mounted) = self.returned.get(name) {
                    let mut found = there.iter().filter(|d| d.name == *name);
                    if let Some(d) = found.next()
                        && found.next().is_none()
                        && d.id == mounted.id
                        && d.verified_tags
                        && d.gib >= mounted.gib
                        && d.attachment == mounted.attachment
                    {
                        continue;
                    }
                    Err("The kept disk is no longer visible on this host.".to_string())
                } else if let Some(snapshot) = &disk.from {
                    disks
                        .restore(there, &lease.lease_id, disk, snapshot)
                        .map(|request| {
                            self.restores.insert(name.clone(), request);
                        })
                        .map_err(|error| error.message)
                } else {
                    continue;
                };
                if let Err(message) = result {
                    (told.note)("begun", name, None);
                    (told.note)("failed", name, Some(&message));
                    self.fault(name, DiskWhy::Failed);
                    failed.push(name.clone());
                }
            }
            if !failed.is_empty() {
                self.unready.push((lease.lease_id, failed));
                continue;
            }
            self.granted.extend(more.iter().cloned());
            names.extend(more);
            granted.push(lease);
        }
        granted
    }

    /// Makes the disk `name` as the leases of `granted` that ask for it need it, and says of
    /// each, by its place there, whether it is ready for it.
    ///
    /// The largest GiB is asked for in one change. **When AWS will not make that change now, a lease that
    /// asks for fewer is tried once with its own**, so that one the disk serves already is not kept waiting
    /// by another's raise. Any other failure is every lease's.
    fn make_one(
        &mut self,
        disks: &HostDisks<'_>,
        instance: &mut Instance,
        told: &Told<'_>,
        name: &str,
        granted: &[Request],
    ) -> Vec<(usize, bool)> {
        let asks: Vec<(usize, i32)> = granted
            .iter()
            .enumerate()
            .filter_map(|(at, l)| Some((at, l.disks.iter().find(|d| d.name == name)?.gib)))
            .collect();
        let mut ended = Vec::new();
        let Some(most) = asks.iter().map(|(_, gib)| *gib).max() else {
            return ended;
        };
        let mut tries = vec![(most, self.try_one(disks, instance, told, name, most))];
        let shared = tries[0].1;
        for (lease, gib) in asks {
            let refused = matches!(shared, Err(DiskWhy::Changing | DiskWhy::NoMoreChanges));
            let tried = tries.iter().find(|(of, _)| *of == gib);
            let end = match tried {
                Some((_, end)) => *end,
                None if refused => {
                    let end = self.try_one(disks, instance, told, name, gib);
                    tries.push((gib, end));
                    end
                }
                None => shared,
            };
            ended.push((lease, end.is_ok()));
        }
        ended
    }

    /// One call of [`HostDisks::make_lease_disk`], with its two lines.
    fn try_one(
        &mut self,
        disks: &HostDisks<'_>,
        instance: &mut Instance,
        told: &Told<'_>,
        name: &str,
        gib: i32,
    ) -> Result<(), DiskWhy> {
        (told.note)("begun", name, None);
        let asked = Asked { name, gib };
        let result = match self.returned.get(name) {
            Some(disk) if disk.gib >= i64::from(gib) => Ok(()),
            Some(disk) => disks.make_or_raise_existing(instance, &asked, &disk.id),
            None => disks.make_lease_disk(instance, &asked, self.restores.get(name)),
        };
        match result {
            Ok(()) => {
                (told.note)("done", name, None);
                Ok(())
            }
            Err(e) => {
                (told.note)("failed", name, Some(&e.failure.message));
                let why = match e.cause {
                    DiskCause::StillChanging => DiskWhy::Changing,
                    DiskCause::NoMoreChanges => DiskWhy::NoMoreChanges,
                    DiskCause::Other => DiskWhy::Failed,
                };
                self.fault(name, why);
                Err(why)
            }
        }
    }

    /// Notes that `name` failed. A disk is noted once, by the reason that says the most: AWS's limit, then a
    /// change under way, then any other.
    fn fault(&mut self, name: &str, why: DiskWhy) {
        let rank = |why| match why {
            DiskWhy::Failed => 0,
            DiskWhy::Changing => 1,
            DiskWhy::NoMoreChanges => 2,
        };
        match self.faults.iter_mut().find(|f| f.name == name) {
            Some(fault) if rank(fault.why) < rank(why) => fault.why = why,
            Some(_) => {}
            None => self.faults.push(DiskFault {
                name: name.to_string(),
                why,
            }),
        }
    }
}

/// The host's instance, which MUST be running, and its disks, once they may be changed ([`crate::disk_gate`]):
/// a run that was cut off can have left the stack at a change.
fn look(disks: &HostDisks<'_>, id: &str, stack: &str) -> Result<(Instance, Vec<Disk>), Failure> {
    let instance = disks.instance(id)?;
    if !matches!(instance.state.as_str(), "running" | "pending") {
        return Err(Failure {
            message: format!(
                "agentspace: Host '{}' is not running, so no disk was changed.",
                disks.key.host_name()
            ),
            caller: CallerFailure::Same,
        });
    }
    may_change_disks(
        disks.aws,
        disks.region,
        stack,
        &disks.key.host_name(),
        Some(&instance.state),
    )?;
    let there = disks.read()?;
    Ok((instance, there))
}

/// `unsupported_disk`'s message for a lease whose disks `more` do not fit beside `there` (D219 N3).
fn no_room(more: &[String], there: &[String]) -> String {
    let quoted: Vec<String> = more.iter().map(|name| format!("'{name}'")).collect();
    let word = if more.len() == 1 { "Disk" } else { "Disks" };
    format!(
        "{word} {} cannot be added: a host can have four disks, and the project's host already has {}. Ask for one of those by its name.",
        listed(&quoted),
        listed(there)
    )
}

/// Why a lease that waits on the disks `names` was not placed, as its line in the run's log gives it.
pub(crate) fn not_ready(names: &[String]) -> String {
    let (word, is) = match names {
        [_] => ("disk", "is"),
        _ => ("disks", "are"),
    };
    format!("Its {word} {} {is} not ready on the host.", listed(names))
}

/// `words` as a sentence lists them: `a`, `a and b`, or `a, b and c`.
fn listed(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [word] => word.clone(),
        [words @ .., last] => format!("{} and {last}", words.join(", ")),
    }
}

#[cfg(test)]
#[path = "lease_disks_tests.rs"]
pub(crate) mod tests;
