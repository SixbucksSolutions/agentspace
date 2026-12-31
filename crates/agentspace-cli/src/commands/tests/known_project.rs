//! The project check of `create`, against a fake driver in throwaway folders (lease-api.md, The
//! project check, Exit codes and errors and Messages; driver.md, check_project; D191 U1 to U4;
//! E1.13-T01-S07, #0515).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. The fake answers the check as
//! each test says. The built program's half, with the EC2 driver, is tests/lease_unknown_project.rs,
//! and the driver's own check is in agentspace-driver-ec2/src/host.rs. Each test names the plant it
//! MUST fail on, `up1` to `up9` (conformance/lease-cli/plants/README.md), or says that none is meant
//! for it.

use std::time::{Duration, Instant};

use super::sign_in::{CHECK as SIGN_IN, answering, boxed, seeded, tree};
use super::*;

/// The one error document, byte for byte, for the project `demo`.
const REFUSAL: &str = "{\"code\":\"unknown_project\",\"message\":\"Project 'demo' is not known to \
     agentspace. No lease was made. Check the name, or create the project with 'agentspace project \
     create demo', then run this command again.\",\"field\":\"project\"}\n";

/// The log's line for the check of a lease on linux/arm64.
const CHECK: &str = "check_project demo linux/arm64";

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

/// `fake`, whose project check is logged and answered with `answer`.
fn checking(mut fake: Fake, log: &Log, answer: ProjectCheck) -> Fake {
    let log = log.clone();
    fake.on_project = Box::new(move |_, project, platform| {
        log.borrow_mut()
            .push(format!("check_project {project} {platform}"));
        answer
    });
    fake
}

/// A driver that does not know `demo`, and whose sign-in, which it logs, has expired.
fn unknown(log: &Log) -> Vec<Box<dyn Driver>> {
    let fake = answering(log, &[SignIn::Expired]);
    boxed(checking(fake, log, ProjectCheck::Unknown))
}

/// A driver that does not know `demo`, and whose sign-in works, so that what comes after the sign-in's
/// check is reached by a build that checks the project too late.
fn unknown_signed_in(log: &Log) -> Vec<Box<dyn Driver>> {
    let fake = answering(log, &[SignIn::Works]);
    boxed(checking(fake, log, ProjectCheck::Unknown))
}

/// A plan of one turn whose one story has `subagents` that all start at once: with the dev lead,
/// `subagents` + 1 agents.
fn plan(subagents: usize) -> String {
    let list: Vec<Value> = (0..subagents)
        .map(|i| serde_json::json!({"name": format!("a{i}"), "model": "Opus", "effort": "high"}))
        .collect();
    serde_json::json!({"turns": [{"name": "T01", "stories": [{"name": "S01", "subagents": list}]}]})
        .to_string()
}

/// A home with a plan that fits, and one that no size holds.
fn with_plans(records: Vec<Record>) -> Env {
    let env = seeded(records);
    std::fs::write(env.dir.path().join("fits.json"), plan(3)).unwrap();
    std::fs::write(env.dir.path().join("large.json"), plan(32)).unwrap();
    env
}

#[track_caller]
fn assert_refused(out: &Outcome, what: &str) {
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        REFUSAL,
        "{what}: the document"
    );
    assert_eq!(out.exit_code, 3, "{what}");
    assert!(out.stdout.is_empty(), "{what}: nothing on stdout");
}

// ---- A project agentspace does not know ---------------------------------------------------------

/// Whatever else the line asks for, the whole answer is the one document, every file is as it was and
/// none is made, and the driver is asked nothing but the check: not the sign-in, which has expired,
/// and not the place. Plants up1, up3, up8 and up9.
#[test]
fn an_unknown_project_is_refused_and_leaves_nothing() {
    for (rest, platform) in [
        (&[][..], "linux/arm64"),
        (&["--wait"], "linux/arm64"),
        (&["--resident"], "linux/arm64"),
        (&["--plan", "fits.json"], "linux/arm64"),
        (&["--plan", "large.json"], "linux/arm64"),
        (&["--platform", "windows/amd64"], "windows/amd64"),
        (&["--platform", "windows/arm64"], "windows/arm64"),
        (&["--profile", "agent-other"], "linux/arm64"),
        (&["--size", "xxl"], "linux/arm64"),
    ] {
        for records in [vec![], vec![record(ID_A, "ready", Some("fake"))]] {
            let env = with_plans(records);
            let before = tree(env.dir.path());
            let log = Log::default();
            let out = env.run(&create(rest), &unknown(&log), &[ID_B]);
            assert_refused(&out, &format!("{rest:?}"));
            assert_eq!(
                log_of(&log),
                [format!("check_project demo {platform}")],
                "{rest:?}: the driver's calls"
            );
            assert!(
                tree(env.dir.path()) == before,
                "{rest:?}: a file was made, changed or removed"
            );
        }
    }
}

