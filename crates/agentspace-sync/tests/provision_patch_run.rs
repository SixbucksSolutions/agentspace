//! What a provisioning run of a Linux host makes of this boot's patch run, which its set-up waits for on the host
//! (docs/operator.md, The patch wait; provision, steps 6 and 10 and Its log; D61's changes).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. Each test runs the crate's hidden functions in a child
//! of the test binary, under a throwaway home with a throwaway CA, with stand-ins for the AWS CLI, ssh and scp.
#![cfg(windows)]

mod common;
mod hostcalls;

use common::hosts::*;
use common::provlog::{LogLine, SETUP_PATCH_FAILED_LINE, run_names};
use common::*;
use hostcalls::setup::*;

/// The text of the run's own lines in the log, without each line's time and its seconds.
fn log_texts(rig: &Rig) -> Vec<String> {
    let lines = rig.own_log_lines(PROJECT);
    lines.into_iter().map(|l| l.text).collect()
}

/// A set-up waits for the patch run on the host itself, so a run asks AWS nothing about it, and a patch run
/// that was good is in no line but its part's.
#[test]
fn a_runs_set_up_asks_aws_nothing_of_the_patch_run() {
    let rig = prov_rig(Kind::NoRecord);
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_provision(&say, PROJECT), "provision");
        let log = rig.log();
        for op in [
            "describe-instance-information",
            "send-command",
            "get-command-invocation",
        ] {
            rig.check(
                !log.calls("aws")
                    .iter()
                    .any(|c| c.args.iter().any(|a| a == op)),
                &format!(
                    "The run MUST NOT call `{op}`: the host's own script waits for its patch run"
                ),
            );
        }
        let texts = log_texts(rig);
        rig.check(
            texts.iter().any(|t| t == "setup done")
                && !texts.iter().any(|t| t.contains("patch run")),
            "A patched host's last line of the set-up MUST be `setup done` alone",
        );
    });
}

/// A provisioning run whose host says that its patch run failed: the set-up's last line says so, the host is
/// recorded `ready`, and the run exits 0, with one warning.
fn failed_patch_run_case(kind: Kind) {
    let rig = prov_rig_with(kind, |rig| {
        let good = setup_good(1);
        let step = setup_line("step patch");
        let out = good.replace(&step, &format!("{step}{}", setup_line("patch-failed")));
        rig.rule("ssh", 0, SETUP, 0, &out, "");
    });
    rig.run(move |rig| {
        let alias = alias_of(PROJECT);
        let say = rig.say();
        rig.succeeded(
            rig.do_provision(&say, PROJECT),
            "A failed patch run MUST NOT fail a provisioning run",
        );
        let lines = rig.own_log_lines(PROJECT);
        let names: Vec<String> = lines.iter().map(LogLine::name).collect();
        rig.same_list(
            "The run MUST go on through every step",
            &names,
            &run_names(&["record done", "place done", "run done"]),
        );
        rig.check(
            lines.iter().filter(|l| l.patch_failed).count() == 1
                && log_texts(rig).iter().any(|t| t == SETUP_PATCH_FAILED_LINE),
            "The set-up's last line alone MUST be `setup done; the patch run failed, see the host's journal`, exactly",
        );
        let record = rig.record(PROJECT);
        rig.check(
            record.state.as_str() == "ready"
                && record.instance_id.as_deref() == Some(ID2)
                && record.fingerprint.is_some(),
            "The host MUST be recorded `ready`, with its instance ID and its full run",
        );
        rig.same_list(
            "The warning of the failed patch run, once, with the host's alias",
            &say.warnings(),
            &[format!(
                "agentspace: The patch run on {ID2} failed; the set-up goes on without it. Check: ssh {alias} journalctl -u agentspace-patch"
            )],
        );
    });
}

#[test]
fn a_failed_patch_run_is_logged_in_the_set_ups_last_line_and_the_run_goes_on() {
    failed_patch_run_case(Kind::NoRecord);
}

#[test]
fn a_failed_patch_run_of_a_ready_host_leaves_it_ready() {
    failed_patch_run_case(Kind::Ready);
}

#[test]
fn the_new_last_line_of_a_run_is_the_sign_in_pointer_byte_for_byte() {
    // A host that was not `ready` ends its run with exactly this line (pin P20), which sends a
    // person to take a lease, and no longer to `status -Host`.
    let rig = prov_rig(Kind::NoRecord);
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_provision(&say, PROJECT), "provision");
        let last = say.events.borrow().last().cloned();
        let want = "If the project has no GitHub token stored (agentspace-operator github-token), sign gh in on this host once, by hand, under a lease: see \"Signing in on a new host\" in the agentspace README.";
        rig.check(
            last.as_ref().is_some_and(|(k, t)| k == "progress" && t == want),
            "The run's last line MUST be the sign-in pointer, exactly",
        );
        rig.check(
            !say.progress_lines().iter().any(|l| l.contains("agentspace-operator status")),
            "The pointer MUST NOT send a person to `status -Host` first",
        );
    });
}
