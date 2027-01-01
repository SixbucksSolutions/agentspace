//! `desktop`, end to end (docs/decisions.md, D206 V1 to V4 and D208; #0552): the built operator
//! under a throwaway home, against stand-ins for the AWS CLI, ssh and DCV's viewer, named by
//! `AGENTSPACE_AWS_CMD`, `AGENTSPACE_SSH_CMD` and `AGENTSPACE_DCVVIEWER_CMD`.
//!
//! Slow cases run the same desktop command in a child of this test executable. Only that child
//! supplies shorter waits by argument. The installed operator has no way to select them.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! **What these cases do not show.** No host, no DCV viewer and no Tailscale is here. The host's
//! script `agentspace-tailscale.ps1` is a stand-in's answers, after the contract with #0560, as are
//! the answers of the certificate script and of the laptop's `tailscale ping`.
//!
//! **The stand-ins** are one small program, the source at the end of this file, compiled once per
//! test process and linked as `ssh.exe`, `aws.exe`, `dcvviewer.exe` and `tailscale.exe`
//! (`AGENTSPACE_TAILSCALE_CMD`). Each takes its role from
//! its file name, records its call, answers from files the case wrote, and holds a lock on a file
//! named by its process ID for as long as it lives, which is how a case shows that none is left.
//!
//! **A stand-in ends by itself** after 400 seconds, and at once when its case is dropped. A case
//! signals only the processes it started itself, by their own handles.
//!
//! **The tunnel's port** is one the system gives, so cases run side by side. The stand-in ssh says
//! whose tunnel it is to whatever connects, and the stand-in viewer records what it reached.

use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

// ---------------------------------------------------------------------------------------------
// The pinned words
// ---------------------------------------------------------------------------------------------

const PROJECT: &str = "gpuproj";
const HOST: &str = "gpuproj.windows-amd64";
const INSTANCE: &str = "i-0abcdef1234567890";
const TAILNET: &str = "100.101.102.103";

const ADDRESS: &str = "C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -OutputFormat Text \
     -File C:/ProgramData/agentspace/agentspace-tailscale.ps1 -Address";
/// With the host's name on Tailscale, which the script asks for.
const JOIN: &str = "C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -OutputFormat Text \
     -File C:/ProgramData/agentspace/agentspace-tailscale.ps1 -Join -Name gpuproj-windows-amd64";
const INSTALL: &str = "C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -OutputFormat Text \
     -File C:/ProgramData/agentspace/agentspace-tailscale.ps1 -Install";
const ENCODED: &str = "C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive \
                       -ExecutionPolicy Bypass -OutputFormat Text -EncodedCommand ";
const TOUCH: &str = r"C:\ProgramData\agentspace\bin\agentspace-touch.ps1";

const PLATFORM_REFUSED: &str = "agentspace: desktop is for a windows/amd64 host alone.";
const NO_GPU: &str = "agentspace: Host 'gpuproj.windows-amd64' has no GPU, so it has no desktop to open. Ask for a lease with --gpu l4 or --gpu l40s.";
const NO_LEASE: &str = "agentspace: Project 'gpuproj' has no ready lease on windows/amd64, and desktop starts no host. Make a lease first.";
const UNREADABLE_ANSWER: &str = "agentspace: The host's answer about Tailscale could not be read.";
const NO_ANSWER: &str =
    "agentspace: The host did not answer within 6 seconds, so the desktop was not opened.";
const UNSTAMPED: &str =
    "agentspace: The host's proof of life could not be stamped; the host may stop within the hour.";
const PORT_SHUT: &str = "agentspace: The tunnel's port on this machine could not be opened.";
/// The line of a connection lost over Tailscale, where the picture may stay.
const LOST: &str = "agentspace: The connection to the host has ended, so nothing keeps the host up; it may stop within the hour. The picture may stay until then. Run agentspace-operator desktop -Host gpuproj again.";
/// The line of a connection lost through the tunnel.
const LOST_TUNNEL: &str = "agentspace: The connection to the host has ended, so nothing keeps the host up; it may stop within the hour. Run agentspace-operator desktop -Host gpuproj again.";
const OVER_TAILSCALE: &str = "Opening the desktop of gpuproj.windows-amd64 over Tailscale.";
const THROUGH_TUNNEL: &str =
    "Opening the desktop of gpuproj.windows-amd64 through the ssh tunnel, which is slower: ";
const NOT_JOINED: &str = "this host has not joined Tailscale. To let it join, run agentspace-operator desktop -Host gpuproj -Join.";
const NOT_INSTALLED: &str = "Tailscale is not installed on this host. To install it and let the host join, run agentspace-operator desktop -Host gpuproj -Join.";
const NO_SCRIPT: &str = "this host does not have agentspace's Tailscale script yet. To add it, run agentspace-operator sync -Host gpuproj -Platform windows/amd64.";
const UNSAID: &str = "this host could not say whether it is on Tailscale.";
const NOT_HERE: &str = "Tailscale is not installed on this laptop.";
const UNREACHED: &str = "this laptop got no answer from the host over Tailscale.";
const RELAYED: &str = "Opening the desktop of gpuproj.windows-amd64 over Tailscale, relayed for now, which is slower: no direct connection came in time.";

/// The line that the certificate script prints, and what a person is shown of it.
const SHA1: &str = "0123456789abcdef0123456789abcdef01234567";
const FINGERPRINT: [&str; 4] = [
    "The SHA-1 fingerprint of the host's certificate, read on the host:",
    "01-23-45-67-89-AB-CD-EF-01-23-",
    "45-67-89-AB-CD-EF-01-23-45-67",
    "If the viewer asks about the certificate, trust it only when all 20 pairs match. If any pair differs, go back and stop.",
];
const NO_FINGERPRINT: &str = "The host's certificate could not be read, so there is no fingerprint to compare. Do not trust a certificate that you are asked about: close that window and run desktop again.";

/// What is said before a step that can take a while.
const CONNECTING: &str = "Connecting to gpuproj.windows-amd64.";
const INSTALLING: &str = "Installing Tailscale on the host. This takes a few minutes, and its desktop is stopped meanwhile.";
const JOINING: &str = "Asking the host to join Tailscale. This can take some minutes, and its desktop is stopped meanwhile.";
const HOLDING: &str = "Opening the connection that keeps the host up.";
const TRYING: &str = "Trying for a direct connection over Tailscale, for at most 15 seconds.";
const STARTING: &str =
    "Asking the host to start its desktop on Tailscale. This can take some minutes.";
/// What the end of a join that was cut off says.
const MAY_BE_STOPPED: &str = "Its desktop may stay stopped until agentspace-operator desktop -Host gpuproj -Join is run again.";
const WAITING: &str = "Waiting for the host to join, for at most 10 minutes.";
const JOINED: &str = "The host has joined Tailscale.";
const CHECKING: &str = "Having the host check its Tailscale, and set it up again when it is not right. That can take a few minutes, and its desktop is then stopped meanwhile.";
const LOOKING: &str = "Asking whether the host's desktop runs.";
const WAITING_FOR_IT: &str = "Waiting for the host's desktop to start, for at most 60 seconds.";
const ANOTHER_PORT: &str = "The tunnel's port on this machine could not be opened, so the connection is opened again on another port.";
const UNDER_WAY: [&str; 12] = [
    ANOTHER_PORT,
    CHECKING,
    LOOKING,
    WAITING_FOR_IT,
    INSTALLING,
    CONNECTING,
    TRYING,
    JOINING,
    HOLDING,
    STARTING,
    WAITING,
    JOINED,
];

/// What is shown with a link to join Tailscale, before it and after it.
const LINK_TITLE: &str = "To let this host join Tailscale, open this link and approve it:";
const LINK_AFTER: &str = "The host's desktop cannot be seen until it has joined. If this command ends before that, run agentspace-operator desktop -Host gpuproj -Join once you have approved it.";
/// DCV does not run where the desktop would be seen.
const NOT_RUNNING_THERE: &str = "agentspace: DCV does not run on the host's Tailscale address, or has not started yet, so the desktop cannot be seen there.";
const NOT_RUNNING: &str = "agentspace: DCV does not run on the host, or has not started yet, so the desktop cannot be seen there.";
const HUNG_THERE: &str = "agentspace: DCV does not answer on the host's Tailscale address, so the desktop cannot be seen there. It may hang, and Windows then starts it again within about a minute. Run agentspace-operator desktop -Host gpuproj again in a minute.";
const HUNG: &str = "agentspace: DCV does not answer on the host, so the desktop cannot be seen there. It may hang, and Windows then starts it again within about a minute. Run agentspace-operator desktop -Host gpuproj again in a minute.";
const TO_JOIN: &str = " To let the host join Tailscale, which starts it once you have approved the host, run agentspace-operator desktop -Host gpuproj -Join.";
const TO_START_IT: &str = " To start it, run agentspace-operator desktop -Host gpuproj -Join.";

/// The answers of `tailscale ping`, in its own form.
const PONG_DIRECT: &str = "pong from gpu-marker (100.101.102.103) via 198.51.100.7:41641 in 24ms\n";
const PONG_RELAY: &str = "pong from gpu-marker (100.101.102.103) via DERP(ord) in 61ms\n";
const PING_TIMEOUT: &str = "ping \"100.101.102.103\" timed out\n";

/// How long the viewer of an ordinary case stays open: past the 5 seconds within which a viewer
/// that ends is taken to have handed over or failed (E1).
const VIEWER_OPEN_MS: u64 = 6_500;

fn way_not_joined() -> String {
    format!("{THROUGH_TUNNEL}{NOT_JOINED}")
}

// ---------------------------------------------------------------------------------------------
// The stand-in's build
// ---------------------------------------------------------------------------------------------

fn standin_exe() -> &'static Path {
    static EXE: OnceLock<PathBuf> = OnceLock::new();
    EXE.get_or_init(|| {
        let tag: String = Sha256::digest(STANDIN.as_bytes())
            .iter()
            .take(8)
            .map(|b| format!("{b:02x}"))
            .collect();
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("desktop-standin");
        fs::create_dir_all(&dir).expect("the stand-in's build folder");
        let exe = dir.join(format!("standin-{tag}.exe"));
        if exe.is_file() {
            return exe;
        }
        let pid = std::process::id();
        let source = dir.join(format!("standin-{tag}-{pid}.rs"));
        let tmp = dir.join(format!("standin-{tag}-{pid}.tmp.exe"));
        fs::write(&source, STANDIN).expect("the stand-in's source");
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| OsString::from("rustc"));
        let built = Command::new(rustc)
            .args(["--edition", "2024", "--crate-name", "standin"])
            .args(["-C", "debuginfo=0", "-C", "opt-level=1"])
            .arg(&source)
            .arg("-o")
            .arg(&tmp)
            .current_dir(&dir)
            .stdin(Stdio::null())
            .output()
            .expect("rustc starts, to build the test stand-in");
        let _ = fs::remove_file(&source);
        assert!(
            built.status.success(),
            "rustc could not build the stand-in: {}",
            String::from_utf8_lossy(&built.stderr)
        );
        if fs::rename(&tmp, &exe).is_err() {
            let _ = fs::remove_file(&tmp);
            assert!(exe.is_file(), "the stand-in's build is missing");
        }
        exe
    })
}

// ---------------------------------------------------------------------------------------------
// Records
// ---------------------------------------------------------------------------------------------

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("the clock")
        .as_secs() as i64
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("the clock")
        .as_millis()
}

fn iso(unix: i64) -> String {
    let days = unix.div_euclid(86_400);
    let secs = unix.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

fn alias(n: u32) -> String {
    format!("agentspace-{PROJECT}-feed{n:04x}")
}

/// One lease of the lease state file. `left` is how long until it expires, and `None` writes no
/// `expires_at`.
#[derive(Clone)]
struct Lease {
    n: u32,
    project: &'static str,
    platform: &'static str,
    state: &'static str,
    left: Option<i64>,
    driver: &'static str,
}

impl Lease {
    fn ready(n: u32) -> Lease {
        Lease {
            n,
            project: PROJECT,
            platform: "windows/amd64",
            state: "ready",
            left: Some(3600),
            driver: "ec2",
        }
    }

    fn text(&self) -> String {
        let (profile, user) = if self.platform == "windows/amd64" {
            ("agent-windows", "agent")
        } else {
            ("agent-linux", "ubuntu")
        };
        let mut r = format!(
            "{{\"id\":\"5eedc0de-0000-4000-8000-{:012x}\",\"project\":\"{}\",\"state\":\"{}\",\"platform\":\"{}\",\"profile\":\"{profile}\",\"size\":\"m\",\"ttl_seconds\":3600,\"created_at\":\"{}\"",
            self.n,
            self.project,
            self.state,
            self.platform,
            iso(now_unix() - 86_400)
        );
        if let Some(left) = self.left {
            r.push_str(&format!(",\"expires_at\":\"{}\"", iso(now_unix() + left)));
        }
        if self.state == "released" {
            r.push_str(&format!(",\"released_at\":\"{}\"", iso(now_unix() - 60)));
        }
        if self.state == "ready" {
            r.push_str(&format!(
                ",\"ssh\":{{\"host_alias\":\"{}\",\"user\":\"{user}\"}}",
                alias(self.n)
            ));
        }
        r.push_str(&format!(",\"driver\":\"{}\"}}", self.driver));
        r
    }
}

fn host_record(platform: &str, instance_type: Option<&str>, region: Option<&str>) -> String {
    let stack = if platform == "linux/arm64" {
        format!("agentspace-host-{PROJECT}")
    } else {
        format!("agentspace-{}-host-{PROJECT}", platform.replace('/', "-"))
    };
    let mut r = format!("{{\"project\":\"{PROJECT}\"");
    if platform != "linux/arm64" {
        r.push_str(&format!(",\"platform\":\"{platform}\""));
    }
    if let Some(region) = region {
        r.push_str(&format!(",\"region\":\"{region}\""));
    }
    r.push_str(&format!(
        ",\"stack\":\"{stack}\",\"state\":\"ready\",\"instance_id\":\"{INSTANCE}\""
    ));
    if let Some(t) = instance_type {
        r.push_str(&format!(",\"instance_type\":\"{t}\""));
    }
    r.push('}');
    r
}

fn instance_answer(state: &str) -> String {
    format!(
        "{{\"Reservations\":[{{\"Instances\":[{{\"InstanceId\":\"{INSTANCE}\",\"State\":{{\"Name\":\"{state}\"}},\"LaunchTime\":\"2020-01-01T00:00:00+00:00\",\"InstanceType\":\"g6.4xlarge\",\"RootDeviceName\":\"/dev/sda1\",\"BlockDeviceMappings\":[{{\"DeviceName\":\"/dev/sda1\",\"Ebs\":{{\"VolumeId\":\"vol-1234567890abcdef0\"}}}}]}}]}}]}}"
    )
}

// ---------------------------------------------------------------------------------------------
// A case
// ---------------------------------------------------------------------------------------------

/// Separates libtest's banner from the command's stdout, which the case still checks.
const COMMAND_START: &str = "Beginning the desktop command";

/// Pins every wait shortened below, also checked as a whole in desktop/tests.rs. When launched
/// by a short case this test then runs the command with the case's own environment and stand-ins.
#[test]
fn desktop_waits() {
    use agentspace_operator::{
        Command, DesktopTiming, Env, Parsed, Parts, Printer, SystemClock, SystemReach,
        context_from, desktop_with_timing, parse, process_env,
    };
    let timing = DesktopTiming::product(&|_| None);
    let seconds = Duration::from_secs;
    assert_eq!(timing.ask, seconds(120));
    assert_eq!(timing.first_answer, seconds(120));
    assert_eq!(timing.answer, seconds(60));
    assert_eq!(timing.certificate, seconds(30));
    assert_eq!(timing.direct, seconds(15));
    assert_eq!(timing.last_answer, seconds(30));
    assert_eq!(timing.short_viewer, seconds(5));
    assert_eq!(timing.poll, seconds(5));
    assert_eq!(timing.start, seconds(60));

    let Some(dir) = process_env("STANDIN_DIR") else {
        return;
    };
    let dir = Path::new(&dir);
    let root = dir.parent().expect("The case's folder");
    assert!(dir == root.join("ctl"));
    assert!(
        root.canonicalize()
            .is_ok_and(|path| Some(path) == fs::canonicalize(".").ok())
    );
    for (name, path) in [
        ("USERPROFILE", "profile"),
        ("HOME", "home"),
        ("AWS_CONFIG_FILE", "home/.aws/config"),
        ("AGENTSPACE_AWS_CMD", "stand ins/aws.exe"),
        ("AGENTSPACE_SSH_CMD", "stand ins/ssh.exe"),
    ] {
        assert!(
            process_env(name).is_some_and(|value| Path::new(&value) == root.join(path)),
            "{name}"
        );
    }
    let args = fs::read(root.join("ctl/desktop.args")).expect("The case's arguments");
    let args: Vec<String> = serde_json::from_slice(&args).expect("A command line");
    let Parsed::Run(request) = parse(&args) else {
        panic!("Expected a desktop request");
    };
    assert_eq!(request.command, Command::Desktop);
    // A short stamp comes from this case alone, without setting an operator variable.
    let stamp = fs::read_to_string(dir.join("stamp.seconds")).ok();
    let mut timing = DesktopTiming::product(&|_| stamp.as_deref().map(OsString::from));
    timing.ask = seconds(6);
    timing.first_answer = seconds(6);
    timing.answer = seconds(3);
    timing.certificate = seconds(4);
    timing.direct = seconds(4);
    timing.last_answer = seconds(6);
    timing.short_viewer = Duration::from_millis(500);
    timing.poll = Duration::from_millis(500);
    timing.start = seconds(6);

    agentspace_launch::quiet_hard_errors();
    agentspace_run::unthrottle_current_process();
    let ctx = context_from(&process_env).unwrap_or_else(|_| panic!("Expected the case's home"));
    let env = Env::snapshot(&process_env);
    let runner =
        agentspace_run::Runner::with_lookup(ctx.clone(), env.lookup()).passing_ignored_stderr();
    let say = Printer::person(request.quiet);
    let parts = Parts {
        ctx: &ctx,
        ca_env: &env.ca_env(),
        say: &say,
        report: &say,
        aws: &runner,
        remote: &runner,
        clock: &SystemClock::new(),
        reach: &SystemReach::new(env),
    };
    let key = request.host_key().expect("A host");
    println!("{COMMAND_START}");
    if let Err(failure) = desktop_with_timing(&parts, &key, request.join, &timing) {
        say.failure(&failure);
        std::process::exit(1);
    }
    std::process::exit(0);
}

struct Case {
    short: bool,
    name: &'static str,
    dir: tempfile::TempDir,
    /// Changes to the program's environment: `None` removes the variable.
    env: Vec<(&'static str, Option<OsString>)>,
}

#[derive(Debug, Clone)]
struct Call {
    kind: String,
    exe: String,
    args: Vec<String>,
}

struct Done {
    code: Option<i32>,
    out: String,
    err: String,
    /// When the program had ended, in the stand-ins' clock.
    ended_ms: u128,
    took: Duration,
}

impl Done {
    fn lines(&self) -> Vec<&str> {
        self.err.lines().collect()
    }

    /// Whether the four lines of [`FINGERPRINT`] are there, one after another.
    fn shows_fingerprint(&self) -> bool {
        self.lines().windows(4).any(|four| four == FINGERPRINT)
    }

    /// The lines but those that only say what is under way.
    fn said(&self) -> Vec<&str> {
        let mut lines = self.lines();
        lines.retain(|line| !UNDER_WAY.contains(line));
        lines
    }

    fn has_line(&self, line: &str) -> bool {
        self.err.lines().any(|l| l == line)
    }
}

struct Running {
    short: bool,
    child: Child,
    out: Arc<Mutex<Vec<u8>>>,
    err: Arc<Mutex<Vec<u8>>>,
    readers: Vec<thread::JoinHandle<()>>,
    started: Instant,
    label: String,
}

fn drain(from: impl Read + Send + 'static, into: Arc<Mutex<Vec<u8>>>) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut from = from;
        let mut chunk = [0u8; 4096];
        loop {
            match from.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => into
                    .lock()
                    .expect("the buffer")
                    .extend_from_slice(&chunk[..n]),
            }
        }
    })
}

impl Running {
    fn running(&mut self) -> bool {
        self.child
            .try_wait()
            .expect("the program's state")
            .is_none()
    }

    fn err(&self) -> String {
        String::from_utf8_lossy(&self.err.lock().expect("the buffer")).into_owned()
    }

