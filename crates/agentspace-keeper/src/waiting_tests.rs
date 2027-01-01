//! The keeper's look at waiting leases and boards (`waiting`; #0680, D252 A1, A19; the story's pins
//! P1 and P4), against a fake runner and a clock the test moves. `Look::run` is driven with no
//! thread; `mod thread` holds the real `ThreadWaitingChecks`.
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. Every file is in a throwaway
//! folder under the test's temp folder, the environment is the test's own map, no program is
//! started and no test reads the real home, leases or hosts. Fixtures name made-up values. A plant
//! id on a test (`kw...`) is a patch of `conformance/keeper/plants/patches` that MUST fail it
//! (`conformance/keeper/waiting-plants.md`).
//!
//! Times are seconds from [`NOW`]. A look "at `t`" is one `Look::run` with both clocks set there.

use crate::attention::ATTENTION_LOG;
use crate::idle::{IdleCall, IdleRun, IdleRunError, IdleRunner, IdleSetup, STATUS_ALL_BOUND};
use crate::waiting::{BOARD_ASK_EVERY, BOARD_HELD, Board, GET_BOUND, Look, TRY_EVERY};
use agentspace_keeper_api::Clock;
use agentspace_operator_api::SIGN_IN_MESSAGE;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// 2026-12-01T12:00:00Z, second 0 of every test.
const NOW: &str = "2026-12-01T12:00:00Z";
/// The monotonic clock at second 0, in seconds.
const MONO: u64 = 1000;
/// How long a test waits for a thread before it fails.
const LIMIT: Duration = Duration::from_secs(60);

const NO_REASON: &str = "The lease gives no reason yet.";
const READY: &str = "The lease is ready.";
const ENDED: &str = "The lease has ended.";
const NO_BOARD: &str = "The host runs and has had no board connection for 15 minutes.";
const CONNECTED: &str = "The board is connected.";
const NO_READY: &str = "The host has no ready lease any more.";
const NOT_RUNNING: &str = "The host does not run.";

fn base_s() -> i64 {
    agentspace_state::parse_time(NOW).unwrap()
}

/// The time `t` seconds from [`NOW`], as a record or a line writes it.
fn at_text(t: i64) -> String {
    agentspace_state::format_time(base_s() + t)
}

/// The lease ID numbered `n`, in the state schema's form.
fn id(n: u8) -> String {
    format!("5c1e0a{n:02x}-1111-4222-8333-444455556666")
}

// ---------------------------------------------------------------------------------------------
// The fakes.

/// A clock the test moves. A sleep moves nothing: it only lets other threads run.
struct FakeClock {
    /// Seconds from [`NOW`].
    t: AtomicU64,
}

impl FakeClock {
    fn set(&self, t: u64) {
        self.t.store(t, Ordering::SeqCst);
    }
    fn pass(&self, seconds: u64) {
        self.t.fetch_add(seconds, Ordering::SeqCst);
    }
    fn t(&self) -> u64 {
        self.t.load(Ordering::SeqCst)
    }
}

impl Clock for FakeClock {
    fn utc_now_ms(&self) -> i64 {
        (base_s() + self.t() as i64) * 1000
    }
    fn monotonic(&self) -> Duration {
        Duration::from_secs(MONO + self.t())
    }
    fn sleep(&self, d: Duration) {
        std::thread::sleep(d.min(Duration::from_millis(2)));
    }
}

type Answer = Result<IdleRun, IdleRunError>;

fn answer(exit: i32, stdout: &str, stderr: &str) -> Answer {
    Ok(IdleRun {
        exit,
        stdout: stdout.as_bytes().to_vec(),
        stderr: stderr.as_bytes().to_vec(),
    })
}

/// `status -All`'s report of these hosts, each `(name, platform line, state)`, in order.
fn report(hosts: &[(&str, Option<&str>, &str)]) -> Answer {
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
    answer(0, "", &text)
}

fn runs(host: &str) -> Answer {
    report(&[(host, None, "running")])
}

/// One run the fake was asked for.
#[derive(Debug, Clone)]
struct Call {
    program: PathBuf,
    args: Vec<String>,
    cwd: PathBuf,
    bound: Duration,
    env: usize,
    may_be_cut: bool,
    /// The fake clock's second when it was asked.
    t: u64,
}

impl Call {
    fn is_get(&self) -> bool {
        self.args
            .starts_with(&["lease".to_string(), "get".to_string()])
    }
    fn is_status(&self) -> bool {
        self.args == ["status", "-All"]
    }
}

type Hook = Box<dyn Fn() + Send>;

/// The scripted programs: what each call answers, and every call made.
struct Script {
    /// What a `lease get` of one lease answers; `get` answers for the others.
    gets: Mutex<Vec<(String, Answer)>>,
    get: Mutex<Answer>,
    status: Mutex<Answer>,
    calls: Mutex<Vec<Call>>,
    /// Run during the next `lease get`, as a release or the lease's host becoming ready would be.
    during_get: Mutex<Option<Hook>>,
    /// The next call panics.
    panics: AtomicBool,
    /// Each call waits until the keeper's end, then answers that it was ended.
    hangs: AtomicBool,
    clock: Arc<FakeClock>,
}

impl IdleRunner for Script {
    fn run(&self, call: &IdleCall) -> Answer {
        let seen = Call {
            program: call.program.to_path_buf(),
            args: call.args.to_vec(),
            cwd: call.cwd.to_path_buf(),
            bound: call.bound,
            env: call.env.len(),
            may_be_cut: call.ending.is_some(),
            t: self.clock.t(),
        };
        let get = seen.is_get();
        let status = seen.is_status();
        let asked = seen.args.get(2).cloned().unwrap_or_default();
        self.calls.lock().unwrap().push(seen);
        assert!(
            !self.panics.swap(false, Ordering::SeqCst),
            "Boom in a look."
        );
        if self.hangs.load(Ordering::SeqCst) {
            let until = Instant::now() + LIMIT;
            while !call.ending.is_some_and(|e| e.load(Ordering::SeqCst)) {
                assert!(Instant::now() < until, "The keeper never ended");
                std::thread::sleep(Duration::from_millis(2));
            }
            return Err(IdleRunError::Ended);
        }
        if get {
            if let Some(during) = self.during_get.lock().unwrap().take() {
                during();
            }
            let gets = self.gets.lock().unwrap();
            let own = gets
                .iter()
                .find(|(i, _)| *i == asked)
                .map(|(_, a)| a.clone());
            return own.unwrap_or_else(|| self.get.lock().unwrap().clone());
        }
        if status {
            return self.status.lock().unwrap().clone();
        }
        answer(99, "", "")
    }
}

