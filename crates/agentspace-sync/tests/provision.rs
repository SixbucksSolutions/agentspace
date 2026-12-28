//! `provision`'s run that succeeds: its steps in order, the records it writes, its log, its locks and
//! its folder (docs/operator.md, provision; The operator's folder, one per command; docs/state.md,
//! The host registry, Its states, A host's folder, The provisioning run's log and lock).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. Each test runs the crate's hidden
//! `provision_using` in a child of the test binary, under a throwaway home with a throwaway CA, with
//! stand-ins for the AWS CLI, ssh, scp and go. Every stand-in records, at each call, the registry's
//! content and whether the run's lock and the registry's lock are held, which is how a test sees
//! what a record said while a step ran. The failures are in `provision_failures`.
//!
//! **The last step calls the EC2 driver's `place_pending`** (#0150). The tests of what it
//! placed and left pending run against it; the others accept either outcome of that step, or make
//! the whole call fail with a lease state file that is not valid (driver.md, place_pending,
//! step 2.2).
#![cfg(windows)]

mod common;
mod hostcalls;

use common::hosts::*;
use common::provlog::LogLine;
use common::times::{now_secs, parse_utc};
use common::*;
use hostcalls::setup::*;

const COPYING: &str = "Copying box/system to the instance...";
const RUNNING: &str = "Running the toolchain bootstrap on the instance...";

/// The messages of a run that matter here, in order, for a host that is `project`'s.
fn expected_messages(project: &str, id: &str, sign_in: bool) -> Vec<String> {
    let mut v = vec![
        format!("Provisioning the host of '{project}'..."),
        format!("Deploying stack '{}' in us-east-2...", stack_of(project)),
        format!("Instance: {id}"),
        COPYING.to_string(),
        RUNNING.to_string(),
        format!("Bootstrapped: {id}"),
        format!("Recorded the host of '{project}' as ready."),
    ];
    if sign_in {
        v.push(sign_in_line(project));
    }
    v
}

fn run_messages(say: &RecSay, project: &str) -> Vec<String> {
    let keep = expected_messages(project, ID2, true);
    say.progress_lines()
        .into_iter()
        .filter(|l| {
            keep.contains(l) || l.starts_with("Instance: ") || l.starts_with("Bootstrapped: ")
        })
        .collect()
}

/// Checks the run's own lines: the seven steps in order, `resync` after `bootstrap` and before
/// `record` (D132), `place` either way, then `run done`.
fn check_own_lines(rig: &Rig, project: &str) -> Vec<LogLine> {
    let lines = rig.own_log_lines(project);
    let names: Vec<String> = lines.iter().map(LogLine::name).collect();
    rig.check(
        names.len() == 9
            && names[..7]
                == svec(&[
                    "run begun",
                    "deploy done",
                    "start done",
                    "sync done",
                    "bootstrap done",
                    "resync done",
                    "record done",
                ])[..]
            && (names[7] == "place done" || names[7] == "place failed")
            && names[8] == "run done",
        &format!(
            "A run's own lines MUST be run begun, then done for each step it reached in order, then run done; they were {names:?}"
        ),
    );
    rig.check(
        lines
            .iter()
            .all(|l| l.reason.is_none() || l.outcome == "failed")
            && lines.iter().all(|l| (now_secs() - l.time).abs() < 600),
        "A line's time MUST be the time it was written, in UTC, and `reason` is for `failed` alone",
    );
    lines
}

/// The log holds the run's own lines alone (operator.md, provision, Its log; state.md, The
/// provisioning run's log; architect, 2026-11-21, for v0.07-T03): every line is one of them, and
/// the programs' output, which goes to the run's streams, is not in it.
fn check_log_holds_own_lines_alone(rig: &Rig, project: &str) {
    let text = rig.provision_log(project).unwrap_or_default();
    rig.check(
        !text.is_empty()
            && text
                .lines()
                .all(|l| common::provlog::parse_log_line(l).is_some()),
        &format!("Every line of the log MUST be one of the run's own lines:\n{text}"),
    );
    for out in [DEPLOY_OUT, INSTALL_OUT, BOOTSTRAP_OUT] {
        rig.check(
            !text.contains(out),
            &format!("The programs' output MUST NOT be copied into the log, and `{out}` is in it"),
        );
    }
}

