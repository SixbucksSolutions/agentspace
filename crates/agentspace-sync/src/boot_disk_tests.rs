//! A full run's `boot-disk` step over a stand-in for the AWS CLI (docs/operator.md, provision; D222 V2, V3).
//! Every ID here is made up in AWS's shapes. That a run makes it in its place is in `tests.rs`.

use std::cell::RefCell;

use agentspace_operator_api::{AwsError, CallerLine, Mode, SIGN_IN_MESSAGE};
use serde_json::json;

use super::*;

const ID: &str = "i-0123456789abcdef0";
const VOLUME: &str = "vol-0a40b1c2d3e4f5a60";
const REGION: &str = "eu-west-3";
const READ: &str = "describe-volumes --filters Name=attachment.instance-id,Values=i-0123456789abcdef0 Name=attachment.device,Values=/dev/sda1";
const LAST: &str =
    "describe-volumes-modifications --filters Name=volume-id,Values=vol-0a40b1c2d3e4f5a60";

type Answer = Result<Value, AwsError>;

/// The answers of the step's three calls, and each call made.
struct Cli {
    volumes: Answer,
    last: Answer,
    change: Answer,
    calls: RefCell<Vec<String>>,
}

impl Cli {
    fn new(volumes: Value) -> Cli {
        Cli {
            volumes: Ok(volumes),
            last: Ok(json!({"VolumesModifications": []})),
            change: Ok(Value::Null),
            calls: RefCell::default(),
        }
    }
}

impl Aws for Cli {
    fn call(&self, call: &Call) -> Answer {
        assert_eq!((call.service, call.region), ("ec2", REGION));
        let line = format!("{} {}", call.operation, call.args.join(" "));
        self.calls.borrow_mut().push(line);
        match call.operation {
            "describe-volumes" => self.volumes.clone(),
            "describe-volumes-modifications" => self.last.clone(),
            "modify-volume" => {
                assert_eq!(call.output, Output::Checked);
                self.change.clone()
            }
            other => panic!("Not a call of the step's: {other}"),
        }
    }
}

#[derive(Default)]
struct Heard(RefCell<Vec<String>>);

impl Say for Heard {
    fn mode(&self) -> Mode {
        Mode::Person
    }
    fn progress(&self, person: &str, _: Option<CallerLine>) {
        panic!("The step says nothing but a warning: {person}");
    }
    fn warning(&self, person: &str) {
        self.0.borrow_mut().push(person.to_string());
    }
    fn detail(&self, _: &str) {}
}

fn volume(gib: i64, iops: i64, mbps: i64) -> Value {
    json!({"VolumeId": VOLUME, "VolumeType": "gp3", "Size": gib, "Iops": iops, "Throughput": mbps})
}

fn boot(gib: i64, iops: i64, mbps: i64) -> Value {
    json!({ "Volumes": [volume(gib, iops, mbps)] })
}

fn change(iops: i64, mbps: i64) -> String {
    format!("modify-volume --volume-id {VOLUME} --iops {iops} --throughput {mbps}")
}

/// The step on `platform`'s host: its calls, its lines in the log, and its warnings.
fn step(cli: &Cli, platform: &str) -> [Vec<String>; 3] {
    let (say, lines) = (Heard::default(), RefCell::new(Vec::new()));
    let key = HostKey::new("demo", platform);
    give_speed(cli, REGION, &key, ID, &say, &|outcome, fields, reason| {
        let part = |text: Option<&str>| text.map_or(String::new(), |t| format!(" {t}"));
        let line = format!("{outcome}{}{}", part(fields), part(reason));
        lines.borrow_mut().push(line);
    });
    [cli.calls.take(), lines.into_inner(), say.0.into_inner()]
}

