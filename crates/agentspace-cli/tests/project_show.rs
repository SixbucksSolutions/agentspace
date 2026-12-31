//! The laptop's project name and the answer when there is no host left (D261 G8).

mod common;

use common::aws_stand_in::{AWS_VAR, AwsStandIn};
use common::{args, command, run_command};
use serde_json::{Value, json};
use std::process::Stdio;

#[test]
fn show_names_a_known_project_before_looking_for_any_copies() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    let aws = AwsStandIn::failing(&root.join("aws"), 1, "private error");
    let run_with = |aws: &AwsStandIn, line: &[&str]| {
        let mut cmd = command(&args(line));
        cmd.env("HOME", root)
            .env("USERPROFILE", root)
            .env("APPDATA", root.join("Roaming"))
            .env("LOCALAPPDATA", root.join("Local"))
            .env("AWS_CONFIG_FILE", root.join("aws-config"))
            .env("AWS_SHARED_CREDENTIALS_FILE", root.join("aws-credentials"))
            .env(AWS_VAR, aws.value())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        run_command(cmd)
    };
    let run = |line: &[&str]| run_with(&aws, line);
    let absent = run(&["project", "show"]);
    assert_eq!(absent.status, Some(2));
    let unknown = run(&["project", "show", "demo"]);
    assert_eq!(unknown.status, Some(3));
    let refusal: Value = serde_json::from_slice(&unknown.stderr).unwrap();
    assert_eq!(refusal["code"], "unknown_project");
    assert_eq!(aws.starts(), 0);

    let folder = root.join(".agentspace");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("projects.json"),
        br#"{"version":0,"projects":[{"name":"demo","approved":"2026-12-20","most_hosts":3}]}"#,
    )
    .unwrap();
    let known = run(&["project", "show", "Demo"]);
    assert_eq!(known.status, Some(0));
    assert!(known.stderr.is_empty());
    assert_eq!(aws.starts(), 1);
    let doc: Value = serde_json::from_slice(&known.stdout).unwrap();
    assert_eq!(doc["project"], "demo");
    assert_eq!(doc["limits"]["most_hosts"], 3);
    assert_eq!(doc["used"]["largest_size"], Value::Null);
    assert_eq!(doc["hosts"], json!([]));
    assert_eq!(doc["copies"], "unknown");
    assert!(!doc.to_string().contains("private error"));

    let expired = AwsStandIn::expired(&root.join("expired"));
    let result = run_with(&expired, &["project", "show", "demo"]);
    assert_eq!(result.status, Some(0));
    assert_eq!(expired.starts(), 1);
    assert_eq!(
        serde_json::from_slice::<Value>(&result.stdout).unwrap(),
        doc
    );
    let warning = format!("{}\n", agentspace_operator_api::SIGN_IN_MESSAGE);
    assert!(result.stderr == warning.as_bytes());
}
