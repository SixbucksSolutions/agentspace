//! Shared fakes, fixtures and adapters for the keeper's front and pass (E0.06-T01-S06).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. Every expectation is taken
//! from docs/keeper.md, docs/state.md and the pinned `agentspace-keeper-api`, never from the
//! crate's code (D31, D42). Fixtures only ever name made-up values. Every test works in a
//! throwaway folder under the temp folder, and no test reads the real environment: the library
//! tests hand the pass its variables, and the binary tests point USERPROFILE, HOME, LOCALAPPDATA
//! and APPDATA at a throwaway home.
//!
//! **The adapters.** Every call into the crate's own API beyond the pin is gathered in the section
//! "The adapters" below, and nowhere else. The dev lead adapts that section, and only that
//! section, to the implementation. The API it uses, as the crate has it:
//!
//! - `agentspace_keeper::Records`, the trait of the holder record's file (architect,
//!   2026-11-19, D42): `read(&self, &Path) -> Option<HolderRecord>`, `write(&self, &Path,
//!   &HolderRecord) -> Result<(), String>`, `remove(&self, &Path) -> Result<(), String>`. The
//!   `&Path` is the state folder.
//! - `agentspace_keeper::Deps { processes, matcher, starter, locks, clock, records }`, each a
//!   `&dyn` of the matching trait.
//! - `agentspace_keeper::Env { var, cwd, own_exe }`: `var` looks up an environment variable,
//!   `cwd` is the working folder, `own_exe` is the keeper's own program's path.
//! - `agentspace_keeper::run(args: &[String], env: &Env, deps: &Deps, stdout, stderr) -> i32`:
//!   the whole run of a one-pass keeper, command line included, writing only to the two streams
//!   it is given, and returning the exit code.
//!
//! The alias refusal of keeper.md's "Before the start" is not public API (architect, 2026-11-19,
//! for E0.06-T01-S06): no schema-valid lease state can reach it, so it is tested by a unit test
//! inside the crate (`src/pass.rs`), and has no adapter here.

#![allow(
    dead_code,
    reason = "The keeper's many test programs share this harness, and each uses a part of it"
)]

mod fake_guard;
mod guard;

pub use fake_guard::*;
pub use guard::*;

use agentspace_keeper_api::{
    Clock, HolderRecord, Locks, Matcher, ProcessInfo, Processes, Query, StartRequest, Started,
    Starter, Stopped, Taken,
};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;
use tempfile::TempDir;

// ---------------------------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------------------------

/// The pass time most tests give with `-Now`.
pub const NOW: &str = "2026-11-19T12:00:00Z";
/// An expiry an hour after `NOW`.
pub const LATER: &str = "2026-11-19T13:00:00Z";
/// An expiry two hours after `NOW`.
pub const LATEST: &str = "2026-11-19T14:00:00Z";

pub const ID_A: &str = "3f2a9c1e-1111-4222-8333-444455556666";
pub const ID_B: &str = "9b1d0c77-2222-4333-9444-555566667777";
pub const ID_C: &str = "0a0a0a0a-3333-4444-a555-666677778888";
pub const ID_D: &str = "0a0a0a0b-3333-4444-a555-666677778888";

/// The alias a lease of project `swimcoach` has.
pub fn alias_of(id: &str) -> String {
    format!("agentspace-swimcoach-{}", &id[..8])
}

fn lease_base(id: &str, state: &str) -> Value {
    json!({
        "id": id,
        "project": "swimcoach",
        "state": state,
        "platform": "linux/arm64",
        "profile": "agent-linux",
        "size": "m",
        "ttl_seconds": 3600,
        "created_at": "2026-11-19T10:00:00Z",
        "driver": "ec2"
    })
}

/// A stored `ready` lease that expires at `expires_at`.
pub fn ready(id: &str, expires_at: &str) -> Value {
    let mut v = lease_base(id, "ready");
    let o = v.as_object_mut().unwrap();
    o.insert("expires_at".into(), json!(expires_at));
    o.insert(
        "ssh".into(),
        json!({"host_alias": alias_of(id), "user": "ubuntu"}),
    );
    v
}

/// A stored `ready` lease with another alias than the one its ID gives.
pub fn ready_with_alias(id: &str, expires_at: &str, alias: &str) -> Value {
    let mut v = ready(id, expires_at);
    v["ssh"]["host_alias"] = json!(alias);
    v
}

pub fn pending(id: &str) -> Value {
    lease_base(id, "pending")
}

/// A lease released after it was ready; it keeps its `expires_at`.
pub fn released(id: &str, expires_at: &str) -> Value {
    let mut v = lease_base(id, "released");
    let o = v.as_object_mut().unwrap();
    o.insert("expires_at".into(), json!(expires_at));
    o.insert("released_at".into(), json!("2026-11-19T10:30:00Z"));
    v
}

pub fn unsatisfiable(id: &str) -> Value {
    let mut v = lease_base(id, "unsatisfiable");
    v["platform"] = json!("windows/amd64");
    v["reasons"] = json!([{"code": "unsupported_platform",
        "message": "Platform 'windows/amd64' is not supported; v0 supports linux/arm64 only."}]);
    v
}

pub fn file_bytes(records: Vec<Value>) -> Vec<u8> {
    serde_json::to_vec(&json!({"version": 0, "leases": records})).unwrap()
}

