//! `create --wait` and `get --wait`, against a fake driver in throwaway folders, with a stand-in
//! clock that only a stand-in sleep moves, so no test waits in real time (lease-api.md, `create`,
//! `get`, Command lines and Environment; D153 F2, D156 T5 and T6).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. Each test names the plant of
//! this story's run it MUST fail on, as `(plant <tag>)`, or says that no plant is named for it,
//! though a plant aimed at another rule MAY break it too.

use std::fs::OpenOptions;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use agentspace_driver_api::{DiskFault, DiskWhy, SetupCause as Cause};
use agentspace_driver_ec2::Ec2Driver;
use agentspace_hosts::{
    HostKey, RunLock, SetupCause, host_dir_keyed, remove_run_note, run_is_running_keyed,
    try_run_lock_keyed, write_run_note,
};

use super::*;

#[path = "../../../../agentspace-hosts/tests/common/free_within.rs"]
mod free_within;
use free_within::{FREE_WITHIN, free_within};

/// The most sleeps a run here MAY take: a wait that ignores its bound is stopped by a panic, which
/// the run reports as `internal`, rather than spinning for ever.
const MOST_SLEEPS: u32 = 1000;

/// What one run with the stand-in clock did.
pub(super) struct Waited {
    pub(super) out: Outcome,
    /// How many times the run slept, and for how long in all.
    pub(super) sleeps: u32,
    slept: Duration,
    /// Every variable name the run read, in order.
    read: Vec<String>,
}

/// Runs `args` in `env`, with `extra` variables added, the fake drivers given, and a clock that
/// starts at `NOW` and moves only when the run sleeps, by the time it sleeps.
fn run_waiting(
    env: &Env,
    args: &[&str],
    drivers: &[Box<dyn Driver>],
    ids: &[&str],
    extra: &[(&str, &str)],
) -> Waited {
    run_waiting_on(&Rc::new(Cell::new(NOW)), env, args, drivers, ids, extra)
}

/// [`run_waiting`], on the clock given, which the test's fake driver MAY also move.
pub(super) fn run_waiting_on(
    clock: &Rc<Cell<i64>>,
    env: &Env,
    args: &[&str],
    drivers: &[Box<dyn Driver>],
    ids: &[&str],
    extra: &[(&str, &str)],
) -> Waited {
    let step = |now: i64, d: Duration| now + i64::try_from(d.as_secs()).unwrap();
    run_waiting_stepped(clock, env, args, drivers, ids, extra, &step)
}

/// [`run_waiting_on`], with `step` giving the clock after each sleep from the clock before it and
/// the time slept.
pub(super) fn run_waiting_stepped(
    clock: &Rc<Cell<i64>>,
    env: &Env,
    args: &[&str],
    drivers: &[Box<dyn Driver>],
    ids: &[&str],
    extra: &[(&str, &str)],
    step: &dyn Fn(i64, Duration) -> i64,
) -> Waited {
    let ids: RefCell<Vec<String>> =
        RefCell::new(ids.iter().rev().map(|s| (*s).to_owned()).collect());
    let mut vars = env.vars.clone();
    for (name, value) in extra {
        vars.insert((*name).to_owned(), OsString::from(*value));
    }
    let read = RefCell::new(Vec::new());
    let var = |name: &str| {
        read.borrow_mut().push(name.to_owned());
        vars.get(name).cloned()
    };
    let sleeps = Cell::new(0u32);
    let slept = Cell::new(Duration::ZERO);
    let now = || clock.get();
    let sleep = |d: Duration| {
        sleeps.set(sleeps.get() + 1);
        assert!(
            sleeps.get() < MOST_SLEEPS,
            "The wait did not keep its bound"
        );
        slept.set(slept.get() + d);
        clock.set(step(clock.get(), d));
    };
    let new_id = || ids.borrow_mut().pop().unwrap_or_default();
    let world = World {
        var: &var,
        cwd: Some(env.dir.path()),
        own_exe: &env.own_exe,
        now: &now,
        sleep: &sleep,
        reach_bound: std::time::Duration::from_secs(60),
        new_id: &new_id,
        drivers,
        token: &crate::commands::NoTokenStep,
        talk: &env.talk,
    };
    let args: Vec<OsString> = args.iter().map(OsString::from).collect();
    let out = execute_in(&args, &world);
    Waited {
        out,
        sleeps: sleeps.get(),
        slept: slept.get(),
        read: read.into_inner(),
    }
}

/// Whether the lease state lock is free: `leases.lock` opened and locked, then let go. It is tried
/// again for up to [`FREE_WITHIN`] before it says held (see [`free_within`]).
pub(super) fn lock_is_free(state_dir: &Path) -> bool {
    free_within(FREE_WITHIN, || {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(state_dir.join("leases.lock"))
            .is_ok_and(|f| f.try_lock().is_ok())
    })
}

/// A fake driver named `fake`, whose `check_pending` counts its calls in `checks`, sets `locked` to
/// 1 at the first call that finds the lease state lock held, and on the call numbered `ready_at`,
/// when given, rewrites lease `id`'s record to `ready`, as a run's place_pending would; on the call
/// numbered `gone_at` it removes every record. Once the lock was found held, no later call tries
/// it, so a wait that keeps the lock fails its test soon.
struct Checks {
    checks: Rc<Cell<u32>>,
    locked: Rc<Cell<u32>>,
}

fn checking(
    env: &Env,
    log: &Log,
    placed: Option<Placed>,
    ready_at: Option<u32>,
    gone_at: Option<u32>,
) -> (Vec<Box<dyn Driver>>, Checks) {
    checking_placing(env, log, placed, ready_at, gone_at, Box::new(|| {}))
}

/// [`checking`], with `on_place` run inside the fake's `place`.
fn checking_placing(
    env: &Env,
    log: &Log,
    placed: Option<Placed>,
    ready_at: Option<u32>,
    gone_at: Option<u32>,
    on_place: Box<dyn Fn()>,
) -> (Vec<Box<dyn Driver>>, Checks) {
    let (fake, checks) = checking_fake(env, log, placed, ready_at, gone_at, on_place);
    (vec![Box::new(fake)], checks)
}

/// [`checking_placing`]'s driver, for a test to change before it is boxed.
fn checking_fake(
    env: &Env,
    log: &Log,
    placed: Option<Placed>,
    ready_at: Option<u32>,
    gone_at: Option<u32>,
    on_place: Box<dyn Fn()>,
) -> (Fake, Checks) {
    let checks = Rc::new(Cell::new(0u32));
    let locked = Rc::new(Cell::new(0u32));
    let state_dir = env.state_dir();
    let (c, l) = (checks.clone(), locked.clone());
    let mut fake = Fake::new("fake", log);
    if let Some(placed) = placed {
        fake.placed = placed;
    }
    fake.on_place = on_place;
    fake.on_check = Box::new(move || {
        c.set(c.get() + 1);
        if l.get() == 0 && !lock_is_free(&state_dir) {
            l.set(1);
        }
        let file = agentspace_state::read(&state_dir).unwrap();
        let mut leases = file.leases;
        if Some(c.get()) == ready_at {
            for r in leases.iter_mut().filter(|r| r.state == "pending") {
                let alias = format!("agentspace-{}-{}", r.project, &r.id[..8]);
                *r = Record {
                    state: "ready".to_owned(),
                    expires_at: Some(format_time(NOW + 3000)),
                    ssh: Some(Ssh {
                        host_alias: alias,
                        user: "ubuntu".to_owned(),
                    }),
                    ..r.clone()
                };
            }
        }
        if Some(c.get()) == gone_at {
            leases.clear();
        }
        let bytes = serialize(&StateFile { leases }).unwrap();
        std::fs::write(state_dir.join("leases.json"), bytes).unwrap();
    });
    (fake, Checks { checks, locked })
}

fn pending_a(env: &Env) {
    env.put(vec![record(ID_A, "pending", Some("fake"))]);
}

// ---- get --wait ---------------------------------------------------------------------------------

/// A lease that is not `pending` is printed at once: no sleep and no check. No plant is named for
/// it.
#[test]
fn get_wait_of_a_lease_that_is_not_pending_returns_at_once() {
    for state in ["ready", "released", "unsatisfiable"] {
        let env = Env::new();
        env.put(vec![record(ID_A, state, Some("fake"))]);
        let log = Log::default();
        let (drivers, checks) = checking(&env, &log, None, None, None);
        let w = run_waiting(&env, &["lease", "get", ID_A, "--wait"], &drivers, &[], &[]);
        assert_eq!(doc(&w.out)["state"], state);
        assert_eq!(w.sleeps, 0, "{state}");
        assert_eq!(checks.checks.get(), 0, "{state}");
    }
}

/// A `pending` lease that its driver's check makes `ready` on the third check is printed `ready`,
/// exit 0, after three polls of 5 seconds each; the lease state lock was free at every check.
/// (plants P-d, P-e)
#[test]
fn get_wait_polls_a_pending_lease_until_it_is_ready() {
    let env = Env::new();
    pending_a(&env);
    let log = Log::default();
    let (drivers, checks) = checking(&env, &log, None, Some(3), None);
    let w = run_waiting(&env, &["lease", "get", "--wait", ID_A], &drivers, &[], &[]);
    let d = doc(&w.out);
    assert_eq!(d["state"], "ready");
    assert_eq!(d["id"], ID_A);
    assert_eq!(checks.checks.get(), 3);
    assert_eq!(w.sleeps, 3);
    assert_eq!(w.slept, Duration::from_secs(15));
    assert_eq!(checks.locked.get(), 0, "The wait took the lease state lock");
}

/// A lease still `pending` at the bound, 1800 seconds by default, is printed `pending` with exit 0,
/// after 361 polls of 5 seconds and 362 checks: one at each read, the read at the bound polling
/// again and the last 5 seconds past it (D156 T12). (plant P-e)
#[test]
fn get_wait_of_a_lease_still_pending_at_the_bound_prints_it_pending_with_exit_0() {
    let env = Env::new();
    pending_a(&env);
    let log = Log::default();
    let (drivers, checks) = checking(&env, &log, None, None, None);
    let w = run_waiting(&env, &["lease", "get", ID_A, "--wait"], &drivers, &[], &[]);
    assert_eq!(w.out.exit_code, 0);
    assert_eq!(doc(&w.out)["state"], "pending");
    assert_eq!(w.sleeps, 361);
    assert_eq!(w.slept, Duration::from_secs(1805));
    assert_eq!(checks.checks.get(), 362);
}

