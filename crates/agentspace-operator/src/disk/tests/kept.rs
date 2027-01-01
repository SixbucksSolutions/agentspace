//! D265 H5, H8, H13 and H22. All requests use a throwaway home and stand-ins.
use super::*;

#[test]
fn end_needs_a_host_and_platform_and_is_an_action_of_its_own() {
    for args in [
        &["disk", "-End", "-Host", PROJECT][..],
        &["disk", "-End", "-Platform", PLATFORM],
        &["status", "-Host", PROJECT, "-End"],
        &["retire", "-Host", PROJECT, "-Confirm", PROJECT, "-DryRun"],
    ] {
        let args: Vec<_> = args.iter().map(|arg| arg.to_string()).collect();
        assert!(matches!(parse(&args), Parsed::Failure(_)));
    }
    for extra in [
        &["-End", "-End"][..],
        &["-DryRun"],
        &["-End", "-DryRun", "-dryrun"],
        &["-End", "-Confirm", HOST],
        &["-End", "-Name", REPO],
        &["-End", "-GiB", "64"],
        &["-End", "-DiscardWork"],
        &["-End", "-Remove", "D", "-Confirm", "demo.windows-amd64:D"],
        &["-End", "-Add", "D", "-GiB", "64"],
        &["-End", "-Grow", "D", "-GiB", "64"],
        &["-End", "-Rename", "D", "-Name", REPO],
    ] {
        let args = ["disk", "-Host", PROJECT, "-Platform", PLATFORM]
            .into_iter()
            .chain(extra.iter().copied())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        assert!(matches!(parse(&args), Parsed::Failure(_)));
    }
}

#[test]
fn no_hold_never_names_or_touches_a_disk_and_dry_run_creates_nothing() {
    for platform in [PLATFORM, LINUX_ARM64, "linux/amd64"] {
        let world = World::new("no-hold", platform, vec![vol(VOLUME, "D", 64)]);
        world.write_leases(NO_LEASES);
        let folder = agentspace_hosts::host_dir_keyed(&world.ctx.home, &world.key);
        assert!(!folder.exists());
        let dry = ["-Quiet", "-DRYRUN", "-end"];
        let ran = world.disk(&dry, 0);
        ran.result.unwrap();
        assert!(ran.lines == ["Nothing would be deleted."]);
        assert!(!folder.exists());
        let lock = take_run_lock(&world.ctx.home, &world.key, "test").unwrap();
        assert!(world.disk(&dry, 0).result.is_err());
        assert!(world.disk(&["-End"], 0).result.is_err());
        drop(lock);
        let ran = world.disk(&["-End"], 0);
        ran.result.unwrap();
        assert!(ran.lines == ["No disk is due to end."]);
        assert!(!folder.join("disks-end.json").exists());
        assert!(world.ec2.calls().is_empty());
        assert!(world.reach.calls().is_empty());
    }
}

use std::cell::RefCell;

const NEXT: &str = "source-files";

fn generation(platform: &str, name: &str, number: u8) -> Value {
    let volume = format!("vol-{number:017x}");
    json!({
        "SnapshotId": format!("snap-{number:017x}"),
        "VolumeId": volume, "VolumeSize": 64, "State": "completed",
        "StartTime": format!("2026-10-0{number}T01:02:00.000Z"),
        "Tags": [
            {"Key":"agentspace-project", "Value":PROJECT},
            {"Key":"agentspace-platform", "Value":platform},
            {"Key":"agentspace-kept", "Value":name},
            {"Key":"agentspace-kept-volume", "Value":volume},
            {"Key":"agentspace-kept-end", "Value":format!("2026-10-0{number}T01:01:00Z")}
        ]
    })
}

/// The volume stand-in handles the machine and stack. Every snapshot change
/// targets a resource of this host, including the call whose answer is lost.
struct Saved<'a> {
    world: &'a World,
    rows: RefCell<Vec<Value>>,
    reads: Cell<usize>,
    hide_on_second_volume_read: Cell<Option<bool>>,
    changed: Cell<usize>,
    lose_reply: Cell<bool>,
    boot_away: bool,
}

impl<'a> Saved<'a> {
    fn new(world: &'a World, rows: Vec<Value>) -> Self {
        Self {
            world,
            rows: RefCell::new(rows),
            reads: Cell::new(0),
            hide_on_second_volume_read: Cell::new(None),
            changed: Cell::new(0),
            lose_reply: Cell::new(false),
            boot_away: false,
        }
    }

