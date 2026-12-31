//! Full-duplex traffic for one child. The request thread alone writes frames.
//! Each pipe has its own thread so that a blocked write never holds up a read.

use crate::process::Tree;
use crate::wire::{BEAT, Input, frame};
use std::io::{self, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

enum Event {
    Output(u8, Vec<u8>),
    Drained,
    Lost,
}

fn output(mut pipe: impl Read, kind: u8, send: &SyncSender<Event>) {
    let mut buffer = [0; 16_384];
    loop {
        let event = match pipe.read(&mut buffer) {
            Ok(0) => Event::Drained,
            Ok(n) => Event::Output(kind, buffer[..n].to_vec()),
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => Event::Lost,
        };
        let done = !matches!(event, Event::Output(..));
        if send.send(event).is_err() || done {
            return;
        }
    }
}

fn write_stdin(mut pipe: impl Write, chunks: &Receiver<Vec<u8>>) {
    while let Ok(chunk) = chunks.recv() {
        if pipe.write_all(&chunk).is_err() {
            // A client may still be streaming to a command that needs no input.
            break;
        }
    }
}

fn read_stdin(mut input: Input, chunks: SyncSender<Vec<u8>>) {
    loop {
        match input.next() {
            Ok(Some(chunk)) => {
                if input.forward(&chunks, chunk).is_err() {
                    return;
                }
            }
            Ok(None) => {
                drop(chunks);
                input.wait_for_close();
                return;
            }
            Err(_) => return,
        }
    }
}

fn lost() -> io::Error {
    io::Error::from(ErrorKind::ConnectionAborted)
}

pub(super) fn run(stream: &TcpStream, input: Input, mut tree: Tree) -> io::Result<u32> {
    let stdin = tree.child.stdin.take().ok_or_else(lost)?;
    let stdout = tree.child.stdout.take().ok_or_else(lost)?;
    let stderr = tree.child.stderr.take().ok_or_else(lost)?;

    // All queues are bounded. Back pressure affects this connection only.
    let (events, incoming) = sync_channel(8);
    let (chunks, writes) = sync_channel(4);
    let out = events.clone();
    let err = events.clone();
    thread::Builder::new().spawn(move || output(stdout, b'o', &out))?;
    thread::Builder::new().spawn(move || output(stderr, b'r', &err))?;
    thread::Builder::new().spawn(move || write_stdin(stdin, &writes))?;
    thread::Builder::new().spawn(move || {
        read_stdin(input, chunks);
        let _ = events.send(Event::Lost);
    })?;

    let mut beat = Instant::now() + BEAT;
    let mut drained = 0;
    loop {
        let now = Instant::now();
        if now >= beat {
            frame(stream, b'k', &[])?;
            beat = Instant::now() + BEAT;
        }
        // Wait for both EOFs before the exit frame. Conversely, a child can
        // close both streams long before it ends, while still needing cancellation.
        let mut left = beat.saturating_duration_since(now);
        if drained == 2 {
            if let Some(status) = tree.child.try_wait()? {
                tree.finished();
                return Ok(status.code().unwrap_or(-1) as u32);
            }
            left = left.min(Duration::from_millis(25));
        }
        match incoming.recv_timeout(left) {
            Ok(Event::Output(kind, bytes)) => frame(stream, kind, &bytes)?,
            Ok(Event::Drained) => drained += 1,
            Err(RecvTimeoutError::Timeout) => {}
            Ok(Event::Lost) | Err(RecvTimeoutError::Disconnected) => return Err(lost()),
        }
    }
}
