//! D268, checked through ordinary AWS answers and files in a throwaway home.
//! Generation stands for the contents of a disk. EC2 copies it exactly.
//! This does not model disk I/O, real initialization times or a machine boot.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::PathBuf;

use agentspace_hosts::{HostKey, LINUX_ARM64, RunLock, host_dir_keyed, try_run_lock_keyed};
use agentspace_operator_api::{Aws, AwsError, Call, Failure, Output};
use agentspace_state::format_time;
use serde_json::{Value, json};

use super::{Back, Host, Step, bring_back, put_away, read};
use crate::disks::ec2_stand_in::{INSTANCE, OTHER, PROJECT, REGION, SECOND, VOLUME, ZONE};

mod ec2;
mod lag;

const DAY: i64 = 86_400;
const NOW: i64 = 1_767_225_600;
const NAME: &str = "build-tools";
const BOOT: &str = "agentspace-boot";
const MACHINE: &str = "agentspace-boot-machine";
const LAUNCH: &str = "agentspace-boot-launch";

type Clock = Box<dyn Fn(&str) -> Option<i64>>;

pub(super) struct World {
    // Drop the file handle before the throwaway home on Windows.
    _lock: RunLock,
    home: tempfile::TempDir,
    key: HostKey,
    stack: String,
    stack_state: &'static str,
    stack_machine: &'static str,
    pub(super) now: i64,
    clock: Clock,
    pub(super) machine: String,
    pub(super) launch: String,
    device: &'static str,
    pub(super) generation: u64,
    pub(super) volumes: RefCell<Vec<Value>>,
    pub(super) snapshots: RefCell<Vec<Value>>,
    lag: RefCell<lag::Lag>,
    next_id: Cell<u64>,
    pub(super) changes: Cell<usize>,
    pub(super) calls: RefCell<Vec<String>>,
    pub(super) interrupt: Cell<Option<(usize, bool)>>,
    fail: Option<&'static str>,
    truncated: Option<&'static str>,
    keep_old: bool,
    after_detach: Cell<Option<&'static str>>,
    change_on_detach: Option<&'static str>,
    ignore_modify: bool,
    initialized: bool,
    refuse_rate: bool,
    replay: Option<String>,
    requests: RefCell<Vec<(Option<u64>, String)>>,
}

fn attach(volume: &mut Value, device: &str, now: i64, delete: bool) {
    volume["State"] = json!("in-use");
    volume["Attachments"] = json!([{
        "VolumeId":volume["VolumeId"], "Device":device, "InstanceId":INSTANCE,
        "State":"attached", "AttachTime":format_time(now), "DeleteOnTermination":delete
    }]);
}

fn root_volume(id: &str, gib: i64, generation: u64, now: i64) -> Value {
    json!({
        "VolumeId":id, "State":"available", "Size":gib, "SnapshotId":"",
        "AvailabilityZone":ZONE, "VolumeType":"gp3", "Iops":3000, "Throughput":125,
        "Attachments":[], "Encrypted":true, "CreateTime":format_time(now),
        "Tags":[], "Generation":generation
    })
}

fn has_tag(row: &Value, key: &str, value: &str) -> bool {
    row["Tags"]
        .as_array()
        .unwrap()
        .iter()
        .any(|tag| tag["Key"] == key && tag["Value"] == value)
}

fn at_root(v: &Value, device: &str) -> bool {
    v["Attachments"][0]["Device"] == device && v["Attachments"][0]["InstanceId"] == INSTANCE
}

impl World {
    pub(super) fn linux() -> Self {
        Self::new(LINUX_ARM64)
    }

    fn new(platform: &str) -> Self {
        let home = tempfile::tempdir().unwrap();
        let key = HostKey::named(PROJECT, platform, NAME);
        let lock = try_run_lock_keyed(home.path(), &key).unwrap().unwrap();
        let mut w = Self {
            _lock: lock,
            home,
            stack: key.stack_name(),
            key,
            stack_state: "CREATE_COMPLETE",
            stack_machine: INSTANCE,
            now: NOW,
            clock: Box::new(|_| Some(NOW)),
            machine: String::new(),
            launch: String::new(),
            device: if platform == "windows/amd64" {
                "/dev/sda1"
            } else {
                "/dev/xvda"
            },
            generation: 0,
            volumes: RefCell::default(),
            snapshots: RefCell::default(),
            lag: RefCell::default(),
            next_id: Cell::new(0),
            changes: Cell::new(0),
            calls: RefCell::default(),
            interrupt: Cell::default(),
            fail: None,
            truncated: None,
            keep_old: false,
            after_detach: Cell::default(),
            change_on_detach: None,
            ignore_modify: false,
            initialized: true,
            refuse_rate: false,
            replay: None,
            requests: RefCell::default(),
        };
        w.reset();
        w.leases(&[]);
        w
    }

