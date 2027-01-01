//! Inventory reads in a throwaway home, with a stand-in for every AWS call.

use agentspace_hosts::{Host, HostKey, HostState, Hosts, ProjectLimits};
use agentspace_operator_api::{Aws, AwsError, Call};
use agentspace_state::{DEFAULT_CURRENT, Regions, format_time, write_regions};
use serde_json::{Value, json};

use super::View;
use crate::commands::tests::{ID_A, ID_B, NOW, record};

const SECOND: &str = "us-west-2";
const FORMER: &str = "us-east-1";

fn snapshot(project: &str) -> Value {
    json!({
        "SnapshotId": format!("snap-{:017x}", 7),
        "VolumeSize": 32,
        "StartTime": "2026-01-02T03:04:05.000+00:00",
        "State": "completed",
        "Tags": [
            {"Key": "agentspace-project", "Value": project},
            {"Key": "agentspace-platform", "Value": "linux/arm64"},
            {"Key": "agentspace-copy", "Value": "build-cache"}
        ]
    })
}

struct Inventory;

impl Aws for Inventory {
    fn call(&self, call: &Call<'_>) -> Result<Value, AwsError> {
        assert_eq!(call.service, "ec2");
        match call.operation {
            "describe-instances" => {
                assert!(
                    !call
                        .args
                        .iter()
                        .any(|arg| arg.contains(&format!("i-{:017x}", 2)))
                );
                let (kind, state) = match call.region {
                    DEFAULT_CURRENT => ("c9g.xlarge", "running"),
                    SECOND => ("g6.4xlarge", "stopped"),
                    _ => panic!("No instance there"),
                };
                Ok(json!({"Reservations": [{"Instances": [{
                    "InstanceId": format!("i-{:017x}", 1),
                    "InstanceType": kind, "State": {"Name": state}
                }]}]}))
            }
            "describe-volumes" => {
                assert!(
                    call.args
                        .contains(&"Name=tag:agentspace-project,Values=demo")
                );
                if call.region == SECOND {
                    // The keeper found no tags on the Windows and Linux boot
                    // disks. Exercise both empty Tags and the field omitted.
                    return Ok(json!({"Volumes": [{"Size": 100, "State": "in-use", "Tags": []}]}));
                }
                Ok(json!({"Volumes": [
                    {"Size": 12, "State": "in-use"},
                    {"Tags": [{"Key":"agentspace-project","Value":"other"}]},
                    {"Size": 32, "State": "in-use", "Tags": [
                        {"Key": "Name", "Value": "demo-volume"},
                        {"Key": "agentspace-project", "Value": "demo"},
                        {"Key": "agentspace-platform", "Value": "linux/arm64"},
                        {"Key": "agentspace-letter", "Value": "D"}
                    ]},
                    {"Size": 64, "State": "in-use", "Tags": [
                        {"Key": "agentspace-project", "Value": "demo"},
                        {"Key": "agentspace-platform", "Value": "linux/arm64"},
                        {"Key": "agentspace-name", "Value": "build-cache"}
                    ]}
                ]}))
            }
            "describe-snapshots"
                if call.args.last() == Some(&"Name=tag-key,Values=agentspace-kept") =>
            {
                assert_eq!(
                    call.args,
                    &[
                        "--owner-ids",
                        "self",
                        "--filters",
                        "Name=tag:agentspace-project,Values=demo",
                        "Name=tag-key,Values=agentspace-kept"
                    ]
                );
                Ok(json!({"Snapshots":[]}))
            }
            "describe-snapshots" => {
                assert_eq!(
                    call.args,
                    &[
                        "--owner-ids",
                        "self",
                        "--filters",
                        "Name=tag:agentspace-project,Values=demo",
                        "Name=tag-key,Values=agentspace-copy",
                    ]
                );
                if call.region == FORMER {
                    Ok(json!({"Snapshots": [snapshot("demo"), snapshot("other")]}))
                } else {
                    Ok(json!({"Snapshots": []}))
                }
            }
            _ => panic!("Unexpected operation"),
        }
    }
}

fn hosts() -> Hosts {
    let mut linux = Host::new(&HostKey::linux_arm64("demo"), HostState::Ready);
    let mut windows = Host::new(&HostKey::new("demo", "windows/amd64"), HostState::Ready);
    let mut other = Host::new(&HostKey::linux_arm64("other"), HostState::Ready);
    linux.instance_id = Some(format!("i-{:017x}", 1));
    windows.region = Some(SECOND.into());
    // An instance ID is looked up in its own region.
    windows.instance_id.clone_from(&linux.instance_id);
    other.instance_id = Some(format!("i-{:017x}", 2));
    Hosts {
        hosts: vec![linux, windows, other],
    }
}

