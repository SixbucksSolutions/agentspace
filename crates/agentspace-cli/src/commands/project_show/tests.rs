//! Inventory reads in a throwaway home, with a stand-in for every AWS call.

use agentspace_hosts::{Host, HostKey, HostState, Hosts, ProjectLimits};
use agentspace_operator_api::{Aws, AwsError, Call};
use agentspace_state::{
    DEFAULT_CURRENT, OutputKind, Record, Regions, format_time, validate_output, write_regions,
};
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
                    {"Size": 32, "State": "in-use", "CreateTime": format_time(NOW - 800), "Tags": [
                        {"Key": "Name", "Value": "demo-volume"},
                        {"Key": "agentspace-project", "Value": "demo"},
                        {"Key": "agentspace-platform", "Value": "linux/arm64"},
                        {"Key": "agentspace-letter", "Value": "D"}
                    ]},
                    {"Size": 64, "State": "in-use", "CreateTime": format_time(NOW - 800), "Tags": [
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
    .document(home.path(), &ProjectLimits::defaults(), &Inventory, false)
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
    assert_eq!(doc["end_with_lease"], false);
    assert_eq!(disks.len(), 2);
    assert!(
        disks
            .iter()
            .all(|d| d["storage"] == "there" && d["ends_at"] == "stays")
    );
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
    .document(home.path(), &ProjectLimits::defaults(), &Offline, false)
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

/// Snapshot-only Windows disk and a saved generation of a present Linux
/// volume. Neither is a project copy. Each region has a single host of demo.
struct WithSaved(&'static str);

impl Aws for WithSaved {
    fn call(&self, call: &Call<'_>) -> Result<Value, AwsError> {
        if call.operation != "describe-snapshots"
            || !call.args.contains(&"Name=tag-key,Values=agentspace-kept")
        {
            return Inventory.call(call);
        }
        let (platform, name, n, state) = match call.region {
            DEFAULT_CURRENT => ("linux/arm64", "build-cache", 1, "completed"),
            SECOND => ("windows/amd64", "D", 2, self.0),
            _ => panic!("No kept disk there"),
        };
        let source = format!("vol-{n:017x}");
        Ok(json!({"Snapshots":[{
            "SnapshotId": format!("snap-{n:017x}"),
            "VolumeId": source, "VolumeSize": 64,
            "State": state, "StartTime": format_time(NOW-50),
            "Tags": [
                {"Key":"agentspace-project","Value":"demo"},
                {"Key":"agentspace-platform","Value":platform},
                {"Key":"agentspace-kept","Value":name},
                {"Key":"agentspace-kept-volume","Value":source},
                {"Key":"agentspace-kept-end","Value":format_time(NOW-60)}
            ]
        }]}))
    }
}

fn show(leases: &[Record], aws: &(dyn Aws + Sync)) -> Value {
    let home = tempfile::tempdir().unwrap();
    let doc = View {
        project: "demo",
        hosts: &hosts(),
        now: NOW,
        leases,
    }
    .document(home.path(), &ProjectLimits::defaults(), aws, true)
    .unwrap();
    assert!(validate_output(OutputKind::ProjectShow, &doc));
    assert_eq!(doc["end_with_lease"], true);
    doc
}

fn disk<'a>(doc: &'a Value, platform: &str, name: &str) -> &'a Value {
    doc["disks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["platform"] == platform && d["name"] == name)
        .expect("This disk was listed")
}

#[test]
fn kept_and_present_disks_count_once_and_only_a_complete_snapshot_is_kept() {
    let mut released = record(ID_B, "released", Some("ec2"));
    released.platform = "windows/amd64".into();
    released.profile = "agent-windows".into();
    released.disks_end = true;
    released.retain.push("D".into());
    let leases = [released];
    let doc = show(&leases, &WithSaved("completed"));
    assert_eq!(doc["used"]["disk_gib"], 160);
    assert_eq!(doc["used"]["copies"], 0);
    assert_eq!(doc["disks"].as_array().unwrap().len(), 3);
    let kept = disk(&doc, "windows/amd64", "D");
    assert_eq!(kept["storage"], "kept");
    assert_eq!(kept["ends_at"], "stays");
    assert_eq!(kept["host"], "gpu-desktop");
    assert_eq!(disk(&doc, "linux/arm64", "build-cache")["storage"], "there");
    for state in ["pending", "error"] {
        let uncertain = show(&leases, &WithSaved(state));
        assert_eq!(disk(&uncertain, "windows/amd64", "D")["storage"], "unknown");
    }
}

#[test]
fn live_and_silent_holds_report_the_expiry_but_a_mixed_hold_stays() {
    let mut new = record(ID_A, "ready", Some("ec2"));
    new.disks_end = true;
    let expiry = format_time(NOW + 3000);
    let live = show(std::slice::from_ref(&new), &Inventory);
    assert_eq!(disk(&live, "linux/arm64", "build-cache")["ends_at"], expiry);

    let mut shorter = record(ID_B, "ready", Some("ec2"));
    shorter.disks_end = true;
    shorter.expires_at = Some(format_time(NOW + 60));
    let overlap = show(&[new.clone(), shorter], &Inventory);
    assert_eq!(
        disk(&overlap, "linux/arm64", "build-cache")["ends_at"],
        expiry
    );

    let mut earlier = record(ID_B, "released", Some("ec2"));
    earlier.created_at = format_time(NOW - 900);
    let mixed = show(&[earlier, new], &Inventory);
    assert_eq!(
        disk(&mixed, "linux/arm64", "build-cache")["ends_at"],
        "stays"
    );

    let mut silent = record(ID_A, "released", Some("ec2"));
    silent.disks_end = true;
    silent.silent = true;
    let stopped = show(&[silent], &Inventory);
    assert_eq!(
        disk(&stopped, "linux/arm64", "build-cache")["ends_at"],
        expiry
    );
}

#[test]
fn a_release_keeps_only_the_named_disk_in_the_same_inventory() {
    let mut released = record(ID_A, "released", Some("ec2"));
    released.disks_end = true;
    released.retain.push("build-cache".into());
    let mut doc = show(&[released], &Inventory);
    assert_eq!(disk(&doc, "linux/arm64", "build-cache")["ends_at"], "stays");
    assert_eq!(
        disk(&doc, "linux/arm64", "D")["ends_at"],
        format_time(NOW - 60)
    );
    doc["disks"][0]["ends_at"] = json!("later");
    assert!(!validate_output(OutputKind::ProjectShow, &doc));
}

#[test]
fn a_pending_lease_has_no_known_deadline_and_an_unreadable_inventory_proves_no_disk_count() {
    let mut pending = record(ID_A, "pending", Some("ec2"));
    pending.disks_end = true;
    let leases = [pending];
    let doc = show(&leases, &Inventory);
    assert_eq!(
        disk(&doc, "linux/arm64", "build-cache")["ends_at"],
        "unknown"
    );
    let unreadable = show(&leases, &WithSaved("invalid"));
    assert_eq!(unreadable["disks"], "unknown");
    assert_eq!(unreadable["used"]["disk_gib"], "unknown");
    assert_eq!(unreadable["used"]["hosts"], 2);
    assert_eq!(unreadable["leases"][0]["state"], "pending");
}

struct Generations {
    newest: &'static str,
    reverse: bool,
}

impl Aws for Generations {
    fn call(&self, call: &Call<'_>) -> Result<Value, AwsError> {
        let mut doc = WithSaved(self.newest).call(call)?;
        if call.region == SECOND && call.args.contains(&"Name=tag-key,Values=agentspace-kept") {
            let rows = doc["Snapshots"].as_array_mut().unwrap();
            let mut old = rows[0].clone();
            old["SnapshotId"] = json!(format!("snap-{:017x}", 3));
            old["State"] = json!("completed");
            old["StartTime"] = json!(format_time(NOW - 100));
            old["Tags"][4]["Value"] = json!(format_time(NOW - 120));
            rows.push(old);
            if self.reverse {
                rows.reverse();
            }
        }
        Ok(doc)
    }
}

#[test]
fn a_complete_older_snapshot_cannot_speak_for_the_latest_generation() {
    for newest in ["pending", "error", "completed"] {
        for reverse in [true, false] {
            let doc = show(&[], &Generations { newest, reverse });
            let expected = if newest == "completed" {
                "kept"
            } else {
                "unknown"
            };
            assert_eq!(disk(&doc, "windows/amd64", "D")["storage"], expected);
            assert_eq!(doc["used"]["disk_gib"], 160);
        }
    }
}

struct Created(Option<i64>);

impl Aws for Created {
    fn call(&self, call: &Call<'_>) -> Result<Value, AwsError> {
        let mut doc = Inventory.call(call)?;
        if call.region == DEFAULT_CURRENT && call.operation == "describe-volumes" {
            doc["Volumes"][2]["CreateTime"] = json!(self.0.map(format_time));
        }
        Ok(doc)
    }
}

#[test]
fn a_disk_made_at_or_after_the_cutoff_does_not_end_with_the_old_hold() {
    let mut released = record(ID_A, "released", Some("ec2"));
    released.disks_end = true;
    let end = NOW - 60;
    for (created, expected) in [
        (Some(end - 1), format_time(end)),
        (Some(end), "stays".to_owned()),
        (Some(end + 8), "stays".to_owned()),
        (None, "unknown".to_owned()),
    ] {
        let doc = show(std::slice::from_ref(&released), &Created(created));
        assert_eq!(disk(&doc, "linux/arm64", "D")["ends_at"], expected);
    }
}