/// A holder with a made-up PID and start time, for the lease `id` and its own alias.
pub fn holder_for(pid: u32, id: &str) -> HolderRecord {
    HolderRecord {
        port: None,
        pid,
        process_started_at: "2026-11-19T11:30:00.123Z".to_string(),
        lease_id: id.to_string(),
        alias: alias_of(id),
    }
}

/// One log line as the keeper writes it, LF included.
///
/// A line of swimcoach's host's turn carries ` host=swimcoach` after `pid` and before `reason`
/// (keeper.md, Log lines: A pass's line; D128): `started`, `kept`, `stopped`, `lost`, `idle` and
/// `rotated`, and a `failed` that names a lease, which is a start or a stop. A line of the pass
/// itself carries none: `skipped`, and a `failed` with `lease=-`; [`turn_failed_line`] is a
/// turn's `failed` with `lease=-`.
pub fn line(
    time: &str,
    action: &str,
    lease: &str,
    alias: &str,
    pid: &str,
    reason: Option<&str>,
) -> String {
    let names_a_holder = matches!(
        action,
        "started" | "kept" | "stopped" | "lost" | "idle" | "rotated"
    ) || (action == "failed" && lease != "-");
    let host = if names_a_holder {
        " host=swimcoach"
    } else {
        ""
    };
    match reason {
        Some(r) => {
            format!("{time} {action} lease={lease} alias={alias} pid={pid}{host} reason={r}\n")
        }
        None => format!("{time} {action} lease={lease} alias={alias} pid={pid}{host}\n"),
    }
}

/// swimcoach's host's `idle` line.
pub fn idle_line(time: &str) -> String {
    line(time, "idle", "-", "-", "-", None)
}

/// The `failed` line of a pass's own error.
pub fn failed_line(time: &str, reason: &str) -> String {
    line(time, "failed", "-", "-", "-", Some(reason))
}

/// The `failed` line of an error that ends swimcoach's host's turn, such as a record that cannot be
/// removed: `lease=-`, with the host's `host=` field (keeper.md, A pass's line; D128).
pub fn turn_failed_line(time: &str, reason: &str) -> String {
    format!("{time} failed lease=- alias=- pid=- host=swimcoach reason={reason}\n")
}

/// Milliseconds since the Unix epoch of a UTC time (proleptic Gregorian, civil-from-days).
pub fn ms_of(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> i64 {
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (mo + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    ((days * 24 + h) * 60 + mi) * 60_000 + s * 1000
}

/// `NOW` as milliseconds.
pub fn now_ms() -> i64 {
    ms_of(2026, 11, 19, 12, 0, 0)
}

/// A path that holds the three given parts, whatever the platform's separator.
pub fn join(base: &Path, parts: &[&str]) -> PathBuf {
    let mut p = base.to_path_buf();
    for part in parts {
        p.push(part);
    }
    p
}

// ---------------------------------------------------------------------------------------------
// The fakes of the pinned traits
// ---------------------------------------------------------------------------------------------

/// What the fakes saw, in order, for one run. Each is one short text:
/// `clock`, `lock:pass`, `lock:keeper`, `release:pass`, `self_check`, `store:read`,
/// `store:write`, `store:remove`, `query:<pid>`, `stop:<pid>`, `start:<lease id>`.
pub type Events = Rc<RefCell<Vec<String>>>;

pub struct FakeClock {
    events: Events,
    ms: Cell<i64>,
    mono: Cell<Duration>,
}

impl FakeClock {
    pub fn advance(&self, ms: i64) {
        self.ms.set(self.ms.get() + ms);
    }
    pub fn set_ms(&self, ms: i64) {
        self.ms.set(ms);
    }
}

impl Clock for FakeClock {
    fn utc_now_ms(&self) -> i64 {
        self.events.borrow_mut().push("clock".to_string());
        self.ms.get()
    }
    fn monotonic(&self) -> Duration {
        self.mono.get()
    }
    fn sleep(&self, d: Duration) {
        self.mono.set(self.mono.get() + d);
        self.advance(d.as_millis() as i64);
    }
}

/// How the fake pass lock answers.
#[derive(Clone)]
pub enum PassMode {
    Held,
    Skipped,
    Failed(String),
    Busy(Option<u32>),
}

struct Guard(Events);

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.borrow_mut().push("release:pass".to_string());
    }
}

pub struct FakeLocks {
    events: Events,
    clock: Rc<FakeClock>,
    pub pass_mode: RefCell<PassMode>,
    /// How many milliseconds the pass lock "waits" before it answers.
    pub wait_ms: Cell<i64>,
    pub pass_dirs: RefCell<Vec<PathBuf>>,
}

impl Locks for FakeLocks {
    fn pass(&self, state_dir: &Path) -> Taken {
        self.events.borrow_mut().push("lock:pass".to_string());
        self.pass_dirs.borrow_mut().push(state_dir.to_path_buf());
        self.clock.advance(self.wait_ms.get());
        match self.pass_mode.borrow().clone() {
            PassMode::Held => Taken::Held(Box::new(Guard(self.events.clone()))),
            PassMode::Skipped => Taken::Skipped,
            PassMode::Failed(e) => Taken::Failed(e),
            PassMode::Busy(p) => Taken::Busy(p),
        }
    }
    fn keeper(&self, _state_dir: &Path) -> Taken {
        self.events.borrow_mut().push("lock:keeper".to_string());
        Taken::Failed("A one-pass run never takes the keeper lock.".to_string())
    }
}

