//! `disk` against stand-ins (docs/operator.md, disk; D206 E2 to E5, D209 X7 to X14, D219), and `retire`'s
//! refusal of a host that has a disk. Every test runs in a throwaway home, over agentspace-sync's
//! stand-in for EC2; the host's own part is a stand-in ssh's exit code. What makes or raises a disk is
//! tested where it is, in agentspace-sync, and here as far as `-Add` reaches it.

#[path = "../../../agentspace-sync/src/disks_ec2_stand_in.rs"]
mod ec2_stand_in;
mod kept;
mod named;

use std::cell::Cell;

use agentspace_ca::CaEnv;
use agentspace_hosts::{Host, HostState, Hosts, LINUX_ARM64, hosts_path};
use agentspace_operator_api::{Aws, AwsError, Call, Context, Output};
use serde_json::{Value, json};

use super::*;
use crate::testing::{FakeClock, FakeReach, FakeRemote, FakeSay, StandinSeam, TempHome};
use crate::{Outcome, Parsed, dispatch, parse};
use ec2_stand_in::{
    Ec2, INSTANCE, OTHER, PROJECT, REGION, SECOND, Stop, VOLUME, Vol, ZONE, is_change, refusal, vol,
};

const PLATFORM: &str = "windows/amd64";
const HOST: &str = "demo.windows-amd64";

const READ: &str = "ec2 describe-volumes --filters Name=tag:agentspace-project,Values=demo Name=tag:agentspace-platform,Values=windows/amd64";
const CREATE: &str = "ec2 create-volume --availability-zone eu-west-3b --volume-type gp3 --size 200 --iops 3000 --throughput 125 --encrypted --tag-specifications ResourceType=volume,Tags=[{Key=Name,Value=demo.windows-amd64-D},{Key=agentspace-project,Value=demo},{Key=agentspace-platform,Value=windows/amd64},{Key=agentspace-letter,Value=D}]";
const ATTACH: &str = "ec2 attach-volume --volume-id vol-0a40b1c2d3e4f5a60 --instance-id i-0123456789abcdef0 --device xvdf";
const DETACH: &str = "ec2 detach-volume --volume-id vol-0a40b1c2d3e4f5a60";
const DELETE: &str = "ec2 delete-volume --volume-id vol-0a40b1c2d3e4f5a60";
const INSTANCES: &str = "ec2 describe-instances --instance-ids i-0123456789abcdef0";
const STACK: &str =
    "cloudformation describe-stacks --stack-name agentspace-windows-amd64-host-demo";

const ADD: &[&str] = &["-Add", "D", "-GiB", "200"];
const REMOVE: &[&str] = &["-Remove", "D", "-Confirm", "demo.windows-amd64:D"];

struct World {
    key: HostKey,
    home: TempHome,
    ctx: Context,
    ca_env: CaEnv,
    ec2: Ec2,
    clock: FakeClock,
    reach: FakeReach,
}

/// What one run did: how it ended, what it printed, and the ssh commands it ran.
struct Ran {
    result: Result<(), Failure>,
    lines: Vec<String>,
    ssh: Vec<String>,
}

impl Ran {
    fn refusal(self) -> String {
        self.result.expect_err("a refusal").message
    }
}

impl World {
    fn new(name: &str, platform: &str, volumes: Vec<Vol>) -> World {
        let home = TempHome::new(name);
        let ctx = home.ctx();
        let key = HostKey::new(PROJECT, platform);
        let mut record = Host::new(&key, HostState::Ready);
        record.instance_id = Some(INSTANCE.to_string());
        record.instance_type = Some("m8a.4xlarge".to_string());
        record.region = Some(REGION.to_string());
        let held = agentspace_hosts::lock(&ctx.home).unwrap();
        agentspace_hosts::write(
            &ctx.home,
            &Hosts {
                hosts: vec![record],
            },
            &held,
        )
        .unwrap();
        drop(held);
        let platform = platform_name(platform);
        World {
            key,
            home,
            ctx,
            ca_env: CaEnv::default(),
            ec2: Ec2::new(platform, volumes),
            clock: FakeClock::new(),
            reach: FakeReach::default().with_seam(StandinSeam {
                platform,
                grow_fails: false,
                patch_check: false,
            }),
        }
    }

    fn windows(name: &str, volumes: Vec<Vol>) -> World {
        World::new(name, PLATFORM, volumes)
    }

    fn run_line(&self, line: &[&str], exit: i32) -> Ran {
        self.run_over(line, FakeRemote::new(exit))
    }

    fn run_over(&self, line: &[&str], remote: FakeRemote) -> Ran {
        self.run_with(line, remote, &self.ec2)
    }

    fn run_with(&self, line: &[&str], remote: FakeRemote, aws: &dyn Aws) -> Ran {
        let args: Vec<String> = line.iter().map(|s| s.to_string()).collect();
        let request = match parse(&args) {
            Parsed::Run(request) => request,
            other => panic!("{other:?}"),
        };
        let say = FakeSay::new(request.quiet);
        let result = dispatch(
            &request,
            &Parts {
                ctx: &self.ctx,
                ca_env: &self.ca_env,
                say: &say,
                report: &say,
                aws,
                remote: &remote,
                clock: &self.clock,
                reach: &self.reach,
            },
        )
        .map(|outcome| assert_eq!(outcome, Outcome::Done));
        let ssh = remote
            .calls
            .borrow()
            .iter()
            .map(|(options, command)| {
                let command = command.clone().unwrap();
                let alias = self.key.operator_alias();
                let mut want = vec!["-o", "ClearAllForwardings=yes"];
                // A release with no look alone goes on when the host does not answer, so its ssh ends by itself.
                if command.ends_with(" true]") || command.contains("--discard-work") {
                    want.extend(["-o", "ConnectTimeout=120"]);
                }
                want.push(&alias);
                assert_eq!(options, &want);
                command
            })
            .collect();
        Ran {
            result,
            lines: say.lines(),
            ssh,
        }
    }

    fn disk(&self, rest: &[&str], exit: i32) -> Ran {
        self.disk_over(rest, FakeRemote::new(exit))
    }

    fn disk_over(&self, rest: &[&str], remote: FakeRemote) -> Ran {
        let mut line = vec!["disk", "-Host", PROJECT, "-Platform", &self.key.platform];
        line.extend(rest);
        self.run_over(&line, remote)
    }

    fn write_leases(&self, leases: &str) {
        std::fs::create_dir_all(self.ctx.home.join(".agentspace")).unwrap();
        std::fs::write(
            self.ctx.home.join(".agentspace").join("leases.json"),
            leases,
        )
        .unwrap();
    }

    fn volumes(&self) -> Vec<Vol> {
        self.ec2.volumes.borrow().clone()
    }
}

const SET_UP: &str = "remote-form[set-up vol-0a40b1c2d3e4f5a60 D 200]";
const RELEASE: &str = "remote-form[release vol-0a40b1c2d3e4f5a60]";

/// The platform as the seam holds it.
fn platform_name(platform: &str) -> &'static str {
    crate::PLATFORMS
        .into_iter()
        .find(|name| *name == platform)
        .unwrap()
}

// ---- The list ------------------------------------------------------------------------------------

#[test]
fn the_list_is_one_read_in_letter_order_whatever_quiet_says() {
    let w = World::windows(
        "disk-list",
        vec![
            vol(SECOND, "E", 64),
            vol("vol-0c", "G", 32).state("creating"),
            vol("vol-0d", "F", 32).state("deleting"),
            vol(VOLUME, "D", 200).on(INSTANCE, "attached"),
        ],
    );
    for rest in [&[][..], &["-Quiet"]] {
        let ran = w.disk(rest, 0);
        ran.result.unwrap();
        assert_eq!(
            ran.lines,
            [
                "D:        200 GiB gp3, 16000 IOPS, 1000 MiB/s (vol-0a40b1c2d3e4f5a60), attached",
                "E:        64 GiB gp3, 16000 IOPS, 1000 MiB/s (vol-0b51c2d3e4f5a6071), not attached",
                if rest.is_empty() {
                    "G:        32 GiB gp3, 16000 IOPS, 1000 MiB/s (vol-0c), creating"
                } else {
                    "G:        32 GiB gp3, 16000 IOPS, 1000 MiB/s (vol-0c), not attached"
                },
            ]
        );
        assert_eq!(w.ec2.calls(), [READ]);
    }
    assert_eq!(*w.ec2.regions.borrow(), [REGION, REGION]);
    assert_eq!(*w.ec2.outputs.borrow(), [Output::Json, Output::Json]);
    assert!(w.reach.calls().is_empty(), "The list signs for no host");
}

#[test]
fn a_host_with_no_disk_lists_none_and_a_project_with_no_host_lists_nothing() {
    let w = World::windows("disk-list-none", vec![]);
    assert_eq!(w.disk(&[], 0).lines, ["Disks     none"]);
    let w = World::new("disk-no-host", LINUX_ARM64, vec![]);
    assert_eq!(
        w.run_line(&["disk", "-Host", PROJECT, "-Platform", PLATFORM], 0)
            .refusal(),
        "agentspace: Project 'demo.windows-amd64' has no host; provision -Host demo -Platform windows/amd64 makes one."
    );
    assert!(w.ec2.calls().is_empty());
}

#[test]
fn a_boot_volume_with_data_tags_cannot_be_removed() {
    for key in [
        "agentspace-boot",
        "agentspace-boot-machine",
        "agentspace-boot-launch",
    ] {
        let world = World::windows("disk-boot", vec![vol(VOLUME, "D", 64).tagged(key, "")]);
        assert!(
            world
                .disk(REMOVE, 0)
                .refusal()
                .contains("unambiguous data disk tags")
        );
        assert!(!world.ec2.calls().iter().any(|c| is_change(c)));
    }
}

#[test]
fn an_answer_that_lacks_a_member_or_names_no_volume_fails_before_it_is_used() {
    let sound = json!({
        "VolumeId": VOLUME, "Size": 200, "State": "available", "AvailabilityZone": ZONE,
        "Attachments": [], "Tags": [{"Key": "agentspace-letter", "Value": "D"}],
    });
    let with = |member: &str, value: Value| {
        let mut volume = sound.clone();
        volume[member] = value;
        json!({"Volumes": [volume]})
    };
    for (answer, path) in [
        (json!({}), "Volumes"),
        (with("VolumeId", Value::Null), "Volumes[0].VolumeId"),
        (with("VolumeId", json!("vol-")), "Volumes[0].VolumeId"),
        (with("VolumeId", json!("vol-0a; x")), "Volumes[0].VolumeId"),
        (with("VolumeId", json!("i-0a")), "Volumes[0].VolumeId"),
        (with("Size", json!("200")), "Volumes[0].Size"),
        (with("State", Value::Null), "Volumes[0].State"),
        (with("Tags", json!([])), "Volumes[0].Tags agentspace-letter"),
        (
            with("Tags", json!([{"Key": "agentspace-letter", "Value": "C"}])),
            "Volumes[0].Tags agentspace-letter",
        ),
        (
            with("Attachments", json!([{"State": "attached"}])),
            "Volumes[0].Attachments[0].InstanceId",
        ),
    ] {
        for rest in [&[][..], ADD, &["-Grow", "D", "-GiB", "1"], REMOVE] {
            let w = World::windows("disk-unexpected", vec![]);
            *w.ec2.answer.borrow_mut() = Some(answer.clone());
            let ran = w.disk(rest, 0);
            assert!(ran.ssh.is_empty());
            assert_eq!(
                ran.refusal(),
                format!("agentspace: Unexpected answer from ec2 describe-volumes: no {path}.")
            );
            assert!(!w.ec2.calls().iter().any(|c| is_change(c)), "{rest:?}");
        }
    }
}

