//! The policy of the role that Run Command goes through, `infra/run-command-role-policy.json`
//! (README, Rules; D195 R1), against the names agentspace gives its hosts.
//!
//! RFC 2119 keywords, and the capitals are load-bearing. **A platform whose hosts' stack name fits no
//! pattern of the policy MUST fail here**: its hosts would be refused every command, and only once
//! they were live.

use agentspace_hosts::HostKey;
use serde_json::{Value, json};

fn infra(name: &str) -> (String, Value) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../infra")
        .join(name);
    let text = std::fs::read_to_string(path).unwrap();
    let value = serde_json::from_str(&text).unwrap();
    (text, value)
}

/// The patterns of the `project` tag that the policy's instances are held to.
fn patterns() -> Vec<String> {
    let (_, policy) = infra("run-command-role-policy.json");
    let patterns = &policy["Statement"][1]["Condition"]["StringLike"]["ssm:resourceTag/project"];
    let patterns = patterns.as_array().unwrap();
    patterns
        .iter()
        .map(|p| p.as_str().unwrap().to_string())
        .collect()
}

/// Whether `name` fits a pattern, each of which is a prefix and one `*` at its end.
fn fits(name: &str) -> bool {
    patterns().iter().any(|p| {
        let prefix = p.strip_suffix('*').unwrap();
        assert!(!prefix.contains(['*', '?']), "{p}");
        name.starts_with(prefix)
    })
}

/// The `project` tag of a host is its stack's name (operator.md, deploy).
#[test]
fn every_platforms_hosts_fit_a_pattern_and_other_names_do_not() {
    let platforms = ["linux/arm64", "linux/amd64", "windows/amd64"];
    for platform in platforms {
        for project in ["agentspace", "a", "host-host"] {
            let name = HostKey::new(project, platform).stack_name();
            assert!(fits(&name), "{name}");
        }
    }
    assert_eq!(patterns().len(), platforms.len());
    for other in [
        "agentspace",
        "agentspace-network",
        "agentspace-host",
        "agentspace-linux-arm64-host-demo",
        "my-agentspace-host-demo",
        "Agentspace-host-demo",
        "demo",
        "",
    ] {
        assert!(!fits(other), "{other}");
    }
}

/// The role can send the two documents to those hosts, and do nothing else.
#[test]
fn the_policy_allows_send_command_alone_with_the_two_documents() {
    let (_, policy) = infra("run-command-role-policy.json");
    let statements = policy["Statement"].as_array().unwrap();
    assert_eq!(statements.len(), 2);
    for statement in statements {
        assert_eq!(statement["Effect"], "Allow");
        assert_eq!(statement["Action"], "ssm:SendCommand");
        for wider in ["NotAction", "NotResource"] {
            assert!(statement.get(wider).is_none());
        }
    }
    assert_eq!(
        statements[0]["Resource"],
        json!([
            "arn:aws:ssm:*::document/AWS-RunShellScript",
            "arn:aws:ssm:*::document/AWS-RunPowerShellScript"
        ])
    );
    assert_eq!(
        statements[1]["Resource"],
        "arn:aws:ec2:*:<account-id>:instance/*"
    );
}

/// The repository is public: neither file holds an account's ID, and the trust names its one user by
/// placeholders.
#[test]
fn the_files_hold_placeholders_and_no_account_id() {
    for name in [
        "run-command-role-policy.json",
        "run-command-role-trust.json",
    ] {
        let (text, _) = infra(name);
        let mut digits = 0;
        for c in text.chars() {
            digits = if c.is_ascii_digit() { digits + 1 } else { 0 };
            assert!(digits < 12, "{name} holds an account's ID");
        }
    }
    let (_, trust) = infra("run-command-role-trust.json");
    assert_eq!(
        trust["Statement"],
        json!([{
            "Effect": "Allow",
            "Principal": {"AWS": "arn:aws:iam::<account-id>:user/<user-name>"},
            "Action": "sts:AssumeRole"
        }])
    );
}
