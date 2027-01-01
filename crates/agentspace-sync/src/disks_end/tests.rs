//! D265 H5, H8 and H15. The only inputs here are the call arguments, a
//! throwaway state folder and the answers of an in-memory AWS.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::fs;

use agentspace_hosts::{HostKey, LINUX_ARM64, host_dir_keyed};
use agentspace_operator_api::{Aws, AwsError, Call};
use serde_json::{Value, json};

use super::{End, Host, Mode, dry_lines, end};
use crate::disks::ec2_stand_in::{INSTANCE, OTHER, PROJECT, REGION, SECOND, VOLUME, ZONE};

mod cuts;

const BUILD: &str = "build-tools";
const CACHE: &str = "build-cache";
const SOURCE: &str = "maple-source";
const END: i64 = 1_767_225_600;
const END_TEXT: &str = "2026-01-01T00:00:00Z";
const NOW: i64 = END + 60;

fn names(disks: &[&str]) -> BTreeSet<String> {
    disks.iter().map(|s| (*s).to_string()).collect()
}

fn volume(platform: &str, id: &str, name: &str) -> Value {
    let key = if platform == "windows/amd64" {
        "agentspace-letter"
    } else {
        "agentspace-name"
    };
    json!({
        "VolumeId": id, "Size": 64, "State": "available", "VolumeType": "gp3",
        "AvailabilityZone": ZONE, "Attachments": [], "SnapshotId": "",
        "CreateTime": "2025-12-30T00:00:00.100000+00:00",
        "Tags": [
            {"Key":"agentspace-project","Value":PROJECT},
            {"Key":"agentspace-platform","Value":platform},
            {"Key":"agentspace-host","Value":BUILD},
            {"Key":key,"Value":name}
        ]
    })
}

fn attach(v: &mut Value, device: &str) {
    v["State"] = json!("in-use");
    v["Attachments"] = json!([{
        "InstanceId":INSTANCE,"Device":device,"State":"attached",
        "VolumeId":v["VolumeId"],"DeleteOnTermination":false
    }]);
}

struct World {
    folder: tempfile::TempDir,
    key: HostKey,
    stack: String,
    now: i64,
    aws_now: Cell<Option<i64>>,
    stack_state: &'static str,
    machine: &'static str,
    root_name: Option<&'static str>,
    boot: Option<Value>,
    transition: &'static str,
    launch: &'static str,
    volumes: RefCell<Vec<Value>>,
    snapshots: RefCell<Vec<Value>>,
    changes: Cell<usize>,
    calls: Cell<usize>,
    interrupt: Cell<Option<(usize, bool)>>,
    fail: Option<&'static str>,
}

impl World {
    fn new(platform: &str, first: &str, second: &str) -> Self {
        let key = HostKey::named(PROJECT, platform, BUILD);
        Self {
            folder: tempfile::tempdir().unwrap(),
            stack: key.stack_name(),
            key,
            now: NOW,
            aws_now: Cell::new(Some(NOW)),
            stack_state: "CREATE_COMPLETE",
            machine: "stopped",
            root_name: Some("/dev/sda1"),
            boot: Some(json!({
                "DeviceName":"/dev/sda1",
                "Ebs":{"VolumeId":format!("vol-{:017x}", 99), "DeleteOnTermination":true}
            })),
            launch: "2025-12-31T00:00:00+00:00",
            transition: "User initiated (2026-01-01 00:00:05 GMT)",
            volumes: RefCell::new(vec![
                volume(platform, VOLUME, first),
                volume(platform, SECOND, second),
            ]),
            snapshots: RefCell::default(),
            changes: Cell::new(0),
            calls: Cell::new(0),
            interrupt: Cell::new(None),
            fail: None,
        }
    }

    fn linux() -> Self {
        Self::new(LINUX_ARM64, SOURCE, CACHE)
    }