// ---- -Add ----------------------------------------------------------------------------------------

#[test]
fn an_add_makes_attaches_and_sets_a_disk_up_in_that_order() {
    let w = World::windows("disk-add", vec![]);
    let ran = w.disk(ADD, 0);
    ran.result.unwrap();
    assert_eq!(
        w.ec2.calls(),
        [
            INSTANCES, STACK, READ, CREATE, READ, READ, ATTACH, READ, READ
        ]
    );
    assert_eq!(
        ran.lines,
        [
            "Making disk D: of 200 GiB for 'demo.windows-amd64'...",
            "Attaching disk D:...",
            "Setting disk D: up on the host...",
            "Disk D: is ready on 'demo.windows-amd64'.",
        ]
    );
    assert_eq!(ran.ssh, [SET_UP]);
    assert_eq!(w.reach.calls(), ["access key:demo.windows-amd64"]);
    assert_eq!(*w.clock.slept.borrow(), [PAUSE, PAUSE]);
    assert!(w.ec2.regions.borrow().iter().all(|r| r == REGION));
    assert_eq!(w.ec2.outputs.borrow()[3], Output::Checked);
    // Run again, it changes nothing: the host's part alone runs.
    let ran = w.disk(ADD, 0);
    ran.result.unwrap();
    assert_eq!(w.ec2.calls(), [INSTANCES, STACK, READ]);
    assert_eq!(ran.ssh, [SET_UP]);
}

#[test]
fn an_add_raises_the_disk_that_is_there_to_the_size_asked_and_changes_nothing_else() {
    let w = World::windows(
        "disk-add-raise",
        vec![vol(VOLUME, "D", 100).on(INSTANCE, "attached")],
    );
    let ran = w.disk(&["-Add", "d", "-GiB", "200"], 0);
    ran.result.unwrap();
    assert_eq!(
        w.ec2.calls().last().unwrap(),
        "ec2 modify-volume --volume-id vol-0a40b1c2d3e4f5a60 --size 200"
    );
    assert_eq!(ran.ssh, [SET_UP]);
}

#[test]
fn an_add_and_a_grow_are_refused_on_a_host_that_is_not_running() {
    for rest in [ADD, &["-Grow", "D", "-GiB", "1"]] {
        let w = World::windows("disk-stopped-host", vec![vol(VOLUME, "D", 200)]);
        *w.ec2.instance_state.borrow_mut() = "stopped".to_string();
        assert_eq!(
            w.disk(rest, 0).refusal(),
            "agentspace: Host 'demo.windows-amd64' is not running, so no disk was changed; take a lease first, then run this again."
        );
        assert_eq!(w.ec2.calls(), [INSTANCES]);
    }
}

#[test]
fn every_change_is_refused_while_another_run_holds_the_hosts_lock_and_the_list_is_not() {
    let w = World::windows("disk-lock", vec![]);
    let key = HostKey::new(PROJECT, PLATFORM);
    let held = agentspace_hosts::try_run_lock_keyed(&w.ctx.home, &key)
        .unwrap()
        .unwrap();
    for rest in [ADD, &["-Grow", "D", "-GiB", "1"], REMOVE] {
        assert_eq!(
            w.disk(rest, 0).refusal(),
            "agentspace: A provisioning run or deploy for 'demo.windows-amd64' is already running; no disk was changed."
        );
    }
    assert!(w.ec2.calls().is_empty());
    w.disk(&[], 0).result.unwrap();
    drop(held);
    w.disk(ADD, 0).result.unwrap();
}

// ---- -Grow ---------------------------------------------------------------------------------------

#[test]
fn a_grow_adds_and_its_host_step_is_the_adds_with_the_new_total() {
    let w = World::windows(
        "disk-grow",
        vec![vol(VOLUME, "D", 200).on(INSTANCE, "attached")],
    );
    let ran = w.disk(&["-Grow", "d", "-GiB", "64"], 0);
    ran.result.unwrap();
    assert_eq!(
        w.ec2.calls(),
        [
            INSTANCES,
            STACK,
            READ,
            "ec2 modify-volume --volume-id vol-0a40b1c2d3e4f5a60 --size 264"
        ]
    );
    assert_eq!(ran.lines[0], "Growing disk D: from 200 to 264 GiB...");
    assert_eq!(ran.ssh, ["remote-form[set-up vol-0a40b1c2d3e4f5a60 D 264]"]);
}

#[test]
fn a_grow_whose_host_step_failed_is_finished_by_an_add_of_the_new_size() {
    let not_grown = "agentspace: Disk D: is already 264 GiB, but its file system was not grown; do not grow it again. Run 'agentspace-operator disk -Host demo -Platform windows/amd64 -Add D -GiB 264' to finish.";
    let w = World::windows(
        "disk-grow-host",
        vec![vol(VOLUME, "D", 200).on(INSTANCE, "attached")],
    );
    assert_eq!(
        w.disk(&["-Grow", "D", "-GiB", "64"], 1).refusal(),
        not_grown
    );
    w.ec2.calls();
    let ran = w.disk(&["-Add", "D", "-GiB", "264"], 0);
    ran.result.unwrap();
    assert_eq!(w.ec2.calls(), [INSTANCES, STACK, READ]);
    assert_eq!(ran.ssh, ["remote-form[set-up vol-0a40b1c2d3e4f5a60 D 264]"]);

    // One that could not even sign for the host says the same, after the cause.
    let mut w = World::windows(
        "disk-grow-sign",
        vec![vol(VOLUME, "D", 200).on(INSTANCE, "attached")],
    );
    w.reach = w.reach.failing("access", "agentspace: No certificate.");
    let ran = w.disk(&["-Grow", "D", "-GiB", "64", "-Quiet"], 0);
    assert_eq!(ran.lines, ["agentspace: No certificate."]);
    assert_eq!(ran.refusal(), not_grown);
}

/// The line gives the size the disk has and nothing after it, and the disk keeps the speed it has.
#[test]
fn a_line_that_adds_a_disk_again_never_raises_it() {
    for (iops, mbps) in [(16_000, 1_000), (3_000, 125), (100, 10)] {
        let volume = || vol(VOLUME, "D", 200).speed(iops, mbps);
        let line = |platform, gib| {
            format!("agentspace-operator disk -Host demo -Platform {platform} -Add D -GiB {gib}")
        };
        let again = |w: &World, text: &str| {
            let (_, line) = text.split_once("agentspace-operator ").unwrap();
            let line: Vec<&str> = line.split_once('\'').unwrap().0.split(' ').collect();
            w.ec2.calls();
            w.run_line(&line, 0).result.unwrap();
            assert!(!w.ec2.calls().iter().any(|c| c.contains("modify-volume")));
        };

        // Not attached, so not grown, and on Linux not removed.
        let w = World::windows("disk-line-grow", vec![volume()]);
        let text = w.disk(&["-Grow", "D", "-GiB", "1"], 0).refusal();
        assert!(
            text.contains(&format!("run '{}' first", line(PLATFORM, 200))),
            "{text}"
        );
        again(&w, &text);
        let w = World::new("disk-line-remove", LINUX_ARM64, vec![volume()]);
        let text = linux_remove(&w, &[], 0).refusal();
        assert!(
            text.contains(&format!("run '{}', then", line(LINUX_ARM64, 200))),
            "{text}"
        );
        again(&w, &text);

        // Grown, and its host's step failed.
        let w = World::windows("disk-line-grown", vec![volume().on(INSTANCE, "attached")]);
        let text = w.disk(&["-Grow", "D", "-GiB", "64"], 1).refusal();
        assert!(
            text.contains(&format!("Run '{}' to finish", line(PLATFORM, 264))),
            "{text}"
        );
        again(&w, &text);
    }
}

#[test]
fn a_grow_that_aws_refuses_says_why_and_nothing_follows_it() {
    for (code, message) in [
        (
            "IncorrectModificationState",
            "agentspace: AWS is still making its last change of disk D: of 'demo.windows-amd64', which can take hours, so nothing was changed; that change may be this growth, so see the disk's size with 'agentspace-operator disk -Host demo -Platform windows/amd64' once it has finished, before you grow it again.".to_string(),
        ),
        (
            "VolumeModificationRateExceeded",
            format!("agentspace: AWS allows four changes of a disk in 24 hours, and disk D: of 'demo.windows-amd64' has had them, so nothing was changed; run the same command again later. AWS said: {}", refusal("VolumeModificationRateExceeded")),
        ),
        ("Unsupported", format!("agentspace: {}", refusal("Unsupported"))),
    ] {
        let w = World::windows(
            "disk-grow-aws",
            vec![vol(VOLUME, "D", 200).on(INSTANCE, "attached")],
        );
        let answer = Err(AwsError::Failed(refusal(code)));
        w.ec2.answers.borrow_mut().push(("ec2 modify-volume".to_string(), answer));
        let ran = w.disk(&["-Grow", "D", "-GiB", "64"], 0);
        assert!(ran.ssh.is_empty());
        assert_eq!(ran.lines, ["Growing disk D: from 200 to 264 GiB..."]);
        assert_eq!(ran.refusal(), message);
        assert_eq!(w.ec2.calls().len(), 4);
    }
}

#[test]
fn a_grow_that_cannot_be_is_refused_before_any_change() {
    for (volumes, gib, message) in [
        (
            vec![],
            "1",
            "agentspace: Host 'demo.windows-amd64' has no disk D:; disk -Add D makes one.",
        ),
        (
            vec![vol(VOLUME, "D", 200)],
            "1",
            "agentspace: Disk D: of 'demo.windows-amd64' is not attached to it, so it was not grown; run 'agentspace-operator disk -Host demo -Platform windows/amd64 -Add D -GiB 200' first.",
        ),
        (
            vec![vol(VOLUME, "D", 200).on(INSTANCE, "attached")],
            "16185",
            "agentspace: Disk D: is 200 GiB and would be 16385 GiB, more than the 16384 GiB a disk can be; nothing was changed.",
        ),
    ] {
        let w = World::windows("disk-grow-refused", volumes);
        assert_eq!(w.disk(&["-Grow", "D", "-GiB", gib], 0).refusal(), message);
        assert_eq!(w.ec2.calls(), [INSTANCES, STACK, READ]);
    }
}

#[test]
fn a_grow_of_a_linux_letter_that_is_not_there_names_no_add_that_would_be_refused() {
    let w = World::new("disk-grow-linux-letter", LINUX_ARM64, vec![]);
    assert_eq!(
        w.disk(&["-Grow", "D", "-GiB", "1"], 0).refusal(),
        "agentspace: Host 'demo' has no disk D:; disk -Add makes one, by a name."
    );
    assert_eq!(
        w.disk(&["-Grow", "git-repo", "-GiB", "1"], 0).refusal(),
        "agentspace: Host 'demo' has no disk git-repo; disk -Add git-repo makes one."
    );
}

// ---- -Remove -------------------------------------------------------------------------------------

#[test]
fn a_remove_releases_detaches_waits_and_deletes_in_that_order() {
    let w = World::windows(
        "disk-remove",
        vec![
            vol(VOLUME, "D", 200).on(INSTANCE, "attached"),
            vol(SECOND, "E", 64).on(INSTANCE, "attached"),
        ],
    );
    let ran = w.disk(REMOVE, 0);
    ran.result.unwrap();
    assert_eq!(
        w.ec2.calls(),
        [READ, INSTANCES, STACK, DETACH, READ, READ, DELETE]
    );
    assert_eq!(ran.ssh, [RELEASE]);
    assert_eq!(
        ran.lines,
        [
            "Removing disk D: and everything on it...",
            "Disk D: of 'demo.windows-amd64' is gone.",
        ]
    );
    // Run again there is nothing to remove, whether the volume still shows as going or not.
    for _ in 0..2 {
        let ran = w.disk(REMOVE, 0);
        ran.result.unwrap();
        assert_eq!(
            ran.lines,
            ["Host 'demo.windows-amd64' has no disk D:; there is nothing to remove."]
        );
        assert_eq!(w.ec2.calls(), [READ]);
    }
    assert_eq!(w.volumes().len(), 1, "The other disk is left");
}