    // The sequence search reuses the same home and resets only the simulated EC2.
    pub(super) fn reset(&mut self) {
        self.machine = "stopped".into();
        self.launch = format_time(NOW - DAY);
        self.now = NOW;
        self.advance(0);
        self.generation = 1;
        *self.lag.get_mut() = lag::Lag::default();
        self.next_id.set(100);
        self.changes.set(0);
        self.interrupt.set(None);
        self.calls.get_mut().clear();
        self.requests.get_mut().clear();
        self.snapshots.get_mut().clear();
        let gib = if self.key.platform == "windows/amd64" {
            100
        } else {
            12
        };
        let mut disk = root_volume(VOLUME, gib, self.generation, NOW - 2 * DAY);
        attach(&mut disk, self.device, NOW - 2 * DAY, true);
        *self.volumes.get_mut() = vec![disk];
    }

    fn leases(&self, rows: &[Value]) {
        let dir = self.home.path();
        let _guard = agentspace_state::lock(dir).unwrap();
        let data = json!({"version":0,"leases":rows}).to_string();
        assert!(agentspace_state::parse(data.as_bytes()).is_ok());
        fs::write(dir.join("leases.json"), data).unwrap();
    }

    fn report(&self) -> PathBuf {
        host_dir_keyed(self.home.path(), &self.key).join("boot-disk.json")
    }

    pub(super) fn host(&self) -> Host<'_> {
        Host {
            aws: self,
            key: &self.key,
            region: REGION,
            stack: &self.stack,
            instance: INSTANCE,
            home: self.home.path(),
            state_dir: self.home.path(),
            now: self.now,
            aws_time: &self.clock,
        }
    }

    pub(super) fn put(&self, by_hand: bool) -> Step {
        put_away(&self.host(), by_hand)
    }

    pub(super) fn back(&self) -> Result<Back, Failure> {
        bring_back(&self.host())
    }

    pub(super) fn advance(&mut self, seconds: i64) {
        self.now += seconds;
        if seconds >= 5 {
            self.lag.get_mut().settle();
        }
        let at = self.now;
        self.clock = Box::new(move |region| {
            assert_eq!(region, REGION);
            Some(at)
        });
    }

    pub(super) fn root(&self) -> Option<Value> {
        self.volumes
            .borrow()
            .iter()
            .find(|v| at_root(v, self.device))
            .cloned()
    }

    fn change_root(&mut self, change: impl FnOnce(&mut Value, i64)) {
        self.advance(5);
        if let Some(v) = self
            .volumes
            .get_mut()
            .iter_mut()
            .find(|v| at_root(v, self.device))
        {
            assert!(
                v["Generation"] == self.generation,
                "The machine got an older disk"
            );
            self.generation += 1;
            v["Generation"] = json!(self.generation);
            change(v, self.now);
        }
    }

    pub(super) fn relaunch(&mut self) {
        if self.root().is_some() {
            self.change_root(|_, _| {});
            self.launch = format_time(self.now);
            self.advance(5);
        }
    }

    pub(super) fn grow(&mut self) {
        self.change_root(|v, _| v["Size"] = json!(v["Size"].as_i64().unwrap() + 1));
    }

    pub(super) fn repair(&mut self) {
        let device = self.device;
        let id = self.fresh("vol");
        self.change_root(|v, now| {
            *v = root_volume(
                &id,
                v["Size"].as_i64().unwrap(),
                v["Generation"].as_u64().unwrap(),
                now,
            );
            attach(v, device, now, true);
        });
        self.advance(5);
    }

    pub(super) fn complete(&self) {
        for row in self.snapshots.borrow_mut().iter_mut() {
            if row["State"] == "pending" {
                row["State"] = json!("completed");
                row["FullSnapshotSizeInBytes"] = json!(if row["VolumeSize"] == 100 {
                    33_178_622_361_u64
                } else {
                    9_126_805_504_u64
                });
            }
        }
    }

    fn fresh(&self, prefix: &str) -> String {
        let n = self.next_id.get();
        self.next_id.set(n + 1);
        format!("{prefix}-{n:017x}")
    }
}

mod away;
mod back;
mod cuts;

