//! The idle backstop's check, against a fake runner and a fake clock (D130; #0297's pins P1 to P8),
//! and the real runner's bound, kill and batch form on Windows.
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. Every file is in a
//! throwaway folder under the test's temp folder, and the environment is the test's own map: no
//! test reads the real home, transcripts, leases or hosts. Fixtures name made-up values. One
//! outcome per test.

use crate::idle::{
    self, DOWN_BOUND, IdleOptions, IdleRun, IdleRunError, IdleRunner, IdleSetup, IdleState,
    RELEASE_BOUND, SSH_BOUND, STATUS_ALL_BOUND, STATUS_HOST_BOUND,
};
use crate::{Deps, Env, GuardLockTry, GuardStarter, Records, run};
use agentspace_keeper_api::{
    Clock, HolderRecord, Locks, Matcher, Processes, Query, StartRequest, Started, Starter, Stopped,
    Taken,
};
use std::cell::{Cell, RefCell};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

// ---------------------------------------------------------------------------------------------
// Fixtures.

/// 2026-12-01T12:00:00Z, the check's time unless a test moves it.
const NOW: &str = "2026-12-01T12:00:00Z";
const LEASE_READY: &str = "5c1e0a77-1111-4222-8333-444455556666";
const LEASE_PENDING: &str = "5c1e0a78-1111-4222-8333-444455556666";
const LEASE_RELEASED: &str = "5c1e0a79-1111-4222-8333-444455556666";
/// A lease made after the others were released (R6 of v1.0-T03).
const LEASE_LATER: &str = "5c1e0a7a-1111-4222-8333-444455556666";
const ALIAS_READY: &str = "agentspace-demo-5c1e0a77";

const HUMAN: &str = r#""origin":{"kind":"human"}"#;
const MINUTE: i64 = 60_000;
const HOUR: i64 = 3_600_000;

fn now_ms() -> i64 {
    agentspace_state::parse_time(NOW).unwrap() * 1000
}

/// A time `ms` milliseconds from the Unix epoch, as a transcript writes one.
fn stamp(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let text = agentspace_state::format_time(secs);
    format!("{}.{:03}Z", &text[..19], ms.rem_euclid(1000))
}

/// One complete human line, timed `ms`.
fn human_line(ms: i64) -> String {
    format!(
        r#"{{"type":"user","timestamp":"{}",{HUMAN},"message":"hi"}}"#,
        stamp(ms)
    )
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

/// One run the fake was asked for.
#[derive(Debug, Clone, PartialEq)]
struct Call {
    program: PathBuf,
    args: Vec<String>,
    cwd: PathBuf,
    bound: Duration,
}

impl Call {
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
    /// The releases' answers in order; exit 0 when the list runs out.
    releases: RefCell<Vec<Answer>>,
    down: RefCell<Answer>,
    /// The downs' answers in order, ahead of `down`, which answers once the list runs out.
    downs: RefCell<Vec<Answer>>,
    /// `status -All` panics.
    panics: Cell<bool>,
    /// The lease state file a release marks, when a test opts in (`World::releases_mark`); none by
    /// default, so a release answers and changes nothing.
    marks: RefCell<Option<PathBuf>>,
    /// How long each run takes on the fake clock, in milliseconds; none by default.
    run_ms: Cell<i64>,
    calls: RefCell<Vec<Call>>,
}

impl Script {
    fn new() -> Script {
        Script {
            status_all: RefCell::new(stderr(0, "")),
            status_host: RefCell::new(exit(0)),
            ssh: RefCell::new(stdout(0, "read-ok\n")),
            releases: RefCell::new(Vec::new()),
            down: RefCell::new(exit(0)),
            downs: RefCell::new(Vec::new()),
            panics: Cell::new(false),
            marks: RefCell::new(None),
            run_ms: Cell::new(0),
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
}

/// Every other part a keeper needs; none of it is reached by a check, and a pass with no host
/// registry takes no turn.
struct World {
    clock: FakeClock,
    script: Script,
}

impl IdleRunner for World {
    fn run(&self, program: &Path, args: &[String], cwd: &Path, bound: Duration) -> Answer {
        let call = Call {
            program: program.to_path_buf(),
            args: args.to_vec(),
            cwd: cwd.to_path_buf(),
            bound,
        };
        let kind = call.kind();
        let named = call.own().get(2).cloned();
        self.script.calls.borrow_mut().push(call);
        self.clock.advance(self.script.run_ms.get());
        let s = &self.script;
        match kind {
            "status-all" => {
                if s.panics.get() {
                    panic!("Boom in status -All.");
                }
                s.status_all.borrow().clone()
            }
            "status-host" => s.status_host.borrow().clone(),
            "ssh" => s.ssh.borrow().clone(),
            "release" => {
                let answer = {
                    let mut r = s.releases.borrow_mut();
                    if r.is_empty() { exit(0) } else { r.remove(0) }
                };
                // Exit 3 is `not_found`, which the check counts as released (case I14).
                let released = matches!(&answer, Ok(r) if r.exit == 0 || r.exit == 3);
                if let (true, Some(file), Some(id)) = (released, s.marks.borrow().as_ref(), named) {
                    mark_released(file, &id);
                }
                answer
            }
            "down" => {
                let mut d = s.downs.borrow_mut();
                if d.is_empty() {
                    s.down.borrow().clone()
                } else {
                    d.remove(0)
                }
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

/// What the real lease CLI leaves behind (lease-api.md, release): the lease `id` in the state file
/// `file` reads `"state": "released"`, with a `released_at` and no `ssh`, which the state file's
/// schema refuses on a released lease. The other leases and members stay as they were.
fn mark_released(file: &Path, id: &str) {
    let mut doc: serde_json::Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    for lease in doc["leases"].as_array_mut().unwrap() {
        if lease["id"] == id {
            lease["state"] = "released".into();
            lease["released_at"] = NOW.into();
            lease.as_object_mut().unwrap().remove("ssh");
        }
    }
    std::fs::write(file, doc.to_string()).unwrap();
}

impl World {
    /// Makes the fake lease CLI do what the real one does: a release that answers exit 0 or 3 marks
    /// its lease released in `p`'s `leases.json`, so the next check reads it so. A test MUST ask for
    /// it, since most tests' releases leave the file as it was; a failed release (any other exit,
    /// or no answer) changes nothing.
    fn releases_mark(&self, p: &Place) {
        *self.script.marks.borrow_mut() = Some(p.state.join("leases.json"));
    }

    fn new() -> World {
        World {
            clock: FakeClock::new(),
            script: Script::new(),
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
        }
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

    /// `leases.json` with a ready lease (expiring in a day), a pending one and a released one, in
    /// that order.
    fn leases(&self) {
        self.leases_of(&[
            (LEASE_READY, "ready"),
            (LEASE_PENDING, "pending"),
            (LEASE_RELEASED, "released"),
        ]);
    }

    fn leases_of(&self, leases: &[(&str, &str)]) {
        let list: Vec<serde_json::Value> = leases
            .iter()
            .map(|(id, state)| {
                let mut l = serde_json::json!({
                    "id": id, "project": "demo", "state": state, "platform": "linux/arm64",
                    "profile": "agent-linux", "size": "m", "ttl_seconds": 86400,
                    "created_at": "2026-12-01T08:00:00Z", "driver": "ec2"
                });
                if *state == "ready" {
                    l["expires_at"] = "2026-12-02T12:00:00Z".into();
                    l["ssh"] = serde_json::json!({"host_alias": ALIAS_READY, "user": "ubuntu"});
                }
                if *state == "released" {
                    l["expires_at"] = "2026-12-02T12:00:00Z".into();
                    l["released_at"] = "2026-12-01T09:00:00Z".into();
                }
                l
            })
            .collect();
        let doc = serde_json::json!({"version": 0, "leases": list});
        std::fs::write(self.state.join("leases.json"), doc.to_string()).unwrap();
    }

    /// A transcript under `<home>\.claude\projects\p\`, its last write at `modified_ms`.
    fn transcript(&self, name: &str, text: &str, modified_ms: i64) -> PathBuf {
        let folder = self.home.join(".claude").join("projects").join("p");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join(name);
        std::fs::write(&path, text).unwrap();
        let when = UNIX_EPOCH + Duration::from_millis(modified_ms as u64);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(when)
            .unwrap();
        path
    }

    /// A transcript whose one human line is `ago` milliseconds before the check's time.
    fn input_ago(&self, ago: i64) {
        let t = now_ms() - ago;
        self.transcript("s.jsonl", &format!("{}\n", human_line(t)), t);
    }

    /// `<state>\milestones\<name>`, holding `text`.
    fn milestones(&self, name: &str, text: &str) {
        let folder = self.state.join("milestones");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(name), text).unwrap();
    }

    /// One milestone file with these `(name, start, cap_hours)`.
    fn turns(&self, list: &[(&str, i64, f64)]) {
        let ms: Vec<serde_json::Value> = list
            .iter()
            .map(|(n, start, cap)| {
                serde_json::json!({"name": n, "start": stamp(*start), "cap_hours": cap, "tickets": [1]})
            })
            .collect();
        self.milestones(
            "demo.json",
            &serde_json::json!({ "milestones": ms }).to_string(),
        );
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
}

/// The checks' own settings, built here and never read from `-IdleSeconds`: 2 hours, so that these
/// tests' times stay as they were. The keeper's default, 28800 (D137), is `args.rs`'s tests' and
/// `default_idle_place`'s.
fn options() -> IdleOptions {
    IdleOptions {
        threshold_secs: 7200,
        warn_secs: 900,
        interval_secs: 300,
        resident_secs: 86400,
    }
}

/// One check.
fn check(p: &Place, w: &World, state: &mut IdleState) {
    let setup = p.setup();
    idle::check(&setup, &w.deps(), options(), state);
}

/// One check from a fresh state.
fn check_once(p: &Place, w: &World) {
    check(p, w, &mut IdleState::default());
}

/// A place with the three leases and Terry's last input two and a half hours ago: idle past T,
/// and still inside the transcripts' window 20 minutes later.
fn idle_place() -> Place {
    let p = place();
    p.leases();
    p.input_ago(150 * MINUTE);
    p
}

/// A place with the three leases and Terry's last input eight and a half hours ago: idle past the
/// default threshold of 8 hours (D137), and inside the transcripts' window. A test of a whole keeper
/// that runs no `-IdleSeconds` takes it, since the default is the keeper's own.
fn default_idle_place() -> Place {
    let p = place();
    p.leases();
    p.input_ago(510 * MINUTE);
    p
}

/// `status -All`'s report of one running `linux/arm64` host `p`.
const ONE_HOST: &str = "Host      p (agentspace-host-p), ready\nInstance  i-0\nState     running\nType      m9g.large\nLeases    1 live\n";

/// Warns at the first check, then acts at a second check `W` later.
fn warn_then_act(p: &Place, w: &World) {
    let mut state = IdleState::default();
    check(p, w, &mut state);
    w.clock.advance(900_000);
    check(p, w, &mut state);
}

// ---------------------------------------------------------------------------------------------
// Step 1: the lease state.

#[test]
fn a_lease_state_that_is_not_valid_fails_step_leases() {
    let p = place();
    std::fs::write(p.state.join("leases.json"), b"{not json").unwrap();
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec![
            "idle failed step=leases reason=Lease state could not be read: the state file is not valid"
        ]
    );
}

#[test]
fn a_lease_state_that_is_not_valid_starts_no_program() {
    let p = place();
    std::fs::write(p.state.join("leases.json"), b"{not json").unwrap();
    let w = World::new();
    check_once(&p, &w);
    assert!(w.script.calls().is_empty());
}

// ---------------------------------------------------------------------------------------------
// Step 2: the turns.

#[test]
fn a_turns_file_that_is_not_json_fails_step_turns() {
    let p = idle_place();
    p.milestones("demo.json", "not json");
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=turns reason=The milestones copy demo.json is not valid."]
    );
}

#[test]
fn a_turns_file_with_no_milestones_array_fails_step_turns() {
    let p = idle_place();
    p.milestones("demo.json", r#"{"milestones": {}}"#);
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=turns reason=The milestones copy demo.json is not valid."]
    );
}

#[test]
fn a_turn_without_a_z_start_fails_step_turns() {
    let p = idle_place();
    p.milestones(
        "demo.json",
        r#"{"milestones": [{"name": "v1.0-T03", "start": "2026-12-01T11:00:00", "cap_hours": 3}]}"#,
    );
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=turns reason=The milestones copy demo.json is not valid."]
    );
}

#[test]
fn a_turn_whose_cap_is_not_positive_fails_step_turns() {
    let p = idle_place();
    p.milestones(
        "demo.json",
        r#"{"milestones": [{"name": "v1.0-T03", "start": "2026-12-01T11:00:00Z", "cap_hours": 0}]}"#,
    );
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=turns reason=The milestones copy demo.json is not valid."]
    );
}

#[test]
fn a_bad_release_milestone_is_not_read() {
    // Only a turn-shaped entry's start and cap are read (pin P4).
    let p = idle_place();
    p.milestones(
        "demo.json",
        r#"{"milestones": [{"name": "v1.0", "start": "soon", "cap_hours": "many"}]}"#,
    );
    let w = World::new();
    check_once(&p, &w);
    assert!(p.lines()[0].starts_with("idle warning "), "{:?}", p.lines());
}

#[test]
fn a_turns_file_that_is_not_json_starts_no_program() {
    let p = idle_place();
    p.milestones("demo.json", "not json");
    let w = World::new();
    check_once(&p, &w);
    assert!(w.script.calls().is_empty());
}

/// Case I21: no turns folder, so the 2 hours apply.
#[test]
fn no_turns_folder_leaves_the_two_hours() {
    let p = idle_place();
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:15:00Z resident=0"]
    );
}

// ---------------------------------------------------------------------------------------------
// Step 3: the live leases.

/// Case I15: no live lease, input old: no line.
#[test]
fn no_live_lease_writes_no_line() {
    let p = place();
    p.leases_of(&[(LEASE_RELEASED, "released")]);
    p.input_ago(3 * HOUR);
    let w = World::new();
    check_once(&p, &w);
    assert!(!p.state.join("idle.log").exists());
}

/// Case I15: no live lease, input old: no program.
#[test]
fn no_live_lease_starts_no_program() {
    let p = place();
    p.leases_of(&[(LEASE_RELEASED, "released")]);
    p.input_ago(3 * HOUR);
    let w = World::new();
    check_once(&p, &w);
    assert!(w.script.calls().is_empty());
}

#[test]
fn a_missing_lease_state_is_no_live_lease() {
    let p = place();
    p.input_ago(3 * HOUR);
    let w = World::new();
    check_once(&p, &w);
    assert!(!p.state.join("idle.log").exists());
}

#[test]
fn a_ready_lease_past_its_expiry_is_not_live() {
    let p = place();
    let doc = serde_json::json!({"version": 0, "leases": [{
        "id": LEASE_READY, "project": "demo", "state": "ready", "platform": "linux/arm64",
        "profile": "agent-linux", "size": "m", "ttl_seconds": 3600,
        "created_at": "2026-12-01T08:00:00Z", "driver": "ec2",
        "expires_at": "2026-12-01T11:00:00Z",
        "ssh": {"host_alias": ALIAS_READY, "user": "ubuntu"}
    }]});
    std::fs::write(p.state.join("leases.json"), doc.to_string()).unwrap();
    p.input_ago(3 * HOUR);
    let w = World::new();
    check_once(&p, &w);
    assert!(!p.state.join("idle.log").exists());
}

// ---------------------------------------------------------------------------------------------
// Step 4: the laptop's transcripts (P1).

/// Case I12: no `.claude\projects` folder.
#[test]
fn no_transcripts_folder_fails_step_laptop() {
    let p = place();
    p.leases();
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=laptop reason=The folder does not exist."]
    );
}

/// Case I12: and no program is started.
#[test]
fn no_transcripts_folder_starts_no_program() {
    let p = place();
    p.leases();
    let w = World::new();
    check_once(&p, &w);
    assert!(w.script.calls().is_empty());
}

/// Case I11: a transcript in the window held open sharing nothing.
#[cfg(windows)]
#[test]
fn a_transcript_held_open_sharing_nothing_fails_step_laptop() {
    use std::os::windows::fs::OpenOptionsExt;
    let p = idle_place();
    let path = p
        .home
        .join(".claude")
        .join("projects")
        .join("p")
        .join("s.jsonl");
    let _held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&path)
        .unwrap();
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=laptop reason=A transcript could not be read: Windows error 32."]
    );
}