#[test]
fn a_remove_from_a_host_that_is_not_running_signs_for_no_host() {
    let w = World::windows(
        "disk-remove-stopped",
        vec![vol(VOLUME, "D", 200).on(INSTANCE, "attached")],
    );
    *w.ec2.instance_state.borrow_mut() = "stopped".to_string();
    let ran = w.disk(REMOVE, 1);
    ran.result.unwrap();
    assert!(ran.ssh.is_empty() && w.reach.calls().is_empty());
    assert_eq!(
        w.ec2.calls(),
        [READ, INSTANCES, STACK, DETACH, READ, READ, DELETE]
    );
}

#[test]
fn a_remove_of_a_disk_that_is_attached_to_nothing_deletes_it_at_once() {
    for state in ["available", "error"] {
        let w = World::windows("disk-remove-free", vec![vol(VOLUME, "D", 200).state(state)]);
        w.disk(REMOVE, 1).result.unwrap();
        assert_eq!(w.ec2.calls(), [READ, STACK, DELETE], "{state}");
    }
}

#[test]
fn a_remove_stopped_at_any_call_is_finished_by_the_same_command() {
    for at in 0..7 {
        for stop in [Stop::Before(at), Stop::After(at)] {
            let w = World::windows(
                "disk-remove-stopped-at",
                vec![vol(VOLUME, "D", 200).on(INSTANCE, "attached")],
            );
            w.ec2.stop.set(Some(stop));
            assert!(w.disk(REMOVE, 0).result.is_err(), "{stop:?}");
            w.ec2.stop.set(None);
            w.ec2.calls();
            w.disk(REMOVE, 0).result.unwrap();
            assert!(
                w.volumes().iter().all(|v| v.state == "deleting"),
                "{stop:?}"
            );
        }
    }
}

#[test]
fn a_disk_the_host_did_not_let_go_of_is_neither_detached_nor_deleted() {
    let w = World::windows(
        "disk-remove-held",
        vec![vol(VOLUME, "D", 200).on(INSTANCE, "attached")],
    );
    let ran = w.disk(REMOVE, 1);
    assert!(ran.lines.is_empty());
    assert_eq!(
        ran.refusal(),
        "agentspace: The host did not let go of disk D:, so it was not removed. Stop the host with down, then run this again."
    );
    assert_eq!(w.ec2.calls(), [READ, INSTANCES, STACK]);
}

#[test]
fn a_detach_that_is_not_read_as_finished_is_never_followed_by_a_delete() {
    let w = World::windows(
        "disk-remove-stuck",
        vec![vol(VOLUME, "D", 200).on(INSTANCE, "attached")],
    );
    w.ec2.stuck.set(true);
    let stuck = "agentspace: Waited 5 minutes for disk D: of 'demo.windows-amd64' to be detached, and it is not; running the same command again goes on from there.";
    assert_eq!(w.disk(REMOVE, 0).refusal(), stuck);
    let calls = w.ec2.calls();
    assert_eq!(calls[..4], [READ, INSTANCES, STACK, DETACH]);
    assert!(calls[4..].iter().all(|c| c == READ), "{calls:?}");
    // A rerun asks for no second detach, and still deletes nothing.
    assert_eq!(w.disk(REMOVE, 0).refusal(), stuck);
    let calls = w.ec2.calls();
    assert_eq!(calls[..2], [READ, STACK]);
    assert!(calls[2..].iter().all(|c| c == READ), "{calls:?}");
    // Once it is finished, the same command deletes the disk.
    w.ec2.stuck.set(false);
    w.disk(REMOVE, 0).result.unwrap();
    assert_eq!(w.ec2.calls(), [READ, STACK, READ, DELETE]);
}

// ---- retire (E5) ---------------------------------------------------------------------------------

const RETIRE: &[&str] = &[
    "retire",
    "-Host",
    PROJECT,
    "-Platform",
    PLATFORM,
    "-Confirm",
    HOST,
];
const NO_LEASES: &str = "{\"version\":0,\"leases\":[]}\n";

#[test]
fn retire_refuses_a_host_that_has_a_disk_before_its_first_change() {
    for (volumes, named) in [
        (
            vec![vol(VOLUME, "E", 64).on(INSTANCE, "attached")],
            ("disk E: (64 GiB)", 'E'),
        ),
        (
            vec![vol(SECOND, "E", 64), vol(VOLUME, "D", 200)],
            ("disks D: (200 GiB) and E: (64 GiB)", 'D'),
        ),
        (
            vec![
                vol(SECOND, "E", 64),
                vol("vol-0c", "G", 32),
                vol(VOLUME, "D", 200),
            ],
            ("disks D: (200 GiB), E: (64 GiB) and G: (32 GiB)", 'D'),
        ),
    ] {
        let w = World::windows("disk-retire", volumes);
        w.write_leases(NO_LEASES);
        let hosts = std::fs::read(hosts_path(&w.ctx.home)).unwrap();
        let (still, first) = named;
        assert_eq!(
            w.run_line(RETIRE, 0).refusal(),
            format!(
                "agentspace: Host 'demo.windows-amd64' still has {still}, so it is not retired. Remove it first with 'agentspace-operator disk -Host demo -Platform windows/amd64 -Remove {first} -Confirm demo.windows-amd64:{first}'."
            )
        );
        assert_eq!(w.ec2.calls(), [READ]);
        assert_eq!(std::fs::read(hosts_path(&w.ctx.home)).unwrap(), hosts);
    }
}

#[test]
fn retire_never_passes_a_read_that_failed_or_that_it_cannot_understand() {
    let w = World::windows("disk-retire-read", vec![]);
    w.write_leases(NO_LEASES);
    let hosts = std::fs::read(hosts_path(&w.ctx.home)).unwrap();
    w.ec2.stop.set(Some(Stop::Before(0)));
    assert_eq!(
        w.run_line(RETIRE, 0).refusal(),
        "agentspace: The call was cut off."
    );
    assert_eq!(w.ec2.calls(), [READ]);
    w.ec2.stop.set(None);
    *w.ec2.answer.borrow_mut() = Some(json!({}));
    assert_eq!(
        w.run_line(RETIRE, 0).refusal(),
        "agentspace: Unexpected answer from ec2 describe-volumes: no Volumes."
    );
    assert_eq!(w.ec2.calls(), [READ]);
    assert_eq!(std::fs::read(hosts_path(&w.ctx.home)).unwrap(), hosts);
}

#[test]
fn retire_checks_the_leases_before_it_reads_the_disks_and_reads_them_with_the_lock_let_go() {
    // No lease file: step 4's own refusal, before any call.
    let w = World::windows("disk-retire-leases", vec![vol(VOLUME, "D", 200)]);
    assert!(
        w.run_line(RETIRE, 0)
            .refusal()
            .contains("the file does not exist")
    );
    assert!(w.ec2.calls().is_empty());

    /// EC2 that proves, at each `describe-volumes`, that the lease state lock is free.
    struct Free<'a>(&'a Ec2, std::path::PathBuf, Cell<usize>);
    impl Aws for Free<'_> {
        fn call(&self, call: &Call) -> Result<Value, AwsError> {
            if call.operation == "describe-volumes" {
                drop(crate::retire::take_lease_lock(&self.1).expect("a free lease lock"));
                self.2.set(self.2.get() + 1);
            }
            self.0.call(call)
        }
    }
    w.write_leases(NO_LEASES);
    let aws = Free(&w.ec2, w.ctx.home.join(".agentspace"), Cell::new(0));
    let say = FakeSay::new(false);
    let refused = crate::retire::retire(
        &Parts {
            ctx: &w.ctx,
            ca_env: &w.ca_env,
            say: &say,
            report: &say,
            aws: &aws,
            remote: &FakeRemote::new(0),
            clock: &w.clock,
            reach: &w.reach,
        },
        &HostKey::new(PROJECT, PLATFORM),
    );
    assert!(refused.is_err());
    assert_eq!(aws.2.get(), 1);
}

#[test]
fn retire_of_a_host_with_no_disk_of_its_own_goes_on_after_one_read() {
    for (platform, name) in [
        (PLATFORM, HOST),
        (LINUX_ARM64, PROJECT),
        ("linux/amd64", "demo.linux-amd64"),
    ] {
        let w = World::new(
            "disk-retire-goes-on",
            platform,
            vec![vol(VOLUME, "D", 200).state("deleting")],
        );
        w.write_leases(NO_LEASES);
        w.run_line(&retire_line(platform, name), 0).result.unwrap();
        let stack = HostKey::new(PROJECT, platform).stack_name();
        let describe = format!("cloudformation describe-stacks --stack-name {stack}");
        assert_eq!(
            w.ec2.calls(),
            [
                READ.replace(PLATFORM, platform),
                describe.clone(),
                format!("cloudformation delete-stack --stack-name {stack}"),
                describe,
                format!("ec2 describe-volumes --filters Name=tag:agentspace-boot,Values={name}"),
                format!(
                    "ec2 describe-snapshots --owner-ids self --filters Name=tag:agentspace-boot,Values={name}"
                ),
            ],
            "{platform}"
        );
        assert!(w.home.path().is_dir());
    }
}

fn retire_line<'a>(platform: &'a str, name: &'a str) -> [&'a str; 7] {
    [
        "retire",
        "-Host",
        PROJECT,
        "-Platform",
        platform,
        "-Confirm",
        name,
    ]
}

// ---- A Linux host (D209) -------------------------------------------------------------------------

/// Each Linux platform and its host's name.
const LINUX: [(&str, &str); 2] = [(LINUX_ARM64, "demo"), ("linux/amd64", "demo.linux-amd64")];

/// The read of the stack of the project's host on `platform`.
fn stack_read(platform: &str) -> String {
    let stack = HostKey::new(PROJECT, platform).stack_name();
    format!("cloudformation describe-stacks --stack-name {stack}")
}

/// A Linux host's `-Remove D`, with what follows its confirmation.
fn linux_remove(w: &World, more: &[&str], exit: i32) -> Ran {
    let name = format!("{}:D", w.key.host_name());
    let mut rest = vec!["-Remove", "D", "-Confirm", &name];
    rest.extend(more);
    w.disk(&rest, exit)
}

fn attached() -> Vec<Vol> {
    vec![vol(VOLUME, "D", 200).on(INSTANCE, "attached")]
}

const REPO: &str = "agentspace-git-repo";

