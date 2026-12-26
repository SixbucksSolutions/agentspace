//! `provision`'s step failures: what each step's failure logs, prints and records, for a host that
//! was never `ready` and for one that was (docs/operator.md, provision, "When step 4, 5, 6 or 7
//! fails"; deploy, the existence check; AWS failures; docs/state.md, Its states).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. Each case runs the crate's hidden
//! `provision_using` in a child of the test binary, under a throwaway home, with one stand-in call
//! made to fail. The first line of the log's `reason` is the failure's message without its
//! `agentspace: ` prefix. Each case starts with an older run's `run-refused` note in the host's
//! folder, and checks the one its own run leaves (D197 W1, W2; #0529), and the last cases run to the
//! run's end, which removes it. The refusals before a step, the locks and the log are in
//! `provision_refusals`.
#![cfg(windows)]

mod common;
mod hostcalls;

use agentspace_hosts::SetupCause;
use agentspace_operator_api::SIGN_IN_MESSAGE;
use common::hosts::*;
use common::times::{now_secs, parse_utc, utc_text};
use common::*;
use hostcalls::setup::*;

/// The four steps that can fail the run (operator.md, provision, steps 4 to 7).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    Deploy,
    Start,
    Sync,
    Bootstrap,
}

impl Step {
    /// Makes this step's one program call fail.
    fn inject(self, rig: &Rig) {
        match self {
            Step::Deploy => rig.rule("aws", 0, "cloudformation deploy", 1, "", "boom\\n"),
            Step::Start => rig.rule(
                "aws",
                0,
                "describe-instances",
                255,
                "",
                "Unable to locate credentials\\n",
            ),
            // The first ssh is sync's removal of the staging folder, and the fourth, with sync's
            // install and Codex's rules between, is the bootstrap's: no CLAUDE.md, no go and no
            // push here.
            Step::Sync => rig.rule("ssh", 1, "", 1, "", ""),
            Step::Bootstrap => rig.rule("ssh", 4, "", 1, "", ""),
        }
    }

    fn message(self) -> &'static str {
        match self {
            Step::Deploy => "agentspace: Stack deploy failed; see the stack events in the console.",
            Step::Start => SIGN_IN_MESSAGE,
            Step::Sync => "agentspace: Removing the old staging folder on the instance failed.",
            Step::Bootstrap => "agentspace: The toolchain bootstrap failed on the instance.",
        }
    }

    /// The cause the step's failure leaves in the host's note.
    fn cause(self) -> SetupCause {
        match self {
            Step::Deploy => SetupCause::Deploy,
            Step::Start => SetupCause::Start,
            Step::Sync => SetupCause::Sync,
            Step::Bootstrap => SetupCause::Bootstrap,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Step::Deploy => "deploy",
            Step::Start => "start",
            Step::Sync => "sync",
            Step::Bootstrap => "bootstrap",
        }
    }

    /// The run's own lines up to and including this step's failure.
    fn lines(self) -> Vec<String> {
        let all = ["deploy", "start", "sync", "bootstrap"];
        let at = all.iter().position(|n| *n == self.name()).unwrap_or(0);
        let mut v = vec!["run begun".to_string()];
        v.extend(all[..at].iter().map(|n| format!("{n} done")));
        v.push(format!("{} failed", self.name()));
        v
    }

    /// The instance ID a record holds after this step failed: the stack's, once the deploy step
    /// has written it (operator.md, deploy, step 5), and what the record held before otherwise.
    fn learned(self) -> bool {
        self != Step::Deploy
    }
}

/// The note of an older run than any here.
const OLD_NOTE: &str = "2026-11-19T08:12:34Z This host's setup failed: place.\n";

/// Leaves [`OLD_NOTE`] in the host's folder.
fn old_note(rig: &Rig) {
    let rel = format!(".agentspace/hosts/{PROJECT}/run-refused");
    rig.write_home(&rel, OLD_NOTE.as_bytes());
}