/// The project in the message is the normalized one, and so is the one the driver is asked about,
/// with the normalized platform. Plants up1 and up8.
#[test]
fn the_check_and_the_message_use_the_normalized_values() {
    let log = Log::default();
    let env = Env::new();
    let line = [
        "lease",
        "create",
        "--host",
        "architect",
        "--project",
        " DEMO ",
        "--size",
        "m",
        "--platform",
        "Linux/AArch64",
    ];
    let out = env.run(&line, &unknown(&log), &[ID_A]);
    assert_refused(&out, "normalized");
    assert_eq!(log_of(&log), [CHECK]);
}

/// The check needs no lock: with another command holding it, the error comes at once, not after the
/// lock's 30 seconds. Plant up9.
#[test]
fn the_refusal_never_waits_for_the_lease_state_lock() {
    let env = seeded(vec![record(ID_A, "ready", Some("fake"))]);
    let held = agentspace_state::lock(&env.state_dir()).unwrap();
    let begun = Instant::now();
    let out = env.run(&CREATE, &unknown_signed_in(&Log::default()), &[ID_B]);
    let took = begun.elapsed();
    drop(held);
    assert_refused(&out, "the lock is held");
    assert!(took < Duration::from_secs(15), "It took {took:?}");
}

/// Records that cannot be read are a later step's failure. Plant up9.
#[test]
fn unreadable_records_are_not_reported_for_an_unknown_project() {
    let env = Env::new();
    std::fs::create_dir_all(env.state_dir()).unwrap();
    std::fs::write(env.state_dir().join("leases.json"), b"not json").unwrap();
    let out = env.run(&CREATE, &unknown_signed_in(&Log::default()), &[ID_B]);
    assert_refused(&out, "unreadable records");
}

// ---- The order ----------------------------------------------------------------------------------

/// A usage error, a refused value and a plan that is not valid each come first, and make no check;
/// and so does a state folder that cannot be found. (no plant: none moves the check earlier.)
#[test]
fn the_errors_before_the_check_make_none() {
    for (rest, code) in [
        (&["--bogus"][..], "usage"),
        (&["--ttl", "48h"], "out_of_range"),
        (&["--size", "!"], "invalid_value"),
        (&["--plan", "no-such-plan.json"], "invalid_value"),
    ] {
        let log = Log::default();
        let out = Env::new().run(&create(rest), &unknown(&log), &[ID_A]);
        assert_eq!(err(&out)["code"], code, "{rest:?}");
        assert!(log_of(&log).is_empty(), "{rest:?}: no check");
    }
    let mut env = Env::new();
    env.vars.remove("USERPROFILE");
    let log = Log::default();
    let out = env.run(&CREATE, &unknown(&log), &[ID_A]);
    assert_eq!(err(&out)["code"], "internal");
    assert!(log_of(&log).is_empty(), "No home: no check");
}

/// A known project's create makes one check, then the sign-in's, then the place. Plants up1 and up3.
#[test]
fn a_known_project_is_checked_once_and_before_the_sign_in() {
    let env = Env::new();
    let log = Log::default();
    let fake = checking(answering(&log, &[SignIn::Works]), &log, ProjectCheck::Known);
    let d = doc(&env.run(&CREATE, &boxed(fake), &[ID_A]));
    assert_eq!(d["state"], "ready");
    let calls = log_of(&log);
    assert_eq!(calls[..2], [CHECK, SIGN_IN]);
    assert!(calls[2].starts_with("place "), "{calls:?}");
    assert_eq!(calls.len(), 3);
}

/// With an expired sign-in, a known project's create, and one whose check is not sure, is
/// `sign_in_expired`, as before, and the project was checked first. Plants up1 and up3.
#[test]
fn an_expired_sign_in_is_reported_for_every_other_answer() {
    for answer in [ProjectCheck::Known, ProjectCheck::Unsure] {
        let log = Log::default();
        let fake = checking(answering(&log, &[SignIn::Expired]), &log, answer);
        let out = Env::new().run(&CREATE, &boxed(fake), &[ID_A]);
        assert_eq!(err(&out)["code"], "sign_in_expired", "{answer:?}");
        assert_eq!(log_of(&log), [CHECK, SIGN_IN], "{answer:?}");
    }
}

/// `get`, `list`, `renew`, `touch`, `release` and every help make no project check. (no plant: none
/// adds one.)
#[test]
fn no_other_command_makes_the_check() {
    for line in [
        &["lease", "get", ID_A][..],
        &["lease", "get", ID_A, "--wait"],
        &["lease", "list", "--project", "demo"],
        &["lease", "renew", ID_A],
        &["lease", "touch", ID_A],
        &["lease", "release", ID_A],
        &["lease", "--help"],
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--help",
        ],
    ] {
        let mut env = seeded(vec![record(ID_A, "ready", Some("fake"))]);
        env.quiet_ssh();
        let log = Log::default();
        let fake = checking(Fake::new("fake", &log), &log, ProjectCheck::Unknown);
        let out = env.run(line, &boxed(fake), &[]);
        assert_eq!(out.exit_code, 0, "{line:?}");
        assert!(
            !log_of(&log).iter().any(|l| l.starts_with("check_project")),
            "{line:?}"
        );
    }
}

