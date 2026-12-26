//! `create --class` and what every command does with a lease that asked for a class, against a fake
//! driver in throwaway folders (lease-api.md, `create` and Class; docs/state.md, What a class lease
//! adds; D206 G4c, G4f; E1.15-T02-S12, #0574; E1.15-T02-S18, #0594).
//!
//! The fake driver answers whatever a test tells it to, so nothing here says what host a lease gets:
//! these tests check what the CLI asks a driver for, records and prints.

use super::super::create::default_size;
use super::*;

const WIN: &str = "windows/amd64";
const WINDOWS: [&str; 2] = ["--platform", WIN];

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

/// A stored `2xl` lease on `windows/amd64` that asked for `class`.
fn asked(id: &str, state: &str, class: &str) -> Record {
    Record {
        class: Some(class.to_owned()),
        platform: WIN.to_owned(),
        profile: "agent-windows".to_owned(),
        size: "2xl".to_owned(),
        ..record(id, state, Some("fake"))
    }
}

/// `--class`, in any spelling, asks the driver for the normalized class, prints it, and records it right
/// after `size`, `m` included. With no `--size`, class `c` is `2xl` and class `m` or `r` is `xl` there.
#[test]
fn create_asks_the_driver_for_the_class_and_prints_and_records_it() {
    for (given, class, size) in [
        (&["--class", "c"][..], "c", "2xl"),
        (&["--CLASS=C"][..], "c", "2xl"),
        (&["--class", " c\n"][..], "c", "2xl"),
        (&["--class", "m"][..], "m", "xl"),
        (&["--Class=M", "--size", "2xl"][..], "m", "2xl"),
        (&["--class", "c", "--size", "4xl"][..], "c", "4xl"),
        (&["--class", "m", "--size", "4XL"][..], "m", "4xl"),
        (&["--class", "r"][..], "r", "xl"),
        (&["--class", " R "][..], "r", "xl"),
        (&["--CLASS=R", "--size", "2xl"][..], "r", "2xl"),
        (&["--class", "r", "--size", "4xl"][..], "r", "4xl"),
    ] {
        let env = Env::new();
        let log = Log::default();
        let line = create(&[&WINDOWS[..], given].concat());
        let d = doc(&env.run(&line, &fake(&log), &[ID_A]));
        assert_eq!(
            log_of(&log),
            [format!(
                "place {ID_A} demo windows/amd64 agent-windows {size} 28800 proxy=None class={class}"
            )],
            "{given:?}"
        );
        assert_eq!(d["class"], class, "{given:?}");
        let keys: Vec<&String> = d.as_object().unwrap().keys().collect();
        let at = keys.iter().position(|k| *k == "size").unwrap();
        assert_eq!(keys[at + 1], "class", "{d}");
        assert_eq!(env.records()[0].class.as_deref(), Some(class), "{given:?}");
        let text = state_text(&env);
        assert!(
            text.contains(&format!(
                "\"size\":\"{size}\",\"class\":\"{class}\",\"ttl_seconds\":28800,"
            )),
            "{text}"
        );
    }
}

/// `--class` changes no default platform: it stays `linux/arm64`, whose driver refuses it. A size given
/// is asked as it is.
#[test]
fn a_class_keeps_the_default_platform_and_a_size_given() {
    for (rest, size, class) in [
        (&["--class", "c"][..], "2xl", "c"),
        (&["--class", "m"][..], "m", "m"),
        (&["--class", "c", "--size", "xl"][..], "xl", "c"),
        (&["--size", "s", "--class", "m"][..], "s", "m"),
        (&["--class", "r"][..], "m", "r"),
        (&["--class", "r", "--size", "l"][..], "l", "r"),
    ] {
        let env = Env::new();
        let log = Log::default();
        doc(&env.run(&create(rest), &fake(&log), &[ID_A]));
        assert_eq!(
            log_of(&log),
            [format!(
                "place {ID_A} demo linux/arm64 agent-linux {size} 28800 proxy=None class={class}"
            )],
            "{rest:?}"
        );
    }
}

/// The default size of a class lease: `2xl` for class `c` whatever the platform, and what a lease with
/// no class gets for class `m` and class `r` (D206 G4c, G4f).
#[test]
fn the_default_size_of_class_c_is_2xl_and_of_class_m_and_r_what_no_class_gives() {
    for platform in [WIN, "linux/arm64", "linux/amd64", "windows/arm64"] {
        assert_eq!(
            default_size(platform, None, Some("c"), false),
            "2xl",
            "{platform}"
        );
        for class in ["m", "r"] {
            assert_eq!(
                default_size(platform, None, Some(class), false),
                default_size(platform, None, None, false),
                "{platform} {class}"
            );
        }
    }
    for class in ["m", "r"] {
        assert_eq!(default_size(WIN, None, Some(class), false), "xl");
        assert_eq!(default_size("linux/arm64", None, Some(class), false), "m");
    }
}

