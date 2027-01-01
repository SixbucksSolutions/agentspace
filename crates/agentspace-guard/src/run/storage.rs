//! The guard's part of the end of a hold (D265 H5, H13 and H17).
//! RFC 2119 keywords apply. The first read only selects candidates.
//! Every end MUST be decided again under both locks, in apply_hold.

use agentspace_hosts::{Host, Hosts, host_for_keyed, try_run_lock_keyed};
use agentspace_operator_api::{Aws, Failure};
use agentspace_state::{Ends, Record, ends};
use agentspace_sync::disks_end::{self, Caller, apply_hold, is_done};

use super::{Input, Run, failure, is_sign_in};

pub(super) fn check(
    input: &Input,
    registry: &Hosts,
    leases: &[Record],
    aws: &dyn Aws,
    run: &mut Run<'_>,
) -> Result<(), Failure> {
    for (index, host) in registry.hosts.iter().enumerate() {
        let key = host.key();
        if let Ends::Due { end, .. } = ends(leases, &key, input.now)
            && !is_done(&input.ctx.home, &key, end)
            && let Err(error) = carry_out(input, host, aws)
        {
            if is_sign_in(&error) {
                return Err(run.sign_in("disks", error));
            }
            run.host_failed(index, &key.host_name(), "disks", &error.message);
        }
    }
    Ok(())
}

fn carry_out(input: &Input, host: &Host, aws: &dyn Aws) -> Result<(), Failure> {
    let home = &input.ctx.home;
    let key = host.key();
    let Some(_lock) = try_run_lock_keyed(home, &key)
        .map_err(|_| failure("The host's disk lock could not be taken.".into()))?
    else {
        // A run or another end has the lock. The next pass will try again.
        return Ok(());
    };
    let registry = agentspace_hosts::read(home)
        .map_err(|_| failure("The host registry could not be read again.".into()))?;
    if host_for_keyed(&registry, &key) != Some(host) {
        return Ok(());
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
    apply_hold(&target, Caller::Guard).map(|_| ())
}
