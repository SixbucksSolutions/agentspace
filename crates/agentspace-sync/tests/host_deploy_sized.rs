//! `deploy -Host <project> -InstanceType <type>`, through the hidden twin of the public
//! `deploy_with_instance_type` (docs/operator.md, deploy, step 4; Command line, host check 5;
//! architect, 2026-11-21, for v0.07-T03, confirming it as public API; v0.07's host check 6 was
//! deleted by v0.09, pin P5).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. Each test runs the crate's hidden
//! `deploy_target_sized_using` in a child of the test binary, under a throwaway home, with
//! stand-ins for the AWS CLI, ssh, scp and go.
//!
//! - **An existing host's stack gets `InstanceType=<type>` alone**, so every other parameter keeps
//!   its previous value.
//! - **A stack it creates gets `InstanceType=<type>` with the creation parameters**, and never the
//!   `InstanceType` of the parameters file. swimcoach's host is sized as every host is (D128).
#![cfg(windows)]

mod common;
mod hostcalls;

use common::hosts::*;
use common::*;
use hostcalls::setup::*;

const TYPE: &str = "m9g.2xlarge";

/// The overrides after `--parameter-overrides` in a `cloudformation deploy` call, sorted.
fn overrides_of(args: &[String]) -> Vec<String> {
    let mut v: Vec<String> = match args.iter().position(|a| a == "--parameter-overrides") {
        Some(i) => args[i + 1..].to_vec(),
        None => Vec::new(),
    };
    v.sort();
    v
}

#[test]
fn an_existing_hosts_stack_gets_the_instance_type_alone() {
    let rig = host_rig(true);
    let (stack, _) = names();
    // The update path reads neither the key nor the parameters file.
    rig.remove_home(".ssh/id_ed25519.pub");
    rig.remove_home(".agentspace/stack-parameters.json");
    rig.seed_hosts(&[Seed::new(PROJECT, "ready").id(ID)]);
    rig.stack_status("CREATE_COMPLETE");
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(
            rig.do_deploy_sized(&say, PROJECT, Some(TYPE)),
            "deploy -Host -InstanceType",
        );
        let log = rig.log();
        let aws = log.calls("aws");
        rig.same_list(
            "The existence check",
            &aws[0].args,
            &describe_stacks_args(&stack),
        );
        let template = template_arg(&aws[1].args);
        rig.same_list(
            "The cloudformation deploy call",
            &aws[1].args,
            &deploy_call_args(&stack, &template, &[format!("InstanceType={TYPE}")]),
        );
        rig.check(
            rig.record(PROJECT).instance_id.as_deref() == Some(ID2),
            "The record MUST hold the stack's instance ID after the deploy",
        );
        rig.check(
            !log.calls("ssh").is_empty(),
            "deploy MUST go on to its sync step",
        );
    });
}

#[test]
fn a_new_hosts_stack_gets_the_instance_type_with_the_creation_parameters() {
    let rig = host_rig(true);
    let (stack, _) = names();
    rig.stack_missing(&stack);
    rig.run(|rig| {
        let say = rig.say();
        rig.succeeded(
            rig.do_deploy_sized(&say, PROJECT, Some(TYPE)),
            "deploy -Host -InstanceType",
        );
        let log = rig.log();
        let aws = log.calls("aws");
        rig.same_list(
            "The read of what is shared",
            &aws[2].args,
            &shared_read_args(),
        );
        let template = template_arg(&aws[3].args);
        let call = &aws[3].args;
        let at = call
            .iter()
            .position(|a| a == "--parameter-overrides")
            .unwrap_or(call.len());
        rig.same_list(
            "The cloudformation deploy call up to its overrides",
            &call[..at.min(call.len())],
            &deploy_call_args(&stack, &template, &[]),
        );
        let mut want = creation_overrides(rig, &stack);
        want.push(format!("InstanceType={TYPE}"));
        want.sort();
        rig.same_list(
            "The creation parameters and the instance type, and no other member of the file",
            &overrides_of(call),
            &want,
        );
        rig.check(
            !call
                .iter()
                .any(|a| a.contains("m9g.24xlarge") || a.contains("RootVolumeGiB")),
            "The parameters file's own InstanceType and RootVolumeGiB MUST NOT reach a new host's stack",
        );
    });
}