    fn host<'a>(&'a self, time: &'a dyn Fn(&str) -> Option<i64>) -> Host<'a> {
        Host {
            key: &self.key,
            stack: &self.stack,
            region: REGION,
            aws: self,
            now: self.now,
            home: self.folder.path(),
            state_dir: self.folder.path(),
            aws_time: time,
        }
    }

    fn run(&self, due: End, retain: &[&str]) -> Value {
        fs::create_dir_all(host_dir_keyed(self.folder.path(), &self.key)).unwrap();
        let time = |region: &str| {
            assert_eq!(region, REGION);
            self.aws_now.get()
        };
        end(&self.host(&time), due, &names(retain), Mode::Real)
            .unwrap_or_else(|_| panic!("No end report"))
    }

    fn dry(&self, due: End, retain: &[&str]) -> Vec<String> {
        let time = |_: &str| self.aws_now.get();
        let host = self.host(&time);
        let keep = names(retain);
        let report =
            end(&host, due, &keep, Mode::DryRun).unwrap_or_else(|_| panic!("No dry-run report"));
        assert_eq!(self.changes.get(), 0);
        assert_eq!(fs::read_dir(self.folder.path()).unwrap().count(), 0);
        dry_lines(&host, &report, &keep)
    }

    fn unchanged(&self, due: End, retain: &[&str]) {
        let report = self.run(due, retain);
        assert_eq!(self.changes.get(), 0);
        assert!(matches!(
            report["state"].as_str(),
            Some("held" | "waiting" | "ahead")
        ));
    }

    fn instance(&self) -> Value {
        let mut mappings: Vec<_> = self.boot.iter().cloned().collect();
        for v in self.volumes.borrow().iter() {
            if v["Attachments"][0]["InstanceId"] == INSTANCE {
                mappings.push(json!({"DeviceName":v["Attachments"][0]["Device"],
                    "Ebs":{"VolumeId":v["VolumeId"],"DeleteOnTermination":false}}));
            }
        }
        json!({"Reservations":[{"Instances":[{
            "InstanceId":INSTANCE, "State":{"Name":self.machine}, "RootDeviceName":self.root_name,
            "BlockDeviceMappings":mappings, "Placement":{"AvailabilityZone":ZONE},
            "LaunchTime":self.launch,
            "StateTransitionReason":self.transition
        }]}]})
    }

    fn answer(&self, call: &Call) -> Value {
        match call.operation {
            "describe-stacks" => {
                assert!(
                    call.service == "cloudformation" && call.args.contains(&self.stack.as_str())
                );
                json!({"Stacks":[{"StackStatus":self.stack_state, "Outputs":[
                    {"OutputKey":"InstanceId","OutputValue":INSTANCE}
                ]}]})
            }
            "describe-instances" => {
                assert!(call.args.contains(&INSTANCE));
                self.instance()
            }
            "describe-volumes" => json!({"Volumes":*self.volumes.borrow()}),
            "describe-snapshots" => {
                assert_eq!(arg(call, "--owner-ids"), "self");
                assert!(call.args.contains(&"Name=tag-key,Values=agentspace-kept"));
                json!({"Snapshots":*self.snapshots.borrow()})
            }
            "create-snapshot" => self.save(call),
            "create-volume" => self.restore_volume(call),
            "attach-volume" => {
                let mut volumes = self.volumes.borrow_mut();
                let disk = volumes
                    .iter_mut()
                    .find(|v| v["VolumeId"] == arg(call, "--volume-id"))
                    .expect("Unknown volume");
                assert!(disk["State"] == "available" && arg(call, "--instance-id") == INSTANCE);
                attach(disk, arg(call, "--device"));
                Value::Null
            }
            "delete-snapshot" => {
                let id = arg(call, "--snapshot-id");
                let mut snapshots = self.snapshots.borrow_mut();
                let index = snapshots
                    .iter()
                    .position(|s| s["SnapshotId"] == id)
                    .expect("Unknown snapshot");
                snapshots.remove(index);
                Value::Null
            }
            "detach-volume" | "delete-volume" => {
                let id = arg(call, "--volume-id");
                let mut volumes = self.volumes.borrow_mut();
                let disk = volumes
                    .iter_mut()
                    .find(|v| v["VolumeId"] == id)
                    .expect("Unknown volume");
                if call.operation == "detach-volume" {
                    assert!(!call.args.contains(&"--force"));
                    assert!(arg(call, "--instance-id") == INSTANCE);
                    disk["Attachments"] = json!([]);
                    disk["State"] = json!("available");
                } else {
                    assert!(disk["State"] == "available" && disk["Attachments"] == json!([]));
                    // AWS can show this for more than an hour.
                    disk["State"] = json!("deleting");
                }
                Value::Null
            }
            op => panic!("Unexpected AWS call {op}"),
        }
    }
}

