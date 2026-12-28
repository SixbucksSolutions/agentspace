//! `shared`, by the built program, with the stacks profile in the settings (docs/operator.md, shared and
//! The stacks profile; D244 B1; D215 S2; #0646): its deploy, and neither of its reads, runs in a session
//! of the role `agentspace-stacks`.
//!
//! RFC 2119 keywords, and the capitals are load-bearing. `common/standin_src.rs` stands in for the AWS
//! CLI in a throwaway home. Every ID, name and key here is made up, and no case prints one.
#![allow(dead_code)]

#[path = "common/cli.rs"]
mod cli;

use std::path::Path;
use std::process::{Command, Stdio};

use cli::Home;

const ROLE: &str = "arn:aws:iam::000000000000:role/agentspace-stacks";
const VPC: &str = "vpc-0a0a0a0a0a0a0a0a0";

/// `common/standin_src.rs` built as `aws` in `dir`: it takes its role from its own file name.
fn standin(dir: &Path) -> std::path::PathBuf {
    let exe = dir.join(format!("aws{}", std::env::consts::EXE_SUFFIX));
    let source = dir.join("standin.rs");
    std::fs::write(&source, include_str!("common/standin_src.rs")).expect("its source");
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let built = Command::new(rustc)
        .args(["--edition", "2024", "--crate-name", "standin"])
        .args(["-C", "debuginfo=0"])
        .arg(&source)
        .arg("-o")
        .arg(&exe)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .expect("rustc starts, to build the test stand-in");
    assert!(built.status.success(), "rustc could not build the stand-in");
    exe
}

/// Each call the stand-in recorded, its arguments joined with a space.
fn calls(dir: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(dir.join("calls.log")).unwrap_or_default();
    let mut calls: Vec<Vec<&str>> = Vec::new();
    for line in text.lines() {
        if line.starts_with("CALL ") {
            calls.push(Vec::new());
        } else if let Some(arg) = line.strip_prefix("ARG ") {
            calls.last_mut().expect("a call").push(arg);
        }
    }
    calls.into_iter().map(|c| c.join(" ")).collect()
}

#[test]
fn the_deploy_alone_runs_in_a_session_of_the_role_agentspace_stacks() {
    let home = Home::with_registry(b"{\"version\":0,\"hosts\":[]}\n");
    let state = home.path().join("profile").join(".agentspace");
    let regions = format!(
        r#"{{"version":0,"current":"us-east-2","networks":[{{"region":"us-east-1","vpc":"{VPC}","subnets":[{{"zone":"us-east-1a","subnet":"subnet-0b0b0b0b0b0b0b0b1"}}]}}]}}"#
    );
    std::fs::write(state.join("regions.json"), regions).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let aws = standin(dir.path());
    let resp = dir.path().join("resp");
    std::fs::create_dir(&resp).unwrap();
    let says = |name: &str, text: &str| std::fs::write(resp.join(name), text).unwrap();
    says(
        "cloudformation-describe-stacks.1.err",
        "Stack does not exist\n",
    );
    says("cloudformation-describe-stacks.1.code", "254");
    says(
        "cloudformation-describe-stacks.2.out",
        &format!(
            r#"{{"Stacks":[{{"StackStatus":"CREATE_COMPLETE","Outputs":[
            {{"OutputKey":"LinuxInstanceProfile","OutputValue":"agentspace-shared-LinuxInstanceProfile-0A"}},
            {{"OutputKey":"WindowsInstanceProfile","OutputValue":"agentspace-shared-WindowsInstanceProfile-0B"}},
            {{"OutputKey":"SecurityGroup","OutputValue":"sg-0123456789abcdef0"}},
            {{"OutputKey":"VpcId","OutputValue":"{VPC}"}}]}}]}}"#
        ),
    );
    says("cloudformation-deploy.out", "Deployed.\n");
    says("configure-get.out", &format!("{ROLE}\n"));
    says(
        "sts-assume-role.out",
        r#"{"Credentials":{"AccessKeyId":"MADEUPKEYID","SecretAccessKey":"madeup-secret","SessionToken":"madeup-token","Expiration":"2026-01-01T00:00:00+00:00"}}"#,
    );
    let settings = dir.path().join("settings");
    std::fs::write(
        &settings,
        format!("[profile agentspace-stacks]\nrole_arn = {ROLE}\n"),
    )
    .unwrap();

    let mut command = home.command(&["shared", "-Region", "us-east-1"]);
    command
        .env("AGENTSPACE_AWS_CMD", aws)
        .env("STANDIN_DIR", dir.path())
        .env("AWS_CONFIG_FILE", settings);
    let run = home.run_command(command);
    assert_eq!(run.code, Some(0));
    let calls = calls(dir.path());
    let starts = [
        "cloudformation describe-stacks --region us-east-1 --output json --stack-name agentspace-shared",
        "configure get role_arn --profile agentspace-stacks",
        "sts assume-role --region us-east-1 ",
        "cloudformation deploy --region us-east-1 --stack-name agentspace-shared --template-file ",
        "cloudformation describe-stacks --region us-east-1 --output json --stack-name agentspace-shared",
    ];
    assert_eq!(calls.len(), starts.len());
    for (n, (call, start)) in calls.iter().zip(starts).enumerate() {
        assert!(call.starts_with(start), "Call {} is another one", n + 1);
    }
    assert_eq!(
        run.out(),
        "Deployed.\n",
        "The deploy's output is passed through"
    );
    assert_eq!(
        run.err(),
        "Making what new hosts share in us-east-1...\nNew hosts in us-east-1 now share one role and instance profile a system, and one security group.\n"
    );
}
