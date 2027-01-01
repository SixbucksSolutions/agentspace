// The whole guard runs against a throwaway home and an in-memory fleet.
// The regional instance query can race a new lease onto the laptop.
use super::*;
use std::time::Instant;

const DAY: i64 = 86_400;
const DEVICE: &str = "/dev/sda1";
const ZONE: &str = "us-east-2b";

struct Machine {
    key: HostKey,
    id: String,
    volume: String,
    launch: i64,
    attached: Option<i64>,
    tags: Value,
    saved: Option<Value>,
    source: String,
    initialized: bool,
}

impl Machine {
    fn new(n: usize) -> Self {
        Self {
            key: HostKey::named("agentspace", "linux/arm64", format!("build-{n}")),
            id: format!("i-{n:017x}"),
            volume: format!("vol-{n:017x}"),
            launch: NOW - 30 * DAY,
            attached: Some(NOW - 31 * DAY),
            tags: json!([]),
            saved: None,
            source: String::new(),
            initialized: false,
        }
    }

    fn instance(&self) -> Value {
        let mappings: Vec<_> = self
            .attached
            .into_iter()
            .map(|at| {
                json!({"DeviceName":DEVICE, "Ebs":{"VolumeId":self.volume,
                "Status":"attached","DeleteOnTermination":true,"AttachTime":format_time(at)}})
            })
            .collect();
        json!({"InstanceId":self.id,"State":{"Name":"stopped"},"LaunchTime":format_time(self.launch),
            "RootDeviceName":DEVICE,"RootDeviceType":"ebs","BlockDeviceMappings":mappings,
            "Placement":{"AvailabilityZone":ZONE}})
    }

    fn disk(&self) -> Value {
        let links: Vec<_> = self
            .attached
            .into_iter()
            .map(|at| {
                json!({"VolumeId":self.volume,"Device":DEVICE,"InstanceId":self.id,
                "State":"attached","AttachTime":format_time(at)})
            })
            .collect();
        let state = if links.is_empty() {
            "available"
        } else {
            "in-use"
        };
        json!({"VolumeId":self.volume,"AvailabilityZone":ZONE,"SnapshotId":self.source,
            "Size":12,"State":state,"VolumeType":"gp3","Iops":3000,"Throughput":125,
            "Encrypted":true,"Attachments":links,"Tags":self.tags})
    }

    fn change(&mut self, call: &Call, now: i64) {
        match call.operation {
            "create-snapshot" => {
                assert!(self.attached.is_some() && self.saved.is_none());
                let spec: Value = serde_json::from_str(call.args[3]).unwrap();
                self.saved = Some(json!({"SnapshotId":self.volume.replace("vol-", "snap-"),
                    "VolumeId":self.volume,"VolumeSize":12,"Encrypted":true,
                    "StartTime":format_time(now),"Tags":spec[0]["Tags"],"State":"pending"}));
            }
            "create-tags" => self.tags = serde_json::from_str(call.args[3]).unwrap(),
            "detach-volume" => {
                assert!(self.saved.as_ref().unwrap()["State"] == "completed");
                assert!(self.attached.take().is_some());
            }
            "delete-volume" => {
                assert!(self.attached.is_none());
                assert!(self.saved.as_ref().unwrap()["VolumeId"] == self.volume);
                self.volume.clear();
            }
            "delete-snapshot" => {
                assert!(self.initialized && self.attached.is_some());
                assert!(self.saved.take().unwrap()["SnapshotId"] == self.source);
            }
            _ => panic!("Unexpected boot disk operation"),
        }
    }
}

struct Sleeping {
    w: World,
    machines: RefCell<Vec<Machine>>,
    now: Cell<i64>,
    during_read: RefCell<Option<Value>>,
    calls: Cell<usize>,
    changes: Cell<usize>,
}

impl Sleeping {
    fn new(count: usize) -> Self {
        let s = Self {
            w: World::new(),
            machines: RefCell::new((1..=count).map(Machine::new).collect()),
            now: Cell::new(NOW),
            during_read: RefCell::default(),
            calls: Cell::default(),
            changes: Cell::default(),
        };
        let hosts: Vec<_> = s
            .machines
            .borrow()
            .iter()
            .map(|m| {
                let mut r = record("agentspace", None, &m.key.stack_name(), &m.id);
                r["host"] = json!(m.key.host);
                if count == 35 {
                    // A provisioned fleet qualifies for the regional J15 inventory.
                    r["last_success_at"] = json!(format_time(m.launch + 60));
                }
                r
            })
            .collect();
        let mut lease = lease_on("linux/arm64", "released", Some(NOW + 3600));
        lease["created_at"] = json!(format_time(NOW - 3600));
        lease["released_at"] = json!(format_time(NOW));
        lease["host"] = json!("build-1");
        s.w.seed(&hosts, &[lease]);
        s
    }

