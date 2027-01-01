//! Boot disk recovery before a provisioning run or a manual start (D268 J10).
//!
//! RFC 2119 keywords apply. The caller MUST hold this host's provision.lock.
//! An AWS write MUST NOT rely on a cached instance ID alone.

use std::path::Path;

use agentspace_hosts::HostKey;
use agentspace_operator_api::{Aws, AwsError, Call, Failure, Output};
use serde_json::Value;

use crate::{boot_disk, registry, step_failed};

/// Each lookup names one machine or one stack. Require one complete answer
/// and reject pagination in the same way as the boot disk engine.
pub(crate) struct Lookup<'a>(pub(crate) &'a dyn Aws);

impl Aws for Lookup<'_> {
    fn call(&self, call: &Call<'_>) -> Result<Value, AwsError> {
        let mut args = vec!["--no-paginate"];
        args.extend_from_slice(call.args);
        self.0.call(&Call {
            args: &args,
            ..*call
        })
    }
}

/// A healthy cached machine needs one EC2 read. Filter on the stack as
/// well as the ID so that even a live machine of a sibling host is a miss.
fn present(host: &boot_disk::Host<'_>) -> Result<bool, Failure> {
    let stack = format!(
        "Name=tag:aws:cloudformation:stack-name,Values={}",
        host.stack
    );
    let result = Lookup(host.aws).call(&Call {
        region: host.region,
        service: "ec2",
        operation: "describe-instances",
        args: &["--instance-ids", host.instance, "--filters", &stack],
        output: Output::Json,
    });
    match result {
        Ok(answer) if answer["NextToken"].is_null() => {
            Ok(boot_disk::ready_root(&answer, host.instance))
        }
        Err(AwsError::Failed(e)) if e.contains("(InvalidInstanceID.NotFound)") => Ok(false),
        Err(e @ (AwsError::SignIn | AwsError::CannotRun(_))) => Err(e.into()),
        _ => Err(step_failed(
            "agentspace: The boot disk could not be checked.",
        )),
    }
}

/// Bring back a missing disk, or leave creation of a new host to deploy.
/// A stale ID is replaced only from the host's own stack, even during
/// rollback. Deploy checks for a surviving snapshot before any creation.
pub fn ensure(aws: &dyn Aws, home: &Path, state_dir: &Path, key: &HostKey) -> Result<(), Failure> {
    ensure_for_run(aws, home, state_dir, key).map(|_| ())
}

/// The run logs the time of an actual return. No machine needs no return.
pub(crate) fn ensure_for_run(
    aws: &dyn Aws,
    home: &Path,
    state_dir: &Path,
    key: &HostKey,
) -> Result<boot_disk::Back, Failure> {
    let record = registry::find_keyed(&registry::read(home)?, key)?;
    let cached = record.instance_id.as_deref();
    let mut target = boot_disk::Host {
        aws,
        key,
        region: record.region(),
        stack: &record.stack,
        instance: cached.unwrap_or_default(),
        home,
        state_dir,
        now: agentspace_state::now(),
        // Clock skew is checked only when putting a disk away.
        aws_time: &|_| None,
    };
    boot_disk::begin_return(&target)?;
    if cached.is_some() && present(&target)? {
        boot_disk::finish_return(&target)?;
        return Ok(boot_disk::Back::WasThere);
    }
    let current = boot_disk::instance_id(&Lookup(aws), target.region, target.stack)?;
    let back = if let Some(instance) = &current {
        target.instance = instance;
        boot_disk::bring_back(&target)?
    } else {
        boot_disk::Back::WasThere
    };
    if current.as_deref() != cached {
        registry::set_instance_id_keyed(home, key, current.as_deref())?;
    }
    Ok(back)
}
