//! J5, J7, J8. Every refusal has a positive control in the round trip.
use super::*;
use crate::boot_disk::{State, preview};

#[test]
fn a_day_begins_on_the_first_stopped_read_and_restarts_on_a_changed_launch() {
    let mut w = World::linux();
    assert!(matches!(w.put(false), Step::Nothing(_)));
    w.advance(DAY - 1);
    assert!(matches!(w.put(false), Step::Nothing(_)));
    assert_eq!(w.changes.get(), 0);
    w.relaunch();
    assert!(matches!(w.put(false), Step::Nothing(_)));
    w.advance(DAY - 1);
    assert!(matches!(w.put(false), Step::Nothing(_)));
    assert_eq!(w.changes.get(), 0);
    w.advance(1);
    assert!(matches!(w.put(false), Step::Saving));
    assert_eq!(w.count("create-snapshot"), 1);
}

#[test]
fn an_attempt_to_start_or_a_lost_observation_begins_a_new_day() {
    for why in ["attempt", "missing", "unreadable"] {
        let mut w = World::linux();
        w.put(false);
        w.advance(DAY);
        match why {
            "attempt" => assert_eq!(w.back().unwrap(), Back::WasThere),
            "missing" => fs::remove_file(w.report()).unwrap(),
            _ => fs::write(w.report(), b"{").unwrap(),
        }
        assert!(matches!(w.put(false), Step::Nothing(_)));
        assert_eq!(w.changes.get(), 0);
        w.advance(DAY);
        assert!(matches!(w.put(false), Step::Saving));
    }
}

#[test]
fn status_and_preview_never_start_the_clock_or_change_aws() {
    let w = World::linux();
    assert!(!w.report().exists());
    assert!(matches!(read(&w.host()), State::Present));
    assert!(matches!(preview(&w.host(), false), Step::Nothing(_)));
    assert!(matches!(preview(&w.host(), true), Step::Saving));
    assert!(!w.report().exists());
    assert_eq!(w.changes.get(), 0);
    w.save();
    let before = w.changes.get();
    let bytes = fs::read(w.report()).unwrap();
    let _ = preview(&w.host(), true);
    let _ = read(&w.host());
    assert!(fs::read(w.report()).unwrap() == bytes);
    assert_eq!(w.changes.get(), before);
}

#[test]
fn every_put_step_even_by_hand_needs_two_clocks_and_a_complete_matching_stack() {
    for stage in 0..3 {
        for fault in [
            "no time",
            "ahead",
            "behind",
            "changing",
            "wrong machine",
            "not stopped",
        ] {
            let mut w = World::linux();
            match stage {
                1 => w.save(),
                2 => w.detach(),
                _ => (),
            }
            match fault {
                "no time" => w.clock = Box::new(|_| None),
                "ahead" => w.clock = Box::new(|_| Some(NOW + 301)),
                "behind" => w.clock = Box::new(|_| Some(NOW - 301)),
                "changing" => w.stack_state = "UPDATE_IN_PROGRESS",
                "wrong machine" => w.stack_machine = OTHER,
                _ => w.machine = "pending".into(),
            }
            w.protected();
        }
    }
    for diff in [-300, 300] {
        let mut w = World::linux();
        w.clock = Box::new(move |_| Some(NOW + diff));
        assert!(matches!(w.put(true), Step::Saving));
    }
}

#[test]
fn a_missing_name_duplicate_mapping_or_incomplete_inventory_proves_nothing() {
    for fault in [
        "no device",
        "duplicate",
        "describe-instances",
        "describe-volumes",
        "describe-snapshots",
    ] {
        let mut w = World::linux();
        match fault {
            "no device" => w.device = "",
            "duplicate" => {
                let mut disk = w.root().unwrap();
                disk["VolumeId"] = json!(SECOND);
                disk["Attachments"][0]["VolumeId"] = json!(SECOND);
                w.volumes.get_mut().push(disk);
            }
            _ => w.truncated = Some(fault),
        }
        w.protected();
    }
}

#[test]
fn a_pending_snapshot_leaves_the_root_in_place_even_if_a_lease_returns() {
    let w = World::linux();
    w.save();
    w.snapshots.borrow_mut()[0]["State"] = json!("pending");
    let before = w.changes.get();
    assert!(matches!(w.put(true), Step::Saving | Step::Waiting(_)));
    assert_eq!(w.back().unwrap(), Back::WasThere);
    assert_eq!(w.changes.get(), before);
    assert_eq!(w.count("create-snapshot"), 1);
    w.ready();
}

#[test]
fn snapshot_size_must_match_the_source_before_detach_and_delete() {
    for detached in [false, true] {
        let mut w = World::linux();
        if detached {
            w.detach();
        } else {
            w.save();
        }
        w.snapshots.get_mut()[0]["VolumeSize"] = json!(11);
        for _ in 0..3 {
            w.put(true);
        }
        assert_eq!(w.count("delete-volume"), 0);
        assert_eq!(w.count("detach-volume"), usize::from(detached));
        assert_eq!(w.volumes.borrow().len(), 1);
    }
}

