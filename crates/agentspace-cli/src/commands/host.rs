//! Naming a lease's host on the command line (D259 H1 to H3 and H5).

use std::ffi::OsStr;

use agentspace_hosts::{Hosts, lease_key};
use agentspace_state::{Record, is_live};
use agentspace_values::HostKey;

use super::support::{Paths, paths};
use crate::{ErrorCode, LeaseError, World};

/// A missing file means no hosts. A failed read, or no home, tells us
/// nothing. Neither the help for a missing flag nor the first line guesses.
pub(super) fn registry(paths: &Paths) -> Option<Hosts> {
    agentspace_hosts::read(paths.home()?).ok()
}

/// Names sorted by hostname, with a final "and" and no Oxford comma.
fn listing(registry: &Hosts, project: &str) -> String {
    let mut names: Vec<_> = registry
        .hosts
        .iter()
        .filter(|h| h.project == project)
        .map(|h| format!("{} ({})", h.hostname(), h.platform()))
        .collect();
    names.sort_unstable();
    let hosts = match names.as_slice() {
        [] => "no host yet".to_owned(),
        [only] => only.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    format!(" {project} has {hosts}.")
}

/// The missing `--host` usage error comes before value checks. Only a
/// well-formed project can be looked up or quoted in a line to run.
pub(crate) fn missing_host(world: &World<'_>, given: &OsStr) -> String {
    let project = given
        .to_str()
        .and_then(|s| agentspace_values::project(s).ok());
    let names = project
        .as_deref()
        .and_then(|name| registry(&paths(world).ok()?).map(|hosts| listing(&hosts, name)))
        .unwrap_or_default();
    let project = project.as_deref().unwrap_or("<project>");
    format!(
        "No lease was made: name its host with --host, by what the host is for.{names} \
         As in: agentspace lease create --project {project} --host architect --platform linux/arm64 --size m"
    )
}

/// A host exists under its name even when this request gives the wrong
/// platform. The conflict itself is reported after the first line.
pub(super) fn description(registry: Option<&Hosts>, key: &HostKey) -> String {
    let Some(registry) = registry else {
        return String::new();
    };
    let status = if registry
        .hosts
        .iter()
        .any(|h| h.project == key.project && h.hostname() == key.host)
    {
        "there already"
    } else {
        "new, and is made for this lease"
    };
    format!(" Host {} of {} is {status}.", key.host, key.project)
}

/// A name already in use on another platform or taken on Tailscale.
pub(super) fn invalid(message: String) -> LeaseError {
    LeaseError {
        code: ErrorCode::InvalidValue,
        message,
        field: Some("host".to_owned()),
        lease_id: None,
        state: None,
    }
}

/// A live lease reserves its name even without a registry record. The caller
/// holds the lease lock, including for a plan that never goes to the driver.
pub(super) fn check_live(leases: &[Record], now: i64, key: &HostKey) -> Result<(), LeaseError> {
    for lease in leases {
        if lease.project == key.project
            && lease.platform != key.platform
            && is_live(lease, now)
            && lease_key(lease).host == key.host
        {
            return Err(invalid(format!(
                "A live lease on host '{}' of project '{}' uses platform '{}', not '{}'.",
                key.host, key.project, lease.platform, key.platform
            )));
        }
    }
    Ok(())
}