fn arg<'a>(call: &'a Call, option: &str) -> &'a str {
    call.args
        .windows(2)
        .find(|w| w[0] == option)
        .unwrap_or_else(|| panic!("Missing {option}"))[1]
}

impl Aws for World {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        assert_eq!(call.region, REGION);
        let n = self.calls.get() + 1;
        self.calls.set(n);
        assert!(n < 500, "The stand-in never makes progress");
        self.interrupt_at(n, false);
        if self.fail == Some(call.operation) {
            return Err(AwsError::Failed("Raw backend detail".into()));
        }
        if !call.operation.starts_with("describe-") {
            self.changes.set(self.changes.get() + 1);
        }
        let answer = self.answer(call);
        let answer = if call.output == agentspace_operator_api::Output::Json {
            answer
        } else {
            Value::Null
        };
        self.interrupt_at(n, true);
        Ok(answer)
    }
}

#[test]
fn old_terms_name_nothing_and_dry_run_changes_neither_aws_nor_files() {
    let w = World::linux();
    assert!(w.dry(End::Never, &[]) == ["Nothing would be deleted."]);
    let lines = w.dry(End::Released(END), &[]);
    assert_eq!(lines.len(), 3);
    assert!(
        lines.contains(
            &"demo.build-tools linux/arm64 maple-source 64: would be deleted".to_string()
        )
    );
    assert!(
        lines
            .contains(&"demo.build-tools linux/arm64 build-cache 64: would be deleted".to_string())
    );
    assert!(lines[2] == "2 disks would be deleted.");
    w.unchanged(End::Never, &[]);
}

#[test]
fn expiry_needs_both_clocks_at_or_after_the_end_and_at_most_five_minutes_apart() {
    for aws in [None, Some(END - 1), Some(NOW + 301), Some(NOW - 301)] {
        let w = World::linux();
        w.aws_now.set(aws);
        w.unchanged(End::Expired(END), &[]);
        assert_eq!(w.calls.get(), 0);
    }
    let w = World::linux();
    w.aws_now.set(Some(NOW - 301));
    w.unchanged(End::Expired(NOW - 400), &[]);
    assert_eq!(w.calls.get(), 0);
    let w = World::linux();
    w.aws_now.set(Some(NOW + 2));
    w.unchanged(End::Expired(NOW + 1), &[]);
    w.unchanged(End::Released(NOW + 1), &[]);
    for aws in [END, NOW + 300] {
        let w = World::linux();
        w.aws_now.set(Some(aws));
        w.run(End::Expired(END), &[]);
        assert_eq!(w.changes.get(), 2);
    }
}

#[test]
fn an_unstopped_machine_or_a_changing_stack_protects_even_detached_disks() {
    for machine in ["running", "pending", "stopping", "shutting-down", "unknown"] {
        let mut w = World::linux();
        w.machine = machine;
        w.unchanged(End::Released(END), &[]);
    }
    let mut w = World::linux();
    w.stack_state = "UPDATE_IN_PROGRESS";
    w.unchanged(End::Released(END), &[]);
}