/// The size the CLI picks for each class on `windows/amd64` is the smallest the driver has a type for.
#[test]
fn the_size_picked_for_a_class_is_the_drivers_smallest() {
    use agentspace_driver_ec2::{CLASSES, class_sizes_on};
    for class in CLASSES {
        assert_eq!(
            class_sizes_on(WIN, class).first(),
            Some(&default_size(WIN, None, Some(class), false)),
            "{class}"
        );
    }
}

/// The classes `--class` takes, the message that names them and the help's line on what is met are
/// fixed texts here and in `agentspace-values`, and each is the EC2 driver's.
#[test]
fn the_classes_and_sizes_named_are_the_drivers() {
    use agentspace_driver_ec2::{CLASSES, class_sizes_on};
    for class in CLASSES {
        assert_eq!(agentspace_values::class(class).as_deref(), Ok(class));
    }
    let refused = agentspace_values::class("x").unwrap_err().message;
    let (last, rest) = CLASSES.split_last().unwrap();
    let classes = format!("{} or {last}", rest.join(", "));
    assert!(refused.ends_with(&format!("Use {classes}.")), "{refused}");
    let [c, m, r] = CLASSES.map(|class| {
        let sizes = class_sizes_on(WIN, class);
        let (last, rest) = sizes.split_last().unwrap();
        format!("{} and {last}", rest.join(", "))
    });
    assert_eq!(m, r);
    let line =
        format!("A class, {classes}, is met on windows/amd64 alone: c at {c}, and m and r at {m}.");
    // The help breaks the line where it is full.
    let help = crate::help::CREATE.replace('\n', " ");
    assert!(help.contains(&line), "{line}");
}

/// Without `--class`, on Linux and on Windows, no byte printed or stored names one.
#[test]
fn a_line_without_class_prints_and_stores_the_bytes_it_did_before() {
    let env = Env::new();
    let log = Log::default();
    let out = env.run(&create(&WINDOWS), &fake(&log), &[ID_A]);
    assert_eq!(out.exit_code, 0);
    assert_eq!(
        log_of(&log),
        [format!(
            "place {ID_A} demo windows/amd64 agent-windows xl 28800 proxy=None"
        )]
    );
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "{\"id\":\"3f2a9c1e-7b4d-4e6a-8c2f-0a1b2c3d4e5f\",\"project\":\"demo\",\"state\":\"ready\",\
         \"platform\":\"windows/amd64\",\"profile\":\"agent-windows\",\"size\":\"xl\",\
         \"ttl_seconds\":28800,\"created_at\":\"2027-01-15T08:00:00Z\",\
         \"expires_at\":\"2027-01-15T09:00:00Z\",\"ssh\":{\
         \"host_alias\":\"agentspace-demo-3f2a9c1e\",\"user\":\"ubuntu\"}}\n"
    );
    assert_eq!(
        state_text(&env),
        "{\"version\":0,\"leases\":[{\"id\":\"3f2a9c1e-7b4d-4e6a-8c2f-0a1b2c3d4e5f\",\
         \"project\":\"demo\",\"state\":\"ready\",\"platform\":\"windows/amd64\",\
         \"profile\":\"agent-windows\",\"size\":\"xl\",\"ttl_seconds\":28800,\
         \"created_at\":\"2027-01-15T08:00:00Z\",\"touched_at\":\"2027-01-15T08:00:00Z\",\
         \"expires_at\":\"2027-01-15T09:00:00Z\",\"ssh\":{\
         \"host_alias\":\"agentspace-demo-3f2a9c1e\",\"user\":\"ubuntu\"},\
         \"driver\":\"fake\"}]}\n"
    );
}

/// A `pending` lease and an `unsatisfiable` one carry the class asked, as a `ready` one does, whatever
/// the platform and size.
#[test]
fn a_pending_or_unsatisfiable_lease_carries_the_class_asked() {
    let reasons = vec![Reason {
        code: "unsupported_platform",
        message: "Platform 'linux/arm64' has no class 'm'; a class is for windows/amd64 alone. \
                  Ask for one with --platform windows/amd64, or leave --class out."
            .to_owned(),
    }];
    for (placed, state) in [
        (Placed::Pending, "pending"),
        (Placed::Unsatisfiable { reasons }, "unsatisfiable"),
    ] {
        let env = Env::new();
        let log = Log::default();
        let d = doc(&env.run(
            &create(&["--class", "m"]),
            &answering(&log, placed),
            &[ID_A],
        ));
        assert_eq!(
            (d["state"].as_str(), d["class"].as_str()),
            (Some(state), Some("m"))
        );
        let records = env.records();
        assert_eq!(
            (records[0].state.as_str(), records[0].class.as_deref()),
            (state, Some("m"))
        );
    }
}

/// Any other value is `invalid_value` on `class`, exit 2, quoting the value as given, with no driver
/// asked and nothing recorded.
#[test]
fn another_class_is_invalid_value_with_nothing_asked_or_recorded() {
    for given in ["x", " X ", "cm", "c,m", "c8a", "c8a.8xlarge", "2xl", " "] {
        let env = Env::new();
        let log = Log::default();
        let out = env.run(&create(&["--class", given]), &fake(&log), &[ID_A]);
        assert_eq!(out.exit_code, 2, "{given:?}");
        assert_eq!(
            err(&out),
            serde_json::json!({
                "code": "invalid_value",
                "message": format!(
                    "Class '{given}' is not a class that agentspace offers. Use c, m or r."
                ),
                "field": "class",
            }),
            "{given:?}"
        );
        assert!(log_of(&log).is_empty(), "{given:?}");
        assert!(!env.state_dir().join("leases.json").exists(), "{given:?}");
    }
}

