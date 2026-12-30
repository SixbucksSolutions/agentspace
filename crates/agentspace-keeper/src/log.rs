//! Log lines (docs/keeper.md, Log lines; docs/state.md, The keeper's logs).

// The options that open a log give themselves again, and a holder's log is read for what it says,
// however long it is.
#![warn(unused_results)]

use agentspace_hosts::HostKey;
use agentspace_keeper_api::Clock;
use agentspace_keeper_files::{holder_ssh_log_file_keyed, holder_ssh_log_rotated_file_keyed};
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// `<state folder>\board-holder.log`.
pub(crate) const LOG: &str = "board-holder.log";
/// A holder's log larger than this is rotated (keeper.md, The holder's log).
pub(crate) const ROTATE_ABOVE: u64 = 1_048_576;
/// What OpenSSH's ssh writes when the host does not give it a port it asked for: `Error: remote port
/// forwarding failed for listen port 8811` under `ExitOnForwardFailure=yes`, and `Warning: ` with the
/// same words without it (D191 F7).
const PORT_REFUSED: &[u8] = b"remote port forwarding failed for listen port";
/// The reason of a `grace` or `backoff` line for a holder whose log holds [`PORT_REFUSED`]
/// (keeper.md, Reasons).
pub(crate) const PORTS_REFUSED_REASON: &str = "The host refused the board's ports.";
/// What the ProxyCommand writes to a connection that may not start its host, when that host is not
/// running (`START_NOT_ALLOWED` of agentspace-ssh-proxy; D252 A10): the part of its line that says so. A
/// test holds the two together.
pub(crate) const START_REFUSED: &str =
    "The host is not running, and this connection may not start it";
/// The reason of a `waiting` line (keeper.md, Reasons).
pub(crate) const WAITING_REASON: &str =
    "The host is not running, and the board's connection does not start it.";
/// The most a keeper reads of a holder's log for one holder. A log past it is rotated at the next
/// pass, and a holder whose log was rotated is not read for.
const READ_AT_MOST: u64 = ROTATE_ABOVE;
/// An open of the log that fails is tried up to 5 times, 50 ms apart.
const OPEN_TRIES: u32 = 5;
const OPEN_GAP: Duration = Duration::from_millis(50);

/// A field's value, with every whitespace character written `_`, and `-` for nothing.
fn field(value: &str) -> String {
    if value.is_empty() {
        return "-".to_string();
    }
    value
        .chars()
        .map(|c| if c.is_whitespace() { '_' } else { c })
        .collect()
}

/// A reason: each run of control characters (U+0000 to U+001F, and U+007F) written as one space,
/// then trimmed; an empty reason is `Unknown.`
pub(crate) fn reason_text(reason: &str) -> String {
    let mut out = String::with_capacity(reason.len());
    let mut in_run = false;
    for c in reason.chars() {
        let control = matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}');
        if control {
            if !in_run {
                out.push(' ');
            }
            in_run = true;
        } else {
            out.push(c);
            in_run = false;
        }
    }
    let trimmed = out.trim();
    if trimmed.is_empty() {
        "Unknown.".to_string()
    } else {
        trimmed.to_string()
    }
}

/// One pass line: `<time> <action> lease=<lease> alias=<alias> pid=<pid>[ reason=<reason>]`,
/// without its LF and without `host=`. An empty `lease`, `alias` or `pid` is written `-`.
pub(crate) fn pass_line(
    time: &str,
    action: &str,
    lease: &str,
    alias: &str,
    pid: &str,
    reason: Option<&str>,
) -> String {
    pass_line_host(time, action, lease, alias, pid, None, reason)
}

/// One pass line with its host: `<time> <action> lease=<lease> alias=<alias> pid=<pid>[
/// host=<host name>][ reason=<reason>]`, without its LF (keeper.md, A pass's line). `host=` comes
/// after `pid` and before `reason`, so every field v0.06 wrote keeps its place; which lines carry
/// it is the caller's.
pub(crate) fn pass_line_host(
    time: &str,
    action: &str,
    lease: &str,
    alias: &str,
    pid: &str,
    host: Option<&str>,
    reason: Option<&str>,
) -> String {
    let mut line = format!(
        "{time} {action} lease={} alias={} pid={}",
        field(lease),
        field(alias),
        field(pid)
    );
    if let Some(h) = host {
        line.push_str(" host=");
        line.push_str(&field(h));
    }
    if let Some(r) = reason {
        line.push_str(" reason=");
        line.push_str(&reason_text(r));
    }
    line
}

/// Appends lines to `board-holder.log`, and writes each line it logged to stdout as well.
pub(crate) struct Logger<'a> {
    path: PathBuf,
    clock: &'a dyn Clock,
    stdout: &'a mut dyn Write,
}

