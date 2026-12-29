//! A Windows host's provisioning run past its start: `sync`, `bootstrap` and the `resync`, which a platform
//! with no set-up row still takes (docs/operator.md, provision, steps 6 and 7 and Its log; The patch wait;
//! D132, D138 S1, D245 P2).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. Each test runs the crate's hidden
//! `provision_keyed_using` in a child of the test binary, under a throwaway home with a throwaway CA, with
//! stand-ins for the AWS CLI, ssh, scp and go. **They were `linux/arm64`'s until v1.19**, whose hosts are now
//! set up over two connections (`provision.rs`, `two_connections.rs`).
//!
//! The run's calls to its host, with no `CLAUDE.md` and no `go`: `sync` is ssh 1, scp 1 and 2 and ssh 2,
//! its install; the bootstrap is scp 3 and ssh 3; the resync is ssh 4, scp 4 and 5, ssh 5, its install, and
//! scp 6, which copies the install's warnings back.
#![cfg(windows)]

mod common;
mod hostcalls;
mod platformcalls;
mod waitcalls;

use std::time::Duration;

use agentspace_hosts::SetupCause;
use common::provlog::{LogLine, PATCH_FAILED_LINE};
use common::*;
use platformcalls::*;
use waitcalls::*;

/// The resync's own ssh that installs.
const RESYNC_INSTALL: u32 = 5;
/// The reason `install.ps1` gives after `install.ps1: warning: `, and another.
const ONE: &str = "the CloudWatch agent was not set up: the download failed";
const TWO: &str = "the event log could not be set to its size";
/// The host's install warnings file, which the resync copies back.
const WARNINGS_FILE: &str = "C:/ProgramData/agentspace/install-warnings";
/// The one line's reason when that copy failed.
const UNREAD: &str = "The install's warnings could not be read back from the host.";
const OLD: &str = "2026-11-19T00:00:00Z";
const COPYING: &str = "Copying box/windows to the instance...";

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

/// A run's lines whose `sync` and `bootstrap` went well, with `resync` as its resync's.
fn run_with(resync: &[&str]) -> Vec<String> {
    let mut names = svec(&[
        "run begun",
        "deploy done",
        "start done",
        "sync done",
        "bootstrap done",
    ]);
    names.extend(svec(resync));
    names.extend(svec(&["record done", "run done"]));
    names
}

/// The reasons of the run's `resync warning` lines.
fn warnings_of(rig: &Rig) -> Vec<String> {
    lines_of(rig)
        .into_iter()
        .filter(|l| l.outcome == "warning")
        .map(|l| l.reason.unwrap_or_default())
        .collect()
}

fn failed_patch(id: &str) -> String {
    format!(
        "agentspace: The patch run on {id} failed; sync goes on without it. Check: ssh {} cat C:/ProgramData/agentspace/patch.log",
        alias(WINDOWS)
    )
}

/// The run syncs, runs the bootstrap and syncs again, quietly, before it records the host `ready`. It makes
/// no `setup` line and no connection of a set-up's. (plant ds12-no-resync)
#[test]
fn a_windows_run_syncs_bootstraps_and_syncs_again_before_its_record() {
    let rig = windows_rig(false, |_| {});
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(run_windows(rig, &say), "provision");
        rig.same_list(
            "The run's own lines",
            &names_of(rig),
            &run_with(&["resync done"]),
        );
        let log = rig.log();
        let calls: Vec<String> = log
            .remote_calls()
            .iter()
            .map(|c| format!("{}#{}", c.name, c.n))
            .collect();
        rig.same_list(
            "The run's calls to its host",
            &calls,
            &svec(&[
                "ssh#1", "scp#1", "scp#2", "ssh#2", "scp#3", "ssh#3", "ssh#4", "scp#4", "scp#5",
                "ssh#5", "scp#6",
            ]),
        );
        let same = |a: u32, b: u32| {
            let of = |n: u32| {
                log.calls("ssh")
                    .iter()
                    .find(|c| c.n == n)
                    .map(|c| c.args.clone())
            };
            of(a).is_some() && of(a) == of(b)
        };
        rig.check(
            same(1, 4) && same(2, RESYNC_INSTALL) && !same(2, 3),
            "The resync MUST be the same two ssh as the first sync, and the bootstrap another",
        );
        let content = log
            .watched("ssh", RESYNC_INSTALL, "hosts.json")
            .unwrap_or("");
        rig.check(
            content.contains("\"state\":\"creating\""),
            "The host MUST NOT be `ready` before the second install",
        );
        let copying = say
            .progress_lines()
            .iter()
            .filter(|l| *l == COPYING)
            .count();
        rig.check(
            copying == 1,
            "The resync MUST print none of the first sync's lines again",
        );
        rig.check(
            rig.record_on(WINDOWS).fingerprint.is_some(),
            "A run whose resync was done MUST record its full run",
        );
    });
}

