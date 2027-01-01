//! #0743. The keeper alone runs this ignored test in one throwaway home
//! made by new-host-times. RFC 2119 keywords apply. Every lease MUST
//! already be released and its one 32 GiB disk seeded before this starts.
//! The keeper compares file hashes after the return and retires the host.
//! All child output goes to the keeper's capturing harness.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use agentspace_box::{SystemClock, instance_id_from_stack};
use agentspace_driver_ec2::limits::kept;
use agentspace_hosts::{HostKey, try_run_lock_keyed};
use agentspace_operator_api::{Aws, AwsError, Call, CallerLine, Context, Say};
use agentspace_run::Runner;
use agentspace_state::{now, parse_time};
use agentspace_sync::disks::HostDisks;
use agentspace_sync::disks_end::{End, Host, Mode, bring_back, end};
use serde_json::Value;

struct Quiet;
impl Say for Quiet {
    fn mode(&self) -> agentspace_operator_api::Mode {
        agentspace_operator_api::Mode::Person
    }
    fn progress(&self, _: &str, _: Option<CallerLine>) {}
    fn warning(&self, _: &str) {}
    fn detail(&self, _: &str) {}
}

/// Restrict even a mistaken end to the one source already checked. The
/// second round also permits pruning the one verified prior snapshot.
struct OneDisk<'a> {
    runner: &'a Runner,
    source: &'a str,
    prior: Option<&'a str>,
}

impl Aws for OneDisk<'_> {
    fn call(&self, call: &Call<'_>) -> Result<Value, AwsError> {
        match (call.service, call.operation) {
            ("cloudformation", "describe-stacks")
            | ("ec2", "describe-instances" | "describe-volumes" | "describe-snapshots") => (),
            ("ec2", "detach-volume" | "delete-volume" | "create-snapshot") => {
                assert!(
                    call.args
                        .windows(2)
                        .any(|p| p == ["--volume-id", self.source])
                );
            }
            ("ec2", "delete-snapshot") => {
                let prior = self
                    .prior
                    .expect("No snapshot deletion on the first return");
                assert!(call.args == ["--snapshot-id", prior]);
            }
            _ => panic!("Unexpected operation during the live end"),
        }
        self.runner.call(call)
    }
}

fn target(project: &str) -> (HostKey, &'static str) {
    let (platform, disk, suffix) = if let Some(n) = project.strip_prefix("v0614-arm-") {
        ("linux/arm64", "0743-proof", n)
    } else if let Some(n) = project.strip_prefix("v0614-win-") {
        ("windows/amd64", "D", n)
    } else {
        panic!("The live check needs a v0614 throwaway project")
    };
    assert!(matches!(
        suffix.as_bytes(),
        [b'0'..=b'9', b'0'..=b'9', b'a' | b'b']
    ));
    let key = HostKey::named(project, platform, format!("{}-tests", &project[1..]));
    assert!(key.is_valid());
    (key, disk)
}

#[test]
#[ignore = "The keeper runs this only on a seeded #0743 throwaway host"]
fn a_real_end_and_return() {
    round_trip(false);
}

#[test]
#[ignore = "The keeper repeats the Windows proof with a refreshed manifest"]
fn a_second_windows_return() {
    round_trip(true);
}

