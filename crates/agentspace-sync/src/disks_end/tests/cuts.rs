//! A cut happens on either side of one AWS action. It unwinds the call immediately,
//! bypassing even the code that would handle a returned AWS error. Only the
//! stand-in and the throwaway directory survive the cut.

use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

use super::*;

#[path = "restore.rs"]
mod restore;

struct Cut;

fn tags(call: &Call, resource: &str) -> Vec<Value> {
    let spec = arg(call, "--tag-specifications");
    let entries = spec
        .strip_prefix(&format!("ResourceType={resource},Tags=["))
        .and_then(|s| s.strip_suffix(']'))
        .expect("Missing tag specifications");
    entries
        .split("},{")
        .map(|tag| {
            let (key, value) = tag
                .trim_matches(['{', '}'])
                .strip_prefix("Key=")
                .unwrap()
                .split_once(",Value=")
                .unwrap();
            json!({"Key":key, "Value":value})
        })
        .collect()
}

fn has(row: &Value, key: &str, value: &str) -> bool {
    row["Tags"]
        .as_array()
        .unwrap()
        .iter()
        .any(|tag| tag["Key"] == key && tag["Value"] == value)
}

impl World {
    pub(super) fn interrupt_at(&self, n: usize, after: bool) {
        if self.interrupt.get() == Some((n, after)) {
            self.interrupt.set(None);
            resume_unwind(Box::new(Cut));
        }
    }

    pub(super) fn save(&self, call: &Call) -> Value {
        assert!(matches!(self.machine, "stopped" | "terminated"));
        let id = arg(call, "--volume-id");
        let volumes = self.volumes.borrow();
        let disk = volumes
            .iter()
            .find(|v| v["VolumeId"] == id)
            .expect("Unknown volume");
        let mut snapshots = self.snapshots.borrow_mut();
        let row = json!({
            "SnapshotId":format!("snap-{:017x}", snapshots.len()+1),
            "VolumeId":id,"State":"pending","VolumeSize":disk["Size"],
            "Tags":tags(call,"snapshot"), "StartTime":"2026-01-01T00:01:00.900000+00:00"
        });
        for (key, value) in [
            ("agentspace-project", PROJECT),
            ("agentspace-platform", self.key.platform.as_str()),
            ("agentspace-host", BUILD),
            (
                "agentspace-kept",
                disk["Tags"][3]["Value"].as_str().unwrap(),
            ),
            ("agentspace-kept-volume", id),
            (
                "agentspace-kept-launch",
                if self.machine == "terminated" {
                    "gone"
                } else {
                    self.launch
                },
            ),
            ("agentspace-kept-end", END_TEXT),
        ] {
            assert!(has(&row, key, value), "Snapshot missing {key}");
        }
        assert!(
            row["Tags"]
                .as_array()
                .unwrap()
                .iter()
                .all(|tag| tag["Key"] != "agentspace-copy")
        );
        assert!(agentspace_copies::copy_row(PROJECT, REGION, &row).is_ok_and(|v| v.is_none()));
        snapshots.push(row.clone());
        row
    }

    fn attached(platform: &str) -> Self {
        let (mut w, first, second) = if platform == "windows/amd64" {
            (Self::new(platform, "D", "E"), "xvdf", "xvdg")
        } else {
            (Self::linux(), "/dev/sdf", "/dev/sdg")
        };
        attach(&mut w.volumes.get_mut()[0], first);
        attach(&mut w.volumes.get_mut()[1], second);
        w
    }

    // An earlier return guarantees that the cut sweep covers discarding an
    // old snapshot too. That generation does not contain this hold's writes.
    fn after_a_return(platform: &str) -> Self {
        let mut w = Self::attached(platform);
        let id = format!("vol-{:017x}", 55);
        let snapshot = format!("snap-{:017x}", 15);
        let row = json!({
            "SnapshotId":snapshot, "VolumeId":id, "VolumeSize":64, "State":"completed",
            "StartTime":"2025-12-28T12:00:03Z",
            "Tags":[
                {"Key":"agentspace-project","Value":PROJECT},
                {"Key":"agentspace-platform","Value":platform},
                {"Key":"agentspace-host","Value":BUILD},
                {"Key":"agentspace-kept","Value":w.kept_name()},
                {"Key":"agentspace-kept-end","Value":"2025-12-28T12:00:00Z"},
                {"Key":"agentspace-kept-volume","Value":id}
            ]
        });
        w.snapshots.get_mut().push(row);
        w.volumes.get_mut()[0]["SnapshotId"] = json!(snapshot);
        w
    }