pub struct FakeMatcher {
    events: Events,
    pub self_check_result: RefCell<Result<(), String>>,
    /// Every `is_holder` call: the command line, the ssh program and the alias.
    pub calls: RefCell<Vec<(String, PathBuf, String)>>,
}

impl FakeMatcher {
    /// The command this fake reads as the holder's: its own `holder_command`.
    pub fn command_for(ssh_exe: &Path, alias: &str) -> String {
        format!(
            "\"{}\" -N -o ExitOnForwardFailure=yes -o ConnectTimeout=120 {}",
            ssh_exe.display(),
            alias
        )
    }
}

impl Matcher for FakeMatcher {
    fn holder_command(&self, ssh_exe: &Path, alias: &str) -> String {
        FakeMatcher::command_for(ssh_exe, alias)
    }
    fn is_holder(&self, command_line: &str, ssh_exe: &Path, alias: &str) -> bool {
        self.calls.borrow_mut().push((
            command_line.to_string(),
            ssh_exe.to_path_buf(),
            alias.to_string(),
        ));
        command_line == FakeMatcher::command_for(ssh_exe, alias)
    }
    fn self_check(&self) -> Result<(), String> {
        self.events.borrow_mut().push("self_check".to_string());
        self.self_check_result.borrow().clone()
    }
}

pub struct FakeProcesses {
    events: Events,
    pub queries: RefCell<HashMap<u32, Query>>,
    pub stop_result: RefCell<Stopped>,
    /// Every stop: the holder named, and the ssh program given.
    pub stops: RefCell<Vec<(HolderRecord, PathBuf)>>,
}

impl Processes for FakeProcesses {
    fn query(&self, pid: u32) -> Query {
        self.events.borrow_mut().push(format!("query:{pid}"));
        self.queries
            .borrow()
            .get(&pid)
            .cloned()
            .unwrap_or(Query::Gone)
    }
    fn stop(&self, holder: &HolderRecord, ssh_exe: &Path, _matcher: &dyn Matcher) -> Stopped {
        self.events
            .borrow_mut()
            .push(format!("stop:{}", holder.pid));
        self.stops
            .borrow_mut()
            .push((holder.clone(), ssh_exe.to_path_buf()));
        self.stop_result.borrow().clone()
    }
}

/// What a start was handed, copied, with what the matcher it was given answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestSeen {
    pub state_dir: PathBuf,
    pub profile: PathBuf,
    pub ssh_exe: PathBuf,
    pub lease_id: String,
    pub alias: String,
    pub own_exe: PathBuf,
    /// `matcher.holder_command(ssh_exe, alias)` on the matcher the pass handed the starter.
    pub matcher_command: String,
}

pub struct FakeStarter {
    events: Events,
    clock: Rc<FakeClock>,
    pub result: RefCell<Started>,
    /// How many milliseconds a start "takes" on the fake clock.
    pub takes_ms: Cell<i64>,
    pub requests: RefCell<Vec<RequestSeen>>,
    /// When set, a start gives a holder with this PID for the lease and alias it was asked for,
    /// whatever `result` says.
    pub echo_pid: Cell<Option<u32>>,
}

impl Starter for FakeStarter {
    fn start(&self, req: &StartRequest, matcher: &dyn Matcher) -> Started {
        self.events
            .borrow_mut()
            .push(format!("start:{}", req.lease_id));
        self.clock.advance(self.takes_ms.get());
        self.requests.borrow_mut().push(RequestSeen {
            state_dir: req.state_dir.to_path_buf(),
            profile: req.profile.to_path_buf(),
            ssh_exe: req.ssh_exe.to_path_buf(),
            lease_id: req.lease_id.to_string(),
            alias: req.alias.to_string(),
            own_exe: req.own_exe.to_path_buf(),
            matcher_command: matcher.holder_command(req.ssh_exe, req.alias),
        });
        if let Some(pid) = self.echo_pid.get() {
            return Started::Holder(HolderRecord {
                port: None,
                pid,
                process_started_at: "2026-11-19T11:59:59.000Z".to_string(),
                lease_id: req.lease_id.to_string(),
                alias: req.alias.to_string(),
            });
        }
        self.result.borrow().clone()
    }
}

/// The fake of the holder record's file (architect, 2026-11-19, D42). It holds swimcoach's record
/// as `Option<HolderRecord>`: a valid record, or a missing one. A record read whole and not valid,
/// and one that could not be read (D134, R1), are the real files' of another host
/// (`tests/hosts_world/mod.rs`) or the unit fakes'.
pub struct FakeStore {
    events: Events,
    pub record: RefCell<Option<HolderRecord>>,
    /// When set, `write` fails with this error and the record stays as it was.
    pub write_error: RefCell<Option<String>>,
    /// For each write: whether `board-holder.log` already held a `started` line at that moment.
    pub log_had_started_at_write: RefCell<Vec<bool>>,
    pub writes: RefCell<Vec<HolderRecord>>,
    pub dirs: RefCell<Vec<PathBuf>>,
}

