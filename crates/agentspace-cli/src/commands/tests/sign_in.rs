//! The sign-in check of `create`, `renew`, `touch` and `get --wait`, against a fake driver in
//! throwaway folders, with a stand-in clock (lease-api.md, The sign-in check, Exit codes and errors
//! and Messages; driver.md, check_sign_in; D187, D188; E1.12-T01-S01, #0502).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. The fake answers the check as
//! each test says, so no test here starts an AWS CLI. The built program's half is
//! tests/lease_sign_in.rs, and the EC2 driver's own check is
//! agentspace-driver-ec2/tests/sign_in.rs.

use std::collections::BTreeMap;
use std::panic::AssertUnwindSafe;
use std::time::Duration;

use super::wait::{Waited, lock_is_free, run_waiting_on, run_waiting_stepped};
use super::*;

/// The log's line for one check.
pub(super) const CHECK: &str = "check_sign_in";

/// The one error document of a failed check, byte for byte, with `outcome` as the lease's sentence.
fn refusal(sub: &str, outcome: &str) -> String {
    format!(
        "{{\"code\":\"sign_in_expired\",\"message\":\"agentspace lease {sub} failed: your AWS sign-in \
         has expired or is missing, and nothing in agentspace works without it. {outcome} Run 'aws \
         login --remote', open its link in a fresh Incognito window, then run this command \
         again.\"}}\n"
    )
}

const NOT_MADE: &str = "No lease was made.";
const NOT_RENEWED: &str = "The lease was not renewed.";
const NOT_TOUCHED: &str = "The lease was not touched.";
const UNCHANGED: &str = "The lease is unchanged.";

const CREATE: [&str; 10] = [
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
];
const CREATE_WAIT: [&str; 11] = [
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
];
const RENEW: [&str; 3] = ["lease", "renew", ID_A];
const TOUCH: [&str; 3] = ["lease", "touch", ID_A];
const GET_WAIT: [&str; 4] = ["lease", "get", ID_A, "--wait"];

/// The commands that check, each with the sentence its refusal has.
const CHECKING: [(&[&str], &str, &str); 5] = [
    (&CREATE, "create", NOT_MADE),
    (&CREATE_WAIT, "create", NOT_MADE),
    (&RENEW, "renew", NOT_RENEWED),
    (&TOUCH, "touch", NOT_TOUCHED),
    (&GET_WAIT, "get", UNCHANGED),
];

/// A fake whose checks are logged as [`CHECK`] and answered in order, the last answer again after it.
pub(super) fn answering(log: &Log, answers: &[SignIn]) -> Fake {
    let mut fake = Fake::new("fake", log);
    let (log, answers, next) = (log.clone(), answers.to_vec(), Cell::new(0));
    fake.on_sign_in = Box::new(move || {
        log.borrow_mut().push(CHECK.to_owned());
        let n = next.get();
        next.set(n + 1);
        answers[n.min(answers.len() - 1)]
    });
    fake
}

fn checks_in(log: &Log) -> usize {
    log.borrow().iter().filter(|l| *l == CHECK).count()
}

pub(super) fn boxed(fake: Fake) -> Vec<Box<dyn Driver>> {
    vec![Box::new(fake)]
}

/// Every file and folder under `dir`, by its path, with each file's bytes.
pub(super) fn tree(dir: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut found = BTreeMap::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                found.insert(path.clone(), None);
                folders.push(path);
            } else {
                found.insert(path.clone(), Some(std::fs::read(&path).unwrap()));
            }
        }
    }
    found
}

/// A world with these records, and an OpenSSH folder of the person's own.
pub(super) fn seeded(records: Vec<Record>) -> Env {
    let env = Env::new();
    if !records.is_empty() {
        env.put(records);
    }
    let ssh = env.dir.path().join(".ssh");
    std::fs::create_dir_all(ssh.join("agentspace.d")).unwrap();
    std::fs::write(ssh.join("config"), b"Host mine\n").unwrap();
    env
}