/// A transcript held open sharing nothing, but last written before the window, is not read.
#[cfg(windows)]
#[test]
fn a_held_transcript_outside_the_window_is_not_read() {
    use std::os::windows::fs::OpenOptionsExt;
    let p = idle_place();
    let old = p.transcript("old.jsonl", "x\n", now_ms() - 4 * HOUR);
    let _held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&old)
        .unwrap();
    let w = World::new();
    check_once(&p, &w);
    assert!(p.lines()[0].starts_with("idle warning "), "{:?}", p.lines());
}

/// Case I6: newer lines that are not human, an older human line: only the mark counts.
#[test]
fn only_a_line_with_the_mark_is_input() {
    let p = place();
    p.leases();
    let old = now_ms() - 150 * MINUTE;
    let recent = now_ms() - 5 * MINUTE;
    let text = format!(
        "{}\n{{\"timestamp\":\"{}\",\"origin\":{{\"kind\":\"peer\"}}}}\n{{\"timestamp\":\"{}\"}}\n",
        human_line(old),
        stamp(recent),
        stamp(recent)
    );
    p.transcript("s.jsonl", &text, recent);
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:15:00Z resident=0"]
    );
}

/// P1: the mark's quotes escaped inside a JSON string never match.
#[test]
fn an_escaped_mark_is_not_input() {
    let p = place();
    p.leases();
    let recent = now_ms() - 5 * MINUTE;
    let text = format!(
        "{{\"timestamp\":\"{}\",\"text\":\"\\\"origin\\\":{{\\\"kind\\\":\\\"human\\\"}}\"}}\n",
        stamp(recent)
    );
    p.transcript("s.jsonl", &text, recent);
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle warning last=none acts=2026-12-01T12:15:00Z resident=0"]
    );
}

/// Case I22: an unterminated last line holding a newer mark is a write in flight.
#[test]
fn an_unterminated_last_line_is_not_read() {
    let p = place();
    p.leases();
    let old = now_ms() - 150 * MINUTE;
    let recent = now_ms() - 5 * MINUTE;
    let text = format!("{}\n{}", human_line(old), human_line(recent));
    p.transcript("s.jsonl", &text, recent);
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:15:00Z resident=0"]
    );
}

/// P1: a line is timed by its latest timestamp.
#[test]
fn a_line_is_timed_by_its_latest_timestamp() {
    let line = format!(
        r#"{{"timestamp":"2026-12-01T09:00:00.000Z",{HUMAN},"x":{{"timestamp":"2026-12-01T09:30:00.250Z"}}}}"#
    );
    assert_eq!(
        idle::latest_timestamp(line.as_bytes()),
        idle::parse_ms("2026-12-01T09:30:00.250Z")
    );
}

/// P1: a file last written before the window is not read.
#[test]
fn a_transcript_older_than_the_window_is_not_read() {
    let p = place();
    p.leases();
    let t = now_ms() - 30 * MINUTE;
    // Its line is recent, but the file's last write is 3 hours and a minute ago: outside 2 hours
    // plus 1.
    p.transcript(
        "s.jsonl",
        &format!("{}\n", human_line(t)),
        now_ms() - 3 * HOUR - MINUTE,
    );
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle warning last=none acts=2026-12-01T12:15:00Z resident=0"]
    );
}

/// P1: transcripts are read at any depth under `projects`.
#[test]
fn a_transcript_in_a_deeper_folder_is_read() {
    let p = place();
    p.leases();
    let t = now_ms() - 150 * MINUTE;
    let folder = p.home.join(".claude").join("projects").join("a").join("b");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("deep.jsonl"), format!("{}\n", human_line(t))).unwrap();
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:15:00Z resident=0"]
    );
}

/// P1: a folder with no human line in the window is no input, not a failure.
#[test]
fn an_empty_projects_folder_is_no_input() {
    let p = place();
    p.leases();
    std::fs::create_dir_all(p.home.join(".claude").join("projects")).unwrap();
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle warning last=none acts=2026-12-01T12:15:00Z resident=0"]
    );
}

/// R8 of v1.0-T03: a junction under `projects`, to a folder outside the home, made with cmd.exe's
/// `mklink /J`, which needs no privilege. Returns the junction's path.
#[cfg(windows)]
fn junction(p: &Place) -> PathBuf {
    let target = p.root.join("elsewhere");
    std::fs::create_dir_all(&target).unwrap();
    let link = p.home.join(".claude").join("projects").join("j");
    make_junction(&link, &target);
    link
}

/// A junction at `link` to the folder `target`, made with cmd.exe's `mklink /J`.
#[cfg(windows)]
fn make_junction(link: &Path, target: &Path) {
    let cmd = PathBuf::from(std::env::var_os("SystemRoot").expect("SystemRoot is set on Windows"))
        .join("System32")
        .join("cmd.exe");
    let made = std::process::Command::new(cmd)
        .args(["/d", "/c", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .expect("cmd.exe can be started");
    assert!(made.success(), "mklink /J made no junction");
    assert!(
        std::fs::symlink_metadata(link)
            .unwrap()
            .file_type()
            .is_symlink(),
        "the junction reads as a link"
    );
}

/// R9 of v1.0-T03: `<home>\.claude\projects` itself a junction, to a folder outside the home that
/// holds a transcript with input past T, fails step `laptop` and starts no program: the folder is
/// never read through, so neither a warning nor a release follows.
#[cfg(windows)]
#[test]
fn a_projects_folder_that_is_a_junction_fails_step_laptop_and_starts_no_program() {
    let p = place();
    p.leases();
    let target = p.root.join("elsewhere");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(
        target.join("s.jsonl"),
        format!("{}\n", human_line(now_ms() - 150 * MINUTE)),
    )
    .unwrap();
    std::fs::create_dir_all(p.home.join(".claude")).unwrap();
    make_junction(&p.home.join(".claude").join("projects"), &target);
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=laptop reason=A link was found."]
    );
    assert!(w.script.calls().is_empty());
}

/// L1 of D138 (#0319): `<home>\.claude` itself a junction, to a folder outside the home whose
/// `projects` holds a transcript with input past T, fails step `laptop` as a link under `projects`
/// does, and starts no program: a linked `.claude` is never read through.
#[cfg(windows)]
#[test]
fn a_claude_folder_that_is_a_junction_fails_step_laptop_and_starts_no_program() {
    let p = place();
    p.leases();
    let target = p.root.join("elsewhere");
    let folder = target.join("projects").join("p");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("s.jsonl"),
        format!("{}\n", human_line(now_ms() - 150 * MINUTE)),
    )
    .unwrap();
    make_junction(&p.home.join(".claude"), &target);
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=laptop reason=A link was found."]
    );
    assert!(w.script.calls().is_empty());
}

/// R8 of v1.0-T03 (case I30): a junction under `projects` fails step `laptop`, with no path.
#[cfg(windows)]
#[test]
fn a_junction_under_projects_fails_step_laptop() {
    let p = idle_place();
    junction(&p);
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=laptop reason=A link was found."]
    );
}

/// R8 of v1.0-T03 (case I30): and no program is started.
#[cfg(windows)]
#[test]
fn a_junction_under_projects_starts_no_program() {
    let p = idle_place();
    junction(&p);
    let w = World::new();
    check_once(&p, &w);
    assert!(w.script.calls().is_empty());
}

/// R8 of v1.0-T03: a symbolic link to a folder under `projects` fails step `laptop`. Making one
/// needs Windows' symbolic link privilege or Developer Mode; a test run without either fails here
/// at the link's creation, never passes without it.
#[cfg(windows)]
#[test]
fn a_symbolic_link_to_a_folder_fails_step_laptop() {
    let p = idle_place();
    let target = p.root.join("elsewhere");
    std::fs::create_dir_all(&target).unwrap();
    std::os::windows::fs::symlink_dir(&target, p.home.join(".claude").join("projects").join("d"))
        .expect("a symbolic link to a folder can be made");
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=laptop reason=A link was found."]
    );
}

/// R8 of v1.0-T03: a symbolic link to a file, named as a transcript and deeper in the tree, fails
/// step `laptop`; it is never read through. The same privilege as the folder's is needed.
#[cfg(windows)]
#[test]
fn a_symbolic_link_to_a_file_fails_step_laptop() {
    let p = idle_place();
    let target = p.root.join("elsewhere.jsonl");
    std::fs::write(&target, format!("{}\n", human_line(now_ms() - 5 * MINUTE))).unwrap();
    let link = p
        .home
        .join(".claude")
        .join("projects")
        .join("p")
        .join("link.jsonl");
    std::os::windows::fs::symlink_file(&target, link)
        .expect("a symbolic link to a file can be made");
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=laptop reason=A link was found."]
    );
}