/// `AGENTSPACE_WAIT_SECONDS` is whole seconds from 1 to 1800; unset or empty is 1800 (D156 T6). A
/// value that is set but outside 1 to 1800, or not whole seconds, is read as unset, 1800 (D156
/// T6). The wait ends at the first read more than the bound past the start (D156 T12), so a bound
/// that is a whole number of polls takes one poll more.
/// (plant P-e)
#[test]
fn the_bound_is_agentspace_wait_seconds_and_1800_when_it_is_unset_or_empty() {
    for (value, sleeps) in [
        (Some("1"), 1),
        (Some("5"), 2),
        (Some("6"), 2),
        (Some("10"), 3),
        (Some("900"), 181),
        (Some("1800"), 361),
        (Some(""), 361),
        (None, 361),
        (Some("0"), 361),
        (Some("1801"), 361),
        (Some("-5"), 361),
        (Some(" 5"), 361),
        (Some("5s"), 361),
    ] {
        let env = Env::new();
        pending_a(&env);
        let log = Log::default();
        let (drivers, _) = checking(&env, &log, None, None, None);
        let extra: Vec<(&str, &str)> = value
            .map(|v| vec![("AGENTSPACE_WAIT_SECONDS", v)])
            .unwrap_or_default();
        let w = run_waiting(
            &env,
            &["lease", "get", ID_A, "--wait"],
            &drivers,
            &[],
            &extra,
        );
        assert_eq!(doc(&w.out)["state"], "pending", "{value:?}");
        assert_eq!(w.sleeps, sleeps, "{value:?}");
    }
}

/// A command without `--wait` never reads `AGENTSPACE_WAIT_SECONDS` and never sleeps: `get` of a
/// `pending` lease checks it once, and `create` of a `pending` answer returns at once. One with
/// `--wait` reads it. No plant is named for it.
#[test]
fn a_command_without_wait_never_reads_the_bound_or_sleeps() {
    let env = Env::new();
    pending_a(&env);
    let log = Log::default();
    let (drivers, checks) = checking(&env, &log, Some(Placed::Pending), None, None);
    let w = run_waiting(&env, &["lease", "get", ID_A], &drivers, &[], &[]);
    assert_eq!(doc(&w.out)["state"], "pending");
    assert_eq!((w.sleeps, checks.checks.get()), (0, 1));
    assert!(!w.read.iter().any(|n| n == "AGENTSPACE_WAIT_SECONDS"));

    let w = run_waiting(
        &env,
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
        ],
        &drivers,
        &[ID_B],
        &[],
    );
    assert_eq!(doc(&w.out)["state"], "pending");
    assert_eq!((w.sleeps, checks.checks.get()), (0, 1));
    assert!(!w.read.iter().any(|n| n == "AGENTSPACE_WAIT_SECONDS"));

    let w = run_waiting(
        &env,
        &["lease", "get", ID_A, "--wait"],
        &drivers,
        &[],
        &[("AGENTSPACE_WAIT_SECONDS", "1")],
    );
    assert!(w.read.iter().any(|n| n == "AGENTSPACE_WAIT_SECONDS"));
}

/// The wait never takes the lease state lock: with the lock held by the test for the whole run,
/// `get --wait` still polls to its bound and prints the `pending` lease, exit 0. (plant P-d)
#[test]
fn get_wait_never_takes_the_lease_state_lock() {
    let env = Env::new();
    pending_a(&env);
    let log = Log::default();
    let (drivers, checks) = checking(&env, &log, None, None, None);
    let held = agentspace_state::lock(&env.state_dir()).unwrap();
    let w = run_waiting(
        &env,
        &["lease", "get", ID_A, "--wait"],
        &drivers,
        &[],
        &[("AGENTSPACE_WAIT_SECONDS", "10")],
    );
    drop(held);
    assert_eq!(
        w.out.exit_code,
        0,
        "{}",
        String::from_utf8_lossy(&w.out.stderr)
    );
    assert_eq!(doc(&w.out)["state"], "pending");
    assert_eq!((w.sleeps, checks.checks.get()), (3, 4));
}

/// A lease removed by hand during the wait is `get`'s `not_found`, exit 3. No plant is named for
/// it.
#[test]
fn a_lease_removed_during_the_wait_is_not_found() {
    let env = Env::new();
    pending_a(&env);
    let log = Log::default();
    let (drivers, _) = checking(&env, &log, None, None, Some(2));
    let w = run_waiting(&env, &["lease", "get", ID_A, "--wait"], &drivers, &[], &[]);
    assert_eq!(w.out.exit_code, 3);
    let e = err(&w.out);
    assert_eq!(e["code"], "not_found");
    assert_eq!(e["lease_id"], ID_A);
    assert_eq!(w.sleeps, 2);
}

// ---- create --wait ------------------------------------------------------------------------------

/// `create --wait` whose answer is `pending` polls the new lease as `get --wait` does, until a
/// check makes it `ready`: two checks and two sleeps here, with the lease state lock free at each
/// check, since the create let it go first. (plants P-d, P-g)
#[test]
fn create_wait_polls_a_pending_answer_until_it_is_ready() {
    let env = Env::new();
    let log = Log::default();
    let (drivers, checks) = checking(&env, &log, Some(Placed::Pending), Some(2), None);
    let w = run_waiting(
        &env,
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
            "--wait",
        ],
        &drivers,
        &[ID_A],
        &[],
    );
    let d = doc(&w.out);
    assert_eq!(d["state"], "ready");
    assert_eq!(d["id"], ID_A);
    assert_eq!(checks.checks.get(), 2);
    assert_eq!(w.sleeps, 2);
    assert_eq!(checks.locked.get(), 0, "The wait held the lease state lock");
    assert_eq!(env.records()[0].state, "ready");
}

/// `create --wait` of a `pending` answer still `pending` at its bound prints it `pending`, exit 0,
/// the bound counted from the command's start. (plants P-e, P-g)
#[test]
fn create_wait_of_a_lease_still_pending_at_the_bound_prints_it_pending() {
    let env = Env::new();
    let log = Log::default();
    let (drivers, checks) = checking(&env, &log, Some(Placed::Pending), None, None);
    let w = run_waiting(
        &env,
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--wait",
            "--project",
            "demo",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
        ],
        &drivers,
        &[ID_A],
        &[("AGENTSPACE_WAIT_SECONDS", "12")],
    );
    assert_eq!(w.out.exit_code, 0);
    assert_eq!(doc(&w.out)["state"], "pending");
    assert_eq!((w.sleeps, checks.checks.get()), (3, 4));
}

/// `create --wait`'s bound is counted from the command's start, not from the end of its create: a
/// place that takes 600 seconds of the stand-in clock leaves 1200 of the 1800, so a lease still
/// `pending` is polled 241 times, not 361, and checked 242 times, the read at the bound polling
/// again (D156 T12). (plant P-i, rr13's edit: the start read after the create, which polls 361
/// times)
#[test]
fn create_wait_counts_its_bound_from_the_commands_start() {
    let env = Env::new();
    let log = Log::default();
    let clock = Rc::new(Cell::new(NOW));
    let c = clock.clone();
    let (drivers, checks) = checking_placing(
        &env,
        &log,
        Some(Placed::Pending),
        None,
        None,
        Box::new(move || c.set(c.get() + 600)),
    );
    let w = run_waiting_on(
        &clock,
        &env,
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
            "--wait",
        ],
        &drivers,
        &[ID_A],
        &[],
    );
    assert_eq!(w.out.exit_code, 0);
    assert_eq!(doc(&w.out)["state"], "pending");
    assert_eq!(w.slept, Duration::from_secs(1205));
    assert_eq!((w.sleeps, checks.checks.get()), (241, 242));
    assert_eq!(clock.get(), NOW + 1805);
}

/// The wait MUST NOT end before its bound (D156 T12): with the command begun at 100 seconds past
/// `NOW` and a bound of 6, a lease that stays `pending` is read again at 106, exactly the bound,
/// and polled again there; the read at 107, past the bound, prints it `pending`, exit 0. Shown for
/// `get --wait` and `create --wait`, on a clock that each sleep moves to the next read's second.
/// (plant P-j: `>` put back to `>=` at show.rs's `now.saturating_sub(begun) > bound`, which ends
/// the wait at 106, after one sleep)
#[test]
fn a_read_at_exactly_the_bound_polls_again() {
    for create in [false, true] {
        let env = Env::new();
        if !create {
            pending_a(&env);
        }
        let log = Log::default();
        let placed = create.then_some(Placed::Pending);
        let (drivers, checks) = checking(&env, &log, placed, None, None);
        let begun = NOW + 100;
        let clock = Rc::new(Cell::new(begun));
        let reads = RefCell::new(vec![begun + 7, begun + 6]);
        let step = |_: i64, _: Duration| reads.borrow_mut().pop().expect("A third sleep");
        let args: &[&str] = if create {
            &[
                "lease",
                "create",
                "--host",
                "architect",
                "--project",
                "demo",
                "--platform",
                "linux/arm64",
                "--size",
                "m",
                "--wait",
            ]
        } else {
            &["lease", "get", ID_A, "--wait"]
        };
        let w = run_waiting_stepped(
            &clock,
            &env,
            args,
            &drivers,
            &[ID_A],
            &[("AGENTSPACE_WAIT_SECONDS", "6")],
            &step,
        );
        assert_eq!(
            w.out.exit_code,
            0,
            "{create}: {}",
            String::from_utf8_lossy(&w.out.stderr)
        );
        assert_eq!(doc(&w.out)["state"], "pending", "{create}");
        assert_eq!(doc(&w.out)["id"], ID_A, "{create}");
        assert_eq!(
            (w.sleeps, checks.checks.get()),
            (2, 3),
            "{create}: the read at the bound ended the wait"
        );
        assert_eq!(clock.get(), begun + 7, "{create}");
    }
}

