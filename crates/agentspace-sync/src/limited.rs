//! One program run for a bounded time, with what it is given on stdin and what it answers on stdout held
//! in memory that zeroes itself (docs/operator.md, Joining Tailscale by a key; D208 S11).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **A program MUST NOT outlive its limit**: it is ended by its own handle, and so on every path.
//! - **Its stderr goes nowhere.** What it says there MUST NOT be shown or logged.
//! - **Its stdin and stdout each have a thread of their own**, so that a full pipe never makes it or this
//!   wait. A thread MUST NOT be joined: a program that it left behind can hold a pipe open.
//! - **What is kept of its stdout is bounded, and never moves**, since a buffer that grows leaves a copy
//!   of its bytes behind, not zeroed.

use std::io::{ErrorKind, Read, Write};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::sync_channel;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use agentspace_run::Program;
use zeroize::Zeroizing;

/// What is kept of a program's stdout: its last bytes.
pub(crate) const KEPT: usize = 64 * 1024;
/// How often a program is looked at for its end.
const POLL: Duration = Duration::from_millis(50);
/// How long its stdout MAY stay open after its end, before what it said is taken as it is.
const SETTLE: Duration = Duration::from_secs(3);

/// How a run ended.
pub(crate) enum Ran {
    /// It ended with this exit code, or none when a signal ended it, having said this.
    Ended {
        code: Option<i32>,
        /// Its last bytes, at most [`KEPT`].
        stdout: Zeroizing<Vec<u8>>,
        /// Whether it said more than was kept.
        cut: bool,
    },
    /// It had not ended by the limit, and was ended.
    NoAnswer { stdout: Zeroizing<Vec<u8>> },
}

/// The last bytes a program said.
struct Said {
    bytes: Zeroizing<Vec<u8>>,
    cut: bool,
}

impl Said {
    /// Room for all that is kept at once, so that it never grows.
    fn new() -> Said {
        Said {
            bytes: Zeroizing::new(Vec::with_capacity(KEPT)),
            cut: false,
        }
    }

    /// Adds `more`, which is never longer than [`KEPT`], dropping the oldest bytes for it.
    fn add(&mut self, more: &[u8]) {
        let over = (self.bytes.len() + more.len()).saturating_sub(KEPT);
        if over > 0 {
            self.bytes.drain(..over);
            self.cut = true;
        }
        self.bytes.extend_from_slice(more);
    }
}

/// A started program, ended when this is dropped.
struct Started(Child);

impl Started {
    fn ended_within(&mut self, limit: Duration) -> Option<ExitStatus> {
        let deadline = Instant::now() + limit;
        loop {
            if let Ok(Some(status)) = self.0.try_wait() {
                return Some(status);
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return None;
            }
            std::thread::sleep(POLL.min(left));
        }
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            agentspace_run::end_or_leave(&mut self.0);
        }
    }
}

/// Runs `program` with `args` for at most `limit`, `stdin` as the whole of its stdin, or a closed one.
/// `Err` is a program that could not be started at all, with its finder's own line.
pub(crate) fn run(
    program: &Program,
    args: &[&str],
    stdin: Option<Zeroizing<Vec<u8>>>,
    limit: Duration,
) -> Result<Ran, String> {
    let mut command = Command::new(&program.path);
    command
        .args(args)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    agentspace_run::prepare_child_env(&mut command);
    let child = agentspace_run::start_guarded(&mut command);
    let mut started = Started(child.map_err(|_| program.cannot_start.clone())?);

    let said = Arc::new(Mutex::new(Said::new()));
    let (closed, stdout_closed) = sync_channel::<()>(1);
    if let Some(mut pipe) = started.0.stdout.take() {
        let filled = Arc::clone(&said);
        std::thread::spawn(move || {
            let mut buffer = Zeroizing::new([0u8; 4096]);
            loop {
                match pipe.read(&mut buffer[..]) {
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    Ok(0) | Err(_) => break,
                    Ok(n) => filled
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .add(&buffer[..n]),
                }
            }
            let _ = closed.send(());
        });
    }
    if let (Some(text), Some(mut pipe)) = (stdin, started.0.stdin.take()) {
        // A write that fails because the program has ended is told by its exit code. Dropping the pipe
        // closes it.
        std::thread::spawn(move || {
            let _ = pipe.write_all(&text);
        });
    }

    let Some(status) = started.ended_within(limit) else {
        // Stop the program before reading what it had flushed. Its child might still
        // hold the pipe, so the reader is never joined, even here.
        drop(started);
        let _ = stdout_closed.recv_timeout(SETTLE);
        let mut said = said.lock().unwrap_or_else(PoisonError::into_inner);
        return Ok(Ran::NoAnswer {
            stdout: std::mem::replace(&mut *said, Said::new()).bytes,
        });
    };
    let _ = stdout_closed.recv_timeout(SETTLE);
    let mut said = said.lock().unwrap_or_else(PoisonError::into_inner);
    let Said { bytes, cut } = std::mem::replace(&mut *said, Said::new());
    Ok(Ran::Ended {
        code: status.code(),
        stdout: bytes,
        cut,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_is_the_last_bytes_in_a_buffer_that_never_grows() {
        let mut said = Said::new();
        let first = said.bytes.capacity();
        for piece in 0..40u8 {
            said.add(&[piece; 4096]);
        }
        assert!(said.cut && said.bytes.len() == KEPT);
        assert_eq!((said.bytes[0], said.bytes[KEPT - 1]), (24, 39));
        assert_eq!(said.bytes.capacity(), first);
        let mut short = Said::new();
        short.add(b"abc");
        assert!(!short.cut && short.bytes[..] == *b"abc");
    }
}