/// A disk with a name from its making to its end, and one with a letter that was there before, each by
/// what it is called.
#[test]
fn a_linux_disk_is_made_by_its_name_and_grown_and_removed_by_its_name_or_its_letter() {
    for (platform, host) in LINUX {
        let read = READ.replace(PLATFORM, platform);
        let stack = stack_read(platform);
        let made = World::new("disk-linux", platform, vec![]);
        let ran = made.disk(&["-Add", REPO, "-GiB", "200"], 0);
        ran.result.unwrap();
        assert_eq!(
            made.ec2.calls(),
            [
                INSTANCES,
                &stack,
                &read,
                &CREATE
                    .replace("agentspace-letter", "agentspace-name")
                    .replace("Value=D", &format!("Value={REPO}"))
                    .replace(&format!("{HOST}-D"), &format!("{host}-{REPO}"))
                    .replace(PLATFORM, platform),
                &read,
                &read,
                &ATTACH.replace("xvdf", "/dev/sdf"),
                &read,
                &read,
            ]
        );
        assert_eq!(
            ran.ssh,
            [
                format!("remote-form[check {REPO}]"),
                format!("remote-form[set-up {VOLUME} {REPO} 200]")
            ]
        );
        let there = World::new("disk-linux-letter", platform, attached());
        for (w, name, label) in [(made, REPO, REPO), (there, "D", "D:")] {
            let ran = w.disk(&["-Grow", name, "-GiB", "312"], 0);
            ran.result.unwrap();
            assert_eq!(
                ran.lines[0],
                format!("Growing disk {label} from 200 to 512 GiB...")
            );
            assert_eq!(
                ran.ssh,
                [format!("remote-form[set-up {VOLUME} {name} 512]")]
            );
            w.ec2.calls();
            let ran = w.disk(&["-Remove", name, "-Confirm", &format!("{host}:{name}")], 0);
            ran.result.unwrap();
            assert_eq!(
                ran.ssh,
                [format!("remote-form[release {VOLUME} {name} false]")]
            );
            assert_eq!(
                w.ec2.calls(),
                [&read, INSTANCES, &stack, DETACH, &read, &read, DELETE]
            );
            assert_eq!(
                ran.lines,
                [
                    format!("Removing disk {label} and everything on it..."),
                    format!("Disk {label} of '{host}' is gone."),
                ]
            );
        }
    }
}

#[test]
fn a_linux_hosts_list_has_its_letters_then_its_names_in_one_column() {
    let bare = |id: &str, name: &str, state| vol(id, name, 64).state(state);
    let w = World::new(
        "disk-linux-list",
        LINUX_ARM64,
        vec![
            vol(VOLUME, REPO, 200).on(INSTANCE, "attached"),
            vol(SECOND, "db-1", 32).speed(3_000, 125),
            bare("vol-0c", "D", "available"),
        ],
    );
    assert_eq!(
        w.disk(&["-Quiet"], 0).lines,
        [
            "D:                  64 GiB gp3, 16000 IOPS, 1000 MiB/s (vol-0c), not attached",
            "agentspace-git-repo 200 GiB gp3, 16000 IOPS, 1000 MiB/s (vol-0a40b1c2d3e4f5a60), attached",
            "db-1                32 GiB gp3, 3000 IOPS, 125 MiB/s (vol-0b51c2d3e4f5a6071), not attached",
        ]
    );
    // With no name that is longer, the column is 10 wide. A figure AWS did not give is left out.
    let volume = json!({
        "VolumeId": VOLUME, "Size": 64, "State": "available", "Iops": 3000,
        "Tags": [{"Key": "agentspace-name", "Value": "photo-raw"}],
    });
    for (member, figures) in [("Throughput", ", 3000 IOPS"), ("Iops", ", 125 MiB/s")] {
        let mut volume = volume.clone();
        volume["Throughput"] = json!(125);
        volume.as_object_mut().unwrap().remove(member);
        *w.ec2.answer.borrow_mut() = Some(json!({"Volumes": [volume]}));
        assert_eq!(
            w.disk(&[], 0).lines,
            [format!(
                "photo-raw 64 GiB gp3{figures} ({VOLUME}), not attached"
            )]
        );
    }
}

/// `-Add`'s own refusals, printed once by the command: the engine prints none.
#[test]
fn an_adds_refusal_is_the_engines_and_nothing_else_is_printed() {
    let w = World::new("disk-linux-new-letter", LINUX_ARM64, vec![]);
    let ran = w.disk(ADD, 0);
    assert!(ran.lines.is_empty() && ran.ssh.is_empty());
    assert_eq!(
        ran.refusal(),
        "agentspace: Host 'demo' has no disk D:, and a new disk of a Linux host MUST have a name, not a letter. Say what is on the disk, such as agentspace-git-repo, or which ticket it is for, such as 9876-scratch-storage."
    );
    assert_eq!(
        w.ec2.calls(),
        [
            INSTANCES,
            &stack_read(LINUX_ARM64),
            &READ.replace(PLATFORM, LINUX_ARM64)
        ]
    );
}

#[test]
fn a_linux_disk_past_512_gib_is_refused_before_any_change() {
    for (platform, _) in LINUX {
        let w = World::new("disk-linux-512", platform, attached());
        assert_eq!(
            w.disk(&["-Grow", "D", "-GiB", "313"], 0).refusal(),
            "agentspace: Disk D: is 200 GiB and would be 513 GiB, more than the 512 GiB a disk can be; nothing was changed."
        );
        assert!(!w.ec2.calls().iter().any(|c| is_change(c)));
    }
}

#[test]
fn a_linux_remove_nobody_can_look_for_is_refused_before_any_change() {
    for (platform, name) in LINUX {
        let not_attached = format!(
            "agentspace: Disk D: of '{name}' is not attached to it, so nobody can look for work on it and it was not removed. Take a lease and run 'agentspace-operator disk -Host demo -Platform {platform} -Add D -GiB 200', then remove it again; or give -DiscardWork to delete it with no look."
        );
        let elsewhere = format!(
            "agentspace: Disk D: of '{name}' is attached to another instance, which is running, so it was not removed; detach it from that one first."
        );
        let not_running = format!(
            "agentspace: Host '{name}' is not running, so nobody can look for work on disk D: and it was not removed. Take a lease, then run this again; or give -DiscardWork to delete it with no look."
        );
        for (volume, own, other, message) in [
            (vol(VOLUME, "D", 200), "running", "running", &not_attached),
            (
                vol(VOLUME, "D", 200).on(INSTANCE, "detaching"),
                "running",
                "running",
                &not_attached,
            ),
            (
                vol(VOLUME, "D", 200).on(INSTANCE, "busy"),
                "running",
                "running",
                &not_attached,
            ),
            (
                vol(VOLUME, "D", 200).on(OTHER, "attached"),
                "running",
                "running",
                &elsewhere,
            ),
            (
                vol(VOLUME, "D", 200).on(OTHER, "attached"),
                "running",
                "stopped",
                &not_attached,
            ),
            (
                vol(VOLUME, "D", 200).on(INSTANCE, "attached"),
                "stopped",
                "running",
                &not_running,
            ),
            (
                vol(VOLUME, "D", 200).on(INSTANCE, "attached"),
                "stopping",
                "running",
                &not_running,
            ),
        ] {
            let w = World::new("disk-linux-refused", platform, vec![volume.clone()]);
            *w.ec2.instance_state.borrow_mut() = own.to_string();
            *w.ec2.other_state.borrow_mut() = other.to_string();
            let ran = linux_remove(&w, &[], 0);
            assert!(ran.ssh.is_empty() && ran.lines.is_empty(), "{volume:?}");
            assert_eq!(&ran.refusal(), message, "{volume:?}");
            assert!(!w.ec2.calls().iter().any(|c| is_change(c)), "{volume:?}");
        }
    }
}

#[test]
fn a_linux_disk_the_host_did_not_let_go_of_is_neither_detached_nor_deleted() {
    for more in [&[][..], &["-DiscardWork"]] {
        let w = World::new("disk-linux-held", LINUX_ARM64, attached());
        let ran = linux_remove(&w, more, 1);
        assert!(ran.lines.is_empty());
        assert_eq!(
            ran.refusal(),
            "agentspace: The host did not let go of disk D:, so it was not removed. The lines above say why."
        );
        assert!(!w.ec2.calls().iter().any(|c| is_change(c)));
    }
}

#[test]
fn every_failure_after_a_linux_host_let_go_ends_in_the_line_that_finishes_it() {
    // The calls from the detach on, after the read, the instance and the stack: detach, two reads, delete.
    for (platform, name) in LINUX {
        let finish = format!(
            "agentspace: The host found no work in git that is only on disk D: of '{name}', and let go of it, but it is not deleted. Finish with 'agentspace-operator disk -Host demo -Platform {platform} -Remove D -Confirm {name}:D -DiscardWork'."
        );
        for at in 3..7 {
            for stop in [Stop::Before(at), Stop::After(at)] {
                let w = World::new("disk-linux-stopped-at", platform, attached());
                w.ec2.stop.set(Some(stop));
                let ran = linux_remove(&w, &["-Quiet"], 0);
                assert_eq!(ran.lines, ["agentspace: The call was cut off."], "{stop:?}");
                assert_eq!(ran.refusal(), finish, "{stop:?}");
                w.ec2.stop.set(None);
                linux_remove(&w, &["-DiscardWork"], 0).result.unwrap();
                assert!(
                    w.volumes().iter().all(|v| v.state == "deleting"),
                    "{stop:?}"
                );
            }
        }
        let w = World::new("disk-linux-stuck", platform, attached());
        w.ec2.stuck.set(true);
        let ran = linux_remove(&w, &["-Quiet"], 0);
        // The same command would now be refused, so the wait's line does not say that it goes on.
        let waited = format!(
            "agentspace: Waited 5 minutes for disk D: of '{name}' to be detached, and it is not"
        );
        assert_eq!(ran.lines, [format!("{waited}.")]);
        assert_eq!(ran.refusal(), finish);
        assert!(!w.ec2.calls().iter().any(|c| c == DELETE));
        // With -DiscardWork it does go on, and says so.
        assert_eq!(
            linux_remove(&w, &["-DiscardWork"], 0).refusal(),
            format!("{waited}; running the same command again goes on from there.")
        );
    }
}

#[test]
fn a_linux_discard_runs_the_hosts_step_when_the_host_runs_attached_or_not() {
    let release = "remote-form[release vol-0a40b1c2d3e4f5a60 D true]";
    for (platform, _) in LINUX {
        for (volume, other, detaches) in [
            (
                vol(VOLUME, "D", 200).on(INSTANCE, "attached"),
                "running",
                true,
            ),
            (vol(VOLUME, "D", 200), "running", false),
            (vol(VOLUME, "D", 200).state("error"), "running", false),
            (
                vol(VOLUME, "D", 200).on(INSTANCE, "detaching"),
                "running",
                false,
            ),
            (vol(VOLUME, "D", 200).on(OTHER, "attached"), "stopped", true),
        ] {
            for own in ["running", "stopped"] {
                let w = World::new("disk-linux-discard", platform, vec![volume.clone()]);
                *w.ec2.instance_state.borrow_mut() = own.to_string();
                *w.ec2.other_state.borrow_mut() = other.to_string();
                let ran = linux_remove(&w, &["-DiscardWork"], 0);
                ran.result.unwrap();
                let steps: &[&str] = if own == "running" { &[release] } else { &[] };
                assert_eq!(ran.ssh, steps, "{volume:?} {own}");
                assert_eq!(w.reach.calls().is_empty(), own != "running");
                let calls = w.ec2.calls();
                assert_eq!(calls.contains(&DETACH.to_string()), detaches, "{volume:?}");
                assert_eq!(calls.last().unwrap(), DELETE);
            }
        }
    }
    let w = World::new(
        "disk-linux-discard-elsewhere",
        LINUX_ARM64,
        vec![vol(VOLUME, "D", 200).on(OTHER, "attached")],
    );
    let ran = linux_remove(&w, &["-DiscardWork"], 0);
    assert!(ran.ssh.is_empty());
    assert!(ran.refusal().contains("which is running"));
    assert!(!w.ec2.calls().iter().any(|c| is_change(c)));
}

// A host whose machine runs and that no ssh reaches (D252 A11).

const STOP: &str = "ec2 stop-instances --instance-ids i-0123456789abcdef0";
/// A live lease of the project on a Linux host, as the lease state file holds it.
const LIVE: &str = r#"{"version":0,"leases":[{"id":"5eedc0de-0000-4000-8000-000000000001","project":"demo","state":"pending","platform":"linux/arm64","profile":"agent-dev","size":"m","ttl_seconds":3600,"created_at":"2026-12-25T00:00:00Z","driver":"ec2"}]}"#;
const DISCARD: &str = "remote-form[release vol-0a40b1c2d3e4f5a60 D true]";