    fn complete(&self) {
        for m in &mut *self.machines.borrow_mut() {
            let saved = m.saved.as_mut().expect("Snapshot missing");
            saved["State"] = json!("completed");
            saved["FullSnapshotSizeInBytes"] = json!(9_126_805_504_u64);
        }
    }

    fn pass(&self, now: i64) -> usize {
        self.pass_with(now, &FakeClock::default())
    }

    fn pass_with(&self, now: i64, clock: &dyn Clock) -> usize {
        self.now.set(now);
        self.calls.set(0);
        self.changes.set(0);
        let input = Input {
            ctx: &self.w.ctx,
            state_dir: &self.w.state_dir(),
            now,
        };
        let heads = Cell::new(0_usize);
        let start = Instant::now();
        let Ok(report) = execute_with_time(
            &input,
            &FakeSay::default(),
            self,
            &stand_in_pick,
            clock,
            &|_| {
                heads.set(heads.get() + 1);
                Some(now)
            },
        ) else {
            panic!("Guard failed before completing the pass")
        };
        let elapsed = start.elapsed().as_micros();
        assert_eq!(report.failed, 0);
        assert_eq!(report.hosts, self.machines.borrow().len());
        assert!(heads.get() <= 1);
        if report.hosts == 35 {
            println!(
                "Fleet of {} at +{} s, {} AWS calls, {} EC2 clock reads, {} changes, {elapsed} us",
                report.hosts,
                now - NOW,
                self.calls.get(),
                heads.get(),
                self.changes.get()
            );
        }
        self.calls.get()
    }

    fn add_lease(&self, new: &Value) {
        let state = self.w.state_dir();
        let _lock = agentspace_state::lock(&state).unwrap();
        let path = state.join("leases.json");
        let mut file: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        file["leases"].as_array_mut().unwrap().push(new.clone());
        std::fs::write(path, file.to_string()).unwrap();
    }
}

impl Aws for Sleeping {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        self.calls.set(self.calls.get() + 1);
        let mut fleet = self.machines.borrow_mut();
        let args = call.args;
        match call.operation {
            "describe-instances" => {
                if args[0] == "--filters"
                    && let Some(lease) = self.during_read.take()
                {
                    self.add_lease(&lease);
                }
                let rows: Vec<_> = fleet
                    .iter()
                    .rev()
                    .filter(|m| args[1].contains(&m.id))
                    .map(Machine::instance)
                    .collect();
                Ok(json!({"Reservations":[{"Instances":rows}]}))
            }
            "describe-stacks" => {
                let m = fleet
                    .iter()
                    .find(|m| m.key.stack_name() == args[1])
                    .unwrap();
                Ok(
                    json!({"Stacks":[{"StackName":args[1],"StackStatus":"CREATE_COMPLETE",
                    "Outputs":[{"OutputKey":"InstanceId","OutputValue":m.id}]}]}),
                )
            }
            "describe-snapshots" => {
                assert!(args[0] == "--owner-ids" && args[1] == "self");
                let filter = args
                    .iter()
                    .find_map(|a| a.strip_prefix("Name=tag:agentspace-boot,Values="));
                let rows: Vec<_> = fleet
                    .iter()
                    .filter(|m| filter.is_none_or(|name| name == m.key.host_name()))
                    .filter_map(|m| m.saved.as_ref())
                    .collect();
                Ok(json!({"Snapshots":rows}))
            }
            "describe-volumes" => {
                let rows: Vec<_> = fleet
                    .iter()
                    .filter(|m| {
                        !m.volume.is_empty()
                            && args.iter().any(|a| {
                                a.strip_prefix("Name=volume-id,Values=") == Some(m.volume.as_str())
                                    || a.strip_prefix("Name=snapshot-id,Values=")
                                        == Some(m.source.as_str())
                            })
                    })
                    .map(Machine::disk)
                    .collect();
                Ok(json!({"Volumes":rows}))
            }
            "describe-volume-status" => {
                let m = fleet.iter().find(|m| m.volume == args[1]).unwrap();
                let (status, progress) = if m.initialized {
                    ("completed", 100)
                } else {
                    ("initializing", 42)
                };
                Ok(
                    json!({"VolumeStatuses":[{"VolumeId":m.volume,"VolumeStatus":{"Status":"ok",
                    "Details":[{"Name":"initialization-state","Status":status}]},
                    "InitializationStatusDetails":{"Progress":progress}}]}),
                )
            }
            _ => {
                let target = fleet
                    .iter_mut()
                    .find(|m| {
                        m.volume == args[1]
                            || m.saved.as_ref().is_some_and(|v| v["SnapshotId"] == args[1])
                    })
                    .expect("Unknown target");
                assert!(run_is_running_keyed(&self.w.ctx.home, &target.key).unwrap());
                assert!(agentspace_state::lock(&self.w.state_dir()).is_ok());
                self.changes.set(self.changes.get() + 1);
                target.change(call, self.now.get());
                Ok(Value::Null)
            }
        }
    }
}