impl FakeStore {
    fn read_record(&self, state_dir: &Path) -> Option<HolderRecord> {
        self.events.borrow_mut().push("store:read".to_string());
        self.dirs.borrow_mut().push(state_dir.to_path_buf());
        self.record.borrow().clone()
    }
    fn write_record(&self, state_dir: &Path, record: &HolderRecord) -> Result<(), String> {
        self.events.borrow_mut().push("store:write".to_string());
        self.dirs.borrow_mut().push(state_dir.to_path_buf());
        let log = std::fs::read_to_string(state_dir.join("board-holder.log")).unwrap_or_default();
        self.log_had_started_at_write
            .borrow_mut()
            .push(log.contains(" started lease="));
        if let Some(e) = self.write_error.borrow().clone() {
            return Err(e);
        }
        self.writes.borrow_mut().push(record.clone());
        *self.record.borrow_mut() = Some(record.clone());
        Ok(())
    }
    fn remove_record(&self, state_dir: &Path) {
        self.events.borrow_mut().push("store:remove".to_string());
        self.dirs.borrow_mut().push(state_dir.to_path_buf());
        *self.record.borrow_mut() = None;
    }
}

pub struct Fakes {
    pub processes: FakeProcesses,
    pub matcher: FakeMatcher,
    pub starter: FakeStarter,
    pub locks: FakeLocks,
    pub clock: Rc<FakeClock>,
    pub store: FakeStore,
    /// The keeper's start of the guard (a keeper's alone), which starts nothing.
    pub guard: FakeGuard,
}

// ---------------------------------------------------------------------------------------------
// The adapters: the only code that names the crate's own API
// ---------------------------------------------------------------------------------------------

/// swimcoach's host's record is the fake's, in memory; every other host's is its real file, through
/// the trait's own defaults.
impl agentspace_keeper::Records for FakeStore {
    fn read_host(
        &self,
        state_dir: &Path,
        host: &agentspace_hosts::HostKey,
    ) -> agentspace_keeper::RecordRead {
        if *host != swim_key() {
            return agentspace_keeper::FileRecords::new().read_host(state_dir, host);
        }
        self.read_record(state_dir).into()
    }
    fn write_host(
        &self,
        state_dir: &Path,
        host: &agentspace_hosts::HostKey,
        record: &HolderRecord,
    ) -> Result<(), String> {
        if *host != swim_key() {
            return agentspace_keeper::FileRecords::new().write_host(state_dir, host, record);
        }
        let written = self.write_record(state_dir, record);
        mirror_record(state_dir, self.record.borrow().is_some());
        written
    }
    fn remove_host(
        &self,
        state_dir: &Path,
        host: &agentspace_hosts::HostKey,
    ) -> Result<(), String> {
        if *host != swim_key() {
            return agentspace_keeper::FileRecords::new().remove_host(state_dir, host);
        }
        self.remove_record(state_dir);
        mirror_record(state_dir, false);
        Ok(())
    }
}

/// swimcoach's `linux/arm64` host, whose holder record the fake keeps in memory (D128).
pub fn swim_key() -> agentspace_hosts::HostKey {
    agentspace_hosts::HostKey::linux_arm64("swimcoach")
}

/// The fake's record shows in the state folder as an empty `board-holder.swimcoach.json`, so a pass
/// that lists the folder finds swimcoach's host as it finds a real record (keeper.md, The hosts of
/// a pass, item 3). Its bytes are never read: the fake answers every read.
pub fn mirror_record(state_dir: &Path, present: bool) {
    let path = state_dir.join("board-holder.swimcoach.json");
    if present {
        let _ = std::fs::write(path, b"");
    } else {
        let _ = std::fs::remove_file(path);
    }
}

/// The idle check (`Deps::idle`, D130; D171 G5) in every world of these tests: it runs nothing, and
/// each check ends at the moment it starts, so every case keeps a keeper's cadence of checks and
/// stays on one thread (#0297's pin P9: every existing keeper case stays inert).
pub struct InertChecks<'a> {
    clock: &'a dyn Clock,
    ended: Cell<Option<Duration>>,
}

impl agentspace_keeper::IdleChecks for InertChecks<'_> {
    fn start(&self, _: &agentspace_keeper::IdleSetup) {
        self.ended.set(Some(self.clock.monotonic()));
    }
    fn state(&self) -> agentspace_keeper::IdleState {
        match self.ended.get() {
            None => agentspace_keeper::IdleState::Never,
            Some(at) => agentspace_keeper::IdleState::Ended(at),
        }
    }
    fn end(&self) {}
}

/// The read of the sign-in's end (`Deps::sign_in`, D215 E1) in every world of these tests: it
/// starts nothing, so no in-process test starts an `aws`.
impl agentspace_keeper::SignInChecks for InertChecks<'_> {
    fn start(&self, _: &agentspace_keeper::IdleSetup) {}
    fn end(&self) {}
}

/// The looks at the waiting leases (`Deps::waiting`, D252 A1) in every world of these tests: they start
/// nothing, so no in-process test starts a `lease get`.
impl agentspace_keeper::WaitingChecks for InertChecks<'_> {
    fn start(&self, _: &agentspace_keeper::IdleSetup, _: &[agentspace_keeper::Board]) {}
    fn end(&self) {}
}

/// What a run in process gave back.
pub struct Ran {
    pub exit: i32,
    pub stdout: String,
    pub stderr: String,
}

