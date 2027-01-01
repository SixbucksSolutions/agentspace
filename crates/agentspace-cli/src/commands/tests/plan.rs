//! `create --plan` against a fake driver in throwaway folders (lease-api.md, Plan and `create`;
//! docs/state.md, What a plan lease adds; D73 to D76, D81), and the documents of a command line
//! with no `--plan` against contract v0's schemas (D76).

use serde_json::json;

use super::*;

/// #0203's staffing plan (lease-api.md, Plan): its busiest turn, `T03`, has 4 agents at once.
const PLAN_0203: &str = r#"{"name":"v0.09","turns":[{"name":"T03","stories":[{"name":"E0.09-T03-S01","subagents":[
  {"name":"implementer","model":"Opus","effort":"high"},
  {"name":"test author","model":"Sonnet","effort":"high"},
  {"name":"runner","model":"Sonnet","effort":"medium"},
  {"name":"reviewer","model":"Opus","effort":"high","after":["implementer","test author","runner"]}]}]}]}"#;

/// A plan whose one turn, `T01`, has one story of `subagents` that start after none of the others:
/// `subagents` + 1 agents at once. No `name`.
fn wide_plan(subagents: usize) -> String {
    let list: Vec<Value> = (0..subagents)
        .map(|i| json!({"name": format!("a{i}"), "model": "Opus 5.5", "effort": "high"}))
        .collect();
    json!({"turns": [{"name": "T01", "stories": [{"name": "S01", "subagents": list}]}]}).to_string()
}

fn put_plan(env: &Env, name: &str, text: &str) {
    std::fs::write(env.dir.path().join(name), text).unwrap();
}

fn fake(log: &Log) -> Vec<Box<dyn Driver>> {
    vec![Box::new(Fake::new("fake", log))]
}

const TOO_LARGE_33: &str =
    "Plan's busiest turn 'T01' has 33 agents at once; the largest size a plan takes, xl, holds 32.";

#[test]
fn create_with_a_plan_places_the_size_picked_and_prints_and_records_sized_for() {
    let env = Env::new();
    put_plan(&env, "plan.json", PLAN_0203);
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
            "--plan",
            "plan.json",
        ],
        &fake(&log),
        &[ID_A],
    );
    let d = doc(&out);
    // The driver is asked as a `--size m --memory 16` lease would ask it: 4 agents get m (D131), and the
    // memory such a plan asks for by itself (D217 M4).
    assert_eq!(
        log_of(&log),
        vec![format!(
            "place {ID_A} demo linux/arm64 agent-linux m 28800 proxy=None memory=16"
        )]
    );
    assert_eq!(d["size"], "m");
    assert_eq!(
        d["sized_for"],
        json!({"plan": "v0.09", "turn": "T03", "agents": 4})
    );
    // In lease-api.md's order, right after `size`, then the memory, and the plan itself is in no output.
    let keys: Vec<&str> = d.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(
        &keys[..9],
        [
            "id",
            "project",
            "host",
            "state",
            "platform",
            "profile",
            "size",
            "sized_for",
            "memory_gib"
        ]
    );
    assert!(d.get("plan").is_none());
    let text = String::from_utf8(out.stdout.clone()).unwrap();
    assert!(
        !text.contains("Sonnet") && !text.contains("medium"),
        "{text}"
    );
    // The record keeps both, the plan as parsed.
    let r = &env.records()[0];
    assert_eq!(
        r.sized_for,
        Some(agentspace_state::SizedFor {
            plan: Some("v0.09".to_owned()),
            turn: "T03".to_owned(),
            agents: 4,
        })
    );
    assert_eq!(
        r.plan,
        Some(serde_json::from_str::<Value>(PLAN_0203).unwrap())
    );
    assert_eq!((r.memory_gib, &d["memory_gib"]), (Some(16), &json!(16)));
    assert_eq!(r.driver.as_deref(), Some("fake"));
}

#[test]
fn each_count_of_agents_gets_lease_apis_size() {
    // Agents at once are subagents + 1 (D27): 2 is s, 3 to 12 m (D131's floor and F1), 13 to 28
    // l, 29 to 32 xl.
    for (subagents, size) in [
        (1, "s"),
        (2, "m"),
        (3, "m"),
        (8, "m"),
        (11, "m"),
        (12, "l"),
        (27, "l"),
        (28, "xl"),
        (31, "xl"),
    ] {
        let env = Env::new();
        put_plan(&env, "p.json", &wide_plan(subagents));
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
                "--plan=p.json",
            ],
            &fake(&log),
            &[ID_A],
        ));
        assert_eq!(d["size"], size, "{subagents} subagents");
        // A plan with no name gives a sized_for with no plan member, never a null.
        assert_eq!(
            d["sized_for"],
            json!({"turn": "T01", "agents": subagents + 1}),
            "{subagents} subagents"
        );
        assert!(log_of(&log)[0].contains(&format!(" {size} 28800 ")));
    }
}

