//! D259 H12 and H13. Parse the actual line, with another host on the same
//! platform first in the registry and a third on a different platform.

use super::*;
use agentspace_hosts::{LINUX_ARM64, host_dir_keyed};
use std::fs;

const PROJECT: &str = "orchard";
const BUILD: &str = "orchard.build";
const NAME: &str = "orchard.linux-arm64.build";
const WINDOWS: &str = "windows/amd64";

fn parsed(words: &[&str]) -> Request {
    let args: Vec<_> = words.iter().map(ToString::to_string).collect();
    let crate::Parsed::Run(request) = crate::parse(&args) else {
        panic!("The line for {} was refused", words[0]);
    };
    request
}

fn siblings() -> Hosts {
    let mut build = Record::new(
        &HostKey::named(PROJECT, LINUX_ARM64, "build"),
        HostState::Ready,
    );
    build.instance_id = Some(OTHER_ID.into());
    Hosts {
        hosts: vec![
            record(PROJECT, HostState::Ready, Some(ID)),
            build,
            record_on(PROJECT, WINDOWS, HostState::Ready, Some(WIN_ID)),
        ],
    }
}

/// Leave a file of the same name in all three folders. A command on the
/// middle host has no reason to touch either of the others, even for a lock.
fn prepare(hosts: &Hosts) -> TempHome {
    let home = home_with_registry("siblings", hosts);
    for h in &hosts.hosts {
        let folder = host_dir_keyed(&home.ctx().home, &h.key());
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("provision.log"), &h.stack).unwrap();
    }
    home
}

fn check_siblings(rig: &Rig, expected: &Hosts) {
    let home = &rig.ctx.home;
    assert!(agentspace_hosts::read(home).unwrap() == *expected);
    for h in [&expected.hosts[0], &expected.hosts[2]] {
        let folder = host_dir_keyed(home, &h.key());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        assert_eq!(
            fs::read_to_string(folder.join("provision.log")).unwrap(),
            h.stack
        );
    }
}

fn active(id: u32, host: Option<&str>, platform: &str) -> Value {
    let mut record =
        lease_on_platform(id, PROJECT, platform, "ready", Some(now_unix() + 900), None);
    if let Some(name) = host {
        record["host"] = json!(name);
    }
    record
}

#[test]
fn named_host_up() {
    let mut hosts = siblings();
    hosts.hosts[1].instance_id = None;
    let home = prepare(&hosts);
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(json!({"Stacks":[{"Outputs":[{"OutputKey":"InstanceId","OutputValue":OTHER_ID}]}]})),
            ok(instance("stopped")),
            ok(json!({})),
            ok(ping("Online")),
            ok(json!({"Command": {"CommandId": "command-1"}})),
            ok(json!({"Status": "Success", "StandardOutputContent": "patched\n"})),
        ],
    );
    rig.run(&parsed(&["up", "-Host", BUILD])).unwrap();
    let calls = rig.aws.calls();
    assert_eq!(calls.len(), 6);
    assert_eq!(
        calls[0],
        "cloudformation describe-stacks --stack-name agentspace-host-orchard--build"
    );
    assert!(calls[1] == format!("ec2 describe-instances --instance-ids {OTHER_ID}"));
    assert!(calls[2] == format!("ec2 start-instances --instance-ids {OTHER_ID}"));
    assert!(
        calls[3]
            == format!(
                "ssm describe-instance-information --filters Key=InstanceIds,Values={OTHER_ID}"
            )
    );
    assert!(calls[4].starts_with(&format!("ssm send-command --instance-ids {OTHER_ID} ")));
    assert!(
        calls[5]
            == format!(
                "ssm get-command-invocation --command-id command-1 --instance-id {OTHER_ID}"
            )
    );
    assert_eq!(
        start_lines(&rig.ctx.home),
        [format!(
            "host={NAME} start asked program=agentspace-operator alias=- nested=no"
        )]
    );
    assert!(
        rig.reach.calls()
            == [
                format!("access key:{NAME}"),
                format!("push {OTHER_ID} agentspace-host.{NAME} {NAME}"),
            ]
    );
    // The only change is the requested host's cache.
    check_siblings(&rig, &siblings());
}

