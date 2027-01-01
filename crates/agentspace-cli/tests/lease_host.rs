//! The hostname on a lease, from the command line to the last release (D259 H1 to H3, H5, H7,
//! H15 and #0723). The registry belongs to the throwaway home even when the lease state moves.

mod common;
#[path = "common/fake_driver.rs"]
mod fake_driver;
#[path = "common/lab.rs"]
mod lab;

use agentspace_driver_api::{Placed, Reason};
use common::aws_stand_in::{AWS_VAR, AwsStandIn};
use lab::{ID1, ID2, Lab, Ran, Rec, schema_problems};
use serde_json::{Value, json};
use std::{fs, process::Stdio};

const CREATE: &[&str] = &["lease", "create", "--project", "demo"];
const MACHINE: &[&str] = &["--platform", "linux/arm64", "--size", "m"];
const READING: &str =
    "That request is parsed as CPU: 4, mem: 8 GiB, OS: linux, arch: arm64, GPU: none.";
const EXAMPLE: &str = "As in: agentspace lease create --project demo --host architect --platform linux/arm64 --size m";

fn architect() -> Value {
    json!({"project":"demo","stack":"agentspace-host-demo","state":"ready"})
}

fn desktop() -> Value {
    json!({"project":"demo","platform":"windows/amd64",
        "stack":"agentspace-windows-amd64-host-demo","state":"ready"})
}

fn build() -> Value {
    json!({"project":"demo","host":"build","stack":"agentspace-host-demo--build","state":"creating"})
}

fn registry(lab: &Lab, hosts: &[Value]) {
    let dir = lab.home.join(".agentspace");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("hosts.json"),
        json!({"version":0,"hosts":hosts}).to_string(),
    )
    .unwrap();
    assert!(
        agentspace_hosts::read(&lab.home).is_ok(),
        "Invalid test registry"
    );
}

#[track_caller]
fn error(run: &Ran, code: &str, field: &str) -> String {
    assert_eq!(run.code, 2);
    assert!(run.stdout.is_empty());
    let e: Value = serde_json::from_slice(&run.stderr).expect("One error on stderr");
    assert!(schema_problems("error.output.schema.json", &e).is_empty());
    assert_eq!(e["code"], code);
    assert_eq!(e["field"], field);
    e["message"].as_str().unwrap().to_owned()
}

#[test]
fn help_requires_host_immediately_after_project() {
    let run = Lab::new().run(&["lease", "create", "--help"]);
    assert_eq!(run.code, 0);
    let text = std::str::from_utf8(&run.stdout).unwrap();
    assert!(text.starts_with("Usage: agentspace lease create [--project <name>] --host <name>"));
    let mut options = text
        .lines()
        .filter_map(|line| line.strip_prefix("  "))
        .filter(|line| line.starts_with("--"));
    let project = options
        .next()
        .unwrap()
        .strip_prefix("--project <name>")
        .unwrap();
    assert!(project.trim_start().starts_with("Required on the laptop."));
    let host = options
        .next()
        .unwrap()
        .strip_prefix("--host <name>")
        .unwrap();
    assert!(host.trim_start().starts_with("Required even with --yes."));
}

#[test]
fn no_host_lists_this_projects_hosts_by_name_and_precedes_missing_partners_and_defaults() {
    let other = json!({"project":"other","stack":"agentspace-host-other","state":"ready"});
    for (hosts, sentence) in [
        (vec![other.clone()], "demo has no host yet. "),
        (vec![architect()], "demo has architect (linux/arm64). "),
        (
            vec![desktop(), architect()],
            "demo has architect (linux/arm64) and gpu-desktop (windows/amd64). ",
        ),
        (
            vec![desktop(), other, build(), architect()],
            "demo has architect (linux/arm64), build (linux/arm64) and gpu-desktop (windows/amd64). ",
        ),
        (vec![], ""),
    ] {
        let (lab, driver) = Lab::with_fake();
        registry(&lab, &hosts);
        if hosts.is_empty() {
            fs::write(lab.home.join(".agentspace/hosts.json"), b"{").unwrap();
        }
        let expected = format!(
            "No lease was made: name its host with --host, by what the host is for. {sentence}{EXAMPLE}"
        );
        for rest in [MACHINE, &["--yes"], &["--force"], &["--epic", "23"], &[]] {
            let run = lab.run(&[CREATE, rest].concat());
            assert!(run.said.is_empty());
            assert_eq!(error(&run, "usage", "host"), expected);
            assert!(driver.calls().is_empty());
            assert!(lab.state_bytes().is_none());
        }
    }
}