// ---------------------------------------------------------------------------------------------
// Step 5: the gate.

/// Case I1: input 30 minutes ago and a ready lease: no line.
#[test]
fn recent_input_writes_no_line() {
    let p = place();
    p.leases();
    p.input_ago(30 * MINUTE);
    let w = World::new();
    check_once(&p, &w);
    assert!(!p.state.join("idle.log").exists());
}

/// Case I1: and no program is started.
#[test]
fn recent_input_starts_no_program() {
    let p = place();
    p.leases();
    p.input_ago(30 * MINUTE);
    let w = World::new();
    check_once(&p, &w);
    assert!(w.script.calls().is_empty());
}

/// The gate opens at `L + T - W - I`: input 1 hour 40 minutes ago reads the hosts.
#[test]
fn input_near_the_warning_reads_the_hosts() {
    let p = place();
    p.leases();
    p.input_ago(100 * MINUTE);
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(w.script.kinds(), vec!["status-all"]);
}

/// The gate holds just before `L + T - W - I`.
#[test]
fn input_just_short_of_the_gate_reads_nothing() {
    let p = place();
    p.leases();
    p.input_ago(100 * MINUTE - 1000);
    let w = World::new();
    check_once(&p, &w);
    assert!(w.script.calls().is_empty());
}

/// A running turn whose end is far off holds the gate whatever the laptop's input.
#[test]
fn a_far_turn_end_reads_nothing() {
    let p = idle_place();
    p.turns(&[("v1.0-T03", now_ms() - HOUR, 3.5)]);
    let w = World::new();
    check_once(&p, &w);
    assert!(w.script.calls().is_empty());
}

// ---------------------------------------------------------------------------------------------
// Step 6: status -All.

/// Case I10: status -All exits 1.
#[test]
fn status_all_exiting_1_fails_step_status() {
    let p = idle_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(1, "Something failed.\n");
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=status reason=status -All exited 1."]
    );
}

/// Case I10: and nothing is released or stopped.
#[test]
fn status_all_exiting_1_releases_nothing() {
    let p = idle_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(1, "");
    warn_then_act(&p, &w);
    assert_eq!(w.script.kinds(), vec!["status-all", "status-all"]);
}

/// An expired sign-in is a status failure like any other exit.
#[test]
fn an_expired_sign_in_fails_step_status() {
    let p = idle_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(
        1,
        "agentspace-operator: The AWS sign-in has expired. Run aws login --remote.\n",
    );
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=status reason=status -All exited 1."]
    );
}

#[test]
fn status_all_past_its_bound_fails_step_status() {
    let p = idle_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = Err(IdleRunError::PastBound);
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=status reason=status -All did not end within 120 seconds."]
    );
}

#[test]
fn status_all_that_cannot_start_fails_step_status() {
    let p = idle_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() =
        Err(IdleRunError::CannotStart("Windows error 2.".to_string()));
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=status reason=status -All could not be started: Windows error 2."]
    );
}

#[test]
fn no_operator_beside_the_keeper_fails_step_status() {
    let p = idle_place();
    std::fs::remove_file(p.root.join("bin").join("agentspace-operator.exe")).unwrap();
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec![
            "idle failed step=status reason=The operator program is not installed beside this program."
        ]
    );
}

#[test]
fn status_all_is_the_operator_beside_the_keeper() {
    let p = idle_place();
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        w.script.calls()[0].program,
        p.root.join("bin").join("agentspace-operator.exe")
    );
}

#[test]
fn status_all_has_exactly_its_two_arguments() {
    let p = idle_place();
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(w.script.calls()[0].args, vec!["status", "-All"]);
}

#[test]
fn the_operator_seam_wins_over_the_operator_beside_the_keeper() {
    let mut p = idle_place();
    let named = p.home.join("operator-stand-in.exe");
    std::fs::write(&named, b"stand-in").unwrap();
    p.var(idle::IDLE_OPERATOR_CMD, named.clone());
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(w.script.calls()[0].program, named);
}

#[test]
fn an_operator_seam_naming_nothing_fails_step_status() {
    let mut p = idle_place();
    p.var(idle::IDLE_OPERATOR_CMD, p.home.join("missing.exe"));
    let w = World::new();
    check_once(&p, &w);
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
    let mut p = idle_place();
    let batch = p.home.join("operator stand-in.cmd");
    std::fs::write(&batch, b"@exit /b 0\r\n").unwrap();
    p.var(idle::IDLE_OPERATOR_CMD, batch.clone());
    p.var("SystemRoot", r"C:\Windows\");
    let w = World::new();
    check_once(&p, &w);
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
    let mut p = idle_place();
    let batch = p.home.join("stand-in.cmd");
    std::fs::write(&batch, b"@exit /b 0\r\n").unwrap();
    p.var(idle::IDLE_OPERATOR_CMD, batch);
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec![
            "idle failed step=status reason=Windows' command interpreter cannot be found, because SystemRoot is not set."
        ]
    );
}

// ---------------------------------------------------------------------------------------------
// Step 7: the running hosts (P2).

/// Case I7: status -Host runs before ssh.
#[test]
fn status_host_runs_before_the_ssh_read() {
    let p = idle_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(0, ONE_HOST);
    check_once(&p, &w);
    assert_eq!(w.script.kinds(), vec!["status-all", "status-host", "ssh"]);
}

/// Case I7: status -Host's exact arguments.
#[test]
fn status_host_names_the_host_and_is_quiet() {
    let p = idle_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(0, ONE_HOST);
    check_once(&p, &w);
    assert_eq!(
        w.script.of("status-host")[0].args,
        vec!["status", "-Host", "p", "-Quiet"]
    );
}

/// Case I7: ssh's exact flags and alias, and the remote of P2 for a window of 3 hours.
#[test]
fn the_ssh_read_has_its_exact_flags_alias_and_remote() {
    let p = idle_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(0, ONE_HOST);
    check_once(&p, &w);
    let remote = concat!(
        "find ~/.claude/projects -name '*.jsonl' -mmin -180 -print0 2>/dev/null | xargs -0 -r ",
        r#"grep -h -F '"origin":{"kind":"human"}' | grep -o '"timestamp":"[^"]*Z"' | sort | tail -1; echo read-ok"#
    );
    assert_eq!(
        w.script.of("ssh")[0].args,
        vec![
            "-o",
            "BatchMode=yes",
            "-o",
            "ClearAllForwardings=yes",
            "-o",
            "ConnectTimeout=30",
            "agentspace-host.p",
            remote
        ]
    );
}

#[test]
fn the_ssh_read_is_minus_ssh_exe_without_its_seam() {
    let p = idle_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(0, ONE_HOST);
    check_once(&p, &w);
    assert_eq!(w.script.of("ssh")[0].program, p.ssh);
}

#[test]
fn the_ssh_seam_wins_over_minus_ssh_exe() {
    let mut p = idle_place();
    let named = p.home.join("ssh-stand-in.exe");
    std::fs::write(&named, b"stand-in").unwrap();
    p.var(idle::IDLE_SSH_CMD, named.clone());
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(0, ONE_HOST);
    check_once(&p, &w);
    assert_eq!(w.script.of("ssh")[0].program, named);
}

/// Case I7: a host's recent input keeps the work going: no warning.
#[test]
fn a_hosts_recent_input_holds_the_warning() {
    let p = idle_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(0, ONE_HOST);
    *w.script.ssh.borrow_mut() = stdout(
        0,
        &format!(
            "\"timestamp\":\"{}\"\nread-ok\n",
            stamp(now_ms() - 10 * MINUTE)
        ),
    );
    check_once(&p, &w);
    assert!(!p.state.join("idle.log").exists());
}

/// Case I8: ssh exits 255.
#[test]
fn ssh_exiting_255_fails_step_host() {
    let p = idle_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(0, ONE_HOST);
    *w.script.ssh.borrow_mut() = exit(255);
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=host host=p reason=ssh exited 255."]
    );
}

/// Case I8: and nothing is released or stopped.
#[test]
fn ssh_exiting_255_releases_nothing() {
    let p = idle_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(0, ONE_HOST);
    *w.script.ssh.borrow_mut() = exit(255);
    warn_then_act(&p, &w);
    assert!(w.script.of("release").is_empty() && w.script.of("down").is_empty());
}

#[test]
fn status_host_exiting_1_fails_step_host_before_ssh() {
    let p = idle_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(0, ONE_HOST);
    *w.script.status_host.borrow_mut() = exit(1);
    check_once(&p, &w);
    assert_eq!(
        (p.lines(), w.script.of("ssh").len()),
        (
            vec!["idle failed step=host host=p reason=status -Host exited 1.".to_string()],
            0
        )
    );
}

#[test]
fn ssh_past_its_bound_fails_step_host() {
    let p = idle_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(0, ONE_HOST);
    *w.script.ssh.borrow_mut() = Err(IdleRunError::PastBound);
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=host host=p reason=ssh did not end within 90 seconds."]
    );
}

#[test]
fn ssh_with_no_read_ok_line_fails_step_host() {
    let p = idle_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(0, ONE_HOST);
    *w.script.ssh.borrow_mut() = stdout(0, "");
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=host host=p reason=The read gave no read-ok line."]
    );
}

#[test]
fn ssh_printing_another_line_fails_step_host() {
    let p = idle_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(0, ONE_HOST);
    *w.script.ssh.borrow_mut() = stdout(0, "Welcome!\nread-ok\n");
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=host host=p reason=The read gave a line that is not a time."]
    );
}

/// P2: nothing before `read-ok` is readable, and is no input.
#[test]
fn ssh_with_read_ok_alone_is_no_input() {
    let p = idle_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(0, ONE_HOST);
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:15:00Z resident=0"]
    );
}

/// Case I26 (R2): a running host off linux/arm64 is unreadable.
#[test]
fn a_running_windows_host_fails_step_host() {
    let p = idle_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(
        0,
        "Host      p.windows-amd64 (agentspace-windows-amd64-host-p), ready\nPlatform  windows/amd64\nInstance  i-0\nState     running\n",
    );
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=host host=p.windows-amd64 reason=The host is not linux/arm64."]
    );
}

/// Case I26: and no ssh is started to it.
#[test]
fn a_running_windows_host_gets_no_ssh() {
    let p = idle_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(
        0,
        "Host      p.windows-amd64 (agentspace-windows-amd64-host-p), ready\nPlatform  windows/amd64\nInstance  i-0\nState     running\n",
    );
    check_once(&p, &w);
    assert_eq!(w.script.kinds(), vec!["status-all"]);
}

/// A stopped host is not read.
#[test]
fn a_stopped_host_is_not_read() {
    let p = idle_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(
        0,
        "Host      p (agentspace-host-p), ready\nInstance  i-0\nState     stopped\n",
    );
    check_once(&p, &w);
    assert_eq!(w.script.kinds(), vec!["status-all"]);
}

// ---------------------------------------------------------------------------------------------
// Steps 8 to 10: the deadline, the warning and the act.

/// Case I3: input inside the warning window: one warning with `acts=`.
#[test]
fn input_inside_the_warning_window_warns_once() {
    let p = place();
    p.leases();
    p.input_ago(110 * MINUTE);
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle warning last=2026-12-01T10:10:00Z acts=2026-12-01T12:15:00Z resident=0"]
    );
}

/// Short of `D - W`, the gate is open but no warning is written.
#[test]
fn input_short_of_the_warning_window_writes_no_line() {
    let p = place();
    p.leases();
    p.input_ago(100 * MINUTE);
    let w = World::new();
    check_once(&p, &w);
    assert!(!p.state.join("idle.log").exists());
}

/// Case I3: and nothing is released or stopped.
#[test]
fn a_warning_releases_nothing() {
    let p = place();
    p.leases();
    p.input_ago(110 * MINUTE);
    let w = World::new();
    check_once(&p, &w);
    assert!(w.script.of("release").is_empty() && w.script.of("down").is_empty());
}

/// Case I5: idle past T at the first check: a warning first, and no release that check.
#[test]
fn idle_past_t_at_the_first_check_only_warns() {
    let p = idle_place();
    let w = World::new();
    check_once(&p, &w);
    assert!(w.script.of("release").is_empty());
}