/// The run left the host's note of `want`, no older than the attempt its record holds, and said
/// nothing of it in its log.
fn noted(rig: &Rig, want: SetupCause) {
    let key = agentspace_hosts::HostKey::linux_arm64(PROJECT);
    let note = agentspace_hosts::read_run_note(&rig.home, &key);
    let attempt = rig
        .record(PROJECT)
        .last_attempt_at
        .and_then(|t| agentspace_state::parse_time(&t));
    rig.check(
        note.as_ref()
            .is_some_and(|n| n.cause == want && attempt.is_some_and(|a| n.at >= a)),
        &format!(
            "The note MUST be `{}` and no older than the attempt, and its cause is {:?}",
            want.word(),
            note.map(|n| n.cause.word())
        ),
    );
    rig.check(
        !rig.own_log_lines(PROJECT).iter().any(|l| l.step == "note"),
        "A note that was written MUST NOT be in the log",
    );
}

/// The stack events' one read after a run's refused deploy (operator.md, Calls by command; D193 X6).
fn events_call_args() -> Vec<String> {
    let stack = stack_of(PROJECT);
    svec(&[
        "cloudformation",
        "describe-stack-events",
        "--region",
        "us-east-2",
        "--output",
        "json",
        "--stack-name",
        &stack,
        "--max-items",
        "100",
        "--cli-connect-timeout",
        "5",
        "--cli-read-timeout",
        "10",
    ])
}

/// D195 R4: a run whose `sync` meets a patch check AWS refused, at its send, fails at `sync` at once
/// and leaves the host's `run-refused` note, as new as the attempt its record holds: `refused`, which
/// wins over the step (D197 W1).
#[test]
fn a_refused_patch_check_fails_the_sync_and_leaves_the_hosts_note() {
    let rig = prov_rig_with(Kind::NoRecord, |rig| {
        old_note(rig);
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
        let f = rig.failure(rig.do_provision(&say, PROJECT), "provision");
        rig.check(
            agentspace_box::is_refused_check(&f.message),
            "The failure MUST be the refused patch check",
        );
        let lines = rig.own_log_lines(PROJECT);
        rig.check(
            lines.last().is_some_and(|l| l.name() == "sync failed"),
            "The run MUST end at its sync",
        );
        noted(rig, SetupCause::Refused);
    });
}