/// Runs `line` with an expired sign-in in a world of `records`, and shows the whole outcome: the
/// refusal's exact document and exit code, every file as it was, and no driver call but the check.
#[track_caller]
fn assert_refused(line: &[&str], records: Vec<Record>, sub: &str, outcome: &str) {
    let env = seeded(records);
    let before = tree(env.dir.path());
    let log = Log::default();
    let drivers = boxed(answering(&log, &[SignIn::Expired]));
    // A clock that moves, so that a wait that is not refused ends, and fails here.
    let out = waited(&env, line, &drivers, 10).out;
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        refusal(sub, outcome),
        "{line:?}"
    );
    assert_eq!(out.exit_code, 1, "{line:?}");
    assert!(out.stdout.is_empty(), "{line:?}: nothing on stdout");
    assert_eq!(log_of(&log), [CHECK], "{line:?}: the driver's calls");
    assert!(
        tree(env.dir.path()) == before,
        "{line:?}: a file was made, changed or removed"
    );
}

// ---- The stand-in, shown to see a start before its silence is believed --------------------------

/// Every world here names a tripwire in its own folder for the AWS CLI, which counts each start, names
/// the made-up account on its stdout, exits non-zero, and fails the test that made one.
#[test]
fn a_world_names_an_aws_tripwire_that_counts_its_starts_and_fails_its_test() {
    let env = Env::new();
    assert_eq!(env.vars.get(AWS_VAR), Some(&env.aws_tripwire.value()));
    assert!(Path::new(&env.aws_tripwire.value()).starts_with(env.dir.path()));
    assert_eq!(env.aws_tripwire.starts(), 0);

    let tripwire = AwsTripwire::new(&env.dir.path().join("another"));
    let out = std::process::Command::new(tripwire.value())
        .args(["sts", "get-caller-identity"])
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(97));
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .contains(aws_stand_in::ACCOUNT)
    );
    assert_eq!(tripwire.starts(), 1);
    let failed = std::panic::catch_unwind(AssertUnwindSafe(|| drop(tripwire)));
    assert!(
        failed.is_err(),
        "A tripwire that was started fails its test"
    );
}

// ---- An expired sign-in, before anything is read ------------------------------------------------

/// The fake would answer `ready`, and is never asked: a `ready` lease could not be reached either
/// (D188 L2). There is no state folder yet, and none is made.
#[test]
fn a_create_that_would_be_ready_is_refused_and_makes_nothing() {
    assert_refused(&CREATE, vec![], "create", NOT_MADE);
}

#[test]
fn a_create_beside_other_leases_is_refused_and_leaves_them() {
    let others = vec![record(ID_A, "ready", Some("fake"))];
    assert_refused(&CREATE, others, "create", NOT_MADE);
}

#[test]
fn a_create_wait_is_refused_before_its_lease_is_made() {
    assert_refused(&CREATE_WAIT, vec![], "create", NOT_MADE);
}

#[test]
fn a_renew_of_a_ready_lease_is_refused() {
    let lease = vec![record(ID_A, "ready", Some("fake"))];
    assert_refused(&RENEW, lease, "renew", NOT_RENEWED);
}

#[test]
fn a_touch_of_a_ready_lease_is_refused() {
    let lease = vec![record(ID_A, "ready", Some("fake"))];
    assert_refused(&TOUCH, lease, "touch", NOT_TOUCHED);
}

#[test]
fn a_touch_of_a_pending_lease_is_refused() {
    let lease = vec![record(ID_A, "pending", Some("fake"))];
    assert_refused(&TOUCH, lease, "touch", NOT_TOUCHED);
}

#[test]
fn a_get_wait_of_a_pending_lease_is_refused() {
    let lease = vec![record(ID_A, "pending", Some("fake"))];
    assert_refused(&GET_WAIT, lease, "get", UNCHANGED);
}

/// The lease's state does not matter, and is not read.
#[test]
fn a_get_wait_of_a_ready_lease_is_refused() {
    let lease = vec![record(ID_A, "ready", Some("fake"))];
    assert_refused(&GET_WAIT, lease, "get", UNCHANGED);
}

/// The records are not read before the check, so an ID that no lease has is not `not_found`.
#[test]
fn an_unknown_id_is_refused_for_the_sign_in() {
    for (line, sub, outcome) in &CHECKING[2..] {
        assert_refused(line, vec![], sub, outcome);
    }
}