/// `create --wait` whose answer is `ready` or `unsatisfiable`, or that fails, returns at once:
/// no check and no sleep. No plant is named for it.
#[test]
fn create_wait_of_an_answer_that_is_not_pending_does_not_poll() {
    for placed in [
        None,
        Some(Placed::Unsatisfiable {
            reasons: vec![agentspace_driver_api::Reason {
                code: "no_capacity",
                message: "No capacity can be found for project 'demo'.".to_owned(),
            }],
        }),
    ] {
        let env = Env::new();
        let log = Log::default();
        let (drivers, checks) = checking(&env, &log, placed.clone(), None, None);
        let w = run_waiting(
            &env,
            &[
                "lease",
                "create",
                "--host",
                "architect",
                "--project",
                "demo",
                "--platform",
                "linux/arm64",
                "--size",
                "m",
                "--wait",
            ],
            &drivers,
            &[ID_A],
            &[],
        );
        let d = doc(&w.out);
        assert_ne!(d["state"], "pending");
        assert_eq!((w.sleeps, checks.checks.get()), (0, 0), "{placed:?}");
    }
    // A create that fails, here for a project that is not valid, returns its error at once.
    let env = Env::new();
    let log = Log::default();
    let (drivers, checks) = checking(&env, &log, Some(Placed::Pending), None, None);
    let w = run_waiting(
        &env,
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "Not Valid!",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
            "--wait",
        ],
        &drivers,
        &[ID_A],
        &[],
    );
    assert_eq!(w.out.exit_code, 2);
    assert_eq!((w.sleeps, checks.checks.get()), (0, 0));
}

// ---- A setup AWS refused (D195 R4; #0509) -------------------------------------------------------

/// The line for a refused setup, as stderr holds it.
fn refused_text(sub: &str) -> String {
    told(sub, REFUSED)
}

/// The one warning line whose end is `rest`, as stderr holds it.
fn told(sub: &str, rest: &str) -> String {
    format!("agentspace lease {sub}: warning: The lease's host is not ready: {rest}\n")
}

/// The end of a refusal's line, byte for byte as v1.13 wrote it.
const REFUSED: &str = "AWS refused a command that sets it up. agentspace's keeper can say why. The lease stays pending, and agentspace tries again by itself once that is put right.";

/// A driver whose `check_setup` answers a refusal once `check_pending` has been called `after`
/// times.
fn refusing(
    env: &Env,
    log: &Log,
    placed: Option<Placed>,
    after: u32,
) -> (Vec<Box<dyn Driver>>, Checks) {
    let (mut fake, checks) = checking_fake(env, log, placed, None, None, Box::new(|| {}));
    let made = checks.checks.clone();
    fake.on_setup = Box::new(move || {
        if made.get() >= after {
            SetupCheck::Failed(Cause::Refused)
        } else {
            SetupCheck::NotFailed
        }
    });
    (vec![Box::new(fake)], checks)
}

/// A refusal seen at the first read, or appearing while the command waits, ends `get --wait` and
/// `create --wait` at that read: the lease as it stands, `pending`, exit 0, one line on stderr, the
/// check still made at every read, and the lease not released. The first read asks after its check,
/// so a refusal there after 1 check is seen at once; one there after 3 is seen by the fourth read,
/// which asks before its own.
#[test]
fn a_refused_setup_ends_a_wait_with_the_lease_pending_and_one_line() {
    for create in [false, true] {
        for (after, reads) in [(1, 1), (3, 4)] {
            let env = Env::new();
            let log = Log::default();
            let (args, sub): (&[&str], _) = if create {
                (
                    &[
                        "lease",
                        "create",
                        "--host",
                        "architect",
                        "--project",
                        "demo",
                        "--platform",
                        "linux/arm64",
                        "--size",
                        "m",
                        "--wait",
                    ],
                    "create",
                )
            } else {
                pending_a(&env);
                (&["lease", "get", ID_A, "--wait"], "get")
            };
            let (drivers, checks) = refusing(&env, &log, create.then_some(Placed::Pending), after);
            let w = run_waiting(&env, args, &drivers, &[ID_A], &[]);
            let d = doc(&w.out);
            assert_eq!((&d["state"], &d["id"]), (&"pending".into(), &ID_A.into()));
            assert_eq!(
                String::from_utf8_lossy(&w.out.stderr),
                refused_text(sub),
                "{sub} {after}"
            );
            assert_eq!((w.sleeps, checks.checks.get()), (reads - 1, reads), "{sub}");
            assert!(!log_of(&log).iter().any(|l| l.contains("release")));
            assert_eq!(env.records()[0].state, "pending");
        }
    }
}

/// A plain `get` asks about the refusal before its check, which MAY start a new try, and a wait's
/// first read asks after it: with a driver whose refusal ends with the check, `get` warns and
/// `get --wait` does not.
#[test]
fn a_get_asks_about_the_refusal_before_its_check_and_a_waits_first_read_after_it() {
    for wait in [false, true] {
        let env = Env::new();
        pending_a(&env);
        let log = Log::default();
        let (mut fake, checks) = checking_fake(&env, &log, None, Some(3), None, Box::new(|| {}));
        let made = checks.checks.clone();
        fake.on_setup = Box::new(move || {
            if made.get() == 0 {
                SetupCheck::Failed(Cause::Refused)
            } else {
                SetupCheck::NotFailed
            }
        });
        let mut args = vec!["lease", "get", ID_A];
        if wait {
            args.push("--wait");
        }
        let w = run_waiting(&env, &args, &[Box::new(fake)], &[], &[]);
        let d = doc(&w.out);
        if wait {
            assert_eq!(d["state"], "ready");
            assert!(w.out.stderr.is_empty());
            assert_eq!(checks.checks.get(), 3);
        } else {
            assert_eq!(d["state"], "pending");
            assert_eq!(String::from_utf8_lossy(&w.out.stderr), refused_text("get"));
            assert_eq!((w.sleeps, checks.checks.get()), (0, 1));
        }
    }
}

/// A wait's later reads ask before their check: a refusal that appears while the command sleeps, and
/// that the next check would end by starting a new try, ends `get --wait` and `create --wait` at the
/// read after that sleep.
#[test]
fn a_refusal_that_the_next_check_would_end_still_ends_a_wait() {
    for create in [false, true] {
        let env = Env::new();
        let log = Log::default();
        let (args, sub): (&[&str], _) = if create {
            (
                &[
                    "lease",
                    "create",
                    "--host",
                    "architect",
                    "--project",
                    "demo",
                    "--platform",
                    "linux/arm64",
                    "--size",
                    "m",
                    "--wait",
                ],
                "create",
            )
        } else {
            pending_a(&env);
            (&["lease", "get", ID_A, "--wait"], "get")
        };
        let placed = create.then_some(Placed::Pending);
        let (mut fake, checks) = checking_fake(&env, &log, placed, None, None, Box::new(|| {}));
        let refused = Rc::new(Cell::new(false));
        let check = std::mem::replace(&mut fake.on_check, Box::new(|| {}));
        let ended = refused.clone();
        fake.on_check = Box::new(move || {
            check();
            ended.set(false);
        });
        let asked = refused.clone();
        fake.on_setup = Box::new(move || {
            if asked.get() {
                SetupCheck::Failed(Cause::Refused)
            } else {
                SetupCheck::NotFailed
            }
        });
        let slept = Cell::new(0u32);
        let step = |now: i64, d: Duration| {
            slept.set(slept.get() + 1);
            if slept.get() == 2 {
                refused.set(true);
            }
            now + i64::try_from(d.as_secs()).unwrap()
        };
        let clock = Rc::new(Cell::new(NOW));
        let w = run_waiting_stepped(&clock, &env, args, &[Box::new(fake)], &[ID_A], &[], &step);
        assert_eq!(doc(&w.out)["state"], "pending");
        assert_eq!(String::from_utf8_lossy(&w.out.stderr), refused_text(sub));
        assert_eq!((w.sleeps, checks.checks.get()), (2, 3), "{sub}");
    }
}

/// A start of a provisioning run that is only counted, and that answers an error once `refuse` is set.
#[derive(Default)]
struct Starts(AtomicU32, AtomicBool);

impl agentspace_detach::Detach for Starts {
    fn start(
        &self,
        _program: &Path,
        _args: &[&str],
        _cwd: &Path,
        _env: &[(&str, &std::ffi::OsStr)],
    ) -> Result<(), String> {
        self.0.fetch_add(1, Ordering::SeqCst);
        if self.1.load(Ordering::SeqCst) {
            return Err("Refused.".to_owned());
        }
        Ok(())
    }
}

/// The EC2 driver for what a `get --wait` asks of a pending lease, its sign-in aside, which it would
/// ask of the AWS CLI. Any other operation is not this test's.
struct Ec2Pending(Ec2Driver);

impl Driver for Ec2Pending {
    fn name(&self) -> &'static str {
        self.0.name()
    }
    fn place(&self, _: &Context, _: &PlaceRequest) -> Result<Placed, Failure> {
        unreachable!("A get places nothing")
    }
    fn renew(&self, _: &Context, _: &LeaseRef, _: u32) -> Result<Box<dyn Renewal>, Failure> {
        unreachable!("A get renews nothing")
    }
    fn check_release(&self, _: &Context, _: &LeaseRef) -> Result<(), Failure> {
        unreachable!("A get releases nothing")
    }
    fn release(&self, _: &Context, _: &LeaseRef) -> Result<(), Failure> {
        unreachable!("A get releases nothing")
    }
    fn check_pending(&self, ctx: &Context, lease: &LeaseRef) -> PendingCheck {
        self.0.check_pending(ctx, lease)
    }
    fn check_sign_in(&self, _: Option<&Path>, _: &dyn Fn(&str) -> Option<OsString>) -> SignIn {
        SignIn::Works
    }
    fn check_setup(
        &self,
        home: Option<&Path>,
        project: &str,
        platform: &str,
        host: Option<&str>,
    ) -> SetupCheck {
        self.0.check_setup(home, project, platform, host)
    }
}

/// `get --wait` through the EC2 driver, for a lease of a host whose last run began 6 minutes ago, so
/// that the driver's own rule makes a new run due as soon as that one has ended.
struct Ec2Wait {
    env: Env,
    starts: Arc<Starts>,
    key: HostKey,
    /// The driver's clock, which is the machine's.
    real: i64,
}

impl Ec2Wait {
    fn new() -> Ec2Wait {
        let mut env = Env::new();
        env.put(vec![record(ID_A, "pending", Some("ec2"))]);
        let operator = env.dir.path().join("operator.exe");
        std::fs::write(&operator, b"").unwrap();
        env.vars.insert(
            "AGENTSPACE_PROVISION_CMD".to_owned(),
            operator.into_os_string(),
        );
        let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let real = i64::try_from(since.as_secs()).unwrap();
        let registry = format!(
            r#"{{"version":0,"hosts":[{{"project":"demo","stack":"agentspace-host-demo","state":"creating","last_attempt_at":"{}"}}]}}"#,
            format_time(real - 360)
        );
        std::fs::write(env.state_dir().join("hosts.json"), registry).unwrap();
        let key = HostKey::linux_arm64("demo");
        std::fs::create_dir_all(host_dir_keyed(env.dir.path(), &key)).unwrap();
        Ec2Wait {
            env,
            starts: Arc::new(Starts::default()),
            key,
            real,
        }
    }

