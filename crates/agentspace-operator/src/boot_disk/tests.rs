//! D269 P3. Exercise dispatch with an isolated registry, lease file and AWS stand-in.

use super::*;
use crate::testing::{FakeAws, FakeClock, FakeReach, FakeRemote, FakeSay, TempHome};
use crate::{Outcome, Parsed, dispatch, parse};
use agentspace_ca::CaEnv;
use agentspace_hosts::{HostKey, HostState, Hosts, LINUX_ARM64, host_dir_keyed};
use agentspace_state::format_time;
use serde_json::{Value, json};
use std::fs;

const REGION: &str = "eu-west-3";
const PUT: &str = "-PutAway";
const RETURN: &str = "-BringBack";
const LOCK: &str = "Nothing was changed: The provisioning lock is missing, busy or unreadable.";
const FILE: &str = "Nothing was changed: The lease file could not be read whole.";
const STACK: &str = "Nothing was changed: The host or its stack could not be verified.";
const END: i64 = 1_700_000_000;

struct World {
    home: TempHome,
    key: HostKey,
}

fn pending(host: &str) -> Value {
    json!({
        "id": format!("{:08}-0000-4000-8000-{:012}", 1, 1),
        "project":"demo", "host":host, "platform":LINUX_ARM64, "profile":"agent-linux",
        "state":"pending", "size":"m", "created_at":format_time(END - 120),
        "ttl_seconds":3600, "driver":"ec2", "disks_end":true
    })
}

impl World {
    fn new() -> Self {
        let home = TempHome::new("boot-disk");
        let key = HostKey::named("demo", LINUX_ARM64, "build");
        let mut record = agentspace_hosts::Host::new(&key, HostState::Ready);
        record.region = Some(REGION.into());
        let dir = &home.ctx().home;
        let held = agentspace_hosts::lock(dir).unwrap();
        agentspace_hosts::write(
            dir,
            &Hosts {
                hosts: vec![record],
            },
            &held,
        )
        .unwrap();
        Self { home, key }
    }

    fn provision(&self) -> agentspace_hosts::RunLock {
        try_run_lock_keyed(&self.home.ctx().home, &self.key)
            .unwrap()
            .unwrap()
    }

    fn state(&self) -> std::path::PathBuf {
        self.home.ctx().home.join(".agentspace")
    }

    fn write(&self, row: Value) {
        let file = json!({"version":0,"leases":[row]}).to_string();
        assert!(agentspace_state::parse(file.as_bytes()).is_ok());
        let _lock = agentspace_state::lock(&self.state()).unwrap();
        fs::write(self.state().join("leases.json"), file).unwrap();
    }

    fn invoke(&self, action: &str, dry: bool, expected: &str, aws: &FakeAws) {
        let mut args = ["boot-disk", "-Host", "demo.build", action, "-Quiet"]
            .map(String::from)
            .to_vec();
        if dry {
            args.push("-DryRun".into());
        }
        let Parsed::Run(request) = parse(&args) else {
            panic!("Expected a boot disk request")
        };
        let say = FakeSay::new(request.quiet);
        let result = dispatch(
            &request,
            &Parts {
                ctx: &self.home.ctx(),
                ca_env: &CaEnv::default(),
                say: &say,
                report: &say,
                aws,
                remote: &FakeRemote::new(0),
                clock: &FakeClock::new(),
                reach: &FakeReach::default(),
            },
        );
        if expected.starts_with("Waiting:") {
            assert_eq!(result.unwrap(), Outcome::Done);
            assert_eq!(say.lines(), [expected]);
        } else {
            assert_eq!(result.unwrap_err().message, expected);
            assert!(say.lines().is_empty());
        }
    }

    fn check(&self, action: &str, dry: bool, expected: &str) {
        let aws = FakeAws::new(vec![]);
        self.invoke(action, dry, expected, &aws);
        if expected == STACK {
            assert_eq!(aws.regions(), [REGION]);
            assert_eq!(
                aws.calls(),
                [format!(
                    "cloudformation describe-stacks --stack-name {}",
                    self.key.stack_name()
                )]
            );
        } else {
            assert!(aws.calls().is_empty());
        }
    }
}