/// C3: what each size of disk is given, never less than it has.
#[test]
fn a_boot_disk_is_given_what_its_size_allows_and_no_less_than_it_has() {
    for (gib, has, asked) in [
        // A new Linux host's, and a new Windows host's.
        (12, (3_000, 125), Some((6_000, 1_000))),
        (100, (3_000, 125), Some((16_000, 1_000))),
        // Under 8 GiB the MiB/s are held by the IOPS, and under 6 the IOPS are gp3's own.
        (7, (3_000, 125), Some((3_500, 875))),
        (4, (3_000, 125), Some((3_000, 750))),
        (4, (3_000, 750), None),
        (32, (3_000, 125), Some((16_000, 1_000))),
        (31, (3_000, 125), Some((15_500, 1_000))),
        // One figure short is a change, and the other keeps what it has.
        (100, (20_000, 125), Some((20_000, 1_000))),
        (100, (3_000, 2_000), Some((16_000, 2_000))),
        (100, (16_000, 1_000), None),
        (100, (30_000, 1_500), None),
        (12, (6_000, 1_000), None),
        (12, (5_999, 1_000), Some((6_000, 1_000))),
    ] {
        let cli = Cli::new(boot(gib, has.0, has.1));
        let [calls, lines, warnings] = step(&cli, "linux/arm64");
        let what = format!("{gib} GiB at {has:?}");
        match asked {
            None => {
                assert_eq!(calls, [READ], "{what}");
                assert!(lines.is_empty(), "{what}");
            }
            Some((iops, mbps)) => {
                assert_eq!(calls, [READ, LAST, &change(iops, mbps)], "{what}");
                assert_eq!(lines, [format!("raised iops={iops} mbps={mbps}")], "{what}");
            }
        }
        assert!(warnings.is_empty(), "{what}");
    }
}

/// C4: a last change that gives the speed already, done or under way, is not asked for again; one that
/// failed, or gives less, is none.
#[test]
fn a_change_that_gives_the_speed_already_is_not_asked_for_again() {
    for (state, iops, mbps, asks) in [
        ("modifying", 6_000, 1_000, false),
        ("optimizing", 6_000, 1_000, false),
        ("completed", 6_000, 1_000, false),
        ("completed", 9_000, 2_000, false),
        ("failed", 6_000, 1_000, true),
        ("completed", 6_000, 125, true),
        ("completed", 3_000, 1_000, true),
        ("optimizing", 3_000, 125, true),
    ] {
        let mut cli = Cli::new(boot(12, 3_000, 125));
        cli.last = Ok(json!({"VolumesModifications": [{
            "ModificationState": state, "TargetSize": 12, "TargetIops": iops, "TargetThroughput": mbps
        }]}));
        let [calls, lines, warnings] = step(&cli, "linux/arm64");
        let what = format!("{state} {iops} {mbps}");
        assert_eq!(calls.len(), if asks { 3 } else { 2 }, "{what}");
        assert_eq!(lines.len(), usize::from(asks), "{what}");
        assert!(warnings.is_empty(), "{what}");
    }
    // What a change gave counts as what the disk has while AWS still shows less, so no figure is lowered.
    for (iops, mbps, want) in [
        (9_000, 125, "--iops 9000 --throughput 1000"),
        (3_000, 1_500, "--iops 6000 --throughput 1500"),
    ] {
        let mut cli = Cli::new(boot(12, 3_000, 125));
        cli.last = Ok(json!({"VolumesModifications": [{
            "ModificationState": "completed", "TargetSize": 12, "TargetIops": iops, "TargetThroughput": mbps
        }]}));
        let [calls, ..] = step(&cli, "linux/arm64");
        assert!(calls[2].ends_with(want), "{calls:?}");
    }
    // A growth has no target for the speed.
    let mut cli = Cli::new(boot(12, 3_000, 125));
    cli.last = Ok(json!({"VolumesModifications": [{
        "ModificationState": "completed", "TargetSize": 12
    }]}));
    assert_eq!(step(&cli, "linux/arm64")[0].len(), 3);
}