/// The one place that builds the keeper's `Env` and `Deps` and calls `run`. Every in-process test
/// of the keeper, in every world of these tests, goes through it, so a field the crate adds to
/// either is adapted here and nowhere else. The guard's start is the crate's own seam,
/// `agentspace_keeper::GuardStarter` (`Deps::guard`); every world gives it a `FakeGuard`, which
/// starts nothing, and the world of a test of the real start is the built program (`Bin`).
#[expect(
    clippy::too_many_arguments,
    reason = "A keeper's command line, variables, folder and program, and one fake for each thing it can reach"
)]
pub fn keeper_run(
    args: &[String],
    vars: &BTreeMap<String, String>,
    cwd: &Path,
    own_exe: &Path,
    processes: &dyn Processes,
    matcher: &dyn Matcher,
    starter: &dyn Starter,
    locks: &dyn Locks,
    clock: &dyn Clock,
    records: &dyn agentspace_keeper::Records,
    guard: &dyn agentspace_keeper::GuardStarter,
) -> Ran {
    let var = |name: &str| -> Option<OsString> { vars.get(name).map(OsString::from) };
    let env = agentspace_keeper::Env {
        var: &var,
        cwd,
        own_exe,
    };
    let idle = InertChecks {
        clock,
        ended: Cell::new(None),
    };
    let deps = agentspace_keeper::Deps {
        processes,
        matcher,
        starter,
        locks,
        clock,
        records,
        guard,
        idle: &idle,
        sign_in: &idle,
        waiting: &idle,
    };
    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr: Vec<u8> = Vec::new();
    let exit = agentspace_keeper::run(args, &env, &deps, &mut stdout, &mut stderr);
    Ran {
        exit,
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
    }
}

/// Runs the keeper's whole command line in process, against the fakes and a world of the given
/// variables (nothing is read from the real environment).
pub fn execute_in_process(
    args: &[OsString],
    vars: &BTreeMap<String, String>,
    cwd: &Path,
    own_exe: &Path,
    fakes: &Fakes,
) -> Ran {
    let args: Vec<String> = args
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    keeper_run(
        &args,
        vars,
        cwd,
        own_exe,
        &fakes.processes,
        &fakes.matcher,
        &fakes.starter,
        &fakes.locks,
        &*fakes.clock,
        &fakes.store,
        &fakes.guard,
    )
}

// ---------------------------------------------------------------------------------------------
// The harness for pass tests
// ---------------------------------------------------------------------------------------------

/// A missing registry reads as no records, so no host and no holder (D128): a home that runs holders
/// holds swimcoach's record, `ready`, the host those cases' holders are on.
pub fn write_swimcoach_registry(home: &Path) {
    std::fs::create_dir_all(home.join(".agentspace")).unwrap();
    std::fs::write(
        home.join(".agentspace").join("hosts.json"),
        b"{\"version\":0,\"hosts\":[{\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\"}]}\n",
    )
    .unwrap();
}

pub struct Harness {
    pub tmp: TempDir,
    pub home: PathBuf,
    pub state: PathBuf,
    /// A file that exists, to give as `-SshExe`.
    pub ssh: PathBuf,
    pub own_exe: PathBuf,
    pub events: Events,
    pub fakes: Fakes,
    pub vars: BTreeMap<String, String>,
}

impl Harness {
    /// A pass world whose home holds swimcoach's record, so its leases are on swimcoach's host.
    pub fn new() -> Harness {
        Harness::build(true)
    }

    /// The same with no registry, which reads as no records (D128): the home is left as it was.
    pub fn without_registry() -> Harness {
        Harness::build(false)
    }

