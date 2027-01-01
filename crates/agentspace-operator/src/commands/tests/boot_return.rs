//! D268 J10 to J12 (#0759). The machine starts with no root mapping. Each
//! command sees the changes its own AWS calls made, including the read-back
//! of DeleteOnTermination. No case needs a process, credentials or a network.

use super::*;
use agentspace_hosts::{host_log_path_keyed, read_run_note, run_is_running_keyed};
use agentspace_state::format_time;
use agentspace_sync::Seams;
use std::cell::{Cell, RefCell};
use std::fs;

const NAME: &str = "orchard.build";
const LAUNCH: &str = "2026-01-02T01:00:00Z";
const ATTACHED: &str = "2026-01-03T02:00:00Z";
const DEVICE: &str = "/dev/sda1";
const TYPE: &str = "c9g.xlarge";
const AFTER_START: &str = "Test stops at the first Session Manager probe";
const BEFORE_SIGNING: &str = "Test stops before signing";

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Disk {
    #[default]
    Away,
    Available,
    Attached,
    Set,
    Verified,
}

struct Machine {
    home: TempHome,
    key: HostKey,
    disk: Cell<Disk>,
    events: RefCell<Vec<&'static str>>,
    stack: Cell<&'static str>,
    saved: Cell<bool>,
    initial: &'static str,
    reads: Cell<u32>,
    unavailable: Cell<bool>,
    vanish: bool,
    probe: Cell<bool>,
}

impl Machine {
    fn new() -> Self {
        let key = HostKey::named("orchard", "linux/arm64", "build");
        let mut build = Record::new(&key, HostState::Ready);
        build.instance_id = Some(ID.into());
        build.instance_type = Some(TYPE.into());
        // Same project and platform. Asking for the project's default host
        // instead of this named host would pick the first record.
        let hosts = Hosts {
            hosts: vec![record("orchard", HostState::Ready, Some(OTHER_ID)), build],
        };
        let home = home_with_registry("boot-return", &hosts);
        let world = Self {
            home,
            key,
            disk: Cell::default(),
            events: RefCell::default(),
            stack: Cell::new("UPDATE_COMPLETE"),
            saved: Cell::new(true),
            initial: "stopped",
            reads: Cell::new(0),
            unavailable: Cell::new(false),
            vanish: false,
            probe: Cell::new(false),
        };
        world.leases(false);
        world
    }

    fn leases(&self, previous: bool) {
        let now = agentspace_state::now();
        let lease = |n: u32, at| {
            json!({
                "id":format!("{n:08}-0000-4000-8000-{n:012}"),
                "project":self.key.project, "host":self.key.host, "platform":self.key.platform,
                "profile":"agent-linux", "driver":"ec2", "state":"pending", "size":"m",
                "ttl_seconds":3600, "created_at":format_time(at), "disks_end":true
            })
        };
        let mut rows = Vec::new();
        if previous {
            // Explicitly released while still live. No second clock is needed.
            let mut old = lease(1, now - 180);
            old["state"] = json!("released");
            old["released_at"] = json!(format_time(now - 60));
            old["expires_at"] = json!(format_time(now + 3420));
            rows.push(old);
        }
        rows.push(lease(2, now - 10));
        let path = self.home.ctx().home.join(".agentspace");
        let text = json!({"version":0, "leases":rows}).to_string();
        let parsed = agentspace_state::parse(text.as_bytes()).unwrap();
        assert!(!agentspace_state::end_needs_clock(
            &parsed.leases,
            &self.key,
            now
        ));
        fs::write(path.join("leases.json"), text).unwrap();
    }

    fn still_pending(&self) {
        let home = self.home.ctx().home;
        let rows = agentspace_state::read(&home.join(".agentspace")).unwrap();
        assert!(rows.leases.len() == 1 && rows.leases[0].state == "pending");
        assert!(read_run_note(&home, &self.key).is_some_and(|n| n.cause.word() == "boot-disk"));
    }

    fn log(&self) -> String {
        fs::read_to_string(host_log_path_keyed(&self.home.ctx().home, &self.key)).unwrap()
    }

    fn record(&self, event: &'static str) {
        self.events.borrow_mut().push(event);
    }

    fn saw(&self, event: &str) -> bool {
        self.events.borrow().contains(&event)
    }

