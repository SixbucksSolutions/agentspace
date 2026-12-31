//! `agentspace lease touch`, and the `touched_at` that `create`, `renew` and `release` write or
//! keep, against a fake driver in throwaway folders (lease-api.md, `agentspace lease touch`;
//! docs/state.md, What a recorded touch adds; D153 F7, F11; D156 T10; E1.05-T01-S03, #0432).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. Each test names the plant of
//! this story's run it MUST fail on, as `(plant <tag>)`, or says that no plant is named for it,
//! though a plant aimed at another rule MAY break it too. The plants are docs/conformance.md's
//! `kt1` to `kt7`.

use super::*;

/// The time `touched_at` holds after a command that writes it in these tests: the world's clock.
fn now_text() -> String {
    format_time(NOW)
}

fn fake(log: &Log) -> Vec<Box<dyn Driver>> {
    vec![Box::new(Fake::new("fake", log))]
}

fn state_bytes(env: &Env) -> Vec<u8> {
    std::fs::read(env.state_dir().join("leases.json")).unwrap()
}

/// A ready lease of `demo`, as `record` makes it, created at `created` seconds before `NOW`.
fn ready_created(id: &str, created: i64) -> Record {
    Record {
        created_at: format_time(NOW - created),
        ..record(id, "ready", Some("fake"))
    }
}

