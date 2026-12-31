//! The leases that wait, tried again once a minute, and the two things the keeper can say of a lease
//! that needs a look (docs/keeper.md, Waiting leases; The attention log; D252 A1, A19).
//!
//! RFC 2119 keywords in this file's comments, and the capitals are load-bearing.
//!
//! **A look, once a minute, on a thread of its own**, so it never holds a pass, a wait, the guard's
//! start or the proof-of-life check, however slow a call of it is. In order:
//! 1. `leases.json`, read without a lock.
//! 2. **`lease get <id>` for each `pending` lease**, which starts a try at its host when one is due.
//!    The file is read again just before each call, and a lease that is no longer `pending` is not asked
//!    for.
//! 3. The file again. A lease that has been `pending` for 15 minutes is said in `attention.log` with
//!    what its call answered, and one that no longer is, is over.
//! 4. The hosts with a `ready` lease and no board connection. One that has gone without for 5 minutes is
//!    looked up with `status -All`, and one that has run without for 15 is said.
//!
//! **A look proves no life** (D252 A1): it writes no lease and connects to no host, so a lease that
//! nobody touches is still released after its hour (`idle`, step 2).
//!
//! **It changes nothing on a guess**: a lease state file that cannot be read ends the look, and a
//! `status -All` that gives no report changes nothing.
//!
//! **A keeper that ends starts no further call**, and ends the one under way at once with its tree. A try
//! that a `lease get` has started is no part of that tree and runs on.

use crate::attention::{ATTENTION_AFTER, Attention, Thing, Word};
use crate::idle::{
    Check, HostLeases, IdleRun, IdleRunner, IdleSetup, NoAnswer, Reported, Step, failed_text,
    guarded, live_hosts, locked, windows_error, write_line,
};
use agentspace_keeper_api::Clock;
use agentspace_state::Record;
use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

/// A look begins this long after the last began, or at once when the last took longer.
pub const TRY_EVERY: Duration = Duration::from_secs(60);
/// `lease get`'s bound.
pub const GET_BOUND: Duration = Duration::from_secs(60);
/// A holder that has been tracked for longer than this has a board connection: its ssh ends itself when
/// it has not connected within 120 seconds (keeper.md, The holder command), and the loop sees that at its
/// next look, an interval of 30 seconds and a pass later. The rest is room for a slow pass.
pub const BOARD_HELD: Duration = Duration::from_secs(240);
/// How long a host goes without a board connection before it is looked up, and how long at least lies
/// between two `status -All` of the looks.
pub const BOARD_ASK_EVERY: Duration = Duration::from_secs(300);

/// The longest the thread sleeps at a time between two looks. The time between them is the keeper's
/// clock's, which can move on while the laptop sleeps, so a look that fell due then comes this soon after.
const STEP: Duration = Duration::from_millis(200);

/// What a `lease get`'s warning line has before its text (lease-api.md, Output).
const WARNING: &str = ": warning: ";

const NO_REASON: &str = "The lease gives no reason yet.";
const IS_READY: &str = "The lease is ready.";
const HAS_ENDED: &str = "The lease has ended.";
const NO_BOARD: &str = "The host runs and has had no board connection for 15 minutes.";
const CONNECTED: &str = "The board is connected.";
const NO_READY_LEASE: &str = "The host has no ready lease any more.";
const NOT_RUNNING: &str = "The host does not run.";

/// A holder the keeper tracks, as a look needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    /// Its host's name (keeper.md, A host's key and name).
    pub host: String,
    /// The time, on the keeper's monotonic clock, from which the keeper tracks it.
    pub since: Duration,
}

/// The keeper's seam for its looks at the leases that wait and at the boards. The real one is
/// [`ThreadWaitingChecks`]; a test of the loop gives one that starts nothing.
pub trait WaitingChecks {
    /// Tells the thread which holders the keeper tracks, and starts it at the first call. Returns at
    /// once.
    fn start(&self, setup: &IdleSetup, boards: &[Board]);
    /// The keeper is ending: ends a program under way at once with its tree, starts no other, and waits
    /// for the thread.
    fn end(&self);
}

