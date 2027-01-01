//! #0748. Two real callers of the end, with a throwaway registry and a
//! separate lease folder. The only EC2 here is a disk in memory.

mod common;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use agentspace_hosts::{HostKey, host_dir_keyed, run_is_running_keyed, try_run_lock_keyed};
use agentspace_operator::{Clock, Env, Parsed, Parts, SystemReach, context_from, dispatch, parse};
use agentspace_operator_api::{Aws, AwsError, Call, Failure, Remote};
use agentspace_state::format_time;
use serde_json::{Value, json};

const END: i64 = 1_767_225_600;
const COMMAND: &str = "disk -Host demo.build-tools -Platform linux/arm64 -End";
const DOWN: &str = "down -Host demo.build-tools -Platform linux/arm64 -Unleased -Quiet";

fn lease(n: usize) -> Value {
    json!({
        "id":format!("{n:08}-0000-4000-8000-{n:012}"),
        "project":"demo", "host":"build-tools", "platform":"linux/arm64",
        "profile":"agent-linux", "size":"m", "driver":"ec2", "state":"pending",
        "ttl_seconds":3600, "created_at": format_time(END-120), "disks_end":true
    })
}

fn released() -> Value {
    let mut row = lease(1);
    row["state"] = json!("released");
    row["expires_at"] = json!(format_time(END + 3480));
    row["released_at"] = json!(format_time(END));
    row
}

#[derive(Clone, Copy)]
enum Scenario {
    Stopped,
    BootAway,
    Stopping,
    ConflictingTag,
    Race,
    ArrivalAtStop,
}

struct Rig {
    home: tempfile::TempDir,
    key: HostKey,
    scenario: Scenario,
    stopped: AtomicBool,
    gone: AtomicBool,
    calls: AtomicUsize,
    now: i64,
}

impl Rig {
    fn new(scenario: Scenario) -> Self {
        let home = tempfile::tempdir().unwrap();
        let key = HostKey::named("demo", "linux/arm64", "build-tools");
        let registry = json!({"version":0, "hosts":[{
            "project":key.project,"host":key.host,"stack":key.stack_name(),
            "state":"ready","instance_id":format!("i-{:017x}",1)
        }]});
        let folder = home.path().join(".agentspace");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("hosts.json"), registry.to_string()).unwrap();
        let rig = Self {
            home,
            key,
            scenario,
            now: END + 60,
            stopped: AtomicBool::new(false),
            gone: AtomicBool::new(false),
            calls: AtomicUsize::new(0),
        };
        rig.leases(&[released()]);
        rig
    }

    fn state(&self) -> PathBuf {
        self.home.path().join("lease-state")
    }

    fn leases(&self, rows: &[Value]) {
        let dir = self.state();
        fs::create_dir_all(&dir).unwrap();
        let body = json!({"version":0,"leases":rows}).to_string();
        assert!(agentspace_state::parse(body.as_bytes()).is_ok());
        fs::write(dir.join("leases.json"), body).unwrap();
    }

    fn report(&self) -> PathBuf {
        host_dir_keyed(self.home.path(), &self.key).join("disks-end.json")
    }

    fn run(&self, line: &str) -> (i32, String) {
        let args: Vec<_> = line.split_whitespace().map(str::to_owned).collect();
        let Parsed::Run(request) = parse(&args) else {
            panic!("Expected a valid command")
        };
        let home = self.home.path();
        let lookup = |name: &str| match name {
            "USERPROFILE" | "HOME" | "SystemRoot" => Some(home.as_os_str().to_owned()),
            "AWS_CONFIG_FILE" => Some(home.join("unused").into_os_string()),
            "AGENTSPACE_STATE_DIR" => Some(self.state().into_os_string()),
            "AGENTSPACE_SSH_DIR" => Some(home.join("ssh").into_os_string()),
            _ => None,
        };
        let ctx = context_from(&lookup).unwrap();
        let env = Env::snapshot(&lookup);
        let (say, stderr) = common::person(request.quiet);
        let parts = Parts {
            ctx: &ctx,
            ca_env: &env.ca_env(),
            say: &say,
            report: &say,
            aws: self,
            remote: self,
            clock: self,
            reach: &SystemReach::new(env),
        };
        let exit = match dispatch(&request, &parts) {
            Ok(outcome) => outcome.exit_code(),
            Err(error) => {
                say.failure(&error);
                1
            }
        };
        (exit, stderr.text())
    }

    fn no_calls(&self) {
        assert_eq!(self.calls.load(Ordering::SeqCst), 0);
    }
}

impl Clock for Rig {
    fn now(&self) -> Duration {
        Duration::from_secs(self.now as u64)
    }
    fn utc_now(&self) -> SystemTime {
        SystemTime::UNIX_EPOCH + self.now()
    }
    fn sleep(&self, _: Duration) {
        panic!("A disk command cannot wait for the stop or snapshot")
    }
}