/// The class is checked after the size and before the TTL, wherever each stands on the line.
#[test]
fn a_bad_class_comes_after_a_bad_size_and_before_a_bad_ttl() {
    for (rest, code, field) in [
        (
            &["--ttl", "8", "--class", "x", "--size", "too-long-a-size"][..],
            "invalid_value",
            "size",
        ),
        (
            &["--ttl", "8", "--class", "x"][..],
            "invalid_value",
            "class",
        ),
        (
            &["--ttl", "48h", "--class", "x", "--size", "2xl"][..],
            "invalid_value",
            "class",
        ),
        (
            &["--class", "x", "--profile", "-x"][..],
            "invalid_value",
            "profile",
        ),
        (&["--class", "c", "--ttl", "48h"][..], "out_of_range", "ttl"),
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

/// `--class` beside `--gpu`, `--plan`, `--board`, `--epic` or `--resident` is a usage error, exit 2,
/// before any plan or board is read, with no driver asked and nothing recorded; its document is one the
/// error schema accepts.
#[test]
fn create_with_a_class_and_a_gpu_a_plan_a_board_or_resident_is_a_usage_error() {
    const BOARD: &str = "0a1b2c3d-0a1b-4c2d-8e3f-0a1b2c3d4e5f";
    const PLAN: &str = "no-such-plan.json";
    for (rest, field) in [
        (&["--class", "c", "--gpu", "l4"][..], "class"),
        (&["--gpu", "l4", "--class", "m"][..], "class"),
        (&["--class", "c", "--plan", PLAN][..], "class"),
        (&["--plan", PLAN, "--class", "c"][..], "class"),
        (
            &["--board", BOARD, "--epic", "7", "--class", "c"][..],
            "class",
        ),
        (
            &["--epic", "7", "--class", "c", "--board", BOARD][..],
            "class",
        ),
        (&["--class", "c", "--resident"][..], "resident"),
        (&["--resident", "--class", "m"][..], "resident"),
        (&["--class", "r", "--gpu", "l40s"][..], "class"),
        (&["--class", "r", "--plan", PLAN][..], "class"),
        (
            &["--board", BOARD, "--epic", "7", "--class", "r"][..],
            "class",
        ),
        (
            &["--epic", "7", "--class", "r", "--board", BOARD][..],
            "class",
        ),
        (&["--class", "r", "--resident"][..], "resident"),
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

/// `get` and `list` show the class asked, expired and unsatisfiable included, and no member for a lease
/// that asked for none.
#[test]
fn get_and_list_show_the_class_asked_and_no_member_for_another_lease() {
    const ID_C: &str = "bbbbbbbb-cccc-4ddd-8eee-ffffffffffff";
    let env = Env::new();
    let mut gone = asked(ID_C, "ready", "c");
    gone.expires_at = Some(format_time(NOW - 1));
    env.put(vec![
        asked(ID_A, "unsatisfiable", "m"),
        record(ID_B, "ready", Some("fake")),
        gone,
    ]);
    for (id, state, class) in [
        (ID_A, "unsatisfiable", Some("m")),
        (ID_B, "ready", None),
        (ID_C, "expired", Some("c")),
    ] {
        let d = doc(&env.run(&["lease", "get", id], &[], &[]));
        assert_eq!(d["state"], state);
        assert_eq!(d.get("class").and_then(Value::as_str), class, "{d}");
        assert_eq!(d.get("class").is_some(), class.is_some(), "{d}");
        let list = doc(&env.run(&["lease", "list"], &[], &[]));
        let leases = list["leases"].as_array().unwrap();
        let item = leases.iter().find(|l| l["id"] == id).unwrap();
        assert_eq!(*item, d);
    }
}

/// `renew`, `touch` and `release` keep the class asked, in the document and the record, a second
/// `release` too, and add none to a lease that asked for none.
#[test]
fn renew_touch_and_release_keep_the_class_asked() {
    let mut env = Env::new();
    // The lease with no class is on Linux, whose host a renew and a touch reach by ssh.
    env.quiet_ssh();
    env.put(vec![
        asked(ID_A, "ready", "c"),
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
        for (at, id, class) in [(0, ID_A, Some("c")), (1, ID_B, None)] {
            let d = doc(&env.run(&[line, &[id][..]].concat(), &fake(&log), &[]));
            assert_eq!(
                d.get("class").and_then(Value::as_str),
                class,
                "{n} {line:?} {d}"
            );
            assert_eq!(
                env.records()[at].class.as_deref(),
                class,
                "{n} {line:?}: the record"
            );
        }
    }
    assert_eq!(env.records()[0].state, "released");
    assert_eq!(state_text(&env).matches("\"class\"").count(), 1);
}
