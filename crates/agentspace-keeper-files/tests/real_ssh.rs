//! The premise of the holder command's `ConnectTimeout`, shown with the system's own ssh (docs/keeper.md,
//! The holder command; D189).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. An ssh whose far end never sends
//! its first line waits forever: `ServerAliveInterval` counts only after that line. `ConnectTimeout`
//! ends it.
//!
//! **What these tests touch, and the rules they keep:**
//! - **The ssh is the system's**: `ssh` on Unix, and Windows' own OpenSSH, else the `ssh.exe` that `PATH`
//!   finds. A test is skipped only where there is none, and says so.
//! - **No real configuration, key or known hosts file is read, and no host is reached.** Every run names
//!   a configuration file of the test's own (`-F`, which also leaves out the system's), whose alias has a
//!   name under `.invalid`, no identity and no agent, and whose ProxyCommand is
//!   `tests/support/ssh_stand_in.rs`, which says nothing. The home folders point at the test's own
//!   folder.
//! - **Every process a test starts is ended by its `Lab`**, whatever the assertions do: by the ID it wrote
//!   itself, and only once it is seen to be the test's own. Each also ends itself when the test's folder
//!   is gone, and after 60 seconds.
//! - **No test prints a command line, a path, an environment value or ssh's own words.** The lines these
//!   tests print go straight to stdout, past the test harness's capture, so `cargo test -p
//!   agentspace-keeper-files --test real_ssh` shows them with no `--nocapture`.

use agentspace_keeper_api::Matcher;
use agentspace_keeper_files::{HolderMatcher, split_command_line};
use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::fs::{self, File};
use std::hash::{BuildHasher, Hasher};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

const STAND_IN: &str = env!("CARGO_BIN_EXE_agentspace-keeper-files-ssh-stand-in");
const DIR: &str = "AGENTSPACE_SSH_STAND_IN_DIR";
const ALIAS: &str = "agentspace-demo-0123abcd";

/// How much longer than its `ConnectTimeout` an ssh may take on a loaded machine. It is well under the
/// 60 seconds after which the stand-in ends itself, which would end the ssh too.
const LATE: Duration = Duration::from_secs(30);

/// Writes one line to stdout, past the harness's capture.
fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

/// The system's ssh, or `None`, with a line that says so, where none is installed.
fn system_ssh(test: &str) -> Option<PathBuf> {
    let name = if cfg!(windows) { "ssh.exe" } else { "ssh" };
    let own = std::env::var_os("SystemRoot")
        .filter(|_| cfg!(windows))
        .map(|root| Path::new(&root).join("System32").join("OpenSSH").join(name));
    let path = std::env::var_os("PATH").unwrap_or_default();
    let found = own
        .into_iter()
        .chain(std::env::split_paths(&path).map(|folder| folder.join(name)))
        .find(|file| file.is_file());
    if found.is_none() {
        say(&format!("SKIPPED {test}: No ssh is installed."));
    }
    found
}

/// The arguments of a started holder for `ALIAS`, as the keeper gives them, without the program and
/// the alias.
fn holder_options() -> Vec<String> {
    let command = HolderMatcher::new(r"C:\Windows\System32")
        .holder_command(Path::new(r"C:\Tools\OpenSSH\ssh.exe"), ALIAS);
    let mut args = split_command_line(&command);
    assert_eq!(args.pop().as_deref(), Some(ALIAS));
    args.split_off(1)
}

/// The few system calls the tests need, to tell and end a process by its ID.
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "A process is held and ended by its handle, which the standard library does not open"
)]
mod process {
    use std::ffi::c_void;
    use std::path::PathBuf;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    type Handle = *mut c_void;

    const PROCESS_TERMINATE: u32 = 0x0001;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const WAIT_TIMEOUT: u32 = 258;

    /// A FILETIME: 100 ns ticks in UTC since 1601, low half first.
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn CloseHandle(handle: Handle) -> i32;
        fn TerminateProcess(handle: Handle, code: u32) -> i32;
        fn WaitForSingleObject(handle: Handle, millis: u32) -> u32;
        fn QueryFullProcessImageNameW(
            handle: Handle,
            flags: u32,
            name: *mut u16,
            size: *mut u32,
        ) -> i32;
        fn GetProcessTimes(
            handle: Handle,
            created: *mut FileTime,
            exited: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
    }

