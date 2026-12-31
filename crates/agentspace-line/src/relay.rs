//! Full-duplex traffic for one child. The request thread alone writes frames.
//! Each pipe has its own thread so that a blocked write never holds up a read.

use crate::process::Tree;
use crate::wire::{BEAT, Input, frame};
use std::io::{self, ErrorKind, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

enum Event {
    Output(u8, Vec<u8>),
    Drained,
    PipeError,
    Probe,
    Lost,
}

fn output(mut pipe: impl Read, kind: u8, send: &SyncSender<Event>) {
    let mut buffer = [0; 16_384];
    loop {
        let event = match pipe.read(&mut buffer) {
            Ok(0) => Event::Drained,
            Ok(n) => Event::Output(kind, buffer[..n].to_vec()),
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => Event::PipeError,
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

fn read_stdin(mut input: Input, chunks: SyncSender<Vec<u8>>, events: &SyncSender<Event>) {
    loop {
        match input.next() {
            Ok(Some(chunk)) => {
                if input
                    .forward(&chunks, chunk, || {
                        let _ = events.try_send(Event::Probe);
                    })
                    .is_err()
                {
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

pub(super) fn run(
    stream: &TcpStream,
    input: Input,
    mut tree: Tree,
    cli: bool,
    closed: std::sync::mpsc::Sender<()>,
) -> io::Result<u32> {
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
    let wake = stream.try_clone()?;
    thread::Builder::new().spawn(move || {
        read_stdin(input, chunks, &events);
        let _ = closed.send(());
        // Wake even a blocked output write on a malformed frame or lost peer.
        let _ = wake.shutdown(Shutdown::Both);
        let _ = events.send(Event::Lost);
    })?;

    let mut beat = Instant::now() + BEAT;
    let mut drained = 0;
    let mut deadline = None;
    loop {
        let now = Instant::now();
        if drained == 2
            && let Some(status) = tree.child.try_wait()?
        {
            tree.finished();
            return if deadline.is_some() {
                Err(lost())
            } else {
                Ok(status.code().unwrap_or(-1) as u32)
            };
        }
        let mut left = deadline.unwrap_or(beat).saturating_duration_since(now);
        if drained == 2 {
            left = left.min(Duration::from_millis(25));
        }
        let failed = if deadline.is_some_and(|end| now >= end) {
            return Err(lost());
        } else if deadline.is_none() && now >= beat {
            beat = now + BEAT;
            frame(stream, b'k', &[]).is_err()
        } else {
            match incoming.recv_timeout(left) {
                Ok(Event::Output(kind, bytes)) => {
                    deadline.is_none() && frame(stream, kind, &bytes).is_err()
                }
                Ok(Event::Probe) => deadline.is_none() && frame(stream, b'k', &[]).is_err(),
                Ok(Event::PipeError) => {
                    drained += 1;
                    true
                }
                Ok(Event::Drained) => {
                    drained += 1;
                    false
                }
                Err(RecvTimeoutError::Timeout) => false,
                Err(RecvTimeoutError::Disconnected) if drained == 2 => {
                    thread::sleep(left);
                    false
                }
                Ok(Event::Lost) => true,
                Err(RecvTimeoutError::Disconnected) => return Err(lost()),
            }
        };
        if failed {
            if !cli {
                return Err(lost());
            }
            // Releasing or resizing the caller can end the very connection
            // carrying the answer. Keep draining until the CLI starts its
            // detached work and exits, or the minute is up (Y14).
            let _ = deadline.get_or_insert_with(|| Instant::now() + Duration::from_secs(60));
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
}