impl<'a> Logger<'a> {
    pub(crate) fn new(state_dir: &Path, clock: &'a dyn Clock, stdout: &'a mut dyn Write) -> Self {
        Logger {
            path: state_dir.join(LOG),
            clock,
            stdout,
        }
    }

    /// Logs one line. The file is opened for this line alone, for appending, so the line lands
    /// whole at the end of the file even with two writers: the system finds the end and writes
    /// in one step. An open that fails is tried up to 5 times, 50 ms apart. A line that is not
    /// written to the file is dropped, and is not written to stdout either.
    pub(crate) fn log(&mut self, line: &str) -> Result<(), io::Error> {
        let mut bytes = Vec::with_capacity(line.len() + 1);
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(b'\n');
        let mut tries = 0;
        let mut file = loop {
            tries += 1;
            match open_append(&self.path) {
                Ok(f) => break f,
                Err(e) if tries >= OPEN_TRIES => return Err(e),
                Err(_) => self.clock.sleep(OPEN_GAP),
            }
        };
        file.write_all(&bytes)?;
        // Stdout is not the record; a failure to write it changes nothing.
        let _ = self.stdout.write_all(&bytes);
        let _ = self.stdout.flush();
        Ok(())
    }
}

/// Opens the log for appending, created if missing, sharing read and write (state.md, The
/// keeper's logs).
fn open_append(path: &Path) -> io::Result<fs::File> {
    let mut options = OpenOptions::new();
    let _ = options.append(true).create(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ | FILE_SHARE_WRITE.
        let _ = options.share_mode(0x1 | 0x2);
    }
    options.open(path)
}

/// Rotates a host's holder log when it is larger than 1 MiB: renames
/// `board-holder-ssh.<host name>.log` to the same name with `.1`, replacing any
/// older one. Says whether it was rotated. A failure to rotate is no rotation, and is not reported
/// (keeper.md, The holder's log).
pub(crate) fn rotate_ssh_log(state_dir: &Path, host: &HostKey) -> bool {
    let from = state_dir.join(holder_ssh_log_file_keyed(host));
    let due = fs::metadata(&from).is_ok_and(|m| m.is_file() && m.len() > ROTATE_ABOVE);
    due && fs::rename(
        &from,
        state_dir.join(holder_ssh_log_rotated_file_keyed(host)),
    )
    .is_ok()
}

