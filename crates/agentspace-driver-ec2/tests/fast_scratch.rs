//! Fast scratch placement and pending disk handoff (D257 F3 to F6 and D258 P4, #0710).
//! The fixtures keep all lease and host state in throwaway folders. They supply no CA and can
//! neither start a provisioning process nor connect to a host.

use agentspace_detach::Detach;
use agentspace_driver_api::{Context, Driver, PlaceRequest, Placed};
use agentspace_driver_ec2::{
    Asks, Ec2Driver, Unplaced, meets_lease_on, place_pending_keyed, place_pending_with_disks_keyed,
    refuse_gpu_unoffered_keyed, refuse_unoffered_keyed, resize_target_keyed,
};
use agentspace_hosts::HostKey;
use agentspace_state::{Record, format_time, now};
use serde_json::{Value, json};
use std::{collections::HashSet, ffi::OsStr, fs, path::Path, sync::Arc};

const PROJECT: &str = "scratch-demo";
const PLATFORM: &str = "linux/amd64";
const FAST: &str = "c8id.xlarge";
const PLAIN: &str = "c8a.xlarge";
const SCRATCH_ID: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const PLAIN_ID: &str = "bbbbbbbb-2222-4222-8222-222222222222";

struct NoDetach;

impl Detach for NoDetach {
    fn start(&self, _: &Path, _: &[&str], _: &Path, _: &[(&str, &OsStr)]) -> Result<(), String> {
        panic!("Placing a lease on this held host starts no provisioning process");
    }
}

struct Rig {
    _temp: tempfile::TempDir,
    ctx: Context,
    key: HostKey,
}

impl Rig {
    fn new(instance_type: &str) -> Self {
        let temp = tempfile::tempdir().expect("The throwaway folder can be made");
        let home = temp.path().to_path_buf();
        let state = home.join(".agentspace");
        let key = HostKey::new(PROJECT, PLATFORM);
        fs::create_dir_all(&state).expect("The state folder can be made");
        fs::write(
            state.join("hosts.json"),
            format!(
                "{}\n",
                json!({"version": 0, "hosts": [{
                    "project": PROJECT,
                    "platform": PLATFORM,
                    "stack": key.stack_name(),
                    "state": "ready",
                    "instance_type": instance_type,
                }]})
            ),
        )
        .expect("The host registry can be seeded");
        let ctx = Context {
            ssh_dir: home.join(".ssh"),
            proxy_override: Some("unused-proxy --stdio".into()),
            system_root: None,
            own_exe: home.join("agentspace"),
            state_dir: state,
            operator_program: Some(home.join("no-provision-program")),
            state_dir_env: None,
            ssh_dir_env: None,
            home,
        };
        Self {
            _temp: temp,
            ctx,
            key,
        }
    }

    fn seed(&self, leases: &[Value]) {
        fs::write(
            self.ctx.state_dir.join("leases.json"),
            format!("{}\n", json!({"version": 0, "leases": leases})),
        )
        .expect("The leases can be seeded");
    }

    fn stored(&self) -> Vec<Record> {
        agentspace_state::read(&self.ctx.state_dir)
            .expect("The stored leases are valid")
            .leases
    }
}

fn waiting(id: &str, fast_scratch: bool) -> Value {
    let mut lease = json!({
        "id": id,
        "project": PROJECT,
        "state": "pending",
        "platform": PLATFORM,
        "profile": "agent-linux",
        "size": "m",
        "ttl_seconds": 3600,
        "created_at": format_time(now()),
        "driver": "ec2",
    });
    if fast_scratch {
        lease["fast_scratch"] = json!(true);
    }
    lease
}

#[test]
fn a_host_with_fast_scratch_can_share_with_an_ordinary_lease() {
    let plain = Asks::plain("m");
    let fast = Asks {
        fast_scratch: true,
        ..plain
    };
    assert!(meets_lease_on(PLATFORM, FAST, plain));
    assert!(meets_lease_on(PLATFORM, FAST, fast));
    assert!(meets_lease_on(PLATFORM, PLAIN, plain));
    assert!(!meets_lease_on(PLATFORM, PLAIN, fast));
}

#[test]
fn creating_a_scratch_lease_on_a_held_plain_host_is_refused_at_the_same_size() {
    let rig = Rig::new(PLAIN);
    let mut holder = waiting(PLAIN_ID, false);
    holder["state"] = json!("ready");
    holder["expires_at"] = json!(format_time(now() + 3600));
    holder["ssh"] = json!({"host_alias": "agentspace-scratch-demo-bbbbbbbb", "user": "ubuntu"});
    rig.seed(&[holder]);
    let driver = Ec2Driver::with_detach(Arc::new(NoDetach));
    let request = PlaceRequest {
        id: SCRATCH_ID,
        project: PROJECT,
        platform: PLATFORM,
        host: None,
        profile: "agent-linux",
        size: "m",
        ttl_seconds: 3600,
        gpu: None,
        class: None,
        memory_gib: None,
        disks: &[],
        fast_scratch: true,
    };
    let Ok(Placed::Unsatisfiable { reasons }) = driver.place(&rig.ctx, &request) else {
        panic!("A scratch lease cannot be placed on the held plain host");
    };
    assert_eq!(reasons.len(), 1);
    assert_eq!(reasons[0].code, "no_capacity");
    assert!(reasons[0].message.contains("without a fast scratch disk"));
}