    fn locked(&self) {
        assert!(run_is_running_keyed(&self.home.ctx().home, &self.key).unwrap());
    }

    fn command(&self, command: Command) -> Result<(), Failure> {
        assert!(
            std::env::var_os("AGENTSPACE_STATE_DIR").is_none_or(|dir| dir.is_empty()),
            "A state override could send the release log outside the throwaway home"
        );
        let ctx = self.home.ctx();
        let say = FakeSay::new(false);
        let remote = FakeRemote::new(1);
        let clock = FakeClock::new();
        let ca = CaEnv::default();
        let parts = Parts {
            ctx: &ctx,
            say: &say,
            report: &say,
            aws: self,
            reach: &FakeReach::default(),
            remote: &remote,
            clock: &clock,
            ca_env: &ca,
        };
        if matches!(command, Command::Up | Command::Grow) {
            let result = done(dispatch(&host_request(command, NAME), &parts));
            assert!(remote.calls.borrow().is_empty());
            agentspace_run::forget_ready_instance();
            return result;
        }
        // Exercise the sync crate's own commands. Stop at the first SSM
        // probe after start, before a connection or an install is possible.
        self.probe.set(true);
        let seams = Seams {
            clock: &clock,
            ca_check: &|_, _| {
                Err(Failure {
                    message: BEFORE_SIGNING.into(),
                    caller: CallerFailure::CouldNotReach,
                })
            },
            find_go: &|| None,
            localswim_checkout: ctx.home.join("no-checkout"),
            push: &|_, _, _, _, _| panic!("Unexpected push"),
            folder: Default::default(),
            ssh_dir: Some(ctx.home.join("ssh")),
            operator_dir: Some(ctx.home.join("bin")),
            find_git: &|| None,
            read_output: &|_| panic!("Unexpected program"),
            operator_hash: &|| Ok(agentspace_sync::TEST_OPERATOR_HASH.into()),
        };
        let result = match command {
            Command::Sync => agentspace_sync::sync_with_access(
                &ctx,
                &|_, _| Ok(()),
                &self.key,
                &say,
                self,
                &seams,
            ),
            Command::Bootstrap => agentspace_sync::bootstrap_with_access(
                &ctx,
                &|_, _| Ok(()),
                &self.key,
                &say,
                self,
                &seams,
            ),
            Command::Provision => agentspace_sync::provision_keyed_using(
                &ctx, &ca, &self.key, &say, self, &remote, &seams,
            ),
            Command::Deploy => agentspace_sync::deploy_keyed_using(
                &ctx,
                &ca,
                &self.key,
                Some("c9g.2xlarge"),
                &say,
                self,
                &remote,
                &seams,
            ),
            _ => unreachable!(),
        };
        self.probe.set(false);
        assert!(remote.calls.borrow().is_empty());
        result
    }

    fn until_started(&self, command: Command) {
        assert!(
            self.command(command)
                .is_err_and(|e| e.message == AFTER_START)
        );
        assert!(self.saw("start"));
    }

    fn instance(&self) -> Value {
        let disk = self.disk.get();
        let mut mappings = vec![];
        if !matches!(disk, Disk::Away | Disk::Available) {
            if self.vanish && disk == Disk::Verified {
                self.record("vanished");
            } else {
                mappings.push(json!({"DeviceName":DEVICE, "Ebs":{
                    "VolumeId":VOLUME,"Status":"attached","AttachTime":ATTACHED,
                    "DeleteOnTermination":disk != Disk::Attached
                }}));
            }
            if disk == Disk::Set {
                self.disk.set(Disk::Verified);
            }
        }
        let state = if self.saw("start") {
            "running"
        } else {
            self.initial
        };
        let size = if self.saw("resize") {
            "c9g.2xlarge"
        } else {
            TYPE
        };
        // A recently started machine still gets a probe. Stop there even
        // when this command did not itself have to ask for a start.
        let launch = if self.initial == "running" {
            format_time(agentspace_state::now())
        } else {
            LAUNCH.to_owned()
        };
        json!({"Reservations":[{"Instances":[{
            "InstanceId":ID,"InstanceType":size,"State":{"Name":state},
            "RootDeviceType":"ebs","RootDeviceName":DEVICE,"LaunchTime":launch,
            "BlockDeviceMappings":mappings,"Placement":{"AvailabilityZone":"us-east-2a"}
        }]}]})
    }

