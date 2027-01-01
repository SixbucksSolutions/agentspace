//! Fast scratch through the lease CLI (D257 F2 to F6 and D258 P4, #0710).
//! Each run uses a throwaway home and stand-ins for AWS and SSH.

mod common;
#[path = "common/fake_driver.rs"]
mod fake_driver;
#[path = "common/lab.rs"]
mod lab;

use agentspace_driver_api::Placed;
use agentspace_hosts::{HostKey, SetupCause, host_dir_keyed, write_run_note};
use fake_driver::{Call, Handle};
use lab::{ID1, Lab, Rec, schema_problems};
use serde_json::{Value, json};
use std::{fs, process::Stdio};

const PROJECT: &str = "swimcoach";
const PLAN: &str = r#"{"turns":[{"name":"T01","stories":[{"name":"S01","subagents":[
    {"name":"a","model":"Opus","effort":"high"},{"name":"b","model":"Opus","effort":"high"},
    {"name":"c","model":"Opus","effort":"high"}]}]}]}"#;
const LINUX_WORDS: &str = "Fast scratch at /data/fast-scratch is empty at every start of the host.";
const WINDOWS_WORDS: &str = "Fast scratch at S: is empty at every start of the host.";

fn lab_with_pending_driver() -> (Lab, Handle) {
    let (mut lab, driver) = Lab::with_fake();
    lab.set_var("AGENTSPACE_PROXY_COMMAND", "unused-proxy --stdio");
    driver.script_place(Ok(Placed::Pending));
    (lab, driver)
}

fn create(lab: &Lab, platform: &str, options: &[&str]) -> lab::Ran {
    lab.run(
        &[
            &[
                "lease",
                "create",
                "--host",
                "architect",
                "--project",
                PROJECT,
                "--platform",
                platform,
            ][..],
            options,
        ]
        .concat(),
    )
}

fn read_lease(run: &lab::Ran) -> Value {
    assert_eq!(run.code, 0, "The lease command exits successfully");
    let doc = serde_json::from_slice(&run.stdout).expect("Stdout holds a lease document");
    assert!(schema_problems("lease.output.schema.json", &doc).is_empty());
    doc
}

#[test]
fn create_with_a_plan_passes_fast_scratch_and_keeps_the_plans_size_and_memory() {
    let (lab, driver) = lab_with_pending_driver();
    fs::write(lab.cwd.join("plan.json"), PLAN).expect("The plan fixture can be written");
    let run = create(
        &lab,
        "linux/amd64",
        &[
            "--ephemeral-local-nvme",
            "--plan",
            "plan.json",
            "--memory",
            "32",
            "--disk",
            "build-cache:64",
        ],
    );
    let lease = read_lease(&run);
    assert_eq!(lease["fast_scratch"], true);
    assert_eq!(lease["state"], "pending");
    assert_eq!(lease["size"], "m");
    assert_eq!(lease["sized_for"]["turn"], "T01");
    assert_eq!(lease["sized_for"]["agents"], 4);
    assert_eq!(
        lease["disks"],
        json!([{ "name": "build-cache", "gib": 64 }])
    );
    let calls = driver.calls();
    let [
        Call::Place {
            fast_scratch,
            size,
            memory_gib,
            disks,
            ..
        },
    ] = calls.as_slice()
    else {
        panic!("Create asks the driver once");
    };
    assert!(*fast_scratch);
    assert_eq!(size, "m");
    assert_eq!(*memory_gib, Some(32));
    assert_eq!(disks, &[(String::from("build-cache"), 64)]);
    assert_eq!(
        run.said,
        format!(
            "That request is parsed as CPU: 4, mem: 32 GiB, OS: linux, arch: amd64, GPU: none. Host architect of swimcoach is new, and is made for this lease. {LINUX_WORDS}\n"
        )
    );
    assert!(run.stderr.is_empty());
}

#[test]
fn create_with_resident_or_gpu_passes_fast_scratch_and_prints_the_platforms_path() {
    for (platform, options, member, value, words) in [
        (
            "linux/arm64",
            ["--size", "m", "--resident", "--ephemeral-local-nvme"].as_slice(),
            "resident",
            json!(true),
            LINUX_WORDS,
        ),
        (
            "windows/amd64",
            ["--size", "xl", "--gpu", "l4", "--ephemeral-local-nvme"].as_slice(),
            "gpu",
            json!("l4"),
            WINDOWS_WORDS,
        ),
    ] {
        let (lab, driver) = lab_with_pending_driver();
        let run = create(&lab, platform, options);
        let lease = read_lease(&run);
        assert_eq!(lease[member], value);
        assert_eq!(lease["fast_scratch"], true);
        assert!(matches!(
            driver.calls().as_slice(),
            [Call::Place {
                fast_scratch: true,
                ..
            }]
        ));
        assert_eq!(run.said.lines().count(), 1);
        assert!(run.said.trim_end().ends_with(words));
        assert!(run.stderr.is_empty());
    }
}