    /// A stand-in of this test, held by a handle that keeps its ID from being reused.
    pub struct Held(Handle);

    impl Held {
        /// Opens the process of this ID when it runs the stand-in's program and was created since the
        /// test began, and so is the test's own. `None` for a process that has gone, or another one.
        pub fn open(pid: u32, _token: &str, since: SystemTime) -> Option<Held> {
            // SAFETY: OpenProcess takes plain values and returns a handle or null.
            let handle = unsafe {
                OpenProcess(
                    PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE,
                    0,
                    pid,
                )
            };
            if handle.is_null() {
                return None;
            }
            let held = Held(handle);
            let own = std::fs::canonicalize(super::STAND_IN).ok()?;
            let image = std::fs::canonicalize(held.image()?).ok()?;
            // The kernel's stamp MAY be one clock tick behind the precise clock `since` is read from.
            let since = since - Duration::from_secs(1);
            (image == own && held.created()? >= since).then_some(held)
        }

        fn image(&self) -> Option<PathBuf> {
            let mut name = vec![0u16; 32_768];
            let mut size = name.len() as u32;
            // SAFETY: The handle is open and owned by `self`, and `name` has room for `size` units.
            let ok = unsafe { QueryFullProcessImageNameW(self.0, 0, name.as_mut_ptr(), &mut size) };
            let name = name.get(..size as usize).filter(|_| ok != 0)?;
            Some(PathBuf::from(String::from_utf16(name).ok()?))
        }

        fn created(&self) -> Option<SystemTime> {
            let zero = FileTime::default();
            let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
            // SAFETY: The handle is open and owned by `self`, and the four are valid places for the
            // results.
            let ok = unsafe {
                GetProcessTimes(self.0, &mut created, &mut exited, &mut kernel, &mut user)
            };
            let ticks = (u64::from(created.high) << 32) | u64::from(created.low);
            let since_unix = ticks.checked_sub(116_444_736_000_000_000)?;
            (ok != 0).then(|| UNIX_EPOCH + Duration::from_nanos(since_unix * 100))
        }

        /// Whether the process is still running.
        pub fn runs(&self) -> bool {
            // SAFETY: The handle is open and owned by `self`.
            unsafe { WaitForSingleObject(self.0, 0) == WAIT_TIMEOUT }
        }

        /// Ends the process.
        pub fn end(&self) {
            // SAFETY: The handle is open and owned by `self`.
            unsafe {
                TerminateProcess(self.0, 1);
            }
        }
    }

    impl Drop for Held {
        fn drop(&mut self) {
            // SAFETY: The handle is open, owned by `self`, and closed once.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

/// The same on Linux, where a process is known by the test's token on its command line, read again
/// before each use of its ID.
#[cfg(not(windows))]
#[expect(
    unsafe_code,
    reason = "The standard library ends its own children alone, and these are ssh's"
)]
mod process {
    use std::time::SystemTime;

    const SIGKILL: i32 = 9;

    unsafe extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
    }

    pub struct Held {
        pid: u32,
        token: String,
    }

    impl Held {
        /// Names the process of this ID when it is the test's own. `None` for a process that has
        /// gone, or another one.
        pub fn open(pid: u32, token: &str, _since: SystemTime) -> Option<Held> {
            let held = Held {
                pid,
                token: token.to_string(),
            };
            held.runs().then_some(held)
        }

        /// Whether the process is still running. One that has ended and has not been waited for has an
        /// empty command line, and so reads as ended.
        pub fn runs(&self) -> bool {
            std::fs::read(format!("/proc/{}/cmdline", self.pid)).is_ok_and(|line| {
                line.split(|b| *b == 0)
                    .any(|argument| argument == self.token.as_bytes())
            })
        }

        /// Ends the process.
        pub fn end(&self) {
            let Ok(pid) = i32::try_from(self.pid) else {
                return;
            };
            if pid > 1 && self.runs() {
                // SAFETY: `kill` takes plain values. The process is one this test's stand-in started:
                // its command line has just been read with the test's own token on it.
                unsafe {
                    kill(pid, SIGKILL);
                }
            }
        }
    }
}