    fn snapshots(&self, args: &[&str]) -> Value {
        self.locked();
        if args.contains(&"Name=tag-key,Values=agentspace-kept") {
            assert!(
                self.disk.get() == Disk::Verified,
                "The previous hold was settled first"
            );
            self.record("hold");
            return json!({"Snapshots":[]});
        }
        assert!(args.contains(
            &format!("Name=tag:agentspace-boot,Values={}", self.key.host_name()).as_str()
        ));
        if !self.saved.get() {
            return json!({"Snapshots":[]});
        }
        json!({"Snapshots":[{
            "SnapshotId":snapshot(),"VolumeId":source(),"State":"completed",
            "VolumeSize":12,"Encrypted":true,"StartTime":"2026-01-03T01:00:00Z",
            "Tags":[
                {"Key":"agentspace-boot","Value":self.key.host_name()},
                {"Key":"agentspace-boot-machine","Value":ID},
                {"Key":"agentspace-boot-launch","Value":LAUNCH}
            ]
        }]})
    }

    fn volumes(&self, args: &[&str]) -> Value {
        if args.contains(&"Name=tag:agentspace-project,Values=orchard") {
            assert!(
                self.disk.get() == Disk::Verified,
                "The previous hold was settled first"
            );
            return json!({"Volumes":[]});
        }
        if args.contains(&format!("Name=volume-id,Values={}", source()).as_str())
            || self.disk.get() == Disk::Away
        {
            return json!({"Volumes":[]});
        }
        let mut links = vec![];
        let state = if self.disk.get() == Disk::Available {
            "available"
        } else {
            links.push(json!({"VolumeId":VOLUME,"InstanceId":ID,"State":"attached",
                "Device":DEVICE,"AttachTime":ATTACHED}));
            "in-use"
        };
        json!({"Volumes":[{
            "VolumeId":VOLUME,"SnapshotId":snapshot(),"State":state,"Size":12,
            "AvailabilityZone":"us-east-2a","Encrypted":true,"VolumeType":"gp3",
            "Iops":3000,"Throughput":125,"Attachments":links,
            "Tags":[
                {"Key":"agentspace-boot","Value":self.key.host_name()},
                {"Key":"agentspace-boot-machine","Value":ID}
            ]
        }]})
    }
}

fn source() -> String {
    format!("vol-{:017x}", 2)
}

fn snapshot() -> String {
    format!("snap-{:017x}", 3)
}

