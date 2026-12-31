//! D261 G3, G6, G7 and D262 P1 to P4 on real loopback sockets. Both programs
//! are copies of the Rust stand-in. No test calls the installed CLI or ssh.

#![forbid(unsafe_code)]

use agentspace_line::{Listener, Quotas};
use agentspace_state::{format_time, now};
use agentspace_values::HostKey;
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const BOUND: Duration = Duration::from_secs(10);
const LIST: &str = r#"{"v":1,"args":["lease","list"]}"#;
const RATE: &[u8] =
    b"agentspace: Too many requests from this host. Nothing was done. Try again in a minute.";

struct Lab {
    quotas: std::cell::RefCell<Quotas>,
    dir: tempfile::TempDir,
    program: PathBuf,
}

impl Lab {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        File::create(dir.path().join("starts")).unwrap();
        let program = dir.path().join("line-test.exe");
        let source = env!("CARGO_BIN_EXE_agentspace-line-stand-in");
        // A child does the copy on Unix so a concurrent spawn cannot inherit
        // a writer of the executable and cause ETXTBSY (#0595).
        #[cfg(unix)]
        assert!(
            std::process::Command::new("/bin/cp")
                .arg(source)
                .arg(&program)
                .output()
                .is_ok_and(|output| output.status.success())
        );
        #[cfg(not(unix))]
        assert!(fs::copy(source, &program).is_ok());
        Self {
            dir,
            program,
            quotas: std::cell::RefCell::default(),
        }
    }

    fn bind(&self, key: HostKey) -> Listener {
        self.quotas
            .borrow_mut()
            .bind(key, 0, self.dir.path(), &self.program, &self.program)
            .unwrap()
    }

    fn starts(&self) -> u64 {
        self.dir.path().join("starts").metadata().unwrap().len()
    }

    fn log(&self, count: usize) -> String {
        let path = self.dir.path().join("asked.log");
        let mut text = String::new();
        wait_until(|| {
            text = fs::read_to_string(&path).unwrap_or_default();
            text.lines().count() >= count
        });
        assert!(text.lines().count() == count);
        text
    }

    fn leases(&self, records: &[Value]) {
        let bytes = serde_json::to_vec(&json!({"version":0,"leases":records})).unwrap();
        assert!(
            agentspace_state::parse(&bytes).is_ok(),
            "Invalid test state"
        );
        fs::write(self.dir.path().join("leases.json"), bytes).unwrap();
    }
}

