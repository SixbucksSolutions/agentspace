//! Inventory across the transition to and from a kept snapshot.
use agentspace_hosts::{Host, HostState, Hosts};
use agentspace_operator_api::AwsError;
use serde_json::json;

use super::*;
use crate::limits::data_disks;

const PROJECT: &str = "maple";
const PLATFORM: &str = "linux/arm64";

struct Inventory {
    volumes: Value,
    saved: Value,
}

impl Aws for Inventory {
    fn call(&self, call: &Call<'_>) -> Result<Value, AwsError> {
        assert_eq!(call.service, "ec2");
        assert!(
            call.args
                .contains(&"Name=tag:agentspace-project,Values=maple")
        );
        Ok(match call.operation {
            "describe-volumes" => json!({"Volumes":self.volumes}),
            "describe-snapshots" => {
                assert!(call.args.contains(&"Name=tag-key,Values=agentspace-kept"));
                assert!(call.args.windows(2).any(|w| w == ["--owner-ids", "self"]));
                self.saved.clone()
            }
            _ => panic!("A disk count only reads"),
        })
    }
}

fn saved(n: usize) -> Value {
    let source = format!("vol-{n:017x}");
    json!({
        "SnapshotId":format!("snap-{n:017x}"), "StartTime":"2026-01-02T00:00:00.123+00:00",
        "VolumeId":source,"VolumeSize":64,"State":"completed","Tags":[
            {"Key":"agentspace-project","Value":PROJECT},
            {"Key":"agentspace-platform","Value":PLATFORM},
            {"Key":"agentspace-kept","Value":"build-cache"},
            {"Key":"agentspace-kept-volume","Value":source},
            {"Key":"agentspace-kept-end","Value":"2026-01-01T00:00:00Z"}
        ]
    })
}

fn hosts() -> Hosts {
    Hosts {
        hosts: vec![Host::new(&HostKey::linux_arm64(PROJECT), HostState::Ready)],
    }
}

#[test]
fn a_disk_counts_once_at_its_largest_size_even_during_a_save_or_return() {
    let mut second = saved(2);
    second["State"] = json!("pending");
    second["Tags"][4]["Value"] = json!("2026-01-01T12:00:00Z");
    second["VolumeSize"] = json!(96);
    let mut aws = Inventory {
        volumes: json!([]),
        saved: json!({"Snapshots":[saved(1),second]}),
    };
    let count = |inventory: &Inventory, expected| {
        let disks = data_disks(inventory, &hosts(), PROJECT).unwrap();
        assert_eq!(disks.len(), 1);
        assert!(disks[0].name == "build-cache" && disks[0].gib == expected);
    };
    count(&aws, 96);
    aws.volumes = json!([{"State":"available","Size":128,"Tags":[
        {"Key":"agentspace-project","Value":PROJECT},
        {"Key":"agentspace-platform","Value":PLATFORM},
        {"Key":"agentspace-name","Value":"build-cache"}
    ]}]);
    count(&aws, 128);
    aws.volumes[0]["State"] = json!("deleting");
    count(&aws, 96);
}

#[test]
fn the_same_name_on_a_sibling_counts_as_another_disk() {
    let mut sibling = saved(2);
    sibling["Tags"]
        .as_array_mut()
        .unwrap()
        .push(json!({"Key":"agentspace-host","Value":"other"}));
    let aws = Inventory {
        volumes: json!([]),
        saved: json!({"Snapshots":[saved(1),sibling]}),
    };
    assert_eq!(data_disks(&aws, &hosts(), PROJECT).unwrap().len(), 2);
    let key = HostKey::linux_arm64(PROJECT);
    assert_eq!(read(&aws, "us-east-2", &key).unwrap().len(), 1);
}

#[test]
fn ambiguous_or_incomplete_inventory_never_authorizes_a_grow() {
    for (key, value) in [
        ("agentspace-project", "other"),
        ("agentspace-copy", "manual"),
        ("agentspace-boot", PROJECT),
        ("agentspace-boot-machine", ""),
        ("agentspace-boot-launch", ""),
        ("agentspace-host", "!"),
        ("agentspace-kept", "other-name"),
    ] {
        let mut row = saved(1);
        row["Tags"]
            .as_array_mut()
            .unwrap()
            .push(json!({"Key":key,"Value":value}));
        assert!(parse(&row, PROJECT).is_none());
    }
    for answer in [
        json!({"Snapshots":[saved(1),saved(1)]}),
        json!({"Snapshots":[saved(1),saved(2)]}),
        json!({"Snapshots":[],"NextToken":"more"}),
        json!({}),
    ] {
        let aws = Inventory {
            volumes: json!([]),
            saved: answer,
        };
        assert!(data_disks(&aws, &hosts(), PROJECT).is_err());
    }
}