/// What the loop's thread and the looks' thread share.
struct Shared {
    boards: Mutex<Vec<Board>>,
    /// Set with `boards` locked, so that a thread about to wait on `wake` cannot miss it.
    ending: AtomicBool,
    wake: Condvar,
}

/// The real [`WaitingChecks`]: one thread for the keeper's life, which owns a copy of the setup and
/// shares the runner and the clock.
pub struct ThreadWaitingChecks {
    runner: Arc<dyn IdleRunner + Send + Sync>,
    clock: Arc<dyn Clock + Send + Sync>,
    shared: Arc<Shared>,
    /// Whether the thread's failed start has been said, until one succeeds.
    said_not_started: AtomicBool,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl ThreadWaitingChecks {
    /// The keeper's looks over `runner` and `clock`, which MUST be the clock the loop tracks holders by.
    pub fn new(
        runner: Arc<dyn IdleRunner + Send + Sync>,
        clock: Arc<dyn Clock + Send + Sync>,
    ) -> ThreadWaitingChecks {
        ThreadWaitingChecks {
            runner,
            clock,
            shared: Arc::new(Shared {
                boards: Mutex::new(Vec::new()),
                ending: AtomicBool::new(false),
                wake: Condvar::new(),
            }),
            said_not_started: AtomicBool::new(false),
            thread: Mutex::new(None),
        }
    }

    /// A thread that the system could not start. The next call tries again, so the line is written once
    /// for the whole run of failures.
    pub(crate) fn not_started(&self, setup: &IdleSetup, e: &io::Error) {
        if self.said_not_started.load(Ordering::SeqCst) {
            return;
        }
        let reason = format!(
            "The look at the waiting leases could not be started: {}",
            windows_error(e)
        );
        let said = failed(&setup.state_dir, &*self.clock, &reason);
        self.said_not_started.store(said, Ordering::SeqCst);
    }
}

impl WaitingChecks for ThreadWaitingChecks {
    fn start(&self, setup: &IdleSetup, boards: &[Board]) {
        if self.shared.ending.load(Ordering::SeqCst) {
            return;
        }
        *locked(&self.shared.boards) = boards.to_vec();
        let mut thread = locked(&self.thread);
        if thread.is_some() {
            return;
        }
        let own = setup.clone();
        let (runner, clock) = (Arc::clone(&self.runner), Arc::clone(&self.clock));
        let shared = Arc::clone(&self.shared);
        let started = std::thread::Builder::new()
            .name("agentspace-keeper-waiting".to_string())
            .spawn(move || looks(&own, &*clock, &*runner, &shared));
        match started {
            Ok(handle) => {
                *thread = Some(handle);
                self.said_not_started.store(false, Ordering::SeqCst);
            }
            Err(e) => self.not_started(setup, &e),
        }
    }

    fn end(&self) {
        {
            let _boards = locked(&self.shared.boards);
            self.shared.ending.store(true, Ordering::SeqCst);
        }
        self.shared.wake.notify_all();
        let thread = locked(&self.thread).take();
        if let Some(thread) = thread {
            let _ = thread.join();
        }
    }
}

/// `idle failed step=waiting reason=<reason>` in `idle.log`. Says whether it was written.
fn failed(state_dir: &Path, clock: &dyn Clock, reason: &str) -> bool {
    guarded(|| write_line(state_dir, clock, &failed_text(Step::Waiting, None, reason)))
        .unwrap_or(false)
}

/// The thread: a look, then the wait for the next, until the keeper ends. A panic in a look is one line,
/// and the next look comes as ever.
fn looks(setup: &IdleSetup, clock: &dyn Clock, runner: &dyn IdleRunner, shared: &Shared) {
    let mut look = Look::new();
    loop {
        let began = guarded(|| clock.monotonic()).ok();
        let boards = || locked(&shared.boards).clone();
        if let Err(message) = guarded(|| look.run(setup, clock, runner, &shared.ending, &boards)) {
            let reason = format!("The look at the waiting leases stopped on an error: {message}");
            let _ = failed(&setup.state_dir, clock, &reason);
        }
        if !wait(clock, shared, began) {
            return;
        }
    }
}

/// Waits until [`TRY_EVERY`] after `began`, or after now when that is not known. Says whether the keeper
/// goes on; its end wakes the thread at once.
fn wait(clock: &dyn Clock, shared: &Shared, mut began: Option<Duration>) -> bool {
    let mut boards = locked(&shared.boards);
    loop {
        if shared.ending.load(Ordering::SeqCst) {
            return false;
        }
        let left = guarded(|| clock.monotonic()).map_or(TRY_EVERY, |now| {
            TRY_EVERY.saturating_sub(now.saturating_sub(*began.get_or_insert(now)))
        });
        if left.is_zero() {
            return true;
        }
        boards = shared
            .wake
            .wait_timeout(boards, left.min(STEP))
            .unwrap_or_else(PoisonError::into_inner)
            .0;
    }
}

/// What one look needs from the last.
pub(crate) struct Look {
    said: Attention,
    /// From when each host with a `ready` lease and no board connection counts as running without one, by
    /// its name: when a look first saw it so, or the last answer that it did not run.
    boardless: HashMap<String, Duration>,
    /// When the last `status -All` of a look was asked for.
    asked: Option<Duration>,
}

impl Look {
    pub(crate) fn new() -> Look {
        Look {
            said: Attention::new(&[Word::Waiting, Word::NoBoard]),
            boardless: HashMap::new(),
            asked: None,
        }
    }