    fn home(&self) -> &Path {
        self.env.dir.path()
    }

    fn driver(&self) -> Ec2Driver {
        Ec2Driver::with_detach(self.starts.clone())
    }

    /// The driver's own answer now.
    fn setup(&self) -> SetupCheck {
        self.driver()
            .check_setup(Some(self.home()), "demo", "linux/arm64", None)
    }

    /// Runs the wait for a minute at most, with `on_sleep` run in each sleep, by its number.
    fn run(&self, on_sleep: &dyn Fn(u32)) -> Waited {
        let slept = Cell::new(0u32);
        let step = |now: i64, d: Duration| {
            slept.set(slept.get() + 1);
            on_sleep(slept.get());
            now + i64::try_from(d.as_secs()).unwrap()
        };
        run_waiting_stepped(
            &Rc::new(Cell::new(NOW)),
            &self.env,
            &["lease", "get", ID_A, "--wait"],
            &[Box::new(Ec2Pending(self.driver()))],
            &[],
            &[("AGENTSPACE_WAIT_SECONDS", "60")],
            &step,
        )
    }
}

/// Waits for a lock that was let go to read as free, and fails by its name if it does not (see
/// [`free_within`]).
fn comes_free(lock: &str, free: impl Fn() -> bool) {
    assert!(
        free_within(FREE_WITHIN, free),
        "{lock} is still held 2 seconds after it was let go"
    );
}

/// D195 R4, with the EC2 driver's own 5-minute rule: a run that took more than 5 minutes and was
/// then refused, while the command waited, ends the wait, though the next check starts a new run,
/// which makes the note old.
#[test]
fn a_run_refused_after_more_than_five_minutes_ends_the_wait() {
    let w = Ec2Wait::new();
    // The run is still going when the wait begins, so its first check starts none.
    let run: RefCell<Option<RunLock>> = RefCell::new(try_run_lock_keyed(w.home(), &w.key).unwrap());
    assert!(run.borrow().is_some());
    let waited = w.run(&|sleep| {
        if sleep == 2 {
            assert_eq!(w.starts.0.load(Ordering::SeqCst), 0);
            write_run_note(w.home(), &w.key, SetupCause::Refused, w.real - 2).unwrap();
            run.borrow_mut().take();
            // The next check tries each of these once, and on Unix another test's child MAY hold a
            // dropped lock from its fork until its exec.
            comes_free("The run's lock", || {
                !run_is_running_keyed(w.home(), &w.key).unwrap()
            });
            comes_free("hosts.lock", || {
                agentspace_hosts::try_lock(w.home()).unwrap().is_some()
            });
        }
    });
    assert_eq!(doc(&waited.out)["state"], "pending");
    assert_eq!(
        String::from_utf8_lossy(&waited.out.stderr),
        refused_text("get")
    );
    assert_eq!(waited.sleeps, 2);
    // The check of that same read started a new run, and the note no longer counts.
    assert_eq!(w.starts.0.load(Ordering::SeqCst), 1);
    assert_eq!(w.setup(), SetupCheck::Retrying(Cause::Refused));
}

/// D195 R4, with the same rule: a wait asked once the cause was put right, with the refused run's
/// note still there, starts a new run at its first check and does not end on the old note, then or
/// at a later read, before the new run has removed it or after.
#[test]
fn a_wait_whose_first_check_starts_a_new_run_does_not_end_on_the_old_note() {
    let w = Ec2Wait::new();
    write_run_note(w.home(), &w.key, SetupCause::Refused, w.real - 30).unwrap();
    assert_eq!(w.setup(), SetupCheck::Failed(Cause::Refused));
    let waited = w.run(&|sleep| {
        assert_eq!(w.starts.0.load(Ordering::SeqCst), 1);
        match sleep {
            3 => remove_run_note(w.home(), &w.key).unwrap(),
            5 => w.env.put(vec![record(ID_A, "ready", Some("ec2"))]),
            _ => {}
        }
    });
    assert_eq!(doc(&waited.out)["state"], "ready");
    assert!(waited.out.stderr.is_empty());
    assert_eq!(waited.sleeps, 5);
}

/// A plain `create` never says it, a lease that is not `pending` is never asked about, and a
/// driver that cannot tell, or panics, is no refusal.
#[test]
fn the_refusal_is_told_for_a_pending_lease_of_get_or_a_wait_alone() {
    let env = Env::new();
    let log = Log::default();
    let (drivers, _) = refusing(&env, &log, Some(Placed::Pending), 0);
    let w = run_waiting(
        &env,
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
        ],
        &drivers,
        &[ID_A],
        &[],
    );
    assert_eq!(doc(&w.out)["state"], "pending");
    assert!(w.out.stderr.is_empty());

    for state in ["ready", "released", "unsatisfiable"] {
        for args in [
            &["lease", "get", ID_A][..],
            &["lease", "get", ID_A, "--wait"],
        ] {
            env.put(vec![record(ID_A, state, Some("fake"))]);
            let w = run_waiting(&env, args, &drivers, &[], &[]);
            assert_eq!(doc(&w.out)["state"], state);
            assert!(w.out.stderr.is_empty(), "{state}");
        }
    }

    pending_a(&env);
    for answer in [(|| SetupCheck::Unsure) as fn() -> SetupCheck, || {
        panic!("check_setup panics")
    }] {
        let mut fake = Fake::new("fake", &log);
        fake.on_setup = Box::new(answer);
        let w = run_waiting(
            &env,
            &["lease", "get", ID_A, "--wait"],
            &[Box::new(fake)],
            &[],
            &[("AGENTSPACE_WAIT_SECONDS", "10")],
        );
        assert_eq!(doc(&w.out)["state"], "pending");
        assert!(w.out.stderr.is_empty());
        assert_eq!(w.sleeps, 3);
    }
}

/// A command that fails still writes its one error document and nothing before it, though the
/// refusal is there to tell.
#[test]
fn a_failed_command_writes_its_error_document_alone_beside_a_refusal() {
    let env = Env::new();
    pending_a(&env);
    let log = Log::default();
    let (drivers, _) = refusing(&env, &log, None, 0);
    let w = run_waiting(&env, &["lease", "get", ID_B, "--wait"], &drivers, &[], &[]);
    assert_eq!(w.out.exit_code, 3);
    // `err` parses the whole of stderr as one document.
    assert_eq!(err(&w.out)["code"], "not_found");
}

// ---- Why a lease stays pending (D197 W3 to W5; #0532) --------------------------------------------

/// Every cause of a failed try but [`Cause::NoNetwork`] and [`Cause::DiskFull`] ([`causes`] has both), with the end of its line when the last try failed for it, and when a
/// later one has begun since, each written out from lease-api.md's Output.
const CAUSES: [(Cause, &str, &str); 15] = [
    (
        Cause::Refused,
        REFUSED,
        "AWS refused a command in an earlier try at setting it up, and a new try has begun since. The lease stays pending.",
    ),
    (
        Cause::NotListed,
        "the last try at setting it up found that its project is not on agentspace's project list. The lease stays pending.",
        "an earlier try at setting it up found that its project is not on agentspace's project list, and a new try has begun since. The lease stays pending.",
    ),
    (
        Cause::NotApproved,
        "the last try at setting it up found that its project is not approved for the lease's platform. The lease stays pending.",
        "an earlier try at setting it up found that its project is not approved for the lease's platform, and a new try has begun since. The lease stays pending.",
    ),
    (
        Cause::Unreadable,
        "the last try at setting it up could not read agentspace's host records or project list. The lease stays pending.",
        "an earlier try at setting it up could not read agentspace's host records or project list, and a new try has begun since. The lease stays pending.",
    ),
    (
        Cause::Log,
        "the last try at setting it up failed at its log step. agentspace's keeper can say why. The lease stays pending. agentspace tries again by itself every 5 minutes, and agentspace lease get <id> --wait tries too.",
        "an earlier try at setting it up failed at its log step, and a new try has begun since. The lease stays pending.",
    ),
    (
        Cause::Record,
        "the last try at setting it up failed at its record step. agentspace's keeper can say why. The lease stays pending. agentspace tries again by itself every 5 minutes, and agentspace lease get <id> --wait tries too.",
        "an earlier try at setting it up failed at its record step, and a new try has begun since. The lease stays pending.",
    ),
    (
        Cause::BootDisk,
        "the last try at setting it up could not bring back its boot disk (boot-disk). agentspace's keeper can say why. The lease stays pending. agentspace tries again by itself every 5 minutes, and agentspace lease get <id> --wait tries too.",
        "an earlier try at setting it up could not bring back its boot disk (boot-disk), and a new try has begun since. The lease stays pending.",
    ),
    (
        Cause::Deploy,
        "the last try at setting it up failed at its deploy step. agentspace's keeper can say why. The lease stays pending. agentspace tries again by itself every 5 minutes, and agentspace lease get <id> --wait tries too.",
        "an earlier try at setting it up failed at its deploy step, and a new try has begun since. The lease stays pending.",
    ),
    (Cause::StackRefused, STACK_REFUSED, STACK_REFUSED_RETRIED),
    (Cause::StackStuck, STACK_STUCK, STACK_STUCK_RETRIED),
    (
        Cause::Start,
        "the last try at setting it up failed at its start step. agentspace's keeper can say why. The lease stays pending. agentspace tries again by itself every 5 minutes, and agentspace lease get <id> --wait tries too.",
        "an earlier try at setting it up failed at its start step, and a new try has begun since. The lease stays pending.",
    ),
    (
        Cause::Sync,
        SYNC,
        "an earlier try at setting it up failed at its sync step, and a new try has begun since. The lease stays pending.",
    ),
    (
        Cause::Bootstrap,
        "the last try at setting it up failed at its bootstrap step. agentspace's keeper can say why. The lease stays pending. agentspace tries again by itself every 5 minutes, and agentspace lease get <id> --wait tries too.",
        "an earlier try at setting it up failed at its bootstrap step, and a new try has begun since. The lease stays pending.",
    ),
    (
        Cause::Gpu,
        "the last try at setting it up failed at its gpu step. agentspace's keeper can say why. The lease stays pending. agentspace tries again by itself every 5 minutes, and agentspace lease get <id> --wait tries too.",
        "an earlier try at setting it up failed at its gpu step, and a new try has begun since. The lease stays pending.",
    ),
    (
        Cause::Place,
        "the last try at setting it up failed at its place step. agentspace's keeper can say why. The lease stays pending. agentspace tries again by itself every 5 minutes, and agentspace lease get <id> --wait tries too.",
        "an earlier try at setting it up failed at its place step, and a new try has begun since. The lease stays pending.",
    ),
];

