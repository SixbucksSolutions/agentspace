//! The ProxyCommand's AWS calls name the host's own region (D183 R1 and R2, D184 L4;
//! E1.11-T01-S01, card #0493): the tunnel, `ssm start-session --region <region> ...`, and the
//! start-and-wait calls and the stack read before it, for a host whose record names another
//! region, one that names none and one that names `us-east-2`.
//!
//! RFC 2119 keywords, and the capitals are load-bearing. A record naming another region sends
//! `--region <it>` on every AWS call and never `--region us-east-2`; a record with no `region`
//! member, or one naming `us-east-2`, sends `--region us-east-2` on every call.
//!
//! Every run happens in a throwaway home under Cargo's test folder. The AWS CLI, ssh and scp are
//! stand-in `.cmd` files named through the test seam, and each logs every call it gets. Nothing
//! reaches a real host or real AWS. Every run is bounded in time. The environment is cleared for
//! the program, and no test sets a process variable or prints an environment's value.

#![cfg(windows)]

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const ARM_ID: &str = "i-abcdef12345678901";
const AMD_ID: &str = "i-aaaabbbbccccddddf";
const NEW_ID: &str = "i-99998888777766665";
const PROJECT: &str = "orchard";
const OTHER: &str = "eu-west-3";
const DEFAULT: &str = "us-east-2";
const FUTURE: &str = "2999-01-01T00:00:00Z";
const DESCRIBE: &str = r#"echo {"Reservations":[{"Instances":[{"State":{"Name":"running"},"LaunchTime":"2020-01-01T00:00:00+00:00"}]}]}"#;
const LIMIT: Duration = Duration::from_secs(30);

type Buffer = Arc<Mutex<Vec<u8>>>;

fn batch(lines: &[&str]) -> String {
    lines.iter().map(|l| format!("{l}\r\n")).collect()
}

/// A throwaway home, and the stand-ins' folder, where `calls.log` collects every call.
struct World {
    root: PathBuf,
    home: PathBuf,
    state: PathBuf,
    standins: PathBuf,
}

impl World {
    fn new(name: &str) -> World {
        let dir = format!("region-tunnel-{name}-{}", std::process::id());
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(dir);
        let _ = fs::remove_dir_all(&root);
        let w = World {
            home: root.join("home"),
            state: root.join("home").join(".agentspace"),
            standins: root.join("standins"),
            root,
        };
        fs::create_dir_all(&w.state).expect("create a throwaway home");
        for folder in ["tmp", "localapp", "roaming", "standins"] {
            fs::create_dir_all(w.root.join(folder)).expect("create a throwaway folder");
        }
        let aws = batch(&[
            "@echo off",
            ">>\"%~dp0calls.log\" echo aws %*",
            "if \"%~1\"==\"ssm\" if \"%~2\"==\"start-session\" exit /b 0",
            "if \"%~1\"==\"ec2\" if \"%~2\"==\"describe-instances\" goto describe",
            "if \"%~1\"==\"cloudformation\" if \"%~2\"==\"describe-stacks\" goto stacks",
            "exit /b 9",
            ":describe",
            DESCRIBE,
            "exit /b 0",
            ":stacks",
            &format!(
                "echo {{\"Stacks\":[{{\"Outputs\":[{{\"OutputKey\":\"InstanceId\",\"OutputValue\":\"{NEW_ID}\"}}]}}]}}"
            ),
            "exit /b 0",
        ]);
        fs::write(w.standins.join("aws.cmd"), aws).expect("write the stand-in aws");
        for tool in ["ssh", "scp"] {
            let log = format!(">>\"%~dp0calls.log\" echo {tool} %*");
            let script = batch(&["@echo off", log.as_str(), "exit /b 0"]);
            fs::write(w.standins.join(format!("{tool}.cmd")), script).expect("write a stand-in");
        }
        w
    }

    fn seed(&self, registry: &str, leases: Option<String>) {
        fs::write(self.state.join("hosts.json"), registry).expect("write the host registry");
        if let Some(text) = leases {
            fs::write(self.state.join("leases.json"), text).expect("write the lease state file");
        }
    }

    fn calls(&self) -> Vec<String> {
        let text = fs::read_to_string(self.standins.join("calls.log")).unwrap_or_default();
        text.lines().map(|l| l.trim().to_string()).collect()
    }

    fn aws_calls(&self) -> Vec<String> {
        self.calls()
            .into_iter()
            .filter(|c| c.starts_with("aws "))
            .collect()
    }

    fn tunnels(&self) -> Vec<String> {
        self.calls()
            .into_iter()
            .filter(|c| c.contains("start-session"))
            .collect()
    }