/// Nor is a state the command does not allow `invalid_state`.
#[test]
fn a_lease_in_a_state_the_command_refuses_is_refused_for_the_sign_in() {
    assert_refused(&RENEW, vec![expired(ID_A)], "renew", NOT_RENEWED);
    assert_refused(&TOUCH, vec![expired(ID_A)], "touch", NOT_TOUCHED);
}

/// Records that cannot be read are step 5's failure, and the sign-in step 4's.
#[test]
fn unreadable_records_are_not_reported_while_the_sign_in_has_expired() {
    for (line, sub, outcome) in CHECKING {
        let env = Env::new();
        std::fs::create_dir_all(env.state_dir()).unwrap();
        std::fs::write(env.state_dir().join("leases.json"), b"not json").unwrap();
        let drivers = boxed(answering(&Log::default(), &[SignIn::Expired]));
        let out = env.run(line, &drivers, &[ID_B]);
        assert_eq!(
            String::from_utf8(out.stderr).unwrap(),
            refusal(sub, outcome),
            "{line:?}"
        );
    }
}

/// The check needs no lock: with another command holding it, the refusal comes at once.
#[test]
fn a_refused_command_never_waits_for_the_lease_state_lock() {
    for (line, sub, outcome) in CHECKING {
        let env = seeded(vec![record(ID_A, "ready", Some("fake"))]);
        let held = agentspace_state::lock(&env.state_dir()).unwrap();
        let drivers = boxed(answering(&Log::default(), &[SignIn::Expired]));
        let out = env.run(line, &drivers, &[ID_B]);
        drop(held);
        assert_eq!(
            String::from_utf8(out.stderr).unwrap(),
            refusal(sub, outcome),
            "{line:?}"
        );
    }
}

/// The lease state lock is free during every check, a wait's among them.
#[test]
fn the_lease_state_lock_is_free_during_every_check() {
    for (line, _, _) in CHECKING {
        let mut env = seeded(vec![record(ID_A, "ready", Some("fake"))]);
        env.quiet_ssh();
        if line == GET_WAIT {
            env.put(vec![record(ID_A, "pending", Some("fake"))]);
        }
        let (free, state) = (Rc::new(RefCell::new(Vec::new())), env.state_dir());
        let mut fake = Fake::new("fake", &Log::default());
        fake.placed = Placed::Pending;
        let seen = free.clone();
        fake.on_sign_in = Box::new(move || {
            seen.borrow_mut().push(lock_is_free(&state));
            SignIn::Works
        });
        let w = waited(&env, line, &boxed(fake), 20);
        assert_eq!(w.out.exit_code, 0, "{line:?}");
        let want = if line.contains(&"--wait") { 2 } else { 1 };
        assert_eq!(*free.borrow(), vec![true; want], "{line:?}");
    }
}

// ---- The order of the errors --------------------------------------------------------------------

/// Usage errors and refused values come first, and make no check.
#[test]
fn a_line_refused_for_its_usage_or_a_value_makes_no_check() {
    for (line, code) in [
        (&["lease", "create"][..], "usage"),
        (
            &[
                "lease",
                "create",
                "--host",
                "architect",
                "--project",
                "demo",
                "--bogus",
            ],
            "usage",
        ),
        (&["lease", "renew"], "usage"),
        (&["lease", "touch", ID_A, "--ttl", "8h"], "usage"),
        (&["lease", "get", ID_A, "--wait=yes"], "usage"),
        (
            &[
                "lease",
                "create",
                "--host",
                "architect",
                "--project",
                "Not Valid!",
            ],
            "invalid_value",
        ),
        (
            &[
                "lease",
                "create",
                "--host",
                "architect",
                "--project",
                "demo",
                "--plan",
                "no-such-plan.json",
            ],
            "invalid_value",
        ),
        (
            &[
                "lease",
                "create",
                "--host",
                "architect",
                "--project",
                "demo",
                "--ttl",
                "48h",
            ],
            "out_of_range",
        ),
        (&["lease", "renew", "nope"], "invalid_value"),
        (&["lease", "renew", ID_A, "--ttl", "48h"], "out_of_range"),
        (&["lease", "touch", "nope"], "invalid_value"),
        (&["lease", "get", "nope", "--wait"], "invalid_value"),
    ] {
        let env = Env::new();
        let log = Log::default();
        let out = env.run(line, &boxed(answering(&log, &[SignIn::Expired])), &[ID_B]);
        assert_eq!(err(&out)["code"], code, "{line:?}");
        assert!(log_of(&log).is_empty(), "{line:?}: no check");
    }
}