fn through_away(count: usize) -> Sleeping {
    let s = Sleeping::new(count);
    // A machine launched a month ago has only just stopped.
    let regional = if count == 35 { 2 } else { 1 };
    assert_eq!(s.pass(NOW), regional);
    assert_eq!(s.pass(NOW + DAY - 60), regional);
    assert!(s.machines.borrow().iter().all(|m| m.saved.is_none()));
    let due = NOW + DAY;
    s.pass(due);
    assert_eq!(s.changes.get(), count);
    assert!(s.machines.borrow().iter().all(|m| m.attached.is_some()));
    s.pass(due + 300);
    assert_eq!(s.changes.get(), 0);
    s.complete();
    s.pass(due + 600);
    assert!(
        s.machines
            .borrow()
            .iter()
            .all(|m| m.attached.is_none() && !m.volume.is_empty())
    );
    s.pass(due + 900);
    assert!(
        s.machines
            .borrow()
            .iter()
            .all(|m| m.volume.is_empty() && m.saved.is_some())
    );
    assert_eq!(s.pass(due + 1200), 1);
    s
}

#[test]
fn a_day_starts_at_the_first_stopped_pass() {
    let s = through_away(1);
    let log = std::fs::read_to_string(s.w.state_dir().join("release.log")).unwrap();
    for step in ["saving", "detached", "away"] {
        assert_eq!(log.matches(&format!(" boot-disk {step} gib=12")).count(), 1);
    }
    let attention =
        std::fs::read_to_string(s.w.state_dir().join("attention.log")).unwrap_or_default();
    assert!(!attention.contains(" boot-disk "));
}

#[test]
fn a_sleeping_fleet() {
    through_away(35);
}

#[test]
fn a_lease_arriving_after_selection_blocks_each_step() {
    for step in 0..3 {
        for pending in [true, false] {
            let s = Sleeping::new(1);
            s.pass(NOW);
            if step > 0 {
                s.pass(NOW + DAY);
                s.complete();
            }
            if step > 1 {
                s.pass(NOW + DAY + 300);
                assert!(s.machines.borrow()[0].attached.is_none());
            }
            let at = NOW + DAY + step * 300;
            let mut lease = if pending {
                lease_on("linux/arm64", "pending", None)
            } else {
                lease_on("linux/arm64", "ready", Some(at + 600))
            };
            lease["created_at"] = json!(format_time(at));
            lease["host"] = json!("build-1");
            s.during_read.replace(Some(lease));
            s.pass(at);
            assert!(s.during_read.borrow().is_none());
            assert_eq!(s.changes.get(), 0, "A new lease was missed at step {step}");
            // Now the first read also sees the lease.
            s.pass(at + 300);
            assert_eq!(s.changes.get(), 0);
        }
    }
}

#[test]
fn a_new_data_end_and_a_busy_run_both_prevent_a_save() {
    let s = Sleeping::new(1);
    s.pass(NOW);
    let key = s.machines.borrow()[0].key.clone();
    let lock = agentspace_hosts::try_run_lock_keyed(&s.w.ctx.home, &key)
        .unwrap()
        .unwrap();
    s.pass(NOW + DAY);
    assert_eq!(s.changes.get(), 0);
    drop(lock);
    // A fresh data disk hold was released after the initial lease read.
    let at = NOW + DAY + 300;
    let mut due = disk_lease(Some(at), at + 1800);
    due["created_at"] = json!(format_time(at - 60));
    due["host"] = json!(key.host);
    s.during_read.replace(Some(due));
    s.pass(at);
    assert!(s.during_read.borrow().is_none());
    assert_eq!(s.changes.get(), 0);
}