#[test]
fn the_log_holds_the_runs_own_lines_alone_and_the_programs_output_goes_to_its_streams() {
    let rig = prov_rig(Kind::NoRecord);
    let Some(out) = rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_provision(&say, PROJECT), "provision");
        check_log_holds_own_lines_alone(rig, PROJECT);
        let log = rig.provision_log(PROJECT).unwrap_or_default();
        let deploy: Vec<&str> = log
            .lines()
            .filter_map(|l| l.split_once(' '))
            .map(|(_, line)| line)
            .take(3)
            .collect();
        rig.check(
            deploy.len() == 3
                && deploy[0] == "run begun"
                && deploy[1] == format!("deploy unshared reason={}", common::provlog::UNSHARED)
                && deploy[2].starts_with("deploy done"),
            &format!("The log MUST say why the new host shares nothing, right after `run begun`: {deploy:?}"),
        );
    }) else {
        return;
    };
    for line in [DEPLOY_OUT, INSTALL_OUT, BOOTSTRAP_OUT] {
        assert!(
            out.stdout.contains(line),
            "Each program's output MUST pass through to the run's stdout: `{line}` is missing"
        );
    }
}
/// Every step in order, `resync` among them (D132). (plant ds12-no-resync)
#[test]
fn a_new_hosts_run_records_it_creating_then_ready_and_runs_every_step_in_order() {
    let rig = prov_rig(Kind::NoRecord);
    let Some(out) = rig.run(|rig| {
        let (stack, alias) = names();
        let say = rig.say();
        rig.succeeded(rig.do_provision(&say, PROJECT), "provision");
        let log = rig.log();

        // The log's own lines; that it holds nothing else is another test's.
        check_own_lines(rig, PROJECT);

        // The messages, the sign-in line last.
        rig.same_list(
            "The run's messages",
            &run_messages(&say, PROJECT),
            &expected_messages(PROJECT, ID2, true),
        );
        let events = say.events.borrow();
        rig.check(
            events.last().is_some_and(|(k, t)| k == "progress" && *t == sign_in_line(PROJECT)),
            "The sign-in line MUST be the run's last line, after step 9's warning if there was one",
        );
        drop(events);

        // What the registry said while each step ran.
        let at_first = log.watched("aws", 1, "hosts.json").unwrap_or("");
        let start = record_in(at_first, PROJECT);
        let attempt = attempt_in(&start);
        rig.check(
            state_is(&start, "creating")
                && !start.contains("instance_id")
                && attempt.as_deref().and_then(parse_utc).is_some_and(|t| (now_secs() - t).abs() < 600)
                && start.contains(&format!("\"stack\":\"{stack}\"")),
            &format!("When step 4 begins, the new record MUST be `creating` with the stack's name, the run's start time and no instance ID: {start}"),
        );
        for (prog, n) in [("ssh", 1), ("ssh", 4)] {
            let record = record_in(log.watched(prog, n, "hosts.json").unwrap_or(""), PROJECT);
            rig.check(
                state_is(&record, "creating") && record.contains(&format!("\"instance_id\":\"{ID2}\"")),
                &format!("While sync and bootstrap run, the record MUST be `creating` and hold the instance ID step 4 wrote: {record}"),
            );
        }
        let done = rig.record(PROJECT);
        rig.check(
            done.state.as_str() == "ready"
                && done.instance_id.as_deref() == Some(ID2)
                && done.last_attempt_at == attempt
                && done.stack == stack,
            "Step 8 MUST record the host `ready` with the instance ID, leaving last_attempt_at as step 3 wrote it",
        );
        rig.check(
            rig.read_hosts().hosts[0].project == "swimcoach",
            "swimcoach's record MUST stay first in the registry",
        );

        // The locks: the run's held at every call, the registry's never.
        let run_lock = log.probed("provision.lock");
        let registry_lock = log.probed("hosts.lock");
        rig.check(
            !run_lock.is_empty() && run_lock.iter().all(|p| p.2),
            "provision.lock MUST be held for the whole run, at every program it started",
        );
        rig.check(
            !registry_lock.is_empty() && registry_lock.iter().all(|p| !p.2),
            "hosts.lock MUST NOT be held while a program runs",
        );
        rig.check(
            matches!(agentspace_hosts::try_run_lock(&rig.home, PROJECT), Ok(Some(_))),
            "provision.lock MUST be released when the run ends",
        );

        // Step 5 and the rest go over the host's alias, from one folder of the run's own.
        for c in log.calls("ssh") {
            rig.check(c.args.contains(&alias), "Every ssh of the run MUST name the host's alias");
        }
        // The resync's read-back of the install warnings copies from the host's alias (D138 S1);
        // every other scp copies to it.
        for c in log.calls("scp") {
            let to_host = c.args.last().is_some_and(|a| a.starts_with(&format!("{alias}:")));
            let from_host = c.args.len() >= 2
                && c.args[c.args.len() - 2] == format!("{alias}:/var/lib/agentspace/install-warnings");
            rig.check(
                to_host || from_host,
                "Every scp of the run MUST copy to the host's alias, but the read-back, which copies from it",
            );
        }
        let aws = log.calls("aws");
        rig.same_list(
            "The read of what is shared",
            &aws[2].args,
            &shared_read_args(),
        );
        rig.check(
            say.progress_lines().iter().filter(|l| *l == NOTHING_SHARED).count() == 1,
            "The run MUST say once that its host makes its own role and group",
        );
        let template = template_arg(&aws[3].args);
        rig.same_list(
            "The cloudformation deploy call",
            &aws[3].args,
            &deploy_call_args(&stack, &template, &creation_overrides(rig, &stack)),
        );
        let hex = check_template(rig, &log, 4, &template);
        rig.same(
            "The folder of the template and of box/system: one for the whole run",
            &common::expect::command_folder_of(&log.calls("scp")[0].args[4]).unwrap_or_default(),
            &hex,
        );
        rig.check(
            rig.command_folders().is_empty(),
            "The run's folder MUST be removed as the run ends",
        );
        rig.check(
            rig.cert_info(PROJECT).key_id == format!("operator-{PROJECT}")
                && rig.alias_file(PROJECT).is_file(),
            "The run's sync MUST leave the operator's certificate and alias for the host",
        );
        common::expect::check_environment(rig, &log);

        // Step 9 either placed the leases or failed, with the warning and the leases pending.
        let place = rig.own_log_lines(PROJECT);
        let failed = place.get(7).is_some_and(|l| l.outcome == "failed");
        let warnings = say.warnings();
        if failed {
            // The reason's own last period is the warning's `;` position, as the spec's text reads.
            let reason = place[7].reason.clone().unwrap_or_default();
            let reason = reason.trim_end_matches('.').to_string();
            rig.check(
                warnings.len() == 1
                    && warnings[0].contains(&format!("The pending leases of '{PROJECT}' could not be placed: "))
                    && warnings[0].ends_with("; the next run places them.")
                    && warnings[0].contains(&reason),
                &format!("A failed step 9 MUST warn `agentspace: The pending leases of '<project>' could not be placed: <reason>; the next run places them.`: {warnings:?}"),
            );
        } else {
            rig.check(warnings.is_empty(), "A run whose leases were placed warns of nothing");
        }
    }) else {
        return;
    };
    assert!(
        out.stdout.contains(DEPLOY_OUT) && out.stdout.contains(INSTALL_OUT),
        "The programs' output MUST also pass through to the run's stdout"
    );
}

