//! `create --resident` and what every command does with a resident lease, against a fake driver in
//! throwaway folders (lease-api.md, `create`, Size, TTL and Fields; docs/state.md, What a resident
//! lease adds; D138 R1 to R3, D139 E2; architect, 2026-12-05, for v1.2-T04, pins P1 to P7).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. Each test names the plant of
//! this story's run it MUST fail on, as `(plant <tag>)`, or says that no plant is named for it,
//! though a plant aimed at another rule MAY break it too.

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
/// (D138 R1; pin P4), as every lease on Linux gets (D249 W3).
#[test]
fn a_resident_lease_with_no_size_is_xs() {
    let env = Env::new();
    let log = Log::default();
    let d = doc(&env.run(
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--resident",
            "--yes",
        ],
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
            "--host",
            "architect",
            "--RESIDENT",
            "--project",
            "demo",
            "--platform",
            "linux/arm64",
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

/// No plant is named for it: `--ttl` applies to a resident lease within the range,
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
                "--host",
                "architect",
                "--project",
                "demo",
                "--platform",
                "linux/arm64",
                "--size",
                "xs",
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
                "--host",
                "architect",
                "--project",
                "demo",
                "--platform",
                "linux/arm64",
                "--size",
                "xs",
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

/// No plant is named for it: a resident lease takes `m`, in any spelling, and is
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
                "--host",
                "architect",
                "--project",
                "demo",
                "--platform",
                "linux/arm64",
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

/// No plant is named for it: a resident lease on `windows/amd64` with no size is `xl`, the one size its
/// document and its record allow it there, with the resident TTL (D206 G4b).
#[test]
fn a_resident_lease_on_windows_amd64_asks_the_driver_for_xl() {
    let env = Env::new();
    let log = Log::default();
    doc(&env.run(
        &[
            "lease",
            "create",
            "--host",
            "gpu-desktop",
            "--project",
            "demo",
            "--resident",
            "--platform",
            "windows/amd64",
            "--yes",
        ],
        &fake(&log),
        &[ID_A],
    ));
    let words = placed(&log);
    assert_eq!(words[6], "86400");
    assert_eq!(
        (words[3].as_str(), words[4].as_str(), words[5].as_str()),
        ("windows/amd64", "agent-windows", "xl")
    );
}

/// A lease made without `--resident` keeps the 8-hour default and the size every lease gets, and carries no `resident`
/// member, never `false`, in its document or its record's bytes (pins P5 and P6).
/// (plant p6-member-always)
#[test]
fn a_plain_lease_keeps_its_defaults_and_has_no_resident_member() {
    let env = Env::new();
    let log = Log::default();
    let d = doc(&env.run(
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--yes",
        ],
        &fake(&log),
        &[ID_A],
    ));
    assert_eq!(
        (placed(&log)[5].as_str(), placed(&log)[6].as_str()),
        ("xs", "28800")
    );
    assert!(d.get("resident").is_none(), "{d}");
    assert!(!env.records()[0].resident);
    assert!(!state_text(&env).contains("resident"));
}

/// No plant is named for it: `create --resident` prints `"resident": true` and
/// writes it into the record, right after `size` (D138 R2; pin P6).
#[test]
fn create_prints_and_records_resident_true() {
    let env = Env::new();
    let log = Log::default();
    let out = env.run(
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
            "xs",
            "--resident",
        ],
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

/// No plant is named for it: a resident lease answered `pending` carries the member
/// as a `ready` one does (D138 R2; pin P6).
#[test]
fn a_pending_resident_lease_carries_it() {
    let env = Env::new();
    let log = Log::default();
    let mut f = Fake::new("fake", &log);
    f.placed = Placed::Pending;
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
            "xs",
            "--resident",
        ],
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
    let mut env = Env::new();
    env.quiet_ssh();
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

/// No plant is named for it: `release` keeps the member in the released record and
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
    let mut env = Env::new();
    env.quiet_ssh();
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
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--resident=yes",
        ],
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
        let mut args = vec![
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
        ];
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

// ---- Contract v3 keeps v2 (lease-api.md, Versioning, "What v3 keeps of v2", and Schemas; D138 R3,
// as the architect ruled it for #0352, 2026-12-05) ------------------------------------------------

/// Contract v2's schemas, kept unchanged under `schemas/v2/` as v1.0 left them.
fn v2(name: &str) -> jsonschema::Validator {
    let text = match name {
        "lease" => include_str!("../../../../../schemas/v2/lease.output.schema.json"),
        "list" => include_str!("../../../../../schemas/v2/lease-list.output.schema.json"),
        _ => include_str!("../../../../../schemas/v2/error.output.schema.json"),
    };
    jsonschema::draft202012::new(&serde_json::from_str::<Value>(text).unwrap()).unwrap()
}

/// Contract v3's schemas, at the top of `schemas/`.
fn v3(name: &str) -> jsonschema::Validator {
    let text = match name {
        "lease" => include_str!("../../../../../schemas/lease.output.schema.json"),
        "list" => include_str!("../../../../../schemas/lease-list.output.schema.json"),
        _ => include_str!("../../../../../schemas/error.output.schema.json"),
    };
    jsonschema::draft202012::new(&serde_json::from_str::<Value>(text).unwrap()).unwrap()
}

/// A plan of one turn, `T01`, of one story of `subagents` that start together: `subagents` + 1
/// agents at once.
fn plan_of(subagents: usize) -> String {
    let list: Vec<String> = (0..subagents)
        .map(|i| format!("{{\"name\":\"a{i}\",\"model\":\"Opus\",\"effort\":\"high\"}}"))
        .collect();
    format!(
        "{{\"name\":\"v3c\",\"turns\":[{{\"name\":\"T01\",\"stories\":[{{\"name\":\"S01\",\
         \"subagents\":[{}]}}]}}]}}",
        list.join(",")
    )
}

/// A run's document and the kind of schema it is read against: `lease`, `list` or `error`.
fn printed(out: &Outcome) -> (&'static str, Value) {
    if out.exit_code == 0 {
        let d = doc(out);
        let kind = if d.get("leases").is_some() {
            "list"
        } else {
            "lease"
        };
        (kind, d)
    } else {
        ("error", err(out))
    }
}

/// Every document a command line without `--resident` prints validates against v2's schemas as v1.0
/// left them, and against v3's: a lease in each state (ready, pending, unsatisfiable, expired,
/// released), a plan's and a `plan_too_large` one, lists, and an error of each code, v2's `field`
/// values among them. (plant c2-plain-doc-has-resident)
#[test]
fn every_document_a_line_without_resident_prints_validates_against_v2s_schemas() {
    let mut env = Env::new();
    env.quiet_ssh();
    std::fs::write(env.dir.path().join("plan.json"), plan_of(2)).unwrap();
    std::fs::write(env.dir.path().join("big.json"), plan_of(32)).unwrap();
    let log = Log::default();
    let mut outs = Vec::new();
    // Each ID's first eight characters differ: a lease's alias is made from them, and `create`
    // draws another ID when the alias is a ready lease's already.
    let ids = [
        "a0000001-0001-4000-8000-000000000001",
        "a0000002-0002-4000-8000-000000000002",
        "a0000003-0003-4000-8000-000000000003",
        "a0000004-0004-4000-8000-000000000004",
        "a0000005-0005-4000-8000-000000000005",
    ];
    for (line, id) in [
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
            ][..],
            ids[0],
        ),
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
                "xs",
            ][..],
            ids[1],
        ),
        (
            &[
                "LEASE",
                "Create",
                "--HOST=architect",
                "--PROJECT=Demo",
                "--Platform=Linux/aarch64",
                "--TTL=90m",
                "--Size",
                " M ",
            ][..],
            ids[2],
        ),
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
                "--plan",
                "plan.json",
            ][..],
            ids[3],
        ),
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
                "--plan",
                "big.json",
            ][..],
            ids[4],
        ),
    ] {
        outs.push(env.run(line, &fake(&log), &[id]));
    }
    // A pending lease and an unsatisfiable one, from drivers that answer so.
    let mut f = Fake::new("fake", &log);
    f.placed = Placed::Pending;
    let pending: Vec<Box<dyn Driver>> = vec![Box::new(f)];
    let id_pending = "a0000006-0006-4000-8000-000000000006";
    outs.push(env.run(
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
        &pending,
        &[id_pending],
    ));
    let mut f = Fake::new("fake", &log);
    f.placed = Placed::Unsatisfiable {
        reasons: vec![Reason {
            code: "unsupported_size",
            message: "Size 'xxl' is not supported.".to_owned(),
        }],
    };
    let unsat: Vec<Box<dyn Driver>> = vec![Box::new(f)];
    outs.push(env.run(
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
            "xxl",
        ],
        &unsat,
        &["a0000007-0007-4000-8000-000000000007"],
    ));
    for line in [
        &["lease", "get", ids[0]][..],
        &["lease", "renew", ids[0]][..],
        &["lease", "renew", ids[1], "--ttl", "2h"][..],
        &["lease", "get", ids[3]][..],
        &["lease", "get", ids[4]][..],
        &["lease", "get", id_pending][..],
        &["lease", "list"][..],
        &["lease", "list", "--state", "ready,pending"][..],
        &["lease", "release", ids[0]][..],
        &["lease", "release", ids[0]][..],
        &["lease", "get", ids[0]][..],
        &["lease", "list", "--state", "released"][..],
        &["lease", "list", "--project", "nobody"][..],
        // Errors: usage, with and without a field, v2's field values among them.
        &[][..],
        &["lease", "create"][..],
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--size",
            "",
        ][..],
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--size",
            "l",
        ][..],
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--plan",
            "plan.json",
            "--size",
            "m",
        ][..],
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--board",
            "x",
        ][..],
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--turn",
            "T01",
        ][..],
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--bogus",
        ][..],
        &["lease", "get", ids[0], "--resident"][..],
        // invalid_value, out_of_range, not_found and invalid_state.
        &["lease", "create", "--host", "architect", "--project", "a b"][..],
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--ttl",
            "8",
        ][..],
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--plan",
            "missing.json",
        ][..],
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--ttl",
            "48h",
        ][..],
        &["lease", "get", "aaaaaaaa-bbbb-4ccc-8ddd-000000000000"][..],
        &["lease", "renew", ids[0]][..],
    ] {
        outs.push(env.run(line, &fake(&log), &[]));
    }
    // A ready lease past its expiry is expired.
    let env2 = Env::new();
    env2.put(vec![expired(ID_A)]);
    outs.push(env2.run(&["lease", "get", ID_A], &[], &[]));
    outs.push(env2.run(&["lease", "list", "--all"], &[], &[]));

    let mut kinds = std::collections::BTreeMap::new();
    let mut states = std::collections::BTreeSet::new();
    let mut planned = 0;
    for out in &outs {
        let (kind, mut d) = printed(out);
        *kinds.entry(kind).or_insert(0) += 1;
        if kind == "lease" {
            states.insert(d["state"].as_str().unwrap().to_owned());
        }
        assert!(d.get("resident").is_none(), "{d}");
        assert!(v3(kind).is_valid(&d), "v3 refuses {d}");
        // From v1.16 the lease of a plan that a size holds has the memory its agents need, a member v2 did
        // not have (D217 M4). All else in its document is v2's still, and no other lease has one.
        let leases = match d.get_mut("leases") {
            Some(list) => list.as_array_mut().unwrap().iter_mut().collect(),
            None => vec![&mut d],
        };
        for lease in leases {
            let o = lease.as_object_mut().unwrap();
            // The v2 schema predates named hosts (D259 H15).
            o.shift_remove("host");
            if o.shift_remove("memory_gib").is_some() {
                assert!(o.contains_key("sized_for"), "{o:?}");
                planned += 1;
            }
        }
        assert!(v2(kind).is_valid(&d), "v2 refuses {d}");
    }
    assert!(planned > 0);
    for s in ["ready", "pending", "unsatisfiable", "expired", "released"] {
        assert!(states.contains(s), "No {s} lease was printed: {states:?}");
    }
    assert!(
        kinds["lease"] >= 15 && kinds["list"] >= 5 && kinds["error"] >= 15,
        "{kinds:?}"
    );
}