const STACK_REFUSED: &str = "AWS refused its stack, or the role agentspace makes stacks with could not be taken. agentspace's keeper can put that right: agentspace-operator aws-roles -Check first, then aws login --remote. The lease stays pending, and agentspace tries again by itself once that is put right.";
const STACK_REFUSED_RETRIED: &str = "AWS refused its stack in an earlier try at setting it up, or the role agentspace makes stacks with could not be taken, and a new try has begun since. The lease stays pending.";
const STACK_STUCK: &str = "its stack is stuck in AWS, and agentspace could not free it. agentspace's keeper can say why. The lease stays pending, and agentspace tries again by itself.";
const STACK_STUCK_RETRIED: &str = "an earlier try at setting it up found its stack stuck in AWS, and a new try has begun since. The lease stays pending.";
const FULL: Cause = Cause::DiskFull { free_mib: 0 };
const DISK_FULL: &str = "its boot disk is full (0 MiB free for the login user). Free space on the boot disk. Use agentspace lease touch <id> to keep the lease pending. Agentspace tries again every 5 minutes, and agentspace lease get <id> --wait tries too.";
const DISK_FULL_RETRIED: &str = "an earlier try at setting it up found its boot disk full (0 MiB free for the login user), and a new try has begun since. The lease stays pending.";
const NO_NETWORK: &str = "the region for new hosts has no network. agentspace's keeper can put that right: agentspace-operator network -Region us-east-1. The lease stays pending, and agentspace tries again by itself.";
const NO_NETWORK_RETRIED: &str = "an earlier try at setting it up found that the region for new hosts has no network, and a new try has begun since. The lease stays pending.";
const SYNC: &str = "the last try at setting it up failed at its sync step. agentspace's keeper can say why. The lease stays pending. agentspace tries again by itself every 5 minutes, and agentspace lease get <id> --wait tries too.";
const SYNC_RETRIED: &str = "an earlier try at setting it up failed at its sync step, and a new try has begun since. The lease stays pending.";
const NOT_STARTED: &str = "a try at setting it up could not be started. agentspace's keeper can say why. The lease stays pending. agentspace tries again by itself every 5 minutes, and agentspace lease get <id> --wait tries too.";
const NOT_LISTED: &str = "its project is not on agentspace's project list. agentspace's keeper can put that right. The lease stays pending, and agentspace tries again by itself once that is put right.";
const NOT_APPROVED: &str = "its project is not approved for the lease's platform. agentspace's keeper can put that right. The lease stays pending, and agentspace tries again by itself once that is put right.";
const UNREADABLE: &str = "agentspace's host records or project list could not be read. agentspace's keeper can put that right. The lease stays pending, and agentspace tries again by itself once that is put right.";

/// us-east-1, which has no network.
fn no_network() -> Cause {
    Cause::NoNetwork {
        region: "us-east-1".to_string(),
    }
}

/// [`CAUSES`], a full boot disk and a region with no network.
fn causes() -> Vec<(Cause, &'static str, &'static str)> {
    let mut causes = CAUSES.to_vec();
    causes.push((FULL, DISK_FULL, DISK_FULL_RETRIED));
    causes.push((no_network(), NO_NETWORK, NO_NETWORK_RETRIED));
    causes
}

/// The five causes of a last try that end a wait at once, each with its line (D195 R4, D215 R2, D252 A4 and
/// A7).
fn refusals() -> [(Cause, &'static str); 5] {
    [
        (Cause::Refused, REFUSED),
        (Cause::StackRefused, STACK_REFUSED),
        (Cause::StackStuck, STACK_STUCK),
        (no_network(), NO_NETWORK),
        (FULL, DISK_FULL),
    ]
}

/// The three answers of a check that end a wait when two polls in a row give the same one.
const FOUND: [(PendingCheck, &str); 3] = [
    (PendingCheck::NotListed, NOT_LISTED),
    (PendingCheck::NotApproved, NOT_APPROVED),
    (PendingCheck::Unreadable, UNREADABLE),
];

/// The driver's two answers at one poll.
type Poll = (SetupCheck, PendingCheck);

const QUIET: Poll = (SetupCheck::NotFailed, PendingCheck::Nothing);

/// `answer` from a check whose host's last try did not fail.
fn check_says(answer: PendingCheck) -> Poll {
    (SetupCheck::NotFailed, answer)
}

/// A last try that failed, and a check with nothing to say.
fn failed_for(cause: Cause) -> Poll {
    (SetupCheck::Failed(cause), PendingCheck::Nothing)
}

/// The commands that say why: a plain `get`, `get --wait` and `create --wait`, by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum By {
    Get,
    GetWait,
    CreateWait,
}

const WAITS: [By; 2] = [By::GetWait, By::CreateWait];

impl By {
    fn sub(self) -> &'static str {
        match self {
            By::Get | By::GetWait => "get",
            By::CreateWait => "create",
        }
    }
}

/// Runs `by` for a `pending` lease whose driver gives `polls`, one at each read and the last again
/// after it, and whose check at the read numbered `ready_at` makes it `ready`. A wait's bound is 10
/// seconds, so one that nothing ends reads 4 times and sleeps 3.
fn polled(by: By, polls: &[Poll], ready_at: Option<u32>) -> Waited {
    polled_with(by, polls, ready_at, &[])
}

/// [`polled`] with the named disks. Fast scratch has its own flag and every other disk asks for 100 GiB.
fn polled_with(by: By, polls: &[Poll], ready_at: Option<u32>, names: &[&str]) -> Waited {
    let env = Env::new();
    let fast_scratch = names.contains(&"fast-scratch");
    let data = || names.iter().filter(|&&name| name != "fast-scratch");
    let disks: Vec<String> = data().map(|name| format!("{name}:100")).collect();
    let mut args = match by {
        By::Get => vec!["lease", "get", ID_A],
        By::GetWait => vec!["lease", "get", ID_A, "--wait"],
        By::CreateWait => create(&["--wait"]),
    };
    if by == By::CreateWait {
        args.extend(disks.iter().flat_map(|disk| ["--disk", disk]));
        if fast_scratch {
            args.push("--ephemeral-local-nvme");
        }
    } else {
        let mut lease = record(ID_A, "pending", Some("fake"));
        let disk = |name: &&str| agentspace_state::Disk {
            name: name.to_string(),
            from: None,
            gib: 100,
            iops: None,
            mbps: None,
        };
        lease.disks = data().map(disk).collect();
        lease.fast_scratch = fast_scratch;
        env.put(vec![lease]);
    }
    let log = Log::default();
    let placed = (by == By::CreateWait).then_some(Placed::Pending);
    let (mut fake, _) = checking_fake(&env, &log, placed, ready_at, None, Box::new(|| {}));
    let at = |polls: &[Poll], n: usize| polls[n.min(polls.len() - 1)].clone();
    let (setups, checks) = (Cell::new(0), Cell::new(0));
    let (first, second) = (polls.to_vec(), polls.to_vec());
    fake.on_setup = Box::new(move || at(&first, setups.replace(setups.get() + 1)).0);
    fake.on_pending = Box::new(move || at(&second, checks.replace(checks.get() + 1)).1);
    let bound = [("AGENTSPACE_WAIT_SECONDS", "10")];
    let w = run_waiting(&env, &args, &[Box::new(fake)], &[ID_A], &bound);
    assert!(!log_of(&log).iter().any(|l| l.contains("release")));
    w
}

/// The lease is printed `pending`, exit 0, exactly as with a driver that has nothing to say, after
/// `sleeps` sleeps, and stderr is exactly the one line that ends with `rest`, or nothing.
#[track_caller]
fn assert_told(by: By, polls: &[Poll], sleeps: u32, rest: Option<&str>) {
    assert_told_with(by, polls, sleeps, rest, &[]);
}

/// [`assert_told`] for a lease that asks for a disk by each of `names`.
#[track_caller]
fn assert_told_with(by: By, polls: &[Poll], sleeps: u32, rest: Option<&str>, names: &[&str]) {
    let w = polled_with(by, polls, None, names);
    assert_eq!(doc(&w.out)["state"], "pending", "{by:?} {polls:?}");
    let quiet = polled_with(by, &[QUIET], None, names);
    assert!(quiet.out.stderr.is_empty(), "{by:?}");
    assert_eq!(w.out.stdout, quiet.out.stdout, "{by:?} {polls:?}");
    let want = rest.map(|r| told(by.sub(), r)).unwrap_or_default();
    let stderr = String::from_utf8_lossy(&w.out.stderr);
    assert_eq!(stderr, want, "{by:?} {polls:?}");
    assert_eq!(w.sleeps, sleeps, "{by:?} {polls:?}");
}

/// How many times a wait of [`polled`] sleeps when nothing ends it before its bound.
const TO_THE_BOUND: u32 = 3;

/// Every cause of a note, in each of its two forms, is told in its own words, once: by a `get` at once,
/// and by a wait as it ends, however many reads found it. Five of the last try's alone end a wait, at its
/// first read here: a refusal, of a command or of the stack (D215 R2), a stack that is stuck and a region with
/// no network (D252 A4, A7), or a full boot disk (D265 H24). A note of a step, of a try before the present one, and of a project not listed,
/// not approved or records not read, does not.
#[test]
fn every_cause_of_a_failed_try_is_told_once_and_five_of_them_end_a_wait() {
    for (cause, failed, retried) in causes() {
        for (setup, rest) in [
            (SetupCheck::Failed(cause.clone()), failed),
            (SetupCheck::Retrying(cause), retried),
        ] {
            let polls = [(setup.clone(), PendingCheck::Nothing)];
            assert_told(By::Get, &polls, 0, Some(rest));
            let sleeps = if refusals()
                .iter()
                .any(|(refusal, _)| setup == SetupCheck::Failed(refusal.clone()))
            {
                0
            } else {
                TO_THE_BOUND
            };
            for by in WAITS {
                assert_told(by, &polls, sleeps, Some(rest));
            }
        }
    }
}

