//! The lease and project commands (lease-api.md, Commands; driver.md,
//! Ordering and concurrency; docs/state.md, The lease state file and The lease state lock).
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The world's `var` MUST be the only way these commands read the environment**, and nothing
//!   here calls `std::env` (the architect's conditions on the seam, 2026-11-19).
//! - **`create`, `renew`, `release` and `touch` take the lease state lock before the decisive read of the
//!   records, and hold it until the outcome is recorded. `get` and `list` MUST NOT take it.**
//!   Release observes the host's disks before the lock (D265 H6).
//! - **`touch` and `renew` MUST free it before they reach the lease's host over ssh**, which they do
//!   once, under a bound, and whose failure is a warning and fails neither (`reach.rs`).
//! - **Each command checks its values in its table's order, after the parser's usage errors, and
//!   reports errors in lease-api.md's order** (Exit codes and errors): the values, then the no-home
//!   failure of the state folder, then `unknown_project`, then `sign_in_expired`, then the records,
//!   then `not_found`, then `invalid_state`, then any other `internal`.
//! - **`create` checks that its project is known before it checks the sign-in**, and no other lease command
//!   does (`known_project.rs`; D191 U1).
//! - **`create`, `renew`, `touch` and a `--wait` check the caller's sign-in before they take the lock
//!   or read the records**, and no other command does (`sign_in.rs`; D187, D188).
//! - **`project create` shares none of the lease records' rules**: it takes the host registry lock and
//!   not theirs, asks no driver and checks no sign-in (`project.rs`; D191 P1 to P7).
//! - **Every document is checked against its output schema before it is printed**, and before the
//!   change it reports is made where the document is known first.

mod board;
mod copy;
mod create;
mod disk_notice;
mod host;
mod known_project;
mod plan;
mod project;
mod project_disks;
mod project_limits;
mod project_show;
mod reach;
mod release;
mod release_disks;
mod renew;
mod resize;
mod show;
mod sign_in;
mod support;
mod touch;

#[cfg(test)]
mod tests;

use agentspace_driver_api::Driver;
use serde_json::Value;

use crate::{LeaseError, ParsedCommand, Sub, World};

pub(crate) use host::missing_host;
pub use project::{Installed, TokenStep};
#[cfg(test)]
pub(crate) use tests::project::NoTokenStep;
#[cfg(test)]
pub(crate) use tests::talk_stand_in::TalkStandIn;

/// The drivers this build has: the EC2 driver, the one v0 driver (docs/driver.md, The EC2 driver;
/// D38). It was empty in E0.05-T03-S02, and E0.05-T04-S01 registers the EC2 driver.
pub fn drivers() -> Vec<Box<dyn Driver>> {
    vec![Box::new(agentspace_driver_ec2::Ec2Driver::new())]
}

/// Runs a parsed command line in `world` and returns the document to print.
pub fn run(cmd: ParsedCommand, world: &World<'_>) -> Result<Value, LeaseError> {
    match cmd.sub {
        Sub::Create => create::create(&cmd, world),
        Sub::Get => show::get(&cmd, world),
        Sub::Renew => renew::renew(&cmd, world),
        Sub::Release => release::release(&cmd, world),
        Sub::Resize => resize::resize(&cmd, world),
        Sub::List => show::list(&cmd, world),
        Sub::Touch => touch::touch(&cmd, world),
        Sub::ProjectCreate => project::create(&cmd, world),
        Sub::ProjectLimits => project_limits::limits(&cmd, world),
        Sub::ProjectDisks => project_disks::disks(&cmd, world),
        Sub::ProjectShow => project_show::show(&cmd, world),

        Sub::CopyMake | Sub::CopyList | Sub::CopyDelete => {
            let kind = match cmd.sub {
                Sub::CopyMake => agentspace_state::OutputKind::CopyMake,
                Sub::CopyDelete => agentspace_state::OutputKind::CopyDelete,
                _ => agentspace_state::OutputKind::CopyList,
            };
            support::checked(copy::run(&cmd, world)?, kind, cmd.sub)
        }
    }
}

/// Only the local limit check needs the registry lock. The project's copy lock protects the count.
fn copy_limit(world: &World<'_>, project: &str, count: usize) -> Result<(), LeaseError> {
    let paths = support::paths(world)?;
    let sub = Sub::CopyMake;
    let _held = agentspace_hosts::lock(support::home_dir(&paths, sub)?)
        .map_err(|_| support::failed(sub, "The host records could not be locked."))?;
    let refusal = agentspace_driver_ec2::limits::check_copy(
        support::home_dir(&paths, sub)?,
        support::state_dir(&paths, sub)?,
        project,
        count.saturating_add(1),
    )
    .map_err(|e| support::failed(sub, &e.message))?;
    if let Some(message) = refusal {
        return Err(LeaseError {
            code: crate::ErrorCode::OverLimit,
            message,
            field: None,
            lease_id: None,
            state: None,
        });
    }
    Ok(())
}