    fn kept_name(&self) -> &'static str {
        if self.key.is_linux_arm64() {
            SOURCE
        } else {
            "D"
        }
    }

    // An earlier generation, another disk, or a snapshot that is still pending
    // is no substitute for a complete copy of the source.
    fn whole(&self) {
        let original = self.volumes.borrow().iter().any(|v| {
            v["VolumeId"] == VOLUME && matches!(v["State"].as_str(), Some("available" | "in-use"))
        });
        let saved = self.snapshots.borrow().iter().any(|s| {
            s["VolumeId"] == VOLUME
                && s["State"] == "completed"
                && s["VolumeSize"] == 64
                && has(s, "agentspace-kept", self.kept_name())
                && has(s, "agentspace-kept-end", END_TEXT)
        });
        assert!(original || saved, "The last whole copy was lost");
        if self.volumes.borrow()[0]["SnapshotId"] != "" {
            assert!(
                self.snapshots
                    .borrow()
                    .iter()
                    .any(|s| s["State"] == "completed"),
                "The old snapshot went before its replacement was complete"
            );
        }
    }

    fn step(&self) -> Value {
        let report = self.run(End::Released(END), &[self.kept_name()]);
        self.whole();
        report
    }

    fn finish(&self) {
        for _ in 0..10 {
            let report = self.step();
            if report["state"] == "done" {
                assert!(
                    self.volumes
                        .borrow()
                        .iter()
                        .all(|v| v["State"] == "deleting")
                );
                let snapshots = self.snapshots.borrow();
                assert_eq!(snapshots.len(), 1);
                assert!(snapshots[0]["State"] == "completed");
                return;
            }
            assert!(
                report["state"] == "waiting",
                "An interrupted end did not resume"
            );
            for snapshot in self.snapshots.borrow_mut().iter_mut() {
                if snapshot["State"] == "pending" {
                    snapshot["State"] = json!("completed");
                }
            }
        }
        panic!("End never finished");
    }
}

fn interrupt(f: impl FnOnce()) {
    let failure = catch_unwind(AssertUnwindSafe(f)).expect_err("The planned cut never happened");
    if !failure.is::<Cut>() {
        resume_unwind(failure);
    }
}

#[test]
fn a_hold_keeps_one_data_disk_and_discards_the_other_with_or_without_a_boot_disk() {
    for platform in [LINUX_ARM64, "windows/amd64"] {
        for put_away in [false, true] {
            let mut w = World::attached(platform);
            if put_away {
                w.boot = None;
            }
            w.finish();
            // One snapshot, two detaches and two deletes. The launch still
            // identifies the saved generation after every mapping is gone.
            assert_eq!(w.changes.get(), 5);
            assert!(has(
                &w.snapshots.borrow()[0],
                "agentspace-kept-launch",
                w.launch
            ));
        }
    }
}

#[test]
fn an_end_never_prunes_a_boot_snapshot_with_kept_tags() {
    for boot_tags in [false, true] {
        let mut w = World::after_a_return(LINUX_ARM64);
        w.volumes.get_mut().clear();
        w.boot = None;
        w.launch = "2025-12-25T12:00:00Z";
        w.transition = "User initiated (2025-12-26 00:00:05 GMT)";
        if boot_tags {
            w.snapshots.get_mut()[0]["Tags"]
                .as_array_mut()
                .unwrap()
                .extend([
                    json!({"Key":"agentspace-boot","Value":w.key.host_name()}),
                    json!({"Key":"agentspace-boot-machine","Value":INSTANCE}),
                    json!({"Key":"agentspace-boot-launch","Value":w.launch}),
                ]);
        }
        let report = w.run(End::Released(END), &[]);
        if boot_tags {
            assert!(report["state"] == "held");
            assert_eq!(w.snapshots.borrow().len(), 1);
            assert_eq!(w.changes.get(), 0);
        } else {
            assert!(report["state"] == "done");
            assert!(w.snapshots.borrow().is_empty());
        }
    }
}

