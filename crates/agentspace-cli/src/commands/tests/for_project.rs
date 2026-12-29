//! `create --for` and what every command does with a lease that says whom its host is for, against a fake
//! driver in throwaway folders (lease-api.md, `create` and For; docs/state.md, What `for` adds; D248;
//! #0664).
//!
//! What it does to the host's name is in console_name.rs.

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

fn made_for(id: &str, state: &str, whom: &str) -> Record {
    Record {
        for_project: Some(whom.to_owned()),
        ..record(id, state, Some("fake"))
    }
}

/// It is printed and recorded in its normal form right before the label, and without one right before
/// `ttl_seconds`, and no driver is told it. No project of that name is known here, and none is looked for.
#[test]
fn create_prints_and_records_whom_it_is_for_and_tells_no_driver() {
    for (given, stored) in [
        (&["--for", "agentspace"][..], r#""for":"agentspace""#),
        (&["--FOR= AgentSpace\t"][..], r#""for":"agentspace""#),
        (
            &["--label", "0660-win-11", "--for", "swimcoach"][..],
            r##""for":"swimcoach","label":"#0660-win-11""##,
        ),
    ] {
        let env = Env::new();
        let log = Log::default();
        let d = doc(&env.run(&create(given), &fake(&log), &[ID_A]));
        let want = format!(r#""size":"m",{stored},"ttl_seconds":28800,"#);
        assert!(d.to_string().contains(&want), "{given:?}: {d}");
        assert!(state_text(&env).contains(&want), "{}", state_text(&env));
        assert_eq!(d["project"], "demo");
        assert_eq!(env.records()[0].for_project.as_deref(), d["for"].as_str());
        assert_eq!(
            log_of(&log),
            [format!(
                "place {ID_A} demo linux/arm64 agent-linux m 28800 proxy=None"
            )],
            "{given:?}"
        );
    }
}

/// It goes with every other flag, and changes nothing the lease gets without it.
#[test]
fn for_beside_any_other_flag_changes_nothing_else() {
    for rest in [
        &[][..],
        &["--resident"][..],
        &["--plan", "plan.json", "--turn", "T01"][..],
        &["--platform", "windows/amd64", "--gpu", "l4"][..],
        &["--platform", "windows/amd64", "--class", "c"][..],
        &["--memory", "64", "--disk", "git-repo:32"][..],
        &["--size", "l", "--ttl", "2h", "--wait", "--label", "5"][..],
    ] {
        let run = |rest: &[&str]| {
            let env = Env::new();
            std::fs::write(env.dir.path().join("plan.json"), PLAN).unwrap();
            let log = Log::default();
            let d = doc(&env.run(&create(rest), &fake(&log), &[ID_A]));
            (d, env.records().remove(0), log_of(&log))
        };
        let without = run(rest);
        let mut with = run(&[rest, &["--for", "agentspace"][..]].concat());
        assert_eq!(
            with.1.for_project.take().as_deref(),
            Some("agentspace"),
            "{rest:?}"
        );
        let whom = with.0.as_object_mut().unwrap().shift_remove("for");
        assert_eq!(whom, Some("agentspace".into()), "{rest:?}");
        assert_eq!(with, without, "{rest:?}");
    }
}

/// Without `--for` no byte printed or stored names one.
#[test]
fn a_line_without_for_prints_and_stores_no_member() {
    let env = Env::new();
    let log = Log::default();
    let out = env.run(&create(&["--label", "0660-tests"]), &fake(&log), &[ID_A]);
    assert_eq!(out.exit_code, 0);
    assert!(!String::from_utf8(out.stdout).unwrap().contains("\"for\""));
    assert!(!state_text(&env).contains("\"for\""));
}

/// A `pending` lease and an `unsatisfiable` one have it, as a `ready` one does.
#[test]
fn a_pending_or_unsatisfiable_lease_says_whom_it_is_for() {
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
        let line = create(&["--for", "agentspace"]);
        let d = doc(&env.run(&line, &drivers, &[ID_A]));
        assert_eq!(
            (&d["state"], &d["for"]),
            (&state.into(), &"agentspace".into())
        );
        let r = env.records().remove(0);
        assert_eq!(
            (r.state.as_str(), r.for_project.as_deref()),
            (state, Some("agentspace"))
        );
    }
}

/// Any value that is no project name is `invalid_value` on `for`, exit 2, in `--project`'s words, with no
/// driver asked and nothing recorded.
#[test]
fn another_for_is_invalid_value_with_nothing_asked_or_recorded() {
    let too_long = "a".repeat(33);
    for given in ["a_b", "-a", "a-", "a b", "#0660", " ", "\u{e9}", &too_long] {
        let env = Env::new();
        let log = Log::default();
        let out = env.run(&create(&["--for", given]), &fake(&log), &[ID_A]);
        assert_eq!(out.exit_code, 2, "{given:?}");
        assert_eq!(
            err(&out),
            serde_json::json!({
                "code": "invalid_value",
                "message": format!(
                    "Project '{given}' is not a project name. Use 1 to 32 letters, digits and '-', \
                     starting and ending with a letter or digit."
                ),
                "field": "for",
            }),
            "{given:?}"
        );
        assert!(log_of(&log).is_empty(), "{given:?}");
        assert!(!env.state_dir().join("leases.json").exists(), "{given:?}");
    }
}

/// `get` and `list` show it in every state, and no member for a lease without one.
#[test]
fn get_and_list_show_whom_a_lease_is_for_and_no_member_for_another() {
    const ID_C: &str = "bbbbbbbb-cccc-4ddd-8eee-ffffffffffff";
    let env = Env::new();
    let mut gone = made_for(ID_C, "ready", "swimcoach");
    gone.expires_at = Some(format_time(NOW - 1));
    env.put(vec![
        made_for(ID_A, "unsatisfiable", "agentspace"),
        record(ID_B, "ready", Some("fake")),
        gone,
    ]);
    for (id, state, whom) in [
        (ID_A, "unsatisfiable", Some("agentspace")),
        (ID_B, "ready", None),
        (ID_C, "expired", Some("swimcoach")),
    ] {
        let d = doc(&env.run(&["lease", "get", id], &[], &[]));
        assert_eq!(d["state"], state);
        assert_eq!(d.get("for"), whom.map(Value::from).as_ref(), "{d}");
        let list = doc(&env.run(&["lease", "list"], &[], &[]));
        let leases = list["leases"].as_array().unwrap();
        let item = leases.iter().find(|l| l["id"] == id).unwrap();
        assert_eq!(*item, d);
    }
    // The project a lease is listed by is its own.
    let list = doc(&env.run(&["lease", "list", "--project", "agentspace"], &[], &[]));
    assert_eq!(list["leases"], serde_json::json!([]));
}

/// `renew`, `touch` and `release` keep it, in the document and the record, a second `release` too, and add
/// none to a lease without one.
#[test]
fn renew_touch_and_release_keep_whom_a_lease_is_for() {
    let mut env = Env::new();
    env.quiet_ssh();
    env.put(vec![
        made_for(ID_A, "ready", "agentspace"),
        record(ID_B, "ready", Some("fake")),
    ]);
    let log = Log::default();
    for command in ["renew", "touch", "release", "release"] {
        for (at, id, whom) in [(0, ID_A, Some("agentspace")), (1, ID_B, None)] {
            let d = doc(&env.run(&["lease", command, id], &fake(&log), &[]));
            assert_eq!(d.get("for"), whom.map(Value::from).as_ref(), "{command}");
            assert_eq!(
                env.records()[at].for_project.as_deref(),
                whom,
                "{command}: the record"
            );
        }
    }
    assert_eq!(env.records()[0].state, "released");
    assert_eq!(state_text(&env).matches("\"for\"").count(), 1);
}