    fn registry_text(&self) -> String {
        String::from_utf8_lossy(&fs::read(self.state.join("hosts.json")).unwrap_or_default())
            .into_owned()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn pump(mut pipe: impl Read + Send + 'static) -> (Buffer, JoinHandle<()>) {
    let buffer = Buffer::default();
    let sink = buffer.clone();
    let reader = thread::spawn(move || {
        let mut chunk = [0u8; 4096];
        while let Ok(n) = pipe.read(&mut chunk) {
            if n == 0 {
                break;
            }
            sink.lock().unwrap().extend_from_slice(&chunk[..n]);
        }
    });
    (buffer, reader)
}

struct Done {
    code: Option<i32>,
    stderr: String,
}

/// Runs the ProxyCommand with this one argument in the world's throwaway home, to its end.
fn run(w: &World, arg: &str) -> Done {
    let root = std::env::var_os("SystemRoot").expect("SystemRoot is set");
    let system = PathBuf::from(root);
    let system32 = system.join("System32");
    let path = format!("{};{}", system32.display(), system.display());
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_agentspace-ssh-proxy"));
    cmd.arg(arg)
        .env_clear()
        .current_dir(&w.root)
        .env("SystemRoot", &system)
        .env("windir", &system)
        .env("ComSpec", system32.join("cmd.exe"))
        .env("PATH", path)
        .env("TEMP", w.root.join("tmp"))
        .env("TMP", w.root.join("tmp"))
        .env("USERPROFILE", &w.home)
        .env("HOME", &w.home)
        .env("LOCALAPPDATA", w.root.join("localapp"))
        .env("APPDATA", w.root.join("roaming"))
        .env("AGENTSPACE_AWS_CMD", w.standins.join("aws.cmd"))
        .env("AGENTSPACE_SSH_CMD", w.standins.join("ssh.cmd"))
        .env("AGENTSPACE_SCP_CMD", w.standins.join("scp.cmd"))
        .env("AGENTSPACE_TIMEZONE", "America/New_York")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let begun = Instant::now();
    let mut child = cmd.spawn().expect("start agentspace-ssh-proxy");
    let (_out, out_reader) = pump(child.stdout.take().expect("piped stdout"));
    let (err, err_reader) = pump(child.stderr.take().expect("piped stderr"));
    let status = loop {
        if let Some(status) = child.try_wait().expect("poll the program") {
            break status;
        }
        if begun.elapsed() > LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the program outlasted {LIMIT:?}");
        }
        thread::sleep(Duration::from_millis(10));
    };
    let _ = out_reader.join();
    let _ = err_reader.join();
    let stderr = String::from_utf8_lossy(&err.lock().unwrap()).into_owned();
    Done {
        code: status.code(),
        stderr,
    }
}

// ---------------------------------------------------------------------------------------------
// Records.
// ---------------------------------------------------------------------------------------------

/// A host record as state.md writes it: `platform` after `project` for any platform but
/// `linux/arm64`, then `region` when given, then the stack and the state.
fn host_record(
    platform: Option<&str>,
    region: Option<&str>,
    stack: &str,
    id: Option<&str>,
) -> String {
    let mut s = format!("{{\"project\":\"{PROJECT}\"");
    if let Some(p) = platform {
        s.push_str(&format!(",\"platform\":\"{p}\""));
    }
    if let Some(r) = region {
        s.push_str(&format!(",\"region\":\"{r}\""));
    }
    s.push_str(&format!(",\"stack\":\"{stack}\",\"state\":\"ready\""));
    if let Some(id) = id {
        s.push_str(&format!(",\"instance_id\":\"{id}\""));
    }
    s.push('}');
    s
}

fn arm_host(region: Option<&str>, id: Option<&str>) -> String {
    host_record(None, region, "agentspace-host-orchard", id)
}

fn amd_host(region: Option<&str>, id: Option<&str>) -> String {
    host_record(
        Some("linux/amd64"),
        region,
        "agentspace-linux-amd64-host-orchard",
        id,
    )
}

fn registry(hosts: &[String]) -> String {
    format!("{{\"version\":0,\"hosts\":[{}]}}\n", hosts.join(","))
}

/// A ready lease of `orchard` on `platform`, its alias `agentspace-orchard-<prefix>`.
fn ready_lease(prefix: &str, n: u8, platform: &str) -> String {
    format!(
        "{{\"id\":\"{prefix}-5e1f-4c2a-9b7d-0123456789a{n:x}\",\"project\":\"{PROJECT}\",\"state\":\"ready\",\"platform\":\"{platform}\",\"profile\":\"base\",\"size\":\"s\",\"ttl_seconds\":3600,\"created_at\":\"2026-01-01T00:00:00Z\",\"driver\":\"ec2\",\"expires_at\":\"{FUTURE}\",\"ssh\":{{\"host_alias\":\"agentspace-{PROJECT}-{prefix}\",\"user\":\"ubuntu\"}}}}"
    )
}

fn lease_file(records: &[String]) -> String {
    format!("{{\"version\":0,\"leases\":[{}]}}\n", records.join(","))
}

const ARM_ALIAS: &str = "agentspace-host.orchard";
const AMD_ALIAS: &str = "agentspace-host.orchard.linux-amd64";

// ---------------------------------------------------------------------------------------------
// What a run must have done.
// ---------------------------------------------------------------------------------------------

/// Every value that follows a `--region` in one call's line.
fn regions_in(call: &str) -> Vec<&str> {
    let words: Vec<&str> = call.split_whitespace().collect();
    words
        .iter()
        .enumerate()
        .filter(|(_, w)| **w == "--region")
        .filter_map(|(i, _)| words.get(i + 1).copied())
        .collect()
}

/// A connection that reached `id`, every AWS call of which names `region` once and no other, with
/// one tunnel whose line is the pinned one for that region and instance.
fn assert_reached_in(w: &World, done: &Done, id: &str, region: &str, why: &str) {
    assert_eq!(done.code, Some(0), "{why}; stderr:\n{}", done.stderr);
    let calls = w.aws_calls();
    assert!(
        calls.len() >= 3,
        "{why}: the calls were counted {}",
        calls.len()
    );
    for call in &calls {
        assert_eq!(
            regions_in(call),
            [region],
            "{why}: an AWS call (its service is the second word: {:?}) MUST name the region once, and it",
            call.split_whitespace().nth(1)
        );
        if region != DEFAULT {
            assert!(
                !call.split_whitespace().any(|a| a == DEFAULT),
                "{why}: an AWS call names {DEFAULT}"
            );
        }
    }
    assert_eq!(
        w.tunnels(),
        [format!(
            "aws ssm start-session --region {region} --target {id} --document-name AWS-StartSSHSession --parameters portNumber=22"
        )],
        "{why}: the one tunnel"
    );
}

// ---------------------------------------------------------------------------------------------
// The tunnel, and the calls that come before it.
// ---------------------------------------------------------------------------------------------

#[test]
fn a_host_naming_another_region_gets_its_tunnel_and_every_call_there() {
    let w = World::new("other");
    w.seed(&registry(&[arm_host(Some(OTHER), Some(ARM_ID))]), None);
    let done = run(&w, ARM_ALIAS);
    assert_reached_in(&w, &done, ARM_ID, OTHER, "eu-west-3");
}

#[test]
fn a_host_with_no_region_gets_its_tunnel_and_every_call_in_us_east_2() {
    let w = World::new("none");
    w.seed(&registry(&[arm_host(None, Some(ARM_ID))]), None);
    let done = run(&w, ARM_ALIAS);
    assert_reached_in(&w, &done, ARM_ID, DEFAULT, "no region");
}

#[test]
fn a_host_naming_us_east_2_gets_its_tunnel_and_every_call_in_us_east_2() {
    let w = World::new("explicit");
    w.seed(&registry(&[arm_host(Some(DEFAULT), Some(ARM_ID))]), None);
    let done = run(&w, ARM_ALIAS);
    assert_reached_in(&w, &done, ARM_ID, DEFAULT, "us-east-2");
}

#[test]
fn a_lease_alias_reaches_a_host_in_another_region_there() {
    let w = World::new("lease");
    w.seed(
        &registry(&[arm_host(Some(OTHER), Some(ARM_ID))]),
        Some(lease_file(&[ready_lease("bbbbbbbb", 2, "linux/arm64")])),
    );
    let done = run(&w, &format!("agentspace-{PROJECT}-bbbbbbbb"));
    assert_reached_in(&w, &done, ARM_ID, OTHER, "a lease alias");
}

#[test]
fn two_hosts_of_one_project_are_each_reached_in_their_own_region() {
    let reg = registry(&[
        arm_host(Some(OTHER), Some(ARM_ID)),
        amd_host(None, Some(AMD_ID)),
    ]);
    let w = World::new("two-arm");
    w.seed(&reg, None);
    let done = run(&w, ARM_ALIAS);
    assert_reached_in(&w, &done, ARM_ID, OTHER, "the linux/arm64 host");
    let w = World::new("two-amd");
    w.seed(&reg, None);
    let done = run(&w, AMD_ALIAS);
    assert_reached_in(&w, &done, AMD_ID, DEFAULT, "the linux/amd64 host");
}

#[test]
fn a_hosts_missing_instance_id_is_read_from_its_stack_in_its_region_and_the_record_keeps_it() {
    let w = World::new("stack-read");
    w.seed(&registry(&[arm_host(Some(OTHER), None)]), None);
    let done = run(&w, ARM_ALIAS);
    assert_reached_in(&w, &done, NEW_ID, OTHER, "a stack read");
    let stacks: Vec<String> = w
        .aws_calls()
        .into_iter()
        .filter(|c| c.contains("cloudformation"))
        .collect();
    assert_eq!(stacks.len(), 1, "one stack is read");
    assert_eq!(regions_in(&stacks[0]), [OTHER], "the stack read's region");
    assert_eq!(
        w.registry_text(),
        registry(&[arm_host(Some(OTHER), Some(NEW_ID))]),
        "the record gains its instance_id and keeps its region right after its project"
    );
}

#[test]
fn a_record_naming_us_east_2_is_written_back_without_the_member_when_its_id_is_read() {
    let w = World::new("stack-read-explicit");
    w.seed(&registry(&[arm_host(Some(DEFAULT), None)]), None);
    let done = run(&w, ARM_ALIAS);
    assert_reached_in(&w, &done, NEW_ID, DEFAULT, "a stack read in us-east-2");
    assert_eq!(
        w.registry_text(),
        registry(&[arm_host(None, Some(NEW_ID))]),
        "the written record holds no region member"
    );
}
