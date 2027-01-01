//! A provisioning run's set-up of a Linux host over two connections, and the end of its full run
//! (`src/setup.rs`, `src/archive.rs`; docs/operator.md, provision; D244 B3, #0647). `sync` and `bootstrap` take the
//! same way, and what is theirs is in `sync_and_bootstrap.rs`.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **They are here, and not in the library, because they start programs** (D162 R2, #0402).
//! - **No test reaches a host, AWS, `go` or a localswim checkout.** `ssh` and `go` are one stand-in program,
//!   which does what a case's plan says (`two_connections/stand_in.rs.txt`), and AWS is a value of this
//!   file's. Every file is in a throwaway folder.
//! - **The platform is the real `linux/arm64`**, so the archive and both remote commands are the real ones.
//! - **What makes the host's access stands in too**, since none can be made off Windows; so do the steps
//!   before the set-up. The runs of the whole command are in the files of `tests/` that are for Windows.
//! - The clock never waits, so the run's own pauses take no time. Only the waits for a pipe or a program are
//!   real.

#[path = "two_connections/stand_in.rs"]
mod stand_in;

use std::cell::{Cell, RefCell};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use agentspace_box::Clock;
use agentspace_hosts::{Fingerprint, Host, HostKey, HostState, Hosts, SetupCause};
use agentspace_operator_api::{
    Aws, AwsError, Call, CallerLine, Context, Failure, HostPlatform, Mode, Remote, Say,
};
use agentspace_platforms::LINUX_ARM64;
use agentspace_sync::Seams;
use serde_json::{Value, json};

/// A made-up instance ID, outside the identifier scan's pattern.
const ID: &str = "i-1234567890abcdef0";
const CA_LINE: &str = "ssh-ed25519 AAAAcakey";
const CLAUDE_MD: &[u8] = b"# Notes\r\n\xff\n";
const CLI: &str = "FAKE-LOCALSWIM";
/// AWS's calls of one start and wait: the instance's state, then its launch time.
const START_AND_WAIT: [&str; 2] = ["describe-instances"; 2];
/// The host's steps, in their order.
const STEPS: [&str; 5] = ["install", "patch", "bootstrap", "swap", "rules"];

/// What the run said, and when it said that the host was set up.
#[derive(Default)]
struct Lines(RefCell<Vec<String>>, Cell<Option<SystemTime>>);

impl Say for Lines {
    fn mode(&self) -> Mode {
        Mode::Person
    }
    fn progress(&self, person: &str, _: Option<CallerLine>) {
        if person.starts_with("Set up: ") {
            self.1.set(Some(SystemTime::now()));
        }
        self.0.borrow_mut().push(format!("progress: {person}"));
    }
    fn warning(&self, person: &str) {
        self.0.borrow_mut().push(format!("warning: {person}"));
    }
    fn detail(&self, _: &str) {}
}

/// A host that runs since long ago, which every start and wait finds ready with its two calls. It records each
/// call, which takes `takes` on the run's clock.
struct Running<'a> {
    calls: RefCell<Vec<String>>,
    clock: &'a Fast,
    takes: Duration,
}

impl Aws for Running<'_> {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        self.calls.borrow_mut().push(call.operation.to_string());
        self.clock.now.set(self.clock.now.get() + self.takes);
        assert!(
            agentspace_run::ready_instance().is_none(),
            "The instance MUST be forgotten before it is started and waited for"
        );
        match call.operation {
            "describe-instances" => Ok(json!({"Reservations": [{"Instances": [{
                "InstanceId": ID, "InstanceType": "c9g.xlarge",
                "State": {"Name": "running"}, "LaunchTime": "2020-01-01T00:00:00+00:00"
            }]}]})),
            _ => Err(AwsError::Failed("unexpected call".into())),
        }
    }
}

/// The run makes no other ssh and no scp.
struct NoRemote;

impl Remote for NoRemote {
    fn ssh(&self, _: &[&str], _: Option<&str>) -> Result<i32, Failure> {
        panic!("An ssh was made that is not the set-up's");
    }
    fn scp(&self, _: &[&str]) -> Result<i32, Failure> {
        panic!("An scp was made");
    }
}

/// A clock whose every second of sleep counts as `scale`. `jump` is a file, and how much later it is once
/// that file is there: time that passes while a connection is open.
struct Fast {
    now: Cell<Duration>,
    scale: u32,
    jump: Option<(PathBuf, Duration)>,
}

impl Clock for Fast {
    fn now(&self) -> Duration {
        let jump = self.jump.as_ref().filter(|(file, _)| file.exists());
        self.now.get() + jump.map_or(Duration::ZERO, |(_, by)| *by)
    }
    fn utc_now(&self) -> SystemTime {
        SystemTime::now()
    }
    fn sleep(&self, d: Duration) {
        self.now.set(self.now.get() + d * self.scale);
    }
}

/// One host to set up, in a throwaway folder.
struct Case {
    folder: tempfile::TempDir,
    has_go: bool,
    scale: u32,
    jump: Option<(PathBuf, Duration)>,
    /// How long each call of AWS's takes.
    aws_takes: Duration,
}

/// What a run came to.
struct Ended {
    /// The failure's message.
    failed: Option<String>,
    said: Vec<String>,
    aws: Vec<String>,
    pushed: Vec<String>,
    /// How often the host's access was made.
    signed: usize,
    took: Duration,
    set_up_at: Option<SystemTime>,
}