#[test]
fn no_detach_for_a_duplicate_stale_or_foreign_snapshot() {
    for fault in ["duplicate", "source", "time", "tag", "data"] {
        let mut w = World::linux();
        w.save();
        let snapshot = &mut w.snapshots.get_mut()[0];
        match fault {
            "duplicate" => {
                let mut extra = snapshot.clone();
                extra["SnapshotId"] = json!(w.fresh("snap"));
                w.snapshots.get_mut().push(extra);
            }
            "source" => snapshot["VolumeId"] = json!(SECOND),
            "time" => snapshot["StartTime"] = json!(format_time(NOW - 2 * DAY)),
            "tag" => {
                let tag = snapshot["Tags"][0].clone();
                snapshot["Tags"].as_array_mut().unwrap().push(tag);
            }
            _ => snapshot["Tags"]
                .as_array_mut()
                .unwrap()
                .push(json!({"Key":"agentspace-project","Value":PROJECT})),
        }
        w.put(true);
        assert_eq!(w.count("detach-volume"), 0);
        assert!(w.root().is_some());
    }
}

#[test]
fn every_older_snapshot_must_read_as_gone_before_detach() {
    let mut w = World::linux();
    w.save();
    w.relaunch();
    w.save();
    assert_eq!(w.snapshots.borrow().len(), 2);
    w.keep_old = true;
    for _ in 0..3 {
        w.put(true);
    }
    assert!(w.count("delete-snapshot") > 0);
    assert_eq!(w.count("detach-volume"), 0);
    assert!(w.root().is_some());
    w.keep_old = false;
    w.away();
    assert_eq!(
        w.snapshots.borrow()[0]["Generation"].as_u64(),
        Some(w.generation)
    );
}

#[test]
fn a_launch_change_across_detach_reattaches_the_source_and_holds() {
    let mut w = World::linux();
    w.save();
    w.change_on_detach = Some("2026-01-01T00:00:01Z");
    for _ in 0..4 {
        let step = w.put(true);
        if w.count("detach-volume") != 0 {
            assert!(matches!(step, Step::Held(_)));
            assert_eq!(w.count("attach-volume"), 1);
            w.ready();
            assert_eq!(w.count("delete-volume"), 0);
            return;
        }
    }
    panic!("No detach to exercise the launch check");
}

#[test]
fn the_detached_source_must_still_be_available_unattached_and_owned() {
    for fault in ["in use", "attached", "foreign machine", "foreign host"] {
        let mut w = World::linux();
        w.detach();
        let source = &mut w.volumes.get_mut()[0];
        match fault {
            "in use" => source["State"] = json!("in-use"),
            "attached" => {
                source["Attachments"] =
                    json!([{"InstanceId":OTHER,"Device":"/dev/sdf","State":"attached"}])
            }
            "foreign machine" => retag(source, MACHINE, OTHER),
            _ => retag(source, BOOT, "other"),
        }
        w.put(true);
        assert_eq!(w.count("delete-volume"), 0);
        assert_eq!(w.volumes.borrow().len(), 1);
    }
}

#[test]
fn each_completed_action_records_its_state_and_one_release_line() {
    let mut w = World::linux();
    let check = |w: &World, state: &str| {
        let report: Value = serde_json::from_slice(&fs::read(w.report()).unwrap()).unwrap();
        assert!(report["state"] == state && report["at"] == format_time(w.now));
        assert!(report["machine"] == INSTANCE);
        if state == "back" {
            assert!(report["stopped"].is_null() && report["launch"].is_null());
        } else {
            assert!(report["stopped"] == format_time(NOW) && report["launch"] == w.launch);
        }
    };
    w.save();
    check(&w, "saving");
    w.advance(5);
    assert_eq!(w.put(true), Step::Detaching);
    check(&w, "detached");
    w.advance(5);
    assert!(matches!(w.put(true), Step::Away { .. }));
    check(&w, "away");
    w.advance(5);
    assert!(matches!(w.put(true), Step::Away { .. }));
    assert_eq!(w.back().unwrap(), Back::Restored { gib: 12 });
    check(&w, "back");
    assert_eq!(w.back().unwrap(), Back::WasThere);
    let lines = fs::read_to_string(w.home.path().join("release.log")).unwrap();
    assert_eq!(lines.lines().count(), 4);
    for (line, state) in lines.lines().zip(["saving", "detached", "away", "back"]) {
        assert!(line.ends_with(&format!(
            " host={} boot-disk {state} gib=12",
            w.key.host_name()
        )));
    }
}

#[test]
fn a_lost_detach_reply_after_a_launch_change_leaves_the_source_for_repair() {
    let mut w = World::linux();
    w.save();
    w.change_on_detach = Some("2026-01-01T00:00:01Z");
    // Tagging then detaching. The latter reaches EC2 but loses its reply.
    w.interrupt.set(Some((w.changes.get() + 2, true)));
    assert!(matches!(w.put(true), Step::Held(_)));
    w.interrupt.set(None);
    assert_eq!(w.count("detach-volume"), 1);
    assert!(w.root().is_none());
    w.advance(5);
    // The first sight of a different launch starts its own day.
    assert!(matches!(w.put(false), Step::Nothing(_)));
    w.advance(DAY);
    assert!(matches!(w.put(false), Step::Held(_)));
    assert!(w.back().is_err());
    assert_eq!(w.count("delete-volume"), 0);
    assert_eq!(w.count("attach-volume"), 0);
    assert_eq!(w.volumes.borrow().len(), 1);
}

#[test]
fn growing_a_returned_root_before_start_is_not_a_stalled_save() {
    for from_source in [false, true] {
        let mut w = World::linux();
        if from_source {
            w.detach();
        } else {
            w.away();
        }
        w.back().unwrap();
        w.grow();
        let before = w.changes.get();
        assert_eq!(
            w.put(true),
            Step::Nothing("The disk came back without a start since.")
        );
        assert_eq!(w.changes.get(), before);
        w.ready();
    }
}