impl World {
    fn save(&self) {
        for _ in 0..4 {
            let step = self.put(true);
            if self
                .snapshots
                .borrow()
                .iter()
                .any(|s| s["State"] == "pending")
            {
                assert!(matches!(step, Step::Saving));
                assert!(self.root().is_some());
                self.complete();
                return;
            }
        }
        panic!("No snapshot was requested");
    }

    fn detach(&self) {
        self.save();
        for _ in 0..6 {
            let step = self.put(true);
            if self.root().is_none() {
                assert!(matches!(step, Step::Detaching));
                assert_eq!(self.volumes.borrow().len(), 1);
                return;
            }
        }
        panic!("The disk was never detached");
    }

    fn away(&self) -> Step {
        for _ in 0..10 {
            let step = self.put(true);
            if matches!(step, Step::Away { .. }) {
                assert!(self.volumes.borrow().is_empty());
                assert_eq!(self.snapshots.borrow().len(), 1);
                return step;
            }
            self.complete();
        }
        panic!("The disk never went away");
    }

    fn check_tags(&self, row: &Value) {
        assert!(has_tag(row, BOOT, &self.key.host_name()));
        assert!(has_tag(row, MACHINE, INSTANCE));
        let suffix = if row.get("VolumeSize").is_some() {
            " (away)"
        } else {
            ""
        };
        assert!(has_tag(
            row,
            "Name",
            &format!("{}-boot{suffix}", self.key.host_name())
        ));
        assert!(
            row["Tags"].as_array().unwrap().iter().all(|tag| {
                tag["Key"] != "agentspace-project" && tag["Key"] != "agentspace-kept"
            })
        );
    }

    fn count(&self, op: &str) -> usize {
        self.calls
            .borrow()
            .iter()
            .filter(|name| name.as_str() == op)
            .count()
    }

    fn protected(&self) {
        let before = self.changes.get();
        let step = self.put(true);
        assert!(matches!(
            step,
            Step::Held(_) | Step::Waiting(_) | Step::Nothing(_)
        ));
        assert_eq!(self.changes.get(), before);
    }

    fn ready(&self) {
        let disk = self.root().expect("No boot disk");
        assert!(disk["Generation"] == self.generation);
        assert!(disk["Attachments"][0]["DeleteOnTermination"] == true);
        assert!(disk["VolumeType"] == "gp3" && disk["Encrypted"] == true);
        assert!(disk["Iops"] == 3000 && disk["Throughput"] == 125);
    }
}

fn retag(row: &mut Value, key: &str, value: &str) {
    let tag = row["Tags"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|t| t["Key"] == key)
        .expect("Tag absent");
    tag["Value"] = json!(value);
}

#[test]
fn a_round_trip_uses_the_machine_device_and_the_trial_sizes() {
    for (platform, gib, used) in [
        (LINUX_ARM64, 12, 8.5),
        ("linux/amd64", 12, 8.5),
        ("windows/amd64", 100, 30.9),
    ] {
        let w = World::new(platform);
        assert!(matches!(read(&w.host()), super::State::Present));
        assert_eq!(w.back().unwrap(), Back::WasThere);
        assert_eq!(w.changes.get(), 0);
        w.detach();
        let source = w.volumes.borrow()[0].clone();
        w.check_tags(&source);
        let snapshot = w.snapshots.borrow()[0].clone();
        assert!(snapshot["VolumeId"] == source["VolumeId"]);
        w.check_tags(&snapshot);
        assert!(has_tag(&snapshot, LAUNCH, &w.launch));
        let Step::Away {
            gib: actual,
            of,
            since,
        } = w.away()
        else {
            unreachable!()
        };
        assert_eq!(of, gib);
        assert!((actual - used).abs() < 0.01);
        assert_eq!(since, NOW);
        let before = w.changes.get();
        assert!(matches!(read(&w.host()),super::State::Away{of:n,..} if n==gib));
        assert_eq!(w.changes.get(), before);
        assert_eq!(w.back().unwrap(), Back::Restored { gib });
        w.ready();
        let root = w.root().unwrap();
        w.check_tags(&root);
        assert!(root["SnapshotId"] == snapshot["SnapshotId"]);
        assert!(root["Size"] == gib);
        assert_eq!(w.requests.borrow().len(), 1);
        assert_eq!(w.requests.borrow()[0].0, Some(300));
        assert_eq!(w.snapshots.borrow().len(), 1);
        assert_eq!(w.back().unwrap(), Back::WasThere);
        assert!(matches!(w.put(true), Step::Nothing(_)));
        assert_eq!(w.count("create-volume"), 1);
    }
}
