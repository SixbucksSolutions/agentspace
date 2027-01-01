//! The guard's part of the end of a hold (D265 H5, H13 and H17).
//! RFC 2119 keywords apply. The first read only selects candidates.
//! Every end MUST be decided again under both locks, in apply_hold.

mod attention;
mod volumes;

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use agentspace_hosts::{Host, Hosts, host_for_keyed, try_run_lock_keyed};
use agentspace_operator_api::{Aws, Failure};
use agentspace_state::{DisplayEnd, Ends, Record, display_end, ends};
use agentspace_sync::disks_end::{self, Caller, apply_hold, is_done};

use super::{Input, Run, failure, is_sign_in};
use attention::{Notices, Word};

const WARN_BEFORE: i64 = 2 * 3600;
const REPORT_AFTER: i64 = 15 * 60;

/// Report an end even if the guard's first AWS read failed. The error
/// itself can contain identifiers, so the warning gives only its cause.
pub(super) fn missed(input: &Input, registry: &Hosts, leases: &[Record], error: &Failure) {
    let why = if is_sign_in(error) {
        "The AWS sign-in expired."
    } else {
        "The guard could not read the machines."
    };
    let Ok(mut log) = Notices::read(*input) else {
        return;
    };
    for host in &registry.hosts {
        let key = host.key();
        if let Ends::Due { end, .. } = ends(leases, &key, input.now)
            && input.now - end >= REPORT_AFTER
            && !is_done(&input.ctx.home, &key, end)
            && let Ok(false) = log.already(&key, Word::Disks, end)
        {
            let _ = log.begin(&key, Word::Disks, end, why);
        }
    }
    // No closing lines from an incomplete pass.
}

pub(super) fn check(
    input: &Input,
    registry: &Hosts,
    leases: &[Record],
    aws: &dyn Aws,
    run: &mut Run<'_>,
) -> Result<(), Failure> {
    // A warning failure never holds up an end.
    let mut blocked = BTreeMap::new();
    for (index, host) in registry.hosts.iter().enumerate() {
        let key = host.key();
        let Ends::Due { end, .. } = ends(leases, &key, input.now) else {
            continue;
        };
        if is_done(&input.ctx.home, &key, end) {
            continue;
        }
        let why = match carry_out(input, host, aws) {
            Ok(None) => continue,
            Ok(Some(why)) => why,
            Err(error) => {
                if is_sign_in(&error) {
                    missed(input, registry, leases, &error);
                    return Err(run.sign_in("disks", error));
                }
                run.host_failed(index, &key.host_name(), "disks", &error.message);
                error.message
            }
        };
        if input.now - end >= REPORT_AFTER {
            blocked.insert(index, (end, why));
        }
    }
    notices(input, registry, leases, aws, run, &blocked).map_err(|error| run.ends("disks", error))
}

fn log_error(_: io::Error) -> Failure {
    failure("The disk notices in attention.log could not be read or written.".into())
}

fn notices(
    input: &Input,
    registry: &Hosts,
    leases: &[Record],
    aws: &dyn Aws,
    run: &mut Run<'_>,
    blocked: &BTreeMap<usize, (i64, String)>,
) -> Result<(), Failure> {
    let mut log = Notices::read(*input).map_err(log_error)?;
    let mut regions = BTreeMap::<_, Vec<_>>::new();
    for (index, host) in registry.hosts.iter().enumerate() {
        let key = host.key();
        if let Some((end, why)) = blocked.get(&index) {
            if !log.already(&key, Word::Disks, *end).map_err(log_error)? {
                log.begin(&key, Word::Disks, *end, why).map_err(log_error)?;
            }
            continue;
        }
        match display_end(leases, &key, input.now) {
            DisplayEnd::Unknown => log.uncertain(&key),
            DisplayEnd::At { end, keep }
                if end > input.now
                    && end - input.now <= WARN_BEFORE
                    && !log.already(&key, Word::Ending, end).map_err(log_error)? =>
            {
                regions
                    .entry(host.region())
                    .or_default()
                    .push((index, key, end, keep));
            }
            _ => {}
        }
    }
    // A notice for an end that moved or passed closes even if the next
    // inventory fails. A failed inventory is tried again at the next pass.
    for (region, hosts) in regions {
        let projects: BTreeSet<_> = hosts
            .iter()
            .map(|(_, key, _, _)| key.project.as_str())
            .collect();
        let inventory = match volumes::read(aws, region, &projects) {
            Ok(disks) => disks,
            Err(error) if is_sign_in(&error) => return Err(error),
            Err(error) => {
                for (index, key, _, _) in hosts {
                    run.host_failed(index, &key.host_name(), "disks", &error.message);
                }
                continue;
            }
        };
        for (_, key, end, keep) in hosts {
            if let Some(names) = inventory.get(&key.host_name()) {
                let disks = names
                    .iter()
                    .map(|name| {
                        if keep.contains(name) {
                            format!("{name} (kept)")
                        } else {
                            name.clone()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                let why = format!(
                    "The hold on data disks {disks} ends at {}.",
                    super::stop_time(end)
                );
                log.begin(&key, Word::Ending, end, &why)
                    .map_err(log_error)?;
            }
        }
    }
    log.finish().map_err(log_error)
}

/// Only the engine's fixed messages and our own fixed reasons can reach
/// attention.log. No raw AWS reply, file contents or error text is used.
fn carry_out(input: &Input, host: &Host, aws: &dyn Aws) -> Result<Option<String>, Failure> {
    let home = &input.ctx.home;
    let key = host.key();
    let Some(_lock) = try_run_lock_keyed(home, &key)
        .map_err(|_| failure("The host's provision.lock could not be taken.".into()))?
    else {
        return Ok(Some("The host's provision.lock is busy.".into()));
    };
    let registry = agentspace_hosts::read(home)
        .map_err(|_| failure("The host registry could not be read again.".into()))?;
    if host_for_keyed(&registry, &key) != Some(host) {
        return Ok(Some("The host record changed.".into()));
    }
    let target = disks_end::Host {
        aws,
        key: &key,
        region: host.region(),
        stack: &host.stack,
        home,
        state_dir: input.state_dir,
        now: input.now,
        aws_time: &|region| disks_end::ec2_time(region, &input.ctx.system_root),
    };
    let outcome = apply_hold(&target, Caller::Guard).map_err(|error| {
        // A failure to store the report can include the system's error.
        if is_sign_in(&error) || error.message.starts_with("Nothing was ended: ") {
            error
        } else {
            failure("The disk end could not be recorded.".into())
        }
    })?;
    Ok((outcome.report["state"] == "waiting").then(|| {
        outcome.report["why"]
            .as_str()
            .unwrap_or("The end is waiting.")
            .to_string()
    }))
}
