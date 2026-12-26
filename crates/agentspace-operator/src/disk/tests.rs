//! `disk` against stand-ins (docs/operator.md, disk; D206 E2 to E5, D209 X7 to X14), and `retire`'s
//! refusal of a host that has a disk. Every test runs in a throwaway home, over a stand-in for EC2 that holds volumes and
//! moves them as AWS does, one read late; the host's own part is a stand-in ssh's exit code.

use std::cell::{Cell, RefCell};

use agentspace_ca::CaEnv;
use agentspace_hosts::{Host, HostState, Hosts, LINUX_ARM64, hosts_path};
use agentspace_operator_api::{Aws, AwsError, Context};
use serde_json::json;

use super::*;
use crate::testing::{FakeClock, FakeReach, FakeRemote, FakeSay, StandinSeam, TempHome};
use crate::{Outcome, Parsed, dispatch, parse};

const PLATFORM: &str = "windows/amd64";
const PROJECT: &str = "demo";
const HOST: &str = "demo.windows-amd64";
const REGION: &str = "eu-west-3";
const ZONE: &str = "eu-west-3b";
const INSTANCE: &str = "i-0123456789abcdef0";
const OTHER: &str = "i-0fedcba9876543210";
const VOLUME: &str = "vol-0a40b1c2d3e4f5a60";
const SECOND: &str = "vol-0b51c2d3e4f5a6071";

const READ: &str = "ec2 describe-volumes --filters Name=tag:agentspace-project,Values=demo Name=tag:agentspace-platform,Values=windows/amd64";
const CREATE: &str = "ec2 create-volume --availability-zone eu-west-3b --volume-type gp3 --size 200 --iops 16000 --throughput 1000 --encrypted --tag-specifications ResourceType=volume,Tags=[{Key=Name,Value=demo.windows-amd64-D},{Key=agentspace-project,Value=demo},{Key=agentspace-platform,Value=windows/amd64},{Key=agentspace-letter,Value=D}]";
const ATTACH: &str = "ec2 attach-volume --volume-id vol-0a40b1c2d3e4f5a60 --instance-id i-0123456789abcdef0 --device xvdf";
const DETACH: &str = "ec2 detach-volume --volume-id vol-0a40b1c2d3e4f5a60";
const DELETE: &str = "ec2 delete-volume --volume-id vol-0a40b1c2d3e4f5a60";
const INSTANCES: &str = "ec2 describe-instances --instance-ids i-0123456789abcdef0";

const ADD: &[&str] = &["-Add", "D", "-GiB", "200"];
const REMOVE: &[&str] = &["-Remove", "D", "-Confirm", "demo.windows-amd64:D"];

#[derive(Debug, Clone)]
struct Vol {
    id: String,
    letter: char,
    gib: i64,
    state: String,
    zone: String,
    attached: Option<(String, String)>,
}

fn vol(id: &str, letter: char, gib: i64) -> Vol {
    Vol {
        id: id.to_string(),
        letter,
        gib,
        state: "available".to_string(),
        zone: ZONE.to_string(),
        attached: None,
    }
}

impl Vol {
    fn on(mut self, instance: &str, state: &str) -> Vol {
        self.state = "in-use".to_string();
        self.attached = Some((instance.to_string(), state.to_string()));
        self
    }
    fn state(mut self, state: &str) -> Vol {
        self.state = state.to_string();
        self
    }
}

/// A call that fails: before it took effect, or after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    Before(usize),
    After(usize),
}