    fn disk(&self, args: &[&str]) -> Ran {
        let mut line = vec![
            "disk",
            "-Host",
            PROJECT,
            "-Platform",
            &self.world.key.platform,
        ];
        line.extend(args);
        self.world.run_with(&line, FakeRemote::new(0), self)
    }

    fn retire(&self) -> Ran {
        self.world.write_leases(NO_LEASES);
        let name = self.world.key.host_name();
        self.world.run_with(
            &retire_line(&self.world.key.platform, &name),
            FakeRemote::new(0),
            self,
        )
    }
}

impl Aws for Saved<'_> {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        if call.operation == "describe-volumes" {
            let mut answer = self.world.ec2.call(call)?;
            if let Some(already_read) = self.hide_on_second_volume_read.get() {
                if already_read {
                    return Ok(json!({"Volumes":[]}));
                }
                self.hide_on_second_volume_read.set(Some(true));
            }
            for v in answer["Volumes"].as_array_mut().unwrap() {
                v["CreateTime"] = json!("2026-09-01T01:02:00Z");
            }
            return Ok(answer);
        }
        if call.operation == "describe-stacks" {
            return Ok(
                json!({"Stacks":[{"StackStatus":"CREATE_COMPLETE","Outputs":[{"OutputKey":"InstanceId","OutputValue":INSTANCE}]}]}),
            );
        }
        if call.operation == "describe-instances" {
            let mappings = if self.boot_away {
                json!([])
            } else {
                json!([{"DeviceName":"root","Ebs":{"VolumeId":format!("vol-{:08x}", 91)}}])
            };
            return Ok(json!({"Reservations":[{"Instances":[{
                "InstanceId":INSTANCE,"State":{"Name":*self.world.ec2.instance_state.borrow()},
                "LaunchTime":"2026-09-01T01:02:00Z", "RootDeviceName":"root",
                "Placement":{"AvailabilityZone":ZONE},
                "BlockDeviceMappings":mappings
            }]}]}));
        }
        if call.operation == "describe-snapshots" {
            assert!(call.service == "ec2" && call.region == REGION && call.output == Output::Json);
            assert!(
                call.args
                    .contains(&"Name=tag:agentspace-project,Values=demo")
            );
            assert!(call.args.contains(&"Name=tag-key,Values=agentspace-kept"));
            assert!(call.args.starts_with(&["--owner-ids", "self"]));
            self.reads.set(self.reads.get() + 1);
            return Ok(json!({"Snapshots": *self.rows.borrow()}));
        }
        if !matches!(call.operation, "delete-snapshot" | "create-tags")
            || !call.args.get(1).is_some_and(|id| id.starts_with("snap-"))
        {
            return self.world.ec2.call(call);
        }
        assert!(call.service == "ec2" && call.region == REGION && call.output == Output::Checked);
        assert!(
            agentspace_hosts::run_is_running_keyed(&self.world.ctx.home, &self.world.key).unwrap()
        );
        let mut rows = self.rows.borrow_mut();
        let index = rows
            .iter()
            .position(|s| s["SnapshotId"] == call.args[1])
            .unwrap();
        assert!(rows[index]["Tags"][0]["Value"] == PROJECT);
        assert!(rows[index]["Tags"][1]["Value"] == self.world.key.platform);
        assert!(rows[index]["Tags"].as_array().unwrap().len() == 5);
        if call.operation == "delete-snapshot" {
            assert!(call.args[0] == "--snapshot-id");
            rows.remove(index);
        } else {
            assert!(call.args[0] == "--resources");
            assert!(
                call.args
                    .contains(&"Key=agentspace-kept,Value=source-files")
            );
            rows[index]["Tags"][2]["Value"] = json!(NEXT);
        }
        self.changed.set(self.changed.get() + 1);
        if self.lose_reply.replace(false) {
            return Err(AwsError::Failed("Lost reply".to_string()));
        }
        Ok(json!({}))
    }
}