use process::Held;

/// 16 random hexadecimal digits, drawn from the process's random hash keys.
fn random_token() -> String {
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u32(std::process::id());
    format!("{:016x}", hasher.finish())
}

/// One test's folder, its ssh and its stand-ins, all gone when it is dropped.
struct Lab {
    ssh: PathBuf,
    dir: PathBuf,
    token: String,
    since: std::time::SystemTime,
    client: Option<Child>,
    /// Each stand-in seen so far, by its name.
    held: BTreeMap<&'static str, Held>,
}

impl Lab {
    /// A lab whose alias's ProxyCommand is the stand-in in this role.
    fn new(ssh: &Path, role: &str) -> Lab {
        let token = random_token();
        let dir = std::env::temp_dir().join(format!("agentspace-real-ssh-{token}"));
        fs::create_dir(&dir).expect("The test's folder is made");
        let lab = Lab {
            ssh: ssh.to_path_buf(),
            dir,
            token,
            since: std::time::SystemTime::now(),
            client: None,
            held: BTreeMap::new(),
        };
        // Quoted, so that a folder with spaces in its name works: for `sh` on Unix, and as Windows'
        // command lines are quoted there. A `%` is doubled, since ssh expands it.
        let program = STAND_IN.replace('%', "%%");
        let program = if cfg!(windows) {
            format!("\"{program}\"")
        } else {
            format!("'{}'", program.replace('\'', r"'\''"))
        };
        let file = |name: &str| lab.dir.join(name).to_string_lossy().replace('\\', "/");
        let config = format!(
            "Host {ALIAS}\n\
             \x20 HostName never-speaks.invalid\n\
             \x20 User nobody\n\
             \x20 ProxyCommand {program} {role} {token}\n\
             \x20 IdentityFile none\n\
             \x20 IdentityAgent none\n\
             \x20 UserKnownHostsFile \"{user}\"\n\
             \x20 GlobalKnownHostsFile \"{global}\"\n\
             \x20 BatchMode yes\n",
            token = lab.token,
            user = file("known_hosts"),
            global = file("global_known_hosts"),
        );
        fs::write(lab.dir.join("config"), config).expect("The test's configuration is written");
        lab
    }

    /// An ssh with the test's configuration, then these arguments and the alias.
    fn command(&self, args: &[String]) -> Command {
        let mut c = Command::new(&self.ssh);
        c.arg("-F")
            .arg(self.dir.join("config"))
            .args(args)
            .arg(ALIAS)
            .env(DIR, &self.dir)
            .env_remove("SSH_AUTH_SOCK")
            .stdin(Stdio::null());
        for home in ["HOME", "USERPROFILE", "LOCALAPPDATA", "APPDATA"] {
            c.env(home, &self.dir);
        }
        #[cfg(unix)]
        c.env("SHELL", "/bin/sh");
        #[cfg(windows)]
        {
            // As a holder is started: no window.
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            c.creation_flags(CREATE_NO_WINDOW);
        }
        c
    }

    /// Starts an ssh with these arguments. Its error output goes to a file, never a pipe, which a
    /// stand-in left behind would hold open.
    fn start(&mut self, args: &[String]) {
        let said = File::create(self.dir.join("ssh.err")).expect("The error file is made");
        let child = self
            .command(args)
            .stdout(Stdio::null())
            .stderr(said)
            .spawn()
            .expect("The system's ssh starts");
        self.client = Some(child);
    }

    /// The ssh's exit status, or `None` while it runs.
    fn exited(&mut self) -> Option<ExitStatus> {
        let client = self.client.as_mut().expect("An ssh was started");
        client.try_wait().expect("The ssh can be waited for")
    }

    /// Whether ssh says that it timed out.
    fn says_it_timed_out(&self) -> bool {
        fs::read(self.dir.join("ssh.err"))
            .is_ok_and(|said| String::from_utf8_lossy(&said).contains("timed out"))
    }