/// A plan on `windows/amd64` gets the size its agents need, and `l` at the least, that platform's smallest,
/// with `sized_for` and the memory its agents need as on any platform (D249 W3; D217 M4).
#[test]
fn a_plan_on_windows_amd64_is_l_at_the_least_and_else_its_own_size() {
    for (subagents, size, memory) in [
        (1, "l", 6),
        (2, "l", 16),
        (11, "l", 16),
        (12, "l", 17),
        (27, "l", 32),
        (28, "xl", 33),
        (31, "xl", 36),
    ] {
        let env = Env::new();
        put_plan(&env, "p.json", &wide_plan(subagents));
        let log = Log::default();
        let d = doc(&env.run(
            &[
                "lease",
                "create",
                "--host",
                "gpu-desktop",
                "--project",
                "demo",
                "--platform",
                "windows/amd64",
                "--plan=p.json",
            ],
            &fake(&log),
            &[ID_A],
        ));
        assert_eq!(d["size"], size, "{subagents} subagents");
        assert_eq!(
            d["sized_for"],
            json!({"turn": "T01", "agents": subagents + 1})
        );
        assert_eq!(
            log_of(&log),
            [format!(
                "place {ID_A} demo windows/amd64 agent-windows {size} 28800 proxy=None memory={memory}"
            )]
        );
    }
}

/// The plan of the most agents a turn may have, 32, is `xl` on every platform, and one agent more is
/// `plan_too_large` at `xl` with the same limit: no plan picks `2xl` or `4xl` (D193; D206 G4d).
#[test]
fn the_largest_plan_is_xl_on_every_platform_and_no_plan_picks_2xl_or_4xl() {
    for platform in ["linux/arm64", "linux/amd64", "windows/amd64"] {
        for (subagents, state) in [(31, "ready"), (32, "unsatisfiable")] {
            let mut env = Env::new();
            env.vars
                .insert("AGENTSPACE_PROXY_COMMAND".to_owned(), "proxy %h".into());
            put_plan(&env, "p.json", &wide_plan(subagents));
            let log = Log::default();
            let line = [
                "lease",
                "create",
                "--host",
                "architect",
                "--project",
                "demo",
                "--platform",
                platform,
                "--plan=p.json",
            ];
            let d = doc(&env.run(&line, &fake(&log), &[ID_A]));
            assert_eq!(d["size"], "xl", "{platform} {subagents}");
            assert_eq!(d["state"], state, "{platform} {subagents}");
            assert_eq!(env.records()[0].size, "xl", "{platform} {subagents}");
            if state == "unsatisfiable" {
                assert_eq!(
                    d["reasons"],
                    json!([{"code": "plan_too_large", "message": TOO_LARGE_33}])
                );
            }
        }
    }
}

#[test]
fn a_plan_no_size_holds_is_plan_too_large_alone_at_xl_and_no_driver_places_it() {
    let mut env = Env::new();
    env.vars
        .insert("AGENTSPACE_PROXY_COMMAND".to_owned(), "proxy %h".into());
    put_plan(&env, "big.json", &wide_plan(32));
    let log = Log::default();
    // An unsupported platform and profile change nothing: the reason is alone.
    let out = env.run(
        &[
            "lease",
            "create",
            "--host",
            "gpu-desktop",
            "--project",
            "demo",
            "--platform",
            "windows/amd64",
            "--profile",
            "agent-linux@2",
            "--plan",
            "big.json",
        ],
        &fake(&log),
        &[ID_A],
    );
    let d = doc(&out);
    assert!(log_of(&log).is_empty(), "{:?}", log_of(&log));
    assert_eq!(d["state"], "unsatisfiable");
    assert_eq!(d["size"], "xl");
    assert_eq!(
        d["reasons"],
        json!([{"code": "plan_too_large", "message": TOO_LARGE_33}])
    );
    assert_eq!(d["sized_for"], json!({"turn": "T01", "agents": 33}));
    let r = &env.records()[0];
    assert_eq!(r.state, "unsatisfiable");
    assert_eq!(r.driver.as_deref(), Some("fake"));
    assert!(r.plan.is_some());
    // No file was made for it: the throwaway home holds the state folder, the plan and the world's
    // own tripwires alone.
    let mut names: Vec<String> = std::fs::read_dir(env.dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [".agentspace", "aws-tripwire", "big.json", "ssh-tripwire"]
    );
}