#[test]
fn list_and_retire_count_each_put_away_disk_once_and_ignore_a_sibling() {
    for (platform, disk, other) in [(PLATFORM, "D", "E"), (LINUX_ARM64, REPO, NEXT)] {
        let world = World::new("list-kept", platform, vec![vol(VOLUME, other, 80)]);
        let mut sibling = generation(platform, disk, 3);
        sibling["Tags"]
            .as_array_mut()
            .unwrap()
            .push(json!({"Key":"agentspace-host", "Value":"build-machine"}));
        let aws = Saved::new(
            &world,
            vec![
                generation(platform, disk, 1),
                generation(platform, disk, 2),
                sibling,
                generation(platform, other, 4),
            ],
        );
        let list = aws.disk(&["-Quiet"]);
        list.result.unwrap();
        assert!(list.lines.len() == 2 && list.lines[0].starts_with(disk));
        assert!(list.lines.iter().any(|line| line.starts_with(disk)
            && line.contains("64 GiB")
            && line.contains("put away")
            && !line.contains("snap-")));
        assert!(
            list.lines
                .iter()
                .any(|line| line.starts_with(other) && line.contains("80 GiB"))
        );
        world.ec2.volumes.borrow_mut().clear();
        let message = aws.retire().refusal();
        assert!(message.contains("64 GiB") && message.contains("put away"));
        assert!(aws.reads.get() == 2 && aws.changed.get() == 0);
        assert!(!world.ec2.calls().iter().any(|c| is_change(c)));
    }
}

#[test]
fn retirement_waits_for_the_kept_disk_even_when_the_boot_disk_is_away() {
    let world = World::new("saved-no-boot", LINUX_ARM64, vec![]);
    *world.ec2.instance_state.borrow_mut() = "stopped".into();
    let mut aws = Saved::new(&world, vec![generation(LINUX_ARM64, REPO, 1)]);
    aws.boot_away = true;
    assert!(aws.retire().refusal().contains("put away"));
    aws.disk(&["-Rename", REPO, "-Name", NEXT]).result.unwrap();
    assert!(aws.retire().refusal().contains(NEXT));
    let confirm = format!("{PROJECT}:{NEXT}");
    aws.disk(&["-Remove", NEXT, "-Confirm", &confirm, "-DiscardWork"])
        .result
        .unwrap();
    assert!(aws.rows.borrow().is_empty() && aws.changed.get() == 2);
    assert!(!world.ec2.calls().iter().any(|c| is_change(c)));
    // The ordinary retire stand-in handles stack deletion once the inventory is clear.
    world
        .run_line(&retire_line(LINUX_ARM64, PROJECT), 0)
        .result
        .unwrap();
}

#[test]
fn a_boot_snapshot_with_kept_tags_cannot_be_removed() {
    let world = World::new("saved-boot", LINUX_ARM64, vec![]);
    *world.ec2.instance_state.borrow_mut() = "stopped".into();
    let mut row = generation(LINUX_ARM64, REPO, 1);
    row["Tags"]
        .as_array_mut()
        .unwrap()
        .push(json!({"Key":"agentspace-boot","Value":PROJECT}));
    let mut aws = Saved::new(&world, vec![row]);
    aws.boot_away = true;
    let confirm = format!("{PROJECT}:{REPO}");
    assert!(
        aws.disk(&["-Remove", REPO, "-Confirm", &confirm, "-DiscardWork"])
            .result
            .is_err()
    );
    assert!(aws.changed.get() == 0 && aws.rows.borrow().len() == 1);
    assert!(!world.ec2.calls().iter().any(|c| is_change(c)));
}

#[test]
fn a_bad_inventory_blocks_every_action_before_the_first_change() {
    let world = World::new(
        "bad-inventory",
        LINUX_ARM64,
        vec![vol(VOLUME, REPO, 64).on(INSTANCE, "attached")],
    );
    let mut bad = generation(LINUX_ARM64, REPO, 1);
    bad["Tags"]
        .as_array_mut()
        .unwrap()
        .push(json!({"Key":"agentspace-project", "Value":"other"}));
    let aws = Saved::new(&world, vec![bad]);
    let confirm = format!("{PROJECT}:{REPO}");
    for args in [
        &[][..],
        &["-Add", NEXT, "-GiB", "64"],
        &["-Rename", REPO, "-Name", NEXT],
        &["-Remove", REPO, "-Confirm", &confirm, "-DiscardWork"],
    ] {
        let ran = aws.disk(args);
        assert!(ran.result.is_err() && ran.ssh.is_empty());
    }
    assert!(aws.retire().result.is_err());
    assert!(aws.reads.get() == 5 && aws.changed.get() == 0);
    assert!(!world.ec2.calls().iter().any(|c| is_change(c)));
}