/// The length of a host's holder log now: 0 when there is none, and `None` when it is no regular file
/// or cannot be asked.
pub(crate) fn ssh_log_length(state_dir: &Path, host: &HostKey) -> Option<u64> {
    match fs::metadata(state_dir.join(holder_ssh_log_file_keyed(host))) {
        Ok(m) => m.is_file().then_some(m.len()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Some(0),
        Err(_) => None,
    }
}

/// Whether a host's holder log says, from byte `from` on, that the host refused a port (keeper.md, The
/// holder's log; D191 F7). A log that cannot be read, that is no regular file or that is now shorter
/// than `from` says nothing.
pub(crate) fn ports_refused_since(state_dir: &Path, host: &HostKey, from: u64) -> bool {
    says_since(state_dir, host, from, PORT_REFUSED)
}

/// Whether a host's holder log says, from byte `from` on, that the host is not running and that the
/// holder's connection may not start it (keeper.md, The holder's log; D252 A10). A log that says nothing
/// to [`ports_refused_since`] says nothing here.
pub(crate) fn start_refused_since(state_dir: &Path, host: &HostKey, from: u64) -> bool {
    says_since(state_dir, host, from, START_REFUSED.as_bytes())
}

/// Whether these words are in a host's holder log from byte `from` on.
fn says_since(state_dir: &Path, host: &HostKey, from: u64, words: &[u8]) -> bool {
    read_from(&state_dir.join(holder_ssh_log_file_keyed(host)), from)
        .is_ok_and(|bytes| bytes.windows(words.len()).any(|part| part == words))
}

/// A regular file's bytes from `from` on, at most [`READ_AT_MOST`] of them. They need not be UTF-8.
fn read_from(path: &Path, from: u64) -> io::Result<Vec<u8>> {
    // Asked before the open, since opening a pipe would wait for its other end.
    if !fs::metadata(path)?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // The standard library's open shares reading, writing and deleting, so it holds up no holder and
    // no rotation.
    let mut file = fs::File::open(path)?;
    // From past the end of a log that is now shorter, a read gives nothing.
    let _ = file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::new();
    let _ = file.take(READ_AT_MOST).read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pass_line_has_its_fields_in_order() {
        assert_eq!(
            pass_line("2026-11-18T06:01:36Z", "idle", "", "", "", None),
            "2026-11-18T06:01:36Z idle lease=- alias=- pid=-"
        );
        assert_eq!(
            pass_line(
                "2026-11-18T05:07:00Z",
                "started",
                "0b6f4c1e-8d1a-4f0e-9c3b-2a5d7e9f1c44",
                "agentspace-swimcoach-0b6f4c1e",
                "24112",
                None
            ),
            "2026-11-18T05:07:00Z started lease=0b6f4c1e-8d1a-4f0e-9c3b-2a5d7e9f1c44 alias=agentspace-swimcoach-0b6f4c1e pid=24112"
        );
        assert_eq!(
            pass_line(
                "2026-11-18T06:02:06Z",
                "skipped",
                "",
                "",
                "",
                Some("locked")
            ),
            "2026-11-18T06:02:06Z skipped lease=- alias=- pid=- reason=locked"
        );
    }

    #[test]
    fn host_comes_after_pid_and_before_reason() {
        assert_eq!(
            pass_line_host("T", "kept", "l", "a", "7", Some("swimcoach"), None),
            "T kept lease=l alias=a pid=7 host=swimcoach"
        );
        assert_eq!(
            pass_line_host("T", "failed", "", "", "", Some("demo"), Some("x")),
            "T failed lease=- alias=- pid=- host=demo reason=x"
        );
    }

    /// A clock for a logger whose opens never fail.
    struct Still;

    impl Clock for Still {
        fn utc_now_ms(&self) -> i64 {
            0
        }
        fn monotonic(&self) -> Duration {
            Duration::ZERO
        }
        fn sleep(&self, _: Duration) {}
    }

    #[test]
    fn each_line_lands_whole_with_several_writers_at_once() {
        // Each line MUST land whole at the end of the file even when two processes write at once
        // (keeper.md, Log lines). Each writer opens the file for each line, as two passes do.
        let dir = tempfile::Builder::new()
            .prefix("agentspace-keeper-unit-log-")
            .tempdir()
            .expect("A throwaway folder can be made");
        const WRITERS: usize = 4;
        const LINES: usize = 200;
        // Long enough that a line written in two steps would be seen torn.
        let tail = "x".repeat(300);
        std::thread::scope(|scope| {
            for writer in 0..WRITERS {
                let (path, tail) = (dir.path(), tail.as_str());
                let _ = scope.spawn(move || {
                    let mut sink = Vec::new();
                    let mut log = Logger::new(path, &Still, &mut sink);
                    for n in 0..LINES {
                        log.log(&format!("writer={writer} line={n} {tail}"))
                            .expect("The line is logged");
                    }
                });
            }
        });
        let text = std::fs::read_to_string(dir.path().join(LOG)).expect("The log is UTF-8");
        assert!(text.ends_with('\n'));
        let mut seen: Vec<&str> = text.lines().collect();
        assert_eq!(seen.len(), WRITERS * LINES);
        seen.sort_unstable();
        let mut want: Vec<String> = (0..WRITERS)
            .flat_map(|w| (0..LINES).map(move |n| (w, n)))
            .map(|(w, n)| format!("writer={w} line={n} {tail}"))
            .collect();
        want.sort_unstable();
        assert_eq!(seen, want);
    }

    /// ssh's own line for a refused port, as OpenSSH writes it under `ExitOnForwardFailure=yes`. It is
    /// written out here, never taken from the constant, so an edit of either is seen (D191 F7).
    const REFUSED: &str = "Error: remote port forwarding failed for listen port 8811\r\n";

    fn demo() -> HostKey {
        HostKey::linux_arm64("demo")
    }

    /// A throwaway state folder whose `demo` holder log holds these bytes.
    fn logged(bytes: &[u8]) -> tempfile::TempDir {
        let dir = tempfile::Builder::new()
            .prefix("agentspace-keeper-unit-refused-")
            .tempdir()
            .expect("A throwaway folder can be made");
        fs::write(dir.path().join("board-holder-ssh.demo.log"), bytes).unwrap();
        dir
    }

    #[test]
    fn sshs_words_for_a_refused_port_are_found_and_no_others() {
        let said = |text: &str| ports_refused_since(logged(text.as_bytes()).path(), &demo(), 0);
        assert!(said(REFUSED));
        assert!(said(
            "Warning: remote port forwarding failed for listen port 53147\n"
        ));
        for other in [
            "",
            "Connection reset by 192.0.2.1 port 22\r\n",
            "Error: remote port forwarding failed for listen path /tmp/x\n",
            "Error: remote port forwarding failed\n",
            "channel_setup_fwd_listener_tcpip: cannot listen to port: 8811\n",
        ] {
            assert!(!said(other), "{other:?} is not a refused port");
        }
    }

    /// The keeper finds the ProxyCommand's own line, which is written out here too, so that neither
    /// program's words can change alone (D252 A10).
    #[test]
    fn the_proxy_commands_words_for_a_host_it_may_not_start_are_found_and_no_others() {
        const LINE: &str = "agentspace: The host is not running, and this connection may not start it; no connection was opened.";
        assert_eq!(agentspace_ssh_proxy::gate::START_NOT_ALLOWED, LINE);
        let said = |text: &str| start_refused_since(logged(text.as_bytes()).path(), &demo(), 0);
        assert!(said(LINE));
        assert!(said(&format!(
            "Starting.\r\n{LINE}\r\nConnection closed\r\n"
        )));
        for other in [
            "",
            REFUSED,
            agentspace_ssh_proxy::gate::NO_LIVE_LEASE,
            "Connection reset by 192.0.2.1 port 22\r\n",
        ] {
            assert!(!said(other), "{other:?} is not that refusal");
        }
        let dir = logged(LINE.as_bytes());
        let from = |at| start_refused_since(dir.path(), &demo(), at);
        // "agentspace: " is 12 bytes, so the words begin at byte 12.
        assert_eq!([from(12), from(13)], [true, false]);
        assert!(!ports_refused_since(dir.path(), &demo(), 0));
    }

    #[test]
    fn a_refusal_is_read_from_the_byte_given_and_among_any_bytes() {
        let mut bytes = b"\xff\xfe\x00".to_vec();
        bytes.extend_from_slice(REFUSED.as_bytes());
        bytes.extend_from_slice(b"\xc3\x28 later text");
        let dir = logged(&bytes);
        let said = |from| ports_refused_since(dir.path(), &demo(), from);
        // "Error: " is 7 bytes, so the words begin at byte 10.
        assert_eq!([said(0), said(3), said(10)], [true, true, true]);
        assert_eq!([said(11), said(bytes.len() as u64)], [false, false]);
        assert!(!said(bytes.len() as u64 + 1), "Past the end is nothing");
    }

    #[test]
    fn a_refusal_past_one_mib_from_the_start_is_not_read() {
        let words = REFUSED.trim_end().strip_suffix(" 8811").unwrap();
        let mut bytes = vec![b'x'; 1_048_576 - words.len()];
        bytes.extend_from_slice(words.as_bytes());
        assert_eq!(bytes.len(), 1_048_576);
        assert!(ports_refused_since(logged(&bytes).path(), &demo(), 0));
        bytes.insert(0, b'x');
        assert!(!ports_refused_since(logged(&bytes).path(), &demo(), 0));
        assert!(ports_refused_since(logged(&bytes).path(), &demo(), 1));
    }

    #[test]
    fn a_logs_length_is_0_when_missing_and_unknown_when_it_is_no_file() {
        let dir = logged(b"four");
        assert_eq!(ssh_log_length(dir.path(), &demo()), Some(4));
        let log = dir.path().join("board-holder-ssh.demo.log");
        fs::remove_file(&log).unwrap();
        assert_eq!(ssh_log_length(dir.path(), &demo()), Some(0));
        fs::create_dir(&log).unwrap();
        assert_eq!(ssh_log_length(dir.path(), &demo()), None);
        assert!(!ports_refused_since(dir.path(), &demo(), 0));
    }

    /// Opening a pipe waits for its other end, so a log that is one MUST be passed over before the
    /// open.
    #[cfg(unix)]
    #[test]
    fn a_log_that_is_a_pipe_is_not_opened() {
        let dir = logged(b"");
        let log = dir.path().join("board-holder-ssh.demo.log");
        fs::remove_file(&log).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&log).status();
        assert!(made.is_ok_and(|s| s.success()), "The pipe is made");
        let (tell, told) = std::sync::mpsc::channel();
        let state = dir.path().to_path_buf();
        let _ = std::thread::spawn(move || tell.send(ports_refused_since(&state, &demo(), 0)));
        assert_eq!(told.recv_timeout(Duration::from_secs(10)), Ok(false));
    }

    #[test]
    fn whitespace_in_a_value_is_an_underscore() {
        assert_eq!(
            pass_line("T", "kept", "a b", "c\td\u{a0}e", "1", None),
            "T kept lease=a_b alias=c_d_e pid=1"
        );
    }

    #[test]
    fn a_reason_folds_control_runs_trims_and_is_never_empty() {
        assert_eq!(reason_text("a\r\n\tb\u{7f}c"), "a b c");
        assert_eq!(reason_text("  \n x \r\n"), "x");
        assert_eq!(reason_text(""), "Unknown.");
        assert_eq!(reason_text("\r\n"), "Unknown.");
        assert_eq!(reason_text("a  b"), "a  b");
    }
}
