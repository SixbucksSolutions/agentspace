//! #0748. The next caller reads an actual lease file and the inventory
//! left on either side of every EC2 operation of the previous caller.

use super::*;
use crate::disks_end::{Caller, after_stop, apply_hold, before_run};
use agentspace_hosts::{RunLock, try_run_lock_keyed};
use agentspace_state::format_time;

fn pending(w: &World, n: usize, at: i64) -> Value {
    let (profile, size) = if w.key.is_linux_arm64() {
        ("agent-linux", "m")
    } else {
        ("agent-windows", "l")
    };
    json!({
        "id":format!("{n:08}-0000-4000-8000-{n:012}"),"project":PROJECT,
        "host":BUILD,"platform":w.key.platform,"profile":profile,"size":size,
        "state":"pending","created_at":format_time(at),"ttl_seconds":3600,
        "driver":"ec2","disks_end":true
    })
}

fn prior(w: &World) -> Value {
    let mut row = pending(w, 1, END - 120);
    row["state"] = json!("released");
    row["released_at"] = json!(END_TEXT);
    row["expires_at"] = json!(format_time(END + 3480));
    row["retain"] = json!([w.kept_name()]);
    row
}

fn seed(w: &World, rows: &[Value]) -> RunLock {
    let folder = w.folder.path();
    let run = try_run_lock_keyed(folder, &w.key).unwrap().unwrap();
    write_rows(w, rows);
    run
}

fn write_rows(w: &World, rows: &[Value]) {
    let folder = w.folder.path();
    let _guard = agentspace_state::lock(folder).unwrap();
    let file = json!({"version":0,"leases":rows}).to_string();
    assert!(agentspace_state::parse(file.as_bytes()).is_ok());
    fs::write(folder.join("leases.json"), file).unwrap();
}

fn no_clock(_: &str) -> Option<i64> {
    panic!("An explicit release needs no second clock")
}

#[test]
fn a_lease_arriving_during_each_step_gets_only_the_kept_disk() {
    for platform in [LINUX_ARM64, "windows/amd64"] {
        let control = World::attached(platform);
        control.finish();
        let calls = control.calls.get();
        assert!(calls > 0 && control.changes.get() == 5);
        for n in 1..=calls {
            for after in [false, true] {
                let mut w = World::attached(platform);
                w.interrupt.set(Some((n, after)));
                interrupt(|| w.finish());
                w.whole();
                let _run = seed(&w, &[prior(&w), pending(&w, 2, END + 1)]);
                let clock = Local::default();
                let result = before_run(&w.host(&no_clock), &clock)
                    .unwrap_or_else(|_| panic!("An arrival did not finish the previous end"));
                assert!(result.restore && result.warning.is_none());
                assert!(
                    w.volumes.borrow()[1]["State"] == "deleting",
                    "An unkept disk survived"
                );
                w.whole();
                w.machine = "running";
                w.new_lease(None);
                let volumes = w.volumes.borrow();
                let mut returned = volumes.iter().filter(|v| v["State"] == "in-use");
                let disk = returned.next().expect("No disk was attached");
                assert!(returned.next().is_none());
                assert!(
                    has(disk, "agentspace-name", SOURCE) || has(disk, "agentspace-letter", "D")
                );
                assert!(
                    disk["VolumeId"] == VOLUME
                        || w.snapshots
                            .borrow()
                            .iter()
                            .any(|s| s["SnapshotId"] == disk["SnapshotId"]
                                && s["State"] == "completed"
                                && s["VolumeId"] == VOLUME)
                );
            }
        }
    }
}

#[test]
fn a_lease_in_the_second_of_the_end_takes_everything_but_a_later_one_does_not() {
    for at in [END - 1, END, END + 1] {
        let w = World::linux();
        let _run = seed(&w, &[prior(&w), pending(&w, 2, at)]);
        let clock = Local::default();
        before_run(&w.host(&no_clock), &clock).unwrap();
        assert_eq!(w.changes.get(), usize::from(at > END));
        assert!(w.volumes.borrow()[0]["State"] == "available");
        assert_eq!(w.volumes.borrow()[1]["State"] == "deleting", at > END);
        assert!(w.snapshots.borrow().is_empty());
    }
}

#[test]
fn an_end_waits_two_seconds_before_inspecting_any_disk() {
    for (seconds, joined) in [(0, false), (1, false), (2, true), (2, false)] {
        let mut w = World::linux();
        w.now = END + seconds;
        let mut rows = vec![prior(&w)];
        if joined {
            rows.push(pending(&w, 2, END));
        }
        let _run = seed(&w, &rows);
        apply_hold(&w.host(&no_clock), Caller::Command).unwrap();
        if seconds < 2 || joined {
            assert_eq!(w.calls.get(), 0);
        } else {
            assert_eq!(w.changes.get(), 2);
            assert_eq!(w.snapshots.borrow().len(), 1);
            assert!(w.volumes.borrow()[1]["State"] == "deleting");
        }
    }
}

struct Tie<'a> {
    world: &'a World,
    clock: Local,
}