impl Aws for Machine {
    fn call(&self, call: &Call<'_>) -> Result<Value, AwsError> {
        let args = call.args;
        if args.contains(&"--no-paginate") {
            self.locked();
            self.reads.set(self.reads.get() + 1);
            if self.unavailable.get() {
                return Err(AwsError::Failed("No answer".into()));
            }
        }
        assert!(call.region == "us-east-2");
        if call.service == "cloudformation" {
            assert!(
                args.contains(&self.key.stack_name().as_str()),
                "Wrong stack"
            );
        }
        let size = if self.saw("resize") {
            "c9g.2xlarge"
        } else {
            TYPE
        };
        Ok(match call.operation {
            "describe-stacks" if self.stack.get().is_empty() => {
                return Err(AwsError::Failed(format!(
                    "Stack with id {} does not exist",
                    self.key.stack_name()
                )));
            }
            "describe-stacks" => json!({"Stacks":[{
                "StackName":self.key.stack_name(),"StackStatus":self.stack.get(),
                "Outputs":[{"OutputKey":"InstanceId","OutputValue":ID}],
                "Parameters":[{"ParameterKey":"InstanceType","ParameterValue":size}]
            }]}),
            "describe-instances" if args.contains(&OTHER_ID) => {
                // The sibling exists but does not belong to this stack.
                let filter = format!(
                    "Name=tag:aws:cloudformation:stack-name,Values={}",
                    self.key.stack_name()
                );
                assert!(args.contains(&filter.as_str()), "Read a sibling machine");
                self.record("stale");
                json!({"Reservations":[]})
            }
            "describe-instances" => {
                assert!(args.contains(&ID), "Read a different machine");
                if self.stack.get().is_empty() {
                    return Ok(json!({"Reservations":[]}));
                }
                self.instance()
            }
            "describe-snapshots" => self.snapshots(args),
            "describe-volumes" => self.volumes(args),
            "create-volume" => {
                self.locked();
                assert!(self.saved.get() && args.contains(&snapshot().as_str()));
                assert!(self.disk.replace(Disk::Available) == Disk::Away);
                self.record("restore");
                json!({"VolumeId":VOLUME})
            }
            "attach-volume" => {
                self.locked();
                assert!(args.contains(&ID) && args.contains(&VOLUME) && args.contains(&DEVICE));
                assert!(self.disk.replace(Disk::Attached) == Disk::Available);
                self.record("attach");
                Value::Null
            }
            "modify-instance-attribute" => {
                self.locked();
                assert!(args.contains(&ID) && args.contains(&"--block-device-mappings"));
                assert!(self.disk.replace(Disk::Set) == Disk::Attached);
                Value::Null
            }
            "modify-volume" => {
                assert!(self.disk.get() == Disk::Verified && !self.saw("start"));
                assert!(args.contains(&VOLUME) && args.contains(&"14"));
                self.record("grow");
                Value::Null
            }
            "continue-update-rollback" => {
                assert!(self.disk.get() == Disk::Verified, "Rollback before return");
                assert!(self.stack.replace("UPDATE_ROLLBACK_COMPLETE") == "UPDATE_ROLLBACK_FAILED");
                assert!(!self.saw("continue") && !args.contains(&"--resources-to-skip"));
                self.record("continue");
                Value::Null
            }
            "deploy" => {
                assert!(
                    !self.stack.get().is_empty(),
                    "Made a new stack beside a snapshot"
                );
                assert!(self.disk.get() == Disk::Verified, "Deploy before return");
                assert!(self.stack.get() != "UPDATE_ROLLBACK_FAILED");
                self.stack.set("UPDATE_COMPLETE");
                if args.contains(&"InstanceType=c9g.2xlarge") {
                    self.record("resize");
                }
                self.record("deploy");
                Value::Null
            }
            "create-tags" => Value::Null,
            "start-instances" => {
                assert!(
                    self.disk.get() == Disk::Verified && !self.saw("vanished"),
                    "Asked to start a machine without its verified boot disk"
                );
                assert!(args.contains(&ID) && !self.saw("start"));
                self.record("start");
                Value::Null
            }
            "describe-instance-information" => {
                assert!(self.saw("start") || self.initial == "running");
                if self.probe.get() {
                    return Err(AwsError::CannotRun(AFTER_START.into()));
                }
                ping("Online")
            }
            "send-command" => json!({"Command":{"CommandId":"probe"}}),
            "get-command-invocation" => {
                json!({"Status":"Success","StandardOutputContent":"patched"})
            }
            _ => panic!("Unexpected operation {}", call.operation),
        })
    }
}

#[test]
fn provision_restores_before_settling_the_previous_hold() {
    let host = Machine::new();
    host.leases(true);
    host.until_started(Command::Provision);
    assert_eq!(
        *host.events.borrow(),
        ["restore", "attach", "hold", "deploy", "start"]
    );
    assert!(host.log().lines().any(|line| {
        line.split_once(" boot-disk done seconds=")
            .is_some_and(|(_, n)| n.parse::<u64>().is_ok())
    }));
}

#[test]
fn the_one_continued_rollback_follows_the_return_even_on_a_stuck_stack() {
    let host = Machine::new();
    host.stack.set("UPDATE_ROLLBACK_FAILED");
    host.until_started(Command::Provision);
    assert_eq!(
        *host.events.borrow(),
        ["restore", "attach", "continue", "deploy", "start"]
    );
}

#[test]
fn missing_stack_beside_a_boot_snapshot_keeps_the_lease_pending() {
    let host = Machine::new();
    host.stack.set("");
    assert!(
        host.command(Command::Provision)
            .is_err_and(|e| e.message.contains("has a boot snapshot"))
    );
    host.still_pending();
    assert!(host.events.borrow().is_empty());
}

#[test]
fn a_held_return_is_pending_until_a_fresh_look_finds_the_disk() {
    let host = Machine::new();
    host.saved.set(false);
    assert!(host.command(Command::Provision).is_err());
    host.still_pending();
    assert!(host.log().contains(" boot-disk failed reason="));
    assert!(host.events.borrow().is_empty());
    host.saved.set(true);
    host.until_started(Command::Provision);
}

