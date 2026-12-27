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
//! - **Leases that ask for one name share the disk, at the largest of each figure they ask**, in one change,
//!   since AWS takes four in 24 hours.

use std::collections::HashSet;

use agentspace_box::Clock;
use agentspace_ca::CaEnv;
use agentspace_driver_ec2::DiskLease;
use agentspace_hosts::{DiskFault, DiskWhy, HostKey};
use agentspace_operator_api::{Aws, CallerFailure, Context, Failure, HostPlatform, Remote, Say};
use agentspace_values::disk_speed;

use crate::Seams;
use crate::disks::{Asked, Disk, DiskCause, HostDisks, Instance};
use crate::files::Places;

/// The most disks a host can have (D219 N3).
const MOST_DISKS: usize = 4;

/// What the step reaches the host with. A test gives its own.
pub(crate) struct Tools<'a> {
    pub remote: &'a dyn Remote,
    pub clock: &'a dyn Clock,
    /// The host's platform's rows.
    pub seam: &'a dyn HostPlatform,
    /// Makes the host's operator alias good: [`prepare`] in a real run.
    pub sign: &'a dyn Fn() -> Result<(), Failure>,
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
    /// The leases whose every disk is ready.
    ready: HashSet<String>,
    /// Each lease with a disk that is not, and the names of those.
    unready: Vec<(String, Vec<String>)>,
    /// The names a lease was granted that the host had no disk of, whether or not they could be made.
    granted: Vec<String>,
    faults: Vec<DiskFault>,
    /// Whether a lease that had to be refused could not be.
    not_refused: bool,
}

/// A disk's figures as one lease asks for them, its defaults filled in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Figures {
    gib: i32,
    iops: i32,
    mbps: i32,
}

impl Figures {
    fn most(self, other: Figures) -> Figures {
        Figures {
            gib: self.gib.max(other.gib),
            iops: self.iops.max(other.iops),
            mbps: self.mbps.max(other.mbps),
        }
    }
}

impl Progress {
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

    /// Makes the disks of each lease in `waiting` that this run has not tried, all over one read of the
    /// instance, which MUST be running. A lease that asks for more than the host can have is refused before
    /// anything is made for any of them. Every other one is ready or [`Progress::unready`] after it.
    ///
    /// **Between two disks it has the leases placed that can be** ([`Told::place`]), so that neither one whose
    /// own disks are done nor one that came meanwhile and asks for none waits for the rest. **A lease that was
    /// released by then has no more disks made**, since each is paid for until it is removed. The caller places
    /// again after the last.
    pub(crate) fn make(&mut self, on: &On<'_>, told: &Told<'_>, waiting: &[DiskLease]) {
        let new = waiting
            .iter()
            .filter(|l| self.tried.insert(l.lease_id.clone()))
            .collect::<Vec<_>>();
        let alias = on.key.operator_alias();
        let disks = HostDisks {
            aws: on.aws,
            region: on.region,
            say: on.say,
            clock: on.tools.clock,
            remote: on.tools.remote,
            seam: on.tools.seam,
            key: on.key,
            alias: &alias,
            sign: on.tools.sign,
        };
        let (mut instance, there) = match look(&disks, on.id) {
            Ok(host) => host,
            Err(f) => {
                for name in names_of(&new) {
                    (told.note)("begun", name, None);
                    (told.note)("failed", name, Some(&f.message));
                    self.fault(name, DiskWhy::Failed);
                }
                let all = |l: &DiskLease| l.disks.iter().map(|d| d.name.clone()).collect();
                let unready = new.iter().map(|l| (l.lease_id.clone(), all(l)));
                self.unready.extend(unready);
                return;
            }
        };
        let granted = self.grant(&there, told, new);
        let mut failed: Vec<Vec<String>> = vec![Vec::new(); granted.len()];
        let mut left: Vec<usize> = granted.iter().map(|l| l.disks.len()).collect();
        let mut gone = vec![false; granted.len()];
        let names = names_of(&granted);
        for (at, name) in names.iter().enumerate() {
            for (lease, ok) in self.make_one(&disks, &mut instance, told, name, &granted, &gone) {
                left[lease] -= 1;
                if !ok {
                    failed[lease].push(name.to_string());
                }
                if left[lease] == 0 && failed[lease].is_empty() {
                    self.ready.insert(granted[lease].lease_id.clone());
                }
            }
            if at + 1 < names.len() {
                let waiting = (told.place)(&self.ready);
                for (lease, gone) in granted.iter().zip(&mut gone) {
                    let waits = |l: &DiskLease| l.lease_id == lease.lease_id;
                    *gone = waiting.as_ref().is_some_and(|w| !w.iter().any(waits));
                }
            }
        }
        let unready = granted.iter().zip(failed).filter(|(_, f)| !f.is_empty());
        self.unready
            .extend(unready.map(|(lease, failed)| (lease.lease_id.clone(), failed)));
    }