#[test]
fn only_a_stopped_machine_can_have_its_boot_mapping_absent() {
    let mut w = World::linux();
    w.machine = "running";
    // A run inspects even a running machine before deciding whether to stop it.
    let inspect = |w: &World| super::machine::inspect(&w.host(&|_| None), true);
    assert!(matches!(inspect(&w), Ok((Some(_), true))));
    w.boot = None;
    assert!(inspect(&w).is_err());

    w.machine = "stopped";
    assert!(matches!(inspect(&w), Ok((Some(_), false))));
    w.boot = Some(json!({"DeviceName":"/dev/sda1","Ebs":{}}));
    w.unchanged(End::Released(END), &[]);
    w.boot = None;
    for name in [None, Some("  ")] {
        w.root_name = name;
        w.unchanged(End::Released(END), &[]);
    }
}

#[test]
fn a_detached_boot_volume_with_data_tags_protects_every_disk() {
    for tag in [
        "agentspace-boot",
        "agentspace-boot-machine",
        "agentspace-boot-launch",
    ] {
        let mut w = World::linux();
        w.boot = None;
        w.volumes.get_mut()[1]["Tags"]
            .as_array_mut()
            .unwrap()
            .push(json!({"Key":tag,"Value":w.key.host_name()}));
        w.unchanged(End::Released(END), &[]);
    }
}

#[test]
fn an_unknown_kept_name_protects_every_volume() {
    let w = World::linux();
    w.unchanged(End::Released(END), &["maple-souce"]);
}

#[test]
fn a_volume_with_ambiguous_ownership_protects_the_whole_host() {
    for (field, wrong) in [(0, "foreign"), (1, "linux/amd64"), (2, "other-build")] {
        let mut w = World::linux();
        let tags = w.volumes.get_mut()[1]["Tags"].as_array_mut().unwrap();
        tags.push(json!({"Key": tags[field]["Key"], "Value":wrong}));
        w.unchanged(End::Released(END), &[]);
    }
    for field in [0, 1, 3] {
        let mut w = World::linux();
        w.volumes.get_mut()[1]["Tags"]
            .as_array_mut()
            .unwrap()
            .remove(field);
        w.unchanged(End::Released(END), &[]);
    }
}

#[test]
fn the_original_host_and_a_sibling_keep_their_disks() {
    for sibling in [None, Some("other-build")] {
        let mut w = World::linux();
        let v = &mut w.volumes.get_mut()[1];
        if let Some(name) = sibling {
            v["Tags"][2]["Value"] = json!(name);
        } else {
            v["Tags"].as_array_mut().unwrap().remove(2);
        }
        w.run(End::Released(END), &[]);
        assert_eq!(w.changes.get(), 1);
        let volumes = w.volumes.borrow();
        assert!(volumes[0]["State"] == "deleting" && volumes[1]["State"] == "available");
    }
}

#[test]
fn neither_a_boot_volume_nor_one_attached_elsewhere_can_be_detached() {
    for device in ["/dev/sda1", "/dev/sdf"] {
        let mut w = World::linux();
        let v = &mut w.volumes.get_mut()[1];
        attach(v, device);
        if device == "/dev/sdf" {
            v["Attachments"][0]["InstanceId"] = json!(OTHER);
        }
        w.unchanged(End::Released(END), &[]);
    }
}

#[test]
fn a_bad_creation_time_is_no_authority_to_delete_and_a_new_disk_outlives_an_old_end() {
    for time in [Value::Null, json!("Not a date")] {
        let mut w = World::linux();
        w.volumes.get_mut()[1]["CreateTime"] = time;
        w.unchanged(End::Released(END), &[]);
    }
    for time in [END_TEXT, "2026-01-01T00:00:01Z"] {
        let mut w = World::linux();
        w.volumes.get_mut()[1]["CreateTime"] = json!(time);
        w.aws_now.set(None);
        w.run(End::Released(END), &[]);
        assert_eq!(w.changes.get(), 1);
        let volumes = w.volumes.borrow();
        assert!(volumes[0]["State"] == "deleting" && volumes[1]["State"] == "available");
    }
}