#[test]
fn a_plan_too_large_still_needs_a_driver_first() {
    let env = Env::new();
    put_plan(&env, "big.json", &wide_plan(32));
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
            "--plan",
            "big.json",
        ],
        &[],
        &[ID_A],
    );
    assert_eq!(out.exit_code, 1);
    assert_eq!(
        err(&out)["message"],
        "agentspace lease create failed: No lease driver is available. Nothing was recorded."
    );
    assert!(env.records().is_empty());
}

#[test]
fn a_plan_too_large_still_checks_the_way_to_reach_the_host() {
    let mut env = Env::new();
    put_plan(&env, "big.json", &wide_plan(32));
    let log = Log::default();
    // No override, and no ProxyCommand program beside the program: the place's own failure.
    let bin = env.dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    env.own_exe = bin.join("agentspace.exe");
    let line = [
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
    ];
    let out = env.run(&line, &fake(&log), &[ID_A]);
    assert_eq!(out.exit_code, 1);
    assert_eq!(
        err(&out)["message"],
        "agentspace lease create failed: The lease's way to reach its host cannot be found: \
         agentspace's ProxyCommand program is not installed beside this program. No lease was \
         recorded."
    );
    assert!(env.records().is_empty());
    // With the program beside it, the lease is recorded.
    std::fs::write(bin.join("agentspace-ssh-proxy.exe"), b"").unwrap();
    let d = doc(&env.run(&line, &fake(&log), &[ID_A]));
    assert_eq!(d["reasons"][0]["code"], "plan_too_large");
    assert!(log_of(&log).is_empty());
}

#[test]
fn the_plan_is_checked_after_the_profile_and_before_the_ttl_and_before_any_wait() {
    let env = Env::new();
    let log = Log::default();
    let run = |line: &[&str]| err(&env.run(line, &fake(&log), &[ID_A]));
    let e = run(&[
        "lease",
        "create",
        "--host",
        "architect",
        "--project",
        "demo",
        "--ttl",
        "8",
        "--plan",
        "none.json",
        "--profile",
        "a b",
    ]);
    assert_eq!(e["field"], "profile");
    let e = run(&[
        "lease",
        "create",
        "--host",
        "architect",
        "--project",
        "demo",
        "--ttl",
        "8",
        "--plan",
        "none.json",
    ]);
    assert_eq!(e["code"], "invalid_value");
    assert_eq!(e["field"], "plan");
    assert_eq!(
        e["message"],
        "Plan 'none.json' is not a valid plan: the file could not be read."
    );
    // A refused plan records nothing, and is refused before the lock or the records are touched.
    assert!(!env.state_dir().exists());
    assert!(log_of(&log).is_empty());
}

#[test]
fn a_plan_parse_refuses_is_invalid_value_for_plan_with_its_why() {
    let env = Env::new();
    put_plan(
        &env,
        "cycle.json",
        r#"{"turns":[{"name":"T","stories":[{"name":"S","subagents":[
          {"name":"a","model":"m","effort":"e","after":["b"]},
          {"name":"b","model":"m","effort":"e","after":["a"]}]}]}]}"#,
    );
    let out = env.run(
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
            "--plan",
            "cycle.json",
        ],
        &[],
        &[ID_A],
    );
    assert_eq!(out.exit_code, 2);
    let e = err(&out);
    assert_eq!(e["field"], "plan");
    assert_eq!(
        e["message"],
        "Plan 'cycle.json' is not a valid plan: the subagents of story 'S' start after each \
         other in a cycle."
    );
}

#[test]
fn plan_with_size_is_a_usage_error_for_plan() {
    let env = Env::new();
    put_plan(&env, "plan.json", PLAN_0203);
    let out = env.run(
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
        ],
        &[],
        &[ID_A],
    );
    assert_eq!(out.exit_code, 2);
    let e = err(&out);
    assert_eq!(e["code"], "usage");
    assert_eq!(e["field"], "plan");
}

/// A `ready` lease made with a plan, as `create` records it.
fn planned(id: &str, state: &str) -> Record {
    let mut r = record(id, state, Some("fake"));
    r.size = "m".to_owned();
    r.sized_for = Some(agentspace_state::SizedFor {
        plan: Some("v0.09".to_owned()),
        turn: "T03".to_owned(),
        agents: 4,
    });
    r.plan = Some(serde_json::from_str(PLAN_0203).unwrap());
    r
}

