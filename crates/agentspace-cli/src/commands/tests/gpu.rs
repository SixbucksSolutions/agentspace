//! `create --gpu` and what every command does with a lease that asked for a GPU, against a fake driver
//! in throwaway folders (lease-api.md, `create` and GPU; docs/state.md, What a GPU lease adds; D206
//! G1 to G3; E1.15-T01-S01, #0544).
//!
//! The fake driver answers whatever a test tells it to, so nothing here says what host a lease gets:
//! these tests check what the CLI asks a driver for, records and prints.

use super::*;

const WINDOWS: [&str; 2] = ["--platform", "windows/amd64"];

fn fake(log: &Log) -> Vec<Box<dyn Driver>> {
    vec![Box::new(Fake::new("fake", log))]
}

fn answering(log: &Log, placed: Placed) -> Vec<Box<dyn Driver>> {
    let mut f = Fake::new("fake", log);
    f.placed = placed;
    vec![Box::new(f)]
}

/// `lease create --project demo` and then `rest`.
fn create<'a>(rest: &[&'a str]) -> Vec<&'a str> {
    let mut line = vec!["lease", "create", "--project", "demo"];
    line.extend_from_slice(rest);
    line
}

fn state_text(env: &Env) -> String {
    std::fs::read_to_string(env.state_dir().join("leases.json")).unwrap()
}

/// A stored lease on `windows/amd64` that asked for `model`.
fn asked(id: &str, state: &str, model: &str) -> Record {
    Record {
        gpu: Some(model.to_owned()),
        platform: "windows/amd64".to_owned(),
        profile: "agent-windows".to_owned(),
        ..record(id, state, Some("fake"))
    }
}

/// `--gpu`, in any spelling, asks the driver for the normalized model, prints it, and records it
/// right after `size`.
#[test]
fn create_asks_the_driver_for_the_gpu_and_prints_and_records_it() {
    for (given, model) in [
        (&["--gpu", "l4"][..], "l4"),
        (&["--GPU=L4"][..], "l4"),
        (&["--gpu", " l4\n"][..], "l4"),
        (&["--gpu", "l40s"][..], "l40s"),
        (&["--GPU=L40S"][..], "l40s"),
    ] {
        let env = Env::new();
        let log = Log::default();
        let line = create(&[&WINDOWS[..], given].concat());
        let d = doc(&env.run(&line, &fake(&log), &[ID_A]));
        assert_eq!(
            log_of(&log),
            [format!(
                "place {ID_A} demo windows/amd64 agent-windows xl 28800 proxy=None gpu={model}"
            )],
            "{given:?}"
        );
        assert_eq!(d["gpu"], model, "{given:?}");
        assert_eq!(env.records()[0].gpu.as_deref(), Some(model), "{given:?}");
        let text = state_text(&env);
        assert!(
            text.contains(&format!(
                "\"size\":\"xl\",\"gpu\":\"{model}\",\"ttl_seconds\":28800,"
            )),
            "{text}"
        );
    }
}

/// `--gpu` changes no default platform: it stays `linux/arm64`, whose driver refuses it. The default
/// size is `xl`, whatever the platform, and a size given is asked as it is (D206 G3, G4a).
#[test]
fn a_gpu_keeps_the_default_platform_and_makes_the_default_size_xl() {
    let env = Env::new();
    let log = Log::default();
    doc(&env.run(&create(&["--gpu", "l4"]), &fake(&log), &[ID_A]));
    assert_eq!(
        log_of(&log),
        [format!(
            "place {ID_A} demo linux/arm64 agent-linux xl 28800 proxy=None gpu=l4"
        )]
    );
    for (given, size) in [("2xl", "2xl"), ("4xl", "4xl"), ("m", "m")] {
        let env = Env::new();
        let log = Log::default();
        let line = create(&[&WINDOWS[..], &["--gpu", "l4", "--size", given]].concat());
        doc(&env.run(&line, &fake(&log), &[ID_A]));
        assert_eq!(
            log_of(&log),
            [format!(
                "place {ID_A} demo windows/amd64 agent-windows {size} 28800 proxy=None gpu=l4"
            )]
        );
    }
}