/// ssh's exits in turn, then 0 for every one after them.
fn exits(first: &[i32]) -> FakeRemote {
    let remote = FakeRemote::new(0);
    remote.first.borrow_mut().extend(first);
    remote
}

fn linux_remove_over(w: &World, more: &[&str], remote: FakeRemote) -> Ran {
    let name = format!("{}:D", w.key.host_name());
    let mut rest = vec!["-Remove", "D", "-Confirm", &name];
    rest.extend(more);
    w.disk_over(&rest, remote)
}

#[test]
fn a_linux_discard_stops_a_host_that_does_not_answer_twice_and_deletes_once_it_has_stopped() {
    for (platform, name) in LINUX {
        for volume in [attached().remove(0), vol(VOLUME, "D", 200)] {
            let w = World::new("disk-linux-silent", platform, vec![volume.clone()]);
            w.write_leases(NO_LEASES);
            let ran = linux_remove_over(&w, &["-DiscardWork"], exits(&[255, 255]));
            ran.result.unwrap();
            assert_eq!(ran.ssh, [DISCARD, DISCARD]);
            assert_eq!(
                ran.lines,
                [
                    format!(
                        "Host '{name}' does not answer, so its machine is being stopped, and disk D: is removed with no look."
                    ),
                    format!("Stopping {INSTANCE}."),
                    "Removing disk D: and everything on it...".to_string(),
                    format!("Disk D: of '{name}' is gone."),
                ]
            );
            let calls = w.ec2.calls();
            let at = |call: &str| calls.iter().position(|c| c == call);
            let stop = at(STOP).unwrap();
            assert_eq!(
                calls[stop + 1..stop + 3],
                [INSTANCES, INSTANCES],
                "stopping, then stopped"
            );
            assert!(
                at(DETACH).is_none_or(|detach| detach > stop + 2),
                "{calls:?}"
            );
            assert_eq!(at(DETACH).is_some(), volume.attached.is_some());
            assert_eq!(calls.last().unwrap(), DELETE);
            assert!(!calls.iter().any(|c| c.contains("terminate")));
            assert_eq!(w.clock.slept.borrow()[0], Duration::from_secs(15));
        }
    }
}

#[test]
fn a_linux_host_that_answers_the_second_time_is_not_stopped() {
    let w = World::new("disk-linux-second", LINUX_ARM64, attached());
    w.write_leases(NO_LEASES);
    linux_remove_over(&w, &["-DiscardWork"], exits(&[255]))
        .result
        .unwrap();
    assert!(!w.ec2.calls().contains(&STOP.to_string()));

    // One that answers then and refuses is a refusal, as at the first time.
    let w = World::new("disk-linux-second-refuses", LINUX_ARM64, attached());
    let ran = linux_remove_over(&w, &["-DiscardWork"], exits(&[255, 1]));
    assert!(
        ran.refusal()
            .starts_with("agentspace: The host did not let go of disk D:")
    );
    assert!(!w.ec2.calls().iter().any(|c| is_change(c)));
}

#[test]
fn a_linux_host_that_does_not_answer_is_not_stopped_without_discard_work() {
    let w = World::new("disk-linux-silent-plain", LINUX_ARM64, attached());
    w.write_leases(NO_LEASES);
    let ran = linux_remove_over(&w, &[], exits(&[255, 255]));
    assert_eq!(ran.ssh.len(), 1);
    assert_eq!(
        ran.refusal(),
        "agentspace: The host did not let go of disk D:, so it was not removed. The lines above say why."
    );
    assert!(!w.ec2.calls().iter().any(|c| is_change(c)));
}

#[test]
fn a_linux_host_with_a_live_lease_or_with_leases_nobody_can_read_is_never_stopped() {
    let w = World::new("disk-linux-silent-lease", LINUX_ARM64, attached());
    w.write_leases(LIVE);
    let ran = linux_remove_over(&w, &["-DiscardWork"], exits(&[255, 255]));
    assert!(ran.lines.is_empty(), "{:?}", ran.lines);
    assert_eq!(
        ran.refusal(),
        "agentspace: Project 'demo' has a live lease on linux/arm64, so its host 'demo' was not stopped, though it does not answer, and disk D: was not removed; release the lease first."
    );
    assert!(!w.ec2.calls().iter().any(|c| is_change(c)));

    // A missing file is not taken for no lease.
    let w = World::new("disk-linux-silent-no-file", LINUX_ARM64, attached());
    let ran = linux_remove_over(&w, &["-DiscardWork"], exits(&[255, 255]));
    assert!(ran.refusal().contains("the file does not exist"));
    assert!(!w.ec2.calls().iter().any(|c| is_change(c)));
}

/// The leases are read under the lease state lock, which every other command waits for, so it MUST be free again
/// before the stop is asked and waited for.
#[test]
fn a_silent_host_is_stopped_with_the_lease_lock_let_go() {
    struct Free<'a>(&'a Ec2, std::path::PathBuf, Cell<usize>);
    impl Aws for Free<'_> {
        fn call(&self, call: &Call) -> Result<Value, AwsError> {
            if call.operation == "stop-instances" {
                assert!(
                    crate::retire::take_lease_lock(&self.1).is_ok(),
                    "A free lease lock"
                );
                self.2.set(self.2.get() + 1);
            }
            self.0.call(call)
        }
    }
    let w = World::new("disk-linux-silent-lock", LINUX_ARM64, attached());
    w.write_leases(NO_LEASES);
    let aws = Free(&w.ec2, w.ctx.home.join(".agentspace"), Cell::new(0));
    let line = [
        "disk",
        "-Host",
        PROJECT,
        "-Platform",
        LINUX_ARM64,
        "-Remove",
        "D",
    ];
    let line = [&line[..], &["-Confirm", "demo:D", "-DiscardWork"]].concat();
    w.run_with(&line, exits(&[255, 255]), &aws).result.unwrap();
    assert_eq!(aws.2.get(), 1);
}

#[test]
fn a_silent_host_that_does_not_stop_keeps_its_disk_and_the_same_command_goes_on() {
    let w = World::new("disk-linux-never-stops", LINUX_ARM64, attached());
    w.write_leases(NO_LEASES);
    w.ec2.never_stops.set(true);
    let ran = linux_remove_over(&w, &["-DiscardWork"], exits(&[255, 255]));
    assert_eq!(
        ran.refusal(),
        "agentspace: Waited 10 minutes for host 'demo' to stop, and it has not, so disk D: was not removed; running the same command again goes on from there."
    );
    let slept: Duration = w.clock.slept.borrow().iter().sum();
    assert_eq!(slept, Duration::from_secs(15 + 10 * 60));
    let calls = w.ec2.calls();
    assert!(!calls.iter().any(|c| c == DETACH || c == DELETE));
    w.ec2.never_stops.set(false);
    linux_remove(&w, &["-DiscardWork"], 0).result.unwrap();
    assert_eq!(w.ec2.calls().last().unwrap(), DELETE);
}

/// `-DiscardWork` on the command line is `--discard-work` in the very text ssh sends to a Linux host.
#[test]
fn a_linux_removal_sends_the_host_its_own_programs_release_with_or_without_discard_work() {
    for (platform, _) in LINUX {
        for (more, flag) in [(&[][..], ""), (&["-DiscardWork"], " --discard-work")] {
            let mut w = World::new("disk-linux-script", platform, attached());
            w.reach.seam = None;
            let ran = linux_remove(&w, more, 0);
            ran.result.unwrap();
            assert_eq!(
                ran.ssh,
                [format!(
                    "if test -x /usr/local/sbin/agentspace-disk; then exec sudo -n /usr/local/sbin/agentspace-disk release --volume {VOLUME} --letter D{flag}; fi; echo 'agentspace-disk is not on this host; run agentspace-operator sync first' >&2; exit 1"
                )]
            );
        }
    }
}

// The reads of the host's own instance, when the disk is attached to nothing (D209 X13).

const NEWER: &str = "ec2 describe-instances --instance-ids i-0fedcba9876543210";
const STACKS: &str = "cloudformation describe-stacks";

fn failed<T>(text: &str) -> Result<T, AwsError> {
    Err(AwsError::Failed(text.to_string()))
}

fn not_found() -> Result<Value, AwsError> {
    failed(
        "An error occurred (InvalidInstanceID.NotFound) when calling the DescribeInstances operation: The instance ID 'i-0123456789abcdef0' does not exist",
    )
}

fn in_state(state: &str) -> Result<Value, AwsError> {
    Ok(json!({"Reservations": [{"Instances": [{"State": {"Name": state}}]}]}))
}

fn no_stack(w: &World) -> Result<Value, AwsError> {
    failed(&format!(
        "An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id {} does not exist",
        w.key.stack_name()
    ))
}

fn stack_of(instance: &str) -> Result<Value, AwsError> {
    Ok(
        json!({"Stacks": [{"StackStatus": "CREATE_COMPLETE", "Outputs": [
            {"OutputKey": "InstanceId", "OutputValue": instance},
        ]}]}),
    )
}

/// A Linux host whose disk is attached to nothing, and what AWS answers the calls about the host.
fn unattached(platform: &str, answers: Vec<(&str, Result<Value, AwsError>)>) -> World {
    let w = World::new("disk-linux-gone", platform, vec![vol(VOLUME, "D", 200)]);
    let answers = answers.into_iter().map(|(s, a)| (s.to_string(), a));
    *w.ec2.answers.borrow_mut() = answers.collect();
    w
}

#[test]
fn a_linux_discard_deletes_an_unattached_disk_of_a_host_that_is_shown_to_be_gone() {
    for (platform, name) in LINUX {
        let gone = || no_stack(&unattached(platform, vec![]));
        let read = READ.replace(PLATFORM, platform);
        for (answers, reads) in [
            (
                vec![(INSTANCES, not_found()), (STACKS, gone())],
                &[INSTANCES, STACKS][..],
            ),
            (
                vec![(INSTANCES, in_state("terminated")), (STACKS, gone())],
                &[INSTANCES, STACKS],
            ),
            (
                vec![(INSTANCES, not_found()), (STACKS, stack_of(INSTANCE))],
                &[INSTANCES, STACKS],
            ),
            (
                vec![
                    (INSTANCES, in_state("terminated")),
                    (STACKS, stack_of(INSTANCE)),
                ],
                &[INSTANCES, STACKS],
            ),
            (
                vec![
                    (INSTANCES, not_found()),
                    (STACKS, stack_of(OTHER)),
                    (NEWER, in_state("terminated")),
                ],
                &[INSTANCES, STACKS, NEWER],
            ),
        ] {
            let w = unattached(platform, answers);
            let ran = linux_remove(&w, &["-DiscardWork"], 0);
            ran.result.unwrap();
            assert!(ran.ssh.is_empty() && w.reach.calls().is_empty());
            assert_eq!(
                ran.lines,
                [
                    format!("Host '{name}' has no instance any more, so nothing was asked of it."),
                    "Removing disk D: and everything on it...".to_string(),
                    format!("Disk D: of '{name}' is gone."),
                ]
            );
            let calls = w.ec2.calls();
            // The disks, what shows that the host is gone, whether its stack changes, and the delete.
            assert_eq!(calls.len(), reads.len() + 3, "{calls:?}");
            assert_eq!(calls[reads.len() + 1], stack_read(platform));
            assert_eq!(calls[0], read);
            for (call, wanted) in calls[1..].iter().zip(reads) {
                assert!(call.starts_with(wanted), "{calls:?}");
            }
            assert_eq!(calls.last().unwrap(), DELETE);
        }
        // With no ID in the host's record the stack alone is asked.
        let w = unattached(platform, vec![(STACKS, gone())]);
        crate::cache::set_instance_id(&w.ctx.home, &w.key, None).unwrap();
        linux_remove(&w, &["-DiscardWork"], 0).result.unwrap();
        assert_eq!(w.ec2.calls().last().unwrap(), DELETE);
    }
}

