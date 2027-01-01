//! J9, J10, J13 to J15 and J21. No returned disk is accepted on the
//! strength of the attachment call alone.
use super::*;
use crate::boot_disk::{State, cleanup, has_snapshot};

impl World {
    // A completed create whose attachment never ran.
    fn make_child(&mut self) {
        self.away();
        self.fail = Some("attach-volume");
        assert!(self.back().is_err());
        self.fail = None;
        assert!(self.root().is_none());
        assert_eq!(self.volumes.borrow().len(), 1);
    }
}

#[test]
fn newest_snapshot_of_another_pair_never_wins() {
    for wrong in [MACHINE, LAUNCH] {
        let mut w = World::linux();
        w.away();
        let current = w.snapshots.borrow()[0].clone();
        let mut older = current.clone();
        older["SnapshotId"] = json!(w.fresh("snap"));
        older["VolumeId"] = json!(SECOND);
        older["Generation"] = json!(0);
        older["StartTime"] = json!(format_time(NOW + 10));
        retag(
            &mut older,
            wrong,
            if wrong == MACHINE {
                OTHER
            } else {
                "2025-12-29T00:00:00Z"
            },
        );
        w.snapshots.get_mut().insert(0, older);
        w.advance(60);
        assert_eq!(w.back().unwrap(), Back::Restored { gib: 12 });
        w.ready();
        assert!(w.root().unwrap()["SnapshotId"] == current["SnapshotId"]);
    }
}

#[test]
fn no_root_and_no_unique_completed_save_holds_the_host() {
    for fault in [
        "absent",
        "pending",
        "duplicate",
        "machine",
        "launch",
        "host",
    ] {
        let mut w = World::linux();
        w.away();
        let mut snapshot = w.snapshots.get_mut().pop().unwrap();
        match fault {
            "absent" => (),
            "pending" => snapshot["State"] = json!("pending"),
            "duplicate" => {
                w.snapshots.get_mut().push(snapshot.clone());
                snapshot["SnapshotId"] = json!(w.fresh("snap"));
            }
            "machine" => retag(&mut snapshot, MACHINE, OTHER),
            "launch" => retag(&mut snapshot, LAUNCH, "2025-12-30T00:00:00Z"),
            _ => retag(&mut snapshot, BOOT, "other"),
        }
        if fault != "absent" {
            w.snapshots.get_mut().push(snapshot);
        }
        let before = w.changes.get();
        assert!(matches!(read(&w.host()), State::Held(_)));
        assert!(w.back().is_err());
        assert_eq!(w.changes.get(), before);
    }
}

#[test]
fn a_return_can_use_the_existing_source_even_on_a_stuck_stack() {
    let mut w = World::linux();
    w.detach();
    w.stack_state = "UPDATE_ROLLBACK_FAILED";
    w.fail = Some("describe-stacks");
    w.advance(5);
    w.clock = Box::new(|_| None);
    assert_eq!(w.back().unwrap(), Back::Attached);
    w.ready();
    assert!(w.root().unwrap()["VolumeId"] == VOLUME);
    assert_eq!(w.count("create-volume"), 0);
    w.advance(1);
    w.fail = None;
    w.stack_state = "UPDATE_COMPLETE";
    assert!(matches!(w.put(true), Step::Nothing(_)));
}

#[test]
fn a_lease_finds_one_unattached_child_and_never_makes_a_second() {
    let mut w = World::linux();
    w.make_child();
    assert!(matches!(w.put(true), Step::Nothing(_)));
    let id = w.volumes.borrow()[0]["VolumeId"].clone();
    w.back().unwrap();
    w.ready();
    assert!(w.root().unwrap()["VolumeId"] == id);
    assert_eq!(w.count("create-volume"), 1);
    assert_eq!(w.snapshots.borrow().len(), 1);
}

#[test]
fn two_matching_children_or_a_mistagged_child_cannot_supply_a_root() {
    for fault in [
        "two",
        "wrong machine",
        "conflicting hosts",
        "zone",
        "size",
        "encryption",
    ] {
        let mut w = World::linux();
        w.make_child();
        let child = &mut w.volumes.get_mut()[0];
        match fault {
            "two" => {
                let mut second = child.clone();
                second["VolumeId"] = json!(SECOND);
                w.volumes.get_mut().push(second);
            }
            "wrong machine" => retag(child, MACHINE, OTHER),
            "conflicting hosts" => child["Tags"]
                .as_array_mut()
                .unwrap()
                .push(json!({"Key":BOOT,"Value":"other"})),
            "zone" => child["AvailabilityZone"] = json!("eu-west-3a"),
            "size" => child["Size"] = json!(11),
            _ => child["Encrypted"] = json!(false),
        }
        let before = w.changes.get();
        assert!(w.back().is_err());
        assert_eq!(w.changes.get(), before);
    }
}