/// A resize or any run on a `ready` host runs every step, `resync` among them (D132).
/// (plant ds12-no-resync)
#[test]
fn a_ready_hosts_run_writes_only_the_attempt_at_its_start_and_keeps_ready_throughout() {
    let rig = prov_rig(Kind::Ready);
    rig.run(|rig| {
        let (stack, _) = names();
        let say = rig.say();
        rig.succeeded(rig.do_provision(&say, PROJECT), "provision");
        let log = rig.log();
        check_own_lines(rig, PROJECT);

        // Step 3 wrote last_attempt_at and nothing else: still `ready`, still the old instance ID.
        let first = record_in(log.watched("aws", 1, "hosts.json").unwrap_or(""), PROJECT);
        let attempt = attempt_in(&first);
        rig.check(
            state_is(&first, "ready")
                && first.contains(&format!("\"instance_id\":\"{ID}\""))
                && attempt.as_deref().and_then(parse_utc).is_some_and(|t| (now_secs() - t).abs() < 600)
                && attempt.as_deref() != Some(OLD_ATTEMPT),
            &format!("A ready host's record MUST stay `ready` and change only last_attempt_at at the run's start: {first}"),
        );
        // At every call of the run the record said `ready`: the project's leases kept reaching it.
        let states = log.watched_calls("hosts.json");
        rig.check(
            !states.is_empty()
                && states
                    .iter()
                    .all(|(_, _, c)| state_is(&record_in(c, PROJECT), "ready")),
            "A run MUST never take a ready host out of ready, not for one moment",
        );
        let done = rig.record(PROJECT);
        rig.check(
            done.state.as_str() == "ready"
                && done.instance_id.as_deref() == Some(ID2)
                && done.last_attempt_at == attempt
                && done.stack == stack,
            "A record that was ready keeps ready, with the instance ID the run learned, and the attempt step 3 wrote",
        );

        // Its deploy updated the stack: no parameter at all.
        let aws = log.calls("aws");
        rig.check(
            aws[1].args == deploy_call_args(&stack, &template_arg(&aws[1].args), &[]),
            "A run on a host whose stack exists MUST deploy with no parameter, so every one keeps its value",
        );
        rig.check(
            !say.progress_lines().iter().any(|l| l.contains("gh in on this host once")),
            "A host that was already ready has had its sign-ins: no sign-in line",
        );
        rig.same_list(
            "The run's messages",
            &run_messages(&say, PROJECT),
            &expected_messages(PROJECT, ID2, false),
        );
    });
}