/// D252 A4: the line of a region with no network names the region of the note, whichever it is.
#[test]
fn a_region_with_no_network_is_named_in_the_command_that_makes_one() {
    for region in ["us-east-2", "eu-west-3"] {
        let region = region.to_string();
        let rest = format!(
            "the region for new hosts has no network. agentspace's keeper can put that right: agentspace-operator network -Region {region}. The lease stays pending, and agentspace tries again by itself."
        );
        let polls = [failed_for(Cause::NoNetwork { region })];
        assert_told(By::Get, &polls, 0, Some(&rest));
        for by in WAITS {
            assert_told(by, &polls, 0, Some(&rest));
        }
    }
}

/// D252 A6: a machine that AWS could not start is told with AWS's own code, and a wait goes on.
#[test]
fn a_machine_aws_could_not_start_is_told_with_awss_code_and_a_wait_goes_on() {
    for code in ["Client.InternalError", "Server.InternalError"] {
        let cause = Cause::StartFailed {
            code: code.to_string(),
        };
        let failed = format!(
            "the last try at setting it up found that AWS could not start its machine, with the reason {code}. agentspace's keeper can say why. The lease stays pending. agentspace tries again by itself every 5 minutes, and agentspace lease get <id> --wait tries too."
        );
        let retried = format!(
            "an earlier try at setting it up found that AWS could not start its machine, with the reason {code}, and a new try has begun since. The lease stays pending."
        );
        for (setup, rest) in [
            (SetupCheck::Failed(cause.clone()), failed),
            (SetupCheck::Retrying(cause), retried),
        ] {
            let polls = [(setup, PendingCheck::Nothing)];
            assert_told(By::Get, &polls, 0, Some(&rest));
            for by in WAITS {
                assert_told(by, &polls, TO_THE_BOUND, Some(&rest));
            }
        }
    }
}

/// D206 W7, D252 A1 and A3: a try AWS had no free host for is told with its type and its zones, or with none
/// known, and says that agentspace tries again every minute; a wait goes on to its bound.
#[test]
fn a_try_with_no_host_free_names_its_type_and_zones_and_a_wait_goes_on() {
    for (zones, said) in [
        (&[][..], "the host's zone"),
        (&["us-east-2a"], "us-east-2a"),
        (&["us-east-2b", "us-east-2a"], "us-east-2b and us-east-2a"),
        (
            &["us-east-2c", "us-east-2a", "us-east-2b"],
            "us-east-2c, us-east-2a and us-east-2b",
        ),
    ] {
        let cause = Cause::NoCapacity {
            instance_type: "g6e.4xlarge".to_string(),
            zones: zones.iter().map(|z| z.to_string()).collect(),
        };
        let failed = format!(
            "the last try at setting it up found that AWS has no g6e.4xlarge host free in {said}. agentspace tries again every minute by itself, for as long as the lease lives, and agentspace lease get <id> --wait tries too. Another size or GPU may have room."
        );
        let retried = format!(
            "an earlier try at setting it up found that AWS has no g6e.4xlarge host free in {said}, and a new try has begun since. The lease stays pending."
        );
        for (setup, rest) in [
            (SetupCheck::Failed(cause.clone()), failed),
            (SetupCheck::Retrying(cause), retried),
        ] {
            let polls = [(setup, PendingCheck::Nothing)];
            assert_told(By::Get, &polls, 0, Some(&rest));
            for by in WAITS {
                assert_told(by, &polls, TO_THE_BOUND, Some(&rest));
            }
        }
    }
}

/// A try that failed for `faults`, after every lease here was made.
fn disks(faults: &[(&str, DiskWhy)]) -> Cause {
    disks_at(i64::MAX, faults)
}

/// The same, of a try that said so at `at`.
fn disks_at(at: i64, faults: &[(&str, DiskWhy)]) -> Cause {
    let fault = |(name, why): &(&str, DiskWhy)| DiskFault {
        name: name.to_string(),
        why: *why,
        at,
    };
    Cause::Disks(faults.iter().map(fault).collect())
}

/// The end of the line for a disk of the lease's own that failed, each way (lease-api.md, Output; D217 K6).
fn disk_line(name: &str, why: DiskWhy) -> String {
    match why {
        DiskWhy::Failed => format!(
            "the last try at setting it up could not make or mount disk '{name}'. agentspace's keeper can say why. The lease stays pending. agentspace tries again by itself every 5 minutes, and agentspace lease get <id> --wait tries too."
        ),
        DiskWhy::Changing => format!(
            "AWS is still making its last change of disk '{name}', which can take hours, so it does not have what the lease asks yet. The lease stays pending, and agentspace tries again by itself."
        ),
        DiskWhy::NoMoreChanges => format!(
            "AWS allows four changes of a disk in 24 hours, and disk '{name}' has had them, so it does not have what the lease asks yet. The lease stays pending, and agentspace tries again by itself."
        ),
    }
}

fn disk_retried(name: &str) -> String {
    format!(
        "an earlier try at setting it up could not give it disk '{name}', and a new try has begun since. The lease stays pending."
    )
}

const WHYS: [DiskWhy; 3] = [DiskWhy::Failed, DiskWhy::Changing, DiskWhy::NoMoreChanges];

/// A fast scratch failure belongs to leases asking for that disk alone (D257 F6).
#[test]
fn a_fast_scratch_failure_reaches_only_the_leases_that_asked_for_it() {
    let name = "fast-scratch";
    let failed = disks(&[(name, DiskWhy::Failed)]);
    for (setup, line) in [
        (
            SetupCheck::Failed(failed.clone()),
            disk_line(name, DiskWhy::Failed),
        ),
        (SetupCheck::Retrying(failed), disk_retried(name)),
    ] {
        let polls = [(setup, PendingCheck::Nothing)];
        for by in [By::Get, By::GetWait, By::CreateWait] {
            let sleeps = if by == By::Get { 0 } else { TO_THE_BOUND };
            assert_told_with(by, &polls, sleeps, Some(&line), &[name]);
            assert_told_with(by, &polls, sleeps, None, &["git-repo"]);
        }
    }
}

/// D217 K6: each way a disk of the lease's own failed is told in its own words; a change that AWS will not
/// make yet ends a wait at once, as a refusal does, and a disk that failed does not, nor does any of them of
/// an earlier try.
#[test]
fn a_disk_of_the_leases_own_is_told_and_a_change_aws_will_not_make_ends_a_wait() {
    let name = "git-repo";
    for why in WHYS {
        let cause = disks(&[(name, why)]);
        let retried = disk_retried(name);
        let failed = disk_line(name, why);
        let sleeps = if why == DiskWhy::Failed {
            TO_THE_BOUND
        } else {
            0
        };
        for (setup, rest, sleeps) in [
            (SetupCheck::Failed(cause.clone()), &failed, sleeps),
            (SetupCheck::Retrying(cause), &retried, TO_THE_BOUND),
        ] {
            let polls = [(setup, PendingCheck::Nothing)];
            assert_told_with(By::Get, &polls, 0, Some(rest), &[name]);
            for by in WAITS {
                assert_told_with(by, &polls, sleeps, Some(rest), &[name]);
            }
        }
    }
}

/// D217 K6: a try that failed for a disk before the lease was made says nothing of it, since the lease can ask
/// for what the disk has: it is not told, and its wait goes on to a try of its own.
#[test]
fn a_disk_that_failed_before_the_lease_was_made_is_no_failure_of_it() {
    for why in WHYS {
        let cause = disks_at(0, &[("git-repo", why)]);
        for setup in [
            SetupCheck::Failed(cause.clone()),
            SetupCheck::Retrying(cause),
        ] {
            let polls = [(setup, PendingCheck::Nothing)];
            assert_told_with(By::Get, &polls, 0, None, &["git-repo"]);
            for by in WAITS {
                assert_told_with(by, &polls, TO_THE_BOUND, None, &["git-repo"]);
            }
        }
    }
}

/// D217 K6: a lease is told of its own disks alone, and of one of them: the one AWS will not change again
/// today, then one it is still changing, then the first that failed. A lease none of whose disks is named,
/// one that asks for none among them, hears of no failure, and its wait goes on.
#[test]
fn a_lease_is_told_of_the_disks_it_asked_for_alone() {
    use DiskWhy::{Changing, Failed, NoMoreChanges};
    let all = [
        ("a-first", Failed),
        ("b-second", Failed),
        ("c-third", Changing),
        ("d-fourth", NoMoreChanges),
    ];
    for (names, told) in [
        (&["b-second", "a-first"][..], Some(("a-first", Failed))),
        (&["b-second"], Some(("b-second", Failed))),
        (&["b-second", "c-third"], Some(("c-third", Changing))),
        (
            &["c-third", "d-fourth", "a-first"],
            Some(("d-fourth", NoMoreChanges)),
        ),
        (&["e-fifth", "c-third"], Some(("c-third", Changing))),
        (&["e-fifth"], None),
        (&[], None),
    ] {
        let line = told.map(|(name, why)| disk_line(name, why));
        let ends = told.is_some_and(|(_, why)| why != Failed);
        let polls = [failed_for(disks(&all))];
        assert_told_with(By::Get, &polls, 0, line.as_deref(), names);
        let sleeps = if ends { 0 } else { TO_THE_BOUND };
        for by in WAITS {
            assert_told_with(by, &polls, sleeps, line.as_deref(), names);
        }
        let retrying = [(SetupCheck::Retrying(disks(&all)), PendingCheck::Nothing)];
        let line = told.map(|(name, _)| disk_retried(name));
        assert_told_with(By::GetWait, &retrying, TO_THE_BOUND, line.as_deref(), names);
    }
    // A try that failed for another lease's disk alone is as one that did not fail: it ends what an earlier
    // read heard.
    let polls = [failed_for(Cause::Sync), failed_for(disks(&all))];
    assert_told_with(By::GetWait, &polls, TO_THE_BOUND, None, &["e-fifth"]);
}