#[test]
fn every_cut_of_an_end_leaves_a_whole_copy_and_the_repeat_finishes() {
    for platform in [LINUX_ARM64, "windows/amd64"] {
        let control = World::after_a_return(platform);
        control.finish();
        let calls = control.calls.get();
        assert_eq!(control.changes.get(), 6);
        for n in 1..=calls {
            for after in [false, true] {
                let w = World::after_a_return(platform);
                w.interrupt.set(Some((n, after)));
                interrupt(|| w.finish());
                w.whole();
                // A torn or invented record tells no repeat what to delete.
                fs::write(
                    host_dir_keyed(w.folder.path(), &w.key).join("disks-end.json"),
                    b"{",
                )
                .unwrap();
                w.finish();
                let changes = w.changes.get();
                w.finish();
                assert_eq!(w.changes.get(), changes);
            }
        }
    }
}

#[test]
fn a_pending_snapshot_is_requested_only_once_and_does_not_substitute_for_the_disk() {
    let w = World::linux();
    for _ in 0..2 {
        let report = w.step();
        assert!(report["state"] == "waiting");
        assert!(
            report["disks"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["name"] == SOURCE && d["gib"] == 64 && d["became"] == "saving")
        );
        assert_eq!(w.snapshots.borrow().len(), 1);
        assert!(w.volumes.borrow()[0]["State"] == "available");
    }
}

#[test]
fn an_ambiguous_snapshot_protects_the_host_and_a_siblings_snapshot_is_never_deleted() {
    for key in [
        "agentspace-project",
        "agentspace-platform",
        "agentspace-host",
    ] {
        let mut w = World::linux();
        w.step();
        let row = &mut w.snapshots.get_mut()[0];
        row["State"] = json!("completed");
        row["Tags"]
            .as_array_mut()
            .unwrap()
            .push(json!({"Key":key,"Value":"other-build"}));
        w.changes.set(0);
        w.now += 600;
        w.unchanged(End::Released(w.now), &[]);
    }
    for owner in [Some(BUILD), Some("other-build"), None] {
        let mut w = World::linux();
        w.step();
        let row = &mut w.snapshots.get_mut()[0];
        row["State"] = json!("completed");
        let tags = row["Tags"].as_array_mut().unwrap();
        tags.retain(|t| t["Key"] != "agentspace-host");
        if let Some(host) = owner {
            tags.push(json!({"Key":"agentspace-host","Value":host}));
        }
        w.volumes.get_mut().clear();
        w.now += 600;
        let report = w.run(End::Released(w.now), &[]);
        assert!(report["state"] == "done");
        assert_eq!(
            w.snapshots.borrow().len(),
            usize::from(owner != Some(BUILD))
        );
    }
}

#[test]
fn a_wrong_source_size_or_time_is_not_a_whole_copy() {
    for (field, value) in [
        ("VolumeSize", json!(32)),
        ("VolumeId", json!(SECOND)),
        ("StartTime", json!("2026-01-01T00:00:01Z")),
        ("StartTime", json!("Unreadable")),
    ] {
        let mut w = World::linux();
        w.step();
        let row = &mut w.snapshots.get_mut()[0];
        row["State"] = json!("completed");
        row[field] = value;
        w.step();
        assert!(w.volumes.borrow()[0]["State"] == "available");
    }
}

#[test]
fn a_failed_snapshot_is_left_until_the_replacement_is_complete() {
    let mut w = World::linux();
    w.step();
    w.snapshots.get_mut()[0]["State"] = json!("error");
    w.step();
    let snapshots = w.snapshots.get_mut();
    assert_eq!(snapshots.len(), 2);
    assert!(snapshots[0]["State"] == "error" && snapshots[1]["State"] == "pending");
    w.finish();
}

#[test]
fn unrelated_blank_volume_must_not_replace_only_retained_snapshot() {
    let mut w = World::after_a_return(LINUX_ARM64);
    let original = w.snapshots.get_mut()[0]["SnapshotId"].clone();
    // A different volume took the same name, with no source snapshot.
    // Only the older snapshot still has the retained blocks.
    w.volumes.get_mut()[0]["SnapshotId"] = json!("");
    for _ in 0..4 {
        w.run(End::Released(END), &[SOURCE]);
        for s in w.snapshots.get_mut().iter_mut() {
            s["State"] = json!("completed");
        }
    }
    assert!(
        w.snapshots
            .borrow()
            .iter()
            .any(|s| s["SnapshotId"] == original),
        "The unrelated disk's new snapshot displaced the sole kept copy"
    );
}