#[test]
fn named_host_grow() {
    let hosts = siblings();
    let home = prepare(&hosts);
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(instance("running")),
            ok(stack("CREATE_COMPLETE")),
            ok(volume(8)),
            ok(json!({})),
        ],
    );
    rig.run(&parsed(&["grow", "-Host", BUILD, "-GiB", "4"]))
        .unwrap();
    assert!(
        rig.aws.calls()
            == [
                format!("ec2 describe-instances --instance-ids {OTHER_ID}"),
                "cloudformation describe-stacks --stack-name agentspace-host-orchard--build"
                    .to_string(),
                format!("ec2 describe-volumes --volume-ids {VOLUME}"),
                format!("ec2 modify-volume --volume-id {VOLUME} --size 12"),
            ]
    );
    assert!(rig.reach.calls() == [format!("access key:{NAME}")]);
    let remote = rig.remote.calls.borrow();
    assert_eq!(remote.len(), 1);
    assert!(remote[0].0.last() == Some(&format!("agentspace-host.{NAME}")));
    check_siblings(&rig, &hosts);
}

#[test]
fn named_host_down() {
    let hosts = siblings();
    let home = prepare(&hosts);
    for (argument, instance, sign) in [
        (BUILD, OTHER_ID, format!("access key:{NAME}")),
        (PROJECT, ID, "access orchard".into()),
        ("orchard.architect", ID, "access orchard".into()),
    ] {
        let rig = Rig::new(&home, false, false, vec![ok(json!({}))]);
        rig.run(&parsed(&["down", "-Host", argument])).unwrap();
        assert!(rig.aws.calls() == [format!("ec2 stop-instances --instance-ids {instance}")]);
        assert!(rig.reach.calls() == [sign]);
        check_siblings(&rig, &hosts);
    }
}

#[test]
fn named_host_unleased() {
    let hosts = siblings();
    let home = prepare(&hosts);
    let request = parsed(&["down", "-Host", BUILD, "-Unleased"]);
    write_leases(
        &home,
        vec![active(1, None, LINUX_ARM64), active(2, None, WINDOWS)],
    );
    let rig = Rig::new(&home, false, false, vec![ok(json!({}))]);
    rig.run(&request).unwrap();
    assert!(rig.aws.calls() == [format!("ec2 stop-instances --instance-ids {OTHER_ID}")]);
    assert!(rig.reach.calls().is_empty());
    check_siblings(&rig, &hosts);

    write_leases(&home, vec![active(3, Some("build"), LINUX_ARM64)]);
    let rig = Rig::new(&home, false, false, vec![]);
    rig.run(&request).unwrap();
    assert!(rig.aws.calls().is_empty());
    assert!(
        rig.say
            .lines()
            .iter()
            .any(|line| line.contains("build") && line.contains("live lease"))
    );
    check_siblings(&rig, &hosts);
}

#[test]
fn named_host_provision() {
    let hosts = siblings();
    let home = prepare(&hosts);
    // Only its sibling is leased. The stop at the end of the run is the named host's.
    write_leases(&home, vec![active(1, None, LINUX_ARM64)]);
    let rig = Rig::new(&home, false, false, vec![ok(json!({}))]);
    rig.run(&parsed(&["provision", "-Host", BUILD])).unwrap();
    assert!(rig.reach.calls() == [format!("provision key:{NAME}")]);
    assert!(rig.aws.calls() == [format!("ec2 stop-instances --instance-ids {OTHER_ID}")]);
    check_siblings(&rig, &hosts);
}

