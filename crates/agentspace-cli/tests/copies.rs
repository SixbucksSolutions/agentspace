//! Disk copies and lease preflight at the CLI boundary (D261 G9, D262 P5, #0733).
//! Each test runs the binary in a fresh home. AWS answers by operation and region,
//! including unrelated records so that a missing ownership check is observable.
//! The SSH stand-in records each start. A copy made before its start leaves no marker.
//! No check prints a child stream, an identifier, a path or an environment value.

mod common;

use common::aws_stand_in::{ACCOUNT, AWS_VAR};
use common::ssh_stand_in::{CHATTER, SSH_VAR, SshStandIn};
use common::{BIN, Run};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

const REGION: &str = "eu-west-3";
const OTHER: &str = "ap-south-1";
const ARM: &str = "linux/arm64";
const WINDOWS: &str = "windows/amd64";
const SOURCE: &str = "project-files";
const TARGET: &str = "saved-files";
const TIME: &str = "2026-12-30T11:22:33.000000+00:00";

fn fake_id(kind: &str, n: usize) -> String {
    format!("{kind}-{n:017x}")
}

fn instance() -> String {
    fake_id("i", 1)
}

fn copy_id() -> String {
    fake_id("snap", 2)
}

fn snapshot(project: &str, platform: &str, state: &str) -> Value {
    let disk = if platform == WINDOWS { "D" } else { SOURCE };
    json!({
        "SnapshotId":copy_id(), "VolumeId":fake_id("vol", 2),
        "State":state, "VolumeSize":64, "StartTime":TIME,
        "Tags":[
            {"Key":"agentspace-project","Value":project},
            {"Key":"agentspace-platform","Value":platform},
            {"Key":"agentspace-copy","Value":disk},
            {"Key":"agentspace-host","Value":"build"}
        ]
    })
}

fn volume(name: &str, host: &str) -> Value {
    json!({
        "VolumeId":fake_id("vol", 2), "Size":64, "State":"in-use",
        "VolumeType":"gp3", "AvailabilityZone":format!("{REGION}a"),
        "Iops":3000, "Throughput":125,
        "Attachments":[{"InstanceId":instance(),"Device":"/dev/sdf","State":"attached"}],
        "Tags":[
            {"Key":"agentspace-project","Value":"demo"},
            {"Key":"agentspace-platform","Value":ARM},
            {"Key":"agentspace-name","Value":name},
            {"Key":"agentspace-host","Value":host}
        ]
    })
}

fn machine(state: &str) -> Value {
    json!({"Reservations":[{"Instances":[{
        "InstanceId":instance(), "InstanceType":"c9g.xlarge", "State":{"Name":state},
        "RootDeviceName":"/dev/sda1", "Placement":{"AvailabilityZone":format!("{REGION}a")},
        "BlockDeviceMappings":[
            {"DeviceName":"/dev/sda1","Ebs":{"VolumeId":fake_id("vol", 1),"Status":"attached"}},
            {"DeviceName":"/dev/sdf","Ebs":{"VolumeId":fake_id("vol", 2),"Status":"attached"}}
        ]
    }]}]})
}