/// EC2 as `disk` sees it, and `retire`'s CloudFormation: a change shows as under way in the next read
/// and as done in the one after.
struct Ec2 {
    /// The platform every volume's tag names.
    platform: String,
    volumes: RefCell<Vec<Vol>>,
    /// The state of the host's own instance, and of any other.
    instance_state: RefCell<String>,
    other_state: RefCell<String>,
    calls: RefCell<Vec<String>>,
    regions: RefCell<Vec<String>>,
    outputs: RefCell<Vec<Output>>,
    stop: Cell<Option<Stop>>,
    /// A detach that never ends.
    stuck: Cell<bool>,
    /// The answer of every `describe-volumes`, in place of the volumes'.
    answer: RefCell<Option<Value>>,
    /// The answer of every call whose line starts with the text, in place of its own.
    answers: RefCell<Vec<(String, Result<Value, AwsError>)>>,
    stack_deleted: Cell<bool>,
}

impl Ec2 {
    fn new(platform: &str, volumes: Vec<Vol>) -> Ec2 {
        Ec2 {
            platform: platform.to_string(),
            volumes: RefCell::new(volumes),
            instance_state: RefCell::new("running".to_string()),
            other_state: RefCell::new("running".to_string()),
            calls: RefCell::default(),
            regions: RefCell::default(),
            outputs: RefCell::default(),
            stop: Cell::new(None),
            stuck: Cell::new(false),
            answer: RefCell::default(),
            answers: RefCell::default(),
            stack_deleted: Cell::new(false),
        }
    }

    /// The calls since the last time this was asked.
    fn calls(&self) -> Vec<String> {
        std::mem::take(&mut self.calls.borrow_mut())
    }

    fn describe_volumes(&self) -> Value {
        if let Some(answer) = &*self.answer.borrow() {
            return answer.clone();
        }
        let mut volumes = self.volumes.borrow_mut();
        let shown: Vec<Value> = volumes
            .iter()
            .map(|v| {
                let attachments: Vec<Value> = v
                    .attached
                    .iter()
                    .map(|(i, s)| json!({"InstanceId": i, "State": s, "VolumeId": v.id}))
                    .collect();
                json!({
                    "VolumeId": v.id, "Size": v.gib, "State": v.state, "VolumeType": "gp3",
                    "AvailabilityZone": v.zone, "Attachments": attachments,
                    "Tags": [
                        {"Key": "agentspace-project", "Value": PROJECT},
                        {"Key": "agentspace-letter", "Value": v.letter.to_string()},
                    ],
                })
            })
            .collect();
        for v in volumes.iter_mut() {
            match v.attached.as_ref().map(|(_, s)| s.as_str()) {
                Some("attaching") => v.attached.as_mut().unwrap().1 = "attached".to_string(),
                Some("detaching") if !self.stuck.get() => {
                    v.attached = None;
                    v.state = "available".to_string();
                }
                _ if v.state == "creating" => v.state = "available".to_string(),
                _ => {}
            }
        }
        volumes.retain(|v| v.state != "deleting");
        json!({ "Volumes": shown })
    }

