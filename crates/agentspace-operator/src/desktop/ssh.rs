//! The ssh programs `desktop` starts (docs/operator.md, desktop): a question asked of the host, and
//! the one connection held while the desktop is open. Tailscale's program is run by the same rules
//! ([`heard`]).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **An ssh MUST NOT outlive what started it**: each is owned by an [`Ssh`], which ends it by its
//!   own handle when it is dropped, whatever the path. Only that process is ended; what it started
//!   itself ends as its pipes close.
//! - **Each of its two output streams is read by a thread of its own**, to its end, however much it
//!   says, so that a full pipe never makes it wait. A thread MUST NOT be joined: a program that ssh
//!   left behind can hold a pipe open. What is kept of a stream is bounded.
//! - **No wait here is a busy one**: each blocks on a channel, a condition or a sleep.

use std::io::{ErrorKind, Read, Write};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use agentspace_operator_api::Failure;
use agentspace_run::Program;

use super::fail;

/// What is kept of each stream: its last bytes.
const KEPT: usize = 64 * 1024;
/// The longest line of the held connection that is read as an answer.
const LINE: usize = 1024;
/// How often a program that cannot say that it has ended is looked at.
const POLL: Duration = Duration::from_millis(50);
/// The longest wait for an event before the connection's own process is looked at.
const LOOK: Duration = Duration::from_secs(1);
/// How long a stream MAY stay open after its program ended, before what it said is taken as it is.
const SETTLE: Duration = Duration::from_secs(3);
/// The variable under which the ProxyCommand starts no stopped host (operator.md, A host starts only
/// for a live lease; D171 G2).
const NO_START_VAR: &str = "AGENTSPACE_NO_START";

/// What a program has said on one of its streams.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Said {
    /// Its last bytes, at most [`KEPT`].
    pub(super) bytes: Vec<u8>,
    /// Whether it said more than was kept.
    pub(super) cut: bool,
    /// What it said of the forwarded port ([`Forwarded`]), which is kept when its bytes are not.
    port: Option<Port>,
    closed: bool,
}

/// What is known of the forwarded port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Port {
    /// It is this ssh's.
    Opened,
    /// ssh said that it could not listen there.
    NotOpened,
    /// ssh's stderr has closed with neither said, so neither will be.
    Unsaid,
}

/// One stream, filled by its reading thread.
#[derive(Clone, Default)]
struct Stream(Arc<(Mutex<Said>, Condvar)>);

impl Stream {
    fn add(&self, more: &[u8]) {
        let mut said = self.0.0.lock().unwrap_or_else(PoisonError::into_inner);
        said.bytes.extend_from_slice(more);
        let over = said.bytes.len().saturating_sub(KEPT);
        if over > 0 {
            said.bytes.drain(..over);
            said.cut = true;
        }
    }

    fn close(&self) {
        self.0
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .closed = true;
        self.0.1.notify_all();
    }

    /// Takes `port` as what was said of the forwarded port, unless something was said already.
    fn decide(&self, port: Port) {
        let mut said = self.0.0.lock().unwrap_or_else(PoisonError::into_inner);
        said.port.get_or_insert(port);
        self.0.1.notify_all();
    }

    /// What was said of the forwarded port, as soon as it was, or `None` when nothing was within
    /// `limit` and more MAY come.
    fn port(&self, limit: Duration) -> Option<Port> {
        let said = self.0.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (said, _) = self
            .0
            .1
            .wait_timeout_while(said, limit, |said| !said.closed && said.port.is_none())
            .unwrap_or_else(PoisonError::into_inner);
        said.port.or(said.closed.then_some(Port::Unsaid))
    }

    /// What was said, once the stream has closed, or what there is of it after `limit`.
    fn settled(&self, limit: Duration) -> Said {
        let said = self.0.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (said, _) = self
            .0
            .1
            .wait_timeout_while(said, limit, |said| !said.closed)
            .unwrap_or_else(PoisonError::into_inner);
        said.clone()
    }
}

