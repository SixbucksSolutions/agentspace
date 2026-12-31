//! The project's copy commands (D261 G9). RFC 2119 keywords apply.
//! A make and a delete MUST hold the project copy lock from the count or lookup
//! through the change. A make checks the source again after the flush. No
//! lease lock is taken, even while looking for a way to flush a running host.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use agentspace_hosts::{HostKey, lease_on_host};
use agentspace_operator_api::{Aws, AwsError, Call, Context, Failure};
use agentspace_run::Runner;
use agentspace_values::{FAST_SCRATCH, disk_letter, is_disk_name_form};
use serde_json::{Value, json};

use super::support::{check_value, failed, flag, home_dir, paths, state_dir};
use crate::{ErrorCode, LeaseError, ParsedCommand, Sub, World};

fn error(code: ErrorCode, field: Option<&str>, message: &str) -> LeaseError {
    LeaseError {
        code,
        message: message.to_owned(),
        field: field.map(str::to_owned),
        lease_id: None,
        state: None,
    }
}

fn disk_name(value: &str) -> Result<String, LeaseError> {
    if let Some(letter) = disk_letter(value) {
        return Ok(letter.to_string());
    }
    if is_disk_name_form(value) && value != FAST_SCRATCH {
        return Ok(value.to_owned());
    }
    Err(error(
        ErrorCode::InvalidValue,
        Some("disk"),
        "Name a Linux data disk or a Windows drive letter from D to G. The boot disk and fast scratch cannot be copied.",
    ))
}

/// Use the same absolute executable and environment seam as a touch. Both
/// the AWS CLI and ssh receive only their own arguments, never a local shell.
fn context(home: &Path, world: &World<'_>) -> Context {
    Context {
        home: home.to_path_buf(),
        local_app_data: None,
        system_root: (world.var)("SystemRoot").unwrap_or_default().into(),
        nested: false,
    }
}

/// A failed read is the only reason to add a sign-in check. A local
/// rejection (for example a bad disk name) never starts an AWS command.
struct CopyAws {
    runner: Runner,
    read_failed: AtomicBool,
}

impl Aws for CopyAws {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        let result = self.runner.call(call);
        if result.is_err() && call.operation.starts_with("describe-") {
            self.read_failed.store(true, Ordering::Relaxed);
        }
        result
    }
}