#[test]
fn named_host_deploy() {
    let hosts = siblings();
    let home = prepare(&hosts);
    let rig = Rig::new(&home, false, false, vec![]);
    rig.run(&parsed(&[
        "deploy",
        "-Host",
        BUILD,
        "-InstanceType",
        "m9g.2xlarge",
    ]))
    .unwrap();
    assert!(rig.reach.calls() == [format!("deploy key:{NAME} m9g.2xlarge")]);
    assert!(rig.aws.calls().is_empty());
    check_siblings(&rig, &hosts);
}

#[test]
fn named_host_sync_and_bootstrap() {
    let hosts = siblings();
    let home = prepare(&hosts);
    for command in ["sync", "bootstrap"] {
        let rig = Rig::new(&home, false, false, vec![]);
        rig.run(&parsed(&[command, "-Host", BUILD])).unwrap();
        assert!(rig.reach.calls() == [format!("{command} key:{NAME}")]);
        assert!(rig.aws.calls().is_empty());
        check_siblings(&rig, &hosts);
    }
}

#[test]
fn named_host_status() {
    let hosts = siblings();
    let home = prepare(&hosts);
    write_leases(&home, vec![active(1, None, LINUX_ARM64)]);
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![ok(instance("stopped")), ok(volume(8))],
    );
    rig.run(&parsed(&["status", "-Host", BUILD])).unwrap();
    assert!(
        rig.aws.calls()
            == [
                format!("ec2 describe-instances --instance-ids {OTHER_ID}"),
                format!("ec2 describe-volumes --volume-ids {VOLUME}"),
            ]
    );
    assert!(rig.reach.calls() == [format!("access key:{NAME}")]);
    let lines = rig.say.lines();
    assert!(lines.iter().any(|l| l == "Hostname  build"));
    assert!(lines.iter().any(|l| l == "Last used never"));
    check_siblings(&rig, &hosts);
}

#[test]
fn named_host_status_all() {
    let mut hosts = siblings();
    for record in &mut hosts.hosts {
        record.state = HostState::Failed;
        record.instance_id = None;
    }
    let home = prepare(&hosts);
    write_leases(&home, vec![active(1, Some("build"), LINUX_ARM64)]);
    let rig = Rig::new(&home, true, false, vec![]);
    rig.run(&parsed(&["status", "-All"])).unwrap();
    let lines: Vec<_> = rig
        .say
        .lines()
        .into_iter()
        .filter(|line| {
            line.starts_with("Host")
                || line.starts_with("Platform")
                || line.starts_with("Last used")
        })
        .collect();
    assert_eq!(
        lines,
        [
            "Host      orchard (agentspace-host-orchard), failed",
            "Hostname  architect",
            "Last used never",
            "Host      orchard.linux-arm64.build (agentspace-host-orchard--build), failed",
            "Hostname  build",
            "Last used now",
            "Host      orchard.windows-amd64 (agentspace-windows-amd64-host-orchard), failed",
            "Platform  windows/amd64",
            "Hostname  gpu-desktop",
            "Last used never",
        ]
    );
    assert!(rig.aws.calls().is_empty());
    assert!(rig.reach.calls().is_empty());
    check_siblings(&rig, &hosts);
}

#[test]
fn named_host_missing_gives_the_command_for_that_host() {
    let hosts = siblings();
    let home = prepare(&hosts);
    for platform in [LINUX_ARM64, "linux/amd64", WINDOWS] {
        let rig = Rig::new(&home, false, false, vec![]);
        let failure = rig
            .run(&parsed(&[
                "status",
                "-Host",
                "orchard.missing",
                "-Platform",
                platform,
            ]))
            .unwrap_err();
        assert!(failure.message.contains(&format!(
            "provision -Host orchard.missing -Platform {platform} "
        )));
        assert!(rig.aws.calls().is_empty());
        check_siblings(&rig, &hosts);
    }
}

