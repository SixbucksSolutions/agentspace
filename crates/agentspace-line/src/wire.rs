//! D262 P2 and the two-way start in Y10. RFC 2119 keywords denote requirements.

use serde::Deserialize;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

const MAX: usize = 65_536;
pub(super) const BEAT: Duration = Duration::from_secs(10);

/// The only two first lines. Serde checks repeated fields, even those with two
/// spellings using JSON escapes. Nothing here supplies the identity of the caller.
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum Request {
    Args { v: u8, args: Vec<String> },
    Ssh { v: u8, ssh: Remote },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Remote {
    pub(super) host: String,
    pub(super) command: String,
}

impl Request {
    pub(super) fn parse(line: &[u8]) -> Option<Self> {
        // Serde can also read a struct as a positional array. P2 requires
        // objects at both levels, even for a pair of otherwise valid strings.
        let shape: serde_json::Value = serde_json::from_slice(line).ok()?;
        if !shape.is_object() || shape.get("ssh").is_some_and(|s| !s.is_object()) {
            return None;
        }
        let request = serde_json::from_slice(line).ok()?;
        match &request {
            Self::Args { v: 1, args } if args.iter().all(|a| !a.contains('\0')) => Some(request),
            Self::Ssh { v: 1, ssh } if !ssh.host.contains('\0') && !ssh.command.contains('\0') => {
                Some(request)
            }
            _ => None,
        }
    }

    /// Only fixed labels reach asked.log, even for a command the CLI refuses.
    pub(super) fn label(&self) -> &'static str {
        let Self::Args { args, .. } = self else {
            return "ssh";
        };
        let first = args.first().map_or("", String::as_str);
        let second = args.get(1).map_or("", String::as_str);
        match (
            first.to_ascii_lowercase().as_str(),
            second.to_ascii_lowercase().as_str(),
        ) {
            ("lease", "create") => "lease.create",
            ("lease", "get") => "lease.get",
            ("lease", "list") => "lease.list",
            ("lease", "renew") => "lease.renew",
            ("lease", "release") => "lease.release",
            ("lease", "resize") => "lease.resize",
            ("lease", "touch") => "lease.touch",
            ("project", "show") => "project.show",
            ("project", "create") => "project.create",
            ("project", "limits") => "project.limits",
            ("copy", "make") => "copy.make",
            ("copy", "list") => "copy.list",
            ("copy", "delete") => "copy.delete",
            ("guide", _) => "guide",
            ("ssh", _) => "ssh",
            ("--help" | "-h", _) => "help",
            _ => "other",
        }
    }
}

pub(super) fn frame(mut stream: &TcpStream, kind: u8, data: &[u8]) -> io::Result<()> {
    let len = u32::try_from(data.len()).map_err(io::Error::other)?;
    let mut head = [kind; 5];
    head[1..].copy_from_slice(&len.to_be_bytes());
    stream.write_all(&head)?;
    stream.write_all(data)
}

fn invalid() -> io::Error {
    io::Error::from(io::ErrorKind::InvalidData)
}

/// An absolute deadline for each part of the handshake. One byte every few
/// seconds cannot keep a slot occupied. During the command stdin may be idle.
struct Incoming {
    socket: TcpStream,
    until: Option<Instant>,
}

impl Read for Incoming {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(until) = self.until {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(io::Error::from(io::ErrorKind::TimedOut));
            }
            self.socket.set_read_timeout(Some(left))?;
        }
        self.socket.read(buf)
    }
}

pub(super) struct Input(BufReader<Incoming>);

impl Input {
    pub(super) fn start(socket: &TcpStream) -> io::Result<(Self, Request)> {
        let mut reader = BufReader::new(Incoming {
            socket: socket.try_clone()?,
            until: Some(Instant::now() + BEAT),
        });
        let mut line = Vec::new();
        reader
            .by_ref()
            .take(MAX as u64)
            .read_until(b'\n', &mut line)?;
        if !line.ends_with(b"\n") {
            return Err(invalid());
        }
        let request = Request::parse(&line).ok_or_else(invalid)?;
        Ok((Self(reader), request))
    }

    pub(super) fn confirm(&mut self) -> io::Result<()> {
        frame(&self.0.get_ref().socket, b'k', &[])?;
        self.0.get_mut().until = Some(Instant::now() + BEAT);
        let mut head = [0; 5];
        self.0.read_exact(&mut head)?;
        if head != [b'i', 0, 0, 0, 0] {
            return Err(invalid());
        }
        self.0.get_mut().until = None;
        self.0.get_ref().socket.set_read_timeout(None)
    }

    pub(super) fn next(&mut self) -> io::Result<Option<Vec<u8>>> {
        let mut kind = [0];
        self.0.read_exact(&mut kind)?;
        let mut len = [0; 4];
        self.0.read_exact(&mut len)?;
        let n = u32::from_be_bytes(len) as usize;
        match (kind[0], n) {
            (b'e', 0) => Ok(None),
            (b'i', 0..=MAX) => {
                let mut data = vec![0; n];
                self.0.read_exact(&mut data)?;
                Ok(Some(data))
            }
            _ => Err(invalid()),
        }
    }

    /// Even after stdin ends the host keeps the socket open to hear the answer.
    /// A further byte, an error and EOF all mean the command has lost its reader.
    pub(super) fn wait_for_close(&mut self) {
        let _ = self.0.read_exact(&mut [0]);
    }

    /// Wait for a full pipe without losing sight of a client that disconnects.
    /// Only this thread reads the socket, including when looking ahead.
    pub(super) fn forward(
        &self,
        chunks: &std::sync::mpsc::SyncSender<Vec<u8>>,
        mut chunk: Vec<u8>,
        probe: impl Fn(),
    ) -> io::Result<()> {
        use std::sync::mpsc::TrySendError;
        let socket = &self.0.get_ref().socket;
        let pause = Duration::from_millis(20);
        let mut last_probe = Instant::now();
        loop {
            match chunks.try_send(chunk) {
                Ok(()) | Err(TrySendError::Disconnected(_)) => return Ok(()),
                Err(TrySendError::Full(data)) => chunk = data,
            }
            // A FIN may itself be queued behind unread input. Ask the
            // sole frame writer to test the return path under back pressure.
            if last_probe.elapsed() >= Duration::from_millis(500) {
                probe();
                last_probe = Instant::now();
            }
            socket.set_read_timeout(Some(pause))?;
            let result = socket.peek(&mut [0]);
            socket.set_read_timeout(None)?;
            match result {
                Ok(0) => return Err(io::Error::from(io::ErrorKind::UnexpectedEof)),
                Ok(_) => std::thread::sleep(pause),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::Interrupted
                    ) => {}
                Err(e) => return Err(e),
            }
        }
    }
}
