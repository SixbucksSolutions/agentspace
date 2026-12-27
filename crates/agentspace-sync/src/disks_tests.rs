//! What makes or raises a disk, over a stand-in for EC2 and one for ssh (docs/operator.md, disk; D217
//! K2 and K3, D219). The host's own part is the platform's real text, and an exit code.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::time::SystemTime;

use agentspace_hosts::LINUX_ARM64;
use agentspace_operator_api::{CallerLine, Mode};
use agentspace_platforms::for_platform;
use serde_json::json;

use super::ec2_stand_in::{
    Ec2, Figures as Given, INSTANCE, OTHER, PROJECT, REGION, SECOND, Stop, VOLUME, Vol, ZONE,
    is_change, refusal, vol,
};
use super::*;

/// The three hosts a disk's rules differ on, and the disk each test asks of it: a Linux disk by its
/// name, one by the letter it was made with, and a Windows one.
const NAMED: (&str, &str, &str) = (LINUX_ARM64, "demo", "agentspace-git-repo");
const LETTERED: (&str, &str, &str) = ("linux/amd64", "demo.linux-amd64", "D");
const WINDOWS: (&str, &str, &str) = (WINDOWS_AMD64, "demo.windows-amd64", "D");
const EACH: [(&str, &str, &str); 3] = [NAMED, LETTERED, WINDOWS];

const INSTANCES: &str = "ec2 describe-instances --instance-ids i-0123456789abcdef0";
const CHANGES: &str =
    "ec2 describe-volumes-modifications --filters Name=volume-id,Values=vol-0a40b1c2d3e4f5a60";

fn read_call(platform: &str) -> String {
    format!(
        "ec2 describe-volumes --filters Name=tag:agentspace-project,Values=demo Name=tag:agentspace-platform,Values={platform}"
    )
}

fn attach_call(device: &str) -> String {
    format!("ec2 attach-volume --volume-id {VOLUME} --instance-id {INSTANCE} --device {device}")
}

fn modify_call((gib, iops, mbps): Given) -> String {
    format!("ec2 modify-volume --volume-id {VOLUME} --size {gib} --iops {iops} --throughput {mbps}")
}

/// The device a disk's first attach takes.
fn first_device(platform: &str) -> &'static str {
    if platform == WINDOWS_AMD64 {
        "xvdf"
    } else {
        "/dev/sdf"
    }
}

#[derive(Default)]
struct Lines(RefCell<Vec<String>>);

impl Say for Lines {
    fn mode(&self) -> Mode {
        Mode::Person
    }
    fn progress(&self, person: &str, _caller: Option<CallerLine>) {
        self.0.borrow_mut().push(person.to_string());
    }
    fn warning(&self, person: &str) {
        self.0.borrow_mut().push(person.to_string());
    }
    fn detail(&self, _text: &str) {}
}

/// Every sleep, which takes no time.
#[derive(Default)]
struct Slept(RefCell<Vec<Duration>>);

impl Clock for Slept {
    fn now(&self) -> Duration {
        self.0.borrow().iter().sum()
    }
    fn utc_now(&self) -> SystemTime {
        SystemTime::now()
    }
    fn sleep(&self, duration: Duration) {
        self.0.borrow_mut().push(duration);
    }
}

/// The ssh commands, each checked to go to the host's own alias, and the exit code of each in turn, 0
/// once they are used up.
struct Ssh<'a> {
    alias: String,
    sent: RefCell<Vec<String>>,
    exits: RefCell<VecDeque<i32>>,
    ec2: &'a Ec2,
    /// How many changes AWS had been asked for at each.
    changed: RefCell<Vec<usize>>,
}

impl Remote for Ssh<'_> {
    fn ssh(&self, options: &[&str], command: Option<&str>) -> Result<i32, Failure> {
        assert_eq!(
            options,
            ["-o", "ClearAllForwardings=yes", self.alias.as_str()]
        );
        self.sent.borrow_mut().push(command.unwrap().to_string());
        let calls = self.ec2.outputs.borrow();
        let changed = calls.iter().filter(|o| **o == Output::Checked).count();
        self.changed.borrow_mut().push(changed);
        Ok(self.exits.borrow_mut().pop_front().unwrap_or(0))
    }
    fn scp(&self, _args: &[&str]) -> Result<i32, Failure> {
        panic!("no disk is copied to");
    }
}

struct World {
    key: HostKey,
    ec2: Ec2,
    slept: Slept,
    signed: Cell<usize>,
}

/// What one run did: how it ended, its AWS calls, what it said, and the ssh commands it ran.
struct Ran {
    result: Result<(), DiskFailure>,
    calls: Vec<String>,
    lines: Vec<String>,
    ssh: Vec<String>,
    /// How many changes AWS had been asked for at each ssh, from the start.
    changed: Vec<usize>,
}

impl Ran {
    fn refusal(&self) -> (&str, DiskCause) {
        let e = self.result.as_ref().expect_err("a refusal");
        (&e.failure.message, e.cause)
    }
    fn changes(&self) -> Vec<&str> {
        let calls = self.calls.iter().map(String::as_str);
        calls.filter(|call| is_change(call)).collect()
    }
}

fn asked(name: &str, gib: i32, iops: Option<i32>, mbps: Option<i32>) -> Asked<'_> {
    Asked {
        name,
        gib,
        iops,
        mbps,
    }
}

impl World {
    fn new(platform: &str, volumes: Vec<Vol>) -> World {
        World {
            key: HostKey::new(PROJECT, platform),
            ec2: Ec2::new(platform, volumes),
            slept: Slept::default(),
            signed: Cell::new(0),
        }
    }

    /// One whole call, its instance read first as `disk -Add` reads it, the ssh exits in turn.
    fn run(&self, asked: Asked<'_>, exits: &[i32]) -> Ran {
        self.run_each(&[asked], exits)
    }