/// A failed `sync` or bootstrap fails the run at its own line, with its own cause, and nothing is run after
/// it.
fn failed_step(ssh: u32, name: &str, message: &str, cause: SetupCause) {
    let rig = windows_rig(false, |rig| rig.rule("ssh", ssh, "", 1, "", ""));
    let (name, message) = (name.to_string(), message.to_string());
    rig.run(move |rig| {
        let say = rig.say();
        let f = rig.failure(run_windows(rig, &say), "provision");
        rig.same("The failure's message", &f.message, &message);
        let lines = lines_of(rig);
        let last = lines.last().map(LogLine::name).unwrap_or_default();
        rig.same("The run's last line", &last, &format!("{name} failed"));
        rig.check(
            rig.log().calls("ssh").len() == ssh as usize,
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

#[test]
fn a_failed_sync_of_a_windows_run_fails_it() {
    let message = "agentspace: Removing the old staging folder on the instance failed.";
    failed_step(1, "sync", message, SetupCause::Sync);
}

#[test]
fn a_failed_bootstrap_of_a_windows_run_fails_it() {
    let message = "agentspace: The toolchain bootstrap failed on the instance.";
    failed_step(3, "bootstrap", message, SetupCause::Bootstrap);
}

/// A resync that fails is logged `resync failed` with its reason, and changes nothing else: no warning, the
/// host is recorded `ready` and the run exits 0. Its success is recorded with no full run's members (D162
/// Q2), and a failed install copies nothing back (D138 S1). An older run's note is removed at its end.
/// (plants ds12-no-resync, rb-after-failed-install)
#[test]
fn a_failed_resync_is_logged_and_the_host_is_still_recorded_ready() {
    let rig = windows_rig(false, |rig| {
        rig.rule("ssh", RESYNC_INSTALL, "", 1, "", "resync-install-failed\\n");
    });
    rig.write_home(
        &format!(".agentspace/hosts/{}/run-refused", host_name(WINDOWS)),
        b"2026-11-19T08:12:34Z This host's setup failed: place.\n",
    );
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(run_windows(rig, &say), "provision");
        rig.same_list("The run's own lines", &names_of(rig), &run_with(&["resync failed"]));
        let reason = lines_of(rig)
            .into_iter()
            .find(|l| l.step == "resync")
            .and_then(|l| l.reason);
        rig.check(
            reason.as_deref() == Some("Install on the instance failed."),
            "The resync's reason MUST be its own failure",
        );
        rig.check(say.warnings().is_empty(), "A failed resync MUST warn of nothing");
        rig.check(
            rig.log().calls("scp").len() == 5,
            "A failed install MUST copy nothing back",
        );
        let record = rig.record_on(WINDOWS);
        rig.check(
            record.state.as_str() == "ready"
                && record.last_success_at.is_some()
                && record.full_run_at.is_none()
                && record.fingerprint.is_none(),
            "A run whose resync failed MUST record its success alone, with neither full_run_at nor the fingerprint",
        );
        rig.check(
            agentspace_hosts::read_run_note(&rig.home, &key(WINDOWS)).is_none(),
            "A run that ended with no failure MUST remove the note",
        );
    });
}

/// The file the resync's install leaves on the host holds two warnings and a line that is not one. The
/// resync copies it back with one scp, logs the two in file order before `resync done`, prints neither, and
/// removes its copy. Step 6's install copies nothing back. (plants rb-none, rb-all-lines, rb-in-step6,
/// rb-copy-kept, resync-swap-not-logged)
#[test]
fn the_resyncs_install_warnings_are_read_back_and_logged_in_order() {
    let rig = windows_rig(false, |rig| {
        rig.serve_download(&format!(
            "install.ps1: warning: {ONE}\\nAn ordinary line\\ninstall.ps1: warning: {TWO}\\n"
        ));
    });
    let Some(out) = rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(run_windows(rig, &say), "provision");
        rig.same_list(
            "The run's own lines",
            &names_of(rig),
            &run_with(&["resync warning", "resync warning", "resync done"]),
        );
        rig.same_list("The warnings' reasons", &warnings_of(rig), &svec(&[ONE, TWO]));
        let host = host_name(WINDOWS);
        let copy = agentspace_hosts::host_log_path_keyed(&rig.home, &key(WINDOWS))
            .with_file_name("install-warnings");
        rig.check(copy.to_string_lossy().contains(&host), "The copy is in the host's folder");
        let down: Vec<Vec<String>> = rig
            .log()
            .calls("scp")
            .iter()
            .filter(|c| c.args.iter().any(|a| a.contains(WARNINGS_FILE)))
            .map(|c| c.args.clone())
            .collect();
        rig.check(
            down == [svec(&[
                "-o",
                "ClearAllForwardings=yes",
                "-q",
                &format!("{}:{WARNINGS_FILE}", alias(WINDOWS)),
                &copy.display().to_string(),
            ])],
            "The read-back MUST be one `scp -o ClearAllForwardings=yes -q <alias>:<file> <host folder>\\install-warnings`",
        );
        rig.check(!copy.exists(), "The local copy MUST be removed after it is read");
        rig.check(say.warnings().is_empty(), "The warnings go to the log alone");
    }) else {
        return;
    };
    assert!(
        !out.stderr.contains(ONE) && !out.stdout.contains(ONE),
        "The read-back's warnings MUST NOT be printed"
    );
}