#[cfg(windows)]
fn install_aws(home: &Path) {
    // The same operations, marker and fallback as copy-aws.sh. The first four
    // arguments of this CLI are service, operation, --region and its value.
    let script = r#"@echo off
setlocal DisableDelayedExpansion
if not "%~3"=="--region" exit /b 96
>>"%~dp0calls-%~2-%~4" echo %~2 %~4
if "%~2"=="describe-snapshots" for %%A in (%*) do if "%%~A"=="Name=tag-key,Values=agentspace-kept" (echo {"Snapshots":[]} & exit /b 0)
if "%~2"=="describe-snapshots" >"%~dp0lookup-%~4" echo(%*
if "%~2"=="describe-snapshots" if exist "%~dp0fail-read" exit /b 1
if "%~2"=="get-caller-identity" if exist "%~dp0expired" (
    >&2 echo ExpiredToken
    exit /b 1
)
if "%~2"=="create-snapshot" goto mutation
if "%~2"=="delete-snapshot" goto mutation
goto answer
:mutation
if "%~2"=="create-snapshot" (
    if not "%AWS_MAX_ATTEMPTS%"=="1" exit /b 97
    copy /Y "%~dp0listed.json" "%~dp0describe-snapshots-%~4.json" >nul
)
>"%~dp0mutation" echo(%*
if exist "%~dp0ssh\starts.txt" type nul >"%~dp0after-ssh"
:answer
if exist "%~dp0%~2-%~4.json" (
    type "%~dp0%~2-%~4.json"
) else (
    type "%~dp0%~2.json"
)
"#;
    fs::write(home.join("copy-aws.cmd"), script.replace('\n', "\r\n")).unwrap();
}

#[cfg(unix)]
fn install_aws(home: &Path) {
    // A link to a committed executable avoids ETXTBSY from a concurrently started child.
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/common/copy-aws.sh");
    std::os::unix::fs::symlink(script, home.join("copy-aws")).unwrap();
}

struct Fixture {
    home: tempfile::TempDir,
    ssh: SshStandIn,
}

impl Fixture {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        install_aws(home.path());
        let ssh = SshStandIn::exiting(&home.path().join("ssh"), 0);
        let f = Self { home, ssh };
        fs::create_dir(f.home.path().join(".agentspace")).unwrap();
        f.state(
            "regions",
            json!({"version":0,"current":REGION,"networks":[]}),
        );
        let platforms =
            [ARM, WINDOWS, "linux/amd64"].map(|p| json!({"platform":p,"approved":"2026-12-01"}));
        f.state(
            "projects",
            json!({"version":0,"projects":[{
                "name":"demo","approved":"2026-12-01",
                "platforms":platforms
            }]}),
        );
        f.host(REGION);
        f.reply(
            "get-caller-identity",
            json!({"UserId":"AIDAEXAMPLE","Account":ACCOUNT}),
        );
        f.reply("describe-instances", machine("stopped"));
        f.reply(
            "describe-volumes",
            json!({"Volumes":[volume(SOURCE,"build")]}),
        );
        f.reply("describe-snapshots", json!({"Snapshots":[]}));
        f.copies(REGION, &[snapshot("demo", ARM, "completed")]);
        f.reply("create-snapshot", snapshot("demo", ARM, "pending"));
        f.reply(
            "listed",
            json!({"Snapshots":[snapshot("demo", ARM, "pending")]}),
        );
        f.reply("delete-snapshot", json!({}));
        f
    }

    fn state(&self, name: &str, value: Value) {
        self.reply(&format!(".agentspace/{name}"), value);
    }

    fn reply(&self, op: &str, value: Value) {
        fs::write(
            self.home.path().join(format!("{op}.json")),
            value.to_string(),
        )
        .unwrap();
    }

    fn host(&self, region: &str) {
        self.state("hosts", json!({"version":0,"hosts":[{
            "project":"demo","host":"build","stack":"agentspace-host-demo--build",
            "region":region,"state":"ready","instance_id":instance(),"instance_type":"c9g.xlarge"
        }]}));
    }

    fn live(&self) {
        self.reply("describe-instances", machine("running"));
        self.state("leases", json!({"version":0,"leases":[{
            "id":common::ID, "project":"demo", "host":"build", "platform":ARM,
            "profile":"agent-linux", "size":"m", "driver":"ec2", "state":"ready",
            "created_at":"2026-12-30T11:22:33Z", "expires_at":"2099-01-01T00:00:00Z",
            "ttl_seconds":3600, "ssh":{"host_alias":format!("agentspace-demo-{}", &common::ID[..8]),"user":"ubuntu"}
        }]}));
    }

    fn copies(&self, region: &str, copies: &[Value]) {
        self.reply(
            &format!("describe-snapshots-{region}"),
            json!({"Snapshots":copies}),
        );
    }

    fn calls(&self) -> String {
        fs::read_dir(self.home.path())
            .unwrap()
            .map(Result::unwrap)
            .filter(|file| file.file_name().to_string_lossy().starts_with("calls-"))
            .map(|file| fs::read_to_string(file.path()).unwrap())
            .collect()
    }

    fn mutation(&self, op: &str, region: &str) -> String {
        let calls = self.calls();
        assert_eq!(calls.lines().filter(|line| line.starts_with(op)).count(), 1);
        assert!(calls.lines().any(|line| line == format!("{op} {region}")));
        fs::read_to_string(self.home.path().join("mutation")).expect("One snapshot mutation")
    }

    fn unchanged(&self) {
        assert!(!self.home.path().join("mutation").exists());
        assert_eq!(self.ssh.starts(), 0);
        assert!(!self.home.path().join(".agentspace/leases.json").exists());
        assert!(
            self.calls()
                .lines()
                .all(|line| line.starts_with("describe-")
                    || line.starts_with("get-caller-identity "))
        );
    }

    fn run(&self, args: &[&str]) -> Run {
        let home = self.home.path();
        let mut cmd = Command::new(BIN);
        cmd.args(args)
            .current_dir(home)
            .env_clear()
            .env("HOME", home)
            .env("USERPROFILE", home)
            .env("LOCALAPPDATA", home.join("Local"))
            .env("APPDATA", home.join("Roaming"))
            .env("AWS_CONFIG_FILE", home.join("config"))
            .env("AWS_SHARED_CREDENTIALS_FILE", home.join("credentials"))
            .env("AWS_EC2_METADATA_DISABLED", "true")
            .env("AGENTSPACE_STATE_DIR", home.join(".agentspace"))
            .env("AGENTSPACE_SSH_DIR", home.join(".ssh"))
            .env("AGENTSPACE_PROXY_COMMAND", "unused-test-proxy")
            // Never run an operator, even if a planted fault admits a lease.
            .env("AGENTSPACE_PROVISION_CMD", home.join("test-provision.cmd"))
            .env(
                AWS_VAR,
                home.join(if cfg!(windows) {
                    "copy-aws.cmd"
                } else {
                    "copy-aws"
                }),
            )
            .env(SSH_VAR, self.ssh.value())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for key in ["SystemRoot", "TEMP", "TMP", "ComSpec", "PATH"] {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
        common::run_command(cmd)
    }

    fn make(&self) -> Run {
        self.run(&[
            "copy",
            "make",
            SOURCE,
            "--project",
            "demo",
            "--host",
            "build",
        ])
    }

    fn delete(&self) -> Run {
        self.run(&["copy", "delete", &copy_id(), "--project", "demo", "--yes"])
    }

    fn create(&self, host: &str, platform: &str, size: &str, disk: &str) -> Run {
        self.run(&[
            "lease",
            "create",
            "--project",
            "demo",
            "--host",
            host,
            "--platform",
            platform,
            "--size",
            size,
            "--disk",
            disk,
        ])
    }

    #[track_caller]
    fn refused(&self, disk: &str) -> Vec<u8> {
        let run = self.create("build", ARM, "m", disk);
        error(&run, 2, "invalid_value", Some("disk"));
        self.unchanged();
        run.stderr
    }
}

fn restored() -> String {
    format!("{TARGET}:from={}", copy_id())
}

#[track_caller]
fn checked(bytes: &[u8], name: &str) -> Value {
    let file = common::repo_root()
        .join("schemas")
        .join(format!("{name}.output.schema.json"));
    let schema: Value = serde_json::from_slice(&fs::read(file).expect("A schema")).unwrap();
    let doc: Value = serde_json::from_slice(bytes).expect("One JSON document");
    assert!(
        jsonschema::draft202012::new(&schema)
            .unwrap()
            .is_valid(&doc),
        "Invalid {name} document"
    );
    doc
}

#[track_caller]
fn success(run: &Run, name: &str) -> Value {
    assert_eq!(run.status, Some(0), "Expected {name} success");
    checked(&run.stdout, name)
}

#[track_caller]
fn error(run: &Run, exit: i32, code: &str, field: Option<&str>) -> Value {
    assert_eq!(run.status, Some(exit), "Expected {code}");
    assert!(run.stdout.is_empty());
    let doc = checked(&run.stderr, "error");
    assert!(doc["code"] == code, "Expected {code}");
    if let Some(field) = field {
        assert!(doc["field"] == field, "Expected {field}");
    }
    doc
}

fn expected(region: &str, complete: bool) -> Value {
    json!({"id":copy_id(),"disk":SOURCE,"host":"build","platform":ARM,
        "region":region,"gib":64,"time":TIME,"complete":complete})
}

#[test]
fn missing_project_or_host_stops_before_aws() {
    let f = Fixture::new();
    for args in [
        &["copy", "make", SOURCE, "--host", "build"][..],
        &["copy", "list"],
        &["copy", "delete", &copy_id(), "--yes"],
    ] {
        error(&f.run(args), 2, "usage", Some("project"));
    }
    error(
        &f.run(&["copy", "make", SOURCE, "--project", "demo"]),
        2,
        "usage",
        Some("host"),
    );
    assert!(f.calls().is_empty());
    f.unchanged();
}

#[test]
fn a_letter_on_linux_needs_a_name_first() {
    let f = Fixture::new();
    let run = f.run(&["copy", "make", "d", "--project", "demo", "--host", "build"]);
    let doc = error(&run, 2, "invalid_value", Some("disk"));
    assert!(doc["message"].as_str().unwrap().contains("keeper"));
    assert!(f.calls().is_empty());
    f.unchanged();
}

#[test]
fn a_failed_read_checks_the_sign_in_and_reports_only_a_confirmed_expiry() {
    let f = Fixture::new();
    fs::write(f.home.path().join("fail-read"), "").unwrap();
    error(&f.make(), 1, "internal", None);
    assert_eq!(f.calls().matches("get-caller-identity").count(), 1);
    fs::write(f.home.path().join("expired"), "").unwrap();
    for (name, run) in [
        ("make", f.make()),
        ("list", f.run(&["copy", "list", "--project", "demo"])),
        ("delete", f.delete()),
    ] {
        let doc = error(&run, 1, "sign_in_expired", None);
        let message = doc["message"].as_str().unwrap();
        assert!(message.starts_with(&format!("agentspace copy {name} failed")));
        assert!(message.contains("aws login --remote") && message.contains("Incognito"));
    }
    assert_eq!(f.calls().matches("get-caller-identity").count(), 4);
    f.unchanged();
}

#[test]
fn make_counts_unfinished_copies_across_regions_before_taking_one_more() {
    let f = Fixture::new();
    f.host(OTHER);
    let mut copies: Vec<_> = (0..10)
        .map(|n| {
            let mut item = snapshot("demo", ARM, "completed");
            item["SnapshotId"] = json!(fake_id("snap", n + 10));
            item
        })
        .collect();
    copies[9]["State"] = json!("pending");
    f.copies(REGION, &copies[..5]);
    f.copies(OTHER, &copies[5..]);
    error(&f.make(), 3, "over_limit", None);
    f.unchanged();

    // One fewer of ours and one unrelated copy leave exactly one place.
    copies[0]["Tags"][0]["Value"] = json!("other");
    f.copies(REGION, &copies[..5]);
    assert!(success(&f.make(), "copy-make") == expected(OTHER, false));
    f.mutation("create-snapshot", OTHER);
}

#[test]
fn a_twelve_second_flush_with_a_running_host_gets_time_to_finish() {
    let mut f = Fixture::new();
    f.live();
    f.ssh = SshStandIn::holding(&f.home.path().join("slow-ssh"));
    std::thread::scope(|scope| {
        let make = scope.spawn(|| f.make());
        assert!(f.ssh.wait_until_waiting(std::time::Duration::from_secs(20)));
        std::thread::sleep(std::time::Duration::from_secs(12));
        let early = f.home.path().join("mutation").exists();
        let calls = f.calls();
        f.ssh.let_go();
        assert_eq!(calls.matches("describe-instances").count(), 1);
        assert_eq!(calls.matches("describe-volumes").count(), 1);
        assert_eq!(calls.matches("describe-snapshots").count(), 2);
        let run = make.join().unwrap();
        assert!(!early, "A snapshot was requested before the flush finished");
        assert!(run.stderr.is_empty());
        assert!(success(&run, "copy-make") == expected(REGION, false));
    });
    assert_eq!(f.ssh.starts(), 1);
    assert!(
        !f.ssh
            .defined()
            .iter()
            .any(|key| matches!(key.as_str(), "AGENTSPACE_NESTED" | "AGENTSPACE_NO_PROOF"))
    );
}

#[test]
fn make_flushes_the_running_host_before_asking_for_its_tagged_snapshot() {
    let f = Fixture::new();
    f.live();
    f.copies(REGION, &[]);
    let run = f.make();
    assert!(success(&run, "copy-make") == expected(REGION, false));
    assert!(run.stderr.is_empty());
    assert_eq!(f.ssh.starts(), 1);
    assert!(
        f.ssh
            .defined()
            .iter()
            .any(|key| key == "AGENTSPACE_NO_START")
    );
    assert!(f.ssh.args().iter().any(|arg| arg.contains("sync")));
    assert!(f.home.path().join("after-ssh").exists());
    let calls = f.calls();
    assert_eq!(calls.matches("describe-instances").count(), 2);
    assert_eq!(calls.matches("describe-volumes").count(), 2);
    // One count in both the default and host regions, then visibility in
    // the host region alone.
    assert_eq!(calls.matches("describe-snapshots").count(), 3);
    assert_eq!(
        calls
            .matches(&format!("describe-snapshots {REGION}"))
            .count(),
        2
    );
    assert!(!calls.contains("get-caller-identity"));
    let args = f.mutation("create-snapshot", REGION);
    for wanted in [
        "--volume-id",
        &fake_id("vol", 2),
        "--tag-specifications",
        "agentspace-project",
        "demo",
        "agentspace-host",
        "build",
        "agentspace-platform",
        ARM,
        "agentspace-copy",
        SOURCE,
    ] {
        assert!(args.contains(wanted), "A snapshot argument is missing");
    }
    assert!(!args.contains(&fake_id("vol", 1)));
}

#[test]
fn make_warns_when_the_cache_could_not_be_written_and_shows_no_ssh_output() {
    let mut f = Fixture::new();
    f.live();
    f.copies(REGION, &[]);
    f.ssh = SshStandIn::exiting(&f.home.path().join("failed-ssh"), 1);
    let run = f.make();
    assert!(success(&run, "copy-make") == expected(REGION, false));
    assert_eq!(f.ssh.starts(), 1);
    let warning = std::str::from_utf8(&run.stderr).unwrap();
    assert!(!warning.is_empty() && CHATTER.iter().all(|s| !warning.contains(s)));
    assert!(!warning.contains(&common::ID[..8]));
}

#[test]
fn make_on_a_stopped_host_uses_its_own_region_and_no_ssh() {
    let f = Fixture::new();
    f.host(OTHER);
    f.copies(REGION, &[]);
    let run = f.make();
    assert!(success(&run, "copy-make") == expected(OTHER, false));
    assert!(run.stderr.is_empty());
    assert_eq!(f.ssh.starts(), 0);
    f.mutation("create-snapshot", OTHER);
}

fn without_boot_disk() -> Value {
    let mut answer = machine("stopped");
    answer["Reservations"][0]["Instances"][0]["BlockDeviceMappings"]
        .as_array_mut()
        .unwrap()
        .remove(0);
    answer
}

#[test]
fn make_copies_only_the_attached_data_disk_when_the_boot_disk_is_away() {
    let f = Fixture::new();
    f.reply("describe-instances", without_boot_disk());
    f.copies(REGION, &[]);
    let run = f.make();
    assert!(success(&run, "copy-make") == expected(REGION, false));
    assert!(run.stderr.is_empty() && f.ssh.starts() == 0);
    let args = f.mutation("create-snapshot", REGION);
    assert!(args.contains(&fake_id("vol", 2)) && !args.contains(&fake_id("vol", 1)));
    assert!(args.contains("demo.linux-arm64.build-project-files (copy)"));
}

#[test]
fn a_boot_tag_rules_out_a_copy_even_with_every_data_tag_and_no_root_mapping() {
    let f = Fixture::new();
    f.reply("describe-instances", without_boot_disk());
    let mut disk = volume(SOURCE, "build");
    disk["Tags"].as_array_mut().unwrap().push(json!({
        "Key":"agentspace-boot", "Value":"demo.linux-arm64.build"
    }));
    f.reply("describe-volumes", json!({"Volumes":[disk]}));
    error(&f.make(), 1, "internal", None);
    f.unchanged();
}

#[test]
fn make_refuses_a_boot_volume_even_with_every_data_tag() {
    let f = Fixture::new();
    let mut root = volume(SOURCE, "build");
    root["VolumeId"] = json!(fake_id("vol", 1));
    root["Attachments"][0]["Device"] = json!("/dev/sda1");
    f.reply("describe-volumes", json!({"Volumes":[root]}));
    let mut answer = snapshot("demo", ARM, "pending");
    answer["VolumeId"] = json!(fake_id("vol", 1));
    f.reply("create-snapshot", answer);
    error(&f.make(), 1, "internal", None);
    assert!(f.calls().contains("describe-instances"));
    f.unchanged();
}

#[test]
fn make_refuses_the_same_disk_name_on_another_host() {
    let f = Fixture::new();
    f.reply(
        "describe-volumes",
        json!({"Volumes":[volume(SOURCE,"other")]}),
    );
    error(&f.make(), 3, "not_found", None);
    f.unchanged();
}

#[test]
fn list_visits_each_known_region_and_ignores_foreign_and_untagged_snapshots() {
    let f = Fixture::new();
    f.host(OTHER);
    let mut foreign = snapshot("other", ARM, "completed");
    foreign["SnapshotId"] = json!(fake_id("snap", 3));
    let mut untagged = snapshot("demo", ARM, "completed");
    untagged["SnapshotId"] = json!(fake_id("snap", 4));
    untagged["Tags"].as_array_mut().unwrap().remove(2);
    let mut pending = snapshot("demo", ARM, "pending");
    pending["SnapshotId"] = json!(fake_id("snap", 5));
    f.copies(OTHER, &[pending, foreign, untagged]);
    let run = f.run(&["copy", "list", "--project", "demo"]);
    let result = success(&run, "copy-list");
    let args = fs::read_to_string(f.home.path().join(format!("lookup-{REGION}"))).unwrap();
    for wanted in [
        "--owner-ids",
        "self",
        "--filters",
        "Name=tag:agentspace-project,Values=demo",
        "Name=tag-key,Values=agentspace-copy",
    ] {
        assert!(args.contains(wanted), "A snapshot filter is missing");
    }
    let found = result["copies"].as_array().unwrap();
    assert_eq!(found.len(), 2);
    assert!(found.contains(&expected(REGION, true)));
    let mut second = expected(OTHER, false);
    second["id"] = json!(fake_id("snap", 5));
    assert!(found.contains(&second));
    f.unchanged();
}

#[test]
fn delete_targets_the_saved_region_even_after_the_host_is_gone() {
    let f = Fixture::new();
    f.state("hosts", json!({"version":0,"hosts":[]}));
    f.state(
        "regions",
        json!({"version":0,"current":OTHER,"networks":[{
            "region":REGION,"vpc":fake_id("vpc",1),
            "subnets":[{"zone":format!("{REGION}a"),"subnet":fake_id("subnet",1)}]
        }]}),
    );
    let doc = success(&f.delete(), "copy-delete");
    assert!(doc == json!({"id":copy_id(),"deleted":true}));
    let args = f.mutation("delete-snapshot", REGION);
    assert!(args.contains("--snapshot-id") && args.contains(&copy_id()));
}

#[test]
fn delete_refuses_a_snapshot_with_both_copy_and_boot_tags() {
    for key in [
        "agentspace-boot",
        "agentspace-boot-machine",
        "agentspace-boot-launch",
    ] {
        let f = Fixture::new();
        let mut row = snapshot("demo", ARM, "completed");
        row["Tags"]
            .as_array_mut()
            .unwrap()
            .push(json!({"Key":key,"Value":""}));
        f.copies(REGION, &[row]);
        error(&f.delete(), 1, "internal", None);
        f.unchanged();
    }
}

#[test]
fn delete_without_yes_refuses_before_mutation() {
    let f = Fixture::new();
    let run = f.run(&["copy", "delete", &copy_id(), "--project", "demo"]);
    error(&run, 2, "usage", Some("yes"));
    f.unchanged();
}

#[test]
fn delete_does_not_distinguish_another_projects_copy_from_none() {
    let f = Fixture::new();
    f.copies(REGION, &[snapshot("other", ARM, "completed")]);
    let other = f.delete();
    error(&other, 3, "not_found", None);
    f.copies(REGION, &[]);
    let missing = f.delete();
    error(&missing, 3, "not_found", None);
    assert!(other.stderr == missing.stderr);
    f.unchanged();
}

#[test]
fn restore_does_not_distinguish_another_projects_copy_from_none() {
    let f = Fixture::new();
    f.copies(REGION, &[snapshot("other", ARM, "completed")]);
    let restore = f.refused(&restored());
    f.copies(REGION, &[]);
    assert!(restore == f.refused(&restored()));
    assert!(f.calls().contains("describe-snapshots"));
}

#[test]
fn a_lease_cannot_replace_a_disk_already_on_its_host() {
    let f = Fixture::new();
    f.refused(&format!("{SOURCE}:128,from={}", copy_id()));
    assert!(f.calls().contains("describe-volumes"));
}

#[test]
fn a_copy_in_another_region_cannot_be_used_on_an_existing_host() {
    let f = Fixture::new();
    f.host(OTHER);
    f.refused(&restored());
    assert!(f.calls().contains(&format!("describe-snapshots {OTHER}")));
}

#[test]
fn an_incomplete_copy_cannot_be_used_yet() {
    let f = Fixture::new();
    f.copies(REGION, &[snapshot("demo", ARM, "pending")]);
    let bytes = f.refused(&restored());
    assert!(std::str::from_utf8(&bytes).unwrap().contains("complete"));
    assert!(f.calls().contains("describe-snapshots"));
}

#[test]
fn fewer_gib_than_the_copy_cannot_be_asked_for() {
    let f = Fixture::new();
    f.refused(&format!("{TARGET}:63,from={}", copy_id()));
    assert!(f.calls().contains("describe-snapshots"));
}

#[test]
fn copies_do_not_cross_operating_systems() {
    let f = Fixture::new();
    let win = f.create("desktop", WINDOWS, "l", &format!("E:from={}", copy_id()));
    error(&win, 2, "invalid_value", Some("disk"));
    f.unchanged();
    f.copies(REGION, &[snapshot("demo", WINDOWS, "completed")]);
    f.refused(&restored());
}

#[test]
fn invalid_copy_syntax_never_reaches_aws() {
    let f = Fixture::new();
    let id = copy_id();
    for value in [
        "from=".to_string(),
        "from=missing".to_string(),
        format!("0,from={id}"),
        format!("from={id},from={id}"),
        format!("64,from={id},iops=3000"),
        format!("64,from={id},mbps=125"),
    ] {
        f.refused(&format!("{TARGET}:{value}"));
    }
    assert!(f.calls().is_empty());
}

fn recorded(f: &Fixture, run: &Run, state: &str, name: &str, gib: u32) {
    let doc = success(run, "lease");
    let disks = json!([{"name":name,"gib":gib,"from":copy_id()}]);
    assert!(doc["state"] == state);
    assert!(doc["disks"] == disks);
    let bytes = fs::read(f.home.path().join(".agentspace/leases.json")).unwrap();
    let records: Value = serde_json::from_slice(&bytes).unwrap();
    let leases = records["leases"].as_array().unwrap();
    assert_eq!(leases.len(), 1);
    assert!(leases[0]["disks"] == disks);
    assert!(!f.home.path().join("mutation").exists());
}

#[test]
fn preflight_resolves_size_before_placement_and_records_the_source_on_both_systems() {
    // The unsupported size reaches placement and records a real lease without
    // needing a CA, so this covers the printed and persisted disks on Linux too.
    for (platform, source, host, name, size, gib) in [
        (ARM, ARM, "build", TARGET, "", 64),
        ("linux/amd64", ARM, "other", SOURCE, "128,", 128),
        (WINDOWS, WINDOWS, "desktop", "E", "", 64),
    ] {
        let f = Fixture::new();
        f.copies(REGION, &[snapshot("demo", source, "completed")]);
        let run = f.create(
            host,
            platform,
            "xxl",
            &format!("{name}:{size}from={}", copy_id()),
        );
        recorded(&f, &run, "unsatisfiable", name, gib);
        assert!(f.calls().contains("describe-snapshots"));
    }
}

#[cfg(windows)]
#[test]
fn a_real_pending_lease_restores_beside_the_original_with_more_gib() {
    use agentspace_operator_api::{CallerLine, Context, Mode, Say};
    struct Quiet;
    impl Say for Quiet {
        fn mode(&self) -> Mode {
            Mode::Person
        }
        fn progress(&self, _: &str, _: Option<CallerLine>) {}
        fn warning(&self, _: &str) {}
        fn detail(&self, _: &str) {}
    }

    let f = Fixture::new();
    let ctx = Context {
        home: f.home.path().to_path_buf(),
        local_app_data: None,
        nested: false,
        system_root: std::env::var_os("SystemRoot").unwrap().into(),
    };
    let env = agentspace_ca::CaEnv {
        user_name: Some("tester".to_owned()),
        computer_name: Some("EXAMPLEPC".to_owned()),
        ..agentspace_ca::CaEnv::default()
    };
    assert!(agentspace_ca::ca(&ctx, &env, &Quiet).is_ok());
    // A pending lease needs an actual launch target. The isolated stand-in
    // accepts the launch and leaves the record pending for inspection.
    fs::write(f.home.path().join("test-provision.cmd"), b"@exit /b 0\r\n").unwrap();
    let run = f.create(
        "build",
        ARM,
        "m",
        &format!("{TARGET}:128,from={}", copy_id()),
    );
    recorded(&f, &run, "pending", TARGET, 128);
}
