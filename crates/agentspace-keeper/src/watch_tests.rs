//! The keeper's loop, walked on a fake clock and fakes for every trait (docs/keeper.md,
//! Watching). The implementer's own tests; the test author's are `tests/spec_watch*.rs`.

use crate::idle::{IdleCall, IdleRun, IdleRunError, IdleRunner};
use crate::{
    Deps, Env, GuardLockTry, GuardStarter, Records, ThreadSignInChecks, ThreadWaitingChecks, run,
};
use agentspace_keeper_api::{
    Clock, HolderRecord, Locks, Matcher, ProcessInfo, Processes, Query, StartRequest, Started,
    Starter, Stopped, Taken,
};
use agentspace_keeper_files::HolderMatcher;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

const BASE_SECS: i64 = 1_795_000_000;
const LEASE: &str = "0a0a0a0a-1111-4222-a333-444455556666";
const ALPHA_LEASE: &str = "0b0b0b0b-1111-4222-a333-444455556666";
const PENDING_LEASE: &str = "0c0c0c0c-1111-4222-a333-444455556666";
const ALPHA_ALIAS: &str = "agentspace-alpha-0b0b0b0b";
const ALIAS: &str = "agentspace-swimcoach-0a0a0a0a";

struct FakeClock {
    mono: Cell<Duration>,
    ms: Cell<i64>,
    sleeps: RefCell<Vec<u64>>,
    /// The run's state folder, which `watch` sets.
    state: RefCell<PathBuf>,
    /// What happens to files of the state folder, each at a second of the keeper's clock: 0 is before
    /// its first pass, and a later one takes place at the end of the sleep that reaches it.
    events: RefCell<Vec<(u64, Event)>>,
}