#[test]
fn a_return_asks_for_fast_initialization_then_uses_a_new_token_on_refusal() {
    let mut w = World::linux();
    w.away();
    w.refuse_rate = true;
    assert_eq!(w.back().unwrap(), Back::Restored { gib: 12 });
    let requests = w.requests.borrow();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].0, Some(300));
    assert_eq!(requests[1].0, None);
    assert!(requests[0].1 != requests[1].1);
    w.ready();
}

#[test]
fn a_lost_create_reply_never_triggers_the_slower_fallback() {
    let mut w = World::linux();
    w.away();
    w.fail = Some("create-volume");
    assert!(w.back().is_err());
    assert_eq!(w.count("create-volume"), 1);
    assert!(w.volumes.borrow().is_empty());
}

#[test]
fn delete_on_termination_must_read_true_after_both_kinds_of_attachment() {
    for from_source in [false, true] {
        let mut w = World::linux();
        if from_source {
            w.detach();
        } else {
            w.away();
        }
        w.ignore_modify = true;
        assert!(w.back().is_err());
        assert!(w.root().unwrap()["Attachments"][0]["DeleteOnTermination"] == false);
        assert!(w.count("modify-instance-attribute") > 0);
        w.ignore_modify = false;
        w.back().unwrap();
        w.ready();
        assert_eq!(w.count("attach-volume"), 1);
    }
}

#[test]
fn a_snapshot_survives_until_initialized_and_a_later_success() {
    let mut w = World::linux();
    assert!(!has_snapshot(&w, &w.key, REGION).unwrap());
    w.away();
    assert!(has_snapshot(&w, &w.key, REGION).unwrap());
    w.advance(5);
    w.back().unwrap();
    let attached = w.now;
    w.relaunch();
    for success in [attached - 1, attached] {
        assert!(!cleanup(&w.host(), success).unwrap());
    }
    w.initialized = false;
    assert!(!cleanup(&w.host(), w.now).unwrap());
    w.initialized = true;
    assert_eq!(w.snapshots.borrow().len(), 1);
    assert!(cleanup(&w.host(), w.now).unwrap());
    assert!(w.snapshots.borrow().is_empty());
    w.ready();
}

#[test]
fn cleanup_waits_for_success_after_both_attachment_times() {
    struct LaterVolume<'a>(&'a World);
    impl Aws for LaterVolume<'_> {
        fn call(&self, call: &Call) -> Result<Value, AwsError> {
            let mut answer = self.0.call(call)?;
            if call.operation == "describe-volumes" {
                answer["Volumes"][0]["Attachments"][0]["AttachTime"] =
                    json!(format_time(self.0.now - 1));
            }
            Ok(answer)
        }
    }

    let mut w = World::linux();
    w.away();
    w.advance(10);
    w.back().unwrap();
    w.relaunch();
    let host = Host {
        aws: &LaterVolume(&w),
        ..w.host()
    };
    // A disagreement can also fail verification. Neither outcome allows deletion.
    for success in [w.now - 2, w.now - 1] {
        assert!(!matches!(cleanup(&host, success), Ok(true)));
        assert_eq!(w.count("delete-snapshot"), 0);
    }
    assert!(cleanup(&w.host(), w.now).unwrap());
}

#[test]
fn cleanup_never_removes_the_only_copy_or_a_snapshot_of_another_disk() {
    let mut w = World::linux();
    w.away();
    w.advance(5);
    let _ = cleanup(&w.host(), w.now);
    assert_eq!(w.snapshots.borrow().len(), 1);
    w.back().unwrap();
    w.repair();
    let _ = cleanup(&w.host(), w.now);
    assert_eq!(w.snapshots.borrow().len(), 1);
}