#[test]
fn the_restored_root_needs_a_later_success_and_full_initialization() {
    let s = through_away(1);
    let start = NOW + DAY + 1800;
    let key = {
        let mut fleet = s.machines.borrow_mut();
        let m = &mut fleet[0];
        m.source = m.saved.as_ref().unwrap()["SnapshotId"]
            .as_str()
            .unwrap()
            .into();
        m.volume = format!("vol-{:017x}", 101);
        m.attached = Some(start - 10);
        m.launch = start;
        m.key.clone()
    };
    let success = |t| {
        agentspace_hosts::set_last_success_at_keyed(&s.w.ctx.home, &key, &format_time(t)).unwrap()
    };
    success(start - 20);
    s.pass(start + 300);
    assert!(s.machines.borrow()[0].saved.is_some());
    success(start + 60);
    s.pass(start + 600);
    assert!(s.machines.borrow()[0].saved.is_some());
    s.machines.borrow_mut()[0].initialized = true;
    s.pass(start + 900);
    assert!(s.machines.borrow()[0].saved.is_none());
    assert_eq!(s.changes.get(), 1);
    let log = std::fs::read_to_string(s.w.state_dir().join("release.log")).unwrap();
    assert_eq!(log.matches(" boot-disk cleaned gib=12").count(), 1);
}

/// One slow step costs the whole budget, without making a test wait.
struct SlowStep<'a>(&'a Cell<usize>);

impl Clock for SlowStep<'_> {
    fn now(&self) -> Duration {
        Duration::from_secs(if self.0.get() == 0 { 0 } else { 181 })
    }

    fn utc_now(&self) -> std::time::SystemTime {
        panic!("The guard was given the time of its pass")
    }

    fn sleep(&self, _: Duration) {
        panic!("The guard need not sleep for a stopped host")
    }
}

#[test]
fn a_slow_step_yields_the_next_pass_to_the_next_host() {
    let s = Sleeping::new(2);
    s.pass(NOW);
    s.pass_with(NOW + DAY, &SlowStep(&s.changes));
    {
        let mut fleet = s.machines.borrow_mut();
        assert!(fleet[0].saved.is_some() && fleet[1].saved.is_none());
        let first = fleet[0].saved.as_mut().unwrap();
        first["State"] = json!("completed");
        first["FullSnapshotSizeInBytes"] = json!(9_126_805_504_u64);
    }
    // Both hosts have a step to do. Starting over would detach the first
    // disk and leave the second host waiting for another pass.
    s.pass_with(NOW + DAY + 300, &SlowStep(&s.changes));
    let fleet = s.machines.borrow();
    assert!(fleet[0].attached.is_some() && fleet[1].saved.is_some());
}

#[test]
fn a_new_launch_or_an_attempt_alone_starts_a_new_day() {
    for attempt_only in [true, false] {
        let s = Sleeping::new(1);
        s.pass(NOW);
        if attempt_only {
            let path = s.w.state_dir().join("hosts.json");
            let mut registry: Value =
                serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            registry["hosts"][0]["last_attempt_at"] = json!(format_time(NOW + 60));
            std::fs::write(path, registry.to_string()).unwrap();
        } else {
            s.machines.borrow_mut()[0].launch = NOW + 60;
        }
        let next_observation = NOW + DAY + 300;
        assert_eq!(s.pass(next_observation), 1);
        assert_eq!(s.pass(next_observation + DAY - 1), 1);
        assert!(s.machines.borrow()[0].saved.is_none());
        s.pass(next_observation + DAY);
        assert!(s.machines.borrow()[0].saved.is_some());
    }
}

#[test]
fn uncertain_root_during_save_is_reported() {
    struct Partial(Sleeping);
    impl Aws for Partial {
        fn call(&self, call: &Call) -> Result<Value, AwsError> {
            let mut value = self.0.call(call)?;
            if call.operation == "describe-instances" {
                value["Reservations"][0]["Instances"][0]["RootDeviceName"] = Value::Null;
            }
            Ok(value)
        }
    }
    let s = Sleeping::new(1);
    s.pass(NOW);
    s.pass(NOW + DAY);
    s.complete();
    s.changes.set(0);
    let aws = Partial(s);
    for offset in [300, 3900, 4200] {
        let input = Input {
            ctx: &aws.0.w.ctx,
            state_dir: &aws.0.w.state_dir(),
            now: NOW + DAY + offset,
        };
        let _ = execute_with_time(
            &input,
            &FakeSay::default(),
            &aws,
            &stand_in_pick,
            &FakeClock::default(),
            &|_| Some(input.now),
        );
    }
    assert_eq!(aws.0.changes.get(), 0);
    let text =
        std::fs::read_to_string(aws.0.w.state_dir().join("attention.log")).unwrap_or_default();
    assert!(
        text.contains(" boot-disk begun "),
        "Stalled save received no notice"
    );
}