#[test]
fn a_read_failure_holds_everything_and_no_raw_error_or_id_reaches_the_report() {
    for read in [
        "describe-stacks",
        "describe-instances",
        "describe-volumes",
        "describe-snapshots",
    ] {
        let mut w = World::linux();
        w.fail = Some(read);
        let report = w.run(End::Released(END), &[]);
        assert_eq!(w.changes.get(), 0);
        assert!(report["state"] == "held" && report["why"].is_string());
        let text =
            fs::read_to_string(host_dir_keyed(w.folder.path(), &w.key).join("disks-end.json"))
                .unwrap();
        assert!(serde_json::from_str::<Value>(&text).unwrap() == report);
        let log = fs::read_to_string(w.folder.path().join("release.log")).unwrap();
        assert!(log.contains("held") && log.contains(&format!("host={}", w.key.host_name())));
        for hidden in ["Raw backend detail", INSTANCE, VOLUME, SECOND] {
            assert!(!text.contains(hidden) && !log.contains(hidden));
        }
    }
}

#[test]
fn windows_dry_run_keeps_one_disk_and_never_starts_a_snapshot() {
    let w = World::new("windows/amd64", "D", "E");
    let lines = w.dry(End::Released(END), &["D"]);
    assert_eq!(lines.len(), 3);
    assert!(lines.contains(&"demo.build-tools windows/amd64 D 64: would be kept".to_string()));
    assert!(lines.contains(&"demo.build-tools windows/amd64 E 64: would be deleted".to_string()));
    assert!(lines[2] == "1 disks would be deleted.");
}

#[test]
fn a_terminated_machine_with_only_available_volumes_needs_no_ssh_or_second_clock() {
    let mut w = World::linux();
    w.machine = "terminated";
    let host = w.host(&|_| panic!("A release needs no second clock"));
    fs::create_dir_all(host_dir_keyed(host.home, host.key)).unwrap();
    let report = end(&host, End::Released(END), &BTreeSet::new(), Mode::Real)
        .unwrap_or_else(|_| panic!("No report"));
    assert!(report["state"] == "done" && report["end"] == END_TEXT && report["why"].is_null());
    let disks = report["disks"].as_array().unwrap();
    assert_eq!(disks.len(), 2);
    for name in [SOURCE, CACHE] {
        assert!(
            disks
                .iter()
                .any(|d| d["name"] == name && d["became"] == "deleted" && d["gib"] == 64)
        );
    }
    assert_eq!(w.changes.get(), 2);
}

#[test]
fn duplicates_and_a_cut_off_rename_are_not_unambiguous_data_disks() {
    for extra in ["agentspace-new-name", "agentspace-kept", "agentspace-copy"] {
        let mut w = World::linux();
        w.volumes.get_mut()[1]["Tags"]
            .as_array_mut()
            .unwrap()
            .push(json!({"Key":extra,"Value":"other-build"}));
        w.unchanged(End::Released(END), &[]);
    }
    let mut w = World::linux();
    w.volumes.get_mut()[1]["Tags"][3]["Value"] = json!(SOURCE);
    w.unchanged(End::Released(END), &[]);
}

#[test]
fn a_deleted_disk_stays_in_the_report_for_that_end_alone_and_grants_no_authority() {
    let mut w = World::linux();
    let first = w.run(End::Released(END), &[]);
    assert_eq!(first["disks"].as_array().unwrap().len(), 2);
    w.volumes.get_mut().clear();
    let again = w.run(End::Released(END), &[]);
    assert!(again["disks"] == first["disks"]);
    let mut fresh = volume(LINUX_ARM64, &format!("vol-{:017x}", 73), CACHE);
    fresh["CreateTime"] = json!(END_TEXT);
    w.volumes.get_mut().push(fresh);
    w.changes.set(0);
    let report = w.run(End::Released(END), &[]);
    assert!(report["disks"][0]["name"] == CACHE && report["disks"][0]["became"] == "there");
    assert_eq!(w.changes.get(), 0);
    w.unchanged(End::Released(END), &[SOURCE]);
    w.volumes.get_mut().clear();
    let next = w.run(End::Released(END + 1), &[]);
    assert!(next["disks"] == json!([]));
}
