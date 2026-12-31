//! Whether the caller's sign-in works (docs/driver.md, check_sign_in; docs/lease-api.md, The
//! sign-in check; D187, D188; E1.12-T01-S01, #0502).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **One call**, `sts get-caller-identity --region <region> --output json`, through the program the
//!   operator's calls use, or the one `AGENTSPACE_AWS_CMD` names. It changes nothing.
//! - **Its answer names the account, so its stdout MUST be null**: no byte of it enters this process.
//!   **Its stderr MUST go no further than this module's memory**, not even masked: it is judged, and
//!   dropped.
//! - **It MUST end within the bound**, whatever the call does: a call still running then is ended with
//!   its whole process tree, and a pipe that something else still holds open is not waited for.
//! - **`Expired` fails the caller's command, so it MUST be answered only for a text that is sure.**
//!   Everything else but an exit of 0 is `Unknown`.
//! - **The call that names a lease's host is made through the same bounded call** ([`call`]; #0585), so
//!   the rules on what is kept and on the bound hold for it too.

use std::ffi::OsString;
use std::io::Read;
use std::path::Path;
use std::process::{Child, ChildStderr, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use agentspace_driver_api::SignIn;
use agentspace_state::read_regions;

/// How long the call may take, in the program (the architect's pin P2, 2026-12-22): the AWS CLI can
/// start slowly on a loaded laptop. The driver carries it, so that a test can shorten it.
pub(crate) const BOUND: Duration = Duration::from_secs(20);

/// How often the call is looked at, and how long one ended at the bound is waited for.
const POLL: Duration = Duration::from_millis(20);
const REAP: Duration = Duration::from_secs(1);

/// How much of the stderr is kept to be judged. The rest is read, so that a full pipe never stops the
/// call, and dropped.
const KEPT: usize = 64 * 1024;

/// Makes the check's call and judges it, within `bound`.
pub(crate) fn check(
    home: Option<&Path>,
    var: &dyn Fn(&str) -> Option<OsString>,
    bound: Duration,
) -> SignIn {
    let region = region(home);
    let args = [
        "sts",
        "get-caller-identity",
        "--region",
        &region,
        "--output",
        "json",
    ];
    match call(&args, var, bound) {
        Answer::Works => SignIn::Works,
        Answer::Expired => SignIn::Expired,
        Answer::NotStarted | Answer::Failed | Answer::Silent => SignIn::Unknown,
    }
}

/// How one bounded call of the AWS CLI ended. It holds nothing of what AWS wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Answer {
    /// It exited 0.
    Works,
    /// It failed, and its text is sure that the sign-in has expired or is missing.
    Expired,
    /// It failed in any other way.
    Failed,
    /// There is no AWS CLI, or it could not be started.
    NotStarted,
    /// It had not ended by the bound, and was ended.
    Silent,
}

/// One call of the AWS CLI with `args`, whole, ended after `bound` with its process tree: the sign-in
/// check's, and the one that names a lease's host ([`crate::console_name`]; #0585). It is given no
/// stdin, and its stdout is null.
pub(crate) fn call(
    args: &[&str],
    var: &dyn Fn(&str) -> Option<OsString>,
    bound: Duration,
) -> Answer {
    let deadline = Instant::now() + bound;
    let Ok(program) = agentspace_run::aws_found_with(var) else {
        return Answer::NotStarted;
    };
    let mut cmd = Command::new(program.path);
    cmd.args(args);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    agentspace_run::prepare_child_env(&mut cmd);
    let Ok(mut child) = agentspace_run::start_guarded(&mut cmd) else {
        return Answer::NotStarted;
    };
    let said = child.stderr.take().and_then(reader);
    match ended_by(&mut child, deadline) {
        Some(status) if status.success() => Answer::Works,
        Some(_) => match said.map(|chunks| text_by(&chunks, deadline)) {
            Some(text) if is_expired(&text) => Answer::Expired,
            _ => Answer::Failed,
        },
        None => {
            // One that is left holds nothing of ours, and ends with its own call to AWS.
            let _ = agentspace_push::end_process_tree(&mut child);
            // Ending a process does not wait for it, so it is waited for here, for a moment.
            let _ = ended_by(&mut child, Instant::now() + REAP);
            Answer::Silent
        }
    }
}

/// The current region of the regions file, and its default for a file that is missing or cannot be
/// read, and for no home. Any region answers this call for the whole account.
fn region(home: Option<&Path>) -> String {
    home.and_then(|home| read_regions(home).ok())
        .unwrap_or_default()
        .current
}

/// Whether a failed call's error text says that the sign-in has expired or is missing: the operator's
/// own test, but for a text that names a certificate or says `signature expired`, in any case. An
/// expired TLS certificate and a wrong clock are not the sign-in (the architect's pin P3).
fn is_expired(text: &str) -> bool {
    let lower = text.to_lowercase();
    agentspace_run::is_sign_in_failure(text)
        && !["certificate", "signature expired"]
            .iter()
            .any(|other| lower.contains(other))
}

/// Reads the stderr on a thread of its own, chunk by chunk, until it closes. The thread MUST NOT be
/// joined: a process that the call left behind can hold the pipe open for as long as it likes.
/// `None` when the thread cannot be started, and then nothing is read.
fn reader(mut pipe: ChildStderr) -> Option<Receiver<Vec<u8>>> {
    let (sent, chunks) = channel();
    std::thread::Builder::new()
        .spawn(move || {
            let mut buf = [0u8; 4096];
            let mut kept = 0;
            loop {
                match pipe.read(&mut buf) {
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    Ok(0) | Err(_) => return,
                    Ok(n) if kept < KEPT => {
                        kept += n;
                        if sent.send(buf[..n].to_vec()).is_err() {
                            return;
                        }
                    }
                    Ok(_) => {}
                }
            }
        })
        .ok()?;
    Some(chunks)
}

/// What the call wrote to its stderr, once the pipe has closed, or what has been read of it by
/// `deadline`.
fn text_by(chunks: &Receiver<Vec<u8>>, deadline: Instant) -> String {
    let mut bytes = Vec::new();
    while let Ok(chunk) = chunks.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Waits for `child` until `deadline`. `None` when it has not ended by then.
pub(crate) fn ended_by(child: &mut Child, deadline: Instant) -> Option<ExitStatus> {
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

    /// The product's bound is 20 seconds, which the CLI's 20 seconds between a wait's checks and
    /// docs/lease-api.md's times are built on (pin P2).
    #[test]
    fn the_products_bound_is_20_seconds() {
        assert_eq!(BOUND, Duration::from_secs(20));
    }
}