/// `get` without `--wait`, `list`, `release` and every help make no check (D188 L2).
#[test]
fn get_list_release_and_help_make_no_check() {
    for line in [
        &["lease", "get", ID_A][..],
        &["lease", "list"],
        &["lease", "release", ID_A],
        &["--help"],
        &["lease", "--help"],
        &["lease", "create", "--help"],
        &["lease", "renew", ID_A, "--help"],
        &["lease", "touch", "--help"],
        &["lease", "get", "--wait", "--help"],
    ] {
        let env = Env::new();
        env.put(vec![record(ID_A, "ready", Some("fake"))]);
        let log = Log::default();
        let out = env.run(line, &boxed(answering(&log, &[SignIn::Expired])), &[]);
        assert_eq!(out.exit_code, 0, "{line:?}");
        assert_eq!(checks_in(&log), 0, "{line:?}");
    }
}

/// A state folder that cannot be found, for want of a home, is reported before the check (the
/// architect's pin P4).
#[test]
fn a_missing_home_is_reported_first() {
    for (line, sub, _) in CHECKING {
        let mut env = Env::new();
        env.vars.remove("USERPROFILE");
        let log = Log::default();
        let out = env.run(line, &boxed(answering(&log, &[SignIn::Expired])), &[ID_B]);
        let e = err(&out);
        assert_eq!(e["code"], "internal", "{line:?}");
        assert!(
            e["message"].as_str().unwrap().starts_with(&format!(
                "agentspace lease {sub} failed: The home folder is not set"
            )),
            "{line:?}"
        );
        assert!(log_of(&log).is_empty(), "{line:?}: no check");
    }
}

/// With the state folder named, no home is needed to find it, so the check is made.
#[test]
fn with_no_home_and_a_state_folder_the_check_is_made() {
    for (line, sub, outcome) in CHECKING {
        let env = Env::without_home();
        let drivers = boxed(answering(&Log::default(), &[SignIn::Expired]));
        let out = env.run(line, &drivers, &[ID_B]);
        assert_eq!(
            String::from_utf8(out.stderr).unwrap(),
            refusal(sub, outcome),
            "{line:?}"
        );
    }
}

// ---- Every other answer --------------------------------------------------------------------------

/// Every answer but `Expired` leaves the command's exit code, output, records and driver calls as
/// they are with a sign-in that works: one that could not be made, and one that panicked.
#[test]
fn an_answer_that_is_not_expired_changes_nothing() {
    for (line, _, _) in CHECKING {
        let run = |answer: fn() -> SignIn| {
            let mut env = seeded(vec![record(ID_A, "ready", Some("fake"))]);
            env.quiet_ssh();
            let log = Log::default();
            let mut fake = Fake::new("fake", &log);
            fake.on_sign_in = Box::new(answer);
            let out = env.run(line, &boxed(fake), &[ID_B]);
            (out, env.records(), log_of(&log))
        };
        let works = run(|| SignIn::Works);
        assert_eq!(works.0.exit_code, 0, "{line:?}");
        assert_eq!(run(|| SignIn::Unknown), works, "{line:?}: Unknown");
        assert_eq!(
            run(|| panic!("The check panics")),
            works,
            "{line:?}: a panic"
        );
    }
}

/// A command makes one check, before the driver is asked anything else.
#[test]
fn a_command_makes_one_check_first() {
    for (line, _, _) in CHECKING {
        let mut env = seeded(vec![record(ID_A, "ready", Some("fake"))]);
        env.quiet_ssh();
        let log = Log::default();
        let out = env.run(line, &boxed(answering(&log, &[SignIn::Works])), &[ID_B]);
        assert_eq!(out.exit_code, 0, "{line:?}");
        assert_eq!(checks_in(&log), 1, "{line:?}");
        assert_eq!(log_of(&log)[0], CHECK, "{line:?}");
    }
}

