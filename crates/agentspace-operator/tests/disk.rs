//! `disk`, a project's disks on its Windows and Linux hosts, and `retire`'s refusal while one is
//! left (docs/operator.md, disk and retire; D206 E2 to E5; E1.15-T01-S03, #0546; and, for the Linux
//! hosts, D209 X3 to X15, E1.15-T02-S09, #0567), over a stand-in AWS CLI in a throwaway home. The
//! Linux cases are the ones at the file's end and in the `signed` module's `linux` part.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! **Where each case runs.** The cases at this file's top level run on every system: they start the
//! program through `common/cli.rs`'s throwaway home, with `common/standin_src.rs` built as the
//! stand-in `aws`, and no certificate authority in the home. A step that signs for the host (an
//! `-Add` past its attach, a `-Grow` past its volume change, a `-Remove` from a running host) fails
//! at the signing there, so those cases assert the AWS calls up to it and nothing after. The cases
//! that go on to the host's own step over ssh are in the `signed` module, which is `cfg(windows)`:
//! a certificate authority can be made on Windows alone.
//!
//! **A volume that is never read as detached** runs through dispatch in process instead, with
//! a clock that advances through the full five minutes and an AWS stand-in that counts the reads.
//!
//! Every ID here is made up in AWS's shapes, and no case prints an environment's values.
#![allow(
    clippy::duplicate_mod,
    reason = "`common/cli.rs` and `common/rig.rs` each load `common/host_given.rs`. The second is Windows' alone"
)]

#[path = "common/cli.rs"]
mod cli;
#[path = "common/standin.rs"]
mod standin;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use agentspace_hosts::{HostKey, try_run_lock_keyed};
use cli::{Home, Run};

const PROJECT: &str = "xpired";
const PLATFORM: &str = "windows/amd64";
const HOST: &str = "xpired.windows-amd64";
const STACK: &str = "agentspace-windows-amd64-host-xpired";
const INSTANCE: &str = "i-0abcdef1234567890";
const OTHER_INSTANCE: &str = "i-0fedcba9876543210";
const ZONE: &str = "us-east-2a";
const OTHER_ZONE: &str = "us-east-2b";
const VOL_D: &str = "vol-0d00000000000000d";
const VOL_D2: &str = "vol-0d22222222222222d";
const VOL_E: &str = "vol-0e00000000000000e";
const COMMANDS: &str = "The commands are deploy, up, sync, bootstrap, provision, ca, down, status, grow, guard, retire, github-token, region, network, shared, disk, boot-disk, desktop, tailscale-client and aws-roles.";
const NOT_RUNNING: &str = "agentspace: Host 'xpired.windows-amd64' is not running, so no disk was changed; take a lease first, then run this again.";
const LOCK_HELD: &str = "agentspace: A provisioning run or deploy for 'xpired.windows-amd64' is already running; no disk was changed.";
const NO_HOST: &str = "agentspace: Project 'xpired.windows-amd64' has no host; provision -Host xpired -Platform windows/amd64 makes one.";

// ---------------------------------------------------------------------------------------------
// The stand-in AWS CLI and the answers it gives
// ---------------------------------------------------------------------------------------------

/// `common/standin_src.rs` built as `aws`, once per test process. It takes its role from its own
/// file name, so the file is named `aws` in a folder of its own.
fn standin() -> &'static Path {
    static EXE: OnceLock<PathBuf> = OnceLock::new();
    EXE.get_or_init(|| {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("disk-standin")
            .join(std::process::id().to_string());
        std::fs::create_dir_all(&dir).expect("the stand-in's folder");
        let exe = dir.join(format!("aws{}", std::env::consts::EXE_SUFFIX));
        let source = dir.join("standin.rs");
        std::fs::write(&source, standin::SOURCE).expect("its source");
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let built = Command::new(rustc)
            .args(["--edition", "2024", "--crate-name", "standin"])
            .args(["-C", "debuginfo=0", "-C", "opt-level=1"])
            .arg(&source)
            .arg("-o")
            .arg(&exe)
            .current_dir(&dir)
            .stdin(Stdio::null())
            .output()
            .expect("rustc starts, to build the test stand-in");
        assert!(built.status.success(), "rustc could not build the stand-in");
        exe
    })
}

/// One volume of an answer to `ec2 describe-volumes`, tagged as a disk of the host called `name`.
#[derive(Clone)]
struct Volume {
    id: &'static str,
    /// Its letter, or, on Linux, its name, which says the tag it has.
    name: &'static str,
    size: u32,
    state: &'static str,
    zone: &'static str,
    /// The instance and the attachment's state, when the volume has an attachment.
    attachment: Option<(&'static str, &'static str)>,
}

impl Volume {
    fn available(id: &'static str, name: &'static str, size: u32) -> Volume {
        Volume {
            id,
            name,
            size,
            state: "available",
            zone: ZONE,
            attachment: None,
        }
    }

    fn creating(id: &'static str, name: &'static str, size: u32) -> Volume {
        Volume {
            state: "creating",
            ..Volume::available(id, name, size)
        }
    }

    fn attached(id: &'static str, name: &'static str, size: u32) -> Volume {
        Volume {
            state: "in-use",
            attachment: Some((INSTANCE, "attached")),
            ..Volume::available(id, name, size)
        }
    }

    fn attaching(id: &'static str, name: &'static str, size: u32) -> Volume {
        Volume {
            state: "in-use",
            attachment: Some((INSTANCE, "attaching")),
            ..Volume::available(id, name, size)
        }
    }

    fn detaching(id: &'static str, name: &'static str, size: u32) -> Volume {
        Volume {
            state: "in-use",
            attachment: Some((INSTANCE, "detaching")),
            ..Volume::available(id, name, size)
        }
    }

    fn state(self, state: &'static str) -> Volume {
        Volume { state, ..self }
    }

    fn json(&self) -> String {
        let attachments = self.attachment.map_or_else(String::new, |(instance, state)| {
            format!(
                "{{\"VolumeId\":\"{}\",\"InstanceId\":\"{instance}\",\"Device\":\"{}\",\"State\":\"{state}\"}}",
                self.id,
                device(self.name)
            )
        });
        let tags = [
            ("Name", format!("{HOST}-{}", self.name)),
            ("agentspace-project", PROJECT.to_string()),
            ("agentspace-platform", PLATFORM.to_string()),
            (tag_of(self.name), self.name.to_string()),
        ]
        .map(|(k, v)| format!("{{\"Key\":\"{k}\",\"Value\":\"{v}\"}}"))
        .join(",");
        format!(
            "{{\"VolumeId\":\"{}\",\"Size\":{},\"State\":\"{}\",\"AvailabilityZone\":\"{}\",\"VolumeType\":\"gp3\",\"Iops\":16000,\"Throughput\":1000,\"Encrypted\":true,\"Attachments\":[{attachments}],\"Tags\":[{tags}]}}",
            self.id, self.size, self.state, self.zone
        )
    }
}

fn tag_of(name: &str) -> &'static str {
    if name.len() == 1 {
        "agentspace-letter"
    } else {
        "agentspace-name"
    }
}

fn volumes(list: &[Volume]) -> String {
    let all: Vec<String> = list.iter().map(Volume::json).collect();
    format!("{{\"Volumes\":[{}]}}\n", all.join(","))
}

fn instance(id: &str, state: &str) -> String {
    format!(
        "{{\"Reservations\":[{{\"Instances\":[{{\"InstanceId\":\"{id}\",\"State\":{{\"Name\":\"{state}\"}},\"Placement\":{{\"AvailabilityZone\":\"{ZONE}\"}},\"InstanceType\":\"g6.4xlarge\",\"BlockDeviceMappings\":[{{\"DeviceName\":\"/dev/sda1\"}}]}}]}}]}}\n"
    )
}

fn stack(status: &str) -> String {
    format!("{{\"Stacks\":[{{\"StackStatus\":\"{status}\"}}]}}\n")
}

fn device(letter: &str) -> &'static str {
    match letter {
        "E" => "xvdg",
        "F" => "xvdh",
        "G" => "xvdi",
        // Where a disk with a name is means nothing.
        _ => "xvdf",
    }
}

// ---------------------------------------------------------------------------------------------
// The AWS calls, as the program MUST make them
// ---------------------------------------------------------------------------------------------

fn aws(service: &str, operation: &str, rest: &[&str]) -> Vec<String> {
    [
        &[
            service,
            operation,
            "--region",
            "us-east-2",
            "--output",
            "json",
        ][..],
        rest,
    ]
    .concat()
    .into_iter()
    .map(str::to_string)
    .collect()
}

fn read_call() -> Vec<String> {
    aws(
        "ec2",
        "describe-volumes",
        &[
            "--filters",
            "Name=tag:agentspace-project,Values=xpired",
            "Name=tag:agentspace-platform,Values=windows/amd64",
        ],
    )
}

fn instance_call(id: &str) -> Vec<String> {
    aws("ec2", "describe-instances", &["--instance-ids", id])
}

fn create_call(letter: &str, size: u32) -> Vec<String> {
    let tags = format!(
        "ResourceType=volume,Tags=[{{Key=Name,Value={HOST}-{letter}}},{{Key=agentspace-project,Value={PROJECT}}},{{Key=agentspace-platform,Value={PLATFORM}}},{{Key={},Value={letter}}}]",
        tag_of(letter)
    );
    aws(
        "ec2",
        "create-volume",
        &[
            "--availability-zone",
            ZONE,
            "--volume-type",
            "gp3",
            "--size",
            &size.to_string(),
            "--iops",
            "3000",
            "--throughput",
            "125",
            "--encrypted",
            "--tag-specifications",
            &tags,
        ],
    )
}

fn attach_call(volume: &str, letter: &str) -> Vec<String> {
    aws(
        "ec2",
        "attach-volume",
        &[
            "--volume-id",
            volume,
            "--instance-id",
            INSTANCE,
            "--device",
            device(letter),
        ],
    )
}

fn detach_call(volume: &str) -> Vec<String> {
    aws("ec2", "detach-volume", &["--volume-id", volume])
}

fn delete_call(volume: &str) -> Vec<String> {
    aws("ec2", "delete-volume", &["--volume-id", volume])
}

fn tags_call(operation: &str, volume: &str, tags: &[&str]) -> Vec<String> {
    aws(
        "ec2",
        operation,
        &[&["--resources", volume, "--tags"], tags].concat(),
    )
}

fn modify_call(volume: &str, size: u32) -> Vec<String> {
    aws(
        "ec2",
        "modify-volume",
        &["--volume-id", volume, "--size", &size.to_string()],
    )
}

// ---------------------------------------------------------------------------------------------
// A laptop: a throwaway home with the project's Windows host, and the stand-in's folder
// ---------------------------------------------------------------------------------------------

fn record(platform: &str) -> String {
    let (member, stack) = if platform == "linux/arm64" {
        (String::new(), format!("agentspace-host-{PROJECT}"))
    } else {
        (format!(",\"platform\":\"{platform}\""), STACK.to_string())
    };
    format!(
        "{{\"project\":\"{PROJECT}\"{member},\"stack\":\"{stack}\",\"state\":\"ready\",\"instance_id\":\"{INSTANCE}\"}}"
    )
}

fn hosts_doc(records: &[String]) -> String {
    format!("{{\"version\":0,\"hosts\":[{}]}}\n", records.join(","))
}

struct Laptop {
    home: Home,
    standin: tempfile::TempDir,
}

impl Laptop {
    /// The project's `windows/amd64` host in the registry, and a lease state file with no lease.
    fn new() -> Laptop {
        Laptop::with_hosts(&[record(PLATFORM)])
    }

    fn with_hosts(records: &[String]) -> Laptop {
        let home = Home::with_registry(hosts_doc(records).as_bytes());
        let laptop = Laptop {
            home,
            standin: tempfile::tempdir().expect("the stand-in's folder"),
        };
        laptop.write_leases(&[]);
        std::fs::create_dir(laptop.standin.path().join("resp")).expect("the answers' folder");
        laptop.stack("CREATE_COMPLETE");
        laptop
    }

    fn state_dir(&self) -> PathBuf {
        self.home.path().join("profile").join(".agentspace")
    }

    fn write_leases(&self, records: &[String]) {
        let doc = format!("{{\"version\":0,\"leases\":[{}]}}\n", records.join(","));
        std::fs::write(self.state_dir().join("leases.json"), doc).expect("the lease state file");
    }

    fn hosts(&self) -> Vec<u8> {
        std::fs::read(self.state_dir().join("hosts.json")).expect("the registry")
    }

    fn put(&self, name: String, text: &str) {
        std::fs::write(self.standin.path().join("resp").join(name), text).expect("an answer");
    }

    /// Every later call of `key` answers `out`.
    fn ok(&self, key: &str, out: &str) {
        self.put(format!("{key}.out"), out);
    }

    /// The `n`th call of `key` answers `out`.
    fn nth(&self, key: &str, n: u32, out: &str) {
        self.put(format!("{key}.{n}.out"), out);
    }

    /// The `n`th call of `key` fails with `err` on stderr.
    fn fail_nth(&self, key: &str, n: u32, err: &str) {
        self.put(format!("{key}.{n}.err"), err);
        self.put(format!("{key}.{n}.code"), "254");
    }

    fn fail(&self, key: &str, err: &str) {
        self.put(format!("{key}.err"), err);
        self.put(format!("{key}.code"), "254");
    }