/// Reads `pipe` to its end on a thread of its own, giving each piece to `each`, and then calls
/// `ended`.
fn read_all(
    mut pipe: impl Read + Send + 'static,
    mut each: impl FnMut(&[u8]) + Send + 'static,
    ended: impl FnOnce() + Send + 'static,
) -> std::io::Result<()> {
    std::thread::Builder::new().spawn(move || {
        let mut buffer = [0u8; 4096];
        loop {
            match pipe.read(&mut buffer) {
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Ok(0) | Err(_) => break,
                Ok(n) => each(&buffer[..n]),
            }
        }
        ended();
    })?;
    Ok(())
}

/// Keeps what `pipe` says in a [`Stream`].
fn keep(pipe: impl Read + Send + 'static) -> std::io::Result<Stream> {
    let stream = Stream::default();
    let (filled, closed) = (stream.clone(), stream.clone());
    read_all(pipe, move |more| filled.add(more), move || closed.close())?;
    Ok(stream)
}

/// A started ssh, ended by its own handle when this is dropped.
struct Ssh(Child);

impl Ssh {
    /// Starts `program` with `args`, both its output streams piped, and `stdin` as given. A program
    /// that cannot be started gives its own line. **It starts no host**: its ProxyCommand is told
    /// so, for a host that is stopped after `desktop` saw it running.
    fn start(program: &Program, args: &[&str], stdin: Stdio) -> Result<Ssh, Failure> {
        let mut command = Command::new(&program.path);
        command
            .args(args)
            .stdin(stdin)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        agentspace_run::prepare_child_env(&mut command);
        command.env(NO_START_VAR, "1");
        agentspace_run::start_guarded(&mut command)
            .map(Ssh)
            .map_err(|_| fail(program.cannot_start.clone()))
    }

    fn ended(&mut self) -> Option<ExitStatus> {
        self.0.try_wait().ok().flatten()
    }

