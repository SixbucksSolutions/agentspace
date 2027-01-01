//! Project disk terms (D265 H4 and H19) through the CLI, with the lease
//! file separate from the project list and a fake driver for releases.

mod common;
#[path = "common/fake_driver.rs"]
mod fake_driver;
#[path = "common/lab.rs"]
mod lab;

use agentspace_hosts::{HostKey, projects_path};
use agentspace_state::{Ends, ends};
use lab::{ID1, ID2, ID3, ID4, Lab, NOW, Rec, schema_problems};
use serde_json::{Value, json};
use std::fs;

const LIST: &[u8] = br#"{"version":0,"projects":[
    {"name":"demo","approved":"2026-12-20","repository":"Example/Demo","most_hosts":12},
    {"name":"other","approved":"2026-12-19","disks_end":true}
]}"#;
const READ: &[&str] = &["project", "disks", "demo"];
const ON: &[&str] = &["--end-with-lease", "on", "--confirm", "demo"];
const OFF: &[&str] = &["--end-with-lease", "off", "--confirm", "demo"];

fn fixture() -> Lab {
    let (mut lab, _) = Lab::with_fake();
    lab.set_var("HOME", lab.home.clone());
    lab.set_var("AWS_CONFIG_FILE", lab.home.join("aws-config"));
    let path = projects_path(&lab.home);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, LIST).unwrap();
    lab
}

#[track_caller]
fn terms(lab: &Lab, options: &[&str]) -> Value {
    let run = lab.run(&[READ, options].concat());
    assert_eq!(run.code, 0);
    assert!(run.stderr.is_empty());
    let doc = serde_json::from_slice(&run.stdout).unwrap();
    assert!(schema_problems("project-disks.output.schema.json", &doc).is_empty());
    doc
}

#[test]
fn opting_in_with_a_ready_lease_never_ends_the_disks_of_its_hold() {
    let lab = fixture();
    lab.seed(&[
        Rec::ready(ID1, "demo"),
        Rec::ready(ID2, "other"),
        Rec::expired(ID3, "demo"),
    ]);
    let before = lab.state_bytes();
    assert_eq!(terms(&lab, &[])["end_with_lease"], false);
    let path = projects_path(&lab.home);
    assert!(fs::read(&path).unwrap() == LIST);

    let changed = terms(&lab, ON);
    assert!(
        changed
            == json!({
                "project":"demo", "end_with_lease":true, "applies_to":"new_leases",
                "leases":[{"id":ID1,"host":"architect","platform":"linux/arm64",
                           "state":"ready","end_with_lease":false}]
            })
    );
    assert!(terms(&lab, &[]) == changed);
    assert!(lab.state_bytes() == before);
    let mut expected: Value = serde_json::from_slice(LIST).unwrap();
    expected["projects"][0]["disks_end"] = json!(true);
    let saved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(saved == expected);

    // Overlap an opt-in lease with the old one. Both releases go through
    // the command, including the state file's real reader and writer.
    let mut later = Rec::ready(ID4, "demo").created(NOW - 1).record();
    later["disks_end"] = saved["projects"][0]["disks_end"].clone();
    let old = lab.record_of(ID1).unwrap();
    lab.seed_value(&json!({"version":0,"leases":[old,later]}));
    let key = HostKey::linux_arm64("demo");
    for id in [ID1, ID4] {
        assert_eq!(lab.run(&["lease", "release", id]).code, 0);
    }
    let records = agentspace_state::read(&lab.state).unwrap().leases;
    assert!(records.iter().all(|r| r.state == "released"));
    assert_eq!(ends(&records, &key, NOW), Ends::Never);
    // The new lease alone would have ended the disks.
    assert!(matches!(
        ends(&records[1..], &key, NOW),
        Ends::Due { end: NOW, .. }
    ));
}