    /// The `describe-volumes` calls answer `answers` in turn, and the last one from then on.
    fn reads(&self, answers: &[&[Volume]]) {
        let (last, first) = answers.split_last().expect("an answer");
        for (i, list) in first.iter().enumerate() {
            self.nth("ec2-describe-volumes", i as u32 + 1, &volumes(list));
        }
        self.ok("ec2-describe-volumes", &volumes(last));
    }

    fn instance(&self, state: &str) {
        self.ok("ec2-describe-instances", &instance(INSTANCE, state));
    }

    /// The host's stack is in `status`.
    fn stack(&self, status: &str) {
        self.ok("cloudformation-describe-stacks", &stack(status));
    }

    /// Answers every call that changes something with an empty success.
    fn changes_succeed(&self) {
        for key in [
            "ec2-create-volume",
            "ec2-attach-volume",
            "ec2-detach-volume",
            "ec2-delete-volume",
            "ec2-modify-volume",
            "ec2-create-tags",
            "ec2-delete-tags",
        ] {
            self.ok(key, "{}\n");
        }
    }

    /// Forgets the answers and the recorded calls, so that a second run starts clean.
    fn forget(&self) {
        for entry in std::fs::read_dir(self.standin.path()).expect("the folder lists") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                std::fs::remove_dir_all(&path).expect("the answers go");
            } else {
                std::fs::remove_file(&path).expect("a record goes");
            }
        }
        std::fs::create_dir(self.standin.path().join("resp")).expect("the answers' folder");
        self.stack("CREATE_COMPLETE");
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut c = self.home.command(args);
        c.env("AGENTSPACE_AWS_CMD", standin())
            .env("STANDIN_DIR", self.standin.path());
        c
    }

    fn run(&self, args: &[&str]) -> Run {
        self.home.run_command(self.command(args))
    }

    /// `disk -Host xpired -Platform windows/amd64` and `rest`.
    fn disk(&self, rest: &[&str]) -> Run {
        let mut args = vec!["disk", "-Host", PROJECT, "-Platform", PLATFORM];
        args.extend(rest);
        self.run(&args)
    }

    /// Every AWS call, its arguments in order.
    fn calls(&self) -> Vec<Vec<String>> {
        let text =
            std::fs::read_to_string(self.standin.path().join("calls.log")).unwrap_or_default();
        let mut calls: Vec<Vec<String>> = Vec::new();
        for line in text.lines() {
            if line.starts_with("CALL ") {
                calls.push(Vec::new());
            } else if let Some(arg) = line.strip_prefix("ARG ") {
                calls.last_mut().expect("a call").push(arg.to_string());
            }
        }
        calls
    }

    /// The calls' `<service>-<operation>` names.
    fn keys(&self) -> Vec<String> {
        self.calls()
            .iter()
            .map(|c| format!("{}-{}", c[0], c[1]))
            .collect()
    }
}

fn lines(run: &Run) -> Vec<String> {
    run.err().lines().map(str::to_string).collect()
}

/// Exit 1 and `message` as the last line of stderr, with nothing on stdout.
fn failed_with(run: &Run, message: &str) {
    assert_eq!(run.code, Some(1), "exit code; stderr: {}", run.err());
    assert_eq!(run.out(), "", "stdout");
    assert_eq!(lines(run).last().map(String::as_str), Some(message));
}

/// Exit 1, one `agentspace: ` line at the end that holds every part.
fn failed_naming(run: &Run, parts: &[&str]) {
    assert_eq!(run.code, Some(1), "exit code; stderr: {}", run.err());
    assert_eq!(run.out(), "", "stdout");
    let last = lines(run).pop().unwrap_or_default();
    assert!(last.starts_with("agentspace: "), "the last line: {last}");
    for part in parts {
        assert!(last.contains(part), "no '{part}' in: {last}");
    }
}

// ---------------------------------------------------------------------------------------------
// The command line
// ---------------------------------------------------------------------------------------------

/// `disk -Host xpired -Platform windows/amd64` and `rest`, as the arguments of a refusal.
fn line<'a>(rest: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec!["disk", "-Host", "xpired", "-Platform", "windows/amd64"];
    args.extend(rest);
    args
}

#[test]
fn the_command_list_has_disk_before_desktop() {
    cli::assert_failure(
        &["frobnicate"],
        &format!("agentspace: Unknown command 'frobnicate'. {COMMANDS}"),
    );
    let none: [&str; 0] = [];
    cli::assert_failure(&none, &format!("agentspace: No command given. {COMMANDS}"));
}

#[test]
fn a_letter_that_is_not_d_e_f_or_g_is_refused() {
    for (parameter, rest) in [
        ("-Add", ["-Add", "C", "-GiB", "64"].as_slice()),
        ("-Add", &["-Add", "H", "-GiB", "64"]),
        ("-Grow", &["-Grow", "DE", "-GiB", "1"]),
        ("-Remove", &["-Remove", "1", "-Confirm", "x"]),
    ] {
        let value = rest[1];
        cli::assert_failure(
            &line(rest),
            &format!(
                "agentspace: {parameter} MUST be a disk's letter, D, E, F or G, not '{value}'."
            ),
        );
    }
}

#[test]
fn add_and_grow_belong_to_disk_alone_and_each_takes_a_value() {
    cli::assert_failure(
        &["status", "-Host", "x", "-Add", "D"],
        "agentspace: -Add does not apply to status.",
    );
    cli::assert_failure(
        &["grow", "-Host", "x", "-Grow", "D"],
        "agentspace: -Grow does not apply to grow.",
    );
    cli::assert_failure(&line(&["-Add"]), "agentspace: -Add needs a value.");
    cli::assert_failure(&line(&["-Grow"]), "agentspace: -Grow needs a value.");
    cli::assert_failure(&line(&["-Remove"]), "agentspace: -Remove needs a value.");
    cli::assert_failure(
        &line(&["-Add", "D", "-Add", "E", "-GiB", "64"]),
        "agentspace: -Add is given more than once.",
    );
}

#[test]
fn remove_is_still_github_tokens_switch() {
    // `-Remove` takes a value only when the command is disk.
    cli::assert_failure(
        &["github-token", "-Project", "x", "-Remove", "D"],
        "agentspace: Unexpected argument 'D'.",
    );
    // A value that names a command is not the command: here the project is called disk.
    let run = cli::run(&["status", "-Host", "disk", "-Add", "D"]);
    cli::assert_failure_run(
        "a host named disk",
        &run,
        "agentspace: -Add does not apply to status.",
    );
}

#[test]
fn the_command_is_found_first_so_remove_before_it_takes_its_value() {
    cli::assert_failure(
        &[
            "-Remove",
            "D",
            "-Confirm",
            "xpired.windows-amd64:D",
            "disk",
            "-Host",
            "xpired",
            "-Platform",
            "windows/amd64",
        ],
        NO_HOST,
    );
}

#[test]
fn the_parameters_disk_does_not_take_are_refused() {
    for (parameter, rest) in [
        ("-All", ["-All"].as_slice()),
        ("-Alias", &["-Alias", "x"]),
        ("-InstanceType", &["-InstanceType", "g6.4xlarge"]),
        ("-Unleased", &["-Unleased"]),
    ] {
        cli::assert_failure(
            &line(rest),
            &format!("agentspace: {parameter} does not apply to disk."),
        );
    }
}

#[test]
fn disk_needs_a_host_and_a_platform_that_agentspace_supports() {
    cli::assert_failure(&["disk"], "agentspace: disk needs -Host <project>.");
    cli::assert_failure(
        &[
            "disk",
            "-Platform",
            "windows/amd64",
            "-Add",
            "D",
            "-GiB",
            "64",
        ],
        "agentspace: disk needs -Host <project>.",
    );
    // `-Platform` stays required: no platform is not `linux/arm64` here (D209 X7).
    for rest in [&[][..], &["-Add", "D", "-GiB", "64"]] {
        let mut args = vec!["disk", "-Host", "xpired"];
        args.extend(rest);
        cli::assert_failure(
            &args,
            "agentspace: disk needs -Platform linux/arm64, linux/amd64 or windows/amd64.",
        );
    }
    cli::assert_failure(
        &["disk", "-Host", "xpired", "-Platform", "windows/arm64"],
        &cli::platform_unsupported("windows/arm64"),
    );
}

#[test]
fn one_action_at_a_time_and_gib_with_add_and_grow_alone() {
    const ONE: &str = "agentspace: disk takes one of -Add, -Grow, -Rename and -Remove.";
    cli::assert_failure(&line(&["-Add", "D", "-Grow", "D", "-GiB", "64"]), ONE);
    cli::assert_failure(&line(&["-Add", "D", "-Remove", "D", "-GiB", "64"]), ONE);
    cli::assert_failure(&line(&["-Grow", "D", "-Remove", "E"]), ONE);
    const GIB: &str = "agentspace: -GiB applies to disk's -Add and -Grow alone.";
    cli::assert_failure(&line(&["-GiB", "64"]), GIB);
    cli::assert_failure(
        &line(&[
            "-Remove",
            "D",
            "-GiB",
            "64",
            "-Confirm",
            "xpired.windows-amd64:D",
        ]),
        GIB,
    );
    cli::assert_failure(
        &line(&["-Add", "D"]),
        "agentspace: disk -Add needs -GiB <n>.",
    );
    cli::assert_failure(
        &line(&["-Grow", "D"]),
        "agentspace: disk -Grow needs -GiB <n>.",
    );
}

#[test]
fn gib_out_of_its_range_is_refused() {
    for n in ["31", "1", "0", "-1", "16385"] {
        cli::assert_failure(
            &line(&["-Add", "D", "-GiB", n]),
            &format!(
                "agentspace: -GiB MUST be from 32 to 16384 for disk -Add, not '{n}'; both limits are agentspace's own."
            ),
        );
    }
    for n in ["0", "-5", "16385"] {
        cli::assert_failure(
            &line(&["-Grow", "D", "-GiB", n]),
            &format!("agentspace: -GiB MUST be from 1 to 16384 for disk -Grow, not '{n}'."),
        );
    }
    cli::assert_failure(
        &line(&["-Add", "D", "-GiB", "64.5"]),
        "agentspace: -GiB MUST be a whole number, not '64.5'.",
    );
    // The bounds themselves pass the command line: each reaches the host lookup.
    for args in [
        line(&["-Add", "D", "-GiB", "32"]),
        line(&["-Add", "d", "-GiB", "16384"]),
        line(&["-Grow", "g", "-GiB", "1"]),
        line(&["-Grow", "G", "-GiB", "16384"]),
    ] {
        cli::assert_failure(&args, NO_HOST);
    }
}

/// Every file under `folder`, by its path, and what it holds.
fn files(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir(folder).expect("the folder lists") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            all.extend(files(&path));
        } else {
            let bytes = std::fs::read(&path).expect("a file");
            all.push((path, bytes));
        }
    }
    all.sort();
    all
}

/// D230 X3, D234 P4. The registry is no document, so a program that read it would fail in other words.
#[test]
fn a_speed_is_refused_before_anything_is_read_or_written() {
    let laptop = Laptop::with_hosts(&["not a record".to_string()]);
    let before = files(laptop.home.path());
    for (rest, param) in [
        (&["-Add", "D", "-GiB", "64", "-Iops", "3000"][..], "-Iops"),
        (&["-Add", "D", "-GiB", "64", "-mbps", "125"], "-Mbps"),
        (&["-Add", "D", "-GiB", "64", "-IOPS"], "-Iops"),
        (&["-Mbps", "x"], "-Mbps"),
    ] {
        let run = laptop.disk(rest);
        assert_eq!(run.code, Some(1), "{rest:?}");
        assert_eq!(run.out(), "", "{rest:?}");
        let message = format!("agentspace: A disk has a size alone, so leave {param} out.");
        assert_eq!(lines(&run), [message], "{rest:?}");
        assert!(laptop.calls().is_empty(), "{rest:?}");
        assert!(files(laptop.home.path()) == before, "{rest:?}");
    }
    let run = laptop.disk(&["-Add", "D", "-GiB", "64"]);
    assert_eq!(run.code, Some(1));
    assert!(!run.err().contains("size alone"), "{}", run.err());
}

#[test]
fn confirm_is_the_disks_name_byte_for_byte() {
    cli::assert_failure(
        &line(&[
            "-Add",
            "D",
            "-GiB",
            "64",
            "-Confirm",
            "xpired.windows-amd64:D",
        ]),
        "agentspace: -Confirm applies to disk's -Remove alone.",
    );
    cli::assert_failure(
        &line(&["-Confirm", "xpired.windows-amd64:D"]),
        "agentspace: -Confirm applies to disk's -Remove alone.",
    );
    cli::assert_failure(
        &line(&["-Remove", "D"]),
        "agentspace: disk -Remove needs -Confirm <host name>:<disk>.",
    );
    for wrong in [
        "xpired.windows-amd64:E",
        "xpired.windows-amd64:d",
        "Xpired.windows-amd64:D",
        "xpired.windows-amd64",
        "xpired:D",
    ] {
        cli::assert_failure(
            &line(&["-Remove", "D", "-Confirm", wrong]),
            &format!(
                "agentspace: -Confirm '{wrong}' is not the disk's name, 'xpired.windows-amd64:D'; nothing was removed."
            ),
        );
    }
    // The letter is held upper case, and the name holds it so.
    cli::assert_failure(
        &line(&["-Remove", "d", "-Confirm", "xpired.windows-amd64:D"]),
        NO_HOST,
    );
    cli::assert_failure(
        &["status", "-Host", "x", "-Confirm", "x"],
        "agentspace: -Confirm applies to retire, disk and aws-roles alone.",
    );
}