#[test]
fn a_kept_name_cannot_be_taken_by_an_add_or_rename() {
    let world = World::new(
        "kept-name",
        LINUX_ARM64,
        vec![vol(VOLUME, REPO, 64).on(INSTANCE, "attached")],
    );
    let aws = Saved::new(&world, vec![generation(LINUX_ARM64, NEXT, 1)]);
    assert!(aws.disk(&["-Rename", REPO, "-Name", NEXT]).result.is_err());
    assert!(aws.disk(&["-Add", NEXT, "-GiB", "64"]).result.is_err());
    assert!(aws.changed.get() == 0);
    assert!(!world.ec2.calls().iter().any(|c| is_change(c)));
}

#[test]
fn manual_removal_needs_discard_on_linux_and_never_leaves_a_generation_behind() {
    for (platform, disk) in [(PLATFORM, "D"), (LINUX_ARM64, REPO)] {
        let world = World::new("remove-kept", platform, vec![]);
        *world.ec2.instance_state.borrow_mut() = "stopped".into();
        let aws = Saved::new(
            &world,
            vec![generation(platform, disk, 2), generation(platform, disk, 1)],
        );
        let confirm = format!("{}:{disk}", world.key.host_name());
        let mut remove = vec!["-Remove", disk, "-Confirm", &confirm];
        if platform != PLATFORM {
            assert!(aws.disk(&remove).refusal().contains("-DiscardWork"));
            assert!(aws.changed.get() == 0);
            remove.push("-DiscardWork");
        }
        aws.lose_reply.set(true);
        assert!(aws.disk(&remove).result.is_err());
        assert!(
            aws.rows.borrow().len() == 1
                && aws.rows.borrow()[0]["StartTime"] == "2026-10-02T01:02:00.000Z"
        );
        aws.disk(&remove).result.unwrap();
        aws.disk(&remove).result.unwrap();
        assert!(aws.changed.get() == 2 && aws.rows.borrow().is_empty());
        assert!(!world.ec2.calls().iter().any(|c| is_change(c)));
    }
}

#[test]
fn rename_of_a_put_away_disk_survives_a_lost_reply_and_leaves_no_old_name() {
    let world = World::new("rename-kept", LINUX_ARM64, vec![]);
    *world.ec2.instance_state.borrow_mut() = "stopped".into();
    let aws = Saved::new(&world, vec![generation(LINUX_ARM64, REPO, 1)]);
    let rename = ["-Rename", REPO, "-Name", NEXT];
    aws.lose_reply.set(true);
    assert!(aws.disk(&rename).result.is_err());
    aws.disk(&rename).result.unwrap();
    assert!(aws.changed.get() == 1);
    let ran = aws.disk(&[]);
    ran.result.unwrap();
    assert!(ran.lines.len() == 1 && ran.lines[0].starts_with(NEXT));
}

#[test]
fn a_dry_run_holds_the_existing_lock_until_it_finishes() {
    let world = World::windows("dry-lock", vec![]);
    let home = &world.ctx.home;
    let key = &world.key;
    assert!(
        agentspace_hosts::existing_run_lock_keyed(home, key)
            .unwrap()
            .is_none()
    );
    assert!(!agentspace_hosts::host_dir_keyed(home, key).exists());
    drop(take_run_lock(home, key, "test").unwrap());
    let lock = agentspace_hosts::existing_run_lock_keyed(home, key)
        .unwrap()
        .unwrap();
    assert!(take_run_lock(home, key, "test").is_err());
    drop(lock);
    world.disk(&["-End", "-DryRun"], 0).result.unwrap();
    assert!(take_run_lock(home, key, "test").is_ok());
}

#[test]
fn no_saved_disk_changes_while_a_machine_can_be_bringing_it_back() {
    for state in ["pending", "running", "stopping"] {
        let world = World::new("saved-running", LINUX_ARM64, vec![]);
        *world.ec2.instance_state.borrow_mut() = state.into();
        let aws = Saved::new(&world, vec![generation(LINUX_ARM64, REPO, 1)]);
        let confirm = format!("{PROJECT}:{REPO}");
        assert!(
            aws.disk(&["-Remove", REPO, "-Confirm", &confirm, "-DiscardWork"])
                .result
                .is_err()
        );
        assert!(aws.disk(&["-Rename", REPO, "-Name", NEXT]).result.is_err());
        assert!(aws.changed.get() == 0 && aws.rows.borrow().len() == 1);
        assert!(!world.ec2.calls().iter().any(|c| is_change(c)));
    }
}

