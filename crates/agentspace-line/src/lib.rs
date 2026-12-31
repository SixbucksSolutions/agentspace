//! The keeper's end of a holder's third forward (D261 G2, G3, G6 and D262 P1–P4).
//!
//! RFC 2119 keywords denote requirements. A port belongs to one host. The host
//! MUST NOT supply its identity through the request. A private accept loop,
//! limits and worker threads keep a slow connection off the keeper's pass.

mod process;
mod relay;
mod ssh;
mod wire;

use agentspace_values::HostKey;
pub use ssh::unambiguous;
use std::collections::{HashMap, VecDeque};
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use wire::{BEAT, Input, Request, frame};

/// The most time a retiring holder gives its listener to finish replies (#0738).
pub const DRAIN_BOUND: Duration = Duration::from_secs(15);

const BUSY: &[u8] =
    b"agentspace: Too many requests from this host. Nothing was done. Try again in a minute.\n";
const UNAVAILABLE: &[u8] = b"agentspace: The laptop cannot run this now. Nothing was done.\n";

/// An IPv4 loopback listener for one host. Dropping it releases the port
/// and disconnects the requests it accepted.
pub struct Listener {
    port: u16,
    service: Arc<Endpoint>,
    worker: Option<JoinHandle<()>>,
}

/// One allowance per host for the watcher's lifetime. Replacing a holder
/// does not reset its rolling minute or give back slots of CLIs still ending.
#[derive(Default)]
pub struct Quotas(HashMap<HostKey, Arc<Mutex<Limits>>>);

impl Quotas {
    /// An exact port on restart, or zero to ask the system for a free one.
    pub fn bind(
        &mut self,
        host: HostKey,
        port: u16,
        state_dir: &Path,
        cli: &Path,
        ssh: &Path,
    ) -> io::Result<Listener> {
        if HostKey::parse_supported(&host.host_name()).as_ref() != Some(&host) {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        let port = socket.local_addr()?.port();
        socket.set_nonblocking(true)?;
        let endpoint = Arc::new(Endpoint {
            ending: AtomicBool::new(false),
            answers: Answers::default(),
            limits: Arc::clone(self.0.entry(host.clone()).or_default()),
            host,
            state_dir: state_dir.to_owned(),
            cli: cli.to_owned(),
            ssh: ssh.to_owned(),
        });
        let service = Arc::clone(&endpoint);
        let worker = thread::Builder::new().spawn(move || accept(&socket, &endpoint))?;
        Ok(Listener {
            port,
            service,
            worker: Some(worker),
        })
    }
}

impl Listener {
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Stop admitting requests before ending this holder. Return as soon as
    /// the last reply finishes. Return false at the bound for a stalled peer.
    pub fn drain(&self, bound: Duration) -> bool {
        self.service.answers.drain(bound)
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.service.ending.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}

fn accept(socket: &TcpListener, endpoint: &Arc<Endpoint>) {
    // Leave room for new clients to get the over-limit answer while all
    // 16 slots are busy. Bound even peers that never send their first line.
    let mut clients = Vec::<Weak<TcpStream>>::new();
    while !endpoint.ending.load(Ordering::Acquire) {
        clients.retain(|client| client.strong_count() > 0);
        if clients.len() < 32
            && let Ok((stream, _)) = socket.accept()
        {
            let stream = Arc::new(stream);
            clients.push(Arc::downgrade(&stream));
            let service = Arc::clone(endpoint);
            let _ = thread::Builder::new().spawn(move || {
                let _ = service.answer(&stream);
                let _ = stream.shutdown(Shutdown::Both);
            });
        } else {
            thread::park_timeout(Duration::from_millis(10));
        }
    }
    for client in clients.iter().filter_map(Weak::upgrade) {
        let _ = client.shutdown(Shutdown::Both);
    }
}

#[derive(Default)]
struct Limits {
    active: usize,
    starts: VecDeque<Instant>,
}

impl Limits {
    fn enter(&mut self, now: Instant) -> bool {
        while self
            .starts
            .front()
            .is_some_and(|then| now.duration_since(*then) >= Duration::from_secs(60))
        {
            let _ = self.starts.pop_front();
        }
        if self.active >= 16 || self.starts.len() >= 60 {
            return false;
        }
        self.starts.push_back(now);
        self.active += 1;
        true
    }
}

struct Slot<'a>(&'a Mutex<Limits>);

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        if let Ok(mut limits) = self.0.lock() {
            limits.active -= 1;
        }
    }
}

// Admission and the decision to stop share a mutex. No child can be
// started without first reserving its answer on this particular listener.
#[derive(Default)]
struct Answers {
    state: Mutex<Admission>,
    finished: Condvar,
}

#[derive(Default)]
struct Admission {
    closed: bool,
    active: usize,
}

struct Answer<'a>(&'a Answers);

impl Answers {
    fn begin(&self) -> Option<Answer<'_>> {
        let mut state = self.state.lock().ok()?;
        if state.closed {
            return None;
        }
        state.active += 1;
        Some(Answer(self))
    }

    fn drain(&self, bound: Duration) -> bool {
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        state.closed = true;
        self.finished
            .wait_timeout_while(state, bound, |s| s.active > 0)
            .is_ok_and(|(state, _)| state.active == 0)
    }
}

impl Drop for Answer<'_> {
    fn drop(&mut self) {
        if let Ok(mut state) = self.0.state.lock() {
            state.active -= 1;
            if state.active == 0 {
                self.0.finished.notify_all();
            }
        }
    }
}