#[test]
fn a_missing_project_wins_and_a_missing_value_or_repeated_host_is_usage() {
    let (lab, driver) = Lab::with_fake();
    error(&lab.run(&["lease", "create", "--yes"]), "usage", "project");
    for rest in [&["--host"][..], &["--host", "build", "--host=architect"]] {
        let run = lab.run(&[CREATE, MACHINE, rest].concat());
        error(&run, "usage", "host");
    }
    assert!(driver.calls().is_empty());
    assert!(lab.state_bytes().is_none());
}

#[test]
fn the_example_uses_the_first_listed_host_and_a_size_its_platform_takes() {
    for (hosts, expected) in [
        (
            vec![desktop()],
            "gpu-desktop --platform windows/amd64 --size l",
        ),
        (
            vec![desktop(), build()],
            "build --platform linux/arm64 --size m",
        ),
    ] {
        let lab = Lab::new();
        registry(&lab, &hosts);
        let message = error(&lab.run(CREATE), "usage", "host");
        assert!(message.ends_with(&format!(
            "As in: agentspace lease create --project demo --host {expected}"
        )));
    }
}

#[test]
fn an_invalid_name_explains_the_form_and_gives_an_example_without_placing_a_lease() {
    let (lab, driver) = Lab::with_fake();
    for name in [
        "host-001",
        "win-01",
        "0789",
        "0789-01",
        "build--test",
        "BUILD",
        "build ",
    ] {
        let run = lab.run(&[CREATE, MACHINE, &["--host", name, "--yes"]].concat());
        let message = error(&run, "invalid_value", "host");
        assert!(message.contains("architect") && message.contains("3 to 30"));
        assert!(run.said.is_empty());
        assert!(driver.calls().is_empty());
        assert!(lab.state_bytes().is_none());
    }
}

#[test]
fn project_create_rejects_the_stack_separator_without_writing_the_project_list() {
    let lab = Lab::new();
    let run = lab.run(&[
        "project",
        "create",
        "build--test",
        "--repository",
        "Example/demo",
    ]);
    error(&run, "invalid_value", "project");
    assert!(!lab.home.join(".agentspace/projects.json").exists());
}

#[test]
fn the_reading_identifies_the_exact_host_before_fast_scratch_and_quiet_omits_both() {
    let (lab, _) = Lab::with_fake();
    registry(&lab, &[architect(), build()]);
    for (host, words) in [
        ("architect", "is there already."),
        ("build", "is there already."),
        ("0789-win-test-01", "is new, and is made for this lease."),
    ] {
        let mut line = [CREATE, MACHINE, &["--host", host, "--ephemeral-local-nvme"]].concat();
        let run = lab.run(&line);
        assert_eq!(run.code, 0);
        assert_eq!(
            run.said,
            format!(
                "{READING} Host {host} of demo {words} Fast scratch at /data/fast-scratch is empty at every start of the host.\n"
            )
        );
        line.push("--quiet");
        let quiet = lab.run(&line);
        assert_eq!(quiet.code, 0);
        assert!(quiet.said.is_empty());
        assert!(quiet.stderr.is_empty());
    }
}