    fn wait(mut self, limit: Duration) -> Done {
        let until = Instant::now() + limit;
        let status = loop {
            if let Some(status) = self.child.try_wait().expect("the program's state") {
                break status;
            }
            assert!(
                Instant::now() < until,
                "{}: the command did not end within {} s; it had said: {}",
                self.label,
                limit.as_secs(),
                self.err()
            );
            thread::sleep(Duration::from_millis(20));
        };
        let ended_ms = now_ms();
        let took = self.started.elapsed();
        // The readers end when the last writer of each pipe has gone. A viewer that was left
        // running holds none, since a viewer's streams are not the test's to wait for.
        let drain_until = Instant::now() + Duration::from_secs(5);
        while self.readers.iter().any(|r| !r.is_finished()) && Instant::now() < drain_until {
            thread::sleep(Duration::from_millis(10));
        }
        let mut out = String::from_utf8_lossy(&self.out.lock().expect("the buffer")).into_owned();
        if self.short {
            let (_, command) = out
                .split_once(COMMAND_START)
                .unwrap_or_else(|| panic!("The desktop child did not start: {}", self.err()));
            out = command
                .strip_prefix('\n')
                .expect("The end of the banner")
                .to_string();
        }
        Done {
            code: status.code(),
            out,
            err: self.err(),
            ended_ms,
            took,
        }
    }

