//! The whole program on what it starts a host for: a lease live at that moment (docs/operator.md,
//! The ProxyCommand; D171 G1 and G2, D172 K2 to K4), with the variables it reads from its real
//! environment.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! **It runs on a system that is not Windows**, so that the program's own order is checked where it
//! is built; `tests/proxy.rs` has the same cases on Windows. The AWS CLI is a stand-in shell script
//! named through the test seam, the home is a throwaway one, and the program is given no other
//! environment.
//!
//! **One test function runs every case, one after the other.** A script file that another thread
//! still held open for writing as it started a program could not be run, so nothing here MUST run at
//! the same time.

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const NO_LIVE_LEASE: &str = "agentspace: No lease is live for this host; it was not started, and no connection was opened. Create a new lease.";
const START_NOT_ALLOWED: &str = "agentspace: The host is not running, and this connection may not start it; no connection was opened.";
const STARTING: &str = "Starting the host...";
const READY: &str = "The host is ready.";

const HOST_ALIAS: &str = "agentspace-host.orchard";
const LEASE_ALIAS: &str = "agentspace-orchard-aaaaaaaa";

const REGISTRY: &str = r#"{"version":0,"hosts":[{"project":"orchard","stack":"agentspace-host-orchard","state":"ready","instance_id":"i-0123456789abcdef0"}]}
"#;

/// One lease of `orchard`'s `linux/arm64` host, `ready` until long after any run, or `released`.
fn leases(released: bool) -> String {
    let rest = if released {
        r#""expires_at":"2999-01-01T00:00:00Z","released_at":"2026-01-01T00:30:00Z""#
    } else {
        r#""expires_at":"2999-01-01T00:00:00Z","ssh":{"host_alias":"agentspace-orchard-aaaaaaaa","user":"ubuntu"}"#
    };
    let state = if released { "released" } else { "ready" };
    format!(
        "{{\"version\":0,\"leases\":[{{\"id\":\"aaaaaaaa-1111-4111-8111-111111111111\",\"project\":\"orchard\",\"state\":\"{state}\",\"platform\":\"linux/arm64\",\"profile\":\"base\",\"size\":\"small\",\"ttl_seconds\":3600,\"created_at\":\"2026-01-01T00:00:00Z\",{rest},\"driver\":\"ec2\"}}]}}\n"
    )
}

/// The stand-in AWS CLI: it logs each call's service and operation, answers for a host in the state
/// the file `state` names, and gives the tunnel one line. Its `ec2 wait` puts `after-wait.json`, when
/// there is one, in the lease state file's place, as a release would.
const AWS: &str = r#"#!/bin/sh
D=$(dirname "$0")
echo "$1 $2" >>"$D/calls.log"
case "$1 $2" in
"ec2 describe-instances")
  echo "{\"Reservations\":[{\"Instances\":[{\"State\":{\"Name\":\"$(cat "$D/state")\"},\"LaunchTime\":\"2020-01-01T00:00:00Z\"}]}]}" ;;
"ec2 wait")
  if test -e "$D/after-wait.json"; then mv "$D/after-wait.json" "$D/home/.agentspace/leases.json"; fi ;;
"ec2 start-instances") echo "{}" ;;
"ssm describe-instance-information") echo "{\"InstanceInformationList\":[{\"PingStatus\":\"Online\"}]}" ;;
"ssm send-command") echo "{\"Command\":{\"CommandId\":\"c-0123\"}}" ;;
"ssm get-command-invocation") echo "{\"Status\":\"Success\",\"StandardOutputContent\":\"patched\"}" ;;
"ssm start-session") echo TUNNEL ;;
*) exit 9 ;;
esac
"#;

/// A throwaway folder, removed when it drops, with the stand-in in it.
struct Root(PathBuf);