#[test]
fn get_list_renew_and_release_print_sized_for_as_create_did_and_keep_the_plan() {
    let mut env = Env::new();
    env.quiet_ssh();
    env.put(vec![planned(ID_A, "ready"), planned(ID_B, "pending")]);
    let log = Log::default();
    let drivers = fake(&log);
    let want = json!({"plan": "v0.09", "turn": "T03", "agents": 4});
    let docs = [
        doc(&env.run(&["lease", "get", ID_A], &drivers, &[])),
        doc(&env.run(&["lease", "get", ID_B], &drivers, &[])),
        doc(&env.run(&["lease", "renew", ID_A, "--ttl", "2h"], &drivers, &[])),
        doc(&env.run(&["lease", "release", ID_A], &drivers, &[])),
        doc(&env.run(&["lease", "release", ID_B], &drivers, &[])),
    ];
    for d in &docs {
        assert_eq!(d["sized_for"], want, "{d}");
        assert!(d.get("plan").is_none(), "{d}");
    }
    let list = doc(&env.run(&["lease", "list", "--all"], &drivers, &[]));
    assert_eq!(list["leases"].as_array().unwrap().len(), 2);
    for d in list["leases"].as_array().unwrap() {
        assert_eq!(d["sized_for"], want, "{d}");
        assert!(d.get("plan").is_none(), "{d}");
    }
    for r in env.records() {
        assert_eq!(r.sized_for, planned(ID_A, "ready").sized_for);
        assert_eq!(r.plan, planned(ID_A, "ready").plan);
    }
}

/// Contract v0's schemas, kept unchanged under `schemas/v0/` (lease-api.md, Schemas; D76).
fn v0(name: &str) -> jsonschema::Validator {
    let text = match name {
        "lease" => include_str!("../../../../../schemas/v0/lease.output.schema.json"),
        "list" => include_str!("../../../../../schemas/v0/lease-list.output.schema.json"),
        _ => include_str!("../../../../../schemas/v0/error.output.schema.json"),
    };
    jsonschema::draft202012::new(&serde_json::from_str::<Value>(text).unwrap()).unwrap()
}

#[test]
fn a_command_line_with_no_plan_prints_documents_v0s_schemas_accept() {
    let lease = v0("lease");
    let list = v0("list");
    let error = v0("error");
    // The check can fail: a plan lease's document is not v0's.
    let env = Env::new();
    env.put(vec![planned(ID_A, "ready")]);
    let d = doc(&env.run(&["lease", "get", ID_A], &[], &[]));
    assert!(
        !lease.is_valid(&d),
        "A plan lease's document MUST fail v0's schema"
    );

    let mut env = Env::new();
    env.quiet_ssh();
    let log = Log::default();
    let drivers = fake(&log);
    let mut docs = Vec::new();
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
            ID_A,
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
                "xxl",
            ][..],
            ID_B,
        ),
    ] {
        docs.push(doc(&env.run(line, &drivers, &[id])));
    }
    docs.push(doc(&env.run(&["lease", "get", ID_A], &drivers, &[])));
    docs.push(doc(&env.run(&["lease", "renew", ID_A], &drivers, &[])));
    docs.push(doc(&env.run(&["lease", "release", ID_A], &drivers, &[])));
    // Every new lease names its host, the one member v0 did not have here (D259 H15).
    let without_host = |d: &mut Value| {
        assert_eq!(
            d.as_object_mut().unwrap().shift_remove("host"),
            Some(json!("architect"))
        );
    };
    for d in &mut docs {
        without_host(d);
        assert!(lease.is_valid(d), "{d}");
    }
    let mut all = doc(&env.run(&["lease", "list", "--all"], &drivers, &[]));
    assert_eq!(all["leases"].as_array().unwrap().len(), 2);
    for d in all["leases"].as_array_mut().unwrap() {
        without_host(d);
    }
    assert!(list.is_valid(&all));
    for line in [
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
            "",
        ][..],
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "a b",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
        ][..],
        &["lease", "get", ID_B, "x"][..],
        &["lease", "renew", ID_A, "--ttl", "48h"][..],
        &["lease", "get", "aaaaaaaa-bbbb-4ccc-8ddd-000000000000"][..],
        &["lease", "renew", ID_A][..],
    ] {
        let out = env.run(line, &drivers, &[]);
        assert_ne!(out.exit_code, 0, "{line:?}");
        assert!(error.is_valid(&err(&out)), "{line:?}");
    }
}