    /// A call for each disk, one after the other over one read of the instance, as a lease's setup.
    fn run_each(&self, asked: &[Asked<'_>], exits: &[i32]) -> Ran {
        let say = Lines::default();
        let ssh = Ssh {
            alias: self.key.operator_alias(),
            sent: RefCell::default(),
            exits: RefCell::new(exits.iter().copied().collect()),
            ec2: &self.ec2,
            changed: RefCell::default(),
        };
        let disks = HostDisks {
            aws: &self.ec2,
            region: REGION,
            say: &say,
            clock: &self.slept,
            remote: &ssh,
            seam: for_platform(&self.key.platform).unwrap(),
            key: &self.key,
            alias: &ssh.alias,
            sign: &|| {
                self.signed.set(self.signed.get() + 1);
                Ok(())
            },
        };
        let result = disks
            .instance(INSTANCE)
            .map_err(DiskFailure::from)
            .and_then(|mut instance| {
                asked
                    .iter()
                    .try_for_each(|asked| disks.make_or_raise(&mut instance, asked))
            });
        Ran {
            result,
            calls: self.ec2.calls(),
            lines: say.0.take(),
            ssh: ssh.sent.take(),
            changed: ssh.changed.take(),
        }
    }

    /// The text ssh sends this host for each step.
    fn sent(&self, steps: &[DiskStep<'_>]) -> Vec<String> {
        let seam = for_platform(&self.key.platform).unwrap();
        let text = |step: &DiskStep<'_>| {
            seam.remote_command(&seam.disk_script(*step).unwrap())
                .unwrap()
        };
        steps.iter().map(text).collect()
    }

    /// The ssh commands of a run that went to its end: a name's check, and the set-up of `gib` GiB.
    fn whole(&self, name: &str, gib: i64) -> Vec<String> {
        let set_up = DiskStep::SetUp {
            volume: VOLUME,
            name,
            gib,
        };
        if is_letter(name) {
            self.sent(&[set_up])
        } else {
            self.sent(&[DiskStep::Check { name }, set_up])
        }
    }

    fn volumes(&self) -> Vec<Vol> {
        self.ec2.volumes.borrow().clone()
    }
}

/// The disk of `name` as it is once it is there and attached.
fn there(platform: &str, name: &str, gib: i64) -> Vol {
    vol(VOLUME, name, gib)
        .on(INSTANCE, "attached")
        .at(first_device(platform))
}

// ---- A new disk ----------------------------------------------------------------------------------

#[test]
fn a_new_disk_is_checked_for_made_attached_and_set_up_in_that_order() {
    for ((platform, host, name), tag) in
        [(NAMED, "agentspace-name"), (WINDOWS, "agentspace-letter")]
    {
        for (iops, mbps, made) in [
            (None, None, "--iops 16000 --throughput 1000"),
            (Some(32_000), Some(2_000), "--iops 32000 --throughput 2000"),
            (Some(3_000), None, "--iops 3000 --throughput 750"),
        ] {
            let w = World::new(platform, vec![]);
            let ran = w.run(asked(name, 200, iops, mbps), &[]);
            assert_eq!(ran.result, Ok(()));
            let read = read_call(platform);
            assert_eq!(
                ran.calls,
                [
                    INSTANCES,
                    &read,
                    &format!(
                        "ec2 create-volume --availability-zone {ZONE} --volume-type gp3 --size 200 {made} --encrypted --tag-specifications ResourceType=volume,Tags=[{{Key=Name,Value={host}-{name}}},{{Key=agentspace-project,Value=demo}},{{Key=agentspace-platform,Value={platform}}},{{Key={tag},Value={name}}}]"
                    ),
                    &read,
                    &read,
                    &attach_call(first_device(platform)),
                    &read,
                    &read,
                ]
            );
            let label = label(name);
            assert_eq!(
                ran.lines,
                [
                    format!("Making disk {label} of 200 GiB for '{host}'..."),
                    format!("Attaching disk {label}..."),
                    format!("Setting disk {label} up on the host..."),
                    format!("Disk {label} is ready on '{host}'."),
                ]
            );
            assert_eq!(ran.ssh, w.whole(name, 200));
            assert_eq!(w.signed.get(), ran.ssh.len());
            assert_eq!(*w.slept.0.borrow(), [PAUSE, PAUSE]);
            assert!(w.ec2.regions.borrow().iter().all(|r| r == REGION));
            assert_eq!(w.ec2.outputs.borrow()[2], Output::Checked);
        }
    }
}

/// The host is asked before AWS is, for a disk that is there too.
#[test]
fn a_host_that_cannot_take_a_named_disk_gets_none_made_raised_or_attached() {
    let (platform, _, name) = NAMED;
    // 1 is the host's own refusal, 2 an agentspace-disk older than names, 255 an ssh that failed.
    for exit in [1, 2, 255] {
        for volumes in [
            vec![],
            vec![vol(VOLUME, name, 100)],
            vec![there(platform, name, 100)],
        ] {
            let w = World::new(platform, volumes);
            let ran = w.run(asked(name, 200, None, None), &[exit]);
            assert_eq!(
                ran.refusal(),
                (
                    "agentspace: The host cannot take disk agentspace-git-repo yet, so nothing was changed. The line above says why.",
                    DiskCause::Other
                )
            );
            assert_eq!(ran.calls, [INSTANCES, &read_call(platform)]);
            assert_eq!(ran.ssh, w.sent(&[DiskStep::Check { name }]));
            assert!(ran.lines.is_empty());
        }
    }
    // In a run that goes on, the check came before the first change and the set-up after the last.
    let w = World::new(platform, vec![]);
    assert_eq!(w.run(asked(name, 200, None, None), &[]).changed, [0, 2]);
}

#[test]
fn a_new_linux_disk_with_a_letter_or_a_name_that_says_nothing_is_refused() {
    for (name, message) in [
        (
            "D",
            "agentspace: Host 'demo' has no disk D:, and a new disk of a Linux host MUST have a name, not a letter. Say what is on the disk, such as agentspace-git-repo, or which ticket it is for, such as 9876-scratch-storage.",
        ),
        (
            "data-2",
            "agentspace: A new disk MUST NOT be called 'data-2': it says nothing of what is on the disk, as a number, a single letter or a word such as data, disk or new does not. Say what is on the disk, such as agentspace-git-repo, or which ticket it is for, such as 9876-scratch-storage.",
        ),
    ] {
        // A disk of another letter is no reason to make one.
        let w = World::new(LINUX_ARM64, vec![vol(SECOND, "E", 64)]);
        let ran = w.run(asked(name, 200, None, None), &[]);
        assert_eq!(ran.refusal(), (message, DiskCause::Other));
        assert_eq!(ran.changes(), [""; 0]);
    }
    // A text that is no name and no letter never reaches the host or AWS.
    let w = World::new(LINUX_ARM64, vec![]);
    let ran = w.run(asked("a; reboot", 200, None, None), &[]);
    assert_eq!(ran.refusal().0, agentspace_platforms::BAD_DISK);
    assert!(ran.ssh.is_empty() && ran.changes().is_empty());
}

#[test]
fn a_fifth_linux_disk_is_refused_and_one_of_the_four_is_not() {
    let four = || {
        vec![
            vol("vol-0c", "E", 64),
            vol("vol-0d", "build-cache", 64),
            vol(SECOND, "photo-originals", 64).state("error"),
            there(LINUX_ARM64, "agentspace-git-repo", 200),
        ]
    };
    let w = World::new(LINUX_ARM64, four());
    let ran = w.run(asked("test-results", 200, None, None), &[]);
    assert_eq!(
        ran.refusal(),
        (
            "agentspace: Host 'demo' already has four disks, the most a host can have, so no disk was made.",
            DiskCause::Other
        )
    );
    assert_eq!(ran.changes(), [""; 0]);
    let ran = w.run(asked("agentspace-git-repo", 200, None, None), &[]);
    assert_eq!(ran.result, Ok(()));
}

// ---- The device ----------------------------------------------------------------------------------

#[test]
fn a_linux_disk_takes_the_first_device_that_nothing_of_the_instance_has() {
    let name = "agentspace-git-repo";
    for (volumes, others, device) in [
        // Two names, and a name beside a letter.
        (
            vec![
                vol(SECOND, "build-cache", 64)
                    .on(INSTANCE, "attached")
                    .at("/dev/sdf"),
            ],
            &["/dev/sda1"][..],
            "/dev/sdg",
        ),
        (
            vec![vol(SECOND, "D", 64).on(INSTANCE, "attached").at("/dev/sdf")],
            &["/dev/sda1"],
            "/dev/sdg",
        ),
        // Volumes that are not agentspace's, in each form AWS has for one device.
        (
            vec![],
            &["/dev/xvda", "/dev/sdf", "xvdg", "sdh"],
            "/dev/sdi",
        ),
        (vec![], &["/dev/sda1", "/dev/sdg"], "/dev/sdf"),
        // The last there is.
        (
            vec![],
            &[
                "/dev/sdf", "/dev/sdg", "/dev/sdh", "/dev/sdi", "/dev/sdj", "/dev/sdk", "/dev/sdl",
                "/dev/sdm", "/dev/sdn", "/dev/sdo",
            ],
            "/dev/sdp",
        ),
    ] {
        let mut volumes = volumes;
        volumes.push(vol(VOLUME, name, 200));
        let w = World::new(LINUX_ARM64, volumes);
        *w.ec2.devices.borrow_mut() = Some(others.iter().map(|d| d.to_string()).collect());
        let ran = w.run(asked(name, 200, None, None), &[]);
        assert_eq!(ran.result, Ok(()));
        assert_eq!(ran.changes(), [attach_call(device)]);
    }
}

#[test]
fn two_disks_made_over_one_read_of_the_instance_take_two_devices() {
    let w = World::new(LINUX_ARM64, vec![]);
    let both = [
        asked("git-repo", 64, None, None),
        asked("9876-scratch-storage", 128, None, None),
    ];
    assert_eq!(w.run_each(&both, &[]).result, Ok(()));
    let devices: Vec<String> = w.volumes().into_iter().map(|v| v.device).collect();
    assert_eq!(devices, ["/dev/sdf", "/dev/sdg"]);
}

#[test]
fn a_linux_disk_with_no_device_to_take_is_not_made_or_attached() {
    let all = ('f'..='p').map(|c| format!("/dev/sd{c}")).collect();
    for (devices, message) in [
        (
            None,
            "agentspace: Unexpected answer from ec2 describe-instances: no Reservations[0].Instances[0].BlockDeviceMappings.",
        ),
        (
            Some(all),
            "agentspace: Host 'demo' has no device name left for disk agentspace-git-repo, so nothing was changed.",
        ),
    ] {
        let (platform, _, name) = NAMED;
        // One to raise is refused before the raise.
        for volumes in [vec![], vec![vol(VOLUME, name, 100)]] {
            let w = World::new(platform, volumes);
            *w.ec2.devices.borrow_mut() = devices.clone();
            let ran = w.run(asked(name, 200, None, None), &[]);
            assert_eq!(ran.refusal(), (message, DiskCause::Other));
            assert_eq!(ran.changes(), [""; 0]);
        }
        // One that is attached already takes none, and Windows never asks.
        let w = World::new(platform, vec![there(platform, name, 100).at("")]);
        *w.ec2.devices.borrow_mut() = devices.clone();
        assert_eq!(w.run(asked(name, 200, None, None), &[]).result, Ok(()));
        let w = World::new(WINDOWS_AMD64, vec![]);
        *w.ec2.devices.borrow_mut() = devices.clone();
        assert_eq!(w.run(asked("D", 200, None, None), &[]).result, Ok(()));
    }
}

#[test]
fn each_windows_letter_has_its_own_device() {
    for (name, device) in [("D", "xvdf"), ("E", "xvdg"), ("F", "xvdh"), ("G", "xvdi")] {
        let w = World::new(WINDOWS_AMD64, vec![vol(VOLUME, name, 200)]);
        let ran = w.run(asked(name, 200, None, None), &[]);
        assert_eq!(ran.changes(), [attach_call(device)]);
    }
}

// ---- The limits ----------------------------------------------------------------------------------

#[test]
fn a_figure_past_a_limit_is_refused_before_any_call() {
    let linux = "agentspace: A disk's size MUST be from 32 to 512 GiB, not";
    let windows = "agentspace: A disk's size MUST be from 32 to 16384 GiB, not";
    for (platform, gib, iops, mbps, message) in [
        (LINUX_ARM64, 31, None, None, format!("{linux} 31.")),
        (LINUX_ARM64, 513, None, None, format!("{linux} 513.")),
        (WINDOWS_AMD64, 31, None, None, format!("{windows} 31.")),
        (WINDOWS_AMD64, 16_385, None, None, format!("{windows} 16385.")),
        (
            LINUX_ARM64,
            512,
            Some(2_999),
            None,
            "agentspace: A disk's IOPS MUST be from 3000 to 80000, not 2999.".to_string(),
        ),
        (
            LINUX_ARM64,
            512,
            Some(80_001),
            None,
            "agentspace: A disk's IOPS MUST be from 3000 to 80000, not 80001.".to_string(),
        ),
        (
            LINUX_ARM64,
            100,
            Some(50_001),
            None,
            "agentspace: A disk of 100 GiB can have at most 50000 IOPS, 500 for each GiB, not 50001."
                .to_string(),
        ),
        (
            WINDOWS_AMD64,
            512,
            None,
            Some(124),
            "agentspace: A disk's MiB/s MUST be from 125 to 2000, not 124.".to_string(),
        ),
        (
            WINDOWS_AMD64,
            512,
            None,
            Some(2_001),
            "agentspace: A disk's MiB/s MUST be from 125 to 2000, not 2001.".to_string(),
        ),
        (
            WINDOWS_AMD64,
            512,
            Some(4_000),
            Some(1_001),
            "agentspace: A disk of 4000 IOPS can have at most 1000 MiB/s, 1 for each 4 IOPS, not 1001."
                .to_string(),
        ),
    ] {
        let name = if platform == WINDOWS_AMD64 { "D" } else { NAMED.2 };
        // Of a disk that is there and larger too: what is asked is refused, not what it has.
        for volumes in [vec![], vec![there(platform, name, 512)]] {
            let w = World::new(platform, volumes);
            let ran = w.run(asked(name, gib, iops, mbps), &[]);
            assert_eq!(ran.refusal(), (message.as_str(), DiskCause::Other));
            assert_eq!(ran.calls, [INSTANCES]);
            assert!(ran.ssh.is_empty() && ran.lines.is_empty());
        }
    }
}

// ---- A disk that is there ------------------------------------------------------------------------

/// What is there and what is asked, each as GiB, IOPS and MiB/s, and what it is raised to.
const RAISES: [(Given, Given, Given); 6] = [
    // The size, the speed, and all of it.
    (
        (100, 16_000, 1_000),
        (200, 16_000, 1_000),
        (200, 16_000, 1_000),
    ),
    (
        (200, 3_000, 125),
        (200, 16_000, 1_000),
        (200, 16_000, 1_000),
    ),
    (
        (100, 3_000, 125),
        (200, 32_000, 2_000),
        (200, 32_000, 2_000),
    ),
    // One of them raised while another is more than was asked, which is not lowered.
    ((200, 6_000, 1_000), (200, 8_000, 500), (200, 8_000, 1_000)),
    (
        (200, 16_000, 250),
        (200, 4_000, 1_000),
        (200, 16_000, 1_000),
    ),
    ((500, 3_000, 125), (32, 16_000, 1_000), (500, 16_000, 1_000)),
];

fn figures_of((gib, iops, mbps): Given) -> String {
    format!("{gib} GiB, {iops} IOPS and {mbps} MiB/s")
}

fn at_figures(platform: &str, name: &str, figures: Given) -> Vol {
    there(platform, name, figures.0).speed(figures.1, figures.2)
}

#[test]
fn a_disk_with_less_than_is_asked_is_raised_by_one_change_that_lowers_nothing() {
    for (platform, host, name) in EACH {
        for (has, (gib, iops, mbps), to) in RAISES {
            let w = World::new(platform, vec![at_figures(platform, name, has)]);
            let ask = || {
                let whole = |n: i64| i32::try_from(n).unwrap();
                asked(name, whole(gib), Some(whole(iops)), Some(whole(mbps)))
            };
            let ran = w.run(ask(), &[]);
            assert_eq!(ran.result, Ok(()));
            assert_eq!(
                ran.calls,
                [INSTANCES, &read_call(platform), CHANGES, &modify_call(to),]
            );
            let label = label(name);
            let mut lines = vec![format!(
                "Raising disk {label} of '{host}' from {} to {}...",
                figures_of(has),
                figures_of(to)
            )];
            if (has.1, has.2) != (to.1, to.2) {
                lines.push(format!(
                    "AWS can take hours to bring disk {label} to its new speed; it works meanwhile."
                ));
            }
            lines.push(format!("Setting disk {label} up on the host..."));
            lines.push(format!("Disk {label} is ready on '{host}'."));
            assert_eq!(ran.lines, lines);
            assert_eq!(ran.ssh, w.whole(name, to.0));
            // The same again changes nothing, and has the host finish what was cut off.
            let ran = w.run(ask(), &[]);
            assert_eq!(ran.result, Ok(()));
            assert_eq!(ran.changes(), [""; 0]);
            assert_eq!(ran.ssh, w.whole(name, to.0));
        }
    }
}

#[test]
fn a_disk_with_all_that_is_asked_is_left_as_it_is_and_the_hosts_step_still_runs() {
    for (platform, host, name) in EACH {
        for has in [(200, 16_000, 1_000), (400, 32_000, 2_000)] {
            let w = World::new(platform, vec![at_figures(platform, name, has)]);
            let ran = w.run(asked(name, 200, None, None), &[]);
            assert_eq!(ran.result, Ok(()));
            assert_eq!(ran.calls, [INSTANCES, &read_call(platform)]);
            let label = label(name);
            assert_eq!(
                ran.lines,
                [
                    format!(
                        "Disk {label} of '{host}' already has {}, at least what was asked, so it was left as it is.",
                        figures_of(has)
                    ),
                    format!("Setting disk {label} up on the host..."),
                    format!("Disk {label} is ready on '{host}'."),
                ]
            );
            assert_eq!(ran.ssh, w.whole(name, has.0));
        }
    }
}

#[test]
fn a_disk_that_is_not_attached_is_raised_and_then_attached() {
    for (platform, _, name) in EACH {
        let w = World::new(platform, vec![vol(VOLUME, name, 100)]);
        let ran = w.run(asked(name, 200, None, None), &[]);
        assert_eq!(ran.result, Ok(()));
        assert_eq!(
            ran.changes(),
            [
                modify_call((200, 16_000, 1_000)),
                attach_call(first_device(platform))
            ]
        );
        assert_eq!(ran.ssh, w.whole(name, 200));
    }
}

/// Every state of the volume's last change, against what is asked, with the volume still shown at its
/// old figures.
#[test]
fn what_aws_says_of_the_last_change_decides_whether_there_is_another() {
    let old = (100, 3_000, 125);
    let ask = (200, 16_000, 1_000);
    let less = (150, 16_000, 1_000);
    for (platform, host, name) in EACH {
        for (state, targets, changes) in [
            ("modifying", ask, false),
            ("optimizing", ask, false),
            ("completed", ask, false),
            ("optimizing", (300, 20_000, 1_000), false),
            // One that failed gave the volume nothing, whatever it was for.
            ("failed", ask, true),
            ("failed", less, true),
            ("completed", less, true),
            ("completed", (200, 16_000, 500), true),
            ("completed", (200, 3_000, 1_000), true),
        ] {
            let w = World::new(platform, vec![at_figures(platform, name, old)]);
            let last = (VOLUME.to_string(), state.to_string(), targets);
            w.ec2.changes.borrow_mut().push(last);
            let ran = w.run(asked(name, 200, None, None), &[]);
            assert_eq!(ran.result, Ok(()), "{state} {targets:?}");
            if changes {
                assert_eq!(ran.changes(), [modify_call(ask)], "{state} {targets:?}");
                assert_eq!(ran.ssh, w.whole(name, 200));
            } else {
                assert_eq!(ran.changes(), [""; 0], "{state} {targets:?}");
                assert_eq!(ran.ssh, w.whole(name, targets.0));
            }
        }
        // Finished, with more of some figures than is asked and than AWS shows yet: none is lowered.
        let w = World::new(platform, vec![at_figures(platform, name, old)]);
        let last = (
            VOLUME.to_string(),
            "completed".to_string(),
            (150, 32_000, 2_000),
        );
        w.ec2.changes.borrow_mut().push(last);
        let ran = w.run(asked(name, 200, None, None), &[]);
        assert_eq!(ran.changes(), [modify_call((200, 32_000, 2_000))]);
        // Not finished, and less than is asked in any one figure: a cause of its own, and no change.
        let still = format!(
            "agentspace: AWS is still making its last change of disk {} of '{host}', which can take hours, so nothing was changed; run the same command again once it has finished.",
            label(name)
        );
        for state in ["modifying", "optimizing"] {
            for targets in [less, (200, 15_999, 1_000), (200, 16_000, 999)] {
                let w = World::new(platform, vec![at_figures(platform, name, old)]);
                let last = (VOLUME.to_string(), state.to_string(), targets);
                w.ec2.changes.borrow_mut().push(last);
                let ran = w.run(asked(name, 200, None, None), &[]);
                assert_eq!(ran.refusal(), (still.as_str(), DiskCause::StillChanging));
                assert_eq!(
                    ran.calls,
                    [INSTANCES, &read_call(platform), CHANGES],
                    "{state} {targets:?}"
                );
                assert_eq!(ran.ssh, w.whole(name, 0)[..ran.ssh.len()]);
                assert!(ran.lines.is_empty());
            }
        }
    }
}

#[test]
fn each_refusal_of_a_change_by_aws_has_its_cause_and_nothing_follows_it() {
    for (platform, host, name) in EACH {
        let label = label(name);
        for (error, message, cause) in [
            (
                AwsError::Failed(refusal("IncorrectModificationState")),
                format!(
                    "agentspace: AWS is still making its last change of disk {label} of '{host}', which can take hours, so nothing was changed; run the same command again once it has finished."
                ),
                DiskCause::StillChanging,
            ),
            (
                AwsError::Failed(refusal("VolumeModificationRateExceeded")),
                format!(
                    "agentspace: AWS allows four changes of a disk in 24 hours, and disk {label} of '{host}' has had them, so nothing was changed; run the same command again later. AWS said: {}",
                    refusal("VolumeModificationRateExceeded")
                ),
                DiskCause::NoMoreChanges,
            ),
            (
                AwsError::Failed(refusal("UnauthorizedOperation")),
                format!("agentspace: {}", refusal("UnauthorizedOperation")),
                DiskCause::Other,
            ),
            (
                AwsError::SignIn,
                agentspace_operator_api::SIGN_IN_MESSAGE.to_string(),
                DiskCause::Other,
            ),
        ] {
            let w = World::new(platform, vec![vol(VOLUME, name, 100)]);
            let answer = ("ec2 modify-volume".to_string(), Err(error));
            w.ec2.answers.borrow_mut().push(answer);
            let ran = w.run(asked(name, 200, None, None), &[]);
            assert_eq!(ran.refusal(), (message.as_str(), cause));
            assert_eq!(ran.changes(), [modify_call((200, 16_000, 1_000))]);
            assert_eq!(ran.calls.len(), 4, "{:?}", ran.calls);
            assert_eq!(ran.ssh, w.whole(name, 0)[..ran.ssh.len()]);
            assert_eq!(ran.lines.len(), 1, "{:?}", ran.lines);
        }
    }
}

// ---- A run that stopped --------------------------------------------------------------------------

#[test]
fn a_new_disk_stopped_at_any_call_is_finished_by_the_same_call_with_one_volume() {
    for (platform, _, name) in [NAMED, WINDOWS] {
        for at in 0..8 {
            for stop in [Stop::Before(at), Stop::After(at)] {
                let w = World::new(platform, vec![]);
                w.ec2.stop.set(Some(stop));
                let ran = w.run(asked(name, 200, None, None), &[]);
                assert!(ran.result.is_err(), "{stop:?}");
                w.ec2.stop.set(None);
                let ran = w.run(asked(name, 200, None, None), &[]);
                assert_eq!(ran.result, Ok(()), "{stop:?}");
                assert_eq!(ran.ssh, w.whole(name, 200), "{stop:?}");
                let volumes = w.volumes();
                assert_eq!(volumes.len(), 1, "{stop:?}");
                assert_eq!(
                    volumes[0].attached,
                    Some((INSTANCE.to_string(), "attached".to_string())),
                    "{stop:?}"
                );
                assert_eq!(volumes[0].figures, (200, 16_000, 1_000));
            }
        }
    }
}

#[test]
fn a_raise_stopped_at_any_step_is_finished_by_the_same_call_with_one_change() {
    let to = (200, 32_000, 1_000);
    for (platform, _, name) in EACH {
        let ask = || asked(name, 200, Some(32_000), None);
        // AWS shows the new figures at once, or still the old ones.
        for late in [false, true] {
            let start = || {
                let w = World::new(
                    platform,
                    vec![at_figures(platform, name, (100, 3_000, 125))],
                );
                w.ec2.late.set(late);
                w
            };
            let finish = |w: &World, made: usize, why: &str| {
                let ran = w.run(ask(), &[]);
                assert_eq!(ran.result, Ok(()), "{why} {late}");
                let all = made + ran.changes().len();
                assert_eq!(all, 1, "{why} {late}: {:?}", ran.calls);
                assert_eq!(ran.ssh, w.whole(name, 200), "{why} {late}");
                assert_eq!(w.volumes()[0].figures, to);
            };
            // The instance, the disks, the last change, and the change.
            for at in 0..4 {
                for stop in [Stop::Before(at), Stop::After(at)] {
                    let w = start();
                    w.ec2.stop.set(Some(stop));
                    assert!(w.run(ask(), &[]).result.is_err(), "{stop:?}");
                    w.ec2.stop.set(None);
                    let made = usize::from(stop == Stop::After(3));
                    finish(&w, made, &format!("{stop:?}"));
                }
            }
            // The change made, and the host's step not.
            let w = start();
            let exits: &[i32] = if is_letter(name) { &[1] } else { &[0, 1] };
            let ran = w.run(ask(), exits);
            assert_eq!(ran.changes(), [modify_call(to)]);
            assert!(ran.refusal().0.contains("did not set disk"));
            finish(&w, 1, "the host's step");
        }
    }
}

#[test]
fn a_host_step_that_failed_says_so_and_is_finished_by_the_same_call() {
    for ((platform, _, name), exits) in [(NAMED, &[0, 1][..]), (WINDOWS, &[1])] {
        let w = World::new(platform, vec![]);
        let ran = w.run(asked(name, 200, None, None), exits);
        assert_eq!(
            ran.refusal(),
            (
                format!(
                    "agentspace: The host did not set disk {} up; the volume is made and attached, and running the same command again goes on from there. The line above says why.",
                    label(name)
                )
                .as_str(),
                DiskCause::Other
            )
        );
        let ran = w.run(asked(name, 200, None, None), &[]);
        assert_eq!(ran.result, Ok(()));
        assert_eq!(ran.calls, [INSTANCES, &read_call(platform)]);
    }
}

#[test]
fn a_disk_that_is_on_its_way_is_waited_for_before_it_is_raised_or_attached() {
    let to = modify_call((200, 16_000, 1_000));
    for (platform, _, name) in EACH {
        let attach = attach_call(first_device(platform));
        for (volume, changes, reads) in [
            (
                vol(VOLUME, name, 100).state("creating"),
                vec![&to, &attach],
                5,
            ),
            (vol(VOLUME, name, 200).on(INSTANCE, "attaching"), vec![], 2),
            (
                vol(VOLUME, name, 100).on(INSTANCE, "attaching"),
                vec![&to],
                2,
            ),
            (
                vol(VOLUME, name, 200).on(OTHER, "detaching"),
                vec![&attach],
                4,
            ),
        ] {
            let w = World::new(platform, vec![volume.clone()]);
            let ran = w.run(asked(name, 200, None, None), &[]);
            assert_eq!(ran.result, Ok(()), "{volume:?}");
            assert_eq!(ran.changes(), changes, "{volume:?}");
            let read = read_call(platform);
            let count = ran.calls.iter().filter(|c| **c == read).count();
            assert_eq!(
                count,
                if changes.len() == 2 { reads - 1 } else { reads },
                "{volume:?}"
            );
        }
    }
}

#[test]
fn a_wait_ends_after_five_minutes_and_says_what_it_waited_for() {
    for (platform, host, name) in EACH {
        let w = World::new(
            platform,
            vec![vol(VOLUME, name, 200).on(OTHER, "detaching")],
        );
        w.ec2.stuck.set(true);
        let ran = w.run(asked(name, 200, None, None), &[]);
        assert_eq!(
            ran.refusal().0,
            format!(
                "agentspace: Waited 5 minutes for disk {} of '{host}' to be available, and it is not; running the same command again goes on from there.",
                label(name)
            )
        );
        assert_eq!(w.slept.0.borrow().iter().sum::<Duration>(), DEADLINE);
        // The first read, then one at once and one after each of the 60 pauses.
        assert_eq!(ran.calls.len(), 1 + 1 + 61);
    }
}

#[test]
fn a_disk_that_cannot_be_had_is_refused_before_any_change() {
    for (platform, host, name) in EACH {
        let label = label(name);
        let discard = if platform == WINDOWS_AMD64 {
            ""
        } else {
            " -DiscardWork"
        };
        let elsewhere = Vol {
            zone: "eu-west-3a".to_string(),
            ..vol(VOLUME, name, 100)
        };
        for (volumes, message) in [
            (
                vec![elsewhere],
                format!(
                    "agentspace: Disk {label} of '{host}' is in eu-west-3a and the host is in eu-west-3b, so it cannot be attached to this host; nothing was changed."
                ),
            ),
            (
                vec![vol(VOLUME, name, 100).state("error")],
                format!(
                    "agentspace: Disk {label} of '{host}' is in the state error, so it cannot be used; remove it with 'agentspace-operator disk -Host demo -Platform {platform} -Remove {name} -Confirm {host}:{name}{discard}', then add it again."
                ),
            ),
            (
                vec![vol(VOLUME, name, 100).on(OTHER, "attached")],
                format!(
                    "agentspace: Disk {label} of '{host}' is attached to another instance, so it was not attached to this one."
                ),
            ),
            (
                vec![vol(VOLUME, name, 100), vol(SECOND, name, 200)],
                format!(
                    "agentspace: Host '{host}' has more than one disk {label} ({VOLUME} and {SECOND}), so no disk was changed; delete the one that is not wanted by hand first."
                ),
            ),
        ] {
            let w = World::new(platform, volumes);
            let ran = w.run(asked(name, 200, None, None), &[]);
            assert_eq!(ran.refusal(), (message.as_str(), DiskCause::Other));
            assert_eq!(ran.calls, [INSTANCES, &read_call(platform)]);
            assert!(ran.lines.is_empty());
        }
    }
}

// ---- What an answer holds ------------------------------------------------------------------------

#[test]
fn a_volume_is_named_by_its_tags_and_a_name_wins_over_a_letter() {
    let names = |platform: &str, volumes: Vec<Vol>| {
        let ec2 = Ec2::new(platform, volumes);
        read(&ec2, REGION, &HostKey::new(PROJECT, platform))
            .map(|disks| disks.into_iter().map(|d| d.name).collect::<Vec<_>>())
            .map_err(|e| e.message)
    };
    let missing = |tag: &str| {
        Err(format!(
            "agentspace: Unexpected answer from ec2 describe-volumes: no Volumes[0].Tags {tag}."
        ))
    };
    // The letters first, and then the names, each in order.
    let mixed = vec![
        vol("vol-0a", "photo-originals", 64),
        vol("vol-0b", "G", 64),
        vol("vol-0c", "agentspace-git-repo", 64),
        vol("vol-0d", "D", 64),
    ];
    assert_eq!(
        names(LINUX_ARM64, mixed).unwrap(),
        ["D", "G", "agentspace-git-repo", "photo-originals"]
    );
    let tagged =
        |name: &str, (key, value): (&str, &str)| vec![vol(VOLUME, name, 64).tagged(key, value)];
    // Both tags, as a rename that was cut off leaves them.
    let both = || tagged("agentspace-git-repo", ("agentspace-letter", "D"));
    assert_eq!(names(LINUX_ARM64, both()).unwrap(), ["agentspace-git-repo"]);
    assert_eq!(names(WINDOWS_AMD64, both()).unwrap(), ["D"]);
    // A name that is not one, whatever the letter beside it.
    for bad in ["", "Git-Repo", "a; reboot", "data"] {
        let volumes = tagged("D", ("agentspace-name", bad));
        assert_eq!(names(LINUX_ARM64, volumes), missing("agentspace-name"));
    }
    // One whose words say nothing is there all the same.
    assert_eq!(
        names(LINUX_ARM64, vec![vol(VOLUME, "data-2", 64)]).unwrap(),
        ["data-2"]
    );
    assert_eq!(
        names(LINUX_ARM64, vec![vol(VOLUME, "C", 64)]),
        missing("agentspace-letter")
    );
    // A name alone is nothing on Windows.
    assert_eq!(
        names(WINDOWS_AMD64, vec![vol(VOLUME, "agentspace-git-repo", 64)]),
        missing("agentspace-letter")
    );
    for (platform, tag) in [
        (LINUX_ARM64, "agentspace-name"),
        (WINDOWS_AMD64, "agentspace-letter"),
    ] {
        let ec2 = Ec2::new(platform, vec![]);
        *ec2.answer.borrow_mut() = Some(json!({"Volumes": [
            {"VolumeId": VOLUME, "Size": 64, "State": "available", "Tags": []},
        ]}));
        let key = HostKey::new(PROJECT, platform);
        let read = read(&ec2, REGION, &key);
        assert_eq!(read.map(|_| vec![]).map_err(|e| e.message), missing(tag));
    }
}

/// D219 N5: what a rename that stopped left on a volume, which never changes what it is called.
#[test]
fn a_volume_shows_the_letters_tag_beside_its_name_and_the_name_it_was_being_given() {
    let shown = |platform: &str, volume: Vol| {
        let ec2 = Ec2::new(platform, vec![volume]);
        let disk = read(&ec2, REGION, &HostKey::new(PROJECT, platform))
            .unwrap()
            .remove(0);
        (disk.name, disk.has_letter_tag, disk.new_name)
    };
    let of = |name: &str, letter: bool, mark: Option<&str>| {
        (name.to_string(), letter, mark.map(str::to_string))
    };
    let mark = "agentspace-new-name";
    for platform in ["linux/arm64", "linux/amd64"] {
        let show = |volume| shown(platform, volume);
        assert_eq!(show(vol(VOLUME, "D", 64)), of("D", true, None));
        assert_eq!(show(vol(VOLUME, REPO, 64)), of(REPO, false, None));
        assert_eq!(
            show(vol(VOLUME, "D", 64).tagged(mark, REPO)),
            of("D", true, Some(REPO))
        );
        assert_eq!(
            show(
                vol(VOLUME, REPO, 64)
                    .tagged("agentspace-letter", "D")
                    .tagged(mark, REPO)
            ),
            of(REPO, true, Some(REPO))
        );
        // A mark that is no name is passed over, and fails no read.
        for bad in ["", "D", "Git-Repo", "a; reboot", "data"] {
            assert_eq!(
                show(vol(VOLUME, REPO, 64).tagged(mark, bad)),
                of(REPO, false, None)
            );
        }
    }
    // Neither is anything on Windows.
    assert_eq!(
        shown(WINDOWS_AMD64, vol(VOLUME, "D", 64).tagged(mark, REPO)),
        of("D", false, None)
    );
}

// ---- A disk that is being renamed (D219 N5) ------------------------------------------------------

const REPO: &str = "agentspace-git-repo";
const MARK: &str = "agentspace-new-name";

/// Each disk a rename to [`REPO`] can have stopped at: its host's platform and name, what AWS calls it,
/// and how a message shows it.
const RENAMED: [(&str, &str, &str, &str); 3] = [
    (LINUX_ARM64, "demo", "D", "D:"),
    ("linux/amd64", "demo.linux-amd64", "G", "G:"),
    (LINUX_ARM64, "demo", "photo-raw", "photo-raw"),
];

/// The two calls that finish a rename to [`REPO`].
fn finish_calls(host: &str, old: &str) -> [String; 2] {
    let letter = if is_letter(old) {
        "Key=agentspace-letter "
    } else {
        ""
    };
    [
        format!(
            "ec2 create-tags --resources {VOLUME} --tags Key=Name,Value={host}-{REPO} Key=agentspace-name,Value={REPO}"
        ),
        format!("ec2 delete-tags --resources {VOLUME} --tags {letter}Key=agentspace-new-name"),
    ]
}

fn marked(platform: &str, old: &str, gib: i64) -> Vol {
    there(platform, old, gib).tagged(MARK, REPO)
}

/// The ssh commands of a run that finished a rename to [`REPO`] of a disk of `has` GiB: the check, the
/// set-up at that size, and the one that every run ends with, at `gib`.
fn finishing(w: &World, has: i64, gib: i64) -> Vec<String> {
    let set_up = |gib| DiskStep::SetUp {
        volume: VOLUME,
        name: REPO,
        gib,
    };
    w.sent(&[DiskStep::Check { name: REPO }, set_up(has), set_up(gib)])
}

/// What the host's refusal of a marked disk is said with.
fn not_taken(platform: &str, host: &str, old: &str, label: &str) -> String {
    format!(
        "agentspace: The host did not take disk {label} of '{host}' as {REPO}, so its rename is not finished and its size and speed were not changed. The line above says why. Run 'agentspace-operator disk -Host demo -Platform {platform} -Rename {old} -Name {REPO}' first."
    )
}

#[test]
fn a_disk_marked_for_the_name_asked_is_the_one_that_was_asked_for() {
    for (platform, host, old, label) in RENAMED {
        let w = World::new(platform, vec![marked(platform, old, 200)]);
        let ran = w.run(asked(REPO, 200, None, None), &[]);
        ran.result.as_ref().unwrap();
        let [name, drop] = finish_calls(host, old);
        assert_eq!(
            ran.calls,
            [INSTANCES, &read_call(platform), &name, &drop],
            "{old}"
        );
        // The host is given the new name in each of its steps, and the tags come after it has taken it.
        assert_eq!(ran.ssh, finishing(&w, 200, 200));
        assert_eq!(ran.changed, [0, 0, 2]);
        assert_eq!(
            ran.lines,
            [
                format!(
                    "Disk {label} of '{host}' is being renamed to {REPO}, so it is the one that was asked for."
                ),
                format!("Setting disk {REPO} up on the host..."),
                format!(
                    "Disk {REPO} of '{host}' already has 200 GiB, 16000 IOPS and 1000 MiB/s, at least what was asked, so it was left as it is."
                ),
                format!("Setting disk {REPO} up on the host..."),
                format!("Disk {REPO} is ready on '{host}'."),
            ]
        );
        // What is left is a disk of that name, and nothing of the rename.
        let volumes = w.volumes();
        assert_eq!(volumes.len(), 1);
        assert_eq!(volumes[0].name, REPO);
        assert_eq!(
            volumes[0].more_tags,
            [("Name".to_string(), format!("{host}-{REPO}"))]
        );
        let again = w.run(asked(REPO, 200, None, None), &[]);
        assert_eq!(again.changes(), [""; 0]);
    }
}

/// The host decides, and before anything that cannot be undone: a volume never shrinks, so a disk whose
/// rename its host refused MUST NOT be raised by an add of the new name.
#[test]
fn a_marked_disk_that_its_host_has_not_renamed_is_refused_and_not_raised() {
    for (platform, host, old, label) in RENAMED {
        // 1 is the host's own refusal, 2 a program older than names, 255 an ssh that failed.
        for exit in [1, 2, 255] {
            let volume = marked(platform, old, 200);
            let w = World::new(platform, vec![volume.clone()]);
            let ran = w.run(asked(REPO, 500, Some(32_000), Some(2_000)), &[0, exit]);
            let message = not_taken(platform, host, old, label);
            assert_eq!(ran.refusal(), (message.as_str(), DiskCause::Other));
            assert_eq!(ran.calls, [INSTANCES, &read_call(platform)]);
            assert_eq!(ran.ssh, finishing(&w, 200, 500)[..2]);
            assert_eq!(w.volumes(), [volume]);
            // Asked for by its own name it is what it was, and the mark changes nothing.
            let own = w.run(asked(old, 200, None, None), &[]);
            own.result.as_ref().unwrap();
            assert_eq!(own.changes(), [""; 0]);
            assert_eq!(own.ssh, w.whole(old, 200));
            assert_eq!(w.volumes()[0].name, old);
        }
    }
}

#[test]
fn a_marked_disk_that_its_host_has_renamed_is_named_first_and_then_raised_once() {
    for (platform, host, old, label) in RENAMED {
        let w = World::new(platform, vec![marked(platform, old, 200)]);
        let ran = w.run(asked(REPO, 500, None, None), &[]);
        ran.result.as_ref().unwrap();
        let [name, drop] = finish_calls(host, old);
        assert_eq!(
            ran.calls,
            [
                INSTANCES,
                &read_call(platform),
                &name,
                &drop,
                CHANGES,
                &modify_call((500, 16_000, 1_000)),
            ]
        );
        assert_eq!(ran.ssh, finishing(&w, 200, 500));
        assert_eq!(ran.changed, [0, 0, 3]);
        assert_eq!(
            ran.lines,
            [
                format!(
                    "Disk {label} of '{host}' is being renamed to {REPO}, so it is the one that was asked for."
                ),
                format!("Setting disk {REPO} up on the host..."),
                format!(
                    "Raising disk {REPO} of '{host}' from 200 GiB, 16000 IOPS and 1000 MiB/s to 500 GiB, 16000 IOPS and 1000 MiB/s..."
                ),
                format!("Setting disk {REPO} up on the host..."),
                format!("Disk {REPO} is ready on '{host}'."),
            ]
        );
        let volumes = w.volumes();
        assert_eq!(volumes.len(), 1);
        assert_eq!(
            (volumes[0].name.as_str(), volumes[0].figures.0),
            (REPO, 500)
        );
    }
}

#[test]
fn a_marked_disk_is_waited_for_and_attached_by_the_name_aws_has() {
    for (platform, host, old, label) in RENAMED {
        for state in ["creating", "available"] {
            let volume = vol(VOLUME, old, 100).state(state).tagged(MARK, REPO);
            let w = World::new(platform, vec![volume.clone()]);
            let ran = w.run(asked(REPO, 200, None, None), &[]);
            ran.result.as_ref().unwrap();
            let [name, drop] = finish_calls(host, old);
            assert_eq!(
                ran.changes(),
                [
                    &attach_call("/dev/sdf"),
                    &name,
                    &drop,
                    &modify_call((200, 16_000, 1_000)),
                ]
            );
            assert_eq!(ran.lines[1], format!("Attaching disk {label}..."));
            assert_eq!(ran.ssh, finishing(&w, 100, 200));
            assert_eq!(ran.changed, [0, 1, 4]);
            assert_eq!(w.volumes().len(), 1);

            // An attach that was made before the host refused stays, and nothing else was changed.
            let w = World::new(platform, vec![volume]);
            let ran = w.run(asked(REPO, 200, None, None), &[0, 1]);
            assert_eq!(ran.refusal().0, not_taken(platform, host, old, label));
            assert_eq!(ran.changes(), [attach_call("/dev/sdf")]);
            assert_eq!(w.volumes()[0].name, old);
        }

        // What cannot be mended is said of the disk AWS knows, before the host is given its new name.
        let error = format!(
            "agentspace: Disk {label} of '{host}' is in the state error, so it cannot be used; remove it with 'agentspace-operator disk -Host demo -Platform {platform} -Remove {old} -Confirm {host}:{old} -DiscardWork', then add it again."
        );
        let elsewhere = format!(
            "agentspace: Disk {label} of '{host}' is attached to another instance, so it was not attached to this one."
        );
        for (volume, message) in [
            (vol(VOLUME, old, 200).state("error"), error),
            (vol(VOLUME, old, 200).on(OTHER, "attached"), elsewhere),
        ] {
            let w = World::new(platform, vec![volume.tagged(MARK, REPO)]);
            let ran = w.run(asked(REPO, 500, None, None), &[]);
            assert_eq!(ran.refusal().0, message);
            assert_eq!(ran.changes(), [""; 0]);
            assert_eq!(ran.ssh, w.sent(&[DiskStep::Check { name: REPO }]));
        }
    }
}

/// The device a finished rename attached the disk as is taken for the next disk of the same call.
#[test]
fn a_marked_disk_that_was_attached_leaves_its_device_to_no_other() {
    let volume = vol(VOLUME, "D", 100).tagged(MARK, REPO);
    let w = World::new(LINUX_ARM64, vec![volume]);
    let ran = w.run_each(
        &[
            asked(REPO, 100, None, None),
            asked("photo-raw", 64, None, None),
        ],
        &[],
    );
    ran.result.as_ref().unwrap();
    let devices: Vec<&str> = ran
        .changes()
        .into_iter()
        .filter_map(|call| call.split_once("--device ").map(|(_, device)| device))
        .collect();
    assert_eq!(devices, ["/dev/sdf", "/dev/sdg"]);
}

#[test]
fn a_marked_disk_stopped_at_any_call_is_finished_by_the_same_call_with_one_volume() {
    for (platform, host, old, label) in RENAMED {
        let again = format!(
            "'agentspace-operator disk -Host demo -Platform {platform} -Rename {old} -Name {REPO}'"
        );
        for at in 0..4 {
            for stop in [Stop::Before(at), Stop::After(at)] {
                let w = World::new(platform, vec![marked(platform, old, 200)]);
                w.ec2.stop.set(Some(stop));
                let ran = w.run(asked(REPO, 200, None, None), &[]);
                // A lease has one line for a failure, so the cause is at the end of the one that says how
                // to finish.
                let cut = "agentspace: The call was cut off.";
                let cause = "The cause: The call was cut off.";
                let message = match at {
                    2 => format!(
                        "agentspace: The host has disk {label} at /data/{REPO} now, but AWS still calls it {label}. Run {again} to finish. {cause}"
                    ),
                    3 => format!(
                        "agentspace: Disk {label} of '{host}' is {REPO} now, but the rename's old tags are still on it in AWS. Run {again} to finish. {cause}"
                    ),
                    _ => cut.to_string(),
                };
                assert_eq!(
                    ran.refusal(),
                    (message.as_str(), DiskCause::Other),
                    "{stop:?}"
                );
                w.ec2.stop.set(None);
                let ran = w.run(asked(REPO, 200, None, None), &[]);
                ran.result.as_ref().unwrap();
                assert!(!ran.changes().iter().any(|c| c.contains("create-volume")));
                let volumes = w.volumes();
                assert_eq!(
                    (volumes.len(), volumes[0].name.as_str()),
                    (1, REPO),
                    "{stop:?}"
                );
            }
        }
    }
}

/// A mark is looked at only when no disk has the name asked, and only for that name.
#[test]
fn a_mark_is_nothing_beside_a_disk_of_the_name_or_for_another_name() {
    let own = there(LINUX_ARM64, REPO, 200);
    let mut other = vol(SECOND, "D", 200).tagged(MARK, REPO);
    let w = World::new(LINUX_ARM64, vec![own, other.clone()]);
    let ran = w.run(asked(REPO, 200, None, None), &[]);
    ran.result.as_ref().unwrap();
    assert_eq!(ran.changes(), [""; 0]);
    assert_eq!(ran.ssh, w.whole(REPO, 200));
    // For another name, the disk that was asked for is made.
    other = other.tagged(MARK, "photo-raw");
    let w = World::new(LINUX_ARM64, vec![other]);
    let ran = w.run(asked(REPO, 200, None, None), &[]);
    ran.result.as_ref().unwrap();
    assert_eq!(w.volumes().len(), 2);
    // On Windows a mark is no disk's.
    let w = World::new(
        WINDOWS_AMD64,
        vec![vol(SECOND, "E", 200).tagged(MARK, REPO)],
    );
    w.run(asked("D", 200, None, None), &[]).result.unwrap();
    assert_eq!(w.volumes().len(), 2);
}

#[test]
fn two_disks_marked_for_one_name_are_refused_before_the_host_is_asked() {
    let w = World::new(
        LINUX_ARM64,
        vec![
            marked(LINUX_ARM64, "D", 200),
            vol(SECOND, "photo-raw", 200).tagged(MARK, REPO),
        ],
    );
    let ran = w.run(asked(REPO, 200, None, None), &[]);
    assert_eq!(
        ran.refusal().0,
        "agentspace: Disks D: and photo-raw of 'demo' are both being renamed to agentspace-git-repo, so no disk was changed; take the tag agentspace-new-name off the one that is not to have the name by hand first."
    );
    assert_eq!(ran.changes(), [""; 0]);
    assert!(ran.ssh.is_empty());
}

#[test]
fn a_disk_whose_speed_or_last_change_aws_did_not_give_is_not_changed() {
    let volume = |member: &str| {
        let mut volume = json!({
            "VolumeId": VOLUME, "Size": 100, "Iops": 3000, "Throughput": 125, "State": "available",
            "AvailabilityZone": ZONE, "Tags": [{"Key": "agentspace-letter", "Value": "D"}],
        });
        volume.as_object_mut().unwrap().remove(member);
        json!({ "Volumes": [volume] })
    };
    for (member, modifications, path) in [
        ("Iops", None, "describe-volumes: no Volumes[0].Iops"),
        (
            "Throughput",
            None,
            "describe-volumes: no Volumes[0].Throughput",
        ),
        (
            "none",
            Some(json!({})),
            "describe-volumes-modifications: no VolumesModifications",
        ),
        (
            "none",
            Some(json!({"VolumesModifications": [{"TargetSize": 200}]})),
            "describe-volumes-modifications: no VolumesModifications[0].ModificationState",
        ),
    ] {
        let w = World::new(LINUX_ARM64, vec![vol(VOLUME, "D", 100)]);
        *w.ec2.answer.borrow_mut() = Some(volume(member));
        if let Some(answer) = modifications {
            let answer = (CHANGES.to_string(), Ok(answer));
            w.ec2.answers.borrow_mut().push(answer);
        }
        let ran = w.run(asked("D", 200, None, None), &[]);
        assert_eq!(
            ran.refusal().0,
            format!("agentspace: Unexpected answer from ec2 {path}.")
        );
        assert_eq!(ran.changes(), [""; 0]);
    }
}