// ---------------------------------------------------------------------------------------------
// The leases.

#[derive(Clone)]
struct Lease {
    n: u8,
    project: &'static str,
    platform: &'static str,
    state: &'static str,
    /// The second it was created at.
    created: i64,
    /// The second its proof was last recorded at, when it has a `touched_at`.
    touched: Option<i64>,
    /// The second it expires at, when it is not pending.
    expires: i64,
}

/// A pending lease of `demo` on `linux/arm64`, created at second 0.
fn pending(n: u8) -> Lease {
    Lease {
        n,
        project: "demo",
        platform: "linux/arm64",
        state: "pending",
        created: 0,
        touched: None,
        expires: 86_400,
    }
}

/// A ready lease of `demo` on `linux/arm64`.
fn ready(n: u8) -> Lease {
    Lease {
        state: "ready",
        ..pending(n)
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
    fn created(mut self, t: i64) -> Lease {
        self.created = t;
        self
    }
    fn touched(mut self, t: i64) -> Lease {
        self.touched = Some(t);
        self
    }
    fn expires(mut self, t: i64) -> Lease {
        self.expires = t;
        self
    }

    fn record(&self) -> serde_json::Value {
        let lease_id = id(self.n);
        let mut l = serde_json::json!({
            "id": lease_id, "project": self.project, "state": self.state,
            "platform": self.platform, "profile": "agent-linux", "size": "m",
            "ttl_seconds": 86400, "created_at": at_text(self.created), "driver": "ec2",
        });
        if let Some(t) = self.touched {
            l["touched_at"] = at_text(t).into();
        }
        if self.state == "ready" || self.state == "released" {
            l["expires_at"] = at_text(self.expires).into();
        }
        if self.state == "ready" {
            l["ssh"] = serde_json::json!({
                "host_alias": format!("agentspace-{}-{}", self.project, &lease_id[..8]),
                "user": "ubuntu",
            });
        }
        if self.state == "released" {
            l["released_at"] = at_text(-60).into();
        }
        l
    }
}

fn write_leases(state: &std::path::Path, leases: &[Lease]) {
    let list: Vec<serde_json::Value> = leases.iter().map(Lease::record).collect();
    let text = serde_json::json!({"version": 0, "leases": list}).to_string();
    agentspace_state::parse(text.as_bytes()).expect("The fixture is a valid state file");
    std::fs::write(state.join("leases.json"), text).unwrap();
}

// ---------------------------------------------------------------------------------------------
// The place and the world.

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    home: PathBuf,
    state: PathBuf,
    lease_cli: PathBuf,
    operator: PathBuf,
    clock: Arc<FakeClock>,
    script: Arc<Script>,
    ending: AtomicBool,
    /// The holders the keeper tracks: each host's name and the second its holder is tracked from.
    holders: Mutex<Vec<(&'static str, i64)>>,
}

/// A throwaway home and state folder with stand-ins for the two programs beside the keeper's own,
/// no lease, and a world whose `lease get` exits 0 and says nothing.
fn world() -> World {
    let tmp = tempfile::Builder::new()
        .prefix("agentspace-keeper-unit-waiting-")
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
    let operator = bin.join("agentspace-operator.exe");
    let lease_cli = bin.join("agentspace.exe");
    std::fs::write(&operator, b"stand-in").unwrap();
    std::fs::write(&lease_cli, b"stand-in").unwrap();
    let clock = Arc::new(FakeClock {
        t: AtomicU64::new(0),
    });
    let script = Arc::new(Script {
        gets: Mutex::new(Vec::new()),
        get: Mutex::new(answer(0, "{}\n", "")),
        status: Mutex::new(report(&[])),
        calls: Mutex::new(Vec::new()),
        during_get: Mutex::new(None),
        panics: AtomicBool::new(false),
        hangs: AtomicBool::new(false),
        clock: clock.clone(),
    });
    write_leases(&state, &[]);
    World {
        _tmp: tmp,
        root,
        home,
        state,
        lease_cli,
        operator,
        clock,
        script,
        ending: AtomicBool::new(false),
        holders: Mutex::new(Vec::new()),
    }
}

impl World {
    fn setup(&self) -> IdleSetup {
        let var = |_: &str| -> Option<OsString> { None };
        IdleSetup::new(
            &var,
            &self.root,
            &self.root.join("bin").join("agentspace-keeper.exe"),
            &self.home,
            &self.state,
            &self.root.join("ssh"),
        )
    }

    fn leases(&self, leases: &[Lease]) {
        write_leases(&self.state, leases);
    }

    fn boards(&self) -> Vec<Board> {
        self.holders
            .lock()
            .unwrap()
            .iter()
            .map(|(host, from)| Board {
                host: host.to_string(),
                since: Duration::from_secs((MONO as i64 + from) as u64),
            })
            .collect()
    }

    fn holds(&self, holders: &[(&'static str, i64)]) {
        *self.holders.lock().unwrap() = holders.to_vec();
    }

    /// One look at second `t`.
    fn look(&self, look: &mut Look, t: u64) {
        self.clock.set(t);
        look.run(
            &self.setup(),
            &*self.clock,
            &*self.script,
            &self.ending,
            &|| self.boards(),
        );
    }

    /// Looks at second `t` until the log has `count` lines. On Linux a child that another test forks
    /// holds the registry's lock for an instant after it was dropped (agentspace-hosts, sys.rs), and
    /// a look tries that lock once. The keeper comes again a minute later, this test at once.
    fn look_for(&self, look: &mut Look, t: u64, count: usize) {
        for _ in 0..200 {
            self.look(look, t);
            if self.lines().len() >= count {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// A look at each of these seconds, in order.
    fn looks(&self, look: &mut Look, at: impl IntoIterator<Item = u64>) {
        for t in at {
            self.look(look, t);
        }
    }

    fn status(&self, a: Answer) {
        *self.script.status.lock().unwrap() = a;
    }

    fn get(&self, a: Answer) {
        *self.script.get.lock().unwrap() = a;
    }

    fn during_get(&self, f: impl Fn() + Send + 'static) {
        *self.script.during_get.lock().unwrap() = Some(Box::new(f));
    }

    fn calls(&self) -> Vec<Call> {
        self.script.calls.lock().unwrap().clone()
    }

    /// The IDs given to `lease get`, in order.
    fn got(&self) -> Vec<String> {
        self.calls()
            .iter()
            .filter(|c| c.is_get())
            .map(|c| c.args[2].clone())
            .collect()
    }

    /// The seconds `status -All` was asked at, in order.
    fn asked(&self) -> Vec<u64> {
        self.calls()
            .iter()
            .filter(|c| c.is_status())
            .map(|c| c.t)
            .collect()
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.state.join(ATTENTION_LOG)).unwrap_or_default()
    }

    fn lines(&self) -> Vec<String> {
        self.log().lines().map(str::to_string).collect()
    }

    fn idle_log(&self) -> String {
        std::fs::read_to_string(self.state.join("idle.log")).unwrap_or_default()
    }
}

/// One line of `attention.log` at second `t`, without its LF, for the lease `n` of `demo`.
fn line(t: i64, word_and_edge: &str, n: u8, host: &str, reason: &str) -> String {
    let project = host.split('.').next().unwrap();
    format!(
        "{} {word_and_edge} lease={} project={project} host={host} reason={reason}",
        at_text(t),
        id(n)
    )
}

/// The seconds of a look a minute, from `from` to `to`.
fn minutes(from: u64, to: u64) -> impl Iterator<Item = u64> {
    (from..=to).step_by(60)
}

// ---------------------------------------------------------------------------------------------
// The pinned names.

#[test]
fn the_times_are_the_pinned_ones() {
    assert_eq!(TRY_EVERY, Duration::from_secs(60));
    assert_eq!(GET_BOUND, Duration::from_secs(60));
    assert_eq!(BOARD_HELD, Duration::from_secs(240));
    assert_eq!(BOARD_ASK_EVERY, Duration::from_secs(300));
}

// ---------------------------------------------------------------------------------------------
// The calls of `lease get`.

#[test]
fn a_pending_lease_is_asked_for_with_three_arguments() {
    let w = world();
    w.leases(&[pending(1).created(-60)]);
    w.look(&mut Look::new(), 0);
    let calls = w.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    let c = &calls[0];
    assert_eq!(c.args, vec!["lease".to_string(), "get".to_string(), id(1)]);
    assert_eq!(c.program, w.lease_cli);
    assert_eq!(c.cwd, w.home);
    assert_eq!(c.bound, Duration::from_secs(60));
    assert_eq!(c.env, 0, "No variable of its own");
    assert!(c.may_be_cut, "The keeper's end may cut it short");
}

/// In the file's order, once a look each, and no other lease whatever its state.
#[test]
fn only_pending_leases_are_asked_for_in_the_files_order() {
    let w = world();
    w.leases(&[
        pending(3),
        ready(4),
        pending(5).state("released"),
        pending(1).on("other"),
        // Old enough that its proof is stale: it is asked for all the same.
        pending(2).created(-7200),
    ]);
    let mut look = Look::new();
    w.look(&mut look, 0);
    assert_eq!(w.got(), vec![id(3), id(1), id(2)]);
    w.look(&mut look, 60);
    assert_eq!(w.got(), vec![id(3), id(1), id(2), id(3), id(1), id(2)]);
}

/// The file is read again before each call, so a lease that ended since the look began is not asked
/// for.
#[test]
fn a_lease_that_ended_between_two_gets_is_never_asked_for() {
    let w = world();
    w.leases(&[pending(1), pending(2), pending(3)]);
    let state = w.state.clone();
    w.during_get(move || {
        write_leases(
            &state,
            &[pending(1), pending(2).state("released"), pending(3)],
        );
    });
    w.look(&mut Look::new(), 0);
    assert_eq!(w.got(), vec![id(1), id(3)]);
}

#[test]
fn a_lease_that_ended_between_two_looks_is_not_asked_for_again() {
    let w = world();
    w.leases(&[pending(1)]);
    let mut look = Look::new();
    w.look(&mut look, 0);
    w.leases(&[pending(1).state("released")]);
    w.looks(&mut look, [60, 120]);
    assert_eq!(w.got(), vec![id(1)]);
}

/// A lease that waits writes nothing on itself and is no proof of life.
#[test]
fn a_look_changes_no_lease_and_writes_only_its_log() {
    let w = world();
    w.leases(&[pending(1).created(-1000), ready(2)]);
    w.status(runs("demo"));
    let before = std::fs::read(w.state.join("leases.json")).unwrap();
    w.looks(&mut Look::new(), minutes(0, 960));
    assert_eq!(std::fs::read(w.state.join("leases.json")).unwrap(), before);
    let mut names: Vec<String> = std::fs::read_dir(&w.state)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, vec!["attention.log", "leases.json"]);
}

// ---------------------------------------------------------------------------------------------
// `waiting`.

/// 900 seconds from `created_at`, not 899, and not 840.
// Plant: kw4-waiting-at-14-minutes.
#[test]
fn a_lease_that_has_waited_900_seconds_is_said() {
    let w = world();
    w.leases(&[pending(1)]);
    let mut look = Look::new();
    w.looks(&mut look, [0, 840, 899]);
    assert_eq!(w.log(), "");
    w.look(&mut look, 900);
    assert_eq!(
        w.log(),
        format!("{}\n", line(900, "waiting begun", 1, "demo", NO_REASON))
    );
}

/// The age is the lease's own, from its creation: a touch a minute ago changes nothing, and a
/// keeper that has only just started says an old lease at its first look.
#[test]
fn the_wait_is_measured_from_the_leases_creation() {
    let w = world();
    w.leases(&[
        pending(1).created(-1200).touched(-60),
        pending(2).created(-600),
    ]);
    w.look(&mut Look::new(), 0);
    assert_eq!(
        w.lines(),
        vec![line(0, "waiting begun", 1, "demo", NO_REASON)]
    );
}

// Plant: kw2-said-again.
#[test]
fn a_waiting_lease_is_said_once_however_many_looks_follow() {
    let w = world();
    w.leases(&[pending(1).created(-900)]);
    let mut look = Look::new();
    w.look(&mut look, 0);
    w.get(answer(
        0,
        "",
        "agentspace lease get: warning: Another reason now.\n",
    ));
    w.looks(&mut look, minutes(60, 600));
    assert_eq!(
        w.lines(),
        vec![line(0, "waiting begun", 1, "demo", NO_REASON)]
    );
}

#[test]
fn two_waiting_leases_of_one_host_are_each_said() {
    let w = world();
    w.leases(&[pending(1).created(-900), pending(2).created(-900)]);
    w.look(&mut Look::new(), 0);
    assert_eq!(
        w.lines(),
        vec![
            line(0, "waiting begun", 1, "demo", NO_REASON),
            line(0, "waiting begun", 2, "demo", NO_REASON),
        ]
    );
}

/// The reason is what this look's `lease get` said.
#[test]
fn the_reason_is_the_gets_warning_or_what_became_of_it() {
    let warned = "agentspace lease get: warning: An older one.\n\
                  agentspace lease get: warning: The lease's host is not ready: a made-up cause.\r\n\
                  agentspace lease get: another line.\r\n";
    let cases: Vec<(Answer, &str)> = vec![
        (
            answer(
                0,
                "{}\n",
                "agentspace lease get: warning: The lease's host is not ready: could not bring back its boot disk (boot-disk).\n",
            ),
            "The lease's host is not ready: could not bring back its boot disk (boot-disk).",
        ),
        (
            answer(0, "{}\n", warned),
            "The lease's host is not ready: a made-up cause.",
        ),
        (answer(0, "{}\n", ""), NO_REASON),
        (
            answer(0, "x: warning: On stdout.\n", "no word\n"),
            NO_REASON,
        ),
        (
            answer(1, "", "agentspace: It failed.\n"),
            "lease get exited 1.",
        ),
        (answer(3, "", ""), "lease get exited 3."),
        (
            answer(1, "", "agentspace lease get: warning: Said all the same.\n"),
            "Said all the same.",
        ),
        (
            Err(IdleRunError::CannotStart("Windows error 5.".to_string())),
            "lease get could not be started: Windows error 5.",
        ),
        (
            Err(IdleRunError::PastBound),
            "lease get did not end within 60 seconds.",
        ),
    ];
    for (got, reason) in cases {
        let w = world();
        w.leases(&[pending(1).created(-900)]);
        w.get(got);
        w.look(&mut Look::new(), 0);
        assert_eq!(w.lines(), vec![line(0, "waiting begun", 1, "demo", reason)]);
    }
}

#[test]
fn a_lease_program_that_is_not_there_is_the_reason() {
    let w = world();
    w.leases(&[pending(1).created(-900)]);
    std::fs::remove_file(&w.lease_cli).unwrap();
    w.look(&mut Look::new(), 0);
    assert!(w.calls().is_empty());
    assert_eq!(
        w.lines(),
        vec![line(
            0,
            "waiting begun",
            1,
            "demo",
            "The lease program is not installed beside this program."
        )]
    );
}

// Plant: kw8-no-over.
#[test]
fn a_waiting_lease_that_is_ready_or_has_ended_is_over() {
    let cases = [
        (Some(ready(1).created(-900)), READY),
        (Some(pending(1).created(-900).state("released")), ENDED),
        (None, ENDED),
        (Some(ready(1).created(-900).expires(-1)), ENDED),
    ];
    for (after, reason) in cases {
        let w = world();
        w.leases(&[pending(1).created(-900)]);
        let mut look = Look::new();
        w.look(&mut look, 0);
        match &after {
            Some(l) => w.leases(std::slice::from_ref(l)),
            None => w.leases(&[]),
        }
        w.looks(&mut look, [60, 120]);
        assert_eq!(
            w.lines(),
            vec![
                line(0, "waiting begun", 1, "demo", NO_REASON),
                line(60, "waiting over", 1, "demo", reason),
            ]
        );
    }
}

/// The file is read once more after the calls, so a lease that became ready while it was asked for
/// is not said to wait.
#[test]
fn a_lease_that_became_ready_during_its_get_is_not_said_to_wait() {
    let w = world();
    w.leases(&[pending(1).created(-900)]);
    let state = w.state.clone();
    w.during_get(move || write_leases(&state, &[ready(1).created(-900)]));
    w.look(&mut Look::new(), 0);
    assert_eq!(w.got(), vec![id(1)]);
    assert_eq!(w.log(), "");
}

#[test]
fn a_short_wait_that_ends_is_never_said() {
    let w = world();
    w.leases(&[pending(1)]);
    let mut look = Look::new();
    w.looks(&mut look, minutes(0, 600));
    w.leases(&[ready(1)]);
    w.holds(&[("demo", 0)]);
    w.looks(&mut look, minutes(660, 1200));
    assert_eq!(w.log(), "");
}

// Plant: kw3-restart-forgets.
#[test]
fn a_keeper_started_again_says_nothing_twice_and_still_says_over() {
    let w = world();
    w.leases(&[pending(1).created(-900)]);
    w.look(&mut Look::new(), 0);
    let mut look = Look::new();
    w.looks(&mut look, [60, 120]);
    assert_eq!(
        w.lines(),
        vec![line(0, "waiting begun", 1, "demo", NO_REASON)]
    );
    // And a third, whose first look finds the lease ready.
    w.leases(&[ready(1).created(-900)]);
    w.look(&mut Look::new(), 180);
    assert_eq!(
        w.lines()[1..],
        [line(180, "waiting over", 1, "demo", READY)]
    );
}

#[test]
fn a_line_that_could_not_be_written_is_written_at_the_next_look() {
    let w = world();
    w.leases(&[pending(1).created(-900)]);
    let file = w.state.join(ATTENTION_LOG);
    std::fs::write(&file, "").unwrap();
    let mut permissions = std::fs::metadata(&file).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&file, permissions.clone()).unwrap();
    assert!(
        std::fs::OpenOptions::new()
            .append(true)
            .open(&file)
            .is_err(),
        "The fixture makes the log one that cannot be written (not so for root)"
    );
    let mut look = Look::new();
    w.look(&mut look, 0);
    assert_eq!(w.log(), "");
    #[expect(
        clippy::permissions_set_readonly_false,
        reason = "The file is one of this test's own, in a throwaway folder that goes with it"
    )]
    permissions.set_readonly(false);
    std::fs::set_permissions(&file, permissions).unwrap();
    w.look(&mut look, 60);
    assert_eq!(
        w.lines(),
        vec![line(60, "waiting begun", 1, "demo", NO_REASON)]
    );
}

#[test]
fn a_log_that_cannot_be_read_says_nothing_and_stops_no_call() {
    let w = world();
    w.leases(&[pending(1).created(-900)]);
    let file = w.state.join(ATTENTION_LOG);
    std::fs::create_dir(&file).unwrap();
    let mut look = Look::new();
    w.looks(&mut look, [0, 60]);
    assert_eq!(w.got(), vec![id(1), id(1)]);
    std::fs::remove_dir(&file).unwrap();
    w.look(&mut look, 120);
    assert_eq!(
        w.lines(),
        vec![line(120, "waiting begun", 1, "demo", NO_REASON)]
    );
}

#[test]
fn a_torn_last_line_stays_and_the_next_line_is_whole() {
    let w = world();
    w.leases(&[pending(1).created(-900)]);
    let torn = "2026-12-01T11:00:00Z waiting beg";
    std::fs::write(w.state.join(ATTENTION_LOG), torn).unwrap();
    w.looks(&mut Look::new(), [0, 60]);
    assert_eq!(
        w.log(),
        format!(
            "{torn}\n{}\n",
            line(0, "waiting begun", 1, "demo", NO_REASON)
        )
    );
}

#[test]
fn leases_that_cannot_be_read_change_nothing() {
    let w = world();
    w.leases(&[pending(1).created(-900)]);
    let mut look = Look::new();
    w.look(&mut look, 0);
    std::fs::write(w.state.join("leases.json"), "{not json").unwrap();
    w.looks(&mut look, [60, 120]);
    assert_eq!(w.got(), vec![id(1)]);
    assert_eq!(w.lines().len(), 1, "No over for a file that cannot be read");
    w.leases(&[pending(1).created(-900)]);
    w.look(&mut look, 180);
    assert_eq!(w.lines().len(), 1);
}

#[test]
fn a_get_cut_short_by_the_keepers_end_is_the_last_thing_done() {
    let w = world();
    w.leases(&[pending(1).created(-900), pending(2).created(-900), ready(3)]);
    w.get(Err(IdleRunError::Ended));
    w.look(&mut Look::new(), 0);
    assert_eq!(w.got(), vec![id(1)]);
    assert!(w.asked().is_empty());
    assert_eq!(w.log(), "");
}

// ---------------------------------------------------------------------------------------------
// `no-board`.

/// The host's running is asked for from the fifth minute, and said at the fifteenth.
#[test]
fn a_running_host_with_no_board_for_900_seconds_is_said() {
    let w = world();
    w.leases(&[ready(1)]);
    w.status(runs("demo"));
    let mut look = Look::new();
    w.looks(&mut look, [0, 60, 120, 180, 240, 299]);
    assert!(w.calls().is_empty(), "Nothing is asked before 300 seconds");
    w.looks(&mut look, [300, 600]);
    assert_eq!(w.asked(), vec![300, 600]);
    assert_eq!(w.log(), "");
    w.look(&mut look, 900);
    assert_eq!(
        w.log(),
        format!("{}\n", line(900, "no-board begun", 1, "demo", NO_BOARD))
    );
    let status = w.calls().into_iter().next().unwrap();
    assert_eq!(status.args, vec!["status", "-All"]);
    assert_eq!(status.program, w.operator);
    assert_eq!(status.cwd, w.home);
    assert_eq!(status.bound, STATUS_ALL_BOUND);
    assert_eq!(status.env, 0);
    assert!(status.may_be_cut);
}

#[test]
fn an_answer_at_899_seconds_says_nothing() {
    let w = world();
    w.leases(&[ready(1)]);
    w.status(runs("demo"));
    let mut look = Look::new();
    w.looks(&mut look, [0, 599, 899]);
    assert_eq!(w.asked(), vec![599, 899]);
    assert_eq!(w.log(), "");
}

/// A holder tracked for 240 seconds is not yet a connection; one tracked longer is.
#[test]
fn a_holder_is_a_board_connection_only_past_240_seconds() {
    // Each look finds a holder exactly 240 seconds old, as one that is started over and over.
    let w = world();
    w.leases(&[ready(1)]);
    w.status(runs("demo"));
    let mut look = Look::new();
    for t in minutes(0, 900) {
        w.holds(&[("demo", t as i64 - 240)]);
        w.look(&mut look, t);
    }
    assert_eq!(
        w.lines(),
        vec![line(900, "no-board begun", 1, "demo", NO_BOARD)]
    );

    let w = world();
    w.leases(&[ready(1)]);
    w.status(runs("demo"));
    let mut look = Look::new();
    for t in minutes(0, 1200) {
        w.holds(&[("demo", t as i64 - 241)]);
        w.look(&mut look, t);
    }
    assert!(
        w.calls().is_empty(),
        "A connected host is never asked about"
    );
    assert_eq!(w.log(), "");
}

#[test]
fn another_hosts_board_is_not_this_hosts() {
    let w = world();
    w.leases(&[ready(1)]);
    w.status(runs("demo"));
    w.holds(&[("other", -1000), ("demo.linux-amd64", -1000)]);
    w.looks(&mut Look::new(), minutes(0, 900));
    assert_eq!(
        w.lines(),
        vec![line(900, "no-board begun", 1, "demo", NO_BOARD)]
    );
}

/// One `status -All` for every host, at most one in 300 seconds.
#[test]
fn one_status_serves_every_host_and_comes_at_most_every_300_seconds() {
    let w = world();
    w.leases(&[ready(1), ready(2).on("other")]);
    w.status(report(&[
        ("demo", None, "running"),
        ("other", None, "running"),
    ]));
    w.looks(&mut Look::new(), minutes(0, 960));
    assert_eq!(w.asked(), vec![300, 600, 900]);
    assert_eq!(
        w.lines(),
        vec![
            line(900, "no-board begun", 1, "demo", NO_BOARD),
            line(900, "no-board begun", 2, "other", NO_BOARD),
        ]
    );
}

#[test]
fn a_host_is_named_by_its_first_ready_lease() {
    let w = world();
    w.leases(&[
        pending(1),
        ready(2).platform("linux/amd64"),
        ready(3).platform("linux/amd64"),
    ]);
    w.status(report(&[(
        "demo.linux-amd64",
        Some("linux/amd64"),
        "running",
    )]));
    w.looks(&mut Look::new(), minutes(0, 900));
    let said: Vec<String> = w
        .lines()
        .into_iter()
        .filter(|l| l.contains(" no-board "))
        .collect();
    assert_eq!(
        said,
        vec![line(900, "no-board begun", 2, "demo.linux-amd64", NO_BOARD)]
    );
}

#[test]
fn a_host_with_no_live_ready_lease_is_not_asked_about() {
    let w = world();
    w.leases(&[pending(1), ready(2).expires(-1), ready(3).state("released")]);
    w.status(runs("demo"));
    w.looks(&mut Look::new(), minutes(0, 840));
    assert!(w.asked().is_empty());
}

// Plant: kw9-stopped-host-said.
#[test]
fn a_stopped_host_is_never_said_to_have_no_board() {
    for state in ["stopped", "stopping", "pending"] {
        let w = world();
        w.leases(&[ready(1)]);
        w.status(report(&[("demo", None, state)]));
        w.looks(&mut Look::new(), minutes(0, 1800));
        assert_eq!(w.log(), "", "{state}");
    }
}

/// The 900 seconds count from the last answer that the host did not run.
#[test]
fn a_host_that_starts_and_gets_no_board_is_said_900_seconds_later() {
    let w = world();
    w.leases(&[ready(1)]);
    w.status(report(&[("demo", None, "stopped")]));
    let mut look = Look::new();
    w.looks(&mut look, [0, 300]);
    w.status(runs("demo"));
    w.looks(&mut look, [600, 900, 1199]);
    assert_eq!(w.log(), "");
    // The last ask was at 900, so the next that may come is at 1200, 900 seconds after 300.
    w.look(&mut look, 1200);
    assert_eq!(
        w.lines(),
        vec![line(1200, "no-board begun", 1, "demo", NO_BOARD)]
    );
    w.holds(&[("demo", 1200)]);
    w.looks(&mut look, [1260, 1440]);
    assert_eq!(w.lines().len(), 1, "A holder of 240 seconds is not yet one");
    w.looks(&mut look, [1441, 1500]);
    assert_eq!(
        w.lines()[1..],
        [line(1441, "no-board over", 1, "demo", CONNECTED)]
    );
}

#[test]
fn a_connection_starts_the_count_again() {
    let w = world();
    w.leases(&[ready(1)]);
    w.status(runs("demo"));
    let mut look = Look::new();
    w.looks(&mut look, minutes(0, 600));
    w.holds(&[("demo", 400)]);
    w.look(&mut look, 660);
    w.holds(&[]);
    w.looks(&mut look, minutes(720, 1560));
    assert_eq!(w.log(), "");
    w.look(&mut look, 1620);
    assert_eq!(
        w.lines(),
        vec![line(1620, "no-board begun", 1, "demo", NO_BOARD)]
    );
}

/// A host's count goes with its last ready lease: a lease made hours later starts it again.
#[test]
fn a_new_lease_after_none_starts_the_count_again() {
    let w = world();
    w.leases(&[ready(1)]);
    w.status(runs("demo"));
    let mut look = Look::new();
    w.looks(&mut look, [0, 240]);
    w.leases(&[ready(1).state("released")]);
    w.look(&mut look, 300);
    w.leases(&[ready(2)]);
    w.looks(&mut look, [7200, 7440]);
    assert!(w.asked().is_empty());
    assert_eq!(w.log(), "");
}

// Plant: kw8-no-over.
#[test]
fn a_no_board_is_over_when_the_host_stops_or_leaves_the_report_or_its_lease_ends() {
    for (status, reason) in [
        (report(&[("demo", None, "stopped")]), NOT_RUNNING),
        (report(&[("demo", None, "stopping")]), NOT_RUNNING),
        (report(&[("other", None, "running")]), NOT_RUNNING),
    ] {
        let w = world();
        w.leases(&[ready(1)]);
        w.status(runs("demo"));
        let mut look = Look::new();
        w.looks(&mut look, minutes(0, 900));
        w.status(status);
        w.looks(&mut look, [1200, 1260]);
        assert_eq!(
            w.lines()[1..],
            [line(1200, "no-board over", 1, "demo", reason)]
        );
    }
    for after in [ready(1).expires(950), ready(1).state("released")] {
        let w = world();
        w.leases(&[ready(1)]);
        w.status(runs("demo"));
        let mut look = Look::new();
        w.looks(&mut look, minutes(0, 900));
        w.leases(&[after]);
        w.looks(&mut look, [960, 1020]);
        assert_eq!(
            w.lines()[1..],
            [line(960, "no-board over", 1, "demo", NO_READY)]
        );
    }
}

/// A `status -All` that gave no report counts for "at most one in 300 seconds" all the same.
#[test]
fn a_failed_status_is_not_asked_again_at_once() {
    let w = world();
    w.leases(&[ready(1)]);
    w.status(answer(2, "", ""));
    w.looks(&mut Look::new(), minutes(0, 960));
    assert_eq!(w.asked(), vec![300, 600, 900]);
    assert_eq!(w.log(), "");
}

/// A host whose part of the report has no `State` line is one whose call failed: no answer of it
/// (pin-changes 1), so a count goes on and an open line stays open.
#[test]
fn a_host_with_no_state_line_changes_nothing() {
    let no_state = answer(
        1,
        "",
        "Host      demo (agentspace-host-x), ready\nagentspace: A made-up failure.\n",
    );
    let w = world();
    w.leases(&[ready(1)]);
    w.status(runs("demo"));
    let mut look = Look::new();
    w.looks(&mut look, [0, 300]);
    w.status(no_state.clone());
    w.look(&mut look, 600);
    w.status(runs("demo"));
    w.look(&mut look, 900);
    w.status(no_state);
    w.look(&mut look, 1200);
    assert_eq!(w.asked(), vec![300, 600, 900, 1200]);
    assert_eq!(
        w.lines(),
        vec![line(900, "no-board begun", 1, "demo", NO_BOARD)]
    );
}

/// A `status -All` that gives no report changes nothing: no line, and the count goes on.
#[test]
fn a_status_that_fails_changes_nothing() {
    let sign_in = format!("Host      demo (agentspace-host-x), ready\n{SIGN_IN_MESSAGE}\n");
    let fails: Vec<Answer> = vec![
        answer(2, "", "Host      demo (x), ready\nState     stopped\n"),
        answer(1, "", &sign_in),
        answer(1, "", "agentspace: It failed.\n"),
        Err(IdleRunError::PastBound),
    ];
    for failed in fails {
        let w = world();
        w.leases(&[ready(1)]);
        w.status(runs("demo"));
        let mut look = Look::new();
        w.looks(&mut look, [0, 300]);
        w.status(failed.clone());
        w.look(&mut look, 600);
        w.status(runs("demo"));
        w.look(&mut look, 900);
        assert_eq!(
            w.lines(),
            vec![line(900, "no-board begun", 1, "demo", NO_BOARD)]
        );
        // And an open one stays open.
        w.status(failed);
        w.look(&mut look, 1200);
        assert_eq!(w.lines().len(), 1);
    }
}

#[test]
fn a_no_board_is_not_said_again_by_a_keeper_started_again() {
    let w = world();
    w.leases(&[ready(1)]);
    w.status(runs("demo"));
    w.looks(&mut Look::new(), minutes(0, 900));
    let mut look = Look::new();
    w.looks(&mut look, minutes(960, 2400));
    assert_eq!(
        w.lines(),
        vec![line(900, "no-board begun", 1, "demo", NO_BOARD)]
    );
    w.holds(&[("demo", 2400)]);
    w.look(&mut Look::new(), 2700);
    assert_eq!(
        w.lines()[1..],
        [line(2700, "no-board over", 1, "demo", CONNECTED)]
    );
}

#[test]
fn a_keeper_that_is_ending_starts_no_program() {
    let w = world();
    w.leases(&[pending(1), ready(2)]);
    w.ending.store(true, Ordering::SeqCst);
    w.looks(&mut Look::new(), [0, 300, 600, 900]);
    assert!(w.calls().is_empty());
    assert_eq!(w.log(), "");
}

#[test]
fn a_look_writes_nothing_to_the_checks_log() {
    let w = world();
    w.leases(&[pending(1).created(-900), ready(2)]);
    w.status(answer(2, "", ""));
    w.get(answer(1, "", ""));
    w.looks(&mut Look::new(), minutes(0, 600));
    assert_eq!(w.idle_log(), "");
}

// ---------------------------------------------------------------------------------------------
// The thread.

mod thread {
    use super::*;
    use crate::waiting::{ThreadWaitingChecks, WaitingChecks};

    fn checks(w: &World) -> ThreadWaitingChecks {
        ThreadWaitingChecks::new(w.script.clone(), w.clock.clone())
    }

    /// Waits until `n` calls have been made.
    fn wait_for(w: &World, n: usize) {
        let until = Instant::now() + LIMIT;
        while w.calls().len() < n {
            assert!(
                Instant::now() < until,
                "Only {} of {n} calls were made",
                w.calls().len()
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Long enough, in real time, for a thread that was going to make a call to have made it.
    fn settle() {
        std::thread::sleep(Duration::from_millis(1500));
    }

    #[test]
    fn a_look_comes_once_a_minute_of_the_clock() {
        let w = world();
        w.leases(&[pending(1)]);
        let checks = checks(&w);
        checks.start(&w.setup(), &[]);
        wait_for(&w, 1);
        // The clock stands: however often the keeper calls, there is one look and one thread.
        for _ in 0..5 {
            checks.start(&w.setup(), &[]);
        }
        settle();
        assert_eq!(w.calls().len(), 1);
        w.clock.set(59);
        settle();
        assert_eq!(w.calls().len(), 1, "A look before its minute");
        w.clock.set(60);
        wait_for(&w, 2);
        settle();
        assert_eq!(w.calls().len(), 2);
        w.clock.set(120);
        wait_for(&w, 3);
        checks.end();
        let at: Vec<u64> = w.calls().iter().map(|c| c.t).collect();
        assert_eq!(at, vec![0, 60, 120]);
    }

    /// The minute runs from the beginning of a look, so one that took longer is followed at once.
    #[test]
    fn a_look_that_took_over_a_minute_is_followed_at_once() {
        let w = world();
        w.leases(&[pending(1)]);
        let clock = w.clock.clone();
        w.during_get(move || clock.pass(90));
        let checks = checks(&w);
        checks.start(&w.setup(), &[]);
        wait_for(&w, 2);
        settle();
        checks.end();
        let at: Vec<u64> = w.calls().iter().map(|c| c.t).collect();
        assert_eq!(at, vec![0, 90]);
    }

    /// `start` waits for no program; `end` ends the one under way at once, starts no other, and
    /// nothing starts after it.
    // Plant: kw1-look-on-the-loop.
    #[test]
    fn a_hanging_call_holds_no_start_and_the_end_ends_it() {
        let w = world();
        w.leases(&[pending(1), pending(2)]);
        w.script.hangs.store(true, Ordering::SeqCst);
        let checks = checks(&w);
        let began = Instant::now();
        checks.start(&w.setup(), &[]);
        checks.start(&w.setup(), &[]);
        assert!(began.elapsed() < LIMIT / 2, "start waited for the call");
        wait_for(&w, 1);
        let began = Instant::now();
        checks.end();
        assert!(began.elapsed() < LIMIT / 2, "end waited for the bound");
        assert_eq!(w.calls().len(), 1, "No further program is started");
        w.script.hangs.store(false, Ordering::SeqCst);
        checks.start(&w.setup(), &[]);
        w.clock.pass(3600);
        settle();
        assert_eq!(w.calls().len(), 1, "Nothing is started once ended");
        assert_eq!(w.log(), "");
        assert_eq!(w.idle_log(), "");
    }

    #[test]
    fn an_end_between_two_looks_does_not_wait_out_the_minute() {
        let w = world();
        w.leases(&[pending(1)]);
        let checks = checks(&w);
        checks.start(&w.setup(), &[]);
        wait_for(&w, 1);
        settle();
        let began = Instant::now();
        checks.end();
        assert!(began.elapsed() < LIMIT / 2, "end waited for the next look");
        w.clock.pass(3600);
        settle();
        assert_eq!(w.calls().len(), 1);
    }

    #[test]
    fn an_end_with_no_thread_returns_and_nothing_starts_after_it() {
        let w = world();
        w.leases(&[pending(1)]);
        let checks = checks(&w);
        checks.end();
        checks.start(&w.setup(), &[]);
        settle();
        assert!(w.calls().is_empty());
    }

    /// A panic in a look is one line in idle.log, and the next look comes.
    #[test]
    fn a_panic_is_one_line_and_the_next_look_comes() {
        let w = world();
        w.leases(&[pending(1)]);
        w.script.panics.store(true, Ordering::SeqCst);
        let checks = checks(&w);
        checks.start(&w.setup(), &[]);
        wait_for(&w, 1);
        let until = Instant::now() + LIMIT;
        while !w.idle_log().ends_with('\n') {
            assert!(Instant::now() < until, "No line was written");
            std::thread::sleep(Duration::from_millis(2));
        }
        w.clock.set(60);
        checks.start(&w.setup(), &[]);
        wait_for(&w, 2);
        checks.end();
        let log = w.idle_log();
        assert_eq!(log.lines().count(), 1, "{log}");
        assert_eq!(
            log.split_once(' ').unwrap().1,
            "idle failed step=waiting reason=The look at the waiting leases stopped on an error: \
             Boom in a look.\n"
        );
    }

    /// One line for a whole run of failures to start the thread, and the next call starts it.
    #[test]
    fn a_thread_that_cannot_be_started_is_one_line_and_is_tried_again() {
        let w = world();
        w.leases(&[pending(1)]);
        let checks = checks(&w);
        let error = std::io::Error::from_raw_os_error(8);
        checks.not_started(&w.setup(), &error);
        checks.not_started(&w.setup(), &error);
        let log = w.idle_log();
        assert_eq!(log.lines().count(), 1, "{log}");
        assert_eq!(
            log.split_once(' ').unwrap().1,
            "idle failed step=waiting reason=The look at the waiting leases could not be started: \
             Windows error 8.\n"
        );
        checks.start(&w.setup(), &[]);
        wait_for(&w, 1);
        checks.end();
    }

    /// The holders each `start` names are what the look judges the boards by.
    #[test]
    fn the_looks_see_the_holders_the_keeper_names() {
        let w = world();
        w.leases(&[ready(1)]);
        w.status(runs("demo"));
        let held = vec![Board {
            host: "demo".to_string(),
            since: Duration::from_secs(MONO - 500),
        }];
        let checks = checks(&w);
        checks.start(&w.setup(), &held);
        // No call shows a look of a connected host, so each step gets its real time.
        for t in [60, 120, 180, 240, 300, 360, 420] {
            settle();
            w.clock.set(t);
        }
        settle();
        assert!(
            w.calls().is_empty(),
            "A connected host is never asked about"
        );
        checks.start(&w.setup(), &[]);
        for t in [480, 540, 600, 660, 720, 780, 840] {
            w.clock.set(t);
            settle();
        }
        wait_for(&w, 1);
        checks.end();
        assert!(w.calls().iter().all(Call::is_status));
        assert!(w.asked()[0] >= 780, "{:?}", w.asked());
    }
}

include!("named_host_waiting_tests.rs");

#[test]
fn limit_questions_survive_restarts_and_a_failed_acknowledgement() {
    use agentspace_hosts::{ProjectLimits, lock, note_limit};
    let w = world();
    let mut limits = ProjectLimits::defaults();
    let request = |bounds: &ProjectLimits| {
        let _held = lock(&w.home).unwrap();
        note_limit(&w.state, "demo", bounds, "most_hosts", "9", "8").unwrap();
    };
    request(&limits);
    request(&limits);
    let queue = w.state.join("limit-requests.json");
    let unacknowledged = std::fs::read(&queue).unwrap();
    w.look_for(&mut Look::new(), 0, 1);
    let first = format!(
        "{} limit project=demo request=1 most_hosts asked=9 limit=8",
        at_text(0)
    );
    assert_eq!(w.lines(), std::slice::from_ref(&first));
    std::fs::write(&queue, unacknowledged).unwrap();
    w.look(&mut Look::new(), 60);
    request(&limits);
    w.look(&mut Look::new(), 120);
    assert_eq!(w.lines(), std::slice::from_ref(&first));
    limits.most_copies += 1;
    request(&limits);
    w.look_for(&mut Look::new(), 180, 2);
    let second = format!(
        "{} limit project=demo request=2 most_hosts asked=9 limit=8",
        at_text(180)
    );
    assert_eq!(w.lines(), [first, second]);
}

#[test]
fn limits_wait_for_the_lock_and_a_writable_log_and_ignore_a_torn_line() {
    use agentspace_hosts::{ProjectLimits, lock, note_limit};
    let w = world();
    let held = lock(&w.home).unwrap();
    note_limit(
        &w.state,
        "demo",
        &ProjectLimits::defaults(),
        "gpus",
        "l40s",
        "l4",
    )
    .unwrap();
    let mut look = Look::new();
    w.look(&mut look, 0);
    assert!(w.lines().is_empty());
    drop(held);
    let path = w.state.join(ATTENTION_LOG);
    std::fs::create_dir(&path).unwrap();
    w.look(&mut look, 60);
    std::fs::remove_dir(&path).unwrap();
    let question = "limit project=demo request=1 gpus asked=l40s limit=l4";
    std::fs::write(&path, format!("{} {question}", at_text(60))).unwrap();
    w.look_for(&mut look, 120, 2);
    assert_eq!(
        w.lines(),
        [
            format!("{} {question}", at_text(60)),
            format!("{} {question}", at_text(120))
        ]
    );
}

#[test]
fn damaged_questions_do_not_supply_log_lines() {
    let w = world();
    std::fs::write(
        w.state.join("limit-requests.json"),
        r#"{"demo":{"pending":[{"number":1,"question":"gpus asked=l4 limit=l4\nsecond"}]}}"#,
    )
    .unwrap();
    w.look(&mut Look::new(), 0);
    assert!(w.lines().is_empty());
    assert!(w.idle_log().contains("limit questions"));
}
