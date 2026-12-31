//! How `touch` and `renew` reach the lease's host (lease-api.md, `agentspace lease touch` and
//! `agentspace lease renew`; docs/state.md, What a recorded touch adds; D171 G4, D172 K6;
//! E1.08-T01-S02, #0469; D206 W4 and W4a, E1.15-T02-S03, #0555; D252 A14, E1.20-T01-S07, #0684).
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **One ssh connection to the host is the proof**, and the lease's alias starts the host when it
//!   is stopped.
//! - **On a Linux host the command it runs is `true`**: the host's `/etc/ssh/sshrc` stamps its own
//!   proof file on each connection.
//! - **On a `windows/amd64` host it MUST run the host's own stamp program**, `agentspace-touch.ps1`,
//!   under PowerShell 7: a Windows host has no `sshrc`, so a connection alone stamps nothing there.
//!   The program exits 1 when it cannot stamp.
//! - **It MUST come after the record is written and the lease state lock is freed**, so no other
//!   command waits on a host.
//! - **Only a `ready` lease on `linux/arm64`, `linux/amd64` or `windows/amd64` is reached.** A
//!   `pending` one has no host yet, and no other platform has a stamp known here.
//! - **The ssh MUST NOT inherit `AGENTSPACE_NO_PROOF`**, which tells the host that a connection is
//!   no proof, **nor `AGENTSPACE_NESTED`**: the command's caller may have either. An inherited
//!   `AGENTSPACE_NO_START` is the caller's own choice, and is left.
//! - **It MUST end within its platform's bound** ([`bound_on`]), the ssh's whole process tree with it.
//!   A host that takes longer is said to be starting still, and is touched again by the caller.
//! - **A host that cannot be reached fails nothing**: it is one warning line, and the command's
//!   exit code, document and record stay as they are. The line holds no path, alias or ID, and
//!   nothing the ssh wrote.

use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use agentspace_operator_api::Context;
use agentspace_state::Record;

use crate::{Sub, World};

/// How long the one ssh connection to a Linux host may take: long enough for a stopped one to start
/// (D172 K6).
const LINUX_BOUND: Duration = Duration::from_secs(90);

/// The same for a `windows/amd64` host, which takes longer to start (D252 A14, #0589). It MUST be at
/// least half as long again as the slowest measured start of a stopped one.
const WINDOWS_BOUND: Duration = Duration::from_secs(4 * 60);

/// The warning's reason for an ssh that had not ended by itself at the bound (D252 A14).
const STILL_STARTING: &str = "the host is still starting. Touch it again in a minute";

/// How often the ssh is looked at, and how long an ssh ended at the bound is waited for.
const POLL: Duration = Duration::from_millis(20);
const REAP: Duration = Duration::from_secs(1);

/// What a `windows/amd64` host runs for the connection, as one ssh argument (D206 W4a). The path
/// has forward slashes because the host's ssh shell is Git Bash, which would eat backslashes.
const WINDOWS_STAMP: &str = "C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -OutputFormat Text -File \
                             C:/ProgramData/agentspace/bin/agentspace-touch.ps1";

/// The failure of an ssh that cannot be found or started.
const NOT_STARTED: &str = "ssh could not be started";

/// Makes the one connection to the host of `record`, the lease `sub` has just recorded, when it is
/// one to reach, and raises one warning line when that fails. The caller MUST have freed the lease
/// state lock.
pub fn reach(sub: Sub, record: &Record, world: &World<'_>) {
    let Some((alias, remote)) = target(record).zip(remote_command(&record.platform)) else {
        return;
    };
    let bound = bound_on(&record.platform, world.reach_bound);
    if let Err(why) = connect(&alias, remote, bound, world) {
        crate::run::warn(format!(
            "agentspace lease {}: warning: The lease's host could not be reached: {why}. Its proof \
             of life is recorded on this machine only.",
            sub.name()
        ));
    }
}

/// The alias to connect to: the lease's own, when it is `ready`.
fn target(record: &Record) -> Option<String> {
    if record.state != "ready" {
        return None;
    }
    record.ssh.as_ref().map(|ssh| ssh.host_alias.clone())
}

/// What the connection runs on a host of `platform`. `None` for a platform whose host has no stamp
/// known here, which is so not reached.
fn remote_command(platform: &str) -> Option<&'static str> {
    match platform {
        "linux/arm64" | "linux/amd64" => Some("true"),
        "windows/amd64" => Some(WINDOWS_STAMP),
        _ => None,
    }
}

/// How long the connection to a host of `platform` may take, and never longer than `cap`.
fn bound_on(platform: &str, cap: Duration) -> Duration {
    let own = if platform == "windows/amd64" {
        WINDOWS_BOUND
    } else {
        LINUX_BOUND
    };
    own.min(cap)
}