/// A read-back whose scp exits 1 logs the one unread line and prints nothing, and the run goes on.
/// (plants rb-none, rb-unread-silent)
#[test]
fn a_failed_read_back_logs_the_one_unread_line_and_the_run_goes_on() {
    let rig = windows_rig(false, |rig| rig.rule("scp", 0, WARNINGS_FILE, 1, "", ""));
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(
            run_windows(rig, &say),
            "A failed read-back MUST NOT fail a run",
        );
        rig.same_list(
            "The run's own lines",
            &names_of(rig),
            &run_with(&["resync warning", "resync done"]),
        );
        rig.same_list(
            "The unread line's reason",
            &warnings_of(rig),
            &svec(&[UNREAD]),
        );
        rig.check(say.warnings().is_empty(), "Nothing MUST be printed of it");
        let copy = agentspace_hosts::host_log_path_keyed(&rig.home, &key(WINDOWS))
            .with_file_name("install-warnings");
        rig.check(!copy.exists(), "No local copy MUST be left");
    });
}

// ---------------------------------------------------------------- The patch wait of step 6

fn run_windows_clocked(
    rig: &Rig,
    say: &RecSay,
    clock: &FakeClock,
) -> Result<(), agentspace_operator_api::Failure> {
    rig.do_provision_keyed_clocked(say, &key(WINDOWS), clock)
}

