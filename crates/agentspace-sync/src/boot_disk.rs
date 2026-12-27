//! A full run's `boot-disk` step (docs/operator.md, provision; D222 V1 to V3): the speed of a host's boot
//! disk, raised from AWS's own default by the volume's own change.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **It fails nothing:** whatever keeps the disk from its speed is one line in the run's log and one
//!   warning, and the run goes on. The next full run tries again.
//! - **It MUST NOT lower a figure, change the volume's size or change its type.**
//! - **It MUST NOT ask for a change that is made already or under way**, since AWS takes four changes of a
//!   volume in 24 hours and can show the old figures for a while after it took one.

use agentspace_hosts::HostKey;
use agentspace_operator_api::{Aws, Call, CallerFailure, Failure, Output, Say};
use serde_json::Value;

use crate::disks::{is_volume_id, last_change_of, unexpected};
use crate::provision::{log_reason, shown_host};

/// The device name of the boot disk in both systems' templates.
const ROOT_DEVICE: &str = "/dev/sda1";
const DESCRIBE_VOLUMES: &str = "ec2 describe-volumes";

/// What a boot disk is given, as far as its size allows (D222 V2).
const IOPS: i64 = 16_000;
const MBPS: i64 = 1_000;
/// gp3's own IOPS, which every size has.
const LEAST_IOPS: i64 = 3_000;
/// AWS's most IOPS for each GiB, and the IOPS each MiB/s needs.
const IOPS_PER_GIB: i64 = 500;
const IOPS_PER_MBPS: i64 = 4;

/// The IOPS and the MiB/s of a volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Speed {
    iops: i64,
    mbps: i64,
}

impl Speed {
    /// What a boot disk of `gib` GiB is given.
    fn for_size(gib: i64) -> Speed {
        let iops = gib.saturating_mul(IOPS_PER_GIB).clamp(LEAST_IOPS, IOPS);
        Speed {
            iops,
            mbps: MBPS.min(iops / IOPS_PER_MBPS),
        }
    }

    fn holds(self, target: Speed) -> bool {
        self.iops >= target.iops && self.mbps >= target.mbps
    }
}

/// Writes one `boot-disk` line in the run's log: its outcome, its fields and its reason.
pub(crate) type Note<'a> = &'a dyn Fn(&str, Option<&str>, Option<&str>);

/// The step, for the host `key` whose instance is `id`. A disk that has its speed, or is being given it, gets no line.
pub(crate) fn give_speed(
    aws: &dyn Aws,
    region: &str,
    key: &HostKey,
    id: &str,
    say: &dyn Say,
    note: Note<'_>,
) {
    match raise(aws, region, id) {
        Ok(None) => {}
        Ok(Some(Speed { iops, mbps })) => {
            note("raised", Some(&format!("iops={iops} mbps={mbps}")), None);
        }
        Err(f) => {
            note("failed", None, Some(&f.message));
            say.warning(&format!(
                "agentspace: The boot disk of '{}' was not given its speed: {}; the next full run tries again.",
                shown_host(key),
                log_reason(&f.message).trim_end_matches('.')
            ));
        }
    }
}

fn failure(message: &str) -> Failure {
    Failure {
        message: format!("agentspace: {message}"),
        caller: CallerFailure::CouldNotReach,
    }
}

/// Asks AWS for the disk's speed, and gives what was asked for, or `None` when nothing had to be.
fn raise(aws: &dyn Aws, region: &str, id: &str) -> Result<Option<Speed>, Failure> {
    let of_instance = format!("Name=attachment.instance-id,Values={id}");
    let at_root = format!("Name=attachment.device,Values={ROOT_DEVICE}");
    let answer = aws.call(&Call {
        region,
        service: "ec2",
        operation: "describe-volumes",
        args: &["--filters", &of_instance, &at_root],
        output: Output::Json,
    })?;
    let volumes = answer
        .get("Volumes")
        .and_then(Value::as_array)
        .ok_or_else(|| unexpected(DESCRIBE_VOLUMES, "Volumes"))?;
    let [volume] = volumes.as_slice() else {
        return Err(failure(&format!(
            "The host has {} boot disks in AWS's answer, not one.",
            volumes.len()
        )));
    };
    let missing = |member: &str| unexpected(DESCRIBE_VOLUMES, &format!("Volumes[0].{member}"));
    let text = |member: &str| volume.get(member).and_then(Value::as_str);
    let number = |member: &str| {
        let number = volume.get(member).and_then(Value::as_i64);
        number.ok_or_else(|| missing(member))
    };
    let volume_id = text("VolumeId")
        .filter(|id| is_volume_id(id))
        .ok_or_else(|| missing("VolumeId"))?;
    let kind = text("VolumeType").ok_or_else(|| missing("VolumeType"))?;
    if kind != "gp3" {
        return Err(failure(&format!("It is a {kind} volume, not gp3.")));
    }
    let target = Speed::for_size(number("Size")?);
    let has = Speed {
        iops: number("Iops")?,
        mbps: number("Throughput")?,
    };
    if has.holds(target) {
        return Ok(None);
    }
    let last = last_change_of(aws, region, volume_id)?;
    let given = last
        .filter(|last| last.state != "failed")
        .map(|last| Speed {
            iops: last.iops,
            mbps: last.mbps,
        });
    if given.is_some_and(|given| given.holds(target)) {
        return Ok(None);
    }
    // What the last change gave counts as what it has, since AWS can show less for a while.
    let given = given.unwrap_or(has);
    let to = Speed {
        iops: has.iops.max(given.iops).max(target.iops),
        mbps: has.mbps.max(given.mbps).max(target.mbps),
    };
    aws.call(&Call {
        region,
        service: "ec2",
        operation: "modify-volume",
        args: &[
            "--volume-id",
            volume_id,
            "--iops",
            &to.iops.to_string(),
            "--throughput",
            &to.mbps.to_string(),
        ],
        output: Output::Checked,
    })?;
    Ok(Some(to))
}

#[cfg(test)]
#[path = "boot_disk_tests.rs"]
mod tests;