#[test]
fn rename_waits_for_one_latest_complete_generation_with_no_volume() {
    let world = World::new("saved-two", LINUX_ARM64, vec![vol(VOLUME, REPO, 64)]);
    *world.ec2.instance_state.borrow_mut() = "stopped".into();
    let aws = Saved::new(
        &world,
        vec![
            generation(LINUX_ARM64, REPO, 1),
            generation(LINUX_ARM64, REPO, 2),
        ],
    );
    let rename = ["-Rename", REPO, "-Name", NEXT];
    assert!(aws.disk(&rename).result.is_err());
    world.ec2.volumes.borrow_mut().clear();
    for state in ["pending", "error"] {
        aws.rows.borrow_mut()[1]["State"] = json!(state);
        assert!(aws.disk(&rename).result.is_err());
    }
    assert!(aws.changed.get() == 0);
    aws.rows.borrow_mut()[1]["State"] = json!("completed");
    aws.lose_reply.set(true);
    assert!(aws.disk(&rename).result.is_err());
    assert!(
        aws.rows.borrow().len() == 1
            && aws.rows.borrow()[0]["StartTime"] == "2026-10-02T01:02:00.000Z"
    );
    aws.disk(&rename).result.unwrap();
    assert!(aws.changed.get() == 2 && aws.rows.borrow()[0]["Tags"][2]["Value"] == NEXT);
}

#[test]
fn a_volume_outlives_every_generation_during_an_explicit_remove() {
    let world = World::windows(
        "remove-generation",
        vec![vol(VOLUME, "D", 64).tagged("agentspace-platform", PLATFORM)],
    );
    *world.ec2.instance_state.borrow_mut() = "stopped".into();
    let aws = Saved::new(
        &world,
        vec![generation(PLATFORM, "D", 1), generation(PLATFORM, "D", 2)],
    );
    for count in [1, 0] {
        aws.lose_reply.set(true);
        assert!(aws.disk(REMOVE).result.is_err());
        assert!(aws.rows.borrow().len() == count && world.volumes()[0].state == "available");
    }
    aws.disk(REMOVE).result.unwrap();
    assert!(aws.changed.get() == 2 && world.volumes()[0].state == "deleting");
}

#[test]
fn a_lost_volume_read_never_creates_a_blank_disk_or_deletes_a_snapshot() {
    for remove in [false, true] {
        let world = World::windows(
            "hidden-volume",
            vec![vol(VOLUME, "D", 64).tagged("agentspace-platform", PLATFORM)],
        );
        let aws = Saved::new(&world, vec![generation(PLATFORM, "D", 1)]);
        aws.hide_on_second_volume_read.set(Some(false));
        let ran = if remove {
            *world.ec2.instance_state.borrow_mut() = "stopped".into();
            aws.disk(REMOVE)
        } else {
            aws.disk(&["-Add", "D", "-GiB", "64"])
        };
        assert!(ran.result.is_err() && ran.ssh.is_empty());
        assert!(aws.changed.get() == 0);
        let calls = world.ec2.calls();
        assert!(
            calls
                .iter()
                .filter(|s| s.contains("describe-volumes"))
                .count()
                == 2
        );
        assert!(!calls.iter().any(|s| is_change(s)));
    }
}

#[test]
fn a_running_host_cannot_lose_a_kept_volume_or_its_snapshot() {
    let world = World::windows(
        "kept-running",
        vec![vol(VOLUME, "D", 64).tagged("agentspace-platform", PLATFORM)],
    );
    let aws = Saved::new(&world, vec![generation(PLATFORM, "D", 1)]);
    assert!(aws.disk(REMOVE).result.is_err());
    assert!(aws.changed.get() == 0 && !world.ec2.calls().iter().any(|s| is_change(s)));
    *world.ec2.instance_state.borrow_mut() = "stopped".into();
    world.ec2.volumes.borrow_mut()[0].more_tags.clear();
    assert!(aws.disk(REMOVE).result.is_err());
    assert!(aws.changed.get() == 0 && !world.ec2.calls().iter().any(|s| is_change(s)));
}