impl Case {
    /// A host whose localswim CLI is built, and is sent at once.
    fn new() -> Case {
        let case = Case {
            folder: stand_in::case_folder(),
            has_go: true,
            scale: 1,
            jump: None,
            aws_takes: Duration::ZERO,
        };
        assert!(
            std::env::var_os("AGENTSPACE_SSH_CMD").is_none(),
            "AGENTSPACE_SSH_CMD MUST NOT be set, or it names another ssh than the case's"
        );
        std::fs::create_dir_all(case.programs()).unwrap();
        std::fs::create_dir_all(case.checkout()).unwrap();
        stand_in::place(&case.programs().join("ssh.exe"));
        let end = std::env::consts::EXE_SUFFIX;
        stand_in::place(&case.programs().join(format!("go{end}")));
        stand_in::place(&case.programs().join(format!("holder{end}")));
        let ca = case.home().join(".agentspace").join("ca");
        std::fs::create_dir_all(&ca).unwrap();
        // As another tool can leave it: the host MUST be sent neither the comment nor the line end.
        std::fs::write(
            ca.join("agentspace_ca.pub"),
            format!("{CA_LINE} a comment\r\n"),
        )
        .unwrap();
        let claude = case.home().join(".claude");
        std::fs::create_dir_all(&claude).unwrap();
        std::fs::write(claude.join("CLAUDE.md"), CLAUDE_MD).unwrap();
        let held = agentspace_hosts::lock(&case.home()).unwrap();
        let hosts = Hosts {
            hosts: vec![Host::new(&key(), HostState::Creating)],
        };
        agentspace_hosts::write(&case.home(), &hosts, &held).unwrap();
        std::fs::create_dir_all(agentspace_hosts::host_dir_keyed(&case.home(), &key())).unwrap();
        case.plan("go", &[&format!("build {CLI}")]);
        case.plan("localswim", &["read", "exit 0"]);
        case
    }

    /// [`Case::new`] on a laptop with no `go`, so that only the first connection is made.
    fn with_no_go() -> Case {
        Case {
            has_go: false,
            ..Case::new()
        }
    }

    fn home(&self) -> PathBuf {
        self.folder.path().join("home")
    }

    fn checkout(&self) -> PathBuf {
        self.folder.path().join("localswim")
    }

    /// Where the stand-ins are, and each call's plan and record.
    fn programs(&self) -> PathBuf {
        let root = self.folder.path().join("root");
        root.join("System32").join("OpenSSH")
    }

    /// What the program of `name`, `<kind>` or `<kind>-<n>`, does.
    fn plan(&self, name: &str, acts: &[&str]) {
        std::fs::write(
            self.programs().join(format!("{name}.plan")),
            acts.join("\n"),
        )
        .unwrap();
    }

    /// How many calls of `kind` were made.
    fn calls(&self, kind: &str) -> usize {
        (1..)
            .take_while(|n| self.programs().join(format!("{kind}-{n}.call")).exists())
            .count()
    }

    /// What the call `name` was given: whether the two variables were set, then its arguments.
    fn call(&self, name: &str) -> Vec<String> {
        let text = std::fs::read_to_string(self.programs().join(format!("{name}.call"))).unwrap();
        text.lines().map(str::to_string).collect()
    }

    fn stdin(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.programs().join(format!("{name}.stdin"))).unwrap()
    }

    fn run(&self) -> Ended {
        let ctx = Context {
            home: self.home(),
            local_app_data: None,
            system_root: self.folder.path().join("root"),
            nested: false,
        };
        let clock = Fast {
            now: Cell::default(),
            scale: self.scale,
            jump: self.jump.clone(),
        };
        let say = Lines::default();
        let aws = Running {
            calls: RefCell::default(),
            clock: &clock,
            takes: self.aws_takes,
        };
        let (pushed, signed) = (RefCell::new(Vec::new()), Cell::new(0));
        let go = self
            .programs()
            .join(format!("go{}", std::env::consts::EXE_SUFFIX));
        let seams = Seams {
            clock: &clock,
            ca_check: &|_, _| panic!("The CA is checked by the caller's own step"),
            find_go: &|| self.has_go.then(|| go.clone()),
            localswim_checkout: self.checkout(),
            push: &|_, _, id, alias, host| {
                let given = if id == ID { "its instance" } else { "another" };
                let after = self.log().pop().unwrap_or_default();
                let step = after.split(" seconds=").next().unwrap_or_default();
                pushed
                    .borrow_mut()
                    .push(format!("{given} {alias} {host} after {step}"));
            },
            folder: Default::default(),
            ssh_dir: None,
            operator_dir: None,
            find_git: &|| None,
            read_output: &|_| None,
            operator_hash: &|| Err("No operator in this test.".to_string()),
        };
        let sign = || {
            signed.set(signed.get() + 1);
            Ok(())
        };
        let from = Instant::now();
        let ended = agentspace_sync::set_up_and_finish(
            &ctx,
            &key(),
            &LINUX_ARM64,
            ID,
            &print(),
            &say,
            &aws,
            &NoRemote,
            &seams,
            &sign,
        );
        let took = from.elapsed();
        seams.folder.remove();
        Ended {
            failed: ended.err().map(|f| f.message),
            said: say.0.into_inner(),
            aws: aws.calls.into_inner(),
            pushed: pushed.into_inner(),
            signed: signed.get(),
            took,
            set_up_at: say.1.get(),
        }
    }

    /// Whether no program holds the file `name` that a plan's `lock` act locked.
    fn is_let_go(&self, name: &str) -> bool {
        let file = std::fs::File::open(self.programs().join(name)).unwrap();
        file.try_lock().is_ok()
    }

    /// The run's log without its times. The localswim part's place among the others is not certain, so it is
    /// taken out, and [`Case::localswim_part`] looks at it.
    fn log(&self) -> Vec<String> {
        let mut lines = self.whole_log();
        lines.retain(|l| !l.starts_with("setup part name=localswim "));
        lines
    }

    fn whole_log(&self) -> Vec<String> {
        let path = agentspace_hosts::host_log_path_keyed(&self.home(), &key());
        let text = std::fs::read_to_string(path).unwrap_or_default();
        text.lines()
            .map(|l| said(l.split_once(' ').unwrap().1))
            .collect()
    }

    /// Whether the log has the one line of the localswim part, after `setup begun` and before `setup done`.
    fn localswim_part(&self) -> bool {
        let lines = self.whole_log();
        let is_part = |l: &String| l.starts_with("setup part name=localswim seconds=");
        let at = lines.iter().position(is_part);
        let begun = lines.iter().position(|l| l == "setup begun");
        let done = lines.iter().position(|l| l.starts_with("setup done"));
        assert!(
            lines.iter().filter(|l| is_part(l)).count() <= 1,
            "{lines:?}"
        );
        at.is_some_and(|at| begun < Some(at) && done.is_none_or(|done| at < done))
    }

    fn record(&self) -> Host {
        let hosts = agentspace_hosts::read(&self.home()).unwrap();
        hosts.hosts[0].clone()
    }

    fn cause(&self) -> Option<SetupCause> {
        agentspace_hosts::read_run_note(&self.home(), &key()).map(|n| n.cause)
    }

    /// Checks a run that set its host up: recorded `ready`, with its fingerprint, and no note.
    fn assert_set_up(&self, ended: &Ended) {
        assert_eq!(ended.failed, None);
        let record = self.record();
        assert!(record.state == HostState::Ready);
        assert!(
            record.fingerprint == Some(print()),
            "The fingerprint is recorded"
        );
        assert!(record.full_run_at.is_some() && record.full_run_at == record.last_success_at);
        assert_eq!(self.cause(), None);
        assert!(!ended.pushed.is_empty(), "The tokens are pushed");
        if self
            .log()
            .iter()
            .any(|l| l.starts_with("setup part name=patch "))
        {
            self.assert_pushed(ended);
        }
    }

    /// Checks a run that failed with `message`, which is its log's last line too, and left `cause`.
    fn assert_failed(&self, ended: &Ended, message: &str, cause: SetupCause) {
        assert_eq!(ended.failed.as_deref(), Some(message));
        let reason = message.strip_prefix("agentspace: ").unwrap();
        let last = self.whole_log().pop().unwrap();
        assert_eq!(last, format!("setup failed reason={reason}"));
        assert_eq!(self.cause(), Some(cause));
        let record = self.record();
        assert!(record.state == HostState::Failed);
        assert!(record.fingerprint.is_none(), "No fingerprint is recorded");
        assert!(record.full_run_at.is_none() && record.last_success_at.is_none());
        self.assert_pushed(ended);
    }

    /// Checks that the tokens were pushed once for each run of the host's script whose patch run was over, and
    /// right then, so beside its bootstrap.
    fn assert_pushed(&self, ended: &Ended) {
        let patched = "setup part name=patch ";
        let log = self.log();
        let runs = log.iter().filter(|l| l.starts_with(patched)).count();
        let push = format!(
            "its instance agentspace-host.demo demo after {}",
            patched.trim()
        );
        assert_eq!(ended.pushed, vec![push; runs]);
    }
}