struct Endpoint {
    ending: AtomicBool,
    answers: Answers,
    host: HostKey,
    state_dir: PathBuf,
    cli: PathBuf,
    ssh: PathBuf,
    limits: Arc<Mutex<Limits>>,
}

impl Endpoint {
    fn slot(&self) -> Option<Slot<'_>> {
        let mut limits = self.limits.lock().ok()?;
        limits.enter(Instant::now()).then(|| Slot(&self.limits))
    }

    fn command(&self, request: &Request) -> Result<Command, Vec<u8>> {
        match request {
            Request::Args { args, .. } => {
                let mut command = Command::new(&self.cli);
                let _ = command
                    .arg("--asked-by")
                    .arg(self.host.host_name())
                    .args(args);
                Ok(command)
            }
            Request::Ssh { ssh, .. } => ssh::command(
                &self.state_dir,
                &self.ssh,
                &self.host.project,
                &ssh.host,
                &ssh.command,
            ),
        }
    }

    fn answer(&self, stream: &TcpStream) -> io::Result<()> {
        let start = Instant::now();
        stream.set_nonblocking(false)?;
        stream.set_nodelay(true)?;
        stream.set_write_timeout(Some(BEAT))?;
        let (input, request) = Input::start(stream)?;
        let Some(_answer) = self.answers.begin() else {
            return Ok(());
        };
        let slot = self.slot();
        let (closed, peer) = mpsc::channel();
        // The mutex was released before any file access, network I/O or spawn.
        let result = if slot.is_some() {
            self.run(stream, input, &request, closed)
        } else {
            drop(closed);
            refusal(stream, BUSY, 69)
        };
        // An incomplete handshake has no reply. Only after the go-ahead
        // can a lost connection leave the command's outcome unknown.
        let exit = match &result {
            Ok(Some(code)) => *code,
            Ok(None) => 69,
            Err(_) => 75,
        };
        self.log(request.label(), exit, start.elapsed());
        if let Some(code) = result? {
            frame(stream, b'x', &code.to_be_bytes())?;
            // A local write can still be queued inside ssh. Both host
            // clients close their socket after reading the exit frame.
            if matches!(request.label(), "lease.release" | "lease.resize") {
                let _ = stream.shutdown(Shutdown::Write);
                let _ = peer.recv_timeout(DRAIN_BOUND);
            }
        }
        Ok(())
    }

    fn run(
        &self,
        stream: &TcpStream,
        mut input: Input,
        request: &Request,
        closed: mpsc::Sender<()>,
    ) -> io::Result<Option<u32>> {
        let mut command = match self.command(request) {
            Ok(cmd) => cmd,
            Err(message) => return refusal(stream, &message, 3),
        };
        let executable = Path::new(command.get_program());
        // A batch file would put host words through cmd.exe.
        if !executable.is_file()
            || cfg!(windows)
                && !executable
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        {
            return refusal(stream, UNAVAILABLE, 69);
        }
        if input.confirm().is_err() {
            return Ok(None);
        }
        // After the go, a slow reader may pause for as long as it needs.
        stream.set_write_timeout(None)?;
        // A lease can have ended while the peer waited to send its go-ahead.
        if matches!(request, Request::Ssh { .. }) {
            command = match self.command(request) {
                Ok(cmd) => cmd,
                Err(message) => return refusal(stream, &message, 3),
            };
        }
        if self.ending.load(Ordering::Acquire) {
            return Ok(None);
        }
        let Ok(tree) = process::Tree::spawn(&mut command) else {
            return refusal(stream, UNAVAILABLE, 69);
        };
        relay::run(
            stream,
            input,
            tree,
            matches!(request, Request::Args { .. }),
            closed,
        )
        .map(Some)
    }

    fn log(&self, label: &'static str, exit: u32, elapsed: Duration) {
        let time = agentspace_state::format_time(agentspace_state::now());
        let host = self.host.host_name();
        let ms = elapsed.as_millis();
        let line = format!("{time} host={host} command={label} exit={exit} ms={ms}\n");
        // One append, with no part of the request or of an error in it.
        if let Ok(mut log) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.state_dir.join("asked.log"))
        {
            let _ = log.write_all(line.as_bytes());
        }
    }
}

fn refusal(stream: &TcpStream, message: &[u8], code: u32) -> io::Result<Option<u32>> {
    for chunk in message.chunks(16_384) {
        frame(stream, b'r', chunk)?;
    }
    Ok(Some(code))
}

#[cfg(test)]
mod tests {
    use super::{Duration, Instant, Limits, Request};

    #[test]
    fn the_minute_rolls_from_each_request_in_turn() {
        let mut limits = Limits::default();
        let start = Instant::now();
        for offset in 0..60 {
            assert!(limits.enter(start + Duration::from_secs(offset)));
            limits.active -= 1;
        }
        assert!(!limits.enter(start + Duration::from_millis(59_999)));
        assert!(limits.enter(start + Duration::from_secs(60)));
        assert!(!limits.enter(start + Duration::from_secs(60)));
        assert!(limits.enter(start + Duration::from_secs(61)));
    }

    #[test]
    fn no_positional_arrays_or_embedded_nuls_in_a_command() {
        for line in [
            br#"[1,["lease","list"]]"#.as_slice(),
            br#"{"v":1,"ssh":["worker","command"]}"#,
            br#"{"v":1,"args":["a\u0000b"]}"#,
            br#"{"v":1,"ssh":{"host":"worker","command":"a\u0000b"}}"#,
        ] {
            assert!(Request::parse(line).is_none());
        }
        assert!(Request::parse(br#"{"v":1,"args":["lease","list"]}"#).is_some());
    }
}