/// The size the CLI picks for `windows/amd64` and for a GPU is the smallest the driver has a type for
/// there, with no GPU and with each (D206 G4b).
#[test]
fn the_size_picked_for_windows_and_for_a_gpu_is_the_drivers_smallest() {
    use super::super::create::default_size;
    use agentspace_driver_ec2::{GPUS, gpu_sizes_on, sizes_on};
    let win = "windows/amd64";
    assert_eq!(
        sizes_on(win).first(),
        Some(&default_size(win, None, None, false))
    );
    for gpu in GPUS {
        assert_eq!(
            gpu_sizes_on(win, gpu).first(),
            Some(&default_size(win, Some(gpu), None, false)),
            "{gpu}"
        );
    }
}

/// The default size of every kind of line, from the platform, the GPU and `--resident` alone (D206
/// G4a, G4b; D138 R1).
#[test]
fn the_default_size_comes_from_the_platform_the_gpu_and_resident() {
    use super::super::create::default_size;
    for (platform, gpu, resident, size) in [
        ("linux/arm64", None, false, "m"),
        ("linux/amd64", None, false, "m"),
        ("windows/arm64", None, false, "m"),
        ("linux/arm64", None, true, "xs"),
        ("linux/amd64", None, true, "xs"),
        ("windows/arm64", None, true, "xs"),
        ("windows/amd64", None, false, "xl"),
        ("windows/amd64", None, true, "xl"),
        ("windows/amd64", Some("l4"), false, "xl"),
        ("windows/amd64", Some("l40s"), false, "xl"),
        ("linux/arm64", Some("l4"), false, "xl"),
        ("linux/amd64", Some("l40s"), false, "xl"),
    ] {
        assert_eq!(
            default_size(platform, gpu, None, resident),
            size,
            "{platform} {gpu:?} {resident}"
        );
    }
}

/// Without `--gpu`, the driver is asked for none, and the document and the record are, byte for byte,
/// what they were before v1.15.
#[test]
fn a_line_without_gpu_prints_and_stores_the_bytes_it_did_before() {
    let env = Env::new();
    let log = Log::default();
    let out = env.run(&create(&[]), &fake(&log), &[ID_A]);
    assert_eq!(out.exit_code, 0);
    assert_eq!(
        log_of(&log),
        [format!(
            "place {ID_A} demo linux/arm64 agent-linux m 28800 proxy=None"
        )]
    );
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "{\"id\":\"3f2a9c1e-7b4d-4e6a-8c2f-0a1b2c3d4e5f\",\"project\":\"demo\",\"state\":\"ready\",\
         \"platform\":\"linux/arm64\",\"profile\":\"agent-linux\",\"size\":\"m\",\
         \"ttl_seconds\":28800,\"created_at\":\"2027-01-15T08:00:00Z\",\
         \"expires_at\":\"2027-01-15T09:00:00Z\",\"ssh\":{\
         \"host_alias\":\"agentspace-demo-3f2a9c1e\",\"user\":\"ubuntu\"}}\n"
    );
    assert_eq!(
        state_text(&env),
        "{\"version\":0,\"leases\":[{\"id\":\"3f2a9c1e-7b4d-4e6a-8c2f-0a1b2c3d4e5f\",\
         \"project\":\"demo\",\"state\":\"ready\",\"platform\":\"linux/arm64\",\
         \"profile\":\"agent-linux\",\"size\":\"m\",\"ttl_seconds\":28800,\
         \"created_at\":\"2027-01-15T08:00:00Z\",\"touched_at\":\"2027-01-15T08:00:00Z\",\
         \"expires_at\":\"2027-01-15T09:00:00Z\",\"ssh\":{\
         \"host_alias\":\"agentspace-demo-3f2a9c1e\",\"user\":\"ubuntu\"},\
         \"driver\":\"fake\"}]}\n"
    );
}