    /// The leases of `new` that the host has room for, in their order; each other one is refused (D219
    /// N3). A name the host has, or that an earlier lease was granted, takes no more room. **A disk that a
    /// rename was giving a new name has both names** (D219 N5): it is one disk, by whichever it is asked for.
    fn grant<'l>(
        &mut self,
        there: &[Disk],
        told: &Told<'_>,
        new: Vec<&'l DiskLease>,
    ) -> Vec<&'l DiskLease> {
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
            self.granted.extend(more.iter().cloned());
            names.extend(more);
            granted.push(lease);
        }
        granted
    }

    /// Makes the disk `name` as the leases of `granted` that ask for it and are not `gone` need it, and says of
    /// each, by its place there, whether it is ready for it.
    ///
    /// The largest of each figure is asked for in one change. **When AWS will not make that change now, a
    /// lease that asks for less is tried once with its own figures**, so that one the disk serves already is
    /// not kept waiting by another's raise. Any other failure is every lease's.
    fn make_one(
        &mut self,
        disks: &HostDisks<'_>,
        instance: &mut Instance,
        told: &Told<'_>,
        name: &str,
        granted: &[&DiskLease],
        gone: &[bool],
    ) -> Vec<(usize, bool)> {
        let mut ended = Vec::new();
        let mut asks = Vec::new();
        for (lease, disk) in granted
            .iter()
            .enumerate()
            .filter(|(at, _)| !gone[*at])
            .filter_map(|(at, l)| Some((at, l.disks.iter().find(|d| d.name == name)?)))
        {
            match disk_speed(&disks.key.platform, disk.gib, disk.iops, disk.mbps) {
                Ok(speed) => asks.push((
                    lease,
                    Figures {
                        gib: disk.gib,
                        iops: speed.iops,
                        mbps: speed.mbps,
                    },
                )),
                // The lease CLI checked it, so only a record changed by hand is here.
                Err(limit) => {
                    (told.note)("begun", name, None);
                    (told.note)("failed", name, Some(&format!("{limit}.")));
                    self.fault(name, DiskWhy::Failed);
                    ended.push((lease, false));
                }
            }
        }
        let Some(most) = asks.iter().map(|(_, f)| *f).reduce(Figures::most) else {
            return ended;
        };
        let mut tries = vec![(most, self.try_one(disks, instance, told, name, most))];
        let shared = tries[0].1;
        for (lease, figures) in asks {
            let refused = matches!(shared, Err(DiskWhy::Changing | DiskWhy::NoMoreChanges));
            let tried = tries.iter().find(|(of, _)| *of == figures);
            let end = match tried {
                Some((_, end)) => *end,
                None if refused => {
                    let end = self.try_one(disks, instance, told, name, figures);
                    tries.push((figures, end));
                    end
                }
                None => shared,
            };
            ended.push((lease, end.is_ok()));
        }
        ended
    }

    /// One call of [`HostDisks::make_or_raise`], with its two lines.
    fn try_one(
        &mut self,
        disks: &HostDisks<'_>,
        instance: &mut Instance,
        told: &Told<'_>,
        name: &str,
        Figures { gib, iops, mbps }: Figures,
    ) -> Result<(), DiskWhy> {
        (told.note)("begun", name, None);
        let asked = Asked {
            name,
            gib,
            iops: Some(iops),
            mbps: Some(mbps),
        };
        match disks.make_or_raise(instance, &asked) {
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

/// The host's instance, which MUST be running, and its disks.
fn look(disks: &HostDisks<'_>, id: &str) -> Result<(Instance, Vec<Disk>), Failure> {
    let instance = disks.instance(id)?;
    if instance.state != "running" {
        return Err(Failure {
            message: format!(
                "agentspace: Host '{}' is not running, so no disk was changed.",
                disks.key.host_name()
            ),
            caller: CallerFailure::Same,
        });
    }
    let there = disks.read()?;
    Ok((instance, there))
}

/// Every name the leases ask for, once, in their order.
fn names_of<'l>(leases: &[&'l DiskLease]) -> Vec<&'l str> {
    let mut names = Vec::new();
    for disk in leases.iter().flat_map(|l| &l.disks) {
        if !names.contains(&disk.name.as_str()) {
            names.push(disk.name.as_str());
        }
    }
    names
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