/// Starts the ssh and waits for it, for no longer than `bound`. `Err` holds the warning's reason, in
/// this program's own words.
fn connect(alias: &str, remote: &str, bound: Duration, world: &World<'_>) -> Result<(), String> {
    let mut cmd = Command::new(ssh_program(world).ok_or(NOT_STARTED)?);
    cmd.args(["-o", "BatchMode=yes"]);
    cmd.args(["-o", "ClearAllForwardings=yes"]);
    cmd.args([alias, remote]);
    run_ssh(cmd, bound, over_the_bound)
}

/// A copy talks only to a running host. Connection and cache write together
/// get 90 seconds on either platform. A stopped host MUST NOT be restarted.
pub(super) fn flush(alias: &str, remote: &str, world: &World<'_>) -> Result<(), String> {
    let mut cmd = Command::new(ssh_program(world).ok_or(NOT_STARTED)?);
    cmd.args([
        "-T",
        "-o",
        "BatchMode=yes",
        "-o",
        "ClearAllForwardings=yes",
        "--",
        alias,
        remote,
    ]);
    cmd.env(agentspace_push::NO_START_VAR, "1");
    let bound = Duration::from_secs(90).min(world.reach_bound);
    run_ssh(cmd, bound, |ended| {
        if ended {
            "The flush timed out".to_owned()
        } else {
            "The flush timed out and its ssh may still be running".to_owned()
        }
    })
}

fn run_ssh(
    mut cmd: Command,
    bound: Duration,
    over_the_bound: fn(bool) -> String,
) -> Result<(), String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    agentspace_run::prepare_child_env(&mut cmd);
    // After it, since it sets this one for the programs the operator starts.
    cmd.env_remove("AGENTSPACE_NESTED");
    cmd.env_remove("AGENTSPACE_NO_PROOF");

    let deadline = Instant::now() + bound;
    let mut child = agentspace_run::start_guarded(&mut cmd).map_err(|_| NOT_STARTED)?;
    match ended_by(&mut child, deadline) {
        Some(status) if status.success() => Ok(()),
        // A process that a signal ended has no code.
        Some(status) => Err(format!("ssh exited {}", status.code().unwrap_or(-1))),
        None => {
            let all = agentspace_push::end_process_tree(&mut child);
            // Ending a process does not wait for it, so it is waited for here, for a moment.
            let gone = ended_by(&mut child, Instant::now() + REAP).is_some();
            Err(over_the_bound(all && gone))
        }
    }
}

/// The warning's reason for an ssh that had not ended by itself at the bound, and whether it and its
/// own programs were then ended.
fn over_the_bound(ended: bool) -> String {
    let left = if ended {
        ""
    } else {
        ". Its ssh could not be stopped, so it may still run"
    };
    format!("{STILL_STARTING}{left}")
}

/// The ssh that `AGENTSPACE_SSH_CMD` names, or Windows OpenSSH's, both read through the world. With
/// neither the variable nor a `SystemRoot` the default is a relative path, which MUST NOT be looked
/// for in the working folder, so there is none.
fn ssh_program(world: &World<'_>) -> Option<PathBuf> {
    let path_of = |name: &str| (world.var)(name).map(PathBuf::from).unwrap_or_default();
    let ctx = Context {
        home: path_of("USERPROFILE"),
        local_app_data: None,
        system_root: path_of("SystemRoot"),
        nested: false,
    };
    let found = agentspace_run::ssh_found_with(&ctx, world.var).ok()?;
    found.path.is_absolute().then_some(found.path)
}

/// Waits for `child` until `deadline`. `None` when it has not ended by then.
fn ended_by(child: &mut Child, deadline: Instant) -> Option<ExitStatus> {
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Some(status);
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each platform that is reached has its own bound. (plant rh16-windows-has-linux-bound)
    #[test]
    fn a_windows_host_has_4_minutes_and_a_linux_host_90_seconds() {
        let bound = |platform: &str| bound_on(platform, Duration::MAX).as_secs();
        assert_eq!(bound("windows/amd64"), 240);
        assert_eq!(bound("linux/arm64"), 90);
        assert_eq!(bound("linux/amd64"), 90);
    }

    /// A world's cap cuts a bound short, and never makes one longer. (no plant)
    #[test]
    fn a_cap_only_shortens_a_bound() {
        for platform in ["linux/arm64", "linux/amd64", "windows/amd64"] {
            let own = bound_on(platform, Duration::MAX);
            let short = Duration::from_secs(3);
            assert_eq!(bound_on(platform, short), short, "{platform}");
            assert_eq!(bound_on(platform, own * 2), own, "{platform}");
        }
    }

    /// (plant rh17-old-words)
    #[test]
    fn an_ssh_over_the_bound_is_a_host_that_is_still_starting() {
        assert_eq!(
            over_the_bound(true),
            "the host is still starting. Touch it again in a minute"
        );
    }

    /// (plants rh17-old-words and ua10)
    #[test]
    fn an_ssh_that_could_not_be_stopped_is_said_to_be_left() {
        assert_eq!(
            over_the_bound(false),
            "the host is still starting. Touch it again in a minute. Its ssh could not be stopped, \
             so it may still run"
        );
    }
}
