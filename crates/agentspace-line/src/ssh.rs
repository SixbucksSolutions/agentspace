//! An ssh destination comes from the caller's own ready leases (D261 G6, D262 P4).

use agentspace_alias::alias_name;
use agentspace_state::{Record, is_live};
use agentspace_values::HostKey;
use std::path::Path;
use std::process::Command;

pub(super) fn command(
    state_dir: &Path,
    ssh: &Path,
    project: &str,
    hostname: &str,
    command: &str,
) -> Result<Command, Vec<u8>> {
    let missing = || {
        let message = format!("No host named '{hostname}' of {project} has a ready lease.");
        let mut bytes = serde_json::json!({"code":"not_found", "message":message})
            .to_string()
            .into_bytes();
        bytes.push(b'\n');
        bytes
    };
    let state = agentspace_state::read(state_dir).map_err(|_| missing())?;
    let alias = destination(&state.leases, project, hostname, agentspace_state::now())
        .ok_or_else(missing)?;
    let mut child = Command::new(ssh);
    // ssh can still read options after the destination. End option processing
    // before either argument, even for a remote command beginning with "-o".
    child.args(["-T", "-o", "ClearAllForwardings=yes", "--", alias, command]);
    Ok(child)
}

fn destination<'a>(
    leases: &'a [Record],
    project: &str,
    hostname: &str,
    now: i64,
) -> Option<&'a str> {
    let ready = |lease: &&Record| lease.state == "ready" && is_live(lease, now);
    let target = leases.iter().filter(ready).find(|lease| {
        lease.project == project
            && lease
                .host
                .as_deref()
                .unwrap_or_else(|| agentspace_values::default_host(&lease.platform))
                == hostname
    })?;
    unambiguous(leases, target, now).then_some(target.ssh.as_ref()?.host_alias.as_str())
}

/// The holder and an outbound ssh both go through the same proxy. A ready
/// alias MUST point to the intended host whichever matching lease comes first.
pub fn unambiguous(leases: &[Record], target: &Record, now: i64) -> bool {
    let Some(ssh) = &target.ssh else { return false };
    let alias = &ssh.host_alias;
    let project = &target.project;
    let ready = |lease: &&Record| lease.state == "ready" && is_live(lease, now);
    // The proxy also recognizes an alias computed from the ID. Refuse an ambiguous
    // destination even if the state file is structurally valid.
    let key = HostKey::from_parts(project, &target.platform, target.host.as_deref());
    *alias == alias_name(project, &target.id)
        && !leases.iter().filter(ready).any(|lease| {
            !key.matches(&lease.project, &lease.platform, lease.host.as_deref())
                && (lease.ssh.as_ref().is_some_and(|s| s.host_alias == *alias)
                    || alias_name(&lease.project, &lease.id) == *alias)
        })
}