/// What each ssh of a run is, in order: `install` for one that runs the staged install, `bootstrap`
/// for the bootstrap's `bash -s`, and `other` for the rest, with its call number.
fn ssh_kinds(log: &Log) -> Vec<(u32, &'static str)> {
    log.calls("ssh")
        .iter()
        .map(|c| {
            let kind = if c.args.iter().any(|a| a.contains("install.sh")) {
                "install"
            } else if c.args.last().is_some_and(|a| a.contains("bash -s")) {
                "bootstrap"
            } else {
                "other"
            };
            (c.n, kind)
        })
        .collect()
}

/// D132, Q1's ruling: after its bootstrap the run syncs again, so the swap step finds the
/// bootstrap's marker and makes the swap file, and step 8 records the host `ready` only after that
/// second install: a new host's record is still `creating` while it runs. The resync is quiet, so
/// none of the first sync's lines is printed twice. (plant ds12-no-resync)
#[test]
fn a_run_resyncs_after_its_bootstrap_and_before_its_record() {
    let rig = prov_rig(Kind::NoRecord);
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_provision(&say, PROJECT), "provision");
        let log = rig.log();
        let kinds = ssh_kinds(&log);
        let order: Vec<String> = kinds
            .iter()
            .filter(|(_, k)| *k != "other")
            .map(|(_, k)| k.to_string())
            .collect();
        let last_install = kinds.iter().rev().find(|(_, k)| *k == "install").map(|(n, _)| *n);
        let record_then = last_install
            .map(|n| record_in(log.watched("ssh", n, "hosts.json").unwrap_or(""), PROJECT))
            .unwrap_or_default();
        let copying = say
            .progress_lines()
            .iter()
            .filter(|l| *l == COPYING)
            .count();
        rig.same_list(
            "The run's installs and bootstrap in order, whether the record was still creating at the last install, and how often the sync's first line was printed",
            &[
                order.join(","),
                state_is(&record_then, "creating").to_string(),
                copying.to_string(),
            ],
            &svec(&["install,bootstrap,install", "true", "1"]),
        );
    });
}

/// D132, Q1's ruling: a resync that fails is logged `resync failed` with its reason, and changes
/// nothing else: no warning, step 8 still records the host `ready`, the run places its leases, and
/// it exits 0. From v1.06 its success is recorded with no full run's members (D162 Q2). The resync's install is the run's sixth ssh: sync's three, the bootstrap's, then
/// the resync's removal of the staging folder and its install. A failed install copies nothing back
/// (D138 S1, ruled a third time for #0350): no scp names the install warnings file.
/// (plants ds12-no-resync, rb-after-failed-install)
#[test]
fn a_failed_resync_is_logged_and_the_host_is_still_recorded_ready() {
    let rig = prov_rig_with(Kind::NoRecord, |rig| {
        rig.rule("ssh", 6, "install.sh", 1, "", "resync-install-failed\\n");
    });
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_provision(&say, PROJECT), "provision");
        let lines = rig.own_log_lines(PROJECT);
        let resync = lines
            .iter()
            .find(|l| l.step == "resync")
            .and_then(|l| l.reason.clone())
            .unwrap_or_default();
        rig.same_list(
            "The run's own lines, the resync's reason, the record's state and the warnings",
            &[
                lines.iter().map(LogLine::name).collect::<Vec<_>>().join(","),
                resync,
                rig.record(PROJECT).state.as_str().to_string(),
                say.warnings().len().to_string(),
            ],
            &svec(&[
                "run begun,deploy done,start done,sync done,bootstrap done,resync failed,record done,place done,run done",
                "Install on the instance failed.",
                "ready",
                "0",
            ]),
        );
        rig.check(
            !rig.log()
                .calls("scp")
                .iter()
                .any(|c| c.args.iter().any(|a| a.contains("install-warnings"))),
            "A failed install MUST copy nothing back",
        );
        // The run succeeded, but its resync did not log `resync done`: its success is recorded
        // alone, with no full run's time and no fingerprint (D162 Q2).
        let record = rig.record(PROJECT);
        rig.check(
            record.last_success_at.is_some()
                && record.full_run_at.is_none()
                && record.fingerprint.is_none(),
            "A run whose resync failed MUST record its success alone, with neither full_run_at nor the fingerprint",
        );
    });
}

