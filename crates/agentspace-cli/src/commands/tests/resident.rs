//! `create --resident` and what every command does with a resident lease, against a fake driver in
//! throwaway folders (lease-api.md, `create`, Size, TTL and Fields; docs/state.md, What a resident
//! lease adds; D138 R1 to R3, D139 E2; architect, 2026-12-05, for v1.2-T04, pins P1 to P7).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. Each test names the plant of
//! this story's run it MUST fail on, as `(plant <tag>)`, or says that none of them breaks it.

use super::*;

fn fake(log: &Log) -> Vec<Box<dyn Driver>> {
    vec![Box::new(Fake::new("fake", log))]
}

/// The one `place` the fake driver was asked for, split into its words: `place`, the ID, project,
/// platform, profile, size, TTL and the proxy.
fn placed(log: &Log) -> Vec<String> {
    let calls = log_of(log);
    assert_eq!(calls.len(), 1, "{calls:?}");
    calls[0].split(' ').map(str::to_owned).collect()
}

/// A stored resident lease, as `create --resident` writes one: `record`'s, with `resident`.
fn resident(id: &str, state: &str) -> Record {
    Record {
        resident: true,
        ..record(id, state, Some("fake"))
    }
}

fn state_text(env: &Env) -> String {
    std::fs::read_to_string(env.state_dir().join("leases.json")).unwrap()
}

/// `create --resident` with no `--size` asks the driver for `xs`, and prints and records `xs`
/// (D138 R1; pin P4). (plant p4-resident-size)
#[test]
fn a_resident_lease_with_no_size_is_xs() {
    let env = Env::new();
    let log = Log::default();
    let d = doc(&env.run(
        &["lease", "create", "--project", "demo", "--resident"],
        &fake(&log),
        &[ID_A],
    ));
    assert_eq!(placed(&log)[5], "xs");
    assert_eq!(d["size"], "xs");
    assert_eq!(env.records()[0].size, "xs");
}

/// `create --resident` with no `--ttl` asks the driver for 24 hours, the range's top, and prints
/// and records it (D138 R1, D24; pin P5). (plant p5-resident-ttl)
#[test]
fn a_resident_lease_with_no_ttl_is_for_24_hours() {
    let env = Env::new();
    let log = Log::default();
    let d = doc(&env.run(
        &[
            "lease",
            "create",
            "--RESIDENT",
            "--project",
            "demo",
            "--size",
            "m",
        ],
        &fake(&log),
        &[ID_A],
    ));
    assert_eq!(placed(&log)[6], "86400");
    assert_eq!(d["ttl_seconds"], 86400);
    assert_eq!(env.records()[0].ttl_seconds, 86400);
}

/// No plant of this story's five breaks it: `--ttl` applies to a resident lease within the range,
/// and one outside it is `out_of_range` with nothing recorded and no driver asked (pin P5).
#[test]
fn a_resident_lease_takes_its_ttl_within_the_range() {
    for (ttl, seconds) in [("1m", 60), ("90m", 5400), ("24h", 86400), ("P1D", 86400)] {
        let env = Env::new();
        let log = Log::default();
        let d = doc(&env.run(
            &[
                "lease",
                "create",
                "--project",
                "demo",
                "--resident",
                "--ttl",
                ttl,
            ],
            &fake(&log),
            &[ID_A],
        ));
        assert_eq!(d["ttl_seconds"], seconds, "{ttl}");
        assert_eq!(placed(&log)[6], seconds.to_string(), "{ttl}");
    }
    for ttl in ["24h1s", "59s"] {
        let env = Env::new();
        let log = Log::default();
        let out = env.run(
            &[
                "lease",
                "create",
                "--project",
                "demo",
                "--resident",
                "--ttl",
                ttl,
            ],
            &fake(&log),
            &[ID_A],
        );
        assert_eq!(out.exit_code, 2, "{ttl}");
        let e = err(&out);
        assert_eq!(
            (e["code"].as_str(), e["field"].as_str()),
            (Some("out_of_range"), Some("ttl"))
        );
        assert!(log_of(&log).is_empty());
        assert!(!env.state_dir().join("leases.json").exists());
    }
}

/// No plant of this story's five breaks it: a resident lease takes `m`, in any spelling, and is
/// sized `m` (D139 E2; pin P3).
#[test]
fn a_resident_lease_takes_size_m() {
    for size in ["m", " M "] {
        let env = Env::new();
        let log = Log::default();
        let d = doc(&env.run(
            &[
                "lease",
                "create",
                "--project",
                "demo",
                "--size",
                size,
                "--resident",
            ],
            &fake(&log),
            &[ID_A],
        ));
        assert_eq!(placed(&log)[5], "m", "{size:?}");
        assert_eq!(
            (d["size"].as_str(), d["resident"].as_bool()),
            (Some("m"), Some(true))
        );
    }
}