pub(super) fn run(cmd: &ParsedCommand, world: &World<'_>) -> Result<Value, LeaseError> {
    let project = check_value(
        flag(cmd, "project").unwrap_or_default(),
        "project",
        agentspace_values::project,
    )?;
    let argument = cmd
        .id
        .as_deref()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if cmd.sub == Sub::CopyDelete && flag(cmd, "yes").is_none() {
        return Err(error(
            ErrorCode::Usage,
            Some("yes"),
            "Deleting a copy requires --yes. Nothing was deleted.",
        ));
    }
    let paths = paths(world)?;
    let home = home_dir(&paths, cmd.sub)?;
    let ctx = context(home, world);
    let program = (world.var)("AGENTSPACE_AWS_CMD");
    let path = (world.var)("PATH");
    let runner = Runner::with_lookup(ctx, move |name| {
        if name == "AGENTSPACE_AWS_CMD" {
            program.clone()
        } else if name == "PATH" {
            path.clone()
        } else {
            None
        }
    });
    let aws = CopyAws {
        runner,
        read_failed: AtomicBool::new(false),
    };
    let failure = |e: Failure| {
        let reason = e.message.strip_prefix("agentspace: ").unwrap_or(&e.message);
        if aws.read_failed.load(Ordering::Relaxed) && super::sign_in::expired(world, &paths) {
            return super::sign_in::failure(cmd.sub, reason);
        }
        failed(cmd.sub, reason)
    };
    let lock = || {
        agentspace_hosts::lock_copies(state_dir(&paths, cmd.sub)?, &project)
            .map_err(|_| failed(cmd.sub, "The project's copies could not be locked."))
    };
    let list = || agentspace_copies::list_with(&aws, home, &project).map_err(failure);
    match cmd.sub {
        Sub::CopyList => Ok(json!({"copies": list()?})),
        Sub::CopyDelete => {
            let held = lock()?;
            agentspace_copies::delete(&aws, home, &project, argument, &held)
                .map_err(failure)?
                .ok_or_else(|| {
                    error(
                        ErrorCode::NotFound,
                        None,
                        "No such copy belongs to this project.",
                    )
                })
        }
        Sub::CopyMake => {
            let host = check_value(
                flag(cmd, "host").unwrap_or_default(),
                "host",
                agentspace_values::host,
            )?;
            let disk = disk_name(argument)?;
            let held = lock()?;
            let records = agentspace_hosts::read(home)
                .map_err(|_| failed(cmd.sub, "The host records could not be read."))?;
            let key = records
                .hosts
                .iter()
                .find(|h| h.project == project && h.hostname() == host)
                .map(|h| h.key());
            if disk_letter(&disk).is_some()
                && key
                    .as_ref()
                    .is_some_and(|k| k.platform.starts_with("linux/"))
            {
                return Err(error(
                    ErrorCode::InvalidValue,
                    Some("disk"),
                    "This Linux disk has a drive letter. Ask agentspace's keeper to give the disk a name before copying it.",
                ));
            }
            let dir = state_dir(&paths, cmd.sub)?;
            // A ready lease gives the flush a head start beside the AWS reads.
            // It cannot start a stopped host. A copy still needs both inventory
            // checks, the limit, and the same source after the flush.
            let (source, inventory, flushed) = std::thread::scope(|scope| {
                let inventory = scope
                    .spawn(|| agentspace_copies::list_for_hosts(&aws, home, &project, &records));
                let source =
                    scope.spawn(|| agentspace_copies::source(&aws, home, &project, &host, &disk));
                let flushed = key
                    .as_ref()
                    .ok_or_else(|| "No host is registered".to_owned())
                    .and_then(|key| flush(dir, key, &disk, world));
                (source.join(), inventory.join(), flushed)
            });
            let source = source
                .map_err(|_| failed(cmd.sub, "The source could not be read."))?
                .map_err(failure)?
                .ok_or_else(|| {
                    error(
                        ErrorCode::NotFound,
                        None,
                        "No such data disk belongs to this project's host.",
                    )
                })?;
            let count = inventory
                .map_err(|_| failed(cmd.sub, "The project's copies could not be read."))?
                .map_err(failure)?
                .len();
            super::copy_limit(world, &project, count)?;
            if key.as_ref() != Some(source.key()) {
                return Err(failed(
                    cmd.sub,
                    "The host changed while its disk was being checked. No copy was made.",
                ));
            }
            if source.running()
                && let Err(why) = flushed
            {
                crate::run::warn(format!(
                    "agentspace copy make: warning: The host's system cache could not be flushed. {why}. The copy may lack recent writes."
                ));
            }
            source.make(&aws, home, &held).map_err(failure)
        }
        _ => Err(failed(cmd.sub, "Expected a copy command.")),
    }
}

/// The alias comes only from a ready, live lease of this particular host.
fn alias(dir: &Path, key: &HostKey, now: i64) -> Option<String> {
    let state = agentspace_state::read(dir).ok()?;
    let lease = state
        .leases
        .iter()
        .filter(|l| {
            l.state == "ready" && lease_on_host(l, key) && agentspace_state::is_live(l, now)
        })
        .max_by_key(|l| l.expires_at.as_deref())?;
    let alias = &lease.ssh.as_ref()?.host_alias;
    (alias == &agentspace_alias::alias_name(&key.project, &lease.id)).then(|| alias.clone())
}

fn flush_command(platform: &str, disk: &str) -> Option<String> {
    match platform {
        "linux/amd64" | "linux/arm64" => Some("sync".to_owned()),
        "windows/amd64" => {
            let letter = disk_letter(disk)?;
            Some(format!(
                "C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -OutputFormat Text -Command Write-VolumeCache -DriveLetter {letter} -ErrorAction Stop"
            ))
        }
        _ => None,
    }
}

/// The host was just observed running. If it stops, the copy is still
/// requested, without starting it again. No byte written by the host reaches
/// an error or a document, and a stalled connection has a deadline.
fn flush(dir: &Path, key: &HostKey, disk: &str, world: &World<'_>) -> Result<(), String> {
    let alias = alias(dir, key, (world.now)()).ok_or("No ready lease is available")?;
    let command = flush_command(&key.platform, disk).ok_or("The disk cannot be flushed")?;
    super::reach::flush(&alias, &command, world)
}

#[cfg(test)]
mod tests {
    use super::{disk_name, flush_command};

    #[test]
    fn only_fixed_commands_and_a_drive_letter_can_reach_ssh() {
        for bad in ["C", "D:", "D|exit", "G\n", "fast-scratch", "/dev/root"] {
            assert!(disk_name(bad).is_err());
            assert!(flush_command("windows/amd64", bad).is_none());
        }
        assert!(disk_name("g").unwrap() == "G");
        assert!(
            flush_command("windows/amd64", "g")
                .unwrap()
                .contains("Write-VolumeCache -DriveLetter G ")
        );
        assert!(flush_command("linux/arm64", "build-cache").unwrap() == "sync");
    }
}