/// The swap step's reason, as `install.sh` gives it after `install.sh: warning: ` (D138 S1, "Ruled
/// again for #0350").
const SWAP_REASON: &str = "the swap file is not as pinned: no room left; the host is usable, and the next sync tries again";
/// The CloudWatch agent step's reason, likewise.
const CW_REASON: &str = "the CloudWatch agent was not set up: the download failed; memory is not reported, the host is usable, and the next sync tries again";
/// The host's install warnings file, which the resync copies back (pin P1 of E1.2-T03-S01).
const WARNINGS_FILE: &str = "/var/lib/agentspace/install-warnings";
/// The one line's reason when the read-back failed (pin P7 of E1.2-T03-S01).
const UNREAD: &str = "The install's warnings could not be read back from the host.";

/// The install warnings file the stand-in `scp` serves for these cases, in the stand-in's form
/// (`\n` a line feed): the swap warning, a line that is not a warning, then the CloudWatch
/// agent's warning.
fn served_warnings() -> String {
    format!(
        "install.sh: warning: {SWAP_REASON}\\nReading package lists...\\ninstall.sh: warning: {CW_REASON}\\n"
    )
}

/// Each ssh and scp of the run in order: an ssh as its kind ([`ssh_kinds`]'s), and an scp as
/// `scp-down` when it copies from the host (its next-to-last argument names the host's alias) and
/// `scp-up` otherwise.
fn remote_kinds(log: &Log, alias: &str) -> Vec<String> {
    let kinds = ssh_kinds(log);
    log.remote_calls()
        .iter()
        .filter_map(|c| match c.name.as_str() {
            "ssh" => kinds
                .iter()
                .find(|(n, _)| *n == c.n)
                .map(|(_, k)| format!("ssh-{k}")),
            "scp" => {
                let from = c.args.len().checked_sub(2).and_then(|i| c.args.get(i));
                Some(
                    if from.is_some_and(|a| a.starts_with(&format!("{alias}:"))) {
                        "scp-down".to_string()
                    } else {
                        "scp-up".to_string()
                    },
                )
            }
            _ => None,
        })
        .collect()
}

/// D138 S1, ruled a third time for #0350: the file the resync's install leaves on the host holds
/// two warnings and a line that is not one. The resync copies it back and logs the two, in file
/// order, as `resync warning` lines between `bootstrap done` and `resync done`; step 6's install
/// copies nothing back, so no `warning` line comes before `sync done`. The lines of `place` are
/// left out, since its outcome is not this case's. (plants rb-none, rb-all-lines, rb-in-step6,
/// resync-swap-not-logged)
#[test]
fn the_resyncs_install_warnings_are_read_back_and_logged_in_order_before_resync_done() {
    let rig = prov_rig_with(Kind::NoRecord, |rig| {
        rig.serve_download(&served_warnings());
    });
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_provision(&say, PROJECT), "provision");
        let lines = rig.own_log_lines(PROJECT);
        let names: Vec<String> = lines
            .iter()
            .filter(|l| l.step != "place")
            .map(LogLine::name)
            .collect();
        rig.same_list(
            "The run's own lines but place's: the two warnings between bootstrap and resync done, and none before sync done",
            &names,
            &svec(&[
                "run begun",
                "deploy done",
                "start done",
                "sync done",
                "bootstrap done",
                "resync warning",
                "resync warning",
                "resync done",
                "record done",
                "run done",
            ]),
        );
        let reasons: Vec<String> = lines
            .iter()
            .filter(|l| l.outcome == "warning")
            .map(|l| l.reason.clone().unwrap_or_default())
            .collect();
        rig.same_list(
            "The warnings' reasons: each line after `install.sh: warning: `, in file order",
            &reasons,
            &svec(&[SWAP_REASON, CW_REASON]),
        );
    });
}