/// The one error document a refused touch prints, and that it printed nothing else.
fn refused(out: &Outcome, exit: u8) -> Value {
    assert_eq!(
        out.exit_code,
        exit,
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    err(out)
}

/// A touch of a ready lease writes its `touched_at` as now, and nothing else: the record before and
/// after differ in that member alone, compared member by member, the other lease of the same host
/// (the same project and platform) is byte for byte as it was, no driver is asked, and the file is
/// the state crate's own form of the two. This is the CLI's half of keeper case A14: a touch of one
/// lease records proof for that lease alone, which the keeper's
/// `t4_a_touch_of_one_lease_keeps_every_lease_on_its_host` reads as proof for every lease of the
/// host.
/// (plant kt1-touch-writes-nothing)
#[test]
fn touch_of_a_ready_lease_writes_touched_at_alone_and_leaves_the_other_lease_of_its_host() {
    let mut env = Env::new();
    env.quiet_ssh();
    env.put(vec![ready_created(ID_A, 7200), ready_created(ID_B, 5400)]);
    let before = env.records();
    let other_before = serialize(&StateFile {
        leases: vec![before[1].clone()],
    })
    .unwrap();
    let log = Log::default();
    let out = env.run(&["lease", "touch", ID_A], &fake(&log), &[]);
    let d = doc(&out);
    assert!(out.stderr.is_empty());
    let after = env.records();
    assert_eq!(after.len(), 2);
    assert_eq!(after[0].touched_at.as_deref(), Some(now_text().as_str()));
    // Member by member: every member but `touched_at` is as it was.
    let a = &after[0];
    let b = &before[0];
    assert_eq!(a.id, b.id);
    assert_eq!(a.project, b.project);
    assert_eq!(a.state, b.state);
    assert_eq!(a.platform, b.platform);
    assert_eq!(a.profile, b.profile);
    assert_eq!(a.size, b.size);
    assert_eq!(a.ttl_seconds, b.ttl_seconds);
    assert_eq!(a.created_at, b.created_at);
    assert_eq!(a.expires_at, b.expires_at);
    assert_eq!(a.released_at, b.released_at);
    assert_eq!(a.ssh, b.ssh);
    assert_eq!(a.reasons, b.reasons);
    assert_eq!(a.driver, b.driver);
    assert_eq!(a.sized_for, b.sized_for);
    assert_eq!(a.plan, b.plan);
    assert_eq!(a.plan_source, b.plan_source);
    assert_eq!(a.resident, b.resident);
    assert_eq!(b.touched_at, None);
    assert_eq!(
        *a,
        Record {
            touched_at: Some(now_text()),
            ..b.clone()
        }
    );
    // The other lease of the host, byte for byte.
    assert_eq!(after[1], before[1]);
    assert_eq!(
        serialize(&StateFile {
            leases: vec![after[1].clone()],
        })
        .unwrap(),
        other_before
    );
    assert_eq!(
        state_bytes(&env),
        serialize(&StateFile {
            leases: vec![a.clone(), before[1].clone()],
        })
        .unwrap()
    );
    // The document is the lease's, unchanged in form: no `touched_at`.
    assert_eq!(d, agentspace_state::lease_document(&before[0], NOW));
    assert!(d.get("touched_at").is_none());
    assert!(log_of(&log).is_empty(), "{:?}", log_of(&log));
}

/// A second touch moves `touched_at` to its own time; a record that had one has it replaced.
/// (plant kt1-touch-writes-nothing)
#[test]
fn touch_replaces_an_older_touched_at() {
    let mut env = Env::new();
    env.quiet_ssh();
    env.put(vec![Record {
        touched_at: Some(format_time(NOW - 3000)),
        ..record(ID_A, "ready", Some("fake"))
    }]);
    doc(&env.run(&["lease", "touch", ID_A], &[], &[]));
    assert_eq!(env.records()[0].touched_at, Some(now_text()));
}

/// A pending lease is live, and is touched: its `touched_at` written, its state still `pending`,
/// and no driver asked, so no provisioning run is started. (plant kt7-pending-refused)
#[test]
fn touch_of_a_pending_lease_writes_touched_at() {
    let env = Env::new();
    env.put(vec![record(ID_A, "pending", Some("fake"))]);
    let before = env.records();
    let log = Log::default();
    let d = doc(&env.run(&["lease", "touch", ID_A], &fake(&log), &[]));
    assert_eq!(d["state"], "pending");
    assert!(d.get("touched_at").is_none());
    let after = env.records();
    assert_eq!(
        after[0],
        Record {
            touched_at: Some(now_text()),
            ..before[0].clone()
        }
    );
    assert!(log_of(&log).is_empty(), "{:?}", log_of(&log));
}

/// An expired lease, a stored `ready` past its `expires_at`, is not live: `invalid_state` (exit 4),
/// `state` `expired`, and the file as it was. (plant kt2-touch-takes-expired)
#[test]
fn touch_of_an_expired_lease_is_invalid_state_and_changes_nothing() {
    let env = Env::new();
    env.put(vec![expired(ID_A)]);
    let before = state_bytes(&env);
    let e = refused(&env.run(&["lease", "touch", ID_A], &[], &[]), 4);
    assert_eq!(e["code"], "invalid_state");
    assert_eq!(e["state"], "expired");
    assert_eq!(e["lease_id"], ID_A);
    assert_eq!(
        e["message"],
        format!(
            "Lease '{ID_A}' is expired, and only a ready or pending lease can be touched. Create a \
             new lease."
        )
    );
    assert_eq!(state_bytes(&env), before);
}

/// `released` and `unsatisfiable` are final: `invalid_state` (exit 4) naming each, and the file as
/// it was. (no plant: kt2 widens the refusal for `expired` alone; the shared state test is this
/// one)
#[test]
fn touch_of_a_released_or_unsatisfiable_lease_is_invalid_state() {
    for state in ["released", "unsatisfiable"] {
        let env = Env::new();
        env.put(vec![record(ID_A, state, Some("fake"))]);
        let before = state_bytes(&env);
        let e = refused(&env.run(&["lease", "touch", ID_A], &[], &[]), 4);
        assert_eq!(e["code"], "invalid_state", "{state}");
        assert_eq!(e["state"], state);
        assert_eq!(e["lease_id"], ID_A);
        assert_eq!(
            e["message"],
            format!(
                "Lease '{ID_A}' is {state}, and only a ready or pending lease can be touched. The \
                 {state} state is final."
            )
        );
        assert_eq!(state_bytes(&env), before, "{state}");
    }
}

/// No kept lease has the ID: `not_found` (exit 3), naming the normalized ID, and nothing written.
/// (no plant: the lookup is shared with the other commands)
#[test]
fn touch_of_an_unknown_id_is_not_found() {
    let env = Env::new();
    env.put(vec![record(ID_B, "ready", Some("fake"))]);
    let before = state_bytes(&env);
    let e = refused(
        &env.run(&["lease", "touch", &ID_A.to_uppercase()], &[], &[]),
        3,
    );
    assert_eq!(e["code"], "not_found");
    assert_eq!(e["lease_id"], ID_A);
    assert_eq!(state_bytes(&env), before);
}

/// Renew's usage errors without `--ttl`: no ID (`usage`, `id`), a second positional and an unknown
/// option, `--ttl` among them (`usage`, no `field`), and an ID that is not a lease ID
/// (`invalid_value`, `id`), each exit 2 and nothing written. (no plant: the parser is shared)
#[test]
fn touch_usage_errors_are_renews_without_ttl() {
    let env = Env::new();
    env.put(vec![record(ID_A, "ready", Some("fake"))]);
    let before = state_bytes(&env);
    let cases: [(&[&str], &str, Option<&str>); 5] = [
        (&["lease", "touch"], "usage", Some("id")),
        (&["lease", "touch", ID_A, ID_B], "usage", None),
        (&["lease", "touch", ID_A, "--ttl", "8h"], "usage", None),
        (&["lease", "touch", "--bogus", ID_A], "usage", None),
        (
            &["lease", "touch", "not-an-id"],
            "invalid_value",
            Some("id"),
        ),
    ];
    for (line, code, field) in cases {
        let e = refused(&env.run(line, &[], &[]), 2);
        assert_eq!(e["code"], code, "{line:?}");
        assert_eq!(e.get("field").and_then(Value::as_str), field, "{line:?}");
    }
    let e = refused(&env.run(&["lease", "touch"], &[], &[]), 2);
    assert_eq!(
        e["message"],
        "No lease ID given. Run 'agentspace lease touch --help'."
    );
    assert_eq!(state_bytes(&env), before);
}

/// `-h` and `--help` print touch's help, byte for byte, with exit 0, wherever they stand.
/// (no plant: the help is compared with lease-api.md by tests/help.rs)
#[test]
fn touch_help_is_its_own() {
    let env = Env::new();
    for line in [
        &["lease", "touch", "--help"][..],
        &["lease", "touch", ID_A, "-h"][..],
        &["lease", "TOUCH", "--bogus", "-H"][..],
    ] {
        let out = env.run(line, &[], &[]);
        assert_eq!(out.exit_code, 0, "{line:?}");
        assert_eq!(out.stdout, crate::help::TOUCH.as_bytes(), "{line:?}");
        assert!(out.stderr.is_empty());
    }
}

/// With `AGENTSPACE_STATE_DIR` set and no home, a touch needs no file under the home and succeeds.
/// (no plant: the folders are shared)
#[test]
fn touch_needs_no_home_when_the_state_folder_is_set() {
    let mut env = Env::without_home();
    env.quiet_ssh();
    env.put(vec![record(ID_A, "ready", Some("fake"))]);
    doc(&env.run(&["lease", "touch", ID_A], &[], &[]));
    assert_eq!(env.records()[0].touched_at, Some(now_text()));
}

/// Records that cannot be read are `internal` (exit 1), and the file is left as it was.
/// (no plant: the read is shared)
#[test]
fn touch_of_unreadable_records_is_internal_and_changes_nothing() {
    let env = Env::new();
    std::fs::create_dir_all(env.state_dir()).unwrap();
    std::fs::write(env.state_dir().join("leases.json"), b"{\"version\":0}\n").unwrap();
    let e = refused(&env.run(&["lease", "touch", ID_A], &[], &[]), 1);
    assert_eq!(e["code"], "internal");
    assert_eq!(
        std::fs::read(env.state_dir().join("leases.json")).unwrap(),
        b"{\"version\":0}\n"
    );
}

/// A folder where the state file belongs is `internal` (exit 1). (no plant: the read is shared)
#[test]
fn touch_with_a_folder_where_the_state_file_belongs_is_internal() {
    let env = Env::new();
    env.put(vec![record(ID_A, "ready", Some("fake"))]);
    block_the_state_file(&env.state_dir());
    let e = refused(&env.run(&["lease", "touch", ID_A], &[], &[]), 1);
    assert_eq!(e["code"], "internal");
}

/// The document of touch has no `touched_at`. (plant kt5-touch-prints-touch)
#[test]
fn the_touch_document_has_no_touched_at() {
    let mut env = Env::new();
    env.quiet_ssh();
    env.put(vec![record(ID_A, "ready", Some("fake"))]);
    let out = env.run(&["lease", "touch", ID_A], &[], &[]);
    let d = doc(&out);
    assert!(d.get("touched_at").is_none(), "{d}");
    assert!(!String::from_utf8_lossy(&out.stdout).contains("touched_at"));
}

/// No other command prints `touched_at` either, though the record holds one: `get`, `list`,
/// `renew`, `release`, and `create`, whose record holds the one it wrote (contract v3; D153 F7).
/// (no plant: the state crate's `no_document_carries_touched_at` holds the rule for every document)
#[test]
fn no_command_prints_touched_at_though_the_record_holds_one() {
    let mut env = Env::new();
    env.quiet_ssh();
    env.put(vec![Record {
        touched_at: Some(format_time(NOW - 60)),
        ..record(ID_A, "ready", Some("fake"))
    }]);
    let log = Log::default();
    let drivers = fake(&log);
    for line in [
        &["lease", "get", ID_A][..],
        &["lease", "list"][..],
        &["lease", "renew", ID_A][..],
        &["lease", "touch", ID_A][..],
        &["lease", "release", ID_A][..],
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
    ] {
        let out = env.run(line, &drivers, &[ID_B]);
        doc(&out);
        assert!(
            !String::from_utf8_lossy(&out.stdout).contains("touched_at"),
            "{line:?}"
        );
    }
    let records = env.records();
    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|r| r.touched_at.is_some()));
}