/// Runs a provisioning run with `step` failing, for a host as `kind` says, and checks everything the
/// failure leaves.
fn failure_case(step: Step, kind: Kind) {
    let rig = prov_rig_with(kind, |rig| {
        old_note(rig);
        step.inject(rig);
    });
    rig.run(move |rig| {
        let box_before = rig.record("swimcoach");
        let say = rig.say();
        let f = rig.failure(rig.do_provision(&say, PROJECT), "provision");
        rig.same("The failure's message", &f.message, step.message());
        let log = rig.log();

        // The log: begun, done for each step reached, then this step's failure, with its message as
        // the reason, and nothing after it.
        let lines = rig.own_log_lines(PROJECT);
        let names: Vec<String> = lines.iter().map(|l| l.name()).collect();
        rig.same_list("The run's own lines", &names, &step.lines());
        let reason = f.message.strip_prefix("agentspace: ").unwrap_or(&f.message);
        rig.check(
            lines.last().and_then(|l| l.reason.as_deref()) == Some(reason),
            "The failed line's reason MUST be the step's failure message without its `agentspace: ` prefix",
        );

        // The record: `failed` for a host never ready, left `ready` for one that was; the attempt
        // is the one step 3 wrote.
        let first = record_in(log.watched("aws", 1, "hosts.json").unwrap_or(""), PROJECT);
        let attempt = attempt_in(&first);
        rig.check(
            attempt.as_deref().and_then(parse_utc).is_some_and(|t| (now_secs() - t).abs() < 600),
            &format!("Step 3 MUST have written the run's start time: {first}"),
        );
        let record = rig.record(PROJECT);
        let ready = kind == Kind::Ready;
        rig.check(
            record.state.as_str() == if ready { "ready" } else { "failed" },
            &format!(
                "After a failed step a host that {} ready MUST be recorded {}, and it is {}",
                if ready { "was" } else { "was never" },
                if ready { "ready (left as it was)" } else { "failed" },
                record.state.as_str()
            ),
        );
        rig.check(
            record.last_attempt_at == attempt && attempt.as_deref() != Some(OLD_ATTEMPT),
            "last_attempt_at MUST stay what step 3 wrote",
        );
        let want_id = if step.learned() {
            Some(ID2)
        } else if ready {
            Some(ID)
        } else {
            None
        };
        rig.check(
            record.instance_id.as_deref() == want_id,
            &format!(
                "The record's instance ID MUST be {want_id:?} (the one the run learned, kept), and it is {:?}",
                record.instance_id
            ),
        );
        rig.check(
            rig.record("swimcoach") == box_before,
            "swimcoach's record MUST be left as it was",
        );

        // What the run did not do after the failure, and what it released.
        let ssh: Vec<String> = log.calls("ssh").iter().map(|r| format!("ssh#{}", r.n)).collect();
        match step {
            Step::Deploy | Step::Start => rig.check(
                log.remote_calls().is_empty(),
                "No ssh or scp MUST follow a failed deploy or start",
            ),
            Step::Sync => rig.same_list("The ssh calls", &ssh, &svec(&["ssh#1"])),
            Step::Bootstrap => rig.same_list("The ssh calls", &ssh, &svec(&["ssh#1", "ssh#2", "ssh#3", "ssh#4"])),
        }
        // A refused stack deploy, and no other failure, is followed by one read of its events
        // (D193 X6); with no reason in the answer, the log's lines are as above.
        let events: Vec<Vec<String>> = log
            .calls("aws")
            .iter()
            .filter(|c| c.args.get(1).map(String::as_str) == Some("describe-stack-events"))
            .map(|c| c.args.clone())
            .collect();
        rig.check(
            events == if step == Step::Deploy { vec![events_call_args()] } else { Vec::new() },
            &format!("The stack events MUST be read once, after a refused deploy alone: {events:?}"),
        );
        let progress = say.progress_lines();
        rig.check(
            !progress.iter().any(|l| l.starts_with("Recorded the host") || l.contains("gh in on this host once")),
            "A failed run MUST NOT print that the host is recorded ready, nor the sign-in line",
        );
        rig.check(
            matches!(agentspace_hosts::try_run_lock(&rig.home, PROJECT), Ok(Some(_))),
            "provision.lock MUST be released when the run fails",
        );
        rig.check(
            rig.command_folders().is_empty(),
            "The run's folder MUST be removed as the run ends, after a failure too",
        );
        noted(rig, step.cause());
    });
}

#[test]
fn a_failed_deploy_records_a_new_host_failed() {
    failure_case(Step::Deploy, Kind::NoRecord);
}

#[test]
fn a_failed_deploy_leaves_a_ready_host_ready() {
    failure_case(Step::Deploy, Kind::Ready);
}

/// AWS's reason for a resize past the vCPU limit, as the stack's event gives it (made-up request
/// ID).
const VCPU: &str = "You have requested more vCPU capacity than your current vCPU limit of 32 allows for the instance bucket that the specified instance type belongs to. (Service: Ec2, Status Code: 400, Request ID: 00000000-0000-0000-0000-000000000000)";

