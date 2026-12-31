//! The only AWS calls these tests can make are reads of the supplied answer.

use agentspace_operator_api::{Aws, AwsError, Call, DEFAULT_REGION, Output};
use serde_json::{Value, json};

use crate::{COPY, HOST, PLATFORM, PROJECT, WINDOWS, in_region, restore_size};

const LINUX: &str = "linux/arm64";
const DISK: &str = "build-cache";
const PROJECT_NAME: &str = "demo";
const TIME: &str = "2026-12-30T11:22:33.000000+00:00";

struct Inventory(Vec<Value>);

impl Aws for Inventory {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        assert!(call.service == "ec2" && call.operation == "describe-snapshots");
        assert!(call.region == DEFAULT_REGION && call.output == Output::Json);
        assert!(
            call.args
                == [
                    "--owner-ids",
                    "self",
                    "--filters",
                    "Name=tag:agentspace-project,Values=demo",
                    "Name=tag-key,Values=agentspace-copy",
                ]
        );
        Ok(json!({"Snapshots": self.0}))
    }
}

fn snapshot_id(n: u32) -> String {
    format!("snap-{n:017x}")
}

fn snapshot() -> Value {
    json!({
        "SnapshotId": snapshot_id(1),
        "State": "completed",
        "VolumeSize": 64,
        "StartTime": TIME,
        "Description": "Private",
        "Tags": [
            {"Key": PROJECT, "Value": PROJECT_NAME},
            {"Key": PLATFORM, "Value": LINUX},
            {"Key": COPY, "Value": DISK},
            {"Key": "Unrelated", "Value": "Private"}
        ]
    })
}

#[test]
fn inventory_exposes_only_public_fields_and_preserves_pending_copies() {
    let mut named = snapshot();
    named["SnapshotId"] = json!(snapshot_id(2));
    named["StartTime"] = json!("2026-12-30T11:22:33Z");
    named["State"] = json!("pending");
    named["Tags"][3] = json!({"Key": HOST, "Value": "builder"});
    let aws = Inventory(vec![snapshot(), named]);
    let copies = in_region(&aws, DEFAULT_REGION, PROJECT_NAME).unwrap();
    assert_eq!(copies.len(), 2);
    assert!(
        copies[0]
            == json!({
                "id": snapshot_id(1), "disk": DISK, "host": "architect", "platform": LINUX,
                "region": DEFAULT_REGION, "gib": 64, "time": TIME, "complete": true
            })
    );
    assert!(copies[1]["host"] == "builder" && copies[1]["complete"] == false);
}

#[test]
fn only_well_formed_project_ownership_can_authorize_a_restore() {
    let unknown = restore_size(
        &Inventory(vec![]),
        DEFAULT_REGION,
        PROJECT_NAME,
        LINUX,
        &snapshot_id(1),
    )
    .unwrap_err();
    for (index, tag) in [
        (0, json!({"Key": PROJECT, "Value": "other"})),
        (1, json!({"Key": PLATFORM, "Value": "other"})),
        (2, json!({"Key": COPY, "Value": "fast-scratch"})),
        (2, json!({"Key": "unrelated", "Value": DISK})),
        (3, json!({"Key": HOST, "Value": "architect"})),
        (3, json!({"Key": HOST, "Value": null})),
    ] {
        let mut item = snapshot();
        item["Tags"][index] = tag;
        let aws = Inventory(vec![item]);
        assert!(
            restore_size(&aws, DEFAULT_REGION, PROJECT_NAME, LINUX, &snapshot_id(1)).unwrap_err()
                == unknown
        );
    }
}

#[test]
fn restore_requires_a_single_complete_copy_of_the_same_os() {
    let restore = |items, platform| {
        restore_size(
            &Inventory(items),
            DEFAULT_REGION,
            PROJECT_NAME,
            platform,
            &snapshot_id(1),
        )
    };
    assert_eq!(restore(vec![snapshot()], "linux/amd64").unwrap(), 64);
    assert!(restore(vec![snapshot()], WINDOWS).is_err());
    assert!(restore(vec![snapshot(), snapshot()], LINUX).is_err());
    let mut item = snapshot();
    item["State"] = json!("pending");
    assert!(restore(vec![item], LINUX).is_err());
    let mut windows = snapshot();
    windows["Tags"][1]["Value"] = json!(WINDOWS);
    windows["Tags"][2]["Value"] = json!("D");
    assert!(restore(vec![windows.clone()], LINUX).is_err());
    assert_eq!(restore(vec![windows], WINDOWS).unwrap(), 64);
}

#[test]
fn malformed_public_fields_never_leave_inventory() {
    for (field, value) in [
        ("StartTime", json!("2026-12-30T11:22:33.text+00:00")),
        ("StartTime", json!("2026-02-30T11:22:33Z")),
        ("StartTime", json!("2026-12-30T11:22:33Z\nPrivate")),
        ("SnapshotId", json!(format!("snap-{:08x}", 1))),
        ("SnapshotId", json!(format!("{}\n", snapshot_id(1)))),
        ("VolumeSize", json!(0)),
        ("VolumeSize", json!(513)),
        ("State", Value::Null),
    ] {
        let mut item = snapshot();
        item[field] = value;
        assert!(in_region(&Inventory(vec![item]), DEFAULT_REGION, PROJECT_NAME).is_err());
    }
}

#[test]
fn a_single_read_distinguishes_per_disk_refusals_from_a_failed_read() {
    struct Once(std::cell::Cell<bool>);
    impl Aws for Once {
        fn call(&self, call: &Call) -> Result<Value, AwsError> {
            if self.0.replace(true) {
                return Err(AwsError::Failed("Private".to_owned()));
            }
            Inventory(vec![snapshot()]).call(call)
        }
    }
    let aws = Once(std::cell::Cell::new(false));
    let existing = snapshot_id(1);
    let missing = snapshot_id(2);
    let ids = [existing.as_str(), missing.as_str()];
    let observe = |requests: &[&str]| {
        crate::restore_sizes(&aws, DEFAULT_REGION, PROJECT_NAME, LINUX, requests)
    };
    assert!(observe(&[]).unwrap().is_empty());
    let sizes = observe(&ids).unwrap();
    assert!(sizes[0].0 == ids[0] && sizes[0].1 == Ok(64));
    assert!(
        sizes[1].0 == ids[1]
            && sizes[1]
                .1
                .as_ref()
                .is_err_and(|message| message == crate::MISSING)
    );
    assert!(observe(&ids).is_err_and(|e| !e.message.contains("Private")));
}
