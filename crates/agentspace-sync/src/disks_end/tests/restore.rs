//! At the next lease only the stand-in changes. The host's own script is
//! never executed here, so these checks do not prove a successful mount.

use std::time::{Duration, SystemTime};

use agentspace_box::Clock;
use agentspace_operator_api::{CallerLine, DiskStep, Failure, Remote, Say};

use super::*;
use crate::disks::{Asked, HostDisks};
use crate::disks_end::bring_back;

#[path = "arrivals.rs"]
mod arrivals;

#[derive(Default)]
struct Local {
    elapsed: Cell<Duration>,
    commands: RefCell<Vec<String>>,
}

impl Clock for Local {
    fn now(&self) -> Duration {
        self.elapsed.get()
    }
    fn utc_now(&self) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(NOW as u64) + self.now()
    }
    fn sleep(&self, delay: Duration) {
        self.elapsed.set(self.now() + delay);
    }
}

impl Remote for Local {
    fn ssh(&self, _: &[&str], command: Option<&str>) -> Result<i32, Failure> {
        self.commands.borrow_mut().push(command.unwrap().to_owned());
        Ok(0)
    }
    fn scp(&self, _: &[&str]) -> Result<i32, Failure> {
        panic!("No file copy is part of a return")
    }
}

impl Say for Local {
    fn mode(&self) -> agentspace_operator_api::Mode {
        agentspace_operator_api::Mode::Person
    }
    fn progress(&self, _: &str, _: Option<CallerLine>) {}
    fn warning(&self, _: &str) {}
    fn detail(&self, _: &str) {}
}

impl World {
    pub(in crate::disks_end::tests) fn restore_volume(&self, call: &Call) -> Value {
        assert_eq!(arg(call, "--availability-zone"), ZONE);
        assert_eq!(arg(call, "--volume-type"), "gp3");
        assert_eq!(arg(call, "--iops"), "3000");
        assert_eq!(arg(call, "--throughput"), "125");
        assert_eq!(arg(call, "--volume-initialization-rate"), "300");
        let snapshot = arg(call, "--snapshot-id");
        let snapshots = self.snapshots.borrow();
        assert!(snapshots.iter().any(|s| s["State"] == "completed"
            && s["SnapshotId"] == snapshot
            && s["VolumeId"] == VOLUME));
        let mut volumes = self.volumes.borrow_mut();
        assert!(
            volumes.iter().all(|v| v["State"] == "deleting"),
            "Recreated an existing volume"
        );
        let id = format!("vol-{:017x}", 77);
        let mut row = volume(&self.key.platform, &id, self.kept_name());
        row["Tags"] = json!(tags(call, "volume"));
        row["Size"] = json!(arg(call, "--size").parse::<i64>().unwrap());
        row["CreateTime"] = json!("2026-01-01T00:05:00Z");
        row["SnapshotId"] = json!(snapshot);
        let name = if self.key.is_linux_arm64() {
            "agentspace-name"
        } else {
            "agentspace-letter"
        };
        for (key, value) in [
            ("agentspace-project", PROJECT),
            ("agentspace-platform", self.key.platform.as_str()),
            ("agentspace-host", BUILD),
            (name, self.kept_name()),
        ] {
            assert!(has(&row, key, value), "Restored volume missing {key}");
        }
        volumes.push(row.clone());
        row
    }

    fn new_lease(&self, gib: Option<i32>) {
        let local = Local::default();
        let disks = HostDisks {
            after_end: None,
            aws: self,
            region: REGION,
            say: &local,
            warned: &Cell::new(false),
            clock: &local,
            remote: &local,
            seam: agentspace_platforms::for_platform(&self.key.platform).unwrap(),
            key: &self.key,
            alias: "stand-in",
            sign: &|| Ok(()),
        };
        let mut instance = disks
            .instance(INSTANCE)
            .unwrap_or_else(|_| panic!("Missing test instance"));
        let ask = gib.map(|gib| Asked {
            name: self.kept_name(),
            gib,
        });
        let found = bring_back(&disks, &mut instance, ask.as_slice())
            .unwrap_or_else(|_| panic!("Failed return"));
        let disk = found
            .iter()
            .find(|d| d.name == self.kept_name())
            .expect("Returned disk missing");
        assert_eq!(disk.gib, i64::from(gib.unwrap_or(64)));
        if disk.id != VOLUME {
            assert!(
                disk.attachment
                    .as_ref()
                    .is_some_and(|a| a.instance == INSTANCE && a.state == "attached")
            );
            let script = disks
                .seam
                .disk_script(DiskStep::Restore {
                    volume: &disk.id,
                    name: &disk.name,
                    gib: disk.gib,
                })
                .unwrap_or_else(|_| panic!("Missing restore script"));
            let command = disks
                .seam
                .remote_command(&script)
                .unwrap_or_else(|_| panic!("Missing restore command"));
            assert!(
                local.commands.borrow().contains(&command),
                "A restored disk needs the non-formatting mount step"
            );
        }
        self.whole();
    }

    fn ready_for_return(platform: &str) -> Self {
        let mut w = Self::attached(platform);
        w.finish();
        w.machine = "running";
        w.calls.set(0);
        w
    }
}

#[test]
fn every_cut_of_a_return_preserves_the_snapshot_and_reuses_the_new_volume() {
    for (platform, size) in [(LINUX_ARM64, Some(128)), ("windows/amd64", None)] {
        let control = World::ready_for_return(platform);
        control.new_lease(size);
        let calls = control.calls.get();
        assert!(calls > 3);
        for n in 1..=calls {
            for after in [false, true] {
                let w = World::ready_for_return(platform);
                w.interrupt.set(Some((n, after)));
                interrupt(|| w.new_lease(size));
                w.whole();
                w.new_lease(size);
                assert_eq!(w.volumes.borrow().len(), 3);
                assert_eq!(w.snapshots.borrow().len(), 1);
            }
        }
    }
}

#[test]
fn a_lease_during_a_pending_save_takes_the_original_volume() {
    let mut w = World::attached(LINUX_ARM64);
    w.step();
    assert!(w.snapshots.borrow().iter().any(|s| s["State"] == "pending"));
    w.machine = "running";
    w.new_lease(None);
    assert!(w.volumes.borrow()[0]["State"] == "in-use");
    assert_eq!(w.volumes.borrow().len(), 2);
}

#[test]
fn prior_return_survives_a_late_visible_duplicate() {
    let mut w = World::ready_for_return(LINUX_ARM64);
    w.new_lease(None);
    let mut duplicate = w.snapshots.get_mut()[0].clone();
    duplicate["SnapshotId"] = json!(format!("snap-{:017x}", 18));
    duplicate["StartTime"] = json!("2026-01-01T00:01:02Z");
    w.snapshots.get_mut().push(duplicate);
    w.new_lease(None);
}