/// `get` and `list` of a state file that holds no resident lease print documents v2's schemas
/// accept, whatever the records' states; and while a resident lease is in the file, `get` of a
/// lease that is not resident still does. (plant c2-plain-doc-has-resident)
#[test]
fn get_and_list_with_no_resident_lease_validate_against_v2s_schemas() {
    let ids = [
        "bbbbbbbb-0001-4000-8000-000000000001",
        "bbbbbbbb-0002-4000-8000-000000000002",
        "bbbbbbbb-0003-4000-8000-000000000003",
        "bbbbbbbb-0004-4000-8000-000000000004",
        "bbbbbbbb-0005-4000-8000-000000000005",
    ];
    let plain = vec![
        record(ids[0], "ready", Some("fake")),
        record(ids[1], "pending", Some("fake")),
        record(ids[2], "released", Some("fake")),
        record(ids[3], "unsatisfiable", None),
        expired(ids[4]),
    ];
    let env = Env::new();
    env.put(plain.clone());
    for id in ids {
        let d = doc(&env.run(&["lease", "get", id], &[], &[]));
        assert!(d.get("resident").is_none(), "{d}");
        assert!(v2("lease").is_valid(&d) && v3("lease").is_valid(&d), "{d}");
    }
    for line in [
        &["lease", "list"][..],
        &["lease", "list", "--all"][..],
        &["lease", "list", "--state", "expired"][..],
        &[
            "lease",
            "list",
            "--project",
            "demo",
            "--state",
            "ready,released",
        ][..],
    ] {
        let d = doc(&env.run(line, &[], &[]));
        assert!(v2("list").is_valid(&d) && v3("list").is_valid(&d), "{d}");
    }
    // A resident lease beside them: the others' documents are still v2's.
    let env = Env::new();
    let mut all = plain;
    all.push(resident(ID_A, "ready"));
    env.put(all);
    for id in ids {
        let d = doc(&env.run(&["lease", "get", id], &[], &[]));
        assert!(v2("lease").is_valid(&d), "{d}");
    }
    let d = doc(&env.run(&["lease", "list", "--state", "released"], &[], &[]));
    assert!(v2("list").is_valid(&d), "{d}");
}