#[test]
fn a_child_tagged_for_a_different_host_is_left_and_a_fresh_one_is_made() {
    let mut w = World::linux();
    w.make_child();
    let child = &mut w.volumes.get_mut()[0];
    retag(child, BOOT, "other");
    let foreign = child.clone();
    w.advance(5);
    assert_eq!(w.back().unwrap(), Back::Restored { gib: 12 });
    assert_eq!(w.count("create-volume"), 2);
    assert_eq!(w.volumes.borrow().len(), 2);
    assert!(w.volumes.borrow().iter().any(|disk| disk == &foreign));
    w.ready();
    w.check_tags(&w.root().unwrap());
}

#[test]
fn an_existing_untagged_root_keeps_a_manual_termination_setting() {
    let mut w = World::linux();
    let disk = &mut w.volumes.get_mut()[0];
    disk.as_object_mut().unwrap().remove("Tags");
    disk["Attachments"][0]["DeleteOnTermination"] = json!(false);
    assert_eq!(w.back().unwrap(), Back::WasThere);
    assert_eq!(w.changes.get(), 0);
    assert!(w.root().unwrap()["Attachments"][0]["DeleteOnTermination"] == false);
}

#[test]
fn a_service_refusal_can_omit_the_rate_but_a_lost_reply_is_not_a_refusal() {
    use crate::boot_disk::restore::rate_refused;
    let reply = |code: &str| {
        format!("An error occurred ({code}) when calling the CreateVolume operation: No")
    };
    assert!(rate_refused(&reply("ResourceLimitExceeded")));
    for code in [
        "InternalError",
        "InternalFailure",
        "ServiceUnavailable",
        "Unavailable",
        "RequestLimitExceeded",
        "Throttling",
        "ThrottlingException",
        "RequestTimeout",
    ] {
        assert!(!rate_refused(&reply(code)));
    }
    assert!(!rate_refused("No reply"));
}

#[test]
fn a_lease_before_detach_reclaims_the_save_only_after_a_later_success() {
    let mut w = World::linux();
    w.save();
    w.advance(10);
    assert!(!cleanup(&w.host(), w.now).unwrap());
    w.relaunch();
    assert!(!cleanup(&w.host(), w.now - 10).unwrap());
    assert!(cleanup(&w.host(), w.now).unwrap());
    assert!(w.snapshots.borrow().is_empty());
    w.ready();
}

#[test]
fn a_replayed_deleted_volume_id_leaves_the_snapshot_and_never_attaches() {
    let mut w = World::linux();
    w.make_child();
    let old = w.volumes.get_mut().pop().unwrap();
    w.replay = Some(old["VolumeId"].as_str().unwrap().into());
    let before = w.count("attach-volume");
    let error = w.back().unwrap_err();
    assert!(error.message.contains("did not become available"));
    assert_eq!(before, w.count("attach-volume"));
    assert_eq!(w.snapshots.borrow().len(), 1);
    assert!(w.root().is_none());
}

#[test]
fn the_trial_start_without_a_root_leaves_the_launch_alone() {
    let w = World::linux();
    w.away();
    let before = w.launch.clone();
    let Err(AwsError::Failed(message)) = w.call(&Call {
        region: REGION,
        service: "ec2",
        operation: "start-instances",
        args: &["--instance-ids", INSTANCE],
        output: Output::Checked,
    }) else {
        panic!("A rootless start succeeded")
    };
    assert!(message.contains("InvalidParameterValue") && message.contains(w.device));
    assert!(w.launch == before);
}

#[test]
fn a_source_that_still_reads_deleting_does_not_delay_the_lease() {
    for state in ["deleting", "deleted"] {
        let mut w = World::linux();
        w.detach();
        w.volumes.get_mut()[0]["State"] = json!(state);
        assert_eq!(w.back().unwrap(), Back::Restored { gib: 12 });
        w.ready();
        assert!(w.root().unwrap()["VolumeId"] != VOLUME);
        assert_eq!(w.count("create-volume"), 1);
        assert_eq!(w.count("delete-volume"), 0);
    }
}

#[test]
fn a_deleting_source_with_an_attachment_or_a_different_owner_still_holds() {
    for foreign in [false, true] {
        let mut w = World::linux();
        w.detach();
        let source = &mut w.volumes.get_mut()[0];
        if foreign {
            retag(source, MACHINE, OTHER);
        } else {
            attach(source, "/dev/sdf", w.now, false);
            source["Attachments"][0]["InstanceId"] = json!(OTHER);
        }
        source["State"] = json!("deleting");
        let before = w.changes.get();
        assert!(w.back().is_err());
        assert_eq!(w.changes.get(), before);
    }
}