/// Step 6 waits for the patch run after its install and before the bootstrap, through AWS.
#[test]
fn step_6_waits_for_the_patch_run_between_the_install_and_the_bootstrap() {
    let rig = windows_rig(false, |_| {});
    rig.script_checks(ID2, &[Check::Answer("patched")]);
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(run_windows(rig, &say), "provision");
        let mut calls: Vec<String> = Vec::new();
        for c in rig.log().all_calls() {
            if c.name != "aws" {
                calls.push(format!("{}#{}", c.name, c.n));
            } else if c.args[0] == "ssm" && c.args[1] != "get-parameter" {
                calls.push(format!("aws ssm {}", c.args[1]));
            }
        }
        rig.same_list(
            "sync's install, then the wait's calls, then the bootstrap's",
            &calls[..9.min(calls.len())],
            &[
                "ssh#1", "scp#1", "scp#2", "ssh#2", DESCRIBE, SEND, GET, "scp#3", "ssh#3",
            ]
            .map(String::from),
        );
        let texts: Vec<String> = lines_of(rig).into_iter().map(|l| l.text).collect();
        rig.check(
            texts.iter().any(|t| t == "sync done")
                && !texts.iter().any(|t| t.contains("patch run")),
            "A patched host's step 6 line MUST be `sync done` alone",
        );
    });
}

/// A patch run that failed is in step 6's line, exactly, and in the resync's one warning, whose own wait
/// finds it too. It is printed once, and the run goes on and records its host `ready`.
fn failed_patch_run(ready: bool, checks: Vec<Check>) {
    let rig = windows_rig(ready, |_| {});
    rig.script_checks(ID2, &checks);
    rig.run(|rig| {
        let say = rig.say();
        let clock = FakeClock::new();
        rig.succeeded(
            run_windows_clocked(rig, &say, &clock),
            "A failed patch run MUST NOT fail a provisioning run",
        );
        rig.same_list(
            "The run's own lines",
            &names_of(rig),
            &run_with(&["resync warning", "resync done"]),
        );
        rig.check(
            lines_of(rig)
                .iter()
                .filter(|l| l.text == PATCH_FAILED_LINE)
                .count()
                == 1,
            "Step 6's line alone MUST carry the patch run's failure",
        );
        let warned = failed_patch(ID2);
        let reason = warned.strip_prefix("agentspace: ").unwrap_or_default();
        rig.same_list("The resync's warning", &warnings_of(rig), &svec(&[reason]));
        rig.same_list(
            "What is printed, once",
            &say.warnings(),
            std::slice::from_ref(&warned),
        );
        rig.check(
            rig.record_on(WINDOWS).state.as_str() == "ready",
            "The host MUST be recorded `ready`",
        );
    });
}

#[test]
fn a_failed_patch_run_is_logged_in_step_6s_line_and_the_run_goes_on() {
    failed_patch_run(false, vec![Check::Answer("failed")]);
}

#[test]
fn a_failed_patch_run_after_pending_is_logged_the_same_way() {
    failed_patch_run(
        false,
        vec![Check::Answer("pending"), Check::Answer("failed")],
    );
}

#[test]
fn a_failed_patch_run_of_a_ready_windows_host_leaves_it_ready() {
    failed_patch_run(true, vec![Check::Answer("failed")]);
}

