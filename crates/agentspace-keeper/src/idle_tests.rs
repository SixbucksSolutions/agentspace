//! The proof-of-life check (D153 F10, F11, F13; D156 T10, T11; D197 L1, L2; D206 W3), against a fake
//! runner and a fake clock, the Linux remote command run for real on Linux, the Windows read's script
//! run for real by PowerShell 7 on Linux and on Windows, and the real runner's bound, kill and batch
//! form on Windows (D130; D138, J1 and J2).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. Every file is in a
//! throwaway folder under the test's temp folder, and the environment is the test's own map: no
//! test reads the real home, transcripts, leases or hosts. Fixtures name made-up values. The tests
//! T1 to T17 are the story's (E1.05-T01-S03, #0432).
//!
//! **Every test but those of `mod beside` runs its check on its own thread** (#0470): `World` is the
//! loop's `IdleChecks` too, and runs each check inside `start`. `mod beside` holds the check's
//! thread, with a runner that is `Send + Sync` and is stepped by channels.

use crate::idle::{
    self, HostRead, IdleCall, IdleChecks, IdleRun, IdleRunError, IdleRunner, IdleSetup, IdleState,
    RELEASE_BOUND, Reported, SSH_BOUND, STATUS_ALL_BOUND, STATUS_HOST_BOUND, Unreadable,
};
use crate::{Deps, Env, GuardLockTry, GuardStarter, Records, run};
use agentspace_keeper_api::{
    Clock, HolderRecord, Locks, Matcher, Processes, Query, StartRequest, Started, Starter, Stopped,
    Taken,
};
use std::cell::{Cell, RefCell};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

// ---------------------------------------------------------------------------------------------
// Fixtures.

/// 2026-12-01T12:00:00Z, the check's time unless a test moves it.
const NOW: &str = "2026-12-01T12:00:00Z";
const MINUTE: i64 = 60_000;
const HOUR: i64 = 3_600_000;

fn now_ms() -> i64 {
    agentspace_state::parse_time(NOW).unwrap() * 1000
}

/// A time `ms` milliseconds from the Unix epoch, as a transcript writes one, with milliseconds.
fn stamp(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let text = agentspace_state::format_time(secs);
    format!("{}.{:03}Z", &text[..19], ms.rem_euclid(1000))
}

/// A time `ms` milliseconds from the Unix epoch, as a record or a line writes one.
fn whole(ms: i64) -> String {
    agentspace_state::format_time(ms.div_euclid(1000))
}

/// The lease ID numbered `n`, in the state schema's form.
fn id(n: u8) -> String {
    format!("5c1e0a{n:02x}-1111-4222-8333-444455556666")
}

// ---------------------------------------------------------------------------------------------
// The fakes.

struct FakeClock {
    ms: Cell<i64>,
    mono: Cell<Duration>,
    sleeps: RefCell<Vec<Duration>>,
}

impl FakeClock {
    fn new() -> FakeClock {
        FakeClock {
            ms: Cell::new(now_ms()),
            mono: Cell::new(Duration::from_secs(1000)),
            sleeps: RefCell::new(Vec::new()),
        }
    }
    fn advance(&self, ms: i64) {
        self.ms.set(self.ms.get() + ms);
        self.mono
            .set(self.mono.get() + Duration::from_millis(ms as u64));
    }
}

impl Clock for FakeClock {
    fn utc_now_ms(&self) -> i64 {
        self.ms.get()
    }
    fn monotonic(&self) -> Duration {
        self.mono.get()
    }
    fn sleep(&self, d: Duration) {
        self.sleeps.borrow_mut().push(d);
        self.advance(d.as_millis() as i64);
    }
}

type Answer = Result<IdleRun, IdleRunError>;

fn exit(code: i32) -> Answer {
    Ok(IdleRun {
        exit: code,
        ..IdleRun::default()
    })
}

fn stdout(code: i32, text: &str) -> Answer {
    Ok(IdleRun {
        exit: code,
        stdout: text.as_bytes().to_vec(),
        stderr: Vec::new(),
    })
}

fn stderr(code: i32, text: &str) -> Answer {
    Ok(IdleRun {
        exit: code,
        stdout: Vec::new(),
        stderr: text.as_bytes().to_vec(),
    })
}

/// The ssh read's answer: a transcript time `time_ago` before now and a proof file's time
/// `alive_ago` before now, each when given, then `read-ok`.
fn read(time_ago: Option<i64>, alive_ago: Option<i64>) -> Answer {
    let mut text = String::new();
    if let Some(ago) = time_ago {
        text.push_str(&format!("\"timestamp\":\"{}\"\n", stamp(now_ms() - ago)));
    }
    if let Some(ago) = alive_ago {
        text.push_str(&format!("alive {}\n", (now_ms() - ago).div_euclid(1000)));
    }
    text.push_str("read-ok\n");
    stdout(0, &text)
}

/// `status -All`'s report of these hosts, each `(name, platform line, state)`, in order.
fn report(hosts: &[(&str, Option<&str>, &str)]) -> String {
    let mut text = String::new();
    for (name, platform, state) in hosts {
        text.push_str(&format!("Host      {name} (agentspace-host-x), ready\n"));
        if let Some(p) = platform {
            text.push_str(&format!("Platform  {p}\n"));
        }
        text.push_str(&format!(
            "Instance  i-0\nState     {state}\nType      m9g.large\nLeases    1 live\n"
        ));
    }
    text
}

/// One run the fake was asked for.
#[derive(Debug, Clone, PartialEq)]
struct Call {
    program: PathBuf,
    args: Vec<String>,
    cwd: PathBuf,
    bound: Duration,
    /// The variables it was given beside the keeper's own environment.
    env: Vec<(String, String)>,
    /// Whether the keeper's end may cut it short (D172 K8).
    cut_short: bool,
}

impl Call {
    fn of(call: &IdleCall) -> Call {
        Call {
            program: call.program.to_path_buf(),
            args: call.args.to_vec(),
            cwd: call.cwd.to_path_buf(),
            bound: call.bound,
            env: call
                .env
                .iter()
                .map(|(n, v)| (n.to_string(), v.to_string()))
                .collect(),
            cut_short: call.ending.is_some(),
        }
    }
    /// The call's own arguments, after a batch's `/d /c <path>`.
    fn own(&self) -> Vec<String> {
        if self.args.first().map(String::as_str) == Some("/d") {
            self.args[3..].to_vec()
        } else {
            self.args.clone()
        }
    }
    fn kind(&self) -> &'static str {
        let own = self.own();
        let first = own.first().map_or("", String::as_str);
        let second = own.get(1).map_or("", String::as_str);
        match (first, second) {
            ("status", "-All") => "status-all",
            ("status", "-Host") => "status-host",
            ("lease", "release") => "release",
            ("down", _) => "down",
            ("-o", _) => "ssh",
            _ => "other",
        }
    }
}

/// The scripted programs: what each kind of call answers, and every call made.
struct Script {
    status_all: RefCell<Answer>,
    status_host: RefCell<Answer>,
    ssh: RefCell<Answer>,
    /// The ssh reads' answers in order, ahead of `ssh`, which answers once the list runs out.
    sshs: RefCell<Vec<Answer>>,
    /// The releases' answers in order; exit 0 when the list runs out.
    releases: RefCell<Vec<Answer>>,
    /// `status -All` panics.
    panics: Cell<bool>,
    /// Run while `status -All` runs, as a `renew`, a `lease touch` or a release by hand would be.
    during_status_all: RefCell<Option<Box<dyn Fn()>>>,
    /// Run while each `lease release` runs.
    during_release: RefCell<Option<Box<dyn Fn()>>>,
    calls: RefCell<Vec<Call>>,
}

impl Script {
    fn new() -> Script {
        Script {
            status_all: RefCell::new(stderr(0, "")),
            status_host: RefCell::new(exit(0)),
            ssh: RefCell::new(stdout(0, "read-ok\n")),
            sshs: RefCell::new(Vec::new()),
            releases: RefCell::new(Vec::new()),
            panics: Cell::new(false),
            during_status_all: RefCell::new(None),
            during_release: RefCell::new(None),
            calls: RefCell::new(Vec::new()),
        }
    }
    fn calls(&self) -> Vec<Call> {
        self.calls.borrow().clone()
    }
    fn kinds(&self) -> Vec<&'static str> {
        self.calls().iter().map(Call::kind).collect()
    }
    fn of(&self, kind: &str) -> Vec<Call> {
        self.calls()
            .into_iter()
            .filter(|c| c.kind() == kind)
            .collect()
    }
    /// The IDs given to `lease release`, in order.
    fn released(&self) -> Vec<String> {
        self.of("release")
            .iter()
            .map(|c| c.own().get(2).cloned().unwrap_or_default())
            .collect()
    }
}

/// Every other part a keeper needs; none of it is reached by a check, and a pass with no host
/// registry takes no turn.
struct World {
    clock: FakeClock,
    script: Script,
    /// Where the keeper's checks stand.
    idle: Cell<IdleState>,
    ending: AtomicBool,
    /// What the keeper's checks know of the hosts they could not read.
    unreadable: Mutex<Unreadable>,
    /// What the keeper asked of the read of the sign-in's end.
    sign_in_asks: RefCell<Vec<&'static str>>,
    /// What the keeper asked of the looks at the waiting leases.
    waiting_asks: RefCell<Vec<&'static str>>,
}

/// The keeper's check, run inside `start` on the test's own thread, as the real one's thread runs
/// it.
impl IdleChecks for World {
    fn start(&self, setup: &IdleSetup) {
        self.idle.set(IdleState::Running);
        let ended = idle::run_check(setup, &self.clock, self, &self.ending, &self.unreadable);
        self.idle.set(IdleState::Ended(ended));
    }
    fn state(&self) -> IdleState {
        self.idle.get()
    }
    fn end(&self) {
        self.ending.store(true, Ordering::SeqCst);
    }
}

/// The read of the sign-in's end: each ask is recorded and nothing is started (`sign_in_tests` has
/// its own).
impl crate::SignInChecks for World {
    fn start(&self, _: &IdleSetup) {
        self.sign_in_asks.borrow_mut().push("start");
    }
    fn end(&self) {
        self.sign_in_asks.borrow_mut().push("end");
    }
}

/// The looks at the waiting leases: each ask is recorded and nothing is started (`waiting_tests` has its
/// own).
impl crate::WaitingChecks for World {
    fn start(&self, _: &IdleSetup, _: &[crate::Board]) {
        self.waiting_asks.borrow_mut().push("start");
    }
    fn end(&self) {
        self.waiting_asks.borrow_mut().push("end");
    }
}

impl IdleRunner for World {
    fn run(&self, call: &IdleCall) -> Answer {
        let call = Call::of(call);
        let kind = call.kind();
        self.script.calls.borrow_mut().push(call);
        let s = &self.script;
        match kind {
            "status-all" => {
                assert!(!s.panics.get(), "Boom in status -All.");
                if let Some(during) = s.during_status_all.borrow().as_ref() {
                    during();
                }
                s.status_all.borrow().clone()
            }
            "status-host" => s.status_host.borrow().clone(),
            "ssh" => {
                let mut list = s.sshs.borrow_mut();
                if list.is_empty() {
                    s.ssh.borrow().clone()
                } else {
                    list.remove(0)
                }
            }
            "release" => {
                if let Some(during) = s.during_release.borrow().as_ref() {
                    during();
                }
                let mut r = s.releases.borrow_mut();
                if r.is_empty() { exit(0) } else { r.remove(0) }
            }
            _ => exit(99),
        }
    }
}

impl Processes for World {
    fn query(&self, _: u32) -> Query {
        Query::Gone
    }
    fn stop(&self, _: &HolderRecord, _: &Path, _: &dyn Matcher) -> Stopped {
        Stopped::Gone
    }
}

impl Matcher for World {
    fn holder_command(&self, _: &Path, _: &str) -> String {
        String::new()
    }
    fn is_holder(&self, _: &str, _: &Path, _: &str) -> bool {
        false
    }
    fn self_check(&self) -> Result<(), String> {
        Ok(())
    }
}

impl Starter for World {
    fn start(&self, _: &StartRequest, _: &dyn Matcher) -> Started {
        Started::Failed("Not started.".to_string())
    }
}

impl Locks for World {
    fn pass(&self, _: &Path) -> Taken {
        Taken::Held(Box::new(()))
    }
    fn keeper(&self, _: &Path) -> Taken {
        Taken::Held(Box::new(()))
    }
}

impl Records for World {
    fn read_host(&self, _: &Path, _: &agentspace_hosts::HostKey) -> crate::RecordRead {
        crate::RecordRead::Missing
    }
    fn write_host(
        &self,
        _: &Path,
        _: &agentspace_hosts::HostKey,
        _: &HolderRecord,
    ) -> Result<(), String> {
        Ok(())
    }
    fn remove_host(&self, _: &Path, _: &agentspace_hosts::HostKey) -> Result<(), String> {
        Ok(())
    }
}

/// The guard's lock is always held, so a keeper here starts no guard and logs nothing for one.
impl GuardStarter for World {
    fn try_lock(&self, _: &Path) -> GuardLockTry {
        GuardLockTry::Held
    }
    fn start(
        &self,
        _: &Path,
        _: &[&str],
        _: &Path,
        _: &[(&str, &OsStr)],
    ) -> Result<Option<u32>, String> {
        Err("Not started.".to_string())
    }
}

impl World {
    fn new() -> World {
        World {
            clock: FakeClock::new(),
            script: Script::new(),
            idle: Cell::new(IdleState::Never),
            ending: AtomicBool::new(false),
            unreadable: Mutex::new(Unreadable::new()),
            sign_in_asks: RefCell::new(Vec::new()),
            waiting_asks: RefCell::new(Vec::new()),
        }
    }
    fn deps(&self) -> Deps<'_> {
        Deps {
            processes: self,
            matcher: self,
            starter: self,
            locks: self,
            clock: &self.clock,
            records: self,
            guard: self,
            idle: self,
            sign_in: self,
            waiting: self,
        }
    }
    /// `status -All` reports these hosts.
    fn reports(&self, hosts: &[(&str, Option<&str>, &str)]) {
        *self.script.status_all.borrow_mut() = stderr(0, &report(hosts));
    }
}

/// One lease record of a fixture.
#[derive(Clone)]
struct Lease {
    n: u8,
    project: &'static str,
    platform: &'static str,
    state: &'static str,
    /// How long before now it was created.
    created_ago: i64,
    /// How long before now its proof was recorded, when it has a `touched_at`.
    touched_ago: Option<i64>,
    resident: bool,
}

/// A ready, plain lease of `demo` on `linux/arm64`, created 3 hours ago, with no `touched_at`.
fn lease(n: u8) -> Lease {
    Lease {
        n,
        project: "demo",
        platform: "linux/arm64",
        state: "ready",
        created_ago: 3 * HOUR,
        touched_ago: None,
        resident: false,
    }
}

impl Lease {
    fn on(mut self, project: &'static str) -> Lease {
        self.project = project;
        self
    }
    fn platform(mut self, platform: &'static str) -> Lease {
        self.platform = platform;
        self
    }
    fn state(mut self, state: &'static str) -> Lease {
        self.state = state;
        self
    }
    fn created(mut self, ago: i64) -> Lease {
        self.created_ago = ago;
        self
    }
    fn touched(mut self, ago: i64) -> Lease {
        self.touched_ago = Some(ago);
        self
    }
    fn resident(mut self) -> Lease {
        self.resident = true;
        self
    }

    /// The record as the state schema allows it: a ready one expiring in a day with its `ssh`, a
    /// released one with its `released_at`.
    fn record(&self) -> serde_json::Value {
        let lease_id = id(self.n);
        let mut l = serde_json::json!({
            "id": lease_id, "project": self.project, "state": self.state,
            "platform": self.platform, "profile": "agent-linux",
            "size": if self.resident { "xs" } else { "m" },
            "ttl_seconds": 86400,
            "created_at": whole(now_ms() - self.created_ago),
        });
        if self.resident {
            l["resident"] = true.into();
        }
        if let Some(ago) = self.touched_ago {
            l["touched_at"] = whole(now_ms() - ago).into();
        }
        if self.state == "ready" || self.state == "released" {
            l["expires_at"] = whole(now_ms() + 24 * HOUR).into();
        }
        if self.state == "ready" {
            l["ssh"] = serde_json::json!({
                "host_alias": format!("agentspace-{}-{}", self.project, &lease_id[..8]),
                "user": "ubuntu",
            });
        }
        if self.state == "released" {
            l["released_at"] = whole(now_ms() - HOUR).into();
        }
        l["driver"] = "ec2".into();
        l
    }
}

/// A throwaway place: a home, a state folder, the keeper's own folder with the operator and the
/// lease CLI beside it, and an ssh at `-SshExe`. None of the files is a program; nothing runs them.
struct Place {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    home: PathBuf,
    state: PathBuf,
    own_exe: PathBuf,
    ssh: PathBuf,
    vars: Vec<(String, OsString)>,
}

fn place() -> Place {
    let tmp = tempfile::Builder::new()
        .prefix("agentspace-keeper-unit-idle-")
        .tempdir()
        .expect("A throwaway folder can be made");
    // Not canonicalized: a `\\?\` path is one cmd.exe cannot run a batch from.
    let root = tmp.path().to_path_buf();
    let home = root.join("home");
    let state = root.join("state");
    let bin = root.join("bin");
    for d in [&home, &state, &bin] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(bin.join("agentspace-operator.exe"), b"stand-in").unwrap();
    std::fs::write(bin.join("agentspace.exe"), b"stand-in").unwrap();
    let ssh = root.join("ssh.exe");
    std::fs::write(&ssh, b"stand-in").unwrap();
    Place {
        _tmp: tmp,
        own_exe: bin.join("agentspace-keeper.exe"),
        root,
        home,
        state,
        ssh,
        vars: Vec::new(),
    }
}

impl Place {
    fn var(&mut self, name: &str, value: impl Into<OsString>) {
        self.vars.push((name.to_string(), value.into()));
    }

    fn setup(&self) -> IdleSetup {
        let vars = self.vars.clone();
        let var = move |name: &str| -> Option<OsString> {
            vars.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone())
        };
        IdleSetup::new(
            &var,
            &self.root,
            &self.own_exe,
            &self.home,
            &self.state,
            &self.ssh,
        )
    }

    /// `leases.json` holding these records, in order.
    fn leases(&self, leases: &[Lease]) {
        write_leases(&self.state, leases);
    }

    /// `idle.log`'s lines, each without its time.
    fn lines(&self) -> Vec<String> {
        self.log()
            .lines()
            .map(|l| l.split_once(' ').unwrap().1.to_string())
            .collect()
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.state.join("idle.log")).unwrap_or_default()
    }

    /// `attention.log`, whole.
    fn attention(&self) -> String {
        std::fs::read_to_string(self.state.join("attention.log")).unwrap_or_default()
    }
}

/// `leases.json` in the state folder `state`, holding these records, in order.
fn write_leases(state: &Path, leases: &[Lease]) {
    let list: Vec<serde_json::Value> = leases.iter().map(Lease::record).collect();
    let doc = serde_json::json!({"version": 0, "leases": list});
    let text = doc.to_string();
    // Every fixture MUST be a file the real reader takes.
    agentspace_state::parse(text.as_bytes()).expect("The fixture is a valid state file");
    std::fs::write(state.join("leases.json"), text).unwrap();
}

/// One check.
fn check(p: &Place, w: &World) {
    let setup = p.setup();
    idle::check(&setup, &w.clock, w, &w.ending);
}

/// A place whose one host, `demo` on `linux/arm64`, holds two ready leases, both created 3 hours ago
/// with no `touched_at`, and a released one: stale by its records.
fn stale_place() -> Place {
    let p = place();
    p.leases(&[lease(1), lease(2), lease(3).state("released")]);
    p
}

/// A world that reports `demo` running and whose read finds no proof on it.
fn demo_running() -> World {
    let w = World::new();
    w.reports(&[("demo", None, "running")]);
    w
}

// ---------------------------------------------------------------------------------------------
// T1: a host whose proof is stale is released, with its `alive acted` line.

/// T1: every source older than the hour: both live leases released, in the file's order, the
/// released lease left alone.
#[test]
fn t1_a_stale_host_has_its_live_leases_released_in_file_order() {
    let p = stale_place();
    let w = demo_running();
    *w.script.ssh.borrow_mut() = read(Some(2 * HOUR), Some(90 * MINUTE));
    check(&p, &w);
    assert_eq!(w.script.released(), vec![id(1), id(2)]);
}

/// T1: its line, byte for byte, `last=` the newest proof found (the stamp, 90 minutes ago).
#[test]
fn t1_the_alive_acted_line_is_exact() {
    let p = stale_place();
    let w = demo_running();
    *w.script.ssh.borrow_mut() = read(Some(2 * HOUR), Some(90 * MINUTE));
    check(&p, &w);
    assert_eq!(
        p.log(),
        "2026-12-01T12:00:00Z alive acted project=demo platform=linux/arm64 \
         last=2026-12-01T10:30:00Z released=2 of=2\n"
    );
}

/// T1: the calls, in order: one `status -All`, the host's read, then the releases; no `down`.
#[test]
fn t1_the_check_reads_then_releases_and_runs_no_down() {
    let p = stale_place();
    let w = demo_running();
    check(&p, &w);
    assert_eq!(
        w.script.kinds(),
        vec!["status-all", "status-host", "ssh", "release", "release"]
    );
}

/// T1: with no host proof at all, `last=` is the newest record's proof, its `created_at`.
#[test]
fn t1_with_no_host_proof_last_is_the_records() {
    let p = stale_place();
    let w = demo_running();
    check(&p, &w);
    assert_eq!(
        p.lines(),
        vec![
            "alive acted project=demo platform=linux/arm64 last=2026-12-01T09:00:00Z released=2 of=2"
        ]
    );
}

/// A release is the lease CLI beside the keeper, `lease release <id> --silent-hour`, exactly.
#[test]
fn a_release_is_the_lease_cli_with_its_silent_hour_argument() {
    let p = stale_place();
    let w = demo_running();
    check(&p, &w);
    let call = &w.script.of("release")[0];
    assert_eq!(
        (call.program.clone(), call.args.clone()),
        (
            p.root.join("bin").join("agentspace.exe"),
            vec![
                "lease".to_string(),
                "release".to_string(),
                id(1),
                "--silent-hour".to_string()
            ]
        )
    );
}

/// D153 F10: the hour is exact: a proof exactly 60 minutes old releases.
#[test]
fn a_proof_exactly_an_hour_old_releases() {
    let p = stale_place();
    let w = demo_running();
    *w.script.ssh.borrow_mut() = read(Some(HOUR), None);
    check(&p, &w);
    assert_eq!(w.script.released().len(), 2);
}

/// D156 T10: and one a second under the hour keeps the host.
#[test]
fn a_proof_a_second_under_an_hour_old_keeps_the_host() {
    let p = stale_place();
    let w = demo_running();
    *w.script.ssh.borrow_mut() = read(Some(HOUR - 1000), None);
    check(&p, &w);
    assert!(w.script.released().is_empty());
}

// ---------------------------------------------------------------------------------------------
// T2 and T3: the host's own proof keeps it.

/// T2: a transcript line 10 minutes old, any origin, keeps the host: no release and no line.
#[test]
fn t2_a_fresh_transcript_time_keeps_the_host() {
    let p = stale_place();
    let w = demo_running();
    *w.script.ssh.borrow_mut() = read(Some(10 * MINUTE), None);
    check(&p, &w);
    assert_eq!(
        (w.script.kinds(), p.log()),
        (vec!["status-all", "status-host", "ssh"], String::new())
    );
}