#[test]
fn reports_only_this_project_and_counts_stopped_hosts_and_copies_left_behind() {
    let home = tempfile::tempdir().unwrap();
    write_regions(
        home.path(),
        &Regions {
            current: FORMER.into(),
            networks: Vec::new(),
        },
    )
    .unwrap();
    let mut ended = record(ID_B, "released", Some("ec2"));
    ended.platform = "windows/amd64".into();
    let mut other = record(ID_B, "ready", Some("ec2"));
    other.project = "other".into();
    let doc = View {
        project: "demo",
        hosts: &hosts(),
        now: NOW,
        leases: &[record(ID_A, "ready", Some("ec2")), ended, other],
    }
    .document(home.path(), &ProjectLimits::defaults(), &Inventory)
    .unwrap();
    assert_eq!(
        doc["used"],
        json!({
            "hosts": 2, "largest_size": "xl", "gpus": ["l4"], "disk_gib": 96, "copies": 1
        })
    );
    assert_eq!(doc["hosts"][0]["state"], "running");
    assert_eq!(doc["hosts"][0]["size"], "m");
    assert_eq!(doc["hosts"][0]["last_used"], "now");
    assert_eq!(doc["hosts"][1]["state"], "stopped");
    assert_eq!(doc["hosts"][1]["last_used"], format_time(NOW - 60));
    assert_eq!(doc["leases"].as_array().unwrap().len(), 1);
    assert!(doc["leases"][0]["id"] == ID_A);
    let disks = doc["disks"].as_array().unwrap();
    assert_eq!(disks.len(), 2);
    assert!(disks.iter().all(|d| d["host"] == "architect"));
    assert!(disks.iter().any(|d| d["name"] == "D" && d["gib"] == 32));
    assert_eq!(doc["copies"][0]["region"], FORMER);
    assert_eq!(doc["copies"][0]["host"], "architect");
    assert_eq!(doc["copies"][0]["complete"], true);
    for private in ["other", "ssh", "InstanceId", "Tags", ID_B] {
        assert!(!doc.to_string().contains(private));
    }
}

#[test]
fn missing_observations_are_unknown_without_erasing_local_facts_or_exposing_errors() {
    struct Offline;
    impl Aws for Offline {
        fn call(&self, _: &Call<'_>) -> Result<Value, AwsError> {
            Err(AwsError::Failed("private text".to_owned()))
        }
    }
    let home = tempfile::tempdir().unwrap();
    let doc = View {
        project: "demo",
        hosts: &hosts(),
        now: NOW,
        leases: &[record(ID_A, "pending", Some("ec2"))],
    }
    .document(home.path(), &ProjectLimits::defaults(), &Offline)
    .unwrap();
    assert_eq!(
        doc["used"],
        json!({
            "hosts": 2, "largest_size": "unknown", "gpus": "unknown",
            "disk_gib": "unknown", "copies": "unknown"
        })
    );
    assert_eq!(doc["hosts"][0]["state"], "unknown");
    assert_eq!(doc["hosts"][0]["last_used"], "never");
    assert_eq!(doc["leases"][0]["state"], "pending");
    assert_eq!(doc["copies"], "unknown");
    assert_eq!(doc["disks"], "unknown");
    assert!(!doc.to_string().contains("private text"));
}

#[test]
fn a_named_copy_requires_an_unambiguous_ownership_tag() {
    let mut row = snapshot("demo");
    row["Tags"]
        .as_array_mut()
        .unwrap()
        .push(json!({"Key": "agentspace-host", "Value": "architect"}));
    assert!(matches!(
        agentspace_copies::copy_row("demo", SECOND, &row),
        Ok(None)
    ));
    row["Tags"][3]["Value"] = json!("builder");
    let copy = agentspace_copies::copy_row("demo", SECOND, &row)
        .unwrap()
        .unwrap();
    assert_eq!(copy["host"], "builder");
    row["Tags"]
        .as_array_mut()
        .unwrap()
        .push(json!({"Key": "agentspace-project", "Value": "other"}));
    assert!(agentspace_copies::copy_row("demo", SECOND, &row).is_err());
}
