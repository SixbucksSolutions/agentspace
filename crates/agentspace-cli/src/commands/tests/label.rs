//! `create --label` and what every command does with a lease that has a label, against a fake driver in
//! throwaway folders (lease-api.md, `create` and Label; docs/state.md, What a label adds; D210 Y9;
//! E1.15-T02-S15, #0586).
//!
//! What the label does to the host's name is in console_name.rs.

use super::*;

/// The plan of one turn whose 2 agents get size `s`.
const PLAN: &str = r#"{"turns":[{"name":"T01","stories":[{"name":"S01","subagents":[
  {"name":"a","model":"Opus","effort":"high"}]}]}]}"#;

fn fake(log: &Log) -> Vec<Box<dyn Driver>> {
    vec![Box::new(Fake::new("fake", log))]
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

fn labelled(id: &str, state: &str, label: &str) -> Record {
    Record {
        label: Some(label.to_owned()),
        ..record(id, state, Some("fake"))
    }
}

/// A label, in any spelling, is printed and recorded in its one form, right before `ttl_seconds`, and
/// no driver is told it.
#[test]
fn create_prints_and_records_the_label_and_tells_no_driver() {
    for (given, label) in [
        (&["--label", "0553"][..], "#0553"),
        (&["--label", "#5"][..], "#0005"),
        (&["--LABEL=012345"][..], "#12345"),
        (&["--label", " Security_Test\n"][..], "Security_Test"),
        // A ticket with a word behind it (D248).
        (&["--label", "0660-win-11"][..], "#0660-win-11"),
        (&["--label=#5-A"][..], "#0005-A"),
    ] {
        let env = Env::new();
        let log = Log::default();
        let d = doc(&env.run(&create(given), &fake(&log), &[ID_A]));
        assert_eq!(d["label"], label, "{given:?}");
        let keys: Vec<&String> = d.as_object().unwrap().keys().collect();
        let at = keys.iter().position(|k| *k == "size").unwrap();
        assert_eq!(keys[at + 1..at + 3], ["label", "ttl_seconds"], "{d}");
        assert_eq!(env.records()[0].label.as_deref(), Some(label), "{given:?}");
        let text = state_text(&env);
        assert!(
            text.contains(&format!(
                "\"size\":\"m\",\"label\":\"{label}\",\"ttl_seconds\":28800,"
            )),
            "{text}"
        );
        assert_eq!(
            log_of(&log),
            [format!(
                "place {ID_A} demo linux/arm64 agent-linux m 28800 proxy=None"
            )],
            "{given:?}"
        );
    }
}

/// `--label` goes with every other flag, and changes nothing the lease gets without it.
#[test]
fn a_label_beside_any_other_flag_changes_nothing_else() {
    const BOARD: &str = "0a1b2c3d-0a1b-4c2d-8e3f-0a1b2c3d4e5f";
    for rest in [
        &[][..],
        &["--resident"][..],
        &["--plan", "plan.json", "--turn", "T01"][..],
        &["--platform", "windows/amd64", "--gpu", "l4"][..],
        &["--platform", "windows/amd64", "--class", "c"][..],
        &["--size", "l", "--ttl", "2h", "--wait"][..],
    ] {
        let run = |rest: &[&str]| {
            let env = Env::new();
            std::fs::write(env.dir.path().join("plan.json"), PLAN).unwrap();
            let log = Log::default();
            let d = doc(&env.run(&create(rest), &fake(&log), &[ID_A]));
            (d, env.records().remove(0), log_of(&log))
        };
        let without = run(rest);
        let mut with = run(&[rest, &["--label", "architect"][..]].concat());
        assert_eq!(
            with.1.label.take().as_deref(),
            Some("architect"),
            "{rest:?}"
        );
        let label = with.0.as_object_mut().unwrap().shift_remove("label");
        assert_eq!(label, Some("architect".into()), "{rest:?}");
        assert_eq!(with, without, "{rest:?}");
    }
    // Beside `--board` and `--epic` the board is read, which this world has no credential for: the line
    // is taken, and the label's own form is checked before that read.
    let env = Env::new();
    let log = Log::default();
    let line = create(&["--board", BOARD, "--epic", "7", "--label", "#abc"]);
    let e = err(&env.run(&line, &fake(&log), &[ID_A]));
    assert_eq!(
        (&e["code"], &e["field"]),
        (&"invalid_value".into(), &"label".into())
    );
}

/// Without `--label` no byte printed or stored names one.
#[test]
fn a_line_without_label_prints_and_stores_no_member() {
    let env = Env::new();
    let log = Log::default();
    let out = env.run(&create(&[]), &fake(&log), &[ID_A]);
    assert_eq!(out.exit_code, 0);
    assert!(!String::from_utf8(out.stdout).unwrap().contains("label"));
    assert!(!state_text(&env).contains("label"));
}

/// A `pending` lease and an `unsatisfiable` one have the label, as a `ready` one does.
#[test]
fn a_pending_or_unsatisfiable_lease_has_the_label() {
    let reasons = vec![Reason {
        code: "no_capacity",
        message: "No capacity can be found for project 'demo'.".to_owned(),
    }];
    for (placed, state) in [
        (Placed::Pending, "pending"),
        (Placed::Unsatisfiable { reasons }, "unsatisfiable"),
    ] {
        let env = Env::new();
        let mut f = Fake::new("fake", &Log::default());
        f.placed = placed;
        let drivers: Vec<Box<dyn Driver>> = vec![Box::new(f)];
        let d = doc(&env.run(&create(&["--label", "553"]), &drivers, &[ID_A]));
        assert_eq!((&d["state"], &d["label"]), (&state.into(), &"#0553".into()));
        let r = env.records().remove(0);
        assert_eq!(
            (r.state.as_str(), r.label.as_deref()),
            (state, Some("#0553"))
        );
    }
}

/// Any other value is `invalid_value` on `label`, exit 2, quoting the value as given, with no driver
/// asked and nothing recorded.
#[test]
fn another_label_is_invalid_value_with_nothing_asked_or_recorded() {
    let too_long = "a".repeat(41);
    for given in [
        "#",
        "# 5",
        "##5",
        "1234567",
        "#abc",
        "5a",
        "5-",
        "5-1",
        "5--a",
        "-x",
        "a b",
        &too_long,
        "\u{e9}t\u{e9}",
        "\u{feff}0553",
        " ",
    ] {
        let env = Env::new();
        let log = Log::default();
        let out = env.run(&create(&["--label", given]), &fake(&log), &[ID_A]);
        assert_eq!(out.exit_code, 2, "{given:?}");
        assert_eq!(
            err(&out),
            serde_json::json!({
                "code": "invalid_value",
                "message": format!(
                    "Label '{given}' is not a label. Give a ticket, 1 to 6 digits with or without \
                     '#', alone or with a word behind it, as in '0553-tests', or a keyword of 1 to 40 \
                     letters, digits, '.', '_' and '-' that starts with a letter."
                ),
                "field": "label",
            }),
            "{given:?}"
        );
        assert!(log_of(&log).is_empty(), "{given:?}");
        assert!(!env.state_dir().join("leases.json").exists(), "{given:?}");
    }
}

/// `get` and `list` show the label in every state, and no member for a lease without one.
#[test]
fn get_and_list_show_the_label_and_no_member_for_another_lease() {
    const ID_C: &str = "bbbbbbbb-cccc-4ddd-8eee-ffffffffffff";
    let env = Env::new();
    let mut gone = labelled(ID_C, "ready", "architect");
    gone.expires_at = Some(format_time(NOW - 1));
    env.put(vec![
        labelled(ID_A, "unsatisfiable", "#0553"),
        record(ID_B, "ready", Some("fake")),
        gone,
    ]);
    for (id, state, label) in [
        (ID_A, "unsatisfiable", Some("#0553")),
        (ID_B, "ready", None),
        (ID_C, "expired", Some("architect")),
    ] {
        let d = doc(&env.run(&["lease", "get", id], &[], &[]));
        assert_eq!(d["state"], state);
        assert_eq!(d.get("label"), label.map(Value::from).as_ref(), "{d}");
        let list = doc(&env.run(&["lease", "list"], &[], &[]));
        let leases = list["leases"].as_array().unwrap();
        let item = leases.iter().find(|l| l["id"] == id).unwrap();
        assert_eq!(*item, d);
    }
}

/// `renew`, `touch` and `release` keep the label, in the document and the record, a second `release`
/// too, and add none to a lease without one.
#[test]
fn renew_touch_and_release_keep_the_label() {
    let mut env = Env::new();
    env.quiet_ssh();
    env.put(vec![
        labelled(ID_A, "ready", "#0553"),
        record(ID_B, "ready", Some("fake")),
    ]);
    let log = Log::default();
    for command in ["renew", "touch", "release", "release"] {
        for (at, id, label) in [(0, ID_A, Some("#0553")), (1, ID_B, None)] {
            let d = doc(&env.run(&["lease", command, id], &fake(&log), &[]));
            assert_eq!(d.get("label"), label.map(Value::from).as_ref(), "{command}");
            assert_eq!(
                env.records()[at].label.as_deref(),
                label,
                "{command}: the record"
            );
        }
    }
    assert_eq!(env.records()[0].state, "released");
    assert_eq!(state_text(&env).matches("\"label\"").count(), 1);
}
