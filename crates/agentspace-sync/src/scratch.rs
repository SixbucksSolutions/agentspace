//! One host check for fast scratch (D257 F6, D258 P4).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! Only the host's exit 0 means ready. Its script sends its own failure line on the remote
//! command's stdout. The local ssh's diagnostics MUST NOT reach the run's log.

use std::time::Duration;

use agentspace_run::Program;

use crate::limited::{self, Ran};

pub(crate) const NAME: &str = "fast-scratch";

/// Includes the wait for a boot task that is setting up the same disk.
pub(crate) const LIMIT: Duration = Duration::from_secs(600);

#[derive(Debug, PartialEq, Eq)]
pub enum Problem {
    /// The command was missing or did not know this use (exit 2).
    Older(String),
    Failed(String),
}

/// Runs the command the platform prepared, through the signed operator alias. A test gives
/// its own program and a short limit.
pub fn ask(ssh: &Program, alias: &str, command: &str, limit: Duration) -> Result<(), Problem> {
    let args = [
        "-T",
        "-o",
        "BatchMode=yes",
        "-o",
        crate::steps::CLEAR_FORWARDS,
        "-o",
        crate::delivery::CONNECT_TIMEOUT,
        alias,
        command,
    ];
    let ran = limited::run(ssh, &args, None, limit).map_err(Problem::Failed)?;
    let (code, stdout) = match ran {
        Ran::Ended { code, stdout, .. } => (code, stdout),
        Ran::NoAnswer { stdout } => {
            let timeout = format!(
                "The fast scratch command did not finish within {} seconds.",
                limit.as_secs()
            );
            return Err(Problem::Failed(with_host_line(&stdout, &timeout)));
        }
    };
    if code == Some(0) {
        return Ok(());
    }
    let output = String::from_utf8_lossy(&stdout);
    let line = match code {
        Some(255) | None => {
            let lost = "The connection to the host was lost during fast scratch setup.";
            with_host_line(&stdout, lost)
        }
        Some(exit) => last_line(&output).map_or_else(
            || format!("The fast scratch command exited with code {exit}."),
            str::to_owned,
        ),
    };
    Err(if code == Some(2) {
        Problem::Older(line)
    } else {
        Problem::Failed(line)
    })
}

fn last_line(output: &str) -> Option<&str> {
    output.lines().rev().map(str::trim).find(|s| !s.is_empty())
}

fn with_host_line(stdout: &[u8], reason: &str) -> String {
    last_line(&String::from_utf8_lossy(stdout))
        .map_or_else(|| reason.to_string(), |line| format!("{line} {reason}"))
}