/// C2, C5 and C6: whatever keeps the disk from its speed is one line and one warning, on every platform, and
/// nothing is asked to change.
#[test]
fn whatever_goes_wrong_is_one_line_and_one_warning() {
    let failed = |text: &str| Err(AwsError::Failed(text.to_string()));
    let without = |member: &str| {
        let mut volume = volume(12, 3_000, 125);
        volume.as_object_mut().unwrap().remove(member);
        Ok(json!({ "Volumes": [volume] }))
    };
    let with = |member: &str, value: Value| {
        let mut volume = volume(12, 3_000, 125);
        volume[member] = value;
        Ok(json!({ "Volumes": [volume] }))
    };
    let no = |member: &str| format!("Unexpected answer from ec2 describe-volumes: no {member}.");
    let two = json!({"Volumes": [volume(12, 3_000, 125), volume(12, 3_000, 125)]});
    let sign_in = SIGN_IN_MESSAGE.strip_prefix("agentspace: ").unwrap();
    let reads: [(Answer, String); 13] = [
        (
            failed("An error occurred (UnauthorizedOperation)"),
            "An error occurred (UnauthorizedOperation)".to_string(),
        ),
        (Err(AwsError::SignIn), sign_in.to_string()),
        (Ok(json!({})), no("Volumes")),
        (
            Ok(json!({"Volumes": []})),
            "The host has 0 boot disks in AWS's answer, not one.".to_string(),
        ),
        (
            Ok(two),
            "The host has 2 boot disks in AWS's answer, not one.".to_string(),
        ),
        (without("VolumeId"), no("Volumes[0].VolumeId")),
        (
            with("VolumeId", json!("vol-XYZ; rm")),
            no("Volumes[0].VolumeId"),
        ),
        (without("VolumeType"), no("Volumes[0].VolumeType")),
        (
            with("VolumeType", json!("gp2")),
            "It is a gp2 volume, not gp3.".to_string(),
        ),
        (without("Size"), no("Volumes[0].Size")),
        (without("Iops"), no("Volumes[0].Iops")),
        (without("Throughput"), no("Volumes[0].Throughput")),
        (with("Iops", json!("3000")), no("Volumes[0].Iops")),
    ];
    let check = |cli: &Cli, why: &str, count: usize| {
        for (platform, name) in [
            ("linux/arm64", "demo"),
            ("linux/amd64", "demo.linux-amd64"),
            ("windows/amd64", "demo.windows-amd64"),
        ] {
            let [calls, lines, warnings] = step(cli, platform);
            assert_eq!(calls.len(), count, "{calls:?}");
            assert_eq!(lines.len(), 1);
            assert!(
                lines[0].starts_with("failed ") && lines[0].ends_with(why),
                "{lines:?}"
            );
            let why = why.trim_end_matches('.');
            assert_eq!(
                warnings,
                [format!(
                    "agentspace: The boot disk of '{name}' was not given its speed: {why}; the next full run tries again."
                )]
            );
        }
    };
    for (volumes, why) in reads {
        let mut cli = Cli::new(Value::Null);
        cli.volumes = volumes;
        check(&cli, &why, 1);
    }
    // The read of the last change fails, or its answer is odd: nothing is asked for blind.
    for (last, why) in [
        (failed("Throttled"), "Throttled"),
        (
            Ok(json!({})),
            "Unexpected answer from ec2 describe-volumes-modifications: no VolumesModifications.",
        ),
        (
            Ok(json!({"VolumesModifications": [{}]})),
            "Unexpected answer from ec2 describe-volumes-modifications: no VolumesModifications[0].ModificationState.",
        ),
    ] {
        let mut cli = Cli::new(boot(12, 3_000, 125));
        cli.last = last;
        check(&cli, why, 2);
    }
    // AWS refuses the change.
    let refusal = "An error occurred (IncorrectModificationState) when calling the ModifyVolume operation: Made-up words of AWS's.";
    let mut cli = Cli::new(boot(12, 3_000, 125));
    cli.change = failed(refusal);
    check(&cli, refusal, 3);
}