    /// One look, until it ends or `ending` is set. `boards` gives the holders the keeper tracks when it
    /// is called, since the calls before it can take minutes.
    pub(crate) fn run(
        &mut self,
        setup: &IdleSetup,
        clock: &dyn Clock,
        runner: &dyn IdleRunner,
        ending: &AtomicBool,
        boards: &dyn Fn() -> Vec<Board>,
    ) {
        if !ending.load(std::sync::atomic::Ordering::Relaxed)
            && crate::attention::limits(&setup.home, &setup.state_dir, clock).is_err()
        {
            let _ = failed(
                &setup.state_dir,
                clock,
                "The limit questions could not be delivered.",
            );
        }
        let programs = Check {
            setup,
            clock,
            runner,
            ending,
        };
        let Some(reasons) = tries(&programs) else {
            return;
        };
        let Some(mut leases) = read_leases(setup) else {
            return;
        };
        // While the log cannot be read, nothing is said, and the next look tries again.
        let _ = self.said.load(&setup.state_dir);
        self.waiting(&programs, &leases, &reasons);
        leases.retain(|r| r.state == "ready");
        let hosts = live_hosts(&leases, clock.utc_now_ms());
        self.boards(&programs, &hosts, &boards());
    }

    /// Step 3: the leases that have waited for 15 minutes, and those that no longer wait.
    fn waiting(&mut self, at: &Check, leases: &[Record], reasons: &HashMap<String, String>) {
        let dir = &at.setup.state_dir;
        let now = at.clock.utc_now_ms();
        for thing in self.said.open(Word::Waiting) {
            let record = leases.iter().find(|r| r.id == thing.lease);
            if record.is_some_and(|r| r.state == "pending") {
                continue;
            }
            // One that became ready and has expired since, as one can while the laptop sleeps, has ended.
            let is_ready =
                record.is_some_and(|r| !live_hosts(std::slice::from_ref(r), now).is_empty());
            let why = if is_ready { IS_READY } else { HAS_ENDED };
            self.said
                .over(dir, at.clock, Word::Waiting, &thing.lease, why);
        }
        for r in leases.iter().filter(|r| r.state == "pending") {
            let long = agentspace_state::parse_time(&r.created_at).is_some_and(|created| {
                let age = now.saturating_sub(created.saturating_mul(1000));
                u64::try_from(age).is_ok_and(|age| Duration::from_millis(age) >= ATTENTION_AFTER)
            });
            // One with no answer in this look, such as one made while it ran, is the next look's.
            let Some(reason) = reasons.get(&r.id).filter(|_| long) else {
                continue;
            };
            let thing = Thing {
                word: Word::Waiting,
                lease: r.id.clone(),
                project: r.project.clone(),
                host: agentspace_hosts::lease_key(r).host_name(),
            };
            self.said.begin(dir, at.clock, &thing, reason);
        }
    }