#[test]
fn a_linux_discard_refuses_an_unattached_disk_when_a_read_of_its_host_failed() {
    let failures = || -> Vec<(Result<Value, AwsError>, &str)> {
        vec![
            (
                failed("An error occurred (UnauthorizedOperation): You are not authorized"),
                "agentspace: An error occurred (UnauthorizedOperation): You are not authorized",
            ),
            (
                failed("An error occurred (RequestLimitExceeded): Request limit exceeded."),
                "agentspace: An error occurred (RequestLimitExceeded): Request limit exceeded.",
            ),
            (
                failed("Could not connect to the endpoint URL"),
                "agentspace: Could not connect to the endpoint URL",
            ),
            // The AWS CLI's own settings can lack something too, which says nothing of the host.
            (
                failed("The source_profile \"x\" referenced in the profile \"y\" does not exist."),
                "agentspace: The source_profile \"x\" referenced in the profile \"y\" does not exist.",
            ),
            (
                Err(AwsError::SignIn),
                agentspace_operator_api::SIGN_IN_MESSAGE,
            ),
            (
                Err(AwsError::CannotRun(
                    "agentspace: aws cannot be run.".to_string(),
                )),
                "agentspace: aws cannot be run.",
            ),
        ]
    };
    let refused = |answers, message: &str| {
        let w = unattached(LINUX_ARM64, answers);
        let ran = linux_remove(&w, &["-DiscardWork"], 0);
        assert!(ran.ssh.is_empty() && ran.lines.is_empty(), "{message}");
        assert_eq!(ran.refusal(), message);
        let calls = w.ec2.calls();
        assert!(!calls.iter().any(|c| is_change(c)), "{calls:?}");
        assert_eq!(w.volumes()[0].state, "available");
    };
    for (failure, message) in failures() {
        // Of the instance in the host's record, of the stack, and of the instance the stack names.
        refused(vec![(INSTANCES, failure.clone())], message);
        refused(
            vec![(INSTANCES, not_found()), (STACKS, failure.clone())],
            message,
        );
        refused(
            vec![
                (INSTANCES, in_state("terminated")),
                (STACKS, stack_of(OTHER)),
                (NEWER, failure),
            ],
            message,
        );
    }
    let no_state = "agentspace: Unexpected answer from ec2 describe-instances: no Reservations[0].Instances[0].State.Name.";
    refused(vec![(INSTANCES, Ok(json!({"Reservations": []})))], no_state);
    refused(
        vec![
            (INSTANCES, not_found()),
            (STACKS, Ok(json!({"Stacks": []}))),
        ],
        "agentspace: Stack 'agentspace-host-demo' has no InstanceId output.",
    );
    // An answer about another stack is not one about this host's.
    refused(
        vec![
            (INSTANCES, not_found()),
            (
                STACKS,
                failed("Stack with id agentspace-host-other does not exist"),
            ),
        ],
        "agentspace: Stack with id agentspace-host-other does not exist",
    );
}

#[test]
fn an_instance_id_that_ec2_does_not_find_is_no_proof_while_the_stack_names_a_newer_one() {
    let answers = |state| {
        vec![
            (INSTANCES, not_found()),
            (STACKS, stack_of(OTHER)),
            (NEWER, in_state(state)),
        ]
    };
    // The newer instance runs, so the host's step is asked for, and what it says decides.
    let release = ["remote-form[release vol-0a40b1c2d3e4f5a60 D true]"];
    let w = unattached(LINUX_ARM64, answers("running"));
    let ran = linux_remove(&w, &["-DiscardWork"], 1);
    assert_eq!(ran.ssh, release);
    assert!(ran.refusal().contains("did not let go of disk D:"));
    assert!(!w.ec2.calls().iter().any(|c| is_change(c)));
    let ran = linux_remove(&w, &["-DiscardWork"], 0);
    assert_eq!(ran.ssh, release);
    ran.result.unwrap();
    assert_eq!(w.ec2.calls().last().unwrap(), DELETE);
    // One that is stopped has no step, as a host that is not running has none.
    let w = unattached(LINUX_ARM64, answers("stopped"));
    let ran = linux_remove(&w, &["-DiscardWork"], 0);
    assert!(ran.ssh.is_empty());
    assert_eq!(ran.lines.len(), 2, "{:?}", ran.lines);
    ran.result.unwrap();
}

#[test]
fn a_host_that_is_gone_lets_nothing_past_without_discard_work_or_while_something_has_the_disk() {
    for (volume, more, refusal) in [
        (vol(VOLUME, "D", 200), &[][..], "is not attached to it"),
        (
            vol(VOLUME, "D", 200).on(INSTANCE, "attached"),
            &[],
            "InvalidInstanceID.NotFound",
        ),
        (
            vol(VOLUME, "D", 200).on(INSTANCE, "attached"),
            &["-DiscardWork"],
            "InvalidInstanceID.NotFound",
        ),
        (
            vol(VOLUME, "D", 200).on(INSTANCE, "detaching"),
            &["-DiscardWork"],
            "InvalidInstanceID.NotFound",
        ),
    ] {
        let w = unattached(LINUX_ARM64, vec![(INSTANCES, not_found())]);
        w.ec2
            .answers
            .borrow_mut()
            .push((STACKS.to_string(), no_stack(&w)));
        *w.ec2.volumes.borrow_mut() = vec![volume.clone()];
        let ran = linux_remove(&w, more, 0);
        assert!(ran.ssh.is_empty(), "{volume:?}");
        let text = ran.refusal();
        assert!(text.contains(refusal), "{volume:?}: {text}");
        assert!(!w.ec2.calls().iter().any(|c| is_change(c)), "{volume:?}");
    }
}

#[test]
fn retires_refusal_of_a_linux_host_names_each_disk_by_its_name() {
    let w = World::new(
        "disk-linux-retire-named",
        LINUX_ARM64,
        vec![vol(VOLUME, "photo-raw", 64), vol(SECOND, REPO, 200)],
    );
    w.write_leases(NO_LEASES);
    assert_eq!(
        w.run_line(&retire_line(LINUX_ARM64, PROJECT), 0).refusal(),
        "agentspace: Host 'demo' still has disks agentspace-git-repo (200 GiB) and photo-raw (64 GiB), so it is not retired. Remove it first with 'agentspace-operator disk -Host demo -Platform linux/arm64 -Remove agentspace-git-repo -Confirm demo:agentspace-git-repo'."
    );
}

#[test]
fn retire_refuses_a_linux_host_that_has_a_disk_and_one_whose_disks_it_cannot_read() {
    for (platform, name) in LINUX {
        let w = World::new("disk-linux-retire", platform, vec![vol(VOLUME, "E", 64)]);
        w.write_leases(NO_LEASES);
        let hosts = std::fs::read(hosts_path(&w.ctx.home)).unwrap();
        assert_eq!(
            w.run_line(&retire_line(platform, name), 0).refusal(),
            format!(
                "agentspace: Host '{name}' still has disk E: (64 GiB), so it is not retired. Remove it first with 'agentspace-operator disk -Host demo -Platform {platform} -Remove E -Confirm {name}:E'."
            )
        );
        w.ec2.stop.set(Some(Stop::Before(1)));
        assert_eq!(
            w.run_line(&retire_line(platform, name), 0).refusal(),
            "agentspace: The call was cut off."
        );
        let read = READ.replace(PLATFORM, platform);
        assert_eq!(w.ec2.calls(), [read.as_str(), read.as_str()]);
        assert_eq!(std::fs::read(hosts_path(&w.ctx.home)).unwrap(), hosts);
    }
}

// ---- While the stack changes, or the machine starts (D252 A8) -------------------------------------

/// Each form that changes a disk, on a Windows host and on a Linux one, with the disk it meets: the platform,
/// the disk, the line, and whether the form reads the state of the host's instance.
fn changing_forms() -> Vec<(&'static str, Vol, Vec<&'static str>, bool)> {
    let on_host = || vol(VOLUME, "D", 200).on(INSTANCE, "attached");
    let free = || vol(VOLUME, "D", 200);
    let grow = ["-Grow", "D", "-GiB", "64"].to_vec();
    let remove = ["-Remove", "D", "-Confirm", "demo:D"].to_vec();
    let discard = [&remove[..], &["-DiscardWork"]].concat();
    vec![
        (PLATFORM, free(), ADD.to_vec(), true),
        (PLATFORM, on_host(), grow.clone(), true),
        (PLATFORM, on_host(), REMOVE.to_vec(), true),
        (PLATFORM, free(), REMOVE.to_vec(), false),
        (LINUX_ARM64, free(), ADD.to_vec(), true),
        (LINUX_ARM64, on_host(), grow, true),
        (LINUX_ARM64, on_host(), rename_to("D", REPO).to_vec(), true),
        (LINUX_ARM64, on_host(), remove, true),
        (LINUX_ARM64, on_host(), discard.clone(), true),
        (LINUX_ARM64, free(), discard, true),
    ]
}

/// A host with the disk of a [`changing_forms`]' form, its instance in `state` and its stack answered so.
fn beside(platform: &str, disk: &Vol, state: &str, stack: Result<Value, AwsError>) -> World {
    let w = World::new("disk-beside", platform, vec![disk.clone()]);
    *w.ec2.instance_state.borrow_mut() = state.to_string();
    w.ec2.answers.borrow_mut().push((STACKS.to_string(), stack));
    w
}

fn stack_in(status: &str) -> Result<Value, AwsError> {
    Ok(json!({"Stacks": [{"StackStatus": status}]}))
}

/// The form is refused with `message`, and nothing was changed, in AWS or on the host, nor signed.
fn refused_with_nothing_changed(w: &World, line: &[&str], disk: &Vol, message: &str) {
    let ran = w.disk(line, 0);
    assert!(ran.lines.is_empty() && ran.ssh.is_empty(), "{line:?}");
    assert_eq!(ran.refusal(), message, "{line:?}");
    let calls = w.ec2.calls();
    assert!(!calls.iter().any(|c| is_change(c)), "{line:?}: {calls:?}");
    let stack = calls.iter().filter(|c| c.starts_with(STACKS)).count();
    assert_eq!(stack, 1, "{line:?}: {calls:?}");
    assert_eq!(w.volumes(), std::slice::from_ref(disk));
    assert!(w.reach.calls().is_empty(), "{line:?}: Nothing is signed");
    let lock = agentspace_hosts::try_run_lock_keyed(&w.ctx.home, &w.key).unwrap();
    assert!(lock.is_some(), "{line:?}: The lock is let go");
}