    fn build(with_registry: bool) -> Harness {
        let tmp = tempfile::Builder::new()
            .prefix("agentspace-keeper-test-")
            .tempdir()
            .expect("A throwaway folder can be made");
        let root = plain(
            tmp.path()
                .canonicalize()
                .expect("The throwaway folder has a full path"),
        );
        let home = root.join("home");
        let state = root.join("state");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&state).unwrap();
        if with_registry {
            write_swimcoach_registry(&home);
        }
        let ssh = root.join("ssh-stub");
        std::fs::write(&ssh, b"stub").unwrap();
        let own_exe = root.join("bin").join("agentspace-keeper");
        let events: Events = Rc::new(RefCell::new(Vec::new()));
        let clock = Rc::new(FakeClock {
            events: events.clone(),
            ms: Cell::new(now_ms()),
            mono: Cell::new(Duration::ZERO),
        });
        let fakes = Fakes {
            processes: FakeProcesses {
                events: events.clone(),
                queries: RefCell::new(HashMap::new()),
                stop_result: RefCell::new(Stopped::All),
                stops: RefCell::new(Vec::new()),
            },
            matcher: FakeMatcher {
                events: events.clone(),
                self_check_result: RefCell::new(Ok(())),
                calls: RefCell::new(Vec::new()),
            },
            starter: FakeStarter {
                events: events.clone(),
                clock: clock.clone(),
                result: RefCell::new(Started::Failed("The starter was not set up.".to_string())),
                takes_ms: Cell::new(0),
                requests: RefCell::new(Vec::new()),
                echo_pid: Cell::new(None),
            },
            locks: FakeLocks {
                events: events.clone(),
                clock: clock.clone(),
                pass_mode: RefCell::new(PassMode::Held),
                wait_ms: Cell::new(0),
                pass_dirs: RefCell::new(Vec::new()),
            },
            clock,
            store: FakeStore {
                events: events.clone(),
                record: RefCell::new(None),
                write_error: RefCell::new(None),
                log_had_started_at_write: RefCell::new(Vec::new()),
                writes: RefCell::new(Vec::new()),
                dirs: RefCell::new(Vec::new()),
            },
            guard: FakeGuard::new(),
        };
        let mut vars = BTreeMap::new();
        vars.insert(
            "USERPROFILE".to_string(),
            home.to_string_lossy().into_owned(),
        );
        vars.insert("HOME".to_string(), home.to_string_lossy().into_owned());
        vars.insert(
            "LOCALAPPDATA".to_string(),
            home.to_string_lossy().into_owned(),
        );
        vars.insert("APPDATA".to_string(), home.to_string_lossy().into_owned());
        vars.insert(
            "AGENTSPACE_STATE_DIR".to_string(),
            state.to_string_lossy().into_owned(),
        );
        // The real system folder: a `.cmd` stand-in guard is run through its cmd.exe.
        vars.insert(
            "SystemRoot".to_string(),
            system_root().to_string_lossy().into_owned(),
        );
        for (name, path) in guard_vars(&home) {
            vars.insert(name.to_string(), path.to_string_lossy().into_owned());
        }
        Harness {
            tmp,
            home,
            state,
            ssh,
            own_exe,
            events,
            fakes,
            vars,
        }
    }

    /// The pass's whole command line: `-SshExe <the stub> -Now <now>`.
    pub fn pass(&self, now: &str) -> Ran {
        let ssh = self.ssh.to_string_lossy().into_owned();
        self.run(&["-SshExe", &ssh, "-Now", now])
    }

    /// A pass with the pass time from the clock: `-SshExe <the stub>` only.
    pub fn pass_on_clock(&self) -> Ran {
        let ssh = self.ssh.to_string_lossy().into_owned();
        self.run(&["-SshExe", &ssh])
    }

    pub fn run(&self, args: &[&str]) -> Ran {
        // The fake's record shows in the state folder before the pass lists it.
        if self.state.is_dir() {
            mirror_record(&self.state, self.fakes.store.record.borrow().is_some());
        }
        let os: Vec<OsString> = args.iter().map(OsString::from).collect();
        execute_in_process(&os, &self.vars, self.tmp.path(), &self.own_exe, &self.fakes)
    }

    pub fn events(&self) -> Vec<String> {
        self.events.borrow().clone()
    }

    pub fn clear_events(&self) {
        self.events.borrow_mut().clear();
    }

    pub fn leases_path(&self) -> PathBuf {
        self.state.join("leases.json")
    }

    pub fn write_leases(&self, records: Vec<Value>) {
        self.write_leases_raw(&file_bytes(records));
    }

    pub fn write_leases_raw(&self, bytes: &[u8]) {
        std::fs::create_dir_all(&self.state).unwrap();
        std::fs::write(self.leases_path(), bytes).unwrap();
    }

    pub fn log_path(&self) -> PathBuf {
        self.state.join("board-holder.log")
    }

    /// The bytes of `board-holder.log`, empty when there is none.
    pub fn log_bytes(&self) -> Vec<u8> {
        std::fs::read(self.log_path()).unwrap_or_default()
    }

    pub fn log(&self) -> String {
        String::from_utf8(self.log_bytes()).expect("The log is UTF-8")
    }

    /// swimcoach's host's holder log, `board-holder-ssh.swimcoach.log` (D128).
    pub fn ssh_log_path(&self) -> PathBuf {
        self.state.join("board-holder-ssh.swimcoach.log")
    }

    pub fn ssh_log_1_path(&self) -> PathBuf {
        self.state.join("board-holder-ssh.swimcoach.log.1")
    }

    /// A record on swimcoach's host whose process is gone, so it names no trusted holder: a pass
    /// gives swimcoach's host a turn, removes the record and, with no ready lease, logs
    /// `idle ... host=swimcoach` (keeper.md, The hosts of a pass, item 3; D128).
    pub fn stale(&self, pid: u32, id: &str) {
        self.record_with_query(&holder_for(pid, id), Query::Gone);
    }

    /// Records `rec` as the holder record, and makes its process a trusted one: running, started
    /// when the record says, with the holder command for this harness's `-SshExe` and the
    /// record's alias.
    pub fn trust(&self, rec: &HolderRecord) {
        *self.fakes.store.record.borrow_mut() = Some(rec.clone());
        self.fakes.processes.queries.borrow_mut().insert(
            rec.pid,
            Query::Running(ProcessInfo {
                process_started_at: rec.process_started_at.clone(),
                command_line: Some(FakeMatcher::command_for(&self.ssh, &rec.alias)),
            }),
        );
    }

    /// Records `rec` and makes its process answer `q`.
    pub fn record_with_query(&self, rec: &HolderRecord, q: Query) {
        *self.fakes.store.record.borrow_mut() = Some(rec.clone());
        self.fakes.processes.queries.borrow_mut().insert(rec.pid, q);
    }

    pub fn set_start(&self, s: Started) {
        *self.fakes.starter.result.borrow_mut() = s;
    }

    /// Makes a start give a holder with this PID for whichever lease it is asked for.
    pub fn start_echo(&self, pid: u32) {
        self.fakes.starter.echo_pid.set(Some(pid));
    }

    pub fn set_stop(&self, s: Stopped) {
        *self.fakes.processes.stop_result.borrow_mut() = s;
    }

    pub fn record(&self) -> Option<HolderRecord> {
        self.fakes.store.record.borrow().clone()
    }

    pub fn stops(&self) -> usize {
        self.fakes.processes.stops.borrow().len()
    }

    pub fn starts(&self) -> usize {
        self.fakes.starter.requests.borrow().len()
    }
}