/// `create` writes `touched_at` as its `created_at`, the same string, so a new lease has an hour to
/// be used (D153 F11). (plant kt3-create-no-touch)
#[test]
fn create_writes_touched_at_as_created_at() {
    for placed in [
        Placed::Ready {
            host_alias: String::new(),
            user: "ubuntu".to_owned(),
            expires_at: NOW + 3600,
        },
        Placed::Pending,
    ] {
        let env = Env::new();
        let log = Log::default();
        let mut f = Fake::new("fake", &log);
        f.placed = placed;
        let drivers: Vec<Box<dyn Driver>> = vec![Box::new(f)];
        let d = doc(&env.run(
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
        ));
        assert!(d.get("touched_at").is_none());
        let r = &env.records()[0];
        assert_eq!(r.created_at, now_text());
        assert_eq!(r.touched_at.as_deref(), Some(r.created_at.as_str()));
    }
}

/// `renew` writes `touched_at` as the renew's time, over an older one and onto a record that had
/// none.
/// (plant kt4-renew-keeps-touch)
#[test]
fn renew_writes_touched_at_as_its_time() {
    for touched in [None, Some(format_time(NOW - 3000))] {
        let mut env = Env::new();
        env.quiet_ssh();
        env.put(vec![Record {
            touched_at: touched.clone(),
            ..record(ID_A, "ready", Some("fake"))
        }]);
        let log = Log::default();
        let d = doc(&env.run(&["lease", "renew", ID_A], &fake(&log), &[]));
        assert!(d.get("touched_at").is_none());
        assert_eq!(env.records()[0].touched_at, Some(now_text()), "{touched:?}");
    }
}

/// `release` keeps `touched_at` exactly as it read it, and adds none to a record that lacks it, for
/// a ready lease and a pending one. (plant kt6-release-drops-touch)
#[test]
fn release_keeps_touched_at_and_adds_none() {
    for state in ["ready", "pending"] {
        for touched in [Some(format_time(NOW - 300)), None] {
            let env = Env::new();
            env.put(vec![Record {
                touched_at: touched.clone(),
                ..record(ID_A, state, Some("fake"))
            }]);
            let log = Log::default();
            let d = doc(&env.run(&["lease", "release", ID_A], &fake(&log), &[]));
            assert_eq!(d["state"], "released");
            let r = &env.records()[0];
            assert_eq!(r.state, "released");
            assert_eq!(r.touched_at, touched, "{state}");
        }
    }
}
