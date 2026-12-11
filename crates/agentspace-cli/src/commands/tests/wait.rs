//! `create --wait` and `get --wait`, against a fake driver in throwaway folders, with a stand-in
//! clock that only a stand-in sleep moves, so no test waits in real time (lease-api.md, `create`,
//! `get`, Command lines and Environment; D153 F2, D156 T5 and T6).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. Each test names the plant of
//! this story's run it MUST fail on, as `(plant <tag>)`, or says that no plant is named for it,
//! though a plant aimed at another rule MAY break it too.

use std::fs::OpenOptions;
use std::time::Duration;

use super::*;

/// The most sleeps a run here MAY take: a wait that ignores its bound is stopped by a panic, which
/// the run reports as `internal`, rather than spinning for ever.
const MOST_SLEEPS: u32 = 1000;

/// What one run with the stand-in clock did.
struct Waited {
    out: Outcome,
    /// How many times the run slept, and for how long in all.
    sleeps: u32,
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
fn run_waiting_on(
    clock: &Rc<Cell<i64>>,
    env: &Env,
    args: &[&str],
    drivers: &[Box<dyn Driver>],
    ids: &[&str],
    extra: &[(&str, &str)],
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
        clock.set(clock.get() + i64::try_from(d.as_secs()).unwrap());
    };
    let new_id = || ids.borrow_mut().pop().unwrap_or_default();
    let world = World {
        var: &var,
        cwd: Some(env.dir.path()),
        own_exe: &env.own_exe,
        now: &now,
        sleep: &sleep,
        new_id: &new_id,
        drivers,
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

/// Whether the lease state lock is free now: `leases.lock` opened and locked, then let go.
fn lock_is_free(state_dir: &Path) -> bool {
    let Ok(file) = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(state_dir.join("leases.lock"))
    else {
        return false;
    };
    file.try_lock().is_ok()
}

/// A fake driver named `fake`, whose `check_pending` counts its calls in `checks`, notes whether
/// the lease state lock was free at each in `locked` (a count of calls that found it held), and on
/// the call numbered `ready_at`, when given, rewrites lease `id`'s record to `ready`, as a run's
/// place_pending would; on the call numbered `gone_at` it removes every record.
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
        if !lock_is_free(&state_dir) {
            l.set(l.get() + 1);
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
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(fake)];
    (drivers, Checks { checks, locked })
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
/// after 360 polls of 5 seconds and 361 checks: one at each read, the last at the bound. (plant
/// P-e)
#[test]
fn get_wait_of_a_lease_still_pending_at_the_bound_prints_it_pending_with_exit_0() {
    let env = Env::new();
    pending_a(&env);
    let log = Log::default();
    let (drivers, checks) = checking(&env, &log, None, None, None);
    let w = run_waiting(&env, &["lease", "get", ID_A, "--wait"], &drivers, &[], &[]);
    assert_eq!(w.out.exit_code, 0);
    assert_eq!(doc(&w.out)["state"], "pending");
    assert_eq!(w.sleeps, 360);
    assert_eq!(w.slept, Duration::from_secs(1800));
    assert_eq!(checks.checks.get(), 361);
}

/// `AGENTSPACE_WAIT_SECONDS` is whole seconds from 1 to 1800; unset or empty is 1800 (D156 T6). A
/// value that is set but outside 1 to 1800, or not whole seconds, is read as unset, 1800 (the
/// architect's ruling of 2026-12-11 for #0429).
/// (plant P-e)
#[test]
fn the_bound_is_agentspace_wait_seconds_and_1800_when_it_is_unset_or_empty() {
    for (value, sleeps) in [
        (Some("1"), 1),
        (Some("5"), 1),
        (Some("6"), 2),
        (Some("10"), 2),
        (Some("900"), 180),
        (Some("1800"), 360),
        (Some(""), 360),
        (None, 360),
        (Some("0"), 360),
        (Some("1801"), 360),
        (Some("-5"), 360),
        (Some(" 5"), 360),
        (Some("5s"), 360),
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
        &["lease", "create", "--project", "demo"],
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
    assert_eq!((w.sleeps, checks.checks.get()), (2, 3));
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
        &["lease", "create", "--project", "demo", "--wait"],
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
        &["lease", "create", "--wait", "--project", "demo"],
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
/// `pending` is polled 240 times, not 360, and checked 241 times. (plant P-i, rr13's edit: the
/// start read after the create, which polls 360 times)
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
        &["lease", "create", "--project", "demo", "--wait"],
        &drivers,
        &[ID_A],
        &[],
    );
    assert_eq!(w.out.exit_code, 0);
    assert_eq!(doc(&w.out)["state"], "pending");
    assert_eq!(w.slept, Duration::from_secs(1200));
    assert_eq!((w.sleeps, checks.checks.get()), (240, 241));
    assert_eq!(clock.get(), NOW + 1800);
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
            &["lease", "create", "--project", "demo", "--wait"],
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
        &["lease", "create", "--project", "Not Valid!", "--wait"],
        &drivers,
        &[ID_A],
        &[],
    );
    assert_eq!(w.out.exit_code, 2);
    assert_eq!((w.sleeps, checks.checks.get()), (0, 0));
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
        let out = env.run(&["lease", "create", "--project", "demo", value], &[], &[]);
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
        &["lease", "create", "--wait", "--project", "demo", "--wait"][..],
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
        &["lease", "create", "--project", "demo", "--wait", "yes"],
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