/// One warning for one deadline: a second check soon after writes none.
#[test]
fn a_second_check_before_w_writes_no_second_warning() {
    let p = idle_place();
    let w = World::new();
    let mut state = IdleState::default();
    check(&p, &w, &mut state);
    w.clock.advance(300_000);
    check(&p, &w, &mut state);
    assert_eq!(p.lines().len(), 1);
}

/// R4 of v1.0-T03: a warning whose line could not be written is no warning, so a keeper that
/// cannot write `idle.log` never acts: the act never comes before a warning Terry could see.
#[test]
fn a_dropped_warning_does_not_lead_to_an_act() {
    let p = idle_place();
    std::fs::create_dir_all(p.state.join("idle.log")).unwrap();
    let w = World::new();
    warn_then_act(&p, &w);
    assert!(w.script.of("release").is_empty());
}

/// OQ4: act no sooner than W after the warning.
#[test]
fn a_check_short_of_w_after_the_warning_does_not_act() {
    let p = idle_place();
    let w = World::new();
    let mut state = IdleState::default();
    check(&p, &w, &mut state);
    w.clock.advance(899_000);
    check(&p, &w, &mut state);
    assert!(w.script.of("release").is_empty());
}

/// Case I2: the ready and pending leases are released, in file order, and not the released one.
#[test]
fn the_act_releases_the_live_leases_in_file_order() {
    let p = idle_place();
    let w = World::new();
    warn_then_act(&p, &w);
    let ids: Vec<String> = w
        .script
        .of("release")
        .iter()
        .map(|c| c.args[2].clone())
        .collect();
    assert_eq!(ids, vec![LEASE_READY, LEASE_PENDING]);
}

/// Case I2: `lease release <id>` exactly, through the lease CLI beside the keeper.
#[test]
fn a_release_is_the_lease_cli_with_its_three_arguments() {
    let p = idle_place();
    let w = World::new();
    warn_then_act(&p, &w);
    let c = &w.script.of("release")[0];
    assert_eq!(
        (c.program.clone(), c.args.clone()),
        (
            p.root.join("bin").join("agentspace.exe"),
            vec![
                "lease".to_string(),
                "release".to_string(),
                LEASE_READY.to_string()
            ]
        )
    );
}

/// Case I2: `down -All -Quiet` once, after the last release.
#[test]
fn down_all_comes_once_after_the_last_release() {
    let p = idle_place();
    let w = World::new();
    warn_then_act(&p, &w);
    assert_eq!(
        w.script.kinds(),
        vec!["status-all", "status-all", "release", "release", "down"]
    );
}

#[test]
fn down_all_is_quiet() {
    let p = idle_place();
    let w = World::new();
    warn_then_act(&p, &w);
    assert_eq!(w.script.of("down")[0].args, vec!["down", "-All", "-Quiet"]);
}

/// Case I2: the warning, then the acted line.
#[test]
fn the_act_writes_its_line_after_the_warning() {
    let p = idle_place();
    let w = World::new();
    warn_then_act(&p, &w);
    assert_eq!(
        p.log(),
        "2026-12-01T12:00:00Z idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:15:00Z resident=0\n\
         2026-12-01T12:15:00Z idle acted last=2026-12-01T09:30:00Z released=2 of=2 down=0 resident=0\n"
    );
}

/// Case I13: the first release exits 1: no further release.
#[test]
fn a_failed_release_stops_the_releases() {
    let p = idle_place();
    let w = World::new();
    *w.script.releases.borrow_mut() = vec![exit(1)];
    warn_then_act(&p, &w);
    assert_eq!(w.script.of("release").len(), 1);
}

/// Case I13: and no down.
#[test]
fn a_failed_release_leaves_the_hosts_running() {
    let p = idle_place();
    let w = World::new();
    *w.script.releases.borrow_mut() = vec![exit(1)];
    warn_then_act(&p, &w);
    assert!(w.script.of("down").is_empty());
}

/// Case I13: its line.
#[test]
fn a_failed_release_fails_step_release() {
    let p = idle_place();
    let w = World::new();
    *w.script.releases.borrow_mut() = vec![exit(1)];
    warn_then_act(&p, &w);
    assert_eq!(
        p.lines()[1],
        "idle failed step=release reason=lease release exited 1."
    );
}

/// A failed release is retried at the next check.
#[test]
fn the_next_check_retries_a_failed_release() {
    let p = idle_place();
    let w = World::new();
    *w.script.releases.borrow_mut() = vec![exit(1)];
    let mut state = IdleState::default();
    check(&p, &w, &mut state);
    w.clock.advance(900_000);
    check(&p, &w, &mut state);
    w.clock.advance(300_000);
    check(&p, &w, &mut state);
    assert_eq!(w.script.of("release").len(), 3);
}

#[test]
fn a_release_past_its_bound_fails_step_release() {
    let p = idle_place();
    let w = World::new();
    *w.script.releases.borrow_mut() = vec![Err(IdleRunError::PastBound)];
    warn_then_act(&p, &w);
    assert_eq!(
        p.lines()[1],
        "idle failed step=release reason=lease release did not end within 120 seconds."
    );
}

/// Case I14: a release exiting 3 counts as released.
#[test]
fn a_release_exiting_3_counts_as_released() {
    let p = idle_place();
    let w = World::new();
    *w.script.releases.borrow_mut() = vec![exit(3)];
    warn_then_act(&p, &w);
    assert_eq!(
        p.lines()[1],
        "idle acted last=2026-12-01T09:30:00Z released=2 of=2 down=0 resident=0"
    );
}

/// Case I14: and down runs.
#[test]
fn a_release_exiting_3_still_stops_the_hosts() {
    let p = idle_place();
    let w = World::new();
    *w.script.releases.borrow_mut() = vec![exit(3)];
    warn_then_act(&p, &w);
    assert_eq!(w.script.of("down").len(), 1);
}

#[test]
fn a_failed_down_fails_step_down() {
    let p = idle_place();
    let w = World::new();
    *w.script.down.borrow_mut() = exit(1);
    warn_then_act(&p, &w);
    assert_eq!(
        p.lines()[1..].to_vec(),
        vec!["idle failed step=down reason=down -All exited 1."]
    );
}

#[test]
fn a_down_past_its_bound_fails_step_down() {
    let p = idle_place();
    let w = World::new();
    *w.script.down.borrow_mut() = Err(IdleRunError::PastBound);
    warn_then_act(&p, &w);
    assert_eq!(
        p.lines()[1..].to_vec(),
        vec!["idle failed step=down reason=down -All did not end within 120 seconds."]
    );
}

/// A failed down is left to the guard (D56), not retried by the backstop (D138 R4, 1f79af7; D141
/// A11). The act released the leases before its down failed, as the real lease CLI leaves them
/// released, so the next check finds no live lease and forgets the warning: it runs no down again.
/// An earlier form of this test asserted a second down, which a fake that released nothing allowed
/// and the real CLI does not.
#[test]
fn a_failed_down_is_left_to_the_guard() {
    let p = idle_place();
    let w = World::new();
    w.releases_mark(&p);
    *w.script.down.borrow_mut() = exit(1);
    let mut state = IdleState::default();
    check(&p, &w, &mut state);
    w.clock.advance(900_000);
    check(&p, &w, &mut state);
    w.clock.advance(300_000);
    check(&p, &w, &mut state);
    assert_eq!(
        (p.lines(), w.script.of("down").len()),
        (
            vec![
                "idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:15:00Z resident=0"
                    .to_string(),
                "idle failed step=down reason=down -All exited 1.".to_string()
            ],
            1
        )
    );
}

/// After a whole act the keeper forgets its warning (D144 C7, #0388): a lease made after the act,
/// and live at the next check, gets a warning of its own before any release. The test opts in to
/// `World::releases_mark`, since the real lease CLI leaves each lease the act released as
/// `released` in the state file, where the fake alone leaves it as it was. A fake that released
/// nothing kept the act's two leases live, and the third check then warned about them, which the
/// real CLI never lets happen (as D141 A11 found for the failed down). Once the act's leases are
/// gone, "forgotten" means this: the lease made later is warned about, for a full warning lead
/// after the check that finds it, and is not released on the old warning's `acts=` time.
#[test]
fn after_an_act_the_warning_is_forgotten() {
    let p = idle_place();
    let w = World::new();
    w.releases_mark(&p);
    let mut state = IdleState::default();
    check(&p, &w, &mut state);
    w.clock.advance(900_000);
    check(&p, &w, &mut state);
    // The act's two releases marked the ready and the pending lease released, as the real CLI
    // does; the third lease was released before the test began.
    let file = p.state.join("leases.json");
    let mut doc: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let marked: Vec<(String, String)> = doc["leases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            (
                l["id"].as_str().unwrap().to_string(),
                l["state"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        marked,
        vec![
            (LEASE_READY.to_string(), "released".to_string()),
            (LEASE_PENDING.to_string(), "released".to_string()),
            (LEASE_RELEASED.to_string(), "released".to_string())
        ]
    );
    // A lease made after the act, still live at the next check.
    doc["leases"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "id": LEASE_LATER, "project": "demo", "state": "ready", "platform": "linux/arm64",
            "profile": "agent-linux", "size": "m", "ttl_seconds": 86400,
            "created_at": "2026-12-01T12:17:00Z", "driver": "ec2",
            "expires_at": "2026-12-02T12:00:00Z",
            "ssh": {"host_alias": ALIAS_READY, "user": "ubuntu"}
        }));
    std::fs::write(&file, doc.to_string()).unwrap();
    w.clock.advance(300_000);
    check(&p, &w, &mut state);
    assert_eq!(
        (p.lines()[2..].to_vec(), w.script.of("release").len()),
        (
            vec![
                "idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:35:00Z resident=0"
                    .to_string()
            ],
            2
        )
    );
}

/// R6 of v1.0-T03: a check that finds no live lease forgets the warning, as an act does. A warning
/// at 12:00 for 12:15; at 12:05 every lease has been released by hand; a lease made after that,
/// with the input still the 9:30 one, gets a warning of its own at 12:15, for 12:30, and nothing is
/// released at the first warning's `acts=`.
#[test]
fn a_check_with_no_live_lease_forgets_the_warning() {
    let p = idle_place();
    let w = World::new();
    let mut state = IdleState::default();
    check(&p, &w, &mut state);
    p.leases_of(&[(LEASE_READY, "released"), (LEASE_PENDING, "released")]);
    w.clock.advance(5 * MINUTE);
    check(&p, &w, &mut state);
    p.leases_of(&[
        (LEASE_READY, "released"),
        (LEASE_PENDING, "released"),
        (LEASE_LATER, "ready"),
    ]);
    w.clock.advance(10 * MINUTE);
    check(&p, &w, &mut state);
    assert_eq!(
        (p.lines(), w.script.of("release").len()),
        (
            vec![
                "idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:15:00Z resident=0"
                    .to_string(),
                "idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:30:00Z resident=0"
                    .to_string()
            ],
            0
        )
    );
}

/// A element of a milestones copy that is not an object with a string name makes it not valid.
#[test]
fn a_milestone_without_a_name_fails_step_turns() {
    let p = idle_place();
    p.milestones(
        "demo.json",
        r#"{"milestones": [{"start": "2026-12-01T11:00:00Z"}]}"#,
    );
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=turns reason=The milestones copy demo.json is not valid."]
    );
}

/// A milestones copy that is not an object is not valid.
#[test]
fn a_milestones_copy_that_is_an_array_fails_step_turns() {
    let p = idle_place();
    p.milestones("demo.json", r#"[{"milestones": []}]"#);
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=turns reason=The milestones copy demo.json is not valid."]
    );
}

/// One leading byte order mark is allowed in a copy.
#[test]
fn a_milestones_copy_with_a_byte_order_mark_is_read() {
    let p = idle_place();
    p.milestones(
        "demo.json",
        &format!(
            "\u{feff}{}",
            serde_json::json!({"milestones": [{"name": "v1.0-T01", "start": stamp(now_ms() - HOUR), "cap_hours": 3.5}]})
        ),
    );
    let w = World::new();
    check_once(&p, &w);
    assert!(!p.state.join("idle.log").exists());
}

/// Every program runs in the home folder.
#[test]
fn a_program_runs_in_the_home_folder() {
    let p = idle_place();
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(w.script.calls()[0].cwd, p.home);
}