/// D138 S1, ruled a third time for #0350 (pins P5 and P6): the resync's one `scp` comes right after
/// its install's ssh, before anything else, and is exactly `-o ClearAllForwardings=yes -q
/// <alias>:/var/lib/agentspace/install-warnings <the host's folder>\install-warnings`; step 6's
/// install is followed by no such copy; the local copy is gone when the run ends; and the run
/// prints nothing of the warnings, while both installs' stderr lines reach the run's stderr
/// unchanged and in order, inherited. (plants rb-none, rb-in-step6, rb-copy-kept)
#[test]
fn only_the_resyncs_install_is_followed_by_one_scp_back_and_its_copy_is_removed() {
    let step6 = ["step6-install-before", "step6-install-after"];
    let resync = ["resync-install-before", "resync-install-after"];
    let stderr_of = |lines: &[&str]| format!("{}\\n", lines.join("\\n"));
    let rig = prov_rig_with(Kind::NoRecord, |rig| {
        let out = format!("{INSTALL_OUT}\\n");
        rig.seq("ssh", "install.sh", 0, &out, &stderr_of(&step6[..]));
        rig.seq("ssh", "install.sh", 0, &out, &stderr_of(&resync[..]));
        rig.serve_download(&served_warnings());
    });
    let Some(out) = rig.run(|rig| {
        let alias = alias_of(PROJECT);
        let say = rig.say();
        rig.succeeded(rig.do_provision(&say, PROJECT), "provision");
        let log = rig.log();
        // Step 6's install and the resync's, each with the call right after it: nothing copied
        // back after the first, whose next call is Codex's rules' ssh, the one copy back right after
        // the second, and no other copy back.
        let kinds = remote_kinds(&log, &alias);
        let installs: Vec<usize> = kinds
            .iter()
            .enumerate()
            .filter(|(_, k)| *k == "ssh-install")
            .map(|(i, _)| i)
            .collect();
        let after = |i: usize| kinds.get(i + 1).cloned().unwrap_or_default();
        rig.same_list(
            "The installs, the call after each, and how many copies back the run made",
            &[
                installs.len().to_string(),
                installs.first().map(|i| after(*i)).unwrap_or_default(),
                installs.last().map(|i| after(*i)).unwrap_or_default(),
                kinds.iter().filter(|k| *k == "scp-down").count().to_string(),
            ],
            &svec(&["2", "ssh-other", "scp-down", "1"]),
        );
        let copy = agentspace_hosts::host_log_path(&rig.home, PROJECT).with_file_name("install-warnings");
        let down: Vec<Vec<String>> = log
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
                &format!("{alias}:{WARNINGS_FILE}"),
                &copy.display().to_string(),
            ])],
            "The read-back MUST be one `scp -o ClearAllForwardings=yes -q <alias>:/var/lib/agentspace/install-warnings <host folder>\\install-warnings`",
        );
        rig.check(!copy.exists(), "The local copy MUST be removed after it is read");
        rig.check(
            say.warnings().is_empty(),
            "The resync's warnings go to the log alone: none is printed",
        );
        rig.check(
            !say.progress_lines()
                .iter()
                .any(|l| l.contains(SWAP_REASON) || l.contains(CW_REASON) || l.contains("install-warnings")),
            "The operator MUST print no line of the read-back",
        );
    }) else {
        return;
    };
    // The child's stderr holds the harness's lines too; only the installs' own lines are compared.
    let planted: Vec<&str> = step6.iter().chain(resync.iter()).copied().collect();
    let passed: Vec<String> = out
        .stderr
        .lines()
        .filter(|l| planted.contains(l))
        .map(str::to_string)
        .collect();
    assert_eq!(
        passed,
        svec(&planted),
        "Both installs' stderr lines MUST reach the run's stderr, unchanged and in order"
    );
    assert!(
        !out.stderr.contains(SWAP_REASON) && !out.stdout.contains(SWAP_REASON),
        "The read-back's warnings MUST NOT be printed"
    );
}

/// D138 S1, ruled a third time for #0350 (pin P7): a read-back whose scp exits 1 logs the one
/// unread line between `bootstrap done` and `resync done`, prints nothing, and the run goes on and
/// exits 0, the host recorded `ready`. (plants rb-none, rb-unread-silent)
#[test]
fn a_failed_read_back_logs_the_one_unread_line_and_the_run_goes_on() {
    let rig = prov_rig_with(Kind::NoRecord, |rig| {
        rig.rule("scp", 0, WARNINGS_FILE, 1, "", "");
    });
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(
            rig.do_provision(&say, PROJECT),
            "A failed read-back MUST NOT fail a provisioning run",
        );
        let lines = rig.own_log_lines(PROJECT);
        let names: Vec<String> = lines
            .iter()
            .filter(|l| l.step != "place")
            .map(LogLine::name)
            .collect();
        let reasons: Vec<String> = lines
            .iter()
            .filter(|l| l.outcome == "warning")
            .map(|l| l.reason.clone().unwrap_or_default())
            .collect();
        rig.same_list(
            "The run's own lines but place's, the unread line's reason, the record's state and the warnings printed",
            &[
                names.join(","),
                reasons.join("|"),
                rig.record(PROJECT).state.as_str().to_string(),
                say.warnings().len().to_string(),
            ],
            &svec(&[
                "run begun,deploy done,start done,sync done,bootstrap done,resync warning,resync done,record done,run done",
                UNREAD,
                "ready",
                "0",
            ]),
        );
        rig.check(
            !agentspace_hosts::host_log_path(&rig.home, PROJECT)
                .with_file_name("install-warnings")
                .exists(),
            "No local copy MUST be left",
        );
    });
}