/// A line of the log without the seconds that its writer ends each `done` line with, once and at its end. A
/// `setup part` line keeps the host's own.
fn said(line: &str) -> String {
    let (step, outcome) = line.split_once(' ').unwrap();
    if !outcome.starts_with("done") {
        return line.to_string();
    }
    let (rest, seconds) = outcome.rsplit_once(" seconds=").unwrap();
    assert!(seconds.parse::<u64>().is_ok(), "{line}");
    assert!(!rest.contains("seconds="), "They are said once: {line}");
    format!("{step} {rest}")
}

fn key() -> HostKey {
    HostKey::linux_arm64("demo")
}

fn print() -> Fingerprint {
    Fingerprint {
        system: "1".repeat(64),
        ca: format!("SHA256:{}", "B".repeat(43)),
        claude_md: "absent".to_string(),
        localswim: "absent".to_string(),
        operator: "2".repeat(64),
    }
}

/// The acts of a whole good run of the host's script, number `run`. Its nth step takes n seconds.
fn good(run: u32) -> Vec<String> {
    let mut acts = vec!["read".to_string(), format!("line begun {run}")];
    for (n, step) in STEPS.iter().enumerate() {
        acts.push(format!("line step {step}"));
        acts.push(format!("line done {step} {}", n + 1));
    }
    acts.extend(["line finished 15".to_string(), "exit 0".to_string()]);
    acts
}

/// [`good`]'s acts up to the start of the step `last`, then `end`.
fn until(run: u32, last: &str, end: &[&str]) -> Vec<String> {
    let mut acts = good(run);
    let start = format!("line step {last}");
    let at = acts.iter().position(|a| *a == start).unwrap();
    acts.truncate(at + 1);
    acts.extend(end.iter().map(|a| a.to_string()));
    acts
}

fn strs(acts: &[String]) -> Vec<&str> {
    acts.iter().map(String::as_str).collect()
}

/// The log's `setup part` lines of [`good`]'s steps from `from` to `to`, not itself.
fn parts(from: usize, to: usize) -> Vec<String> {
    (from..to)
        .map(|n| format!("setup part name={} seconds={}", STEPS[n], n + 1))
        .collect()
}

/// The log of a good run, with `inside` between its first line and its last.
fn good_log(inside: Vec<String>) -> Vec<String> {
    let mut lines = vec!["setup begun".to_string()];
    lines.extend(inside);
    lines.extend(["setup done", "record done", "place done placed=0"].map(str::to_string));
    lines
}

/// The message of a set-up that failed at `step`, one of the script's own.
fn failed_at(step: &str, why: &str) -> String {
    failed_before(step, why) + " Its output is in /run/agentspace-setup/output on the host."
}

/// The message of one that failed at `step` before the script had any output.
fn failed_before(step: &str, why: &str) -> String {
    format!("agentspace: The set-up of the host failed at its step '{step}': {why}.")
}

fn lost(how: &str, step: &str) -> String {
    format!("setup lost reason=The connection {how}, at the step '{step}'; the run connects again.")
}

/// The home's `known_hosts` with another host's line alone, and an `ssh-keygen` beside the case's ssh.
fn with_known_hosts(case: &Case) {
    let file = agentspace_hosts::known_hosts_path(&case.home());
    std::fs::write(file, "agentspace-host.other ssh-ed25519 AAAA\n").unwrap();
    stand_in::place(&case.programs().join("ssh-keygen.exe"));
    case.plan("other", &["exit 0"]);
}

/// What `ssh-keygen -F` prints of the host's line.
const FOUND: &str =
    "raw # Host agentspace-host.demo found: line 2 \\x0aagentspace-host.demo ssh-ed25519 AAAA\\x0a";