    /// Waits for it to end by itself, for at most `limit`.
    fn ended_within(&mut self, limit: Duration) -> Option<ExitStatus> {
        let deadline = Instant::now() + limit;
        loop {
            if let Some(status) = self.ended() {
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

impl Drop for Ssh {
    /// Ends the process if it still runs, and waits for it, which takes no time once it was ended.
    fn drop(&mut self) {
        if self.ended().is_none() && self.0.kill().is_ok() {
            let _ = self.0.wait();
        }
    }
}

/// The failure of a stream that no thread could be started for.
fn cannot_read<E>(_: E) -> Failure {
    fail("agentspace: The connection to the host could not be read.".to_string())
}

/// How one question of the host ended.
pub(super) enum Asked {
    /// ssh ended with this exit code, or none when a signal ended it, having said this.
    Ended {
        code: Option<i32>,
        stdout: Said,
        stderr: Said,
    },
    /// It had not ended by the limit, and was ended.
    NoAnswer,
}

/// Starts `program` with `args`, its stdin closed, and keeps what it says on its two streams.
fn listen(program: &Program, args: &[&str]) -> Result<(Ssh, Stream, Stream), Failure> {
    let mut ssh = Ssh::start(program, args, Stdio::null())?;
    let (Some(stdout), Some(stderr)) = (ssh.0.stdout.take(), ssh.0.stderr.take()) else {
        return Err(cannot_read(()));
    };
    let stdout = keep(stdout).map_err(cannot_read)?;
    let stderr = keep(stderr).map_err(cannot_read)?;
    Ok((ssh, stdout, stderr))
}

/// Runs `program`, which is Tailscale's and no ssh, until it ends or `limit` is over, when it is
/// ended, and gives what it said on stdout either way.
pub(super) fn heard(program: &Program, args: &[&str], limit: Duration) -> Result<Said, Failure> {
    let (mut started, stdout, _stderr) = listen(program, args)?;
    let _ = started.ended_within(limit);
    drop(started);
    Ok(stdout.settled(SETTLE))
}

/// Runs `program` with `args` to its end, its stdin closed, for at most `limit`. `meanwhile` is
/// called about once a second until then.
pub(super) fn ask(
    program: &Program,
    args: &[&str],
    limit: Duration,
    mut meanwhile: impl FnMut(),
) -> Result<Asked, Failure> {
    let deadline = Instant::now() + limit;
    let (mut ssh, stdout, stderr) = listen(program, args)?;
    let status = loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match ssh.ended_within(left.min(LOOK)) {
            Some(status) => break status,
            None if left <= LOOK => return Ok(Asked::NoAnswer),
            None => meanwhile(),
        }
    };
    Ok(Asked::Ended {
        code: status.code(),
        stdout: stdout.settled(SETTLE),
        stderr: stderr.settled(SETTLE),
    })
}

/// What happened while the connection is held.
enum Event {
    /// The host answered a line: whether the proof of life was stamped.
    Answer(bool),
    /// The connection's stdout closed, so it has ended.
    Ended,
    /// The viewer's process ended.
    ViewerEnded,
}

/// What a wait on the held connection gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Next {
    /// The host answered the last line: whether the proof of life was stamped.
    Answer(bool),
    /// The connection has ended.
    Ended,
    ViewerEnded,
    /// The time given is over.
    TimeOver,
}

/// What ssh says on its stderr of the port it was given with `-L`.
///
/// **Only `is_its_own` proves that what listens on the port is this ssh**, since ssh goes on when it
/// could not listen there. That no other words were read proves nothing: they come on another stream
/// than the host's answer, and MAY be read after it. On 2026-12-25, on a loaded machine, they were in
/// 10 runs of 240, and the viewer opened toward another program.
#[derive(Debug)]
pub(super) struct Forwarded {
    /// Said when ssh's own listener on the port was given a connection.
    pub(super) is_its_own: String,
    /// The last words of a line said when it could not listen.
    pub(super) is_not: [String; 2],
}

impl Forwarded {
    /// What `line` says of the port, if anything.
    fn read(&self, line: &[u8]) -> Option<Port> {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.ends_with(self.is_its_own.as_bytes()) {
            return Some(Port::Opened);
        }
        let is_not = self.is_not.iter().any(|w| line.ends_with(w.as_bytes()));
        is_not.then_some(Port::NotOpened)
    }
}

/// The one connection held while the desktop is open. Its remote side answers one line for each
/// line it is sent, and does nothing by itself.
pub(super) struct Held {
    ssh: Ssh,
    /// `None` once it was closed, which ends the remote side.
    stdin: Option<ChildStdin>,
    stderr: Stream,
    events: Receiver<Event>,
    /// For the viewer's thread; it also keeps `events` open.
    sender: SyncSender<Event>,
    /// The lines it was sent whose answers have not been read.
    owed: usize,
}

impl Held {
    /// Starts it. `forwarded` is given for a tunnel, for [`Held::port`].
    pub(super) fn start(
        program: &Program,
        args: &[&str],
        forwarded: Option<Forwarded>,
    ) -> Result<Held, Failure> {
        let mut ssh = Ssh::start(program, args, Stdio::piped())?;
        let (Some(stdin), Some(stdout), Some(stderr)) =
            (ssh.0.stdin.take(), ssh.0.stdout.take(), ssh.0.stderr.take())
        else {
            return Err(cannot_read(()));
        };
        let said = Stream::default();
        let (filled, closed) = (said.clone(), said.clone());
        let mut lines = Lines::default();
        read_all(
            stderr,
            move |more| {
                filled.add(more);
                // Each line as it comes, since a later one MAY push it out of what is kept.
                lines.add(more, |line| {
                    if let Some(port) = forwarded.as_ref().and_then(|f| f.read(line)) {
                        filled.decide(port);
                    }
                });
            },
            move || closed.close(),
        )
        .map_err(cannot_read)?;
        // Bounded, so that a host that never stops talking fills no memory: its thread then waits
        // here, and the send fails, which ends nothing, once this connection is gone.
        let (sender, events) = sync_channel(16);
        let (answers, end) = (sender.clone(), sender.clone());
        let mut lines = Lines::default();
        read_all(
            stdout,
            move |more| {
                lines.add(more, |line| {
                    if let Some(stamped) = answer(line) {
                        let _ = answers.send(Event::Answer(stamped));
                    }
                });
            },
            move || {
                let _ = end.send(Event::Ended);
            },
        )
        .map_err(cannot_read)?;
        Ok(Held {
            ssh,
            stdin: Some(stdin),
            stderr: said,
            events,
            sender,
            owed: 0,
        })
    }

    /// Asks the host to stamp its proof of life once. `false` when the connection takes no line.
    /// There are never more than two lines unanswered, so this never waits on a full pipe.
    pub(super) fn ask_for_a_stamp(&mut self) -> bool {
        let is_sent = self.stdin.as_mut().is_some_and(|stdin| {
            stdin
                .write_all(b"stamp\n")
                .and_then(|()| stdin.flush())
                .is_ok()
        });
        self.owed += usize::from(is_sent);
        is_sent
    }

    /// Asks the host for one more answer, and gives whether it came within `limit`. **An answer to an
    /// earlier line is not it**, since the host MAY have given that one before it was lost: the lines
    /// are answered in order, so the last one is what leaves none owed.
    pub(super) fn answers_once_more(&mut self, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        if !self.ask_for_a_stamp() {
            return false;
        }
        while self.owed > 0 {
            match self.next(deadline) {
                Next::Answer(_) | Next::ViewerEnded => {}
                Next::Ended | Next::TimeOver => return false,
            }
        }
        true
    }

    /// Whether ssh has ended.
    pub(super) fn has_ended(&mut self) -> bool {
        self.ssh.ended().is_some()
    }

    /// What ssh said of the forwarded port ([`Forwarded`]), waited for until `limit`, and `None` when
    /// it has said nothing by then.
    pub(super) fn port(&self, limit: Duration) -> Option<Port> {
        self.stderr.port(limit)
    }

    /// Waits for what happens next, until `deadline`. Its process is looked at every second too,
    /// for an end that a program it left behind hides by holding its stdout.
    pub(super) fn next(&mut self, deadline: Instant) -> Next {
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.events.recv_timeout(left.min(LOOK)) {
                Ok(Event::Answer(stamped)) => {
                    self.owed = self.owed.saturating_sub(1);
                    return Next::Answer(stamped);
                }
                Ok(Event::ViewerEnded) => return Next::ViewerEnded,
                Ok(Event::Ended) | Err(RecvTimeoutError::Disconnected) => return Next::Ended,
                Err(RecvTimeoutError::Timeout) if self.has_ended() => return Next::Ended,
                Err(RecvTimeoutError::Timeout) if left <= LOOK => return Next::TimeOver,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    /// Watches `viewer` on a thread of its own, which waits on its handle, and gives
    /// [`Next::ViewerEnded`] when it ends. The viewer is never ended from here.
    pub(super) fn watch(&self, mut viewer: Child) -> std::io::Result<()> {
        let sender = self.sender.clone();
        std::thread::Builder::new().spawn(move || {
            let _ = viewer.wait();
            let _ = sender.send(Event::ViewerEnded);
        })?;
        Ok(())
    }

    /// What ssh said on its stderr, once it has ended, or what there is of it.
    pub(super) fn said(&mut self) -> Said {
        let _ = self.ssh.ended_within(SETTLE);
        self.stderr.settled(SETTLE)
    }

    /// Closes ssh's stdin, which ends the script on the host and then ssh, and gives it `limit` for
    /// that. It is ended after it.
    pub(super) fn close(mut self, limit: Duration) {
        self.stdin = None;
        let _ = self.ssh.ended_within(limit);
    }
}

/// Whether a line is an answer, and which. Any other line of the host's is passed over.
fn answer(line: &[u8]) -> Option<bool> {
    let line = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line);
    match line.strip_suffix(b"\r").unwrap_or(line) {
        b"ok" => Some(true),
        b"failed" => Some(false),
        _ => None,
    }
}

/// Puts a stream's pieces together into lines, keeping no more than [`LINE`] bytes of one.
#[derive(Default)]
struct Lines(Vec<u8>);

impl Lines {
    fn add(&mut self, more: &[u8], mut each: impl FnMut(&[u8])) {
        for &byte in more {
            if byte == b'\n' {
                each(&self.0);
                self.0.clear();
            } else if self.0.len() < LINE {
                self.0.push(byte);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_keeps_its_last_bytes_and_says_that_it_was_cut() {
        let stream = Stream::default();
        stream.add(&vec![b'a'; KEPT]);
        assert!(!stream.settled(Duration::ZERO).cut);
        stream.add(b"bc");
        stream.close();
        let said = stream.settled(Duration::from_secs(60));
        assert!(said.cut && said.bytes.len() == KEPT && said.bytes.ends_with(b"abc"));
    }

    #[test]
    fn what_ssh_says_of_its_port_is_read_from_the_end_of_a_line() {
        let forwarded = Forwarded {
            is_its_own: "port 500 is mine.".to_string(),
            is_not: ["not listen to port: 500".to_string(), "No.".to_string()],
        };
        for (line, want) in [
            ("debug1: port 500 is mine.\r", Some(Port::Opened)),
            ("debug1: port 500 is mine. x", None),
            ("f: could not listen to port: 500\r", Some(Port::NotOpened)),
            ("f: could not listen to port: 5000", None),
            ("No.", Some(Port::NotOpened)),
            ("", None),
        ] {
            assert_eq!(forwarded.read(line.as_bytes()), want, "{line:?}");
        }
    }

    #[test]
    fn what_was_said_of_the_port_outlives_the_bytes_and_a_closed_stream_said_nothing() {
        for (said, later) in [
            (Port::Opened, Port::NotOpened),
            (Port::NotOpened, Port::Opened),
        ] {
            let stream = Stream::default();
            assert_eq!(stream.port(Duration::ZERO), None);
            stream.decide(said);
            stream.add(&vec![b'a'; 2 * KEPT]);
            stream.decide(later);
            stream.close();
            assert_eq!(stream.port(Duration::ZERO), Some(said));
        }
        let silent = Stream::default();
        silent.close();
        assert_eq!(silent.port(Duration::from_secs(60)), Some(Port::Unsaid));
    }

    #[test]
    fn lines_are_put_together_from_any_pieces_and_bounded() {
        let mut lines = Lines::default();
        let mut got: Vec<Vec<u8>> = Vec::new();
        for piece in [&b"o"[..], b"k\r\nfai", b"led\n\nx"] {
            lines.add(piece, |line| got.push(line.to_vec()));
        }
        assert_eq!(got, [&b"ok\r"[..], b"failed", b""]);
        got.clear();
        lines.add(&vec![b'y'; 5 * LINE], |line| got.push(line.to_vec()));
        lines.add(b"\n", |line| got.push(line.to_vec()));
        assert_eq!(got.iter().map(Vec::len).collect::<Vec<_>>(), [LINE]);
    }

    #[test]
    fn an_answer_is_ok_or_failed_alone() {
        for (line, want) in [
            (&b"ok"[..], Some(true)),
            (b"ok\r", Some(true)),
            (b"\xef\xbb\xbfok", Some(true)),
            (b"failed\r", Some(false)),
            (b"OK", None),
            (b"ok then", None),
            (b"", None),
        ] {
            assert_eq!(answer(line), want);
        }
    }
}