/// The driver asked is the world's first, whatever driver a lease has: it is not known before the
/// records are read.
#[test]
fn the_check_is_asked_of_the_worlds_first_driver() {
    let env = seeded(vec![record(ID_A, "ready", Some("other"))]);
    let (first, other) = (Log::default(), Log::default());
    let mut second = answering(&other, &[SignIn::Works]);
    second.name = "other";
    let drivers: Vec<Box<dyn Driver>> = vec![
        Box::new(answering(&first, &[SignIn::Expired])),
        Box::new(second),
    ];
    let out = env.run(&RENEW, &drivers, &[]);
    assert_eq!(err(&out)["code"], "sign_in_expired");
    assert_eq!(log_of(&first), [CHECK]);
    assert!(log_of(&other).is_empty());
}

// ---- When a wait checks again -------------------------------------------------------------------

/// Runs `line` with a bound of `bound` seconds and a clock that its sleeps alone move.
fn waited(env: &Env, line: &[&str], drivers: &[Box<dyn Driver>], bound: i64) -> Waited {
    run_waiting_on(
        &Rc::new(Cell::new(NOW)),
        env,
        line,
        drivers,
        &[ID_B],
        &[("AGENTSPACE_WAIT_SECONDS", &bound.to_string())],
    )
}

/// When each check of a wait of `bound` seconds began, in seconds after the command's start, for a
/// lease that stays `pending`. Each check takes `takes` seconds of the clock, and `step` moves it at
/// each sleep.
fn check_times(
    line: &[&str],
    bound: i64,
    takes: i64,
    step: &dyn Fn(i64, Duration) -> i64,
) -> Vec<i64> {
    let env = seeded(vec![record(ID_A, "pending", Some("fake"))]);
    let clock = Rc::new(Cell::new(NOW));
    let times = Rc::new(RefCell::new(Vec::new()));
    let mut fake = Fake::new("fake", &Log::default());
    fake.placed = Placed::Pending;
    let (c, t) = (clock.clone(), times.clone());
    fake.on_sign_in = Box::new(move || {
        t.borrow_mut().push(c.get() - NOW);
        c.set(c.get() + takes);
        SignIn::Works
    });
    let w = run_waiting_stepped(
        &clock,
        &env,
        line,
        &boxed(fake),
        &[ID_B],
        &[("AGENTSPACE_WAIT_SECONDS", &bound.to_string())],
        step,
    );
    assert_eq!(doc(&w.out)["state"], "pending", "{line:?}");
    times.borrow().clone()
}

/// The clock moved by what was slept.
fn as_slept(now: i64, slept: Duration) -> i64 {
    now + i64::try_from(slept.as_secs()).unwrap()
}

const WAITS: [&[&str]; 2] = [&GET_WAIT, &CREATE_WAIT];

/// Polls come every 5 seconds: none at 5, 10 or 15 seconds after the last check checks again, and the
/// one at 20 does.
#[test]
fn a_wait_checks_again_at_the_poll_20_seconds_after_its_last_check_and_no_sooner() {
    for line in WAITS {
        assert_eq!(check_times(line, 50, 0, &as_slept), [0, 20, 40], "{line:?}");
    }
}

/// A wait that ends 15 seconds after its first check makes no other.
#[test]
fn a_wait_shorter_than_20_seconds_makes_one_check() {
    for line in WAITS {
        assert_eq!(check_times(line, 14, 0, &as_slept), [0], "{line:?}");
    }
}

/// With polls that come at 6, 12, 18 and 24 seconds, the first at 20 or more is the one at 24.
#[test]
fn a_wait_checks_again_at_the_first_poll_past_20_seconds() {
    for line in WAITS {
        let times = check_times(line, 50, 0, &|now, _| now + 6);
        assert_eq!(times, [0, 24, 48], "{line:?}");
    }
}

/// 19 whole seconds are too few, and 20 are enough.
#[test]
fn a_wait_checks_again_at_20_whole_seconds_and_not_at_19() {
    for line in WAITS {
        let step = |now: i64, _: Duration| if now == NOW { now + 19 } else { now + 1 };
        assert_eq!(check_times(line, 21, 0, &step), [0, 20], "{line:?}");
    }
}