/// No plant of this story's five breaks it: `xs` on `windows/amd64` is the driver's to judge, as
/// for any `--size xs`, so `create --resident` asks it for `xs` there too (pin P4).
#[test]
fn a_resident_lease_on_windows_amd64_asks_the_driver_for_xs() {
    let env = Env::new();
    let log = Log::default();
    doc(&env.run(
        &[
            "lease",
            "create",
            "--project",
            "demo",
            "--resident",
            "--platform",
            "windows/amd64",
        ],
        &fake(&log),
        &[ID_A],
    ));
    let words = placed(&log);
    assert_eq!(
        (words[3].as_str(), words[4].as_str(), words[5].as_str()),
        ("windows/amd64", "agent-windows", "xs")
    );
}

/// A lease made without `--resident` keeps the 8-hour default and `m`, and carries no `resident`
/// member, never `false`, in its document or its record's bytes (pins P5 and P6).
/// (plant p6-member-always)
#[test]
fn a_plain_lease_keeps_its_defaults_and_has_no_resident_member() {
    let env = Env::new();
    let log = Log::default();
    let d = doc(&env.run(
        &["lease", "create", "--project", "demo"],
        &fake(&log),
        &[ID_A],
    ));
    assert_eq!(
        (placed(&log)[5].as_str(), placed(&log)[6].as_str()),
        ("m", "28800")
    );
    assert!(d.get("resident").is_none(), "{d}");
    assert!(!env.records()[0].resident);
    assert!(!state_text(&env).contains("resident"));
}

/// No plant of this story's five breaks it: `create --resident` prints `"resident": true` and
/// writes it into the record, right after `size` (D138 R2; pin P6).
#[test]
fn create_prints_and_records_resident_true() {
    let env = Env::new();
    let log = Log::default();
    let out = env.run(
        &["lease", "create", "--project", "demo", "--resident"],
        &fake(&log),
        &[ID_A],
    );
    let d = doc(&out);
    assert_eq!(d["resident"], Value::Bool(true));
    assert_eq!(d["state"], "ready");
    assert!(env.records()[0].resident);
    assert!(
        state_text(&env).contains("\"size\":\"xs\",\"resident\":true,\"ttl_seconds\":86400,"),
        "{}",
        state_text(&env)
    );
}

/// No plant of this story's five breaks it: a resident lease answered `pending` carries the member
/// as a `ready` one does (D138 R2; pin P6).
#[test]
fn a_pending_resident_lease_carries_it() {
    let env = Env::new();
    let log = Log::default();
    let mut f = Fake::new("fake", &log);
    f.placed = Placed::Pending;
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(f)];
    let d = doc(&env.run(
        &["lease", "create", "--project", "demo", "--resident"],
        &drivers,
        &[ID_A],
    ));
    assert_eq!(
        (d["state"].as_str(), d["resident"].as_bool()),
        (Some("pending"), Some(true))
    );
    assert!(env.records()[0].resident);
}

/// `get` and `list` show `"resident": true` for a resident lease and no member for another, as
/// members of the document (D138 R3; pin P6). (plant p6-member-always)
#[test]
fn get_and_list_show_it_for_a_resident_lease_and_never_for_another() {
    let env = Env::new();
    env.put(vec![
        resident(ID_A, "ready"),
        record(ID_B, "ready", Some("fake")),
    ]);
    let a = doc(&env.run(&["lease", "get", ID_A], &[], &[]));
    assert_eq!(a["resident"], Value::Bool(true));
    let b = doc(&env.run(&["lease", "get", ID_B], &[], &[]));
    assert!(b.get("resident").is_none(), "{b}");
    let list = doc(&env.run(&["lease", "list"], &[], &[]));
    let leases = list["leases"].as_array().unwrap();
    let by_id = |id: &str| leases.iter().find(|l| l["id"] == id).unwrap().clone();
    assert_eq!(by_id(ID_A)["resident"], Value::Bool(true));
    assert!(by_id(ID_B).get("resident").is_none());
    // An expired resident lease still shows it.
    let env = Env::new();
    let mut gone = expired(ID_A);
    gone.resident = true;
    env.put(vec![gone]);
    let d = doc(&env.run(&["lease", "get", ID_A], &[], &[]));
    assert_eq!(
        (d["state"].as_str(), d["resident"].as_bool()),
        (Some("expired"), Some(true))
    );
}

/// `renew` keeps the member, in its document and its record, and its TTL default is still the
/// lease's own, never the resident default (D138 R2; pin P7). (plant p7-renew-drops)
#[test]
fn renew_keeps_it_and_the_leases_own_ttl() {
    let env = Env::new();
    env.put(vec![resident(ID_A, "ready")]);
    let log = Log::default();
    let d = doc(&env.run(&["lease", "renew", ID_A], &fake(&log), &[]));
    assert_eq!(log_of(&log)[0], format!("renew {ID_A} 3600"));
    assert_eq!(d["resident"], Value::Bool(true));
    assert_eq!(d["ttl_seconds"], 3600);
    assert!(env.records()[0].resident);
    let d = doc(&env.run(&["lease", "renew", ID_A, "--ttl", "2h"], &fake(&log), &[]));
    assert_eq!(d["resident"], Value::Bool(true));
    assert!(env.records()[0].resident);
}