/// A projects path that is a file cannot be listed.
#[test]
fn a_file_at_the_projects_path_fails_step_laptop() {
    let p = place();
    p.leases();
    std::fs::create_dir_all(p.home.join(".claude")).unwrap();
    std::fs::write(p.home.join(".claude").join("projects"), b"x").unwrap();
    let w = World::new();
    check_once(&p, &w);
    assert!(
        p.lines()[0].starts_with(
            "idle failed step=laptop reason=The transcripts could not be listed: Windows error "
        ),
        "{:?}",
        p.lines()
    );
}

/// A host's input is truncated to the second, as the laptop's is.
#[test]
fn a_remote_time_is_truncated_to_the_second() {
    assert_eq!(
        idle::parse_remote(b"\"timestamp\":\"2026-12-01T09:00:00.999Z\"\nread-ok\n"),
        Ok(idle::parse_ms("2026-12-01T09:00:00Z"))
    );
}

/// The remote's `read-ok` MUST be its last line.
#[test]
fn a_remote_answer_with_read_ok_not_last_is_unreadable() {
    assert_eq!(
        idle::parse_remote(b"read-ok\n\"timestamp\":\"2026-12-01T09:00:00Z\"\n"),
        Err("The read gave no read-ok line.".to_string())
    );
}

/// The remote gives at most one time line.
#[test]
fn a_remote_answer_with_two_times_is_unreadable() {
    assert_eq!(
        idle::parse_remote(
            b"\"timestamp\":\"2026-12-01T09:00:00Z\"\n\"timestamp\":\"2026-12-01T09:00:01Z\"\nread-ok\n"
        ),
        Err("The read gave a line that is not a time.".to_string())
    );
}

#[test]
fn no_lease_cli_beside_the_keeper_fails_step_release() {
    let p = idle_place();
    std::fs::remove_file(p.root.join("bin").join("agentspace.exe")).unwrap();
    let w = World::new();
    warn_then_act(&p, &w);
    assert_eq!(
        p.lines()[1],
        "idle failed step=release reason=The lease program is not installed beside this program."
    );
}

/// A newer input moves the deadline and re-arms the warning: the act waits for a new one.
#[test]
fn a_newer_input_rearms_the_warning() {
    let p = idle_place();
    let w = World::new();
    let mut state = IdleState::default();
    check(&p, &w, &mut state);
    w.clock.advance(900_000);
    // Terry typed 2 hours 10 minutes before this second check: still past T.
    let t = w.clock.utc_now_ms() - 130 * MINUTE;
    p.transcript("s2.jsonl", &format!("{}\n", human_line(t)), t);
    check(&p, &w, &mut state);
    assert_eq!((p.lines().len(), w.script.of("release").len()), (2, 0));
}

// ---------------------------------------------------------------------------------------------
// R4 and R5 of v1.0-T03: when a warning counts, and when it stands.

/// A place with the three leases and one human line at 9:30, in a transcript last written at the
/// check's time, so the line stays in the window however late a test's checks come.
fn idle_place_late_file() -> Place {
    let p = place();
    p.leases();
    let t = now_ms() - 150 * MINUTE;
    p.transcript("s.jsonl", &format!("{}\n", human_line(t)), now_ms());
    p
}

/// `idle.log`, made a folder so that no line can be written.
fn block_log(p: &Place) {
    std::fs::create_dir_all(p.state.join("idle.log")).unwrap();
}

/// `idle.log` made writable again.
fn unblock_log(p: &Place) {
    std::fs::remove_dir(p.state.join("idle.log")).unwrap();
}

/// R4: a dropped warning is tried again at the next check, which writes it.
#[test]
fn a_dropped_warning_is_written_at_the_next_check() {
    let p = idle_place();
    block_log(&p);
    let w = World::new();
    let mut state = IdleState::default();
    check(&p, &w, &mut state);
    unblock_log(&p);
    w.clock.advance(300_000);
    check(&p, &w, &mut state);
    assert_eq!(
        p.lines(),
        vec!["idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:20:00Z resident=0"]
    );
}

/// R4: `W` counts from the first warning line written, not from the check whose line was dropped.
#[test]
fn w_counts_from_the_first_warning_line_written() {
    let p = idle_place();
    block_log(&p);
    let w = World::new();
    let mut state = IdleState::default();
    check(&p, &w, &mut state);
    unblock_log(&p);
    w.clock.advance(300_000);
    check(&p, &w, &mut state);
    // 12:15: `W` after the dropped line, 10 minutes after the written one.
    w.clock.advance(600_000);
    check(&p, &w, &mut state);
    assert!(w.script.of("release").is_empty());
}

/// R4: the warning's `acts=` counts from the line's own time, read as it is written, not from the
/// check's time.
#[test]
fn a_warnings_acts_counts_from_its_lines_own_time() {
    let p = idle_place();
    let w = World::new();
    // `status -All` takes 2 minutes.
    w.script.run_ms.set(2 * MINUTE);
    check_once(&p, &w);
    assert_eq!(
        p.log(),
        "2026-12-01T12:02:00Z idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:17:00Z resident=0\n"
    );
}

/// R4: and the act waits for that `acts=`: a check `W` after the first check's time, but short of
/// `W` after the line, does not act.
#[test]
fn a_warning_waits_w_from_its_lines_own_time() {
    let p = idle_place();
    let w = World::new();
    w.script.run_ms.set(2 * MINUTE);
    let mut state = IdleState::default();
    check(&p, &w, &mut state);
    // 12:15 at the next check's start, short of the line's acts= of 12:17.
    w.clock.advance(13 * MINUTE);
    check(&p, &w, &mut state);
    assert!(w.script.of("release").is_empty());
}

/// R5: with no newer input and the same deadline, the warning stands: a check between writes no
/// second warning, and the act comes at its `acts=`.
#[test]
fn with_no_newer_input_and_the_same_deadline_the_warning_stands() {
    let p = idle_place();
    let w = World::new();
    let mut state = IdleState::default();
    check(&p, &w, &mut state);
    w.clock.advance(5 * MINUTE);
    check(&p, &w, &mut state);
    w.clock.advance(10 * MINUTE);
    check(&p, &w, &mut state);
    assert_eq!(
        p.lines(),
        vec![
            "idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:15:00Z resident=0",
            "idle acted last=2026-12-01T09:30:00Z released=2 of=2 down=0 resident=0"
        ]
    );
}

/// R5: a deadline that moves later lapses the warning: a turn ending at 12:51, found at 12:50,
/// warns anew for 13:05, so the check at 12:55, after that turn's end, does not act on the warning
/// of 12:00.
#[test]
fn a_later_deadline_lapses_the_warning() {
    let p = idle_place_late_file();
    let w = World::new();
    let mut state = IdleState::default();
    check(&p, &w, &mut state);
    p.turns(&[("v1.0-T01", now_ms() - HOUR, 111.0 / 60.0)]);
    w.clock.advance(50 * MINUTE);
    check(&p, &w, &mut state);
    w.clock.advance(5 * MINUTE);
    check(&p, &w, &mut state);
    assert!(w.script.of("release").is_empty());
}

/// R5: and a new warning is due at the new deadline less `W`: a turn ending at 13:00 warns again
/// at 12:45.
#[test]
fn a_later_deadline_warns_again_at_its_own_d_less_w() {
    let p = idle_place_late_file();
    let w = World::new();
    let mut state = IdleState::default();
    check(&p, &w, &mut state);
    p.turns(&[("v1.0-T01", now_ms() - HOUR, 2.0)]);
    w.clock.advance(45 * MINUTE);
    check(&p, &w, &mut state);
    assert_eq!(
        p.lines(),
        vec![
            "idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:15:00Z resident=0",
            "idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T13:00:00Z resident=0"
        ]
    );
}

/// R5: a deadline that moves earlier leaves the warning standing with its `acts=`: a turn ending
/// at 12:10 warns at 12:00 for 12:15; with its milestone removed, the check at 12:05 finds the
/// deadline passed and still does not act before 12:15.
#[test]
fn an_earlier_deadline_does_not_act_before_acts() {
    let p = idle_place();
    p.turns(&[("v1.0-T01", now_ms() - 3 * HOUR, 3.0 + 10.0 / 60.0)]);
    let w = World::new();
    let mut state = IdleState::default();
    check(&p, &w, &mut state);
    p.turns(&[]);
    w.clock.advance(5 * MINUTE);
    check(&p, &w, &mut state);
    assert!(w.script.of("release").is_empty());
}

/// R5: and it acts at that `acts=`, with no second warning.
#[test]
fn an_earlier_deadline_acts_at_acts() {
    let p = idle_place();
    p.turns(&[("v1.0-T01", now_ms() - 3 * HOUR, 3.0 + 10.0 / 60.0)]);
    let w = World::new();
    let mut state = IdleState::default();
    check(&p, &w, &mut state);
    p.turns(&[]);
    w.clock.advance(5 * MINUTE);
    check(&p, &w, &mut state);
    w.clock.advance(10 * MINUTE);
    check(&p, &w, &mut state);
    assert_eq!(
        p.lines(),
        vec![
            "idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:15:00Z resident=0",
            "idle acted last=2026-12-01T09:30:00Z released=2 of=2 down=0 resident=0"
        ]
    );
}

/// Case I16: a running turn's later end holds the act.
#[test]
fn a_running_turn_holds_the_warning() {
    let p = idle_place();
    p.turns(&[("v1.0-T01", now_ms() - HOUR, 3.5)]);
    let w = World::new();
    warn_then_act(&p, &w);
    assert!(!p.state.join("idle.log").exists());
}

/// Case I17: a turn whose cap is spent no longer counts.
#[test]
fn a_spent_turn_does_not_count() {
    let p = idle_place();
    p.turns(&[("v1.0-T01", now_ms() - 4 * HOUR, 3.5)]);
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:15:00Z resident=0"]
    );
}

/// Case I18: a release milestone never counts.
#[test]
fn a_release_milestone_is_not_a_turn() {
    let p = idle_place();
    p.turns(&[("v1.0", now_ms() - HOUR, 40.0)]);
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:15:00Z resident=0"]
    );
}

/// Case I19: two turns, the later end decides.
#[test]
fn the_later_turn_end_wins() {
    let p = idle_place();
    p.turns(&[
        ("v1.0-T01", now_ms() - 3 * HOUR, 3.0 + 10.0 / 60.0),
        ("v1.0-T02", now_ms() - HOUR, 3.5),
    ]);
    let w = World::new();
    check_once(&p, &w);
    assert!(!p.state.join("idle.log").exists());
}

/// Case I19's control: the earlier turn alone, ending in 10 minutes, warns.
#[test]
fn the_earlier_turn_alone_warns_at_its_end() {
    let p = idle_place();
    p.turns(&[("v1.0-T01", now_ms() - 3 * HOUR, 3.0 + 10.0 / 60.0)]);
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:15:00Z resident=0"]
    );
}

/// P4's formula: `L + T` when it is later than the latest turn end.
#[test]
fn the_deadline_is_l_plus_t_when_later() {
    assert_eq!(idle::deadline(Some(1_000), 500, Some(1_200)), 1_500);
}

/// P4's formula: the latest turn end when it is later than `L + T`.
#[test]
fn the_deadline_is_the_turn_end_when_later() {
    assert_eq!(idle::deadline(Some(1_000), 500, Some(1_800)), 1_800);
}

/// P4's formula: no input anywhere, no turn: the window has passed.
#[test]
fn with_no_input_and_no_turn_the_deadline_has_passed() {
    assert_eq!(idle::deadline(None, 500, None), i64::MIN);
}

/// P4's formula: no input anywhere, a running turn: its end.
#[test]
fn with_no_input_the_deadline_is_the_turn_end() {
    assert_eq!(idle::deadline(None, 500, Some(1_800)), 1_800);
}

/// A turn's end in 10 minutes warns now; 15 minutes later the turn has ended, the deadline is
/// sooner, and the warning already written covers it: the act comes then.
#[test]
fn the_act_comes_once_the_turn_end_has_passed() {
    let p = idle_place();
    p.turns(&[("v1.0-T01", now_ms() - 3 * HOUR, 3.0 + 10.0 / 60.0)]);
    let w = World::new();
    warn_then_act(&p, &w);
    assert_eq!(w.script.of("release").len(), 2);
}

/// D129: a running turn's cap widens the transcripts' window to the cap plus an hour.
#[test]
fn a_running_turns_cap_widens_the_window() {
    let p = place();
    p.leases();
    // A turn of 5 hours, 4 hours 50 minutes in; input 5 hours 30 minutes ago, file written then.
    p.turns(&[("v1.0-T04", now_ms() - 290 * MINUTE, 5.0)]);
    let t = now_ms() - 330 * MINUTE;
    p.transcript("s.jsonl", &format!("{}\n", human_line(t)), t);
    let w = World::new();
    check_once(&p, &w);
    assert_eq!(
        p.lines(),
        vec!["idle warning last=2026-12-01T06:30:00Z acts=2026-12-01T12:15:00Z resident=0"]
    );
}