/// The 20 seconds are counted from the last check's end: one that takes 7 seconds, from 0 to 7, is
/// followed by the poll at 27, and not by the one at 22, which is 20 after its start.
#[test]
fn a_waits_20_seconds_are_counted_from_the_checks_end() {
    for line in WAITS {
        assert_eq!(check_times(line, 50, 7, &as_slept), [0, 27, 54], "{line:?}");
    }
}

/// A check that could not be made during a wait does not end it.
#[test]
fn a_wait_goes_on_past_a_check_that_could_not_be_made() {
    for line in WAITS {
        let env = seeded(vec![record(ID_A, "pending", Some("fake"))]);
        let log = Log::default();
        let mut fake = answering(&log, &[SignIn::Works, SignIn::Unknown]);
        fake.placed = Placed::Pending;
        let w = waited(&env, line, &boxed(fake), 45);
        assert_eq!(doc(&w.out)["state"], "pending", "{line:?}");
        assert!(w.out.stderr.is_empty(), "{line:?}");
        assert_eq!((w.sleeps, checks_in(&log)), (10, 3), "{line:?}");
    }
}

// ---- A sign-in that expires during a wait -------------------------------------------------------

/// What a `create --wait` in `env` did whose sign-in expired at its second check, 20 seconds in, with
/// the fake changed by `change`.
fn expires_while_creating(env: &Env, log: &Log, change: impl FnOnce(&mut Fake)) -> Waited {
    let mut fake = answering(log, &[SignIn::Works, SignIn::Expired]);
    fake.placed = Placed::Pending;
    change(&mut fake);
    let w = waited(env, &CREATE_WAIT, &boxed(fake), 1800);
    assert_eq!(w.sleeps, 4, "The wait ends at the check that fails");
    w
}

/// Makes the fake's second check change every record with `edit` first, as another command or a
/// provisioning run would have by then, and answer that the sign-in has expired.
fn second_check_edits(fake: &mut Fake, env: &Env, edit: fn(&mut Record)) {
    let state = env.state_dir();
    let checks = Cell::new(0);
    fake.on_sign_in = Box::new(move || {
        checks.set(checks.get() + 1);
        if checks.get() == 1 {
            return SignIn::Works;
        }
        let mut file = agentspace_state::read(&state).unwrap();
        file.leases.iter_mut().for_each(edit);
        std::fs::write(state.join("leases.json"), serialize(&file).unwrap()).unwrap();
        SignIn::Expired
    });
}

fn become_ready(r: &mut Record) {
    r.state = "ready".to_owned();
    r.expires_at = Some(format_time(NOW + 3000));
    r.ssh = Some(Ssh {
        host_alias: format!("agentspace-{}-{}", r.project, &r.id[..8]),
        user: "ubuntu".to_owned(),
    });
}

fn become_unsatisfiable(r: &mut Record) {
    r.state = "unsatisfiable".to_owned();
    r.reasons = Some(vec![agentspace_state::Reason {
        code: "no_capacity".to_owned(),
        message: "No capacity can be found for project 'demo'.".to_owned(),
    }]);
}

/// The lease the command made is released as `release` does it, and the failure names it.
#[test]
fn a_create_wait_releases_its_lease_when_the_sign_in_expires() {
    let env = Env::new();
    let log = Log::default();
    let w = expires_while_creating(&env, &log, |_| {});
    assert_eq!(
        String::from_utf8(w.out.stderr).unwrap(),
        refusal("create", &format!("Lease {ID_B} was released."))
    );
    assert_eq!(w.out.exit_code, 1);
    assert!(w.out.stdout.is_empty());
    let lease = &env.records()[0];
    assert_eq!(lease.state, "released");
    assert_eq!(lease.released_at, Some(format_time(NOW + 20)));
    let calls = log_of(&log);
    assert_eq!(
        calls[calls.len() - 3..],
        [
            CHECK.to_owned(),
            format!("check_release {ID_B}"),
            format!("release {ID_B}")
        ],
        "The driver is asked to release it, and nothing after"
    );
}

/// Only its own lease is released.
#[test]
fn a_create_wait_whose_sign_in_expires_leaves_every_other_lease() {
    let env = Env::new();
    let other = record(ID_A, "ready", Some("fake"));
    env.put(vec![other.clone()]);
    expires_while_creating(&env, &Log::default(), |_| {});
    assert_eq!(env.records()[0], other);
}