/// What a test does to a file of the state folder, given by its name there.
#[derive(Clone, Debug)]
enum Event {
    Append(&'static str, Vec<u8>),
    Replace(&'static str, Vec<u8>),
    /// A folder in place of the file.
    Folder(&'static str),
}

impl FakeClock {
    /// Does what is due by now, in the order it was given.
    fn do_due(&self) {
        let second = self.mono.get().as_secs() - 1000;
        let state = self.state.borrow();
        self.events.borrow_mut().retain(|(at, event)| {
            if *at > second {
                return true;
            }
            match event {
                Event::Append(name, bytes) => append(&state.join(name), bytes),
                Event::Replace(name, bytes) => {
                    let path = state.join(name);
                    if path.is_dir() {
                        std::fs::remove_dir(&path).unwrap();
                    }
                    std::fs::write(path, bytes).unwrap();
                }
                Event::Folder(name) => std::fs::create_dir(state.join(name)).unwrap(),
            }
            false
        });
    }
}

fn append(path: &Path, bytes: &[u8]) {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .unwrap();
    file.write_all(bytes).unwrap();
}

impl Clock for FakeClock {
    fn utc_now_ms(&self) -> i64 {
        self.ms.get()
    }
    fn monotonic(&self) -> Duration {
        self.mono.get()
    }
    fn sleep(&self, d: Duration) {
        self.sleeps.borrow_mut().push(d.as_secs());
        self.mono.set(self.mono.get() + d);
        self.ms.set(self.ms.get() + d.as_millis() as i64);
        self.do_due();
    }
}

/// Holders the keeper tracks, each its host and the second from which it is tracked.
type Holders = Vec<(String, u64)>;

struct World {
    clock: Rc<FakeClock>,
    /// A holder's PID and when, on the monotonic clock, it ends; `None` never.
    dies_at: RefCell<HashMap<u32, Option<Duration>>>,
    /// How long each start's holder lives, in the order of the starts; `None` for ever. When the
    /// list runs out, a holder lives for ever.
    lifetimes: RefCell<Vec<Option<u64>>>,
    /// The start's answer, when it is a failure, by the start's number from 1.
    fail_starts: RefCell<Vec<u32>>,
    /// The text of a failed start's `Started::Failed`, by the start's number from 1.
    fail_texts: RefCell<HashMap<u32, String>>,
    starts: Cell<u32>,
    /// The second of each start.
    start_seconds: RefCell<Vec<u64>>,
    /// swimcoach's host is not running until this second: each of its starts before it writes the
    /// ProxyCommand's refusal to the holder log, and its holder lives 2 seconds.
    down_until: Cell<u64>,
    record: RefCell<Option<HolderRecord>>,
    /// The record reads from this number (from 1) on find nothing, as when it was removed.
    vanish_from_read: Cell<Option<u32>>,
    reads: Cell<u32>,
    keeper_lock: RefCell<Option<Taken>>,
    pass_locks: Cell<u32>,
    /// A second host, `alpha`, `ready` in the registry with a ready lease of its own, whose every
    /// start fails.
    alpha: Cell<bool>,
    conflict: Cell<bool>,
    /// alpha's starts give a holder, as swimcoach's do.
    alpha_starts: Cell<bool>,
    /// What each start writes to its host's holder log, in the order of the starts, a failed one
    /// included; nothing when the list runs out.
    says: RefCell<Vec<Vec<u8>>>,
    /// Each holder's alias, by PID.
    aliases: RefCell<HashMap<u32, String>>,
    /// When it is set, the matcher is the real one, asked about this Windows `-SshExe`: the
    /// throwaway home's own path is not a Windows path on Linux, and the real matcher reads text
    /// alone.
    real_ssh: Cell<Option<&'static str>>,
    /// Give the keeper real listeners in the throwaway home.
    lines: Cell<bool>,
    /// The command line of each process that a start or a test gave one, by PID.
    command_lines: RefCell<HashMap<u32, String>>,
    /// Each holder a stop was asked for, by PID.
    stops: RefCell<Vec<u32>>,
    /// When swimcoach's lease expires.
    expires_at: Cell<&'static str>,
    /// The guard's start: what each try of `guard.lock` finds, in order (free when the list runs
    /// out), and what each start answers, in order (`Ok(Some(9000 + n))` when it runs out).
    guard_locks: RefCell<Vec<GuardLockTry>>,
    guard_answers: RefCell<Vec<Result<Option<u32>, String>>>,
    /// The monotonic second of each try of `guard.lock`, and of each start, with its program,
    /// arguments and working folder.
    guard_tries: RefCell<Vec<u64>>,
    guard_starts: RefCell<Vec<GuardStart>>,
    /// A try of `guard.lock` panics.
    guard_panics: Cell<bool>,
    /// `AGENTSPACE_GUARD_CMD` names a file that does not exist.
    guard_cmd_missing: Cell<bool>,
    /// How many seconds each idle check runs beside the loop, in the order of the starts; 0 when
    /// the list runs out.
    idle_takes: RefCell<Vec<u64>>,
    /// The monotonic second of each start of an idle check, and of the keeper's end of them.
    idle_starts: RefCell<Vec<u64>>,
    idle_ends: RefCell<Vec<u64>>,
    /// The monotonic time at which the last idle check ends.
    idle_until: Cell<Option<Duration>>,
    /// A start of an idle check panics.
    idle_panics: Cell<bool>,
    /// What the loop did, in order: each start and the end of the read of the sign-in's end, each
    /// start and end of the looks at the waiting leases and of the idle check, and each pass.
    order: RefCell<Vec<&'static str>>,
    /// The real read of the sign-in's end, when a test gives one; else none is made.
    sign_in: RefCell<Option<std::sync::Arc<ThreadSignInChecks>>>,
    /// A start and the end of the read of the sign-in's end panic.
    sign_in_panics: Cell<bool>,
    /// The runner of a real read, whose first program each start waits for, so that a read is
    /// under way, blocked, for every pass after it.
    hangs: RefCell<Option<std::sync::Arc<Hangs>>>,
    /// Each start of the looks at the waiting leases: its monotonic second, and the holders it was
    /// told of, by host, each with the second from which it is tracked.
    waiting_starts: RefCell<Vec<(u64, Holders)>>,
    /// The real looks, and their runner, whose first program each start waits for.
    waiting: RefCell<Option<(std::sync::Arc<ThreadWaitingChecks>, std::sync::Arc<Hangs>)>>,
    /// A start and the end of the looks panic.
    waiting_panics: Cell<bool>,
    /// A pending lease is on file beside the ready one, and a lease program beside the keeper's own.
    pending: Cell<bool>,
    /// What `AGENTSPACE_AWS_CMD` names, when a test gives a stand-in.
    aws_cmd: RefCell<Option<PathBuf>>,
}

/// One start of the guard the fake was asked for.
#[derive(Clone, Debug, PartialEq)]
struct GuardStart {
    at: u64,
    program: PathBuf,
    args: Vec<String>,
    cwd: PathBuf,
}

impl World {
    fn new() -> Rc<World> {
        Rc::new(World {
            clock: Rc::new(FakeClock {
                mono: Cell::new(Duration::from_secs(1000)),
                ms: Cell::new(BASE_SECS * 1000),
                sleeps: RefCell::new(Vec::new()),
                state: RefCell::new(PathBuf::new()),
                events: RefCell::new(Vec::new()),
            }),
            dies_at: RefCell::new(HashMap::new()),
            lifetimes: RefCell::new(Vec::new()),
            fail_starts: RefCell::new(Vec::new()),
            fail_texts: RefCell::new(HashMap::new()),
            starts: Cell::new(0),
            start_seconds: RefCell::new(Vec::new()),
            down_until: Cell::new(0),
            record: RefCell::new(None),
            vanish_from_read: Cell::new(None),
            reads: Cell::new(0),
            keeper_lock: RefCell::new(None),
            pass_locks: Cell::new(0),
            alpha: Cell::new(false),
            conflict: Cell::new(false),
            alpha_starts: Cell::new(false),
            says: RefCell::new(Vec::new()),
            aliases: RefCell::new(HashMap::new()),
            real_ssh: Cell::new(None),
            lines: Cell::new(false),
            command_lines: RefCell::new(HashMap::new()),
            stops: RefCell::new(Vec::new()),
            expires_at: Cell::new("2036-11-19T10:00:00Z"),
            guard_locks: RefCell::new(Vec::new()),
            guard_answers: RefCell::new(Vec::new()),
            guard_tries: RefCell::new(Vec::new()),
            guard_starts: RefCell::new(Vec::new()),
            guard_panics: Cell::new(false),
            guard_cmd_missing: Cell::new(false),
            idle_takes: RefCell::new(Vec::new()),
            idle_starts: RefCell::new(Vec::new()),
            idle_ends: RefCell::new(Vec::new()),
            idle_until: Cell::new(None),
            idle_panics: Cell::new(false),
            order: RefCell::new(Vec::new()),
            sign_in: RefCell::new(None),
            sign_in_panics: Cell::new(false),
            hangs: RefCell::new(None),
            waiting_starts: RefCell::new(Vec::new()),
            waiting: RefCell::new(None),
            waiting_panics: Cell::new(false),
            pending: Cell::new(false),
            aws_cmd: RefCell::new(None),
        })
    }

    /// The monotonic second now, from the keeper's start at 1000.
    fn second(&self) -> u64 {
        self.clock.mono.get().as_secs() - 1000
    }
}

struct W(Rc<World>);

fn started_at(pid: u32) -> String {
    format!("2026-11-19T10:00:{:02}.000Z", pid % 60)
}

/// The real matcher, for the `<System32>` its tests use.
fn real_matcher() -> HolderMatcher {
    HolderMatcher::new(r"C:\Windows\System32")
}

impl Matcher for W {
    fn system_folder(&self) -> Option<&Path> {
        self.0.lines.get().then(|| {
            Path::new(if cfg!(windows) {
                r"C:\absent-system-folder"
            } else {
                "/absent-system-folder"
            })
        })
    }
    fn matches_record(&self, line: &str, path: &Path, record: &HolderRecord) -> bool {
        match self.0.real_ssh.get() {
            Some(ssh) => real_matcher().matches_record(line, Path::new(ssh), record),
            None => record.port.is_none() && self.is_holder(line, path, &record.alias),
        }
    }
    fn holder_command(&self, _: &Path, alias: &str) -> String {
        match self.0.real_ssh.get() {
            Some(ssh) => real_matcher().holder_command(Path::new(ssh), alias),
            None => format!("holder {alias}"),
        }
    }
    fn is_holder(&self, command_line: &str, _: &Path, alias: &str) -> bool {
        match self.0.real_ssh.get() {
            Some(ssh) => real_matcher().is_holder(command_line, Path::new(ssh), alias),
            None => command_line == format!("holder {alias}"),
        }
    }
    /// Always passes, for the real matcher too, so that a matcher that is wrong is seen here in what the
    /// keeper does with a holder. Its self-check has its own tests.
    fn self_check(&self) -> Result<(), String> {
        Ok(())
    }
}

impl Processes for W {
    fn query(&self, pid: u32) -> Query {
        let alive = match self.0.dies_at.borrow().get(&pid) {
            None => false,
            Some(None) => true,
            Some(Some(t)) => self.0.clock.monotonic() < *t,
        };
        if alive {
            let given = self.0.command_lines.borrow().get(&pid).cloned();
            Query::Running(ProcessInfo {
                process_started_at: started_at(pid),
                command_line: Some(given.unwrap_or_else(|| {
                    format!(
                        "holder {}",
                        self.0
                            .aliases
                            .borrow()
                            .get(&pid)
                            .map_or(ALIAS, String::as_str)
                    )
                })),
            })
        } else {
            Query::Gone
        }
    }
    fn stop(&self, holder: &HolderRecord, _: &Path, _: &dyn Matcher) -> Stopped {
        self.0.stops.borrow_mut().push(holder.pid);
        self.0.dies_at.borrow_mut().remove(&holder.pid);
        Stopped::All
    }
}

impl Starter for W {
    fn start(&self, req: &StartRequest, matcher: &dyn Matcher) -> Started {
        let n = self.0.starts.get() + 1;
        self.0.starts.set(n);
        self.0.start_seconds.borrow_mut().push(self.0.second());
        let down = req.alias == ALIAS && self.0.second() < self.0.down_until.get();
        if down {
            append(
                req.log.expect("Every start names its log"),
                NOT_RUNNING.as_bytes(),
            );
        }
        if let Some(text) = self.0.says.borrow().get(n as usize - 1)
            && !text.is_empty()
        {
            append(req.log.expect("Every start names its log"), text);
        }
        if let Some(text) = self.0.fail_texts.borrow().get(&n) {
            return Started::Failed(text.clone());
        }
        if self.0.fail_starts.borrow().contains(&n) {
            return Started::Failed("The holder could not be started: It failed.".to_string());
        }
        if req.alias == ALPHA_ALIAS && !self.0.alpha_starts.get() {
            return Started::Failed("The holder could not be started: It failed.".to_string());
        }
        let pid = 100 + n;
        self.0
            .aliases
            .borrow_mut()
            .insert(pid, req.alias.to_string());
        self.0.command_lines.borrow_mut().insert(
            pid,
            matcher.holder_command(
                self.0.real_ssh.get().map_or(req.ssh_exe, Path::new),
                req.alias,
            ),
        );
        let life = {
            let l = self.0.lifetimes.borrow();
            l.get(n as usize - 1).copied().flatten()
        };
        let life = if down { Some(2) } else { life };
        let dies = life.map(|s| self.0.clock.monotonic() + Duration::from_secs(s));
        self.0.dies_at.borrow_mut().insert(pid, dies);
        Started::Holder(HolderRecord {
            port: matcher.port(),
            pid,
            process_started_at: started_at(pid),
            lease_id: req.lease_id.to_string(),
            alias: req.alias.to_string(),
        })
    }
}

impl Locks for W {
    fn pass(&self, _: &Path) -> Taken {
        self.0.order.borrow_mut().push("pass");
        self.0.pass_locks.set(self.0.pass_locks.get() + 1);
        Taken::Held(Box::new(()))
    }
    fn keeper(&self, _: &Path) -> Taken {
        self.0
            .keeper_lock
            .borrow_mut()
            .take()
            .unwrap_or(Taken::Held(Box::new(())))
    }
}

/// The guard's start: it records each try and start, and starts nothing.
impl GuardStarter for W {
    fn try_lock(&self, _: &Path) -> GuardLockTry {
        assert!(!self.0.guard_panics.get(), "The guard's lock fell over.");
        self.0.guard_tries.borrow_mut().push(self.0.second());
        let mut locks = self.0.guard_locks.borrow_mut();
        if locks.is_empty() {
            GuardLockTry::Free
        } else {
            locks.remove(0)
        }
    }
    fn start(
        &self,
        program: &Path,
        args: &[&str],
        cwd: &Path,
        _: &[(&str, &OsStr)],
    ) -> Result<Option<u32>, String> {
        let mut starts = self.0.guard_starts.borrow_mut();
        starts.push(GuardStart {
            at: self.0.second(),
            program: program.to_path_buf(),
            args: args.iter().map(|a| (*a).to_string()).collect(),
            cwd: cwd.to_path_buf(),
        });
        let n = starts.len() as u32;
        let mut answers = self.0.guard_answers.borrow_mut();
        if answers.is_empty() {
            Ok(Some(9000 + n))
        } else {
            answers.remove(0)
        }
    }
}

/// The idle check, on the loop's own thread: each start records when it came, and the check then
/// runs, by the fake clock, for the seconds its test scripted (D171 G5). It runs no check and starts
/// no program.
impl crate::IdleChecks for W {
    fn start(&self, _: &crate::IdleSetup) {
        self.0.order.borrow_mut().push("idle start");
        assert!(
            !self.0.idle_panics.get(),
            "The idle check's start fell over."
        );
        let mut starts = self.0.idle_starts.borrow_mut();
        let takes = self.0.idle_takes.borrow().get(starts.len()).copied();
        starts.push(self.0.second());
        let runs = Duration::from_secs(takes.unwrap_or(0));
        self.0.idle_until.set(Some(self.0.clock.mono.get() + runs));
    }
    fn state(&self) -> crate::IdleState {
        match self.0.idle_until.get() {
            None => crate::IdleState::Never,
            Some(until) if until > self.0.clock.mono.get() => crate::IdleState::Running,
            Some(until) => crate::IdleState::Ended(until),
        }
    }
    fn end(&self) {
        self.0.order.borrow_mut().push("idle end");
        self.0.idle_ends.borrow_mut().push(self.0.second());
    }
}

/// The read of the sign-in's end: each start and end is recorded, and nothing is read unless a test
/// gives the real one.
impl crate::SignInChecks for W {
    fn start(&self, setup: &crate::IdleSetup) {
        self.0.order.borrow_mut().push("sign-in start");
        assert!(!self.0.sign_in_panics.get(), "The read's start fell over.");
        if let Some(real) = self.0.sign_in.borrow().as_ref() {
            real.start(setup);
        }
        // Only once `start` has returned: a start that waited for the read would never get here.
        if let Some(hangs) = self.0.hangs.borrow().as_ref() {
            hangs.wait_for_a_start();
        }
    }
    fn end(&self) {
        self.0.order.borrow_mut().push("sign-in end");
        assert!(!self.0.sign_in_panics.get(), "The read's end fell over.");
        if let Some(real) = self.0.sign_in.borrow().as_ref() {
            real.end();
        }
    }
}

/// The looks at the waiting leases: each start and end is recorded, and nothing looks unless a test gives
/// the real ones.
impl crate::WaitingChecks for W {
    fn start(&self, setup: &crate::IdleSetup, boards: &[crate::Board]) {
        self.0.order.borrow_mut().push("waiting start");
        let mut told: Holders = boards
            .iter()
            .map(|b| (b.host.clone(), b.since.as_secs() - 1000))
            .collect();
        told.sort();
        self.0
            .waiting_starts
            .borrow_mut()
            .push((self.0.second(), told));
        assert!(!self.0.waiting_panics.get(), "The looks' start fell over.");
        if let Some((real, hangs)) = self.0.waiting.borrow().as_ref() {
            real.start(setup, boards);
            hangs.wait_for_a_start();
        }
    }
    fn end(&self) {
        self.0.order.borrow_mut().push("waiting end");
        assert!(!self.0.waiting_panics.get(), "The looks' end fell over.");
        if let Some((real, _)) = self.0.waiting.borrow().as_ref() {
            real.end();
        }
    }
}

/// swimcoach's host's record is the fake's, in memory; every other host's is its real file.
impl Records for W {
    fn read_host(&self, state_dir: &Path, host: &agentspace_hosts::HostKey) -> crate::RecordRead {
        if *host != swim_key() {
            return crate::records::read_file(state_dir, host);
        }
        let n = self.0.reads.get() + 1;
        self.0.reads.set(n);
        if self.0.vanish_from_read.get().is_some_and(|v| n >= v) {
            *self.0.record.borrow_mut() = None;
            mirror_record(state_dir, false);
        }
        self.0.record.borrow().clone().into()
    }
    fn write_host(
        &self,
        state_dir: &Path,
        host: &agentspace_hosts::HostKey,
        record: &HolderRecord,
    ) -> Result<(), String> {
        if *host != swim_key() {
            return crate::records::write_file(state_dir, host, record);
        }
        *self.0.record.borrow_mut() = Some(record.clone());
        mirror_record(state_dir, true);
        Ok(())
    }
    fn remove_host(
        &self,
        state_dir: &Path,
        host: &agentspace_hosts::HostKey,
    ) -> Result<(), String> {
        if *host != swim_key() {
            return crate::records::remove_file(state_dir, host);
        }
        *self.0.record.borrow_mut() = None;
        mirror_record(state_dir, false);
        Ok(())
    }
}

/// swimcoach's `linux/arm64` host, whose holder record this fake keeps in memory (D128).
fn swim_key() -> agentspace_hosts::HostKey {
    agentspace_hosts::HostKey::linux_arm64("swimcoach")
}

/// The fake's record shows in the state folder as an empty `board-holder.swimcoach.json`, so a pass
/// that lists the folder finds swimcoach's host as it finds a real record (keeper.md, The hosts of
/// a pass, item 3). Its bytes are never read: the fake answers every read.
fn mirror_record(state_dir: &Path, present: bool) {
    let path = state_dir.join("board-holder.swimcoach.json");
    if present {
        let _ = std::fs::write(path, b"");
    } else {
        let _ = std::fs::remove_file(path);
    }
}

struct Ran {
    code: i32,
    /// The lines of the log, without their times, but the guard's start's: each test of v0.07's
    /// loop reads them as v0.07's keeper wrote them (keeper.md, H1).
    lines: Vec<String>,
    /// Every line of the log, without its time, the guard's start's included.
    all: Vec<String>,
    /// `lines`, each with the second of the keeper's clock that its time says.
    at: Vec<(u64, String)>,
    sleeps: Vec<u64>,
    stdout: String,
    /// The throwaway home and the stand-in guard it names.
    home: PathBuf,
    stand_in: PathBuf,
    /// `idle.log`'s lines, without their times.
    idle: Vec<String>,
    /// Whether the run left the record of a read of the sign-in's end.
    sign_in_read: bool,
}

/// A line of the guard's start: `guard started` or its `failed` line.
fn is_guard_line(line: &str) -> bool {
    line.starts_with("guard started ") || line.contains("reason=The guard could not be started: ")
}

/// The lease state with swimcoach's one ready lease.
fn swimcoachs_lease(expires_at: &str) -> serde_json::Value {
    serde_json::json!({"version": 0, "leases": [{
        "id": LEASE, "project": "swimcoach", "state": "ready", "platform": "linux/arm64",
        "profile": "agent-linux", "size": "m", "ttl_seconds": 3600,
        "created_at": "2026-11-19T10:00:00Z", "driver": "ec2",
        "expires_at": expires_at,
        "ssh": {"host_alias": ALIAS, "user": "ubuntu"}
    }]})
}

/// Runs `agentspace-keeper -Watch` with `extra` arguments in a throwaway home.
fn watch(world: &Rc<World>, extra: &[&str]) -> Ran {
    let args: Vec<&str> = std::iter::once("-Watch")
        .chain(extra.iter().copied())
        .collect();
    keeper(world, &args)
}

/// Runs `agentspace-keeper` with these arguments and the stand-in's `-SshExe` in a throwaway home.
fn keeper(world: &Rc<World>, given: &[&str]) -> Ran {
    let tmp = tempfile::Builder::new()
        .prefix("agentspace-keeper-unit-watch-")
        .tempdir()
        .unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let home = root.join("home");
    let state = root.join("state");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&state).unwrap();
    let ssh = root.join("ssh-stub");
    std::fs::write(&ssh, b"stub").unwrap();
    let mut leases = swimcoachs_lease(world.expires_at.get());
    if world.conflict.get() {
        leases["leases"][0]["ssh"]["host_alias"] = ALPHA_ALIAS.into();
    }
    if world.alpha.get() {
        if let Some(list) = leases["leases"].as_array_mut() {
            list.push(serde_json::json!({
                "id": ALPHA_LEASE, "project": "alpha", "state": "ready",
                "platform": "linux/arm64", "profile": "agent-linux", "size": "m",
                "ttl_seconds": 3600, "created_at": "2026-11-19T10:00:00Z", "driver": "ec2",
                "expires_at": "2036-11-19T10:00:00Z",
                "ssh": {"host_alias": ALPHA_ALIAS, "user": "ubuntu"}
            }));
        }
        std::fs::create_dir_all(home.join(".agentspace")).unwrap();
        std::fs::write(
            home.join(".agentspace").join("hosts.json"),
            r#"{"version":0,"hosts":[{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready"},{"project":"alpha","stack":"agentspace-host-alpha","state":"ready"}]}"#,
        )
        .unwrap();
    } else {
        // swimcoach's record alone, so the swimcoach lease is on its host (D128).
        std::fs::create_dir_all(home.join(".agentspace")).unwrap();
        std::fs::write(
            home.join(".agentspace").join("hosts.json"),
            r#"{"version":0,"hosts":[{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready"}]}"#,
        )
        .unwrap();
    }
    if world.pending.get() {
        if let Some(list) = leases["leases"].as_array_mut() {
            list.push(serde_json::json!({
                "id": PENDING_LEASE, "project": "beta", "state": "pending",
                "platform": "linux/arm64", "profile": "agent-linux", "size": "m",
                "ttl_seconds": 3600, "created_at": "2026-11-19T10:00:00Z", "driver": "ec2"
            }));
        }
        std::fs::write(root.join("agentspace.exe"), b"stand-in").unwrap();
    }
    std::fs::write(state.join("leases.json"), leases.to_string()).unwrap();
    // The fake's record shows in the state folder before the first pass lists it.
    mirror_record(&state, world.record.borrow().is_some());
    *world.clock.state.borrow_mut() = state.clone();
    world.clock.do_due();

    // Every run of the keeper names a stand-in guard in its throwaway home (AGENTS.md;
    // conformance.md, The harness); the fake guard starts nothing all the same.
    let stand_in = home.join("guard-stand-in.exe");
    std::fs::write(&stand_in, b"stand-in").unwrap();
    let home_os = home.clone().into_os_string();
    let state_os = state.clone().into_os_string();
    let stand_in_os = if world.guard_cmd_missing.get() {
        home.join("no-such-guard.exe").into_os_string()
    } else {
        stand_in.clone().into_os_string()
    };
    let aws_os = world
        .aws_cmd
        .borrow()
        .as_ref()
        .map(|p| p.clone().into_os_string());
    let var = move |name: &str| -> Option<OsString> {
        match name {
            "USERPROFILE" | "HOME" => Some(home_os.clone()),
            "AGENTSPACE_STATE_DIR" => Some(state_os.clone()),
            "AGENTSPACE_GUARD_CMD" => Some(stand_in_os.clone()),
            "AGENTSPACE_AWS_CMD" => aws_os.clone(),
            _ => None,
        }
    };
    let own = root.join("agentspace-keeper");
    let env = Env {
        var: &var,
        cwd: &root,
        own_exe: &own,
    };
    let w = W(world.clone());
    let deps = Deps {
        processes: &w,
        matcher: &w,
        starter: &w,
        locks: &w,
        clock: &*world.clock,
        records: &w,
        guard: &w,
        idle: &w,
        sign_in: &w,
        waiting: &w,
    };
    let mut args: Vec<String> = vec!["-SshExe".into()];
    args.push(ssh.to_string_lossy().into_owned());
    args.extend(given.iter().map(|s| s.to_string()));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&args, &env, &deps, &mut out, &mut err);
    assert!(err.is_empty(), "Nothing is written to stderr");
    let log = std::fs::read_to_string(state.join("board-holder.log")).unwrap_or_default();
    let timeless = |log: &str| -> Vec<String> {
        log.lines()
            .map(|l| l.split_once(' ').unwrap().1.to_string())
            .collect()
    };
    let all = timeless(&log);
    let at = log
        .lines()
        .map(|l| l.split_once(' ').unwrap())
        .filter(|(_, l)| !is_guard_line(l))
        .map(|(time, l)| {
            let second = agentspace_state::parse_time(time).unwrap() - BASE_SECS;
            (u64::try_from(second).unwrap(), l.to_string())
        })
        .collect();
    let idle = std::fs::read_to_string(state.join("idle.log")).unwrap_or_default();
    Ran {
        code,
        lines: all.iter().filter(|l| !is_guard_line(l)).cloned().collect(),
        all,
        at,
        sleeps: world.clock.sleeps.borrow().clone(),
        stdout: String::from_utf8(out).unwrap(),
        home,
        stand_in,
        idle: timeless(&idle),
        sign_in_read: state.join("sign-in-read.json").exists(),
    }
}

fn started(pid: u32) -> String {
    format!("started lease={LEASE} alias={ALIAS} pid={pid} host=swimcoach")
}
fn kept(pid: u32) -> String {
    format!("kept lease={LEASE} alias={ALIAS} pid={pid} host=swimcoach")
}
fn stopped(pid: u32) -> String {
    format!("stopped lease={LEASE} alias={ALIAS} pid={pid} host=swimcoach")
}
fn lost(pid: u32) -> String {
    format!("lost lease={LEASE} alias={ALIAS} pid={pid} host=swimcoach")
}

#[test]
fn a_proven_holder_that_dies_is_followed_by_the_grace_and_a_start() {
    let w = World::new();
    // The first holder lives 100 seconds, the second for ever.
    *w.lifetimes.borrow_mut() = vec![Some(100), None];
    let ran = watch(&w, &["-MaxPasses", "7"]);
    assert_eq!(ran.code, 0);
    // Passes at 0, 30, 60 and 90 seconds; the look at 120 finds it gone (proven at 60).
    assert_eq!(
        ran.lines,
        vec![
            started(101),
            kept(101),
            kept(101),
            kept(101),
            "grace seconds=95 host=swimcoach".to_string(),
            started(102),
            kept(102),
            kept(102),
        ]
    );
    // Six waits between seven passes: 30 x 3, then the grace after the look, then 30, 30.
    assert_eq!(ran.sleeps, vec![30, 30, 30, 30, 95, 30, 30]);
    assert_eq!(ran.stdout.lines().count(), ran.all.len());
}

#[test]
fn a_holder_that_keeps_dying_unproven_waits_95_95_120_240_300() {
    let w = World::new();
    *w.lifetimes.borrow_mut() = vec![Some(10); 8];
    let ran = watch(&w, &["-MaxPasses", "6"]);
    let waits: Vec<&String> = ran
        .lines
        .iter()
        .filter(|l| l.starts_with("grace") || l.starts_with("backoff"))
        .collect();
    assert_eq!(
        waits,
        vec![
            "grace seconds=95 host=swimcoach",
            "grace seconds=95 host=swimcoach",
            "backoff seconds=120 host=swimcoach",
            "backoff seconds=240 host=swimcoach",
            "backoff seconds=300 host=swimcoach"
        ]
    );
}

#[test]
fn a_start_that_keeps_failing_waits_30_60_120_240_300_300() {
    let w = World::new();
    *w.fail_starts.borrow_mut() = (1..=20).collect();
    // The guard's start is made once, before the first pass, so no attempt falls in a wait and
    // splits its sleep; `a_start_due_in_a_wait_leaves_the_wait_its_end` shows one that does.
    let ran = watch(
        &w,
        &[
            "-MaxPasses",
            "7",
            "-GuardIntervalSeconds",
            "86400",
            "-IdleIntervalSeconds",
            "86400",
        ],
    );
    assert_eq!(ran.sleeps, vec![30, 60, 120, 240, 300, 300]);
    let backoffs = ran
        .lines
        .iter()
        .filter(|l| l.starts_with("backoff"))
        .count();
    assert_eq!(backoffs, 6);
}

#[test]
fn a_holder_that_is_proven_resets_the_count() {
    let w = World::new();
    // Start 1 fails, start 2 lives 200 seconds (proven), start 3 dies at once.
    *w.fail_starts.borrow_mut() = vec![1];
    *w.lifetimes.borrow_mut() = vec![None, Some(200), Some(5), Some(5)];
    let ran = watch(&w, &["-MaxPasses", "14"]);
    // After the proven holder (start 2) died the count was 0, so the next unproven death is the
    // first in a row: the grace, not a longer backoff.
    let after_proven: Vec<&String> = ran
        .lines
        .iter()
        .skip_while(|l| !l.contains("pid=102"))
        .filter(|l| l.starts_with("grace") || l.starts_with("backoff"))
        .collect();
    assert_eq!(after_proven[0], "grace seconds=95 host=swimcoach");
    assert_eq!(after_proven[1], "grace seconds=95 host=swimcoach");
}

#[test]
fn a_holder_that_ends_between_the_look_and_the_pass_is_lost() {
    let w = World::new();
    // The record vanishes at the second read, in the second pass, while the process runs.
    w.vanish_from_read.set(Some(2));
    *w.lifetimes.borrow_mut() = vec![None, None];
    let ran = watch(&w, &["-MaxPasses", "3"]);
    assert_eq!(
        ran.lines,
        vec![
            started(101),
            lost(101),
            "grace seconds=95 host=swimcoach".to_string(),
            started(102),
        ]
    );
    assert_eq!(ran.sleeps, vec![30, 95]);
}

#[test]
fn a_trusted_holder_the_keeper_did_not_start_is_adopted_with_no_grace_later_than_its_end() {
    let w = World::new();
    let adopted = HolderRecord {
        port: None,
        pid: 55,
        process_started_at: started_at(55),
        lease_id: LEASE.to_string(),
        alias: ALIAS.to_string(),
    };
    *w.record.borrow_mut() = Some(adopted);
    w.dies_at
        .borrow_mut()
        .insert(55, Some(Duration::from_secs(1000 + 45)));
    // Two earlier fast failures are not part of a new keeper: its count starts at 0, and an
    // adopted holder is proven, so its end is followed by the grace alone.
    let ran = watch(&w, &["-MaxPasses", "4"]);
    assert_eq!(
        ran.lines,
        vec![
            kept(55),
            kept(55),
            "grace seconds=95 host=swimcoach".to_string(),
            // The record still names the dead holder: untrusted, removed; no tracked holder, so
            // the pass starts one.
            started(101),
            kept(101),
        ]
    );
}

#[test]
fn the_keeper_lock_refuses_a_second_keeper() {
    let w = World::new();
    *w.keeper_lock.borrow_mut() = Some(Taken::Busy(Some(4242)));
    let ran = watch(&w, &[]);
    assert_eq!(ran.code, 0);
    assert_eq!(ran.lines, vec!["another keeper is running pid=4242"]);
    assert_eq!(w.pass_locks.get(), 0);
    assert!(ran.sleeps.is_empty());

    let w = World::new();
    *w.keeper_lock.borrow_mut() = Some(Taken::Busy(None));
    let ran = watch(&w, &[]);
    assert_eq!(ran.lines, vec!["another keeper is running pid=-"]);
}

#[test]
fn a_keeper_lock_that_fails_ends_with_exit_1_and_no_pass() {
    let w = World::new();
    *w.keeper_lock.borrow_mut() = Some(Taken::Failed("Access is denied.".to_string()));
    let ran = watch(&w, &[]);
    assert_eq!(ran.code, 1);
    assert_eq!(
        ran.lines,
        vec![
            "failed lease=- alias=- pid=- reason=The keeper lock could not be taken: Access is denied."
        ]
    );
    assert_eq!(w.pass_locks.get(), 0);
}

#[test]
fn every_wait_is_at_least_the_interval_and_the_last_pass_is_not_waited_after() {
    let w = World::new();
    *w.lifetimes.borrow_mut() = vec![None];
    let ran = watch(
        &w,
        &[
            "-MaxPasses",
            "3",
            "-IntervalSeconds",
            "200",
            "-GuardIntervalSeconds",
            "86400",
            "-IdleIntervalSeconds",
            "86400",
        ],
    );
    assert_eq!(ran.sleeps, vec![200, 200]);
}

/// One host's failures back off on that host alone (keeper.md, Fast failures and backoff; D50):
/// alpha's backoff grows with alpha's count, carries `host=alpha`, and holds off only alpha's
/// starts, while swimcoach's holder is kept in a pass every interval.
#[test]
fn one_hosts_backoff_holds_off_only_that_host() {
    let w = World::new();
    w.alpha.set(true);
    *w.lifetimes.borrow_mut() = vec![None];
    let ran = watch(&w, &["-MaxPasses", "4"]);
    assert_eq!(ran.code, 0);
    let alpha_failed = format!(
        "failed lease={ALPHA_LEASE} alias={ALPHA_ALIAS} pid=- host=alpha reason=The holder could not be started: It failed."
    );
    assert_eq!(
        ran.lines,
        vec![
            started(101),
            alpha_failed.clone(),
            "backoff seconds=30 host=alpha".to_string(),
            kept(101),
            alpha_failed.clone(),
            "backoff seconds=60 host=alpha".to_string(),
            // alpha is in its backoff: its turn starts nothing and logs no line.
            kept(101),
            kept(101),
            alpha_failed,
        ]
    );
    // swimcoach's host has no hold-off, so every wait is the interval.
    assert_eq!(ran.sleeps, vec![30, 30, 30]);
}

// ---------------------------------------------------------------------------------------------
// The holder command's two forms (keeper.md, The holder command; D189), with the real matcher. Every
// command line is written out here, never taken from the matcher.

const SSH_EXE: &str = r"C:\Tools\OpenSSH\ssh.exe";
const SSH_BATCH: &str = r"C:\Tools\stub.cmd";

/// The keeper with these arguments, its guard's start and idle check made once, so that neither
/// splits a wait.
fn watch_undivided(w: &Rc<World>, passes: &str) -> Ran {
    watch(
        w,
        &[
            "-MaxPasses",
            passes,
            "-GuardIntervalSeconds",
            "86400",
            "-IdleIntervalSeconds",
            "86400",
        ],
    )
}

/// A world whose record names process 55, which this keeper did not start, running under
/// `command_line` until `ends` on the keeper's clock, or for ever.
fn recorded(command_line: String, ends: Option<u64>) -> Rc<World> {
    let w = World::new();
    w.real_ssh.set(Some(SSH_EXE));
    *w.record.borrow_mut() = Some(HolderRecord {
        port: None,
        pid: 55,
        process_started_at: started_at(55),
        lease_id: LEASE.to_string(),
        alias: ALIAS.to_string(),
    });
    w.dies_at
        .borrow_mut()
        .insert(55, ends.map(|s| Duration::from_secs(1000 + s)));
    w.command_lines.borrow_mut().insert(55, command_line);
    w
}

/// The command of a holder started before D189, as Windows gives it back.
fn earlier_command() -> String {
    format!(r#""C:\Tools\OpenSSH\ssh.exe" -N -o ExitOnForwardFailure=yes {ALIAS}"#)
}

#[test]
fn a_started_holder_runs_the_command_with_the_connect_timeout() {
    for (ssh, want) in [
        (
            SSH_EXE,
            r#""C:\Tools\OpenSSH\ssh.exe" -N -o ExitOnForwardFailure=yes -o ConnectTimeout=120 agentspace-swimcoach-0a0a0a0a"#,
        ),
        (
            SSH_BATCH,
            r#""C:\Windows\System32\cmd.exe" /d /c ""C:\Tools\stub.cmd" -N -o ExitOnForwardFailure=yes -o ConnectTimeout=120 agentspace-swimcoach-0a0a0a0a""#,
        ),
    ] {
        let w = World::new();
        w.real_ssh.set(Some(ssh));
        let ran = watch_undivided(&w, "2");
        assert_eq!(ran.lines, vec![started(101), kept(101)]);
        assert_eq!(w.command_lines.borrow()[&101], want);
    }
}

/// Only a watch owns listeners and upgrades holders. A single pass still trusts both
/// earlier forms and stops them only at lease end.
#[test]
fn a_single_pass_keeps_an_earlier_holder_until_expiry() {
    let w = recorded(earlier_command(), None);
    w.lines.set(true);
    w.expires_at.set("2026-11-18T11:07:55Z");
    assert!(keeper(&w, &[]).lines == [kept(55)]);
    w.clock.ms.set(w.clock.ms.get() + 75_000);
    assert!(keeper(&w, &[]).lines == [stopped(55)]);
    assert_eq!(*w.stops.borrow(), [55]);
    assert_eq!(w.starts.get(), 0);
    assert!(w.record.borrow().is_none());
}

#[test]
fn a_watch_never_binds_a_listener_through_a_conflicting_alias() {
    let w = World::new();
    w.lines.set(true);
    w.alpha.set(true);
    w.conflict.set(true);
    let _ = watch_undivided(&w, "1");
    assert_eq!(w.starts.get(), 0);
}

#[test]
fn a_watch_replaces_an_earlier_holder_after_grace() {
    for old in [
        earlier_command(),
        format!(r#""{SSH_EXE}" -N -o ExitOnForwardFailure=yes -o ConnectTimeout=120 {ALIAS}"#),
    ] {
        let w = recorded(old, None);
        w.lines.set(true);
        let ran = watch_undivided(&w, "3");
        assert!(
            ran.lines
                == [
                    stopped(55),
                    "grace seconds=95 host=swimcoach".to_string(),
                    started(101),
                    kept(101),
                ]
        );
        assert_eq!(*w.stops.borrow(), [55]);
        let port = w.record.borrow().as_ref().unwrap().port.unwrap();
        assert!(
            w.command_lines.borrow()[&101]
                == format!(
                    r#""{SSH_EXE}" -N -o ExitOnForwardFailure=yes -o ConnectTimeout=120 -R 127.0.0.1:53148:127.0.0.1:{port} {ALIAS}"#,
                )
        );
    }
}

/// A command that is neither form is not the holder's: its record is dropped, and its process is left
/// running.
#[test]
fn a_process_with_another_connect_timeout_is_not_the_holder() {
    let w = recorded(
        format!(
            r#""C:\Tools\OpenSSH\ssh.exe" -N -o ExitOnForwardFailure=yes -o ConnectTimeout=60 {ALIAS}"#
        ),
        None,
    );
    let ran = watch_undivided(&w, "1");
    assert_eq!(ran.lines, vec![started(101)]);
    assert!(w.stops.borrow().is_empty());
    assert!(w.dies_at.borrow().contains_key(&55));
}

/// A holder that never connects ends itself about two minutes after its start (D189). By then it has
/// been seen alive past 60 seconds, so it is proven: every round is the same length, about 4 minutes,
/// with the grace and no backoff, however often it happens.
#[test]
fn a_holder_that_never_connects_is_started_again_after_the_grace_with_no_growing_wait() {
    let w = World::new();
    w.real_ssh.set(Some(SSH_EXE));
    *w.lifetimes.borrow_mut() = vec![Some(121); 6];
    let ran = watch_undivided(&w, "31");
    let mut want = Vec::new();
    for pid in 101..=106 {
        want.push(started(pid));
        want.extend(vec![kept(pid); 4]);
        want.push("grace seconds=95 host=swimcoach".to_string());
    }
    want.push(started(107));
    assert_eq!(ran.lines, want);
    assert_eq!(ran.sleeps, [30, 30, 30, 30, 30, 95].repeat(6));
    assert!(w.stops.borrow().is_empty());
}

// ---------------------------------------------------------------------------------------------
// The guard's start (keeper.md, Starting the guard; D56, D63). The fake guard starts nothing; the
// keeper still names a stand-in in its throwaway home.

/// The `guard started` line for the fake's n-th start.
fn guard_started(n: u32) -> String {
    format!("guard started pid={}", 9000 + n)
}

/// G1: the first iteration's start comes before the first pass, with exactly the argument
/// `guard`, in the home folder, and the program `AGENTSPACE_GUARD_CMD` names.
#[test]
fn the_first_iteration_starts_the_guard_before_its_first_pass() {
    let w = World::new();
    let ran = watch(&w, &["-MaxPasses", "1"]);
    assert_eq!(ran.code, 0);
    assert_eq!(ran.all, vec![guard_started(1), started(101)]);
    let starts = w.guard_starts.borrow();
    assert_eq!(
        *starts,
        vec![GuardStart {
            at: 0,
            program: ran.stand_in.clone(),
            args: vec!["guard".to_string()],
            cwd: ran.home.clone(),
        }]
    );
    assert!(ran.sleeps.is_empty());
    assert_eq!(ran.stdout.lines().count(), 2);
}

/// G2: with the default interval, five passes a second apart start the guard once.
#[test]
fn at_most_one_start_every_300_seconds_by_default() {
    let w = World::new();
    let ran = watch(&w, &["-IntervalSeconds", "1", "-MaxPasses", "5"]);
    assert_eq!(w.guard_starts.borrow().len(), 1);
    assert_eq!(ran.all.iter().filter(|l| is_guard_line(l)).count(), 1);
}

/// G3: the next attempt comes `-GuardIntervalSeconds` after the end of the last, never sooner.
#[test]
fn starts_are_spaced_by_the_guard_interval() {
    let w = World::new();
    let ran = watch(
        &w,
        &[
            "-IntervalSeconds",
            "1",
            "-GuardIntervalSeconds",
            "3",
            "-MaxPasses",
            "11",
        ],
    );
    let at: Vec<u64> = w.guard_starts.borrow().iter().map(|s| s.at).collect();
    assert_eq!(at, vec![0, 3, 6, 9]);
    assert_eq!(ran.all.iter().filter(|l| is_guard_line(l)).count(), 4);
    // The passes are a second apart, as without the guard.
    assert!(ran.sleeps.iter().all(|s| *s == 1), "{:?}", ran.sleeps);
}

/// G4: a start that falls due during a wait is made there, and the wait ends when it would have.
#[test]
fn a_start_due_in_a_wait_is_made_there_and_the_wait_keeps_its_end() {
    let w = World::new();
    let ran = watch(
        &w,
        &[
            "-IntervalSeconds",
            "20",
            "-GuardIntervalSeconds",
            "12",
            "-MaxPasses",
            "2",
        ],
    );
    assert_eq!(
        ran.all,
        vec![guard_started(1), started(101), guard_started(2), kept(101)]
    );
    let at: Vec<u64> = w.guard_starts.borrow().iter().map(|s| s.at).collect();
    assert_eq!(at, vec![0, 12]);
    // The wait of 20 is 12 then 8: the second pass comes 20 seconds after the first.
    assert_eq!(ran.sleeps, vec![12, 8]);
    assert_eq!(w.second(), 20);
}

/// The same over several waits: the passes come when they would have without the guard.
#[test]
fn a_start_due_in_a_wait_leaves_the_wait_its_end() {
    let w = World::new();
    let ran = watch(
        &w,
        &[
            "-IntervalSeconds",
            "200",
            "-GuardIntervalSeconds",
            "150",
            "-MaxPasses",
            "3",
        ],
    );
    let at: Vec<u64> = w.guard_starts.borrow().iter().map(|s| s.at).collect();
    assert_eq!(at, vec![0, 150, 300]);
    assert_eq!(ran.sleeps, vec![150, 50, 100, 100]);
    assert_eq!(w.second(), 400, "Passes at 0, 200 and 400, as without it");
    assert_eq!(ran.lines, vec![started(101), kept(101), kept(101)]);
}

/// A start due in the wait after a look that found the holder gone is made there; the grace line,
/// written before it, is unchanged, and the wait ends when the grace does.
#[test]
fn a_start_due_in_a_grace_is_made_there_and_the_grace_is_unchanged() {
    let w = World::new();
    *w.lifetimes.borrow_mut() = vec![Some(100), None];
    let ran = watch(&w, &["-MaxPasses", "5", "-GuardIntervalSeconds", "130"]);
    assert_eq!(
        ran.all,
        vec![
            guard_started(1),
            started(101),
            kept(101),
            kept(101),
            kept(101),
            "grace seconds=95 host=swimcoach".to_string(),
            guard_started(2),
            started(102),
        ]
    );
    assert_eq!(ran.sleeps, vec![30, 30, 30, 30, 10, 85]);
}

/// G5: while `guard.lock` is held nothing is started or logged and the passes go on; the start
/// stays due, is tried once in a wait and again just before the next pass, and is made at the
/// first of those points after the lock is let go.
#[test]
fn a_held_lock_delays_the_start_without_counting_as_an_attempt() {
    let w = World::new();
    *w.guard_locks.borrow_mut() = vec![GuardLockTry::Held; 3];
    let ran = watch(&w, &["-IntervalSeconds", "1", "-MaxPasses", "4"]);
    // Just before pass 1, at the wait's beginning, just before pass 2, then free in the next wait.
    assert_eq!(*w.guard_tries.borrow(), vec![0, 0, 1, 1]);
    let at: Vec<u64> = w.guard_starts.borrow().iter().map(|s| s.at).collect();
    assert_eq!(at, vec![1]);
    assert_eq!(
        ran.all,
        vec![
            started(101),
            kept(101),
            guard_started(1),
            kept(101),
            kept(101)
        ]
    );
    assert_eq!(ran.sleeps, vec![1, 1, 1]);
}

/// G6: a lock that cannot be opened fails the attempt with its Windows error, starts nothing, and
/// is not tried again for `-GuardIntervalSeconds`; every pass's lines are as without it.
#[test]
fn a_lock_that_cannot_be_opened_is_logged_once_an_interval() {
    let w = World::new();
    *w.guard_locks.borrow_mut() = vec![GuardLockTry::Failed(Some(5)); 10];
    let ran = watch(
        &w,
        &[
            "-IntervalSeconds",
            "1",
            "-GuardIntervalSeconds",
            "5",
            "-MaxPasses",
            "7",
        ],
    );
    let failed = "failed lease=- alias=- pid=- reason=The guard could not be started: guard.lock \
                  could not be opened: Windows error 5.";
    let guard_lines: Vec<&String> = ran.all.iter().filter(|l| is_guard_line(l)).collect();
    assert_eq!(guard_lines, vec![failed, failed]);
    assert_eq!(*w.guard_tries.borrow(), vec![0, 5]);
    assert!(w.guard_starts.borrow().is_empty());
    assert_eq!(ran.lines.len(), 7);
    assert_eq!(ran.lines[0], started(101));
    assert!(ran.lines[1..].iter().all(|l| *l == kept(101)));
}

/// G8: a stand-in that does not exist fails the attempt, and changes nothing else: the holder is
/// kept in every pass, no hold-off is set, and the keeper ends with exit 0 at `-MaxPasses`.
#[test]
fn a_missing_program_changes_nothing_but_its_line() {
    let w = World::new();
    w.guard_cmd_missing.set(true);
    let ran = watch(
        &w,
        &[
            "-IntervalSeconds",
            "1",
            "-GuardIntervalSeconds",
            "2",
            "-MaxPasses",
            "4",
        ],
    );
    assert_eq!(ran.code, 0);
    let failed = "failed lease=- alias=- pid=- reason=The guard could not be started: The program \
                  that AGENTSPACE_GUARD_CMD names does not exist.";
    assert_eq!(
        ran.all,
        vec![
            failed.to_string(),
            started(101),
            kept(101),
            failed.to_string(),
            kept(101),
            kept(101),
        ]
    );
    assert!(w.guard_starts.borrow().is_empty());
    assert_eq!(ran.sleeps, vec![1, 1, 1], "No hold-off");
}

/// A detached start that fails is an attempt: its line, and the next attempt an interval later.
#[test]
fn a_failed_detached_start_is_an_attempt() {
    let w = World::new();
    *w.guard_answers.borrow_mut() = vec![Err(
        "Win32_Process.Create returned 2: access was denied.".into(),
    )];
    let ran = watch(
        &w,
        &[
            "-IntervalSeconds",
            "1",
            "-GuardIntervalSeconds",
            "2",
            "-MaxPasses",
            "3",
        ],
    );
    assert_eq!(
        ran.all,
        vec![
            "failed lease=- alias=- pid=- reason=The guard could not be started: The detached \
             start failed: Win32_Process.Create returned 2: access was denied."
                .to_string(),
            started(101),
            kept(101),
            guard_started(2),
            kept(101),
        ]
    );
    let at: Vec<u64> = w.guard_starts.borrow().iter().map(|s| s.at).collect();
    assert_eq!(at, vec![0, 2]);
}

/// A panic in the start is logged as the start's error, counts as an attempt, and the loop goes
/// on (keeper.md, The keeper's wait).
#[test]
fn a_panic_in_the_start_is_logged_and_counts_as_an_attempt() {
    let w = World::new();
    w.guard_panics.set(true);
    let ran = watch(
        &w,
        &[
            "-IntervalSeconds",
            "1",
            "-GuardIntervalSeconds",
            "2",
            "-MaxPasses",
            "3",
        ],
    );
    assert_eq!(ran.code, 0);
    let failed = "failed lease=- alias=- pid=- reason=The guard could not be started: The start \
                  stopped on an error: The guard's lock fell over.";
    assert_eq!(
        ran.all,
        vec![
            failed.to_string(),
            started(101),
            kept(101),
            failed.to_string(),
            kept(101),
        ]
    );
}

/// G16: a keeper that cannot take its lock starts no guard.
#[test]
fn a_keeper_refused_its_lock_starts_no_guard() {
    let w = World::new();
    *w.keeper_lock.borrow_mut() = Some(Taken::Busy(Some(4242)));
    let ran = watch(&w, &[]);
    assert_eq!(ran.all, vec!["another keeper is running pid=4242"]);
    assert!(w.guard_tries.borrow().is_empty());
    assert!(w.guard_starts.borrow().is_empty());
}

// ---------------------------------------------------------------------------------------------
// The idle check beside the loop (keeper.md, When it runs; D171 G5, D172 K8).

/// A pass each 10 seconds, and a check due 60 seconds after the end of the last.
const CADENCE: [&str; 4] = ["-IntervalSeconds", "10", "-IdleIntervalSeconds", "60"];

/// A keeper's run at [`CADENCE`] of `passes` passes.
fn watch_idle(w: &Rc<World>, passes: &str) -> Ran {
    let mut args = CADENCE.to_vec();
    args.extend(["-MaxPasses", passes]);
    watch(w, &args)
}

/// A check that runs 45 seconds holds no pass and no wait: every wait is the interval, and every
/// pass after the first logs its `kept` line.
// Plant: `idle_attempt` sleeps on the keeper's clock until the check it started has ended.
#[test]
fn passes_and_waits_keep_their_times_while_a_check_runs() {
    let w = World::new();
    *w.idle_takes.borrow_mut() = vec![45];
    let ran = watch_idle(&w, "6");
    assert_eq!(ran.code, 0);
    assert_eq!(*w.idle_starts.borrow(), vec![0]);
    assert_eq!(ran.sleeps, vec![10; 5]);
    let mut want = vec![started(101)];
    want.extend(std::iter::repeat_n(kept(101), 5));
    assert_eq!(ran.lines, want);
}

/// None is started while one runs, however many intervals it runs for, and no line says so; the
/// next start is the first due point 60 seconds after the END of the last: the check that began at
/// 0 ended at 135, so the next is due at 195, inside the wait from 190, and starts there.
#[test]
fn the_next_check_comes_an_interval_after_the_end_of_the_last() {
    let w = World::new();
    *w.idle_takes.borrow_mut() = vec![135];
    let ran = watch_idle(&w, "22");
    assert_eq!(*w.idle_starts.borrow(), vec![0, 195]);
    assert_eq!(ran.idle, Vec::<String>::new());
    // The wait from 190 is split at the start, and keeps its end.
    let mut want = vec![10; 19];
    want.extend([5, 5, 10]);
    assert_eq!(ran.sleeps, want);
}

/// A check that ends during a wait is seen at the next due point after it, though its interval had
/// passed before that wait's end: with waits of 100 seconds, a check that ended at 10 is due at 70,
/// and starts at the pass at 100.
#[test]
fn a_check_that_ends_during_a_wait_is_seen_at_the_next_due_point() {
    let w = World::new();
    *w.idle_takes.borrow_mut() = vec![10];
    let args = [
        "-IntervalSeconds",
        "100",
        "-IdleIntervalSeconds",
        "60",
        "-MaxPasses",
        "2",
    ];
    let ran = watch(&w, &args);
    assert_eq!(*w.idle_starts.borrow(), vec![0, 100]);
    assert_eq!(ran.sleeps, vec![100]);
}

/// The keeper ends its check once, after its last pass.
#[test]
fn the_keeper_ends_its_check_once_after_its_last_pass() {
    let w = World::new();
    *w.idle_takes.borrow_mut() = vec![1000];
    let ran = watch_idle(&w, "3");
    assert_eq!((ran.code, ran.lines.len()), (0, 3));
    assert_eq!(*w.idle_ends.borrow(), vec![20]);
}

/// A keeper refused its lock starts no check, and has none to end.
#[test]
fn a_keeper_refused_its_lock_neither_starts_nor_ends_a_check() {
    let w = World::new();
    *w.keeper_lock.borrow_mut() = Some(Taken::Busy(Some(77)));
    watch_idle(&w, "3");
    assert_eq!(
        (w.idle_starts.borrow().len(), w.idle_ends.borrow().len()),
        (0, 0)
    );
}

/// A start that panics is the check's error: one line of step `check` in `idle.log`, and it counts
/// as a check, so the next is due an interval later. The loop goes on.
#[test]
fn a_start_of_a_check_that_panics_is_one_line_and_counts_as_a_check() {
    let w = World::new();
    w.idle_panics.set(true);
    let ran = watch_idle(&w, "7");
    let line = "idle failed step=check reason=The check stopped on an error: The idle check's \
                start fell over.";
    // At 0, and at 60, the seventh pass.
    assert_eq!(ran.idle, vec![line, line]);
    assert_eq!((ran.code, ran.lines.len()), (0, 7));
}

// ---------------------------------------------------------------------------------------------
// A holder the host refused the board's ports (keeper.md, A keeper's own lines and The holder's log;
// D191 F7). ssh's lines are written out here, never taken from the constant.

const SWIM_LOG: &str = "board-holder-ssh.swimcoach.log";
const REFUSED: &str = "Error: remote port forwarding failed for listen port 8811\r\n";
const RESET: &str = "Connection reset by 192.0.2.1 port 22\r\n";
const WHY: &str = " reason=The host refused the board's ports.";

/// The hold-off lines of a run, each whole but for its time.
fn holds(ran: &Ran) -> Vec<&str> {
    ran.lines
        .iter()
        .filter(|l| l.starts_with("grace") || l.starts_with("backoff"))
        .map(String::as_str)
        .collect()
}

/// A world whose starts write these texts, each holder living 10 seconds, so that the next look finds
/// it ended, unproven.
fn saying(texts: &[&str]) -> Rc<World> {
    let w = World::new();
    *w.says.borrow_mut() = texts.iter().map(|t| t.as_bytes().to_vec()).collect();
    *w.lifetimes.borrow_mut() = vec![Some(10); texts.len()];
    w
}

/// These things happen to files of the state folder, each at a second of the keeper's clock.
fn events(w: &World, list: &[(u64, Event)]) {
    *w.clock.events.borrow_mut() = list.to_vec();
}

/// More than a holder log may hold before a pass rotates it.
fn over_a_mib() -> Vec<u8> {
    vec![b'x'; 1_048_577]
}

/// Refused each time: every `grace` and `backoff` line says so, and nothing else of the run differs
/// from one whose holders end without a word.
#[test]
fn a_refused_holder_found_by_the_look_is_said_and_changes_no_wait() {
    let refused = saying(&[REFUSED; 6]);
    let silent = saying(&[""; 6]);
    let (said, plain) = (
        watch_undivided(&refused, "6"),
        watch_undivided(&silent, "6"),
    );
    assert_eq!(
        holds(&said),
        vec![
            format!("grace seconds=95 host=swimcoach{WHY}"),
            format!("grace seconds=95 host=swimcoach{WHY}"),
            format!("backoff seconds=120 host=swimcoach{WHY}"),
            format!("backoff seconds=240 host=swimcoach{WHY}"),
            format!("backoff seconds=300 host=swimcoach{WHY}"),
        ]
    );
    assert_eq!(said.sleeps, plain.sleeps);
    assert_eq!((said.code, refused.starts.get()), (0, silent.starts.get()));
    let without: Vec<String> = said.lines.iter().map(|l| l.replace(WHY, "")).collect();
    assert_eq!(without, plain.lines);
}

/// Refused, and found by a pass that logs `lost`, whose line stays as it is.
#[test]
fn a_refused_holder_that_a_pass_finds_lost_is_said() {
    let w = saying(&[REFUSED, ""]);
    *w.lifetimes.borrow_mut() = vec![None, None];
    w.vanish_from_read.set(Some(2));
    let ran = watch_undivided(&w, "3");
    assert_eq!(
        ran.lines,
        vec![
            started(101),
            lost(101),
            format!("grace seconds=95 host=swimcoach{WHY}"),
            started(102),
        ]
    );
    assert_eq!(ran.sleeps, vec![30, 95]);
}

#[test]
fn a_holder_that_ended_otherwise_gets_no_reason() {
    let ran = watch_undivided(&saying(&[RESET, ""]), "2");
    assert_eq!(holds(&ran), vec!["grace seconds=95 host=swimcoach"]);
}

/// An earlier keeper's holder: where its own text begins is not known, so nothing is read for it.
#[test]
fn an_adopted_holder_gets_no_reason() {
    let w = World::new();
    *w.record.borrow_mut() = Some(HolderRecord {
        port: None,
        pid: 55,
        process_started_at: started_at(55),
        lease_id: LEASE.to_string(),
        alias: ALIAS.to_string(),
    });
    w.dies_at
        .borrow_mut()
        .insert(55, Some(Duration::from_secs(1000 + 45)));
    events(&w, &[(20, Event::Append(SWIM_LOG, REFUSED.into()))]);
    let ran = watch_undivided(&w, "3");
    assert_eq!(
        ran.lines[..3],
        [
            kept(55),
            kept(55),
            "grace seconds=95 host=swimcoach".to_string()
        ]
    );
}

/// An earlier holder's refusal is in the log before the start, and this one ends otherwise.
#[test]
fn an_earlier_holders_refusal_gives_no_reason() {
    let ran = watch_undivided(&saying(&[REFUSED, RESET, ""]), "3");
    assert_eq!(
        holds(&ran),
        vec![
            format!("grace seconds=95 host=swimcoach{WHY}"),
            "grace seconds=95 host=swimcoach".to_string()
        ]
    );
}

#[test]
fn a_missing_holder_log_gives_no_reason() {
    let ran = watch_undivided(&saying(&["", ""]), "2");
    assert_eq!(holds(&ran), vec!["grace seconds=95 host=swimcoach"]);
}

/// The log is now shorter than it was at the start, so what it holds is not known to be this
/// holder's.
#[test]
fn a_log_shorter_than_at_the_start_gives_no_reason() {
    let w = saying(&[RESET, ""]);
    events(
        &w,
        &[
            (0, Event::Append(SWIM_LOG, vec![b'x'; 500])),
            (20, Event::Replace(SWIM_LOG, REFUSED.into())),
        ],
    );
    let ran = watch_undivided(&w, "2");
    assert_eq!(holds(&ran), vec!["grace seconds=95 host=swimcoach"]);
}

/// The log's length could not be read at the start.
#[test]
fn a_log_that_was_no_file_at_the_start_gives_no_reason() {
    let w = saying(&["", ""]);
    events(
        &w,
        &[
            (0, Event::Folder(SWIM_LOG)),
            (20, Event::Replace(SWIM_LOG, REFUSED.into())),
        ],
    );
    let ran = watch_undivided(&w, "2");
    assert_eq!(holds(&ran), vec!["grace seconds=95 host=swimcoach"]);
}

/// The keeper's own pass rotates the log under a running holder, and a new file then holds the words
/// at its name.
#[test]
fn a_log_rotated_since_the_start_gives_no_reason() {
    let w = saying(&["", ""]);
    *w.lifetimes.borrow_mut() = vec![Some(45), None];
    events(
        &w,
        &[
            (30, Event::Append(SWIM_LOG, over_a_mib())),
            (60, Event::Append(SWIM_LOG, REFUSED.into())),
        ],
    );
    let ran = watch_undivided(&w, "3");
    assert_eq!(
        ran.lines[..4],
        [
            started(101),
            "rotated lease=- alias=- pid=- host=swimcoach".to_string(),
            kept(101),
            "grace seconds=95 host=swimcoach".to_string(),
        ]
    );
}

/// The same, when the pass that rotates the log then fails before any turn.
#[test]
fn a_log_rotated_by_a_pass_that_then_fails_gives_no_reason() {
    let w = saying(&["", ""]);
    *w.lifetimes.borrow_mut() = vec![Some(45), None];
    events(
        &w,
        &[
            (30, Event::Append(SWIM_LOG, over_a_mib())),
            (30, Event::Replace("leases.json", b"{".to_vec())),
            (60, Event::Append(SWIM_LOG, REFUSED.into())),
        ],
    );
    let ran = watch_undivided(&w, "3");
    assert!(
        ran.lines[2].starts_with("failed lease=- alias=- pid=- reason=Lease state"),
        "{:?}",
        ran.lines
    );
    assert_eq!(
        (ran.lines[1].as_str(), ran.lines[3].as_str()),
        (
            "rotated lease=- alias=- pid=- host=swimcoach",
            "grace seconds=95 host=swimcoach"
        )
    );
}

/// A pass that rotates the log and then starts a holder tracks that holder from the new file.
#[test]
fn a_holder_started_by_the_pass_that_rotated_its_log_is_said() {
    let w = saying(&["", REFUSED, ""]);
    events(&w, &[(30, Event::Append(SWIM_LOG, over_a_mib()))]);
    let ran = watch_undivided(&w, "3");
    assert!(ran.lines.iter().any(|l| l.starts_with("rotated ")));
    assert_eq!(
        holds(&ran),
        vec![
            "grace seconds=95 host=swimcoach".to_string(),
            format!("grace seconds=95 host=swimcoach{WHY}")
        ]
    );
}

/// Two hosts, one refused: each host's own log is read for its own holder.
#[test]
fn only_the_refused_host_gets_the_reason() {
    for (texts, swimcoach, alpha) in [([REFUSED, RESET], WHY, ""), ([RESET, REFUSED], "", WHY)] {
        let w = saying(&texts);
        w.alpha.set(true);
        w.alpha_starts.set(true);
        let ran = watch_undivided(&w, "2");
        assert_eq!(
            holds(&ran),
            vec![
                format!("grace seconds=95 host=swimcoach{swimcoach}"),
                format!("grace seconds=95 host=alpha{alpha}")
            ]
        );
    }
}

/// A start that failed is no holder found gone: its line has no reason, whatever its log holds.
#[test]
fn a_start_that_failed_gets_no_reason() {
    let w = saying(&[REFUSED, ""]);
    *w.fail_starts.borrow_mut() = vec![1];
    let ran = watch_undivided(&w, "2");
    assert_eq!(holds(&ran), vec!["backoff seconds=30 host=swimcoach"]);
}

/// A holder the keeper stopped is not found gone either.
#[test]
fn a_holder_the_keeper_stopped_gets_no_reason() {
    let w = saying(&[REFUSED]);
    *w.lifetimes.borrow_mut() = vec![None];
    w.expires_at.set("2026-11-18T11:07:10Z");
    let ran = watch_undivided(&w, "3");
    assert_eq!(ran.lines[..2], [started(101), stopped(101)]);
    assert_eq!(holds(&ran), vec!["grace seconds=95 host=swimcoach"]);
}

// ---- A host that is not running (keeper.md, A host that is not running; D252 A10) ----

/// The ProxyCommand's line, written out here, never taken from the constant.
const NOT_RUNNING: &str = "agentspace: The host is not running, and this connection may not start it; no connection was opened.\r\n";
const WAITING: &str = "waiting host=swimcoach reason=The host is not running, and the board's connection does not start it.";
const EXITED: &str = "The holder could not be started: The holder exited at once; see board-holder-ssh.swimcoach.log.";

fn failed(why: &str) -> String {
    format!("failed lease={LEASE} alias={ALIAS} pid=- host=swimcoach reason={why}")
}

/// Every line of a run with its second, as a test writes them.
fn seen(ran: &Ran) -> Vec<(u64, &str)> {
    ran.at.iter().map(|(s, l)| (*s, l.as_str())).collect()
}

/// A stopped host, tried at every pass: one line for the wait, and the board back at the first pass after
/// the host is up, whenever that is, with its `started` line at the look after it.
// Plants: nb2-refusal-is-failure, nb3-refusal-gets-grace, nb4-line-each-try, nb5-started-unsaid.
#[test]
fn a_host_that_is_not_running_is_tried_at_every_pass_until_it_is_up() {
    for (up, held) in [(61, 90), (89, 90), (90, 90), (91, 120), (120, 120)] {
        let w = World::new();
        w.down_until.set(up);
        let ran = watch_undivided(&w, "7");
        let tries: Vec<u64> = (0..=held).step_by(30).collect();
        assert_eq!(*w.start_seconds.borrow(), tries, "up at {up}");
        assert!(held - up <= 30, "The next try comes within an interval");
        let pid = 100 + tries.len() as u32;
        let (first, last, kept) = (started(101), started(pid), kept(pid));
        let mut want = vec![(0, first.as_str()), (30, WAITING), (held + 30, &last)];
        want.extend((held + 30..=180).step_by(30).map(|s| (s, kept.as_str())));
        assert_eq!(seen(&ran), want, "up at {up}");
        assert_eq!(ran.sleeps, [30; 6]);
    }
}

/// What the looks at the boards are told of a host that waits (keeper.md, The attention log): no refused try is
/// tracked for long enough to count as a board, so S03's look asks whether the host runs, and the holder that
/// ends the wait counts from its own start, whenever its `started` line comes.
#[test]
fn a_host_that_waits_has_no_board_and_the_holder_that_ends_the_wait_is_one() {
    const UP: u64 = 600;
    let w = World::new();
    w.down_until.set(UP);
    let _ = watch_undivided(&w, "32");
    let held = crate::waiting::BOARD_HELD.as_secs();
    let told = w.waiting_starts.borrow();
    assert!(told.iter().any(|(at, _)| *at > UP + held));
    for (at, holders) in told.iter() {
        let is_board = holders.iter().any(|(_, since)| at - since > held);
        assert_eq!(is_board, *at > UP + held, "at {at}");
    }
}

/// The same when each holder has exited by the time its start looks at it. The first try's `failed` line
/// is how the refusal is found, and it is the only one.
// Plants: nb2-refusal-is-failure, nb3-refusal-gets-grace, nb4-line-each-try.
#[test]
fn a_holder_refused_at_once_is_the_same_wait() {
    let w = World::new();
    w.down_until.set(90);
    *w.fail_texts.borrow_mut() = (1..=3).map(|n| (n, EXITED.to_string())).collect();
    let ran = watch_undivided(&w, "6");
    assert_eq!(
        seen(&ran),
        [
            (0, failed(EXITED).as_str()),
            (0, WAITING),
            (120, &started(104)),
            (120, &kept(104)),
            (150, &kept(104)),
        ]
    );
    assert_eq!(*w.start_seconds.borrow(), [0, 30, 60, 90]);
}

/// Found by a pass that logs `lost`: the look just before it saw the holder alive.
// Plants: nb2-refusal-is-failure, nb3-refusal-gets-grace.
#[test]
fn a_refused_holder_that_a_pass_finds_lost_begins_the_wait() {
    let w = saying(&[NOT_RUNNING, NOT_RUNNING]);
    *w.lifetimes.borrow_mut() = vec![None, None];
    w.vanish_from_read.set(Some(2));
    let ran = watch_undivided(&w, "3");
    assert_eq!(
        seen(&ran),
        [(0, started(101).as_str()), (30, &lost(101)), (30, WAITING)]
    );
    assert_eq!(*w.start_seconds.borrow(), [0, 60]);
    assert_eq!(ran.sleeps, [30, 30]);
}

/// A refusal is no fast failure: the count is after the wait what it was before it.
// Plant: nb2-refusal-is-failure.
#[test]
fn a_wait_leaves_the_count_of_fast_failures_as_it_was() {
    let w = saying(&[RESET, NOT_RUNNING, NOT_RUNNING, RESET, ""]);
    let ran = watch(
        &w,
        &[
            "-MaxPasses",
            "5",
            "-ReleaseGraceSeconds",
            "1",
            "-GuardIntervalSeconds",
            "86400",
            "-IdleIntervalSeconds",
            "86400",
        ],
    );
    assert_eq!(
        seen(&ran),
        [
            (0, started(101).as_str()),
            (30, "backoff seconds=30 host=swimcoach"),
            (60, &started(102)),
            (90, WAITING),
            // The fourth holder ended for another reason: the second fast failure in a row.
            (150, "backoff seconds=60 host=swimcoach"),
            (210, &started(105)),
        ]
    );
}

/// A try that gives no holder, or one that ends, for another reason ends the wait with its own line, its
/// count and its hold-off, and the next refusal begins a new one.
// Plant: nb6-wait-never-ends.
#[test]
fn a_try_that_fails_otherwise_ends_the_wait() {
    let maybe_running = "The holder could not be started: The holder started, but could not be opened to check it, so it may be running unrecorded.";
    // What the third try writes, and its start's failure. Only a holder that has exited is refused.
    for (says, why) in [
        (RESET, EXITED),
        ("", "The holder could not be started: It failed."),
        (NOT_RUNNING, maybe_running),
    ] {
        let w = saying(&[NOT_RUNNING, NOT_RUNNING, says, NOT_RUNNING, ""]);
        w.fail_texts.borrow_mut().insert(3, why.to_string());
        let ran = watch_undivided(&w, "5");
        assert_eq!(
            seen(&ran),
            [
                (0, started(101).as_str()),
                (30, WAITING),
                (60, &failed(why)),
                (60, "backoff seconds=30 host=swimcoach"),
                (90, &started(104)),
                (120, WAITING),
            ],
            "{why}"
        );
    }
}

/// Two hosts: the one that waits is tried at each pass, and the other's holder, or its backoff, is as if
/// it were alone.
#[test]
fn a_host_that_waits_leaves_the_other_alone() {
    for alpha_starts in [true, false] {
        let w = World::new();
        w.alpha.set(true);
        w.alpha_starts.set(alpha_starts);
        w.down_until.set(1000);
        let ran = watch_undivided(&w, "5");
        let of = |host: &str| -> Vec<(u64, String)> {
            let field = format!(" host={host}");
            ran.at
                .iter()
                .filter(|(_, l)| l.contains(&field))
                .map(|(s, l)| (*s, l.split(' ').next().unwrap().to_string()))
                .collect()
        };
        let lines = |list: &[(u64, &str)]| -> Vec<(u64, String)> {
            list.iter().map(|(s, l)| (*s, (*l).to_string())).collect()
        };
        assert_eq!(of("swimcoach"), lines(&[(0, "started"), (30, "waiting")]));
        let alphas = if alpha_starts {
            lines(&[
                (0, "started"),
                (30, "kept"),
                (60, "kept"),
                (90, "kept"),
                (120, "kept"),
            ])
        } else {
            lines(&[
                (0, "failed"),
                (0, "backoff"),
                (30, "failed"),
                (30, "backoff"),
                (90, "failed"),
                (90, "backoff"),
            ])
        };
        assert_eq!(of("alpha"), alphas);
        let swimcoachs = w.aliases.borrow().values().filter(|a| *a == ALIAS).count();
        assert_eq!((swimcoachs, ran.sleeps), (5, vec![30; 4]));
    }
}

/// A slow refusal: a look finds the holder alive, which ends the wait, and the refusal then begins a new
/// one.
// Plant: nb6-wait-never-ends.
#[test]
fn a_refusal_after_a_first_alive_look_begins_a_new_wait() {
    let w = saying(&[NOT_RUNNING, "", ""]);
    *w.lifetimes.borrow_mut() = vec![Some(2), Some(45), None];
    events(&w, &[(90, Event::Append(SWIM_LOG, NOT_RUNNING.into()))]);
    let ran = watch_undivided(&w, "5");
    assert_eq!(
        seen(&ran),
        [
            (0, started(101).as_str()),
            (30, WAITING),
            (60, &started(102)),
            (60, &kept(102)),
            (90, WAITING),
            (120, &started(103)),
            (120, &kept(103)),
        ]
    );
}

/// A proven holder ends with the host: the keeper cannot know that, so the first try comes after the
/// grace, as after any proven holder's end (pin P12).
#[test]
fn a_host_that_stops_is_first_tried_after_the_grace() {
    let w = saying(&["", NOT_RUNNING, NOT_RUNNING]);
    *w.lifetimes.borrow_mut() = vec![Some(100), Some(2), Some(2)];
    let ran = watch_undivided(&w, "6");
    assert_eq!(
        seen(&ran)[4..],
        [
            (120, "grace seconds=95 host=swimcoach"),
            (215, &started(102)),
            (245, WAITING),
        ]
    );
    assert_eq!(*w.start_seconds.borrow(), [0, 215, 245]);
}

/// A pass turns the log over while the host waits: the next refusal is in the new one, and the wait goes
/// on. A holder that lives through the turning has no known part of a log, so its end is any end.
#[test]
fn a_log_that_is_turned_over_does_not_end_the_wait() {
    let w = World::new();
    w.down_until.set(1000);
    events(&w, &[(60, Event::Append(SWIM_LOG, over_a_mib()))]);
    let ran = watch_undivided(&w, "6");
    let rotated = "rotated lease=- alias=- pid=- host=swimcoach";
    assert_eq!(
        seen(&ran),
        [(0, started(101).as_str()), (30, WAITING), (60, rotated)]
    );
    assert_eq!(w.starts.get(), 6);

    let w = saying(&["", ""]);
    *w.lifetimes.borrow_mut() = vec![Some(45), None];
    events(
        &w,
        &[
            (30, Event::Append(SWIM_LOG, over_a_mib())),
            (60, Event::Append(SWIM_LOG, NOT_RUNNING.into())),
        ],
    );
    let ran = watch_undivided(&w, "3");
    assert_eq!(holds(&ran), ["grace seconds=95 host=swimcoach"]);
}

/// A holder this keeper did not start: where its own text begins is not known, so its end is any end.
#[test]
fn an_adopted_holder_begins_no_wait() {
    let w = recorded(String::new(), Some(45));
    w.real_ssh.set(None);
    w.command_lines.borrow_mut().clear();
    events(&w, &[(20, Event::Append(SWIM_LOG, NOT_RUNNING.into()))]);
    let ran = watch_undivided(&w, "3");
    assert_eq!(
        seen(&ran)[..3],
        [
            (0, kept(55).as_str()),
            (30, &kept(55)),
            (60, "grace seconds=95 host=swimcoach"),
        ]
    );
}

/// The lease is released while the host waits: no further try and no line of the wait. A later lease that
/// is refused begins a new one.
// Plant: nb6-wait-never-ends.
#[test]
fn a_wait_ends_with_the_last_ready_lease() {
    for at_once in [false, true] {
        let w = World::new();
        w.down_until.set(1000);
        if at_once {
            *w.fail_texts.borrow_mut() = (1..=9).map(|n| (n, EXITED.to_string())).collect();
        }
        let ready = swimcoachs_lease("2036-11-19T10:00:00Z").to_string();
        events(
            &w,
            &[
                (
                    90,
                    Event::Replace("leases.json", br#"{"version":0,"leases":[]}"#.into()),
                ),
                (180, Event::Replace("leases.json", ready.into())),
            ],
        );
        let ran = watch_undivided(&w, "9");
        assert_eq!(*w.start_seconds.borrow(), [0, 30, 60, 180, 210, 240]);
        let idle = "idle lease=- alias=- pid=- host=swimcoach";
        let (first, again, it_failed) = (started(101), started(104), failed(EXITED));
        let want = if at_once {
            vec![
                (0, it_failed.as_str()),
                (0, WAITING),
                (180, &it_failed),
                (180, WAITING),
            ]
        } else {
            // The third try's record is what gives the host its one turn with no ready lease.
            vec![
                (0, first.as_str()),
                (30, WAITING),
                (90, idle),
                (180, &again),
                (210, WAITING),
            ]
        };
        assert_eq!(seen(&ran), want);
    }
}

/// A one-pass run has no such state: a holder refused at once is a failed start, as any other.
#[test]
fn a_one_pass_run_never_waits() {
    let w = World::new();
    w.down_until.set(1000);
    w.fail_texts.borrow_mut().insert(1, EXITED.to_string());
    let ran = keeper(&w, &[]);
    assert_eq!((ran.code, ran.lines), (0, vec![failed(EXITED)]));
}

// ---- The read of the sign-in's end in the loop (D215 E1) ----

/// Each iteration asks for a read just before its pass, after the check's start, and a keeper's end
/// ends the read before the check.
// Plants: si-start-after-the-pass, si-end-after-the-check.
#[test]
fn the_sign_ins_read_is_asked_before_each_pass_and_ended_first() {
    let w = World::new();
    let ran = watch(&w, &["-MaxPasses", "3"]);
    assert_eq!(ran.code, 0);
    assert_eq!(
        *w.order.borrow(),
        vec![
            "waiting start",
            "idle start",
            "sign-in start",
            "pass",
            "waiting start",
            "sign-in start",
            "pass",
            "waiting start",
            "sign-in start",
            "pass",
            "sign-in end",
            "waiting end",
            "idle end",
        ]
    );
}

/// A panic in the start or the end of the read ends nothing in the loop.
// Plants: si-start-panic-escapes, si-end-panic-escapes.
#[test]
fn a_panic_of_the_sign_ins_read_ends_nothing() {
    let w = World::new();
    w.sign_in_panics.set(true);
    let ran = watch(&w, &["-MaxPasses", "3"]);
    assert_eq!(ran.code, 0);
    assert_eq!(w.pass_locks.get(), 3);
    assert_eq!(w.idle_ends.borrow().len(), 1);
}

/// A runner whose first program hangs until the keeper's end, and counts its starts. A keeper that never ends,
/// since its loop waits for the program, fails the test: the first panics after a minute, and any later one
/// answers at once.
struct Hangs(std::sync::atomic::AtomicU32);

impl Hangs {
    fn wait_for_a_start(&self) {
        let until = std::time::Instant::now() + Duration::from_secs(60);
        while self.0.load(std::sync::atomic::Ordering::SeqCst) == 0 {
            assert!(std::time::Instant::now() < until, "No program was started");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

impl IdleRunner for Hangs {
    fn run(&self, call: &IdleCall) -> Result<IdleRun, IdleRunError> {
        use std::sync::atomic::Ordering;
        if self.0.fetch_add(1, Ordering::SeqCst) > 0 {
            return Err(IdleRunError::PastBound);
        }
        let until = std::time::Instant::now() + Duration::from_secs(60);
        while !call.ending.is_some_and(|e| e.load(Ordering::SeqCst)) {
            assert!(std::time::Instant::now() < until, "The keeper never ended");
            std::thread::sleep(Duration::from_millis(2));
        }
        Err(IdleRunError::Ended)
    }
}

/// A clock of a thread beside the loop, which stands still.
struct Still;

impl Clock for Still {
    fn utc_now_ms(&self) -> i64 {
        BASE_SECS * 1000
    }
    fn monotonic(&self) -> Duration {
        Duration::from_secs(1)
    }
    fn sleep(&self, _: Duration) {}
}

/// A read that is blocked holds no pass, no start of the guard and no start of the check, and the
/// keeper's end ends it, with no line and no record.
#[test]
fn a_blocked_read_holds_nothing_of_the_loop() {
    let tmp = tempfile::Builder::new()
        .prefix("agentspace-keeper-unit-watch-aws-")
        .tempdir()
        .unwrap();
    let aws = tmp.path().canonicalize().unwrap().join("aws-stand-in.exe");
    std::fs::write(&aws, b"stand-in").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&aws, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let runner = std::sync::Arc::new(Hangs(std::sync::atomic::AtomicU32::new(0)));
    let w = World::new();
    *w.aws_cmd.borrow_mut() = Some(aws);
    *w.hangs.borrow_mut() = Some(runner.clone());
    *w.sign_in.borrow_mut() = Some(std::sync::Arc::new(ThreadSignInChecks::new(
        runner.clone(),
        std::sync::Arc::new(Still),
    )));
    let ran = watch(&w, &["-MaxPasses", "3"]);
    assert_eq!(ran.code, 0);
    assert_eq!(w.pass_locks.get(), 3);
    assert_eq!(w.guard_starts.borrow().len(), 1);
    assert_eq!(w.idle_starts.borrow().len(), 1);
    assert_eq!(runner.0.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(ran.idle, Vec::<String>::new());
    assert!(!ran.sign_in_read, "A read cut short writes no record");
}

// ---- The looks at the waiting leases in the loop (D252 A1, A19) ----

/// Every iteration tells the looks which holders the keeper tracks then, by host and by when it began to:
/// none before the first pass, none once a look found the holder gone, and the new one from its own pass.
#[test]
fn the_looks_are_told_the_tracked_holders_in_every_iteration() {
    let w = World::new();
    *w.lifetimes.borrow_mut() = vec![Some(100), None];
    let ran = watch(&w, &["-MaxPasses", "6"]);
    assert_eq!(ran.code, 0);
    let swim = |since: u64| vec![("swimcoach".to_string(), since)];
    assert_eq!(
        *w.waiting_starts.borrow(),
        vec![
            (0, vec![]),
            (30, swim(0)),
            (60, swim(0)),
            (90, swim(0)),
            (120, vec![]),
            (245, swim(215)),
        ]
    );
}

/// One a host, when two hosts have one.
#[test]
fn the_looks_are_told_every_hosts_holder() {
    let w = World::new();
    w.alpha.set(true);
    w.alpha_starts.set(true);
    let ran = watch(&w, &["-MaxPasses", "2"]);
    assert_eq!(ran.code, 0);
    assert_eq!(
        w.waiting_starts.borrow()[1],
        (
            30,
            vec![("alpha".to_string(), 0), ("swimcoach".to_string(), 0)]
        )
    );
}

/// A panic in the start or the end of the looks ends nothing in the loop.
#[test]
fn a_panic_of_the_looks_start_or_end_ends_nothing() {
    let w = World::new();
    w.waiting_panics.set(true);
    let ran = watch(&w, &["-MaxPasses", "3"]);
    assert_eq!(ran.code, 0);
    assert_eq!(w.pass_locks.get(), 3);
    assert_eq!(w.waiting_starts.borrow().len(), 3);
    assert_eq!(w.idle_ends.borrow().len(), 1);
}

/// A `lease get` that hangs holds nothing of the loop: every pass, wait, start of the guard and start of
/// the check comes when it would have, and the keeper's end ends the call, with no line.
#[test]
fn a_hanging_lease_get_holds_nothing_of_the_loop() {
    let run = |hangs: bool| {
        let w = World::new();
        w.pending.set(true);
        let runner = std::sync::Arc::new(Hangs(std::sync::atomic::AtomicU32::new(0)));
        if hangs {
            let real = ThreadWaitingChecks::new(runner.clone(), std::sync::Arc::new(Still));
            *w.waiting.borrow_mut() = Some((std::sync::Arc::new(real), runner.clone()));
        }
        let ran = watch(&w, &["-MaxPasses", "12"]);
        assert_eq!(ran.code, 0);
        let calls = runner.0.load(std::sync::atomic::Ordering::SeqCst);
        assert_eq!(calls, u32::from(hangs), "One call hangs for the whole run");
        assert_eq!(ran.idle, Vec::<String>::new());
        let at: Vec<u64> = w
            .waiting_starts
            .borrow()
            .iter()
            .map(|(at, _)| *at)
            .collect();
        let order = w.order.borrow().clone();
        let (guards, checks) = (
            w.guard_tries.borrow().clone(),
            w.idle_starts.borrow().clone(),
        );
        (ran.all, ran.sleeps, at, order, guards, checks)
    };
    assert_eq!(run(true), run(false));
}

/// A holder whose ssh never connects ends itself after 120 seconds, and the looks MUST be told by the loop's
/// next look at the latest, 30 seconds on, and not only after the wait that follows its end. So none is
/// ever told of one for longer than 150 seconds, well under the 240 that make a board connection.
#[test]
fn a_holder_that_never_connects_is_never_taken_for_a_board() {
    let w = World::new();
    *w.lifetimes.borrow_mut() = vec![Some(120); 12];
    let ran = watch(&w, &["-MaxPasses", "40"]);
    assert_eq!(ran.code, 0);
    let told = w.waiting_starts.borrow();
    let held: Vec<u64> = (0..=told[told.len() - 1].0)
        .filter(|look| {
            let last = told.iter().rev().find(|(at, _)| at <= look).unwrap();
            last.1
                .iter()
                .any(|(_, since)| look.saturating_sub(*since) > 150)
        })
        .collect();
    assert!(told.len() > 10 && told[told.len() - 1].0 > 1000, "{told:?}");
    assert_eq!(held, Vec::<u64>::new(), "{told:?}");
}