impl Remote for Rig {
    fn ssh(&self, _: &[&str], _: Option<&str>) -> Result<i32, Failure> {
        panic!("An end cannot need ssh")
    }
    fn scp(&self, _: &[&str]) -> Result<i32, Failure> {
        panic!("An end cannot need scp")
    }
}

impl Aws for Rig {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        assert!(self.calls.fetch_add(1, Ordering::SeqCst) < 64);
        assert!(
            self.state().join("leases.lock").is_file(),
            "AWS was called without a lease lock file"
        );
        assert!(run_is_running_keyed(self.home.path(), &self.key).unwrap());
        // The same open fails on Windows if the command still holds leases.lock.
        // On Unix the advisory lock needs a separate try.
        let file =
            fs::File::open(self.state().join("leases.lock")).expect("Lease lock missing or held");
        #[cfg(unix)]
        file.try_lock().expect("Lease lock held during AWS");
        drop(file);
        let machine = format!("i-{:017x}", 1);
        let volume = format!("vol-{:017x}", 2);
        let state = if matches!(self.scenario, Scenario::Stopping) {
            "stopping"
        } else {
            "stopped"
        };
        Ok(match call.operation {
            "stop-instances" => {
                assert!(call.args.contains(&machine.as_str()));
                assert!(!self.stopped.swap(true, Ordering::SeqCst));
                if matches!(self.scenario, Scenario::ArrivalAtStop) {
                    let _guard = agentspace_state::lock(&self.state()).unwrap();
                    let mut arrived = lease(2);
                    arrived["created_at"] = json!(format_time(self.now));
                    self.leases(&[released(), arrived]);
                }
                Value::Null
            }
            "describe-stacks" => json!({"Stacks":[{"StackStatus":"CREATE_COMPLETE",
                "Outputs":[{"OutputKey":"InstanceId","OutputValue":machine}]}]}),
            "describe-instances" => {
                let mappings = if matches!(self.scenario, Scenario::BootAway) {
                    json!([])
                } else {
                    json!([{"DeviceName":"/dev/sda1","Ebs":{"VolumeId":format!("vol-{:017x}",3)}}])
                };
                json!({"Reservations":[{"Instances":[{
                    "InstanceId":machine,"State":{"Name":state},"RootDeviceName":"/dev/sda1",
                    "LaunchTime":"2025-12-31T00:00:00Z",
                    "StateTransitionReason":"User initiated (2026-01-01 00:00:05 GMT)",
                    "BlockDeviceMappings":mappings
                }]}]})
            }
            "describe-snapshots" => json!({"Snapshots":[]}),
            "describe-volumes" if self.gone.load(Ordering::SeqCst) => json!({"Volumes":[]}),
            "describe-volumes" => {
                let mut tags = vec![
                    json!({"Key":"agentspace-project","Value":self.key.project}),
                    json!({"Key":"agentspace-platform","Value":self.key.platform}),
                    json!({"Key":"agentspace-host","Value":self.key.host}),
                    json!({"Key":"agentspace-name","Value":"build-cache"}),
                ];
                if matches!(self.scenario, Scenario::ConflictingTag) {
                    tags.push(json!({"Key":"agentspace-host","Value":"other-build"}));
                }
                json!({"Volumes":[{"VolumeId":volume,"Tags":tags,"State":"available",
                    "Size":64,"CreateTime":"2025-12-31T00:00:00Z","Attachments":[]}]})
            }
            "delete-volume" => {
                assert!(call.args.contains(&volume.as_str()));
                if matches!(self.scenario, Scenario::Race) {
                    assert!(self.stopped.load(Ordering::SeqCst));
                    // The stop has been accepted. Hold this exact interleaving
                    // while the second caller tries the same provisioning lock.
                    std::thread::scope(|s| {
                        let rival = s.spawn(|| self.run(COMMAND));
                        assert_eq!(rival.join().unwrap().0, 1);
                    });
                }
                assert!(!self.gone.swap(true, Ordering::SeqCst), "Double deletion");
                Value::Null
            }
            _ => panic!("Unexpected AWS operation"),
        })
    }
}

#[test]
fn releasing_a_pending_resize_ends_its_hold_even_without_a_boot_disk() {
    let rig = Rig::new(Scenario::BootAway);
    let first = released();
    let mut resize = lease(2);
    resize["created_at"] = first["released_at"].clone();
    resize["continues"] = first["id"].clone();
    rig.leases(&[first.clone(), resize.clone()]);
    assert_eq!(rig.run(COMMAND).0, 0);
    rig.no_calls();

    resize["state"] = json!("released");
    resize["released_at"] = json!(format_time(END + 30));
    rig.leases(&[first, resize]);
    assert_eq!(rig.run(COMMAND).0, 0);
    let report: Value = serde_json::from_slice(&fs::read(rig.report()).unwrap()).unwrap();
    assert!(report["state"] == "done" && report["end"] == format_time(END + 30));
    assert!(rig.gone.load(Ordering::SeqCst));
}