#[test]
fn no_form_changes_a_disk_while_the_hosts_stack_changes() {
    for (platform, disk, line, _) in changing_forms() {
        let name = HostKey::new(PROJECT, platform).host_name();
        for (state, status) in [
            ("running", "UPDATE_IN_PROGRESS"),
            ("running", "UPDATE_ROLLBACK_COMPLETE_CLEANUP_IN_PROGRESS"),
            ("pending", "UPDATE_ROLLBACK_IN_PROGRESS"),
        ] {
            let w = beside(platform, &disk, state, stack_in(status));
            let message = format!(
                "agentspace: The stack of host '{name}' is changing ({status}), so no disk was changed; run the same command again once it has finished."
            );
            refused_with_nothing_changed(&w, &line, &disk, &message);
        }
    }
    // Those that go on with a stopped host are refused there too.
    for (platform, line) in [
        (PLATFORM, REMOVE.to_vec()),
        (
            LINUX_ARM64,
            vec!["-Remove", "D", "-Confirm", "demo:D", "-DiscardWork"],
        ),
    ] {
        let disk = vol(VOLUME, "D", 200).on(INSTANCE, "attached");
        let w = beside(platform, &disk, "stopped", stack_in("DELETE_IN_PROGRESS"));
        let message = format!(
            "agentspace: The stack of host '{}' is changing (DELETE_IN_PROGRESS), so no disk was changed; run the same command again once it has finished.",
            w.key.host_name()
        );
        refused_with_nothing_changed(&w, &line, &disk, &message);
    }
}

#[test]
fn no_form_that_reads_the_instance_changes_a_disk_while_it_starts() {
    for (platform, disk, line, reads) in changing_forms() {
        let w = beside(platform, &disk, "pending", stack_in("UPDATE_COMPLETE"));
        if !reads {
            // A disk that nothing has is deleted whatever the host does.
            w.disk(&line, 0).result.unwrap();
            assert_eq!(w.ec2.calls(), [READ, STACK, DELETE]);
            continue;
        }
        let message = format!(
            "agentspace: Host '{}' is starting, so no disk was changed; run the same command again once it runs.",
            w.key.host_name()
        );
        refused_with_nothing_changed(&w, &line, &disk, &message);
        // Once it runs, the same command does what was asked.
        *w.ec2.instance_state.borrow_mut() = "running".to_string();
        w.disk(&line, 0).result.unwrap();
    }
}

/// Nobody can tell what a stack does that could not be read, and only AWS's words for this one say that it
/// is not there.
#[test]
fn no_form_changes_a_disk_when_the_hosts_stack_could_not_be_read() {
    let failures: [(Result<Value, AwsError>, &str); 5] = [
        (failed("Rate exceeded"), "agentspace: Rate exceeded"),
        (
            failed("The source_profile \"x\" referenced in the profile \"y\" does not exist."),
            "agentspace: The source_profile \"x\" referenced in the profile \"y\" does not exist.",
        ),
        (
            failed("Stack with id agentspace-host-other does not exist"),
            "agentspace: Stack with id agentspace-host-other does not exist",
        ),
        (
            Err(AwsError::SignIn),
            agentspace_operator_api::SIGN_IN_MESSAGE,
        ),
        (
            Ok(json!({"Stacks": []})),
            "agentspace: Unexpected answer from cloudformation describe-stacks: no Stacks[0].StackStatus.",
        ),
    ];
    for (platform, disk, line, _) in changing_forms() {
        for (answer, message) in &failures {
            let w = beside(platform, &disk, "running", answer.clone());
            refused_with_nothing_changed(&w, &line, &disk, message);
        }
    }
}

#[test]
fn a_stack_that_does_not_change_or_is_gone_keeps_no_disk_from_a_change() {
    for (platform, disk, line, _) in changing_forms() {
        for status in [
            "CREATE_COMPLETE",
            "UPDATE_ROLLBACK_COMPLETE",
            "UPDATE_ROLLBACK_FAILED",
            "REVIEW_IN_PROGRESS",
        ] {
            let w = beside(platform, &disk, "running", stack_in(status));
            let ran = w.disk(&line, 0);
            assert!(ran.result.is_ok(), "{line:?} {status}: {:?}", ran.result);
        }
        let w = beside(platform, &disk, "running", Ok(Value::Null));
        w.ec2.answers.borrow_mut()[0].1 = no_stack(&w);
        let ran = w.disk(&line, 0);
        assert!(ran.result.is_ok(), "{line:?}: {:?}", ran.result);
    }
}

/// A disk that another instance has is that one's, so one that is about to run keeps it as one that runs does.
#[test]
fn a_disk_of_another_instance_that_starts_is_not_removed() {
    let disk = vol(VOLUME, "D", 200).on(OTHER, "attached");
    for (platform, name, more) in [
        (PLATFORM, "demo.windows-amd64:D", &[][..]),
        (LINUX_ARM64, "demo:D", &[]),
        (LINUX_ARM64, "demo:D", &["-DiscardWork"]),
    ] {
        let w = World::new("disk-other-starts", platform, vec![disk.clone()]);
        *w.ec2.other_state.borrow_mut() = "pending".to_string();
        let line = [&["-Remove", "D", "-Confirm", name], more].concat();
        let ran = w.disk(&line, 0);
        assert!(ran.ssh.is_empty());
        assert!(ran.refusal().contains("is attached to another instance"));
        assert!(!w.ec2.calls().iter().any(|c| is_change(c)));
    }
}

// ---- -Rename (D219 N5) ---------------------------------------------------------------------------

const PHOTOS: &str = "photo-raw";
const MARK: &str = "agentspace-new-name";

/// The two shapes of a rename: from a letter to a name, and from a name to a name. Each is what the disk
/// is called, how it is given on the line, and how a message shows it.
const RENAMES: [(&str, &str, &str); 2] = [("D", "d", "D:"), (PHOTOS, PHOTOS, PHOTOS)];

fn there(name: &str) -> Vol {
    vol(VOLUME, name, 200).on(INSTANCE, "attached")
}

fn rename_to<'a>(old: &'a str, new: &'a str) -> [&'a str; 4] {
    ["-Rename", old, "-Name", new]
}

/// The three calls that change something in a rename from `old` to [`REPO`], in order.
fn rename_calls(host: &str, old: &str) -> [String; 3] {
    let letter = if old.len() == 1 {
        "Key=agentspace-letter "
    } else {
        ""
    };
    [
        format!("ec2 create-tags --resources {VOLUME} --tags Key=agentspace-new-name,Value={REPO}"),
        format!(
            "ec2 create-tags --resources {VOLUME} --tags Key=Name,Value={host}-{REPO} Key=agentspace-name,Value={REPO}"
        ),
        format!("ec2 delete-tags --resources {VOLUME} --tags {letter}Key=agentspace-new-name"),
    ]
}

/// The two lines a rename from `old`, shown as `label`, ends with.
fn renamed_lines(host: &str, old: &str, label: &str) -> [String; 2] {
    [
        format!("Disk {label} of '{host}' is {REPO} now, at /data/{REPO}."),
        format!(
            "Change what still names /data/{}: each checkout with linked worktrees ('git worktree repair <path of each>'), the folder of a saved connection, and scripts.",
            old.to_lowercase()
        ),
    ]
}

/// The disk is called [`REPO`], and no tag of the rename is left on it.
fn is_renamed(w: &World) {
    let volumes = w.volumes();
    assert_eq!(volumes.len(), 1);
    assert_eq!(volumes[0].name, REPO);
    let name = format!("{}-{REPO}", w.key.host_name());
    assert_eq!(volumes[0].more_tags, [("Name".to_string(), name)]);
}

#[test]
fn a_rename_marks_the_volume_has_the_host_do_it_and_then_changes_the_tags() {
    for (platform, host) in LINUX {
        for (old, given, label) in RENAMES {
            let w = World::new(
                "disk-rename",
                platform,
                vec![there(old), vol(SECOND, "E", 64)],
            );
            let (read, stack) = (READ.replace(PLATFORM, platform), stack_read(platform));
            let ran = w.disk(&rename_to(given, REPO), 0);
            ran.result.unwrap();
            let [mark, name, drop] = rename_calls(host, old);
            assert_eq!(
                w.ec2.calls(),
                [INSTANCES, &stack, &read, &mark, &name, &drop]
            );
            assert_eq!(ran.ssh, [format!("remote-form[rename {VOLUME} {REPO}]")]);
            assert_eq!(w.reach.calls().len(), 1, "It signs once");
            let [done, change] = renamed_lines(host, old, label);
            assert_eq!(
                ran.lines,
                [
                    format!("Renaming disk {label} to {REPO} on the host..."),
                    done,
                    change
                ]
            );
            assert!(w.ec2.regions.borrow().iter().all(|r| r == REGION));
            w.ec2.volumes.borrow_mut().retain(|v| v.id == VOLUME);
            is_renamed(&w);
            // Run again, there is nothing to do, and the host is not asked.
            let ran = w.disk(&rename_to(given, REPO), 0);
            ran.result.unwrap();
            assert!(ran.ssh.is_empty());
            assert_eq!(w.ec2.calls(), [INSTANCES, &stack, &read]);
            assert_eq!(
                ran.lines,
                [format!(
                    "Host '{host}' has no disk {label} and has a disk {REPO} already; there is nothing to rename."
                )]
            );
            // -Quiet hides every line of it.
            let w = World::new("disk-rename-quiet", platform, vec![there(old)]);
            let ran = w.disk(&["-Quiet", "-Rename", given, "-Name", REPO], 0);
            ran.result.unwrap();
            assert!(ran.lines.is_empty());
        }
    }
}

/// What a real ssh sends: the host's own program, by the platform's own text.
#[test]
fn a_rename_sends_the_host_its_own_programs_rename() {
    for (platform, _) in LINUX {
        let mut w = World::new("disk-rename-script", platform, vec![there("D")]);
        w.reach.seam = None;
        let ran = w.disk(&rename_to("D", REPO), 0);
        ran.result.unwrap();
        assert_eq!(
            ran.ssh,
            [format!(
                "if test -x /usr/local/sbin/agentspace-disk; then sudo -n /usr/local/sbin/agentspace-disk rename --volume {VOLUME} --to {REPO}; c=$?; if test $c -eq 2; then echo 'agentspace-disk on this host cannot rename a disk yet; run agentspace-operator sync first' >&2; fi; exit $c; fi; echo 'agentspace-disk is not on this host; run agentspace-operator sync first' >&2; exit 1"
            )]
        );
    }
}

#[test]
fn a_rename_that_may_not_start_is_refused_with_nothing_called_after_the_read() {
    for (platform, host) in LINUX {
        for (old, given, label) in RENAMES {
            let not_attached = format!(
                "agentspace: Disk {label} of '{host}' is not attached to it, so it was not renamed; run 'agentspace-operator disk -Host demo -Platform {platform} -Add {old} -GiB 200' first."
            );
            let other = |name: &str| vol(SECOND, name, 64);
            for (volumes, message) in [
                (
                    vec![there(old), other(REPO)],
                    format!(
                        "agentspace: Host '{host}' already has a disk {REPO}, so disk {label} was not renamed and nothing was changed."
                    ),
                ),
                // Another disk's rename to the same name, which stopped.
                (
                    vec![there(old), other("E").tagged(MARK, REPO)],
                    format!(
                        "agentspace: Disk E: of '{host}' is being renamed to {REPO}, so disk {label} was not renamed and nothing was changed."
                    ),
                ),
                (
                    vec![other("E")],
                    format!(
                        "agentspace: Host '{host}' has no disk {label}, so nothing was renamed."
                    ),
                ),
                (
                    vec![],
                    format!(
                        "agentspace: Host '{host}' has no disk {label}, so nothing was renamed."
                    ),
                ),
                (
                    vec![there(old), other(old)],
                    format!(
                        "agentspace: Host '{host}' has more than one disk {label} ({VOLUME} and {SECOND}), so no disk was changed; delete the one that is not wanted by hand first."
                    ),
                ),
                (
                    vec![vol(VOLUME, REPO, 64), other(REPO)],
                    format!(
                        "agentspace: Host '{host}' has more than one disk {REPO} ({VOLUME} and {SECOND}), so no disk was changed; delete the one that is not wanted by hand first."
                    ),
                ),
                (vec![vol(VOLUME, old, 200)], not_attached.clone()),
                // The host may have renamed a marked one, and would refuse its old name.
                (
                    vec![vol(VOLUME, old, 200).tagged(MARK, REPO)],
                    not_attached.replace(&format!("-Add {old} "), &format!("-Add {REPO} ")),
                ),
                (
                    vec![vol(VOLUME, old, 200).on(OTHER, "attached")],
                    not_attached.clone(),
                ),
                (
                    vec![vol(VOLUME, old, 200).on(INSTANCE, "detaching")],
                    not_attached.clone(),
                ),
            ] {
                let w = World::new("disk-rename-refused", platform, volumes.clone());
                let ran = w.disk(&rename_to(given, REPO), 0);
                assert!(ran.lines.is_empty() && ran.ssh.is_empty(), "{volumes:?}");
                assert_eq!(ran.refusal(), message, "{volumes:?}");
                assert_eq!(
                    w.ec2.calls(),
                    [
                        INSTANCES,
                        &stack_read(platform),
                        &READ.replace(PLATFORM, platform)
                    ],
                    "{volumes:?}"
                );
                assert!(w.reach.calls().is_empty());
            }
            let w = World::new("disk-rename-stopped", platform, vec![there(old)]);
            *w.ec2.instance_state.borrow_mut() = "stopped".to_string();
            assert_eq!(
                w.disk(&rename_to(given, REPO), 0).refusal(),
                format!(
                    "agentspace: Host '{host}' is not running, so no disk was changed; take a lease first, then run this again."
                )
            );
            assert_eq!(w.ec2.calls(), [INSTANCES]);
            let held = agentspace_hosts::try_run_lock_keyed(&w.ctx.home, &w.key)
                .unwrap()
                .unwrap();
            assert_eq!(
                w.disk(&rename_to(given, REPO), 0).refusal(),
                format!(
                    "agentspace: A provisioning run or deploy for '{host}' is already running; no disk was changed."
                )
            );
            assert!(w.ec2.calls().is_empty());
            drop(held);
        }
    }
}