#[test]
fn a_plain_create_keeps_its_reading_and_omits_fast_scratch() {
    let (lab, driver) = lab_with_pending_driver();
    let run = create(&lab, "linux/amd64", &["--size", "m"]);
    let plain = read_lease(&run);
    assert!(plain.get("fast_scratch").is_none());
    assert!(matches!(
        driver.calls().as_slice(),
        [Call::Place {
            fast_scratch: false,
            ..
        }]
    ));
    assert_eq!(
        run.said,
        "That request is parsed as CPU: 4, mem: 8 GiB, OS: linux, arch: amd64, GPU: none. Host architect of swimcoach is new, and is made for this lease.\n"
    );
    assert!(run.stderr.is_empty());
}

#[test]
fn the_old_switch_requests_the_same_disk_and_warns_once_unless_quiet() {
    for quiet in [None, Some("-q"), Some("--quiet")] {
        let (lab, _) = lab_with_pending_driver();
        let mut options = vec!["--size", "xl", "--gpu", "l4", "--FAST-SCRATCH"];
        options.extend(quiet);
        let run = create(&lab, "windows/amd64", &options);
        assert_eq!(read_lease(&run)["fast_scratch"], true);
        if quiet.is_some() {
            assert!(run.said.is_empty() && run.stderr.is_empty());
        } else {
            assert!(run.said.trim_end().ends_with(WINDOWS_WORDS));
            assert!(!run.said.contains("no extra cost"));
            assert_eq!(
                run.stderr,
                b"--fast-scratch is now called --ephemeral-local-nvme. The old word works for this release alone.\n"
            );
        }
    }
}

#[test]
fn a_gpu_machine_offers_the_disk_without_asking_for_it() {
    for quiet in [false, true] {
        let (lab, driver) = lab_with_pending_driver();
        let mut options = vec!["--size", "xl", "--gpu", "l40s"];
        if quiet {
            options.push("-q");
        }
        let run = create(&lab, "windows/amd64", &options);
        assert!(read_lease(&run).get("fast_scratch").is_none());
        assert!(matches!(
            driver.calls().as_slice(),
            [Call::Place {
                fast_scratch: false,
                ..
            }]
        ));
        assert_eq!(run.said.lines().count(), usize::from(!quiet));
        assert_eq!(
            run.said
                .contains("NVMe disk at no extra cost. Add --ephemeral-local-nvme"),
            !quiet
        );
        assert!(run.stderr.is_empty());
    }
}

#[test]
fn the_flag_rejects_values_duplicates_and_both_names_before_asking_the_driver() {
    const NEW: &str = "--ephemeral-local-nvme";
    const OLD: &str = "--fast-scratch";
    for (flags, field) in [
        (&["--ephemeral-local-nvme=true"][..], NEW),
        (&[NEW, NEW], NEW),
        (&["--fast-scratch="], OLD),
        (&[OLD, OLD], OLD),
        (&[OLD, NEW], NEW),
        (&[NEW, "--Fast-Scratch"], NEW),
    ] {
        for resize in [false, true] {
            let (lab, driver) = lab_with_pending_driver();
            let run = if resize {
                lab.run(&[&["lease", "resize", ID1, "--size", "m"][..], flags].concat())
            } else {
                create(&lab, "linux/amd64", &[&["--size", "m"][..], flags].concat())
            };
            assert_eq!(run.code, 2);
            assert!(run.stdout.is_empty() && run.said.is_empty());
            let mut doc: Value =
                serde_json::from_slice(&run.stderr).expect("Stderr holds an error");
            assert!(schema_problems("error.output.schema.json", &doc).is_empty());
            assert_eq!(doc["code"], "usage");
            assert_eq!(doc["field"], &field[2..]);
            doc["code"] = json!("invalid_value");
            assert!(!schema_problems("error.output.schema.json", &doc).is_empty());
            assert!(driver.calls().is_empty());
            assert!(lab.state_bytes().is_none());
        }
    }
}