/// A provisioning run whose `cloudformation deploy` fails with `stderr`, and whose stack events
/// are what `events` answers: the run's lines, their reasons, and the events reads made.
fn events_case(stderr: &'static str, code: i32, events: String, want: &'static [&'static str]) {
    let rig = prov_rig_with(Kind::Ready, |rig| {
        rig.rule("aws", 0, "cloudformation deploy", 255, "", stderr);
        rig.rule("aws", 0, "describe-stack-events", code, &events, "");
    });
    rig.run(move |rig| {
        let say = rig.say();
        let f = rig.failure(rig.do_provision(&say, PROJECT), "provision");
        let lines = rig.own_log_lines(PROJECT);
        let names: Vec<String> = lines.iter().map(|l| l.name()).collect();
        rig.same_list("The run's own lines", &names, &svec(want));
        let reason = f.message.strip_prefix("agentspace: ").unwrap_or(&f.message);
        rig.check(
            lines.last().and_then(|l| l.reason.as_deref()) == Some(reason),
            "The failed line's reason MUST be the step's failure message, as before",
        );
        if let Some(line) = lines.iter().find(|l| l.name() == "deploy aws") {
            rig.check(
                line.reason.as_deref() == Some(VCPU),
                &format!("The line MUST give AWS's reason: {line:?}"),
            );
        }
        let reads = rig
            .log()
            .calls("aws")
            .iter()
            .filter(|c| c.args.get(1).map(String::as_str) == Some("describe-stack-events"))
            .count();
        rig.check(
            reads == usize::from(f.message != SIGN_IN_MESSAGE),
            &format!("The events MUST be read once, and not after an expired sign-in: {reads}"),
        );
        noted(rig, SetupCause::Deploy);
    });
}

/// The answer for an update the vCPU limit stopped, newest first, on one line as a rule takes it.
/// Its events are stamped after the real clock's now, which the run reads an operation's events by.
fn vcpu_events() -> String {
    let at = utc_text(now_secs() + 600);
    let stack = |status: &str| {
        format!(
            r#"{{"ResourceType":"AWS::CloudFormation::Stack","StackId":"made-up","PhysicalResourceId":"made-up","ResourceStatus":"{status}","Timestamp":"{at}"}}"#
        )
    };
    format!(
        r#"{{"StackEvents":[{},{{"ResourceType":"AWS::EC2::Instance","ResourceStatus":"UPDATE_FAILED","ResourceStatusReason":"{VCPU}"}},{}]}}"#,
        stack("UPDATE_ROLLBACK_COMPLETE"),
        stack("UPDATE_IN_PROGRESS"),
    )
}

#[test]
fn a_refused_deploy_logs_awss_reason_just_before_deploy_failed() {
    events_case(
        "boom\n",
        0,
        vcpu_events(),
        &["run begun", "deploy aws", "deploy failed"],
    );
}

#[test]
fn a_refused_deploy_whose_events_cannot_be_read_logs_no_reason() {
    events_case(
        "boom\n",
        255,
        String::new(),
        &["run begun", "deploy failed"],
    );
}

#[test]
fn a_deploy_with_an_expired_sign_in_reads_no_events() {
    events_case(
        "Unable to locate credentials\n",
        0,
        vcpu_events(),
        &["run begun", "deploy failed"],
    );
}

#[test]
fn a_failed_start_records_a_new_host_failed_with_the_sign_in_message_as_its_reason() {
    failure_case(Step::Start, Kind::NoRecord);
}

#[test]
fn a_failed_start_leaves_a_ready_host_ready() {
    failure_case(Step::Start, Kind::Ready);
}

#[test]
fn a_failed_sync_records_a_new_host_failed_and_keeps_the_instance_id() {
    failure_case(Step::Sync, Kind::NoRecord);
}

#[test]
fn a_failed_sync_leaves_a_ready_host_ready() {
    failure_case(Step::Sync, Kind::Ready);
}

#[test]
fn a_failed_bootstrap_records_a_new_host_failed_and_keeps_the_instance_id() {
    failure_case(Step::Bootstrap, Kind::NoRecord);
}

#[test]
fn a_failed_bootstrap_leaves_a_ready_host_ready() {
    failure_case(Step::Bootstrap, Kind::Ready);
}

#[test]
fn a_failed_sync_of_a_creating_host_records_it_failed() {
    failure_case(Step::Sync, Kind::Creating);
}

#[test]
fn a_failed_bootstrap_of_a_failed_host_records_it_failed_again() {
    failure_case(Step::Bootstrap, Kind::Failed);
}

// ---------------------------------------------------------------- The existence check's statuses

/// A stack whose existence check answers `status` fails the deploy step, with `message`, before any
/// `cloudformation deploy`, and the run records it as any failed step is recorded.
fn status_case(kind: Kind, status: &'static str, message: String) {
    let rig = prov_rig_with(kind, |rig| {
        rig.rule(
            "aws",
            1,
            "describe-stacks",
            0,
            &json_stack_status(status, None),
            "",
        )
    });
    rig.run(move |rig| {
        let say = rig.say();
        let f = rig.failure(rig.do_provision(&say, PROJECT), "provision");
        rig.same("The failure's message", &f.message, &message);
        let log = rig.log();
        rig.check(
            !log.calls("aws")
                .iter()
                .any(|c| c.args.get(1).map(String::as_str) == Some("deploy"))
                && log.remote_calls().is_empty(),
            "The failure MUST come before any cloudformation deploy",
        );
        let names = rig.own_log_names(PROJECT);
        rig.same_list(
            "The run's own lines",
            &names,
            &svec(&["run begun", "deploy failed"]),
        );
        let reason = message
            .strip_prefix("agentspace: ")
            .unwrap_or(&message)
            .to_string();
        rig.check(
            rig.own_log_lines(PROJECT)
                .last()
                .and_then(|l| l.reason.clone())
                == Some(reason),
            "The message MUST be written to the run's log as the reason",
        );
        let want = if kind == Kind::Ready {
            "ready"
        } else {
            "failed"
        };
        rig.check(
            rig.record(PROJECT).state.as_str() == want,
            &format!("The host MUST be recorded `{want}`"),
        );
        noted(rig, SetupCause::Deploy);
    });
}

fn rollback_message() -> String {
    let stack = stack_of(PROJECT);
    format!(
        "agentspace: Stack '{stack}' is ROLLBACK_COMPLETE, which no update can start from. Look at its events, delete it with 'aws cloudformation delete-stack --region us-east-2 --stack-name {stack}', then run 'agentspace-operator provision -Host {PROJECT}' again."
    )
}

#[test]
fn a_rollback_complete_stack_records_a_new_host_failed_with_the_message_in_its_log() {
    status_case(Kind::NoRecord, "ROLLBACK_COMPLETE", rollback_message());
}

#[test]
fn a_rollback_complete_stack_leaves_a_ready_host_ready() {
    status_case(Kind::Ready, "ROLLBACK_COMPLETE", rollback_message());
}

#[test]
fn a_stack_in_progress_fails_the_run_with_the_try_later_message() {
    let stack = stack_of(PROJECT);
    status_case(
        Kind::Creating,
        "UPDATE_IN_PROGRESS",
        format!(
            "agentspace: Stack '{stack}' is UPDATE_IN_PROGRESS; try again once that operation has finished."
        ),
    );
}

#[test]
fn a_control_character_in_a_failure_is_written_as_a_question_mark_in_the_log() {
    // The existence check's error text carries one; the message keeps it, the log's reason does
    // not (operator.md, provision, Its log, `reason`).
    let rig = prov_rig_with(Kind::NoRecord, |rig| {
        rig.rule(
            "aws",
            1,
            "describe-stacks",
            255,
            "",
            "Throttling:\u{1}Rate exceeded\\n",
        )
    });
    rig.run(|rig| {
        let say = rig.say();
        let f = rig.failure(rig.do_provision(&say, PROJECT), "provision");
        rig.same(
            "The failure's message",
            &f.message,
            "agentspace: Throttling:\u{1}Rate exceeded",
        );
        let lines = rig.own_log_lines(PROJECT);
        rig.check(
            lines.last().and_then(|l| l.reason.as_deref()) == Some("Throttling:?Rate exceeded"),
            "Each control character in a reason MUST be written as `?`",
        );
        let text = rig.provision_log(PROJECT).unwrap_or_default();
        rig.check(
            !text
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\r'),
            "The log MUST hold no control character of a reason",
        );
    });
}

// ---------------------------------------------------------------- The program's error text

/// A failed AWS call of `step` whose CLI wrote `error` (on stderr, or on stdout when `on_stdout`):
/// the step's failure message is `agentspace: ` and the CLI's own text, and the run's log line for
/// the step carries that whole message as its reason (operator.md, provision, Its log; AWS
/// failures; architect, 2026-11-21, for v0.07-T03).
fn aws_error_text_case(step: Step, call: &'static str, error: &'static str, on_stdout: bool) {
    let rig = prov_rig_with(Kind::NoRecord, |rig| {
        let (out, err) = if on_stdout {
            (format!("{error}\\n"), String::new())
        } else {
            (String::new(), format!("{error}\\n"))
        };
        rig.rule("aws", 0, call, 254, &out, &err);
    });
    rig.run(move |rig| {
        let say = rig.say();
        let f = rig.failure(rig.do_provision(&say, PROJECT), "provision");
        rig.same(
            "The failure's message",
            &f.message,
            &format!("agentspace: {error}"),
        );
        let lines = rig.own_log_lines(PROJECT);
        let last = lines.last();
        rig.check(
            last.is_some_and(|l| l.name() == format!("{} failed", step.name())),
            &format!("The run's last line MUST be `{} failed`", step.name()),
        );
        rig.same(
            "The failed step's log reason",
            last.and_then(|l| l.reason.as_deref()).unwrap_or(""),
            error,
        );
        rig.check(
            rig.record(PROJECT).state.as_str() == "failed",
            "The new host MUST be recorded failed",
        );
        // An access denial of a step's own call is that step's cause: `refused` is the patch
        // check's alone (D197 W1).
        noted(rig, step.cause());
    });
}

#[test]
fn a_failed_existence_checks_log_line_holds_the_aws_clis_error_text() {
    aws_error_text_case(
        Step::Deploy,
        "describe-stacks",
        "An error occurred (AccessDenied) when calling the DescribeStacks operation: STANDIN-STACKS-ERROR-TEXT",
        false,
    );
}

#[test]
fn a_failed_starts_log_line_holds_the_aws_clis_error_text() {
    aws_error_text_case(
        Step::Start,
        "describe-instances",
        "An error occurred (UnauthorizedOperation) when calling the DescribeInstances operation: STANDIN-INSTANCES-ERROR-TEXT",
        false,
    );
}

#[test]
fn an_aws_cli_error_written_on_stdout_alone_reaches_the_log_line_too() {
    aws_error_text_case(
        Step::Deploy,
        "describe-stacks",
        "STANDIN-STDOUT-ERROR-TEXT: the service refused the call",
        true,
    );
}

// ---------------------------------------------------------------- Step 8's registry write

/// Clears the read-only mark the stand-in set, so the throwaway rig can be removed.
struct Writable(std::path::PathBuf);

impl Drop for Writable {
    fn drop(&mut self) {
        if let Ok(meta) = std::fs::metadata(&self.0) {
            let mut perms = meta.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            perms.set_readonly(false);
            let _ = std::fs::set_permissions(&self.0, perms);
        }
    }
}

#[test]
fn a_registry_write_that_fails_at_step_8_logs_record_failed_and_leaves_the_record_creating() {
    // The bootstrap's ssh, the run's last program, makes hosts.json read-only, so step 8's replace
    // of it fails (operator.md, provision, "When step 3 or step 8 cannot change the registry").
    let rig = prov_rig_with(Kind::NoRecord, |rig| {
        old_note(rig);
        rig.readonly_at("ssh", 4, "", &rig.hosts_json_path());
    });
    rig.run(|rig| {
        let _writable = Writable(rig.hosts_json_path());
        let say = rig.say();
        let f = rig.failure(rig.do_provision(&say, PROJECT), "provision");
        let want = format!("agentspace: Cannot write {}.", rig.hosts_json_path().display());
        same_message(rig, "The failure's message", &f.message, &want);
        let lines = rig.own_log_lines(PROJECT);
        let names: Vec<String> = lines.iter().map(|l| l.name()).collect();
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
                "record failed",
            ]),
        );
        rig.check(
            lines.last().and_then(|l| l.reason.as_deref())
                == f.message.strip_prefix("agentspace: "),
            "`record failed`'s reason MUST be the registry's message",
        );
        let record = rig.record(PROJECT);
        rig.check(
            record.state.as_str() == "creating" && record.instance_id.as_deref() == Some(ID2),
            &format!(
                "A run that stopped at step 8 MUST leave the record `creating` with the instance ID step 4 wrote, and it is {}",
                record.state.as_str()
            ),
        );
        rig.check(
            !say.progress_lines().iter().any(|l| {
                l.starts_with("Recorded the host") || l.contains("gh in on this host once")
            }) && !say.warnings().iter().any(|w| w.contains("could not be placed")),
            "A run that stopped at step 8 MUST record nothing more and go no further",
        );
        rig.check(
            matches!(agentspace_hosts::try_run_lock(&rig.home, PROJECT), Ok(Some(_))),
            "provision.lock MUST be released when step 8 fails",
        );
        rig.check(
            rig.command_folders().is_empty(),
            "The run's folder MUST be removed as the run ends",
        );
        noted(rig, SetupCause::Record);
    });
}

