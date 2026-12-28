//! `sync`'s patch wait for a host other than swimcoach's, for `sync -All`, and in `deploy`, whose step 6
//! is `sync`; and what a provisioning run of a Linux host makes of a patch run that failed, which its set-up
//! waits for on the host. A Windows host's run, whose step 6 is `sync`, is in `provision_windows`
//! (docs/operator.md, The patch wait; sync; Every host at once;
//! provision, steps 6 and 10 and Its log; deploy, step 6; AWS failures; Calls by command; D61's
//! changes; E0.08-T03-S05, #0181).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. Written from docs/operator.md alone. Each
//! test runs the crate's hidden functions in a child of the test binary, under a throwaway home with
//! a throwaway CA, with stand-ins for the AWS CLI, ssh and scp, and a script of the wait's checks
//! for the stand-in `aws` (`waitcalls`). swimcoach's host's wait is in `patch_wait`, and the
//! 30-minute bound in `patch_wait_deadline`.
#![cfg(windows)]

mod common;
mod hostcalls;
mod waitcalls;

use agentspace_operator_api::SIGN_IN_MESSAGE;
use common::expect::*;
use common::hosts::*;
use common::provlog::{LogLine, SETUP_PATCH_FAILED_LINE, run_names};
use common::*;
use hostcalls::setup::*;
use waitcalls::*;

/// A third host's instance, made up (it MUST NOT match the identifier scan).
const ID3: &str = "i-abcdef12345678901";

// ---------------------------------------------------------------- A host's own alias

#[test]
fn a_failed_answer_names_the_hosts_alias_in_its_warning_and_sync_goes_on() {
    let rig = sync_rig(false);
    rig.with_claude_md();
    let checks = [Check::Answer("pending"), Check::Answer("failed")];
    rig.script_checks(ID2, &checks);
    rig.run(|rig| {
        let alias = alias_of(PROJECT);
        let say = rig.say();
        let clock = FakeClock::new();
        rig.succeeded(
            rig.do_sync_clocked(&say, PROJECT, &clock),
            "A failed patch run MUST NOT fail sync -Host",
        );
        let log = rig.log();
        let want = with_wait(
            expected_timeline(&fingerprint(rig), true, false),
            Want::new()
                .line(checking(ID2))
                .check(&checks[0])
                .line(PATCHING)
                .check(&checks[1])
                .line(failed_warning(ID2, &alias)),
        );
        rig.same_list("The wait", &wait_timeline(&log), &want);
        rig.same_list(
            "The warning: `agentspace` in the command is the host's alias",
            &say.warnings(),
            &[failed_warning_text(ID2, &alias)],
        );
        rig.check_ssm_args(&log, ID2);
        rig.check_no_ec2_after_the_start(&log);
        for c in log.calls("ssh") {
            rig.check(
                c.args.contains(&alias),
                "Every ssh of the run, the rows after the wait included, MUST go over the host's alias",
            );
        }
        rig.check(
            log.calls("ssh").len() == 4 && log.calls("scp").len() == 3,
            "Rows 5 to 9 MUST run after the failed answer: four ssh and three scp",
        );
    });
}

#[test]
fn another_host_gets_the_same_wait() {
    let rig = sync_rig(false);
    rig.with_claude_md();
    let checks = [Check::Answer("pending"), Check::Answer("patched")];
    rig.script_checks(ID2, &checks);
    rig.run(|rig| {
        let say = rig.say();
        let clock = FakeClock::new();
        rig.succeeded(rig.do_sync_clocked(&say, PROJECT, &clock), "sync -Host");
        let want = with_wait(
            expected_timeline(&fingerprint(rig), true, false),
            Want::new()
                .line(checking(ID2))
                .check(&checks[0])
                .line(PATCHING)
                .check(&checks[1])
                .line(patched(ID2)),
        );
        rig.same_list("The wait", &wait_timeline(&rig.log()), &want);
    });
}

// ---------------------------------------------------------------- sync -All

/// The five records, in the file's order: swimcoach's, two `ready` hosts and two that are not.
fn all_rig() -> Rig {
    let rig = Rig::new(false);
    rig.make_ca();
    rig.beside_operator(true);
    rig.write_home(
        ".agentspace/hosts.json",
        format!(
            "{{\"version\":0,\"hosts\":[\
             {{\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\",\"instance_id\":\"{ID}\"}},\
             {{\"project\":\"demo\",\"stack\":\"agentspace-host-demo\",\"state\":\"ready\",\"instance_id\":\"{ID2}\"}},\
             {{\"project\":\"beta\",\"stack\":\"agentspace-host-beta\",\"state\":\"creating\"}},\
             {{\"project\":\"gamma\",\"stack\":\"agentspace-host-gamma\",\"state\":\"failed\",\"last_attempt_at\":\"2026-11-20T10:00:00Z\"}},\
             {{\"project\":\"delta\",\"stack\":\"agentspace-host-delta\",\"state\":\"ready\",\"instance_id\":\"{ID3}\"}}]}}\n"
        )
        .as_bytes(),
    );
    rig
}

/// How many `ssm` calls of `op` named `id`.
fn ssm_for(log: &Log, op: &str, id: &str) -> usize {
    ssm_calls(log, op)
        .iter()
        .filter(|r| r.args.iter().any(|a| a.contains(id)))
        .count()
}