/// An ssh that could not write to `known_hosts` connects all the same (D252 A11, #0682). So the run looks once the
/// host is set up, and connects once more, with no proof of life and starting no host, before the record is `ready`.
#[test]
fn a_host_whose_key_ssh_did_not_add_is_connected_to_once_more_before_it_is_ready() {
    let case = Case::with_no_go();
    with_known_hosts(&case);
    case.plan("setup", &strs(&good(1)));
    case.plan("keygen-1", &["exit 1"]);
    case.plan("keygen", &[FOUND, "exit 0"]);
    case.assert_set_up(&case.run());
    assert_eq!((case.calls("keygen"), case.calls("other")), (2, 1));
    let look = case.call("keygen-1");
    assert_eq!(look[2..5], ["-F", "agentspace-host.demo", "-f"]);
    let want = [
        "set",
        "set",
        "-o",
        "ClearAllForwardings=yes",
        "-o",
        "ConnectTimeout=120",
        "-o",
        "SetEnv=AGENTSPACE_NO_PROOF=1",
        "agentspace-host.demo",
        "exit 0",
    ];
    assert_eq!(case.call("other-1"), want);
    let no_start = |name: &str| {
        std::fs::read_to_string(case.programs().join(format!("{name}.no-start"))).unwrap()
    };
    assert_eq!(no_start("other-1"), "set");
    assert_eq!(no_start("setup-1"), "unset");
}

#[test]
fn a_host_whose_key_is_there_is_looked_at_once_and_one_whose_key_never_comes_is_not_ready() {
    let case = Case::with_no_go();
    with_known_hosts(&case);
    case.plan("setup", &strs(&good(1)));
    case.plan("keygen", &[FOUND, "exit 0"]);
    case.assert_set_up(&case.run());
    assert_eq!((case.calls("keygen"), case.calls("other")), (1, 0));

    let case = Case::with_no_go();
    with_known_hosts(&case);
    case.plan("setup", &strs(&good(1)));
    case.plan("keygen", &["exit 1"]);
    let ended = case.run();
    let file = agentspace_hosts::known_hosts_path(&case.home());
    let message = format!(
        "agentspace: The key of host 'demo' could not be added to {}, so its leases could not reach it: ssh did not add it in 5 more connections.",
        file.display()
    );
    case.assert_failed(&ended, &message, SetupCause::Bootstrap);
    assert_eq!((case.calls("keygen"), case.calls("other")), (6, 5));
}

fn gunzip(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(bytes)
        .read_to_end(&mut out)
        .unwrap();
    out
}

/// Each connection is over the host's alias, is given the instance, and is given what it is for. (plants l01, l02,
/// l15)
#[test]
fn a_host_is_set_up_over_two_connections_that_are_open_at_once() {
    let case = Case::new();
    // Each connection waits for the other's start, so neither can come after the other's end.
    let mut acts = good(1);
    acts.insert(1, "await localswim-1.call".to_string());
    case.plan("setup", &strs(&acts));
    case.plan("localswim", &["await setup-1.call", "read", "exit 0"]);
    let ended = case.run();
    case.assert_set_up(&ended);
    assert_eq!(case.log(), good_log(parts(0, 5)));
    assert!(case.localswim_part(), "{:?}", case.whole_log());
    assert_eq!((case.calls("setup"), case.calls("localswim")), (1, 1));
    assert_eq!(ended.signed, 1);
    assert!(ended.aws.is_empty(), "{:?}", ended.aws);

    let setup = LINUX_ARM64.host_setup("abcdefghij").unwrap();
    for (name, command) in [
        ("setup-1", &setup.run_command),
        ("localswim-1", &setup.localswim_command),
    ] {
        let want = [
            "set",
            "set",
            "-o",
            "ClearAllForwardings=yes",
            "-o",
            "ConnectTimeout=120",
            "agentspace-host.demo",
            command,
        ];
        assert_eq!(case.call(name), want, "{name}");
    }
    assert_eq!(gunzip(&case.stdin("localswim-1")), CLI.as_bytes());
    // The build is stripped, and is given the instance as each program of the run is.
    let go = case.call("go-1");
    assert_eq!(
        go[..5],
        ["set", "set", "build", "-trimpath", "-ldflags=-s -w"]
    );

    // A bare test program's own lines are not told apart here; each step is told once.
    let told = ended
        .said
        .iter()
        .filter(|l| l.starts_with("progress: Setting the host up: "));
    assert_eq!(told.count(), STEPS.len());
}