/// The resync's warnings are the read-back's, then its own patch wait's, both before `resync done`, and
/// none is printed: step 6's wait found the host patched. (plants resync-warn-dropped, resync-warn-printed,
/// rb-none, rb-in-step6)
#[test]
fn the_read_backs_warning_comes_before_the_resyncs_patch_wait_warning() {
    let rig = windows_rig(false, |rig| {
        rig.serve_download(&format!("install.ps1: warning: {ONE}\\n"));
    });
    rig.script_checks(ID2, &[Check::Answer("patched"), Check::Answer("failed")]);
    rig.run(|rig| {
        let say = rig.say();
        let clock = FakeClock::new();
        rig.succeeded(run_windows_clocked(rig, &say, &clock), "provision");
        rig.same_list(
            "The run's own lines",
            &names_of(rig),
            &run_with(&["resync warning", "resync warning", "resync done"]),
        );
        let patch = failed_patch(ID2);
        let patch = patch.strip_prefix("agentspace: ").unwrap_or_default();
        rig.same_list(
            "The warnings' reasons",
            &warnings_of(rig),
            &svec(&[ONE, patch]),
        );
        rig.check(say.warnings().is_empty(), "The resync MUST stay quiet");
    });
}

/// A patch check that AWS refuses fails the run at its `sync` at once, with the cause `refused`, which wins
/// over the step's (D195 R4, D197 W1).
#[test]
fn a_refused_patch_check_fails_the_sync_and_leaves_the_hosts_note() {
    let rig = windows_rig(false, |rig| {
        rig.rule(
            "aws",
            0,
            "send-command",
            254,
            "",
            "An error occurred (AccessDeniedException) when calling the SendCommand operation\\n",
        )
    });
    rig.run(|rig| {
        let say = rig.say();
        let f = rig.failure(run_windows(rig, &say), "provision");
        rig.check(
            agentspace_box::is_refused_check(&f.message),
            "The failure MUST be the refused patch check",
        );
        let last = names_of(rig).pop().unwrap_or_default();
        rig.same("The run's last line", &last, "sync failed");
        let note = agentspace_hosts::read_run_note(&rig.home, &key(WINDOWS));
        rig.check(
            note.is_some_and(|n| n.cause == SetupCause::Refused),
            "The note MUST be `refused`",
        );
    });
}

/// A wait that runs out fails step 6 after 30 minutes, and nothing follows it: a host never ready is
/// recorded failed, and one that was is left `ready`.
fn deadline(ready: bool) {
    let rig = windows_rig(ready, |_| {});
    rig.script_checks(ID2, &[Check::Offline]);
    rig.run(move |rig| {
        let say = rig.say();
        let clock = FakeClock::new();
        let f = rig.failure(run_windows_clocked(rig, &say, &clock), "provision");
        let message = format!(
            "agentspace: {ID2} did not finish its patch run within 30 minutes; check: ssh {} cat C:/ProgramData/agentspace/patch.log",
            alias(WINDOWS)
        );
        rig.same("The run's failure", &f.message, &message);
        rig.check(
            clock.elapsed() == Duration::from_secs(30 * 60),
            "The wait MUST last 30 minutes from its start",
        );
        let lines = lines_of(rig);
        let names: Vec<String> = lines.iter().map(LogLine::name).collect();
        rig.same_list(
            "The run's own lines",
            &names,
            &svec(&["run begun", "deploy done", "start done", "sync failed"]),
        );
        rig.check(
            lines.last().and_then(|l| l.reason.as_deref()) == message.strip_prefix("agentspace: "),
            "The failed line's reason MUST be the wait's message",
        );
        let record = rig.record_on(WINDOWS);
        rig.check(
            record.state.as_str() == if ready { "ready" } else { "failed" }
                && record.instance_id.as_deref() == Some(ID2),
            "The record MUST keep the instance, and `ready` alone if it was",
        );
        rig.check(
            rig.log().calls("ssh").len() == 2,
            "The bootstrap MUST NOT follow a wait that ran out",
        );
        rig.check(
            matches!(
                agentspace_hosts::try_run_lock_keyed(&rig.home, &key(WINDOWS)),
                Ok(Some(_))
            ),
            "provision.lock MUST be released when the run fails",
        );
    });
}

#[test]
fn a_windows_run_whose_wait_runs_out_records_a_new_host_failed() {
    deadline(false);
}

#[test]
fn a_windows_run_whose_wait_runs_out_leaves_a_ready_host_ready() {
    deadline(true);
}