#[test]
fn sync_all_waits_for_each_host_in_its_own_part_and_a_failed_run_is_not_a_failed_host() {
    let rig = all_rig();
    rig.script_checks(ID, &[Check::Answer("patched")]);
    rig.script_checks(ID2, &[Check::Answer("pending"), Check::Answer("failed")]);
    rig.script_checks(ID3, &[Check::Answer("patched")]);
    let Some(out) = rig.run(|rig| {
        let say = rig.say();
        let clock = FakeClock::new();
        rig.succeeded(
            rig.do_sync_all_clocked(&say, &clock),
            "A host whose patch run failed MUST NOT fail sync -All",
        );
        let log = rig.log();
        for (op, id, n) in [
            ("describe-instance-information", ID, 1),
            ("send-command", ID, 1),
            ("get-command-invocation", ID, 1),
            ("describe-instance-information", ID2, 2),
            ("send-command", ID2, 2),
            ("get-command-invocation", ID2, 2),
            ("describe-instance-information", ID3, 1),
            ("send-command", ID3, 1),
            ("get-command-invocation", ID3, 1),
        ] {
            let got = ssm_for(&log, op, id);
            rig.check(
                got == n,
                &format!("Each host MUST wait in its own part: {n} calls of `{op}` for one host, and {got} were made"),
            );
        }
        rig.same_list(
            "The warnings: one, for the host whose run failed, with its alias",
            &say.warnings(),
            &[failed_warning_text(ID2, &alias_of("demo"))],
        );
        let progress = say.progress_lines();
        for id in [ID, ID2, ID3] {
            rig.check(
                progress.iter().any(|l| *l == format!("Checking that {id} has finished this boot's patch run...")),
                "Each host's part MUST print its own `Checking that` line",
            );
        }
        rig.check(
            !progress.iter().any(|l| *l == format!("Patched: {ID2}")),
            "No `Patched` line for the host whose run failed",
        );
        rig.check(
            progress.iter().filter(|l| l.starts_with("Patched: ")).count() == 2,
            "`Patched` for the two hosts that finished their runs",
        );
    }) else {
        return;
    };
    assert!(
        !out.stderr.contains("hosts failed."),
        "A host whose patch run failed MUST NOT be counted in the closing count"
    );
}

#[test]
fn sync_all_ends_at_once_at_the_sign_in_failure_of_a_hosts_wait() {
    let rig = all_rig();
    rig.script_checks(ID, &[Check::Answer("patched")]);
    rig.script_checks(ID2, &[Check::SendSignIn]);
    let Some(out) = rig.run(|rig| {
        let say = rig.say();
        let clock = FakeClock::new();
        let f = rig.failure(rig.do_sync_all_clocked(&say, &clock), "sync -All");
        rig.same("The message", &f.message, SIGN_IN_MESSAGE);
        let log = rig.log();
        rig.check(
            !log.all_calls().iter().any(|c| {
                c.args
                    .iter()
                    .any(|a| a.contains(ID3) || a.contains(&alias_of("delta")))
            }),
            "No host after the sign-in failure MUST be reached",
        );
    }) else {
        return;
    };
    assert!(
        out.stderr.contains("Host      demo ") && !out.stderr.contains("Host      delta "),
        "No Host line MUST follow the sign-in failure's host"
    );
}

#[test]
fn sync_all_counts_a_host_whose_describe_failed_and_goes_on_to_the_next() {
    let rig = all_rig();
    rig.script_checks(ID, &[Check::Answer("patched")]);
    rig.script_checks(ID2, &[Check::DescribeFails]);
    rig.script_checks(ID3, &[Check::Answer("patched")]);
    let Some(out) = rig.run(|rig| {
        let say = rig.say();
        let clock = FakeClock::new();
        let f = rig.failure(rig.do_sync_all_clocked(&say, &clock), "sync -All");
        rig.same(
            "The closing message: one of five hosts failed",
            &f.message,
            "agentspace: 1 of 5 hosts failed.",
        );
        let log = rig.log();
        rig.check(
            ssm_for(&log, "describe-instance-information", ID3) == 1,
            "The host after the one whose describe failed MUST be synced",
        );
    }) else {
        return;
    };
    assert!(
        out.stderr
            .lines()
            .any(|l| l == format!("agentspace: {DESCRIBE_REFUSED}")),
        "The failed host's message MUST be printed"
    );
}

// ---------------------------------------------------------------- provision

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
                ssm_calls(&log, op).is_empty(),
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

// ---------------------------------------------------------------- deploy

#[test]
fn deploys_step_6_makes_the_waits_calls_after_its_install() {
    let rig = Rig::new(false);
    rig.make_ca();
    rig.with_deploy_inputs();
    // sync starts the host the new stack's output names, `ID2`.
    rig.script_checks(ID2, &[Check::Answer("patched")]);
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_deploy(&say), "deploy");
        let log = rig.log();
        let want = with_wait(
            expected_timeline(&fingerprint(rig), false, false),
            Want::new()
                .line(checking(ID2))
                .check(&Check::Answer("patched"))
                .line(patched(ID2)),
        );
        rig.same_list(
            "sync's rows, the wait between rows 4 and 5",
            &wait_timeline(&log),
            &want,
        );
        rig.check_ssm_args(&log, ID2);
    });
}

#[test]
fn deploy_for_a_host_makes_the_waits_calls_after_its_install() {
    let rig = host_rig(true);
    rig.seed_hosts(&[Seed::new(PROJECT, "ready").id(ID)]);
    rig.stack_status("CREATE_COMPLETE");
    rig.script_checks(ID2, &[Check::Answer("patched")]);
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_deploy_target(&say, PROJECT), "deploy -Host");
        let log = rig.log();
        let want = with_wait(
            expected_timeline(&fingerprint(rig), false, false),
            Want::new()
                .line(checking(ID2))
                .check(&Check::Answer("patched"))
                .line(patched(ID2)),
        );
        rig.same_list(
            "sync's rows, the wait between rows 4 and 5",
            &wait_timeline(&log),
            &want,
        );
        rig.check_ssm_args(&log, ID2);
    });
}
