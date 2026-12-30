//! The memory a plan's lease asks for by itself, with `--memory` and without, and the type the EC2 driver's
//! map gives it (lease-api.md, Plan and `create`; docs/decisions.md, D217 M4; E1.16-T02-S01, #0608).
//! Against a fake driver in throwaway folders.

use agentspace_driver_ec2::{Asks, lease_type_on};
use serde_json::json;

use super::*;

/// A plan of one turn, `T01`, that has `agents` at once, 2 or more, and with `busier` a second one, `T02`,
/// that has that many.
fn plan_of(agents: u32, busier: Option<u32>) -> String {
    let turn = |name: &str, agents: u32| {
        let subagents: Vec<Value> = (1..agents)
            .map(|n| json!({"name": format!("a{n}"), "model": "Opus", "effort": "high"}))
            .collect();
        json!({"name": name, "stories": [{"name": "S01", "subagents": subagents}]})
    };
    let mut turns = vec![turn("T01", agents)];
    turns.extend(busier.map(|agents| turn("T02", agents)));
    json!({ "turns": turns }).to_string()
}

/// `lease create --project demo --plan` of `plan`, and then `rest`: the document, the record and what the
/// driver was asked.
fn create(plan: &str, rest: &[&str]) -> (Value, Record, Vec<String>) {
    let mut env = Env::new();
    env.vars
        .insert("AGENTSPACE_PROXY_COMMAND".to_owned(), "proxy %h".into());
    std::fs::write(env.dir.path().join("p.json"), plan).unwrap();
    let log = Log::default();
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(Fake::new("fake", &log))];
    let line = super::create(&[&["--plan", "p.json"], rest].concat());
    let d = doc(&env.run(&line, &drivers, &[ID_A]));
    (d, env.records().remove(0), log_of(&log))
}

/// The type and its GiB that a plan's lease of `agents` gets on `platform`, written out. On Linux it is what
/// D131 gave it before v1.16, and on Windows the same with an `l` at the least (D249 W3).
fn plans_type(platform: &str, agents: u32) -> (&'static str, u32) {
    let place = match agents {
        1..=2 => 0,
        3..=12 => 1,
        13..=28 => 2,
        _ => 3,
    };
    match platform {
        "linux/arm64" => [
            ("m9g.large", 8),
            ("m9g.xlarge", 16),
            ("m9g.2xlarge", 32),
            ("m9g.4xlarge", 64),
        ][place],
        "linux/amd64" => [
            ("m8a.large", 8),
            ("m8a.xlarge", 16),
            ("m8a.2xlarge", 32),
            ("m8a.4xlarge", 64),
        ][place],
        _ => [
            ("m8a.2xlarge", 32),
            ("m8a.2xlarge", 32),
            ("m8a.2xlarge", 32),
            ("m8a.4xlarge", 64),
        ][place],
    }
}

/// D217 M4 on every platform and at every count a plan can have, 1 to 32: the type the lease gets is the one
/// written out for that count, which on Linux is what it had before v1.16, and it has at least F1's 4 GiB
/// and 1 for each agent.
#[test]
fn every_plans_lease_gets_the_type_written_out_and_at_least_f1s_memory() {
    for platform in ["linux/arm64", "linux/amd64", "windows/amd64"] {
        for agents in 1..=32 {
            let what = format!("{agents} agents on {platform}");
            let (size, memory_gib) = if agents == 1 {
                // No plan has one agent at once, since a turn has a dev lead and a subagent at the least.
                let size = agentspace_plan::size_for(1).unwrap();
                let size = if platform.starts_with("windows") {
                    "l"
                } else {
                    size
                };
                (size.to_owned(), agentspace_plan::memory_gib_for(1))
            } else {
                let (d, r, asked) = create(&plan_of(agents, None), &["--platform", platform]);
                assert_eq!(d["size"], r.size.as_str(), "{what}");
                assert_eq!(d["memory_gib"], json!(r.memory_gib), "{what}");
                let memory = format!(" memory={}", r.memory_gib.unwrap());
                assert!(asked[0].ends_with(&memory), "{what}: {asked:?}");
                (r.size, r.memory_gib)
            };
            let asks = Asks {
                memory_gib,
                ..Asks::plain(&size)
            };
            let (ty, gib) = plans_type(platform, agents);
            assert_eq!(lease_type_on(platform, asks), Some(ty), "{what}");
            assert!(gib >= 4 + agents, "{what}: {ty}");
            assert!(gib >= memory_gib.unwrap(), "{what}: {ty}");
        }
    }
}

/// `--memory` beside a plan: the larger of the two is what the driver is asked, the record holds and the
/// document prints, whichever it is, and the size is the plan's (D217 M4).
#[test]
fn the_larger_of_a_plans_memory_and_the_one_given_counts() {
    for (agents, given, want) in [
        (2, None, 6),
        (2, Some("5"), 6),
        (2, Some("6"), 6),
        (2, Some("7"), 7),
        (4, Some("1"), 16),
        (4, Some("17"), 17),
        (13, Some("16"), 17),
        (13, Some("64"), 64),
    ] {
        let given: Vec<&str> = given.into_iter().flat_map(|g| ["--memory", g]).collect();
        let (d, r, asked) = create(&plan_of(agents, None), &given);
        let what = format!("{agents} agents, {given:?}");
        assert_eq!(d["memory_gib"], want, "{what}");
        assert_eq!(r.memory_gib, Some(want), "{what}");
        assert!(asked[0].ends_with(&format!(" memory={want}")), "{asked:?}");
        let size = agentspace_plan::size_for(agents).unwrap();
        assert_eq!((d["size"].as_str(), r.size.as_str()), (Some(size), size));
    }
}

/// The memory is the lease's turn's, not the busiest's, with `--turn`.
#[test]
fn the_memory_is_the_turns_own() {
    let plan = plan_of(5, Some(13));
    for (rest, size, want) in [
        (&["--turn", "T01"][..], "m", 9),
        (&["--turn", "T02"][..], "l", 17),
        (&[][..], "l", 17),
    ] {
        let (d, r, _) = create(&plan, rest);
        assert_eq!((&d["size"], &d["memory_gib"]), (&json!(size), &json!(want)));
        assert_eq!(r.memory_gib, Some(want), "{rest:?}");
    }
}

/// A plan that no size holds asks for no memory of its own: its lease has `--memory`'s alone, or none, in
/// the record and the document, and no driver is asked (D217 M4).
#[test]
fn a_plan_too_large_lease_has_only_the_memory_given() {
    for (given, want) in [(&[][..], None), (&["--memory", "8"][..], Some(8))] {
        let (d, r, asked) = create(&plan_of(33, None), given);
        assert_eq!(d["reasons"][0]["code"], "plan_too_large", "{given:?}");
        assert_eq!(d.get("memory_gib"), want.map(|gib| json!(gib)).as_ref());
        assert_eq!(r.memory_gib, want, "{given:?}");
        assert!(asked.is_empty(), "{asked:?}");
    }
}