#[test]
fn a_waiting_lease_adds_fast_scratch_after_four_ordinary_disks() {
    let rig = Rig::new(FAST);
    let mut scratch = waiting(SCRATCH_ID, true);
    let ordinary = ["build-cache", "git-repo", "test-inputs", "test-results"];
    scratch["disks"] = json!(ordinary.map(|name| json!({"name": name, "gib": 64})));
    rig.seed(&[scratch]);
    let before = rig.stored();

    let result =
        place_pending_keyed(&rig.ctx, &rig.key).expect("The driver checks its pending lease");
    assert_eq!(result.placed, 0);
    assert!(result.unplaced.is_empty());
    let [entry] = result.waiting.as_slice() else {
        panic!("One lease awaits its disks");
    };
    assert!(entry.lease_id == SCRATCH_ID);
    let disks: Vec<_> = entry
        .disks
        .iter()
        .map(|disk| (disk.name.as_str(), disk.gib))
        .collect();
    assert_eq!(
        disks,
        [
            ("build-cache", 64),
            ("git-repo", 64),
            ("test-inputs", 64),
            ("test-results", 64),
            ("fast-scratch", 0),
        ]
    );
    assert!(
        rig.stored() == before,
        "The handoff leaves the stored lease alone"
    );
}

#[test]
fn scratch_alone_blocks_placement_until_its_disk_check_has_succeeded() {
    let rig = Rig::new(FAST);
    rig.seed(&[waiting(SCRATCH_ID, true)]);
    let before = rig.stored();
    let waiting = place_pending_keyed(&rig.ctx, &rig.key).expect("The disk check can be requested");
    assert_eq!(waiting.placed, 0);
    assert!(waiting.unplaced.is_empty());
    let [entry] = waiting.waiting.as_slice() else {
        panic!("The scratch-only lease awaits a disk check");
    };
    let [disk] = entry.disks.as_slice() else {
        panic!("Only the scratch disk awaits verification");
    };
    assert_eq!((disk.name.as_str(), disk.gib), ("fast-scratch", 0));

    let verified = HashSet::from([SCRATCH_ID.to_owned()]);
    let attempted = place_pending_with_disks_keyed(&rig.ctx, &rig.key, &verified)
        .expect("The verified lease can be tried");
    assert!(attempted.waiting.is_empty());
    assert_eq!(attempted.placed, 0, "The throwaway home has no CA");
    assert!(matches!(
        attempted.unplaced.as_slice(),
        [Unplaced::Failed(_)]
    ));
    assert!(
        rig.stored() == before,
        "The failed attempt keeps the lease pending"
    );
}

#[test]
fn resizing_keeps_fast_scratch_while_any_pending_lease_asks_and_reverts_afterward() {
    let rig = Rig::new(PLAIN);
    let mut scratch = waiting(SCRATCH_ID, true);
    scratch["memory_gib"] = json!(32);
    let mut plain = waiting(PLAIN_ID, false);
    plain["size"] = json!("l");
    rig.seed(&[plain, scratch]);
    let mut leases = rig.stored();
    assert_eq!(resize_target_keyed(&leases, &rig.key), Some("m8id.2xlarge"));
    leases[1].state = "released".into();
    leases[1].released_at = Some(format_time(now()));
    assert_eq!(resize_target_keyed(&leases, &rig.key), Some("c8a.2xlarge"));
}

#[test]
fn a_scratch_type_missing_from_offerings_refuses_only_the_scratch_lease() {
    for zone in [None, Some("us-east-2a")] {
        let rig = Rig::new(PLAIN);
        rig.seed(&[waiting(PLAIN_ID, false), waiting(SCRATCH_ID, true)]);
        let plain = refuse_unoffered_keyed(&rig.ctx, &rig.key, &[PLAIN.to_owned()])
            .expect("The driver can compare ordinary instance offerings");
        assert!(
            plain.is_empty(),
            "Ordinary offerings say nothing of the scratch lease"
        );

        let refused = refuse_gpu_unoffered_keyed(&rig.ctx, &rig.key, FAST, zone)
            .expect("The driver can refuse the unavailable scratch type");
        assert!(
            matches!(refused.as_slice(), [Unplaced::Refused { lease_id }] if lease_id == SCRATCH_ID)
        );
        let leases = rig.stored();
        assert_eq!(leases[0].state, "pending");
        let scratch = &leases[1];
        assert!(scratch.fast_scratch);
        assert_eq!(scratch.state, "unsatisfiable");
        let Some([reason]) = scratch.reasons.as_deref() else {
            panic!("The scratch lease has one refusal reason");
        };
        assert_eq!(reason.code, "no_capacity");
        if let Some(zone) = zone {
            assert!(reason.message.contains(zone));
        }
    }
}