/// AWS calls the disk by its old name until the host has done its part. The mark that is left changes
/// nothing, and is not made twice.
#[test]
fn a_rename_the_host_refuses_leaves_the_name_and_goes_on_by_the_same_command() {
    for (platform, host) in LINUX {
        for (old, given, label) in RENAMES {
            // An ssh that could not connect, and a program that has no rename, are no other refusal.
            for exit in [1, 2, 255] {
                let w = World::new("disk-rename-in-use", platform, vec![there(old)]);
                let ran = w.disk(&["-Quiet", "-Rename", given, "-Name", REPO], exit);
                assert_eq!(
                    ran.refusal(),
                    format!(
                        "agentspace: The host did not rename disk {label}, so it is still called that. The lines above say why; running the same command again goes on from there."
                    )
                );
                let (read, stack) = (READ.replace(PLATFORM, platform), stack_read(platform));
                let [mark, name, drop] = rename_calls(host, old);
                assert_eq!(w.ec2.calls(), [INSTANCES, &stack, &read, &mark]);
                assert_eq!(w.volumes()[0].name, old);
                w.disk(&["-Add", old, "-GiB", "200"], 0).result.unwrap();
                assert_eq!(w.ec2.calls(), [INSTANCES, &stack, &read]);
                w.disk(&rename_to(given, REPO), 0).result.unwrap();
                assert_eq!(w.ec2.calls(), [INSTANCES, &stack, &read, &name, &drop]);
                is_renamed(&w);
            }
        }
        // One that could not sign for the host fails with that alone.
        let mut w = World::new("disk-rename-sign", platform, vec![there("D")]);
        w.reach = w.reach.failing("access", "agentspace: No certificate.");
        let ran = w.disk(&rename_to("D", REPO), 0);
        assert!(ran.ssh.is_empty());
        assert_eq!(ran.refusal(), "agentspace: No certificate.");
        assert_eq!(w.volumes()[0].name, "D");
    }
}

/// A mark is what finds the disk by the name that a rename was giving it, so another rename MUST NOT
/// replace it. It is refused before the disk's place is looked at, and nothing is changed.
#[test]
fn a_disk_that_is_being_renamed_is_given_no_other_name_until_that_is_finished() {
    for (platform, host) in LINUX {
        for (old, given, label) in RENAMES {
            const THIRD: &str = "swimcoach-build-cache";
            for volume in [there(old), vol(VOLUME, old, 200)] {
                let volume = volume.tagged(MARK, THIRD);
                let w = World::new("disk-rename-marked", platform, vec![volume.clone()]);
                let ran = w.disk(&rename_to(given, REPO), 0);
                assert!(ran.lines.is_empty() && ran.ssh.is_empty());
                assert_eq!(
                    ran.refusal(),
                    format!(
                        "agentspace: Disk {label} of '{host}' is being renamed to {THIRD}, so it was not given another name. Run 'agentspace-operator disk -Host demo -Platform {platform} -Rename {old} -Name {THIRD}' first, then rename it again."
                    )
                );
                let (read, stack) = (READ.replace(PLATFORM, platform), stack_read(platform));
                assert_eq!(w.ec2.calls(), [INSTANCES, &stack, &read]);
                assert!(w.reach.calls().is_empty());
                assert_eq!(w.volumes(), [volume]);
            }
            // The two lines it gives, one after the other.
            let w = World::new(
                "disk-rename-marked-then",
                platform,
                vec![there(old).tagged(MARK, THIRD)],
            );
            w.disk(&rename_to(given, THIRD), 0).result.unwrap();
            w.disk(&rename_to(THIRD, REPO), 0).result.unwrap();
            is_renamed(&w);
        }
    }
}

/// A rename that stopped before its last step left the disk's own name as its mark, which finds it no
/// better than its name does. So a rename to yet another name starts from there, and clears it all.
#[test]
fn a_mark_that_is_the_disks_own_name_gives_way_to_a_later_rename() {
    let volume = there(PHOTOS)
        .tagged("agentspace-letter", "D")
        .tagged(MARK, PHOTOS);
    let w = World::new("disk-rename-own-mark", LINUX_ARM64, vec![volume]);
    w.disk(&rename_to(PHOTOS, REPO), 0).result.unwrap();
    let calls: Vec<String> = w.ec2.calls().into_iter().filter(|c| is_change(c)).collect();
    assert_eq!(calls, rename_calls("demo", "D"));
    is_renamed(&w);
}

/// Only a disk's own mark says that its rename is unfinished: a mark for another name is another
/// rename's, and a letter's tag with no mark is nobody's.
#[test]
fn a_disk_that_has_the_new_name_and_no_mark_for_it_is_left_alone() {
    for volume in [
        there(REPO).tagged(MARK, PHOTOS),
        there(REPO).tagged("agentspace-letter", "D"),
        there(REPO)
            .tagged("agentspace-letter", "D")
            .tagged(MARK, PHOTOS),
    ] {
        let w = World::new("disk-rename-nothing", LINUX_ARM64, vec![volume.clone()]);
        let ran = w.disk(&rename_to("D", REPO), 0);
        ran.result.unwrap();
        assert_eq!(
            ran.lines,
            [
                "Host 'demo' has no disk D: and has a disk agentspace-git-repo already; there is nothing to rename."
            ]
        );
        assert!(!w.ec2.calls().iter().any(|c| is_change(c)));
        assert_eq!(w.volumes(), [volume]);
    }
}

/// The fault this order mends: a rename refused as in use left its mark, and an add of the new name with
/// more than the disk has raised it before the host refused it.
#[test]
fn an_add_of_the_new_name_after_a_refused_rename_changes_nothing_in_aws() {
    for (platform, host) in LINUX {
        for (old, given, label) in RENAMES {
            let w = World::new("disk-rename-then-add", platform, vec![there(old)]);
            w.disk(&rename_to(given, REPO), 1).refusal();
            let after = w.volumes();
            w.ec2.calls();
            // The host can take the name, since nothing is at its place, and refuses the disk.
            let remote = FakeRemote::new(1);
            remote.first.borrow_mut().push_back(0);
            let ran = w.disk_over(&["-Add", REPO, "-GiB", "500"], remote);
            assert_eq!(ran.ssh.len(), 2);
            assert_eq!(
                ran.refusal(),
                format!(
                    "agentspace: The host did not take disk {label} of '{host}' as {REPO}, so its rename is not finished and its size was not changed. The line above says why. Run 'agentspace-operator disk -Host demo -Platform {platform} -Rename {old} -Name {REPO}' first."
                )
            );
            assert!(!w.ec2.calls().iter().any(|c| is_change(c)));
            assert_eq!(w.volumes(), after);
        }
    }
}

/// A run stopped at each of its calls: the instance, the stack, the disks, the mark, the name, the old tags.
#[test]
fn a_rename_stopped_at_any_step_is_finished_by_the_same_command_or_by_an_add_of_the_new_name() {
    for (platform, host) in LINUX {
        for (old, given, label) in RENAMES {
            let again = format!(
                "'agentspace-operator disk -Host demo -Platform {platform} -Rename {old} -Name {REPO}'"
            );
            for at in 0..6 {
                for stop in [Stop::Before(at), Stop::After(at)] {
                    let stopped = || {
                        let w = World::new("disk-rename-stopped-at", platform, vec![there(old)]);
                        w.ec2.stop.set(Some(stop));
                        let ran = w.disk(&["-Quiet", "-Rename", given, "-Name", REPO], 0);
                        assert_eq!(ran.ssh.len(), usize::from(at > 3), "{stop:?}");
                        w.ec2.stop.set(None);
                        w.ec2.calls();
                        (w, ran)
                    };
                    let (w, ran) = stopped();
                    let cut = "agentspace: The call was cut off.";
                    let lines = ran.lines.clone();
                    let refusal = ran.refusal();
                    let finish = match at {
                        4 => format!(
                            "agentspace: The host has disk {label} at /data/{REPO} now, but AWS still calls it {label}. Run {again} to finish."
                        ),
                        5 => format!(
                            "agentspace: Disk {label} of '{host}' is {REPO} now, but the rename's old tags are still on it in AWS. Run {again} to finish."
                        ),
                        _ => cut.to_string(),
                    };
                    assert_eq!(refusal, finish, "{stop:?}");
                    assert_eq!(lines, vec![cut; usize::from(at > 3)], "{stop:?}");

                    let done = stop == Stop::After(5);
                    let ran = w.disk(&rename_to(given, REPO), 0);
                    ran.result.unwrap();
                    is_renamed(&w);
                    // Once AWS has the new name the host is not asked again.
                    let named = at == 5 || stop == Stop::After(4);
                    assert_eq!(ran.ssh.len(), usize::from(!named), "{stop:?}");
                    if !done {
                        assert_eq!(
                            ran.lines[ran.lines.len() - 2..],
                            renamed_lines(host, old, label)
                        );
                    }

                    // An add of the new name takes the marked disk, and makes no other.
                    if stop == Stop::After(3) || at > 3 {
                        let (w, _) = stopped();
                        w.disk(&["-Add", REPO, "-GiB", "200"], 0).result.unwrap();
                        let calls = w.ec2.calls();
                        assert!(!calls.iter().any(|c| c.contains("create-volume")));
                        assert_eq!(w.volumes().len(), 1, "{stop:?}");
                        assert_eq!(w.volumes()[0].name, REPO, "{stop:?}");
                    }
                    // One of the old name finds the disk for as long as AWS calls it that. The host refuses it.
                    if !named {
                        let (w, _) = stopped();
                        let ran = w.disk(&["-Add", old, "-GiB", "200"], 1);
                        assert!(ran.refusal().starts_with("agentspace: The host "));
                        assert!(!w.ec2.calls().iter().any(|c| is_change(c)), "{stop:?}");
                    }
                }
            }
        }
    }
}