/// The control: a resident lease's document, alone and in a list, and an error naming `resident`,
/// validate against v3's schemas and fail v2's, so a check above that accepted everything, or read
/// v3's schemas as v2's, could not pass. (plant c1-v2-schemas-are-v3s)
#[test]
fn a_resident_lease_and_an_error_naming_resident_pass_v3s_schemas_and_fail_v2s() {
    let mut env = Env::new();
    env.quiet_ssh();
    let log = Log::default();
    let mut docs = vec![doc(&env.run(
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
            "xs",
            "--resident",
        ],
        &fake(&log),
        &[ID_A],
    ))];
    docs.push(doc(&env.run(&["lease", "get", ID_A], &[], &[])));
    docs.push(doc(&env.run(&["lease", "renew", ID_A], &fake(&log), &[])));
    docs.push(doc(&env.run(&["lease", "release", ID_A], &fake(&log), &[])));
    for d in &docs {
        assert_eq!(d["resident"], Value::Bool(true), "{d}");
        assert!(v3("lease").is_valid(d), "v3 refuses {d}");
        assert!(!v2("lease").is_valid(d), "v2 accepts {d}");
    }
    let list = doc(&env.run(&["lease", "list", "--all"], &[], &[]));
    assert!(v3("list").is_valid(&list), "v3 refuses {list}");
    assert!(!v2("list").is_valid(&list), "v2 accepts {list}");
    for rest in [
        &["--resident=x"][..],
        &["--resident", "--resident"][..],
        &["--resident", "--plan", "p.json"][..],
        &["--epic", "7", "--resident"][..],
        &["--resident", "--size", "l"][..],
    ] {
        let mut args = vec![
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
        ];
        args.extend_from_slice(rest);
        let e = err(&env.run(&args, &fake(&log), &[ID_B]));
        assert_eq!(e["field"], "resident", "{rest:?}");
        assert!(v3("error").is_valid(&e), "v3 refuses {e}");
        assert!(!v2("error").is_valid(&e), "v2 accepts {e}");
    }
}
