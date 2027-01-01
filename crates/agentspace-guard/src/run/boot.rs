//! The guard's boot work (D268 J4, J5, J8, J15 and J16).
//! RFC 2119 keywords apply. Selection uses the regional reads. A change
//! MUST use the engine under provision.lock, after a fresh lease read.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::time::Duration;

use agentspace_box::Clock;
use agentspace_hosts::{Host, Hosts, host_for_keyed, lease_on_host, try_run_lock_keyed};
use agentspace_operator_api::{Aws, Failure};
use agentspace_state::{Record, is_live, parse_time, write_atomically};
use agentspace_sync::boot_disk::{self, Observation, Step};

use super::{Input, Run, boot_attention, failure, is_sign_in};

// Leave room in the five-minute interval for a detach already under way
// (up to a minute of polling) and for its AWS calls. No step is interrupted.
const START_BEFORE: Duration = Duration::from_secs(180);
const IDLE: Step = Step::Nothing("No boot disk action is due.");
const LIVE: &str = "The host has a live lease.";
const SNAPSHOTS: &str = "The boot snapshots could not be verified.";

pub(super) struct Pass<'a> {
    input: &'a Input<'a>,
    aws: &'a dyn Aws,
    clock: &'a dyn Clock,
    started: Duration,
    aws_time: &'a dyn Fn(&str) -> Option<i64>,
    times: RefCell<BTreeMap<String, Option<i64>>>,
}

impl<'a> Pass<'a> {
    pub(super) fn new(
        input: &'a Input<'a>,
        aws: &'a dyn Aws,
        clock: &'a dyn Clock,
        aws_time: &'a dyn Fn(&str) -> Option<i64>,
    ) -> Self {
        Self {
            input,
            aws,
            clock,
            started: clock.now(),
            aws_time,
            times: RefCell::default(),
        }
    }

    // Like the laptop time, the independent clock is read once per
    // pass and region. A failed read holds the entire region.
    fn time(&self, region: &str) -> Option<i64> {
        *self
            .times
            .borrow_mut()
            .entry(region.to_string())
            .or_insert_with(|| (self.aws_time)(region))
    }

    pub(super) fn check(
        &self,
        registry: &Hosts,
        leases: &[Record],
        observed: &BTreeMap<usize, Option<Observation>>,
        run: &mut Run<'_>,
    ) -> Result<(), Failure> {
        let input = self.input;
        boot_attention::retired(input, registry)?;
        // Only an interrupted round writes a cursor. It is a hint about
        // order, never the identity or eligibility of a host.
        let cursor = input.state_dir.join("boot-cursor");
        let first = std::fs::read_to_string(&cursor)
            .ok()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(0);
        let mut inventories = BTreeMap::new();
        for (&index, machine) in observed.range(first..).chain(observed.range(..first)) {
            if self.clock.now().saturating_sub(self.started) >= START_BEFORE {
                write_atomically(&cursor, index.to_string().as_bytes()).map_err(|_| {
                    failure("The boot disk pass could not record its place.".into())
                })?;
                break;
            }
            let host = &registry.hosts[index];
            let key = host.key();
            let live = leases
                .iter()
                .any(|r| lease_on_host(r, &key) && is_live(r, input.now));
            let Some(machine) = machine else {
                let step = if live {
                    IDLE
                } else {
                    Step::Waiting("The stopped machine's boot disk could not be verified.")
                };
                boot_attention::report(input, &key, step)?;
                continue;
            };
            let put = machine.stopped() && !live;
            // A regional snapshot listing is only a filter for J15. A host
            // with no attached root cannot need cleanup, even when away.
            let cleanup = if let Some(at) = host.last_success_at.as_deref().and_then(parse_time)
                && at <= input.now
                && let Some(launch) = machine.cleanup_launch(at)
            {
                let inventory = inventories
                    .entry(host.region())
                    .or_insert_with(|| boot_disk::regional(self.aws, host.region()));
                match inventory {
                    Err(error) if is_sign_in(error) => return Err(error.clone()),
                    Err(_) => Err(SNAPSHOTS),
                    Ok(by_host) => match by_host.get(&key.host_name()) {
                        Some(Err(_)) => Err(SNAPSHOTS),
                        Some(Ok(items))
                            if items.iter().any(|s| {
                                s.machine == machine.instance()
                                    && s.state == "completed"
                                    && s.started < launch
                            }) =>
                        {
                            Ok(Some(at))
                        }
                        _ => Ok(None),
                    },
                }
            } else {
                Ok(None)
            };
            let step = if put || cleanup != Ok(None) {
                self.step(host, machine, put, cleanup)
            } else {
                IDLE
            };
            if let Step::Held(reason) = step {
                run.host_failed(index, &key.host_name(), "boot-disk", reason);
            }
            boot_attention::report(input, &key, step)?;
        }
        Ok(())
    }

    fn step(
        &self,
        host: &Host,
        machine: &Observation,
        put: bool,
        cleanup: Result<Option<i64>, &'static str>,
    ) -> Step {
        let input = self.input;
        let home = &input.ctx.home;
        let key = host.key();
        let _lock = match try_run_lock_keyed(home, &key) {
            Ok(Some(lock)) => lock,
            Ok(None) => return Step::Waiting("The host's provision.lock is busy."),
            Err(_) => return Step::Held("The host's provision.lock could not be taken."),
        };
        let Ok(registry) = agentspace_hosts::read(home) else {
            return Step::Held("The host registry could not be read again.");
        };
        if host_for_keyed(&registry, &key) != Some(host) || host.stack != key.stack_name() {
            return Step::Waiting("The host record changed.");
        }
        let now =
            match boot_disk::check_leases(home, input.state_dir, &key, false, put, || input.now) {
                Ok(Some(now)) => now,
                Ok(None) => return Step::Waiting("The data disk end is not complete."),
                Err(LIVE) => return IDLE,
                Err(why) => return Step::Held(why),
            };
        let target = boot_disk::Host {
            aws: self.aws,
            key: &key,
            region: host.region(),
            stack: &host.stack,
            instance: machine.instance(),
            home,
            state_dir: input.state_dir,
            now,
            aws_time: &|region| self.time(region),
        };
        if put {
            let attempt = host.last_attempt_at.as_deref().and_then(parse_time);
            match machine.due(&target, attempt) {
                Ok(true) => return boot_disk::put_away(&target, false),
                Ok(false) => {}
                Err(why) => return Step::Held(why),
            }
        }
        // A successful run can leave a redundant snapshot while its
        // lease is still in use. J15 never detaches a disk.
        match cleanup {
            Err(why) => Step::Held(why),
            Ok(Some(at)) if boot_disk::cleanup(&target, at).is_err() => Step::Held(SNAPSHOTS),
            _ => IDLE,
        }
    }
}