/// A release that fails is said, with the command that finishes it.
#[test]
fn a_create_wait_whose_release_fails_says_how_to_release_the_lease() {
    let env = Env::new();
    let log = Log::default();
    let w = expires_while_creating(&env, &log, |fake| fake.release_failures.set(1));
    assert_eq!(
        String::from_utf8(w.out.stderr).unwrap(),
        refusal(
            "create",
            &format!(
                "Lease {ID_B} could not be released; release it with 'agentspace lease release \
                 {ID_B}'."
            )
        )
    );
    assert_eq!(w.out.exit_code, 1);
}

/// A lease that became `ready` by then is released too, since nobody could reach it (the architect's
/// pin P6).
#[test]
fn a_create_wait_releases_a_lease_that_became_ready_by_then() {
    let env = Env::new();
    let log = Log::default();
    let w = expires_while_creating(&env, &log, |fake| {
        second_check_edits(fake, &env, become_ready);
    });
    assert_eq!(
        String::from_utf8(w.out.stderr).unwrap(),
        refusal("create", &format!("Lease {ID_B} was released."))
    );
    assert_eq!(w.out.exit_code, 1);
    assert_eq!(env.records()[0].state, "released");
    assert!(log_of(&log).contains(&format!("release {ID_B}")));
}

/// What that release warns of is not on stderr, which holds the one error document. The same release
/// by itself does warn: a person's own file is at the stable alias's place.
#[test]
fn a_warning_of_that_release_is_not_printed_beside_the_error() {
    let env = Env::new();
    let aliases = env.dir.path().join(".ssh").join("agentspace.d");
    std::fs::create_dir_all(&aliases).unwrap();
    std::fs::write(aliases.join("agentspace-project.demo"), b"Host mine\n").unwrap();
    let w = expires_while_creating(&env, &Log::default(), |fake| {
        fake.name = "ec2";
        second_check_edits(fake, &env, become_ready);
    });
    assert_eq!(
        String::from_utf8(w.out.stderr).unwrap(),
        refusal("create", &format!("Lease {ID_B} was released."))
    );

    env.put(vec![record(ID_A, "ready", Some("ec2"))]);
    let drivers = boxed(Fake::new("ec2", &Log::default()));
    let out = env.run(&["lease", "release", ID_A], &drivers, &[]);
    assert_eq!(out.exit_code, 0);
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains(": warning: "),
        "The release alone MUST warn, or this test shows nothing"
    );
}

/// A lease that became `unsatisfiable` by then has nothing to release, and is the command's answer.
#[test]
fn a_create_wait_prints_a_lease_that_became_unsatisfiable_by_then() {
    let env = Env::new();
    let log = Log::default();
    let w = expires_while_creating(&env, &log, |fake| {
        second_check_edits(fake, &env, become_unsatisfiable);
    });
    let d = doc(&w.out);
    assert_eq!(d["id"], ID_B);
    assert_eq!(d["state"], "unsatisfiable");
    assert_eq!(d["reasons"][0]["code"], "no_capacity");
    assert!(w.out.stderr.is_empty());
    assert_eq!(env.records()[0].state, "unsatisfiable");
    assert!(!log_of(&log).iter().any(|l| l.contains("release")));
}

/// `get --wait` did not make its lease, and leaves it, and every other file, as it is.
#[test]
fn a_get_wait_whose_sign_in_expires_leaves_its_lease() {
    let env = seeded(vec![record(ID_A, "pending", Some("fake"))]);
    let before = tree(env.dir.path());
    let log = Log::default();
    let drivers = boxed(answering(&log, &[SignIn::Works, SignIn::Expired]));
    let w = waited(&env, &GET_WAIT, &drivers, 1800);
    assert_eq!(
        String::from_utf8(w.out.stderr).unwrap(),
        refusal("get", UNCHANGED)
    );
    assert_eq!((w.out.exit_code, w.sleeps), (1, 4));
    assert!(tree(env.dir.path()) == before, "A file was changed");
    assert!(!log_of(&log).iter().any(|l| l.contains("release")));
}