/// A run on a host whose record is `kind` records it `creating` first and ends it `ready`.
fn never_ready_case(kind: Kind) {
    let rig = prov_rig(kind);
    rig.run(move |rig| {
        let say = rig.say();
        rig.succeeded(rig.do_provision(&say, PROJECT), "provision");
        let log = rig.log();
        let first = record_in(log.watched("aws", 1, "hosts.json").unwrap_or(""), PROJECT);
        rig.check(
            state_is(&first, "creating") && attempt_in(&first).is_some(),
            &format!("A {kind:?} record MUST be set `creating`, with the run's start time, when the run begins: {first}"),
        );
        let done = rig.record(PROJECT);
        rig.check(
            done.state.as_str() == "ready" && done.instance_id.as_deref() == Some(ID2),
            "The run MUST end by recording the host ready",
        );
        rig.check(
            say.events
                .borrow()
                .last()
                .is_some_and(|(_, t)| *t == sign_in_line(PROJECT)),
            "A host that was not ready when the run began gets the sign-in line, last",
        );
    });
}

#[test]
fn a_creating_hosts_run_records_it_creating_first_and_ends_ready() {
    never_ready_case(Kind::Creating);
}

#[test]
fn a_failed_hosts_run_records_it_creating_first_and_ends_ready() {
    never_ready_case(Kind::Failed);
}

#[test]
fn a_quiet_run_prints_nothing_of_its_own_and_still_writes_its_log() {
    let rig = prov_rig(Kind::NoRecord);
    rig.run(|rig| {
        let say = rig.quiet_say();
        rig.succeeded(rig.do_provision(&say, PROJECT), "provision");
        rig.check(
            say.events.borrow().is_empty(),
            "-Quiet MUST suppress every progress message and warning of every step",
        );
        rig.check(
            rig.own_log_names(PROJECT).first().map(String::as_str) == Some("run begun")
                && rig.own_log_names(PROJECT).last().map(String::as_str) == Some("run done"),
            "-Quiet MUST NOT change the log",
        );
    });
}

#[test]
fn a_run_whose_leases_were_placed_logs_place_done_and_warns_of_nothing() {
    let rig = prov_rig(Kind::NoRecord);
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_provision(&say, PROJECT), "provision");
        let lines = rig.own_log_lines(PROJECT);
        let names: Vec<String> = lines.iter().map(LogLine::name).collect();
        rig.check(
            names.len() == 9 && names[7] == "place done" && names[8] == "run done",
            &format!("A run MUST log `place done` after `record done`, then `run done`: {names:?}"),
        );
        rig.check(
            lines.get(7).and_then(|l| l.field.as_deref()) == Some("placed=0"),
            "With no pending lease, `place done` MUST log that it placed none",
        );
        rig.check(
            say.warnings().is_empty(),
            "A run whose leases were placed warns of nothing",
        );
    });
}

// ---------------------------------------------------------------- Step 9's result in the log

/// A lease state file record of a `pending` lease of `project`, placed by the EC2 driver.
fn pending_lease(id: &str, project: &str) -> String {
    format!(
        "{{\"id\":\"{id}\",\"project\":\"{project}\",\"state\":\"pending\",\"platform\":\"linux/arm64\",\"profile\":\"agent-linux\",\"size\":\"m\",\"ttl_seconds\":28800,\"created_at\":\"2026-11-21T08:00:00Z\",\"driver\":\"ec2\"}}"
    )
}

const LEASE_A: &str = "8d41b6a2-0c3e-4f57-a1d9-2e6b7c8f9a01";
const LEASE_B: &str = "1f2e3d4c-5b6a-4978-8a1b-2c3d4e5f6a7b";
const LEASE_OTHER: &str = "c0ffee00-1234-4abc-8def-0123456789ab";