#[test]
fn a_foreign_volume_and_a_local_snapshot_share_the_same_source() {
    let mut w = World::linux();
    w.step();
    w.snapshots.get_mut()[0]["State"] = json!("completed");
    w.volumes.get_mut()[0]["Tags"][2]["Value"] = json!("other-build");
    w.now += 600;
    w.run(End::Released(w.now), &[]);
    assert_eq!(
        w.snapshots.borrow().len(),
        1,
        "A source claimed by a sibling is ambiguous"
    );
}

#[test]
fn a_siblings_snapshot_has_the_same_volume_as_our_disk() {
    let mut w = World::linux();
    w.step();
    w.snapshots.get_mut()[0]["Tags"][2]["Value"] = json!("other-build");
    w.run(End::Released(END), &[]);
    assert!(
        w.volumes.borrow()[0]["State"] == "available",
        "A sibling's pending save claims this volume too"
    );
}

fn stale_copy(restarted: bool) {
    let mut w = World::linux();
    w.step();
    let saved = &mut w.snapshots.get_mut()[0];
    saved["State"] = json!("completed");
    saved["StartTime"] = json!("2026-01-01T00:00:01.100Z");
    // A legacy snapshot carries no observation of a stopped launch.
    if !restarted {
        saved["Tags"]
            .as_array_mut()
            .unwrap()
            .retain(|t| t["Key"] != "agentspace-kept-launch");
    }
    // The fixture's machine really stopped at END + 5 seconds.
    w.transition = "";
    if restarted {
        w.launch = "2026-01-01T00:00:01.900Z";
    }
    w.step();
    assert!(
        w.volumes.borrow()[0]["State"] == "available",
        "A snapshot predating stop displaced the source"
    );
}
#[test]
fn unknown_stop_is_not_launch() {
    stale_copy(false);
}
#[test]
fn snapshot_before_latest_launch_in_the_same_second() {
    stale_copy(true);
}

#[test]
fn a_snapshot_after_stop_can_precede_the_laptops_release_time() {
    let mut w = World::linux();
    w.transition = "User initiated (2025-12-31 23:59:45 GMT)";
    w.step();
    let row = &mut w.snapshots.get_mut()[0];
    row["State"] = json!("completed");
    row["StartTime"] = json!("2025-12-31T23:59:50Z");
    assert!(w.step()["state"] == "done");
}

#[test]
fn the_same_second_as_stop_is_not_proof_of_a_later_snapshot() {
    let mut w = World::linux();
    w.step();
    let row = &mut w.snapshots.get_mut()[0];
    row["State"] = json!("completed");
    row["StartTime"] = json!("2026-01-01T00:00:05Z");
    assert!(w.step()["state"] == "held");
}

#[test]
fn a_guest_shutdown_with_no_reason_keeps_the_disk() {
    let mut w = World::linux();
    w.transition = "";
    w.launch = "2025-12-31T00:00:00.123456+00:00";
    w.finish();
    assert!(has(
        &w.snapshots.borrow()[0],
        "agentspace-kept-launch",
        w.launch
    ));
}

#[test]
fn a_start_between_passes_invalidates_completed_and_pending_saves() {
    for state in ["completed", "pending"] {
        let mut w = World::linux();
        w.transition = "";
        w.launch = "2025-12-31T00:00:00.001Z";
        w.step();
        w.snapshots.get_mut()[0]["State"] = json!(state);
        w.launch = "2025-12-31T00:00:00.002Z";
        assert!(w.step()["state"] == "waiting");
        assert!(w.volumes.borrow()[0]["State"] == "available");
        assert_eq!(w.snapshots.borrow().len(), 2);
        assert!(w.step()["state"] == "waiting");
        assert_eq!(w.snapshots.borrow().len(), 2);
        w.snapshots.get_mut()[1]["State"] = json!("completed");
        // A subsecond regression also protects the new save.
        w.launch = "2025-12-31T00:00:00.001Z";
        assert!(w.step()["state"] == "held");
        assert_eq!(w.snapshots.borrow().len(), 2);
        w.launch = "2025-12-31T00:00:00.002Z";
        w.finish();
        assert!(has(
            &w.snapshots.borrow()[0],
            "agentspace-kept-launch",
            w.launch
        ));
    }
}