#[test]
fn named_host_wrong_platform() {
    let hosts = siblings();
    let home = prepare(&hosts);
    for (command, extra) in [
        ("status", &[][..]),
        ("up", &[]),
        ("down", &[]),
        ("down", &["-Unleased"]),
        ("grow", &[]),
        ("disk", &[]),
        ("sync", &[]),
        ("bootstrap", &[]),
        ("deploy", &[]),
        ("provision", &[]),
        ("desktop", &[]),
        ("retire", &["-Confirm", "orchard.windows-amd64.build"]),
    ] {
        let mut args = vec![command, "-Host", BUILD, "-Platform", WINDOWS];
        args.extend_from_slice(extra);
        let rig = Rig::new(&home, false, false, vec![]);
        let failure = rig.run(&parsed(&args)).unwrap_err();
        assert!(failure.message.contains(LINUX_ARM64), "{command}");
        assert!(rig.aws.calls().is_empty());
        assert!(rig.reach.calls().is_empty());
        assert!(rig.remote.calls.borrow().is_empty());
        check_siblings(&rig, &hosts);
    }
}

#[test]
fn named_host_desktop() {
    let mut hosts = siblings();
    let mut render = Record::new(
        &HostKey::named(PROJECT, WINDOWS, "render"),
        HostState::Ready,
    );
    render.instance_id = Some(OTHER_ID.into());
    render.instance_type = Some("g6.4xlarge".into());
    hosts.hosts[1] = render;
    let home = prepare(&hosts);
    let request = parsed(&["desktop", "-Host", "orchard.render"]);
    // A ready lease on the other Windows host is no authority to open this one.
    write_leases(&home, vec![active(1, None, WINDOWS)]);
    let rig = Rig::new(&home, false, false, vec![]);
    let failure = rig.run(&request).unwrap_err();
    assert!(
        failure
            .message
            .contains("Host 'orchard.windows-amd64.render' has no ready lease")
    );
    assert!(rig.aws.calls().is_empty());

    // Stop at the EC2 check, before the viewer or any ssh can start.
    write_leases(&home, vec![active(2, Some("render"), WINDOWS)]);
    let rig = Rig::new(&home, false, false, vec![ok(instance("stopped"))]);
    let failure = rig.run(&request).unwrap_err();
    assert!(
        failure.message.contains("orchard.windows-amd64.render")
            && failure.message.contains("stopped")
    );
    assert!(rig.aws.calls() == [format!("ec2 describe-instances --instance-ids {OTHER_ID}")]);
    assert!(rig.reach.calls().is_empty());
    check_siblings(&rig, &hosts);
}

/// A named host's own disk, as returned by the stand-in for EC2. Selection
/// among disks with identical names is tested at the tag reader in agentspace-sync.
fn disk_answer(attached: bool) -> Value {
    let attachments = if attached {
        vec![json!({"InstanceId": OTHER_ID, "State": "attached"})]
    } else {
        vec![]
    };
    json!({"Volumes": [{
        "VolumeId": VOLUME, "Size": 64, "Attachments": attachments,
        "State": if attached { "in-use" } else { "available" },
        "Tags": [
            {"Key": "agentspace-project", "Value": PROJECT},
            {"Key": "agentspace-platform", "Value": LINUX_ARM64},
            {"Key": "agentspace-host", "Value": "build"},
            {"Key": "agentspace-name", "Value": "build-cache"}
        ]
    }]})
}

#[test]
fn named_host_disk_add() {
    check_resize("-Add", "96");
}

#[test]
fn named_host_disk_grow() {
    check_resize("-Grow", "32");
}