/// The index of the first event that equals `name`.
pub fn pos(events: &[String], name: &str) -> usize {
    events
        .iter()
        .position(|e| e == name)
        .unwrap_or_else(|| panic!("Event {name} did not happen; events were {events:?}"))
}

pub fn has(events: &[String], name: &str) -> bool {
    events.iter().any(|e| e == name)
}

/// Whether any event starts with `prefix`.
pub fn has_prefix(events: &[String], prefix: &str) -> bool {
    events.iter().any(|e| e.starts_with(prefix))
}

/// The pass lock was taken and, whatever happened, released, and released last.
pub fn assert_lock_released_last(events: &[String]) {
    assert!(
        has(events, "lock:pass"),
        "The pass lock was never taken: {events:?}"
    );
    assert_eq!(
        events.last().map(String::as_str),
        Some("release:pass"),
        "The pass lock was not released last: {events:?}"
    );
    assert_eq!(
        events.iter().filter(|e| *e == "release:pass").count(),
        1,
        "The pass lock was not released exactly once: {events:?}"
    );
}

/// `ran.stdout` is exactly the lines this run appended to `board-holder.log` after `before`.
pub fn assert_stdout_is_log_since(h: &Harness, before: &[u8], ran: &Ran) {
    let now = h.log_bytes();
    assert!(
        now.starts_with(before),
        "The log was not appended to, it was rewritten"
    );
    assert_eq!(
        ran.stdout.as_bytes(),
        &now[before.len()..],
        "Every line logged must also be written to stdout, as it is logged"
    );
}

// ---------------------------------------------------------------------------------------------
// The binary
// ---------------------------------------------------------------------------------------------

/// The record of the last read of the sign-in's end, in the state folder.
pub const SIGN_IN_READ: &str = "sign-in-read.json";

/// Writes `sign-in-read.json` into `state`, made if missing, with the time now.
pub fn write_sign_in_read(state: &Path) {
    std::fs::create_dir_all(state).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let now = agentspace_state::format_time(i64::try_from(now).unwrap());
    std::fs::write(
        state.join(SIGN_IN_READ),
        format!("{{\"version\":0,\"read_at\":\"{now}\"}}\n"),
    )
    .unwrap();
}

/// The built binary, `agentspace-keeper` (`agentspace-keeper.exe` on Windows).
pub const BIN: &str = env!("CARGO_BIN_EXE_agentspace-keeper");

/// The usage lines every usage error ends with (keeper.md, Usage errors).
pub const USAGE: &str = "Usage: agentspace-keeper [-SshExe <full path>] [-Now <YYYY-MM-DDTHH:MM:SSZ>]\n       agentspace-keeper -Watch [-SshExe <full path>] [-IntervalSeconds <n>] [-MaxPasses <n>] [-BackoffBaseSeconds <n>] [-BackoffMaxSeconds <n>] [-ReleaseGraceSeconds <n>]\n";

/// The whole stderr of a usage error with this message.
pub fn usage_error(message: &str) -> String {
    format!("agentspace-keeper: {message}\n{USAGE}")
}

pub struct BinRan {
    pub status: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// A run of the binary in a throwaway home.
pub struct Bin {
    pub tmp: TempDir,
    pub home: PathBuf,
    pub state: PathBuf,
    /// A full path that exists, to give as `-SshExe`.
    pub ssh: PathBuf,
    vars: Vec<(String, Option<OsString>)>,
}

impl Bin {
    /// A home that holds swimcoach's record, so that a swimcoach lease is on its host (a pass with
    /// no host takes no turn and logs none, D128).
    pub fn new() -> Bin {
        let b = Bin::bare();
        write_swimcoach_registry(&b.home);
        b
    }

    /// A home with no registry: it reads as no records (D128), and a run that holds nothing leaves
    /// the home as it was.
    pub fn without_registry() -> Bin {
        Bin::bare()
    }

    fn bare() -> Bin {
        let tmp = tempfile::Builder::new()
            .prefix("agentspace-keeper-bin-")
            .tempdir()
            .expect("A throwaway folder can be made");
        let root = plain(
            tmp.path()
                .canonicalize()
                .expect("The throwaway folder has a full path"),
        );
        let home = root.join("home");
        let state = root.join("state");
        std::fs::create_dir_all(&home).unwrap();
        let ssh = root.join("ssh-stub");
        std::fs::write(&ssh, b"stub").unwrap();
        let mut b = Bin {
            tmp,
            home: home.clone(),
            state: state.clone(),
            ssh,
            vars: Vec::new(),
        };
        for name in ["USERPROFILE", "HOME", "LOCALAPPDATA", "APPDATA"] {
            b.set(name, &home);
        }
        b.set("AGENTSPACE_STATE_DIR", &state);
        // The real system folder: a `.cmd` stand-in guard is run through its cmd.exe.
        b.set("SystemRoot", system_root());
        // Every run of the keeper has a stand-in guard and tripwires (AGENTS.md; guard.rs).
        for (name, path) in guard_vars(&b.standin_dir()) {
            b.set(name, path);
        }
        // The idle check's three seams name a program that does not exist, so a keeper whose
        // check finds a stale live lease starts no program for it (keeper.md, Checking the
        // keeper; D156 T10): it writes its `step=status` line instead.
        let nothing = b.standin_dir().join("no-idle-program.exe");
        for name in [
            "AGENTSPACE_IDLE_OPERATOR_CMD",
            "AGENTSPACE_IDLE_LEASE_CMD",
            "AGENTSPACE_IDLE_SSH_CMD",
        ] {
            b.set(name, &nothing);
        }
        b
    }

