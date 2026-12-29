//! A Windows host's provisioning run past its start: its set-up over the same two connections as a Linux host's,
//! each an scp and then an ssh (docs/operator.md, provision, steps 6 and 7 and Its log; #0652).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. Each test runs the crate's hidden
//! `provision_keyed_using` in a child of the test binary, under a throwaway home with a throwaway CA, with
//! stand-ins for the AWS CLI, ssh, scp and go. What a set-up does with the host's lines and with a lost
//! connection is in `two_connections.rs` and `sync_and_bootstrap.rs`.
#![cfg(windows)]

mod common;
mod hostcalls;
mod platformcalls;

use agentspace_hosts::SetupCause;
use common::expect::connections;
use common::provlog::{LogLine, SETUP_PATCH_FAILED_LINE, run_names};
use common::*;
use platformcalls::*;

const OLD: &str = "2026-11-19T00:00:00Z";
const OUTPUT: &str = r"C:\ProgramData\agentspace\setup\output";

/// The project's Windows host, which is not made yet, or, with `ready`, one that is. `inject` adds its
/// rules first, so they are tried before the defaults'.
fn windows_rig(ready: bool, inject: impl FnOnce(&Rig)) -> Rig {
    let recs = if ready {
        vec![PRec::new(WINDOWS, "ready").id(ID).attempt(OLD)]
    } else {
        Vec::new()
    };
    let rig = plat_rig(false, &recs);
    inject(&rig);
    rig.list_project_for(Some(&[WINDOWS]));
    // At least 64 GiB of memory, and no GPU (D206 G4b).
    if ready {
        rig.stack_status_typed("UPDATE_COMPLETE", "m8a.4xlarge");
    } else {
        rig.stack_missing_typed(&stack(WINDOWS), "m8a.4xlarge");
    }
    rig.image_is(IMAGE);
    rig.watch_file(rig.hosts_json_path());
    rig
}

fn run_windows(rig: &Rig, say: &RecSay) -> Result<(), agentspace_operator_api::Failure> {
    rig.do_provision_keyed(say, &key(WINDOWS))
}

/// The names of the run's own lines, but `place`'s, whose outcome is not these cases'.
fn names_of(rig: &Rig) -> Vec<String> {
    lines_of(rig).iter().map(LogLine::name).collect()
}

fn lines_of(rig: &Rig) -> Vec<LogLine> {
    let mut lines = rig.own_log_lines(&host_name(WINDOWS));
    lines.retain(|l| l.step != "place");
    lines
}

/// The run sets the host up over one connection before it records it `ready`, with no other ssh or scp.
#[test]
fn a_windows_run_sets_its_host_up_before_its_record() {
    let rig = windows_rig(false, |_| {});
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(run_windows(rig, &say), "provision");
        rig.same_list(
            "The run's own lines",
            &names_of(rig),
            &run_names(&["record done", "run done"]),
        );
        let log = rig.log();
        let ([ssh, _], [scp, _]) = (connections(&log, "ssh"), connections(&log, "scp"));
        rig.check(
            ssh.len() == 1 && scp.len() == 1 && log.remote_calls().len() == 2,
            "The run MUST make one scp and one ssh, the archive's",
        );
        let first = log.remote_calls().first().map(|c| c.name.clone());
        rig.check(
            first.as_deref() == Some("scp"),
            "The copy MUST come before the command",
        );
        let content = log.watched("ssh", 1, "hosts.json").unwrap_or("");
        rig.check(
            content.contains("\"state\":\"creating\""),
            "The host MUST NOT be `ready` before its set-up is done",
        );
        rig.check(
            rig.record_on(WINDOWS).fingerprint.is_some(),
            "A run whose set-up was done MUST record its full run",
        );
    });
}

/// A failed step fails the run at `setup failed`, with the cause that the platform's own steps give it, and
/// nothing is run after it.
fn failed_step(step: &'static str, cause: SetupCause) {
    let why = "it ended with exit code 1";
    let rig = windows_rig(false, |rig| {
        rig.rule("ssh", 0, SETUP, 1, &failed_at(step, why), "")
    });
    rig.run(move |rig| {
        let say = rig.say();
        let f = rig.failure(run_windows(rig, &say), "provision");
        rig.same(
            "The failure's message",
            &f.message,
            &format!(
                "agentspace: The set-up of the host failed at its step '{step}': {why}. Its output is in {OUTPUT} on the host."
            ),
        );
        let last = lines_of(rig).last().map(LogLine::name).unwrap_or_default();
        rig.same("The run's last line", &last, "setup failed");
        rig.check(
            rig.log().calls("ssh").len() == 1,
            "No ssh MUST follow the one that failed",
        );
        let note = agentspace_hosts::read_run_note(&rig.home, &key(WINDOWS));
        rig.check(
            note.is_some_and(|n| n.cause == cause),
            "The run MUST leave the step's own cause",
        );
        let record = rig.record_on(WINDOWS);
        rig.check(
            record.state.as_str() == "failed" && record.fingerprint.is_none(),
            "The new host MUST be recorded failed, with no full run",
        );
    });
}

/// The host's lines of a set-up whose step `step`, one of a Windows host's own, fails.
fn failed_at(step: &str, why: &str) -> String {
    setup_line("begun 1")
        + &setup_line(&format!("step {step}"))
        + &setup_line(&format!("failed {step} 3 {why}"))
}

#[test]
fn a_failed_install_of_a_windows_run_leaves_the_cause_sync() {
    failed_step("install", SetupCause::Sync);
}

#[test]
fn a_failed_tool_of_a_windows_run_leaves_the_cause_bootstrap() {
    failed_step("node", SetupCause::Bootstrap);
}

/// A patch run that failed is in the set-up's last line and one warning, which names the host's own log, and
/// fails nothing, whether the host was `ready` or not.
fn failed_patch_run(ready: bool) {
    let rig = windows_rig(ready, |rig| {
        let step = setup_line("step patch");
        let out = setup_good(1).replace(&step, &format!("{step}{}", setup_line("patch-failed")));
        rig.rule("ssh", 0, SETUP, 0, &out, "");
    });
    rig.run(move |rig| {
        let say = rig.say();
        rig.succeeded(run_windows(rig, &say), "provision");
        rig.check(
            lines_of(rig).iter().any(|l| l.text == SETUP_PATCH_FAILED_LINE),
            "The set-up's last line MUST say that the patch run failed",
        );
        let warnings = say.warnings();
        rig.check(
            warnings.len() == 1
                && warnings[0].ends_with(&format!(
                    " failed; the set-up goes on without it. Check: ssh {} cat C:/ProgramData/agentspace/patch.log",
                    alias(WINDOWS)
                )),
            &format!("One warning MUST name the host's patch log: {warnings:?}"),
        );
        rig.same(
            "The host's state",
            rig.record_on(WINDOWS).state.as_str(),
            "ready",
        );
    });
}

#[test]
fn a_failed_patch_run_of_a_new_windows_host_fails_nothing() {
    failed_patch_run(false);
}

#[test]
fn a_failed_patch_run_of_a_ready_windows_host_leaves_it_ready() {
    failed_patch_run(true);
}