#[test]
fn the_refusal_of_implicit_defaults_quotes_the_reading_including_the_host() {
    let (lab, driver) = Lab::with_fake();
    let run = lab.run(&[CREATE, &["--host=build", "--size", "m"]].concat());
    assert!(run.said.is_empty());
    assert!(error(&run, "usage", "platform").contains(&format!(
        "{READING} Host build of demo is new, and is made for this lease."
    )));
    assert!(driver.calls().is_empty());
    assert!(lab.state_bytes().is_none());
}

/// Check order on JSON parsed straight from the file or stream, with `serde_json`'s `preserve_order`.
#[track_caller]
fn after_project(doc: &Value) {
    let mut keys = doc.as_object().unwrap().keys();
    assert!(keys.any(|key| key == "project"));
    assert_eq!(keys.next().map(String::as_str), Some("host"));
}

#[track_caller]
fn names(doc: &Value, host: &str) {
    assert_eq!(doc["project"], "demo");
    assert_eq!(doc["host"], host);
    after_project(doc);
}

#[track_caller]
fn lease(run: &Ran) -> Value {
    assert_eq!(run.code, 0);
    let doc: Value = serde_json::from_slice(&run.stdout).expect("One lease document");
    assert!(schema_problems("lease.output.schema.json", &doc).is_empty());
    doc
}

#[test]
fn a_lease_names_its_host_in_every_document_and_record_and_an_old_one_never_gains_a_name() {
    for host in ["architect", "build"] {
        let (mut lab, _) = Lab::with_fake();
        let _ssh = lab.quiet_ssh();
        lab.seed(&[Rec::ready(ID1, "demo")]);
        lab.script_ids(&[ID2]);
        let run = lab.run(&[CREATE, MACHINE, &["--host", host]].concat());
        let created = lease(&run);
        names(&created, host);
        assert_eq!(created["state"], "ready");
        names(&lab.record_of(ID2).unwrap(), host);
        assert!(lab.record_of(ID1).unwrap().get("host").is_none());

        for command in ["get", "renew", "touch", "release", "release"] {
            let new = lease(&lab.run(&["lease", command, ID2]));
            let legacy = lease(&lab.run(&["lease", command, ID1]));
            names(&new, host);
            names(&lab.record_of(ID2).unwrap(), host);
            assert!(legacy.get("host").is_none());
            assert!(lab.record_of(ID1).unwrap().get("host").is_none());

            let run = lab.run(&["lease", "list", "--all", "--project", "demo"]);
            assert_eq!(run.code, 0);
            let list: Value = serde_json::from_slice(&run.stdout).unwrap();
            assert!(schema_problems("lease-list.output.schema.json", &list).is_empty());
            let entries = list["leases"].as_array().unwrap();
            assert_eq!(entries.len(), 2);
            names(entries.iter().find(|r| r["id"] == ID2).unwrap(), host);
            assert!(
                entries
                    .iter()
                    .find(|r| r["id"] == ID1)
                    .unwrap()
                    .get("host")
                    .is_none()
            );
        }
    }
}

#[test]
fn pending_and_unsatisfiable_leases_keep_the_host_including_each_platforms_original_name() {
    for (platform, host) in [
        ("linux/arm64", "architect"),
        ("linux/amd64", "architect-amd64"),
        ("windows/amd64", "gpu-desktop"),
        ("windows/amd64", "0660-win-11"),
    ] {
        let reason = Reason {
            code: "no_capacity",
            message: "No capacity for this host.".to_owned(),
        };
        for (placement, state) in [
            (Placed::Pending, "pending"),
            (
                Placed::Unsatisfiable {
                    reasons: vec![reason],
                },
                "unsatisfiable",
            ),
        ] {
            let (mut lab, driver) = Lab::with_fake();
            lab.script_ids(&[ID1]);
            driver.script_place(Ok(placement));
            let run = lab.run(
                &[
                    CREATE,
                    &["--host", host, "--platform", platform, "--size", "l"],
                ]
                .concat(),
            );
            let created = lease(&run);
            assert_eq!(created["state"], state);
            names(&created, host);
            names(&lab.record_of(ID1).unwrap(), host);
            names(&lease(&lab.run(&["lease", "get", ID1])), host);
        }
    }
}

