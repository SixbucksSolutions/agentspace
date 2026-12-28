//! `create --memory` and `--disk`, and what every command does with a lease made with them, against a fake
//! driver in throwaway folders (lease-api.md, `create`, Memory and Disk; docs/state.md, What a lease's
//! memory and disks add; D217, D219; E1.16-T01-S06, #0606).

use agentspace_state::Disk;
use serde_json::json;

use super::*;

/// The plan of one turn whose 2 agents get size `s`.
const PLAN: &str = r#"{"turns":[{"name":"T01","stories":[{"name":"S01","subagents":[
  {"name":"a","model":"Opus","effort":"high"}]}]}]}"#;

/// The same for 33 agents, which no size holds.
fn too_large_plan() -> String {
    let agents: Vec<String> = (0..32)
        .map(|n| format!(r#"{{"name":"a{n}","model":"Opus","effort":"high"}}"#))
        .collect();
    format!(
        r#"{{"turns":[{{"name":"T01","stories":[{{"name":"S01","subagents":[{}]}}]}}]}}"#,
        agents.join(",")
    )
}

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

/// A disk as a new lease's record holds it: a size alone (D230 X4).
fn disk(name: &str, gib: i32) -> Disk {
    Disk {
        name: name.to_owned(),
        gib,
        iops: None,
        mbps: None,
    }
}

/// The flags of a lease that asks for 64 GiB and two disks, and its two members, as every document prints
/// them.
const ASKS: [&str; 3] = [
    "--memory=64",
    "--disk=git-repo:128",
    "--disk=build-cache:32",
];
fn asked_members() -> [(&'static str, Value); 2] {
    [
        ("memory_gib", json!(64)),
        (
            "disks",
            json!([{"name":"git-repo","gib":128},{"name":"build-cache","gib":32}]),
        ),
    ]
}

/// The memory and the disks, in any spelling, are printed and recorded in their one form, right after
/// `size` and before the label, in the order given, with their GiB alone, and the driver is told
/// just that.
#[test]
fn create_prints_records_and_asks_for_the_memory_and_the_disks() {
    let env = Env::new();
    let log = Log::default();
    let line = create(&[
        "--disk",
        " Git-Repo:0128\n",
        "--MEMORY= 0064 ",
        "--label=606",
        "--DISK=9876-scratch-storage:512",
        "--disk=build-cache:32",
        "--disk=model-files:64",
    ]);
    let d = doc(&env.run(&line, &fake(&log), &[ID_A]));
    let keys: Vec<&String> = d.as_object().unwrap().keys().collect();
    let at = keys.iter().position(|k| *k == "size").unwrap();
    assert_eq!(
        keys[at + 1..at + 5],
        ["memory_gib", "disks", "label", "ttl_seconds"]
    );
    let stored = concat!(
        r#""size":"m","memory_gib":64,"disks":[{"name":"git-repo","gib":128},"#,
        r#"{"name":"9876-scratch-storage","gib":512},"#,
        r#"{"name":"build-cache","gib":32},{"name":"model-files","gib":64}],"#,
        r##""label":"#0606","ttl_seconds":28800,"##
    );
    assert!(d.to_string().contains(stored), "{d}");
    assert!(state_text(&env).contains(stored), "{}", state_text(&env));
    let r = env.records().remove(0);
    assert_eq!(r.memory_gib, Some(64));
    assert_eq!(
        r.disks,
        [
            disk("git-repo", 128),
            disk("9876-scratch-storage", 512),
            disk("build-cache", 32),
            disk("model-files", 64),
        ]
    );
    assert_eq!(
        log_of(&log),
        [format!(
            "place {ID_A} demo linux/arm64 agent-linux m 28800 proxy=None memory=64 \
             disk=git-repo:128 disk=9876-scratch-storage:512 disk=build-cache:32 disk=model-files:64"
        )]
    );
}

/// On Windows a disk has a letter, kept in upper case, whatever the order of the flags.
#[test]
fn a_disk_on_windows_has_its_letter_in_upper_case() {
    let env = Env::new();
    let line = create(&["--disk", "d:16384", "--platform", "Windows/x86_64"]);
    let d = doc(&env.run(&line, &fake(&Log::default()), &[ID_A]));
    assert_eq!(d["disks"], json!([{"name":"D","gib":16384}]));
    assert_eq!(env.records()[0].disks, [disk("D", 16384)]);
}

/// Each goes with every other flag, `--memory` with `--class` alone left out, and changes nothing else that
/// the lease gets without it: not its size, its TTL, its plan or its being resident. A plan's lease has a
/// memory of its own without the flag, 6 GiB for 2 agents (D217 M4), and the larger one with it.
#[test]
fn memory_and_disks_beside_any_other_flag_change_nothing_else() {
    const WINDOWS: [&str; 2] = ["--platform", "windows/amd64"];
    let memory = &["--memory", "64"][..];
    for (rest, asks) in [
        (vec![], vec![memory, &["--disk", "git-repo:64"]]),
        (vec!["--resident"], vec![memory, &["--disk", "git-repo:64"]]),
        (
            vec!["--plan", "plan.json", "--turn", "T01"],
            vec![memory, &["--disk", "git-repo:64"]],
        ),
        (
            [&WINDOWS[..], &["--gpu", "l4"]].concat(),
            vec![memory, &["--disk", "D:64"]],
        ),
        (
            [&WINDOWS[..], &["--class", "c"]].concat(),
            vec![&["--disk", "D:64"][..]],
        ),
        (
            vec!["--size", "l", "--ttl", "2h", "--wait", "--label", "606"],
            vec![memory, &["--disk", "git-repo:64"]],
        ),
    ] {
        let run = |rest: &[&str]| {
            let env = Env::new();
            std::fs::write(env.dir.path().join("plan.json"), PLAN).unwrap();
            let d = doc(&env.run(&create(rest), &fake(&Log::default()), &[ID_A]));
            (d, env.records().remove(0))
        };
        let mut without = run(&rest);
        let planned = rest.contains(&"--plan").then_some(6);
        assert_eq!(without.1.memory_gib.take(), planned, "{rest:?}");
        let printed = without.0.as_object_mut().unwrap();
        assert_eq!(
            printed.shift_remove("memory_gib"),
            planned.map(|gib| json!(gib)),
            "{rest:?}"
        );
        let has_memory = asks.len() == 2;
        let mut with = run(&[&rest[..], &asks.concat()].concat());
        assert_eq!(
            with.1.memory_gib.take(),
            has_memory.then_some(64),
            "{rest:?}"
        );
        assert_eq!(std::mem::take(&mut with.1.disks).len(), 1, "{rest:?}");
        let printed = with.0.as_object_mut().unwrap();
        assert_eq!(
            printed.shift_remove("memory_gib"),
            has_memory.then(|| json!(64)),
            "{rest:?}"
        );
        assert!(printed.shift_remove("disks").is_some(), "{rest:?}");
        assert_eq!(with, without, "{rest:?}");
    }
}

/// A plan that no size holds is still `plan_too_large` alone, with no driver asked, and its record and
/// document keep what was asked.
#[test]
fn a_plan_too_large_lease_keeps_the_memory_and_the_disks() {
    let mut env = Env::new();
    env.vars
        .insert("AGENTSPACE_PROXY_COMMAND".to_owned(), "proxy %h".into());
    std::fs::write(env.dir.path().join("plan.json"), too_large_plan()).unwrap();
    let log = Log::default();
    let line = create(&[&["--plan", "plan.json"], &ASKS[..]].concat());
    let d = doc(&env.run(&line, &fake(&log), &[ID_A]));
    let codes: Vec<&Value> = d["reasons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| &r["code"])
        .collect();
    assert_eq!(codes, ["plan_too_large"]);
    for (name, value) in asked_members() {
        assert_eq!(d[name], value);
    }
    let r = env.records().remove(0);
    let disks = vec![disk("git-repo", 128), disk("build-cache", 32)];
    assert_eq!((r.memory_gib, r.disks), (Some(64), disks));
    assert!(log_of(&log).is_empty());
}

/// A `pending` lease and an `unsatisfiable` one have both, as a `ready` one does.
#[test]
fn a_pending_or_unsatisfiable_lease_has_the_memory_and_the_disks() {
    let reasons = ["unsupported_memory", "unsupported_disk"]
        .into_iter()
        .map(|code| Reason {
            code,
            message: "It cannot be served yet.".to_owned(),
        })
        .collect();
    for (placed, state) in [
        (Placed::Pending, "pending"),
        (Placed::Unsatisfiable { reasons }, "unsatisfiable"),
    ] {
        let env = Env::new();
        let mut f = Fake::new("fake", &Log::default());
        f.placed = placed;
        let drivers: Vec<Box<dyn Driver>> = vec![Box::new(f)];
        let d = doc(&env.run(&create(&ASKS), &drivers, &[ID_A]));
        assert_eq!(d["state"], state);
        for (name, value) in asked_members() {
            assert_eq!(d[name], value, "{state}");
        }
        let r = env.records().remove(0);
        assert_eq!(
            (r.state.as_str(), r.memory_gib, r.disks.len()),
            (state, Some(64), 2)
        );
    }
}

/// Without them no byte printed or stored names either.
#[test]
fn a_line_without_them_prints_and_stores_no_member() {
    let env = Env::new();
    let out = env.run(&create(&[]), &fake(&Log::default()), &[ID_A]);
    assert_eq!(out.exit_code, 0);
    for text in [String::from_utf8(out.stdout).unwrap(), state_text(&env)] {
        assert!(!text.contains("memory") && !text.contains("disk"), "{text}");
    }
}

/// A refused value is `invalid_value`, exit 2, with no driver asked and nothing recorded: the memory
/// first, then each disk in line order by the platform's own rules, and a disk named twice after every
/// disk's own form, whatever the case it was typed in.
#[test]
fn a_refused_memory_or_disk_is_invalid_value_with_nothing_asked_or_recorded() {
    const LETTER: &str = "is named by a letter, which is for Windows alone. Name it for what is on it \
                          or for its ticket, as in 'agentspace-git-repo' or '9876-scratch-storage'.";
    const WINDOWS: [&str; 2] = ["--platform", "windows/arm64"];
    for (rest, field, message) in [
        (
            vec!["--disk", "d:0", "--memory", "0"],
            "memory",
            "Memory '0' is not a whole number of GiB that agentspace takes. Give 1 to 65536, as in \
             '64'."
                .to_owned(),
        ),
        (
            vec!["--disk", "git-repo:64", "--disk", " D:64", "--disk", "x"],
            "disk",
            format!("Disk ' D:64' {LETTER}"),
        ),
        (
            [&WINDOWS[..], &["--disk", "git-repo:64"]].concat(),
            "disk",
            "Disk 'git-repo:64' is not named by a letter from D to G, which every disk on Windows is, \
             as in 'D:128'."
                .to_owned(),
        ),
        // A speed, before every other fault of the disk it is given with.
        (
            vec!["--disk=git-repo:64", "--disk", "D:0,IOPS=3000"],
            "disk",
            "Disk 'D:0,IOPS=3000' asks for a speed, and a disk has a size alone. Leave out what comes \
             after the GiB, as in 'agentspace-git-repo:128'."
                .to_owned(),
        ),
        (
            [&WINDOWS[..], &["--disk", "D:64,mbps"]].concat(),
            "disk",
            "Disk 'D:64,mbps' asks for a speed, and a disk has a size alone. Leave out what comes after \
             the GiB, as in 'D:128'."
                .to_owned(),
        ),
        (
            vec!["--disk", "git-repo:64,"],
            "disk",
            "Disk 'git-repo:64,' is not a disk. Give <name>:<GiB>, as in 'agentspace-git-repo:128'."
                .to_owned(),
        ),
        // A name twice, after a later disk's own fault.
        (
            vec!["--disk=git-repo:64", "--disk=git-repo:64", "--disk=d:64"],
            "disk",
            format!("Disk 'd:64' {LETTER}"),
        ),
        (
            vec!["--disk=git-repo:64", "--disk=build-cache:64", "--disk=GIT-repo:128"],
            "disk",
            "Disk 'git-repo' is given twice. Give each disk once.".to_owned(),
        ),
        (
            [&WINDOWS[..], &["--disk=e:64", "--disk=E:64"]].concat(),
            "disk",
            "Disk 'E' is given twice. Give each disk once.".to_owned(),
        ),
        // Before the label and the TTL, and after the size.
        (
            vec!["--ttl", "8", "--label", "#abc", "--disk", "D:64"],
            "disk",
            format!("Disk 'D:64' {LETTER}"),
        ),
        (
            vec!["--memory", "0", "--size", "toolongsize"],
            "size",
            "Size 'toolongsize' is not a size. Use 1 to 8 letters and digits, as in 'm'.".to_owned(),
        ),
        (
            vec!["--memory", "0", "--gpu", "a10g"],
            "gpu",
            "GPU 'a10g' is not a GPU that agentspace offers. Use l4 or l40s.".to_owned(),
        ),
    ] {
        let env = Env::new();
        let log = Log::default();
        let out = env.run(&create(&rest), &fake(&log), &[ID_A]);
        assert_eq!(out.exit_code, 2, "{rest:?}");
        assert_eq!(
            err(&out),
            json!({"code": "invalid_value", "message": message, "field": field}),
            "{rest:?}"
        );
        assert!(log_of(&log).is_empty(), "{rest:?}");
        assert!(!env.state_dir().join("leases.json").exists(), "{rest:?}");
    }
}

/// `get`, `list`, `renew`, `touch` and `release` show and keep both members in every state, and add none to
/// a lease without them. **A speed that a record of before v1.17 holds is printed and kept byte for byte**
/// (D230 X4), and no renewal drops it.
#[test]
fn every_other_command_keeps_the_memory_and_the_disks_and_an_old_records_speed() {
    let of_before = vec![
        Disk {
            iops: Some(3000),
            mbps: Some(750),
            ..disk("git-repo", 128)
        },
        Disk {
            iops: Some(16000),
            ..disk("photo-raw", 64)
        },
        disk("build-cache", 32),
    ];
    let text = concat!(
        r#""memory_gib":64,"disks":[{"name":"git-repo","gib":128,"iops":3000,"mbps":750},"#,
        r#"{"name":"photo-raw","gib":64,"iops":16000},{"name":"build-cache","gib":32}],"#
    );
    let mut env = Env::new();
    env.quiet_ssh();
    env.put(vec![
        Record {
            memory_gib: Some(64),
            disks: of_before.clone(),
            ..record(ID_A, "ready", Some("fake"))
        },
        record(ID_B, "ready", Some("fake")),
    ]);
    assert!(state_text(&env).contains(text));
    let log = Log::default();
    for command in ["get", "renew", "touch", "release", "release", "get"] {
        for (at, id) in [ID_A, ID_B].into_iter().enumerate() {
            let out = env.run(&["lease", command, id], &fake(&log), &[]);
            let d = doc(&out);
            let printed = String::from_utf8(out.stdout).unwrap();
            assert_eq!(printed.contains(text), at == 0, "{command} {printed}");
            for name in ["memory_gib", "disks"] {
                assert_eq!(d.get(name).is_some(), at == 0, "{command} {id}");
            }
            let list = doc(&env.run(&["lease", "list"], &[], &[]));
            let leases = list["leases"].as_array().unwrap();
            assert_eq!(leases.iter().find(|l| l["id"] == id), Some(&d), "{command}");
            let r = env.records().remove(at);
            let kept = (at == 0).then(|| (Some(64), of_before.clone()));
            assert_eq!(
                (r.memory_gib, r.disks),
                kept.unwrap_or_default(),
                "{command}: the record"
            );
            assert_eq!(state_text(&env).matches(text).count(), 1, "{command}");
        }
    }
    assert_eq!(env.records()[0].state, "released");
    assert_eq!(state_text(&env).matches("memory_gib").count(), 1);
}