fn check_resize(action: &str, gib: &str) {
    let hosts = siblings();
    let home = prepare(&hosts);
    let mut answer = instance("running");
    answer["Reservations"][0]["Instances"][0]["Placement"] =
        json!({"AvailabilityZone":"us-east-2a"});
    let mut disk = disk_answer(true);
    disk["Volumes"][0]["AvailabilityZone"] = json!("us-east-2a");
    let mut replies = vec![ok(answer), ok(stack("CREATE_COMPLETE")), ok(disk)];
    if action == "-Add" {
        replies.push(ok(json!({"VolumesModifications":[]})));
    }
    replies.push(ok(json!({})));
    let rig = Rig::new(&home, false, false, replies);
    rig.run(&parsed(&[
        "disk",
        "-Host",
        BUILD,
        "-Platform",
        LINUX_ARM64,
        action,
        "build-cache",
        "-GiB",
        gib,
    ]))
    .unwrap();
    let calls = rig.aws.calls();
    assert_eq!(calls.len(), if action == "-Add" { 5 } else { 4 });
    assert!(calls[0] == format!("ec2 describe-instances --instance-ids {OTHER_ID}"));
    assert_eq!(
        calls[1],
        "cloudformation describe-stacks --stack-name agentspace-host-orchard--build"
    );
    assert!(calls[2].starts_with("ec2 describe-volumes --filters "));
    assert!(*calls.last().unwrap() == format!("ec2 modify-volume --volume-id {VOLUME} --size 96"));
    let steps = if action == "-Add" { 2 } else { 1 };
    assert!(rig.reach.calls() == vec![format!("access key:{NAME}"); steps]);
    let remote = rig.remote.calls.borrow();
    assert_eq!(remote.len(), steps);
    assert!(
        remote
            .iter()
            .all(|(args, _)| args.last() == Some(&format!("agentspace-host.{NAME}")))
    );
    check_siblings(&rig, &hosts);
}

#[test]
fn named_host_disk_remove() {
    let hosts = siblings();
    let home = prepare(&hosts);
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![
            ok(disk_answer(false)),
            ok(instance("stopped")),
            ok(stack("CREATE_COMPLETE")),
            ok(json!({})),
        ],
    );
    rig.run(&parsed(&[
        "disk",
        "-Host",
        BUILD,
        "-Platform",
        LINUX_ARM64,
        "-Remove",
        "build-cache",
        "-DiscardWork",
        "-Confirm",
        "orchard.linux-arm64.build:build-cache",
    ]))
    .unwrap();
    let calls = rig.aws.calls();
    assert_eq!(calls.len(), 4);
    assert!(calls[0].starts_with("ec2 describe-volumes --filters "));
    assert!(calls[1] == format!("ec2 describe-instances --instance-ids {OTHER_ID}"));
    assert_eq!(
        calls[2],
        "cloudformation describe-stacks --stack-name agentspace-host-orchard--build"
    );
    assert!(calls[3] == format!("ec2 delete-volume --volume-id {VOLUME}"));
    assert!(rig.remote.calls.borrow().is_empty());
    check_siblings(&rig, &hosts);
}

#[test]
fn named_host_retire_refuses_its_own_lease_and_its_own_disk() {
    let hosts = siblings();
    let home = prepare(&hosts);
    let request = parsed(&["retire", "-Host", BUILD, "-Confirm", NAME]);
    write_leases(&home, vec![active(1, Some("build"), LINUX_ARM64)]);
    let rig = Rig::new(&home, false, false, vec![]);
    let failure = rig.run(&request).unwrap_err();
    assert!(failure.message.contains("live lease"));
    assert!(rig.aws.calls().is_empty());
    check_siblings(&rig, &hosts);

    write_leases(&home, vec![active(1, None, LINUX_ARM64)]);
    let rig = Rig::new(&home, false, false, vec![ok(disk_answer(false))]);
    let failure = rig.run(&request).unwrap_err();
    assert!(failure.message.contains("disk -Host orchard.build -Platform linux/arm64 -Remove build-cache -Confirm orchard.linux-arm64.build:build-cache"));
    assert_eq!(rig.aws.calls().len(), 1);
    assert!(rig.aws.calls()[0].starts_with("ec2 describe-volumes --filters "));
    check_siblings(&rig, &hosts);
}