#[test]
fn a_different_project_or_dead_lease_does_not_reserve_a_name_across_platforms() {
    for previous in [
        Rec::ready(ID1, "other"),
        Rec::expired(ID1, "demo"),
        Rec::released(ID1, "demo"),
        Rec::unsatisfiable(ID1, "demo"),
    ] {
        let (lab, driver) = Lab::with_fake();
        lab.seed(&[previous]);
        driver.script_place(Ok(Placed::Pending));
        let run = lab.run(
            &[
                CREATE,
                &[
                    "--host",
                    "architect",
                    "--platform",
                    "windows/amd64",
                    "--size",
                    "l",
                ],
            ]
            .concat(),
        );
        let created = lease(&run);
        names(&created, "architect");
        assert_eq!(created["platform"], "windows/amd64");
        assert_eq!(lab.records().len(), 2);
    }
}

#[test]
fn an_unsupported_request_cannot_take_a_name_registered_during_placement() {
    let (lab, driver) = Lab::with_fake();
    registry(&lab, &[]);
    let file = lab.home.join(".agentspace/hosts.json");
    driver.set_probe(std::sync::Arc::new(move |_| {
        fs::write(&file, json!({"version":0,"hosts":[desktop()]}).to_string()).unwrap();
        String::new()
    }));
    driver.script_place(Ok(Placed::Unsatisfiable {
        reasons: vec![Reason {
            code: "unsupported_size",
            message: "Size is unsupported.".into(),
        }],
    }));
    let run = lab.run(
        &[
            CREATE,
            &[
                "--host",
                "gpu-desktop",
                "--platform",
                "linux/arm64",
                "--size",
                "xxl",
            ],
        ]
        .concat(),
    );
    assert!(error(&run, "invalid_value", "host").contains("windows/amd64"));
    assert!(lab.state_bytes().is_none());
}

#[test]
fn a_place_that_finds_a_name_conflict_under_the_lock_makes_no_lease() {
    let (lab, driver) = Lab::with_fake();
    let message = "Host build of demo already uses windows/amd64.";
    driver.script_place(Ok(Placed::InvalidHost {
        message: message.to_owned(),
    }));
    let run = lab.run(&[CREATE, MACHINE, &["--host", "build"]].concat());
    assert_eq!(error(&run, "invalid_value", "host"), message);
    assert!(lab.state_bytes().is_none());
}

#[test]
fn the_v3_request_schema_requires_the_host_after_project_and_checks_the_name() {
    let text =
        fs::read(common::repo_root().join("schemas/lease-create.input.schema.json")).unwrap();
    let schema: Value = serde_json::from_slice(&text).unwrap();
    assert!(schema["$id"].as_str().unwrap().contains("/v3/"));
    after_project(&schema["properties"]);
    let validator = jsonschema::draft202012::new(&schema).unwrap();
    assert!(!validator.is_valid(&json!({"project":"demo"})));
    assert!(!validator.is_valid(&json!({"project":"demo","host":null})));
    for name in [
        "architect",
        "0660-win-11",
        "0789-win-test-01",
        "123456-host",
        "api",
    ] {
        assert!(
            validator.is_valid(&json!({"project":"demo","host":name})),
            "{name}"
        );
    }
    for name in [
        "ab",
        "Build",
        "build ",
        "build--cache",
        "win-01",
        "1234567-host",
        "0789-01",
        "host-001",
        "tmp",
        &"b".repeat(31),
    ] {
        assert!(
            !validator.is_valid(&json!({"project":"demo","host":name})),
            "{name}"
        );
    }
}