/// T3: a proof file stamped 10 minutes ago keeps the host.
#[test]
fn t3_a_fresh_alive_stamp_keeps_the_host() {
    let p = stale_place();
    let w = demo_running();
    *w.script.ssh.borrow_mut() = read(Some(3 * HOUR), Some(10 * MINUTE));
    check(&p, &w);
    assert_eq!(
        (w.script.kinds(), p.log()),
        (vec!["status-all", "status-host", "ssh"], String::new())
    );
}

// ---------------------------------------------------------------------------------------------
// T4 and T11: records first.

/// T4: a lease touched 10 minutes ago keeps its host with no program started and no line.
#[test]
fn t4_a_fresh_recorded_proof_keeps_the_host_with_no_program() {
    let p = place();
    p.leases(&[lease(1).touched(10 * MINUTE)]);
    let w = demo_running();
    check(&p, &w);
    assert_eq!(
        (w.script.kinds(), p.log()),
        (Vec::<&str>::new(), String::new())
    );
}

/// T4: a touch of one lease proves life for every lease on its host (D153 F11).
#[test]
fn t4_a_touch_of_one_lease_keeps_every_lease_on_its_host() {
    let p = place();
    p.leases(&[lease(1), lease(2).touched(10 * MINUTE), lease(3)]);
    let w = demo_running();
    check(&p, &w);
    assert_eq!(
        (w.script.kinds(), p.log()),
        (Vec::<&str>::new(), String::new())
    );
}

/// T4: a touch is its own host's: another host's stale leases are still read and released.
#[test]
fn t4_a_touch_keeps_its_own_host_alone() {
    let p = place();
    p.leases(&[lease(1).touched(10 * MINUTE), lease(2).on("other")]);
    let w = World::new();
    w.reports(&[("demo", None, "running"), ("other", None, "running")]);
    check(&p, &w);
    assert_eq!(
        (
            w.script.of("status-host")[0].own()[2].clone(),
            w.script.released()
        ),
        ("other".to_string(), vec![id(2)])
    );
}

/// T4: the recorded proof is the record's `touched_at`, newer than its `created_at`; a touch older
/// than the hour proves nothing more than its creation.
#[test]
fn t4_a_stale_touch_is_no_proof() {
    let p = place();
    p.leases(&[lease(1).touched(2 * HOUR)]);
    let w = demo_running();
    check(&p, &w);
    assert_eq!(
        p.lines(),
        vec![
            "alive acted project=demo platform=linux/arm64 last=2026-12-01T10:00:00Z released=1 of=1"
        ]
    );
}

/// T11: a host just started and not yet used: its lease created 50 minutes ago, with no touch, no
/// transcript and no stamp, is kept, and nothing is started.
#[test]
fn t11_a_lease_created_under_an_hour_ago_is_kept_with_no_program() {
    let p = place();
    p.leases(&[lease(1).created(50 * MINUTE)]);
    let w = demo_running();
    check(&p, &w);
    assert_eq!(
        (w.script.kinds(), p.log()),
        (Vec::<&str>::new(), String::new())
    );
}

/// T11: a pending lease created 50 minutes ago is kept the same way.
#[test]
fn t11_a_pending_lease_created_under_an_hour_ago_is_kept() {
    let p = place();
    p.leases(&[lease(1).state("pending").created(50 * MINUTE)]);
    let w = demo_running();
    check(&p, &w);
    assert!(w.script.calls().is_empty());
}

// ---------------------------------------------------------------------------------------------
// T5: a resident lease is a lease like any other (D153 F10).

/// T5: a stale resident lease is released, as a plain one is, with the same line.
#[test]
fn t5_a_stale_resident_lease_is_released() {
    let p = place();
    p.leases(&[lease(1).resident()]);
    let w = demo_running();
    check(&p, &w);
    assert_eq!(
        (w.script.released(), p.lines()),
        (
            vec![id(1)],
            vec![
                "alive acted project=demo platform=linux/arm64 last=2026-12-01T09:00:00Z released=1 of=1"
                    .to_string()
            ]
        )
    );
}

/// T5: a resident and a plain lease on one host go together, in the file's order. A pending one goes
/// before them, by its own hour (D252 A2).
#[test]
fn t5_a_resident_lease_goes_with_the_plain_ones() {
    let p = place();
    p.leases(&[lease(1), lease(2).resident(), lease(3).state("pending")]);
    let w = demo_running();
    check(&p, &w);
    assert_eq!(w.script.released(), vec![id(3), id(1), id(2)]);
}

/// T5: and a fresh host keeps a resident lease, as it keeps any.
#[test]
fn t5_a_fresh_host_keeps_its_resident_lease() {
    let p = place();
    p.leases(&[lease(1).resident()]);
    let w = demo_running();
    *w.script.ssh.borrow_mut() = read(Some(5 * MINUTE), None);
    check(&p, &w);
    assert!(w.script.released().is_empty());
}

// ---------------------------------------------------------------------------------------------
// T6: a host that cannot be read is left, and the others are still checked.

/// Two stale hosts, `alpha` then `beta`, both running, a lease each.
fn two_hosts() -> (Place, World) {
    let p = place();
    p.leases(&[lease(1).on("alpha"), lease(2).on("beta")]);
    let w = World::new();
    w.reports(&[("alpha", None, "running"), ("beta", None, "running")]);
    (p, w)
}

/// T6: ssh to `alpha` exits 255: its one line, then `beta` released with its line.
#[test]
fn t6_an_unreadable_host_is_left_and_the_next_is_released() {
    let (p, w) = two_hosts();
    *w.script.sshs.borrow_mut() = vec![exit(255)];
    check(&p, &w);
    assert_eq!(
        p.lines(),
        vec![
            "idle failed step=host host=alpha reason=ssh exited 255.",
            "alive acted project=beta platform=linux/arm64 last=2026-12-01T09:00:00Z released=1 of=1"
        ]
    );
}

/// T6: and only `beta`'s lease is released.
#[test]
fn t6_an_unreadable_hosts_lease_is_not_released() {
    let (p, w) = two_hosts();
    *w.script.sshs.borrow_mut() = vec![exit(255)];
    check(&p, &w);
    assert_eq!(w.script.released(), vec![id(2)]);
}

#[test]
fn status_host_exiting_1_leaves_the_host_before_ssh() {
    let p = stale_place();
    let w = demo_running();
    *w.script.status_host.borrow_mut() = exit(1);
    check(&p, &w);
    assert_eq!(
        (p.lines(), w.script.kinds()),
        (
            vec!["idle failed step=host host=demo reason=status -Host exited 1.".to_string()],
            vec!["status-all", "status-host"]
        )
    );
}

#[test]
fn ssh_past_its_bound_leaves_the_host() {
    let p = stale_place();
    let w = demo_running();
    *w.script.ssh.borrow_mut() = Err(IdleRunError::PastBound);
    check(&p, &w);
    assert_eq!(
        (p.lines(), w.script.released()),
        (
            vec![
                "idle failed step=host host=demo reason=ssh did not end within 90 seconds."
                    .to_string()
            ],
            Vec::<String>::new()
        )
    );
}

#[test]
fn ssh_with_no_read_ok_line_leaves_the_host() {
    let p = stale_place();
    let w = demo_running();
    *w.script.ssh.borrow_mut() = stdout(0, "");
    check(&p, &w);
    assert_eq!(
        (p.lines(), w.script.released()),
        (
            vec![
                "idle failed step=host host=demo reason=The read gave no read-ok line.".to_string()
            ],
            Vec::<String>::new()
        )
    );
}

#[test]
fn ssh_printing_another_line_leaves_the_host() {
    let p = stale_place();
    let w = demo_running();
    *w.script.ssh.borrow_mut() = stdout(0, "Welcome!\nread-ok\n");
    check(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=host host=demo reason=The read gave a line that is not a time."]
    );
}

#[test]
fn ssh_with_a_bad_alive_line_leaves_the_host() {
    let p = stale_place();
    let w = demo_running();
    *w.script.ssh.borrow_mut() = stdout(0, "alive soon\nread-ok\n");
    check(&p, &w);
    assert_eq!(
        (p.lines(), w.script.released()),
        (
            vec!["idle failed step=host host=demo reason=The read gave an alive line that is not a time.".to_string()],
            Vec::<String>::new()
        )
    );
}

// ---------------------------------------------------------------------------------------------
// T7: a running host of every platform is read (D206 W3, #0554).

/// The two platforms off `linux/arm64`, each with the name of `demo`'s host on it.
const OFF_ARM64: [(&str, &str); 2] = [
    ("linux/amd64", "demo.linux-amd64"),
    ("windows/amd64", "demo.windows-amd64"),
];

/// `demo`'s running host `name` on `platform`, with a stale lease, then its running `linux/arm64`
/// host with another.
fn off_arm64(platform: &'static str, name: &str) -> (Place, World) {
    let p = place();
    p.leases(&[lease(1).platform(platform), lease(2)]);
    let w = World::new();
    w.reports(&[("demo", None, "running"), (name, Some(platform), "running")]);
    (p, w)
}

/// The line of `demo`'s `linux/arm64` host released beside another.
const ARM64_RELEASED: &str =
    "alive acted project=demo platform=linux/arm64 last=2026-12-01T09:00:00Z released=1 of=1";

/// T7: a transcript time 10 minutes ago keeps a host off `linux/arm64`: it is read, no line is
/// written for it, and its lease stays.
// Plants: ka30-windows-left, ka31-linux-amd64-left.
#[test]
fn t7_a_fresh_transcript_time_keeps_a_host_of_another_platform() {
    for (platform, name) in OFF_ARM64 {
        let (p, w) = off_arm64(platform, name);
        *w.script.sshs.borrow_mut() = vec![read(Some(10 * MINUTE), None)];
        check(&p, &w);
        assert_eq!(p.lines(), vec![ARM64_RELEASED], "{platform}");
        assert_eq!(w.script.released(), vec![id(2)], "{platform}");
    }
}

/// T7: and so does a proof file 10 minutes old, with a transcript 3 hours old.
#[test]
fn t7_a_fresh_proof_file_keeps_a_host_of_another_platform() {
    for (platform, name) in OFF_ARM64 {
        let (p, w) = off_arm64(platform, name);
        *w.script.sshs.borrow_mut() = vec![read(Some(3 * HOUR), Some(10 * MINUTE))];
        check(&p, &w);
        assert_eq!(p.lines(), vec![ARM64_RELEASED], "{platform}");
        assert_eq!(w.script.released(), vec![id(2)], "{platform}");
    }
}

/// T7: with neither, or with both an hour old or more, its leases are released, and the line names
/// its platform and its newest proof.
#[test]
fn t7_a_stale_host_of_another_platform_is_released() {
    for (platform, name) in OFF_ARM64 {
        for (answer, last) in [
            (read(None, None), "2026-12-01T09:00:00Z"),
            (read(Some(HOUR), Some(HOUR)), "2026-12-01T11:00:00Z"),
            (
                read(Some(2 * HOUR), Some(90 * MINUTE)),
                "2026-12-01T10:30:00Z",
            ),
        ] {
            let (p, w) = off_arm64(platform, name);
            *w.script.sshs.borrow_mut() = vec![answer];
            check(&p, &w);
            assert_eq!(
                p.lines(),
                vec![
                    format!(
                        "alive acted project=demo platform={platform} last={last} released=1 of=1"
                    ),
                    ARM64_RELEASED.to_string()
                ],
                "{platform}"
            );
            assert_eq!(w.script.released(), vec![id(1), id(2)], "{platform}");
        }
    }
}

/// T7: a host off `linux/arm64` whose read fails is left with its line, and the stale `linux/arm64`
/// host beside it is still released. A Windows script that ends on an error exits 1, and what it
/// printed first counts for nothing.
#[test]
fn t7_an_unreadable_host_of_another_platform_is_left() {
    let half = stdout(1, "\"timestamp\":\"2026-12-01T09:00:00Z\"\n");
    for (platform, name) in OFF_ARM64 {
        for (answer, reason) in [
            (exit(1), "ssh exited 1."),
            (half.clone(), "ssh exited 1."),
            (exit(255), "ssh exited 255."),
            (stdout(0, ""), "The read gave no read-ok line."),
            (
                stdout(0, "\"timestamp\":\"2026-12-01T09:00:00Z\"\n"),
                "The read gave no read-ok line.",
            ),
        ] {
            let (p, w) = off_arm64(platform, name);
            *w.script.sshs.borrow_mut() = vec![answer];
            check(&p, &w);
            assert_eq!(
                p.lines(),
                vec![
                    format!("idle failed step=host host={name} reason={reason}"),
                    ARM64_RELEASED.to_string()
                ],
                "{platform}"
            );
            assert_eq!(w.script.released(), vec![id(2)], "{platform}: {reason}");
        }
    }
}

/// T7: an ssh that exits 3 says why for a `windows/amd64` host, whose script ends so when it cannot
/// read a transcript, whatever it printed. For a Linux host, on either platform, 3 is an exit like any
/// other.
// Plants: the exit is not told apart, which fails the first half; it is told apart on every platform,
// which fails the second.
#[test]
fn t7_an_ssh_that_exits_3_names_the_transcripts_on_a_windows_host_alone() {
    let half = "\"timestamp\":\"2026-12-01T11:50:00Z\"\nread-ok\n";
    for answer in [exit(3), stdout(3, half)] {
        let (p, w) = off_arm64("windows/amd64", "demo.windows-amd64");
        *w.script.sshs.borrow_mut() = vec![answer];
        check(&p, &w);
        assert_eq!(
            p.lines(),
            vec![
                "idle failed step=host host=demo.windows-amd64 \
                 reason=A transcript on the host, or its folder, could not be read.",
                ARM64_RELEASED
            ]
        );
        assert_eq!(w.script.released(), vec![id(2)]);
    }
    for (platform, name, reported) in [
        ("linux/arm64", "demo", None),
        ("linux/amd64", "demo.linux-amd64", Some("linux/amd64")),
    ] {
        let p = place();
        p.leases(&[lease(1).platform(platform)]);
        let w = World::new();
        w.reports(&[(name, reported, "running")]);
        *w.script.sshs.borrow_mut() = vec![exit(3)];
        check(&p, &w);
        assert_eq!(
            (p.lines(), w.script.released()),
            (
                vec![format!(
                    "idle failed step=host host={name} reason=ssh exited 3."
                )],
                vec![]
            )
        );
    }
}

/// T7: a `status -Host` that exits 2, as the operator's usage errors do, leaves the host before ssh.
#[test]
fn t7_a_refused_status_host_leaves_a_host_of_another_platform_before_ssh() {
    for (platform, name) in OFF_ARM64 {
        let p = place();
        p.leases(&[lease(1).platform(platform)]);
        let w = World::new();
        w.reports(&[(name, Some(platform), "running")]);
        *w.script.status_host.borrow_mut() = exit(2);
        check(&p, &w);
        assert_eq!(
            (p.lines(), w.script.kinds()),
            (
                vec![format!(
                    "idle failed step=host host={name} reason=status -Host exited 2."
                )],
                vec!["status-all", "status-host"]
            )
        );
    }
}

/// T7: a running host whose `Platform` line is not its leases' platform is left with its line, and
/// no program is started for it: another value, none where there MUST be one, and any at all for a
/// `linux/arm64` host.
// Plant: ka34-platform-line-unread.
#[test]
fn t7_a_report_of_another_platform_leaves_the_host_with_no_program() {
    for (platform, name, reported) in [
        ("linux/arm64", "demo", Some("linux/amd64")),
        ("linux/arm64", "demo", Some("linux/arm64")),
        ("linux/amd64", "demo.linux-amd64", Some("windows/amd64")),
        ("linux/amd64", "demo.linux-amd64", None),
        ("windows/amd64", "demo.windows-amd64", Some("linux/amd64")),
        ("windows/amd64", "demo.windows-amd64", None),
    ] {
        let p = place();
        p.leases(&[lease(1).platform(platform)]);
        let w = World::new();
        w.reports(&[(name, reported, "running")]);
        check(&p, &w);
        assert_eq!(
            (p.lines(), w.script.kinds()),
            (
                vec![format!(
                    "idle failed step=host host={name} \
                     reason=The status report gives another platform for the host."
                )],
                vec!["status-all"]
            ),
            "{platform} reported as {reported:?}"
        );
    }
}

/// T7: a running host of a platform that is none of the three is left the same way, though the
/// report agrees with its leases.
// Plant: both `match`es take any platform as a Linux one.
#[test]
fn t7_a_host_of_an_unknown_platform_is_left_with_no_program() {
    for (platform, name) in [
        ("linux/riscv64", "demo.linux-riscv64"),
        ("windows/arm64", "demo.windows-arm64"),
    ] {
        let p = place();
        p.leases(&[lease(1).platform(platform)]);
        let w = World::new();
        w.reports(&[(name, Some(platform), "running")]);
        check(&p, &w);
        assert_eq!(
            (p.lines(), w.script.kinds()),
            (
                vec![format!(
                    "idle failed step=host host={name} \
                     reason=The keeper cannot read a host of this platform."
                )],
                vec!["status-all"]
            )
        );
    }
}

// ---------------------------------------------------------------------------------------------
// T8: a host's state in the report.

/// T8: a host reported stopped has no proof beyond its records: stale, its leases are released,
/// with no `status -Host` and no ssh.
#[test]
fn t8_a_stopped_host_with_stale_records_is_released_with_no_ssh() {
    let p = place();
    p.leases(&[lease(1).platform("windows/amd64").touched(2 * HOUR)]);
    let w = World::new();
    w.reports(&[("demo.windows-amd64", Some("windows/amd64"), "stopped")]);
    check(&p, &w);
    assert_eq!(
        (w.script.kinds(), p.lines()),
        (
            vec!["status-all", "release"],
            vec![
                "alive acted project=demo platform=windows/amd64 last=2026-12-01T10:00:00Z released=1 of=1"
                    .to_string()
            ]
        )
    );
}

#[test]
fn t8_no_boot_disk_does_not_hide_a_stopped_hosts_stale_lease() {
    let p = place();
    p.leases(&[lease(1)]);
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(
        0,
        "Host      demo (agentspace-host-demo), ready\nState     stopped\n\
         Disk      no boot disk\nLeases    1 live\n",
    );
    check(&p, &w);
    assert_eq!(w.script.kinds(), ["status-all", "release"]);
    assert!(w.script.released() == [id(1)]);
}

/// T8: a host in another state (stopping) is left with one line.
#[test]
fn t8_a_host_in_another_state_is_left_with_one_line() {
    let p = stale_place();
    let w = World::new();
    w.reports(&[("demo", None, "stopping")]);
    check(&p, &w);
    assert_eq!(
        (p.lines(), w.script.kinds()),
        (
            vec![
                "idle failed step=host host=demo reason=The host is neither running nor stopped."
                    .to_string()
            ],
            vec!["status-all"]
        )
    );
}

/// T8: a host the report does not name is left with one line.
#[test]
fn t8_a_host_not_reported_is_left_with_one_line() {
    let p = stale_place();
    let w = World::new();
    w.reports(&[("other", None, "running")]);
    check(&p, &w);
    assert_eq!(
        (p.lines(), w.script.kinds()),
        (
            vec![
                "idle failed step=host host=demo reason=The host is not in the status report."
                    .to_string()
            ],
            vec!["status-all"]
        )
    );
}

// ---------------------------------------------------------------------------------------------
// T9: `status -All`.

/// T9: `status -All` exits 1: one line, and no stale host is read or released.
#[test]
fn t9_a_failed_status_all_releases_nothing() {
    let p = stale_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(1, "Something failed.\n");
    check(&p, &w);
    assert_eq!(
        (p.lines(), w.script.kinds()),
        (
            vec!["idle failed step=status reason=status -All exited 1.".to_string()],
            vec!["status-all"]
        )
    );
}

/// T9: a host kept by its records stays kept, with no line of its own.
#[test]
fn t9_a_host_kept_by_its_records_writes_no_line_when_status_all_fails() {
    let p = place();
    p.leases(&[lease(1).touched(5 * MINUTE), lease(2).on("other")]);
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(1, "");
    check(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=status reason=status -All exited 1."]
    );
}

// `status -All` that exits 1 is judged host by host (D191 I4, I5).

/// What the operator prints for a host whose part failed: its `Host` line, then its failure's text,
/// and no `State` line, since it prints those only once every call for the host has succeeded.
const ALPHA_FAILED: &str = "Host      alpha (agentspace-host-alpha), ready\nagentspace: aws ec2 describe-instances gave no instance.\n";
/// The operator's last line when one host of two failed.
const ONE_FAILED: &str = "agentspace: 1 of 2 hosts failed.\n";
/// The operator's sign-in message as docs/operator.md, AWS failures, gives it, written out here and
/// never taken from the constant.
const SIGN_IN: &str = "agentspace: AWS sign-in has expired. Run 'aws login --remote' and open its link in a fresh Incognito window, then retry.";
const NO_STATE_ALPHA: &str =
    "idle failed step=host host=alpha reason=The status report gives no state for the host.";
const BETA_RELEASED: &str =
    "alive acted project=beta platform=linux/arm64 last=2026-12-01T09:00:00Z released=1 of=1";
const SIGN_IN_LINE: &str =
    "idle failed step=status reason=status -All exited 1: the AWS sign-in has expired.";

/// `alpha` and `beta`, a stale lease each, and a `status -All` that ends so.
fn two_hosts_and(code: i32, text: &str) -> (Place, World) {
    let (p, w) = two_hosts();
    *w.script.status_all.borrow_mut() = stderr(code, text);
    (p, w)
}

/// One host failed and a silent one beside it: the silent one is released, the failed one is left with
/// its line, whichever the report gives first.
#[test]
fn an_exit_1_releases_the_silent_host_beside_the_failed_one() {
    let beta = report(&[("beta", None, "stopped")]);
    for text in [
        format!("{ALPHA_FAILED}{beta}{ONE_FAILED}"),
        format!("{beta}{ALPHA_FAILED}{ONE_FAILED}"),
    ] {
        let (p, w) = two_hosts_and(1, &text);
        check(&p, &w);
        assert_eq!(p.lines(), vec![NO_STATE_ALPHA, BETA_RELEASED], "{text}");
        assert_eq!(w.script.released(), vec![id(2)], "{text}");
        assert_eq!(w.script.kinds(), vec!["status-all", "release"], "{text}");
    }
}

/// A silent running host beside a failed one is read over ssh as at exit 0, and only it is.
#[test]
fn an_exit_1_reads_the_running_host_beside_the_failed_one() {
    let beta = report(&[("beta", None, "running")]);
    let (p, w) = two_hosts_and(1, &format!("{ALPHA_FAILED}{beta}{ONE_FAILED}"));
    check(&p, &w);
    assert_eq!(
        w.script.kinds(),
        vec!["status-all", "status-host", "ssh", "release"]
    );
    assert_eq!(p.lines(), vec![NO_STATE_ALPHA, BETA_RELEASED]);
}

#[test]
fn an_exit_1_keeps_the_running_host_whose_read_shows_proof() {
    let beta = report(&[("beta", None, "running")]);
    let (p, w) = two_hosts_and(1, &format!("{ALPHA_FAILED}{beta}{ONE_FAILED}"));
    *w.script.ssh.borrow_mut() = read(Some(5 * MINUTE), None);
    check(&p, &w);
    assert_eq!(p.lines(), vec![NO_STATE_ALPHA]);
    assert!(w.script.released().is_empty());
}

/// A host off `linux/arm64` that failed has its `Platform` line and still no state.
#[test]
fn an_exit_1_leaves_a_failed_host_of_another_platform() {
    let p = place();
    p.leases(&[lease(1).platform("windows/amd64")]);
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(
        1,
        "Host      demo.windows-amd64 (x), ready\nPlatform  windows/amd64\nagentspace: aws failed.\nagentspace: 1 of 1 hosts failed.\n",
    );
    check(&p, &w);
    assert_eq!(
        p.lines(),
        vec![
            "idle failed step=host host=demo.windows-amd64 reason=The status report gives no state for the host."
        ]
    );
}