#[test]
fn the_create_schema_accepts_the_switch_and_reserves_the_disk_name() {
    let valid = |doc: &Value| schema_problems("lease-create.input.schema.json", doc).is_empty();
    let mut request = json!({
        "project": PROJECT, "host": "architect", "platform": "linux/amd64", "size": "m",
        "disks": [{"name": "build-cache", "gib": 64}],
    });
    assert!(valid(&request));
    for switch in [json!(false), json!(null), json!(true)] {
        request["fast_scratch"] = switch;
        assert!(valid(&request));
    }
    request["fast_scratch"] = json!("true");
    assert!(!valid(&request));
    request["fast_scratch"] = json!(true);
    for name in ["fast-scratch", " Fast-Scratch "] {
        request["disks"][0]["name"] = json!(name);
        assert!(!valid(&request));
    }
}

#[test]
fn disk_rejects_the_reserved_name_with_the_flag_to_use_instead() {
    for disk in ["fast-scratch:128", "FAST-SCRATCH:128"] {
        let (lab, driver) = lab_with_pending_driver();
        let run = create(&lab, "linux/amd64", &["--size", "m", "--disk", disk]);
        assert_eq!(run.code, 2);
        assert!(run.stdout.is_empty());
        let doc: Value = serde_json::from_slice(&run.stderr).expect("Stderr holds an error");
        assert_eq!(doc["field"], "disk");
        assert_eq!(
            doc["message"],
            format!(
                "Disk '{disk}' uses the name reserved for --ephemeral-local-nvme. Give --ephemeral-local-nvme without a size."
            )
        );
        assert!(driver.calls().is_empty());
        assert!(lab.state_bytes().is_none());
    }
}

#[test]
fn no_capacity_advice_depends_on_what_the_waiting_lease_asked_for() {
    for (fast_scratch, gpu, platform, instance_type) in [
        (false, None, "linux/arm64", "c9gd.xlarge"),
        (true, None, "linux/arm64", "c9gd.xlarge"),
        (true, Some("l4"), "windows/amd64", "g6.4xlarge"),
    ] {
        let mut cmd = common::command(&common::args(&["lease", "get", ID1]));
        let home = common::run_home_of(&cmd).expect("This command has a throwaway home");
        let state = home.join(".agentspace");
        cmd.stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env("LOCALAPPDATA", home.join("local"))
            .env("APPDATA", home.join("roaming"))
            .env("AWS_CONFIG_FILE", home.join("aws-config"))
            .env("AWS_SHARED_CREDENTIALS_FILE", home.join("aws-credentials"))
            .env(
                "AGENTSPACE_PROVISION_CMD",
                home.join("no-provision-program"),
            );

        let key = HostKey::new(PROJECT, platform);
        let mut record = Rec::pending(ID1, PROJECT).driver(Some("ec2"));
        record.platform = platform.into();
        if gpu.is_some() {
            record.profile = "agent-windows".into();
            record.size = "xl".into();
        }
        let mut record = record.record();
        if let Some(gpu) = gpu {
            record["gpu"] = json!(gpu);
        }
        if fast_scratch {
            record["fast_scratch"] = json!(true);
        }
        fs::write(
            state.join("leases.json"),
            format!("{}\n", json!({"version": 0, "leases": [record]})),
        )
        .expect("The pending lease can be seeded");
        let now = agentspace_state::now();
        fs::write(
            state.join("hosts.json"),
            format!(
                "{}\n",
                json!({"version": 0, "hosts": [{
                    "project": PROJECT,
                    "platform": platform,
                    "stack": key.stack_name(),
                    "state": "ready",
                    "instance_type": instance_type,
                    "last_attempt_at": agentspace_state::format_time(now),
                }]})
            ),
        )
        .expect("The host registry can be seeded");
        fs::create_dir_all(host_dir_keyed(&home, &key)).expect("The host folder can be made");
        write_run_note(
            &home,
            &key,
            SetupCause::NoCapacity {
                instance_type: instance_type.into(),
                zones: vec!["us-east-2a".into()],
            },
            now,
        )
        .expect("The failed run can be seeded");

        let run = common::run_command(cmd);
        assert_eq!(run.status, Some(0));
        let lease: Value = serde_json::from_slice(&run.stdout).expect("Stdout holds the lease");
        assert_eq!(lease["state"], "pending");
        let warning = std::str::from_utf8(&run.stderr).expect("The warning is UTF-8");
        assert_eq!(warning.lines().count(), 1);
        assert!(warning.contains(&format!(
            "AWS has no {instance_type} host free in us-east-2a"
        )));
        assert_eq!(
            warning.contains("The same lease without --ephemeral-local-nvme may have room."),
            fast_scratch && gpu.is_none()
        );
    }
}