    /// The ID the stand-in of this name has written, or `None` before it has.
    fn written(&self, name: &str) -> Option<u32> {
        let text = fs::read_to_string(self.dir.join(format!("{name}.pid"))).ok()?;
        text.parse().ok()
    }

    /// Takes hold of each stand-in that has written its ID, while it runs.
    fn hold(&mut self) {
        for name in ["proxy", "deaf", "reader"] {
            if !self.held.contains_key(name)
                && let Some(pid) = self.written(name)
                && let Some(held) = Held::open(pid, &self.token, self.since)
            {
                self.held.insert(name, held);
            }
        }
    }

    /// Whether the stand-in of this name, which has written its ID, is still running. One that was
    /// never seen running had ended before it could be opened.
    fn runs(&self, name: &str) -> bool {
        self.held.get(name).is_some_and(Held::runs)
    }
}

impl Drop for Lab {
    /// Ends the ssh, then every stand-in, and removes the folder, at which a stand-in that has not
    /// written its ID ends itself.
    fn drop(&mut self) {
        if let Some(client) = self.client.as_mut() {
            let _ = client.kill();
            let _ = client.wait();
        }
        self.hold();
        self.held.values().for_each(Held::end);
        // On Windows the folder goes only once the processes that hold a file in it have ended.
        for _ in 0..100 {
            let gone = fs::remove_dir_all(&self.dir).is_ok() || !self.dir.exists();
            if gone && !self.held.values().any(Held::runs) {
                return;
            }
            sleep(Duration::from_millis(50));
        }
    }
}

/// Runs an ssh with a holder's own options, but this `ConnectTimeout`, until it ends itself.
fn end_by_connect_timeout(lab: &mut Lab, seconds: u64) {
    let options: Vec<String> = holder_options()
        .iter()
        .map(|o| match o.split_once('=') {
            Some(("ConnectTimeout", _)) => format!("ConnectTimeout={seconds}"),
            _ => o.clone(),
        })
        .collect();
    assert!(
        options.contains(&format!("ConnectTimeout={seconds}")),
        "The holder command has no ConnectTimeout"
    );
    let timeout = Duration::from_secs(seconds);
    let started = Instant::now();
    lab.start(&options);
    let status = loop {
        lab.hold();
        if let Some(status) = lab.exited() {
            break status;
        }
        assert!(
            started.elapsed() < timeout + LATE,
            "ConnectTimeout={seconds} did not end the ssh"
        );
        sleep(Duration::from_millis(20));
    };
    let took = started.elapsed();
    assert!(!status.success(), "The ssh ended with exit code 0");
    // Half a second is the slack for a clock that ssh reads in whole seconds.
    assert!(
        took + Duration::from_millis(500) >= timeout,
        "The ssh ended after {} ms, before its ConnectTimeout={seconds}, so not by it",
        took.as_millis()
    );
    say(&format!(
        "ConnectTimeout={seconds} ended the ssh after {} ms, with exit code {}. It says that it timed out: {}.",
        took.as_millis(),
        status.code().map_or("none".to_string(), |c| c.to_string()),
        if lab.says_it_timed_out() { "yes" } else { "no" },
    ));
}