    pub fn set(&mut self, name: &str, value: impl Into<OsString>) -> &mut Bin {
        self.vars.retain(|(n, _)| n != name);
        self.vars.push((name.to_string(), Some(value.into())));
        self
    }

    pub fn unset(&mut self, name: &str) -> &mut Bin {
        self.vars.retain(|(n, _)| n != name);
        self.vars.push((name.to_string(), None));
        self
    }

    /// A path under the throwaway root that no test makes, which is full on every platform.
    pub fn full(&self, parts: &[&str]) -> PathBuf {
        join(self.tmp.path(), parts)
    }

    /// The folder of the stand-in guard, the tripwires and their records, beside the home folder,
    /// never in it: a case that reads the home as untouched stays so.
    pub fn standin_dir(&self) -> PathBuf {
        self.home.parent().unwrap().join("standins")
    }

    /// The stand-in guard of this home.
    pub fn standin(&self) -> PathBuf {
        self.standin_dir().join(STANDIN)
    }

    /// Gives a command a test builds itself the variables of this home that name the stand-in
    /// guard and the tripwires, and the real system folder.
    pub fn guard_env(&self, cmd: &mut Command) {
        for (name, path) in guard_var_paths(&self.standin_dir()) {
            cmd.env(name, path);
        }
        cmd.env("SystemRoot", system_root());
    }

    /// Writes the record of a read of the sign-in's end made now into the state folder this home
    /// names, so that a keeper here reads nothing and starts no `aws` for a day (keeper.md, The
    /// sign-in's end; Checking the keeper). With `AGENTSPACE_STATE_DIR` unset or empty it writes
    /// nothing. Every keeper (`-Watch`) of a test MUST have it: [`Bin::command`] writes it for a
    /// `-Watch` run, and a test that builds its own command calls this.
    pub fn seed_sign_in_read(&self) {
        let state = self
            .vars
            .iter()
            .find(|(n, _)| n == "AGENTSPACE_STATE_DIR")
            .and_then(|(_, v)| v.clone())
            .filter(|v| !v.is_empty());
        if let Some(state) = state {
            write_sign_in_read(&self.home.join(state));
        }
    }

    /// A run of the binary in this throwaway home, not yet started: its variables, its working
    /// folder and its piped standard streams.
    pub fn command(&self, args: &[&str]) -> Command {
        if args.contains(&"-Watch") {
            self.seed_sign_in_read();
        }
        let mut cmd = Command::new(BIN);
        cmd.args(args)
            .current_dir(&self.home)
            .env_remove("AGENTSPACE_SSH_DIR")
            .env_remove("AGENTSPACE_PROXY_COMMAND")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (name, value) in &self.vars {
            match value {
                Some(v) => {
                    cmd.env(name, v);
                }
                None => {
                    cmd.env_remove(name);
                }
            }
        }
        cmd
    }

    pub fn run(&self, args: &[&str]) -> BinRan {
        let mut cmd = self.command(args);
        let child = cmd.spawn().expect("The binary starts");
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(child.wait_with_output());
        });
        let out = rx
            .recv_timeout(Duration::from_secs(60))
            .expect("The binary ends within a minute")
            .expect("The binary's output can be read");
        BinRan {
            status: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    /// Whether the run left `board-holder.log` or any other file in the state folder. The record
    /// that [`Bin::seed_sign_in_read`] wrote is not the run's.
    pub fn state_is_empty(&self) -> bool {
        match std::fs::read_dir(&self.state) {
            Ok(d) => d
                .filter_map(Result::ok)
                .all(|e| e.file_name() == SIGN_IN_READ),
            Err(_) => true,
        }
    }

    pub fn log_exists(&self) -> bool {
        self.state.join("board-holder.log").exists()
    }

    /// Writes swimcoach's host's record, `board-holder.swimcoach.json`, naming a holder no process
    /// is: a valid PID no process has, the largest multiple of 4 the record allows, created in
    /// 2000. The pass gives swimcoach's host a turn, finds the record names no trusted holder,
    /// removes it and, with no ready lease, logs `idle ... host=swimcoach` (keeper.md, The hosts of
    /// a pass, item 3; D128).
    pub fn stale_record(&self) {
        std::fs::create_dir_all(&self.state).unwrap();
        std::fs::write(
            self.state.join("board-holder.swimcoach.json"),
            format!(
                "{{\"pid\":2147483644,\"process_started_at\":\"2000-01-01T00:00:00.000Z\",\"lease_id\":\"{ID_A}\",\"alias\":\"{}\"}}\n",
                alias_of(ID_A)
            ),
        )
        .unwrap();
    }
}