/// Case I25: no line holds a lease ID, an alias or a path.
#[test]
fn no_line_holds_a_lease_id_an_alias_or_a_path() {
    let p = idle_place();
    let w = World::new();
    *w.script.releases.borrow_mut() = vec![exit(3)];
    warn_then_act(&p, &w);
    let log = p.log();
    let root = p.root.to_string_lossy().into_owned();
    let found: Vec<&str> = [LEASE_READY, LEASE_PENDING, ALIAS_READY, &root, "\\"]
        .into_iter()
        .filter(|s| log.contains(s))
        .collect();
    assert!(found.is_empty(), "{found:?}");
}

/// Case I25: every line matches one of P3's forms.
#[test]
fn every_line_has_one_of_the_pinned_forms() {
    let p = idle_place();
    let w = World::new();
    *w.script.down.borrow_mut() = exit(1);
    warn_then_act(&p, &w);
    let time = |s: &str| idle::parse_ms(s).is_some() && s.len() == 20;
    let count = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let ok = p.log().lines().all(|l| {
        let parts: Vec<&str> = l.split(' ').collect();
        time(parts[0])
            && parts[1] == "idle"
            && match parts[2] {
                "warning" => {
                    parts.len() == 6
                        && parts[3].strip_prefix("last=").is_some_and(time)
                        && parts[4].strip_prefix("acts=").is_some_and(time)
                        && parts[5].strip_prefix("resident=").is_some_and(count)
                }
                "acted" => {
                    parts.len() == 8
                        && parts[3].strip_prefix("last=").is_some_and(time)
                        && parts[4].strip_prefix("released=").is_some()
                        && parts[5].strip_prefix("of=").is_some()
                        && parts[6].strip_prefix("down=").is_some()
                        && parts[7].strip_prefix("resident=").is_some_and(count)
                }
                "failed" => {
                    parts[3].starts_with("step=") && parts.iter().any(|x| x.starts_with("reason="))
                }
                _ => false,
            }
    });
    assert!(ok, "{}", p.log());
}

// ---------------------------------------------------------------------------------------------
// D138 R4 to R6: a resident lease, kept by the act at D, released at the resident cap.

/// A resident lease on `agentspace`'s host.
const LEASE_RESIDENT: &str = "5c1e0a7b-1111-4222-8333-444455556666";
/// A second resident lease, on `itw`'s host.
const LEASE_RESIDENT_2: &str = "5c1e0a7c-1111-4222-8333-444455556666";
/// A plain lease on `demo`'s host.
const LEASE_PLAIN: &str = "5c1e0a7d-1111-4222-8333-444455556666";
/// A plain lease on `agentspace`'s host, beside the resident one.
const LEASE_PLAIN_BESIDE: &str = "5c1e0a7e-1111-4222-8333-444455556666";

/// The checks' settings with a resident cap of 4 hours: T 2 hours, W 15 minutes, I 5 minutes.
fn resident_options() -> IdleOptions {
    IdleOptions {
        resident_secs: 14400,
        ..options()
    }
}

/// One check with [`resident_options`].
fn check_r(p: &Place, w: &World, state: &mut IdleState) {
    let setup = p.setup();
    idle::check(&setup, &w.deps(), resident_options(), state);
}

/// Warns at the first check, then acts at a second check `W` later, with [`resident_options`].
fn warn_then_act_r(p: &Place, w: &World) {
    let mut state = IdleState::default();
    check_r(p, w, &mut state);
    w.clock.advance(15 * MINUTE);
    check_r(p, w, &mut state);
}

impl Place {
    /// `leases.json` with these `(id, state, project, resident)`, each `linux/arm64`; a resident
    /// one carries `"resident": true` (D138 R2), a plain one no `resident` member.
    fn leases_full(&self, leases: &[(&str, &str, &str, bool)]) {
        let on: Vec<(&str, &str, &str, &str, bool)> = leases
            .iter()
            .map(|&(id, state, project, resident)| (id, state, project, "linux/arm64", resident))
            .collect();
        self.leases_on(&on);
    }

    /// `leases.json` with these `(id, state, project, platform, resident)`, as `leases_full` writes
    /// them but each on its own platform.
    fn leases_on(&self, leases: &[(&str, &str, &str, &str, bool)]) {
        let list: Vec<serde_json::Value> = leases
            .iter()
            .map(|(id, state, project, platform, resident)| {
                let mut l = serde_json::json!({
                    "id": id, "project": project, "state": state, "platform": platform,
                    "profile": "agent-linux", "size": "m", "ttl_seconds": 86400,
                    "created_at": "2026-12-01T08:00:00Z", "driver": "ec2"
                });
                if *resident {
                    l["resident"] = true.into();
                }
                if *state == "ready" {
                    l["expires_at"] = "2026-12-02T12:00:00Z".into();
                    l["ssh"] = serde_json::json!({
                        "host_alias": format!("agentspace-{project}-{}", &id[..8]),
                        "user": "ubuntu"
                    });
                }
                if *state == "released" {
                    l["expires_at"] = "2026-12-02T12:00:00Z".into();
                    l["released_at"] = "2026-12-01T09:00:00Z".into();
                }
                l
            })
            .collect();
        let doc = serde_json::json!({"version": 0, "leases": list});
        std::fs::write(self.state.join("leases.json"), doc.to_string()).unwrap();
    }

    /// A resident lease on `agentspace`, then a plain one on `demo` and a plain one on
    /// `agentspace`, all ready.
    fn resident_and_plain(&self) {
        self.leases_full(&[
            (LEASE_RESIDENT, "ready", "agentspace", true),
            (LEASE_PLAIN, "ready", "demo", false),
            (LEASE_PLAIN_BESIDE, "ready", "agentspace", false),
        ]);
    }
}

/// `status -All`'s report: `agentspace`, `spare` and `demo` running, `other` stopped, in the order
/// `agentspace`, `spare`, `other`, `demo`, which is not the names' order, so a down sorted by name
/// is told from one in the report's order (`spare` has no lease at all).
const FOUR_HOSTS: &str = "Host      agentspace (agentspace-host-agentspace), ready\nInstance  i-0\nState     running\n\
Host      spare (agentspace-host-spare), ready\nInstance  i-3\nState     running\n\
Host      other (agentspace-host-other), ready\nInstance  i-2\nState     stopped\n\
Host      demo (agentspace-host-demo), ready\nInstance  i-1\nState     running\n";

/// A world whose `status -All` gives [`FOUR_HOSTS`].
fn four_hosts() -> World {
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(0, FOUR_HOSTS);
    w
}

/// The lease IDs released, in order.
fn released_ids(w: &World) -> Vec<String> {
    w.script
        .of("release")
        .iter()
        .map(|c| c.args[2].clone())
        .collect()
}

/// Each down's arguments.
fn downs(w: &World) -> Vec<Vec<String>> {
    w.script.of("down").iter().map(|c| c.args.clone()).collect()
}

/// A place with a resident and two plain leases, input at 9:30: past `T` (D 11:30), short of the
/// cap (C 13:30).
fn resident_place() -> Place {
    let p = place();
    p.resident_and_plain();
    p.input_ago(150 * MINUTE);
    p
}

/// R4: the act at D releases the plain leases, in the file's order, and not the resident one.
#[test]
fn the_act_at_d_releases_the_plain_leases_alone() {
    let p = resident_place();
    let w = four_hosts();
    warn_then_act_r(&p, &w);
    assert_eq!(released_ids(&w), vec![LEASE_PLAIN, LEASE_PLAIN_BESIDE]);
}

/// R4: then `down -Host` for each running host that holds no live resident lease, in `status
/// -All`'s order, `spare` before `demo`, never sorted by name, `-Platform linux/arm64` for a host
/// with no Platform line; the resident lease's host, a plain lease of its own on it included, and
/// the stopped host are left.
#[test]
fn the_act_at_d_stops_each_running_host_without_a_resident_lease() {
    let p = resident_place();
    let w = four_hosts();
    warn_then_act_r(&p, &w);
    assert_eq!(
        downs(&w),
        vec![
            vec![
                "down",
                "-Host",
                "spare",
                "-Platform",
                "linux/arm64",
                "-Quiet"
            ],
            vec![
                "down",
                "-Host",
                "demo",
                "-Platform",
                "linux/arm64",
                "-Quiet"
            ],
        ]
    );
}

/// R4 and D91: a host is held by its project and its platform. A resident lease on `demo`'s
/// `linux/amd64` host, which is not running, does not hold `demo`'s running `linux/arm64` host,
/// which a plain lease is on: that host is downed, with `-Platform linux/arm64`.
#[test]
fn a_resident_lease_holds_its_own_platforms_host_alone() {
    let p = place();
    p.leases_on(&[
        (LEASE_RESIDENT, "ready", "demo", "linux/amd64", true),
        (LEASE_PLAIN, "ready", "demo", "linux/arm64", false),
    ]);
    p.input_ago(150 * MINUTE);
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(
        0,
        "Host      demo (agentspace-host-demo), ready\nInstance  i-1\nState     running\n\
         Host      demo.linux-amd64 (agentspace-linux-amd64-host-demo), ready\nPlatform  linux/amd64\nInstance  i-2\nState     stopped\n",
    );
    warn_then_act_r(&p, &w);
    assert_eq!(
        (released_ids(&w), downs(&w), p.lines()),
        (
            vec![LEASE_PLAIN.to_string()],
            vec![vec![
                "down".to_string(),
                "-Host".to_string(),
                "demo".to_string(),
                "-Platform".to_string(),
                "linux/arm64".to_string(),
                "-Quiet".to_string()
            ]],
            vec![
                "idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:15:00Z resident=1"
                    .to_string(),
                "idle acted last=2026-12-01T09:30:00Z released=1 of=1 down=0 resident=1"
                    .to_string()
            ]
        )
    );
}

/// R4: no `down -All` while a resident lease is live, and each down comes after the last release.
#[test]
fn the_act_at_d_runs_no_down_all_and_releases_first() {
    let p = resident_place();
    let w = four_hosts();
    warn_then_act_r(&p, &w);
    let acted: Vec<&str> = w
        .script
        .kinds()
        .into_iter()
        .filter(|k| *k == "release" || *k == "down")
        .collect();
    assert_eq!(acted, vec!["release", "release", "down", "down"]);
}

/// R6: the warning and the acted line of the act at D each carry `resident=1`, last.
#[test]
fn the_act_at_d_writes_resident_on_its_lines() {
    let p = resident_place();
    let w = four_hosts();
    warn_then_act_r(&p, &w);
    assert_eq!(
        p.log(),
        "2026-12-01T12:00:00Z idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:15:00Z resident=1\n\
         2026-12-01T12:15:00Z idle acted last=2026-12-01T09:30:00Z released=2 of=2 down=0 resident=1\n"
    );
}

/// R6: `resident=` counts the live resident leases the act leaves: two live ones, a released one
/// and an expired one, the latter two not counted.
#[test]
fn resident_counts_the_live_resident_leases() {
    let p = place();
    p.leases_full(&[
        (LEASE_RESIDENT, "ready", "agentspace", true),
        (LEASE_RESIDENT_2, "pending", "itw", true),
        (LEASE_RELEASED, "released", "agentspace", true),
        (LEASE_PLAIN, "ready", "demo", false),
    ]);
    // An expired resident lease: ready, its expires_at before the check's time.
    let mut doc: serde_json::Value =
        serde_json::from_slice(&std::fs::read(p.state.join("leases.json")).unwrap()).unwrap();
    let mut expired = doc["leases"][0].clone();
    expired["id"] = LEASE_LATER.into();
    expired["expires_at"] = "2026-12-01T11:00:00Z".into();
    expired["ssh"]["host_alias"] = "agentspace-agentspace-5c1e0a7a".into();
    doc["leases"].as_array_mut().unwrap().push(expired);
    std::fs::write(p.state.join("leases.json"), doc.to_string()).unwrap();
    p.input_ago(150 * MINUTE);
    let w = four_hosts();
    warn_then_act_r(&p, &w);
    assert_eq!(
        p.lines(),
        vec![
            "idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:15:00Z resident=2",
            "idle acted last=2026-12-01T09:30:00Z released=1 of=1 down=0 resident=2"
        ]
    );
}

