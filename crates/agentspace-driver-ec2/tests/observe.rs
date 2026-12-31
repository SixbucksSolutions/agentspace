//! Observe a held host through the real driver and a throwaway executable (D261 G11).
//! A process of its own keeps a fork from inheriting a unit test's short-lived file lock.
#![cfg(unix)]

use agentspace_driver_api::{Driver, MachineState, ObserveRequest};
use agentspace_driver_ec2::Ec2Driver;
use serde_json::json;
use std::fs;
use std::os::unix::fs::PermissionsExt;

#[test]
fn the_guarded_read_uses_the_requested_id_and_region_and_checks_exit_status() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    let state_dir = home.join(".agentspace");
    fs::create_dir(&state_dir).unwrap();
    let id = format!("i-{:017x}", 7);
    let hosts = json!({"version":0, "hosts":[{
        "project":"other", "stack":"agentspace-host-other", "state":"ready",
        "instance_id":id, "instance_type":"m9g.xlarge"
    }]});
    let leases = json!({"version":0,"leases":[{
        "id":format!("{:08x}-1234-4123-8123-{:012x}",1,2), "project":"other",
        "state":"ready", "platform":"linux/arm64", "profile":"agent-linux",
        "size":"m", "ttl_seconds":3600, "created_at":"2026-01-01T00:00:00Z",
        "expires_at":"2099-01-01T00:00:00Z", "driver":"ec2",
        "ssh":{"user":"ubuntu","host_alias":"agentspace-other-00000001"}
    }]});
    fs::write(state_dir.join("hosts.json"), hosts.to_string()).unwrap();
    fs::write(state_dir.join("leases.json"), leases.to_string()).unwrap();
    let program = home.join("describe");
    let script = r#"#!/bin/sh
[ "$1 $2 $3 $4 $5 $6 $7" = "ec2 describe-instances --region us-east-2 --output json --instance-ids" ] || exit 1
printf '{"Reservations":[{"Instances":[{"InstanceId":"%s","State":{"Name":"running"},"InstanceType":"c9g.large"}]}]}' "$8"
"#;
    let req = ObserveRequest {
        home,
        state_dir: &state_dir,
        project: "other",
        platform: "linux/arm64",
        host: None,
        disks: &[],
        resize_type: None,
    };
    for exit in [0, 1] {
        fs::write(&program, format!("{script}exit {exit}\n")).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
        let seen = Ec2Driver::new()
            .observe(&req, &|name| {
                assert!(name == "AGENTSPACE_AWS_CMD");
                Some(program.clone().into_os_string())
            })
            .unwrap();
        let m = seen.machine.unwrap();
        if exit == 0 {
            assert!(m.state == MachineState::Running);
            assert_eq!(m.instance_type.as_deref(), Some("c9g.large"));
        } else {
            assert!(m.state == MachineState::Unreadable);
            assert!(m.instance_type.is_none());
        }
    }
}