// ---------------------------------------------------------------------------------------------
// The list
// ---------------------------------------------------------------------------------------------

#[test]
fn a_host_with_no_disk_lists_none_after_one_read() {
    for quiet in [&[][..], &["-Quiet"]] {
        let laptop = Laptop::new();
        laptop.reads(&[&[]]);
        let run = laptop.disk(quiet);
        assert_eq!(run.code, Some(0), "{}", run.err());
        assert_eq!(run.out(), "");
        assert_eq!(lines(&run), ["Disks     none"]);
        assert_eq!(laptop.calls(), [read_call()]);
    }
}

#[test]
fn the_list_is_in_letter_order_and_leaves_out_a_deleted_disk() {
    let laptop = Laptop::new();
    laptop.reads(&[&[
        Volume::available(VOL_E, "E", 64),
        Volume::attached(VOL_D, "D", 200),
        Volume::available("vol-0f00000000000000f", "F", 100).state("deleting"),
        Volume::available("vol-0a00000000000000a", "G", 100).state("deleted"),
    ]]);
    let run = laptop.disk(&[]);
    assert_eq!(run.code, Some(0), "{}", run.err());
    assert_eq!(
        lines(&run),
        [
            format!("D:        200 GiB gp3, 16000 IOPS, 1000 MiB/s ({VOL_D}), attached"),
            format!("E:        64 GiB gp3, 16000 IOPS, 1000 MiB/s ({VOL_E}), not attached"),
        ]
    );
    assert_eq!(laptop.calls(), [read_call()]);
}

#[test]
fn a_state_that_is_neither_in_use_nor_available_is_listed_as_it_is() {
    let laptop = Laptop::new();
    laptop.reads(&[&[Volume::creating(VOL_D, "D", 64)]]);
    let run = laptop.disk(&[]);
    assert_eq!(run.code, Some(0), "{}", run.err());
    assert_eq!(
        lines(&run),
        [format!(
            "D:        64 GiB gp3, 16000 IOPS, 1000 MiB/s ({VOL_D}), creating"
        )]
    );
}

#[test]
fn a_volume_id_that_is_not_one_is_never_used() {
    let laptop = Laptop::new();
    laptop.instance("stopped");
    laptop.changes_succeed();
    laptop.reads(&[&[Volume::available("vol-nothex", "D", 64)]]);
    let run = laptop.disk(&["-Remove", "D", "-Confirm", "xpired.windows-amd64:D"]);
    failed_naming(&run, &["Unexpected answer from ec2 describe-volumes"]);
    assert_eq!(laptop.calls(), [read_call()]);
}

#[test]
fn a_failed_read_fails_the_command_with_its_own_text() {
    let laptop = Laptop::new();
    laptop.fail("ec2-describe-volumes", "planted describe-volumes failure");
    failed_with(
        &laptop.disk(&[]),
        "agentspace: planted describe-volumes failure",
    );
    assert_eq!(laptop.calls(), [read_call()]);
}

// ---------------------------------------------------------------------------------------------
// Before any change: the host, its lock, and two volumes of one letter
// ---------------------------------------------------------------------------------------------

#[test]
fn a_project_with_no_windows_host_is_told_so_before_any_call() {
    let laptop = Laptop::with_hosts(&[record("linux/arm64")]);
    for rest in [&[][..], &["-Add", "D", "-GiB", "64"]] {
        failed_with(&laptop.disk(rest), NO_HOST);
    }
    assert!(laptop.calls().is_empty());
}

#[test]
fn a_held_provision_lock_refuses_every_change_and_not_the_list() {
    let laptop = Laptop::new();
    laptop.instance("running");
    laptop.changes_succeed();
    laptop.reads(&[&[]]);
    let lock = try_run_lock_keyed(
        &laptop.home.path().join("profile"),
        &HostKey::new(PROJECT, PLATFORM),
    )
    .expect("the lock can be taken")
    .expect("the lock is free");
    for rest in [
        &["-Add", "D", "-GiB", "64"][..],
        &["-Grow", "D", "-GiB", "64"],
        &["-Remove", "D", "-Confirm", "xpired.windows-amd64:D"],
    ] {
        failed_with(&laptop.disk(rest), LOCK_HELD);
    }
    assert!(laptop.calls().is_empty(), "a refused command made a call");
    let run = laptop.disk(&[]);
    assert_eq!(run.code, Some(0), "{}", run.err());
    assert_eq!(lines(&run), ["Disks     none"]);
    drop(lock);
}

#[test]
fn two_volumes_of_one_letter_are_named_and_nothing_is_changed() {
    for (rest, calls) in [
        (
            &["-Add", "D", "-GiB", "64"][..],
            vec![instance_call(INSTANCE), stack_call(), read_call()],
        ),
        (
            &["-Grow", "D", "-GiB", "64"],
            vec![instance_call(INSTANCE), stack_call(), read_call()],
        ),
        (
            &["-Remove", "D", "-Confirm", "xpired.windows-amd64:D"],
            vec![read_call()],
        ),
    ] {
        let laptop = Laptop::new();
        laptop.instance("running");
        laptop.changes_succeed();
        laptop.reads(&[&[
            Volume::available(VOL_D, "D", 64),
            Volume::available(VOL_D2, "D", 64),
        ]]);
        let run = laptop.disk(rest);
        failed_naming(&run, &[VOL_D, VOL_D2]);
        assert_eq!(laptop.calls(), calls, "{rest:?}");
    }
}

// ---------------------------------------------------------------------------------------------
// -Add, to the step that signs for the host
// ---------------------------------------------------------------------------------------------

#[test]
fn add_and_grow_refuse_a_host_that_is_not_running_before_any_other_call() {
    for state in ["stopped", "stopping"] {
        for rest in [
            &["-Add", "D", "-GiB", "64"][..],
            &["-Grow", "D", "-GiB", "64"],
        ] {
            let laptop = Laptop::new();
            laptop.instance(state);
            laptop.changes_succeed();
            laptop.reads(&[&[]]);
            failed_with(&laptop.disk(rest), NOT_RUNNING);
            assert_eq!(
                laptop.calls(),
                [instance_call(INSTANCE)],
                "{state} {rest:?}"
            );
        }
    }
}

#[test]
fn an_add_from_nothing_makes_the_volume_waits_attaches_and_waits() {
    let laptop = Laptop::new();
    laptop.instance("running");
    laptop.changes_succeed();
    laptop.reads(&[
        &[],
        &[Volume::creating(VOL_D, "D", 200)],
        &[Volume::available(VOL_D, "D", 200)],
        &[Volume::attaching(VOL_D, "D", 200)],
        &[Volume::attached(VOL_D, "D", 200)],
    ]);
    let run = laptop.disk(&["-Add", "D", "-GiB", "200"]);
    assert_eq!(
        laptop.calls(),
        [
            instance_call(INSTANCE),
            stack_call(),
            read_call(),
            create_call("D", 200),
            read_call(),
            read_call(),
            attach_call(VOL_D, "D"),
            read_call(),
            read_call(),
        ]
    );
    let said = lines(&run);
    let at = |wanted: &str| said.iter().position(|l| l == wanted);
    let making = at("Making disk D: of 200 GiB for 'xpired.windows-amd64'...");
    let attaching = at("Attaching disk D:...");
    assert!(making.is_some() && attaching.is_some(), "{said:?}");
    assert!(making < attaching, "{said:?}");
}

#[test]
fn each_letter_has_its_device_and_tag_and_is_taken_in_any_case() {
    for (given, letter) in [("e", "E"), ("F", "F"), ("g", "G")] {
        let id = VOL_E;
        let laptop = Laptop::new();
        laptop.instance("running");
        laptop.changes_succeed();
        laptop.reads(&[
            &[],
            &[Volume::available(id, letter, 32)],
            &[Volume::attached(id, letter, 32)],
        ]);
        laptop.disk(&["-Add", given, "-GiB", "32"]);
        assert_eq!(
            laptop.calls(),
            [
                instance_call(INSTANCE),
                stack_call(),
                read_call(),
                create_call(letter, 32),
                read_call(),
                attach_call(id, letter),
                read_call(),
            ]
        );
    }
}

#[test]
fn an_add_stopped_after_the_create_attaches_the_same_volume() {
    let laptop = Laptop::new();
    laptop.instance("running");
    laptop.changes_succeed();
    laptop.nth("ec2-describe-volumes", 1, &volumes(&[]));
    laptop.fail_nth("ec2-describe-volumes", 2, "planted read failure");
    failed_with(
        &laptop.disk(&["-Add", "D", "-GiB", "64"]),
        "agentspace: planted read failure",
    );
    assert_eq!(
        laptop.keys(),
        [
            "ec2-describe-instances",
            "cloudformation-describe-stacks",
            "ec2-describe-volumes",
            "ec2-create-volume",
            "ec2-describe-volumes",
        ]
    );
    for still_creating in [false, true] {
        laptop.forget();
        laptop.instance("running");
        laptop.changes_succeed();
        let creating = [Volume::creating(VOL_D, "D", 64)];
        let available = [Volume::available(VOL_D, "D", 64)];
        let attached = [Volume::attached(VOL_D, "D", 64)];
        let mut reads: Vec<&[Volume]> = Vec::new();
        if still_creating {
            reads.extend([&creating[..], &creating, &available, &attached]);
        } else {
            reads.extend([&available[..], &attached]);
        }
        laptop.reads(&reads);
        laptop.disk(&["-Add", "D", "-GiB", "64"]);
        let keys = laptop.keys();
        assert!(!keys.contains(&"ec2-create-volume".to_string()), "{keys:?}");
        assert_eq!(
            laptop
                .calls()
                .iter()
                .filter(|c| **c == attach_call(VOL_D, "D"))
                .count(),
            1,
            "{keys:?}"
        );
    }
}

#[test]
fn an_add_whose_attach_failed_attaches_the_same_volume() {
    let laptop = Laptop::new();
    laptop.instance("running");
    laptop.changes_succeed();
    laptop.reads(&[&[Volume::available(VOL_D, "D", 64)]]);
    laptop.fail("ec2-attach-volume", "planted attach failure");
    failed_with(
        &laptop.disk(&["-Add", "D", "-GiB", "64"]),
        "agentspace: planted attach failure",
    );
    assert_eq!(
        laptop.calls(),
        [
            instance_call(INSTANCE),
            stack_call(),
            read_call(),
            attach_call(VOL_D, "D"),
        ]
    );
    laptop.forget();
    laptop.instance("running");
    laptop.changes_succeed();
    laptop.reads(&[
        &[Volume::available(VOL_D, "D", 64)],
        &[Volume::attached(VOL_D, "D", 64)],
    ]);
    laptop.disk(&["-Add", "D", "-GiB", "64"]);
    assert_eq!(
        laptop.calls(),
        [
            instance_call(INSTANCE),
            stack_call(),
            read_call(),
            attach_call(VOL_D, "D"),
            read_call(),
        ]
    );
}

#[test]
fn an_add_stopped_after_the_attach_makes_and_attaches_nothing_again() {
    for attaching in [true, false] {
        let laptop = Laptop::new();
        laptop.instance("running");
        laptop.changes_succeed();
        let now = [Volume::attaching(VOL_D, "D", 64)];
        let done = [Volume::attached(VOL_D, "D", 64)];
        if attaching {
            laptop.reads(&[&now, &now, &done]);
        } else {
            laptop.reads(&[&done]);
        }
        laptop.disk(&["-Add", "D", "-GiB", "64"]);
        let keys = laptop.keys();
        assert!(
            !keys
                .iter()
                .any(|k| k.ends_with("create-volume") || k.ends_with("attach-volume")),
            "{keys:?}"
        );
        assert_eq!(
            keys[..3],
            [
                "ec2-describe-instances",
                "cloudformation-describe-stacks",
                "ec2-describe-volumes"
            ]
        );
    }
}

#[test]
fn an_add_waits_for_a_disk_that_is_detaching() {
    let laptop = Laptop::new();
    laptop.instance("running");
    laptop.changes_succeed();
    let going = [Volume::detaching(VOL_D, "D", 64)];
    let free = [Volume::available(VOL_D, "D", 64)];
    let done = [Volume::attached(VOL_D, "D", 64)];
    laptop.reads(&[&going, &going, &free, &done]);
    let run = laptop.disk(&["-Add", "D", "-GiB", "64"]);
    let attach = attach_call(VOL_D, "D");
    let calls = laptop.calls();
    let position = calls.iter().position(|c| *c == attach);
    // Refused at once, or attached once the volume was read as available; never attached sooner.
    match position {
        Some(at) => assert!(
            at >= 5,
            "attached before the volume was free: {:?}",
            laptop.keys()
        ),
        None => assert_eq!(run.code, Some(1), "{}", run.err()),
    }
}

#[test]
fn an_add_raises_a_disk_that_is_there_by_one_change_of_its_size_alone() {
    let modifications = aws(
        "ec2",
        "describe-volumes-modifications",
        &["--filters", &format!("Name=volume-id,Values={VOL_D}")],
    );
    let laptop = Laptop::new();
    laptop.instance("running");
    laptop.changes_succeed();
    laptop.ok(
        "ec2-describe-volumes-modifications",
        "{\"VolumesModifications\":[]}\n",
    );
    laptop.reads(&[&[Volume::attached(VOL_D, "D", 100)]]);
    let run = laptop.disk(&["-Add", "D", "-GiB", "200"]);
    assert_eq!(
        laptop.calls(),
        [
            instance_call(INSTANCE),
            stack_call(),
            read_call(),
            modifications,
            modify_call(VOL_D, 200),
        ]
    );
    let line = "Raising disk D: of 'xpired.windows-amd64' from 100 to 200 GiB...".to_string();
    assert!(lines(&run).contains(&line), "{}", run.err());
    // One that is larger is left, and its host's step is asked for.
    let laptop = Laptop::new();
    laptop.instance("running");
    laptop.reads(&[&[Volume::attached(VOL_D, "D", 300)]]);
    let run = laptop.disk(&["-Add", "D", "-GiB", "200"]);
    assert_eq!(
        laptop.calls(),
        [instance_call(INSTANCE), stack_call(), read_call()]
    );
    assert_eq!(
        lines(&run)[0],
        "Disk D: of 'xpired.windows-amd64' already has 300 GiB, at least what was asked, so it was left as it is."
    );
}

