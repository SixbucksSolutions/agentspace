//! What `status -All` reads of a region's hosts, all at once (operator.md, Every host at once: -All,
//! "What `status -All` reads of a region"; D191 I1 to I3).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! **A region is read once, whole, when the report reaches its first host that needs AWS, and by at
//! most four calls**, however many hosts it holds: [`read`]'s one `instances_by_id`, one
//! `volumes_by_id` and one `instance_information_by_id`. A stopped host
//! without a root adds one regional read of boot snapshots (D268 J17). Beside them is only the stack's read of a
//! `ready` record that holds no instance ID. Every other region is read when its own first host is
//! reached, so a region's failed call costs that region's hosts alone.
//!
//! Each host's result is kept until the report reaches it: a sound [`Reading`], or the [`Failure`]
//! its part prints there. What each answer's element must hold is the same as for one host, by the
//! same functions (commands.rs).

use std::collections::BTreeMap;

use agentspace_box::{instance_information_by_id, instances_by_id, volumes_by_id};
use agentspace_operator_api::{CallerFailure, Failure, SIGN_IN_MESSAGE};

use super::{Described, HostRef, Parts, Reading, instance_id, is_online, needs_aws, size_of};

/// A host, by its index in the registry, and what its part has come to: a sound reading so far, or
/// the failure it prints.
type HostResult = (usize, Result<Reading, Failure>);

/// The hosts of the regions read so far whose place in the report is still to come.
#[derive(Default)]
pub(super) struct Readings(BTreeMap<usize, Result<Reading, Failure>>);

impl Readings {
    /// The result of `hosts[at]`, a host that [`needs_aws`], reading its region first when nothing
    /// has yet. An expired sign-in while reading is returned in its place, and ends the command.
    pub(super) fn take(
        &mut self,
        parts: &Parts,
        hosts: &[HostRef],
        at: usize,
    ) -> Result<Reading, Failure> {
        if !self.0.contains_key(&at) {
            self.0.extend(read(parts, hosts, &hosts[at].region)?);
        }
        #[expect(
            clippy::expect_used,
            reason = "The read above gives a result to every host of the region that needs AWS, and this is one"
        )]
        self.0
            .remove(&at)
            .expect("A region's read holds each of its hosts that needs AWS")
    }
}

/// Reads every host of `region` that needs AWS, in the registry's order, and gives each its result.
///
/// **It fails only for an expired sign-in, and makes no call after one** (#0034). Any other failed
/// call is given to each host that needed it, and a host that has failed is in no later call.
fn read(parts: &Parts, hosts: &[HostRef], region: &str) -> Result<Vec<HostResult>, Failure> {
    let mut ids = Vec::new();
    for (at, host) in hosts.iter().enumerate() {
        if host.region == region && needs_aws(host) {
            ids.push((at, unless_signed_out(instance_id(parts, host))?));
        }
    }

    let asked: Vec<&str> = ids
        .iter()
        .filter_map(|(_, id)| id.as_deref().ok())
        .collect();
    let instances = unless_signed_out(instances_by_id(parts.aws, region, &asked))?;
    let mut readings: Vec<HostResult> = ids
        .into_iter()
        .map(|(at, id)| {
            let reading = id.and_then(|id| {
                let element = answered(&instances)?
                    .get(&id)
                    .ok_or_else(|| not_found(&id))?;
                Ok(Reading {
                    instance: Described::of(element, true)?,
                    id,
                    volume_size: None,
                    away: None,
                    online: None,
                })
            });
            (at, reading)
        })
        .collect();

    let asked = asked_about(&readings, |host| host.instance.volume_id.as_deref());
    let volumes = unless_signed_out(volumes_by_id(parts.aws, region, &asked))?;
    go_on(&mut readings, |host| {
        if let Some(volume_id) = &host.instance.volume_id {
            host.volume_size = Some(size_of(answered(&volumes)?.get(volume_id))?);
        }
        Ok(())
    });

    let asked = asked_about(&readings, |host| {
        host.instance.is_running().then_some(host.id.as_str())
    });
    let agents = unless_signed_out(instance_information_by_id(parts.aws, region, &asked))?;
    go_on(&mut readings, |host| {
        if host.instance.is_running() {
            // An instance in no element is one Session Manager does not know yet, not a failure.
            host.online = Some(match answered(&agents)?.get(&host.id) {
                Some(element) => is_online(element)?,
                None => false,
            });
        }
        Ok(())
    });
    if readings
        .iter()
        .any(|(_, result)| result.as_ref().is_ok_and(|r| r.instance.needs_snapshot()))
    {
        let snapshots = unless_signed_out(agentspace_sync::boot_disk::regional(parts.aws, region))?;
        for (at, result) in &mut readings {
            if let Ok(reading) = result
                && reading.instance.needs_snapshot()
                && let Err(error) = answered(&snapshots)
                    .and_then(|items| reading.record_snapshot(parts, &hosts[*at], items))
            {
                *result = Err(error);
            }
        }
    }
    Ok(readings)
}

/// A step's result, kept for the hosts it is about, unless it is an expired sign-in, which ends the
/// command: every later call would fail the same way.
fn unless_signed_out<T>(result: Result<T, Failure>) -> Result<Result<T, Failure>, Failure> {
    match result {
        Err(failure) if failure.message == SIGN_IN_MESSAGE => Err(failure),
        kept => Ok(kept),
    }
}

/// A call's answer, or its failure as one host's own.
fn answered<T>(answer: &Result<T, Failure>) -> Result<&T, Failure> {
    answer.as_ref().map_err(Failure::clone)
}

/// The IDs the next call names: `id` of each host still sound, where it has one.
fn asked_about(readings: &[HostResult], id: impl Fn(&Reading) -> Option<&str>) -> Vec<&str> {
    readings
        .iter()
        .filter_map(|(_, reading)| id(reading.as_ref().ok()?))
        .collect()
}

/// Takes each host still sound a `step` further. A failed step is that host's result from then on.
fn go_on(readings: &mut [HostResult], step: impl Fn(&mut Reading) -> Result<(), Failure>) {
    for (_, reading) in readings {
        if let Ok(host) = reading
            && let Err(failure) = step(host)
        {
            *reading = Err(failure);
        }
    }
}

/// `agentspace: Instance <id> was not found.`: EC2's answer about the region's instances holds no
/// element with the host's ID (operator.md, Messages).
fn not_found(id: &str) -> Failure {
    Failure {
        message: format!("agentspace: Instance {id} was not found."),
        caller: CallerFailure::CouldNotReach,
    }
}