/// The built CLI and its EC2 driver, with the lab's independent registry and lease folders.
/// A sign-in, if needed, goes to a stand-in. No provisioner is available in this home.
fn binary(lab: &Lab, rest: &[&str]) -> common::Run {
    let dir = lab.home.join(".agentspace");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("projects.json"),
        json!({"version":0,"projects":[{
            "name":"demo","approved":"2026-11-26","platforms":[
                {"platform":"linux/arm64","approved":"2026-11-26"},
                {"platform":"windows/amd64","approved":"2026-11-26"}
            ]
        }]})
        .to_string(),
    )
    .unwrap();
    let temp = tempfile::tempdir_in(&lab.root).unwrap();
    let aws = AwsStandIn::works(&temp.path().join("aws"));
    let mut cmd = common::command(&common::args(&[CREATE, rest].concat()));
    cmd.stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("USERPROFILE", &lab.home)
        .env("HOME", &lab.home)
        .env("LOCALAPPDATA", lab.home.join("local"))
        .env("APPDATA", lab.home.join("roaming"))
        .env("AWS_CONFIG_FILE", lab.home.join("aws-config"))
        .env(
            "AWS_SHARED_CREDENTIALS_FILE",
            lab.home.join("aws-credentials"),
        )
        .env(AWS_VAR, aws.value())
        .env("AGENTSPACE_STATE_DIR", &lab.state)
        .env("AGENTSPACE_SSH_DIR", &lab.ssh)
        .env("AGENTSPACE_PROXY_COMMAND", "unused-proxy --stdio")
        .env("AGENTSPACE_PROVISION_CMD", lab.home.join("no-provisioner"));
    common::run_command(cmd)
}

#[track_caller]
fn wrong_platform(lab: &Lab, rest: &[&str], expected: &str) {
    let before = lab.state_bytes();
    let registry = lab.home.join(".agentspace/hosts.json");
    let hosts = fs::read(&registry).ok();
    let run = binary(lab, rest);
    assert_eq!(run.status, Some(2));
    assert!(run.stdout.is_empty());
    let e: Value = serde_json::from_slice(&run.stderr).unwrap();
    assert_eq!(e["code"], "invalid_value");
    assert_eq!(e["field"], "host");
    assert!(e["message"].as_str().unwrap().contains(expected));
    assert!(before == lab.state_bytes(), "A lease changed");
    assert!(hosts == fs::read(registry).ok(), "A host changed");
}

#[test]
fn the_registered_platform_conflicting_with_an_explicit_or_default_platform_is_an_error() {
    let lab = Lab::new();
    registry(&lab, &[desktop(), build()]);
    wrong_platform(&lab, &["--host", "gpu-desktop", "--yes"], "windows/amd64");
    wrong_platform(
        &lab,
        &[
            "--host",
            "build",
            "--platform",
            "windows/amd64",
            "--size",
            "l",
        ],
        "linux/arm64",
    );
}

#[test]
fn even_without_a_registry_a_live_lease_holds_its_hosts_name_on_its_platform() {
    let now = agentspace_state::now();
    for lease in [
        Rec::ready(ID1, "demo").expiring(now + 1800),
        Rec::pending(ID1, "demo"),
    ] {
        for host in ["build", "architect"] {
            let lab = Lab::new();
            let mut record = lease.clone().created(now - 60).driver(Some("ec2")).record();
            if host == "build" {
                record["host"] = json!(host);
            }
            lab.seed_value(&json!({"version":0,"leases":[record]}));
            wrong_platform(
                &lab,
                &["--host", host, "--platform", "windows/amd64", "--size", "l"],
                "linux/arm64",
            );
        }
    }
}

#[test]
fn an_unreadable_registry_promises_no_new_host_and_preserves_the_internal_error() {
    let lab = Lab::new();
    registry(&lab, &[]);
    fs::write(lab.home.join(".agentspace/hosts.json"), b"{").unwrap();
    let run = binary(&lab, &[MACHINE, &["--host", "build"]].concat());
    assert_eq!(run.status, Some(1));
    assert_eq!(run.said, format!("{READING}\n"));
    assert!(run.stdout.is_empty());
    let e: Value = serde_json::from_slice(&run.stderr).unwrap();
    assert_eq!(e["code"], "internal");
    assert!(lab.state_bytes().is_none());
}