impl Clock for Tie<'_> {
    fn now(&self) -> Duration {
        self.clock.now()
    }
    fn utc_now(&self) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(END as u64) + self.now()
    }
    fn sleep(&self, delay: Duration) {
        let w = self.world;
        assert_eq!(w.calls.get(), 0);
        write_rows(w, &[prior(w), pending(w, 2, END)]);
        self.clock.sleep(delay);
    }
}

#[test]
fn a_release_stop_reads_the_file_again_after_waiting_out_the_tie() {
    let mut w = World::linux();
    w.now = END;
    let _run = seed(&w, &[prior(&w)]);
    let clock = Tie {
        world: &w,
        clock: Local::default(),
    };
    let result = after_stop(&w.host(&no_clock), &clock).unwrap();
    assert!(clock.now() >= Duration::from_secs(2));
    assert!(result.end.is_none());
    assert_eq!(w.calls.get(), 0);
}

fn expiry_at(expiry: i64, seen: Option<i64>) {
    let w = World::linux();
    let mut silent = pending(&w, 2, END - 3600);
    silent["state"] = json!("released");
    silent["silent"] = json!(true);
    silent["released_at"] = json!(format_time(END - 60));
    silent["expires_at"] = json!(format_time(expiry));
    let _run = seed(&w, &[prior(&w), silent]);
    let asked = Cell::new(false);
    let time = |region: &str| {
        assert_eq!(region, REGION);
        asked.set(true);
        seen
    };
    let outcome = apply_hold(&w.host(&time), Caller::Command);
    assert!(asked.get());
    if seen == Some(END) {
        assert!(outcome.is_ok());
        assert_eq!(w.changes.get(), 2);
        assert_eq!(w.snapshots.borrow().len(), 1);
    } else {
        assert_eq!(w.calls.get(), 0);
    }
}

#[test]
fn a_silent_expiry_tied_with_an_explicit_release_still_needs_the_second_clock() {
    expiry_at(END, None);
    expiry_at(END, Some(END));
}

#[test]
fn an_expiry_one_second_before_the_last_release_still_needs_the_clock() {
    expiry_at(END - 1, None);
    expiry_at(END - 1, Some(END - 2));
    expiry_at(END - 1, Some(END));
}

#[test]
fn a_clock_one_second_short_of_expiry_cannot_authorize_a_tied_end() {
    expiry_at(END, Some(END - 1));
}

#[test]
fn a_clock_301_seconds_ahead_cannot_authorize_a_tied_end() {
    expiry_at(END, Some(NOW + 301));
}

#[test]
fn a_run_with_no_second_clock_keeps_the_disks_and_explains_why() {
    let w = World::linux();
    let mut row = prior(&w);
    row.as_object_mut().unwrap().remove("retain");
    row["silent"] = json!(true);
    row["released_at"] = json!(format_time(END - 1));
    row["expires_at"] = json!(END_TEXT);
    let _run = seed(&w, &[row, pending(&w, 2, END + 1)]);
    let outcome = before_run(&w.host(&|_| None), &Local::default()).unwrap();
    assert!(outcome.warning.is_some_and(|s| s.contains("clock")));
    let log = fs::read_to_string(w.folder.path().join("release.log")).unwrap();
    assert!(log.contains("held") && log.contains("clock"));
    assert_eq!(w.calls.get(), 0);
}

#[test]
fn a_new_lease_waits_neither_for_a_kept_snapshot_nor_for_a_stop_to_save_again() {
    for pending_save in [false, true] {
        let mut w = World::attached(LINUX_ARM64);
        w.volumes.get_mut().pop();
        if pending_save {
            w.step();
            assert!(w.snapshots.borrow()[0]["State"] == "pending");
        } else {
            w.machine = "running";
            w.transition = "";
        }
        let _run = seed(&w, &[prior(&w), pending(&w, 2, END + 1)]);
        let clock = Local::default();
        let changes = w.changes.get();
        let result = before_run(&w.host(&no_clock), &clock).unwrap();
        assert!(result.warning.is_none());
        assert_eq!(w.changes.get(), changes);
        assert_eq!(clock.now(), Duration::ZERO);
        w.machine = "running";
        w.new_lease(None);
        assert!(w.volumes.borrow()[0]["State"] == "in-use");
    }
}

#[test]
fn an_old_release_grants_no_authority_even_when_the_next_run_arrives() {
    for joined in [false, true] {
        let w = World::linux();
        let mut old = prior(&w);
        old.as_object_mut().unwrap().remove("disks_end");
        let mut rows = vec![old];
        if joined {
            rows.push(pending(&w, 2, END + 1));
        }
        let _run = seed(&w, &rows);
        apply_hold(&w.host(&no_clock), Caller::Command).unwrap();
        before_run(&w.host(&no_clock), &Local::default()).unwrap();
        assert_eq!(w.calls.get(), 0);
    }
}