    /// Ends the command, the one process this case started.
    fn kill(mut self) {
        self.child.kill().expect("the command is ended");
        self.child.wait().expect("the command's end");
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

const FOLDERS: [&str; 10] = [
    "profile",
    "home",
    "localappdata",
    "appdata",
    "systemroot",
    "tmp",
    "pf",
    "pf86",
    "stand ins",
    "ctl",
];

impl Case {
    /// A GPU host that is running, under one ready lease, joined to Tailscale, with a viewer
    /// that a person closes after [`VIEWER_OPEN_MS`].
    fn new(name: &'static str) -> Case {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let base = Path::new(env!("CARGO_TARGET_TMPDIR")).join("desktop");
        fs::create_dir_all(&base).expect("the cases' folder");
        let dir = tempfile::Builder::new()
            .prefix(&format!(
                "c{}-{}-",
                std::process::id(),
                COUNT.fetch_add(1, Ordering::Relaxed)
            ))
            .tempdir_in(&base)
            .expect("a throwaway folder");
        for folder in FOLDERS {
            fs::create_dir(dir.path().join(folder)).expect("a throwaway folder");
        }
        let case = Case {
            short: false,
            name,
            dir,
            env: Vec::new(),
        };
        for role in ["ssh", "aws", "dcvviewer", "tailscale"] {
            case.link_standin(&case.bin(role));
        }
        case.host(&[host_record("windows/amd64", Some("g6.4xlarge"), None)]);
        case.leases(&[Lease::ready(1)]);
        case.instance("running");
        case.answer("address", 0, &format!("{TAILNET}\n"));
        case.answer(
            "install",
            0,
            "Tailscale is installed; nothing was changed.\n",
        );
        case.answer("tailscale", 0, PONG_DIRECT);
        case.answer("certificate", 0, &format!("{SHA1}\n"));
        case.held("");
        case.viewer(&format!("quit_ms={VIEWER_OPEN_MS}"));
        case
    }

    fn short(name: &'static str) -> Case {
        let mut case = Self::new(name);
        case.short = true;
        case.viewer("quit_ms=1000");
        case
    }

    fn link_standin(&self, at: &Path) {
        fs::create_dir_all(at.parent().expect("a folder")).expect("the stand-in's folder");
        // A link and not a copy: a copy's open file can make another thread's start fail.
        fs::hard_link(standin_exe(), at).expect("the stand-in is linked");
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn bin(&self, role: &str) -> PathBuf {
        self.root().join("stand ins").join(format!("{role}.exe"))
    }

    fn ctl(&self, name: &str) -> PathBuf {
        self.root().join("ctl").join(name)
    }

    fn set(&self, name: &str, text: &str) {
        let tmp = self.ctl(&format!("{name}.new"));
        fs::write(&tmp, text).expect("a control file");
        fs::rename(&tmp, self.ctl(name)).expect("a control file in place");
    }

    fn profile(&self) -> PathBuf {
        self.root().join("profile")
    }

    fn state(&self) -> PathBuf {
        self.profile().join(".agentspace")
    }

    fn host_folder(&self) -> PathBuf {
        self.state().join("hosts").join(HOST)
    }

    fn host(&self, records: &[String]) {
        fs::create_dir_all(self.state()).expect("the state folder");
        fs::write(
            self.state().join("hosts.json"),
            format!("{{\"version\":0,\"hosts\":[{}]}}\n", records.join(",")),
        )
        .expect("the registry");
    }

    fn leases(&self, leases: &[Lease]) {
        fs::create_dir_all(self.state()).expect("the state folder");
        let records: Vec<String> = leases.iter().map(Lease::text).collect();
        fs::write(
            self.state().join("leases.json"),
            format!("{{\"version\":0,\"leases\":[{}]}}\n", records.join(",")),
        )
        .expect("the lease state file");
    }

    fn instance(&self, state: &str) {
        self.set("aws.out", &instance_answer(state));
    }

    /// The answer of the host's script: `what` is `address` or `join`, or one of them with `.2`
    /// for its second call.
    fn answer(&self, what: &str, code: i32, out: &str) {
        self.set(&format!("{what}.code"), &code.to_string());
        self.set(&format!("{what}.out"), out);
    }

    /// The held connection's behaviour, as `key=value` words.
    fn held(&self, config: &str) {
        self.set("held.cfg", config);
    }

    fn viewer(&self, config: &str) {
        self.set("viewer.cfg", config);
    }

    fn change(&mut self, name: &'static str, value: Option<OsString>) {
        self.env.push((name, value));
    }

    fn stamp_every_second(&mut self) {
        self.change("AGENTSPACE_DESKTOP_TEST_SECONDS", Some("1".into()));
    }

    fn command(&self, args: &[&str]) -> Command {
        let root = self.root();
        let mut c = if self.short {
            self.set(
                "desktop.args",
                &serde_json::to_string(args).expect("The arguments"),
            );
            let mut child = Command::new(std::env::current_exe().expect("The test executable"));
            child.args(["--exact", "desktop_waits", "--nocapture"]);
            child
        } else {
            let mut operator = Command::new(env!("CARGO_BIN_EXE_agentspace-operator"));
            operator.args(args);
            operator
        };
        c.env_clear();
        // Windows' own folder is the real one there, since sockets need it; nothing of it is
        // started, the three programs being named.
        let system_root = if cfg!(windows) {
            std::env::var_os("SystemRoot").expect("SystemRoot")
        } else {
            root.join("systemroot").into_os_string()
        };
        c.env("SystemRoot", system_root)
            .env("USERPROFILE", self.profile())
            .env("HOME", root.join("home"))
            .env("AWS_CONFIG_FILE", root.join("home/.aws/config"))
            .env("LOCALAPPDATA", root.join("localappdata"))
            .env("APPDATA", root.join("appdata"))
            .env("GH_CONFIG_DIR", root.join("home"))
            .env("TEMP", root.join("tmp"))
            .env("TMP", root.join("tmp"))
            .env("TMPDIR", root.join("tmp"))
            .env("ProgramFiles", root.join("pf"))
            .env("ProgramFiles(x86)", root.join("pf86"))
            .env("PATH", root.join("systemroot"))
            .env("STANDIN_DIR", root.join("ctl"))
            .env("AGENTSPACE_AWS_CMD", self.bin("aws"))
            .env("AGENTSPACE_SSH_CMD", self.bin("ssh"))
            .env("AGENTSPACE_SCP_CMD", root.join("no-such-program"))
            .env("AGENTSPACE_DCVVIEWER_CMD", self.bin("dcvviewer"))
            .env("AGENTSPACE_TAILSCALE_CMD", self.bin("tailscale"))
            .current_dir(root)
            .stdin(Stdio::null());
        for (name, value) in &self.env {
            match value {
                Some(value) => c.env(name, value),
                None => c.env_remove(name),
            };
        }
        c
    }

    fn start(&self, args: &[&str]) -> Running {
        let mut c = self.command(args);
        c.stdout(Stdio::piped()).stderr(Stdio::piped());
        let started = Instant::now();
        let mut child = c.spawn().expect("the program starts");
        let out = Arc::new(Mutex::new(Vec::new()));
        let err = Arc::new(Mutex::new(Vec::new()));
        let readers = vec![
            drain(child.stdout.take().expect("stdout"), out.clone()),
            drain(child.stderr.take().expect("stderr"), err.clone()),
        ];
        Running {
            short: self.short,
            child,
            out,
            err,
            readers,
            started,
            label: self.name.to_string(),
        }
    }

    fn desktop(&self) -> Running {
        self.start(&["desktop", "-Host", PROJECT])
    }

    fn run(&self, args: &[&str]) -> Done {
        self.start(args).wait(Duration::from_secs(60))
    }

    fn run_desktop(&self) -> Done {
        self.run(&["desktop", "-Host", PROJECT])
    }

    fn calls(&self) -> Vec<Call> {
        let mut names: Vec<String> = fs::read_dir(self.root().join("ctl"))
            .expect("the control folder")
            .map(|e| {
                e.expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .filter(|n| n.starts_with("call-"))
            .collect();
        names.sort();
        names
            .iter()
            .map(|n| {
                let text = fs::read_to_string(self.ctl(n)).expect("a call's record");
                let mut lines = text.lines().map(str::to_string);
                Call {
                    kind: lines.next().expect("a kind"),
                    exe: lines.next().expect("a program"),
                    args: lines.collect(),
                }
            })
            .collect()
    }

    /// What was started, in order. An ssh whose port was another program's is left out, since that MAY
    /// happen by chance in any case with a tunnel; [`Case::tunnels`] has them all.
    fn kinds(&self) -> Vec<String> {
        let mut kinds: Vec<String> = self.calls().into_iter().map(|c| c.kind).collect();
        for _ in self.events("bind-failed") {
            if let Some(at) = kinds.windows(2).position(|two| two == ["held", "held"]) {
                kinds.remove(at);
            }
        }
        kinds
    }

    fn calls_of(&self, kind: &str) -> Vec<Call> {
        self.calls()
            .into_iter()
            .filter(|c| c.kind == kind)
            .collect()
    }

    fn only(&self, kind: &str) -> Call {
        let mut calls = self.calls_of(kind);
        assert_eq!(calls.len(), 1, "{}: the calls of {kind}", self.name);
        calls.remove(0)
    }

    /// The events of a name, each its time and the rest of its line.
    fn events(&self, name: &str) -> Vec<(u128, String)> {
        let text = fs::read_to_string(self.ctl("events")).unwrap_or_default();
        text.lines()
            .filter_map(|line| {
                let mut words = line.splitn(3, ' ');
                let found = words.next()?;
                let at = words.next()?.parse().ok()?;
                (found == name).then(|| (at, words.next().unwrap_or("").to_string()))
            })
            .collect()
    }

    fn wait_for(&self, what: &str, limit: Duration, done: impl Fn() -> bool) {
        let until = Instant::now() + limit;
        while !done() {
            assert!(
                Instant::now() < until,
                "{}: waited {} s for {what}",
                self.name,
                limit.as_secs()
            );
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// The stand-ins that are alive: those whose lock is still held. The file's name is the
    /// process's role and ID.
    fn alive(&self) -> Vec<String> {
        fs::read_dir(self.root().join("ctl"))
            .expect("the control folder")
            .map(|e| e.expect("an entry").path())
            .filter(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("live-"))
            })
            .filter(|p| {
                let file = fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(p)
                    .expect("a process ID file");
                file.try_lock().is_err()
            })
            .map(|p| {
                p.file_name()
                    .expect("a name")
                    .to_string_lossy()
                    .into_owned()
            })
            .collect()
    }

    fn alive_of(&self, role: &str) -> usize {
        let start = format!("live-{role}-");
        self.alive()
            .iter()
            .filter(|n| n.starts_with(&start))
            .count()
    }

    /// No process of any stand-in is left. A process that has just been told to end is given a
    /// moment to.
    fn nothing_left(&self) {
        let until = Instant::now() + Duration::from_secs(5);
        while !self.alive().is_empty() {
            assert!(
                Instant::now() < until,
                "{}: processes are left: {:?}",
                self.name,
                self.alive()
            );
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// The held ssh is gone already, as the command returned (E5), with no time given to it.
    fn ssh_is_gone(&self) {
        assert_eq!(
            self.alive_of("ssh"),
            0,
            "{}: an ssh is left running when the command has returned",
            self.name
        );
    }

    /// The files of the host's folder: what this command wrote there.
    fn host_files(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(self.host_folder()) else {
            return Vec::new();
        };
        entries
            .map(|e| {
                e.expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect()
    }

    /// Every file of the case but the stand-ins' own folders, with its bytes.
    fn files(&self) -> Vec<(PathBuf, Vec<u8>)> {
        fn walk(dir: &Path, into: &mut Vec<(PathBuf, Vec<u8>)>) {
            for entry in fs::read_dir(dir).expect("a folder lists") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    into.push((path.clone(), Vec::new()));
                    walk(&path, into);
                } else {
                    into.push((path.clone(), fs::read(&path).unwrap_or_default()));
                }
            }
        }
        let mut found = Vec::new();
        for folder in FOLDERS {
            if folder != "ctl" && folder != "stand ins" {
                walk(&self.root().join(folder), &mut found);
            }
        }
        found.sort();
        found
    }

    /// The connection file's lines as the viewer read them.
    fn connection(&self) -> Vec<String> {
        fs::read_to_string(self.ctl("viewer.connection"))
            .expect("the viewer read a connection file")
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// The command was refused before anything but `asked` was started: one line, exit 1.
    fn refused(&self, done: &Done, message: &str, asked: &[&str]) {
        assert_eq!(done.code, Some(1), "{}: {}", self.name, done.err);
        assert_eq!(done.said(), [message], "{}", self.name);
        // Nothing is said to be under way before there is an ssh.
        let has_ssh = self.kinds().iter().any(|kind| kind == "address");
        assert_eq!(done.has_line(CONNECTING), has_ssh, "{}", self.name);
        assert_eq!(done.out, "", "{}", self.name);
        assert_eq!(self.kinds(), asked, "{}: what was started", self.name);
        self.nothing_left();
    }

    /// How many lines the held ssh was sent before the viewer closed, and after it.
    fn lines_beside_the_viewer(&self) -> (usize, usize) {
        let closed = self.events("viewer-end")[0].0;
        let lines = self.events("line");
        let before = lines.iter().filter(|line| line.0 < closed).count();
        (before, lines.len() - before)
    }

    /// An ordinary end, the viewer closed by the person: exit 0, the viewer's file gone, the ssh
    /// gone, and the held ssh saw its input closed. One whose port was taken is ended with no more
    /// words, so it saw none.
    fn ended_by_the_viewer(&self, done: &Done) {
        assert_eq!(done.code, Some(0), "{}: {}", self.name, done.err);
        assert_eq!(done.out, "", "{}: nothing goes to stdout", self.name);
        assert!(!done.err.contains("viewer-noise"), "{}", self.name);
        self.ssh_is_gone();
        assert_eq!(
            self.events("eof").len(),
            self.calls_of("held").len() - self.events("bind-failed").len(),
            "{}: ssh's input closed",
            self.name
        );
        assert_eq!(
            self.events("viewer-end").len(),
            1,
            "{}: the command ended after the viewer",
            self.name
        );
        assert_eq!(self.host_files(), Vec::<String>::new(), "{}", self.name);
        self.nothing_left();
    }

    /// Every held ssh of the tunnel, by its local port, in the order they were started. Each has the
    /// tunnel's arguments exactly, and was started only when the one before it was gone.
    fn tunnels(&self) -> Vec<u16> {
        let ports: Vec<u16> = self
            .calls_of("held")
            .iter()
            .map(|held| self.port_of(held))
            .collect();
        let beside: Vec<String> = self.events("beside").into_iter().map(|e| e.1).collect();
        assert_eq!(beside, vec!["0"; ports.len()], "{}: one ssh", self.name);
        ports
    }

    fn port_of(&self, held: &Call) -> u16 {
        assert_eq!(held.args.len(), 9, "{}: {:?}", self.name, held.args);
        let spec = held.args[6].clone();
        let port: u16 = spec
            .strip_prefix("127.0.0.1:")
            .and_then(|r| r.strip_suffix(":127.0.0.1:8443"))
            .and_then(|p| p.parse().ok())
            .unwrap_or_else(|| panic!("{}: the forward is {spec}", self.name));
        assert_eq!(
            held.args[..8],
            [
                "-T".to_string(),
                "-o".to_string(),
                "BatchMode=yes".to_string(),
                "-o".to_string(),
                "LogLevel=DEBUG1".to_string(),
                "-L".to_string(),
                spec,
                alias(1),
            ],
            "{}",
            self.name
        );
        assert!(held.args[8].starts_with(ENCODED), "{}", self.name);
        assert_ne!(port, 8443, "{}: the port is never a fixed one", self.name);
        port
    }

    /// The local port of the tunnel that opened: the last one tried. Each before it was one that
    /// another program had by the time ssh wanted it, which MAY happen in any case.
    fn tunnel_port(&self) -> u16 {
        let mut ports = self.tunnels();
        let port = ports.pop().expect("a tunnel");
        let taken: Vec<String> = self
            .events("bind-failed")
            .into_iter()
            .map(|e| e.1)
            .collect();
        let tried: Vec<String> = ports.iter().map(u16::to_string).collect();
        assert_eq!(tried, taken, "{}: tried again for no reason", self.name);
        port
    }

    fn assert_connection(&self, host: &str, port: u16, transport: &str) {
        let expected = [
            "[version]".to_string(),
            "format=1.0".to_string(),
            "[connect]".to_string(),
            format!("host={host}"),
            format!("port={port}"),
            format!("webport={port}"),
            format!("quicport={port}"),
            "proxytype=NONE".to_string(),
            format!("transport={transport}"),
            "certificatevalidationpolicy=ask-user".to_string(),
            "[options]".to_string(),
            "promptreconnect=false".to_string(),
        ];
        assert_eq!(self.connection(), expected, "{}", self.name);
    }

    /// The connection file the viewer was given, by its one argument.
    fn viewer_file(&self) -> PathBuf {
        let args = self.only("viewer").args;
        assert_eq!(args.len(), 1, "{}: one argument: {args:?}", self.name);
        let file = args[0].strip_prefix("--connection-file=");
        PathBuf::from(file.unwrap_or_else(|| panic!("{}: the argument is {}", self.name, args[0])))
    }

    /// What the viewer reached at the tunnel's port is this case's own ssh.
    fn reached_its_own_host(&self) {
        let reached = fs::read_to_string(self.ctl("viewer.reached")).expect("the viewer connected");
        assert_eq!(
            PathBuf::from(reached.trim()),
            self.root().join("ctl"),
            "{}",
            self.name
        );
    }

    /// A whole run through the tunnel that the viewer's close ends.
    fn tunnel_run(&self, args: &[&str]) -> (Done, u16) {
        let done = self.run(args);
        self.ended_by_the_viewer(&done);
        let port = self.tunnel_port();
        self.assert_connection("127.0.0.1", port, "websocket");
        self.reached_its_own_host();
        (done, port)
    }
}

impl Drop for Case {
    fn drop(&mut self) {
        let _ = fs::write(self.ctl("stop-all"), "");
        let until = Instant::now() + Duration::from_secs(10);
        while !self.alive().is_empty() && Instant::now() < until {
            thread::sleep(Duration::from_millis(20));
        }
    }
}

const DESKTOP: [&str; 3] = ["desktop", "-Host", PROJECT];
const DESKTOP_JOIN: [&str; 4] = ["desktop", "-Host", PROJECT, "-Join"];

// ---------------------------------------------------------------------------------------------
// The refusals
// ---------------------------------------------------------------------------------------------

#[test]
fn refuses_a_project_with_no_windows_host_and_starts_nothing() {
    let message = "agentspace: Project 'gpuproj.windows-amd64' has no host; provision -Host gpuproj -Platform windows/amd64 makes one.";
    let case = Case::new("no registry");
    fs::remove_file(case.state().join("hosts.json")).expect("removed");
    case.refused(&case.run_desktop(), message, &[]);

    // A project's Linux host never stands in for its Windows host.
    let case = Case::new("a linux host alone");
    case.host(&[host_record("linux/arm64", Some("g6.4xlarge"), None)]);
    case.refused(&case.run_desktop(), message, &[]);
}

#[test]
fn refuses_a_host_that_has_no_gpu() {
    for instance_type in [
        Some("m8a.xlarge"),
        Some("c8a.2xlarge"),
        Some("r8a.4xlarge"),
        Some("m9g.xlarge"),
        Some("g60.xlarge"),
        Some("g6f.xlarge"),
        Some("g6ee.xlarge"),
        Some("gr6.4xlarge"),
        Some("g5.xlarge"),
        Some("g7e.2xlarge"),
        Some("m8a.g6"),
        None,
    ] {
        let case = Case::new("no GPU");
        case.host(&[host_record("windows/amd64", instance_type, None)]);
        let done = case.run_desktop();
        assert_eq!(done.err, format!("{NO_GPU}\n"), "{instance_type:?}");
        case.refused(&done, NO_GPU, &[]);
    }
}

#[test]
fn takes_each_size_of_the_g6_and_g6e_families() {
    for instance_type in [
        "g6.xlarge",
        "g6.16xlarge",
        "g6.24xlarge",
        "g6e.xlarge",
        "g6e.48xlarge",
    ] {
        let case = Case::new("a GPU");
        case.host(&[host_record("windows/amd64", Some(instance_type), None)]);
        case.instance("stopped");
        let done = case.run_desktop();
        // Past the GPU's check and the lease's, to the instance's state.
        assert_eq!(
            done.err,
            "agentspace: Host 'gpuproj.windows-amd64' is stopped, and desktop starts no host.\n",
            "{instance_type}"
        );
    }
}

#[test]
fn refuses_without_a_ready_lease_and_writes_nothing() {
    let cases: Vec<(&'static str, Option<Vec<Lease>>)> = vec![
        ("no lease file", None),
        ("no record", Some(vec![])),
        (
            "a pending lease",
            Some(vec![Lease {
                state: "pending",
                left: None,
                ..Lease::ready(1)
            }]),
        ),
        (
            "an expired lease",
            Some(vec![Lease {
                left: Some(-60),
                ..Lease::ready(1)
            }]),
        ),
        (
            "a released lease",
            Some(vec![Lease {
                state: "released",
                ..Lease::ready(1)
            }]),
        ),
        (
            "a lease of another platform",
            Some(vec![Lease {
                platform: "linux/amd64",
                ..Lease::ready(1)
            }]),
        ),
        (
            "a lease of another project",
            Some(vec![Lease {
                project: "other",
                ..Lease::ready(1)
            }]),
        ),
        (
            "a lease of another driver",
            Some(vec![Lease {
                driver: "local",
                ..Lease::ready(1)
            }]),
        ),
    ];
    for (name, leases) in cases {
        let case = Case::new(name);
        match leases {
            None => fs::remove_file(case.state().join("leases.json")).expect("removed"),
            Some(leases) => case.leases(&leases),
        }
        let before = case.files();
        let done = case.run_desktop();
        case.refused(&done, NO_LEASE, &[]);
        assert!(case.files() == before, "{name}: something was written");
    }
}

/// While it is being replaced the file is not there, and that is not "no lease" (#0691).
#[test]
fn a_lease_file_that_is_being_replaced_is_not_no_lease() {
    let case = Case::new("replaced");
    let leases = case.state().join("leases.json");
    let temporary = leases.with_file_name("leases.json.0123456789abcdef0123456789abcdef.tmp");
    fs::rename(&leases, temporary).expect("moved");
    let done = case.run_desktop();
    assert!(done.err.contains("cannot be read: "), "{}", done.err);
    assert!(!done.err.contains(NO_LEASE), "{}", done.err);
    assert!(!done.err.contains("does not exist"), "{}", done.err);
}

#[test]
fn refuses_an_unreadable_lease_file_in_status_words() {
    let case = Case::new("an unreadable lease file");
    let path = case.state().join("leases.json");
    fs::write(&path, "not a state file").expect("written");
    let message = format!(
        "agentspace: The lease state file {} cannot be read: the state file is not valid.",
        path.display()
    );
    let before = case.files();
    case.refused(&case.run_desktop(), &message, &[]);
    assert!(case.files() == before, "something was written");
}

#[test]
fn reads_the_lease_file_of_the_state_folder_that_is_named() {
    let mut case = Case::new("a named state folder");
    let elsewhere = case.root().join("tmp").join("state");
    fs::create_dir_all(&elsewhere).expect("the folder");
    fs::rename(
        case.state().join("leases.json"),
        elsewhere.join("leases.json"),
    )
    .expect("moved");
    case.change("AGENTSPACE_STATE_DIR", Some(elsewhere.into_os_string()));
    case.instance("stopped");
    case.refused(
        &case.run_desktop(),
        "agentspace: Host 'gpuproj.windows-amd64' is stopped, and desktop starts no host.",
        &["aws"],
    );
}

#[test]
fn refuses_an_instance_that_is_not_running_before_any_ssh() {
    for state in [
        "stopped",
        "stopping",
        "pending",
        "shutting-down",
        "terminated",
    ] {
        let case = Case::new("not running");
        case.instance(state);
        let before = case.files();
        let done = case.run_desktop();
        case.refused(
            &done,
            &format!(
                "agentspace: Host 'gpuproj.windows-amd64' is {state}, and desktop starts no host."
            ),
            &["aws"],
        );
        assert_eq!(
            case.only("aws").args,
            [
                "ec2",
                "describe-instances",
                "--region",
                "us-east-2",
                "--output",
                "json",
                "--instance-ids",
                INSTANCE
            ],
            "{state}"
        );
        assert!(case.files() == before, "{state}: something was written");
    }
}

#[test]
fn asks_the_region_the_hosts_record_names() {
    let case = Case::new("a region");
    case.host(&[host_record(
        "windows/amd64",
        Some("g6e.4xlarge"),
        Some("eu-west-3"),
    )]);
    case.instance("stopped");
    case.run_desktop();
    let args = case.only("aws").args;
    assert_eq!(args[2..4], ["--region", "eu-west-3"]);
}

#[test]
fn an_answer_aws_refuses_starts_no_ssh() {
    let case = Case::new("a lost sign-in");
    case.set("aws.code", "255");
    case.set(
        "aws.err",
        "An error occurred (ExpiredToken): The security token included in the request is expired",
    );
    let done = case.run_desktop();
    assert_eq!(done.code, Some(1), "{}", done.err);
    assert_eq!(done.lines().len(), 1, "{}", done.err);
    assert!(done.err.starts_with("agentspace: AWS sign-in has expired."));
    assert_eq!(case.kinds(), ["aws"]);
}

#[test]
fn refuses_a_platform_other_than_windows() {
    for platform in ["linux/arm64", "linux/amd64", "LINUX/AMD64"] {
        let case = Case::new("another platform");
        let normalized = platform.to_lowercase();
        case.host(&[host_record(&normalized, Some("g6.4xlarge"), None)]);
        let done = case.run(&["desktop", "-Host", PROJECT, "-Platform", platform]);
        case.refused(&done, PLATFORM_REFUSED, &[]);
    }
    for platform in ["windows/amd64", "Windows/AMD64"] {
        let case = Case::new("windows by name");
        case.instance("stopped");
        let done = case.run(&["desktop", "-Host", PROJECT, "-Platform", platform]);
        case.refused(
            &done,
            "agentspace: Host 'gpuproj.windows-amd64' is stopped, and desktop starts no host.",
            &["aws"],
        );
    }
}

#[test]
fn refuses_each_parameter_it_does_not_take() {
    let rows: [(&[&str], &str); 9] = [
        (
            &["-All"],
            "agentspace: -All applies to status, down and sync alone.",
        ),
        (
            &["-Alias", "box"],
            "agentspace: -Alias applies to up alone.",
        ),
        (
            &["-InstanceType", "m8a.xlarge"],
            "agentspace: -InstanceType applies to deploy alone.",
        ),
        (
            &["-Confirm", "gpuproj"],
            "agentspace: -Confirm applies to retire, disk and aws-roles alone.",
        ),
        (
            &["-Unleased"],
            "agentspace: -Unleased applies to down alone.",
        ),
        (
            &["-Project", "gpuproj"],
            "agentspace: -Project does not apply to desktop.",
        ),
        (
            &["-Remove"],
            "agentspace: -Remove does not apply to desktop.",
        ),
        (
            &["-Set", "us-east-1"],
            "agentspace: -Set does not apply to desktop.",
        ),
        (
            &["-Region", "us-east-1"],
            "agentspace: -Region does not apply to desktop.",
        ),
    ];
    for (extra, message) in rows {
        let case = Case::new("a parameter it does not take");
        let mut args = DESKTOP.to_vec();
        args.extend_from_slice(extra);
        case.refused(&case.run(&args), message, &[]);
    }
}

#[test]
fn needs_a_host() {
    let case = Case::new("no -Host");
    case.refused(
        &case.run(&["desktop"]),
        "agentspace: desktop needs -Host <project>.",
        &[],
    );
    let case = Case::new("a platform and no -Host");
    case.refused(
        &case.run(&["desktop", "-Platform", "windows/amd64"]),
        "agentspace: -Platform needs -Host <project>.",
        &[],
    );
}

#[test]
fn checks_the_gpu_before_the_lease_and_the_lease_before_the_instance() {
    let case = Case::new("no GPU and no lease");
    case.host(&[host_record("windows/amd64", Some("m8a.4xlarge"), None)]);
    case.leases(&[]);
    case.instance("stopped");
    case.refused(&case.run_desktop(), NO_GPU, &[]);

    let case = Case::new("no lease and a stopped host");
    case.leases(&[]);
    case.instance("stopped");
    case.refused(&case.run_desktop(), NO_LEASE, &[]);
}

#[test]
fn connects_by_the_name_of_the_lease_that_expires_last() {
    let case = Case::new("two leases");
    case.leases(&[
        Lease {
            left: Some(600),
            ..Lease::ready(1)
        },
        Lease {
            left: Some(7200),
            ..Lease::ready(2)
        },
        Lease {
            left: Some(1200),
            ..Lease::ready(3)
        },
    ]);
    case.answer("address", 0, "not an address\n");
    case.run_desktop();
    let args = case.only("address").args;
    assert_eq!(args[5], alias(2));
}

#[test]
fn a_lease_whose_ssh_name_is_no_alias_starts_no_ssh() {
    let case = Case::new("a name that is no alias");
    let path = case.state().join("leases.json");
    let text = fs::read_to_string(&path).expect("read");
    fs::write(
        &path,
        text.replace(&format!("\"{}\"", alias(1)), "\"-oProxyCommand=x\""),
    )
    .expect("written");
    // The reader of the lease state file refuses the name before `desktop` sees it, in the words
    // it has for any file that is not valid.
    let done = case.run_desktop();
    assert_eq!(done.code, Some(1), "{}", done.err);
    assert_eq!(done.lines().len(), 1, "{}", done.err);
    assert!(
        done.err.starts_with("agentspace: The lease state file ")
            && done
                .err
                .ends_with(" cannot be read: the state file is not valid.\n"),
        "{}",
        done.err
    );
    assert_eq!(case.kinds(), Vec::<String>::new());
    case.nothing_left();
}

// ---------------------------------------------------------------------------------------------
// Over Tailscale
// ---------------------------------------------------------------------------------------------

#[test]
fn over_tailscale_opens_the_viewer_and_ends_when_it_closes() {
    let case = Case::new("over Tailscale");
    let registry = fs::read(case.state().join("hosts.json")).expect("read");
    let leases = fs::read(case.state().join("leases.json")).expect("read");
    let done = case.run_desktop();
    case.ended_by_the_viewer(&done);

    assert_eq!(
        case.kinds(),
        [
            "aws",
            "address",
            "tailscale",
            "held",
            "certificate",
            "viewer"
        ]
    );
    assert_eq!(
        case.only("tailscale").args,
        ["ping", "--c", "30", "--timeout", "2s", TAILNET]
    );
    let certificate = case.only("certificate").args;
    assert_eq!(certificate.len(), 7, "{certificate:?}");
    assert_eq!(
        certificate[..6],
        [
            "-T".to_string(),
            "-o".to_string(),
            "BatchMode=yes".to_string(),
            "-o".to_string(),
            "ClearAllForwardings=yes".to_string(),
            alias(1),
        ]
    );
    assert!(certificate[6].starts_with(ENCODED), "{}", certificate[6]);
    assert!(script_of(&case, "certificate").contains(&format!("'{TAILNET}', 8443")));
    assert!(done.shows_fingerprint(), "{}", done.err);
    assert!(!done.err.contains("gpu-marker"), "{}", done.err);
    assert_eq!(
        case.only("address").args,
        [
            "-T",
            "-o",
            "BatchMode=yes",
            "-o",
            "ClearAllForwardings=yes",
            alias(1).as_str(),
            ADDRESS
        ]
    );
    let stdin: Vec<String> = case.events("stdin").into_iter().map(|e| e.1).collect();
    assert_eq!(
        stdin,
        ["address 0", "certificate 0"],
        "each question's input is closed"
    );
    let held = case.only("held").args;
    assert_eq!(held.len(), 7, "{held:?}");
    assert_eq!(
        held[..6],
        [
            "-T".to_string(),
            "-o".to_string(),
            "BatchMode=yes".to_string(),
            "-o".to_string(),
            "ClearAllForwardings=yes".to_string(),
            alias(1),
        ]
    );
    assert!(held[6].starts_with(ENCODED), "{}", held[6]);

    let file = case.viewer_file();
    assert_eq!(
        file.parent(),
        Some(case.host_folder().as_path()),
        "the connection file is in the host's own folder"
    );
    assert!(!file.exists(), "the connection file is deleted");
    case.assert_connection(TAILNET, 8443, "auto");

    assert!(done.has_line(OVER_TAILSCALE), "{}", done.err);
    assert!(
        !done.err.contains(TAILNET),
        "the address is never printed: {}",
        done.err
    );
    // Each ssh tells its ProxyCommand to start no host, for one that stops after the check.
    let told: Vec<String> = case.events("no-start").into_iter().map(|e| e.1).collect();
    assert_eq!(told, ["address 1", "held 1", "certificate 1"]);
    // One stamp at once; the next is 5 minutes away. The last question comes once the viewer has
    // closed.
    assert_eq!(
        case.lines_beside_the_viewer(),
        (1, 1),
        "stamps with the real interval"
    );
    assert!(
        fs::read(case.state().join("hosts.json")).expect("read") == registry,
        "hosts.json changed"
    );
    assert!(
        fs::read(case.state().join("leases.json")).expect("read") == leases,
        "leases.json changed"
    );
    assert!(
        !case.state().join("leases.lock").exists(),
        "a lock was taken on the lease file"
    );
    // The viewer is opened only when the connection has answered.
    let answered = case.events("answer")[0].0;
    assert!(case.events("viewer-start")[0].0 >= answered);
}

#[test]
fn each_step_that_can_take_long_is_said_before_it_starts() {
    let case = Case::new("a slow connection");
    case.set("address.cfg", "delay_ms=4000");
    case.set("tailscale.cfg", "delay_ms=4000");
    case.held("first_delay_ms=4000");
    let running = case.desktop();
    for (kind, line, next) in [
        ("address", CONNECTING, "tailscale"),
        ("tailscale", TRYING, "held"),
        ("held", HOLDING, "certificate"),
    ] {
        case.wait_for(kind, Duration::from_secs(30), || {
            !case.calls_of(kind).is_empty()
        });
        case.wait_for(line, Duration::from_secs(2), || {
            running.err().lines().any(|l| l == line)
        });
        assert!(case.calls_of(next).is_empty(), "{line} came late");
    }
    case.ended_by_the_viewer(&running.wait(Duration::from_secs(60)));
}

#[test]
fn quiet_suppresses_the_line_that_says_the_way() {
    let case = Case::new("quiet");
    let done = case.run(&["desktop", "-Host", PROJECT, "-Quiet"]);
    case.ended_by_the_viewer(&done);
    assert!(!done.err.contains("Opening the desktop"), "{}", done.err);
    assert_eq!(done.lines(), FINGERPRINT);
    assert!(
        done.shows_fingerprint(),
        "-Quiet keeps the fingerprint: {}",
        done.err
    );
}

#[test]
fn takes_an_address_at_each_end_of_tailscales_range() {
    for (out, address) in [
        ("100.64.0.0\r\n", "100.64.0.0"),
        ("100.127.255.255", "100.127.255.255"),
    ] {
        let case = Case::short("an end of the range");
        case.answer("address", 0, out);
        let done = case.run_desktop();
        case.ended_by_the_viewer(&done);
        case.assert_connection(address, 8443, "auto");
    }
}

#[test]
fn a_first_answer_that_takes_long_is_waited_for() {
    // Longer than a later answer gets (3 seconds here, 60 in the product).
    let case = Case::short("a slow first answer");
    case.held("first_delay_ms=4000");
    let done = case.desktop().wait(Duration::from_secs(30));
    case.ended_by_the_viewer(&done);
    assert!(case.events("viewer-start")[0].0 >= case.events("answer")[0].0);
}

#[test]
fn an_answer_with_a_bare_line_feed_is_an_answer() {
    let case = Case::new("a line feed alone");
    case.held("eol=lf");
    let done = case.run_desktop();
    case.ended_by_the_viewer(&done);
}

#[test]
fn what_ssh_says_of_the_keepers_forwards_never_ends_or_blocks_the_connection() {
    let case = Case::new("a chatty ssh");
    case.held("noise=1000000 noise_out=1000000");
    case.set("address.err", &"n".repeat(1_000_000));
    let done = case.run_desktop();
    case.ended_by_the_viewer(&done);
    // What ssh said of its port is not lost in what it says after it.
    let case = Case::new("a loud tunnel");
    case.answer("address", 11, "Tailscale is not installed.\n");
    case.held("noise=1000000 noise_accept=1000000");
    let done = case.run_desktop();
    case.ended_by_the_viewer(&done);
}

#[test]
fn refuses_an_answer_that_is_not_a_tailscale_address_and_never_shows_it() {
    for answer in [
        "",
        "\n",
        "100.63.255.255\n",
        "100.128.0.0\n",
        "10.11.12.13\n",
        "192.168.201.202\n",
        "127.0.0.1\n",
        "100.064.0.1\n",
        "100.100.001.1\n",
        "100.100.100.256\n",
        "100.100.100\n",
        "100.100.100.100.100\n",
        "100.100.100.100/32\n",
        "100.100.100.100:8443\n",
        " 100.100.100.100\n",
        "100.100.100.100 \n",
        "100.100.100.100\n100.100.100.101\n",
        "100.100.100.100\nand more\n",
        "Joined.\n100.100.100.100\n",
        "gpu-host.tail-scale.ts.net\n",
        "fd7a:115c:a1e0::1\n",
    ] {
        let case = Case::new("an answer that cannot be read");
        case.answer("address", 0, answer);
        let done = case.run_desktop();
        assert_eq!(done.said(), [UNREADABLE_ANSWER], "{answer:?}");
        case.refused(&done, UNREADABLE_ANSWER, &["aws", "address"]);
        assert_eq!(case.host_files(), Vec::<String>::new(), "{answer:?}");
    }
}

#[test]
fn refuses_a_very_large_answer_and_returns() {
    let case = Case::new("a very large answer");
    let mut answer = format!("{TAILNET}\n");
    answer.push_str(&"1".repeat(8 * 1024 * 1024));
    case.answer("address", 0, &answer);
    let done = case.run_desktop();
    case.refused(&done, UNREADABLE_ANSWER, &["aws", "address"]);
}

#[test]
fn a_connection_that_fails_is_not_an_answer_and_no_tunnel_is_tried() {
    let case = Case::new("ssh's own failure");
    case.answer("address", 255, "");
    case.set(
        "address.err",
        "Warning: a first line that is not the last\nConnection closed by UNKNOWN port 65535\n",
    );
    let done = case.run_desktop();
    assert_eq!(done.code, Some(1), "{}", done.err);
    assert_eq!(done.said().len(), 1, "{}", done.err);
    assert!(done.said()[0].starts_with("agentspace: "), "{}", done.err);
    assert!(
        done.err.contains("Connection closed by UNKNOWN port 65535"),
        "ssh's last line is shown: {}",
        done.err
    );
    assert_eq!(case.kinds(), ["aws", "address"]);
    assert_eq!(case.host_files(), Vec::<String>::new());
    case.nothing_left();
}

/// The values that no line this command prints may hold (A4), each with a name for it.
fn secrets(case: &Case) -> Vec<(&'static str, String)> {
    vec![
        ("an account", "123456789012".to_string()),
        ("an instance", INSTANCE.to_string()),
        ("a volume", "vol-1234567890abcdef0".to_string()),
        ("a VPC", "vpc-1234567890abcdef0".to_string()),
        ("a UUID", "0f8fad5b-d9cb-469f-a165-70867728950e".to_string()),
        ("a lease's alias", alias(1)),
        ("a public address", "203.0.113.7".to_string()),
        ("a Tailscale address", TAILNET.to_string()),
        ("an e-mail address", "someone@example.com".to_string()),
        ("the home", case.profile().display().to_string()),
        (
            "a URL",
            "https://login.tailscale.com/a/1a2b3c4d5e".to_string(),
        ),
    ]
}

#[test]
fn masks_the_last_line_of_ssh() {
    let names: Vec<&str> = secrets(&Case::new("names")).iter().map(|s| s.0).collect();
    for name in names {
        let case = Case::new("a masked line of ssh");
        let value = secrets(&case)
            .into_iter()
            .find(|s| s.0 == name)
            .expect("the value")
            .1;
        case.answer("address", 255, "");
        case.set("address.err", &format!("kex marker {value} tail\n"));
        let done = case.run_desktop();
        assert_eq!(done.said().len(), 1, "{name}");
        assert!(
            done.err.contains("kex marker "),
            "{name}: the line is shown"
        );
        assert!(
            done.err.contains(" tail"),
            "{name}: the line is shown whole"
        );
        assert!(!done.err.contains(&value), "{name} is printed");
    }
}

/// A made-up user name in a path, in each form a path is printed in, wherever a line of ssh's or of
/// the host's is shown.
#[test]
fn masks_a_user_name_in_each_form_of_a_path_and_in_each_place() {
    for path in [
        r"C:\Users\Made Up\.ssh\config",
        r"C:\\Users\\Made Up\\.ssh\\config",
        r"C:\\Users\\Made Up/.ssh/config",
        "C:/Users/Made Up/.ssh/config",
        "/c/Users/Made Up/.ssh/config",
    ] {
        let line = format!("marker, bad permissions on {path}\n");
        for place in ["address", "host's words", "join", "join's words", "held"] {
            let case = Case::short("a user name");
            case.answer("address", 10, "Tailscale is stopped.\n");
            match place {
                "address" => {
                    case.answer("address", 255, "");
                    case.set("address.err", &line);
                }
                "host's words" => case.answer("address", 1, &line),
                "join" => {
                    case.answer("join", 255, "");
                    case.set("join.err", &line);
                }
                "join's words" => case.answer("join", 1, &line),
                _ => {
                    case.answer("address", 11, "");
                    case.set("die.err", &line);
                    case.set("die", "255");
                }
            }
            let done = if place.starts_with("join") {
                case.run(&DESKTOP_JOIN)
            } else {
                case.run_desktop()
            };
            assert!(done.err.contains("marker, bad"), "{place}: {}", done.err);
            assert!(!done.err.contains("Made"), "{place}: {}", done.err);
            assert!(done.err.contains("/.ssh") || done.err.contains(r"\.ssh"));
        }
    }
}

#[test]
fn masks_control_characters_and_cuts_a_long_line() {
    let case = Case::new("control characters");
    case.answer("address", 255, "");
    case.set("address.err", "kex \u{1b}[31mred\u{7}\u{8} marker\ttail\n");
    let done = case.run_desktop();
    assert!(done.err.contains("marker"), "{:?}", done.err);
    assert!(!done.said()[0].contains(char::is_control), "{:?}", done.err);
}

/// The `z`s of ssh's last line that are shown, when that line is `said`.
fn shown_of_a_long_line(said: &str) -> usize {
    let case = Case::new("a long line");
    case.answer("address", 255, "");
    case.set("address.err", &format!("{said}\n"));
    let done = case.run_desktop();
    assert_eq!(done.said().len(), 1, "{}", done.err);
    done.err.matches('z').count()
}

#[test]
fn cuts_a_long_line_at_200_characters() {
    for said in ["z".repeat(1500), "zzzzzzzzz ".repeat(600)] {
        let shown = shown_of_a_long_line(&said);
        assert!(
            (100..=200).contains(&shown),
            "a line is cut at 200 characters; {shown} of its characters are shown"
        );
    }
}

#[test]
fn a_very_long_line_with_no_space_is_still_shown_cut() {
    let shown = shown_of_a_long_line(&"z".repeat(5000));
    assert!(
        (100..=200).contains(&shown),
        "a line is cut at 200 characters; {shown} of its characters are shown"
    );
}

// ---------------------------------------------------------------------------------------------
// Through the tunnel
// ---------------------------------------------------------------------------------------------

#[test]
fn a_host_without_tailscale_is_seen_through_the_tunnel() {
    let case = Case::new("Tailscale is not installed");
    case.answer(
        "address",
        11,
        "an earlier line\nTailscale is not installed marker 203.0.113.7\n",
    );
    let (done, _) = case.tunnel_run(&DESKTOP);
    assert_eq!(
        case.kinds(),
        ["aws", "address", "held", "certificate", "viewer"]
    );
    let way = done
        .lines()
        .into_iter()
        .find(|l| l.starts_with(THROUGH_TUNNEL))
        .unwrap_or_else(|| panic!("no line says the way: {}", done.err));
    assert!(way.ends_with(NOT_INSTALLED), "{way}");
    assert!(
        done.err.contains("Tailscale is not installed marker "),
        "the host's last line is shown: {}",
        done.err
    );
    assert!(!done.err.contains("203.0.113.7"), "and masked");
}

#[test]
fn any_other_answer_means_the_tunnel_and_never_that_tailscale_is_missing() {
    for (code, last) in [
        (1, "marker-one"),
        (2, "marker-two"),
        (13, "marker-three"),
        (127, "marker-four"),
    ] {
        let case = Case::short("another answer");
        // An address beside another exit code is no address.
        case.answer("address", code, &format!("{TAILNET}\n{last}\n"));
        let (done, _) = case.tunnel_run(&DESKTOP);
        assert_eq!(
            case.kinds(),
            ["aws", "address", "held", "certificate", "viewer"],
            "{code}"
        );
        assert!(
            done.err.contains(last),
            "{code}: the host's last line is shown: {}",
            done.err
        );
        assert!(
            done.has_line(&format!("{THROUGH_TUNNEL}{UNSAID}")),
            "{code}: {}",
            done.err
        );
        assert!(!done.err.contains(NOT_INSTALLED), "{code}: {}", done.err);
    }
}

/// A host last brought in step before v1.15 has no script, whether Tailscale is there or not (seen
/// on a real host, 2026-12-26).
#[test]
fn a_host_without_the_script_is_told_apart_and_what_mends_it_is_said() {
    let case = Case::new("no script");
    // As PowerShell 7 says it: the reason first, then its help text.
    case.answer("address", 64, "");
    case.set(
        "address.err",
        "The argument 'C:/ProgramData/agentspace/agentspace-tailscale.ps1' is not recognized as the name of a script file.\n\nUsage: pwsh[.exe]\n\nAll parameters are case-insensitive.\n",
    );
    let (done, _) = case.tunnel_run(&DESKTOP);
    assert_eq!(
        case.kinds(),
        ["aws", "address", "held", "certificate", "viewer"]
    );
    assert!(
        done.has_line(&format!("{THROUGH_TUNNEL}{NO_SCRIPT}")),
        "{}",
        done.err
    );
    for not in [NOT_INSTALLED, "case-insensitive", "The host said"] {
        assert!(!done.err.contains(not), "{not}: {}", done.err);
    }
}

const LINK: &str = "https://login.tailscale.com/a/1a2b3c4d5e6f";

/// D208 S4: the plain form never has the host join, since that stops its DCV.
#[test]
fn a_host_that_has_not_joined_is_seen_through_the_tunnel_and_is_not_asked_to_join() {
    for quiet in [false, true] {
        let case = Case::short("not joined");
        case.answer("address", 10, "Tailscale is stopped.\n");
        case.answer("join", 12, &format!("{LINK}\n"));
        let mut args = DESKTOP.to_vec();
        if quiet {
            args.push("-Quiet");
        }
        let (done, _) = case.tunnel_run(&args);
        assert_eq!(
            case.kinds(),
            ["aws", "address", "held", "certificate", "viewer"]
        );
        assert_eq!(done.has_line(&way_not_joined()), !quiet, "{}", done.err);
        assert!(!done.err.contains(LINK), "{}", done.err);
        assert!(script_of(&case, "certificate").contains("'127.0.0.1', 8443"));
    }
}

// ---------------------------------------------------------------------------------------------
// -Join
// ---------------------------------------------------------------------------------------------

impl Case {
    /// A host that has not joined, whose script gives [`LINK`], and which has joined at the `n`th
    /// question for its address. The script's next `-Join` then starts DCV.
    fn joins_at(&self, n: usize) {
        self.answer("address", 10, "Tailscale is stopped.\n");
        for call in [n, n + 1] {
            self.answer(&format!("address.{call}"), 0, &format!("{TAILNET}\n"));
        }
        self.answer("join", 12, &format!("To join, open this:\r\n{LINK}\r\n"));
        self.answer("join.2", 0, "Joined.\n");
    }

    /// The command failed with `message` as its last line, opened no viewer and left nothing.
    fn failed_with(&self, done: &Done, message: &str) {
        assert_eq!(done.code, Some(1), "{}: {}", self.name, done.err);
        let last = done.lines().last().copied();
        assert_eq!(last, Some(message), "{}: {}", self.name, done.err);
        assert_eq!(done.out, "", "{}", self.name);
        assert!(self.calls_of("viewer").is_empty(), "{}", self.name);
        assert_eq!(self.host_files(), Vec::<String>::new(), "{}", self.name);
        self.ssh_is_gone();
        self.nothing_left();
    }

    /// No file but the stand-ins' own answers holds the link.
    fn no_file_holds_the_link(&self) {
        for (path, bytes) in self.files() {
            let held = bytes.windows(LINK.len()).any(|w| w == LINK.as_bytes());
            assert!(!held, "the link is in {}", path.display());
        }
    }
}

#[test]
fn a_join_shows_the_link_waits_for_the_host_and_opens_over_tailscale() {
    for quiet in [false, true] {
        let case = Case::short("joining");
        case.joins_at(3);
        let mut args = DESKTOP_JOIN.to_vec();
        if quiet {
            args.push("-Quiet");
        }
        let done = case.run(&args);
        case.ended_by_the_viewer(&done);
        assert_eq!(
            case.kinds(),
            [
                "aws",
                "address",
                "held",
                "install",
                "join",
                "address",
                "address",
                "join",
                "address",
                "tailscale",
                "held",
                "certificate",
                "viewer"
            ]
        );
        for join in case.calls_of("join") {
            assert_eq!(
                join.args,
                [
                    "-T",
                    "-o",
                    "BatchMode=yes",
                    "-o",
                    "ClearAllForwardings=yes",
                    alias(1).as_str(),
                    JOIN
                ]
            );
        }
        for held in case.calls_of("held") {
            assert_eq!(held.args[4], "ClearAllForwardings=yes");
            assert!(held.args[6].starts_with(ENCODED));
        }
        case.assert_connection(TAILNET, 8443, "auto");

        // The link, for the person alone and whatever `-Quiet` says, between its two lines.
        let lines = done.lines();
        let at = lines.iter().position(|l| *l == LINK).expect("the link");
        assert_eq!((lines[at - 1], lines[at + 1]), (LINK_TITLE, LINK_AFTER));
        assert_eq!(done.err.matches(LINK).count(), 1, "{}", done.err);
        assert!(!done.out.contains(LINK));
        case.no_file_holds_the_link();
        for line in [JOINING, WAITING, JOINED, STARTING, OVER_TAILSCALE] {
            assert_eq!(done.has_line(line), !quiet, "{line}: {}", done.err);
        }
        // The host is asked once a poll, over ssh, and its proof of life is stamped meanwhile.
        let asked: Vec<u128> = case
            .events("stdin")
            .into_iter()
            .filter(|e| e.1.starts_with("address"))
            .map(|e| e.0)
            .collect();
        assert!(asked[2] - asked[1] >= 450, "{asked:?}");
        assert!(
            case.events("line")[0].0 <= asked[1],
            "stamped before the wait"
        );
        // The connection of the wait has ended before the desktop's is opened.
        assert!(case.events("eof")[0].0 <= case.events("line")[1].0);
    }
}

/// The wait goes on after a question that fails, and stamps the proof of life each time it is due.
#[test]
fn the_wait_for_a_join_outlives_a_failed_question_and_keeps_the_host_up() {
    let mut case = Case::new("a question that fails");
    // The wait is two stamps long, 24 seconds here. The host has joined at its third question, which
    // comes 15 seconds in and later on a slow machine.
    case.change("AGENTSPACE_DESKTOP_TEST_SECONDS", Some("12".into()));
    case.joins_at(4);
    case.answer("address.2", 255, "");
    case.answer("address.3", 0, "not an address\n");
    let done = case.run(&DESKTOP_JOIN);
    case.ended_by_the_viewer(&done);
    assert!(done.has_line(OVER_TAILSCALE), "{}", done.err);
    let left = case.events("eof")[0].0;
    let stamps = case.events("line").iter().filter(|e| e.0 < left).count();
    assert_stamps(stamps, 2, 12, &done);
}

#[test]
fn a_join_that_nobody_approves_is_given_up_and_says_what_is_left_to_do() {
    let mut case = Case::new("no approval");
    // The wait is two stamps long: 12 seconds here, and 10 minutes for a person.
    case.change("AGENTSPACE_DESKTOP_TEST_SECONDS", Some("6".into()));
    case.joins_at(100);
    let done = case.run(&DESKTOP_JOIN);
    case.failed_with(
        &done,
        "agentspace: The host did not join Tailscale within 12 seconds. Its desktop cannot be seen until it has joined and agentspace-operator desktop -Host gpuproj -Join was run again.",
    );
    assert!(done.took >= Duration::from_secs(12), "{:?}", done.took);
    assert_eq!(case.calls_of("join").len(), 1);
    assert_eq!(done.err.matches(LINK).count(), 1, "{}", done.err);
    case.no_file_holds_the_link();
}

/// A question that is never answered does not carry the wait past its end.
#[test]
fn the_wait_for_a_join_ends_in_time_beside_a_question_that_hangs() {
    let mut case = Case::new("a question that hangs");
    case.change("AGENTSPACE_DESKTOP_TEST_SECONDS", Some("6".into()));
    case.joins_at(100);
    case.set("address.cfg", "hang_from=2");
    let done = case.run(&DESKTOP_JOIN);
    assert_eq!(done.code, Some(1), "{}", done.err);
    assert!(
        done.err
            .contains("did not join Tailscale within 12 seconds")
    );
    assert!(done.took < Duration::from_secs(25), "{:?}", done.took);
    case.ssh_is_gone();
}

/// A connection that stays and answers nothing is a lost one after 60 seconds.
#[test]
fn a_connection_that_answers_no_stamp_ends_the_wait() {
    let case = Case::short("no answer in the wait");
    case.set("stamp.seconds", "6");
    case.joins_at(100);
    case.held("answers=ok,silent ignore_eof=1");
    let done = case.start(&DESKTOP_JOIN).wait(Duration::from_secs(30));
    assert_eq!(done.code, Some(1), "{}", done.err);
    assert!(
        done.err.contains("has ended before the host joined"),
        "{}",
        done.err
    );
    let took = done.took.as_secs();
    assert!((9..=18).contains(&took), "a stamp and its answer: {took}");
    case.ssh_is_gone();
}

#[test]
fn a_connection_lost_during_the_wait_ends_it() {
    let case = Case::new("lost in the wait");
    case.joins_at(100);
    let running = case.start(&DESKTOP_JOIN);
    case.wait_for("the wait", Duration::from_secs(30), || {
        running.err().lines().any(|l| l == WAITING)
    });
    case.set("die", "255");
    let done = running.wait(Duration::from_secs(30));
    case.failed_with(
        &done,
        "agentspace: The connection to the host has ended before the host joined Tailscale, so its desktop cannot be seen. Run agentspace-operator desktop -Host gpuproj -Join again.",
    );
}

#[test]
fn a_link_that_is_not_tailscales_is_not_shown() {
    for (name, out, mark) in [
        (
            "plain http",
            "http://login.tailscale.com/a/bad-one",
            "bad-one",
        ),
        (
            "a host that looks like it",
            "https://login.tailscale.com.evil.example/a/bad-two",
            "bad-two",
        ),
        (
            "another host",
            "https://evil.example/?https://login.tailscale.com/bad-three",
            "bad-three",
        ),
        (
            "a space",
            "https://login.tailscale.com/a/bad-four and more",
            "bad-four",
        ),
        (
            "a character that is not ASCII",
            "https://login.tailscale.com/a/bad-five\u{e9}",
            "bad-five",
        ),
        (
            "a control character",
            "https://login.tailscale.com/a/bad-six\u{1b}[2J",
            "bad-six",
        ),
        (
            "not the last line",
            "https://login.tailscale.com/a/bad-seven\nand then another line",
            "bad-seven",
        ),
    ] {
        let case = Case::new("a link that is refused");
        case.answer("address", 10, "Tailscale is stopped.\n");
        case.answer("join", 12, &format!("{out}\n"));
        let done = case.run(&DESKTOP_JOIN);
        case.failed_with(
            &done,
            &format!("agentspace: Joining Tailscale failed: the host gave no link that can be used. {MAY_BE_STOPPED}"),
        );
        assert_eq!(
            case.kinds(),
            ["aws", "address", "held", "install", "join"],
            "{name}"
        );
        assert!(!done.err.contains(mark), "{name}: shown: {}", done.err);
    }
}

#[test]
fn named_host_desktop_joins_and_opens_only_the_requested_gpu_host() {
    let case = Case::new("two GPU hosts");
    let gpu = host_record("windows/amd64", Some("g6.4xlarge"), None);
    let mut named: serde_json::Value = serde_json::from_str(&gpu).unwrap();
    named["host"] = "render".into();
    named["stack"] = "agentspace-windows-amd64-host-gpuproj--render".into();
    case.host(&[
        gpu.replace(INSTANCE, "i-0123456789abcdef0"),
        named.to_string(),
        host_record("linux/arm64", None, None).replace(INSTANCE, "i-0fedcba9876543210"),
    ]);
    let mut lease: serde_json::Value = serde_json::from_str(&Lease::ready(2).text()).unwrap();
    lease["host"] = "render".into();
    let longer = Lease {
        left: Some(7200),
        ..Lease::ready(1)
    };
    let file = case.state().join("leases.json");
    fs::write(
        &file,
        format!(r#"{{"version":0,"leases":[{},{}]}}"#, longer.text(), lease),
    )
    .unwrap();
    let registry = case.state().join("hosts.json");
    let before = fs::read(&registry).unwrap();
    case.answer("address", 10, "Tailscale is stopped.\n");
    case.answer("address.2", 0, &format!("{TAILNET}\n"));
    case.answer("join", 0, "Joined.\n");
    let done = case.run(&["desktop", "-Host", "gpuproj.render", "-Join"]);
    case.ended_by_the_viewer(&done);
    assert!(case.only("aws").args.iter().any(|arg| arg == INSTANCE));
    let join = case.only("join");
    assert!(join.args[5] == alias(2));
    assert!(join.args[6] == JOIN.replace("gpuproj-windows-amd64", "gpuproj-render"));
    assert!(
        case.calls_of("address")
            .iter()
            .all(|call| call.args[5] == alias(2))
    );
    assert!(
        case.viewer_file().parent()
            == Some(
                case.state()
                    .join("hosts")
                    .join("gpuproj.windows-amd64.render")
                    .as_path()
            )
    );
    assert!(!case.viewer_file().exists());
    assert!(fs::read(registry).unwrap() == before);
    case.assert_connection(TAILNET, 8443, "auto");
    assert!(done.has_line("Opening the desktop of gpuproj.windows-amd64.render over Tailscale."));
}

#[test]
fn a_join_that_says_joined_at_once_needs_no_link() {
    let case = Case::new("joined by now");
    case.answer("address", 10, "Tailscale is stopped.\n");
    case.answer("address.2", 0, &format!("{TAILNET}\n"));
    case.answer("join", 0, "Joined.\n");
    let done = case.run(&DESKTOP_JOIN);
    case.ended_by_the_viewer(&done);
    assert_eq!(
        case.kinds(),
        [
            "aws",
            "address",
            "held",
            "install",
            "join",
            "address",
            "tailscale",
            "held",
            "certificate",
            "viewer"
        ]
    );
    case.assert_connection(TAILNET, 8443, "auto");
    assert!(done.has_line(OVER_TAILSCALE), "{}", done.err);
}

#[test]
fn a_join_that_says_joined_and_an_address_that_says_not_is_a_failure() {
    let case = Case::new("joined and still not");
    case.answer("address", 10, "Tailscale is stopped.\n");
    case.answer("join", 0, "Joined.\n");
    let done = case.run(&DESKTOP_JOIN);
    case.failed_with(
        &done,
        "agentspace: The host said that it has joined Tailscale, and then gave no address there. Run agentspace-operator desktop -Host gpuproj -Join again.",
    );
    assert_eq!(
        case.kinds(),
        ["aws", "address", "held", "install", "join", "address"]
    );
}

/// The host's last line, masked, in a join that fails before the approval and in one after it.
#[test]
fn a_join_that_fails_is_a_failure_with_the_hosts_last_line() {
    for (failing, code, start) in [
        ("join", 1, "agentspace: Joining Tailscale failed: "),
        ("join", 2, "agentspace: Joining Tailscale failed: "),
        (
            "join.2",
            1,
            "agentspace: The host has joined Tailscale, and starting its desktop there failed: ",
        ),
    ] {
        let case = Case::new("joining failed");
        case.joins_at(if failing == "join" { 100 } else { 2 });
        // It is asked whether the host has joined all the same, and it has not.
        case.answer("address.3", 10, "Tailscale is stopped.\n");
        case.answer(
            failing,
            code,
            &format!("an earlier line\nmarker-join {INSTANCE} someone@example.com {LINK}x\n"),
        );
        let done = case.run(&DESKTOP_JOIN);
        let said = done.lines().last().copied().unwrap_or_default();
        case.failed_with(&done, said);
        assert!(said.starts_with(&format!("{start}marker-join ")), "{said}");
        for secret in [INSTANCE, "someone@example.com", "tailscale.com"] {
            assert!(!said.contains(secret), "masked: {said}");
        }
    }
}

/// The script fails too when the host has joined, with DCV started, and something else is not right.
/// Then the certificate decides, and the script's words are a warning.
#[test]
fn a_join_that_fails_on_a_host_that_has_joined_goes_on_with_a_warning() {
    for failing in ["join", "join.2"] {
        let case = Case::short("joined, and not all is right");
        case.joins_at(2);
        case.answer("address.4", 0, &format!("{TAILNET}\n"));
        case.answer(failing, 1, &format!("Joined, and not right: {INSTANCE}.\n"));
        let done = case.run(&DESKTOP_JOIN);
        case.ended_by_the_viewer(&done);
        assert!(
            done.has_line(
                "agentspace: The host has joined Tailscale, and said: Joined, and not right: <id>."
            ),
            "{failing}: {}",
            done.err
        );
        assert!(done.has_line(OVER_TAILSCALE), "{failing}: {}", done.err);
    }
}

#[test]
fn a_host_that_asks_for_approval_twice_is_a_failure_and_the_second_link_is_not_shown() {
    let case = Case::new("approved, and asked again");
    case.joins_at(2);
    case.answer("join.2", 12, "https://login.tailscale.com/a/second-one\n");
    let done = case.run(&DESKTOP_JOIN);
    case.failed_with(
        &done,
        &format!("agentspace: The host has joined Tailscale, and starting its desktop there failed: it asked to be approved again. {MAY_BE_STOPPED}"),
    );
    assert!(!done.err.contains("second-one"), "{}", done.err);
}

/// The host was cut off while its script worked, which stops DCV first. The wait is two stamps long:
/// 12 seconds here, and 10 minutes for a person.
#[test]
fn a_join_that_is_cut_off_says_that_the_desktop_may_be_stopped() {
    for (name, code, hang, why) in [
        (
            "no answer",
            12,
            "hang=1",
            "the host did not answer within 12 seconds.",
        ),
        ("lost", 255, "", "the connection to the host has ended."),
    ] {
        let mut case = Case::new("cut off");
        case.change("AGENTSPACE_DESKTOP_TEST_SECONDS", Some("6".into()));
        case.answer("address", 10, "Tailscale is stopped.\n");
        // A link that came before the connection was lost is not shown either.
        case.answer("join", code, &format!("{LINK}\n"));
        case.set("join.cfg", hang);
        let done = case.run(&DESKTOP_JOIN);
        case.failed_with(
            &done,
            &format!("agentspace: Joining Tailscale failed: {why} {MAY_BE_STOPPED}"),
        );
        assert!(!done.err.contains(LINK), "{name}: {}", done.err);
        assert!(done.has_line(JOINING), "{name}: {}", done.err);
        if code == 12 {
            // The host is kept up for as long as the script works.
            assert!(done.took >= Duration::from_secs(12), "{:?}", done.took);
            assert_stamps(case.events("line").len(), 2, 6, &done);
        }
    }
}

/// A 0 of the script's says that the host has joined, and its words what came of DCV's start.
#[test]
fn a_joins_words_are_shown_masked_and_the_links_never() {
    let case = Case::new("a join's words");
    case.joins_at(2);
    case.answer("join.2", 0, &format!("DCV may not run, {INSTANCE}.\n"));
    let done = case.run(&DESKTOP_JOIN);
    case.ended_by_the_viewer(&done);
    let words: Vec<_> = done
        .lines()
        .into_iter()
        .filter(|l| l.contains("DCV may not run"))
        .collect();
    assert_eq!(words.len(), 1, "{}", done.err);
    assert!(words[0].starts_with("The host said about Tailscale: DCV may not run, <"));
    assert_eq!(done.err.matches("login.tailscale.com").count(), 1);
}

// D208 S9: Tailscale is installed on a host that has none.

#[test]
fn a_join_of_a_host_without_tailscale_installs_it_first() {
    let case = Case::new("installed and joined");
    case.joins_at(2);
    case.answer("address.1", 11, "");
    case.answer("install", 0, "Tailscale is installed.\n");
    let done = case.run(&DESKTOP_JOIN);
    case.ended_by_the_viewer(&done);
    assert_eq!(
        case.kinds(),
        [
            "aws",
            "address",
            "held",
            "install",
            "join",
            "address",
            "join",
            "address",
            "tailscale",
            "held",
            "certificate",
            "viewer"
        ]
    );
    let install = case.only("install").args;
    assert_eq!(
        install,
        [
            "-T",
            "-o",
            "BatchMode=yes",
            "-o",
            "ClearAllForwardings=yes",
            alias(1).as_str(),
            INSTALL
        ]
    );
    assert!(done.has_line(INSTALLING) && done.has_line(OVER_TAILSCALE));
}

#[test]
fn an_install_that_does_not_end_well_asks_for_no_join() {
    // 194 is what ssh makes of 3010 where an exit code has 8 bits. Windows gives the whole number.
    let restart = if cfg!(windows) { 3010 } else { 194 };
    let again = "Its desktop may stay stopped until that is done. Run agentspace-operator desktop -Host gpuproj -Join again; a second run does no harm.";
    for (code, hang, message) in [
        (restart, "", "agentspace: Tailscale was installed on the host, which needs a restart before it can join. Restart it, and then run agentspace-operator desktop -Host gpuproj -Join again.".to_string()),
        (1, "", "agentspace: Installing Tailscale on the host failed: Tailscale was not installed: marker <id>.".to_string()),
        (2, "", "agentspace: Installing Tailscale on the host failed: Tailscale was not installed: marker <id>.".to_string()),
        (255, "", format!("agentspace: Installing Tailscale on the host failed: the connection to the host has ended. It may still be going on there. {again}")),
        (0, "hang=1", format!("agentspace: Installing Tailscale on the host did not end within 18 seconds, and may still be going on there. {again}")),
    ] {
        let mut case = Case::new("an install that fails");
        // The wait is three stamps long: 18 seconds here, and 15 minutes for a person.
        case.change("AGENTSPACE_DESKTOP_TEST_SECONDS", Some("6".into()));
        case.answer("address", 11, "");
        let out = format!("an earlier line\nTailscale was not installed: marker {INSTANCE}.\n");
        case.answer("install", code, &out);
        case.set("install.cfg", hang);
        case.answer("join", 0, "Joined.\n");
        let done = case.run(&DESKTOP_JOIN);
        case.failed_with(&done, &message);
        assert_eq!(case.kinds(), ["aws", "address", "held", "install"], "{code}");
        if !hang.is_empty() {
            assert!(done.took >= Duration::from_secs(18), "{:?}", done.took);
            assert_stamps(case.events("line").len(), 3, 6, &done);
        }
    }
}

/// An install that was cut off can leave Tailscale's program there with no service, and the host then
/// says that it has not joined. A join alone would never mend that.
#[test]
fn a_host_that_has_not_joined_has_its_tailscale_set_right_before_the_join() {
    let restart = if cfg!(windows) { 3010 } else { 194 };
    for (code, message) in [
        (0, ""),
        (
            1,
            "agentspace: Installing Tailscale on the host failed: The words of the install.",
        ),
        (
            restart,
            "agentspace: Tailscale was installed on the host, which needs a restart before it can join. Restart it, and then run agentspace-operator desktop -Host gpuproj -Join again.",
        ),
    ] {
        let case = Case::short("half an install");
        case.joins_at(2);
        case.answer("install", code, "The words of the install.\n");
        let done = case.run(&DESKTOP_JOIN);
        assert!(done.has_line(CHECKING), "{}", done.err);
        assert!(!done.has_line(INSTALLING), "{}", done.err);
        let before_the_join = ["aws", "address", "held", "install"];
        if code == 0 {
            case.ended_by_the_viewer(&done);
            assert_eq!(case.kinds()[..4], before_the_join);
            assert_eq!(case.calls_of("join").len(), 2);
        } else {
            case.failed_with(&done, message);
            assert_eq!(case.kinds(), before_the_join, "{code}: no join");
        }
    }
}

/// A connection that is lost while the host installs does not cut the install off. No join follows,
/// which would stop the desktop for a link that nobody waits on.
#[test]
fn an_install_outlives_the_connection_that_keeps_the_host_up() {
    let case = Case::new("lost in the install");
    case.joins_at(100);
    case.answer("address.1", 11, "");
    case.set("install.cfg", "delay_ms=6000");
    let running = case.start(&DESKTOP_JOIN);
    case.wait_for("the install", Duration::from_secs(30), || {
        !case.calls_of("install").is_empty()
    });
    case.set("die", "255");
    let done = running.wait(Duration::from_secs(60));
    case.failed_with(
        &done,
        "agentspace: The connection to the host has ended before the host joined Tailscale, so its desktop cannot be seen. Run agentspace-operator desktop -Host gpuproj -Join again.",
    );
    assert!(done.took >= Duration::from_secs(6), "{:?}", done.took);
    assert_eq!(case.kinds(), ["aws", "address", "held", "install"]);
}

#[test]
fn a_host_that_cannot_join_is_not_asked_to_and_says_why() {
    for (code, why) in [(64, NO_SCRIPT), (1, UNSAID)] {
        let case = Case::new("a host that cannot join");
        case.answer("address", code, "");
        case.answer("join", 0, "Joined.\n");
        let done = case.run(&DESKTOP_JOIN);
        let message = format!("agentspace: The host cannot join Tailscale: {why}");
        case.failed_with(&done, &message);
        assert_eq!(case.kinds(), ["aws", "address"], "{code}");
    }
}

/// A host whose desktop runs on Tailscale already is left as it is, and so is who is looking at it.
#[test]
fn a_join_of_a_host_that_has_joined_is_the_plain_form() {
    let case = Case::new("joined already");
    case.answer("join", 0, "Joined.\n");
    let done = case.run(&DESKTOP_JOIN);
    case.ended_by_the_viewer(&done);
    assert_eq!(
        case.kinds(),
        [
            "aws",
            "address",
            "certificate",
            "tailscale",
            "held",
            "certificate",
            "viewer"
        ]
    );
    assert!(done.has_line(OVER_TAILSCALE), "{}", done.err);
}

/// Nor is one whose certificate could not be read asked to join: somebody MAY be looking at it. When
/// it then turns out that no desktop runs, `-Join` was not tried, so it is named.
#[test]
fn a_joined_hosts_unread_certificate_is_no_reason_to_join() {
    for (then, code) in [(0, 0), (3, 1)] {
        let case = Case::short("joined, and one bad question");
        case.answer("certificate.1", 1, "");
        case.answer("certificate", then, &format!("{SHA1}\n"));
        case.answer("join", 0, "Joined.\n");
        let done = case.run(&DESKTOP_JOIN);
        assert!(case.calls_of("join").is_empty(), "{}", done.err);
        assert_eq!(case.calls_of("certificate").len(), 2);
        if code == 0 {
            case.ended_by_the_viewer(&done);
        } else {
            case.failed_with(&done, &format!("{NOT_RUNNING_THERE}{TO_START_IT}"));
        }
    }
}

/// `-Join` is what starts a DCV that does not run on the address, and it is given time to listen.
#[test]
fn a_join_starts_a_desktop_that_does_not_run_on_the_address() {
    // It does not listen yet, or does not answer yet.
    for second in [3, 4] {
        let case = Case::short("joined, and no desktop");
        case.answer("certificate.1", 3, "");
        case.answer("certificate.2", second, "");
        case.answer("join", 0, "Joined.\n");
        let done = case.run(&DESKTOP_JOIN);
        case.ended_by_the_viewer(&done);
        assert_eq!(
            case.kinds(),
            [
                "aws",
                "address",
                "certificate",
                "held",
                "join",
                "address",
                "tailscale",
                "held",
                "certificate",
                "certificate",
                "viewer"
            ]
        );
        assert!(done.has_line(STARTING), "{}", done.err);
        assert!(done.has_line(WAITING_FOR_IT), "{}", done.err);
        assert!(!done.has_line(JOINING), "{}", done.err);
        // Asked again after a poll.
        let asked: Vec<u128> = case
            .events("stdin")
            .into_iter()
            .filter(|e| e.1.starts_with("certificate"))
            .map(|e| e.0)
            .collect();
        assert!(asked[2] - asked[1] >= 450, "{asked:?}");
        assert!(done.shows_fingerprint(), "{}", done.err);
    }
}

/// The host's script leaves a DCV that runs as it is, a hung one too, so it is not asked.
#[test]
fn a_joined_hosts_desktop_that_hangs_is_no_reason_to_join() {
    let case = Case::new("joined, and hung");
    case.answer("certificate", 4, "");
    case.answer("join", 0, "Joined.\n");
    let done = case.run(&DESKTOP_JOIN);
    case.failed_with(&done, HUNG_THERE);
    assert!(case.calls_of("join").is_empty(), "{}", done.err);
    assert!(case.calls_of("install").is_empty(), "{}", done.err);
}

/// The laptop does not reach the host, or by a relay. What is said of the desktop is of the way used.
#[test]
fn no_desktop_beside_a_poor_route_is_said_of_the_way_used() {
    let relayed = "pong from gpu (100.64.0.9) via DERP(ohi) in 40ms\n";
    for (pong, code, message) in [
        (relayed, 3, format!("{NOT_RUNNING_THERE}{TO_START_IT}")),
        (relayed, 4, HUNG_THERE.to_string()),
        ("", 3, format!("{NOT_RUNNING}{TO_START_IT}")),
        ("", 4, HUNG.to_string()),
    ] {
        let case = Case::new("a poor route, and no desktop");
        case.answer("tailscale", 0, pong);
        case.answer("certificate", code, "");
        let done = case.run_desktop();
        case.failed_with(&done, &message);
    }
}

#[test]
fn a_desktop_that_a_join_did_not_start_is_given_up_after_a_minute() {
    let case = Case::short("a desktop that never starts");
    case.answer("certificate", 3, "");
    case.answer("join", 0, "Joined.\n");
    let done = case.start(&DESKTOP_JOIN).wait(Duration::from_secs(30));
    // `-Join` was just tried, so it is not named again.
    case.failed_with(&done, NOT_RUNNING_THERE);
    assert!(done.took >= Duration::from_secs(6), "{:?}", done.took);
}

/// Asked on the host itself, where a connection that is refused says that nothing listens.
#[test]
fn a_desktop_that_does_not_run_or_answer_opens_no_viewer() {
    for (code, address, script_asks, message) in [
        (3, 0, TAILNET, format!("{NOT_RUNNING_THERE}{TO_START_IT}")),
        (3, 10, "127.0.0.1", format!("{NOT_RUNNING}{TO_JOIN}")),
        (3, 11, "127.0.0.1", format!("{NOT_RUNNING}{TO_JOIN}")),
        // `-Join` refuses such a host, so it is not named.
        (3, 1, "127.0.0.1", NOT_RUNNING.to_string()),
        (3, 64, "127.0.0.1", NOT_RUNNING.to_string()),
        // A DCV that hangs, which no `-Join` helps.
        (4, 0, TAILNET, HUNG_THERE.to_string()),
        (4, 10, "127.0.0.1", HUNG.to_string()),
        (4, 1, "127.0.0.1", HUNG.to_string()),
        (4, 11, "127.0.0.1", HUNG.to_string()),
    ] {
        let case = Case::new("no desktop runs");
        case.answer("address", address, &format!("{TAILNET}\n"));
        case.answer("certificate", code, "");
        case.answer("join", 0, "Joined.\n");
        let done = case.run_desktop();
        case.failed_with(&done, &message);
        assert_eq!(case.calls_of("certificate").len(), 1, "asked once");
        assert!(case.calls_of("join").is_empty(), "{address}");
        let asked = format!("'{script_asks}', 8443");
        assert!(
            script_of(&case, "certificate").contains(&asked),
            "{address}"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// The tunnel's port
// ---------------------------------------------------------------------------------------------

/// Two that start together, each ssh listening only well after both have chosen a port: each viewer
/// reaches its own host, under its own host's fingerprint.
#[test]
fn two_tunnels_at_once_each_show_their_own_host() {
    let shas = ["1", "2"].map(|digit| digit.repeat(40));
    let cases = [
        Case::new("the first of two"),
        Case::new("the second of two"),
    ];
    for (case, sha) in cases.iter().zip(&shas) {
        case.answer("address", 11, "Tailscale is not installed.\n");
        case.answer("certificate", 0, &format!("{sha}\n"));
        case.held("listen=after:1500");
    }
    let running = cases.each_ref().map(Case::desktop);
    let mut ports = Vec::new();
    for ((case, running), digit) in cases.iter().zip(running).zip(["1", "2"]) {
        let done = running.wait(Duration::from_secs(60));
        case.ended_by_the_viewer(&done);
        case.reached_its_own_host();
        let row = [digit.repeat(2).as_str(); 10].join("-");
        assert!(done.has_line(&row), "{}", done.err);
        ports.push(case.tunnel_port());
    }
    assert_ne!(ports[0], ports[1]);
}

/// ssh goes on when it could not listen, and what answers on the port is then another program's.
#[test]
fn a_port_that_another_program_took_opens_no_viewer() {
    // The second is what ssh says when a forward of the person's own configuration works. In the
    // third its words come 4 seconds after the host's answer, and in the last they never do.
    for says in ["all", "one", "late", "nothing"] {
        let case = Case::new("the port is another's");
        case.answer("address", 11, "Tailscale is not installed.\n");
        case.held(&format!("listen=taken says={says} ignore_eof=1"));
        let done = case.run_desktop();
        assert_eq!(done.code, Some(1), "{says}: {}", done.err);
        let last = done.lines().last().copied();
        assert_eq!(last, Some(PORT_SHUT), "{says}: {}", done.err);
        // Only what ssh said is a reason to try again, and 3 tries are all there are.
        let tries = if says == "nothing" { 1 } else { 3 };
        let ports = case.tunnels();
        assert_eq!(ports.len(), tries, "{says}: {}", done.err);
        let again = done.lines().iter().filter(|l| **l == ANOTHER_PORT).count();
        assert_eq!(again, tries - 1, "{says}: {}", done.err);
        for (n, port) in ports.iter().enumerate() {
            assert!(!ports[..n].contains(port), "{says}: tried twice: {ports:?}");
        }
        assert!(!done.err.contains("debug1"), "{says}: {}", done.err);
        // No more is asserted of the others, which a loaded machine makes slow.
        let waited = done.took >= Duration::from_secs(10);
        assert!(waited || says != "nothing", "{says}: {:?}", done.took);
        case.ssh_is_gone();
        assert_eq!(case.calls_of("viewer").len(), 0, "{says}: no viewer");
        assert_eq!(case.host_files(), Vec::<String>::new());
        case.nothing_left();
    }
}

/// Another program takes the port after it was chosen and before ssh wants it. The next try is on
/// another port, which is the one that everything after it uses.
#[test]
fn a_port_that_is_taken_once_is_tried_again_on_another() {
    for (says, taken) in [("all", 1), ("one", 2), ("late", 1)] {
        let case = Case::short("a port taken before ssh opens it");
        case.answer("address", 11, "Tailscale is not installed.\n");
        case.held(&format!("listen=taken says={says} taken={taken}"));
        let done = case.run_desktop();
        case.ended_by_the_viewer(&done);
        let port = case.tunnel_port();
        case.assert_connection("127.0.0.1", port, "websocket");
        case.reached_its_own_host();
        assert!(done.shows_fingerprint(), "{says}: {}", done.err);

        let ports = case.tunnels();
        // A chance collision MAY add one, never take one away.
        assert!(ports.len() > taken, "{says}: {ports:?}");
        assert!(!ports[..ports.len() - 1].contains(&port), "{ports:?}");
        let again = done.lines().iter().filter(|l| **l == ANOTHER_PORT).count();
        assert_eq!(again, ports.len() - 1, "{says}: {}", done.err);
        assert!(!done.has_line(PORT_SHUT), "{says}: {}", done.err);
        assert_eq!(case.calls_of("viewer").len(), 1);
        assert_eq!(case.calls_of("certificate").len(), 1);
    }
}

/// A port that the system gave is free when ssh wants it, so the first try opens. Another program MAY
/// have taken it by chance, and not in three runs one after the other.
#[test]
fn a_tunnel_opens_at_the_first_try() {
    let is_first = (0..3).any(|_| {
        let case = Case::short("the first try");
        case.answer("address", 11, "Tailscale is not installed.\n");
        let (done, _) = case.tunnel_run(&DESKTOP);
        case.tunnels().len() == 1 && !done.has_line(ANOTHER_PORT)
    });
    assert!(is_first, "each of three tunnels took more than one try");
}

/// The proof of life that cannot be stamped is said once, whatever the number of tries.
#[test]
fn a_warning_is_said_once_over_two_tries() {
    let case = Case::new("a warning and a second try");
    case.answer("address", 11, "Tailscale is not installed.\n");
    case.held("listen=taken taken=1 answers=failed");
    let done = case.run_desktop();
    case.ended_by_the_viewer(&done);
    assert!(case.tunnels().len() > 1);
    let warned = done.lines().iter().filter(|l| **l == UNSTAMPED).count();
    assert_eq!(warned, 1, "{}", done.err);
}

/// An ssh that ends has said nothing of its port, so it is not tried again. This one ends once the
/// host has answered.
#[test]
fn an_ssh_that_ends_before_its_port_opens_is_not_tried_again() {
    let case = Case::new("an ssh that ends early");
    case.answer("address", 11, "Tailscale is not installed.\n");
    case.held("listen=no ends_after=1");
    let done = case.run_desktop();
    assert_eq!(done.code, Some(1), "{}", done.err);
    let last = done.lines().last().copied();
    assert_eq!(last, Some(PORT_SHUT), "{}", done.err);
    assert_eq!(case.tunnels().len(), 1, "{}", done.err);
    assert!(!done.has_line(ANOTHER_PORT), "{}", done.err);
    case.ssh_is_gone();
    assert_eq!(case.calls_of("viewer").len(), 0, "no viewer");
    assert_eq!(case.host_files(), Vec::<String>::new());
    case.nothing_left();
}

/// The tunnel's ssh says how it works as well, and that is never what went wrong.
#[test]
fn a_tunnel_that_fails_shows_what_ssh_said_last_of_the_failure() {
    let case = Case::new("a tunnel that fails");
    case.answer("address", 11, "Tailscale is not installed.\n");
    case.set("die", "255");
    case.set("die.err", "The words of the failure.\n");
    let done = case.run_desktop();
    assert_eq!(done.code, Some(1), "{}", done.err);
    assert!(
        done.err.contains("The words of the failure."),
        "{}",
        done.err
    );
    for own in ["debug1", "Transferred", "Bytes per second"] {
        assert!(!done.err.contains(own), "{own}: {}", done.err);
    }
    assert_eq!(case.tunnels().len(), 1, "it is not tried again");
    assert_eq!(case.calls_of("viewer").len(), 0, "no viewer");
    case.nothing_left();
}

#[test]
fn a_port_that_never_opens_is_a_failure() {
    let case = Case::new("the port never opens");
    case.answer("address", 11, "Tailscale is not installed.\n");
    case.held("listen=no ignore_eof=1");
    let done = case.desktop().wait(Duration::from_secs(60));
    assert_eq!(done.code, Some(1), "{}", done.err);
    assert!(done.has_line(PORT_SHUT), "{}", done.err);
    case.ssh_is_gone();
    assert_eq!(case.calls_of("viewer").len(), 0, "no viewer");
    assert_eq!(case.calls_of("held").len(), 1);
    assert_eq!(case.host_files(), Vec::<String>::new());
    let waited = done.ended_ms - case.events("answer")[0].0;
    assert!(waited >= 9_000, "the port is given 10 seconds: {waited} ms");
    case.nothing_left();
}

#[test]
fn a_port_that_opens_late_is_waited_for() {
    let case = Case::new("the port opens late");
    case.answer("address", 11, "Tailscale is not installed.\n");
    case.held("listen=after:4000");
    let (_, _) = case.tunnel_run(&DESKTOP);
    assert!(case.events("viewer-start")[0].0 >= case.events("listening")[0].0);
}

// ---------------------------------------------------------------------------------------------
// The proof of life
// ---------------------------------------------------------------------------------------------

#[test]
fn stamps_at_once_and_once_each_interval_while_the_desktop_is_open() {
    let mut case = Case::new("stamps");
    case.stamp_every_second();
    let done = case.run_desktop();
    case.ended_by_the_viewer(&done);
    let mut lines = case.events("line");
    // The last question, and a stamp that was due before the viewer's end was seen.
    let (stamps, last) = case.lines_beside_the_viewer();
    assert!((1..=2).contains(&last), "{last} lines after the viewer");
    assert!(
        lines.iter().all(|l| l.0 <= done.ended_ms),
        "none after the end"
    );
    lines.truncate(stamps);
    // One at once and one a second for as long as the viewer was open, and no more.
    let most = done.took.as_secs() as usize + 2;
    assert!(
        (4..=most).contains(&lines.len()),
        "{} lines in {:?} at one a second",
        lines.len(),
        done.took
    );
    assert!(
        lines[0].0 <= case.events("viewer-start")[0].0,
        "the first is at once"
    );
    let span = lines[lines.len() - 1].0 - lines[0].0;
    assert!(
        span >= (lines.len() as u128 - 1) * 700,
        "{} lines within {span} ms: not one an interval",
        lines.len()
    );
}

/// The host was stamped `least` times or more, at one an `interval` of seconds. On a slow machine the
/// command takes longer, and then rightly stamps more often.
fn assert_stamps(stamps: usize, least: usize, interval: u64, done: &Done) {
    let most = 1 + (done.took.as_secs() / interval) as usize;
    assert!(
        (least..=most).contains(&stamps),
        "{stamps} stamps in {:?}, at one every {interval} seconds",
        done.took
    );
}

/// The script of the only call of `kind`, decoded, its first word being the shell it is to run in.
fn script_of(case: &Case, kind: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let args = case.only(kind).args;
    let b64 = args
        .last()
        .and_then(|a| a.strip_prefix(ENCODED))
        .expect("the encoded form");
    let mut bytes = Vec::new();
    for group in b64.as_bytes().chunks(4) {
        let word = group.iter().fold(0u32, |w, c| {
            let value = ALPHABET.iter().position(|a| a == c).expect("base64");
            (w << 6) | value as u32
        });
        bytes.extend([(word >> 16) as u8, (word >> 8) as u8, word as u8]);
    }
    let units: Vec<u16> = bytes
        .chunks(2)
        .map(|p| u16::from_le_bytes([p[0], p[1]]))
        .collect();
    String::from_utf16(&units)
        .expect("UTF-16LE")
        .trim_end()
        .to_string()
}

/// PowerShell 7 runs both the certificate and the proof scripts.
fn pwsh() -> PathBuf {
    // Use the host's launcher when it supplies one. The snap cannot start in a sandbox.
    if let Some(path) = std::env::var_os("PATH")
        && let Some(exe) = std::env::split_paths(&path)
            .filter(|p| p.is_absolute())
            .map(|p| p.join("pwsh"))
            .find(|p| p.is_file())
    {
        return exe;
    }
    if Path::new("/snap/bin/pwsh").exists() {
        PathBuf::from("/snap/bin/pwsh")
    } else {
        PathBuf::from("pwsh")
    }
}

fn base64_utf16(text: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut units: Vec<u16> = text.encode_utf16().collect();
    while !units.len().is_multiple_of(3) {
        units.push(u16::from(b' '));
    }
    let bytes: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
    bytes
        .chunks(3)
        .flat_map(|g| {
            let word = (u32::from(g[0]) << 16) | (u32::from(g[1]) << 8) | u32::from(g[2]);
            [18u32, 12, 6, 0].map(|s| char::from(ALPHABET[((word >> s) & 63) as usize]))
        })
        .collect()
}

/// The held script run for real by PowerShell 7, with a stand-in in the place of
/// `agentspace-touch.ps1`. Its stdin is held open for some seconds before the first line and between
/// lines, as `desktop` holds it.
///
/// **It cannot show what a real host showed on 2026-12-25**, that Windows PowerShell 5.1 answers no
/// such line over ssh. What keeps that shell away is the check of the command's first word.
#[test]
fn the_held_script_stamps_once_for_each_line_and_never_by_itself() {
    let case = Case::new("the held script");
    let done = case.run_desktop();
    case.ended_by_the_viewer(&done);
    let script = script_of(&case, "held");
    assert!(script.contains(TOUCH), "it runs {TOUCH}:\n{script}");

    let folder = case.root().join("tmp").join("host side");
    fs::create_dir_all(&folder).expect("a folder");
    let (touch, log, flag) = (
        folder.join("touch.ps1"),
        folder.join("stamps"),
        folder.join("fail"),
    );
    let quoted = |p: &Path| p.display().to_string().replace('\'', "''");
    let stub = format!(
        "if (Test-Path -LiteralPath '{}') {{ [Console]::Error.WriteLine('stand-in: could not stamp'); exit 1 }}\nAdd-Content -LiteralPath '{}' -Value 'stamp'\nexit 0\n",
        quoted(&flag),
        quoted(&log)
    );
    fs::write(&touch, &stub).expect("the stand-in touch");
    let script = script.replace(TOUCH, &touch.display().to_string());

    let mut child = Command::new(pwsh())
        .env("POWERSHELL_TELEMETRY_OPTOUT", "1")
        .args(ENCODED.split_ascii_whitespace().skip(1))
        .arg(base64_utf16(&script))
        .env("HOME", case.root().join("home"))
        .env("USERPROFILE", case.profile())
        .env("GH_CONFIG_DIR", case.root().join("home"))
        .env("LOCALAPPDATA", case.root().join("localappdata"))
        .env("APPDATA", case.root().join("appdata"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("PowerShell starts, to run the held script");
    let mut stdin = child.stdin.take().expect("stdin");
    let stdout = child.stdout.take().expect("stdout");
    let (send, answers) = mpsc::channel();
    let reader = thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    let stamps = || {
        fs::read_to_string(&log)
            .map(|t| t.lines().count())
            .unwrap_or(0)
    };
    let mut ask = || -> String {
        stdin.write_all(b"stamp\n").expect("a line is written");
        stdin.flush().expect("flushed");
        answers
            .recv_timeout(Duration::from_secs(60))
            .unwrap_or_else(|_| "no answer".to_string())
    };

    let mut seen = Vec::new();
    // Past the shell's own start, so that it is the script that waits.
    thread::sleep(Duration::from_secs(8));
    let early = stamps();
    seen.push((ask(), stamps()));
    thread::sleep(Duration::from_secs(5));
    let idle = stamps();
    seen.push((ask(), stamps()));
    seen.push((ask(), stamps()));
    fs::write(&flag, "").expect("the flag");
    seen.push((ask(), stamps()));
    fs::remove_file(&flag).expect("the flag goes");
    seen.push((ask(), stamps()));
    fs::remove_file(&touch).expect("the script is gone");
    seen.push((ask(), stamps()));
    fs::write(&touch, &stub).expect("the script is back");
    seen.push((ask(), stamps()));

    drop(stdin);
    let until = Instant::now() + Duration::from_secs(60);
    let ended = loop {
        if child.try_wait().expect("its state").is_some() {
            break true;
        }
        if Instant::now() >= until {
            let _ = child.kill();
            let _ = child.wait();
            break false;
        }
        thread::sleep(Duration::from_millis(50));
    };
    let _ = reader.join();
    let ok = |n: usize| ("ok".to_string(), n);
    let failed = |n: usize| ("failed".to_string(), n);
    assert_eq!((early, idle), (0, 1), "it stamps by itself");
    assert_eq!(
        seen,
        [ok(1), ok(2), ok(3), failed(3), ok(4), failed(4), ok(5)],
        "each answer with the stamps made by then:\n{script}"
    );
    assert!(ended, "it does not end at the end of its input");
    assert_eq!(stamps(), 5, "nothing after its input ended");
}

#[test]
fn a_stamp_that_fails_warns_once_and_the_desktop_goes_on() {
    let mut case = Case::new("failed stamps");
    case.stamp_every_second();
    case.held("answers=failed");
    let done = case.run_desktop();
    case.ended_by_the_viewer(&done);
    assert!(case.events("line").len() >= 4, "the stamps go on");
    assert_eq!(
        done.lines().iter().filter(|l| **l == UNSTAMPED).count(),
        1,
        "{}",
        done.err
    );
}

#[test]
fn a_stamp_that_fails_later_warns_too() {
    let mut case = Case::new("a later failed stamp");
    case.stamp_every_second();
    case.held("answers=ok,ok,failed,ok,failed");
    let done = case.run_desktop();
    case.ended_by_the_viewer(&done);
    assert_eq!(
        done.lines().iter().filter(|l| **l == UNSTAMPED).count(),
        1,
        "{}",
        done.err
    );
}

/// What a connection that was lost under an open viewer leaves: the line, exit 1, the viewer
/// still open, no second connection and no connection file.
fn lost_under_the_viewer(case: &Case, done: &Done) {
    assert_eq!(done.code, Some(1), "{}: {}", case.name, done.err);
    assert!(done.has_line(LOST), "{}: {}", case.name, done.err);
    assert_eq!(done.out, "", "{}", case.name);
    case.ssh_is_gone();
    assert_eq!(
        case.alive_of("dcvviewer"),
        1,
        "{}: the viewer is left as it is",
        case.name
    );
    assert_eq!(
        case.calls_of("held").len(),
        1,
        "{}: no reconnect",
        case.name
    );
    assert_eq!(case.host_files(), Vec::<String>::new(), "{}", case.name);
    // The person closes the viewer.
    case.set("viewer.close", "");
    case.nothing_left();
}

#[test]
fn a_connection_that_dies_under_the_viewer_is_lost() {
    for code in ["255", "0"] {
        let case = Case::new("the connection dies");
        case.viewer("");
        let running = case.desktop();
        case.wait_for("the viewer", Duration::from_secs(30), || {
            !case.events("viewer-start").is_empty()
        });
        case.set("die", code);
        let done = running.wait(Duration::from_secs(30));
        lost_under_the_viewer(&case, &done);
    }
}

#[test]
fn an_answer_that_stops_coming_is_a_lost_connection() {
    let case = Case::short("the answers stop");
    case.set("stamp.seconds", "1");
    case.held("answers=ok,ok,silent ignore_eof=1");
    case.viewer("");
    let done = case.desktop().wait(Duration::from_secs(30));
    let unanswered = done.ended_ms - case.events("line")[2].0;
    lost_under_the_viewer(&case, &done);
    assert!(
        (2_900..=12_000).contains(&unanswered),
        "An answer gets 3 seconds here. The command ended {unanswered} ms after the first \
         line that had none"
    );
}

#[test]
fn a_question_that_is_never_answered_is_given_up_after_two_minutes() {
    let case = Case::short("no answer about Tailscale");
    case.answer("address", 0, "");
    case.set("address.cfg", "hang=1");
    let done = case.desktop().wait(Duration::from_secs(30));
    assert!(done.took >= Duration::from_secs(6), "{:?}", done.took);
    case.ssh_is_gone();
    case.refused(&done, NO_ANSWER, &["aws", "address"]);
}

#[test]
fn a_connection_that_never_answers_is_given_up_after_two_minutes() {
    let case = Case::short("no first answer");
    case.held("answers=silent ignore_eof=1");
    let done = case.desktop().wait(Duration::from_secs(30));
    assert_eq!(done.code, Some(1), "{}", done.err);
    assert!(done.has_line(NO_ANSWER), "{}", done.err);
    assert!(done.took >= Duration::from_secs(6), "{:?}", done.took);
    case.ssh_is_gone();
    assert_eq!(case.calls_of("viewer").len(), 0, "no viewer");
    assert_eq!(case.host_files(), Vec::<String>::new());
    case.nothing_left();
}

#[test]
fn a_connection_that_ends_before_it_answers_opens_no_viewer() {
    let case = Case::new("ends before its first answer");
    case.set("die", "255");
    let done = case.desktop().wait(Duration::from_secs(30));
    assert_eq!(done.code, Some(1), "{}", done.err);
    assert!(
        done.lines().iter().any(|l| l.starts_with("agentspace: ")),
        "{}",
        done.err
    );
    case.ssh_is_gone();
    assert_eq!(case.calls_of("viewer").len(), 0, "no viewer");
    assert_eq!(case.calls_of("held").len(), 1);
    assert_eq!(case.host_files(), Vec::<String>::new());
    case.nothing_left();
}

// ---------------------------------------------------------------------------------------------
// How it ends
// ---------------------------------------------------------------------------------------------

#[test]
fn a_viewer_that_ends_with_a_failure_still_ends_the_command_well() {
    let case = Case::new("a viewer's exit code");
    case.viewer(&format!("quit_ms={VIEWER_OPEN_MS} code=3"));
    let done = case.run_desktop();
    case.ended_by_the_viewer(&done);
}

#[test]
fn ssh_is_given_time_to_end_by_itself() {
    let case = Case::new("a slow end of ssh");
    case.held("eof_delay_ms=4000");
    let done = case.run_desktop();
    case.ended_by_the_viewer(&done);
    assert_eq!(case.events("left").len(), 1, "ssh was not left to end");
}

#[test]
fn an_ssh_that_does_not_end_is_killed_after_ten_seconds() {
    let case = Case::new("an ssh that stays");
    case.held("ignore_eof=1");
    let done = case.desktop().wait(Duration::from_secs(60));
    case.ended_by_the_viewer(&done);
    let after = done.ended_ms - case.events("viewer-end")[0].0;
    assert!(
        (9_000..=30_000).contains(&after),
        "ssh is given 10 seconds: the command ended {after} ms after the viewer"
    );
}

#[test]
fn a_command_that_is_ended_leaves_an_ssh_that_ends_itself() {
    let mut case = Case::new("the command is ended");
    case.stamp_every_second();
    case.viewer("");
    let running = case.desktop();
    case.wait_for("the viewer", Duration::from_secs(30), || {
        !case.events("viewer-start").is_empty()
    });
    running.kill();
    case.wait_for(
        "ssh to see its input close",
        Duration::from_secs(10),
        || case.events("eof").len() == 1,
    );
    case.wait_for("ssh to end", Duration::from_secs(10), || {
        case.alive_of("ssh") == 0
    });
    case.set("viewer.close", "");
    case.nothing_left();
}

#[test]
fn a_viewer_that_ends_at_once_leaves_the_connection_held() {
    let mut case = Case::new("a viewer that ends at once");
    case.stamp_every_second();
    case.viewer("quit_ms=0");
    let mut running = case.desktop();
    case.wait_for("the viewer to end", Duration::from_secs(30), || {
        !case.events("viewer-end").is_empty()
    });
    let ended = case.events("viewer-end")[0].0;
    thread::sleep(Duration::from_secs(9));
    assert!(running.running(), "the command ended: {}", running.err());
    assert_eq!(case.alive_of("ssh"), 1, "the connection is held");
    assert!(
        case.events("line").iter().filter(|l| l.0 > ended).count() >= 4,
        "the stamps go on"
    );
    let said = running.err();
    assert!(
        said.lines().any(|l| l != OVER_TAILSCALE
            && !UNDER_WAY.contains(&l)
            && !l.contains("certificate")
            && l.to_lowercase().contains("viewer")),
        "one line says so: {said}"
    );
    case.set("die", "255");
    let done = running.wait(Duration::from_secs(30));
    assert_eq!(done.code, Some(1), "{}", done.err);
    assert!(done.has_line(LOST), "{}", done.err);
    case.ssh_is_gone();
    assert_eq!(case.host_files(), Vec::<String>::new());
    case.nothing_left();
}

/// D208 S10. Neither form offers a browser, or asks anything of the host.
#[test]
fn with_no_viewer_installed_nothing_is_asked_of_the_host() {
    for args in [&DESKTOP[..], &DESKTOP_JOIN[..]] {
        let mut case = Case::new("no viewer");
        case.change("AGENTSPACE_DCVVIEWER_CMD", None);
        case.joins_at(2);
        let done = case.run(args);
        case.failed_with(
            &done,
            "agentspace: Amazon DCV's viewer, which opens the desktop, is not installed on this laptop. Install its client from https://www.amazondcv.com/ and run this again.",
        );
        assert_eq!(done.lines().len(), 1, "{}", done.err);
        assert_eq!(case.kinds(), ["aws"], "no ssh was started");
    }
}

/// A join stops the host's desktop, which MUST NOT be for nothing.
#[test]
fn a_laptop_without_tailscale_joins_no_host() {
    let mut case = Case::new("no Tailscale here, and a join");
    case.change("AGENTSPACE_TAILSCALE_CMD", None);
    case.joins_at(2);
    let done = case.run(&DESKTOP_JOIN);
    case.failed_with(
        &done,
        "agentspace: Tailscale is not installed on this laptop, so the host's desktop cannot be seen over it. Install it here first, and then run agentspace-operator desktop -Host gpuproj -Join again.",
    );
    assert_eq!(case.kinds(), ["aws"], "no ssh was started");

    // Nor does the plain form name a join, whether the host has joined or not.
    for (address, certificate) in [(10, 0), (11, 0), (10, 3), (0, 3)] {
        let mut case = Case::new("no Tailscale here");
        case.change("AGENTSPACE_TAILSCALE_CMD", None);
        case.answer("address", address, &format!("{TAILNET}\n"));
        case.answer("certificate", certificate, &format!("{SHA1}\n"));
        let done = case.run_desktop();
        let way = format!("{THROUGH_TUNNEL}{NOT_HERE}");
        assert!(done.has_line(&way), "{address}: {}", done.err);
        if certificate == 3 {
            let mend = " To start it, install Tailscale on this laptop, and then run agentspace-operator desktop -Host gpuproj -Join.";
            case.failed_with(&done, &format!("{NOT_RUNNING}{mend}"));
        } else {
            case.ended_by_the_viewer(&done);
        }
    }
}

#[test]
fn finds_the_viewer_under_program_files_and_then_under_its_x86_folder() {
    let at = |root: &Path, folder: &str| {
        root.join(folder)
            .join("NICE")
            .join("DCV")
            .join("Client")
            .join("bin")
            .join("dcvviewer.exe")
    };
    for (folders, found) in [
        (&["pf"][..], "pf"),
        (&["pf86"][..], "pf86"),
        (&["pf", "pf86"][..], "pf"),
    ] {
        let mut case = Case::short("an installed viewer");
        case.change("AGENTSPACE_DCVVIEWER_CMD", None);
        for folder in folders {
            case.link_standin(&at(case.root(), folder));
        }
        let done = case.run_desktop();
        case.ended_by_the_viewer(&done);
        assert_eq!(
            PathBuf::from(case.only("viewer").exe),
            at(case.root(), found),
            "installed under {folders:?}"
        );
    }
}

#[test]
fn a_viewer_value_that_names_nothing_runnable_fails_the_command() {
    for value in ["no-such-viewer", "a text file"] {
        let mut case = Case::new("a bad viewer value");
        // An installed viewer is never fallen back to.
        case.link_standin(
            &case
                .root()
                .join("pf")
                .join("NICE")
                .join("DCV")
                .join("Client")
                .join("bin")
                .join("dcvviewer.exe"),
        );
        let named = case.root().join("tmp").join(value);
        if value == "a text file" {
            fs::write(&named, "not a program").expect("written");
        }
        case.change(
            "AGENTSPACE_DCVVIEWER_CMD",
            Some(named.clone().into_os_string()),
        );
        // An ssh that stays when its input is closed, so that one left behind is seen.
        case.held("ignore_eof=1");
        let done = case.desktop().wait(Duration::from_secs(30));
        assert_eq!(done.code, Some(1), "{value}: {}", done.err);
        assert!(
            done.has_line(&format!(
                "agentspace: AGENTSPACE_DCVVIEWER_CMD names {}, which cannot be run.",
                named.display()
            )),
            "{value}: {}",
            done.err
        );
        case.ssh_is_gone();
        assert_eq!(case.calls_of("viewer").len(), 0, "{value}");
        assert_eq!(case.host_files(), Vec::<String>::new(), "{value}");
        case.nothing_left();
    }
}

#[test]
fn a_connection_file_left_behind_is_removed_by_a_later_run_when_a_day_old() {
    let case = Case::new("a file left behind");
    let done = case.run_desktop();
    case.ended_by_the_viewer(&done);
    let written = case.viewer_file();
    let name = written
        .file_name()
        .expect("a name")
        .to_string_lossy()
        .into_owned();
    // Another run's name: the same pattern, its digits changed.
    let other = |digit: char| -> String {
        if name.contains(|c: char| c.is_ascii_digit()) {
            name.chars()
                .map(|c| if c.is_ascii_digit() { digit } else { c })
                .collect()
        } else {
            name.clone()
        }
    };
    let (old, young) = (other('7'), other('8'));
    let folder = case.host_folder();
    let aged = |file: &str, hours: u64| {
        let path = folder.join(file);
        fs::write(&path, "[version]\n").expect("written");
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .expect("opened")
            .set_modified(SystemTime::now() - Duration::from_secs(hours * 3600))
            .expect("its time is set");
    };
    aged(&old, 48);
    if young != old {
        aged(&young, 1);
    }
    aged("ssh_config", 48);
    aged("another.txt", 48);
    let done = case.run_desktop();
    assert_eq!(done.code, Some(0), "{}", done.err);
    let mut left = case.host_files();
    left.sort();
    let mut kept = vec!["another.txt".to_string(), "ssh_config".to_string()];
    if young != old {
        kept.push(young.clone());
    }
    kept.sort();
    assert_eq!(left, kept, "the day-old {old} goes, and nothing else");
}

// ---------------------------------------------------------------------------------------------
// The route over Tailscale (D208 S6)
// ---------------------------------------------------------------------------------------------

/// A whole run over Tailscale: the line that says the way, and nothing of the ping's words.
fn over_tailscale_saying(case: &Case, line: &str) {
    let done = case.run_desktop();
    case.ended_by_the_viewer(&done);
    assert!(done.has_line(line), "{}: {}", case.name, done.err);
    assert!(!done.err.contains("gpu-marker"), "{}", done.err);
    assert!(!done.err.contains("198.51.100.7"), "{}", done.err);
    assert_eq!(case.calls_of("tailscale").len(), 1, "{}", case.name);
    assert_eq!(case.only("held").args[4], "ClearAllForwardings=yes");
    case.assert_connection(TAILNET, 8443, "auto");
}

#[test]
fn the_last_answer_of_the_ping_decides_and_not_its_exit_code() {
    let relayed_after_direct = format!("{PONG_DIRECT}{PONG_RELAY}");
    let relayed_then_timeout = format!("{PONG_RELAY}{PING_TIMEOUT}");
    let direct_after_relays = format!("{PING_TIMEOUT}{PONG_RELAY}{PONG_RELAY}{PONG_DIRECT}");
    let direct_by_ipv6 =
        "pong from gpu-marker (100.101.102.103) via [2001:db8::7]:41641 in 9ms\r\n";
    let peer =
        "pong from gpu-marker (100.101.102.103) via peer-relay(198.51.100.7:7:vni:1) in 9ms\n";
    for (name, out, code, line) in [
        ("never direct", PONG_RELAY, 0, RELAYED),
        ("a peer relay", peer, 0, RELAYED),
        (
            "a timeout after a relay",
            relayed_then_timeout.as_str(),
            0,
            RELAYED,
        ),
        (
            "relayed at the last",
            relayed_after_direct.as_str(),
            0,
            RELAYED,
        ),
        (
            "direct after relays",
            direct_after_relays.as_str(),
            1,
            OVER_TAILSCALE,
        ),
        ("direct over IPv6", direct_by_ipv6, 0, OVER_TAILSCALE),
    ] {
        let case = Case::short(name);
        case.answer("tailscale", code, out);
        over_tailscale_saying(&case, line);
    }
}

#[test]
fn a_ping_that_gets_no_answer_means_the_tunnel() {
    for (out, code) in [
        (PING_TIMEOUT, 1),
        ("Tailscale is stopped. gpu-marker\n", 1),
        ("", 0),
    ] {
        let case = Case::short("no pong");
        case.answer("tailscale", code, out);
        let (done, _) = case.tunnel_run(&DESKTOP);
        assert_eq!(
            case.kinds(),
            [
                "aws",
                "address",
                "tailscale",
                "held",
                "certificate",
                "viewer"
            ]
        );
        assert!(
            done.has_line(&format!("{THROUGH_TUNNEL}{UNREACHED}")),
            "{}",
            done.err
        );
        assert!(!done.err.contains("gpu-marker"), "{}", done.err);
    }
}

#[test]
fn a_laptop_with_no_tailscale_uses_the_tunnel() {
    let mut case = Case::new("no Tailscale here");
    case.change("AGENTSPACE_TAILSCALE_CMD", None);
    let (done, _) = case.tunnel_run(&DESKTOP);
    assert_eq!(
        case.kinds(),
        ["aws", "address", "held", "certificate", "viewer"]
    );
    assert!(
        done.has_line(&format!("{THROUGH_TUNNEL}{NOT_HERE}")),
        "{}",
        done.err
    );
}

#[test]
fn finds_tailscale_under_program_files() {
    let mut case = Case::new("an installed Tailscale");
    case.change("AGENTSPACE_TAILSCALE_CMD", None);
    let installed = case
        .root()
        .join("pf")
        .join("Tailscale")
        .join("tailscale.exe");
    case.link_standin(&installed);
    over_tailscale_saying(&case, OVER_TAILSCALE);
    assert_eq!(PathBuf::from(case.only("tailscale").exe), installed);
}

#[test]
fn a_tailscale_value_that_names_nothing_runnable_fails_before_any_ssh() {
    let mut case = Case::new("a bad Tailscale value");
    let named = case.root().join("tmp").join("no-such-tailscale");
    case.change(
        "AGENTSPACE_TAILSCALE_CMD",
        Some(named.clone().into_os_string()),
    );
    case.refused(
        &case.run_desktop(),
        &format!(
            "agentspace: AGENTSPACE_TAILSCALE_CMD names {}, which cannot be run.",
            named.display()
        ),
        &["aws"],
    );
}

#[test]
fn a_ping_that_does_not_stop_is_ended_after_15_seconds() {
    for (out, tunnel) in [(PONG_RELAY, false), ("", true)] {
        let case = Case::short("a ping that stays");
        case.answer("tailscale", 0, out);
        case.set("tailscale.cfg", "hang=1");
        let done = case.run_desktop();
        case.ended_by_the_viewer(&done);
        let line = if tunnel {
            format!("{THROUGH_TUNNEL}{UNREACHED}")
        } else {
            RELAYED.to_string()
        };
        assert!(done.has_line(&line), "{}", done.err);
        let waited = case.events("viewer-start")[0].0 - case.events("hang")[0].0;
        assert!(
            (3_000..=12_000).contains(&waited),
            "The ping gets 4 seconds here: {waited} ms"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// The fingerprint
// ---------------------------------------------------------------------------------------------

#[test]
fn the_fingerprint_is_shown_in_the_viewers_form_whatever_quiet_says() {
    let sha1 = SHA1.to_uppercase();
    for out in [format!("{SHA1}\n"), format!("{sha1}\r\n"), sha1] {
        let case = Case::short("a fingerprint");
        case.answer("certificate", 0, &out);
        let done = case.run(&["desktop", "-Host", PROJECT, "-Quiet"]);
        case.ended_by_the_viewer(&done);
        assert!(done.shows_fingerprint(), "{out}: {}", done.err);
    }
}

#[test]
fn a_certificate_that_cannot_be_read_is_said_and_stops_nothing() {
    let (short, one) = (&SHA1[1..], SHA1);
    for (name, out, code) in [
        ("a failed script", format!("{one}\n"), 1),
        ("39 digits", format!("{short}\n"), 0),
        ("41 digits", format!("{one}a\n"), 0),
        ("not hexadecimal", format!("{short}g\n"), 0),
        ("two lines", format!("{one}\n{one}\n"), 0),
        ("nothing", String::new(), 0),
    ] {
        let case = Case::short(name);
        case.answer("certificate", code, &out);
        let done = case.run(&["desktop", "-Host", PROJECT, "-Quiet"]);
        case.ended_by_the_viewer(&done);
        assert!(done.has_line(NO_FINGERPRINT), "{name}: {}", done.err);
        assert_eq!(done.lines().len(), 1, "{name}: {}", done.err);
    }
}

#[test]
fn a_certificate_that_never_comes_is_given_up_after_30_seconds() {
    let case = Case::short("no certificate");
    case.set("certificate.cfg", "hang=1");
    let done = case.desktop().wait(Duration::from_secs(30));
    case.ended_by_the_viewer(&done);
    assert!(done.has_line(NO_FINGERPRINT), "{}", done.err);
    let waited = case.events("viewer-start")[0].0 - case.events("hang")[0].0;
    assert!(
        (3_000..=12_000).contains(&waited),
        "The certificate gets 4 seconds here: {waited} ms"
    );
}

#[test]
fn the_fingerprint_is_shown_before_the_viewer_is_started() {
    let mut case = Case::new("a viewer that cannot be started");
    // Runnable by its name and its mode, and refused when it is started.
    let broken = case.root().join("tmp").join("broken.exe");
    fs::write(&broken, "#!/no/such/interpreter\n").expect("written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&broken, fs::Permissions::from_mode(0o755)).expect("its mode");
    }
    case.change("AGENTSPACE_DCVVIEWER_CMD", Some(broken.into_os_string()));
    case.held("ignore_eof=1");
    let done = case.desktop().wait(Duration::from_secs(30));
    assert_eq!(done.code, Some(1), "{}", done.err);
    assert!(done.shows_fingerprint(), "{}", done.err);
    case.ssh_is_gone();
    assert_eq!(case.calls_of("viewer").len(), 0);
    assert_eq!(case.host_files(), Vec::<String>::new());
    case.nothing_left();
}

#[test]
fn a_connection_lost_through_the_tunnel_says_nothing_of_the_picture() {
    let case = Case::new("the tunnel dies");
    case.answer("address", 11, "Tailscale is not installed.\n");
    case.viewer("");
    let running = case.desktop();
    case.wait_for("the viewer", Duration::from_secs(30), || {
        !case.events("viewer-start").is_empty()
    });
    case.set("die", "255");
    let done = running.wait(Duration::from_secs(30));
    assert_eq!(done.code, Some(1), "{}", done.err);
    assert!(done.has_line(LOST_TUNNEL), "{}", done.err);
    case.ssh_is_gone();
    assert_eq!(case.host_files(), Vec::<String>::new());
    case.set("viewer.close", "");
    case.nothing_left();
}

/// A TLS server with a certificate it made, for one connection: it prints its port, and then the
/// certificate's SHA-1 by its own reckoning.
#[cfg(unix)]
const TLS_SERVER: &str = r#"$ErrorActionPreference = 'Stop'
$key = [Security.Cryptography.RSA]::Create(2048)
$request = New-Object Security.Cryptography.X509Certificates.CertificateRequest('CN=made-up', $key, [Security.Cryptography.HashAlgorithmName]::SHA256, [Security.Cryptography.RSASignaturePadding]::Pkcs1)
$made = $request.CreateSelfSigned([DateTimeOffset]::UtcNow.AddDays(-1), [DateTimeOffset]::UtcNow.AddDays(1))
$cert = New-Object Security.Cryptography.X509Certificates.X509Certificate2(,$made.Export('Pfx'))
$listener = New-Object Net.Sockets.TcpListener([Net.IPAddress]::Loopback, 0)
$listener.Start()
$sha1 = [Security.Cryptography.SHA1]::Create().ComputeHash($cert.RawData)
[Console]::Out.Write([string]$listener.LocalEndpoint.Port + ' ' + [BitConverter]::ToString($sha1).Replace('-', '') + "`n")
[Console]::Out.Flush()
$client = $listener.AcceptTcpClient()
$tls = New-Object Net.Security.SslStream($client.GetStream(), $false)
$tls.AuthenticateAsServer($cert, $false, [Security.Authentication.SslProtocols]::Tls12, $false)
try { [void]$tls.ReadByte() } catch {}
$client.Close()
$listener.Stop()
exit 0
"#;

/// Starts PowerShell 7 on `script` under the case's throwaway home.
fn start_script(case: &Case, script: &str) -> Child {
    let root = case.root();
    Command::new(pwsh())
        .env("POWERSHELL_TELEMETRY_OPTOUT", "1")
        .args(ENCODED.split_ascii_whitespace().skip(1))
        .arg(base64_utf16(script))
        .env("HOME", root.join("home"))
        .env("USERPROFILE", case.profile())
        .env("GH_CONFIG_DIR", root.join("home"))
        .env("LOCALAPPDATA", root.join("localappdata"))
        .env("APPDATA", root.join("appdata"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("PowerShell starts")
}

/// The certificate script as `desktop` sends it, for `port` in place of DCV's.
fn certificate_script(case: &Case, port: &str) -> String {
    let done = case.run_desktop();
    case.ended_by_the_viewer(&done);
    let script = script_of(case, "certificate");
    let place = format!("'{TAILNET}', 8443");
    assert_eq!(script.matches(&place).count(), 1, "{script}");
    script.replace(&place, &format!("'127.0.0.1', {port}"))
}

/// The certificate script run for real, against a TLS server that this test makes, on a port of its
/// own: it gives the SHA-1 of what is presented there.
///
/// **Not on Windows**, where such a server's key is stored in the user's real profile, whatever the
/// environment says. A live run shows it there.
#[cfg(unix)]
#[test]
fn the_certificate_script_gives_the_fingerprint_of_what_is_presented() {
    let case = Case::new("the certificate script");
    let mut server = start_script(&case, TLS_SERVER);
    let mut said = String::new();
    BufReader::new(server.stdout.take().expect("stdout"))
        .read_line(&mut said)
        .expect("the server's line");
    let words: Vec<&str> = said.trim().split(' ').collect();
    let &[port, sha1] = words.as_slice() else {
        panic!("a port and a fingerprint: {said}");
    };
    let script = certificate_script(&case, port);
    let read = start_script(&case, &script).wait_with_output();
    let read = read.expect("the script ends");
    // The server ends by itself after its one connection; one that had none is ended.
    if !read.status.success() {
        let _ = server.kill();
    }
    let _ = server.wait();
    assert_eq!(read.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&read.stdout), format!("{sha1}\n"));
    assert_eq!(sha1.len(), 40);
}

/// On every system: the script's own lines that write the hash, given `abc`, whose hash is known, and
/// the whole script where nothing listens and where something else does.
#[test]
fn the_certificate_script_writes_a_hash_and_fails_when_nothing_answers() {
    let case = Case::new("the certificate script's lines");
    let free = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let port = free.local_addr().expect("its address").port().to_string();
    let script = certificate_script(&case, &port);
    drop(free);
    let read = start_script(&case, &script).wait_with_output();
    let read = read.expect("the script ends");
    assert_eq!(read.status.code(), Some(3), "nothing listens there");
    assert!(read.stdout.is_empty());

    // What takes the connection and is no DCV is another failure.
    let other = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let its_port = other.local_addr().expect("its address").port().to_string();
    let taking = thread::spawn(move || drop(other.accept()));
    let read = start_script(&case, &script.replace(&port, &its_port)).wait_with_output();
    let read = read.expect("the script ends");
    assert_eq!(read.status.code(), Some(1), "what listens speaks no TLS");
    assert!(read.stdout.is_empty());
    taking.join().expect("it took one connection");

    // What takes the connection and never answers, as a DCV that hangs does.
    let silent = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let its_port = silent.local_addr().expect("its address").port().to_string();
    let started = Instant::now();
    let read = start_script(&case, &script.replace(&port, &its_port)).wait_with_output();
    let read = read.expect("the script ends");
    assert_eq!(read.status.code(), Some(4), "nothing answers there");
    assert!(read.stdout.is_empty());
    let took = started.elapsed();
    assert!(
        took >= Duration::from_secs(9) && took < Duration::from_secs(28),
        "within the laptop's 30 seconds: {took:?}"
    );
    drop(silent);

    let from = script.find("$hash = ").expect("the hash");
    let to = script.find("} catch {").expect("the end of the hash");
    let lines = format!(
        "$raw = [Text.Encoding]::ASCII.GetBytes('abc')\n{}exit 0\n",
        &script[from..to]
    );
    let read = start_script(&case, &lines).wait_with_output();
    assert_eq!(
        String::from_utf8_lossy(&read.expect("the lines end").stdout),
        "A9993E364706816ABA3E25717850C26C9CD0D89D\n"
    );
}

// ---------------------------------------------------------------------------------------------
// Ends that something hides
// ---------------------------------------------------------------------------------------------

/// A program that ssh leaves behind, as a proxy MAY be, holds its stdout open for 20 seconds. The
/// connection is lost when ssh itself ends.
#[test]
fn an_ssh_that_ends_with_its_output_held_open_is_lost_at_once() {
    let case = Case::new("a program left behind");
    case.viewer("");
    let running = case.desktop();
    case.wait_for("the viewer", Duration::from_secs(30), || {
        !case.events("viewer-start").is_empty()
    });
    case.set("die.linger", "");
    case.set("die", "255");
    let done = running.wait(Duration::from_secs(40));
    let late = done.ended_ms - case.events("died")[0].0;
    assert!(late < 12_000, "ssh's end was seen {late} ms late");
    assert!(done.has_line(LOST), "{}", done.err);
    case.set("viewer.close", "");
}

/// DCV's viewer closes itself when it loses the host, so its end is no sign that a person closed it.
#[test]
fn a_viewer_that_closes_because_the_host_was_lost_is_a_lost_connection() {
    let case = Case::new("the viewer follows the connection");
    case.viewer("quit_after=died");
    let running = case.desktop();
    // Past the time within which a viewer that ends is taken to have handed over.
    case.wait_for("the viewer", Duration::from_secs(30), || {
        !case.events("viewer-start").is_empty()
    });
    thread::sleep(Duration::from_secs(6));
    case.set("die.linger", "");
    case.set("die", "255");
    let done = running.wait(Duration::from_secs(40));
    assert_eq!(done.code, Some(1), "{}", done.err);
    assert!(done.has_line(LOST), "{}", done.err);
}

/// The same with each order forced: ssh has ended before the viewer closes.
#[test]
fn a_viewer_that_closes_after_ssh_has_ended_is_a_lost_connection() {
    let case = Case::new("ssh ends, then the viewer");
    case.viewer("quit_after=ssh");
    let running = open_past_a_short_viewer(&case);
    case.set("die", "255");
    let done = running.wait(Duration::from_secs(40));
    lost_with_its_viewer(&case, &done);
    assert!(case.events("died")[0].0 <= case.events("viewer-end")[0].0);
}

/// The viewer closes, and ssh ends some seconds later: the viewer MAY notice a lost host well before
/// ssh does. The host answers nothing meanwhile.
#[test]
fn a_viewer_that_closes_before_ssh_ends_is_a_lost_connection() {
    let case = Case::new("the viewer ends, then ssh");
    case.held("answers=ok,silent");
    case.viewer("");
    let running = open_past_a_short_viewer(&case);
    case.set("viewer.close", "");
    case.wait_for("the viewer to end", Duration::from_secs(30), || {
        !case.events("viewer-end").is_empty()
    });
    thread::sleep(Duration::from_secs(3));
    case.set("die", "255");
    let done = running.wait(Duration::from_secs(60));
    lost_with_its_viewer(&case, &done);
    // ssh's end is what is seen, and not the end of the wait for an answer.
    let late = done.ended_ms - case.events("died")[0].0;
    assert!(late < 15_000, "ssh's end was seen {late} ms late");
}

/// The viewer closes, and ssh stays with a host that answers nothing any more. That is given 30
/// seconds.
#[test]
fn a_viewer_that_closes_while_the_host_answers_nothing_is_a_lost_connection() {
    let case = Case::short("the viewer ends, and ssh stays");
    case.held("answers=ok,silent ignore_eof=1");
    case.viewer("");
    let running = open_past_a_short_viewer(&case);
    case.set("viewer.close", "");
    let done = running.wait(Duration::from_secs(30));
    lost_with_its_viewer(&case, &done);
    let waited = done.ended_ms - case.events("viewer-end")[0].0;
    assert!(
        (5_900..=12_000).contains(&waited),
        "The last answer gets 6 seconds here: {waited} ms"
    );
    assert_eq!(case.lines_beside_the_viewer(), (1, 1));
}

/// A stamp still waited for its answer when the viewer closed. That answer says nothing of the host
/// after the viewer's end, so only the one after it does.
#[test]
fn an_answer_owed_from_before_the_viewer_closed_is_not_the_last_one() {
    for last in ["silent", "ok"] {
        let case = Case::short("an answer that is owed");
        // The second line is the one stamp of the viewer's time, and is answered after its end.
        case.set("stamp.seconds", "2");
        // An incorrect restart after the owed answer would take 10 seconds in all.
        let owed_ms = if last == "silent" { 4_000 } else { 1000 };
        case.held(&format!("answers=ok,owed,{last} owed_ms={owed_ms}"));
        case.viewer("");
        let running = case.desktop();
        case.wait_for("the second line", Duration::from_secs(60), || {
            case.events("line").len() == 2
        });
        case.set("viewer.close", "");
        let done = running.wait(Duration::from_secs(30));
        if last == "ok" {
            case.ended_by_the_viewer(&done);
        } else {
            lost_with_its_viewer(&case, &done);
            let waited = done.ended_ms - case.events("viewer-end")[0].0;
            assert!(
                (5_900..9_000).contains(&waited),
                "6 seconds are all there are here, whatever is owed: {waited} ms"
            );
        }
        assert_eq!(case.lines_beside_the_viewer(), (2, 1), "{last}");
        let owed = &case.events("answer")[1];
        assert_eq!(owed.1, "owed");
        assert!(owed.0 >= case.events("viewer-end")[0].0, "{last}");
    }
}

/// A viewer that a person closes on a sound host ends the command at once: the last question costs
/// one answer, and its `failed` is no reason for a warning, since nothing is left to keep up.
#[test]
fn a_viewer_closed_on_a_sound_host_ends_the_command_at_once() {
    let case = Case::new("a sound end");
    case.held("answers=ok,failed");
    let done = case.run_desktop();
    case.ended_by_the_viewer(&done);
    assert_eq!(case.lines_beside_the_viewer(), (1, 1));
    assert!(!done.has_line(UNSTAMPED), "{}", done.err);
    // Less than either wait there is: 30 seconds for a host, and 10 for an ssh, that does not answer.
    let after = done.ended_ms - case.events("viewer-end")[0].0;
    assert!(after < 9_500, "ended {after} ms after the viewer");
}

/// Starts the command and gives it back once its viewer has been open for longer than one that is
/// taken to have handed over.
fn open_past_a_short_viewer(case: &Case) -> Running {
    let running = case.desktop();
    case.wait_for("the viewer", Duration::from_secs(30), || {
        !case.events("viewer-start").is_empty()
    });
    thread::sleep(Duration::from_secs(if case.short { 1 } else { 6 }));
    running
}

/// What a lost connection leaves whose viewer has closed too: the line, exit 1, and no process and no
/// connection file.
fn lost_with_its_viewer(case: &Case, done: &Done) {
    assert_eq!(done.code, Some(1), "{}: {}", case.name, done.err);
    let last = done.lines().last().copied();
    assert_eq!(last, Some(LOST), "{}: {}", case.name, done.err);
    case.ssh_is_gone();
    assert_eq!(case.calls_of("held").len(), 1, "{}", case.name);
    assert_eq!(case.host_files(), Vec::<String>::new(), "{}", case.name);
    case.nothing_left();
}

/// The port that a lost tunnel let go MAY be another program's by the time the viewer would open.
#[test]
fn a_connection_lost_while_the_certificate_is_read_opens_no_viewer() {
    for tunnel in [true, false] {
        let case = Case::new("lost before the viewer");
        if tunnel {
            case.answer("address", 11, "Tailscale is not installed.\n");
        }
        case.set("certificate.cfg", "delay_ms=3000");
        let running = case.desktop();
        case.wait_for(
            "the certificate's question",
            Duration::from_secs(30),
            || !case.calls_of("certificate").is_empty(),
        );
        case.set("die", "255");
        let done = running.wait(Duration::from_secs(30));
        assert_eq!(done.code, Some(1), "{}", done.err);
        let lost = if tunnel { LOST_TUNNEL } else { LOST };
        assert!(done.has_line(lost), "{}", done.err);
        assert!(!done.err.contains("https://"), "{}", done.err);
        case.ssh_is_gone();
        assert_eq!(case.calls_of("viewer").len(), 0, "no viewer");
        assert_eq!(case.host_files(), Vec::<String>::new());
        case.nothing_left();
    }
}

#[test]
fn a_connection_file_that_cannot_be_written_leaves_no_ssh() {
    let case = Case::new("no folder for the file");
    case.held("ignore_eof=1");
    // A file where the hosts' folder is to be made.
    fs::write(case.state().join("hosts"), "").expect("written");
    let done = case.run_desktop();
    assert_eq!(done.code, Some(1), "{}", done.err);
    assert!(
        done.err.contains("agentspace: Cannot write "),
        "{}",
        done.err
    );
    case.ssh_is_gone();
    assert_eq!(case.calls_of("viewer").len(), 0, "no viewer");
    case.nothing_left();
}

// ---------------------------------------------------------------------------------------------
// The stand-in
// ---------------------------------------------------------------------------------------------

const STANDIN: &str = r#"
use std::fs;
use std::io::{BufRead, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn now() -> Duration {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap()
}

fn dir() -> PathBuf {
    PathBuf::from(std::env::var_os("STANDIN_DIR").expect("STANDIN_DIR"))
}

fn event(name: &str, rest: &str) {
    let line = format!("{name} {} {rest}\n", now().as_millis());
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir().join("events"))
        .expect("the events");
    let _ = file.write_all(line.as_bytes());
}

fn text(name: &str) -> Option<String> {
    fs::read_to_string(dir().join(name)).ok()
}

fn setting(file: &str, key: &str) -> Option<String> {
    text(file)?
        .split_whitespace()
        .find_map(|w| w.strip_prefix(key)?.strip_prefix('=').map(str::to_string))
}

fn number(file: &str, key: &str) -> Option<u64> {
    setting(file, key)?.parse().ok()
}

fn main() {
    let exe = std::env::current_exe().expect("its own path");
    let role = exe.file_stem().unwrap().to_string_lossy().into_owned();
    let pid = std::process::id();
    if std::env::args().nth(1).as_deref() == Some("linger") {
        thread::sleep(Duration::from_secs(20));
        return;
    }

    // Held for as long as this process lives.
    let live = fs::File::create(dir().join(format!("live-{role}-{pid}"))).expect("the ID file");
    live.lock().expect("its lock");

    thread::spawn(|| {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(400) && !dir().join("stop-all").exists() {
            thread::sleep(Duration::from_millis(100));
        }
        std::process::exit(98);
    });

    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let last = args.last().cloned().unwrap_or_default();
    let kind = match role.as_str() {
        "aws" => "aws",
        "dcvviewer" => "viewer",
        "tailscale" => "tailscale",
        _ if last.ends_with("agentspace-tailscale.ps1 -Address") => "address",
        _ if last.contains("agentspace-tailscale.ps1 -Join ") => "join",
        _ if last.ends_with("agentspace-tailscale.ps1 -Install") => "install",
        _ if last.contains("-EncodedCommand ") && reads_a_certificate(&last) => "certificate",
        _ if last.contains("-EncodedCommand ") => "held",
        _ => "other",
    };
    let before = fs::read_dir(dir())
        .expect("the folder")
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with("call-"))
        .filter_map(|e| fs::read_to_string(e.path()).ok())
        .filter(|t| t.lines().next() == Some(kind))
        .count();
    let mut record = format!("{kind}\n{}\n", exe.display());
    for a in &args {
        record.push_str(a);
        record.push('\n');
    }
    let tmp = dir().join(format!("tmp-{pid}"));
    fs::write(&tmp, record).expect("the call's record");
    fs::rename(&tmp, dir().join(format!("call-{:030}-{pid}", now().as_nanos())))
        .expect("the call's record in place");

    if role == "ssh" {
        let no_start = std::env::var("AGENTSPACE_NO_START").unwrap_or_default();
        event("no-start", &format!("{kind} {no_start}"));
    }

    match kind {
        "aws" => answer("aws", 1),
        "tailscale" => answer(kind, 1),
        "address" | "join" | "install" | "certificate" => {
            let mut input = Vec::new();
            let _ = std::io::stdin().read_to_end(&mut input);
            event("stdin", &format!("{kind} {}", input.len()));
            answer(kind, before + 1);
        }
        "held" => held(&args, before + 1),
        "viewer" => viewer(&args),
        _ => std::process::exit(97),
    }
}

fn answer(what: &str, n: usize) -> ! {
    if let Some(ms) = number(&format!("{what}.cfg"), "delay_ms") {
        thread::sleep(Duration::from_millis(ms));
    }
    let pick = |ext: &str| {
        fs::read(dir().join(format!("{what}.{n}.{ext}")))
            .or_else(|_| fs::read(dir().join(format!("{what}.{ext}"))))
            .ok()
    };
    let out = pick("out");
    let err = pick("err");
    let code = pick("code");
    if out.is_none() && err.is_none() && code.is_none() {
        std::process::exit(97);
    }
    if let Some(out) = out {
        let _ = std::io::stdout().write_all(&out);
        let _ = std::io::stdout().flush();
    }
    if let Some(err) = err {
        let _ = std::io::stderr().write_all(&err);
    }
    let from = number(&format!("{what}.cfg"), "hang_from");
    let hangs_now = from.is_some_and(|from| n as u64 >= from);
    if hangs_now || number(&format!("{what}.cfg"), "hang").is_some() {
        event("hang", what);
        loop {
            thread::sleep(Duration::from_millis(100));
        }
    }
    std::process::exit(
        code.and_then(|c| String::from_utf8_lossy(&c).trim().parse().ok())
            .unwrap_or(0),
    );
}

/// Whether the encoded script is the one that reads the certificate: it uses `SslStream`.
fn reads_a_certificate(command: &str) -> bool {
    let encoded = command.rsplit(' ').next().unwrap_or("");
    let (mut bytes, mut word, mut bits) = (Vec::new(), 0u32, 0u32);
    for c in encoded.bytes() {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => break,
        };
        word = (word << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((word >> bits) as u8);
            word &= (1 << bits) - 1;
        }
    }
    let text: Vec<u8> = bytes.iter().step_by(2).copied().collect();
    text.windows(9).any(|w| w == b"SslStream")
}

/// Says a line as ssh does at `LogLevel=DEBUG1`, when it was started at it.
fn debug(line: &str) {
    if std::env::args().any(|a| a == "LogLevel=DEBUG1") {
        eprint!("debug1: {line}\r\n");
    }
}

fn serve(port: u16) {
    match TcpListener::bind(("127.0.0.1", port)) {
        Ok(listener) => {
            event("listening", &port.to_string());
            thread::spawn(move || {
                for stream in listener.incoming().filter_map(Result::ok) {
                    debug(&format!(
                        "Connection to port {port} forwarding to 127.0.0.1 port 8443 requested."
                    ));
                    if let Some(noise) = number("held.cfg", "noise_accept") {
                        eprintln!("{}", "n".repeat(noise as usize));
                    }
                    let mut stream = stream;
                    thread::spawn(move || {
                        let _ = writeln!(stream, "{}", dir().display());
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
                        let mut sink = Vec::new();
                        let _ = stream.read_to_end(&mut sink);
                    });
                }
            });
        }
        Err(_) => {
            event("bind-failed", &port.to_string());
            not_listening(port, true);
        }
    }
}

/// What OpenSSH 10.2 said of a port it could not listen on, against a real sshd (2026-12-28). It goes
/// on all the same. The last line is said when no forward of its configuration works.
fn not_listening(port: u16, has_no_other: bool) {
    eprint!("bind [127.0.0.1]:{port}: Address already in use\r\n");
    eprint!("channel_setup_fwd_listener_tcpip: cannot listen to port: {port}\r\n");
    if has_no_other {
        eprint!("Could not request local forwarding.\r\n");
    }
}

/// How many other processes of this one's role are alive: those whose lock is held.
fn others_alive(role: &str) -> usize {
    let (start, own) = (format!("live-{role}-"), format!("live-{role}-{}", std::process::id()));
    fs::read_dir(dir())
        .expect("the folder")
        .filter_map(Result::ok)
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.starts_with(&start) && name != own
        })
        .filter_map(|e| fs::OpenOptions::new().read(true).write(true).open(e.path()).ok())
        .filter(|file| file.try_lock().is_err())
        .count()
}

fn die() {
    if let Some(code) = text("die") {
        match text("die.err") {
            Some(line) => eprint!("{line}"),
            None => eprintln!("Connection to UNKNOWN closed by remote host."),
        }
        if std::env::args().any(|a| a == "LogLevel=DEBUG1") {
            debug("channel 0: free: client-session, nchannels 1");
            eprint!("Transferred: sent 2000, received 2000 bytes, in 0.1 seconds\r\n");
            eprint!("Bytes per second: sent 20000.0, received 20000.0\r\n");
            debug("Exit status -1");
        }
        if text("die.linger").is_some() {
            Command::new(std::env::current_exe().expect("its own path"))
                .arg("linger")
                .stdin(Stdio::null())
                .spawn()
                .expect("a program is left behind");
        }
        event("died", "");
        std::process::exit(code.trim().parse().unwrap_or(255));
    }
}

fn held(args: &[String], nth: usize) {
    event("beside", &others_alive("ssh").to_string());
    die();
    let port = args
        .iter()
        .position(|a| a == "-L")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.split(':').nth(1))
        .and_then(|p| p.parse::<u16>().ok());
    let mut listen = setting("held.cfg", "listen").unwrap_or_else(|| "yes".to_string());
    // The port is another program's for the first ones alone.
    if number("held.cfg", "taken").is_some_and(|taken| nth as u64 > taken) {
        listen = "yes".to_string();
    }
    if let Some(port) = port {
        // Said before the port is tried, so it says nothing of whose it is.
        debug(&format!("Local forwarding listening on 127.0.0.1 port {port}."));
        if listen == "yes" {
            serve(port);
        }
        if listen == "taken" {
            // The other program is a listener of this one's own.
            std::mem::forget(TcpListener::bind(("127.0.0.1", port)));
            event("bind-failed", &port.to_string());
            let has_no_other = setting("held.cfg", "says").as_deref() == Some("all");
            let words = move || not_listening(port, has_no_other);
            match setting("held.cfg", "says").as_deref() {
                Some("nothing") => {}
                Some("late") => {
                    thread::spawn(move || {
                        thread::sleep(Duration::from_secs(4));
                        words();
                    });
                }
                _ => words(),
            }
        }
        eprintln!("Warning: remote port forwarding failed for listen port 8811");
    }
    if let Some(noise) = number("held.cfg", "noise") {
        let line = format!("{}\n", "n".repeat(99));
        for _ in 0..noise / 100 {
            let _ = std::io::stderr().write_all(line.as_bytes());
        }
    }

    if let Some(noise) = number("held.cfg", "noise_out") {
        let line = format!("{}\n", "n".repeat(99));
        for _ in 0..noise / 100 {
            let _ = std::io::stdout().write_all(line.as_bytes());
        }
    }

    let (send, lines) = mpsc::channel::<Option<()>>();
    thread::spawn(move || {
        let stdin = std::io::stdin();
        for line in stdin.lock().lines() {
            if line.is_err() {
                break;
            }
            if send.send(Some(())).is_err() {
                return;
            }
        }
        let _ = send.send(None);
    });

    let answers: Vec<String> = setting("held.cfg", "answers")
        .unwrap_or_else(|| "ok".to_string())
        .split(',')
        .map(str::to_string)
        .collect();
    let eol = if setting("held.cfg", "eol").as_deref() == Some("lf") {
        "\n"
    } else {
        "\r\n"
    };
    let mut count = 0usize;
    loop {
        die();
        match lines.recv_timeout(Duration::from_millis(20)) {
            Ok(Some(())) => {
                event("line", "");
                let what = answers[count.min(answers.len() - 1)].clone();
                count += 1;
                if count == 1 {
                    if let Some(ms) = number("held.cfg", "first_delay_ms") {
                        thread::sleep(Duration::from_millis(ms));
                    }
                }
                // Answered some time after the viewer has closed, as a host does that is slow.
                if what == "owed" {
                    while !has_event("viewer-end") {
                        thread::sleep(Duration::from_millis(10));
                    }
                    let late = number("held.cfg", "owed_ms").expect("how late");
                    thread::sleep(Duration::from_millis(late));
                }
                if what != "silent" {
                    event("answer", &what);
                    let word = if what == "owed" { "ok" } else { &what };
                    let mut out = std::io::stdout();
                    let _ = out.write_all(format!("{word}{eol}").as_bytes());
                    let _ = out.flush();
                }
                if number("held.cfg", "ends_after") == Some(count as u64) {
                    event("ended", "");
                    std::process::exit(255);
                }
                if count == 1 {
                    if let (Some(port), Some(ms)) = (port, listen.strip_prefix("after:")) {
                        thread::sleep(Duration::from_millis(ms.parse().expect("a time")));
                        serve(port);
                    }
                }
            }
            Ok(None) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
    event("eof", "");
    if number("held.cfg", "ignore_eof").is_some() {
        loop {
            die();
            thread::sleep(Duration::from_millis(50));
        }
    }
    if let Some(ms) = number("held.cfg", "eof_delay_ms") {
        thread::sleep(Duration::from_millis(ms));
    }
    event("left", "");
}

fn has_event(name: &str) -> bool {
    let events = text("events").unwrap_or_default();
    events.lines().any(|line| line.split(' ').next() == Some(name))
}

fn viewer(args: &[String]) {
    let read = args
        .first()
        .and_then(|a| a.strip_prefix("--connection-file="))
        .and_then(|a| fs::read(a).ok());
    if let Some(bytes) = read {
        let _ = fs::write(dir().join("viewer.connection"), &bytes);
        let said = String::from_utf8_lossy(&bytes).into_owned();
        let port = said.lines().find_map(|l| l.strip_prefix("port="));
        if said.lines().any(|l| l == "host=127.0.0.1") {
            let port: u16 = port.and_then(|p| p.parse().ok()).expect("a port");
            let stream = TcpStream::connect(("127.0.0.1", port)).expect("the tunnel");
            let mut who = String::new();
            let _ = std::io::BufReader::new(stream).read_line(&mut who);
            let _ = fs::write(dir().join("viewer.reached"), who);
        }
    }
    println!("viewer-noise");
    eprintln!("viewer-noise");
    event("viewer-start", "");
    // `died` is written just before ssh ends, so a viewer that waits for it alone MAY close first.
    // One that waits for `ssh` closes only once ssh is gone.
    let quit_after = setting("viewer.cfg", "quit_after");
    let started = Instant::now();
    let quit = number("viewer.cfg", "quit_ms").map(Duration::from_millis);
    while quit.is_none_or(|q| started.elapsed() < q) && !dir().join("viewer.close").exists() {
        if quit_after.is_some() && has_event("died") {
            if quit_after.as_deref() != Some("ssh") || others_alive("ssh") == 0 {
                break;
            }
        }
        thread::sleep(Duration::from_millis(10));
    }
    event("viewer-end", "");
    std::process::exit(number("viewer.cfg", "code").unwrap_or(0) as i32);
}
"#;