#[test]
fn an_add_refuses_a_disk_it_cannot_go_on_with() {
    let elsewhere = Volume {
        zone: OTHER_ZONE,
        ..Volume::available(VOL_D, "D", 64)
    };
    let broken = Volume::available(VOL_D, "D", 64).state("error");
    let taken = Volume {
        state: "in-use",
        attachment: Some((OTHER_INSTANCE, "attached")),
        ..Volume::available(VOL_D, "D", 64)
    };
    for (volume, says) in [(elsewhere, "attach"), (broken, "-Remove"), (taken, "D:")] {
        let laptop = Laptop::new();
        laptop.instance("running");
        laptop.changes_succeed();
        laptop.reads(&[&[volume]]);
        failed_naming(&laptop.disk(&["-Add", "D", "-GiB", "64"]), &[says]);
        assert_eq!(
            laptop.calls(),
            [instance_call(INSTANCE), stack_call(), read_call()],
            "{says}"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// -Grow, to the step that signs for the host
// ---------------------------------------------------------------------------------------------

#[test]
fn a_grow_adds_to_the_disks_size_in_one_change() {
    let laptop = Laptop::new();
    laptop.instance("running");
    laptop.changes_succeed();
    laptop.reads(&[&[
        Volume::attached(VOL_E, "E", 64),
        Volume::attached(VOL_D, "D", 100),
    ]]);
    let run = laptop.disk(&["-Grow", "d", "-GiB", "50"]);
    assert_eq!(
        laptop.calls(),
        [
            instance_call(INSTANCE),
            stack_call(),
            read_call(),
            modify_call(VOL_D, 150),
        ]
    );
    assert!(
        lines(&run).contains(&"Growing disk D: from 100 to 150 GiB...".to_string()),
        "{}",
        run.err()
    );
}

#[test]
fn a_grow_refuses_a_disk_that_is_not_there_not_attached_or_would_be_too_large() {
    let laptop = Laptop::new();
    laptop.instance("running");
    laptop.changes_succeed();
    laptop.reads(&[&[Volume::attached(VOL_E, "E", 64)]]);
    failed_with(
        &laptop.disk(&["-Grow", "D", "-GiB", "50"]),
        "agentspace: Host 'xpired.windows-amd64' has no disk D:; disk -Add D makes one.",
    );
    assert_eq!(
        laptop.calls(),
        [instance_call(INSTANCE), stack_call(), read_call()]
    );

    let laptop = Laptop::new();
    laptop.instance("running");
    laptop.changes_succeed();
    laptop.reads(&[&[Volume::available(VOL_D, "D", 100)]]);
    failed_naming(
        &laptop.disk(&["-Grow", "D", "-GiB", "50"]),
        &["-Add", "100"],
    );
    assert_eq!(
        laptop.calls(),
        [instance_call(INSTANCE), stack_call(), read_call()]
    );

    let laptop = Laptop::new();
    laptop.instance("running");
    laptop.changes_succeed();
    laptop.reads(&[&[Volume::attached(VOL_D, "D", 16000)]]);
    failed_naming(&laptop.disk(&["-Grow", "D", "-GiB", "385"]), &["16384"]);
    assert_eq!(
        laptop.calls(),
        [instance_call(INSTANCE), stack_call(), read_call()]
    );
}

#[test]
fn a_volume_change_aws_refuses_fails_the_grow_with_its_text() {
    let laptop = Laptop::new();
    laptop.instance("running");
    laptop.reads(&[&[Volume::attached(VOL_D, "D", 100)]]);
    laptop.fail("ec2-modify-volume", "planted modify failure");
    failed_with(
        &laptop.disk(&["-Grow", "D", "-GiB", "50"]),
        "agentspace: planted modify failure",
    );
    assert_eq!(
        laptop.calls(),
        [
            instance_call(INSTANCE),
            stack_call(),
            read_call(),
            modify_call(VOL_D, 150),
        ]
    );
}

// ---------------------------------------------------------------------------------------------
// -Remove
// ---------------------------------------------------------------------------------------------

const REMOVE_D: [&str; 4] = ["-Remove", "D", "-Confirm", "xpired.windows-amd64:D"];
const GONE: &str = "Disk D: of 'xpired.windows-amd64' is gone.";
const NOTHING: &str = "Host 'xpired.windows-amd64' has no disk D:; there is nothing to remove.";

/// The calls after the first hold one delete, last, and every other one is a read.
fn reads_then_delete(calls: &[Vec<String>], after: usize) {
    assert_eq!(calls.last(), Some(&delete_call(VOL_D)), "{calls:?}");
    for call in &calls[after..calls.len() - 1] {
        assert_eq!(*call, read_call(), "{calls:?}");
    }
}

#[test]
fn a_remove_of_a_disk_that_is_not_there_says_so_and_changes_nothing() {
    for list in [
        Vec::new(),
        vec![Volume::available(VOL_D, "D", 64).state("deleting")],
        vec![Volume::available(VOL_E, "E", 64)],
    ] {
        let laptop = Laptop::new();
        laptop.changes_succeed();
        laptop.reads(&[&list]);
        let run = laptop.disk(&REMOVE_D);
        assert_eq!(run.code, Some(0), "{}", run.err());
        assert_eq!(run.out(), "");
        assert_eq!(lines(&run), [NOTHING]);
        assert_eq!(laptop.calls(), [read_call()]);
    }
}

#[test]
fn a_disk_on_a_stopped_host_is_detached_read_as_available_and_then_deleted() {
    let laptop = Laptop::new();
    laptop.instance("stopped");
    laptop.changes_succeed();
    laptop.reads(&[
        &[Volume::attached(VOL_D, "D", 64)],
        &[Volume::detaching(VOL_D, "D", 64)],
        &[Volume::available(VOL_D, "D", 64)],
    ]);
    let run = laptop.disk(&REMOVE_D);
    assert_eq!(run.code, Some(0), "{}", run.err());
    assert_eq!(
        laptop.calls(),
        [
            read_call(),
            instance_call(INSTANCE),
            stack_call(),
            detach_call(VOL_D),
            read_call(),
            read_call(),
            delete_call(VOL_D),
        ]
    );
    let said = lines(&run);
    assert!(
        said.contains(&"Removing disk D: and everything on it...".to_string()),
        "{said:?}"
    );
    assert_eq!(said.last().map(String::as_str), Some(GONE));
}

#[test]
fn the_instance_asked_about_is_the_one_the_disk_is_attached_to() {
    let laptop = Laptop::new();
    laptop.ok(
        "ec2-describe-instances",
        &instance(OTHER_INSTANCE, "stopped"),
    );
    laptop.changes_succeed();
    let elsewhere = Volume {
        state: "in-use",
        attachment: Some((OTHER_INSTANCE, "attached")),
        ..Volume::available(VOL_D, "D", 64)
    };
    laptop.reads(&[&[elsewhere], &[Volume::available(VOL_D, "D", 64)]]);
    let run = laptop.disk(&REMOVE_D);
    assert_eq!(run.code, Some(0), "{}", run.err());
    let calls = laptop.calls();
    assert_eq!(
        calls[..4],
        [
            read_call(),
            instance_call(OTHER_INSTANCE),
            stack_call(),
            detach_call(VOL_D)
        ]
    );
    reads_then_delete(&calls, 4);
}

#[test]
fn a_disk_another_running_instance_has_is_not_removed() {
    let laptop = Laptop::new();
    laptop.ok(
        "ec2-describe-instances",
        &instance(OTHER_INSTANCE, "running"),
    );
    laptop.changes_succeed();
    let elsewhere = Volume {
        state: "in-use",
        attachment: Some((OTHER_INSTANCE, "attached")),
        ..Volume::available(VOL_D, "D", 64)
    };
    laptop.reads(&[&[elsewhere]]);
    failed_with(
        &laptop.disk(&REMOVE_D),
        "agentspace: Disk D: of 'xpired.windows-amd64' is attached to another instance, which is running, so it was not removed; detach it from that one first.",
    );
    assert_eq!(laptop.calls(), [read_call(), instance_call(OTHER_INSTANCE)]);
}

#[test]
fn a_disk_that_is_not_attached_is_deleted_with_no_detach_and_no_instance_read() {
    let laptop = Laptop::new();
    laptop.changes_succeed();
    laptop.reads(&[&[Volume::available(VOL_D, "D", 64)]]);
    let run = laptop.disk(&REMOVE_D);
    assert_eq!(run.code, Some(0), "{}", run.err());
    let calls = laptop.calls();
    assert_eq!(calls[..2], [read_call(), stack_call()]);
    reads_then_delete(&calls, 2);
    assert_eq!(lines(&run).last().map(String::as_str), Some(GONE));
}

#[test]
fn a_remove_on_a_running_host_that_cannot_sign_detaches_and_deletes_nothing() {
    // With no certificate authority in the home the host cannot be reached, so its disk is not
    // let go of.
    let laptop = Laptop::new();
    laptop.instance("running");
    laptop.changes_succeed();
    laptop.reads(&[&[Volume::attached(VOL_D, "D", 64)]]);
    let run = laptop.disk(&REMOVE_D);
    assert_eq!(run.code, Some(1), "{}", run.err());
    assert_eq!(
        laptop.calls(),
        [read_call(), instance_call(INSTANCE), stack_call()]
    );
}

#[test]
fn a_remove_stopped_after_each_step_goes_on_with_the_same_command() {
    // The detach fails: nothing is deleted.
    let laptop = Laptop::new();
    laptop.instance("stopped");
    laptop.changes_succeed();
    laptop.reads(&[&[Volume::attached(VOL_D, "D", 64)]]);
    laptop.fail("ec2-detach-volume", "planted detach failure");
    failed_with(
        &laptop.disk(&REMOVE_D),
        "agentspace: planted detach failure",
    );
    assert_eq!(
        laptop.calls(),
        [
            read_call(),
            instance_call(INSTANCE),
            stack_call(),
            detach_call(VOL_D)
        ]
    );

    // Run again, the detach is asked and the wait's read fails: nothing is deleted.
    laptop.forget();
    laptop.instance("stopped");
    laptop.changes_succeed();
    laptop.nth(
        "ec2-describe-volumes",
        1,
        &volumes(&[Volume::attached(VOL_D, "D", 64)]),
    );
    laptop.fail_nth("ec2-describe-volumes", 2, "planted read failure");
    failed_with(&laptop.disk(&REMOVE_D), "agentspace: planted read failure");
    assert_eq!(
        laptop.calls(),
        [
            read_call(),
            instance_call(INSTANCE),
            stack_call(),
            detach_call(VOL_D),
            read_call(),
        ]
    );

    // Run again while it is detaching: no second detach.
    laptop.forget();
    laptop.instance("stopped");
    laptop.changes_succeed();
    laptop.reads(&[
        &[Volume::detaching(VOL_D, "D", 64)],
        &[Volume::detaching(VOL_D, "D", 64)],
        &[Volume::available(VOL_D, "D", 64)],
    ]);
    laptop.fail("ec2-delete-volume", "planted delete failure");
    failed_with(
        &laptop.disk(&REMOVE_D),
        "agentspace: planted delete failure",
    );
    let calls = laptop.calls();
    assert!(!calls.contains(&detach_call(VOL_D)), "{:?}", laptop.keys());
    assert_eq!(calls.last(), Some(&delete_call(VOL_D)));

    // Run again with the volume detached: the delete alone is left.
    laptop.forget();
    laptop.changes_succeed();
    laptop.reads(&[&[Volume::available(VOL_D, "D", 64)]]);
    let run = laptop.disk(&REMOVE_D);
    assert_eq!(run.code, Some(0), "{}", run.err());
    let calls = laptop.calls();
    assert_eq!(calls[..2], [read_call(), stack_call()]);
    reads_then_delete(&calls, 2);

    // Run once more, with the disk gone.
    laptop.forget();
    laptop.reads(&[&[]]);
    let run = laptop.disk(&REMOVE_D);
    assert_eq!(run.code, Some(0), "{}", run.err());
    assert_eq!(lines(&run), [NOTHING]);
}

#[test]
fn a_detach_never_read_as_finished_is_not_followed_by_a_delete() {
    #[path = "common/mod.rs"]
    mod common;
    use std::cell::Cell;
    use std::time::{Duration, SystemTime};

    use agentspace_operator::{
        Clock, Env, Parsed, Parts, SystemReach, context_from, dispatch, parse,
    };
    use agentspace_operator_api::{Aws, AwsError, Call};

    // Only sleep advances the clock. A missing deadline fails at the first extra sleep.
    #[derive(Default)]
    struct Detaching {
        elapsed: Cell<Duration>,
        detached_once: Cell<bool>,
        polls: Cell<u32>,
    }
    impl Clock for Detaching {
        fn now(&self) -> Duration {
            self.elapsed.get()
        }
        fn utc_now(&self) -> SystemTime {
            SystemTime::UNIX_EPOCH + self.now()
        }
        fn sleep(&self, pause: Duration) {
            assert_eq!(pause, Duration::from_secs(5));
            self.elapsed.set(self.now() + pause);
            assert!(self.now() <= Duration::from_secs(300));
        }
    }
    impl Aws for Detaching {
        fn call(&self, call: &Call) -> Result<serde_json::Value, AwsError> {
            let answer = match (call.service, call.operation) {
                ("ec2", "describe-instances") => instance(INSTANCE, "stopped"),
                ("cloudformation", "describe-stacks") => stack("CREATE_COMPLETE"),
                ("ec2", "describe-snapshots") => return Ok(serde_json::json!({"Snapshots": []})),
                ("ec2", "describe-volumes") if !self.detached_once.get() => {
                    volumes(&[Volume::attached(VOL_D, "D", 64)])
                }
                ("ec2", "detach-volume") => {
                    assert!(call.args == ["--volume-id", VOL_D]);
                    assert!(
                        !self.detached_once.replace(true),
                        "A second detach was asked"
                    );
                    return Ok(serde_json::Value::Null);
                }
                ("ec2", "describe-volumes") => {
                    assert_eq!(self.now(), Duration::from_secs(5) * self.polls.get());
                    self.polls.set(self.polls.get() + 1);
                    volumes(&[Volume::detaching(VOL_D, "D", 64)])
                }
                ("ec2", "delete-volume") => panic!("A delete was asked"),
                _ => panic!("Unexpected AWS call"),
            };
            Ok(serde_json::from_str(&answer).unwrap())
        }
    }

    assert_eq!(agentspace_sync::disks::DEADLINE, Duration::from_secs(300));
    let laptop = Laptop::new();
    let command = laptop.home.command(&line(&REMOVE_D));
    let lookup = |name: &str| {
        command
            .get_envs()
            .find(|(key, _)| *key == name)
            .and_then(|(_, value)| value.map(ToOwned::to_owned))
    };
    let args: Vec<_> = command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let Parsed::Run(request) = parse(&args) else {
        panic!("Expected a disk command");
    };
    let ctx = context_from(&lookup).unwrap();
    let env = Env::snapshot(&lookup);
    let (say, stderr) = common::person(request.quiet);
    let disk = Detaching::default();
    let parts = Parts {
        ctx: &ctx,
        ca_env: &env.ca_env(),
        say: &say,
        report: &say,
        aws: &disk,
        remote: &agentspace_run::Runner::with_lookup(ctx.clone(), env.lookup()),
        clock: &disk,
        reach: &SystemReach::new(env),
    };
    let failure = dispatch(&request, &parts).expect_err("An unfinished detach must fail");
    say.failure(&failure);
    assert!(disk.detached_once.get(), "No detach was asked");
    assert_eq!(disk.now(), Duration::from_secs(300));
    assert_eq!(disk.polls.get(), 61);
    let printed = stderr.text();
    assert!(!printed.contains(GONE));
    assert!(printed.lines().last() == Some(failure.message.as_str()));
    assert!(
        failure
            .message
            .starts_with("agentspace: Waited 5 minutes for disk D:")
    );
    assert!(failure.message.contains("to be detached"));
}

// ---------------------------------------------------------------------------------------------
// retire
// ---------------------------------------------------------------------------------------------

const RETIRE: [&str; 7] = [
    "retire",
    "-Host",
    "xpired",
    "-Platform",
    "windows/amd64",
    "-Confirm",
    "xpired.windows-amd64",
];
const NO_STACK: &str = "An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id agentspace-windows-amd64-host-xpired does not exist";
const PENDING_LEASE: &str = r#"{"id":"5eedc0de-0000-4000-8000-000000000001","project":"xpired","state":"pending","platform":"windows/amd64","profile":"agent-windows","size":"m","ttl_seconds":3600,"created_at":"2026-12-25T00:00:00Z","driver":"ec2"}"#;
const REMOVE_FIRST: &str = "Remove it first with 'agentspace-operator disk -Host xpired -Platform windows/amd64 -Remove D -Confirm xpired.windows-amd64:D'.";

fn stack_call() -> Vec<String> {
    aws(
        "cloudformation",
        "describe-stacks",
        &["--stack-name", STACK],
    )
}

#[test]
fn retire_refuses_a_host_with_a_disk_and_names_it_after_one_read() {
    for (list, has) in [
        (
            vec![Volume::available(VOL_D, "D", 200)],
            "disk D: (200 GiB)",
        ),
        (
            vec![
                Volume::attached(VOL_E, "E", 64),
                Volume::available(VOL_D, "D", 200),
            ],
            "disks D: (200 GiB) and E: (64 GiB)",
        ),
    ] {
        let laptop = Laptop::new();
        laptop.reads(&[&list]);
        laptop.fail("cloudformation-describe-stacks", NO_STACK);
        let before = laptop.hosts();
        let run = laptop.run(&RETIRE);
        failed_with(
            &run,
            &format!(
                "agentspace: Host 'xpired.windows-amd64' still has {has}, so it is not retired. {REMOVE_FIRST}"
            ),
        );
        assert_eq!(laptop.calls(), [read_call()]);
        assert_eq!(laptop.hosts(), before, "the registry changed");
    }
}

#[test]
fn retire_refuses_when_the_disks_cannot_be_read() {
    let laptop = Laptop::new();
    laptop.fail("ec2-describe-volumes", "planted read failure");
    laptop.fail("cloudformation-describe-stacks", NO_STACK);
    let before = laptop.hosts();
    failed_with(&laptop.run(&RETIRE), "agentspace: planted read failure");
    assert_eq!(laptop.calls(), [read_call()]);
    assert_eq!(laptop.hosts(), before, "the registry changed");
}

#[test]
fn retire_goes_on_when_the_host_has_no_disk_left() {
    let laptop = Laptop::new();
    laptop.reads(&[&[Volume::available(VOL_D, "D", 200).state("deleting")], &[]]);
    laptop.ok("ec2-describe-snapshots", r#"{"Snapshots":[]}"#);
    laptop.fail("cloudformation-describe-stacks", NO_STACK);
    let run = laptop.run(&RETIRE);
    assert_eq!(run.code, Some(0), "{}", run.err());
    assert_eq!(
        laptop.calls(),
        [
            read_call(),
            aws(
                "ec2",
                "describe-snapshots",
                &[
                    "--owner-ids",
                    "self",
                    "--filters",
                    "Name=tag:agentspace-project,Values=xpired",
                    "Name=tag-key,Values=agentspace-kept"
                ]
            ),
            stack_call(),
            aws(
                "ec2",
                "describe-volumes",
                &[
                    "--filters",
                    "Name=tag:agentspace-boot,Values=xpired.windows-amd64"
                ]
            ),
            aws(
                "ec2",
                "describe-snapshots",
                &[
                    "--owner-ids",
                    "self",
                    "--filters",
                    "Name=tag:agentspace-boot,Values=xpired.windows-amd64"
                ]
            )
        ]
    );
}

#[test]
fn retire_checks_the_leases_before_it_reads_a_disk() {
    let laptop = Laptop::new();
    laptop.write_leases(&[PENDING_LEASE.to_string()]);
    laptop.reads(&[&[Volume::available(VOL_D, "D", 200)]]);
    failed_with(
        &laptop.run(&RETIRE),
        "agentspace: Project 'xpired' has a live lease on windows/amd64, so its host 'xpired.windows-amd64' is not retired.",
    );
    assert!(laptop.calls().is_empty(), "{:?}", laptop.keys());
}

// ---------------------------------------------------------------------------------------------
// The Linux hosts (D209 X3 to X15; E1.15-T02-S09, #0567)
// ---------------------------------------------------------------------------------------------

/// A Linux host of the project: its platform, its name and its stack.
#[derive(Clone, Copy)]
struct Nix {
    platform: &'static str,
    host: &'static str,
    stack: &'static str,
}

const ARM: Nix = Nix {
    platform: "linux/arm64",
    host: "xpired",
    stack: "agentspace-host-xpired",
};
const AMD: Nix = Nix {
    platform: "linux/amd64",
    host: "xpired.linux-amd64",
    stack: "agentspace-linux-amd64-host-xpired",
};

fn linux_device(letter: &str) -> &'static str {
    match letter {
        "D" => "/dev/sdf",
        "E" => "/dev/sdg",
        "F" => "/dev/sdh",
        "G" => "/dev/sdi",
        _ => panic!("a disk's letter"),
    }
}

impl Nix {
    fn record(self) -> String {
        let platform = if self.platform == "linux/arm64" {
            String::new()
        } else {
            format!(",\"platform\":\"{}\"", self.platform)
        };
        format!(
            "{{\"project\":\"{PROJECT}\"{platform},\"stack\":\"{}\",\"state\":\"ready\",\"instance_id\":\"{INSTANCE}\"}}",
            self.stack
        )
    }

    /// An answer to `ec2 describe-volumes` whose volumes are this host's disks.
    fn volumes(self, list: &[Volume]) -> String {
        let mut text = volumes(list)
            .replace("windows/amd64", self.platform)
            .replace(HOST, self.host);
        for letter in ["D", "E", "F", "G"] {
            text = text.replace(
                &format!("\"Device\":\"{}\"", device(letter)),
                &format!("\"Device\":\"{}\"", linux_device(letter)),
            );
        }
        text
    }

    /// The host in a throwaway home, its instance in `state` and its disks `list`.
    fn laptop(self, state: &str, list: &[Volume]) -> Laptop {
        let laptop = Laptop::with_hosts(&[self.record()]);
        laptop.instance(state);
        laptop.changes_succeed();
        self.reads(&laptop, &[list]);
        laptop
    }

    fn reads(self, laptop: &Laptop, answers: &[&[Volume]]) {
        let (last, first) = answers.split_last().expect("an answer");
        for (i, list) in first.iter().enumerate() {
            laptop.nth("ec2-describe-volumes", i as u32 + 1, &self.volumes(list));
        }
        laptop.ok("ec2-describe-volumes", &self.volumes(last));
    }

    fn read_call(self) -> Vec<String> {
        let platform = format!("Name=tag:agentspace-platform,Values={}", self.platform);
        aws(
            "ec2",
            "describe-volumes",
            &[
                "--filters",
                "Name=tag:agentspace-project,Values=xpired",
                &platform,
            ],
        )
    }

    #[cfg(windows)]
    fn create_call(self, letter: &str, size: u32) -> Vec<String> {
        create_call(letter, size)
            .into_iter()
            .map(|a| {
                a.replace("windows/amd64", self.platform)
                    .replace(HOST, self.host)
            })
            .collect()
    }

    /// The first device that is free, whatever the disk is called.
    fn attach_call(self, volume: &str) -> Vec<String> {
        aws(
            "ec2",
            "attach-volume",
            &[
                "--volume-id",
                volume,
                "--instance-id",
                INSTANCE,
                "--device",
                "/dev/sdf",
            ],
        )
    }

    /// `disk -Host xpired -Platform <this>` and `rest`.
    fn disk(self, laptop: &Laptop, rest: &[&str]) -> Run {
        let mut args = vec!["disk", "-Host", PROJECT, "-Platform", self.platform];
        args.extend(rest);
        laptop.run(&args)
    }

    /// The host's own `disk` line, as a message gives it.
    fn line(self) -> String {
        format!(
            "agentspace-operator disk -Host xpired -Platform {}",
            self.platform
        )
    }

    fn confirm(self) -> String {
        format!("{}:D", self.host)
    }

    fn remove(self, laptop: &Laptop, discard: bool) -> Run {
        let confirm = self.confirm();
        let mut rest = vec!["-Remove", "D", "-Confirm", confirm.as_str()];
        if discard {
            rest.push("-DiscardWork");
        }
        self.disk(laptop, &rest)
    }
}

/// No call that changes a volume was made.
fn no_volume_change(laptop: &Laptop) {
    let keys = laptop.keys();
    assert!(
        !keys.iter().any(|k| {
            k.starts_with("ec2-")
                && !k.starts_with("ec2-describe")
                && !k.ends_with("start-instances")
        }),
        "a change was asked: {keys:?}"
    );
}

// Plants: G-PLATFORM-TAG.
#[test]
fn a_linux_platform_is_taken_and_reaches_the_host() {
    for nix in [ARM, AMD] {
        let laptop = nix.laptop("stopped", &[]);
        let run = nix.disk(&laptop, &[]);
        assert_eq!(run.code, Some(0), "{}", run.err());
        assert_eq!(lines(&run), ["Disks     none"]);
        assert_eq!(laptop.calls(), [nix.read_call()]);
    }
}

// Plants: G-LINUX-MAX-16384.
#[test]
fn a_linux_disk_is_32_to_512_gib_and_grows_by_1_to_512() {
    for nix in [ARM, AMD] {
        for n in ["31", "513", "16384"] {
            cli::assert_failure(
                &[
                    "disk",
                    "-Host",
                    "xpired",
                    "-Platform",
                    nix.platform,
                    "-Add",
                    "D",
                    "-GiB",
                    n,
                ],
                &format!(
                    "agentspace: -GiB MUST be from 32 to 512 for disk -Add, not '{n}'; both limits are agentspace's own."
                ),
            );
        }
        for n in ["0", "513"] {
            cli::assert_failure(
                &[
                    "disk",
                    "-Host",
                    "xpired",
                    "-Platform",
                    nix.platform,
                    "-Grow",
                    "D",
                    "-GiB",
                    n,
                ],
                &format!("agentspace: -GiB MUST be from 1 to 512 for disk -Grow, not '{n}'."),
            );
        }
        // The bounds themselves pass the command line: each reaches the host, which is stopped.
        for rest in [
            ["-Add", "D", "-GiB", "32"],
            ["-Add", "D", "-GiB", "512"],
            ["-Grow", "D", "-GiB", "1"],
            ["-Grow", "D", "-GiB", "512"],
        ] {
            let laptop = nix.laptop("stopped", &[]);
            failed_with(
                &nix.disk(&laptop, &rest),
                &format!(
                    "agentspace: Host '{}' is not running, so no disk was changed; take a lease first, then run this again.",
                    nix.host
                ),
            );
            assert_eq!(laptop.calls(), [instance_call(INSTANCE)]);
        }
    }
}

#[test]
fn discard_work_is_disks_removes_alone_and_not_windows() {
    for command in ["status", "grow", "retire"] {
        cli::assert_failure(
            &[command, "-Host", "x", "-DiscardWork"],
            &format!("agentspace: -DiscardWork does not apply to {command}."),
        );
    }
    for platform in ["linux/arm64", "linux/amd64", "windows/amd64"] {
        for rest in [
            &[][..],
            &["-Add", "D", "-GiB", "64"],
            &["-Grow", "D", "-GiB", "1"],
        ] {
            let mut args = vec![
                "disk",
                "-Host",
                "xpired",
                "-Platform",
                platform,
                "-DiscardWork",
            ];
            args.extend(rest);
            cli::assert_failure(
                &args,
                "agentspace: -DiscardWork applies to disk's -Remove alone.",
            );
        }
    }
    cli::assert_failure(
        &line(&[
            "-Remove",
            "D",
            "-Confirm",
            "xpired.windows-amd64:D",
            "-DiscardWork",
        ]),
        "agentspace: -DiscardWork is not for a windows/amd64 host, whose disks are removed with no look for work.",
    );
}

const REPO: &str = "agentspace-git-repo";

/// D219 N4: a letter makes no new disk on Linux, and attaches one that is there.
#[test]
fn a_letter_makes_no_new_linux_disk_and_attaches_the_one_that_is_there() {
    for nix in [ARM, AMD] {
        for (letter, given) in [("D", "D"), ("E", "e"), ("F", "F"), ("G", "g")] {
            let laptop = nix.laptop("running", &[]);
            failed_with(
                &nix.disk(&laptop, &["-Add", given, "-GiB", "100"]),
                &format!(
                    "agentspace: Host '{}' has no disk {letter}:, and a new disk of a Linux host MUST have a name, not a letter. Say what is on the disk, such as agentspace-git-repo, or which ticket it is for, such as 9876-scratch-storage.",
                    nix.host
                ),
            );
            assert_eq!(
                laptop.calls(),
                [instance_call(INSTANCE), nix.stack_call(), nix.read_call()]
            );

            let laptop = nix.laptop("running", &[]);
            nix.reads(
                &laptop,
                &[
                    &[Volume::available(VOL_D, letter, 100)],
                    &[Volume::attached(VOL_D, letter, 100)],
                ],
            );
            // The host's own step signs for the host, which fails here where no CA can be made.
            nix.disk(&laptop, &["-Add", given, "-GiB", "100"]);
            assert_eq!(
                laptop.calls(),
                [
                    instance_call(INSTANCE),
                    nix.stack_call(),
                    nix.read_call(),
                    nix.attach_call(VOL_D),
                    nix.read_call(),
                ]
            );
        }
    }
}

/// The host is asked whether it can take the disk before AWS is asked for anything, so a host nobody
/// can sign for gets none.
#[test]
fn a_named_linux_disk_is_not_made_when_its_host_cannot_be_asked() {
    for nix in [ARM, AMD] {
        for list in [vec![], vec![Volume::available(VOL_D, REPO, 64)]] {
            let laptop = nix.laptop("running", &list);
            let run = nix.disk(&laptop, &["-Add", REPO, "-GiB", "100"]);
            assert_eq!(run.code, Some(1), "{}", run.err());
            assert_eq!(
                laptop.calls(),
                [instance_call(INSTANCE), nix.stack_call(), nix.read_call()]
            );
        }
    }
}

#[test]
fn a_named_linux_disk_is_listed_and_removed_by_its_name() {
    let laptop = ARM.laptop(
        "stopped",
        &[
            Volume::available(VOL_E, REPO, 64),
            Volume::available(VOL_D, "D", 32),
        ],
    );
    assert_eq!(
        lines(&ARM.disk(&laptop, &[])),
        [
            format!(
                "D:                  32 GiB gp3, 16000 IOPS, 1000 MiB/s ({VOL_D}), not attached"
            ),
            format!(
                "agentspace-git-repo 64 GiB gp3, 16000 IOPS, 1000 MiB/s ({VOL_E}), not attached"
            ),
        ]
    );
    let run = ARM.disk(
        &laptop,
        &[
            "-Remove",
            REPO,
            "-Confirm",
            "xpired:agentspace-git-repo",
            "-DiscardWork",
        ],
    );
    assert_eq!(run.code, Some(0), "{}", run.err());
    assert_eq!(laptop.calls().last(), Some(&delete_call(VOL_E)));
    assert_eq!(
        lines(&run).last().map(String::as_str),
        Some("Disk agentspace-git-repo of 'xpired' is gone.")
    );
}

/// D219 N5: the volume is marked before its host is asked, and is called what it was until the host has
/// answered. A host nobody can sign for is asked nothing.
#[test]
fn a_rename_whose_host_cannot_be_asked_leaves_a_mark_and_nothing_else() {
    for nix in [ARM, AMD] {
        let laptop = nix.laptop("running", &[Volume::attached(VOL_D, "D", 64)]);
        let run = nix.disk(&laptop, &["-Rename", "d", "-Name", REPO]);
        assert_eq!(run.code, Some(1), "{}", run.err());
        assert_eq!(
            lines(&run).first().map(String::as_str),
            Some("Renaming disk D: to agentspace-git-repo on the host...")
        );
        assert_eq!(
            laptop.calls(),
            [
                instance_call(INSTANCE),
                nix.stack_call(),
                nix.read_call(),
                tags_call(
                    "create-tags",
                    VOL_D,
                    &["Key=agentspace-new-name,Value=agentspace-git-repo"]
                ),
            ]
        );
    }
    cli::assert_failure(
        &line(&["-Rename", "D", "-Name", REPO]),
        "agentspace: -Rename is not for a windows/amd64 host, whose disks have letters.",
    );
}

// Plants: G-PLATFORM-TAG, G-LINUX-MAX-16384, G-GROW-TOTAL.
#[test]
fn a_linux_grow_past_512_is_refused_before_any_change() {
    let laptop = ARM.laptop("running", &[Volume::attached(VOL_D, "D", 500)]);
    failed_naming(&ARM.disk(&laptop, &["-Grow", "D", "-GiB", "13"]), &["512"]);
    no_volume_change(&laptop);

    let laptop = ARM.laptop("running", &[Volume::attached(VOL_D, "D", 500)]);
    ARM.disk(&laptop, &["-Grow", "D", "-GiB", "12"]);
    assert_eq!(
        laptop.calls(),
        [
            instance_call(INSTANCE),
            ARM.stack_call(),
            ARM.read_call(),
            modify_call(VOL_D, 512),
        ]
    );
}

// Plants: G-PLATFORM-IN-LINES, G-NO-DISCARD-IN-LINE.
#[test]
fn every_disk_line_a_linux_message_gives_names_the_hosts_platform() {
    for nix in [ARM, AMD] {
        let laptop = nix.laptop("running", &[Volume::available(VOL_D, "D", 100)]);
        failed_naming(
            &nix.disk(&laptop, &["-Grow", "D", "-GiB", "1"]),
            &[&format!("{} -Add D -GiB 100", nix.line())],
        );
        no_volume_change(&laptop);

        // A volume in the state error is removed with -DiscardWork, since nobody can look at it.
        let broken = [Volume::available(VOL_D, "D", 64).state("error")];
        let laptop = nix.laptop("running", &broken);
        failed_naming(
            &nix.disk(&laptop, &["-Add", "D", "-GiB", "64"]),
            &[&format!(
                "{} -Remove D -Confirm {} -DiscardWork",
                nix.line(),
                nix.confirm()
            )],
        );
        no_volume_change(&laptop);
    }
}

fn not_attached(nix: Nix, size: u32) -> String {
    format!(
        "agentspace: Disk D: of '{}' is not attached to it, so nobody can look for work on it and it was not removed. Take a lease and run '{} -Add D -GiB {size}', then remove it again; or give -DiscardWork to delete it with no look.",
        nix.host,
        nix.line()
    )
}

// Plants: G-PLATFORM-IN-LINES, G-NOT-ATTACHED-GOES-ON.
#[test]
fn a_linux_remove_is_refused_without_discard_work_when_the_disk_is_not_attached() {
    let detaching = [Volume::detaching(VOL_D, "D", 64)];
    let free = [Volume::available(VOL_D, "D", 64)];
    for nix in [ARM, AMD] {
        for list in [&free[..], &detaching] {
            let laptop = nix.laptop("running", list);
            failed_with(&nix.remove(&laptop, false), &not_attached(nix, 64));
            no_volume_change(&laptop);
        }
    }
    // Attached to another instance that is stopped is not attached to this host either.
    let elsewhere = Volume {
        state: "in-use",
        attachment: Some((OTHER_INSTANCE, "attached")),
        ..Volume::available(VOL_D, "D", 64)
    };
    let laptop = ARM.laptop("running", &[elsewhere]);
    laptop.ok(
        "ec2-describe-instances",
        &instance(OTHER_INSTANCE, "stopped"),
    );
    let run = ARM.remove(&laptop, false);
    assert_eq!(run.code, Some(1), "{}", run.err());
    assert_eq!(run.out(), "");
    no_volume_change(&laptop);
}

// Plants: G-PLATFORM-TAG, G-STOPPED-GOES-ON.
#[test]
fn a_linux_remove_is_refused_without_discard_work_when_the_host_is_not_running() {
    for nix in [ARM, AMD] {
        for state in ["stopped", "stopping"] {
            let laptop = nix.laptop(state, &[Volume::attached(VOL_D, "D", 64)]);
            failed_with(
                &nix.remove(&laptop, false),
                &format!(
                    "agentspace: Host '{}' is not running, so nobody can look for work on disk D: and it was not removed. Take a lease, then run this again; or give -DiscardWork to delete it with no look.",
                    nix.host
                ),
            );
            assert_eq!(
                laptop.calls(),
                [nix.read_call(), instance_call(INSTANCE)],
                "{state}"
            );
        }
    }
}

// Plants: G-OTHER-RUNNING, G-DISCARD-NO-STEP.
#[test]
fn a_linux_disk_another_running_instance_has_is_not_removed_with_or_without_discard_work() {
    for discard in [false, true] {
        let elsewhere = Volume {
            state: "in-use",
            attachment: Some((OTHER_INSTANCE, "attached")),
            ..Volume::available(VOL_D, "D", 64)
        };
        let laptop = ARM.laptop("running", &[elsewhere]);
        laptop.ok(
            "ec2-describe-instances",
            &instance(OTHER_INSTANCE, "running"),
        );
        failed_with(
            &ARM.remove(&laptop, discard),
            "agentspace: Disk D: of 'xpired' is attached to another instance, which is running, so it was not removed; detach it from that one first.",
        );
        no_volume_change(&laptop);
    }
}

// Plants: G-DISCARD-NO-STEP.
#[test]
fn a_linux_remove_on_a_running_host_that_cannot_sign_detaches_and_deletes_nothing() {
    // With no certificate authority in the home the host cannot be reached, so nobody can look.
    for discard in [false, true] {
        let laptop = ARM.laptop("running", &[Volume::attached(VOL_D, "D", 64)]);
        let run = ARM.remove(&laptop, discard);
        assert_eq!(run.code, Some(1), "{}", run.err());
        no_volume_change(&laptop);
    }
    // With -DiscardWork a running host is asked even for a disk it does not have attached, so that
    // the record there goes; here it cannot be asked, and nothing is deleted.
    let laptop = ARM.laptop("running", &[Volume::available(VOL_D, "D", 64)]);
    let run = ARM.remove(&laptop, true);
    assert_eq!(run.code, Some(1), "{}", run.err());
    assert!(
        laptop.calls().contains(&instance_call(INSTANCE)),
        "{:?}",
        laptop.keys()
    );
    no_volume_change(&laptop);
}

// Plants: G-PLATFORM-TAG, G-DISCARD-NO-STEP.
#[test]
fn a_linux_remove_with_discard_work_on_a_stopped_host_detaches_and_deletes() {
    for nix in [ARM, AMD] {
        let laptop = nix.laptop("stopped", &[]);
        nix.reads(
            &laptop,
            &[
                &[Volume::attached(VOL_D, "D", 64)],
                &[Volume::available(VOL_D, "D", 64)],
            ],
        );
        let run = nix.remove(&laptop, true);
        assert_eq!(run.code, Some(0), "{}", run.err());
        assert_eq!(
            laptop.calls(),
            [
                nix.read_call(),
                instance_call(INSTANCE),
                nix.stack_call(),
                detach_call(VOL_D),
                nix.read_call(),
                delete_call(VOL_D),
            ]
        );
        assert_eq!(
            lines(&run).last(),
            Some(&format!("Disk D: of '{}' is gone.", nix.host))
        );

        let laptop = nix.laptop("stopped", &[Volume::available(VOL_D, "D", 64)]);
        let run = nix.remove(&laptop, true);
        assert_eq!(run.code, Some(0), "{}", run.err());
        assert_eq!(laptop.calls().last(), Some(&delete_call(VOL_D)));
        assert!(!laptop.calls().contains(&detach_call(VOL_D)));
    }
}

const NO_INSTANCE: &str = "An error occurred (InvalidInstanceID.NotFound) when calling the DescribeInstances operation: The instance ID 'i-0abcdef1234567890' does not exist";

impl Nix {
    fn stack_call(self) -> Vec<String> {
        aws(
            "cloudformation",
            "describe-stacks",
            &["--stack-name", self.stack],
        )
    }

    fn no_stack(self) -> String {
        format!(
            "An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id {} does not exist",
            self.stack
        )
    }
}

// Plants: G-GONE-IS-A-FAILURE.
#[test]
fn a_linux_remove_with_discard_work_deletes_an_unattached_disk_whose_host_is_gone() {
    for nix in [ARM, AMD] {
        for terminated in [false, true] {
            let laptop = nix.laptop("terminated", &[Volume::available(VOL_D, "D", 64)]);
            if !terminated {
                laptop.fail("ec2-describe-instances", NO_INSTANCE);
            }
            laptop.fail("cloudformation-describe-stacks", &nix.no_stack());
            let run = nix.remove(&laptop, true);
            assert_eq!(run.code, Some(0), "{}", run.err());
            assert_eq!(
                laptop.calls(),
                [
                    nix.read_call(),
                    instance_call(INSTANCE),
                    // Whether it is there, and then whether it changes.
                    nix.stack_call(),
                    nix.stack_call(),
                    delete_call(VOL_D),
                ]
            );
        }
    }
}

// Plants: G-FAILED-READ-IS-GONE, G-NOTED-ID-IS-PROOF, G-ANY-DOES-NOT-EXIST.
#[test]
fn a_linux_remove_with_discard_work_is_refused_when_a_read_of_its_host_failed() {
    let failures = [
        "An error occurred (UnauthorizedOperation) when calling the operation: You are not authorized to perform this operation.",
        "An error occurred (ExpiredToken) when calling the operation: The security token included in the request is expired",
        "Your session has expired. Please reauthenticate using 'aws login'.",
        "Could not connect to the endpoint URL: \"https://ec2.us-east-2.amazonaws.com/\"",
        "The source_profile \"x\" referenced in the profile \"y\" does not exist.",
    ];
    for failure in failures {
        for of_the_stack in [false, true] {
            let laptop = ARM.laptop("stopped", &[Volume::available(VOL_D, "D", 64)]);
            if of_the_stack {
                laptop.fail("ec2-describe-instances", NO_INSTANCE);
                laptop.fail("cloudformation-describe-stacks", failure);
            } else {
                laptop.fail("ec2-describe-instances", failure);
                laptop.fail("cloudformation-describe-stacks", &ARM.no_stack());
            }
            let run = ARM.remove(&laptop, true);
            assert_eq!(run.code, Some(1), "{failure}: {}", run.err());
            assert_eq!(lines(&run).len(), 1, "{failure}: {}", run.err());
            no_volume_change(&laptop);
        }
    }
    // An answer with no state in it says nothing of the host either.
    let laptop = ARM.laptop("stopped", &[Volume::available(VOL_D, "D", 64)]);
    laptop.ok("ec2-describe-instances", "{\"Reservations\":[]}\n");
    laptop.fail("cloudformation-describe-stacks", &ARM.no_stack());
    failed_naming(&ARM.remove(&laptop, true), &["Unexpected answer"]);
    no_volume_change(&laptop);
}

fn retire_args(nix: Nix) -> Vec<&'static str> {
    let mut args = vec!["retire", "-Host", "xpired", "-Confirm", nix.host];
    if nix.platform != "linux/arm64" {
        args.extend(["-Platform", nix.platform]);
    }
    args
}

// Plants: G-RETIRE-NO-LINUX, G-PLATFORM-TAG, G-PLATFORM-IN-LINES.
#[test]
fn retire_refuses_a_linux_host_with_a_disk_and_names_it_after_one_read() {
    for nix in [ARM, AMD] {
        let laptop = nix.laptop("stopped", &[Volume::available(VOL_D, "D", 200)]);
        laptop.fail("cloudformation-describe-stacks", NO_STACK);
        let before = laptop.hosts();
        let run = laptop.run(&retire_args(nix));
        failed_naming(
            &run,
            &[
                &format!(
                    "Host '{}' still has disk D: (200 GiB), so it is not retired.",
                    nix.host
                ),
                &format!("{} -Remove D -Confirm {}", nix.line(), nix.confirm()),
            ],
        );
        assert_eq!(laptop.calls(), [nix.read_call()]);
        assert_eq!(laptop.hosts(), before, "the registry changed");
    }
}

// Plants: G-RETIRE-NO-LINUX, G-PLATFORM-TAG.
#[test]
fn retire_of_a_linux_host_whose_disks_cannot_be_read_is_refused() {
    for nix in [ARM, AMD] {
        let laptop = nix.laptop("stopped", &[]);
        laptop.fail("ec2-describe-volumes", "planted read failure");
        laptop.fail("cloudformation-describe-stacks", NO_STACK);
        let before = laptop.hosts();
        failed_with(
            &laptop.run(&retire_args(nix)),
            "agentspace: planted read failure",
        );
        assert_eq!(laptop.calls(), [nix.read_call()]);
        assert_eq!(laptop.hosts(), before, "the registry changed");
    }
}

// Plants: G-RETIRE-NO-LINUX, G-PLATFORM-TAG.
#[test]
fn retire_of_a_linux_host_with_no_disk_checks_boot_resources_after_the_stack() {
    for nix in [ARM, AMD] {
        let laptop = nix.laptop("stopped", &[]);
        laptop.ok("ec2-describe-snapshots", r#"{"Snapshots":[]}"#);
        laptop.fail("cloudformation-describe-stacks", &nix.no_stack());
        let run = laptop.run(&retire_args(nix));
        assert_eq!(run.code, Some(0), "{}", run.err());
        assert_eq!(
            laptop.keys(),
            [
                "ec2-describe-volumes",
                "ec2-describe-snapshots",
                "cloudformation-describe-stacks",
                "ec2-describe-volumes",
                "ec2-describe-snapshots"
            ]
        );
        assert_eq!(laptop.calls()[0], nix.read_call());
    }
}

// ---------------------------------------------------------------------------------------------
// The steps on the host itself, over ssh: Windows, where a certificate authority can be made
// ---------------------------------------------------------------------------------------------

#[cfg(windows)]
#[path = "common/rig.rs"]
mod rig;

#[cfg(windows)]
mod signed {
    use super::rig::Rig;
    use super::*;

    /// A signed rig with the project's Windows host, its instance `running`.
    fn signed_rig() -> Option<Rig> {
        let rig = Rig::signed()?;
        rig.write_hosts(&[record(PLATFORM)]);
        rig.ok("ec2-describe-instances", &instance(INSTANCE, "running"));
        rig.ok("cloudformation-describe-stacks", &stack("CREATE_COMPLETE"));
        for key in [
            "ec2-create-volume",
            "ec2-attach-volume",
            "ec2-detach-volume",
            "ec2-delete-volume",
            "ec2-modify-volume",
            "ec2-create-tags",
            "ec2-delete-tags",
        ] {
            rig.ok(key, "{}\n");
        }
        Some(rig)
    }

    fn disk(rig: &Rig, rest: &[&str]) -> (Option<i32>, Vec<String>) {
        let mut args = vec!["disk", "-Host", PROJECT, "-Platform", PLATFORM];
        args.extend(rest);
        let out = rig.run(&args);
        (out.code, out.err_lines())
    }

    fn base64(text: &str) -> Vec<u8> {
        const ABC: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let (mut bits, mut count, mut out) = (0u32, 0, Vec::new());
        for c in text.chars().filter(|c| *c != '=') {
            bits = (bits << 6) | ABC.find(c).expect("base64") as u32;
            count += 6;
            if count >= 8 {
                count -= 8;
                out.push((bits >> count) as u8);
            }
        }
        out
    }

    /// The host's command of one ssh call, its `-EncodedCommand` decoded when it has one.
    fn remote(args: &[String]) -> String {
        let text = args.last().expect("a command").clone();
        match text.split_once("-EncodedCommand ") {
            Some((_, encoded)) => {
                let bytes = base64(encoded.split_whitespace().next().expect("base64"));
                let units: Vec<u16> = bytes
                    .chunks(2)
                    .map(|p| u16::from_le_bytes([p[0], p[1]]))
                    .collect();
                String::from_utf16(&units).expect("UTF-16")
            }
            None => text,
        }
    }

    /// The ssh calls' host commands, each checked to go to the host's own alias.
    fn steps(rig: &Rig) -> Vec<String> {
        rig.calls()
            .iter()
            .filter(|c| c.role == "ssh")
            .map(|c| {
                assert!(
                    c.args.contains(&format!("agentspace-host.{HOST}")),
                    "ssh went elsewhere"
                );
                remote(&c.args)
            })
            .collect()
    }

    fn assert_set_up(step: &str, volume: &str, letter: &str, size: u32) {
        for part in [
            "agentspace-disk.ps1".to_string(),
            "-SetUp".to_string(),
            format!("-Volume {volume}"),
            format!("-Letter {letter}"),
            format!("-GiB {size}"),
        ] {
            assert!(
                step.contains(&part),
                "the host's step lacks '{part}': {step}"
            );
        }
    }

    fn reads(rig: &Rig, answers: &[&[Volume]]) {
        let (last, first) = answers.split_last().expect("an answer");
        for (i, list) in first.iter().enumerate() {
            rig.ok_nth("ec2-describe-volumes", i as u32 + 1, &volumes(list));
        }
        rig.ok("ec2-describe-volumes", &volumes(last));
    }

    #[test]
    fn an_add_from_nothing_sets_the_disk_up_on_the_host() {
        let Some(rig) = signed_rig() else { return };
        reads(
            &rig,
            &[
                &[],
                &[Volume::available(VOL_D, "D", 200)],
                &[Volume::attached(VOL_D, "D", 200)],
            ],
        );
        let (code, said) = disk(&rig, &["-Add", "D", "-GiB", "200"]);
        assert_eq!(code, Some(0), "{said:?}");
        assert_eq!(
            rig.keys(),
            [
                "ec2-describe-instances",
                "cloudformation-describe-stacks",
                "ec2-describe-volumes",
                "ec2-create-volume",
                "ec2-describe-volumes",
                "ec2-attach-volume",
                "ec2-describe-volumes",
                "ssh",
            ]
        );
        let steps = steps(&rig);
        assert_set_up(&steps[0], VOL_D, "D", 200);
        let at = |wanted: &str| said.iter().position(|l| l == wanted);
        let setting = at("Setting disk D: up on the host...");
        let ready = at("Disk D: is ready on 'xpired.windows-amd64'.");
        assert!(setting.is_some() && ready.is_some(), "{said:?}");
        assert!(setting < ready, "{said:?}");
    }

    #[test]
    fn an_add_whose_host_step_failed_runs_that_step_again_and_nothing_else() {
        let Some(rig) = signed_rig() else { return };
        reads(&rig, &[&[Volume::attached(VOL_D, "D", 64)]]);
        rig.fail("ssh", "planted host line\n", 1);
        let (code, said) = disk(&rig, &["-Add", "D", "-GiB", "64"]);
        assert_eq!(code, Some(1), "{said:?}");
        assert_eq!(
            said.last().map(String::as_str),
            Some(
                "agentspace: The host did not set disk D: up; the volume is made and attached, and running the same command again goes on from there. The line above says why."
            )
        );
        assert!(said.contains(&"planted host line".to_string()), "{said:?}");
        rig.answer("ssh", None, Some(""), Some(""), Some(0));
        let (code, said) = disk(&rig, &["-Add", "D", "-GiB", "64"]);
        assert_eq!(code, Some(0), "{said:?}");
        let one = [
            "ec2-describe-instances",
            "cloudformation-describe-stacks",
            "ec2-describe-volumes",
            "ssh",
        ];
        assert_eq!(rig.keys(), [one, one].concat());
    }

    #[test]
    fn a_grow_sets_up_with_the_new_size_and_a_failed_step_is_finished_by_add() {
        let Some(rig) = signed_rig() else { return };
        reads(
            &rig,
            &[
                &[Volume::attached(VOL_D, "D", 100)],
                &[Volume::attached(VOL_D, "D", 150)],
            ],
        );
        rig.fail("ssh", "planted host line\n", 1);
        let (code, said) = disk(&rig, &["-Grow", "D", "-GiB", "50"]);
        assert_eq!(code, Some(1), "{said:?}");
        assert_eq!(
            said.last().map(String::as_str),
            Some(
                "agentspace: Disk D: is already 150 GiB, but its file system was not grown; do not grow it again. Run 'agentspace-operator disk -Host xpired -Platform windows/amd64 -Add D -GiB 150' to finish."
            )
        );
        rig.answer("ssh", None, Some(""), Some(""), Some(0));
        let (code, said) = disk(&rig, &["-Add", "D", "-GiB", "150"]);
        assert_eq!(code, Some(0), "{said:?}");
        assert_eq!(
            rig.keys(),
            [
                "ec2-describe-instances",
                "cloudformation-describe-stacks",
                "ec2-describe-volumes",
                "ec2-modify-volume",
                "ssh",
                "ec2-describe-instances",
                "cloudformation-describe-stacks",
                "ec2-describe-volumes",
                "ssh",
            ]
        );
        for step in steps(&rig) {
            assert_set_up(&step, VOL_D, "D", 150);
        }
    }

    #[test]
    fn a_remove_from_a_running_host_releases_the_disk_before_the_detach() {
        let Some(rig) = signed_rig() else { return };
        reads(
            &rig,
            &[
                &[Volume::attached(VOL_D, "D", 64)],
                &[Volume::available(VOL_D, "D", 64)],
            ],
        );
        let (code, said) = disk(&rig, &REMOVE_D);
        assert_eq!(code, Some(0), "{said:?}");
        assert_eq!(
            rig.keys(),
            [
                "ec2-describe-volumes",
                "ec2-describe-instances",
                "cloudformation-describe-stacks",
                "ssh",
                "ec2-detach-volume",
                "ec2-describe-volumes",
                "ec2-delete-volume",
            ]
        );
        let step = &steps(&rig)[0];
        assert!(step.contains("agentspace-disk.ps1"), "{step}");
        assert!(step.contains("-Release"), "{step}");
        assert!(step.contains(&format!("-Volume {VOL_D}")), "{step}");
        assert_eq!(said.last().map(String::as_str), Some(GONE));
    }

    #[test]
    fn a_failed_release_is_followed_by_no_detach_and_no_delete() {
        let Some(rig) = signed_rig() else { return };
        reads(&rig, &[&[Volume::attached(VOL_D, "D", 64)]]);
        rig.fail("ssh", "planted host line\n", 1);
        let (code, said) = disk(&rig, &REMOVE_D);
        assert_eq!(code, Some(1), "{said:?}");
        assert_eq!(
            said.last().map(String::as_str),
            Some(
                "agentspace: The host did not let go of disk D:, so it was not removed. Stop the host with down, then run this again."
            )
        );
        assert_eq!(
            rig.keys(),
            [
                "ec2-describe-volumes",
                "ec2-describe-instances",
                "cloudformation-describe-stacks",
                "ssh",
            ]
        );
    }

    // -----------------------------------------------------------------------------------------
    // The same steps to a Linux host (E1.15-T02-S09, #0567)
    // -----------------------------------------------------------------------------------------

    /// A signed rig with a Linux host of the project, its instance `running`.
    fn signed_linux(nix: Nix) -> Option<Rig> {
        let rig = signed_rig()?;
        rig.write_hosts(&[nix.record()]);
        Some(rig)
    }

    fn linux(rig: &Rig, nix: Nix, rest: &[&str]) -> (Option<i32>, Vec<String>) {
        let mut args = vec!["disk", "-Host", PROJECT, "-Platform", nix.platform];
        args.extend(rest);
        let out = rig.run(&args);
        (out.code, out.err_lines())
    }

    fn linux_reads(rig: &Rig, nix: Nix, answers: &[&[Volume]]) {
        let (last, first) = answers.split_last().expect("an answer");
        for (i, list) in first.iter().enumerate() {
            rig.ok_nth("ec2-describe-volumes", i as u32 + 1, &nix.volumes(list));
        }
        rig.ok("ec2-describe-volumes", &nix.volumes(last));
    }

    /// The one command each ssh call sent to the Linux host, each checked to go to its own alias
    /// and to run agentspace-disk with `arguments`, or to say that it is not there.
    fn assert_linux_steps(rig: &Rig, nix: Nix, arguments: &[String]) {
        let sent: Vec<String> = rig
            .calls()
            .iter()
            .filter(|c| c.role == "ssh")
            .map(|c| {
                assert!(
                    c.args.contains(&format!("agentspace-host.{}", nix.host)),
                    "ssh went elsewhere"
                );
                remote(&c.args)
            })
            .collect();
        assert_eq!(sent.len(), arguments.len(), "ssh calls");
        for (text, wanted) in sent.iter().zip(arguments) {
            let too_old = if wanted.starts_with("rename ") {
                "cannot rename a disk yet"
            } else {
                "is older than disks with names"
            };
            let run = if wanted.starts_with("rename ") || wanted.contains("--name ") {
                format!(
                    "sudo -n /usr/local/sbin/agentspace-disk {wanted}; c=$?; if test $c -eq 2; then echo 'agentspace-disk on this host {too_old}; run agentspace-operator sync first' >&2; fi; exit $c"
                )
            } else {
                format!("exec sudo -n /usr/local/sbin/agentspace-disk {wanted}")
            };
            let whole = format!(
                "if test -x /usr/local/sbin/agentspace-disk; then {run}; fi; echo 'agentspace-disk is not on this host; run agentspace-operator sync first' >&2; exit 1"
            );
            assert!(
                text.contains(&whole),
                "the host's step is not as pinned: {text}"
            );
        }
    }

    fn release_of(discard: bool) -> String {
        let flag = if discard { " --discard-work" } else { "" };
        format!("release --volume {VOL_D} --letter D{flag}")
    }

    fn remove_args(confirm: &str, discard: bool) -> Vec<&str> {
        let mut rest = vec!["-Remove", "D", "-Confirm", confirm];
        if discard {
            rest.push("-DiscardWork");
        }
        rest
    }

    #[test]
    fn a_linux_add_asks_the_host_and_then_makes_the_disk_and_sets_it_up() {
        for nix in [ARM, AMD] {
            let Some(rig) = signed_linux(nix) else { return };
            linux_reads(
                &rig,
                nix,
                &[
                    &[],
                    &[Volume::available(VOL_D, REPO, 200)],
                    &[Volume::attached(VOL_D, REPO, 200)],
                ],
            );
            let (code, said) = linux(&rig, nix, &["-Add", REPO, "-GiB", "200"]);
            assert_eq!(code, Some(0), "{said:?}");
            assert_eq!(
                rig.keys(),
                [
                    "ec2-describe-instances",
                    "cloudformation-describe-stacks",
                    "ec2-describe-volumes",
                    "ssh",
                    "ec2-create-volume",
                    "ec2-describe-volumes",
                    "ec2-attach-volume",
                    "ec2-describe-volumes",
                    "ssh",
                ]
            );
            let args: Vec<Vec<String>> = rig.calls().iter().map(|c| c.args.clone()).collect();
            assert_eq!(args[4], nix.create_call(REPO, 200));
            assert_eq!(args[6], nix.attach_call(VOL_D));
            assert_linux_steps(
                &rig,
                nix,
                &[
                    format!("check --name {REPO}"),
                    format!("set-up --volume {VOL_D} --name {REPO} --gib 200"),
                ],
            );
        }
    }

    #[test]
    fn a_linux_host_that_cannot_take_a_disk_gets_none() {
        let Some(rig) = signed_linux(ARM) else { return };
        linux_reads(&rig, ARM, &[&[]]);
        rig.fail("ssh", "planted host line\n", 1);
        let (code, said) = linux(&rig, ARM, &["-Add", REPO, "-GiB", "200"]);
        assert_eq!(code, Some(1), "{said:?}");
        assert!(said.contains(&"planted host line".to_string()), "{said:?}");
        assert_eq!(
            said.last().map(String::as_str),
            Some(
                "agentspace: The host cannot take disk agentspace-git-repo yet, so nothing was changed. The line above says why."
            )
        );
        assert_eq!(
            rig.keys(),
            [
                "ec2-describe-instances",
                "cloudformation-describe-stacks",
                "ec2-describe-volumes",
                "ssh"
            ]
        );
    }

    #[test]
    fn a_linux_rename_has_the_host_do_it_before_aws_calls_the_disk_so() {
        for nix in [ARM, AMD] {
            let Some(rig) = signed_linux(nix) else { return };
            linux_reads(&rig, nix, &[&[Volume::attached(VOL_D, "D", 64)]]);
            let (code, said) = linux(&rig, nix, &["-Rename", "D", "-Name", REPO]);
            assert_eq!(code, Some(0), "{said:?}");
            assert_eq!(
                rig.keys(),
                [
                    "ec2-describe-instances",
                    "cloudformation-describe-stacks",
                    "ec2-describe-volumes",
                    "ec2-create-tags",
                    "ssh",
                    "ec2-create-tags",
                    "ec2-delete-tags",
                ]
            );
            let args: Vec<Vec<String>> = rig.calls().iter().map(|c| c.args.clone()).collect();
            assert_eq!(
                args[5],
                tags_call(
                    "create-tags",
                    VOL_D,
                    &[
                        &format!("Key=Name,Value={}-{REPO}", nix.host),
                        &format!("Key=agentspace-name,Value={REPO}"),
                    ]
                )
            );
            assert_eq!(
                args[6],
                tags_call(
                    "delete-tags",
                    VOL_D,
                    &["Key=agentspace-letter", "Key=agentspace-new-name"]
                )
            );
            assert_linux_steps(&rig, nix, &[format!("rename --volume {VOL_D} --to {REPO}")]);
        }
    }

    #[test]
    fn a_linux_host_that_does_not_rename_keeps_the_disks_name() {
        let Some(rig) = signed_linux(ARM) else { return };
        linux_reads(&rig, ARM, &[&[Volume::attached(VOL_D, "D", 64)]]);
        rig.fail("ssh", "planted host line\n", 1);
        let (code, said) = linux(&rig, ARM, &["-Rename", "D", "-Name", REPO]);
        assert_eq!(code, Some(1), "{said:?}");
        assert!(said.contains(&"planted host line".to_string()), "{said:?}");
        assert_eq!(
            said.last().map(String::as_str),
            Some(
                "agentspace: The host did not rename disk D:, so it is still called that. The lines above say why; running the same command again goes on from there."
            )
        );
        assert_eq!(
            rig.keys(),
            [
                "ec2-describe-instances",
                "cloudformation-describe-stacks",
                "ec2-describe-volumes",
                "ec2-create-tags",
                "ssh",
            ]
        );
    }

    #[test]
    fn a_linux_remove_has_the_host_let_go_before_the_detach() {
        for discard in [false, true] {
            let Some(rig) = signed_linux(ARM) else { return };
            linux_reads(
                &rig,
                ARM,
                &[
                    &[Volume::attached(VOL_D, "D", 64)],
                    &[Volume::available(VOL_D, "D", 64)],
                ],
            );
            let confirm = ARM.confirm();
            let (code, said) = linux(&rig, ARM, &remove_args(&confirm, discard));
            assert_eq!(code, Some(0), "{said:?}");
            assert_eq!(
                rig.keys(),
                [
                    "ec2-describe-volumes",
                    "ec2-describe-instances",
                    "cloudformation-describe-stacks",
                    "ssh",
                    "ec2-detach-volume",
                    "ec2-describe-volumes",
                    "ec2-delete-volume",
                ]
            );
            assert_linux_steps(&rig, ARM, &[release_of(discard)]);
        }
    }

    #[test]
    fn a_linux_host_that_does_not_let_go_keeps_its_disk() {
        let Some(rig) = signed_linux(ARM) else { return };
        linux_reads(&rig, ARM, &[&[Volume::attached(VOL_D, "D", 64)]]);
        rig.fail("ssh", "planted host line\n", 1);
        let confirm = ARM.confirm();
        let (code, said) = linux(&rig, ARM, &remove_args(&confirm, false));
        assert_eq!(code, Some(1), "{said:?}");
        assert!(said.contains(&"planted host line".to_string()), "{said:?}");
        assert_eq!(
            said.last().map(String::as_str),
            Some(
                "agentspace: The host did not let go of disk D:, so it was not removed. The lines above say why."
            )
        );
        assert_eq!(
            rig.keys(),
            [
                "ec2-describe-volumes",
                "ec2-describe-instances",
                "cloudformation-describe-stacks",
                "ssh"
            ]
        );
    }

    #[test]
    fn a_running_linux_host_is_asked_to_let_go_of_a_disk_it_does_not_have_attached() {
        let Some(rig) = signed_linux(ARM) else { return };
        linux_reads(&rig, ARM, &[&[Volume::available(VOL_D, "D", 64)]]);
        let confirm = ARM.confirm();
        let (code, said) = linux(&rig, ARM, &remove_args(&confirm, true));
        assert_eq!(code, Some(0), "{said:?}");
        assert_linux_steps(&rig, ARM, &[release_of(true)]);
        assert_eq!(
            rig.keys().last().map(String::as_str),
            Some("ec2-delete-volume")
        );
    }

    #[test]
    fn a_failure_after_the_host_let_go_says_how_to_finish() {
        for nix in [ARM, AMD] {
            for failing in ["ec2-detach-volume", "ec2-delete-volume"] {
                let Some(rig) = signed_linux(nix) else { return };
                linux_reads(
                    &rig,
                    nix,
                    &[
                        &[Volume::attached(VOL_D, "D", 64)],
                        &[Volume::available(VOL_D, "D", 64)],
                    ],
                );
                rig.fail(failing, "planted aws failure", 254);
                let confirm = nix.confirm();
                let (code, said) = linux(&rig, nix, &remove_args(&confirm, false));
                assert_eq!(code, Some(1), "{said:?}");
                let last = format!(
                    "agentspace: The host found no work in git that is only on disk D: of '{}', and let go of it, but it is not deleted. Finish with '{} -Remove D -Confirm {confirm} -DiscardWork'.",
                    nix.host,
                    nix.line()
                );
                assert_eq!(said.last(), Some(&last), "{said:?}");
                let cause = said.iter().rev().nth(1).map(String::as_str);
                assert_eq!(cause, Some("agentspace: planted aws failure"), "{said:?}");
            }
        }
    }
}