    fn act(&self, call: &Call) -> Result<Value, AwsError> {
        let of = |name: &str| {
            call.args
                .iter()
                .position(|a| *a == name)
                .map(|at| call.args[at + 1].to_string())
        };
        let mut volumes = match call.operation {
            "describe-volumes" => {
                let asked = format!("Name=tag:agentspace-platform,Values={}", self.platform);
                if !call.args.contains(&asked.as_str()) {
                    return Ok(json!({"Volumes": []}));
                }
                return Ok(self.describe_volumes());
            }
            "describe-instances" => {
                let state = if call.args.contains(&INSTANCE) {
                    &self.instance_state
                } else {
                    &self.other_state
                };
                return Ok(json!({"Reservations": [{"Instances": [{
                    "State": {"Name": *state.borrow()},
                    "Placement": {"AvailabilityZone": ZONE},
                }]}]}));
            }
            "describe-stacks" if self.stack_deleted.get() => {
                return Err(AwsError::Failed("Stack does not exist".to_string()));
            }
            "describe-stacks" => {
                return Ok(json!({"Stacks": [{"StackStatus": "CREATE_COMPLETE"}]}));
            }
            "delete-stack" => {
                self.stack_deleted.set(true);
                return Ok(json!({}));
            }
            _ => self.volumes.borrow_mut(),
        };
        if call.operation == "create-volume" {
            let tags = of("--tag-specifications").unwrap();
            let letter = tags.split("agentspace-letter,Value=").nth(1).unwrap();
            volumes.push(
                vol(
                    VOLUME,
                    letter.chars().next().unwrap(),
                    of("--size").unwrap().parse().unwrap(),
                )
                .state("creating"),
            );
            return Ok(json!({}));
        }
        let id = of("--volume-id").unwrap();
        let v = volumes.iter_mut().find(|v| v.id == id).expect("a volume");
        match call.operation {
            "attach-volume" => {
                assert_eq!(v.state, "available", "attached only when available");
                *v = v.clone().on(&of("--instance-id").unwrap(), "attaching");
            }
            "detach-volume" => v.attached.as_mut().unwrap().1 = "detaching".to_string(),
            "modify-volume" => v.gib = of("--size").unwrap().parse().unwrap(),
            "delete-volume" => {
                assert_eq!(v.attached, None, "deleted only when attached to nothing");
                v.state = "deleting".to_string();
            }
            other => panic!("not a call of disk's: {other}"),
        }
        Ok(json!({}))
    }
}