impl Root {
    fn new() -> Root {
        let root = std::env::temp_dir().join(format!(
            "agentspace-ssh-proxy-start-gate-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("home").join(".agentspace")).unwrap();
        let aws = root.join("aws");
        fs::write(&aws, AWS).unwrap();
        fs::set_permissions(&aws, fs::Permissions::from_mode(0o755)).unwrap();
        Root(root)
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// One case: how the home starts, what the `ec2 wait` leaves in the lease state file's place, and
/// the variables the program is given beside the test seam's.
/// `moved` gives the program `AGENTSPACE_STATE_DIR`, a folder beside the home, with the leases in it.
#[derive(Clone, Default)]
struct Case {
    moved: bool,
    alias: &'static str,
    state: &'static str,
    leases: Option<String>,
    after_wait: Option<String>,
    env: Vec<(&'static str, &'static str)>,
}

struct Seen {
    code: Option<i32>,
    stdout: String,
    stderr: String,
    calls: Vec<String>,
    /// The lines of `start.log` in the home, each without its time.
    logged: Vec<String>,
}

fn run(root: &Root, case: &Case) -> Seen {
    let dir = &root.0;
    let own_dir = dir.join("home").join(".agentspace");
    fs::write(own_dir.join("hosts.json"), REGISTRY).unwrap();
    let log = own_dir.join("start.log");
    let _ = fs::remove_file(&log);
    let moved = dir.join("moved-state");
    let _ = fs::remove_dir_all(&moved);
    fs::create_dir(&moved).unwrap();
    let state_dir = if case.moved { &moved } else { &own_dir };
    for (path, text) in [
        (state_dir.join("leases.json"), &case.leases),
        (dir.join("after-wait.json"), &case.after_wait),
    ] {
        let _ = fs::remove_file(&path);
        if let Some(text) = text {
            fs::write(&path, text).unwrap();
        }
    }
    fs::write(dir.join("state"), case.state).unwrap();
    let _ = fs::remove_file(dir.join("calls.log"));
    let home = dir.join("home");
    let out = Command::new(env!("CARGO_BIN_EXE_agentspace-ssh-proxy"))
        .arg(case.alias)
        .env_clear()
        .current_dir(dir)
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("SystemRoot", dir.join("no-system-root"))
        .env("AGENTSPACE_AWS_CMD", dir.join("aws"))
        .env("AGENTSPACE_SSH_CMD", dir.join("no-such-program"))
        .env("AGENTSPACE_SCP_CMD", dir.join("no-such-program"))
        .env("AGENTSPACE_TIMEZONE", "America/New_York")
        .envs(case.env.iter().copied())
        .envs(case.moved.then_some(("AGENTSPACE_STATE_DIR", &moved)))
        .stdin(Stdio::null())
        .output()
        .expect("Start agentspace-ssh-proxy");
    assert!(!moved.join("start.log").exists(), "The log moved");
    Seen {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        calls: fs::read_to_string(dir.join("calls.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect(),
        logged: fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            .map(|line| line.split_once(' ').expect("A time").1.to_string())
            .collect(),
    }
}

/// Exit 1, nothing on stdout, exactly `lines` on stderr, and exactly `calls`: no start, no tunnel,
/// and no line in `start.log`.
fn assert_refused(root: &Root, case: &Case, lines: &[&str], calls: &[&str], what: &str) {
    let seen = run(root, case);
    assert_eq!(seen.code, Some(1), "{what}: {}", seen.stderr);
    assert_eq!(seen.stdout, "", "{what}");
    let want: String = lines.iter().map(|l| format!("{l}\n")).collect();
    assert_eq!(seen.stderr, want, "{what}");
    assert_eq!(seen.calls, calls, "{what}");
    assert!(seen.logged.is_empty(), "{what}: {:?}", seen.logged);
}

/// Exit 0, the tunnel's bytes alone on stdout, exactly `lines` on stderr, and one start or none, with
/// a line in `start.log` for it that says what asked (D171 G3).
fn assert_connected(root: &Root, case: &Case, lines: &[&str], starts: usize, what: &str) {
    let seen = run(root, case);
    assert_eq!(seen.code, Some(0), "{what}: {}", seen.stderr);
    assert_eq!(seen.stdout, "TUNNEL\n", "{what}");
    let want: String = lines.iter().map(|l| format!("{l}\n")).collect();
    assert_eq!(seen.stderr, want, "{what}");
    let made = seen.calls.iter().filter(|c| *c == "ec2 start-instances");
    assert_eq!(made.count(), starts, "{what}: {:?}", seen.calls);
    assert_eq!(
        seen.calls.last().map(String::as_str),
        Some("ssm start-session"),
        "{what}"
    );
    let kind = if case.alias == HOST_ALIAS {
        "host"
    } else {
        "lease"
    };
    let nested = if case.env.contains(&("AGENTSPACE_NESTED", "1")) {
        "yes"
    } else {
        "no"
    };
    let line = format!(
        "host=orchard start asked program=agentspace-ssh-proxy alias={kind} nested={nested} above=-"
    );
    assert_eq!(seen.logged, vec![line; starts], "{what}");
}

#[test]
fn the_program_starts_a_host_only_for_a_live_lease() {
    let root = Root::new();
    let describe = ["ec2 describe-instances"];
    let live = Case {
        alias: HOST_ALIAS,
        state: "stopped",
        leases: Some(leases(false)),
        ..Case::default()
    };

    // A live lease starts the host, through its host alias and its lease alias.
    assert_connected(&root, &live, &[STARTING, READY], 1, "Host alias");
    let by_lease = Case {
        alias: LEASE_ALIAS,
        ..live.clone()
    };
    assert_connected(&root, &by_lease, &[STARTING, READY], 1, "Lease alias");

    // A host found `stopping` is started after its wait, with its one line.
    let stopping = Case {
        state: "stopping",
        ..live.clone()
    };
    assert_connected(&root, &stopping, &[STARTING, READY], 1, "Stopping");

    // AGENTSPACE_STATE_DIR moves the leases, and not the log. (plant st12-state-dir)
    let moved = Case {
        moved: true,
        ..live.clone()
    };
    assert_connected(&root, &moved, &[STARTING, READY], 1, "Moved state folder");

    // No live lease starts nothing. (plant sl1-no-lease)
    for (what, file) in [("No file", None), ("Released", Some(leases(true)))] {
        for state in ["stopped", "stopping"] {
            let case = Case {
                state,
                leases: file.clone(),
                ..live.clone()
            };
            assert_refused(&root, &case, &[NO_LIVE_LEASE], &describe, what);
        }
    }

    // #0467: the lease is released while the connection waits for the host to stop.
    // (plant sl2-after-wait)
    for alias in [HOST_ALIAS, LEASE_ALIAS] {
        let case = Case {
            alias,
            state: "stopping",
            after_wait: Some(leases(true)),
            ..live.clone()
        };
        assert_refused(
            &root,
            &case,
            &[STARTING, NO_LIVE_LEASE],
            &["ec2 describe-instances", "ec2 wait"],
            "Released during the wait",
        );
    }

    // AGENTSPACE_NO_START, read from the program's environment, comes before the leases and before
    // AGENTSPACE_NESTED. (plant sl5-no-start-nested) (plant sl11-no-start)
    for env in [
        vec![("AGENTSPACE_NO_START", "1")],
        vec![("AGENTSPACE_NO_START", "1"), ("AGENTSPACE_NESTED", "1")],
    ] {
        let case = Case {
            env,
            ..live.clone()
        };
        assert_refused(&root, &case, &[START_NOT_ALLOWED], &describe, "No start");
    }
    let empty = Case {
        env: vec![("AGENTSPACE_NO_START", "")],
        ..live.clone()
    };
    assert_connected(&root, &empty, &[STARTING, READY], 1, "Empty no start");

    // A nested connection needs no lease. (plant sl7-nested)
    let nested = Case {
        leases: None,
        env: vec![("AGENTSPACE_NESTED", "1")],
        ..live.clone()
    };
    assert_connected(&root, &nested, &[STARTING, READY], 1, "Nested");

    // A running host is reached with no lease, and with AGENTSPACE_NO_START.
    let running = Case {
        state: "running",
        leases: None,
        env: vec![("AGENTSPACE_NO_START", "1")],
        ..live
    };
    assert_connected(&root, &running, &[READY], 0, "Running");
}