    /// Step 4: the hosts with a live `ready` lease, `hosts`, and whether each has a board connection.
    fn boards(&mut self, at: &Check, hosts: &[HostLeases], boards: &[Board]) {
        let dir = &at.setup.state_dir;
        let now = at.clock.monotonic();
        self.boardless
            .retain(|name, _| hosts.iter().any(|h| h.name == *name));
        for thing in self.said.open(Word::NoBoard) {
            if !hosts.iter().any(|h| h.name == thing.host) {
                self.said
                    .over(dir, at.clock, Word::NoBoard, &thing.host, NO_READY_LEASE);
            }
        }
        let mut due: Vec<&HostLeases> = Vec::new();
        for host in hosts {
            let held = |b: &Board| b.host == host.name && now.saturating_sub(b.since) > BOARD_HELD;
            if boards.iter().any(held) {
                self.boardless.remove(&host.name);
                self.said
                    .over(dir, at.clock, Word::NoBoard, &host.name, CONNECTED);
                continue;
            }
            let since = *self.boardless.entry(host.name.clone()).or_insert(now);
            if now.saturating_sub(since) >= BOARD_ASK_EVERY {
                due.push(host);
            }
        }
        let asked_lately = self
            .asked
            .is_some_and(|last| now.saturating_sub(last) < BOARD_ASK_EVERY);
        if due.is_empty() || asked_lately {
            return;
        }
        self.asked = Some(now);
        let Ok((_, reported)) = at.status_all() else {
            return;
        };
        let answered = at.clock.monotonic();
        for host in due {
            match reported
                .iter()
                .find(|r| r.name == host.name)
                .map(|r| r.state)
            {
                Some(Reported::Running) => {
                    let since = self.boardless.get(&host.name).copied();
                    if since.is_some_and(|s| answered.saturating_sub(s) >= ATTENTION_AFTER) {
                        let thing = Thing {
                            word: Word::NoBoard,
                            lease: host.ids.first().cloned().unwrap_or_default(),
                            project: host.key.project.clone(),
                            host: host.name.clone(),
                        };
                        self.said.begin(dir, at.clock, &thing, NO_BOARD);
                    }
                }
                // A call for this host failed, so the report says nothing of it.
                Some(Reported::Missing) => {}
                Some(Reported::Stopped | Reported::Other) | None => {
                    self.said
                        .over(dir, at.clock, Word::NoBoard, &host.name, NOT_RUNNING);
                    let _ = self.boardless.insert(host.name.clone(), answered);
                }
            }
        }
    }
}

/// The lease state file's leases, read without a lock, or `None` when it cannot be read. The
/// proof-of-life check is the one that says so.
fn read_leases(setup: &IdleSetup) -> Option<Vec<Record>> {
    agentspace_state::read(&setup.state_dir)
        .ok()
        .map(|file| file.leases)
}

/// Steps 1 and 2: one `lease get` for each `pending` lease, in the file's order, and by its ID what each
/// says of why it waits. `None` when the look ends here: the file could not be read, or the keeper is
/// ending.
fn tries(at: &Check) -> Option<HashMap<String, String>> {
    let is_pending = |r: &Record| r.state == "pending";
    let mut reasons = HashMap::new();
    for lease in read_leases(at.setup)?.into_iter().filter(is_pending) {
        let mut current = read_leases(at.setup)?.into_iter();
        if !current.any(|r| r.id == lease.id && is_pending(&r)) {
            continue;
        }
        let reason = match at.lease_get(&lease.id) {
            Ok(run) => reason_of(&run),
            Err(NoAnswer::Failed(why)) => why,
            Err(NoAnswer::Ending) => return None,
        };
        reasons.insert(lease.id, reason);
    }
    Some(reasons)
}

/// Why a lease waits, by its `lease get`: the text of its last warning line, or what its exit says.
fn reason_of(run: &IdleRun) -> String {
    let stderr = String::from_utf8_lossy(&run.stderr);
    let warning = stderr
        .lines()
        .rev()
        .find_map(|line| line.split_once(WARNING));
    match (warning, run.exit) {
        (Some((_, text)), _) => text.to_string(),
        (None, 0) => NO_REASON.to_string(),
        (None, code) => format!("lease get exited {code}."),
    }
}