fn round_trip(second: bool) {
    let project = std::env::var("AGENTSPACE_TEST_PROJECT").expect("Test project");
    let (key, name) = target(&project);
    if second {
        assert!(key.platform == "windows/amd64");
    }
    let home = PathBuf::from(std::env::var_os("USERPROFILE").expect("Isolated home"));
    assert!(home.is_absolute() && home.ends_with(PathBuf::from("h").join(&project)));
    assert!(std::env::var_os("AGENTSPACE_STATE_DIR").is_none());
    let state = home.join(".agentspace");
    let operator = PathBuf::from(std::env::var_os("AGENTSPACE_TEST_OPERATOR").expect("Test build"));
    assert!(operator.is_absolute() && operator.ends_with("agentspace-operator.exe"));
    let runner = Runner::new(Context {
        home: home.clone(),
        local_app_data: std::env::var_os("LOCALAPPDATA").map(Into::into),
        system_root: std::env::var_os("SystemRoot").expect("System root").into(),
        nested: false,
    });
    let registry = agentspace_hosts::read(&home).unwrap_or_else(|_| panic!("Throwaway registry"));
    let [record] = registry.hosts.as_slice() else {
        panic!("Expected one throwaway host")
    };
    assert!(record.key() == key && record.stack == key.stack_name());
    let region = record.region();
    let stack = key.stack_name();
    let alias = key.operator_alias();
    let disks = HostDisks {
        after_end: None,
        aws: &runner,
        region,
        say: &Quiet,
        warned: &Cell::new(false),
        clock: &SystemClock::new(),
        remote: &runner,
        seam: agentspace_platforms::for_platform(&key.platform).expect("Known platform"),
        key: &key,
        alias: &alias,
        sign: &|| Ok(()),
    };
    let lock = || {
        try_run_lock_keyed(&home, &key)
            .ok()
            .flatten()
            .expect("Host lock")
    };
    let release = || {
        let _guard = agentspace_state::lock(&state).unwrap_or_else(|_| panic!("Lease lock"));
        let file = agentspace_state::read(&state).unwrap_or_else(|_| panic!("Lease file"));
        assert!(if second {
            file.leases.len() >= 2
        } else {
            file.leases.len() == 1
        });
        let due = file
            .leases
            .iter()
            .map(|lease| {
                assert!(agentspace_hosts::lease_key(lease) == key && lease.state == "released");
                lease
                    .released_at
                    .as_deref()
                    .and_then(parse_time)
                    .expect("Release time")
            })
            .max()
            .expect("At least one end");
        assert!(due <= now());
        due
    };
    let (source, prior, expected_end) = {
        let _lock = lock();
        let expected_end = release();
        let found = disks.read().unwrap_or_else(|_| panic!("Volume inventory"));
        let [disk] = found.as_slice() else {
            panic!("Expected one volume")
        };
        assert!(disk.name == name && disk.gib == 32 && disk.verified_tags);
        let rows =
            kept::read(&runner, region, &key).unwrap_or_else(|_| panic!("Snapshot inventory"));
        let prior = match (second, rows.as_slice()) {
            (false, []) => None,
            (true, [old])
                if old.state == "completed"
                    && old.gib == disk.gib
                    && old.name == name
                    && old.volume != disk.id
                    && old.end < expected_end =>
            {
                Some(old.id.clone())
            }
            _ => panic!("Unexpected previous generation"),
        };
        (disk.id.clone(), prior, expected_end)
    };
    let keep = BTreeSet::from([name.to_string()]);
    let start = Instant::now();
    loop {
        {
            let _lock = lock();
            let due = release();
            assert!(due == expected_end);
            let host = Host {
                key: &key,
                stack: &stack,
                home: &home,
                state_dir: &state,
                now: now(),
                aws: &OneDisk {
                    runner: &runner,
                    source: &source,
                    prior: prior.as_deref(),
                },
                region,
                aws_time: &|_| None,
            };
            let report = end(&host, End::Released(due), &keep, Mode::Real)
                .unwrap_or_else(|_| panic!("Disk end"));
            if report["state"] == "done" {
                assert!(disks.read().is_ok_and(|v| v.is_empty()));
                let saved = kept::read(&runner, region, &key)
                    .unwrap_or_else(|_| panic!("Snapshot inventory"));
                let [one] = saved.as_slice() else {
                    panic!("Expected one saved disk")
                };
                assert!(
                    one.state == "completed"
                        && one.gib == 32
                        && one.launch.as_deref().is_some_and(|v| v != "gone")
                        && one.volume == source
                        && one.end == due
                        && one.name == name
                );
                break;
            }
            assert!(report["state"] == "waiting", "Disk end held");
        }
        assert!(
            start.elapsed() < Duration::from_secs(1800),
            "Save timed out"
        );
        std::thread::sleep(Duration::from_secs(10));
    }
    println!("Saved one disk and verified the source volume was gone.");
    // The keeper's stopped-state check signed the certificate. A nested
    // start never sends a board token to the throwaway host.
    let up = Command::new(operator)
        .env("AGENTSPACE_NESTED", "1")
        .args([
            "up",
            "-Host",
            &key.operator_host(),
            "-Platform",
            &key.platform,
        ])
        .output()
        .unwrap_or_else(|_| panic!("Start the throwaway machine"));
    assert!(up.status.success(), "Throwaway host did not start");
    let _lock = lock();
    release();
    let id = instance_id_from_stack(&runner, region, &stack)
        .unwrap_or_else(|_| panic!("Stack instance"));
    let mut instance = disks
        .instance(&id)
        .unwrap_or_else(|_| panic!("Instance read"));
    let returned = bring_back(&disks, &mut instance, &[]).unwrap_or_else(|_| panic!("Disk return"));
    let [disk] = returned.as_slice() else {
        panic!("Expected one returned volume")
    };
    assert!(disk.id != source && disk.name == name && disk.gib == 32 && disk.verified_tags);
    assert!(
        disk.attachment
            .as_ref()
            .is_some_and(|a| a.instance == id && a.state == "attached")
    );
    println!("Restored and mounted one 32 GiB disk on {}.", key.platform);
}