#[test]
fn up_returns_only_the_named_hosts_boot_disk() {
    let host = Machine::new();
    let home = host.home.ctx().home;
    crate::cache::set_instance_id(&home, &host.key, Some(OTHER_ID)).unwrap();
    assert!(host.command(Command::Up).is_ok());
    assert_eq!(
        *host.events.borrow(),
        ["stale", "restore", "attach", "start"]
    );
    let registry = agentspace_hosts::read(&home).unwrap();
    assert!(registry.hosts[0].instance_id.as_deref() == Some(OTHER_ID));
    assert!(registry.hosts[1].instance_id.as_deref() == Some(ID));
}

#[test]
fn up_cannot_start_if_the_disk_disappears_after_return() {
    let mut host = Machine::new();
    host.vanish = true;
    assert!(
        host.command(Command::Up)
            .is_err_and(|e| e.message.contains("was not started"))
    );
    assert_eq!(*host.events.borrow(), ["restore", "attach", "vanished"]);
}

#[test]
fn offline_grow_changes_the_returned_disk_and_a_later_up_starts_it() {
    let host = Machine::new();
    assert!(host.command(Command::Grow).is_ok());
    assert_eq!(*host.events.borrow(), ["restore", "attach", "grow"]);
    assert!(host.command(Command::Up).is_ok());
    assert_eq!(
        *host.events.borrow(),
        ["restore", "attach", "grow", "start"]
    );
}

#[test]
fn deploy_returns_the_disk_before_the_type_change_and_a_later_up_starts_it() {
    let host = Machine::new();
    // Deploy's own sync signs before starting. Stop at that check and
    // use up to boot the same machine on both operating systems.
    assert!(
        host.command(Command::Deploy)
            .is_err_and(|e| e.message == BEFORE_SIGNING)
    );
    assert_eq!(
        *host.events.borrow(),
        ["restore", "attach", "resize", "deploy"]
    );
    assert!(host.command(Command::Up).is_ok());
    assert!(host.saw("start"));
}

#[test]
fn bootstrap_brings_back_the_disk_before_start() {
    Machine::new().until_started(Command::Bootstrap);
}

#[test]
fn sync_brings_back_the_disk_before_start() {
    Machine::new().until_started(Command::Sync);
}

#[test]
fn a_busy_lock_leaves_sync_and_bootstrap_to_the_normal_start_gate() {
    for command in [Command::Sync, Command::Bootstrap] {
        let mut host = Machine::new();
        let _held = agentspace_hosts::try_run_lock_keyed(&host.home.ctx().home, &host.key)
            .unwrap()
            .unwrap();
        for state in ["stopped", "stopping"] {
            host.initial = state;
            for disk in [Disk::Away, Disk::Attached] {
                host.disk.set(disk);
                assert!(
                    host.command(command)
                        .is_err_and(|e| e.message.contains("was not started"))
                );
            }
        }
        host.initial = "running";
        host.disk.set(Disk::Verified);
        assert!(
            host.command(command)
                .is_err_and(|e| e.message == AFTER_START)
        );
        assert!(host.events.borrow().is_empty());
    }
}

#[test]
fn a_terminated_machine_cannot_start_or_take_its_saved_boot_disk() {
    // Like the old start gate, refuse an ended machine. The run now
    // stops before any attempt to restore or deploy to it.
    for state in ["terminated", "shutting-down"] {
        let mut host = Machine::new();
        host.initial = state;
        assert!(
            host.command(Command::Provision)
                .is_err_and(|e| e.message.contains("not stopped"))
        );
        host.still_pending();
        assert!(host.events.borrow().is_empty());
    }
}

#[test]
fn a_failed_boot_read_is_tried_again_and_a_present_root_costs_one_read() {
    let host = Machine::new();
    host.disk.set(Disk::Verified);
    host.unavailable.set(true);
    assert!(host.command(Command::Provision).is_err());
    host.still_pending();
    assert!(host.events.borrow().is_empty());
    assert_eq!(host.reads.replace(0), 1);
    host.unavailable.set(false);
    host.until_started(Command::Provision);
    assert_eq!(host.reads.get(), 1);
    assert_eq!(*host.events.borrow(), ["deploy", "start"]);
}