/// R4: a running host that a resident lease is on is never stopped by the act at D, though a plain
/// lease is on it too; with every running host holding one, no down runs, and the line says
/// `down=0`.
#[test]
fn with_every_running_host_holding_a_resident_lease_no_down_runs() {
    let p = resident_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(
        0,
        "Host      agentspace (agentspace-host-agentspace), ready\nInstance  i-0\nState     running\n\
         Host      demo (agentspace-host-demo), ready\nInstance  i-1\nState     stopped\n",
    );
    warn_then_act_r(&p, &w);
    assert_eq!(
        (downs(&w).len(), p.lines()[1].clone()),
        (
            0,
            "idle acted last=2026-12-01T09:30:00Z released=2 of=2 down=0 resident=1".to_string()
        )
    );
}

/// R4: a `down -Host` that fails fails the check at step down, with no acted line; every host
/// chosen is still downed (D138 R5, ruled for #0353), and the releases made stand.
#[test]
fn a_failed_down_host_fails_step_down() {
    let p = resident_place();
    let w = four_hosts();
    *w.script.down.borrow_mut() = exit(1);
    warn_then_act_r(&p, &w);
    assert_eq!(
        (
            p.lines()[1..].to_vec(),
            downs(&w).len(),
            released_ids(&w).len()
        ),
        (
            vec!["idle failed step=down reason=down -Host exited 1.".to_string()],
            2,
            2
        )
    );
}

/// D138 R5, ruled for #0353: two hosts are chosen and the first's down fails; the second is still
/// downed, in `status -All`'s order, and the check fails at step down with the first's exit, with
/// no acted line.
#[test]
fn a_failed_down_host_does_not_stop_the_next() {
    let p = resident_place();
    let w = four_hosts();
    *w.script.downs.borrow_mut() = vec![exit(1), exit(0)];
    warn_then_act_r(&p, &w);
    let hosts: Vec<String> = downs(&w).iter().map(|a| a[2].clone()).collect();
    assert_eq!(
        (p.lines()[1..].to_vec(), hosts, released_ids(&w).len()),
        (
            vec!["idle failed step=down reason=down -Host exited 1.".to_string()],
            vec!["spare".to_string(), "demo".to_string()],
            2
        )
    );
}

/// D138 R5, ruled for #0353: with two downs failing, the line names the first failure, never a
/// later one, and a down past its bound does not stop the next either.
#[test]
fn the_failed_line_names_the_first_failed_down_host() {
    let p = resident_place();
    let w = four_hosts();
    *w.script.downs.borrow_mut() = vec![Err(IdleRunError::PastBound), exit(5)];
    warn_then_act_r(&p, &w);
    assert_eq!(
        (p.lines()[1..].to_vec(), downs(&w).len()),
        (
            vec![
                "idle failed step=down reason=down -Host did not end within 120 seconds."
                    .to_string()
            ],
            2
        )
    );
}

/// D138 R5, ruled for #0353: a failed `down -Host` is not tried again. The plain act released the
/// plain leases before its downs, and the lease file shows them released at the next check, which
/// finds the resident lease alone: the plain act is no longer due, so no further down runs and no
/// line is written while the checks run every 5 minutes to 13:10, and the next line is the cap's
/// warning at `C - W`, 13:15, for the whole act at `C`. The failed host is left to the guard (D56).
#[test]
fn a_failed_down_host_is_left_to_the_guard_and_the_cap_is_next() {
    let p = place();
    p.resident_and_plain();
    let t = now_ms() - 150 * MINUTE;
    p.transcript("s.jsonl", &format!("{}\n", human_line(t)), now_ms());
    let w = four_hosts();
    *w.script.downs.borrow_mut() = vec![exit(1), exit(0)];
    let mut state = IdleState::default();
    // 12:00, the warning; 12:15, the act, whose first down fails.
    check_r(&p, &w, &mut state);
    w.clock.advance(15 * MINUTE);
    check_r(&p, &w, &mut state);
    // The lease CLI released the plain leases.
    p.leases_full(&[
        (LEASE_RESIDENT, "ready", "agentspace", true),
        (LEASE_PLAIN, "released", "demo", false),
        (LEASE_PLAIN_BESIDE, "released", "agentspace", false),
    ]);
    // Every 5 minutes, 12:20 to 13:10, short of C - W.
    for _ in 0..11 {
        w.clock.advance(5 * MINUTE);
        check_r(&p, &w, &mut state);
    }
    let before_cap = (p.lines(), downs(&w).len(), released_ids(&w).len());
    // 13:15, C - W.
    w.clock.advance(5 * MINUTE);
    check_r(&p, &w, &mut state);
    assert_eq!(
        (before_cap, p.lines().last().cloned(), downs(&w).len()),
        (
            (
                vec![
                    "idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:15:00Z resident=1"
                        .to_string(),
                    "idle failed step=down reason=down -Host exited 1.".to_string()
                ],
                2,
                2
            ),
            Some(
                "idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T13:30:00Z resident=0"
                    .to_string()
            ),
            2
        )
    );
}

/// D138 R4, ruled for #0353: once every plain release has succeeded, the plain act's warning is
/// forgotten even when a down fails. The act at 12:15 releases both plain leases and its first
/// down, `spare`'s, fails; the resident lease stays live. At 12:20, before Terry types, a new plain
/// lease is ready on `demo`. No act runs at 12:20: a warning of its own is written, `resident=1`,
/// for 12:35, a full `W` later, and nothing more happens until then. At 12:35 the new act releases
/// the new lease alone and downs `spare` and `demo` again, `spare` downed for the second time only
/// by that act. Every warning and acted line holds `resident=`.
#[test]
fn a_lease_made_after_a_failed_down_host_gets_its_own_warning() {
    let p = place();
    p.resident_and_plain();
    let t = now_ms() - 150 * MINUTE;
    p.transcript("s.jsonl", &format!("{}\n", human_line(t)), now_ms());
    let w = four_hosts();
    *w.script.downs.borrow_mut() = vec![exit(1), exit(0)];
    let mut state = IdleState::default();
    // 12:00, the warning; 12:15, the act, whose first down fails.
    check_r(&p, &w, &mut state);
    w.clock.advance(15 * MINUTE);
    check_r(&p, &w, &mut state);
    // The lease CLI released the plain leases, and a new plain lease is made on `demo`.
    p.leases_full(&[
        (LEASE_RESIDENT, "ready", "agentspace", true),
        (LEASE_PLAIN, "released", "demo", false),
        (LEASE_PLAIN_BESIDE, "released", "agentspace", false),
        (LEASE_LATER, "ready", "demo", false),
    ]);
    // 12:20, 12:25 and 12:30: the new lease's warning, then nothing.
    let mut short_of_acts = Vec::new();
    for _ in 0..3 {
        w.clock.advance(5 * MINUTE);
        check_r(&p, &w, &mut state);
        short_of_acts.push((released_ids(&w).len(), downs(&w).len()));
    }
    let lines_before = p.lines();
    // 12:35, the new warning's acts=.
    w.clock.advance(5 * MINUTE);
    check_r(&p, &w, &mut state);
    let hosts: Vec<String> = downs(&w).iter().map(|a| a[2].clone()).collect();
    let lines = p.lines();
    assert_eq!(
        (
            short_of_acts,
            lines_before,
            released_ids(&w),
            hosts,
            lines.last().cloned()
        ),
        (
            vec![(2, 2), (2, 2), (2, 2)],
            vec![
                "idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:15:00Z resident=1"
                    .to_string(),
                "idle failed step=down reason=down -Host exited 1.".to_string(),
                "idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:35:00Z resident=1"
                    .to_string(),
            ],
            vec![
                LEASE_PLAIN.to_string(),
                LEASE_PLAIN_BESIDE.to_string(),
                LEASE_LATER.to_string()
            ],
            vec![
                "spare".to_string(),
                "demo".to_string(),
                "spare".to_string(),
                "demo".to_string()
            ],
            Some(
                "idle acted last=2026-12-01T09:30:00Z released=1 of=1 down=0 resident=1"
                    .to_string()
            )
        )
    );
    assert!(
        lines
            .iter()
            .filter(|l| l.starts_with("idle warning") || l.starts_with("idle acted"))
            .all(|l| l.contains(" resident=")),
        "Every warning and acted line holds resident=."
    );
    // The new warning's line comes at 12:20, and its act a full W later.
    assert_eq!(
        p.log()
            .lines()
            .filter(|l| l.contains("idle warning") || l.contains("idle acted"))
            .map(|l| &l[..20])
            .collect::<Vec<_>>(),
        vec![
            "2026-12-01T12:00:00Z",
            "2026-12-01T12:20:00Z",
            "2026-12-01T12:35:00Z"
        ]
    );
}

/// R4: a `down -Host` past its bound is said as `down -Host`'s.
#[test]
fn a_down_host_past_its_bound_fails_step_down() {
    let p = resident_place();
    let w = four_hosts();
    *w.script.down.borrow_mut() = Err(IdleRunError::PastBound);
    warn_then_act_r(&p, &w);
    assert_eq!(
        p.lines()[1],
        "idle failed step=down reason=down -Host did not end within 120 seconds."
    );
}

/// R4: `down -Host` is bounded as `down -All` is.
#[test]
fn a_down_host_is_bounded_at_120_seconds() {
    let p = resident_place();
    let w = four_hosts();
    warn_then_act_r(&p, &w);
    assert_eq!(w.script.of("down")[0].bound, DOWN_BOUND);
}

/// R4: a host's `down -Host` arguments: the project before the host name's first `.`, and the
/// report's platform, or `linux/arm64` with no Platform line.
#[test]
fn a_hosts_down_arguments_come_from_its_name_and_platform() {
    let report = "Host      a (agentspace-host-a), ready\nState     running\n\
                  Host      a.linux-amd64 (x), ready\nPlatform  linux/amd64\nState     running\n";
    let hosts = idle::parse_status_all(report.as_bytes());
    assert_eq!(
        hosts.iter().map(idle::down_host_args).collect::<Vec<_>>(),
        vec![
            ("a".to_string(), "linux/arm64".to_string()),
            ("a".to_string(), "linux/amd64".to_string())
        ]
    );
}

/// After the act at D, with the resident lease alone live, nothing more is read until the cap's
/// warning can fall due: the gate counts from `L + R` (R5).
#[test]
fn with_resident_leases_alone_the_gate_counts_from_the_cap() {
    let p = place();
    p.leases_full(&[(LEASE_RESIDENT, "ready", "agentspace", true)]);
    p.input_ago(150 * MINUTE);
    let w = four_hosts();
    check_r(&p, &w, &mut IdleState::default());
    assert!(w.script.calls().is_empty() && p.lines().is_empty());
}

/// R5: with the resident lease alone live, the cap's warning comes at `C - W` (13:15 for a cap at
/// 13:30), with `resident=0`, and none before.
#[test]
fn the_caps_warning_comes_at_c_less_w() {
    let p = place();
    p.leases_full(&[(LEASE_RESIDENT, "ready", "agentspace", true)]);
    let t = now_ms() - 150 * MINUTE;
    p.transcript("s.jsonl", &format!("{}\n", human_line(t)), now_ms());
    let w = four_hosts();
    let mut state = IdleState::default();
    // 13:10: short of C - W.
    w.clock.advance(70 * MINUTE);
    check_r(&p, &w, &mut state);
    let before = p.lines().len();
    // 13:15.
    w.clock.advance(5 * MINUTE);
    check_r(&p, &w, &mut state);
    assert_eq!(
        (before, p.lines()),
        (
            0,
            vec![
                "idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T13:30:00Z resident=0"
                    .to_string()
            ]
        )
    );
}

/// R5: past the cap every lease is plain: the resident and the plain leases released, in the
/// file's order, then `down -All -Quiet` once, and `resident=0` on both lines.
#[test]
fn past_the_cap_every_lease_is_released_and_down_all_runs() {
    let p = place();
    p.resident_and_plain();
    // Input 4 hours 10 minutes ago: C, 11:50, has passed.
    p.input_ago(250 * MINUTE);
    let w = four_hosts();
    warn_then_act_r(&p, &w);
    assert_eq!(
        (released_ids(&w), downs(&w), p.lines()),
        (
            vec![
                LEASE_RESIDENT.to_string(),
                LEASE_PLAIN.to_string(),
                LEASE_PLAIN_BESIDE.to_string()
            ],
            vec![vec![
                "down".to_string(),
                "-All".to_string(),
                "-Quiet".to_string()
            ]],
            vec![
                "idle warning last=2026-12-01T07:50:00Z acts=2026-12-01T12:15:00Z resident=0"
                    .to_string(),
                "idle acted last=2026-12-01T07:50:00Z released=3 of=3 down=0 resident=0"
                    .to_string()
            ]
        )
    );
}