#[test]
fn a_stale_save_from_before_the_current_stop_is_replaced() {
    let mut w = World::linux();
    w.step();
    w.snapshots.get_mut()[0]["State"] = json!("completed");
    w.snapshots.get_mut()[0]["StartTime"] = json!("2026-01-01T00:00:01Z");
    w.launch = "2026-01-01T00:00:02Z";
    assert!(w.step()["state"] == "waiting");
    assert_eq!(w.snapshots.borrow().len(), 2);
    w.finish();
}

#[test]
fn a_legacy_save_uses_a_known_stop_and_an_invalid_tag_is_not_a_legacy_save() {
    for legacy in [true, false] {
        let mut w = World::linux();
        w.step();
        let row = &mut w.snapshots.get_mut()[0];
        row["State"] = json!("completed");
        let tags = row["Tags"].as_array_mut().unwrap();
        if legacy {
            tags.retain(|tag| tag["Key"] != "agentspace-kept-launch");
            assert!(w.step()["state"] == "done");
        } else {
            let tag = tags
                .iter_mut()
                .find(|t| t["Key"] == "agentspace-kept-launch")
                .unwrap();
            tag["Value"] = json!("Unreadable");
            assert!(w.step()["state"] == "held");
        }
    }
}

#[test]
fn legacy_pending_save_before_known_launch_should_resume() {
    let mut w = World::linux();
    w.step();
    let old = &mut w.snapshots.get_mut()[0];
    old["Tags"]
        .as_array_mut()
        .unwrap()
        .retain(|t| t["Key"] != "agentspace-kept-launch");
    old["StartTime"] = json!("2026-01-01T00:00:01Z");
    w.launch = "2026-01-01T00:00:02Z";
    w.step();
    assert!(w.volumes.borrow()[0]["State"] == "available");
    assert_eq!(
        w.snapshots.borrow().len(),
        2,
        "Pre-launch pending legacy save blocks replacement"
    );
}

struct RestartAfterRead<'a> {
    world: &'a World,
    reads: Cell<usize>,
}

impl Aws for RestartAfterRead<'_> {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        let mut answer = self.world.call(call)?;
        if call.operation == "describe-instances" {
            if self.reads.get() > 0 {
                let instance = &mut answer["Reservations"][0]["Instances"][0];
                instance["State"]["Name"] = json!("running");
                instance["LaunchTime"] = json!("2026-01-01T00:00:25Z");
            }
            self.reads.set(self.reads.get() + 1);
        }
        Ok(answer)
    }
}

#[test]
fn restart_during_inventory_must_not_detach_a_running_disk() {
    let mut w = World::attached(LINUX_ARM64);
    w.transition = "";
    w.step();
    w.snapshots.get_mut()[0]["State"] = json!("completed");
    w.snapshots.get_mut()[0]["StartTime"] = json!("2026-01-01T00:00:10Z");
    let restarting = RestartAfterRead {
        world: &w,
        reads: Cell::new(0),
    };
    let time = |_: &str| Some(NOW);
    let host = Host {
        aws: &restarting,
        ..w.host(&time)
    };
    let _ = end(&host, End::Released(END), &names(&[SOURCE]), Mode::Real)
        .unwrap_or_else(|_| panic!("No report"));
    assert!(
        w.volumes.borrow()[0]["State"] == "in-use",
        "The retained disk was detached without checking for a start during inventory"
    );
}

#[test]
fn changed_launch_through_detach_keeps_the_newer_generation() {
    for platform in [LINUX_ARM64, "windows/amd64"] {
        let mut w = World::attached(platform);
        w.transition = "";
        w.step();
        w.snapshots.get_mut()[0]["State"] = json!("completed");
        w.snapshots.get_mut()[0]["StartTime"] = json!("2026-01-01T00:00:10Z");
        w.launch = "2026-01-01T00:00:15Z";
        assert!(w.step()["state"] == "waiting");
        assert!(w.volumes.borrow()[0]["State"] == "in-use");
        assert_eq!(w.snapshots.borrow().len(), 2);
        w.snapshots.get_mut()[1]["State"] = json!("completed");
        assert!(w.step()["state"] == "waiting");
        assert!(w.volumes.borrow()[0]["State"] == "available");
        w.finish();
        assert!(has(
            &w.snapshots.borrow()[0],
            "agentspace-kept-launch",
            w.launch
        ));
    }
}