/// The driver asked is the world's first, the one that would place the lease, and with no driver
/// there is no check. Plants up1 and up8 for the first half; the second has none.
#[test]
fn the_check_is_asked_of_the_worlds_first_driver() {
    let (first, other) = (Log::default(), Log::default());
    let drivers: Vec<Box<dyn Driver>> = vec![
        Box::new(checking(
            Fake::new("fake", &first),
            &first,
            ProjectCheck::Unknown,
        )),
        Box::new(checking(
            Fake::new("other", &other),
            &other,
            ProjectCheck::Known,
        )),
    ];
    assert_refused(&Env::new().run(&CREATE, &drivers, &[ID_A]), "two drivers");
    assert_eq!(log_of(&first), [CHECK]);
    assert!(log_of(&other).is_empty());

    let e = err(&Env::new().run(&CREATE, &[], &[ID_A]));
    assert_eq!(e["code"], "internal");
    assert!(e["message"].as_str().unwrap().contains("No lease driver"));
}

/// The driver is given the home folder when there is one, made full, and none when there is none.
/// Plants up1 and up8.
#[test]
fn the_check_is_given_the_home_folder_or_none() {
    for has_home in [true, false] {
        let env = if has_home {
            Env::new()
        } else {
            Env::without_home()
        };
        let want = has_home.then(|| env.dir.path().to_path_buf());
        let seen = Rc::new(RefCell::new(None));
        let mut fake = Fake::new("fake", &Log::default());
        let saw = seen.clone();
        fake.on_project = Box::new(move |home, _, _| {
            *saw.borrow_mut() = Some(home.map(Path::to_path_buf));
            ProjectCheck::Unknown
        });
        assert_refused(&env.run(&CREATE, &boxed(fake), &[ID_A]), "the home");
        assert!(*seen.borrow() == Some(want), "has_home {has_home}");
    }
}

// ---- Every other answer -------------------------------------------------------------------------

/// A check that is not sure, and one that panics, change nothing: the outcome, the records and the
/// driver's calls are a known project's, a plan no size holds included. (no plant: up6 is the
/// driver's, and its tests are.)
#[test]
fn an_answer_that_is_not_unknown_changes_nothing() {
    for rest in [&[][..], &["--plan", "fits.json"], &["--plan", "large.json"]] {
        let run = |answer: fn() -> ProjectCheck| {
            let mut env = with_plans(vec![record(ID_A, "ready", Some("fake"))]);
            env.vars
                .insert("AGENTSPACE_PROXY_COMMAND".to_owned(), "proxy".into());
            let log = Log::default();
            let mut fake = Fake::new("fake", &log);
            fake.on_project = Box::new(move |_, _, _| answer());
            let out = env.run(&create(rest), &boxed(fake), &[ID_B]);
            (out, env.records(), log_of(&log))
        };
        let known = run(|| ProjectCheck::Known);
        assert_eq!(known.0.exit_code, 0, "{rest:?}");
        assert_eq!(known.1.len(), 2, "{rest:?}: one lease is recorded");
        assert_eq!(run(|| ProjectCheck::Unsure), known, "{rest:?}: Unsure");
        assert_eq!(
            run(|| panic!("The check panics")),
            known,
            "{rest:?}: a panic"
        );
    }
}

// ---- Place's own answer -------------------------------------------------------------------------

/// A place that does not know the project, after a check that was not sure, is the same error, with
/// and without `--wait`: no lease is recorded, the records are byte for byte as they were, or still
/// missing, and nothing is released, since nothing was placed. Plant up8, whose fault is in the one
/// function both ways go through.
#[test]
fn a_place_that_does_not_know_the_project_is_the_same_error_and_records_nothing() {
    for rest in [&[][..], &["--wait"], &["--plan", "fits.json"]] {
        for records in [vec![], vec![record(ID_A, "ready", Some("fake"))]] {
            let env = with_plans(records);
            let file = env.state_dir().join("leases.json");
            let before = std::fs::read(&file).ok();
            let log = Log::default();
            let mut fake = checking(Fake::new("fake", &log), &log, ProjectCheck::Unsure);
            fake.placed = Placed::UnknownProject;
            let out = env.run(&create(rest), &boxed(fake), &[ID_B]);
            assert_refused(&out, &format!("{rest:?}"));
            assert!(
                std::fs::read(&file).ok() == before,
                "{rest:?}: the records changed"
            );
            let calls = log_of(&log);
            assert_eq!(calls.len(), 2, "{rest:?}: {calls:?}");
            assert_eq!(calls[0], CHECK, "{rest:?}");
            assert!(calls[1].starts_with("place "), "{rest:?}: {calls:?}");
        }
    }
}