#[test]
fn a_failed_place_pending_is_logged_with_its_reason_warned_and_the_run_still_succeeds() {
    // A lease state file that is not valid fails the whole call (driver.md, place_pending, step
    // 2.2). From v0.09 the run's deploy step reads the file first, and a file that cannot be read
    // fails that step (operator.md, provision, step 4.3), so the file is valid until the run's
    // last program, the bootstrap's ssh, changes it, and it is not valid when step 9 reads it.
    let rig = prov_rig_with(Kind::NoRecord, |rig| {
        rig.overwrite_at(
            "ssh",
            4,
            "",
            &rig.home_path(".agentspace/leases.json"),
            "this is not a lease state file\\n",
        );
    });
    rig.write_home(
        ".agentspace/leases.json",
        b"{\"version\":0,\"leases\":[]}\n",
    );
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_provision(&say, PROJECT), "provision");
        let lines = rig.own_log_lines(PROJECT);
        let names: Vec<String> = lines.iter().map(LogLine::name).collect();
        rig.same_list(
            "The run's own lines",
            &names,
            &svec(&[
                "run begun",
                "deploy done",
                "start done",
                "sync done",
                "bootstrap done",
                "resync done",
                "record done",
                "place failed",
                "run done",
            ]),
        );
        let Some(place) = lines.get(7) else {
            return;
        };
        let reason = place.reason.clone().unwrap_or_default();
        rig.check(
            place.field.is_none() && !reason.is_empty() && !reason.starts_with("agentspace: "),
            "A whole call's failure MUST be one `place failed` line with its message, unprefixed, as the reason",
        );
        rig.same_list(
            "The warnings",
            &say.warnings(),
            &[format!(
                "agentspace: The pending leases of '{PROJECT}' could not be placed: {}; the next run places them.",
                reason.trim_end_matches('.')
            )],
        );
        rig.check(
            rig.record(PROJECT).state.as_str() == "ready",
            "A failed step 9 MUST leave the host `ready`",
        );
        rig.check(
            say.events
                .borrow()
                .last()
                .is_some_and(|(_, t)| *t == sign_in_line(PROJECT)),
            "The run goes on to step 10 after a failed step 9: the sign-in line is its last",
        );
        rig.check(
            std::fs::read(rig.home_path(".agentspace/leases.json")).ok()
                == Some(b"this is not a lease state file\n".to_vec()),
            "A failed step 9 MUST leave the lease state file as it was",
        );
    });
}

#[test]
fn place_pendings_result_is_logged_as_the_count_placed_then_one_line_per_lease_left_pending() {
    // Two pending leases of the project, and one of another project, which step 9 never names.
    // Lease A cannot be placed: a folder stands where its alias file goes, so removing a killed
    // placement's leftovers fails it (driver.md, place_pending, step 2.4). Lease B is placed or
    // not, as the throwaway home allows; either way the log names it rightly.
    let rig = prov_rig(Kind::NoRecord);
    let leases = format!(
        "{{\"version\":0,\"leases\":[{},{},{}]}}\n",
        pending_lease(LEASE_A, PROJECT),
        pending_lease(LEASE_OTHER, "otherproject"),
        pending_lease(LEASE_B, PROJECT)
    );
    rig.write_home(".agentspace/leases.json", leases.as_bytes());
    rig.mkdir_home(&format!(".ssh/agentspace.d/agentspace-{PROJECT}-8d41b6a2"));
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(rig.do_provision(&say, PROJECT), "provision");
        let lines = rig.own_log_lines(PROJECT);
        let names: Vec<String> = lines.iter().map(LogLine::name).collect();
        rig.check(
            names.len() >= 10
                && names[6] == "record done"
                && names[7] == "place done"
                && names.last().map(String::as_str) == Some("run done"),
            &format!("Step 9 MUST log `place done` after `record done`, its lease lines after it, then `run done`: {names:?}"),
        );
        if lines.len() < 10 {
            return;
        }
        let placed: usize = lines[7]
            .field
            .as_deref()
            .and_then(|f| f.strip_prefix("placed="))
            .and_then(|n| n.parse().ok())
            .unwrap_or(usize::MAX);
        let failed: Vec<&LogLine> = lines[8..lines.len() - 1].iter().collect();
        rig.check(
            failed.iter().all(|l| l.name() == "place failed" && l.reason.is_some()),
            "Each line between `place done` and `run done` MUST be a lease left pending, with why",
        );
        let ids: Vec<String> = failed
            .iter()
            .map(|l| l.field.clone().unwrap_or_default())
            .collect();
        rig.check(
            placed + failed.len() == 2,
            &format!("The count placed and the leases left MUST be the project's two pending leases: placed={placed}, left {ids:?}"),
        );
        rig.check(
            ids.first().map(String::as_str) == Some(&*format!("lease={LEASE_A}"))
                && ids.iter().all(|i| *i == format!("lease={LEASE_A}") || *i == format!("lease={LEASE_B}")),
            &format!("The leases left MUST be named by ID, in the order tried, and never another project's: {ids:?}"),
        );
        rig.check(
            !say.warnings().iter().any(|w| w.contains("could not be placed")),
            "A call that returned MUST NOT warn as a failed whole call does",
        );
        let text = std::fs::read_to_string(rig.home_path(".agentspace/leases.json")).unwrap_or_default();
        let at = text.find(LEASE_A).unwrap_or(0);
        rig.check(
            text[at..].split('}').next().is_some_and(|r| r.contains("\"state\":\"pending\"")),
            "A lease that could not be placed MUST stay pending",
        );
    });
}
