//! Provisioning when the stack and machine disagree (D261 G11 and G12, #0734).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. The stack and the old record
//! both promise 2xl. Only EC2 knows that the machine is an xl. The quick cases first
//! provision the same host in full to get its genuine fingerprint.
#![cfg(windows)]

mod common;
mod hostcalls;

use agentspace_hosts::{HostKey, SetupCause};
use common::hosts::{PROJECT, Seed};
use common::leases::{self, FAR, IDS};
use common::{ID, ID2, Log, Rec, Rig, describe_instances_args, json_machine};
use hostcalls::setup::{Kind, prov_rig_with, record_in};

const WANTED: &str = "c9g.8xlarge";
const ACTUAL: &str = "c9g.4xlarge";

#[derive(Clone, Copy, PartialEq)]
enum Case {
    Held,
    Repair,
    WrongInstance,
    MissingType,
    StopFailed,
    WaitFailed,
    ModifyFailed,
    ModifyNoCapacity,
    Unsupported,
    NewlyHeld,
    StillSmall,
    NoCapacity,
}

fn requests(held: bool) -> Vec<String> {
    let mut records = vec![leases::pending(IDS[0], PROJECT, "2xl")];
    if held {
        records.push(leases::ready(IDS[1], PROJECT, "m", FAR));
        records.push(leases::pending(IDS[2], PROJECT, "l"));
    }
    records
}