#[test]
fn locks_precede_the_lease_read_and_a_dry_run_creates_neither_lock() {
    let w = World::new();
    for action in [PUT, RETURN] {
        w.check(action, true, LOCK);
    }
    let lock = w.provision();
    for dry in [false, true] {
        w.check(PUT, dry, LOCK);
        w.check(RETURN, dry, LOCK);
    }
    drop(lock);
    w.check(PUT, true, "Nothing was changed: The lease lock is missing.");
    assert!(!w.state().join("leases.lock").exists());
    for action in [PUT, RETURN] {
        w.check(action, false, FILE);
        w.check(action, true, FILE);
    }
    fs::write(
        w.state().join("leases.json"),
        b"{\"version\":0,\"leases\":[]",
    )
    .unwrap();
    for action in [PUT, RETURN] {
        for dry in [false, true] {
            w.check(action, dry, FILE);
        }
    }
}

#[test]
fn only_a_live_lease_on_this_host_refuses_a_put_away_and_allows_a_return() {
    let w = World::new();
    drop(w.provision());
    for dry in [false, true] {
        w.write(pending("build"));
        w.check(PUT, dry, "Nothing was changed: The host has a live lease.");
        w.check(RETURN, dry, STACK);
        w.write(pending("build-test"));
        w.check(PUT, dry, STACK);
    }
}

#[test]
fn even_by_hand_a_data_end_waits_for_its_own_completion() {
    let w = World::new();
    drop(w.provision());
    let mut row = pending("build");
    row["state"] = json!("released");
    row["released_at"] = json!(format_time(END));
    row["expires_at"] = json!(format_time(END + 3480));
    w.write(row);
    let file = host_dir_keyed(&w.home.ctx().home, &w.key).join("disks-end.json");
    for dry in [false, true] {
        for (end, expected) in [
            (
                END - 1,
                "Waiting: The data disk end is not complete. Run -PutAway again to continue.",
            ),
            (END, STACK),
        ] {
            fs::write(
                &file,
                json!({"state":"done","end":format_time(end)}).to_string(),
            )
            .unwrap();
            w.check(PUT, dry, expected);
        }
    }
}

#[test]
fn previews_describe_only_the_next_step_and_waiting_is_not_a_refusal() {
    let away = Step::Away {
        gib: 8.4531,
        of: 12,
        since: END,
    };
    let time = |at| {
        assert_eq!(at, END);
        "local time".into()
    };
    for (step, preview, ran) in [
        (
            Step::Saving,
            "Would save the boot disk.",
            "Saving the boot disk. Run -PutAway again to continue.",
        ),
        (
            Step::Detaching,
            "Would detach the boot disk.",
            "Detaching the boot disk. Run -PutAway again to continue.",
        ),
        (
            away,
            "Would delete the saved boot volume.",
            "Boot disk put away, 8.5 of 12 GiB, since local time.",
        ),
    ] {
        assert_eq!(put_line(step, true, &time).unwrap(), preview);
        assert_eq!(put_line(step, false, &time).unwrap(), ran);
    }
    for dry in [false, true] {
        assert_eq!(
            put_line(Step::Held("Unknown."), dry, &time)
                .unwrap_err()
                .message,
            if dry {
                "Nothing was changed: Unknown."
            } else {
                "The boot disk was not put away: Unknown."
            }
        );
        assert_eq!(
            put_line(Step::Nothing("Already away."), dry, &time).unwrap(),
            "Nothing to do: Already away."
        );
        assert_eq!(
            put_line(Step::Waiting("Saving."), dry, &time).unwrap(),
            "Waiting: Saving. Run -PutAway again to continue."
        );
    }
}

#[test]
fn a_return_that_has_begun_cannot_promise_nothing_changed() {
    let w = World::new();
    drop(w.provision());
    w.write(pending("build"));
    let note = host_dir_keyed(&w.home.ctx().home, &w.key).join("boot-disk.json");
    for (dry, expected) in [
        (
            true,
            "Nothing was changed: The boot disk could not be verified.",
        ),
        (
            false,
            "The boot disk is not back: The boot disk could not be verified.",
        ),
    ] {
        let stack = json!({"Stacks":[{"StackName":w.key.stack_name(), "Outputs":[
            {"OutputKey":"InstanceId", "OutputValue":format!("i-{:017x}",1)}
        ]}]});
        let aws = FakeAws::new(vec![Ok(stack), Ok(json!({}))]);
        w.invoke(RETURN, dry, expected, &aws);
        assert_eq!(aws.calls().len(), 2);
        assert_eq!(note.exists(), !dry);
    }
}