/// A change AWS will not make yet ends the wait, so it is told over a start that failed and what the check
/// found, as a refusal is; a disk that failed is told after both, as any other step.
#[test]
fn a_change_aws_will_not_make_is_told_over_what_else_applies() {
    let name = "git-repo";
    for why in [DiskWhy::Changing, DiskWhy::NoMoreChanges] {
        for answer in [PendingCheck::NotStarted, PendingCheck::Unreadable] {
            let polls = [(SetupCheck::Failed(disks(&[(name, why)])), answer)];
            for by in WAITS {
                assert_told_with(by, &polls, 0, Some(&disk_line(name, why)), &[name]);
            }
        }
    }
    let failed = SetupCheck::Failed(disks(&[(name, DiskWhy::Failed)]));
    let polls = [(failed, PendingCheck::NotStarted)];
    assert_told_with(By::Get, &polls, 0, Some(NOT_STARTED), &[name]);
}

/// Every answer of the check: a start that failed is told, and the wait goes on; the three that only a
/// person can put right are told, and end a wait at its second read, the first poll counted; and there
/// is nothing to say of a run that was started, or was not due.
#[test]
fn every_answer_of_the_check_is_told_once_and_three_of_them_end_a_wait_when_found_twice() {
    let not_started = [check_says(PendingCheck::NotStarted)];
    assert_told(By::Get, &not_started, 0, Some(NOT_STARTED));
    for by in WAITS {
        assert_told(by, &not_started, TO_THE_BOUND, Some(NOT_STARTED));
    }
    for (answer, rest) in FOUND {
        let polls = [check_says(answer)];
        assert_told(By::Get, &polls, 0, Some(rest));
        for by in WAITS {
            assert_told(by, &polls, 1, Some(rest));
        }
    }
    for answer in [PendingCheck::Nothing, PendingCheck::Started] {
        for setup in [SetupCheck::NotFailed, SetupCheck::Unsure] {
            let polls = [(setup, answer)];
            assert_told(By::Get, &polls, 0, None);
            for by in WAITS {
                assert_told(by, &polls, TO_THE_BOUND, None);
            }
        }
    }
}

/// One bad read alone, at any poll, does not end a wait: a lease that is `ready` later is printed
/// `ready`, exit 0, with nothing on stderr. One at the last read is told, as how things stand then, and
/// does not end the wait before its bound.
#[test]
fn one_bad_read_alone_does_not_end_a_wait() {
    for by in WAITS {
        for (answer, rest) in FOUND {
            for bad in 0..3 {
                let mut polls = [QUIET; 4];
                polls[bad] = check_says(answer);
                let w = polled(by, &polls, Some(3));
                assert_eq!(doc(&w.out)["state"], "ready", "{by:?} {answer:?} {bad}");
                assert!(w.out.stderr.is_empty(), "{by:?} {answer:?} {bad}");
                assert_eq!(w.sleeps, 3, "{by:?} {answer:?} {bad}");
                assert_told(by, &polls, TO_THE_BOUND, None);
            }
            let last = [QUIET, QUIET, QUIET, check_says(answer)];
            assert_told(by, &last, TO_THE_BOUND, Some(rest));
        }
    }
}

/// Two polls in a row that find the same one end a wait, wherever they fall, and any other answer
/// between two starts the count again: a good read, a start, a start that failed, or another of the
/// three.
#[test]
fn two_bad_reads_in_a_row_end_a_wait_and_another_answer_between_starts_the_count_again() {
    for by in WAITS {
        for (answer, rest) in FOUND {
            let bad = || check_says(answer);
            assert_told(by, &[bad(), bad(), QUIET], 1, Some(rest));
            assert_told(by, &[QUIET, bad(), bad(), QUIET], 2, Some(rest));
            let others = [
                PendingCheck::Nothing,
                PendingCheck::Started,
                PendingCheck::NotStarted,
                PendingCheck::NotListed,
                PendingCheck::NotApproved,
                PendingCheck::Unreadable,
            ];
            for other in others.into_iter().filter(|o| *o != answer) {
                let between = [bad(), check_says(other), bad(), QUIET];
                let last = (other == PendingCheck::NotStarted).then_some(NOT_STARTED);
                assert_told(by, &between, TO_THE_BOUND, last);
                let again = [bad(), check_says(other), bad(), bad()];
                assert_told(by, &again, TO_THE_BOUND, Some(rest));
            }
        }
        // Three polls, each another of the three, end nothing, and the last is told.
        let polls = [
            check_says(PendingCheck::NotListed),
            check_says(PendingCheck::NotApproved),
            check_says(PendingCheck::Unreadable),
            check_says(PendingCheck::NotListed),
        ];
        assert_told(by, &polls, TO_THE_BOUND, Some(NOT_LISTED));
    }
}

/// What a wait remembers from one poll to the next, and what makes it forget: the line is for how things
/// stand as the command ends, and is one however many things were heard.
#[test]
fn a_wait_tells_how_things_stand_as_it_ends() {
    const FAILED: Poll = (SetupCheck::Failed(Cause::Sync), PendingCheck::Nothing);
    const RETRIED: Poll = (SetupCheck::Retrying(Cause::Sync), PendingCheck::Nothing);
    const UNSURE: Poll = (SetupCheck::Unsure, PendingCheck::Nothing);
    const NO_START: Poll = (SetupCheck::NotFailed, PendingCheck::NotStarted);
    const STARTED: Poll = (SetupCheck::NotFailed, PendingCheck::Started);
    const FAILED_NO_START: Poll = (FAILED.0, PendingCheck::NotStarted);
    const FAILED_AND_STARTED: Poll = (FAILED.0, PendingCheck::Started);
    const RETRIED_NO_START: Poll = (RETRIED.0, PendingCheck::NotStarted);
    let cases: [(&[Poll], Option<&str>); 13] = [
        // The note: the last answer that could tell.
        (&[FAILED, UNSURE], Some(SYNC)),
        (&[FAILED, QUIET], None),
        (&[FAILED, RETRIED], Some(SYNC_RETRIED)),
        (&[failed_for(Cause::Deploy), FAILED], Some(SYNC)),
        (&[FAILED_AND_STARTED, RETRIED], Some(SYNC_RETRIED)),
        // The start: kept through a poll with nothing to say, cleared by one that was made, or by a try
        // that has failed since.
        (&[NO_START, QUIET], Some(NOT_STARTED)),
        (&[NO_START, RETRIED], Some(NOT_STARTED)),
        (&[NO_START, UNSURE], Some(NOT_STARTED)),
        (&[NO_START, STARTED, QUIET], None),
        (&[NO_START, FAILED], Some(SYNC)),
        (&[NO_START, FAILED_AND_STARTED, RETRIED], Some(SYNC_RETRIED)),
        // A start that failed in the very poll that read the note is still a start that failed.
        (&[FAILED_NO_START], Some(NOT_STARTED)),
        (&[FAILED, RETRIED_NO_START, RETRIED], Some(NOT_STARTED)),
    ];
    for by in WAITS {
        for (polls, rest) in cases {
            assert_told(by, polls, TO_THE_BOUND, rest);
        }
    }
}

/// A wait that saw a failure, and then a refusal, ends there and names the refusal alone.
#[test]
fn a_wait_that_saw_a_failure_and_then_a_refusal_names_the_refusal() {
    let no_start = || check_says(PendingCheck::NotStarted);
    for by in WAITS {
        for (refusal, line) in refusals() {
            let polls = [failed_for(Cause::Sync), no_start(), failed_for(refusal)];
            assert_told(by, &polls, 2, Some(line));
        }
    }
}

/// When more than one thing applies at one read, one is told: a refusal, then what the check found, then
/// a start that failed, then the note.
#[test]
fn one_line_is_told_when_more_than_one_thing_applies() {
    for (answer, rest) in FOUND {
        for (refusal, line) in refusals() {
            let refused = [(SetupCheck::Failed(refusal), answer)];
            assert_told(By::Get, &refused, 0, Some(line));
            for by in WAITS {
                assert_told(by, &refused, 0, Some(line));
            }
        }
        for setup in [
            SetupCheck::Failed(Cause::Sync),
            SetupCheck::Retrying(Cause::Refused),
            SetupCheck::Retrying(Cause::StackRefused),
        ] {
            let polls = [(setup, answer)];
            assert_told(By::Get, &polls, 0, Some(rest));
            for by in WAITS {
                assert_told(by, &polls, 1, Some(rest));
            }
        }
        // A start that failed at the poll before is not told over what this one found.
        let polls = [check_says(PendingCheck::NotStarted), check_says(answer)];
        assert_told(By::GetWait, &polls, 2, Some(rest));
    }
    for (refusal, line) in refusals() {
        let both = (SetupCheck::Failed(refusal), PendingCheck::NotStarted);
        assert_told(By::Get, &[both], 0, Some(line));
    }
    let both = (SetupCheck::Retrying(Cause::Sync), PendingCheck::NotStarted);
    assert_told(By::Get, &[both], 0, Some(NOT_STARTED));
}

/// A lease that is no longer `pending` as the command ends gets no line, whatever the reads before it
/// heard.
#[test]
fn a_lease_that_is_ready_at_the_end_says_nothing() {
    for by in WAITS {
        for polls in [
            [failed_for(Cause::Sync), failed_for(Cause::Sync)],
            [const { (SetupCheck::Retrying(Cause::Refused), PendingCheck::Nothing) }; 2],
            [PendingCheck::NotStarted; 2].map(check_says),
            [check_says(PendingCheck::Unreadable), QUIET],
        ] {
            let w = polled(by, &polls, Some(2));
            assert_eq!(doc(&w.out)["state"], "ready", "{by:?} {polls:?}");
            assert!(w.out.stderr.is_empty(), "{by:?} {polls:?}");
            assert_eq!(w.sleeps, 2, "{by:?} {polls:?}");
        }
    }
}

/// A command that fails after it has heard something writes its error document alone: here the lease is
/// gone at the wait's third read.
#[test]
fn a_wait_that_fails_writes_its_error_document_alone_whatever_it_heard() {
    for poll in [
        failed_for(Cause::Sync),
        check_says(PendingCheck::NotStarted),
    ] {
        let env = Env::new();
        pending_a(&env);
        let log = Log::default();
        let (mut fake, _) = checking_fake(&env, &log, None, None, Some(2), Box::new(|| {}));
        fake.on_setup = Box::new(move || poll.0.clone());
        fake.on_pending = Box::new(move || poll.1);
        let args = ["lease", "get", ID_A, "--wait"];
        let w = run_waiting(&env, &args, &[Box::new(fake)], &[], &[]);
        assert_eq!(w.out.exit_code, 3);
        assert_eq!(w.sleeps, 2);
        // `err` parses the whole of stderr as one document.
        assert_eq!(err(&w.out)["code"], "not_found");
    }
}