fn machine(rig: &Rig, quick: bool, state: &str, case: Case) {
    let read = describe_instances_args(ID2).join(" ");
    let answer = |text: &str| rig.seq("aws", &read, 0, text, "");
    if quick {
        // The full run's state and launch time.
        for _ in 0..2 {
            answer(&json_machine(ID2, "running", WANTED));
        }
    }
    let small = json_machine(ID2, state, ACTUAL);
    match case {
        Case::WrongInstance => answer(&json_machine(ID, state, ACTUAL)),
        Case::MissingType => answer(&small.replace(&format!(r#""InstanceType":"{ACTUAL}","#), "")),
        _ => answer(&small),
    }
    match case {
        Case::Held => answer(&small),
        Case::WrongInstance | Case::MissingType => {}
        Case::NewlyHeld => {
            answer(&json_machine(ID2, "stopped", ACTUAL));
            answer(&json_machine(ID2, "running", ACTUAL));
            rig.overwrite_at(
                "aws",
                0,
                "instance-stopped",
                &rig.home_path(".agentspace/leases.json"),
                leases::file(&requests(true)).trim_end(),
            );
        }
        Case::Unsupported | Case::ModifyNoCapacity => {
            let code = if case == Case::Unsupported {
                "Unsupported"
            } else {
                "InsufficientInstanceCapacity"
            };
            let error = format!(
                "An error occurred ({code}) when calling the ModifyInstanceAttribute operation"
            );
            rig.rule("aws", 0, "modify-instance-attribute", 1, "", &error);
        }
        Case::StillSmall => answer(&json_machine(ID2, "stopped", ACTUAL)),
        Case::StopFailed => rig.rule("aws", 0, "stop-instances", 1, "", "Stop failed"),
        Case::WaitFailed => rig.rule("aws", 0, "instance-stopped", 1, "", "Wait failed"),
        Case::ModifyFailed => rig.rule(
            "aws",
            0,
            "modify-instance-attribute",
            1,
            "",
            "Modify failed",
        ),
        Case::Repair | Case::NoCapacity => {
            let repaired = json_machine(ID2, "stopped", WANTED);
            answer(&repaired);
            if case == Case::NoCapacity {
                let error = "An error occurred (InsufficientInstanceCapacity) when calling the StartInstances operation";
                rig.rule("aws", 0, "start-instances", 1, "", error);
                rig.rule("aws", 0, "--filters Name=tag:project", 0, &repaired, "");
            } else {
                answer(&json_machine(ID2, "running", WANTED));
            }
        }
    }
    rig.stack_status_typed("UPDATE_COMPLETE", WANTED);
    rig.watch_file(rig.home_path(".agentspace/leases.json"));
    rig.watch_file(agentspace_hosts::start_log_path(&rig.home));
}

/// Only calls on the actual instance count. The earlier baseline may read the
/// previous ID, and a capacity failure gets its own lookup by tag.
fn operation(call: &Rec) -> Option<&'static str> {
    let args = &call.args;
    let op = args[1].as_str();
    let name = match op {
        "describe-instances" if *args == describe_instances_args(ID2) => "read",
        "stop-instances" => "stop",
        "wait" => "wait",
        "modify-instance-attribute" => "modify",
        "start-instances" => "start",
        _ => return None,
    };
    assert!(args[..4] == ["ec2", op, "--region", "us-east-2"]);
    match name {
        "modify" => assert!(
            args[6..]
                == [
                    "--instance-id",
                    ID2,
                    "--instance-type",
                    &format!("Value={WANTED}")
                ],
            "The edit MUST address the stack's machine and set the requested type"
        ),
        "wait" => assert!(args[4..] == ["instance-stopped", "--instance-ids", ID2]),
        _ => assert!(args[6..] == ["--instance-ids", ID2]),
    }
    Some(name)
}

fn check_calls(log: &Log, calls: &[&Rec], request: &str, expected: &str) {
    let mut steps = Vec::new();
    for call in calls {
        if let Some(name) = operation(call) {
            steps.push(name);
            if name == "start" {
                assert!(
                    log.watched("aws", call.n, "start.log")
                        .is_some_and(|s| s.contains("start asked program=agentspace-operator"))
                );
            }
            if matches!(name, "stop" | "wait" | "modify") {
                let host = record_in(log.watched("aws", call.n, "hosts.json").unwrap(), PROJECT);
                assert!(
                    !host.is_empty() && !host.contains("instance_type"),
                    "No size is advertised during a repair"
                );
            }
            assert!(
                log.watched("aws", call.n, "leases.json")
                    .is_some_and(|s| s.contains(request)),
                "The request MUST still be pending at each EC2 call"
            );
        }
    }
    assert_eq!(steps.join(" "), expected, "The EC2 operations in order");
}

fn run_case(quick: bool, state: &str, case: Case, expected: &str) {
    let rig = prov_rig_with(Kind::Ready, |rig| machine(rig, quick, state, case));
    rig.seed_hosts(&[Seed::new(PROJECT, "ready").id(ID).itype(WANTED)]);
    rig.run(move |rig| {
        if quick {
            rig.succeeded(
                rig.do_provision(&rig.say(), PROJECT),
                "The initial full run",
            );
            assert!(rig.record(PROJECT).fingerprint.is_some());
        }
        let before = rig.log();
        let records = requests(case == Case::Held);
        std::fs::write(
            rig.home_path(".agentspace/leases.json"),
            leases::file(&records),
        )
        .unwrap();
        let result = rig.do_provision(&rig.say(), PROJECT);
        let log = rig.log();
        let aws = log.calls("aws");
        let calls = &aws[before.calls("aws").len()..];
        let run_log = rig.provision_log(PROJECT).unwrap();
        assert_eq!(run_log.contains(" quick begun"), quick);
        if quick {
            assert_eq!(log.remote_calls().len(), before.remote_calls().len());
        }
        assert_eq!(
            calls.iter().filter(|c| c.args[1] == "deploy").count(),
            usize::from(!quick)
        );
        check_calls(&log, calls, &records[0], expected);
        let record = rig.record(PROJECT);
        let leases = agentspace_state::read(&rig.home_path(".agentspace"))
            .unwrap()
            .leases;
        assert!(leases[0].id == IDS[0]);
        if matches!(case, Case::Held | Case::NewlyHeld) {
            rig.succeeded(result, "Provision on a held machine");
            if case == Case::Held {
                assert!(
                    !calls
                        .iter()
                        .any(|c| c.args.iter().any(|a| a.starts_with("InstanceType=")))
                );
            }
            assert!(record.instance_type.as_deref() == Some(ACTUAL));
            assert!(leases[0].state == "unsatisfiable");
            assert!(matches!(leases[0].reasons.as_deref(), Some([r]) if r.code == "no_capacity"));
            assert!(leases[1].state == "ready" && leases[2].state == "ready");
        } else if case == Case::Repair {
            rig.succeeded(result, "Provision after repair");
            let fields = format!("from={ACTUAL} type={WANTED}");
            let changing = run_log.find(&format!("start changing {fields}")).unwrap();
            let changed = run_log.find(&format!("start changed {fields}")).unwrap();
            assert!(changing < changed);
            assert!(record.instance_type.as_deref() == Some(WANTED));
            assert!(leases[0].state == "ready");
        } else {
            assert!(result.is_err(), "A failed repair MUST stop the run");
            assert!(record.last_success_at.is_none());
            assert!(leases[0].state == "pending");
            assert_eq!(log.remote_calls().len(), before.remote_calls().len());
            if matches!(
                case,
                Case::NoCapacity | Case::ModifyNoCapacity | Case::Unsupported
            ) {
                let key = HostKey::linux_arm64(PROJECT);
                let note = agentspace_hosts::read_run_note(&rig.home, &key).unwrap();
                assert!(
                    matches!(note.cause, SetupCause::NoCapacity { instance_type, zones }
                    if instance_type == WANTED && zones == ["us-east-2a"])
                );
            }
            if case != Case::NoCapacity {
                assert!(record.instance_type.is_none());
            }
        }
    });
}

#[test]
fn full_repairs_a_stopped_machine_before_start_and_placement() {
    run_case(false, "stopped", Case::Repair, "read modify read start");
}

#[test]
fn quick_repairs_a_stopped_machine_before_start_and_placement() {
    run_case(true, "stopped", Case::Repair, "read modify read start");
}

#[test]
fn full_judges_new_leases_by_the_held_machine_without_stopping_it() {
    run_case(false, "running", Case::Held, "read read");
}

#[test]
fn quick_judges_new_leases_by_the_held_machine_without_stopping_it() {
    run_case(true, "running", Case::Held, "read read");
}

#[test]
fn an_unheld_running_machine_is_stopped_and_waited_for_before_repair() {
    run_case(
        false,
        "running",
        Case::Repair,
        "read stop wait modify read start",
    );
}

#[test]
fn a_machine_already_stopping_is_waited_for_before_repair() {
    run_case(
        false,
        "stopping",
        Case::Repair,
        "read wait modify read start",
    );
}

#[test]
fn a_reply_for_another_machine_cannot_authorize_a_stop() {
    run_case(false, "running", Case::WrongInstance, "read");
}

#[test]
fn a_missing_machine_type_never_falls_back_to_the_stack() {
    run_case(false, "running", Case::MissingType, "read");
}

#[test]
fn a_failed_stop_prevents_the_edit() {
    run_case(false, "running", Case::StopFailed, "read stop");
}

#[test]
fn a_failed_wait_prevents_the_edit() {
    run_case(false, "running", Case::WaitFailed, "read stop wait");
}

#[test]
fn a_failed_edit_prevents_start_and_placement() {
    run_case(false, "stopped", Case::ModifyFailed, "read modify");
}

#[test]
fn a_machine_still_small_after_the_edit_cannot_start_or_take_the_lease() {
    run_case(false, "stopped", Case::StillSmall, "read modify read");
}

#[test]
fn a_holder_arriving_during_the_wait_prevents_the_edit() {
    run_case(
        false,
        "running",
        Case::NewlyHeld,
        "read stop wait read start",
    );
}

#[test]
fn no_capacity_at_the_edit_names_the_wanted_type_and_the_machines_zone() {
    run_case(false, "stopped", Case::ModifyNoCapacity, "read modify");
}

#[test]
fn a_type_unsupported_in_the_zone_at_the_edit_is_no_capacity() {
    run_case(false, "stopped", Case::Unsupported, "read modify");
}

#[test]
fn no_capacity_after_repair_keeps_the_request_pending_with_type_and_zone() {
    run_case(false, "stopped", Case::NoCapacity, "read modify read start");
}

#[test]
fn quick_no_capacity_after_repair_does_not_retry_in_full() {
    run_case(true, "stopped", Case::NoCapacity, "read modify read start");
}