#[test]
fn opting_out_removes_only_the_project_flag_and_preserves_pending_terms() {
    let lab = fixture();
    assert_eq!(terms(&lab, ON)["leases"], json!([]));
    let mut pending = Rec::pending(ID1, "demo").record();
    pending["host"] = json!("builder");
    pending["disks_end"] = json!(true);
    lab.seed_value(&json!({"version":0, "leases":[pending]}));
    let before = lab.state_bytes();
    let changed = terms(&lab, OFF);
    assert_eq!(changed["end_with_lease"], false);
    assert!(
        changed["leases"]
            == json!([{"id":ID1, "host":"builder", "platform":"linux/arm64",
                                        "state":"pending", "end_with_lease":true}])
    );
    assert!(terms(&lab, OFF) == changed);
    assert!(lab.state_bytes() == before);
    let saved = fs::read(projects_path(&lab.home)).unwrap();
    assert!(
        serde_json::from_slice::<Value>(&saved).unwrap()
            == serde_json::from_slice::<Value>(LIST).unwrap()
    );
}

#[test]
fn only_a_confirmed_local_change_for_a_listed_project_can_turn_terms_on() {
    let lab = fixture();
    for (line, status, code) in [
        ([READ, &["--end-with-lease", "on"]].concat(), 2, "usage"),
        ([READ, &["--confirm", "demo"]].concat(), 2, "usage"),
        (
            [READ, &["--end-with-lease", "on", "--confirm", "other"]].concat(),
            2,
            "invalid_value",
        ),
        (
            [READ, &["--end-with-lease", "yes", "--confirm", "demo"]].concat(),
            2,
            "invalid_value",
        ),
        ([READ, ON, OFF].concat(), 2, "usage"),
        ([&["--asked-by", "demo"], READ].concat(), 3, "not_allowed"),
        (
            [&["--asked-by", "demo"], READ, ON].concat(),
            3,
            "not_allowed",
        ),
        (
            vec![
                "project",
                "disks",
                "absent",
                "--end-with-lease",
                "on",
                "--confirm",
                "absent",
            ],
            3,
            "unknown_project",
        ),
    ] {
        let run = lab.run(&line);
        assert_eq!(run.code, status);
        assert!(run.stdout.is_empty());
        let error: Value = serde_json::from_slice(&run.stderr).unwrap();
        assert!(schema_problems("error.output.schema.json", &error).is_empty());
        assert_eq!(error["code"], code);
        assert!(fs::read(projects_path(&lab.home)).unwrap() == LIST);
        assert!(lab.state_bytes().is_none());
    }
}

#[test]
fn unreadable_records_cannot_leave_a_project_on_new_terms() {
    let lab = fixture();
    let path = projects_path(&lab.home);
    lab.seed_raw(b"{");
    let refused = lab.run(&[READ, ON].concat());
    assert_eq!(refused.code, 1);
    assert!(refused.stdout.is_empty());
    assert!(fs::read(&path).unwrap() == LIST);
    lab.seed(&[]);
    fs::write(&path, b"{").unwrap();
    let refused = lab.run(&[READ, ON].concat());
    assert_eq!(refused.code, 1);
    assert!(refused.stdout.is_empty());
    assert!(fs::read(path).unwrap() == b"{");
}

#[test]
fn project_show_on_the_laptop_and_on_a_host_matches_the_new_lease_terms() {
    let lab = fixture();
    // With no hosts and unreadable copy regions, no inventory call reaches
    // even the AWS tripwire. The locally known terms are still shown.
    fs::write(agentspace_state::regions_path(&lab.home), b"{").unwrap();
    for (flags, enabled) in [(&[][..], false), (ON, true), (OFF, false)] {
        assert_eq!(terms(&lab, flags)["end_with_lease"], enabled);
        for line in [
            &["project", "show", "demo"][..],
            &["--asked-by", "demo", "project", "show"],
        ] {
            let run = lab.run(line);
            assert_eq!(run.code, 0);
            let doc: Value = serde_json::from_slice(&run.stdout).unwrap();
            assert!(schema_problems("project-show.output.schema.json", &doc).is_empty());
            assert_eq!(doc["project"], "demo");
            assert_eq!(doc["end_with_lease"], enabled);
            assert_eq!(doc["copies"], "unknown");
        }
    }
}