/// A `pending` lease and an `unsatisfiable` one carry the GPU asked, as a `ready` one does, whatever
/// the platform and size (D206 G2).
#[test]
fn a_pending_or_unsatisfiable_lease_carries_the_gpu_asked() {
    let reasons = vec![
        Reason {
            code: "unsupported_platform",
            message: "Platform 'linux/arm64' has no GPU 'l40s'; a GPU lease is for windows/amd64 \
                      alone. Ask for one with --platform windows/amd64."
                .to_owned(),
        },
        Reason {
            code: "unsupported_size",
            message:
                "Size 's' has no GPU 'l40s'; a GPU lease takes sizes xl, 2xl and 4xl. Ask for \
                      one with --size xl, or a larger size."
                    .to_owned(),
        },
    ];
    for (placed, state) in [
        (Placed::Pending, "pending"),
        (Placed::Unsatisfiable { reasons }, "unsatisfiable"),
    ] {
        let env = Env::new();
        let log = Log::default();
        let d = doc(&env.run(
            &create(&["--gpu", "l40s", "--size", "s"]),
            &answering(&log, placed),
            &[ID_A],
        ));
        assert_eq!(
            (d["state"].as_str(), d["gpu"].as_str()),
            (Some(state), Some("l40s"))
        );
        let records = env.records();
        assert_eq!(
            (records[0].state.as_str(), records[0].gpu.as_deref()),
            (state, Some("l40s"))
        );
    }
}

/// Any other value is `invalid_value` on `gpu`, exit 2, quoting the value as given, with no driver
/// asked and nothing recorded.
#[test]
fn another_gpu_is_invalid_value_with_nothing_asked_or_recorded() {
    for given in [
        "a10g",
        " A10G ",
        "l40",
        "L4 0S",
        "l4,l40s",
        "g6.xlarge",
        "99",
        " ",
    ] {
        let env = Env::new();
        let log = Log::default();
        let out = env.run(&create(&["--gpu", given]), &fake(&log), &[ID_A]);
        assert_eq!(out.exit_code, 2, "{given:?}");
        assert_eq!(
            err(&out),
            serde_json::json!({
                "code": "invalid_value",
                "message": format!(
                    "GPU '{given}' is not a GPU that agentspace offers. Use l4 or l40s."
                ),
                "field": "gpu",
            }),
            "{given:?}"
        );
        assert!(log_of(&log).is_empty(), "{given:?}");
        assert!(!env.state_dir().join("leases.json").exists(), "{given:?}");
    }
}

/// The models `--gpu` takes, the message that names them and the help's line on what is met are fixed
/// texts here and in `agentspace-values`, and each is what the EC2 driver has GPU types for (D206 G1, G4).
#[test]
fn the_models_and_sizes_named_are_the_drivers() {
    use agentspace_driver_ec2::{GPUS, SIZES, gpu_type_on};
    for model in GPUS {
        assert_eq!(agentspace_values::gpu(model).as_deref(), Ok(model));
    }
    let refused = agentspace_values::gpu("a10g").unwrap_err().message;
    let named = format!("Use {}.", GPUS.join(" or "));
    assert!(refused.ends_with(&named), "{refused}");
    for model in GPUS {
        let met: Vec<&str> = SIZES
            .into_iter()
            .filter(|size| gpu_type_on("windows/amd64", model, size).is_some())
            .collect();
        let (last, rest) = met.split_last().unwrap();
        let line = format!(
            "A GPU, {}, is met on windows/amd64 alone, at {} and {last}.\n",
            GPUS.join(" or "),
            rest.join(", ")
        );
        assert!(crate::help::CREATE.contains(&line), "{line}");
    }
}

/// The GPU is checked right after the size and before the TTL, wherever each stands on the line.
#[test]
fn a_bad_gpu_comes_after_a_bad_size_and_before_a_bad_ttl() {
    for (rest, code, field) in [
        (
            &["--ttl", "8", "--gpu", "a10g", "--size", "too-long-a-size"][..],
            "invalid_value",
            "size",
        ),
        (&["--ttl", "8", "--gpu", "a10g"][..], "invalid_value", "gpu"),
        (
            &["--ttl", "48h", "--gpu", "a10g", "--size", "m"][..],
            "invalid_value",
            "gpu",
        ),
        (
            &["--gpu", "a10g", "--profile", "-x"][..],
            "invalid_value",
            "profile",
        ),
        (&["--gpu", "l4", "--ttl", "48h"][..], "out_of_range", "ttl"),
    ] {
        let env = Env::new();
        let log = Log::default();
        let e = err(&env.run(&create(rest), &fake(&log), &[ID_A]));
        assert_eq!(
            (e["code"].as_str(), e["field"].as_str()),
            (Some(code), Some(field)),
            "{rest:?}"
        );
        assert!(log_of(&log).is_empty(), "{rest:?}");
    }
}