#[test]
fn a_resize_pending_or_abandoned_by_silence_preserves_the_hold() {
    for abandoned in [false, true] {
        let w = World::linux();
        let mut old = prior(&w);
        old.as_object_mut().unwrap().remove("retain");
        let mut next = pending(&w, 2, END);
        next["continues"] = old["id"].clone();
        if abandoned {
            next["state"] = json!("released");
            next["released_at"] = json!(format_time(END + 1));
            next["silent"] = json!(true);
        }
        let _run = seed(&w, &[old, next, pending(&w, 3, END + 2)]);
        before_run(&w.host(&no_clock), &Local::default()).unwrap();
        assert_eq!(w.calls.get(), 0);
    }
}

// An accepted stop is not evidence that the host has stopped. Only the
// next inventory can give that evidence to the detach and delete calls.
struct Running<'a> {
    world: &'a World,
    stop_asked: Cell<bool>,
    stopped_seen: Cell<bool>,
}

impl Aws for Running<'_> {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        match call.operation {
            "stop-instances" => {
                assert!(call.args.contains(&INSTANCE));
                assert!(!self.stop_asked.replace(true));
                Ok(Value::Null)
            }
            "describe-instances" => {
                let mut response = self.world.call(call)?;
                if self.stop_asked.get() {
                    self.stopped_seen.set(true);
                } else {
                    let machine = &mut response["Reservations"][0]["Instances"][0];
                    machine["State"]["Name"] = json!("running");
                    machine["StateTransitionReason"] = json!("");
                }
                Ok(response)
            }
            _ => {
                if !call.operation.starts_with("describe-") {
                    assert!(self.stopped_seen.get());
                }
                self.world.call(call)
            }
        }
    }
}

#[test]
fn a_new_run_waits_for_a_confirmed_stop_before_discarding_an_attached_disk() {
    let w = World::attached(LINUX_ARM64);
    let _run = seed(&w, &[prior(&w), pending(&w, 2, END + 1)]);
    let aws = Running {
        world: &w,
        stop_asked: Cell::new(false),
        stopped_seen: Cell::new(false),
    };
    let host = Host {
        aws: &aws,
        ..w.host(&no_clock)
    };
    let clock = Local::default();
    let result = before_run(&host, &clock).unwrap();
    assert!(result.warning.is_none() && aws.stopped_seen.get());
    assert!(clock.now() > Duration::ZERO);
    assert_eq!(w.changes.get(), 2);
    let volumes = w.volumes.borrow();
    assert!(volumes[1]["State"] == "deleting");
    assert!(volumes[0]["State"] == "in-use");
    assert!(w.snapshots.borrow().is_empty());
}

#[test]
fn a_volume_made_after_an_end_survives_its_retry_with_a_fast_laptop_clock() {
    for stamp in [END - 1, END, END + 1] {
        let mut w = World::linux();
        let mut row = prior(&w);
        row.as_object_mut().unwrap().remove("retain");
        let mut next = pending(&w, 2, END + 5);
        next["disks"] = json!([{"name":CACHE,"gib":64}]);
        let _run = seed(&w, &[row, next]);
        // AWS reads ten seconds before the end when the laptop reads 51 after.
        let disk = &mut w.volumes.get_mut()[1];
        disk["CreateTime"] = json!("2025-12-31T23:59:50.000000+00:00");
        disk["Tags"]
            .as_array_mut()
            .unwrap()
            .push(json!({"Key":"agentspace-made-after","Value":format_time(stamp)}));
        apply_hold(&w.host(&no_clock), Caller::BeforeRun).unwrap();
        assert_eq!(w.volumes.borrow()[1]["State"] == "deleting", stamp < END);
        assert!(w.volumes.borrow()[0]["State"] == "deleting");
    }
}

#[test]
fn an_unreadable_generation_tag_holds_the_entire_host() {
    let mut w = World::linux();
    w.volumes.get_mut()[1]["Tags"]
        .as_array_mut()
        .unwrap()
        .push(json!({"Key":"agentspace-made-after","Value":"??"}));
    let _run = seed(&w, &[prior(&w)]);
    assert!(apply_hold(&w.host(&no_clock), Caller::Command).is_err());
    assert_eq!(w.changes.get(), 0);
}

#[test]
fn a_dry_run_names_the_pause_and_only_a_hold_refuses_the_command() {
    let mut w = World::linux();
    let _run = seed(&w, &[prior(&w)]);
    w.machine = "stopping";
    let target = w.host(&no_clock);
    let waited = apply_hold(&target, Caller::DryRun).unwrap();
    assert_eq!(
        dry_lines(&target, &waited.report, &waited.keep),
        [
            "Nothing would be deleted.",
            "Waiting: The host's machine is stopping."
        ]
    );
    w.machine = "running";
    let target = w.host(&no_clock);
    let Err(error) = apply_hold(&target, Caller::DryRun) else {
        panic!("A running machine did not hold the end");
    };
    assert_eq!(
        error.message,
        "Nothing was ended: Held: The host's machine is not stopped."
    );
    assert_eq!(w.changes.get(), 0);
    assert!(
        !host_dir_keyed(target.home, target.key)
            .join("disks-end.json")
            .exists()
    );
}
