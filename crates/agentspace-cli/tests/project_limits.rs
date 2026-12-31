//! The v1.23 list, its defaults and Terry's confirmation, through the built CLI (D261 G7).
//! Every invocation has a throwaway home and the suite's AWS and SSH stand-ins.

mod common;

use common::{Run, args, command, run_command};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

const OLD_LIST: &str = r#"{"version":0,"projects":[
    {"name":"demo","approved":"2026-12-20","repository":"Example/Demo",
     "platforms":[{"platform":"linux/arm64","approved":"2026-12-21"}]},
    {"name":"agentspace","approved":"2026-12-19","most_hosts":17}
]}"#;

fn list(home: &Path) -> PathBuf {
    home.join(".agentspace").join("projects.json")
}

fn fixture() -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    fs::create_dir_all(home.path().join(".agentspace")).unwrap();
    fs::write(list(home.path()), OLD_LIST).unwrap();
    home
}

fn run(home: &Path, line: &[&str]) -> Run {
    let mut cmd = command(&args(line));
    cmd.env("HOME", home)
        .env("USERPROFILE", home)
        .env("APPDATA", home.join("Roaming"))
        .env("LOCALAPPDATA", home.join("Local"))
        .env("AWS_CONFIG_FILE", home.join("aws-config"))
        .env("AWS_SHARED_CREDENTIALS_FILE", home.join("aws-credentials"))
        .env("AGENTSPACE_PROVISION_CMD", home.join("no-provisioner"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    run_command(cmd)
}

#[track_caller]
fn document(run: Run) -> Value {
    assert_eq!(run.status, Some(0));
    assert!(run.stderr.is_empty());
    serde_json::from_slice(&run.stdout).expect("One JSON document")
}

#[track_caller]
fn limits(home: &Path, project: &str, flags: &[&str]) -> Value {
    let mut line = vec!["project", "limits", project];
    line.extend_from_slice(flags);
    let doc = document(run(home, &line));
    assert_eq!(doc["project"], project);
    doc["limits"].clone()
}

#[test]
fn an_old_list_gets_each_default_without_a_rewrite() {
    let dir = fixture();
    let home = dir.path();
    assert_eq!(
        limits(home, "demo", &[]),
        json!({"most_hosts":8,"largest_size":"2xl","gpus":["l4"],"most_disk_gib":1024,"most_copies":10})
    );
    assert_eq!(
        limits(home, "agentspace", &[]),
        json!({"most_hosts":17,"largest_size":"2xl","gpus":["l4"],"most_disk_gib":1024,"most_copies":10})
    );
    assert!(fs::read(list(home)).unwrap() == OLD_LIST.as_bytes());
}

#[test]
fn a_missing_or_mismatched_confirmation_never_changes_a_limit() {
    let dir = fixture();
    let home = dir.path();
    for confirmation in [&[][..], &["--confirm", "agentspace"]] {
        let mut line = vec!["project", "limits", "demo", "--most-hosts", "7"];
        line.extend_from_slice(confirmation);
        let result = run(home, &line);
        assert_eq!(result.status, Some(2));
        assert!(result.stdout.is_empty());
        let error: Value = serde_json::from_slice(&result.stderr).unwrap();
        assert_eq!(error["field"], "confirm");
        assert!(error["message"].as_str().unwrap().contains("--confirm"));
        assert!(fs::read(list(home)).unwrap() == OLD_LIST.as_bytes());
    }
}

#[test]
fn a_bad_value_cannot_commit_a_partial_update() {
    let dir = fixture();
    let home = dir.path();
    for (option, value) in [
        ("--most-hosts", "501"),
        ("--largest-size", "xxl"),
        ("--gpus", "l4,l4"),
        ("--most-disk-gib", "1.5"),
        ("--most-copies", "-1"),
    ] {
        let valid = if option == "--most-hosts" {
            "--most-copies"
        } else {
            "--most-hosts"
        };
        let result = run(
            home,
            &[
                "project",
                "limits",
                "demo",
                valid,
                "2",
                option,
                value,
                "--confirm",
                "demo",
            ],
        );
        assert_eq!(result.status, Some(2), "{option}");
        assert!(result.stdout.is_empty());
        assert!(fs::read(list(home)).unwrap() == OLD_LIST.as_bytes());
    }
}

#[test]
fn a_confirmed_update_changes_only_the_named_limits_of_one_project() {
    let dir = fixture();
    let home = dir.path();
    let mut expected = json!({
        "most_hosts":3,"largest_size":"l","gpus":["l4","l40s"],"most_disk_gib":128,"most_copies":2
    });
    let flags = [
        "--most-hosts",
        "3",
        "--largest-size",
        "l",
        "--gpus",
        "l4,l40s",
        "--most-disk-gib",
        "128",
        "--most-copies",
        "2",
        "--confirm",
        "demo",
    ];
    assert_eq!(limits(home, "demo", &flags), expected);
    assert_eq!(limits(home, "demo", &[]), expected);
    expected["gpus"] = json!([]);
    let flags = ["--gpus", "none", "--confirm", "demo"];
    assert_eq!(limits(home, "demo", &flags), expected);
    assert_eq!(limits(home, "demo", &[]), expected);

    let old: Value = serde_json::from_str(OLD_LIST).unwrap();
    let saved: Value = serde_json::from_slice(&fs::read(list(home)).unwrap()).unwrap();
    assert_eq!(saved["projects"].as_array().unwrap().len(), 2);
    let find = |name| {
        saved["projects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == name)
            .unwrap()
    };
    assert_eq!(find("agentspace"), &old["projects"][1]);
    for key in ["approved", "repository", "platforms"] {
        assert_eq!(find("demo")[key], old["projects"][0][key]);
    }
}

#[test]
fn a_plan_cannot_bypass_the_project_size_limit() {
    let dir = fixture();
    let home = dir.path();
    limits(home, "demo", &["--largest-size", "s", "--confirm", "demo"]);
    // Two parallel agents plus the lead ask for m, one step above s, with 16 GiB (D217 M4).
    let plan = json!({"turns":[{"name":"T1","stories":[{"name":"Build","subagents":[
        {"name":"one","model":"Astra","effort":"high"},
        {"name":"two","model":"Astra","effort":"high"}
    ]}]}]});
    let path = home.join("plan.json");
    fs::write(&path, plan.to_string()).unwrap();
    let doc = document(run(
        home,
        &[
            "lease",
            "create",
            "--project",
            "demo",
            "--host",
            "builder",
            "--platform",
            "linux/arm64",
            "--plan",
            path.to_str().unwrap(),
        ],
    ));
    assert_eq!(doc["state"], "unsatisfiable");
    assert_eq!(doc["size"], "m");
    assert_eq!(doc["memory_gib"], 16);
    assert_eq!(
        doc["reasons"],
        json!([{
            "code": "over_limit",
            "message": "Project 'demo' exceeds largest_size. Asked for m, limit s. The keeper will ask Terry."
        }])
    );
    assert!(!home.join(".agentspace").join("hosts.json").exists());
}