// ---------------------------------------------------------------- The note at a full run's end

/// A full run that ends well, its host as `kind` says: every program it starts, its last one
/// included, still finds the older run's note, and the run's end removes it (D197 W2). With
/// `resync` false the second `sync` fails, which ends nothing and leaves no note.
fn removes_the_note(kind: Kind, resync: bool) {
    let rig = prov_rig_with(kind, |rig| {
        old_note(rig);
        if !resync {
            rig.rule("ssh", 6, "install.sh", 1, "", "resync-install-failed\\n");
        }
    });
    let key = agentspace_hosts::HostKey::linux_arm64(PROJECT);
    rig.watch_file(agentspace_hosts::host_run_refused_path_keyed(
        &rig.home, &key,
    ));
    rig.run(move |rig| {
        let say = rig.say();
        rig.succeeded(rig.do_provision(&say, PROJECT), "provision");
        let seen = rig.log().watched_calls("run-refused");
        rig.check(
            seen.iter().any(|(prog, n, _)| prog == "ssh" && *n >= 6),
            "The note MUST have been looked at up to the resync's calls",
        );
        rig.check(
            seen.iter()
                .all(|(_, _, text)| *text == OLD_NOTE.replace('\n', "\\n")),
            "The older run's note MUST stay as it was while the run works",
        );
        rig.check(
            !agentspace_hosts::host_run_refused_path_keyed(&rig.home, &key).exists(),
            "A run that ended with no failure MUST remove the note",
        );
        let names = rig.own_log_names(PROJECT);
        rig.check(
            names.last().is_some_and(|n| n == "run done")
                && names.iter().any(|n| {
                    n == if resync {
                        "resync done"
                    } else {
                        "resync failed"
                    }
                })
                && !names.iter().any(|n| n.starts_with("note ")),
            &format!("`run done` MUST stay the last line, with none of the note: {names:?}"),
        );
    });
}

#[test]
fn a_new_hosts_run_that_ends_well_removes_the_note_as_its_last_act() {
    removes_the_note(Kind::NoRecord, true);
}

#[test]
fn a_ready_hosts_full_run_that_ends_well_removes_the_note() {
    removes_the_note(Kind::Ready, true);
}

#[test]
fn a_failed_resync_leaves_no_note_and_the_run_still_removes_the_one_before() {
    removes_the_note(Kind::Failed, false);
}

/// A full run whose placing failed as a whole still succeeds, and leaves `place`.
#[test]
fn a_full_run_whose_placing_failed_leaves_place() {
    let rig = prov_rig_with(Kind::Ready, |rig| {
        old_note(rig);
        // The file is valid until the bootstrap's ssh, as `provision.rs` does it.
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
        let names = rig.own_log_names(PROJECT);
        rig.check(
            names.iter().any(|n| n == "place failed"),
            &format!("The placing MUST have failed as a whole: {names:?}"),
        );
        noted(rig, SetupCause::Place);
    });
}