/// A plain `create` and a `list` say nothing of any of it.
#[test]
fn a_plain_create_and_a_list_say_nothing_of_a_hosts_setup() {
    for args in [
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
        ][..],
        &["lease", "list"],
    ] {
        let env = Env::new();
        pending_a(&env);
        let mut fake = Fake::new("fake", &Log::default());
        fake.placed = Placed::Pending;
        fake.on_setup = Box::new(|| SetupCheck::Failed(Cause::Refused));
        fake.on_pending = Box::new(|| PendingCheck::NotListed);
        let w = run_waiting(&env, args, &[Box::new(fake)], &[ID_B], &[]);
        assert_eq!(w.out.exit_code, 0, "{args:?}");
        assert!(w.out.stderr.is_empty(), "{args:?}");
        assert_eq!(w.sleeps, 0, "{args:?}");
    }
}

// ---- The same, through the EC2 driver ------------------------------------------------------------

/// Ends a run that the host's lock says is running: it fails for `cause`, 2 seconds ago, and lets the
/// lock go.
fn run_fails(w: &Ec2Wait, run: &RefCell<Option<RunLock>>, cause: SetupCause) {
    write_run_note(w.home(), &w.key, cause, w.real - 2).unwrap();
    run.borrow_mut().take();
    comes_free("The run's lock", || {
        !run_is_running_keyed(w.home(), &w.key).unwrap()
    });
    registry_comes_free(w);
}

/// Waits for `hosts.lock`, which each check takes and lets go, so that the next check gets it.
fn registry_comes_free(w: &Ec2Wait) {
    comes_free("hosts.lock", || {
        agentspace_hosts::try_lock(w.home()).unwrap().is_some()
    });
}

/// D197 W2 and W3: two waits watch one host, both begun before its run fails. The one that polls first
/// reads the failure, and its check starts a new run; the other is a run late, and is told of the same
/// failure as an earlier try's. A refusal ends the first at once, and the second waits on.
#[test]
fn two_watchers_of_one_host_both_learn_of_one_failure() {
    for (cause, first_line, first_sleeps, second_line) in [
        (SetupCause::Sync, SYNC_RETRIED, 13, SYNC_RETRIED),
        (SetupCause::Refused, REFUSED, 2, CAUSES[0].2),
        (
            SetupCause::StackRefused,
            STACK_REFUSED,
            2,
            STACK_REFUSED_RETRIED,
        ),
        (SetupCause::StackStuck, STACK_STUCK, 2, STACK_STUCK_RETRIED),
        (
            SetupCause::DiskFull { free_mib: 0 },
            DISK_FULL,
            2,
            DISK_FULL_RETRIED,
        ),
        (
            SetupCause::NoNetwork {
                region: "us-east-1".to_string(),
            },
            NO_NETWORK,
            2,
            NO_NETWORK_RETRIED,
        ),
    ] {
        let w = Ec2Wait::new();
        let run = RefCell::new(try_run_lock_keyed(w.home(), &w.key).unwrap());
        assert!(run.borrow().is_some());
        let first: RefCell<Option<Waited>> = RefCell::new(None);
        let second = w.run(&|sleep| {
            registry_comes_free(&w);
            if sleep == 1 {
                // The other watcher's whole wait, during this one's first sleep.
                let waited = w.run(&|sleep| {
                    registry_comes_free(&w);
                    if sleep == 2 {
                        assert_eq!(w.starts.0.load(Ordering::SeqCst), 0);
                        run_fails(&w, &run, cause.clone());
                    }
                });
                *first.borrow_mut() = Some(waited);
            }
        });
        let first = first.into_inner().unwrap();
        assert_eq!(doc(&first.out)["state"], "pending");
        assert_eq!(
            String::from_utf8_lossy(&first.out.stderr),
            told("get", first_line)
        );
        assert_eq!(first.sleeps, first_sleeps);
        assert_eq!(doc(&second.out)["state"], "pending");
        assert_eq!(
            String::from_utf8_lossy(&second.out.stderr),
            told("get", second_line)
        );
        assert_eq!(second.sleeps, 13, "The second waits to its bound");
        // The failure led to one new run, which both waited on.
        assert_eq!(w.starts.0.load(Ordering::SeqCst), 1);
    }
}

/// D197 W3 and W4: what the EC2 driver finds as it checks. A project taken off the list, with its host's
/// record gone, ends the wait at its second read; a start that answers an error does not, and is told
/// at the end though no later read of this command tries again.
#[test]
fn what_the_ec2_drivers_check_finds_is_told() {
    let w = Ec2Wait::new();
    let registry = w.env.state_dir().join("hosts.json");
    std::fs::write(&registry, r#"{"version":0,"hosts":[]}"#).unwrap();
    let waited = w.run(&|_| registry_comes_free(&w));
    assert_eq!(doc(&waited.out)["state"], "pending");
    let stderr = String::from_utf8_lossy(&waited.out.stderr);
    assert_eq!(stderr, told("get", NOT_LISTED));
    assert_eq!(waited.sleeps, 1);
    assert_eq!(w.starts.0.load(Ordering::SeqCst), 0);

    // The same registry unreadable at one read, and whole again by the next, ends nothing.
    let w = Ec2Wait::new();
    let registry = w.env.state_dir().join("hosts.json");
    let whole = std::fs::read(&registry).unwrap();
    std::fs::write(&registry, "{").unwrap();
    let waited = w.run(&|sleep| {
        registry_comes_free(&w);
        match sleep {
            1 => std::fs::write(&registry, &whole).unwrap(),
            3 => w.env.put(vec![record(ID_A, "ready", Some("ec2"))]),
            _ => {}
        }
    });
    assert_eq!(doc(&waited.out)["state"], "ready");
    assert!(waited.out.stderr.is_empty());
    assert_eq!(waited.sleeps, 3);

    let w = Ec2Wait::new();
    w.starts.1.store(true, Ordering::SeqCst);
    let waited = w.run(&|_| registry_comes_free(&w));
    assert_eq!(doc(&waited.out)["state"], "pending");
    let stderr = String::from_utf8_lossy(&waited.out.stderr);
    assert_eq!(stderr, told("get", NOT_STARTED));
    assert_eq!(waited.sleeps, 13);
    assert_eq!(w.starts.0.load(Ordering::SeqCst), 1);
}

// ---- The command line ----------------------------------------------------------------------------

const GET_TAKES_NO_VALUE: &str = "Option --wait takes no value. Run 'agentspace lease get --help'.";
const CREATE_TAKES_NO_VALUE: &str =
    "Option --wait takes no value. Run 'agentspace lease create --help'.";
const GIVEN_TWICE: &str = "Option --wait is given twice. Give it once.";

fn usage(out: &Outcome) -> (String, Option<String>) {
    assert_eq!(out.exit_code, 2);
    let e = err(out);
    assert_eq!(e["code"], "usage");
    (
        e["message"].as_str().unwrap().to_owned(),
        e.get("field").and_then(Value::as_str).map(str::to_owned),
    )
}

/// `--wait=<x>`, an empty value after the `=` included, is "takes no value", `usage` with `field`
/// `wait`, on `get` and `create` (D156 T5). No plant is named for it.
#[test]
fn wait_with_a_value_is_usage_for_wait() {
    let env = Env::new();
    for value in ["--wait=yes", "--wait=", "--WAIT=--help"] {
        let out = env.run(&["lease", "get", ID_A, value], &[], &[]);
        assert_eq!(
            usage(&out),
            (GET_TAKES_NO_VALUE.to_owned(), Some("wait".to_owned())),
            "{value}"
        );
        let out = env.run(
            &[
                "lease",
                "create",
                "--host",
                "architect",
                "--project",
                "demo",
                value,
            ],
            &[],
            &[],
        );
        assert_eq!(
            usage(&out),
            (CREATE_TAKES_NO_VALUE.to_owned(), Some("wait".to_owned())),
            "{value}"
        );
    }
}

/// `--wait` given twice, in any case, is "given twice", `usage` with `field` `wait`, on `get` and
/// `create` (D156 T5). (plant P-f)
#[test]
fn wait_given_twice_is_usage_for_wait() {
    let env = Env::new();
    for line in [
        &["lease", "get", ID_A, "--wait", "--wait"][..],
        &["lease", "get", "--Wait", ID_A, "--WAIT"][..],
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--wait",
            "--project",
            "demo",
            "--wait",
        ][..],
    ] {
        let out = env.run(line, &[], &[]);
        assert_eq!(
            usage(&out),
            (GIVEN_TWICE.to_owned(), Some("wait".to_owned())),
            "{line:?}"
        );
    }
}

/// `--wait` is an unknown option on `renew`, `release` and `list`, with no `field`. No plant is
/// named for it.
#[test]
fn wait_is_an_unknown_option_on_renew_release_and_list() {
    let env = Env::new();
    for (line, sub) in [
        (&["lease", "renew", ID_A, "--wait"][..], "renew"),
        (&["lease", "release", ID_A, "--wait"][..], "release"),
        (&["lease", "list", "--wait"][..], "list"),
    ] {
        let out = env.run(line, &[], &[]);
        assert_eq!(
            usage(&out),
            (
                format!(
                    "Unknown option '--wait' for agentspace lease {sub}. Run 'agentspace lease \
                     {sub} --help'."
                ),
                None
            ),
            "{line:?}"
        );
    }
}

/// The argument after `--wait` is never its value: `get --wait <id>` reads the ID, and
/// `create --wait yes` makes `yes` an unexpected argument. No plant is named for it.
#[test]
fn the_argument_after_wait_is_never_its_value() {
    let env = Env::new();
    env.put(vec![record(ID_A, "ready", Some("fake"))]);
    let log = Log::default();
    let (drivers, _) = checking(&env, &log, None, None, None);
    let w = run_waiting(&env, &["lease", "get", "--wait", ID_A], &drivers, &[], &[]);
    assert_eq!(doc(&w.out)["id"], ID_A);
    let out = env.run(
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--wait",
            "yes",
        ],
        &[],
        &[],
    );
    assert_eq!(
        usage(&out),
        (
            "Unexpected argument 'yes' for agentspace lease create. Run 'agentspace lease \
             create --help'."
                .to_owned(),
            None
        )
    );
}
