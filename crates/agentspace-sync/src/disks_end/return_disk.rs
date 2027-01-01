//! A kept data disk returns on the next hold (D265 H8).
use agentspace_driver_ec2::limits::kept;
use agentspace_operator_api::Failure;

use crate::disks::{Asked, Disk, HostDisks, Instance};

/// The caller MUST hold the run lock (RFC 2119). A put-away disk
/// reserves its name even if its return is interrupted.
pub fn bring_back(
    disks: &HostDisks<'_>,
    _instance: &mut Instance,
    _asked: &[Asked<'_>],
) -> Result<Vec<Disk>, Failure> {
    let saved = kept::read(disks.aws, disks.region, disks.key)?;
    if !saved.is_empty() {
        return Err(crate::step_failed(
            "agentspace: A kept disk needs to be restored.",
        ));
    }
    disks.read()
}