#[track_caller]
fn wait_until(mut ready: impl FnMut() -> bool) {
    let end = Instant::now() + BOUND;
    while !ready() {
        assert!(Instant::now() < end, "Expected state did not arrive");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn connect(listener: &Listener) -> TcpStream {
    let socket = TcpStream::connect((Ipv4Addr::LOCALHOST, listener.port())).unwrap();
    socket.set_read_timeout(Some(BOUND)).unwrap();
    socket.set_write_timeout(Some(BOUND)).unwrap();
    socket
}

fn request(listener: &Listener, line: &str) -> TcpStream {
    let mut socket = connect(listener);
    writeln!(socket, "{line}").unwrap();
    socket
}

fn send(socket: &mut TcpStream, kind: u8, bytes: &[u8]) {
    let len = u32::try_from(bytes.len()).unwrap();
    socket.write_all(&[kind]).unwrap();
    socket.write_all(&len.to_be_bytes()).unwrap();
    socket.write_all(bytes).unwrap();
}

fn frame(socket: &mut TcpStream) -> (u8, Vec<u8>) {
    let mut kind = [0_u8];
    let mut length = [0_u8; 4];
    socket.read_exact(&mut kind).unwrap();
    socket.read_exact(&mut length).unwrap();
    let len = u32::from_be_bytes(length);
    assert!(len <= 65_536);
    let mut bytes = vec![0; len as usize];
    socket.read_exact(&mut bytes).unwrap();
    (kind[0], bytes)
}

fn acknowledged(listener: &Listener, line: &str) -> TcpStream {
    let mut socket = request(listener, line);
    let (kind, data) = frame(&mut socket);
    assert!(kind == b'k' && data.is_empty(), "Missing acknowledgement");
    socket
}

#[derive(Default)]
struct Reply {
    out: Vec<u8>,
    err: Vec<u8>,
}

impl Reply {
    fn finish(&mut self, socket: &mut TcpStream, exit: u32) {
        loop {
            let (kind, bytes) = frame(socket);
            match kind {
                b'k' => assert!(bytes.is_empty()),
                b'o' => self.out.extend(bytes),
                b'r' => self.err.extend(bytes),
                b'x' => {
                    assert!(bytes == exit.to_be_bytes(), "Wrong exit code");
                    return;
                }
                _ => panic!("Unknown frame"),
            }
        }
    }
}

fn run(listener: &Listener, line: &str) -> Vec<String> {
    let mut socket = acknowledged(listener, line);
    send(&mut socket, b'i', &[]);
    send(&mut socket, b'e', &[]);
    let mut reply = Reply::default();
    reply.finish(&mut socket, 37);
    assert!(reply.err.is_empty());
    serde_json::from_slice(&reply.out).unwrap()
}

fn refused(listener: &Listener, line: &str, exit: u32) -> Vec<u8> {
    let mut socket = request(listener, line);
    let (kind, message) = frame(&mut socket);
    assert!(kind == b'r', "Refusal has to precede any acknowledgement");
    let (kind, code) = frame(&mut socket);
    assert!(kind == b'x' && code == exit.to_be_bytes());
    message
}

#[test]
fn each_port_prepends_its_own_name_and_passes_all_words_unchanged() {
    let lab = Lab::new();
    let first = lab.bind(HostKey::named("violet", "linux/arm64", "build-one"));
    let second = lab.bind(HostKey::named("indigo", "windows/amd64", "build-two"));
    assert!(first.port() != second.port());
    let words = [
        "lease",
        "list",
        "--project",
        "unrelated",
        "--asked-by",
        "impostor",
        "two words",
        "",
        "one\"quote",
        "a&b",
        "end\\",
        "β",
        "text\nsecret",
    ];
    let line = json!({"v":1,"args":words}).to_string();
    for (listener, name) in [
        (&first, "violet.linux-arm64.build-one"),
        (&second, "indigo.windows-amd64.build-two"),
        (&first, "violet.linux-arm64.build-one"),
    ] {
        let args = run(listener, &line);
        assert!(args.len() == words.len() + 2);
        assert!(args[0] == "--asked-by" && args[1] == name && args[2..] == words);
    }
    assert!(lab.starts() == 3);
    let log = lab.log(3);
    assert!(log.lines().all(|line| line.contains("lease")
        && line.contains("list")
        && line.contains("37")
        && line.contains("ms")));
    assert!(log.matches("violet.linux-arm64.build-one").count() == 2);
    assert!(log.matches("indigo.windows-amd64.build-two").count() == 1);
    for value in &words[2..] {
        assert!(
            value.is_empty() || !log.contains(value),
            "Argument in the log"
        );
    }
}

fn closed(socket: &mut TcpStream) {
    let answer = socket.read(&mut [0_u8]);
    assert!(
        matches!(answer, Ok(0))
            || answer.is_err_and(|e| matches!(
                e.kind(),
                ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted
            )),
        "Expected close with no reply"
    );
}

#[test]
fn browser_and_twenty_more_invalid_lines_close_without_starting_anything() {
    let lab = Lab::new();
    let listener = lab.bind(HostKey::linux_arm64("violet"));
    let wrong = [
        "POST / HTTP/1.1\r",
        "",
        " ",
        "GET /",
        "null",
        "[]",
        "{}",
        "1",
        "false",
        "not json",
        r#"{"v":1}"#,
        r#"{"args":[]}"#,
        r#"{"v":"1","args":[]}"#,
        r#"{"v":0,"args":[]}"#,
        r#"{"v":2,"args":[]}"#,
        r#"{"v":1,"args":"list"}"#,
        r#"{"v":1,"args":[null]}"#,
        r#"{"v":1,"args":[1]}"#,
        r#"{"v":1,"args":[],"host":"violet"}"#,
        r#"{"v":1,"args":[],"ssh":{"host":"worker","command":"true"}}"#,
        r#"{"v":1,"args":[],"args":["lease"]}"#,
        r#"{"v":1,"v":1,"args":[]}"#,
        r#"{"v":1,"args":[]}{}"#,
        r#"{"v":1,"ssh":{}}"#,
        r#"{"v":1,"ssh":{"host":"worker"}}"#,
        r#"{"v":1,"ssh":{"host":123,"command":"true"}}"#,
        r#"{"v":1,"ssh":{"host":"worker","command":[]}}"#,
        r#"{"v":1,"ssh":{"host":"worker","command":"true","v":1}}"#,
    ];
    for line in wrong {
        closed(&mut request(&listener, line));
    }
    let mut invalid_utf8 = connect(&listener);
    invalid_utf8
        .write_all(b"{\"v\":1,\"args\":[\"\xff\"]}\n")
        .unwrap();
    closed(&mut invalid_utf8);
    assert!(lab.starts() == 0);
    // Positive control on this same port, stand-in and marker.
    assert!(run(&listener, LIST).len() == 4);
    assert!(lab.starts() == 1);
}

#[test]
fn the_line_limit_includes_its_lf_and_only_an_empty_input_frame_starts_work() {
    let lab = Lab::new();
    let listener = lab.bind(HostKey::linux_arm64("violet"));
    let exact = format!("{LIST:<65535}");
    closed(&mut request(&listener, &format!("{exact} ")));
    for (kind, bytes) in [(b'e', b"".as_slice()), (b'i', b"premature"), (b'o', b"")] {
        let mut socket = acknowledged(&listener, LIST);
        send(&mut socket, kind, bytes);
        closed(&mut socket);
    }
    drop(acknowledged(&listener, LIST));
    let mut socket = acknowledged(&listener, &exact);
    assert!(lab.starts() == 0);
    send(&mut socket, b'i', &[]);
    send(&mut socket, b'e', &[]);
    Reply::default().finish(&mut socket, 37);
    assert!(lab.starts() == 1);
}

fn ready(project: &str, n: u32, expires: i64) -> Value {
    let id = format!("{n:08x}-0000-4000-8000-{:012x}", n + 1);
    json!({
        "id": id, "project": project, "host":"builder", "state":"ready",
        "platform":"linux/arm64", "profile":"agent-linux", "size":"s",
        "ttl_seconds":3600, "created_at":format_time(expires - 3600),
        "expires_at":format_time(expires),
        "ssh":{"host_alias":agentspace_alias::alias_name(project, &id), "user":"ubuntu"}
    })
}

#[test]
fn only_a_live_ready_target_in_the_callers_project_gets_the_remote_command() {
    let lab = Lab::new();
    let listener = lab.bind(HostKey::linux_arm64("violet"));
    let command = "-oProxyCommand=never-local -- & \"untouched\"";
    let line = json!({"v":1,"ssh":{"host":"builder","command":command}}).to_string();
    let missing = refused(&listener, &line, 3);
    let doc: Value = serde_json::from_slice(&missing).unwrap();
    assert!(doc["code"] == "not_found");
    assert!(doc["message"] == "No host named 'builder' of violet has a ready lease.");
    assert!(doc.get("lease_id").is_none());

    let other = ready("indigo", 1, now() + 3000);
    let expired = ready("violet", 2, now() - 1);
    let mut pending = ready("violet", 3, now() + 2000);
    let record = pending.as_object_mut().unwrap();
    let _ = record.remove("ssh");
    let _ = record.remove("expires_at");
    pending["state"] = json!("pending");
    lab.leases(&[other.clone(), expired, pending]);
    assert!(refused(&listener, &line, 3) == missing);
    assert!(lab.starts() == 0);

    let own = ready("violet", 4, now() + 1000);
    let alias = own["ssh"]["host_alias"].as_str().unwrap().to_owned();
    let mut wrong = other.clone();
    wrong["ssh"]["host_alias"] = json!(alias);
    lab.leases(&[wrong, own.clone()]);
    assert!(refused(&listener, &line, 3) == missing);
    assert!(lab.starts() == 0);
    lab.leases(&[other, own]);
    let args = run(&listener, &line);
    assert!(args == ["-T", "-o", "ClearAllForwardings=yes", "--", &alias, command]);
    assert!(lab.starts() == 1);
    let log = lab.log(4);
    for value in ["builder", "indigo", "ProxyCommand", "never-local", &alias] {
        assert!(!log.contains(value), "The ssh log disclosed an argument");
    }
}

#[test]
fn the_first_output_precedes_stdin_and_the_last_frame_follows_both_streams() {
    let lab = Lab::new();
    let listener = lab.bind(HostKey::linux_arm64("violet"));
    let mut socket = acknowledged(&listener, r#"{"v":1,"args":["stream"]}"#);
    send(&mut socket, b'i', &[]);
    let mut reply = Reply::default();
    while reply.out.len() < 5 {
        let (kind, data) = frame(&mut socket);
        match kind {
            b'o' => reply.out.extend(data),
            b'r' => reply.err.extend(data),
            b'k' => assert!(data.is_empty()),
            _ => panic!("Unexpected frame before stdin"),
        }
    }
    assert!(reply.out == b"Ready");
    let payload = (0..=255_u8).cycle().take(65_536).collect::<Vec<_>>();
    send(&mut socket, b'i', &payload);
    send(&mut socket, b'i', b"tail");
    send(&mut socket, b'e', &[]);
    reply.finish(&mut socket, 37);
    assert!(reply.out[5..] == [payload.as_slice(), b"tail"].concat());
    assert!(reply.err == [0, 255, 10]);
}

#[test]
fn a_host_with_sixteen_requests_cannot_take_another_hosts_turn() {
    let lab = Lab::new();
    let first = lab.bind(HostKey::linux_arm64("violet"));
    let second = lab.bind(HostKey::linux_arm64("indigo"));
    let held: Vec<_> = (0..16).map(|_| acknowledged(&first, LIST)).collect();
    assert!(refused(&first, LIST, 69).trim_ascii_end() == RATE);
    assert!(lab.starts() == 0);
    assert!(run(&second, LIST)[1] == "indigo");
    drop(held);
}

#[test]
fn the_sixty_first_request_is_refused_on_its_port_alone() {
    let lab = Lab::new();
    let first = lab.bind(HostKey::linux_arm64("violet"));
    let second = lab.bind(HostKey::linux_arm64("indigo"));
    let line = r#"{"v":1,"ssh":{"host":"builder","command":"unused"}}"#;
    for _ in 0..60 {
        let _ = refused(&first, line, 3);
    }
    // A holder replacement cannot reset the caller's allowance.
    drop(first);
    let replacement = lab.bind(HostKey::linux_arm64("violet"));
    assert!(refused(&replacement, line, 69).trim_ascii_end() == RATE);
    assert!(lab.starts() == 0);
    assert!(run(&second, LIST)[1] == "indigo");
}

#[test]
fn disconnect_after_end_of_input_ends_ssh_and_its_descendant() {
    disconnect(false);
}

#[test]
fn disconnect_with_unread_input_ends_ssh_and_its_descendant() {
    disconnect(true);
}

fn disconnect(backlog: bool) {
    let lab = Lab::new();
    let listener = lab.bind(HostKey::linux_arm64("violet"));
    lab.leases(&[ready("violet", 1, now() + 3000)]);
    let mut socket = acknowledged(
        &listener,
        r#"{"v":1,"ssh":{"host":"builder","command":"hold-tree"}}"#,
    );
    send(&mut socket, b'i', &[]);
    if !backlog {
        send(&mut socket, b'e', &[]);
    }
    let mut ready = Vec::new();
    while ready.len() < 5 {
        let (kind, data) = frame(&mut socket);
        assert!(kind == b'o');
        ready.extend(data);
    }
    assert!(ready == b"Ready");
    // Both locks are held before the socket closes. Observation never signals a process.
    let locks = ["root", "leaf"].map(|name| File::open(lab.dir.path().join(name)).unwrap());
    for lock in &locks {
        assert!(matches!(
            lock.try_lock(),
            Err(std::fs::TryLockError::WouldBlock)
        ));
    }
    if backlog {
        let payload = vec![0; 65536];
        for _ in 0..9 {
            send(&mut socket, b'i', &payload);
        }
    }
    drop(socket);
    for lock in &locks {
        wait_until(|| lock.try_lock().is_ok());
    }
}

#[test]
fn a_lease_lost_between_acknowledgement_and_go_cannot_authorize_ssh() {
    let lab = Lab::new();
    let listener = lab.bind(HostKey::linux_arm64("violet"));
    let line = r#"{"v":1,"ssh":{"host":"builder","command":"unused"}}"#;
    lab.leases(&[ready("violet", 1, now() + 3000)]);
    let mut socket = acknowledged(&listener, line);
    lab.leases(&[ready("indigo", 2, now() + 3000)]);
    send(&mut socket, b'i', &[]);
    let mut reply = Reply::default();
    reply.finish(&mut socket, 3);
    assert!(reply.out.is_empty());
    assert!(reply.err == refused(&listener, line, 3));
    assert!(lab.starts() == 0);
}

// The stand-in signals its write, then cannot answer until we let it.
#[test]
fn a_holder_drains_the_reply_through_exit_and_peer_close_before_stopping() {
    for action in ["release", "resize"] {
        let lab = Lab::new();
        let listener = lab.bind(HostKey::linux_arm64("violet"));
        let mut socket = acknowledged(
            &listener,
            &format!(r#"{{"v":1,"args":["lease","{action}","self-stop"]}}"#),
        );
        send(&mut socket, b'i', &[]);
        send(&mut socket, b'e', &[]);
        wait_until(|| lab.dir.path().join("released").exists());

        // Force the deadline while the child is still running. No second
        // command can slip in, and closing admission cannot lose this one.
        assert!(!listener.drain(Duration::ZERO));
        closed(&mut request(&listener, LIST));
        assert_eq!(lab.starts(), 0);
        File::create(lab.dir.path().join("continue")).unwrap();
        let mut reply = Reply::default();
        reply.finish(&mut socket, 0);
        assert!(reply.out == vec![0; 1_000_000]);
        assert!(reply.err.is_empty());
        assert!(!listener.drain(Duration::ZERO), "No peer close yet");
        drop(socket);
        assert!(listener.drain(BOUND));
        assert!(lab.dir.path().join("last-step").exists());
    }
}

#[test]
fn ending_the_holder_after_the_lease_write_allows_the_cli_to_finish() {
    let lab = Lab::new();
    let listener = lab.bind(HostKey::linux_arm64("violet"));
    let mut socket = acknowledged(
        &listener,
        r#"{"v":1,"args":["lease","release","self-stop"]}"#,
    );
    send(&mut socket, b'i', &[]);
    send(&mut socket, b'e', &[]);
    wait_until(|| lab.dir.path().join("released").exists());
    drop(listener);
    closed(&mut socket);
    File::create(lab.dir.path().join("continue")).unwrap();
    wait_until(|| lab.dir.path().join("last-step").exists());
    assert!(lab.log(1).contains("lease.release"));
}

/// The actual CLI uses WMI for its provisioning run and its last-release stop.
/// The helper waits for a file that appears only once its parent is gone.
#[cfg(windows)]
#[test]
fn detached_work_outlives_both_a_normal_exit_and_a_disconnect() {
    for disconnect in [false, true] {
        let lab = Lab::new();
        let listener = lab.bind(HostKey::linux_arm64("violet"));
        let arg = if disconnect { "detach-wait" } else { "detach" };
        let mut socket = acknowledged(&listener, &json!({"v":1, "args":[arg]}).to_string());
        send(&mut socket, b'i', &[]);
        send(&mut socket, b'e', &[]);
        loop {
            let (kind, data) = frame(&mut socket);
            if kind != b'k' {
                assert!(kind == b'o' && data == b"+");
                break;
            }
        }
        let parent = File::open(lab.dir.path().join("running")).unwrap();
        if disconnect {
            assert!(matches!(
                parent.try_lock(),
                Err(std::fs::TryLockError::WouldBlock)
            ));
        } else {
            Reply::default().finish(&mut socket, 0);
        }
        drop(socket);
        File::create(lab.dir.path().join("end-parent")).unwrap();
        wait_until(|| parent.try_lock().is_ok());
        File::create(lab.dir.path().join("continue")).unwrap();
        wait_until(|| lab.dir.path().join("done").is_file());
    }
}
