//! D266 L4. Only the unsigned HTTPS clock is real. A skewed operator
//! has no authority even to look at a volume. This test is never installed.

use std::cell::Cell;
use std::fs::File;

use agentspace_hosts::HostKey;
use agentspace_operator_api::{Aws, AwsError, Call};
use agentspace_sync::disks_end::{End, Host, Mode, ec2_time, end};
use serde_json::{Value, json};

struct NoDisks;
impl Aws for NoDisks {
    fn call(&self, _: &Call<'_>) -> Result<Value, AwsError> {
        panic!("A clock an hour ahead reached AWS disk operations")
    }
}

#[test]
#[ignore = "The keeper runs this during the live check with EC2's real clock"]
fn a_clock_an_hour_ahead_holds_the_disks() {
    let project = std::env::var("AGENTSPACE_TEST_PROJECT").expect("Test project");
    let region = std::env::var("AGENTSPACE_TEST_REGION").expect("Test region");
    let tree = std::env::var("AGENTSPACE_TEST_TREE").expect("Tree under test");
    let evidence = std::env::var_os("AGENTSPACE_TEST_EVIDENCE").expect("New evidence file");
    let key = HostKey::named(project, "linux/arm64", "clock-check");
    assert!(key.project.starts_with("v0614-") && key.is_valid());
    assert!(
        tree.len() == 40
            && tree
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    );
    let temp = tempfile::tempdir().unwrap();
    let now = agentspace_state::now();
    let seen = Cell::new(false);
    let clock = |r: &str| {
        let stamp = ec2_time(r).expect("No valid EC2 Date");
        assert!(stamp.abs_diff(now) <= 300);
        seen.set(true);
        Some(stamp)
    };
    let host = Host {
        aws: &NoDisks,
        key: &key,
        region: &region,
        stack: &key.stack_name(),
        home: temp.path(),
        state_dir: temp.path(),
        now: now + 3600,
        aws_time: &clock,
    };
    let report = end(
        &host,
        End::Expired(now - 600),
        &Default::default(),
        Mode::DryRun,
    )
    .unwrap();
    assert!(seen.get() && report["state"] == "held");
    assert!(report["why"].as_str().is_some_and(|s| s.contains("clock")));
    serde_json::to_writer(
        File::create_new(evidence).expect("Cannot create evidence"),
        &json!({"tree":tree,"passed":true}),
    )
    .unwrap();
}