/// A `Host` line that is not of its form names no host, and what follows it is not the failed host's
/// before it, which is left (D122).
#[test]
fn a_state_after_a_host_line_not_of_its_form_is_no_hosts() {
    for line in ["Host      beta", "Host      ", "Host       beta (x), ready"] {
        let text =
            format!("{ALPHA_FAILED}{line}\nPlatform  linux/amd64\nState     stopped\n{ONE_FAILED}");
        let (p, w) = two_hosts_and(1, &text);
        check(&p, &w);
        assert_eq!(
            p.lines(),
            vec![
                NO_STATE_ALPHA,
                "idle failed step=host host=beta reason=The host is not in the status report."
            ],
            "{line:?}"
        );
        assert!(w.script.released().is_empty(), "{line:?}");
    }
}

/// Exit 1 that names some hosts and not one of the stale ones: the named one is judged, and the other
/// is left with the line of a host not reported, as at exit 0.
#[test]
fn an_exit_1_leaves_a_stale_host_it_does_not_name_and_judges_the_other() {
    let beta = report(&[("beta", None, "stopped")]);
    let (p, w) = two_hosts_and(1, &format!("{beta}{ONE_FAILED}"));
    check(&p, &w);
    assert_eq!(
        p.lines(),
        vec![
            "idle failed step=host host=alpha reason=The host is not in the status report.",
            BETA_RELEASED
        ]
    );
    assert_eq!(w.script.released(), vec![id(2)]);
}

/// An expired AWS sign-in: one line, and nothing judged, though a stopped silent host was reported
/// whole before it. With LF and with CRLF.
#[test]
fn an_expired_sign_in_is_one_line_and_judges_no_host() {
    let lf = format!(
        "{}Host      alpha (agentspace-host-alpha), ready\n{SIGN_IN}\n",
        report(&[("beta", None, "stopped")])
    );
    for text in [lf.clone(), lf.replace('\n', "\r\n")] {
        let (p, w) = two_hosts_and(1, &text);
        check(&p, &w);
        assert_eq!(p.lines(), vec![SIGN_IN_LINE], "{text:?}");
        assert_eq!(w.script.kinds(), vec!["status-all"], "{text:?}");
    }
}

/// The message with no host before it is the sign-in's line, not the one of a report with no host.
#[test]
fn an_expired_sign_in_with_no_host_reported_says_so() {
    let (p, w) = two_hosts_and(1, &format!("{SIGN_IN}\n"));
    check(&p, &w);
    assert_eq!(p.lines(), vec![SIGN_IN_LINE]);
}

/// A line that only holds the message's words is not the message, and neither is the line of a patch
/// check AWS refused, which names a new sign-in as a way out, or of a profile with no role, which holds
/// the AWS CLI's own `aws login` (D195 R4).
#[test]
fn a_line_that_holds_the_sign_in_message_and_more_is_not_it() {
    for line in [
        format!("  {SIGN_IN}"),
        format!("{SIGN_IN} Again."),
        "agentspace: AWS sign-in has expired.".to_string(),
        "agentspace: AWS refused the patch check sent to i-0123456789abcdef0 (AccessDenied). This machine's AWS settings hold no agentspace-run-command profile, and making it is the lasting fix (README, Rules). Without it, AWS refuses commands from 12 hours after a sign-in, and `aws login --remote` ends that for now.".to_string(),
        "agentspace: The patch check could not be sent to i-0123456789abcdef0 through the agentspace-run-command profile: Unable to locate credentials. You can configure credentials by running \"aws login\".".to_string(),
        "agentspace: The patch check could not be sent to i-0123456789abcdef0 through the agentspace-run-command profile: An error occurred (NoCredentials): Unable to locate credentials. You can configure credentials by running \"aws login\".".to_string(),
        "agentspace: Host 'beta': Could not send the lease horizon to i-0123456789abcdef0 through the agentspace-run-command profile: Unable to locate credentials. You can configure credentials by running \"aws login\". Check that its role can be taken and covers this host (README, Rules).".to_string(),
    ] {
        let beta = report(&[("beta", None, "stopped")]);
        let (p, w) = two_hosts_and(1, &format!("{beta}{ALPHA_FAILED}{line}\n{ONE_FAILED}"));
        check(&p, &w);
        assert_eq!(p.lines(), vec![NO_STATE_ALPHA, BETA_RELEASED], "{line}");
    }
}

/// The message counts at exit 1 alone: at exit 0 the report is judged, and at another exit the code is
/// what the line gives.
#[test]
fn the_sign_in_message_is_read_at_exit_1_alone() {
    let text = format!("{}{SIGN_IN}\n", report(&[("beta", None, "stopped")]));
    let (p, w) = two_hosts_and(0, &text);
    check(&p, &w);
    assert!(
        p.lines().contains(&BETA_RELEASED.to_string()),
        "{:?}",
        p.lines()
    );
    let (p, w) = two_hosts_and(2, &text);
    check(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=status reason=status -All exited 2."]
    );
}

/// Exit 1 naming no host: today's line, whatever else the report holds.
#[test]
fn an_exit_1_that_names_no_host_judges_none() {
    let (p, w) = two_hosts_and(1, "agentspace: The registry failed.\nState     stopped\n");
    check(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=status reason=status -All exited 1."]
    );
}

/// Any other exit judges no host, however good the report looks.
#[test]
fn any_other_exit_with_a_full_report_judges_no_host() {
    let good = report(&[("alpha", None, "stopped"), ("beta", None, "stopped")]);
    for code in [2, 3, 101, -1, -1_073_741_510] {
        let (p, w) = two_hosts_and(code, &good);
        check(&p, &w);
        assert_eq!(
            (p.lines(), w.script.kinds()),
            (
                vec![format!(
                    "idle failed step=status reason=status -All exited {code}."
                )],
                vec!["status-all"]
            )
        );
    }
}

/// Exit 0 with a host that has no state, as one still being created: its own reason, and it is left.
#[test]
fn a_host_with_no_state_at_exit_0_is_left_with_its_line() {
    let (p, w) = two_hosts_and(
        0,
        &format!(
            "Host      alpha (agentspace-host-alpha), creating\nInstance  none recorded\nLeases    1 live\n{}",
            report(&[("beta", None, "stopped")])
        ),
    );
    check(&p, &w);
    assert_eq!(p.lines(), vec![NO_STATE_ALPHA, BETA_RELEASED]);
    assert_eq!(w.script.released(), vec![id(2)]);
}

/// Another state keeps its own reason at exit 1 too.
#[test]
fn another_state_at_exit_1_keeps_its_reason() {
    let text = format!(
        "{}{}{ONE_FAILED}",
        report(&[("alpha", None, "shutting-down")]),
        report(&[("beta", None, "stopped")])
    );
    let (p, w) = two_hosts_and(1, &text);
    check(&p, &w);
    assert_eq!(
        p.lines(),
        vec![
            "idle failed step=host host=alpha reason=The host is neither running nor stopped.",
            BETA_RELEASED
        ]
    );
}

#[test]
fn status_all_past_its_bound_fails_step_status() {
    let p = stale_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = Err(IdleRunError::PastBound);
    check(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=status reason=status -All did not end within 120 seconds."]
    );
}

#[test]
fn status_all_that_cannot_start_fails_step_status() {
    let p = stale_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() =
        Err(IdleRunError::CannotStart("Windows error 2.".to_string()));
    check(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=status reason=status -All could not be started: Windows error 2."]
    );
}

#[test]
fn no_operator_beside_the_keeper_fails_step_status() {
    let p = stale_place();
    std::fs::remove_file(p.root.join("bin").join("agentspace-operator.exe")).unwrap();
    let w = World::new();
    check(&p, &w);
    assert_eq!(
        p.lines(),
        vec![
            "idle failed step=status reason=The operator program is not installed beside this program."
        ]
    );
}

#[test]
fn status_all_is_the_operator_beside_the_keeper_with_its_two_arguments() {
    let p = stale_place();
    let w = World::new();
    check(&p, &w);
    let call = &w.script.calls()[0];
    assert_eq!(
        (call.program.clone(), call.args.clone()),
        (
            p.root.join("bin").join("agentspace-operator.exe"),
            vec!["status".to_string(), "-All".to_string()]
        )
    );
}

#[test]
fn the_operator_seam_wins_over_the_operator_beside_the_keeper() {
    let mut p = stale_place();
    let named = p.home.join("operator-stand-in.exe");
    std::fs::write(&named, b"stand-in").unwrap();
    p.var(idle::IDLE_OPERATOR_CMD, named.clone());
    let w = World::new();
    check(&p, &w);
    assert_eq!(w.script.calls()[0].program, named);
}

#[test]
fn an_operator_seam_naming_nothing_fails_step_status() {
    let mut p = stale_place();
    p.var(idle::IDLE_OPERATOR_CMD, p.home.join("missing.exe"));
    let w = World::new();
    check(&p, &w);
    assert_eq!(
        p.lines(),
        vec![
            "idle failed step=status reason=The program that AGENTSPACE_IDLE_OPERATOR_CMD names does not exist."
        ]
    );
}