/// `--gpu` beside `--plan`, `--board`, `--epic` or `--resident` is a usage error, exit 2, before any
/// plan or board is read, with no driver asked and nothing recorded; its document is one the error
/// schema accepts.
#[test]
fn create_with_gpu_and_a_plan_a_board_or_resident_is_a_usage_error() {
    const BOARD: &str = "0a1b2c3d-0a1b-4c2d-8e3f-0a1b2c3d4e5f";
    for (rest, field) in [
        (&["--gpu", "l4", "--plan", "no-such-plan.json"][..], "gpu"),
        (&["--plan", "no-such-plan.json", "--gpu", "l4"][..], "gpu"),
        (&["--board", BOARD, "--epic", "7", "--gpu", "l4"][..], "gpu"),
        (&["--epic", "7", "--gpu", "l4", "--board", BOARD][..], "gpu"),
        (&["--gpu", "l4", "--resident"][..], "resident"),
        (&["--resident", "--gpu", "l4"][..], "resident"),
    ] {
        let env = Env::new();
        let log = Log::default();
        let out = env.run(&create(rest), &fake(&log), &[ID_A]);
        assert_eq!(out.exit_code, 2, "{rest:?}");
        let e = err(&out);
        assert_eq!(
            (e["code"].as_str(), e["field"].as_str()),
            (Some("usage"), Some(field)),
            "{rest:?}"
        );
        assert_eq!(
            agentspace_state::validate_schema("error.output", &e),
            Some(true),
            "{e}"
        );
        assert!(log_of(&log).is_empty(), "{rest:?}");
        assert!(!env.state_dir().join("leases.json").exists(), "{rest:?}");
    }
}

/// `get` and `list` show the GPU asked, expired and unsatisfiable included, and no member for a lease
/// that asked for none.
#[test]
fn get_and_list_show_the_gpu_asked_and_no_member_for_another_lease() {
    const ID_C: &str = "bbbbbbbb-cccc-4ddd-8eee-ffffffffffff";
    let env = Env::new();
    let mut gone = asked(ID_C, "ready", "l40s");
    gone.expires_at = Some(format_time(NOW - 1));
    env.put(vec![
        asked(ID_A, "unsatisfiable", "l4"),
        record(ID_B, "ready", Some("fake")),
        gone,
    ]);
    for (id, state, gpu) in [
        (ID_A, "unsatisfiable", Some("l4")),
        (ID_B, "ready", None),
        (ID_C, "expired", Some("l40s")),
    ] {
        let d = doc(&env.run(&["lease", "get", id], &[], &[]));
        assert_eq!(d["state"], state);
        assert_eq!(d.get("gpu").and_then(Value::as_str), gpu, "{d}");
        assert_eq!(d.get("gpu").is_some(), gpu.is_some(), "{d}");
        let list = doc(&env.run(&["lease", "list"], &[], &[]));
        let leases = list["leases"].as_array().unwrap();
        let item = leases.iter().find(|l| l["id"] == id).unwrap();
        assert_eq!(*item, d);
    }
}

/// `renew`, `touch` and `release` keep the GPU asked, in the document and the record, a second
/// `release` too, and add none to a lease that asked for none.
#[test]
fn renew_touch_and_release_keep_the_gpu_asked() {
    let mut env = Env::new();
    // The lease with no GPU is on Linux, whose host a renew and a touch reach by ssh.
    env.quiet_ssh();
    env.put(vec![
        asked(ID_A, "ready", "l40s"),
        record(ID_B, "ready", Some("fake")),
    ]);
    let log = Log::default();
    for (n, line) in [
        &["lease", "renew"][..],
        &["lease", "touch"][..],
        &["lease", "release"][..],
        &["lease", "release"][..],
    ]
    .iter()
    .enumerate()
    {
        for (at, id, gpu) in [(0, ID_A, Some("l40s")), (1, ID_B, None)] {
            let d = doc(&env.run(&[line, &[id][..]].concat(), &fake(&log), &[]));
            assert_eq!(
                d.get("gpu").and_then(Value::as_str),
                gpu,
                "{n} {line:?} {d}"
            );
            assert_eq!(
                env.records()[at].gpu.as_deref(),
                gpu,
                "{n} {line:?}: the record"
            );
        }
    }
    assert_eq!(env.records()[0].state, "released");
    assert_eq!(state_text(&env).matches("\"gpu\"").count(), 1);
}