#[test]
fn a_released_pending_request_does_not_create_or_extend_a_hold_without_a_boot_disk() {
    let rig = Rig::new(Scenario::BootAway);
    let mut pending = lease(2);
    pending["created_at"] = json!(format_time(END + 10));
    pending["state"] = json!("released");
    pending["released_at"] = json!(format_time(END + 30));
    rig.leases(std::slice::from_ref(&pending));
    assert_eq!(rig.run(COMMAND).0, 0);
    rig.no_calls();

    rig.leases(&[released(), pending]);
    assert_eq!(rig.run(COMMAND).0, 0);
    let report: Value = serde_json::from_slice(&fs::read(rig.report()).unwrap()).unwrap();
    assert!(report["state"] == "done" && report["end"] == format_time(END));
    assert!(rig.gone.load(Ordering::SeqCst));
}

#[test]
fn a_second_asker_during_the_release_stop_cannot_end_the_disk_twice() {
    let rig = Rig::new(Scenario::Race);
    assert_eq!(rig.run(DOWN).0, 0);
    assert!(rig.gone.load(Ordering::SeqCst));
    assert_eq!(rig.run(COMMAND).0, 0);
    let log = fs::read_to_string(rig.state().join("release.log")).unwrap();
    assert!(log.contains("stop accepted") && log.contains("disks done"));
}

#[test]
fn an_arrival_during_stop_is_seen_before_the_disk_end() {
    let rig = Rig::new(Scenario::ArrivalAtStop);
    assert_eq!(rig.run(DOWN).0, 0);
    assert!(rig.stopped.load(Ordering::SeqCst));
    assert!(!rig.gone.load(Ordering::SeqCst));
}

#[test]
fn a_live_lease_at_the_first_read_prevents_both_the_stop_and_the_end() {
    let rig = Rig::new(Scenario::Stopped);
    rig.leases(&[released(), lease(2)]);
    assert_eq!(rig.run(DOWN).0, 0);
    assert_eq!(rig.run(COMMAND).0, 0);
    rig.no_calls();
}

#[test]
fn an_unreadable_file_leaves_the_entire_host_alone() {
    let rig = Rig::new(Scenario::Stopped);
    let path = rig.state().join("leases.json");
    let mut bytes = fs::read(&path).unwrap();
    bytes.pop();
    fs::write(path, bytes).unwrap();
    let (exit, err) = rig.run(COMMAND);
    assert_eq!(exit, 1);
    assert!(err.trim_end() == "Nothing was ended: the lease file could not be read whole.");
    rig.no_calls();
}

#[test]
fn an_unreadable_lock_leaves_the_entire_host_alone() {
    let rig = Rig::new(Scenario::Stopped);
    fs::create_dir(rig.state().join("leases.lock")).unwrap();
    let (exit, err) = rig.run(COMMAND);
    assert_eq!(exit, 1);
    assert!(err.starts_with("Nothing was ended: "));
    rig.no_calls();
}

#[test]
fn a_due_dry_run_needs_the_run_lock_and_never_creates_it() {
    let rig = Rig::new(Scenario::Stopped);
    drop(agentspace_state::lock(&rig.state()).unwrap());
    let path = host_dir_keyed(rig.home.path(), &rig.key).join("provision.lock");
    assert!(!path.exists());
    let (exit, err) = rig.run(&format!("{COMMAND} -DryRun"));
    assert_eq!(exit, 1);
    assert!(err.starts_with("Nothing was ended: "));
    assert!(!path.exists());
    rig.no_calls();
}

#[test]
fn dry_run_reports_the_discard_but_changes_no_disk_report_or_log() {
    let rig = Rig::new(Scenario::Stopped);
    drop(
        try_run_lock_keyed(rig.home.path(), &rig.key)
            .unwrap()
            .unwrap(),
    );
    drop(agentspace_state::lock(&rig.state()).unwrap());
    let (exit, err) = rig.run(&format!("{COMMAND} -DryRun"));
    assert_eq!(exit, 0);
    assert!(err.lines().eq([
        "demo.build-tools linux/arm64 build-cache 64: would be deleted",
        "1 disks would be deleted."
    ]));
    assert!(!rig.gone.load(Ordering::SeqCst));
    assert!(!rig.report().exists() && !rig.state().join("release.log").exists());
    assert_eq!(rig.run(COMMAND).0, 0);
    assert!(rig.gone.load(Ordering::SeqCst));
}

#[test]
fn a_stop_in_progress_waits_but_an_ambiguous_tag_is_a_refusal() {
    for (scenario, state, code) in [
        (Scenario::Stopping, "waiting", 0),
        (Scenario::ConflictingTag, "held", 1),
    ] {
        let rig = Rig::new(scenario);
        let (exit, err) = rig.run(COMMAND);
        assert_eq!(exit, code);
        if code == 1 {
            assert!(err.starts_with("Nothing was ended: ") && err.lines().count() == 1);
        }
        let report: Value = serde_json::from_slice(&fs::read(rig.report()).unwrap()).unwrap();
        assert!(report["state"] == state);
        assert!(!rig.gone.load(Ordering::SeqCst));
    }
}