/// R5: the cap after the act at D: the resident lease kept at 12:15, then warned of at 13:15 and
/// released at 13:30 with `down -All`.
#[test]
fn the_resident_lease_kept_at_d_is_released_at_the_cap() {
    let p = place();
    p.resident_and_plain();
    let t = now_ms() - 150 * MINUTE;
    p.transcript("s.jsonl", &format!("{}\n", human_line(t)), now_ms());
    let w = four_hosts();
    let mut state = IdleState::default();
    check_r(&p, &w, &mut state);
    w.clock.advance(15 * MINUTE);
    check_r(&p, &w, &mut state);
    // The lease CLI released the plain leases.
    p.leases_full(&[
        (LEASE_RESIDENT, "ready", "agentspace", true),
        (LEASE_PLAIN, "released", "demo", false),
        (LEASE_PLAIN_BESIDE, "released", "agentspace", false),
    ]);
    // Every 5 minutes to 13:30.
    for _ in 0..15 {
        w.clock.advance(5 * MINUTE);
        check_r(&p, &w, &mut state);
    }
    assert_eq!(
        (released_ids(&w), downs(&w).last().cloned(), p.lines()),
        (
            vec![
                LEASE_PLAIN.to_string(),
                LEASE_PLAIN_BESIDE.to_string(),
                LEASE_RESIDENT.to_string()
            ],
            Some(vec![
                "down".to_string(),
                "-All".to_string(),
                "-Quiet".to_string()
            ]),
            vec![
                "idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:15:00Z resident=1"
                    .to_string(),
                "idle acted last=2026-12-01T09:30:00Z released=2 of=2 down=0 resident=1"
                    .to_string(),
                "idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T13:30:00Z resident=0"
                    .to_string(),
                "idle acted last=2026-12-01T09:30:00Z released=1 of=1 down=0 resident=0"
                    .to_string()
            ]
        )
    );
}

/// R5: the cap's warning comes `W` ahead of it even while a plain lease is live: with the cap 5
/// minutes off (input 3 hours 55 minutes ago), the act due is the whole one, at the cap.
#[test]
fn near_the_cap_the_whole_act_is_due_with_a_plain_lease_live() {
    let p = place();
    p.resident_and_plain();
    p.input_ago(235 * MINUTE);
    let w = four_hosts();
    check_r(&p, &w, &mut IdleState::default());
    assert_eq!(
        p.lines(),
        vec!["idle warning last=2026-12-01T08:05:00Z acts=2026-12-01T12:15:00Z resident=0"]
    );
}

/// R5: with a resident lease live, the transcripts' window reaches an hour past R, not T: input 3
/// hours 30 minutes ago, outside T's window of 3 hours, is found, so the act due is the one at D,
/// not the cap's.
#[test]
fn a_resident_lease_widens_the_window_to_r() {
    let p = place();
    p.resident_and_plain();
    p.input_ago(210 * MINUTE);
    let w = four_hosts();
    check_r(&p, &w, &mut IdleState::default());
    assert_eq!(
        p.lines(),
        vec!["idle warning last=2026-12-01T08:30:00Z acts=2026-12-01T12:15:00Z resident=1"]
    );
}

/// R5, "honoring running turns' ends": a running turn whose end is past `L + R` holds the cap off
/// to its end, as it holds `D`. Input at 7:50 puts `L + R` at 11:50; a turn ending at 12:18 passes
/// the gate at 12:00 (12:18 less W and I is 11:58), and its end less `W`, 12:03, is not yet come,
/// so no warning.
#[test]
fn a_running_turn_holds_the_cap_off() {
    let p = place();
    p.leases_full(&[(LEASE_RESIDENT, "ready", "agentspace", true)]);
    p.input_ago(250 * MINUTE);
    p.turns(&[("v1.2-T01", now_ms() - HOUR, 78.0 / 60.0)]);
    let w = four_hosts();
    check_r(&p, &w, &mut IdleState::default());
    assert_eq!((w.script.of("status-all").len(), p.lines().len()), (1, 0));
}

/// R5: a warning written for the act at D lapses when the act due changes: the resident lease
/// released by hand after it makes the whole act due at the same D, which gets a warning of its own
/// and its own `W`, and nothing is released at the first warning's `acts=`.
#[test]
fn a_warning_lapses_when_the_act_due_changes() {
    let p = resident_place();
    let w = four_hosts();
    let mut state = IdleState::default();
    check_r(&p, &w, &mut state);
    p.leases_full(&[
        (LEASE_RESIDENT, "released", "agentspace", true),
        (LEASE_PLAIN, "ready", "demo", false),
        (LEASE_PLAIN_BESIDE, "ready", "agentspace", false),
    ]);
    w.clock.advance(15 * MINUTE);
    check_r(&p, &w, &mut state);
    assert_eq!(
        (p.lines(), released_ids(&w).len()),
        (
            vec![
                "idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:15:00Z resident=1"
                    .to_string(),
                "idle warning last=2026-12-01T09:30:00Z acts=2026-12-01T12:30:00Z resident=0"
                    .to_string()
            ],
            0
        )
    );
}

/// R5: a cap equal to the threshold leaves nothing resident: the whole act, at D.
#[test]
fn a_cap_equal_to_the_threshold_releases_every_lease_at_d() {
    let p = resident_place();
    let w = four_hosts();
    let options = IdleOptions {
        resident_secs: 7200,
        ..options()
    };
    let mut state = IdleState::default();
    idle::check(&p.setup(), &w.deps(), options, &mut state);
    w.clock.advance(15 * MINUTE);
    idle::check(&p.setup(), &w.deps(), options, &mut state);
    assert_eq!(
        (released_ids(&w).len(), p.lines()[1].clone()),
        (
            3,
            "idle acted last=2026-12-01T09:30:00Z released=3 of=3 down=0 resident=0".to_string()
        )
    );
}

/// R6 and P3: the lines of a resident act hold no lease ID, alias or path, and each has its pinned
/// form, `resident=` last.
#[test]
fn a_resident_acts_lines_hold_no_id_alias_or_path() {
    let p = resident_place();
    let w = four_hosts();
    warn_then_act_r(&p, &w);
    let log = p.log();
    let root = p.root.to_string_lossy().into_owned();
    let found: Vec<&str> = [
        LEASE_RESIDENT,
        LEASE_PLAIN,
        LEASE_PLAIN_BESIDE,
        "agentspace-agentspace-",
        "agentspace-demo-",
        &root,
        "\\",
    ]
    .into_iter()
    .filter(|s| log.contains(s))
    .collect();
    assert!(
        found.is_empty() && log.lines().count() == 2,
        "{found:?} {log}"
    );
}

// ---------------------------------------------------------------------------------------------
// Each call's bound (P2, P7).

fn bound_of(kind: &str) -> Duration {
    let p = idle_place();
    let w = World::new();
    *w.script.status_all.borrow_mut() = stderr(0, ONE_HOST);
    warn_then_act(&p, &w);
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

#[test]
fn down_all_is_bounded_at_120_seconds() {
    assert_eq!(
        (bound_of("down"), DOWN_BOUND),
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

#[test]
fn a_turn_name_is_v_release_t_number() {
    assert_eq!(
        [
            "v1.0-T03",
            "v12.34-T1",
            "v1.0",
            "V1.0-T03",
            "v1.0-t03",
            "v1-T03",
            "v1.0-T03x",
            "v1.0-T"
        ]
        .map(idle::is_turn_name),
        [true, true, false, false, false, false, false, false]
    );
}

#[test]
fn status_all_gives_each_host_its_platform_and_state() {
    let report = "Host      a (agentspace-host-a), ready\nInstance  i-1\nState     running\nLeases    1 live\nHost      a.linux-amd64 (x), ready\nPlatform  linux/amd64\nState     stopped\nHost      b (agentspace-host-b), creating\nInstance  none recorded\n";
    assert_eq!(
        idle::parse_status_all(report.as_bytes()),
        vec![
            idle::ReportedHost {
                name: "a".into(),
                platform: None,
                running: true
            },
            idle::ReportedHost {
                name: "a.linux-amd64".into(),
                platform: Some("linux/amd64".into()),
                running: false
            },
            idle::ReportedHost {
                name: "b".into(),
                platform: None,
                running: false
            },
        ]
    );
}

#[test]
fn a_state_line_with_more_after_running_is_not_running() {
    let report = "Host      a (agentspace-host-a), ready\nState     running (since 1h)\n";
    assert!(!idle::parse_status_all(report.as_bytes())[0].running);
}

#[test]
fn a_remote_answer_gives_its_latest_timestamp() {
    assert_eq!(
        idle::parse_remote(b"\"timestamp\":\"2026-12-01T09:00:00.000Z\"\r\nread-ok\r\n"),
        Ok(idle::parse_ms("2026-12-01T09:00:00Z"))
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

// ---------------------------------------------------------------------------------------------
// The cadence in a keeper (P8), and a panic in the check.

/// A keeper's run in `p`, with `extra` arguments; gives its exit code.
fn keeper(p: &Place, w: &World, extra: &[&str]) -> i32 {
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
    run(&args, &env, &w.deps(), &mut out, &mut err)
}

/// A place where every check writes one line: live leases and no transcripts folder.
fn line_per_check() -> Place {
    let p = place();
    p.leases();
    p
}

/// Case I23: a one-pass run makes no check.
#[test]
fn a_one_pass_run_makes_no_check() {
    let p = default_idle_place();
    let w = World::new();
    keeper(&p, &w, &["-Now", NOW]);
    assert!(!p.state.join("idle.log").exists());
}

/// Case I23: and starts no program.
#[test]
fn a_one_pass_run_starts_no_program() {
    let p = default_idle_place();
    let w = World::new();
    keeper(&p, &w, &["-Now", NOW]);
    assert!(w.script.calls().is_empty());
}

/// P8: a keeper's first iteration makes a check.
#[test]
fn a_keepers_first_iteration_checks() {
    let p = line_per_check();
    let w = World::new();
    keeper(&p, &w, &["-Watch", "-MaxPasses", "1"]);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=laptop reason=The folder does not exist."]
    );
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

/// P8: a panic in the check is caught and logged as step `check`.
#[test]
fn a_panic_in_the_check_is_logged_as_step_check() {
    let p = default_idle_place();
    let w = World::new();
    w.script.panics.set(true);
    keeper(&p, &w, &["-Watch", "-MaxPasses", "1"]);
    assert_eq!(
        p.lines(),
        vec!["idle failed step=check reason=The check stopped on an error: Boom in status -All."]
    );
}

/// P8: and the keeper goes on.
#[test]
fn a_panic_in_the_check_ends_nothing() {
    let p = default_idle_place();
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
    assert!(!log.contains("idle "), "{log}");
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
        let got = runner.run(
            &cmd_exe(),
            &batch_args(&root, &[]),
            &p.root,
            Duration::from_secs(1),
        );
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
            let got = runner.run(&cmd_exe(), &batch_args(&root, &[]), &p.root, bound);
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
            .run(
                &cmd_exe(),
                &batch_args(&batch, &["-o", r#"a|findstr "x" & echo y"#]),
                &p.root,
                Duration::from_secs(30),
            )
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&got.stdout),
            "\"-o\" \"a|findstr \"\"x\"\" & echo y\"\r\n"
        );
    }

    #[test]
    fn a_batchs_exit_code_comes_back() {
        let p = place();
        let batch = p.root.join("three.cmd");
        std::fs::write(&batch, b"@exit /b 3\r\n").unwrap();
        let runner = ProcessIdleRunner::new();
        let got = runner
            .run(
                &cmd_exe(),
                &batch_args(&batch, &[]),
                &p.root,
                Duration::from_secs(30),
            )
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
            .run(
                &cmd_exe(),
                &batch_args(&batch, &[]),
                &p.root,
                Duration::from_secs(30),
            )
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
        let got = runner.run(
            &p.root.join("missing.exe"),
            &[],
            &p.root,
            Duration::from_secs(5),
        );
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
        let got = runner.run(
            &cmd_exe(),
            &batch_args(&batch, &["%PATH%"]),
            &p.root,
            Duration::from_secs(5),
        );
        assert!(matches!(got, Err(IdleRunError::CannotStart(_))));
    }
}
