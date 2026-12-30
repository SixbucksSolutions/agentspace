//! The project check (lease-api.md, The project check; driver.md, check_project; D191 U1 to U4;
//! E1.13-T01-S07, #0515).
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **`create` MUST make it once its values are checked and its state folder is found, and before its
//!   sign-in check, the lease state lock and the records** (architect, 2026-12-23, for v1.13-T01, pin
//!   N4). So a create that fails it has written nothing, called nothing outside this computer and
//!   waited for no other command.
//! - **No other command makes it.**
//! - **Only an answer that the project is unknown fails the command.** Every other one changes nothing
//!   and says nothing: place decides, and MAY itself answer that it does not know the project.
//! - **Every `unknown_project` MUST be [`failure`]'s**, the check's and place's alike (pin N2).

use std::panic::{AssertUnwindSafe, catch_unwind};

use agentspace_driver_api::ProjectCheck;

use super::support::Paths;
use crate::{ErrorCode, LeaseError, World};

/// Asks the driver that would place the lease whether it knows `project` for a lease on `platform`,
/// both normalized, and fails with `unknown_project` when it does not. With no driver there is no
/// check. A panic in it is an answer like any other that is not sure: it MUST NOT fail the command.
pub fn check(
    world: &World<'_>,
    paths: &Paths,
    project: &str,
    platform: &str,
    host: Option<&str>,
) -> Result<(), LeaseError> {
    let Some(driver) = world.drivers.first() else {
        return Ok(());
    };
    let answer = catch_unwind(AssertUnwindSafe(|| {
        driver.check_project(paths.home(), project, platform, host)
    }));
    match answer {
        Ok(ProjectCheck::Unknown) => Err(failure(project)),
        Ok(ProjectCheck::Known | ProjectCheck::Unsure) | Err(_) => Ok(()),
    }
}

/// The `unknown_project` failure, worded exactly as lease-api.md's Messages row is (D191 U1), for the
/// normalized `project`. It carries its code, its message and its field alone.
pub fn failure(project: &str) -> LeaseError {
    LeaseError {
        code: ErrorCode::UnknownProject,
        message: format!(
            "Project '{project}' is not known to agentspace. No lease was made. Check the name, or \
             create the project with 'agentspace project create {project}', then run this command \
             again."
        ),
        field: Some("project".to_owned()),
        lease_id: None,
        state: None,
    }
}