/// The archive that reaches the host, unpacked by the system's own programs, holds what its manifest says.
#[cfg(target_os = "linux")]
#[test]
fn the_systems_tar_unpacks_the_archive_and_its_hashes_are_right() {
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Command, Stdio};

    let case = Case::with_no_go();
    case.plan("setup", &strs(&good(1)));
    case.assert_set_up(&case.run());
    let out = case.folder.path().join("unpacked");
    std::fs::create_dir(&out).unwrap();
    let archive = case.programs().join("setup-1.stdin");
    let tar = Command::new("/usr/bin/tar")
        .args(["-xzpf".as_ref(), archive.as_os_str()])
        .current_dir(&out)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(tar.status.success());
    assert!(tar.stderr.is_empty(), "tar warns of nothing");
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["format"], 1);
    let entries = manifest["entries"].as_array().unwrap();
    let files = LINUX_ARM64.sync_plan().unwrap().files;
    // The steps, setup.sh, bootstrap.sh, the CA's line and CLAUDE.md.
    assert_eq!(entries.len(), files.len() + 5);
    let list: String = entries
        .iter()
        .map(|e| {
            format!(
                "{}  {}\n",
                e["sha256"].as_str().unwrap(),
                e["path"].as_str().unwrap()
            )
        })
        .collect();
    std::fs::write(out.join("sums"), list).unwrap();
    let sums = Command::new("/usr/bin/sha256sum")
        .args(["--check", "--strict", "--quiet", "sums"])
        .current_dir(&out)
        .stdin(Stdio::null())
        .status()
        .unwrap();
    assert!(sums.success());
    let read = |name: &str| std::fs::read(out.join(name)).unwrap();
    assert_eq!(
        read("system/agentspace_ca.pub"),
        format!("{CA_LINE}\n").as_bytes()
    );
    assert_eq!(read("CLAUDE.md"), CLAUDE_MD);
    assert_eq!(read("steps"), format!("{}\n", STEPS.join(" ")).as_bytes());
    for (name, bytes) in files {
        assert!(read(&format!("system/{name}")) == *bytes, "{name}");
    }
    let mode = std::fs::metadata(out.join("setup.sh"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

/// Each step's failure ends the run with the step's name and the host's reason; the bootstrap's alone leaves
/// the cause `bootstrap`. Nothing after it is awaited, and no other connection is made. (plant l03)
#[test]
fn a_failed_step_fails_the_run_with_its_name_and_its_cause() {
    for (n, step) in STEPS.iter().enumerate() {
        let case = Case::with_no_go();
        let failed = format!("line failed {step} 7 it ended with exit code 100");
        case.plan("setup", &strs(&until(3, step, &[&failed, "exit 1"])));
        let ended = case.run();
        let cause = match *step {
            "bootstrap" => SetupCause::Bootstrap,
            _ => SetupCause::Sync,
        };
        case.assert_failed(
            &ended,
            &failed_at(step, "it ended with exit code 100"),
            cause,
        );
        let mut want = vec!["setup begun".to_string()];
        want.extend(parts(0, n));
        assert_eq!(case.log()[..=n], want);
        assert_eq!((case.log().len(), case.calls("setup")), (n + 2, 1));
    }
}

/// A disk-full refusal before the unit begins wins even if the second upload also fails.
#[test]
fn full_boot_disk_reaches_the_run_note_before_or_during_setup() {
    for step in ["unpack", "bootstrap"] {
        let case = Case::new();
        let why = "the boot disk is full (0 MiB free for the login user)";
        let line = format!("line failed {step} 0 disk-full 0");
        let message = if step == "unpack" {
            case.plan("setup", &["read", &line, "exit 1"]);
            failed_before(step, why)
        } else {
            case.plan("setup", &strs(&until(1, step, &[&line, "exit 1"])));
            failed_at(step, why)
        };
        case.plan("localswim", &["read", "exit 3"]);
        case.assert_failed(&case.run(), &message, SetupCause::DiskFull { free_mib: 0 });
        assert_eq!(case.calls("setup"), 1);
    }
}

/// The host's refusal of the archive comes before any `begun`, and before the host has any output. (plant l32)
#[test]
fn an_archive_the_host_refuses_fails_the_run() {
    let case = Case::with_no_go();
    let refusal = "line failed unpack 0 the SHA-256 of setup.sh is not the one in the manifest";
    case.plan("setup", &["read", refusal, "exit 1"]);
    let ended = case.run();
    let why = "the SHA-256 of setup.sh is not the one in the manifest";
    case.assert_failed(&ended, &failed_before("unpack", why), SetupCause::Sync);
    assert_eq!(case.calls("setup"), 1);
}

/// Only the last line counts: a good run whose ssh ends badly is a good run, and one that exits 0 without
/// `finished` is lost. (plant l04)
#[test]
fn only_finished_sets_a_host_up_whatever_the_exit_code() {
    let case = Case::with_no_go();
    let mut acts = good(1);
    acts.pop();
    acts.push("exit 255".to_string());
    case.plan("setup", &strs(&acts));
    case.assert_set_up(&case.run());
    assert_eq!(case.calls("setup"), 1);

    let case = Case::with_no_go();
    case.plan(
        "setup-1",
        &strs(&until(1, "rules", &["line done rules 5", "exit 0"])),
    );
    case.plan("setup-2", &strs(&good(2)));
    case.assert_set_up(&case.run());
    let mut inside = parts(0, 5);
    inside.push(lost("ended with exit code 0", "rules"));
    inside.extend(parts(0, 5));
    assert_eq!(case.log(), good_log(inside));
}

/// A connection lost at each point is made again with the whole archive and a new certificate. A run of the
/// script that is met again is read on from where it was. (plants l05, l14, l20)
#[test]
fn a_lost_connection_is_made_again_and_no_line_is_acted_on_twice() {
    // Before the script began: nothing was read, so the host is started and waited for, and the second run is
    // all there is.
    let case = Case::with_no_go();
    case.plan("setup-1", &["read", "exit 255"]);
    case.plan("setup-2", &strs(&good(9)));
    let ended = case.run();
    case.assert_set_up(&ended);
    let mut inside = vec![lost("ended with exit code 255", "connect")];
    inside.extend(parts(0, 5));
    assert_eq!(case.log(), good_log(inside));
    let same = case.stdin("setup-1") == case.stdin("setup-2");
    assert!(same, "The second connection is given the same bytes");
    assert_eq!(ended.signed, 2);
    assert_eq!(ended.aws, START_AND_WAIT);
    assert_eq!(
        case.call("setup-2")[0],
        "set",
        "The instance is noted again"
    );

    // In the middle of the patch step, whose run the second connection finds still under way.
    let case = Case::with_no_go();
    case.plan(
        "setup-1",
        &strs(&until(
            9,
            "patch",
            &["raw agentspace-setup: done pat", "exit 255"],
        )),
    );
    let mut again = good(9);
    again.insert(4, "line warning Late".to_string());
    case.plan("setup-2", &strs(&again));
    let ended = case.run();
    // The warning is where the first connection's `step patch` was, so it is passed over, and what comes
    // after it is one line on.
    assert_eq!(ended.failed, None);
    let mut inside = parts(0, 1);
    inside.push(lost("ended with exit code 255", "patch"));
    inside.extend(parts(1, 5));
    assert_eq!(case.log(), good_log(inside));
}

/// A connection that gave a line is made again at once, whatever that line was, with the instance still noted
/// and no call of AWS's. One that gave none is made again only after a start and wait, so a host that restarts
/// for its patch run is waited for from the second loss on. (plants l23, l24, l31, l34)
#[test]
fn only_a_connection_that_gave_no_line_is_made_again_after_a_start_and_wait() {
    let case = Case::with_no_go();
    case.plan("setup-1", &strs(&until(9, "patch", &["exit 255"])));
    case.plan("setup-2", &strs(&good(9)));
    let ended = case.run();
    case.assert_set_up(&ended);
    assert!(ended.aws.is_empty(), "{:?}", ended.aws);
    assert_eq!(ended.signed, 2);
    assert_eq!(case.call("setup-2")[0], "set", "The instance stays noted");

    let case = Case::with_no_go();
    case.plan("setup-1", &strs(&until(1, "patch", &["exit 255"])));
    case.plan("setup-2", &["exit 255"]);
    case.plan("setup-3", &strs(&good(2)));
    let ended = case.run();
    case.assert_set_up(&ended);
    assert_eq!(ended.aws, START_AND_WAIT);
    assert_eq!(ended.signed, 3);
    let mut inside = parts(0, 1);
    inside.extend(vec![lost("ended with exit code 255", "patch"); 2]);
    inside.extend(parts(0, 5));
    assert_eq!(case.log(), good_log(inside));
}

/// Lines that a connection gives before any `begun` are of no run, so none of the run before it is passed over
/// for them. (plant l29)
#[test]
fn a_line_before_any_begun_is_not_counted_to_the_run_before() {
    let case = Case::with_no_go();
    case.plan(
        "setup-1",
        &strs(&until(1, "install", &["line done install 1", "exit 255"])),
    );
    case.plan(
        "setup-2",
        &["read", "line warning One", "line warning Two", "exit 255"],
    );
    case.plan("setup-3", &strs(&good(1)));
    case.assert_set_up(&case.run());
    let mut inside = parts(0, 1);
    inside.push(lost("ended with exit code 255", "install"));
    inside.extend(["One", "Two"].map(|text| format!("setup warning reason={text}")));
    inside.push(lost("ended with exit code 255", "install"));
    inside.extend(parts(1, 5));
    assert_eq!(case.log(), good_log(inside));
}

/// A run of another number is another run, as after a restart: all of its lines count. The host's own `lost`
/// is a lost connection. (plant l21)
#[test]
fn a_new_run_of_the_script_is_read_from_its_start() {
    let case = Case::with_no_go();
    case.plan(
        "setup-1",
        &strs(&until(
            1,
            "patch",
            &["line patch-failed", "line lost", "exit 4"],
        )),
    );
    case.plan("setup-2", &strs(&good(2)));
    let ended = case.run();
    case.assert_set_up(&ended);
    let mut inside = parts(0, 1);
    inside.push(lost(
        "said that the set-up had stopped before its end",
        "patch",
    ));
    inside.extend(parts(0, 5));
    // The new run's patch run was good, so the last line says nothing of the old one's.
    assert_eq!(case.log(), good_log(inside));
}

/// Steps that overlap, as they do on Windows: a run lost in the middle of several names each, and the cause it
/// leaves is of all of them. (plants sy01, sy03)
#[test]
fn a_run_lost_in_several_steps_names_them_all() {
    let case = Case::with_no_go();
    let open = [
        "line step rules",
        "line done rules 1",
        "line step swap",
        "exit 255",
    ];
    case.plan("setup", &strs(&until(1, "bootstrap", &open)));
    let ended = case.run();
    let message = "agentspace: The set-up of the host failed at its steps 'bootstrap' and 'swap': its connection was lost 4 times, and the last one ended with exit code 255. Its output is in /run/agentspace-setup/output on the host.";
    case.assert_failed(&ended, message, SetupCause::Sync);
    let reason = "setup lost reason=The connection ended with exit code 255, at the steps 'bootstrap' and 'swap'; the run connects again.";
    assert_eq!(case.log().iter().filter(|l| *l == reason).count(), 3);
}

/// The fourth lost connection that gave a line is the last. (plant l07)
#[test]
fn four_lost_connections_fail_the_run_at_the_step_they_were_in() {
    let case = Case::with_no_go();
    case.plan("setup", &strs(&until(1, "bootstrap", &["exit 255"])));
    let ended = case.run();
    let why = "its connection was lost 4 times, and the last one ended with exit code 255";
    case.assert_failed(&ended, &failed_at("bootstrap", why), SetupCause::Bootstrap);
    assert_eq!(case.calls("setup"), 4);
    let mut want = vec!["setup begun".to_string()];
    want.extend(parts(0, 2));
    want.extend(vec![lost("ended with exit code 255", "bootstrap"); 3]);
    assert_eq!(case.log()[..6], want);
}

/// A connection that gave a line counts though no run had begun, as one does whose unit ends before its first
/// line. A fifth connection would set the host up. (plant l25)
#[test]
fn a_connection_lost_before_any_begun_counts_when_it_gave_a_line() {
    let said_lost = "said that the set-up had stopped before its end";
    for (line, code, how) in [
        ("lost", 4, said_lost),
        ("news", 255, "ended with exit code 255"),
    ] {
        let case = Case::with_no_go();
        case.plan("setup", &strs(&good(1)));
        for n in 1..=4 {
            let acts = [
                "read".to_string(),
                format!("line {line}"),
                format!("exit {code}"),
            ];
            case.plan(&format!("setup-{n}"), &strs(&acts));
        }
        let ended = case.run();
        let why = format!("its connection was lost 4 times, and the last one {how}");
        case.assert_failed(&ended, &failed_before("connect", &why), SetupCause::Sync);
        assert_eq!(case.calls("setup"), 4);
    }
}

/// A host that does not answer is tried for 10 minutes, however often that is. The time a connection was open
/// and silent is not counted, as in a long patch run that ends in a restart. The two connections that `sync` and
/// `bootstrap` give such a host are not a provisioning run's. (plants l08, l38)
#[test]
fn a_host_that_says_nothing_is_given_up_after_ten_minutes_from_the_loss() {
    let mut case = Case::with_no_go();
    // Each pause of 5 seconds counts as two minutes.
    case.scale = 24;
    case.plan("setup", &["exit 255"]);
    let ended = case.run();
    let why =
        "the host said nothing for 10 minutes, and the last connection ended with exit code 255";
    case.assert_failed(&ended, &failed_before("connect", why), SetupCause::Sync);
    assert_eq!(case.calls("setup"), 6);

    let mut case = Case::with_no_go();
    case.jump = Some((
        case.programs().join("patched"),
        Duration::from_secs(25 * 60),
    ));
    case.plan(
        "setup-1",
        &strs(&until(1, "patch", &["touch patched", "exit 255"])),
    );
    case.plan("setup-2", &strs(&good(2)));
    case.assert_set_up(&case.run());
}

/// A host that waits for another archive's run says so, and that wait is of no 10 minutes: the first loss was 25
/// minutes ago when this one's connection ends. (plant l37)
#[test]
fn a_connection_that_waits_behind_another_run_was_heard() {
    let mut case = Case::with_no_go();
    case.jump = Some((case.programs().join("waited"), Duration::from_secs(25 * 60)));
    case.plan("setup-1", &["exit 255"]);
    case.plan(
        "setup-2",
        &["read", "line waiting", "touch waited", "exit 255"],
    );
    case.plan("setup-3", &strs(&good(1)));
    let ended = case.run();
    case.assert_set_up(&ended);
    assert_eq!(case.calls("setup"), 3);
    // After the first loss alone: the host of the second was there a moment ago.
    assert_eq!(ended.aws.len(), START_AND_WAIT.len());
}

/// The 10 minutes start again once a connection gave a line: here 8 minutes come before one and 6 after it.
/// (plant l27)
#[test]
fn a_connection_that_gave_a_line_starts_the_ten_minutes_again() {
    let mut case = Case::with_no_go();
    // Each pause of 5 seconds counts as two minutes.
    case.scale = 24;
    case.plan("setup", &["exit 255"]);
    case.plan("setup-5", &strs(&until(1, "patch", &["exit 255"])));
    case.plan("setup-9", &strs(&good(2)));
    case.assert_set_up(&case.run());
    assert_eq!(case.calls("setup"), 9);
}

/// A start and wait that ended well is not of the 10 minutes, however long it took. (plant l26)
#[test]
fn a_start_and_wait_does_not_count_towards_the_ten_minutes() {
    let mut case = Case::with_no_go();
    case.aws_takes = Duration::from_secs(6 * 60);
    case.plan("setup", &["exit 255"]);
    case.plan("setup-4", &strs(&good(1)));
    let ended = case.run();
    case.assert_set_up(&ended);
    assert_eq!(ended.aws.len(), 3 * START_AND_WAIT.len());
}

/// The localswim CLI's own failures. The set-up is ended first, and the host is not recorded. (plant l09)
#[test]
fn a_localswim_cli_that_is_not_installed_fails_the_run_after_the_set_up() {
    const INSTALL: &str = "agentspace: Installing the localswim CLI failed.";
    const BUILD: &str = "agentspace: Building the localswim CLI failed.";
    for (plan, act, message) in [("localswim", "exit 3", INSTALL), ("go", "exit 3", BUILD)] {
        let case = Case::new();
        case.plan("setup", &strs(&good(1)));
        case.plan(plan, &[act]);
        let ended = case.run();
        case.assert_failed(&ended, message, SetupCause::Sync);
        assert_eq!(case.calls("localswim"), usize::from(plan == "localswim"));
        let mut want = vec!["setup begun".to_string()];
        want.extend(parts(0, 5));
        assert_eq!(case.whole_log()[..6], want);
        assert!(!case.localswim_part());
    }
}

/// A localswim connection that was lost is made again once the host is set up, three times at most, each time with
/// a new certificate. (plants l10, l28)
#[test]
fn a_lost_localswim_connection_is_made_again_three_times() {
    let case = Case::new();
    let mut acts = good(1);
    acts.insert(1, "await localswim-1.call".to_string());
    case.plan("setup", &strs(&acts));
    case.plan("localswim-1", &["read", "exit 255"]);
    let ended = case.run();
    case.assert_set_up(&ended);
    assert!(case.localswim_part());
    assert_eq!((case.calls("go"), case.calls("localswim")), (1, 2));
    assert_eq!(ended.signed, 2);
    assert!(ended.aws.is_empty(), "The first new try is made at once");
    let same = case.stdin("localswim-1") == case.stdin("localswim-2");
    assert!(same, "The second connection is given the same bytes");
    // The part is in place only after the host's own last step.
    let whole = case.whole_log();
    assert!(
        whole[whole.len() - 4].starts_with("setup part name=localswim "),
        "{whole:?}"
    );

    // An ssh whose host restarts can end with another code than its own 255, as 1 on a real host. (plant l40)
    let case = Case::new();
    case.plan("setup", &strs(&good(1)));
    case.plan("localswim-1", &["exit 1"]);
    case.assert_set_up(&case.run());
    assert_eq!(case.calls("localswim"), 2);

    let case = Case::new();
    case.plan("setup", &strs(&good(1)));
    case.plan("localswim", &["exit 255"]);
    let ended = case.run();
    let message = "agentspace: Installing the localswim CLI failed.";
    case.assert_failed(&ended, message, SetupCause::Sync);
    assert_eq!((case.calls("localswim"), ended.signed), (4, 4));
    // A host that restarts as its set-up ends is away for longer than the tries take. (plant l39)
    assert_eq!(ended.aws, START_AND_WAIT.repeat(2));
}

/// A laptop with no Go sets the host up without the CLI, which counts as a whole set-up.
#[test]
fn a_laptop_with_no_go_makes_one_connection() {
    let case = Case::with_no_go();
    case.plan("setup", &strs(&good(1)));
    let ended = case.run();
    case.assert_set_up(&ended);
    assert_eq!((case.calls("go"), case.calls("localswim")), (0, 0));
    assert!(!case.localswim_part());
    let skipped = "progress: Skipping the localswim CLI: Go or C:\\Projects\\localswim is missing on the laptop.";
    assert!(ended.said.iter().any(|l| l == skipped));
}

/// The host's warnings are one line each, before the last one, whatever their bytes are. Neither a line that
/// is not the script's nor one that is not known is anything. A warning keeps no fingerprint back.
#[test]
fn a_warning_is_one_line_of_the_log_whatever_its_bytes() {
    let case = Case::with_no_go();
    let mut acts = good(1);
    let odd = [
        "raw agentspace-setup: warning Tab\\x09 and \\x1b[31m and \\xff\\x0a",
        "raw warning Not the script's\\x0a",
        "line news of a later release",
        "raw agentspace-setup: warning Ends as on Windows\\x0d\\x0a",
        "raw agentspace-setup: \\x0a",
    ];
    for act in odd.iter().rev() {
        acts.insert(4, act.to_string());
    }
    acts.insert(9, "big 200000".to_string());
    acts.insert(10, "raw \\x0a".to_string());
    case.plan("setup", &strs(&acts));
    case.assert_set_up(&case.run());
    let mut inside = parts(0, 1);
    inside.push("setup warning reason=Tab? and ?[31m and \u{fffd}".to_string());
    inside.push("setup warning reason=Ends as on Windows".to_string());
    inside.extend(parts(1, 5));
    assert_eq!(case.log(), good_log(inside));
}

/// A patch run that failed is warned of, and is in the set-up's last line. It fails nothing.
#[test]
fn a_host_that_names_no_patch_step_is_given_its_tokens_at_the_end() {
    let case = Case::with_no_go();
    case.plan(
        "setup",
        &[
            "line begun 1",
            "line step install",
            "line done install 1",
            "line finished 1",
        ],
    );
    let ended = case.run();
    case.assert_set_up(&ended);
    let push = "its instance agentspace-host.demo demo after setup part name=install";
    assert_eq!(ended.pushed, [push]);
}

#[test]
fn a_failed_patch_run_is_in_the_last_line() {
    let case = Case::with_no_go();
    let mut acts = good(1);
    let at = acts.iter().position(|a| a == "line step patch").unwrap();
    acts.insert(at + 1, "line patch-failed".to_string());
    case.plan("setup", &strs(&acts));
    let ended = case.run();
    case.assert_set_up(&ended);
    let log = case.log();
    assert_eq!(
        log[6],
        "setup done; the patch run failed, see the host's journal"
    );
    let warned = format!(
        "warning: agentspace: The patch run on {ID} failed; the set-up goes on without it. Check: ssh agentspace-host.demo journalctl -u agentspace-patch"
    );
    let warnings: Vec<&String> = ended
        .said
        .iter()
        .filter(|l| l.starts_with("warning"))
        .collect();
    assert!(warnings == [&warned], "The one warning is of the patch run");
}

/// A pipe that a program of the ssh's still holds does not hold the run: after `finished` it is not waited for
/// at all, and with no last line for 5 seconds. (plants l11, l33)
#[test]
fn a_pipe_that_stays_open_does_not_hold_the_run() {
    let case = Case::with_no_go();
    let mut acts = good(1);
    acts.insert(1, "hold 30000".to_string());
    acts.insert(acts.len() - 1, "touch ending".to_string());
    case.plan("setup", &strs(&acts));
    let ended = case.run();
    case.assert_set_up(&ended);
    // From the ssh's own end, so that nothing a loaded machine makes slow before it is in the time.
    let ending = std::fs::metadata(case.programs().join("ending")).unwrap();
    let after = ended.set_up_at.unwrap();
    let after = after.duration_since(ending.modified().unwrap()).unwrap();
    assert!(after < Duration::from_secs(5), "{after:?}");

    let case = Case::with_no_go();
    case.plan(
        "setup-1",
        &strs(&until(1, "patch", &["hold 30000", "exit 255"])),
    );
    case.plan("setup-2", &strs(&good(2)));
    let ended = case.run();
    case.assert_set_up(&ended);
    let took = ended.took.as_secs();
    assert!((5..20).contains(&took), "{took}");
}

/// An ssh that stays after the last line is ended after 5 seconds, by the run that started it, and the run
/// goes on. It would end by itself after 30. (plant l17)
#[test]
fn an_ssh_that_does_not_end_is_ended() {
    let case = Case::with_no_go();
    let mut acts = good(1);
    acts.pop();
    acts.insert(1, "lock ssh-1".to_string());
    acts.push("sleep 30000".to_string());
    case.plan("setup", &strs(&acts));
    let ended = case.run();
    assert!(case.is_let_go("ssh-1"), "The ssh is still there");
    case.assert_set_up(&ended);
    let took = ended.took.as_secs();
    assert!((5..20).contains(&took), "{took}");
}

/// An ssh whose stdout has ended with no last line, and which stays, is ended after 5 seconds too, and is a lost
/// connection. It would end by itself after 30. (plant l30)
#[test]
fn an_ssh_that_has_closed_its_stdout_and_stays_is_ended() {
    let case = Case::with_no_go();
    case.plan(
        "setup-1",
        &strs(&until(
            1,
            "install",
            &["lock ssh-1", "close", "sleep 30000"],
        )),
    );
    case.plan("setup-2", &strs(&good(2)));
    let ended = case.run();
    assert!(case.is_let_go("ssh-1"), "The ssh is still there");
    case.assert_set_up(&ended);
    let took = ended.took.as_secs();
    assert!((5..20).contains(&took), "{took}");
    let mut inside = vec![lost("ended", "install")];
    inside.extend(parts(0, 5));
    assert_eq!(case.log(), good_log(inside));
}

/// A set-up that fails returns only once the localswim CLI's program has ended. (plant l12)
#[test]
fn a_failed_set_up_leaves_no_program_running() {
    let case = Case::new();
    let failed = [
        "await localswim-1.call",
        "line failed install 1 it broke",
        "exit 1",
    ];
    case.plan("setup", &strs(&until(1, "install", &failed)));
    case.plan("localswim", &["read", "sleep 1500", "touch sent", "exit 0"]);
    let ended = case.run();
    let is_there = |name: &str| Path::new(&case.programs().join(name)).exists();
    assert!(
        is_there("sent"),
        "The run returned before its program ended"
    );
    case.assert_failed(&ended, &failed_at("install", "it broke"), SetupCause::Sync);
}