/// No plant of this story's five breaks it: `release` keeps the member in the released record and
/// prints it, a second `release` too, and nothing adds it to a lease that lacks it (pin P7).
#[test]
fn release_keeps_it_in_the_released_record() {
    let env = Env::new();
    env.put(vec![
        resident(ID_A, "ready"),
        record(ID_B, "ready", Some("fake")),
    ]);
    let log = Log::default();
    for _ in 0..2 {
        let d = doc(&env.run(&["lease", "release", ID_A], &fake(&log), &[]));
        assert_eq!(
            (d["state"].as_str(), d["resident"].as_bool()),
            (Some("released"), Some(true))
        );
    }
    let d = doc(&env.run(&["lease", "release", ID_B], &fake(&log), &[]));
    assert!(d.get("resident").is_none(), "{d}");
    let records = env.records();
    assert!(records[0].resident && records[0].state == "released");
    assert!(!records[1].resident);
}

/// A lease state file written before v1.2, with no `resident` member, still loads and validates:
/// `get`, `list` and `renew` print its leases with no member, and `renew` writes it back without
/// one (D138 R2; pin P6). (plant p6-member-always)
#[test]
fn a_record_written_before_v1_2_loads_and_prints_without_it() {
    let env = Env::new();
    let before = format!(
        "{{\"version\":0,\"leases\":[{{\"id\":\"{ID_A}\",\"project\":\"demo\",\"state\":\"ready\",\
         \"platform\":\"linux/arm64\",\"profile\":\"agent-linux\",\"size\":\"m\",\
         \"ttl_seconds\":3600,\"created_at\":\"{}\",\"expires_at\":\"{}\",\"ssh\":{{\
         \"host_alias\":\"agentspace-demo-{}\",\"user\":\"ubuntu\"}},\"driver\":\"fake\"}}]}}\n",
        format_time(NOW - 600),
        format_time(NOW + 3000),
        &ID_A[..8]
    );
    std::fs::create_dir_all(env.state_dir()).unwrap();
    std::fs::write(env.state_dir().join("leases.json"), &before).unwrap();
    assert!(!env.records()[0].resident);
    let d = doc(&env.run(&["lease", "get", ID_A], &[], &[]));
    assert!(d.get("resident").is_none(), "{d}");
    let list = doc(&env.run(&["lease", "list"], &[], &[]));
    assert!(list["leases"][0].get("resident").is_none());
    let log = Log::default();
    let d = doc(&env.run(&["lease", "renew", ID_A], &fake(&log), &[]));
    assert!(d.get("resident").is_none(), "{d}");
    assert!(!state_text(&env).contains("resident"));
}

/// `create --resident=<x>` is a usage error on `resident`, exit 2, with no driver asked and nothing
/// recorded (pin P1). (plant p1-switch-grammar)
#[test]
fn create_with_resident_given_a_value_fails_on_resident() {
    let env = Env::new();
    let log = Log::default();
    let out = env.run(
        &["lease", "create", "--project", "demo", "--resident=yes"],
        &fake(&log),
        &[ID_A],
    );
    assert_eq!(out.exit_code, 2);
    let e = err(&out);
    assert_eq!(
        (e["code"].as_str(), e["field"].as_str()),
        (Some("usage"), Some("resident"))
    );
    assert!(log_of(&log).is_empty());
    assert!(!env.state_dir().join("leases.json").exists());
}

/// `create --resident` with `--plan`, or with a `--size` other than `xs` or `m`, is a usage error
/// on `resident`, exit 2, before any plan is read, with no driver asked and nothing recorded (pins
/// P2 and P3). (plant p23-resident-pairs)
#[test]
fn create_with_resident_and_a_plan_or_a_size_it_does_not_take_fails_on_resident() {
    for rest in [
        &["--resident", "--plan", "no-such-plan.json"][..],
        &["--plan", "no-such-plan.json", "--resident"][..],
        &["--resident", "--size", "l"][..],
        &["--size", "xxl", "--resident"][..],
    ] {
        let env = Env::new();
        let log = Log::default();
        let mut args = vec!["lease", "create", "--project", "demo"];
        args.extend_from_slice(rest);
        let out = env.run(&args, &fake(&log), &[ID_A]);
        assert_eq!(out.exit_code, 2, "{rest:?}");
        let e = err(&out);
        assert_eq!(
            (e["code"].as_str(), e["field"].as_str()),
            (Some("usage"), Some("resident")),
            "{rest:?}"
        );
        assert!(
            e["message"].as_str().unwrap().contains("--resident"),
            "{rest:?}"
        );
        assert!(log_of(&log).is_empty(), "{rest:?}");
        assert!(!env.state_dir().join("leases.json").exists(), "{rest:?}");
    }
}