/// The holder's own options end an ssh whose far end never speaks, and what that ssh leaves behind is
/// measured (D189, H5): the ProxyCommand, a child of it that never reads its input, and one that reads
/// its input until it ends.
///
/// Observed on Linux with OpenSSH 10.2: the ProxyCommand has ended, since ssh signals it; the child
/// that reads has ended, since its input ended with the ssh; and the child that never reads is still
/// running. Only the reading child's end is asserted, and only there. The ProxyCommand's is not, since a
/// caller that ignores SIGHUP, such as `nohup`, passes that on to it, and the other child's is what the
/// measurement is for.
#[test]
fn the_connect_timeout_ends_an_ssh_whose_far_end_never_speaks() {
    let Some(ssh) = system_ssh("the_connect_timeout_ends_an_ssh_whose_far_end_never_speaks") else {
        return;
    };
    // On a machine so loaded that the stand-ins did not all start within 3 seconds, the measurement
    // is made again with a longer timeout.
    for seconds in [3, 12] {
        let mut lab = Lab::new(&ssh, "proxy-with-children");
        end_by_connect_timeout(&mut lab, seconds);
        if ["proxy", "deaf", "reader"]
            .iter()
            .any(|name| lab.written(name).is_none())
        {
            say("Not every stand-in had started when the ssh ended itself.");
            continue;
        }
        let ended = Instant::now();
        while ended.elapsed() < Duration::from_secs(3)
            || (ended.elapsed() < Duration::from_secs(15)
                && (lab.runs("proxy") || lab.runs("reader")))
        {
            sleep(Duration::from_millis(100));
        }
        for (name, what) in [
            ("proxy", "The ProxyCommand"),
            ("deaf", "Its child that never reads its input"),
            ("reader", "Its child that reads its input until it ends"),
        ] {
            say(&format!(
                "Left by an ssh that ended itself, on {}, after {} seconds. {what}: {}.",
                std::env::consts::OS,
                ended.elapsed().as_secs(),
                if lab.runs(name) {
                    "Still running"
                } else {
                    "Ended"
                },
            ));
        }
        if cfg!(target_os = "linux") {
            assert!(!lab.runs("reader"), "The reading child outlived the ssh");
        }
        return;
    }
    panic!("The stand-ins never all started before the ssh ended itself");
}

/// Without `ConnectTimeout`, the keepalives every alias sets do not end that ssh: it still runs 10
/// seconds after its ProxyCommand's start, against a keepalive bound of about 2.
#[test]
fn the_keepalives_alone_never_end_an_ssh_whose_far_end_never_speaks() {
    let Some(ssh) = system_ssh("the_keepalives_alone_never_end_an_ssh_whose_far_end_never_speaks")
    else {
        return;
    };
    let mut lab = Lab::new(&ssh, "proxy");
    let options = [
        "-N",
        "-o",
        "ExitOnForwardFailure=yes",
        "-o",
        "ServerAliveInterval=1",
        "-o",
        "ServerAliveCountMax=1",
    ]
    .map(String::from);
    lab.start(&options);
    let started = Instant::now();
    while lab.written("proxy").is_none() {
        assert!(
            lab.exited().is_none(),
            "The ssh ended before its ProxyCommand started"
        );
        assert!(started.elapsed() < LATE, "The ProxyCommand never started");
        sleep(Duration::from_millis(20));
    }
    lab.hold();
    let speechless = Instant::now();
    while speechless.elapsed() < Duration::from_secs(10) {
        assert!(
            lab.exited().is_none(),
            "The ssh ended {} ms after its ProxyCommand's start",
            speechless.elapsed().as_millis()
        );
        sleep(Duration::from_millis(100));
    }
    assert!(lab.runs("proxy"), "The ProxyCommand ended");
    say(&format!(
        "With keepalives alone, the ssh still ran {} seconds after its ProxyCommand's start.",
        speechless.elapsed().as_secs()
    ));
}

/// The system's ssh reads the holder command's options as they are meant. `-G` prints what it read and
/// connects to nothing.
#[test]
fn ssh_reads_the_holder_commands_options_as_meant() {
    let Some(ssh) = system_ssh("ssh_reads_the_holder_commands_options_as_meant") else {
        return;
    };
    let lab = Lab::new(&ssh, "proxy");
    let read = |mut options: Vec<String>| {
        options.insert(0, "-G".to_string());
        let out = lab.command(&options).output().expect("ssh -G runs");
        assert!(out.status.success(), "ssh -G refuses the options");
        String::from_utf8_lossy(&out.stdout).to_lowercase()
    };
    let has = |text: &str, line: &str| text.lines().any(|l| l.trim_end() == line);

    let holder = read(holder_options());
    assert!(has(&holder, "connecttimeout 120"));
    assert!(has(&holder, "exitonforwardfailure yes"));
    // The test's own configuration was read, and it is not what sets either.
    assert!(has(&holder, "hostname never-speaks.invalid"));
    let bare = read(Vec::new());
    assert!(!has(&bare, "connecttimeout 120"));
    assert!(!has(&bare, "exitonforwardfailure yes"));
    assert!(lab.written("proxy").is_none(), "ssh -G connected");
}