impl Aws for Ec2 {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        let mut line = format!("{} {}", call.service, call.operation);
        for arg in call.args {
            line.push(' ');
            line.push_str(arg);
        }
        let at = self.calls.borrow().len();
        let scripted =
            self.answers.borrow().iter().find_map(|(start, answer)| {
                line.starts_with(start.as_str()).then(|| answer.clone())
            });
        self.calls.borrow_mut().push(line);
        self.regions.borrow_mut().push(call.region.to_string());
        self.outputs.borrow_mut().push(call.output);
        let cut = || Err(AwsError::Failed("The call was cut off.".to_string()));
        if self.stop.get() == Some(Stop::Before(at)) {
            return cut();
        }
        let answer = scripted.unwrap_or_else(|| self.act(call));
        if self.stop.get() == Some(Stop::After(at)) {
            return cut();
        }
        answer
    }
}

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
        let args: Vec<String> = line.iter().map(|s| s.to_string()).collect();
        let request = match parse(&args) {
            Parsed::Run(request) => request,
            other => panic!("{other:?}"),
        };
        let say = FakeSay::new(request.quiet);
        let remote = FakeRemote::new(exit);
        let result = dispatch(
            &request,
            &Parts {
                ctx: &self.ctx,
                ca_env: &self.ca_env,
                say: &say,
                report: &say,
                aws: &self.ec2,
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
                assert_eq!(
                    options,
                    &[
                        "-o",
                        "ClearAllForwardings=yes",
                        self.key.operator_alias().as_str()
                    ]
                );
                command.clone().unwrap()
            })
            .collect();
        Ran {
            result,
            lines: say.lines(),
            ssh,
        }
    }

    fn disk(&self, rest: &[&str], exit: i32) -> Ran {
        let mut line = vec!["disk", "-Host", PROJECT, "-Platform", &self.key.platform];
        line.extend(rest);
        self.run_line(&line, exit)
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

fn is_change(call: &str) -> bool {
    !call.contains(" describe-")
}

// ---- The list ------------------------------------------------------------------------------------

#[test]
fn the_list_is_one_read_in_letter_order_whatever_quiet_says() {
    let w = World::windows(
        "disk-list",
        vec![
            vol(SECOND, 'E', 64),
            vol("vol-0c", 'G', 32).state("creating"),
            vol("vol-0d", 'F', 32).state("deleting"),
            vol(VOLUME, 'D', 200).on(INSTANCE, "attached"),
        ],
    );
    for rest in [&[][..], &["-Quiet"]] {
        let ran = w.disk(rest, 0);
        ran.result.unwrap();
        assert_eq!(
            ran.lines,
            [
                "D:        200 GiB gp3 (vol-0a40b1c2d3e4f5a60), attached",
                "E:        64 GiB gp3 (vol-0b51c2d3e4f5a6071), not attached",
                if rest.is_empty() {
                    "G:        32 GiB gp3 (vol-0c), creating"
                } else {
                    "G:        32 GiB gp3 (vol-0c), not attached"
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
        [INSTANCES, READ, CREATE, READ, READ, ATTACH, READ, READ]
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
    assert_eq!(w.ec2.outputs.borrow()[2], Output::Checked);
    // Run again, it changes nothing: the host's part alone runs.
    let ran = w.disk(ADD, 0);
    ran.result.unwrap();
    assert_eq!(w.ec2.calls(), [INSTANCES, READ]);
    assert_eq!(ran.ssh, [SET_UP]);
}

#[test]
fn an_add_stopped_at_any_call_is_finished_by_the_same_command_with_one_volume() {
    for at in 0..8 {
        for stop in [Stop::Before(at), Stop::After(at)] {
            let w = World::windows("disk-add-stopped", vec![]);
            w.ec2.stop.set(Some(stop));
            let ran = w.disk(ADD, 0);
            assert!(ran.result.is_err(), "{stop:?}");
            assert!(ran.ssh.is_empty(), "{stop:?}");
            w.ec2.stop.set(None);
            w.ec2.calls();
            let ran = w.disk(ADD, 0);
            ran.result.unwrap();
            assert_eq!(ran.ssh, [SET_UP], "{stop:?}");
            let volumes = w.volumes();
            assert_eq!(volumes.len(), 1, "{stop:?}");
            assert_eq!(
                volumes[0].attached,
                Some((INSTANCE.to_string(), "attached".to_string())),
                "{stop:?}"
            );
        }
    }
}

#[test]
fn an_add_whose_host_step_failed_says_so_and_is_finished_by_the_same_command() {
    let w = World::windows("disk-add-host", vec![]);
    assert_eq!(
        w.disk(ADD, 1).refusal(),
        "agentspace: The host did not set disk D: up; the volume is made and attached, and running the same command again goes on from there. The line above says why."
    );
    w.ec2.calls();
    w.disk(ADD, 0).result.unwrap();
    assert_eq!(w.ec2.calls(), [INSTANCES, READ]);
}

#[test]
fn an_add_waits_for_a_disk_that_is_on_its_way() {
    for (volume, calls) in [
        (
            vol(VOLUME, 'D', 200).state("creating"),
            &[INSTANCES, READ, READ, ATTACH, READ, READ][..],
        ),
        (
            vol(VOLUME, 'D', 200).on(INSTANCE, "attaching"),
            &[INSTANCES, READ, READ],
        ),
        (
            vol(VOLUME, 'D', 200).on(OTHER, "detaching"),
            &[INSTANCES, READ, READ, ATTACH, READ, READ],
        ),
        (
            vol(VOLUME, 'D', 200),
            &[INSTANCES, READ, ATTACH, READ, READ],
        ),
    ] {
        let w = World::windows("disk-add-moving", vec![volume]);
        let ran = w.disk(ADD, 0);
        ran.result.unwrap();
        assert_eq!(w.ec2.calls(), calls);
        assert_eq!(ran.ssh, [SET_UP]);
    }
}

#[test]
fn an_add_that_cannot_be_is_refused_before_any_change() {
    let elsewhere = Vol {
        zone: "eu-west-3a".to_string(),
        ..vol(VOLUME, 'D', 200)
    };
    for (volumes, message) in [
        (
            vec![vol(VOLUME, 'D', 100)],
            "agentspace: Host 'demo.windows-amd64' already has a D: of 100 GiB, not 200. If a -Grow to 200 GiB was just run, run this again in a minute; if none was, disk -Grow D adds to it.",
        ),
        (
            vec![vol(VOLUME, 'D', 300)],
            "agentspace: Host 'demo.windows-amd64' already has a D: of 300 GiB; disk -Grow D adds to it.",
        ),
        (
            vec![elsewhere],
            "agentspace: Disk D: of 'demo.windows-amd64' is in eu-west-3a and the host is in eu-west-3b, so it cannot be attached to this host; nothing was changed.",
        ),
        (
            vec![vol(VOLUME, 'D', 200).state("error")],
            "agentspace: Disk D: of 'demo.windows-amd64' is in the state error, so it cannot be used; remove it with 'agentspace-operator disk -Host demo -Platform windows/amd64 -Remove D -Confirm demo.windows-amd64:D', then add it again.",
        ),
        (
            vec![vol(VOLUME, 'D', 200).on(OTHER, "attached")],
            "agentspace: Disk D: of 'demo.windows-amd64' is attached to another instance, so it was not attached to this one.",
        ),
        (
            vec![vol(VOLUME, 'D', 200), vol(SECOND, 'D', 200)],
            "agentspace: Host 'demo.windows-amd64' has more than one disk D: (vol-0a40b1c2d3e4f5a60 and vol-0b51c2d3e4f5a6071), so no disk was changed; delete the one that is not wanted by hand first.",
        ),
    ] {
        let w = World::windows("disk-add-refused", volumes);
        let ran = w.disk(ADD, 0);
        assert!(ran.ssh.is_empty() && ran.lines.is_empty());
        assert_eq!(ran.refusal(), message);
        assert_eq!(w.ec2.calls(), [INSTANCES, READ]);
    }
}

#[test]
fn an_add_and_a_grow_are_refused_on_a_host_that_is_not_running() {
    for rest in [ADD, &["-Grow", "D", "-GiB", "1"]] {
        let w = World::windows("disk-stopped-host", vec![vol(VOLUME, 'D', 200)]);
        *w.ec2.instance_state.borrow_mut() = "stopped".to_string();
        assert_eq!(
            w.disk(rest, 0).refusal(),
            "agentspace: Host 'demo.windows-amd64' is not running, so no disk was changed; take a lease first, then run this again."
        );
        assert_eq!(w.ec2.calls(), [INSTANCES]);
    }
}

#[test]
fn a_wait_ends_after_five_minutes_and_says_what_it_waited_for() {
    let w = World::windows(
        "disk-deadline",
        vec![vol(VOLUME, 'D', 200).on(OTHER, "detaching")],
    );
    w.ec2.stuck.set(true);
    assert_eq!(
        w.disk(ADD, 0).refusal(),
        "agentspace: Waited 5 minutes for disk D: of 'demo.windows-amd64' to be available, and it is not; running the same command again goes on from there."
    );
    assert_eq!(w.clock.slept.borrow().iter().sum::<Duration>(), DEADLINE);
    // The first read of the add, then one at once and one after each of the 60 pauses.
    assert_eq!(w.ec2.calls().len(), 1 + 1 + 61);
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
        vec![vol(VOLUME, 'D', 200).on(INSTANCE, "attached")],
    );
    let ran = w.disk(&["-Grow", "d", "-GiB", "64"], 0);
    ran.result.unwrap();
    assert_eq!(
        w.ec2.calls(),
        [
            INSTANCES,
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
        vec![vol(VOLUME, 'D', 200).on(INSTANCE, "attached")],
    );
    assert_eq!(
        w.disk(&["-Grow", "D", "-GiB", "64"], 1).refusal(),
        not_grown
    );
    w.ec2.calls();
    let ran = w.disk(&["-Add", "D", "-GiB", "264"], 0);
    ran.result.unwrap();
    assert_eq!(w.ec2.calls(), [INSTANCES, READ]);
    assert_eq!(ran.ssh, ["remote-form[set-up vol-0a40b1c2d3e4f5a60 D 264]"]);

    // One that could not even sign for the host says the same, after the cause.
    let mut w = World::windows(
        "disk-grow-sign",
        vec![vol(VOLUME, 'D', 200).on(INSTANCE, "attached")],
    );
    w.reach = w.reach.failing("access", "agentspace: No certificate.");
    let ran = w.disk(&["-Grow", "D", "-GiB", "64", "-Quiet"], 0);
    assert_eq!(ran.lines, ["agentspace: No certificate."]);
    assert_eq!(ran.refusal(), not_grown);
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
            vec![vol(VOLUME, 'D', 200)],
            "1",
            "agentspace: Disk D: of 'demo.windows-amd64' is not attached to it, so it was not grown; run 'agentspace-operator disk -Host demo -Platform windows/amd64 -Add D -GiB 200' first.",
        ),
        (
            vec![vol(VOLUME, 'D', 200).on(INSTANCE, "attached")],
            "16185",
            "agentspace: Disk D: is 200 GiB and would be 16385 GiB, more than the 16384 GiB a disk can be; nothing was changed.",
        ),
    ] {
        let w = World::windows("disk-grow-refused", volumes);
        assert_eq!(w.disk(&["-Grow", "D", "-GiB", gib], 0).refusal(), message);
        assert_eq!(w.ec2.calls(), [INSTANCES, READ]);
    }
}

// ---- -Remove -------------------------------------------------------------------------------------

#[test]
fn a_remove_releases_detaches_waits_and_deletes_in_that_order() {
    let w = World::windows(
        "disk-remove",
        vec![
            vol(VOLUME, 'D', 200).on(INSTANCE, "attached"),
            vol(SECOND, 'E', 64).on(INSTANCE, "attached"),
        ],
    );
    let ran = w.disk(REMOVE, 0);
    ran.result.unwrap();
    assert_eq!(w.ec2.calls(), [READ, INSTANCES, DETACH, READ, READ, DELETE]);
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
        vec![vol(VOLUME, 'D', 200).on(INSTANCE, "attached")],
    );
    *w.ec2.instance_state.borrow_mut() = "stopped".to_string();
    let ran = w.disk(REMOVE, 1);
    ran.result.unwrap();
    assert!(ran.ssh.is_empty() && w.reach.calls().is_empty());
    assert_eq!(w.ec2.calls(), [READ, INSTANCES, DETACH, READ, READ, DELETE]);
}

#[test]
fn a_remove_of_a_disk_that_is_attached_to_nothing_deletes_it_at_once() {
    for state in ["available", "error"] {
        let w = World::windows("disk-remove-free", vec![vol(VOLUME, 'D', 200).state(state)]);
        w.disk(REMOVE, 1).result.unwrap();
        assert_eq!(w.ec2.calls(), [READ, DELETE], "{state}");
    }
}

#[test]
fn a_remove_stopped_at_any_call_is_finished_by_the_same_command() {
    for at in 0..6 {
        for stop in [Stop::Before(at), Stop::After(at)] {
            let w = World::windows(
                "disk-remove-stopped-at",
                vec![vol(VOLUME, 'D', 200).on(INSTANCE, "attached")],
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
        vec![vol(VOLUME, 'D', 200).on(INSTANCE, "attached")],
    );
    let ran = w.disk(REMOVE, 1);
    assert!(ran.lines.is_empty());
    assert_eq!(
        ran.refusal(),
        "agentspace: The host did not let go of disk D:, so it was not removed. Stop the host with down, then run this again."
    );
    assert_eq!(w.ec2.calls(), [READ, INSTANCES]);
}

#[test]
fn a_detach_that_is_not_read_as_finished_is_never_followed_by_a_delete() {
    let w = World::windows(
        "disk-remove-stuck",
        vec![vol(VOLUME, 'D', 200).on(INSTANCE, "attached")],
    );
    w.ec2.stuck.set(true);
    let stuck = "agentspace: Waited 5 minutes for disk D: of 'demo.windows-amd64' to be detached, and it is not; running the same command again goes on from there.";
    assert_eq!(w.disk(REMOVE, 0).refusal(), stuck);
    let calls = w.ec2.calls();
    assert_eq!(calls[..3], [READ, INSTANCES, DETACH]);
    assert!(calls[3..].iter().all(|c| c == READ), "{calls:?}");
    // A rerun asks for no second detach, and still deletes nothing.
    assert_eq!(w.disk(REMOVE, 0).refusal(), stuck);
    assert!(w.ec2.calls().iter().all(|c| c == READ));
    // Once it is finished, the same command deletes the disk.
    w.ec2.stuck.set(false);
    w.disk(REMOVE, 0).result.unwrap();
    assert_eq!(w.ec2.calls(), [READ, READ, DELETE]);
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
            vec![vol(VOLUME, 'E', 64).on(INSTANCE, "attached")],
            ("disk E: (64 GiB)", 'E'),
        ),
        (
            vec![vol(SECOND, 'E', 64), vol(VOLUME, 'D', 200)],
            ("disks D: (200 GiB) and E: (64 GiB)", 'D'),
        ),
        (
            vec![
                vol(SECOND, 'E', 64),
                vol("vol-0c", 'G', 32),
                vol(VOLUME, 'D', 200),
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
    let w = World::windows("disk-retire-leases", vec![vol(VOLUME, 'D', 200)]);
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
            vec![vol(VOLUME, 'D', 200).state("deleting")],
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

/// A Linux host's `-Remove D`, with what follows its confirmation.
fn linux_remove(w: &World, more: &[&str], exit: i32) -> Ran {
    let name = format!("{}:D", w.key.host_name());
    let mut rest = vec!["-Remove", "D", "-Confirm", &name];
    rest.extend(more);
    w.disk(&rest, exit)
}

fn attached() -> Vec<Vol> {
    vec![vol(VOLUME, 'D', 200).on(INSTANCE, "attached")]
}

#[test]
fn a_linux_hosts_disk_is_made_grown_and_removed_with_its_own_tag_device_and_steps() {
    for (platform, name) in LINUX {
        let read = READ.replace(PLATFORM, platform);
        let w = World::new("disk-linux", platform, vec![]);
        let ran = w.disk(ADD, 0);
        ran.result.unwrap();
        assert_eq!(
            w.ec2.calls(),
            [
                INSTANCES,
                &read,
                &CREATE.replace(HOST, name).replace(PLATFORM, platform),
                &read,
                &read,
                &ATTACH.replace("xvdf", "/dev/sdf"),
                &read,
                &read,
            ]
        );
        assert_eq!(ran.ssh, [SET_UP]);
        let ran = w.disk(&["-Grow", "D", "-GiB", "312"], 0);
        ran.result.unwrap();
        assert_eq!(ran.ssh, ["remote-form[set-up vol-0a40b1c2d3e4f5a60 D 512]"]);
        w.ec2.calls();
        let ran = linux_remove(&w, &[], 0);
        ran.result.unwrap();
        assert_eq!(
            ran.ssh,
            ["remote-form[release vol-0a40b1c2d3e4f5a60 D false]"]
        );
        assert_eq!(
            w.ec2.calls(),
            [&read, INSTANCES, DETACH, &read, &read, DELETE]
        );
        assert_eq!(
            ran.lines,
            [
                "Removing disk D: and everything on it...".to_string(),
                format!("Disk D: of '{name}' is gone."),
            ]
        );
    }
}

#[test]
fn each_letter_has_its_device_in_its_platforms_form() {
    let of = |platform| ['D', 'E', 'F', 'G'].map(|letter| device(platform, letter));
    assert_eq!(of(PLATFORM), ["xvdf", "xvdg", "xvdh", "xvdi"]);
    for (platform, _) in LINUX {
        assert_eq!(
            of(platform),
            ["/dev/sdf", "/dev/sdg", "/dev/sdh", "/dev/sdi"]
        );
    }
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
            (vol(VOLUME, 'D', 200), "running", "running", &not_attached),
            (
                vol(VOLUME, 'D', 200).on(INSTANCE, "detaching"),
                "running",
                "running",
                &not_attached,
            ),
            (
                vol(VOLUME, 'D', 200).on(INSTANCE, "busy"),
                "running",
                "running",
                &not_attached,
            ),
            (
                vol(VOLUME, 'D', 200).on(OTHER, "attached"),
                "running",
                "running",
                &elsewhere,
            ),
            (
                vol(VOLUME, 'D', 200).on(OTHER, "attached"),
                "running",
                "stopped",
                &not_attached,
            ),
            (
                vol(VOLUME, 'D', 200).on(INSTANCE, "attached"),
                "stopped",
                "running",
                &not_running,
            ),
            (
                vol(VOLUME, 'D', 200).on(INSTANCE, "attached"),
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
    // The calls from the detach on: detach, two reads, delete.
    for (platform, name) in LINUX {
        let finish = format!(
            "agentspace: The host found no work in git that is only on disk D: of '{name}', and let go of it, but it is not deleted. Finish with 'agentspace-operator disk -Host demo -Platform {platform} -Remove D -Confirm {name}:D -DiscardWork'."
        );
        for at in 2..6 {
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
                vol(VOLUME, 'D', 200).on(INSTANCE, "attached"),
                "running",
                true,
            ),
            (vol(VOLUME, 'D', 200), "running", false),
            (vol(VOLUME, 'D', 200).state("error"), "running", false),
            (
                vol(VOLUME, 'D', 200).on(INSTANCE, "detaching"),
                "running",
                false,
            ),
            (vol(VOLUME, 'D', 200).on(OTHER, "attached"), "stopped", true),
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
        vec![vol(VOLUME, 'D', 200).on(OTHER, "attached")],
    );
    let ran = linux_remove(&w, &["-DiscardWork"], 0);
    assert!(ran.ssh.is_empty());
    assert!(ran.refusal().contains("which is running"));
    assert!(!w.ec2.calls().iter().any(|c| is_change(c)));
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
    let w = World::new("disk-linux-gone", platform, vec![vol(VOLUME, 'D', 200)]);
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
            assert_eq!(calls.len(), reads.len() + 2, "{calls:?}");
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
        (vol(VOLUME, 'D', 200), &[][..], "is not attached to it"),
        (
            vol(VOLUME, 'D', 200).on(INSTANCE, "attached"),
            &[],
            "InvalidInstanceID.NotFound",
        ),
        (
            vol(VOLUME, 'D', 200).on(INSTANCE, "attached"),
            &["-DiscardWork"],
            "InvalidInstanceID.NotFound",
        ),
        (
            vol(VOLUME, 'D', 200).on(INSTANCE, "detaching"),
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
fn a_linux_disk_that_was_never_made_is_named_with_the_command_that_removes_it() {
    let w = World::new(
        "disk-linux-error",
        "linux/amd64",
        vec![vol(VOLUME, 'D', 200).state("error")],
    );
    assert_eq!(
        w.disk(ADD, 0).refusal(),
        "agentspace: Disk D: of 'demo.linux-amd64' is in the state error, so it cannot be used; remove it with 'agentspace-operator disk -Host demo -Platform linux/amd64 -Remove D -Confirm demo.linux-amd64:D -DiscardWork', then add it again."
    );
}

#[test]
fn retire_refuses_a_linux_host_that_has_a_disk_and_one_whose_disks_it_cannot_read() {
    for (platform, name) in LINUX {
        let w = World::new("disk-linux-retire", platform, vec![vol(VOLUME, 'E', 64)]);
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