/// P7: a `.cmd` runs through `%SystemRoot%\System32\cmd.exe /d /c`, as the guard's does.
#[test]
fn a_batch_operator_runs_through_cmd_exe() {
    let mut p = stale_place();
    let batch = p.home.join("operator stand-in.cmd");
    std::fs::write(&batch, b"@exit /b 0\r\n").unwrap();
    p.var(idle::IDLE_OPERATOR_CMD, batch.clone());
    p.var("SystemRoot", r"C:\Windows\");
    let w = World::new();
    check(&p, &w);
    let call = &w.script.calls()[0];
    assert_eq!(
        (call.program.clone(), call.args.clone()),
        (
            PathBuf::from(r"C:\Windows\System32\cmd.exe"),
            vec![
                "/d".to_string(),
                "/c".to_string(),
                batch.to_string_lossy().into_owned(),
                "status".to_string(),
                "-All".to_string()
            ]
        )
    );
}

#[test]
fn a_batch_with_no_system_root_fails_its_step() {
    let mut p = stale_place();
    let batch = p.home.join("stand-in.cmd");
    std::fs::write(&batch, b"@exit /b 0\r\n").unwrap();
    p.var(idle::IDLE_OPERATOR_CMD, batch);
    let w = World::new();
    check(&p, &w);
    assert_eq!(
        p.lines(),
        vec![
            "idle failed step=status reason=Windows' command interpreter cannot be found, because SystemRoot is not set."
        ]
    );
}

/// One `status -All` serves every stale host.
#[test]
fn one_status_all_serves_every_stale_host() {
    let (p, w) = two_hosts();
    check(&p, &w);
    assert_eq!(
        w.script.kinds(),
        vec![
            "status-all",
            "status-host",
            "ssh",
            "release",
            "status-host",
            "ssh",
            "release"
        ]
    );
}

// ---------------------------------------------------------------------------------------------
// T10: the releases.

/// Host `alpha` with two leases, then `beta` with one, all stale and running.
fn release_place() -> (Place, World) {
    let p = place();
    p.leases(&[
        lease(1).on("alpha"),
        lease(2).on("alpha"),
        lease(3).on("beta"),
    ]);
    let w = World::new();
    w.reports(&[("alpha", None, "running"), ("beta", None, "running")]);
    (p, w)
}

/// T10: a release that exits 1 writes `step=release` and skips the host's later lease; the next
/// host is still released.
#[test]
fn t10_a_failed_release_skips_the_hosts_later_leases() {
    let (p, w) = release_place();
    *w.script.releases.borrow_mut() = vec![exit(1)];
    check(&p, &w);
    assert_eq!(w.script.released(), vec![id(1), id(3)]);
}

/// T10: its lines: the failure, no `alive acted` for `alpha`, and `beta`'s.
#[test]
fn t10_a_failed_release_writes_its_line_and_no_acted_line() {
    let (p, w) = release_place();
    *w.script.releases.borrow_mut() = vec![exit(1)];
    check(&p, &w);
    assert_eq!(
        p.lines(),
        vec![
            "idle failed step=release host=alpha reason=lease release exited 1.",
            "alive acted project=beta platform=linux/arm64 last=2026-12-01T09:00:00Z released=1 of=1"
        ]
    );
}

/// T10: exit 3, `not_found`, counts as released.
#[test]
fn t10_a_release_exiting_3_counts_as_released() {
    let (p, w) = release_place();
    *w.script.releases.borrow_mut() = vec![exit(3)];
    check(&p, &w);
    assert_eq!(
        p.lines(),
        vec![
            "alive acted project=alpha platform=linux/arm64 last=2026-12-01T09:00:00Z released=2 of=2",
            "alive acted project=beta platform=linux/arm64 last=2026-12-01T09:00:00Z released=1 of=1"
        ]
    );
}

#[test]
fn a_release_past_its_bound_fails_step_release() {
    let p = stale_place();
    let w = demo_running();
    *w.script.releases.borrow_mut() = vec![Err(IdleRunError::PastBound)];
    check(&p, &w);
    assert_eq!(
        p.lines(),
        vec![
            "idle failed step=release host=demo reason=lease release did not end within 120 seconds."
        ]
    );
}

#[test]
fn no_lease_cli_beside_the_keeper_fails_step_release() {
    let p = stale_place();
    std::fs::remove_file(p.root.join("bin").join("agentspace.exe")).unwrap();
    let w = demo_running();
    check(&p, &w);
    assert_eq!(
        p.lines(),
        vec![
            "idle failed step=release host=demo reason=The lease program is not installed beside this program."
        ]
    );
}

// ---------------------------------------------------------------------------------------------
// The records again, just before a host's first release (#0432's review): `status -All` and the
// read can take minutes, and what the lease CLI recorded meanwhile MUST NOT be lost.

/// While `status -All` runs, `leases.json` becomes these records.
fn during_status_all(p: &Place, w: &World, leases: Vec<Lease>) {
    let state = p.state.clone();
    *w.script.during_status_all.borrow_mut() = Some(Box::new(move || {
        write_leases(&state, &leases);
    }));
}

/// A `lease touch` (or a `renew`) recorded while `status -All` runs keeps the host: no release
/// and no line. The plant ka17 MUST fail this.
#[test]
fn reread_a_touch_written_while_status_all_runs_keeps_the_host() {
    let p = stale_place();
    let w = demo_running();
    during_status_all(
        &p,
        &w,
        vec![
            lease(1).touched(5 * MINUTE),
            lease(2),
            lease(3).state("released"),
        ],
    );
    check(&p, &w);
    assert_eq!(
        (w.script.kinds(), p.lines()),
        (
            vec!["status-all", "status-host", "ssh"],
            Vec::<String>::new()
        )
    );
}

/// A lease released by hand while `status -All` runs is not released again, and `of=` counts only
/// the lease still live.
#[test]
fn reread_a_lease_released_by_hand_meanwhile_is_not_released_again() {
    let p = stale_place();
    let w = demo_running();
    during_status_all(
        &p,
        &w,
        vec![
            lease(1).state("released"),
            lease(2),
            lease(3).state("released"),
        ],
    );
    check(&p, &w);
    assert_eq!(
        (w.script.released(), p.lines()),
        (
            vec![id(2)],
            vec![
                "alive acted project=demo platform=linux/arm64 last=2026-12-01T09:00:00Z released=1 of=1"
                    .to_string()
            ]
        )
    );
}

/// Every lease of the host released by hand meanwhile: nothing is released, and no line.
#[test]
fn reread_a_host_with_no_live_lease_left_is_passed_by_with_no_line() {
    let p = stale_place();
    let w = demo_running();
    during_status_all(
        &p,
        &w,
        vec![
            lease(1).state("released"),
            lease(2).state("released"),
            lease(3).state("released"),
        ],
    );
    check(&p, &w);
    assert_eq!(
        (w.script.released(), p.lines()),
        (Vec::<String>::new(), Vec::<String>::new())
    );
}

/// A touch of the first host alone keeps it, and the second, still stale, is released.
#[test]
fn reread_a_touch_keeps_its_own_host_alone() {
    let (p, w) = two_hosts();
    during_status_all(
        &p,
        &w,
        vec![
            lease(1).on("alpha").touched(5 * MINUTE),
            lease(2).on("beta"),
        ],
    );
    check(&p, &w);
    assert_eq!(w.script.released(), vec![id(2)]);
}

/// A state file that cannot be read at the second read: one `step=leases` line, and nothing more
/// is released in the check, the next host included (D153 F13: no act on a guess).
#[test]
fn reread_an_unreadable_state_file_releases_nothing_more() {
    let (p, w) = two_hosts();
    let state = p.state.clone();
    *w.script.during_status_all.borrow_mut() = Some(Box::new(move || {
        std::fs::write(state.join("leases.json"), b"{ not json").unwrap();
    }));
    check(&p, &w);
    assert_eq!(
        (w.script.kinds(), p.lines()),
        (
            vec!["status-all", "status-host", "ssh"],
            vec![
                "idle failed step=leases reason=Lease state could not be read: the state file is not valid"
                    .to_string()
            ]
        )
    );
}

// ---------------------------------------------------------------------------------------------
// D252 A2: a pending lease that nobody has touched for an hour is released by its own record.

/// `released` leases of `demo` on `linux/arm64`, whose newest proof was 09:00.
fn acted_at_nine(released: usize) -> String {
    format!(
        "alive acted project=demo platform=linux/arm64 last=2026-12-01T09:00:00Z released={released} of={released}"
    )
}

/// 59 minutes and 59 seconds keep it, and 60 minutes release it, by `created_at` and by `touched_at`.
#[test]
fn untouched_a_pending_lease_is_kept_under_the_hour_and_released_at_it() {
    for (l, released) in [
        (lease(1).created(59 * MINUTE), false),
        (lease(1).created(HOUR - 1000), false),
        (lease(1).created(HOUR), true),
        (lease(1).touched(59 * MINUTE), false),
        (lease(1).touched(HOUR), true),
    ] {
        let (created, touched) = (l.created_ago, l.touched_ago);
        let p = place();
        p.leases(&[l.state("pending")]);
        let w = demo_running();
        check(&p, &w);
        let expected = if released { vec!["release"] } else { vec![] };
        assert_eq!(w.script.kinds(), expected, "{created} {touched:?}");
        assert_eq!(p.lines().len(), expected.len(), "{created} {touched:?}");
    }
}

/// It goes before the host's own proof is asked for, with a line of its own, and the ready lease beside
/// it is judged as if it were not there: here a session at work on the host keeps it.
#[test]
fn untouched_a_pending_lease_goes_while_a_session_works_on_the_host() {
    let p = place();
    p.leases(&[lease(1), lease(2).state("pending")]);
    let w = demo_running();
    *w.script.ssh.borrow_mut() = read(Some(5 * MINUTE), None);
    check(&p, &w);
    assert_eq!(
        w.script.kinds(),
        vec!["release", "status-all", "status-host", "ssh"]
    );
    assert_eq!(w.script.released(), vec![id(2)]);
    assert_eq!(p.lines(), vec![acted_at_nine(1)]);
}

/// A lease touched beside it holds the host, and not the lease that nobody touched.
#[test]
fn untouched_a_pending_lease_goes_beside_a_touched_ready_one() {
    let p = place();
    p.leases(&[lease(1).touched(MINUTE), lease(2).state("pending")]);
    let w = demo_running();
    check(&p, &w);
    assert_eq!(w.script.kinds(), vec!["release"]);
    assert_eq!(w.script.released(), vec![id(2)]);
}

/// And a stale one never makes its host's ready lease any younger or older: both go, each by its own
/// rule, with a line each.
#[test]
fn untouched_a_stale_host_beside_it_is_judged_as_before() {
    let p = place();
    p.leases(&[lease(1), lease(2).state("pending").touched(HOUR)]);
    let w = demo_running();
    check(&p, &w);
    assert_eq!(w.script.released(), vec![id(2), id(1)]);
    assert_eq!(
        p.lines(),
        vec![
            "alive acted project=demo platform=linux/arm64 last=2026-12-01T11:00:00Z released=1 of=1"
                .to_string(),
            acted_at_nine(1),
        ]
    );
}

/// A fresh pending lease is still a live lease, and proof for its host.
#[test]
fn untouched_a_fresh_pending_lease_still_keeps_its_host() {
    let p = place();
    p.leases(&[lease(1), lease(2).state("pending").created(59 * MINUTE)]);
    let w = demo_running();
    check(&p, &w);
    assert!(w.script.calls().is_empty());
}

/// Whether its host is there or not (D252 A2): not reported, stopped, and a `status -All` that fails.
/// No `status -All` is even asked when it was the only lease.
#[test]
fn untouched_a_pending_lease_goes_whatever_its_host_is() {
    let p = place();
    p.leases(&[lease(1).state("pending")]);
    let w = World::new();
    check(&p, &w);
    assert_eq!(w.script.kinds(), vec!["release"]);
    assert_eq!(p.lines(), vec![acted_at_nine(1)]);

    for (answer, line) in [
        (
            stderr(0, ""),
            "idle failed step=host host=demo reason=The host is not in the status report.",
        ),
        (
            exit(1),
            "idle failed step=status reason=status -All exited 1.",
        ),
    ] {
        let p = place();
        p.leases(&[lease(1).state("pending"), lease(2)]);
        let w = World::new();
        *w.script.status_all.borrow_mut() = answer;
        check(&p, &w);
        assert_eq!(w.script.kinds(), vec!["release", "status-all"]);
        assert_eq!(w.script.released(), vec![id(1)]);
        assert_eq!(p.lines(), vec![acted_at_nine(1), line.to_string()]);
    }
}

/// Two of one host have one line, `last=` the newer, and another host has its own.
#[test]
fn untouched_there_is_one_line_a_host() {
    let p = place();
    p.leases(&[
        lease(1).state("pending").touched(90 * MINUTE),
        lease(2).state("pending").on("beta"),
        lease(3).state("pending"),
    ]);
    let w = World::new();
    check(&p, &w);
    assert_eq!(w.script.released(), vec![id(1), id(3), id(2)]);
    assert_eq!(
        p.lines(),
        vec![
            "alive acted project=demo platform=linux/arm64 last=2026-12-01T10:30:00Z released=2 of=2",
            "alive acted project=beta platform=linux/arm64 last=2026-12-01T09:00:00Z released=1 of=1",
        ]
    );
}

/// While each release runs, `leases.json` becomes these records.
fn during_release(p: &Place, w: &World, leases: Vec<Lease>) {
    let state = p.state.clone();
    *w.script.during_release.borrow_mut() = Some(Box::new(move || {
        write_leases(&state, &leases);
    }));
}

/// A touch, a release by hand and a host that came up while an earlier release ran are each seen: the
/// lease is left.
#[test]
fn untouched_what_was_written_meanwhile_is_not_lost() {
    for second in [
        lease(2).state("pending").touched(MINUTE),
        lease(2).state("released"),
        lease(2).touched(MINUTE),
    ] {
        let state = second.state;
        let p = place();
        p.leases(&[lease(1).state("pending"), lease(2).state("pending")]);
        let w = World::new();
        during_release(&p, &w, vec![lease(1).state("released"), second]);
        check(&p, &w);
        assert_eq!(w.script.kinds(), vec!["release"], "{state}");
        assert_eq!(p.lines(), vec![acted_at_nine(1)], "{state}");
    }
}

/// A state file that cannot be read just before a release ends the check, with its line, and what was
/// released before it is said.
#[test]
fn untouched_an_unreadable_state_file_ends_the_check() {
    let p = place();
    p.leases(&[
        lease(1).state("pending"),
        lease(2).state("pending"),
        lease(3).on("beta"),
    ]);
    let w = World::new();
    let state = p.state.clone();
    *w.script.during_release.borrow_mut() = Some(Box::new(move || {
        std::fs::write(state.join("leases.json"), b"{ not json").unwrap();
    }));
    check(&p, &w);
    assert_eq!(w.script.kinds(), vec!["release"]);
    assert_eq!(
        p.lines(),
        vec![
            "idle failed step=leases reason=Lease state could not be read: the state file is not valid"
                .to_string(),
            acted_at_nine(1),
        ]
    );
}

/// A failed release: one line, that host's later pending leases are not tried, and the rest of the
/// check goes on, the other hosts' pending leases and the ready ones. The lease whose release failed is
/// none of its host's leases there. Exit 3 counts as released.
#[test]
fn untouched_a_failed_release_leaves_the_rest_of_the_check() {
    let p = place();
    p.leases(&[
        lease(1).state("pending"),
        lease(2).state("pending"),
        lease(3).state("pending").on("beta"),
        lease(4),
    ]);
    let w = demo_running();
    *w.script.releases.borrow_mut() = vec![exit(5), exit(3), exit(0)];
    check(&p, &w);
    assert_eq!(w.script.released(), vec![id(1), id(3), id(4)]);
    assert_eq!(
        p.lines(),
        vec![
            "idle failed step=release host=demo reason=lease release exited 5.".to_string(),
            "alive acted project=beta platform=linux/arm64 last=2026-12-01T09:00:00Z released=1 of=1"
                .to_string(),
            acted_at_nine(1),
        ]
    );
}

/// One released before the failure is said, and counted alone.
#[test]
fn untouched_what_was_released_before_a_failure_is_said() {
    let p = place();
    p.leases(&[lease(1).state("pending"), lease(2).state("pending")]);
    let w = World::new();
    *w.script.releases.borrow_mut() = vec![exit(0), exit(5)];
    check(&p, &w);
    assert_eq!(
        p.lines(),
        vec![
            "idle failed step=release host=demo reason=lease release exited 5.".to_string(),
            acted_at_nine(1),
        ]
    );
}

/// A keeper that is ending starts no release, and writes no line.
#[test]
fn untouched_a_keeper_that_is_ending_releases_nothing() {
    let p = place();
    p.leases(&[lease(1).state("pending")]);
    let w = World::new();
    w.ending.store(true, Ordering::SeqCst);
    check(&p, &w);
    assert_eq!((w.script.calls(), p.log()), (Vec::new(), String::new()));
}

// ---------------------------------------------------------------------------------------------
// D252 A19: a host with a live lease that no check could read for 15 minutes.

/// A whole check, as its thread runs it, begun and ended `minutes` minutes after 12:00.
fn check_at(p: &Place, w: &World, minutes: i64) {
    w.clock.ms.set(now_ms());
    w.clock.mono.set(Duration::from_secs(1000));
    w.clock.advance(minutes * MINUTE);
    idle::run_check(&p.setup(), &w.clock, w, &w.ending, &w.unreadable);
}

/// The `begun` line of `demo` at 12:`minute`, its first live lease lease 1.
fn unreadable_begun(minute: u32, reason: &str) -> String {
    format!(
        "2026-12-01T12:{minute:02}:00Z unreadable begun lease={} project=demo host=demo reason={reason}\n",
        id(1)
    )
}
fn unreadable_over(minute: u32, reason: &str) -> String {
    unreadable_begun(minute, reason).replace(" begun ", " over ")
}
const SSH_255: &str = "ssh exited 255.";

/// A stale place whose host's read fails.
fn unread_place() -> (Place, World) {
    let w = demo_running();
    *w.script.ssh.borrow_mut() = exit(255);
    (stale_place(), w)
}

/// Nothing at 14 minutes, one line at 15 with that check's own reason, none again after it, and one
/// when the host can be read again.
#[test]
fn unreadable_is_said_once_at_15_minutes_and_over_once() {
    let (p, w) = unread_place();
    for minute in [0, 5, 14] {
        check_at(&p, &w, minute);
        assert_eq!(p.attention(), "", "at {minute}");
    }
    *w.script.ssh.borrow_mut() = Err(IdleRunError::PastBound);
    check_at(&p, &w, 15);
    let begun = unreadable_begun(15, "ssh did not end within 90 seconds.");
    assert_eq!(p.attention(), begun);
    *w.script.ssh.borrow_mut() = exit(255);
    check_at(&p, &w, 20);
    assert_eq!(p.attention(), begun);
    *w.script.ssh.borrow_mut() = read(Some(0), None);
    check_at(&p, &w, 25);
    let whole = format!(
        "{begun}{}",
        unreadable_over(25, "The host is no longer unreadable.")
    );
    assert_eq!(p.attention(), whole);
    check_at(&p, &w, 30);
    assert_eq!(p.attention(), whole);
}

/// The 15 minutes run between the ends of the checks, on the monotonic clock.
#[test]
fn unreadable_counts_from_the_end_of_the_first_check() {
    let (p, w) = unread_place();
    let w = std::rc::Rc::new(w);
    // Each `status -All` takes a minute: the first check ends at 12:01.
    let clock = std::rc::Rc::downgrade(&w);
    *w.script.during_status_all.borrow_mut() = Some(Box::new(move || {
        clock.upgrade().unwrap().clock.advance(MINUTE);
    }));
    check_at(&p, &w, 0);
    *w.script.during_status_all.borrow_mut() = None;
    check_at(&p, &w, 15);
    assert_eq!(p.attention(), "", "14 minutes after the first check's end");
    check_at(&p, &w, 16);
    assert_eq!(p.attention(), unreadable_begun(16, SSH_255));
}

/// One check that read the host starts the count again.
#[test]
fn unreadable_starts_again_after_a_check_that_read_the_host() {
    let (p, w) = unread_place();
    check_at(&p, &w, 0);
    *w.script.ssh.borrow_mut() = read(Some(0), None);
    check_at(&p, &w, 5);
    *w.script.ssh.borrow_mut() = exit(255);
    check_at(&p, &w, 10);
    check_at(&p, &w, 24);
    assert_eq!(p.attention(), "");
    check_at(&p, &w, 25);
    assert_eq!(p.attention(), unreadable_begun(25, SSH_255));
}

/// A failed `status -All` leaves every stale host unread, and no other: beta's lease is fresh.
#[test]
fn unreadable_counts_a_failed_status_for_every_stale_host() {
    let p = place();
    p.leases(&[
        lease(1),
        lease(2).on("beta").touched(-HOUR),
        lease(3).platform("linux/amd64"),
    ]);
    let w = World::new();
    *w.script.status_all.borrow_mut() = exit(7);
    check_at(&p, &w, 0);
    check_at(&p, &w, 15);
    assert_eq!(
        p.attention(),
        format!(
            "{}2026-12-01T12:15:00Z unreadable begun lease={} project=demo host=demo.linux-amd64 \
             reason=status -All exited 7.\n",
            unreadable_begun(15, "status -All exited 7."),
            id(3)
        )
    );
}

/// A check that cannot read the leases, one that stops on a panic and one that the keeper's end cuts
/// short change nothing: the count goes on, and an open one is not over.
#[test]
fn unreadable_is_not_changed_by_a_check_that_did_not_end() {
    let broken = |p: &Place, w: &World, minute: i64| {
        let leases = std::fs::read(p.state.join("leases.json")).unwrap();
        std::fs::write(p.state.join("leases.json"), b"{ not json").unwrap();
        check_at(p, w, minute);
        std::fs::write(p.state.join("leases.json"), leases).unwrap();
        w.script.panics.set(true);
        check_at(p, w, minute);
        w.script.panics.set(false);
        w.ending.store(true, Ordering::SeqCst);
        check_at(p, w, minute);
        w.ending.store(false, Ordering::SeqCst);
    };
    let (p, w) = unread_place();
    check_at(&p, &w, 0);
    broken(&p, &w, 5);
    check_at(&p, &w, 15);
    assert_eq!(p.attention(), unreadable_begun(15, SSH_255));
    broken(&p, &w, 20);
    assert_eq!(p.attention(), unreadable_begun(15, SSH_255));
}

/// A failed release is not a host that could not be read.
#[test]
fn unreadable_does_not_count_a_failed_release() {
    let p = stale_place();
    let w = demo_running();
    for minute in [0, 15] {
        *w.script.releases.borrow_mut() = vec![exit(5)];
        check_at(&p, &w, minute);
    }
    assert_eq!(p.lines().len(), 2);
    assert_eq!(p.attention(), "");
}

/// It is over when the host has no live lease any more: ended by hand, and released by the check that
/// could read it at last.
#[test]
fn unreadable_is_over_with_the_last_live_lease() {
    let over = format!(
        "{}{}",
        unreadable_begun(15, SSH_255),
        unreadable_over(20, "The host has no live lease any more.")
    );
    for by_hand in [true, false] {
        let (p, w) = unread_place();
        check_at(&p, &w, 0);
        check_at(&p, &w, 15);
        if by_hand {
            p.leases(&[lease(1).state("released")]);
        } else {
            *w.script.ssh.borrow_mut() = read(None, None);
        }
        check_at(&p, &w, 20);
        assert_eq!(p.attention(), over, "by hand: {by_hand}");
    }
}

/// A second keeper over the same log says nothing twice, and says when it is over.
#[test]
fn unreadable_is_not_said_again_by_a_second_keeper() {
    let (p, w) = unread_place();
    check_at(&p, &w, 0);
    check_at(&p, &w, 15);
    let second = demo_running();
    *second.script.ssh.borrow_mut() = exit(255);
    check_at(&p, &second, 20);
    check_at(&p, &second, 40);
    assert_eq!(p.attention(), unreadable_begun(15, SSH_255));
    *second.script.ssh.borrow_mut() = read(Some(0), None);
    check_at(&p, &second, 45);
    assert_eq!(
        p.attention(),
        format!(
            "{}{}",
            unreadable_begun(15, SSH_255),
            unreadable_over(45, "The host is no longer unreadable.")
        )
    );
}

// ---------------------------------------------------------------------------------------------
// T12 and T13: the read.

/// T12: a time line alone.
#[test]
fn t12_a_read_of_a_time_alone() {
    assert_eq!(
        idle::parse_remote(b"\"timestamp\":\"2026-12-01T09:00:00.789Z\"\nread-ok\n"),
        Ok(HostRead {
            time: idle::parse_ms("2026-12-01T09:00:00Z"),
            alive: None
        })
    );
}

/// T12: an alive line alone.
#[test]
fn t12_a_read_of_an_alive_line_alone() {
    assert_eq!(
        idle::parse_remote(b"alive 1796115600\nread-ok\n"),
        Ok(HostRead {
            time: None,
            alive: Some(1_796_115_600_000)
        })
    );
}

/// T12: both, the time first.
#[test]
fn t12_a_read_of_both() {
    assert_eq!(
        idle::parse_remote(b"\"timestamp\":\"2026-12-01T09:00:00Z\"\nalive 1796115601\nread-ok\n"),
        Ok(HostRead {
            time: idle::parse_ms("2026-12-01T09:00:00Z"),
            alive: Some(1_796_115_601_000)
        })
    );
}

/// T12: neither: a readable host with no host proof.
#[test]
fn t12_a_read_of_neither_is_no_host_proof() {
    assert_eq!(idle::parse_remote(b"read-ok\n"), Ok(HostRead::default()));
}

/// T12: a bad alive line.
#[test]
fn t12_a_bad_alive_line_is_unreadable() {
    for bad in [
        "alive \nread-ok\n",
        "alive -5\nread-ok\n",
        "alive 12.5\nread-ok\n",
        "alive 1 2\nread-ok\n",
        "alive 1\nalive 2\nread-ok\n",
        "alive 1234567890123456789\nread-ok\n",
    ] {
        assert_eq!(
            idle::parse_remote(bad.as_bytes()),
            Err("The read gave an alive line that is not a time.".to_string()),
            "{bad:?}"
        );
    }
}

/// T12: a line after `read-ok`, or no `read-ok`, is unreadable.
#[test]
fn t12_a_line_after_read_ok_is_unreadable() {
    for bad in ["read-ok\nalive 1\n", "alive 1\n", "", "read-ok\n\n"] {
        assert_eq!(
            idle::parse_remote(bad.as_bytes()),
            Err("The read gave no read-ok line.".to_string()),
            "{bad:?}"
        );
    }
}

/// T12: a time after the alive line, or two times, is not the form.
#[test]
fn t12_lines_out_of_order_are_unreadable() {
    for bad in [
        "alive 1\n\"timestamp\":\"2026-12-01T09:00:00Z\"\nread-ok\n",
        "\"timestamp\":\"2026-12-01T09:00:00Z\"\n\"timestamp\":\"2026-12-01T09:00:00Z\"\nread-ok\n",
        "\"timestamp\":\"2026-12-01T09:00:00\"\nread-ok\n",
    ] {
        assert_eq!(
            idle::parse_remote(bad.as_bytes()),
            Err("The read gave a line that is not a time.".to_string()),
            "{bad:?}"
        );
    }
}

/// T12: CRLF reads as LF.
#[test]
fn t12_crlf_reads_as_lf() {
    assert_eq!(
        idle::parse_remote(b"\"timestamp\":\"2026-12-01T09:00:00Z\"\r\nalive 7\r\nread-ok\r\n"),
        Ok(HostRead {
            time: idle::parse_ms("2026-12-01T09:00:00Z"),
            alive: Some(7000)
        })
    );
}

/// T13: the remote command, exactly (D156 T10, S5; D197 L1, L2).
#[test]
fn t13_the_remote_command_is_exact() {
    assert_eq!(
        idle::remote_command(),
        concat!(
            "{ find -H ~/.claude/projects -name '*.jsonl' -mmin -120 -print0 2>/dev/null | ",
            r#"xargs -0 -r grep -a -h -o '"timestamp":"[^"]*Z"'; "#,
            "find -H ~/.codex/sessions ~/.codex/archived_sessions -type f -name '*.jsonl' ",
            "-mmin -120 -print0 2>/dev/null | xargs -0 -r grep -a -h -o -E ",
            r#"'"timestamp":"[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])"#,
            r#"T([01][0-9]|2[0-3])(:[0-5][0-9]){2}(\.[0-9]{1,9})?Z"'; } | sort | tail -1; "#,
            r#"{ stat -c "alive $(printf '\045')Y" /var/lib/agentspace/alive; "#,
            "find -H ~/.codex -maxdepth 1 -type f -name 'thread_history*.sqlite-wal' -size +0c ",
            r#"-exec stat -c "alive $(printf '\045')Y" {} +; } 2>/dev/null "#,
            "| sort -n -k 2 | tail -1; echo read-ok"
        )
    );
}

/// The ssh read can be given to a batch stand-in (#0432's review): every argument of it, the remote
/// included, passes `cmd_line`, which refuses a `%`. This runs on every target, so a `%` put back in
/// the remote fails here on Linux, before a Windows case would find it.
#[test]
fn the_ssh_reads_arguments_pass_cmd_quoting() {
    let mut args = vec![r"C:\stand-ins\idle-ssh-stub.cmd".to_string()];
    args.extend(idle::SSH_OPTIONS.iter().map(|o| (*o).to_string()));
    args.push("agentspace-host.demo".to_string());
    args.push(idle::remote_command());
    assert!(
        idle::cmd_line(&args).is_some(),
        "An argument of the ssh read holds a percent sign or a control character."
    );
}

// ---------------------------------------------------------------------------------------------
// T17: the ssh read's arguments (D156 T11).

/// T17: ssh gets exactly ten arguments: four `-o` pairs, `SetEnv=AGENTSPACE_NO_PROOF=1` last of
/// them, then the alias and the remote.
#[test]
fn t17_the_ssh_read_sends_exactly_its_ten_arguments() {
    let p = stale_place();
    let w = demo_running();
    check(&p, &w);
    assert_eq!(
        w.script.of("ssh")[0].args,
        vec![
            "-o".to_string(),
            "BatchMode=yes".to_string(),
            "-o".to_string(),
            "ClearAllForwardings=yes".to_string(),
            "-o".to_string(),
            "ConnectTimeout=30".to_string(),
            "-o".to_string(),
            "SetEnv=AGENTSPACE_NO_PROOF=1".to_string(),
            "agentspace-host.demo".to_string(),
            idle::remote_command()
        ]
    );
}

/// `status -Host <project> -Quiet`, exactly, before the read of a `linux/arm64` host: no `-Platform`.
#[test]
fn status_host_names_the_project_and_is_quiet_on_linux_arm64() {
    let p = stale_place();
    let w = demo_running();
    check(&p, &w);
    assert_eq!(
        w.script.of("status-host")[0].args,
        vec!["status", "-Host", "demo", "-Quiet"]
    );
}

/// The `status -Host` and ssh arguments of the read of `demo`'s host on `platform`.
fn read_calls(platform: &'static str, name: &str) -> (Vec<String>, Vec<String>) {
    let p = place();
    p.leases(&[lease(1).platform(platform)]);
    let w = World::new();
    w.reports(&[(name, Some(platform), "running")]);
    check(&p, &w);
    assert_eq!(
        w.script.kinds(),
        vec!["status-all", "status-host", "ssh", "release"],
        "{platform}"
    );
    (
        w.script.of("status-host")[0].args.clone(),
        w.script.of("ssh")[0].args.clone(),
    )
}

/// D206 W3: off `linux/arm64`, `status -Host <project> -Platform <os/arch> -Quiet`. The `-Host`
/// value is in the project form the operator asks for, which holds no `.`; the host's name is not.
// Plants: ka30-windows-left, ka31-linux-amd64-left, ka32-host-name-passed.
#[test]
fn status_host_gives_the_project_and_the_platform_off_linux_arm64() {
    for (platform, name) in OFF_ARM64 {
        let (status, _) = read_calls(platform, name);
        assert!(
            agentspace_hosts::is_normalized_project(&status[2]),
            "The operator refuses this -Host value: {}",
            status[2]
        );
        assert!(!agentspace_hosts::is_normalized_project(name));
        assert_eq!(
            status,
            vec!["status", "-Host", "demo", "-Platform", platform, "-Quiet"]
        );
    }
}

/// D206 W3: and ssh gets the ten arguments of T17, the alias the host's own; the remote is the
/// `linux/arm64` one for `linux/amd64`, and the Windows script's line for `windows/amd64`.
// Plants: ka30-windows-left, ka31-linux-amd64-left, ka33-linux-remote-to-windows.
#[test]
fn the_ssh_read_off_linux_arm64_sends_its_own_alias_and_remote() {
    let windows = idle::windows_remote_command(idle::WINDOWS_READ).unwrap();
    for ((platform, name), remote) in OFF_ARM64.into_iter().zip([idle::remote_command(), windows]) {
        let (_, ssh) = read_calls(platform, name);
        assert_eq!(
            ssh,
            vec![
                "-o".to_string(),
                "BatchMode=yes".to_string(),
                "-o".to_string(),
                "ClearAllForwardings=yes".to_string(),
                "-o".to_string(),
                "ConnectTimeout=30".to_string(),
                "-o".to_string(),
                "SetEnv=AGENTSPACE_NO_PROOF=1".to_string(),
                format!("agentspace-host.{name}"),
                remote
            ],
            "{platform}"
        );
    }
}

/// The script a line made by the encoder carries, decoded by this test's own decoder. What comes
/// before the script is `agentspace-windows`' to fix, and its own tests'.
fn decoded(line: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    assert!(
        line.starts_with("C:/Progra~1/PowerShell/7/pwsh.exe "),
        "PowerShell 7 runs it"
    );
    let (_, b64) = line
        .split_once(" -EncodedCommand ")
        .expect("The script comes encoded");
    assert_eq!(b64.len() % 4, 0, "Whole groups");
    let mut bytes = Vec::new();
    for group in b64.as_bytes().chunks(4) {
        let word = group.iter().fold(0u32, |word, c| {
            let value = ALPHABET.iter().position(|a| a == c).expect("Base64");
            (word << 6) | u32::try_from(value).unwrap()
        });
        bytes.extend_from_slice(&word.to_be_bytes()[1..]);
    }
    let units: Vec<u16> = bytes
        .chunks(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    String::from_utf16(&units).expect("UTF-16LE")
}

/// D206 W3: the line carries the script whole, and nothing but the one or two spaces the encoder may
/// add at its end.
#[test]
fn the_windows_line_carries_the_script() {
    let script = decoded(&idle::remote_for("windows/amd64").unwrap());
    assert_eq!(script.trim_end_matches(' '), idle::WINDOWS_READ);
    assert!(script.len() - idle::WINDOWS_READ.len() <= 2);
}

/// D206 W3: the line can be given to a batch stand-in for ssh, whatever its path: it holds nothing
/// cmd.exe reads, and cmd's own line, with a stand-in at a 260-character path, stays under cmd's
/// 8,191 characters.
#[test]
fn the_windows_line_passes_cmd_quoting_and_cmds_limit() {
    let remote = idle::remote_for("windows/amd64").unwrap();
    assert!(
        !remote.contains(['%', '=', '"', '\'']) && !remote.chars().any(char::is_control),
        "The line holds a character a shell would read."
    );
    let stub = format!(r"C:\{}\ssh-stub.cmd", "s".repeat(260 - 16));
    assert_eq!(stub.len(), 260);
    let mut args = vec![stub];
    args.extend(idle::SSH_OPTIONS.iter().map(|o| (*o).to_string()));
    // The longest alias: a project of 32 characters.
    args.push(format!("agentspace-host.{}.windows-amd64", "p".repeat(32)));
    args.push(remote);
    let line = idle::cmd_line(&args).expect("Every argument passes cmd quoting");
    let whole = format!(r"C:\Windows\System32\cmd.exe /d /c {line}");
    assert!(whole.len() < 8191, "{} characters", whole.len());
}

/// The numbers and the path the script writes out are the constants they stand for, and it has no
/// other exit of its own.
// Plant: the constant is 4.
#[test]
fn the_windows_scripts_window_exit_and_proof_file_are_the_constants() {
    assert_eq!(idle::WINDOWS_READ.matches("exit").count(), 1);
    for text in [
        format!("catch {{ exit {} }}", idle::TRANSCRIPT_UNREADABLE_EXIT),
        format!(".AddMinutes(-{})", idle::TRANSCRIPT_WINDOW_MINUTES),
        format!(r"'{}\alive'", agentspace_windows::PROGRAM_DATA),
    ] {
        assert_eq!(idle::WINDOWS_READ.matches(&text).count(), 1, "{text}");
    }
}

/// A script too long for one line is a reason in words, never a panic.
#[test]
fn a_windows_script_too_long_to_send_is_a_reason() {
    assert_eq!(
        idle::windows_remote_command(&"x".repeat(4000)),
        Err("The read is too long to send to the host as one command.".to_string())
    );
}

#[test]
fn the_ssh_read_is_minus_ssh_exe_without_its_seam() {
    let p = stale_place();
    let w = demo_running();
    check(&p, &w);
    assert_eq!(w.script.of("ssh")[0].program, p.ssh);
}

#[test]
fn the_ssh_seam_wins_over_minus_ssh_exe() {
    let mut p = stale_place();
    let named = p.home.join("ssh-stand-in.exe");
    std::fs::write(&named, b"stand-in").unwrap();
    p.var(idle::IDLE_SSH_CMD, named.clone());
    let w = demo_running();
    check(&p, &w);
    assert_eq!(w.script.of("ssh")[0].program, named);
}

/// D171 G2, D172 K3: over a check that starts all four kinds of program, `AGENTSPACE_NO_START=1` goes
/// to the ssh read alone, and no other program is given any variable of the check's.
// Plants: ka18-no-start-missing, ka19-no-start-everywhere.
#[test]
fn the_ssh_read_alone_is_told_to_start_no_host() {
    let p = stale_place();
    let w = demo_running();
    check(&p, &w);
    let no_start = vec![("AGENTSPACE_NO_START".to_string(), "1".to_string())];
    let got: Vec<_> = w
        .script
        .calls()
        .into_iter()
        .map(|c| (c.kind(), c.env))
        .collect();
    assert_eq!(
        got,
        vec![
            ("status-all", vec![]),
            ("status-host", vec![]),
            ("ssh", no_start),
            ("release", vec![]),
            ("release", vec![]),
        ]
    );
}

/// D172 K8: the keeper's end may cut short every read, and no release.
// Plant: ka23-end-cuts-a-release.
#[test]
fn every_read_may_be_cut_short_and_no_release() {
    let p = stale_place();
    let w = demo_running();
    check(&p, &w);
    let got: Vec<_> = w
        .script
        .calls()
        .iter()
        .map(|c| (c.kind(), c.cut_short))
        .collect();
    assert_eq!(
        got,
        vec![
            ("status-all", true),
            ("status-host", true),
            ("ssh", true),
            ("release", false),
            ("release", false),
        ]
    );
}

#[test]
fn a_program_runs_in_the_home_folder() {
    let p = stale_place();
    let w = demo_running();
    check(&p, &w);
    assert!(w.script.calls().iter().all(|c| c.cwd == p.home));
}

// ---------------------------------------------------------------------------------------------
// T14: the lease state.

/// T14: no live lease: no line and no program.
#[test]
fn t14_no_live_lease_writes_no_line_and_starts_no_program() {
    let p = place();
    p.leases(&[
        lease(1).state("released"),
        lease(2).state("released").resident(),
    ]);
    let w = demo_running();
    check(&p, &w);
    assert_eq!(
        (w.script.kinds(), p.state.join("idle.log").exists()),
        (Vec::<&str>::new(), false)
    );
}

/// T14: a missing lease state file is no live lease.
#[test]
fn t14_a_missing_lease_state_is_no_live_lease() {
    let p = place();
    let w = demo_running();
    check(&p, &w);
    assert_eq!(
        (w.script.kinds(), p.state.join("idle.log").exists()),
        (Vec::<&str>::new(), false)
    );
}

/// A ready lease past its `expires_at` is not live.
#[test]
fn a_ready_lease_past_its_expiry_is_not_live() {
    let p = place();
    p.leases(&[lease(1)]);
    let w = demo_running();
    w.clock.advance(25 * HOUR);
    check(&p, &w);
    assert!(w.script.calls().is_empty());
}

#[test]
fn a_lease_state_that_is_not_valid_fails_step_leases_and_starts_no_program() {
    let p = place();
    std::fs::write(p.state.join("leases.json"), b"{not json").unwrap();
    let w = demo_running();
    check(&p, &w);
    assert_eq!(
        (p.lines(), w.script.kinds()),
        (
            vec![
                "idle failed step=leases reason=Lease state could not be read: the state file is not valid"
                    .to_string()
            ],
            Vec::<&str>::new()
        )
    );
}

// ---------------------------------------------------------------------------------------------
// The lines.

/// No line holds a lease ID, an alias or a path.
#[test]
fn no_line_holds_a_lease_id_an_alias_or_a_path() {
    let (p, w) = release_place();
    *w.script.sshs.borrow_mut() = vec![exit(255)];
    check(&p, &w);
    let log = p.log();
    assert_eq!(log.lines().count(), 2, "{log}");
    for n in 1..=3 {
        assert!(!log.contains(&id(n)[..8]), "{log}");
    }
    assert!(!log.contains("agentspace-"), "{log}");
    assert!(!log.contains(&*p.root.to_string_lossy()), "{log}");
}

/// Every line has one of the two forms, and no warning or old `idle acted` line is written.
#[test]
fn every_line_has_one_of_the_forms() {
    let (p, w) = release_place();
    *w.script.sshs.borrow_mut() = vec![exit(255)];
    check(&p, &w);
    for line in p.log().lines() {
        let (time, rest) = line.split_once(' ').unwrap();
        assert!(agentspace_state::parse_time(time).is_some(), "{line}");
        assert!(
            rest.starts_with("alive acted project=") || rest.starts_with("idle failed step="),
            "{line}"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Each call's bound (P2, P7).

fn bound_of(kind: &str) -> Duration {
    let p = stale_place();
    let w = demo_running();
    check(&p, &w);
    w.script.of(kind)[0].bound
}

#[test]
fn status_all_is_bounded_at_120_seconds() {
    assert_eq!(
        (bound_of("status-all"), STATUS_ALL_BOUND),
        (Duration::from_secs(120), Duration::from_secs(120))
    );
}

#[test]
fn status_host_is_bounded_at_60_seconds() {
    assert_eq!(
        (bound_of("status-host"), STATUS_HOST_BOUND),
        (Duration::from_secs(60), Duration::from_secs(60))
    );
}

#[test]
fn the_ssh_read_is_bounded_at_90_seconds() {
    assert_eq!(
        (bound_of("ssh"), SSH_BOUND),
        (Duration::from_secs(90), Duration::from_secs(90))
    );
}

#[test]
fn a_release_is_bounded_at_120_seconds() {
    assert_eq!(
        (bound_of("release"), RELEASE_BOUND),
        (Duration::from_secs(120), Duration::from_secs(120))
    );
}

// ---------------------------------------------------------------------------------------------
// The parsers.

#[test]
fn a_time_takes_a_fraction_of_one_to_nine_digits() {
    assert_eq!(
        [
            "2026-12-01T09:00:00Z",
            "2026-12-01T09:00:00.5Z",
            "2026-12-01T09:00:00.123456789Z"
        ]
        .map(idle::parse_ms),
        [
            Some(1_796_115_600_000),
            Some(1_796_115_600_500),
            Some(1_796_115_600_123)
        ]
    );
}

#[test]
fn a_time_without_its_z_or_with_an_empty_fraction_is_not_one() {
    assert_eq!(
        [
            "2026-12-01T09:00:00",
            "2026-12-01T09:00:00.Z",
            "2026-12-01T09:00:00.1234567890Z",
            "2026-02-30T09:00:00Z"
        ]
        .map(idle::parse_ms),
        [None, None, None, None]
    );
}

/// D156 T10, S3; D191 I4: each host's platform and state, running, stopped, another or none.
#[test]
fn status_all_gives_each_host_its_platform_and_state() {
    let text = "Host      a (agentspace-host-a), ready\nInstance  i-1\nState     running\nLeases    1 live\nHost      a.linux-amd64 (x), ready\nPlatform  linux/amd64\nState     stopped\nHost      b (agentspace-host-b), creating\nInstance  none recorded\nHost      c (agentspace-host-c), ready\nState     stopping\n";
    let hosts = idle::parse_status_all(text.as_bytes());
    assert_eq!(
        hosts
            .iter()
            .map(|h| (h.name.as_str(), h.platform.as_deref(), h.state))
            .collect::<Vec<_>>(),
        vec![
            ("a", None, Reported::Running),
            ("a.linux-amd64", Some("linux/amd64"), Reported::Stopped),
            ("b", None, Reported::Missing),
            ("c", None, Reported::Other),
        ]
    );
}

#[test]
fn a_state_line_with_more_after_running_is_not_running() {
    let text = "Host      a (agentspace-host-a), ready\nState     running (since 1h)\n";
    assert_eq!(
        idle::parse_status_all(text.as_bytes())[0].state,
        Reported::Other
    );
}

#[test]
fn a_crlf_report_reads_as_lf() {
    let text = "Host      a (agentspace-host-a), ready\r\nState     stopped\r\n";
    assert_eq!(
        idle::parse_status_all(text.as_bytes())[0].state,
        Reported::Stopped
    );
}

#[test]
fn cmd_quoting_doubles_quotes_and_wraps_the_whole() {
    let args = [r"C:\a b\s.cmd".to_string(), r#"x"y|z"#.to_string()];
    assert_eq!(
        idle::cmd_line(&args),
        Some(r#"""C:\a b\s.cmd" "x""y|z"""#.to_string())
    );
}

#[test]
fn cmd_quoting_refuses_a_percent_sign() {
    assert_eq!(idle::cmd_line(&["%PATH%".to_string()]), None);
}

/// The live hosts, in the file's order of first appearance, each with its newest recorded proof.
#[test]
fn live_hosts_group_by_host_in_first_appearance_order() {
    let p = place();
    p.leases(&[
        lease(1).on("zeta").touched(2 * HOUR),
        lease(2).on("alpha"),
        lease(3).on("zeta").created(90 * MINUTE),
        lease(4).on("alpha").state("released"),
    ]);
    let file = agentspace_state::read(&p.state).unwrap();
    let hosts = idle::live_hosts(&file.leases, now_ms());
    assert_eq!(
        hosts
            .iter()
            .map(|h| (h.name.as_str(), h.ids.clone(), h.recorded_ms))
            .collect::<Vec<_>>(),
        vec![
            ("zeta", vec![id(1), id(3)], Some(now_ms() - 90 * MINUTE)),
            ("alpha", vec![id(2)], Some(now_ms() - 3 * HOUR)),
        ]
    );
}

// ---------------------------------------------------------------------------------------------
// The cadence in a keeper (P8), T15 and T16.

/// A keeper's run in `p`, with `extra` arguments; gives its exit code and stderr.
fn keeper_err(p: &Place, w: &World, extra: &[&str]) -> (i32, String) {
    let home = p.home.clone().into_os_string();
    let state = p.state.clone().into_os_string();
    let guard = p.home.join("guard-stand-in.exe");
    std::fs::write(&guard, b"stand-in").unwrap();
    let guard = guard.into_os_string();
    let vars = p.vars.clone();
    let var = move |name: &str| -> Option<OsString> {
        match name {
            "USERPROFILE" => Some(home.clone()),
            "AGENTSPACE_STATE_DIR" => Some(state.clone()),
            "AGENTSPACE_GUARD_CMD" => Some(guard.clone()),
            _ => vars.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone()),
        }
    };
    let env = Env {
        var: &var,
        cwd: &p.root,
        own_exe: &p.own_exe,
    };
    let mut args: Vec<String> = vec!["-SshExe".into(), p.ssh.to_string_lossy().into_owned()];
    args.extend(extra.iter().map(|s| s.to_string()));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&args, &env, &w.deps(), &mut out, &mut err);
    (code, String::from_utf8_lossy(&err).into_owned())
}

fn keeper(p: &Place, w: &World, extra: &[&str]) -> i32 {
    keeper_err(p, w, extra).0
}

/// A place where every check writes one line: a stale lease on a host the report does not name.
fn line_per_check() -> Place {
    stale_place()
}

/// The one line [`line_per_check`] writes at each check.
const NOT_REPORTED_LINE: &str =
    "idle failed step=host host=demo reason=The host is not in the status report.";

/// Case I23: a one-pass run makes no check, and starts no program.
#[test]
fn a_one_pass_run_makes_no_check() {
    let p = stale_place();
    let w = demo_running();
    keeper(&p, &w, &["-Now", NOW]);
    assert_eq!(
        (p.state.join("idle.log").exists(), w.script.kinds()),
        (false, Vec::<&str>::new())
    );
}

/// A one-pass run never asks for the read of the sign-in's end; a keeper does, which shows that
/// the fake records it.
// Plant: si-one-pass-reads.
#[test]
fn a_one_pass_run_asks_for_no_read_of_the_sign_ins_end() {
    let p = stale_place();
    let w = demo_running();
    keeper(&p, &w, &["-Now", NOW]);
    assert_eq!(*w.sign_in_asks.borrow(), Vec::<&str>::new());
    keeper(&p, &w, &["-Watch", "-MaxPasses", "1"]);
    assert_eq!(*w.sign_in_asks.borrow(), vec!["start", "end"]);
}

/// A one-pass run never looks at the waiting leases; a keeper does, which shows that the fake records it.
#[test]
fn a_one_pass_run_never_looks_at_the_waiting_leases() {
    let p = stale_place();
    let w = demo_running();
    keeper(&p, &w, &["-Now", NOW]);
    assert_eq!(*w.waiting_asks.borrow(), Vec::<&str>::new());
    keeper(&p, &w, &["-Watch", "-MaxPasses", "1"]);
    assert_eq!(*w.waiting_asks.borrow(), vec!["start", "end"]);
}

/// P8: a keeper's first iteration makes a check.
#[test]
fn a_keepers_first_iteration_checks() {
    let p = line_per_check();
    let w = World::new();
    keeper(&p, &w, &["-Watch", "-MaxPasses", "1"]);
    assert_eq!(p.lines(), vec![NOT_REPORTED_LINE]);
}

/// P8: the next check is due `-IdleIntervalSeconds` after the last, just before a pass.
#[test]
fn checks_come_every_idle_interval_before_a_pass() {
    let p = line_per_check();
    let w = World::new();
    keeper(
        &p,
        &w,
        &[
            "-Watch",
            "-MaxPasses",
            "4",
            "-IntervalSeconds",
            "1",
            "-IdleIntervalSeconds",
            "2",
        ],
    );
    assert_eq!(p.lines().len(), 2);
}

/// P8: a check due in a wait is made there, once.
#[test]
fn a_check_due_in_a_wait_is_made_there() {
    let p = line_per_check();
    let w = World::new();
    keeper(
        &p,
        &w,
        &[
            "-Watch",
            "-MaxPasses",
            "2",
            "-IntervalSeconds",
            "10",
            "-IdleIntervalSeconds",
            "3",
        ],
    );
    assert_eq!(p.lines().len(), 3);
}

/// P8: the wait then runs on to the end it had.
#[test]
fn a_wait_with_a_check_keeps_its_end() {
    let p = line_per_check();
    let w = World::new();
    keeper(
        &p,
        &w,
        &[
            "-Watch",
            "-MaxPasses",
            "2",
            "-IntervalSeconds",
            "10",
            "-IdleIntervalSeconds",
            "3",
        ],
    );
    assert_eq!(
        w.clock.sleeps.borrow().clone(),
        vec![Duration::from_secs(3), Duration::from_secs(7)]
    );
}

/// P8: a check changes no exit code.
#[test]
fn a_failing_check_changes_no_exit_code() {
    let p = line_per_check();
    let w = World::new();
    assert_eq!(keeper(&p, &w, &["-Watch", "-MaxPasses", "1"]), 0);
}

/// A keeper's checks release a stale host's leases, as one check does.
#[test]
fn a_keeper_releases_a_stale_hosts_leases() {
    let p = stale_place();
    let w = demo_running();
    keeper(&p, &w, &["-Watch", "-MaxPasses", "1"]);
    assert_eq!(w.script.released(), vec![id(1), id(2)]);
}

/// T15: `-IdleSeconds`, `-IdleWarnSeconds` and `-ResidentSeconds` are unknown arguments: exit 2,
/// the usage error on stderr, and no check.
#[test]
fn t15_the_removed_arguments_are_usage_errors() {
    for name in ["-IdleSeconds", "-IdleWarnSeconds", "-ResidentSeconds"] {
        let p = stale_place();
        let w = demo_running();
        let (code, err) = keeper_err(&p, &w, &["-Watch", name, "60", "-MaxPasses", "1"]);
        assert_eq!(
            (
                code,
                err.lines().next().map(str::to_string),
                p.state.join("idle.log").exists(),
                w.script.calls().is_empty()
            ),
            (
                2,
                Some(format!("agentspace-keeper: Unknown argument '{name}'.")),
                false,
                true
            ),
            "{name}"
        );
    }
}

/// T16 (P8): a panic in the check is caught and logged as step `check`.
#[test]
fn t16_a_panic_in_the_check_is_logged_as_step_check() {
    let p = stale_place();
    let w = World::new();
    w.script.panics.set(true);
    keeper(&p, &w, &["-Watch", "-MaxPasses", "1"]);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=check reason=The check stopped on an error: Boom in status -All."]
    );
}

/// T16 (P8): and the keeper goes on.
#[test]
fn t16_a_panic_in_the_check_ends_nothing() {
    let p = stale_place();
    let w = World::new();
    w.script.panics.set(true);
    assert_eq!(keeper(&p, &w, &["-Watch", "-MaxPasses", "2"]), 0);
}

/// P3: the check's lines never reach `board-holder.log`.
#[test]
fn the_checks_lines_stay_out_of_the_keepers_log() {
    let p = line_per_check();
    let w = World::new();
    keeper(&p, &w, &["-Watch", "-MaxPasses", "1"]);
    let log = std::fs::read_to_string(p.state.join("board-holder.log")).unwrap_or_default();
    assert!(
        !log.contains("idle failed") && !log.contains("alive acted"),
        "{log}"
    );
}

// ---------------------------------------------------------------------------------------------
// The check's thread (D171 G5, D172 K8).

/// The real `ThreadIdleChecks`, whose runner is stepped by channels: each test waits for a program's
/// start and gives its answer, so the order of events is the test's own and no sleep stands for
/// one. Each wait has a generous limit, which only ends a test that fails.
mod beside {
    use super::*;
    use crate::idle::ThreadIdleChecks;
    use std::sync::Arc;
    use std::sync::atomic::AtomicU64;
    use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
    use std::time::Instant;

    /// How long a program waits for its step, and a test for an event.
    const STEP: Duration = Duration::from_secs(20);
    const LIMIT: Duration = Duration::from_secs(60);

    /// What a test tells a program under way to do.
    enum Step {
        Answer(Answer),
        Panic,
    }

    /// The scripted programs: each start is told to the test, and each then waits for its step, or
    /// for the keeper's end when the check lets it be cut short.
    struct Stepped {
        started: Mutex<Sender<&'static str>>,
        steps: Mutex<Receiver<Step>>,
        /// How each program that ended did: `answered`, or `cut` by the keeper's end.
        ended: Mutex<Vec<(&'static str, &'static str)>>,
        /// How many times a program under way has looked for the keeper's end and gone on.
        looks: AtomicU64,
    }

    impl IdleRunner for Stepped {
        fn run(&self, call: &IdleCall) -> Answer {
            let kind = Call::of(call).kind();
            let _ = self.started.lock().unwrap().send(kind);
            let steps = self.steps.lock().unwrap();
            let until = Instant::now() + STEP;
            loop {
                match steps.recv_timeout(Duration::from_millis(5)) {
                    Ok(Step::Answer(answer)) => {
                        self.ended.lock().unwrap().push((kind, "answered"));
                        return answer;
                    }
                    Ok(Step::Panic) => {
                        drop(steps);
                        panic!("Boom beside the loop.");
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return exit(98),
                }
                if call.ending.is_some_and(|e| e.load(Ordering::SeqCst)) {
                    self.ended.lock().unwrap().push((kind, "cut"));
                    return Err(IdleRunError::Ended);
                }
                self.looks.fetch_add(1, Ordering::SeqCst);
                assert!(Instant::now() < until, "no step came in time");
            }
        }
    }

    /// A clock that stands still at the fixtures' time until a test moves its monotonic half.
    struct StillClock {
        mono_s: AtomicU64,
        broken: AtomicBool,
    }

    impl Clock for StillClock {
        fn utc_now_ms(&self) -> i64 {
            now_ms()
        }
        fn monotonic(&self) -> Duration {
            assert!(!self.broken.load(Ordering::SeqCst), "The clock broke.");
            Duration::from_secs(self.mono_s.load(Ordering::SeqCst))
        }
        fn sleep(&self, _: Duration) {}
    }

    struct Beside {
        checks: ThreadIdleChecks,
        runner: Arc<Stepped>,
        clock: Arc<StillClock>,
        started: Receiver<&'static str>,
        steps: Sender<Step>,
        p: Place,
    }

    fn beside(p: Place) -> Beside {
        let (started_tx, started) = channel();
        let (steps, steps_rx) = channel();
        let runner = Arc::new(Stepped {
            started: Mutex::new(started_tx),
            steps: Mutex::new(steps_rx),
            ended: Mutex::new(Vec::new()),
            looks: AtomicU64::new(0),
        });
        let clock = Arc::new(StillClock {
            mono_s: AtomicU64::new(100),
            broken: AtomicBool::new(false),
        });
        Beside {
            checks: ThreadIdleChecks::new(runner.clone(), clock.clone()),
            runner,
            clock,
            started,
            steps,
            p,
        }
    }

    impl Beside {
        fn start(&self) {
            self.checks.start(&self.p.setup());
        }
        /// The kind of the next program started.
        fn next(&self) -> &'static str {
            self.started
                .recv_timeout(LIMIT)
                .expect("a program is started")
        }
        /// The next program is of `kind`, and gets `answer`.
        fn step(&self, kind: &str, answer: Answer) {
            assert_eq!(self.next(), kind);
            self.steps.send(Step::Answer(answer)).unwrap();
        }
        /// Waits for the check to have ended, and gives when it did.
        fn ended_at(&self) -> Duration {
            let until = Instant::now() + LIMIT;
            loop {
                if let IdleState::Ended(at) = self.checks.state() {
                    return at;
                }
                assert!(Instant::now() < until, "the check never ended");
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        /// The programs started that no test step took. Call it once the check's thread has ended.
        fn others(&self) -> Vec<&'static str> {
            self.started.try_iter().collect()
        }
        fn programs(&self) -> Vec<(&'static str, &'static str)> {
            self.runner.ended.lock().unwrap().clone()
        }
        /// Ends the keeper's checks on another thread while a release is under way: once the end has
        /// begun and the release has looked twice since, so that one that could be cut short has
        /// been, it gets `answer`. Says whether the end was still waiting until then.
        fn end_during_release(&self, answer: Answer) -> bool {
            let checks = &self.checks;
            std::thread::scope(|s| {
                let end = s.spawn(|| checks.end());
                let until = Instant::now() + LIMIT;
                while !checks.is_ending() {
                    assert!(Instant::now() < until, "the end never began");
                    std::thread::sleep(Duration::from_millis(1));
                }
                let (looks, ended) = (&self.runner.looks, self.programs().len());
                let from = looks.load(Ordering::SeqCst);
                while looks.load(Ordering::SeqCst) < from + 2 && self.programs().len() == ended {
                    assert!(Instant::now() < until, "the release never looked");
                    std::thread::sleep(Duration::from_millis(1));
                }
                let waited = !end.is_finished();
                let _ = self.steps.send(Step::Answer(answer));
                end.join().unwrap();
                waited
            })
        }
    }

    /// `status -All` reports these hosts, each in `state`.
    fn all(hosts: &[&str], state: &str) -> Answer {
        let hosts: Vec<_> = hosts.iter().map(|h| (*h, None, state)).collect();
        stderr(0, &report(&hosts))
    }

    /// A check under way beside a place of the given leases on stopped hosts, its first release
    /// started and waiting for its step.
    fn at_a_release(leases: &[Lease], hosts: &[&str]) -> Beside {
        let p = place();
        p.leases(leases);
        let b = beside(p);
        b.start();
        b.step("status-all", all(hosts, "stopped"));
        assert_eq!(b.next(), "release");
        b
    }

    /// The caller is not held: `start` returns while `status -All` has not answered.
    // Plant: ka20-check-on-the-loop.
    #[test]
    fn a_start_returns_while_the_check_runs() {
        let b = beside(stale_place());
        assert_eq!(b.checks.state(), IdleState::Never);
        b.start();
        assert_eq!(b.checks.state(), IdleState::Running);
        assert_eq!(b.next(), "status-all");
        b.checks.end();
    }

    /// One at a time: a start while one runs makes no second thread, which would hold a runner of
    /// its own, and no second program.
    // Plant: ka21-second-check.
    #[test]
    fn a_start_while_one_runs_starts_nothing() {
        let b = beside(stale_place());
        b.start();
        assert_eq!(b.next(), "status-all");
        let held = Arc::strong_count(&b.runner);
        b.start();
        assert_eq!(Arc::strong_count(&b.runner), held);
        b.checks.end();
        assert_eq!(b.others(), Vec::<&str>::new());
    }

    /// A check after one that has ended runs, and each end is the clock's time then, not the time the
    /// check began.
    // Plant: `run_check` gives the time the check began.
    #[test]
    fn a_start_after_an_ended_check_runs_another() {
        let b = beside(stale_place());
        b.start();
        b.step("status-all", exit(1));
        assert_eq!(b.ended_at(), Duration::from_secs(100));
        b.clock.mono_s.store(160, Ordering::SeqCst);
        b.start();
        assert_eq!(b.next(), "status-all");
        b.clock.mono_s.store(175, Ordering::SeqCst);
        b.steps.send(Step::Answer(exit(1))).unwrap();
        assert_eq!(b.ended_at(), Duration::from_secs(175));
        assert_eq!(b.p.lines().len(), 2);
    }

    /// D172 K8: the keeper's end while a read is under way ends that read at once, starts no
    /// further program and writes no line.
    // Plant: the check gives a read no `ending` (`Some(self.ending)` in `read` becomes `None`).
    #[test]
    fn an_end_during_a_read_cuts_it_and_writes_nothing() {
        for cut in ["status-all", "status-host", "ssh"] {
            let b = beside(stale_place());
            b.start();
            let mut want = Vec::new();
            for kind in ["status-all", "status-host", "ssh"] {
                if kind == cut {
                    assert_eq!(b.next(), kind);
                    break;
                }
                want.push((kind, "answered"));
                b.step(kind, all(&["demo"], "running"));
            }
            want.push((cut, "cut"));
            b.checks.end();
            assert_eq!(b.programs(), want, "{cut}");
            assert_eq!(
                (b.others(), b.p.lines()),
                (Vec::<&str>::new(), Vec::<String>::new()),
                "{cut}"
            );
        }
    }

    /// D172 K8: the keeper's end waits for a release under way, then starts no second one. The host
    /// still has a lease, so no line is written, and the next keeper's check finds it.
    // Plants: ka23-end-cuts-a-release, ka24-end-starts-more.
    #[test]
    fn an_end_during_a_release_waits_for_it_and_starts_no_other() {
        let b = at_a_release(&[lease(1), lease(2)], &["demo"]);
        assert!(b.end_during_release(exit(0)), "the end waits");
        assert_eq!(
            b.programs(),
            vec![("status-all", "answered"), ("release", "answered")]
        );
        assert_eq!(
            (b.others(), b.p.lines()),
            (Vec::<&str>::new(), Vec::<String>::new())
        );
    }

    /// D172 K8: a release that was its host's last has the host's `alive acted` line, and no program
    /// is started for the next host.
    // Plants: ka23-end-cuts-a-release, and ka24-end-starts-more by the next host.
    #[test]
    fn an_end_during_a_hosts_last_release_writes_its_line_and_goes_no_further() {
        let b = at_a_release(&[lease(1), lease(2).on("other")], &["demo", "other"]);
        assert!(b.end_during_release(exit(0)), "the end waits");
        assert_eq!(b.others(), Vec::<&str>::new());
        assert_eq!(
            b.p.lines(),
            vec![
                "alive acted project=demo platform=linux/arm64 last=2026-12-01T09:00:00Z \
                 released=1 of=1"
            ]
        );
    }

    /// D172 K8: a release that failed writes its line as ever, the keeper ending or not.
    #[test]
    fn a_release_that_fails_during_the_end_writes_its_line() {
        let b = at_a_release(&[lease(1)], &["demo"]);
        assert!(b.end_during_release(exit(1)), "the end waits");
        assert_eq!(
            b.p.lines(),
            vec!["idle failed step=release host=demo reason=lease release exited 1."]
        );
    }

    /// With no check under way the end returns, and no check is started after it.
    #[test]
    fn an_end_with_no_check_returns_and_no_start_follows_it() {
        let b = beside(stale_place());
        b.checks.end();
        b.start();
        assert_eq!(b.checks.state(), IdleState::Never);
        assert_eq!(b.others(), Vec::<&str>::new());
    }

    /// A panic beside the loop is one line of step `check`, written by the check's own thread, and
    /// a check that has ended.
    #[test]
    fn a_panic_beside_the_loop_is_one_line_and_an_ended_check() {
        let b = beside(stale_place());
        b.start();
        assert_eq!(b.next(), "status-all");
        b.steps.send(Step::Panic).unwrap();
        assert_eq!(b.ended_at(), Duration::from_secs(100));
        assert_eq!(
            b.p.lines(),
            vec![
                "idle failed step=check reason=The check stopped on an error: Boom beside the loop."
            ]
        );
    }

    /// A clock that cannot be read at a check's end leaves the time the check began.
    #[test]
    fn a_clock_that_breaks_during_a_check_leaves_its_beginning_as_its_end() {
        let b = beside(stale_place());
        b.start();
        assert_eq!(b.next(), "status-all");
        b.clock.broken.store(true, Ordering::SeqCst);
        b.steps.send(Step::Answer(exit(1))).unwrap();
        assert_eq!(b.ended_at(), Duration::from_secs(100));
    }

    /// A check whose thread cannot be started is one line of step `check`, which names no path, and
    /// a check that has ended.
    #[test]
    fn a_check_that_gets_no_thread_is_one_line_and_an_ended_check() {
        let b = beside(stale_place());
        let e = std::io::Error::from_raw_os_error(8);
        b.checks.not_started(&b.p.setup(), &e);
        assert_eq!(
            b.p.lines(),
            vec!["idle failed step=check reason=The check could not be started: Windows error 8."]
        );
        assert_eq!(b.checks.state(), IdleState::Ended(Duration::from_secs(100)));
    }
}

// ---------------------------------------------------------------------------------------------
// The real runner, cut short by the keeper's end, and its environment (D171 G2, D172 K8).

/// A run of `program` with `args` in `cwd`, bounded at `bound`, with no variable of its own, which
/// the keeper's end does not cut short.
#[cfg(any(unix, windows))]
fn plain<'a>(
    program: &'a Path,
    args: &'a [String],
    cwd: &'a Path,
    bound: Duration,
) -> IdleCall<'a> {
    IdleCall {
        program,
        args,
        env: &[],
        cwd,
        bound,
        ending: None,
    }
}

/// A stream that does not close: the keeper's end gives `Ended`, its bound `PastBound`, and one whose
/// reader is gone `PastBound` at once. Bytes that are there are given, whatever else holds.
// Plant: ka22-end-leaves-a-read.
#[test]
fn a_streams_wait_ends_with_the_keeper_or_at_the_bound() {
    use crate::idle::stream_whole;
    use std::time::Instant;
    let (tx, rx) = std::sync::mpsc::channel();
    let set = AtomicBool::new(true);
    let clear = AtomicBool::new(false);
    let soon = Instant::now() + Duration::from_secs(2);
    assert_eq!(
        stream_whole(&rx, soon, Some(&set)),
        Err(IdleRunError::Ended)
    );
    let now = Instant::now();
    for ending in [None, Some(&clear)] {
        assert_eq!(stream_whole(&rx, now, ending), Err(IdleRunError::PastBound));
    }
    tx.send(b"all".to_vec()).unwrap();
    assert_eq!(stream_whole(&rx, now, Some(&set)), Ok(b"all".to_vec()));
    drop(tx);
    assert_eq!(stream_whole(&rx, soon, None), Err(IdleRunError::PastBound));
}

/// D161 P2 for the check's programs, on every target: each start in idle.rs MUST turn execution-speed
/// throttling off right after its spawn (D161 P1, D171 G6). `mod real` reads a started child's own
/// state, on Windows; this checks that no start is added without the call. It is
/// `agentspace-sync`'s check of `go build` (its go.rs), for this crate's one start.
mod start_shape {
    /// What is wrong in `source`: a count of `.spawn()` other than exactly 1, and each start left
    /// throttled, a `.status()` or `.output()`, which waits before anything can be set, or a
    /// `.spawn()` with no `agentspace_run::unthrottle_child(` within the 4 lines after it, or with one
    /// only after `join_job(`, which lets the suspended child run. Pure, so that planted sources can
    /// show that it finds one. The whole source is read: idle.rs's tests
    /// are in a file of their own.
    fn faults(source: &str) -> Vec<String> {
        let lines: Vec<&str> = source
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect();
        let spawns = lines.iter().filter(|l| l.contains(".spawn()")).count();
        let mut faults = Vec::new();
        if spawns != 1 {
            faults.push(format!("{spawns} spawns, where 1 is expected"));
        }
        for (i, line) in lines.iter().enumerate() {
            let waits = line.contains(".status()") || line.contains(".output()");
            let after = &lines[i + 1..(i + 5).min(lines.len())];
            let left = line.contains(".spawn()")
                && !after
                    .iter()
                    .take_while(|l| !l.contains("join_job("))
                    .any(|l| l.contains("agentspace_run::unthrottle_child("));
            if waits || left {
                faults.push(format!("A start left throttled: {}", line.trim()));
            }
        }
        faults
    }

    // Plants: the `unthrottle_child` call in idle.rs is removed, or moved after `join_job`.
    #[test]
    fn every_start_has_throttling_turned_off_right_after_its_spawn() {
        assert_eq!(faults(include_str!("idle.rs")), Vec::<String>::new());
    }

    #[test]
    fn the_start_check_finds_planted_faults() {
        let good =
            "let c = cmd\n    .spawn()\n    .map_err(f)?;\nagentspace_run::unthrottle_child(&c);\n";
        assert_eq!(faults(good), Vec::<String>::new());
        let far = "let c = cmd.spawn()?;\na();\nb();\nc();\nd();\nagentspace_run::unthrottle_child(&c);\n";
        assert_eq!(faults(far).len(), 1);
        let late = "let c = cmd.spawn()?;\njoin_job(&j, &mut c)?;\nagentspace_run::unthrottle_child(&c);\n";
        assert_eq!(faults(late).len(), 1);
        let told = "let c = cmd.spawn()?;\n// agentspace_run::unthrottle_child(&c);\n";
        assert_eq!(faults(told).len(), 1);
        assert_eq!(faults(&format!("{good}{good}")).len(), 1);
        for waits in ["let s = cmd.status();\n", "let o = cmd.output();\n"] {
            assert_eq!(faults(&format!("{good}{waits}")).len(), 1, "{waits:?}");
        }
    }
}

/// The real runner over `sh`, on this host's own system: on one that is not Windows it has no job,
/// and kills only its child. The job's kill of a whole tree is `mod real`'s, on Windows.
#[cfg(target_os = "linux")]
mod sh {
    use super::*;
    use crate::idle::ProcessIdleRunner;
    use std::time::Instant;

    const LIMIT: Duration = Duration::from_secs(60);

    fn sh(script: &str) -> Vec<String> {
        vec!["-c".to_string(), script.to_string()]
    }

    fn until(what: &str, done: impl Fn() -> bool) {
        let limit = Instant::now() + LIMIT;
        while !done() {
            assert!(Instant::now() < limit, "{what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Whether the process whose PID `file` holds has ended and been reaped.
    fn reaped(file: &Path) -> bool {
        let pid = std::fs::read_to_string(file).unwrap_or_default();
        pid.ends_with('\n') && !Path::new("/proc").join(pid.trim()).exists()
    }

    /// Runs `script`, sets the keeper's end once `ready` says so, and gives the run's answer.
    fn cut_when(p: &Place, script: &str, ready: impl Fn() -> bool) -> Answer {
        let ending = AtomicBool::new(false);
        let args = sh(script);
        std::thread::scope(|s| {
            let run = s.spawn(|| {
                ProcessIdleRunner::new().run(&IdleCall {
                    ending: Some(&ending),
                    ..plain(
                        Path::new("/bin/sh"),
                        &args,
                        &p.root,
                        Duration::from_secs(20),
                    )
                })
            });
            until("the program never reached its state", ready);
            ending.store(true, Ordering::SeqCst);
            run.join().unwrap()
        })
    }

    /// D172 K8: a child that hangs is ended by the keeper's end, long before its bound.
    // Plant: ka22-end-leaves-a-read.
    #[test]
    fn the_keepers_end_ends_a_child_that_hangs() {
        let p = place();
        let pid = p.root.join("pid");
        let got = cut_when(&p, "echo $$ >pid; exec sleep 600", || {
            std::fs::read_to_string(&pid).is_ok_and(|t| t.ends_with('\n'))
        });
        assert_eq!(got, Err(IdleRunError::Ended));
        assert!(reaped(&pid), "the child still runs");
    }

    /// D172 K8: the same while a descendant holds the stream of a child that has ended. The child is
    /// reaped by the runner alone, so once it is gone the runner waits on its streams.
    // Plant: ka22-end-leaves-a-read.
    #[test]
    fn the_keepers_end_ends_the_wait_for_a_stream_a_descendant_holds() {
        let p = place();
        let pid = p.root.join("pid");
        let script = "mkfifo hold; (read x <hold; echo gone >gone) & echo $$ >pid";
        let got = cut_when(&p, script, || reaped(&pid));
        // Lets the descendant go: with no job here, the runner leaves it.
        let mut hold = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(p.root.join("hold"))
            .unwrap();
        std::io::Write::write_all(&mut hold, b"go\n").unwrap();
        let gone = p.root.join("gone");
        until("the descendant never ended", || gone.exists());
        assert_eq!(got, Err(IdleRunError::Ended));
    }

    /// The child gets the call's variable beside the environment it inherits, and the keeper's own
    /// environment is not changed.
    #[test]
    fn a_calls_variable_reaches_the_child_alone() {
        let p = place();
        let before = std::env::var_os("AGENTSPACE_NO_START");
        let args = sh("printf '%s %s' \"${AGENTSPACE_NO_START-unset}\" \"${PATH:+path}\"");
        let call = plain(
            Path::new("/bin/sh"),
            &args,
            &p.root,
            Duration::from_secs(30),
        );
        let given = ProcessIdleRunner::new().run(&IdleCall {
            env: idle::SSH_ENV,
            ..call
        });
        assert!(given == stdout(0, "1 path"), "the child was not given it");
        assert!(
            std::env::var_os("AGENTSPACE_NO_START") == before,
            "the keeper's own environment changed"
        );
    }

    /// The control: without it the variable is not set, so the test above can fail.
    #[test]
    fn a_call_with_no_variable_gives_the_child_none() {
        let p = place();
        let args = sh("printf '%s' \"${AGENTSPACE_NO_START-unset}\"");
        let got = ProcessIdleRunner::new().run(&plain(
            Path::new("/bin/sh"),
            &args,
            &p.root,
            Duration::from_secs(30),
        ));
        assert!(got == stdout(0, "unset"), "the child was given one");
    }
}

// ---------------------------------------------------------------------------------------------
// The remote command, run for real, on Linux.

/// The ssh read's remote command, run whole under bash with a throwaway home, and its output read by
/// `parse_remote` (D156 T10, S5; D197 L1, L2). Every line of every fixture is made up.
///
/// The files' ages count from the real clock, which `find` uses. The times inside them are fixed,
/// since the command compares them as text and never with now.
#[cfg(target_os = "linux")]
mod remote {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::time::SystemTime;

    /// The proof file's path, as the remote command names it.
    const ALIVE: &str = "/var/lib/agentspace/alive";
    const CLAUDE: &str = ".claude/projects/p1/s1.jsonl";
    const ROLLOUT: &str = ".codex/sessions/2026/12/01/rollout-a.jsonl";
    const SUBAGENT: &str = ".codex/sessions/2026/12/01/rollout-b.jsonl";
    const ARCHIVED: &str = ".codex/archived_sessions/rollout-c.jsonl";
    /// The thread history's main file, which is no proof, and its `-wal`, which is.
    const MAIN: &str = ".codex/thread_history_1.sqlite";
    const WAL: &str = ".codex/thread_history_1.sqlite-wal";

    const NINE: &str = "2026-12-01T09:00:00Z";
    const TEN: &str = "2026-12-01T10:00:00Z";
    /// `TEN` with a fraction, as Codex writes its times.
    const TEN_AND_A_FRACTION: &str = "2026-12-01T10:00:00.123Z";
    const ELEVEN: &str = "2026-12-01T11:00:00Z";

    /// Seconds from the Unix epoch, by the real clock.
    fn real_now() -> u64 {
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
    }

    /// A transcript's line, in Claude Code's order of names.
    fn claude(time: &str) -> String {
        format!("{{\"type\":\"user\",\"text\":\"made up\",\"timestamp\":\"{time}\"}}\n")
    }

    /// A rollout file's line, in Codex's order of names.
    fn codex(time: &str) -> String {
        format!("{{\"timestamp\":\"{time}\",\"type\":\"made_up\",\"payload\":{{\"n\":1}}}}\n")
    }

    impl Place {
        /// A file under the home, or under the place for `ALIVE`, last written at `secs`.
        fn put(&self, name: &str, text: &str, secs: u64) -> PathBuf {
            let path = if name == ALIVE {
                self.root.join("alive")
            } else {
                self.home.join(name)
            };
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(at(secs))
                .unwrap();
            path
        }

        /// A file written just now.
        fn put_now(&self, name: &str, text: &str) -> PathBuf {
            self.put(name, text, real_now())
        }

        /// What the remote command prints, with the proof file's path put in this place.
        fn remote_stdout(&self) -> Vec<u8> {
            let text = idle::remote_command();
            assert_eq!(text.matches(ALIVE).count(), 1, "The proof file, once");
            let alive = self.root.join("alive");
            let text = text.replace(ALIVE, &format!("'{}'", alive.to_str().unwrap()));
            let out = std::process::Command::new("/bin/bash")
                .arg("-c")
                .arg(text)
                .env_clear()
                .env("HOME", &self.home)
                .env("PATH", "/usr/bin:/bin")
                .current_dir(&self.root)
                .stdin(std::process::Stdio::null())
                .output()
                .unwrap();
            assert!(out.status.success(), "The remote command exited 0");
            out.stdout
        }

        fn read(&self) -> Result<HostRead, String> {
            idle::parse_remote(&self.remote_stdout())
        }
    }

    /// A read that found these: a time, and the seconds of an `alive` line.
    fn found(time: Option<&str>, alive: Option<u64>) -> Result<HostRead, String> {
        Ok(HostRead {
            time: time.map(|t| idle::parse_ms(t).unwrap()),
            alive: alive.map(|s| i64::try_from(s).unwrap() * 1000),
        })
    }

    /// Nothing on the host at all: `read-ok` alone.
    #[test]
    fn nothing_at_all_is_read_ok_alone() {
        let p = place();
        assert_eq!(p.remote_stdout(), b"read-ok\n");
        assert_eq!(p.read(), Ok(HostRead::default()));
    }

    /// With no `~/.codex` the answer is what it was before Codex was read, byte for byte.
    #[test]
    fn no_codex_folder_is_as_before() {
        let p = place();
        let secs = real_now() - 60;
        p.put_now(CLAUDE, &(claude(NINE) + &claude(TEN)));
        p.put(ALIVE, "", secs);
        assert_eq!(
            String::from_utf8(p.remote_stdout()).unwrap(),
            format!("\"timestamp\":\"{TEN}\"\nalive {secs}\nread-ok\n")
        );
    }

    /// D197 L1: a host where Codex alone works, with no `~/.codex/archived_sessions`. Its newest time
    /// has a fraction, which the read truncates to the second.
    // Plants: ka29-codex-unread; the fraction is taken out of Codex's pattern.
    #[test]
    fn codex_alone_at_work_is_read() {
        let p = place();
        p.put_now(ROLLOUT, &(codex(NINE) + &codex(TEN_AND_A_FRACTION)));
        assert_eq!(p.read(), found(Some(TEN), None));
    }

    /// D197 L1: a subagent has a rollout file of its own beside its session's.
    // Plant: ka29-codex-unread.
    #[test]
    fn a_codex_subagents_file_is_read() {
        let p = place();
        p.put_now(ROLLOUT, &codex(NINE));
        p.put_now(SUBAGENT, &codex(TEN));
        assert_eq!(p.read(), found(Some(TEN), None));
    }

    /// D197 L1: an archived session, with no `~/.codex/sessions` and then beside one.
    // Plants: ka29-codex-unread; `~/.codex/archived_sessions` is taken out of the command.
    #[test]
    fn an_archived_codex_session_is_read() {
        let p = place();
        p.put_now(ARCHIVED, &codex(TEN));
        assert_eq!(p.read(), found(Some(TEN), None));
        p.put_now(ROLLOUT, &codex(NINE));
        assert_eq!(p.read(), found(Some(TEN), None));
    }

    /// The time line is the newer agent's, whichever it is.
    // Plant: ka29-codex-unread, by the second direction.
    #[test]
    fn the_newer_of_the_two_agents_wins() {
        for (claudes, codexs) in [(TEN, NINE), (NINE, TEN)] {
            let p = place();
            p.put_now(CLAUDE, &claude(claudes));
            p.put_now(ROLLOUT, &codex(codexs));
            assert_eq!(
                p.read(),
                found(Some(TEN), None),
                "Claude Code at {claudes}, Codex at {codexs}"
            );
        }
    }

    /// Times that are not in the form, each ending as a transcript's pattern asks.
    const UNKNOWN: [&str; 6] = [
        "2026-13-01T09:00:00Z",
        "2026-12-32T09:00:00Z",
        "2026-12-01T24:00:00Z",
        "2026-12-01 09:00:00Z",
        "2026-12-01T09:00:00.1234567890Z",
        "1796115600Z",
    ];

    /// D197 L1: Codex is updated at every host's boot, so a form the keeper does not know, alone in
    /// a rollout file, is no time line and no error.
    // Plant: Codex's pattern becomes Claude Code's.
    #[test]
    fn an_unknown_form_in_a_rollout_file_is_no_proof() {
        for form in UNKNOWN {
            let p = place();
            p.put_now(ROLLOUT, &codex(form));
            assert_eq!(p.read(), Ok(HostRead::default()), "{form}");
            // Beside a time that is in the form, that one is the answer.
            p.put_now(SUBAGENT, &codex(NINE));
            assert_eq!(p.read(), found(Some(NINE), None), "{form}");
        }
        for line in [
            "{\"timestamp\":\"2026-12-01T09:00:00+00:00\"}\n",
            "{\"timestamp\":1796115600}\n",
            "{\"timestamp\": \"2026-12-01T09:00:00Z\"}\n",
            "not JSON at all\n",
        ] {
            let p = place();
            p.put_now(ROLLOUT, line);
            assert_eq!(p.read(), Ok(HostRead::default()), "{line}");
        }
    }

    /// The control: the same forms in a transcript still make the host unreadable.
    #[test]
    fn an_unknown_form_in_a_transcript_is_still_unreadable() {
        for form in UNKNOWN {
            let p = place();
            p.put_now(CLAUDE, &claude(form));
            assert_eq!(
                p.read(),
                Err("The read gave a line that is not a time.".to_string()),
                "{form}"
            );
        }
    }

    /// A `timestamp` inside a JSON string is what a session read or wrote, not when: its quotes are
    /// escaped, so it does not count.
    #[test]
    fn an_escaped_timestamp_in_a_string_does_not_count() {
        let p = place();
        let quoted = format!(
            "{{\"timestamp\":\"{NINE}\",\"text\":\"{{\\\"timestamp\\\":\\\"{ELEVEN}\\\"}}\"}}\n"
        );
        p.put_now(ROLLOUT, &quoted);
        assert_eq!(p.read(), found(Some(NINE), None));
    }

    /// A rollout file last written more than [`idle::TRANSCRIPT_WINDOW_MINUTES`] ago is not read.
    // Plant: Codex's `-mmin` is taken out of the command.
    #[test]
    fn an_old_rollout_file_is_not_read() {
        let window = u64::from(idle::TRANSCRIPT_WINDOW_MINUTES) * 60;
        let p = place();
        p.put(ROLLOUT, &codex(TEN), real_now() - window - 60);
        assert_eq!(p.read(), Ok(HostRead::default()));
        p.put(ROLLOUT, &codex(TEN), real_now() - window + 120);
        assert_eq!(p.read(), found(Some(TEN), None));
    }

    /// Two texts of a file whose one time is `TEN`, with a NUL byte in that time's line and in
    /// another line.
    fn with_a_nul(line: fn(&str) -> String) -> [(&'static str, String); 2] {
        [
            ("The same line", line(TEN).replace("made", "ma\0de")),
            ("Another line", format!("{{\"n\":\"\0\"}}\n{}", line(TEN))),
        ]
    }

    /// A NUL byte hides no time of a transcript, in the time's own line or in another.
    // Plant: `-a` is taken out of the transcripts' `grep`.
    #[test]
    fn a_nul_byte_in_a_transcript_hides_no_time() {
        for (place_of_nul, text) in with_a_nul(claude) {
            assert!(text.contains('\0'), "{place_of_nul}");
            let p = place();
            p.put_now(CLAUDE, &text);
            assert_eq!(p.read(), found(Some(TEN), None), "{place_of_nul}");
        }
    }

    /// A NUL byte hides no time of a rollout file, in the time's own line or in another.
    // Plant: `-a` is taken out of the rollout files' `grep`.
    #[test]
    fn a_nul_byte_in_a_rollout_file_hides_no_time() {
        for (place_of_nul, text) in with_a_nul(codex) {
            assert!(text.contains('\0'), "{place_of_nul}");
            let p = place();
            p.put_now(ROLLOUT, &text);
            assert_eq!(p.read(), found(Some(TEN), None), "{place_of_nul}");
        }
    }

    /// Moves a folder of the home to another place in it, and leaves a symlink to it at its path.
    fn move_behind_a_symlink(p: &Place, folder: &str) {
        let (path, real) = (p.home.join(folder), p.home.join("elsewhere"));
        std::fs::rename(&path, &real).unwrap();
        symlink(&real, &path).unwrap();
    }

    /// `~/.claude/projects` MAY itself be a symlink to a folder.
    // Plant: `-H` is taken out of the transcripts' `find`.
    #[test]
    fn a_symlinked_projects_folder_is_read() {
        let p = place();
        p.put_now(CLAUDE, &claude(TEN));
        move_behind_a_symlink(&p, ".claude/projects");
        assert_eq!(p.read(), found(Some(TEN), None));
    }

    /// Each of Codex's two folders MAY itself be a symlink to a folder.
    // Plant: `-H` is taken out of the rollout files' `find`.
    #[test]
    fn a_symlinked_sessions_folder_is_read() {
        for (folder, file) in [
            (".codex/sessions", ROLLOUT),
            (".codex/archived_sessions", ARCHIVED),
        ] {
            let p = place();
            p.put_now(file, &codex(TEN));
            move_behind_a_symlink(&p, folder);
            assert_eq!(p.read(), found(Some(TEN), None), "{folder}");
        }
    }

    /// `~/.codex` MAY itself be a symlink to a folder, for the rollout files and the thread history.
    // Plant: `-H` is taken out of the thread history's `find`.
    #[test]
    fn a_symlinked_codex_folder_is_read() {
        let now = real_now();
        let p = place();
        p.put_now(ROLLOUT, &codex(TEN));
        p.put(WAL, "made up", now - 60);
        move_behind_a_symlink(&p, ".codex");
        assert_eq!(p.read(), found(Some(TEN), Some(now - 60)));
    }

    /// A symlink to nothing, or to a file, in place of a starting folder is no proof and no error.
    #[test]
    fn a_starting_symlink_to_no_folder_is_no_proof() {
        for folder in [
            ".claude/projects",
            ".codex",
            ".codex/sessions",
            ".codex/archived_sessions",
        ] {
            let p = place();
            let path = p.home.join(folder);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            symlink(p.home.join("nothing"), &path).unwrap();
            assert_eq!(p.read(), Ok(HostRead::default()), "{folder} to nothing");
            p.put_now("nothing", &(claude(TEN) + &codex(TEN)));
            assert_eq!(p.read(), Ok(HostRead::default()), "{folder} to a file");
        }
    }

    /// No symlink below one of Codex's folders is followed: a rollout file, or a folder of them.
    // Plants: Codex's `-type f` is taken out of the command; its `-H` becomes `-L`.
    #[test]
    fn a_symlink_below_codexs_folders_is_not_followed() {
        let p = place();
        let real = p.put_now("elsewhere/rollout-d.jsonl", &codex(TEN));
        p.put_now(ROLLOUT, &codex(NINE));
        p.put_now(ARCHIVED, &codex(NINE));
        symlink(&real, p.home.join(SUBAGENT)).unwrap();
        for folder in [".codex/sessions/2027", ".codex/archived_sessions/2027"] {
            symlink(real.parent().unwrap(), p.home.join(folder)).unwrap();
        }
        assert_eq!(p.read(), found(Some(NINE), None));
    }

    /// No symlinked folder below `~/.claude/projects` is followed. A transcript that is itself a
    /// symlink is read.
    // Plant: the transcripts' `-H` becomes `-L`.
    #[test]
    fn a_symlinked_folder_below_the_projects_folder_is_not_followed() {
        let p = place();
        let real = p.put_now("elsewhere/s2.jsonl", &claude(TEN));
        p.put_now(CLAUDE, &claude(NINE));
        symlink(real.parent().unwrap(), p.home.join(".claude/projects/p2")).unwrap();
        assert_eq!(p.read(), found(Some(NINE), None));
        symlink(&real, p.home.join(".claude/projects/p1/s2.jsonl")).unwrap();
        assert_eq!(p.read(), found(Some(TEN), None));
    }

    /// D197 L2: a thread history's `-wal` is proof when it is newer than the proof file, and the
    /// proof file is when it is newer.
    // Plant: ka29-codex-unread.
    #[test]
    fn the_newest_of_the_proof_file_and_the_thread_history_wins() {
        let now = real_now();
        for history in [WAL, ".codex/thread_history_2.sqlite-wal"] {
            let p = place();
            p.put(ALIVE, "", now - 3000);
            p.put(history, "made up", now - 60);
            assert_eq!(p.read(), found(None, Some(now - 60)), "{history}");
            p.put(ALIVE, "", now - 30);
            assert_eq!(p.read(), found(None, Some(now - 30)), "{history}");
        }
    }

    /// The newest of two thread histories is the one that counts.
    #[test]
    fn the_newest_of_two_thread_histories_counts() {
        let now = real_now();
        let p = place();
        p.put(WAL, "made up", now - 60);
        p.put(".codex/thread_history_2.sqlite-wal", "made up", now - 600);
        assert_eq!(p.read(), found(None, Some(now - 60)));
    }

    /// The thread history's main file is no proof: a Codex idle for 20 minutes was seen to
    /// write it and to delete the `-wal`.
    // Plant: the main file is read beside the `-wal`.
    #[test]
    fn the_historys_main_file_is_no_proof() {
        let now = real_now();
        let p = place();
        p.put_now(ROLLOUT, &codex(NINE));
        p.put(MAIN, "made up", now);
        assert_eq!(p.read(), found(Some(NINE), None));
        p.put(ALIVE, "", now - 3000);
        assert_eq!(p.read(), found(Some(NINE), Some(now - 3000)));
    }

    /// An empty `-wal` is no proof: a program that opens the database and only reads it makes one.
    // Plant: `-size +0c` is taken out of the command.
    #[test]
    fn an_empty_wal_is_no_proof() {
        let now = real_now();
        let p = place();
        p.put(WAL, "", now);
        assert_eq!(p.read(), Ok(HostRead::default()));
        p.put(ALIVE, "", now - 3000);
        assert_eq!(p.read(), found(None, Some(now - 3000)));
    }

    /// A `-wal` that is a symlink, or is not directly in `~/.codex`, is not read.
    // Plants: the history's `-type f`, or its `-maxdepth 1`, is taken out of the command.
    #[test]
    fn a_wal_that_is_a_symlink_or_deeper_is_no_proof() {
        let p = place();
        p.put_now(".codex/other/thread_history_1.sqlite-wal", "made up");
        let real = p.put_now("elsewhere/wal", "made up");
        symlink(&real, p.home.join(WAL)).unwrap();
        assert_eq!(p.read(), Ok(HostRead::default()));
    }

    /// The times are compared as numbers: a nine-digit one sorts after these as text.
    // Plant: the `alive` lines' `sort` loses its `-n`.
    #[test]
    fn the_alive_times_are_compared_as_numbers() {
        let now = real_now();
        let p = place();
        p.put(ALIVE, "", 999_999_999);
        p.put(WAL, "made up", now - 60);
        assert_eq!(p.read(), found(None, Some(now - 60)));
    }

    /// D197 L4: nothing else Codex writes is proof. The history's `-shm` is not read either.
    // Plants: the history's file name becomes `thread_history*`, or `*.sqlite-wal`.
    #[test]
    fn nothing_else_of_codexs_is_proof() {
        let now = real_now();
        let p = place();
        p.put(ALIVE, "", now - 3000);
        for other in [
            ".codex/thread_history_1.sqlite-shm",
            ".codex/logs_2.sqlite",
            ".codex/logs_2.sqlite-wal",
            ".codex/state_5.sqlite-wal",
            ".codex/models_cache.json",
            ".codex/log/made-up.log",
        ] {
            p.put(other, "made up", now);
        }
        for other in [".codex/history.jsonl", ".codex/log/made-up.jsonl"] {
            p.put(other, &codex(TEN), now);
        }
        assert_eq!(p.read(), found(None, Some(now - 3000)));
    }

    /// The day D197 L2 is for: Codex works, and its rollout files hold a form the keeper does not
    /// know. The thread history alone is the host's proof.
    // Plant: ka29-codex-unread.
    #[test]
    fn an_unknown_form_with_a_fresh_history_is_an_alive_line() {
        let now = real_now();
        let p = place();
        p.put_now(ROLLOUT, &codex(UNKNOWN[0]));
        p.put(WAL, "made up", now - 60);
        assert_eq!(p.read(), found(None, Some(now - 60)));
    }

    /// A thread history ahead of now is read as a proof file ahead of now is: as it stands, and
    /// fresh.
    // Plant: ka29-codex-unread.
    #[test]
    fn a_thread_history_ahead_of_now_is_read_as_the_proof_file_is() {
        let now = real_now();
        let ahead = now + 7200;
        for name in [ALIVE, WAL] {
            let p = place();
            p.put(name, "made up", ahead);
            assert_eq!(p.read(), found(None, Some(ahead)), "{name}");
        }
        let ms = |secs: u64| i64::try_from(secs).unwrap() * 1000;
        assert!(idle::fresh(ms(now), ms(ahead)));
    }
}

/// The Windows read's script, run whole by a real PowerShell 7 as a Windows host is sent it, with a
/// throwaway home, and its output read by `parse_remote` (D206 W3). It runs on Linux and on Windows
/// both; what Windows alone can show, its sharing and its folder listings, is in `on_windows`. A
/// PowerShell 7 that is not there fails these tests, and never skips them.
///
/// **No test here reads the real proof file or a real profile.** The proof file's path in the script
/// is put in the test's place, and [`Place::script`] shows first that the script names no other path
/// than that one and the `USERPROFILE` the test gives it. The files' ages count from the real clock,
/// as the script's do. The times inside them are fixed. **None of this shows a read over ssh of a
/// real Windows host.**
mod windows_read {
    use super::*;
    use std::process::{Command, Output, Stdio};
    use std::time::SystemTime;

    /// The proof file's path, as the script names it.
    const ALIVE: &str = r"C:\ProgramData\agentspace\alive";
    const SESSION: &str = ".claude/projects/p1/s1.jsonl";
    const SUBAGENT: &str = ".claude/projects/p1/s1/subagents/agent-a.jsonl";
    const DEEPER: &str = ".claude/projects/p2/a/b/c/s2.jsonl";

    const NINE: &str = "2026-12-01T09:00:00Z";
    const TEN: &str = "2026-12-01T10:00:00Z";
    const ELEVEN: &str = "2026-12-01T11:00:00Z";

    /// PowerShell 7, as the operator's tests find it.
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
        let snap = Path::new("/snap/bin/pwsh");
        if snap.exists() {
            snap.to_path_buf()
        } else {
            PathBuf::from("pwsh")
        }
    }

    /// The time `secs` seconds ago, by the real clock, in whole seconds since the Unix epoch.
    fn ago(secs: u64) -> u64 {
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs()
            - secs
    }

    /// A transcript's line, in Claude Code's order of names.
    fn line(time: &str) -> String {
        format!("{{\"type\":\"user\",\"text\":\"made up\",\"timestamp\":\"{time}\"}}\n")
    }

    /// Sets a file's last write time, and closes it.
    fn written_at(path: &Path, secs: u64) {
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
            .unwrap();
    }

    impl Place {
        /// The proof file's place in this test.
        fn proof_file(&self) -> PathBuf {
            self.root.join("alive")
        }

        /// A file under the home, last written `secs` seconds ago.
        fn transcript(&self, name: &str, text: &str, secs: u64) -> PathBuf {
            let path = self.home.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            written_at(&path, ago(secs));
            path
        }

        /// The script as it is sent, its proof file put in this place. **It MUST name no path but the
        /// proof file's and `$env:USERPROFILE`**, shown before anything is run.
        fn script(&self) -> String {
            let sent = decoded(&idle::remote_for("windows/amd64").unwrap());
            assert_eq!(sent.matches(ALIVE).count(), 1, "The proof file, once");
            let proof = self.proof_file().to_str().unwrap().replace('\'', "''");
            let rest = sent.replace(ALIVE, "");
            let mut variables = rest.match_indices("$env:");
            assert!(
                variables.all(|(i, _)| rest[i..].starts_with("$env:USERPROFILE")),
                "The script reads another variable."
            );
            for other in [
                ":\\",
                "/",
                "~",
                "HOME",
                "GetFolderPath",
                "Environment",
                "Registry",
            ] {
                assert!(!rest.contains(other), "The script names {other}");
            }
            sent.replace(ALIVE, &proof)
        }

        /// What PowerShell 7 answers to `script`, sent as the check sends it.
        fn answer_to(&self, script: &str) -> Output {
            let sent = idle::windows_remote_command(script).unwrap();
            let mut words = sent.split(' ');
            assert_eq!(words.next(), Some("C:/Progra~1/PowerShell/7/pwsh.exe"));
            Command::new(pwsh())
                .args(words)
                .env("HOME", &self.home)
                .env("USERPROFILE", &self.home)
                .env("LOCALAPPDATA", self.home.join("local"))
                .env("APPDATA", self.home.join("roaming"))
                .env("POWERSHELL_TELEMETRY_OPTOUT", "1")
                .current_dir(&self.root)
                .stdin(Stdio::null())
                .output()
                .expect("PowerShell 7 MUST be there to run the Windows read's script")
        }

        /// What the script prints, when it ends well.
        fn windows_stdout(&self) -> Vec<u8> {
            let out = self.answer_to(&self.script());
            assert!(
                out.status.success(),
                "The script exited {:?}",
                out.status.code()
            );
            out.stdout
        }

        fn windows_read(&self) -> Result<HostRead, String> {
            idle::parse_remote(&self.windows_stdout())
        }

        /// Shows that `script` ends on an error in reading the transcripts.
        fn cannot_read_a_transcript(&self, script: &str) {
            transcript_unreadable(&self.answer_to(script));
        }
    }

    /// Shows that `out` is the answer of a script that could not read a transcript, or its folder:
    /// exit 3 and nothing at all on stdout, so the host is left and its line says why.
    fn transcript_unreadable(out: &Output) {
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(
            (out.status.code(), text.as_ref()),
            (Some(idle::TRANSCRIPT_UNREADABLE_EXIT), "")
        );
    }

    /// Shows that `out` is the answer of a script that ended on any other error: exit 1 and no
    /// `read-ok`, so the host is left.
    fn another_error(out: &Output) {
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(1), "{text}");
        assert!(!text.contains("read-ok"), "{text}");
    }

    /// A read that found these: a time, and the seconds of an `alive` line.
    fn found(time: Option<&str>, alive: Option<u64>) -> Result<HostRead, String> {
        Ok(HostRead {
            time: time.map(|t| idle::parse_ms(t).unwrap()),
            alive: alive.map(|s| i64::try_from(s).unwrap() * 1000),
        })
    }

    /// Nothing on the host at all: `read-ok` alone, on Windows with its CRLF.
    #[test]
    fn nothing_at_all_is_read_ok_alone() {
        let p = place();
        let text = String::from_utf8(p.windows_stdout()).unwrap();
        assert_eq!(text.replace('\r', ""), "read-ok\n");
    }

    /// A projects folder whose one transcript holds no time is no proof either.
    #[test]
    fn a_folder_with_no_time_in_it_is_no_proof() {
        let p = place();
        p.transcript(SESSION, "{\"type\":\"summary\"}\n", 0);
        assert_eq!(p.windows_read(), found(None, None));
    }

    /// The latest time wins, whichever file has it and wherever in the file: here a line in the middle
    /// of a subagent's.
    // Plant: the first time found is kept, not the latest.
    #[test]
    fn the_latest_time_wins_in_a_subagents_file() {
        let p = place();
        p.transcript(SESSION, &(line(NINE) + &line(TEN)), 0);
        p.transcript(SUBAGENT, &(line(NINE) + &line(ELEVEN) + &line(TEN)), 0);
        assert_eq!(p.windows_read(), found(Some(ELEVEN), None));
    }

    /// And in a deeper folder of another project.
    // Plant: the first time found is kept, not the latest.
    #[test]
    fn the_latest_time_wins_in_a_deeper_folder() {
        let p = place();
        p.transcript(SESSION, &line(TEN), 0);
        p.transcript(DEEPER, &(line(NINE) + &line(ELEVEN)), 0);
        assert_eq!(p.windows_read(), found(Some(ELEVEN), None));
    }

    /// A time with a fraction is printed whole, and read to its second.
    #[test]
    fn a_fraction_is_read() {
        let p = place();
        p.transcript(SESSION, &line("2026-12-01T10:00:00.123Z"), 0);
        let out = p.windows_stdout();
        let text = String::from_utf8(out.clone()).unwrap();
        assert!(
            text.starts_with("\"timestamp\":\"2026-12-01T10:00:00.123Z\""),
            "{text}"
        );
        assert_eq!(idle::parse_remote(&out), found(Some(TEN), None));
    }

    /// Only a `*.jsonl` file is a transcript.
    #[test]
    fn another_kind_of_file_is_not_read() {
        let p = place();
        p.transcript(SESSION, &line(NINE), 0);
        p.transcript(".claude/projects/p1/notes.json", &line(ELEVEN), 0);
        assert_eq!(p.windows_read(), found(Some(NINE), None));
    }

    /// A file last written 3 hours ago is out of the window, and one written 110 minutes ago is in it.
    // Plant: the script's window is taken out.
    #[test]
    fn a_file_out_of_the_window_is_not_read() {
        let p = place();
        p.transcript(SESSION, &line(NINE), 110 * 60);
        p.transcript(DEEPER, &line(ELEVEN), 3 * 3600);
        assert_eq!(p.windows_read(), found(Some(NINE), None));
    }

    /// A time on a last line with no newline at its end is read, as one half written by its session is.
    // Plant: the script's loop ends once the file is at its end, before that line is looked at.
    #[test]
    fn a_last_line_with_no_newline_is_read() {
        let p = place();
        p.transcript(SESSION, &(line(TEN) + line(ELEVEN).trim_end()), 0);
        assert_eq!(p.windows_read(), found(Some(ELEVEN), None));
    }

    /// Lines ended by CR LF are read as those ended by LF are, and each by itself: a time that a line's
    /// end cuts in two is none.
    // Plant: the file is read whole, which finds the time that is cut and prints it over two lines.
    #[test]
    fn lines_ended_by_cr_lf_are_read_one_by_one() {
        for end in ["\r\n", "\n"] {
            let p = place();
            let cut = format!("{{\"timestamp\":\"2026-12-01T11:{end}00:00Z\"}}\n");
            let text = (line(NINE) + &line(TEN)).replace('\n', end) + &cut;
            p.transcript(SESSION, &text, 0);
            assert_eq!(p.windows_read(), found(Some(TEN), None), "{end:?}");
        }
    }

    /// A transcript at a path of more than 260 characters is read. Linux has no such limit, so here
    /// this shows only that the script sets none of its own; on Windows, where 260 is the limit of a
    /// program that does not ask for more, it shows that the read passes it.
    // Plant: the script passes over a path of 260 characters or more.
    #[test]
    fn a_transcript_at_a_long_path_is_read() {
        let p = place();
        let folder = "d".repeat(60);
        let deep = [folder.as_str(); 5].join("/");
        let file = p.transcript(&format!(".claude/projects/{deep}/s3.jsonl"), &line(TEN), 0);
        assert!(file.to_str().unwrap().len() > 260);
        assert_eq!(p.windows_read(), found(Some(TEN), None));
    }

    /// A transcript that is listed and is not there at its open is passed over, and the others are
    /// read. A symlink to nothing stands for one that goes away in between: the listing gives it, its
    /// own last write time is now, and its open finds no file.
    // Plant: the script passes over no file that is gone.
    #[cfg(unix)]
    #[test]
    fn a_transcript_gone_before_its_open_is_passed_over() {
        let p = place();
        let session = p.transcript(SESSION, &line(TEN), 0);
        std::os::unix::fs::symlink(p.home.join("gone"), session.with_file_name("s0.jsonl"))
            .unwrap();
        assert_eq!(p.windows_read(), found(Some(TEN), None));
    }

    /// The proof file's last write time, beside a transcript's time and alone.
    #[test]
    fn the_proof_files_time_is_read() {
        let p = place();
        let secs = ago(90 * 60);
        std::fs::write(p.proof_file(), "").unwrap();
        written_at(&p.proof_file(), secs);
        assert_eq!(p.windows_read(), found(None, Some(secs)));
        p.transcript(SESSION, &line(TEN), 0);
        assert_eq!(p.windows_read(), found(Some(TEN), Some(secs)));
    }

    /// A time in a form the keeper does not know makes the host unreadable, as a transcript's does on
    /// Linux.
    #[test]
    fn a_time_in_another_form_is_unreadable() {
        let p = place();
        p.transcript(
            SESSION,
            &(line(TEN) + &line("yesterday, by the clock Z")),
            0,
        );
        assert_eq!(
            p.windows_read(),
            Err("The read gave a line that is not a time.".to_string())
        );
    }

    /// A transcript that quotes another holds its times inside an escaped string, which do not count.
    #[test]
    fn a_time_inside_an_escaped_string_does_not_count() {
        let p = place();
        let quoted = format!(
            "{{\"text\":\"{}\",\"timestamp\":\"{NINE}\"}}\n",
            line(ELEVEN).trim_end().replace('"', "\\\"")
        );
        p.transcript(SESSION, &quoted, 0);
        assert_eq!(p.windows_read(), found(Some(NINE), None));
    }

    /// A projects path that is a file ends the read, so the host is left.
    #[test]
    fn a_projects_path_that_is_a_file_ends_the_read() {
        let p = place();
        p.transcript(".claude/projects", "", 0);
        p.cannot_read_a_transcript(&p.script());
    }

    /// A session with no `USERPROFILE`, or with one that names a folder that is not there, ends it with
    /// exit 1, which says nothing of a transcript: neither is a host with no transcript. The script
    /// sets it itself here, since a PowerShell started with none would look for the real profile on
    /// Windows.
    // Plant: the script tests only that USERPROFILE is set.
    #[test]
    fn no_profile_folder_ends_the_read() {
        let p = place();
        for set in ["$null", "$env:USERPROFILE + '-not-there'"] {
            let script = format!("$env:USERPROFILE = {set}\n{}", p.script());
            another_error(&p.answer_to(&script));
        }
    }

    /// Makes `path` a file that no other open of it can read, for as long as the value lives: of mode
    /// 0 here, and held open sharing nothing on Windows.
    #[cfg(unix)]
    fn unreadable(path: &Path) -> std::fs::File {
        use std::os::unix::fs::PermissionsExt;
        let held = std::fs::File::open(path).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
        assert!(
            std::fs::File::open(path).is_err(),
            "This user reads a file of mode 0, so the test shows nothing"
        );
        held
    }

    #[cfg(windows)]
    fn unreadable(path: &Path) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(path)
            .unwrap();
        assert!(std::fs::File::open(path).is_err());
        held
    }

    /// A file in the window that cannot be read ends the read, though another says a time.
    // Plant: the script passes over any file it cannot open.
    #[test]
    fn an_unreadable_file_in_the_window_ends_the_read() {
        let p = place();
        p.transcript(SESSION, &line(TEN), 0);
        let file = p.transcript(DEEPER, &line(ELEVEN), 0);
        let _held = unreadable(&file);
        p.cannot_read_a_transcript(&p.script());
    }

    /// The same file out of the window is never opened, and ends nothing.
    // Plant: the script's window is taken out.
    #[test]
    fn an_unreadable_file_out_of_the_window_ends_nothing() {
        let p = place();
        p.transcript(SESSION, &line(TEN), 0);
        let file = p.transcript(DEEPER, &line(ELEVEN), 3 * 3600);
        let _held = unreadable(&file);
        assert_eq!(p.windows_read(), found(Some(TEN), None));
    }

    /// Runs the script while this user has no access to `folder`, and shows that it cannot read the
    /// transcripts.
    #[cfg(unix)]
    fn a_shut_folder_ends_the_read(p: &Place, folder: &Path) {
        use std::os::unix::fs::PermissionsExt;
        let mode = |m| {
            std::fs::set_permissions(folder, std::fs::Permissions::from_mode(m)).unwrap();
        };
        let script = p.script();
        mode(0o000);
        let shut = std::fs::read_dir(folder).is_err();
        let out = p.answer_to(&script);
        // Before any assertion, so that the throwaway folder can be deleted.
        mode(0o700);
        assert!(
            shut,
            "This user reads a folder of mode 0, so the test shows nothing"
        );
        transcript_unreadable(&out);
    }

    /// A folder below the projects folder that cannot be listed ends the read too.
    // Plant: the script goes on after an error.
    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_listed_ends_the_read() {
        let p = place();
        p.transcript(SESSION, &line(TEN), 0);
        let file = p.transcript(DEEPER, &line(ELEVEN), 0);
        a_shut_folder_ends_the_read(&p, file.parent().unwrap());
    }

    /// And so does a projects folder that cannot be asked about: it is not one that is not there.
    // Plant: `Test-There` takes any error as not there.
    #[cfg(unix)]
    #[test]
    fn a_projects_folder_that_cannot_be_reached_ends_the_read() {
        let p = place();
        p.transcript(SESSION, &line(TEN), 0);
        a_shut_folder_ends_the_read(&p, &p.home.join(".claude"));
    }

    /// A proof file that cannot be asked about ends the read with exit 1: it is no transcript, and what
    /// was printed before it counts for nothing.
    // Plant: `Test-There` takes any error as not there.
    #[cfg(unix)]
    #[test]
    fn a_proof_file_that_cannot_be_reached_ends_the_read() {
        use std::os::unix::fs::PermissionsExt;
        let p = place();
        p.transcript(SESSION, &line(TEN), 0);
        let folder = p.root.join("shut");
        std::fs::create_dir(&folder).unwrap();
        let proof = p.proof_file().to_str().unwrap().to_string();
        let script = p.script();
        assert_eq!(script.matches(&proof).count(), 1);
        let script = script.replace(&proof, folder.join("alive").to_str().unwrap());
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o000)).unwrap();
        let out = p.answer_to(&script);
        // Before any assertion, so that the throwaway folder can be deleted.
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).unwrap();
        another_error(&out);
    }

    /// What only Windows shows: how a file that a session holds open is shared and dated.
    #[cfg(windows)]
    mod on_windows {
        use super::*;
        use std::io::Write;
        use std::os::windows::fs::OpenOptionsExt;

        /// `FILE_SHARE_READ | FILE_SHARE_WRITE`.
        const READ_WRITE: u32 = 0x1 | 0x2;

        /// `path` opened to append, sharing read and write, as a session that writes it holds it.
        fn a_writer(path: &Path) -> std::fs::File {
            std::fs::OpenOptions::new()
                .append(true)
                .share_mode(READ_WRITE)
                .open(path)
                .unwrap()
        }

        /// A transcript whose writer still has it open is read.
        // Plant: the file is opened sharing read alone, which only a Windows run can show.
        #[test]
        fn a_file_its_writer_holds_open_is_read() {
            let p = place();
            let file = p.transcript(SESSION, &line(TEN), 0);
            let _writer = a_writer(&file);
            assert_eq!(p.windows_read(), found(Some(TEN), None));
        }

        /// A transcript held open with no sharing makes the host unreadable for as long as it is held,
        /// and no longer.
        // Plant: the script passes over any file it cannot open.
        #[test]
        fn a_file_held_with_no_sharing_ends_the_read_until_it_is_let_go() {
            let p = place();
            let file = p.transcript(SESSION, &line(TEN), 0);
            let held = std::fs::OpenOptions::new()
                .append(true)
                .share_mode(0)
                .open(&file)
                .unwrap();
            p.cannot_read_a_transcript(&p.script());
            drop(held);
            assert_eq!(p.windows_read(), found(Some(TEN), None));
        }

        /// A transcript made and last closed 3 hours ago, written now by a holder that still has it
        /// open, counts as written now, though the folder's listing MAY still give the old time.
        // Plant: the time is taken from the listing, which only a Windows run can show.
        #[test]
        fn a_file_written_now_by_its_holder_is_in_the_window() {
            let p = place();
            let file = p.transcript(SESSION, &line(TEN), 3 * 3600);
            let mut writer = a_writer(&file);
            writer.write_all(line(ELEVEN).as_bytes()).unwrap();
            assert_eq!(p.windows_read(), found(Some(ELEVEN), None));
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The real runner, on Windows: its bound, its kill, its batch form.

#[cfg(windows)]
mod real {
    use super::*;
    use crate::idle::{ProcessIdleRunner, cmd_line};
    use agentspace_keeper_win::KillJob;

    fn cmd_exe() -> PathBuf {
        let root = std::env::var_os("SystemRoot").expect("SystemRoot is set on Windows");
        PathBuf::from(root).join("System32").join("cmd.exe")
    }

    /// `cmd.exe /d /c <batch> <args>`, as the check hands a batch to the runner.
    fn batch_args(batch: &Path, args: &[&str]) -> Vec<String> {
        let mut all = vec![
            "/d".to_string(),
            "/c".to_string(),
            batch.to_string_lossy().into_owned(),
        ];
        all.extend(args.iter().map(|a| (*a).to_string()));
        all
    }

    /// A tree of three cmd.exe in `dir`, for the kill's tests (D138, J1 and J2). The root,
    /// `root.cmd`, starts `hold.cmd` with `start /b`, so that the grandchild inherits the root's
    /// stdout and stderr. The grandchild opens `held.txt`, then writes its marker, `ready.txt`, and
    /// holds both the file and the root's streams for about 10 minutes. The root waits for the
    /// marker; then, when `root_exits`, it writes `root-done.txt` and ends at once, and otherwise
    /// it stays about 10 minutes too. Each hold starts only once the marker is written, so it
    /// outlasts the longest of [`TREE_BOUNDS`] by construction. Each batch names the other by its
    /// full path, since cmd.exe may be set not to look in the working folder. Returns the root's
    /// path.
    fn held_tree(dir: &Path, root_exits: bool) -> PathBuf {
        let hold = dir.join("hold.cmd");
        std::fs::write(
            &hold,
            "@echo off\r\n(\r\necho up>ready.txt\r\nping -n 601 127.0.0.1 >nul\r\n) 2>held.txt\r\n",
        )
        .unwrap();
        let end = if root_exits {
            "echo done>root-done.txt\r\nexit /b 0\r\n"
        } else {
            "ping -n 601 127.0.0.1 >nul\r\n"
        };
        let root = dir.join("root.cmd");
        std::fs::write(
            &root,
            format!(
                "@echo off\r\ncd /d \"{}\"\r\nstart \"\" /b cmd /d /c \"{}\"\r\n:w\r\n\
                 if exist ready.txt goto up\r\nping -n 2 127.0.0.1 >nul\r\ngoto w\r\n:up\r\n{end}",
                dir.display(),
                hold.display()
            ),
        )
        .unwrap();
        root
    }

    /// `ERROR_SHARING_VIOLATION`.
    const SHARING_VIOLATION: i32 = 32;

    /// Whether `file` is held open by a process: an open of it that shares nothing is refused for
    /// sharing. A file that does not exist is not held.
    fn held(file: &Path) -> bool {
        use std::os::windows::fs::OpenOptionsExt;
        match std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(file)
        {
            Ok(_) => false,
            Err(e) => e.raw_os_error() == Some(SHARING_VIOLATION),
        }
    }

    /// Waits up to `limit` for `file` to be held no longer. The kill waits for the job's processes
    /// to have ended, so this returns at once when it worked; the limit only ends a test that
    /// fails.
    fn released_within(file: &Path, limit: Duration) -> bool {
        let until = std::time::Instant::now() + limit;
        loop {
            if !held(file) {
                return true;
            }
            if std::time::Instant::now() >= until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    #[test]
    fn a_child_past_its_bound_is_past_bound() {
        let p = place();
        let root = held_tree(&p.root, false);
        let runner = ProcessIdleRunner::new();
        let got = runner.run(&plain(
            &cmd_exe(),
            &batch_args(&root, &[]),
            &p.root,
            Duration::from_secs(1),
        ));
        assert_eq!(got, Err(IdleRunError::PastBound));
    }

    /// The bounds a kill's test gives the runner in turn, each with a fresh tree, until the tree
    /// has written its markers by the time the run returns (D138, J2). Two whole-workspace builds
    /// held a starting cmd.exe chain back past a 10-second bound (v1.2-T01's run 146), so no one
    /// bound is a window the tree is sure to meet. The first is short, so an unloaded run takes
    /// about 10 seconds, and the tree's holds outlast the longest.
    const TREE_BOUNDS: [Duration; 3] = [
        Duration::from_secs(10),
        Duration::from_secs(60),
        Duration::from_secs(300),
    ];

    /// How long a kill's test waits for `held.txt` to be free. A kill that worked has already
    /// waited for the job's processes to end, so it is free at once; the limit only ends a test
    /// that fails.
    const RELEASE_LIMIT: Duration = Duration::from_secs(60);

    /// Runs a fresh [`held_tree`] under the runner, with each of [`TREE_BOUNDS`] in turn, until a
    /// run returns with every one of `markers` written by the tree, and returns that run's place
    /// and result. A run that returns without them judges nothing and is not the test's outcome:
    /// its tree had not reached the state the test kills when the bound passed, and its job was
    /// ended with it. The test so judges the kill only of a tree that had written its markers,
    /// whatever the load, and never on a wall-clock window being met. Each run writes one line
    /// on stderr naming `test`, its bound and whether it was judged, so a run under
    /// `--nocapture` shows which bound judged the kill. Panics, failing the test, when no bound
    /// saw the markers. A marker is written by a process in the job, so one written as the bound
    /// passes is from a tree the kill still ends whole.
    ///
    /// Every run, judged or not, MUST return `PastBound`: the tree's root never ends, or its
    /// grandchild holds the root's stdout for about 10 minutes, so a sound runner can return
    /// nothing else. The retry forgives only a slow tree, never what the runner returned (the
    /// review of 7080496). A run that judges nothing but whose grandchild had started MUST also
    /// have freed `held.txt`.
    fn run_tree_until_markers(
        test: &str,
        root_exits: bool,
        markers: &[&str],
    ) -> (Place, Result<IdleRun, IdleRunError>) {
        let runner = ProcessIdleRunner::new();
        for bound in TREE_BOUNDS {
            let p = place();
            let root = held_tree(&p.root, root_exits);
            let got = runner.run(&plain(&cmd_exe(), &batch_args(&root, &[]), &p.root, bound));
            assert_eq!(
                got,
                Err(IdleRunError::PastBound),
                "a run of the tree at its bound of {} s returned something other than PastBound",
                bound.as_secs()
            );
            if markers.iter().all(|m| p.root.join(m).exists()) {
                eprintln!(
                    "{test}: The tree was judged at its bound of {} s.",
                    bound.as_secs()
                );
                return (p, got);
            }
            eprintln!(
                "{test}: The tree had not written its markers by its bound of {} s; that run judges nothing.",
                bound.as_secs()
            );
            if p.root.join("ready.txt").exists() {
                assert!(
                    released_within(&p.root.join("held.txt"), RELEASE_LIMIT),
                    "the grandchild of a run that judged nothing still holds held.txt"
                );
            }
        }
        panic!("the tree never wrote {markers:?} before its bound passed, at any of the bounds");
    }

    /// The bound's kill takes the child's whole tree: a root still running at its bound, whose
    /// grandchild had written its marker, `ready.txt`, by the time the run returned, is killed with
    /// its job, and the grandchild's `held.txt` is free.
    #[test]
    fn the_bound_kills_the_childs_tree() {
        let (p, got) =
            run_tree_until_markers("the_bound_kills_the_childs_tree", false, &["ready.txt"]);
        assert_eq!(got, Err(IdleRunError::PastBound));
        assert!(
            released_within(&p.root.join("held.txt"), RELEASE_LIMIT),
            "the grandchild still holds held.txt"
        );
    }

    /// #0316, D138's J1: a grandchild that holds the child's stdout after the child itself has
    /// ended is killed at the bound, though no parent PID leads to it any more: it is in the job.
    /// The root ends only once the grandchild has written its marker, and the test judges a run
    /// whose root had written `root-done.txt` by the time it returned. A kill that walks the tree
    /// from the child finds no child, and leaves it.
    #[test]
    fn a_grandchild_whose_parent_ended_is_killed_with_the_job() {
        let (p, got) = run_tree_until_markers(
            "a_grandchild_whose_parent_ended_is_killed_with_the_job",
            true,
            &["ready.txt", "root-done.txt"],
        );
        assert_eq!(
            got,
            Err(IdleRunError::PastBound),
            "stdout was held past the bound"
        );
        assert!(
            released_within(&p.root.join("held.txt"), RELEASE_LIMIT),
            "the grandchild still holds held.txt"
        );
    }

    /// Runs a [`held_tree`] with a bound far past the test's, sets the keeper's end once the tree has
    /// written every one of `markers`, and gives the run's place and answer.
    fn cut_the_tree(root_exits: bool, markers: &[&str]) -> (Place, Answer) {
        let p = place();
        let root = held_tree(&p.root, root_exits);
        let ending = AtomicBool::new(false);
        let args = batch_args(&root, &[]);
        let longest = TREE_BOUNDS[TREE_BOUNDS.len() - 1];
        let got = std::thread::scope(|s| {
            let run = s.spawn(|| {
                ProcessIdleRunner::new().run(&IdleCall {
                    ending: Some(&ending),
                    ..plain(&cmd_exe(), &args, &p.root, longest * 2)
                })
            });
            let until = std::time::Instant::now() + longest;
            while !markers.iter().all(|m| p.root.join(m).exists()) {
                if std::time::Instant::now() >= until {
                    // Lets the run end, so the test fails rather than hangs.
                    ending.store(true, Ordering::SeqCst);
                    panic!("the tree never wrote {markers:?}");
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            ending.store(true, Ordering::SeqCst);
            run.join().unwrap()
        });
        (p, got)
    }

    /// D172 K8: the keeper's end ends a child that hangs, with its whole tree, long before its bound.
    // Plant: ka22-end-leaves-a-read.
    #[test]
    fn the_keepers_end_kills_the_childs_tree() {
        let (p, got) = cut_the_tree(false, &["ready.txt"]);
        assert_eq!(got, Err(IdleRunError::Ended));
        assert!(
            released_within(&p.root.join("held.txt"), RELEASE_LIMIT),
            "the grandchild still holds held.txt"
        );
    }

    /// D172 K8: the same for a grandchild that holds the stream of a child that is ending or has
    /// ended. That the wait for a stream alone is cut short is
    /// `a_streams_wait_ends_with_the_keeper_or_at_the_bound`'s, on every target.
    // Plant: ka22-end-leaves-a-read.
    #[test]
    fn the_keepers_end_kills_a_grandchild_whose_parent_ended() {
        let (p, got) = cut_the_tree(true, &["ready.txt", "root-done.txt"]);
        assert_eq!(got, Err(IdleRunError::Ended));
        assert!(
            released_within(&p.root.join("held.txt"), RELEASE_LIMIT),
            "the grandchild still holds held.txt"
        );
    }

    /// D171 G2: the ssh read's variable reaches the child, through a batch as the check starts one,
    /// and the keeper's own environment is not changed. Without it the child sees none.
    #[test]
    fn a_calls_variable_reaches_the_child_alone() {
        let p = place();
        let batch = p.root.join("env.cmd");
        std::fs::write(&batch, b"@echo [%AGENTSPACE_NO_START%]\r\n").unwrap();
        let before = std::env::var_os("AGENTSPACE_NO_START");
        let args = batch_args(&batch, &[]);
        let program = cmd_exe();
        let call = plain(&program, &args, &p.root, Duration::from_secs(30));
        let given = ProcessIdleRunner::new().run(&IdleCall {
            env: idle::SSH_ENV,
            ..call
        });
        assert!(given == stdout(0, "[1]\r\n"), "the child was not given it");
        let plain_run =
            ProcessIdleRunner::new().run(&plain(&program, &args, &p.root, Duration::from_secs(30)));
        assert!(plain_run == stdout(0, "[]\r\n"), "the child was given one");
        assert!(
            std::env::var_os("AGENTSPACE_NO_START") == before,
            "the keeper's own environment changed"
        );
    }

    /// The control, D138's J2: the tree outlives a kill of its root alone, so the two tests above
    /// can fail. It waits on the grandchild's marker, `ready.txt`, written at its start once it
    /// holds `held.txt`, never on a wall-clock window: the limit below, the longest of
    /// [`TREE_BOUNDS`], only ends a test whose marker never comes. It then kills the root alone and
    /// reaps it, and `held.txt` is still held. The tree runs in a job of the test's own, closed
    /// when the test ends, so it leaves nothing behind.
    #[test]
    fn killing_the_root_alone_leaves_the_tree() {
        use std::os::windows::process::CommandExt;
        let p = place();
        let root = held_tree(&p.root, false);
        let job = KillJob::new().expect("a job can be made");
        let mut child = std::process::Command::new(cmd_exe())
            .raw_arg("/d")
            .raw_arg("/c")
            .raw_arg(cmd_line(&[root.to_string_lossy().into_owned()]).unwrap())
            .current_dir(&p.root)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            // CREATE_NO_WINDOW | CREATE_SUSPENDED: the root joins the job before it runs.
            .creation_flags(0x0800_0000 | 0x0000_0004)
            .spawn()
            .expect("cmd.exe can be started");
        job.adopt_suspended(&child).expect("the root joins the job");
        let marker = p.root.join("ready.txt");
        let until = std::time::Instant::now() + TREE_BOUNDS[TREE_BOUNDS.len() - 1];
        while !marker.exists() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(marker.exists(), "the grandchild wrote its marker");
        child.kill().expect("the root can be killed");
        let _ = child.wait();
        assert!(
            held(&p.root.join("held.txt")),
            "the grandchild still holds held.txt"
        );
        let _ = job.terminate(Duration::from_secs(10));
    }

    /// A batch gets each argument whole, with its quotes doubled, and no `|` in one is cmd's.
    #[test]
    fn a_batch_gets_its_arguments_quoted_for_cmd() {
        let p = place();
        let batch = p.root.join("echo args.cmd");
        std::fs::write(&batch, b"@echo %*\r\n").unwrap();
        let runner = ProcessIdleRunner::new();
        let got = runner
            .run(&plain(
                &cmd_exe(),
                &batch_args(&batch, &["-o", r#"a|findstr "x" & echo y"#]),
                &p.root,
                Duration::from_secs(30),
            ))
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&got.stdout),
            "\"-o\" \"a|findstr \"\"x\"\" & echo y\"\r\n"
        );
    }

    /// Set for the child that runs `a_child_that_says_whether_it_is_throttled` in earnest.
    const THROTTLE_CHILD: &str = "AGENTSPACE_KEEPER_TEST_THROTTLE_CHILD";
    const THROTTLING_OFF: &str = "execution-speed-off=true";
    const THROTTLING_ON: &str = "execution-speed-off=false";

    /// Runs only as the child of the test below: it says whether execution-speed throttling is off
    /// for its own process, and does nothing else.
    #[test]
    fn a_child_that_says_whether_it_is_throttled() {
        if std::env::var_os(THROTTLE_CHILD).is_none() {
            return;
        }
        let state = agentspace_run::throttling_of_current_process().expect("The state reads");
        println!("execution-speed-off={}", state.execution_speed_off());
    }

    /// D161 P2 for the check's programs: a program the runner starts has execution-speed throttling
    /// turned off before it runs (D161 P1, D171 G6), by what it reads of itself. The control, the
    /// same program started plainly, says it is not, so the check can tell.
    // Plant: the `unthrottle_child` call in idle.rs is removed.
    #[test]
    fn a_program_the_check_starts_runs_with_throttling_off() {
        let p = place();
        let exe = std::env::current_exe().unwrap();
        let args: Vec<String> = [
            "idle_tests::real::a_child_that_says_whether_it_is_throttled",
            "--exact",
            "--nocapture",
        ]
        .map(str::to_string)
        .to_vec();
        let got = ProcessIdleRunner::new()
            .run(&IdleCall {
                env: &[(THROTTLE_CHILD, "1")],
                ..plain(&exe, &args, &p.root, Duration::from_secs(60))
            })
            .expect("the child runs");
        let text = String::from_utf8_lossy(&got.stdout);
        assert!(text.contains(THROTTLING_OFF), "{text}");
        let control = std::process::Command::new(&exe)
            .args(&args)
            .env(THROTTLE_CHILD, "1")
            .current_dir(&p.root)
            .output()
            .expect("the control runs");
        let text = String::from_utf8_lossy(&control.stdout);
        assert!(text.contains(THROTTLING_ON), "the control: {text}");
    }

    #[test]
    fn a_batchs_exit_code_comes_back() {
        let p = place();
        let batch = p.root.join("three.cmd");
        std::fs::write(&batch, b"@exit /b 3\r\n").unwrap();
        let runner = ProcessIdleRunner::new();
        let got = runner
            .run(&plain(
                &cmd_exe(),
                &batch_args(&batch, &[]),
                &p.root,
                Duration::from_secs(30),
            ))
            .unwrap();
        assert_eq!(got.exit, 3);
    }

    #[test]
    fn a_child_writing_to_stderr_comes_back_on_stderr() {
        let p = place();
        let batch = p.root.join("err.cmd");
        std::fs::write(&batch, b"@echo State     running 1>&2\r\n").unwrap();
        let runner = ProcessIdleRunner::new();
        let got = runner
            .run(&plain(
                &cmd_exe(),
                &batch_args(&batch, &[]),
                &p.root,
                Duration::from_secs(30),
            ))
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&got.stderr),
            "State     running \r\n"
        );
    }

    #[test]
    fn a_program_that_does_not_exist_cannot_start() {
        let p = place();
        let runner = ProcessIdleRunner::new();
        let got = runner.run(&plain(
            &p.root.join("missing.exe"),
            &[],
            &p.root,
            Duration::from_secs(5),
        ));
        assert_eq!(
            got,
            Err(IdleRunError::CannotStart("Windows error 2.".to_string()))
        );
    }

    #[test]
    fn a_batch_argument_with_a_percent_sign_is_refused() {
        let p = place();
        let batch = p.root.join("echo.cmd");
        std::fs::write(&batch, b"@echo %*\r\n").unwrap();
        let runner = ProcessIdleRunner::new();
        let got = runner.run(&plain(
            &cmd_exe(),
            &batch_args(&batch, &["%PATH%"]),
            &p.root,
            Duration::from_secs(5),
        ));
        assert!(matches!(got, Err(IdleRunError::CannotStart(_))));
    }
}

include!("named_host_idle_tests.rs");