// The first pass requests a save on A. After a restart, a second pass
// observes B stopped and requests its own save. Both completed by pass 3.
fn two_launches(legacy: bool) -> World {
    let mut w = World::linux();
    w.transition = "";
    assert!(w.step()["state"] == "waiting");
    let old = &mut w.snapshots.get_mut()[0];
    old["State"] = json!("completed");
    old["StartTime"] = json!("2026-01-01T00:00:10Z");
    if legacy {
        old["Tags"]
            .as_array_mut()
            .unwrap()
            .retain(|t| t["Key"] != "agentspace-kept-launch");
    }
    w.now += 300;
    w.launch = "2026-01-01T00:00:30Z";
    assert!(w.step()["state"] == "waiting");
    assert_eq!(w.snapshots.borrow().len(), 2);
    w.snapshots.get_mut()[1]["State"] = json!("completed");
    w
}

#[test]
fn a_regressed_stopped_read_must_not_prune_a_newer_launch_and_destroy_the_volume() {
    let mut w = two_launches(false);
    let newer = w.launch;
    w.launch = "2025-12-31T00:00:00+00:00";
    w.step();
    let lost = w.volumes.borrow()[0]["State"] == "deleting"
        && !w
            .snapshots
            .borrow()
            .iter()
            .any(|row| has(row, "agentspace-kept-launch", newer));
    assert!(
        !lost,
        "Only the older launch survived a regressed instance read"
    );
}

#[test]
fn a_gone_machine_must_not_authorize_a_legacy_save_older_than_a_known_restart() {
    let mut w = two_launches(true);
    w.machine = "terminated";
    assert!(w.step()["state"] == "waiting");
    assert_eq!(w.snapshots.borrow().len(), 3);
    assert!(has(
        &w.snapshots.borrow()[2],
        "agentspace-kept-launch",
        "gone"
    ));
    let lost = w.volumes.borrow()[0]["State"] == "deleting"
        && !w
            .snapshots
            .borrow()
            .iter()
            .any(|row| has(row, "agentspace-kept-launch", w.launch));
    assert!(
        !lost,
        "Only the legacy save from before a known restart survived termination"
    );
}

#[test]
fn a_user_initiated_guest_shutdown_can_keep_a_disk() {
    let mut w = World::attached(LINUX_ARM64);
    w.transition = "User initiated";
    w.finish();
    assert!(has(
        &w.snapshots.borrow()[0],
        "agentspace-kept-launch",
        w.launch
    ));
}

#[test]
fn a_user_initiated_guest_shutdown_can_discard_the_disks() {
    let mut w = World::attached(LINUX_ARM64);
    w.transition = "User initiated";
    assert!(w.run(End::Released(END), &[])["state"] == "waiting");
    assert!(w.run(End::Released(END), &[])["state"] == "done");
    assert!(w.volumes.borrow().iter().all(|v| v["State"] == "deleting"));
}

#[test]
fn a_stop_before_launch_is_still_a_contradiction() {
    let mut w = World::linux();
    w.transition = "User initiated (2025-12-30 23:59:59 GMT)";
    w.unchanged(End::Released(END), &[]);
    w.unchanged(End::Released(END), &[SOURCE]);
}

#[test]
fn the_console_name_is_on_the_save_but_never_selects_a_disk() {
    for (platform, console_name, wrong) in [
        (
            LINUX_ARM64,
            "demo.linux-arm64.build-tools-maple-source (kept)",
            CACHE,
        ),
        (
            "windows/amd64",
            "demo.windows-amd64.build-tools-D (kept)",
            "E",
        ),
    ] {
        let mut w = World::attached(platform);
        w.finish();
        assert!(has(&w.snapshots.borrow()[0], "Name", console_name));
        for renamed in [true, false] {
            let tags = w.snapshots.get_mut()[0]["Tags"].as_array_mut().unwrap();
            if renamed {
                let name = tags.iter_mut().find(|tag| tag["Key"] == "Name").unwrap();
                name["Value"] = json!(wrong);
            } else {
                tags.retain(|tag| tag["Key"] != "Name");
            }
            let disks = agentspace_driver_ec2::limits::kept::read(&w, REGION, &w.key).unwrap();
            assert!(
                disks.len() == 1 && disks[0].name == w.kept_name(),
                "The console name changed disk selection"
            );
        }
    }
}
