//! A host's region on every AWS call about it (D183 R1 and R2, D184 L4; E1.11-T01-S01, card #0493):
//! `status`, `up` (start), `down` (stop), `deploy` on an existing stack (a resize, and a stack
//! update), `grow` and `retire`, and `status -All` and `down -All` over hosts in several regions,
//! each run against the rig's stand-in for the AWS CLI, which records every call's arguments.
//!
//! RFC 2119 keywords, and the capitals are load-bearing. A record naming another region sends
//! `--region <it>` on every AWS call the command makes and never `--region us-east-2`. A record with
//! no `region` member, and one that names `us-east-2`, send `--region us-east-2` on every call, and
//! a registry a command writes back holds no `region` member for either.
//!
//! The rig's `SystemRoot` holds nothing, so the signing that every command given `-Host` ends with
//! fails at its first check after the work the command does itself (platform_hosts.rs says so).
//! These cases read the calls that work made, never the command's exit code.
#![cfg(windows)]

#[path = "common/rig.rs"]
mod rig;

use std::fs;

use rig::*;

const OTHER: &str = "eu-west-3";
const THIRD: &str = "ap-south-2";
const DEFAULT: &str = "us-east-2";

/// How a record names its region: not at all, as `us-east-2` (which a reader takes as absent, and
/// a writer drops), or as another region.
#[derive(Clone, Copy, Debug)]
enum Case {
    NoMember,
    ExplicitDefault,
    Other,
}

impl Case {
    /// The member the record is written with.
    fn member(self) -> Option<&'static str> {
        match self {
            Case::NoMember => None,
            Case::ExplicitDefault => Some(DEFAULT),
            Case::Other => Some(OTHER),
        }
    }

    /// The region every call of the host MUST name.
    fn region(self) -> &'static str {
        self.member().unwrap_or(DEFAULT)
    }
}

/// A rig whose registry holds swimcoach's record alone, with no instance ID, so that the command
/// reads the stack first, and `case`'s region.
fn rig_for(case: Case) -> Rig {
    let rig = Rig::standard();
    rig.write_hosts(&[region_rec(
        "swimcoach",
        "linux/arm64",
        case.member(),
        "ready",
        None,
    )]);
    rig
}

/// The calls of the AWS CLI the stand-in recorded.
fn aws_calls(rig: &Rig) -> Vec<Call> {
    rig.calls()
        .into_iter()
        .filter(|c| c.role == "aws")
        .collect()
}

/// Every value that follows a `--region` in the call's arguments.
fn regions_in(call: &Call) -> Vec<&str> {
    call.args
        .iter()
        .enumerate()
        .filter(|(_, a)| a.as_str() == "--region")
        .filter_map(|(i, _)| call.args.get(i + 1).map(String::as_str))
        .collect()
}

/// Asserts that the rig recorded at least `at_least` AWS calls, and that each names `region` as its
/// one `--region`, and that none names `us-east-2` unless that is `region`. A mismatch is reported
/// by the call's key and number, never by the call's whole arguments.
fn assert_every_call_names(rig: &Rig, region: &str, at_least: usize, what: &str) {
    let calls = aws_calls(rig);
    assert!(
        calls.len() >= at_least,
        "{what}: expected at least {at_least} AWS calls, saw {}",
        calls.len()
    );
    for c in &calls {
        assert_eq!(
            regions_in(c),
            [region],
            "{what}: the call {} (number {}) MUST name the region once, and it",
            c.key,
            c.n
        );
        if region != DEFAULT {
            assert!(
                !c.args.iter().any(|a| a == DEFAULT),
                "{what}: the call {} (number {}) names {DEFAULT}",
                c.key,
                c.n
            );
        }
    }
}

/// Asserts what a command that read the stack left in the registry: the instance ID, and the record's
/// `region` member right after `project` for another region, and no `region` member at all
/// for a record that named none or `us-east-2`.
fn assert_registry_written_back(rig: &Rig, case: Case, what: &str) {
    let bytes = rig
        .hosts_bytes()
        .unwrap_or_else(|| panic!("{what}: the registry is missing"));
    let text = String::from_utf8_lossy(&bytes).into_owned();
    match case {
        Case::Other => {
            assert_eq!(
                bytes,
                hosts_doc(&[region_rec(
                    "swimcoach",
                    "linux/arm64",
                    Some(OTHER),
                    "ready",
                    Some(ID)
                )]),
                "{what}: the record keeps its region right after its project"
            );
        }
        Case::NoMember | Case::ExplicitDefault => {
            assert!(
                !text.contains("region"),
                "{what}: the written registry holds a region member"
            );
            assert_eq!(
                bytes,
                Rig::hosts_file_box(ID),
                "{what}: the written registry"
            );
        }
    }
}

// ---- The commands ----

fn run_status(case: Case) {
    let rig = rig_for(case);
    let what = format!("status, {case:?}");
    let out = rig.run(&["status", "-Host", "swimcoach"]);
    assert_eq!(
        rig.keys(),
        [
            "cloudformation-describe-stacks",
            "ec2-describe-instances",
            "ec2-describe-volumes",
            "ssm-describe-instance-information"
        ],
        "{what}: the calls, in order; the run said {:?}",
        out.err()
    );
    assert_every_call_names(&rig, case.region(), 4, &what);
    assert_registry_written_back(&rig, case, &what);
}

fn run_up(case: Case) {
    // A stopped host is started and waited for: the start is the call a region MUST reach.
    let rig = rig_for(case);
    rig.instance("stopped");
    let what = format!("up, {case:?}");
    let out = rig.run(&["up", "-Host", "swimcoach"]);
    let keys = rig.keys();
    for key in [
        "cloudformation-describe-stacks",
        "ec2-describe-instances",
        "ec2-start-instances",
        "ssm-describe-instance-information",
        "ssm-send-command",
        "ssm-get-command-invocation",
    ] {
        assert!(
            keys.iter().any(|k| k == key),
            "{what}: no {key} call was made; the run said {:?}",
            out.err()
        );
    }
    assert_every_call_names(&rig, case.region(), 6, &what);
    assert_registry_written_back(&rig, case, &what);
}

fn run_down(case: Case) {
    let rig = rig_for(case);
    let what = format!("down, {case:?}");
    let out = rig.run(&["down", "-Host", "swimcoach"]);
    assert_eq!(
        rig.keys(),
        ["cloudformation-describe-stacks", "ec2-stop-instances"],
        "{what}: the calls, in order; the run said {:?}",
        out.err()
    );
    assert_every_call_names(&rig, case.region(), 2, &what);
    assert_registry_written_back(&rig, case, &what);
}

fn run_grow(case: Case) {
    // A stopped host has its volume changed and is not reached by ssh, so the run takes no pause.
    let rig = rig_for(case);
    rig.instance("stopped");
    rig.stack_is("CREATE_COMPLETE");
    let what = format!("grow, {case:?}");
    let out = rig.run(&["grow", "-Host", "swimcoach", "-GiB", "2"]);
    assert_eq!(
        rig.keys(),
        [
            "cloudformation-describe-stacks",
            "ec2-describe-instances",
            "cloudformation-describe-stacks",
            "ec2-describe-volumes",
            "ec2-modify-volume"
        ],
        "{what}: the calls, in order; the run said {:?}",
        out.err()
    );
    assert_every_call_names(&rig, case.region(), 5, &what);
    assert_registry_written_back(&rig, case, &what);
}

/// A rig with `deploy`'s two inputs in its home and a stack that exists, `UPDATE_COMPLETE`, as
/// deploy_passthrough.rs makes one, with swimcoach's record in `case`'s region.
fn deploy_rig(case: Case) -> Rig {
    let rig = rig_for(case);
    rig.ok(
        "cloudformation-describe-stacks",
        &stack_json(ID).replacen(
            "\"StackName\":\"agentspace-host-swimcoach\",",
            "\"StackName\":\"agentspace-host-swimcoach\",\"StackStatus\":\"UPDATE_COMPLETE\",",
            1,
        ),
    );
    fs::create_dir_all(rig.profile.join(".ssh")).expect("the .ssh folder");
    fs::write(
        rig.profile.join(".ssh").join("id_ed25519.pub"),
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIEXAMPLEEXAMPLEEXAMPLEEXAMPLEEXAMPLEEXAMP user@example\r\n",
    )
    .expect("the public key");
    fs::write(
        rig.state_dir().join("stack-parameters.json"),
        r#"{"version":0,"parameters":{"SubnetId":"SUBNET_VALUE","VpcId":"VPC_VALUE"}}"#,
    )
    .expect("the stack parameters");
    rig
}

fn run_deploy(case: Case) {
    // An update of a stack that exists, with a size: the resize, and the update, of D183 R2.
    let rig = deploy_rig(case);
    rig.ok("cloudformation-deploy", "");
    rig.deployed_instance(ID, "m9g.xlarge");
    rig.ok("ec2-create-tags", "");
    let what = format!("deploy -InstanceType, {case:?}");
    let out = rig
        .op(&[
            "deploy",
            "-Host",
            "swimcoach",
            "-InstanceType",
            "m9g.xlarge",
        ])
        .run();
    assert_eq!(
        rig.keys(),
        [
            "cloudformation-describe-stacks",
            "cloudformation-deploy",
            "cloudformation-describe-stacks",
            "ec2-describe-instances",
            "ec2-create-tags"
        ],
        "{what}: the calls, in order; the run said {:?}",
        out.err()
    );
    assert_every_call_names(&rig, case.region(), 5, &what);
    assert!(rig.calls_of("ec2-describe-instances")[0].aws_rest() == ["--instance-ids", ID]);
}

fn run_retire(case: Case) {
    // The host has no disk of its own, and its stack exists, is deleted, and is then gone.
    // The host's boot inventory follows the stack deletion.
    let rig = rig_for(case);
    rig.ok("ec2-describe-volumes", "{\"Volumes\": []}");
    fs::write(rig.state_dir().join("leases.json"), leases_doc(&[])).expect("the lease state file");
    rig.ok_nth(
        "cloudformation-describe-stacks",
        1,
        &stack_json(ID).replacen(
            "\"StackName\":\"agentspace-host-swimcoach\",",
            "\"StackName\":\"agentspace-host-swimcoach\",\"StackStatus\":\"CREATE_COMPLETE\",",
            1,
        ),
    );
    rig.fail_nth(
        "cloudformation-describe-stacks",
        2,
        "An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id agentspace-host-swimcoach does not exist\n",
        254,
    );
    rig.ok("cloudformation-delete-stack", "");
    rig.ok("ec2-describe-snapshots", r#"{"Snapshots":[]}"#);
    let what = format!("retire, {case:?}");
    let out = rig.run(&["retire", "-Host", "swimcoach", "-Confirm", "swimcoach"]);
    assert_eq!(
        rig.keys(),
        [
            "ec2-describe-volumes",
            "ec2-describe-snapshots",
            "cloudformation-describe-stacks",
            "cloudformation-delete-stack",
            "cloudformation-describe-stacks",
            "ec2-describe-volumes",
            "ec2-describe-snapshots"
        ],
        "{what}: the calls, in order; the run said {:?}",
        out.err()
    );
    assert_every_call_names(&rig, case.region(), 7, &what);
}

macro_rules! each_case {
    ($runner:ident, $none:ident, $explicit:ident, $other:ident) => {
        #[test]
        fn $none() {
            $runner(Case::NoMember);
        }
        #[test]
        fn $explicit() {
            $runner(Case::ExplicitDefault);
        }
        #[test]
        fn $other() {
            $runner(Case::Other);
        }
    };
}

each_case!(
    run_status,
    status_of_a_record_with_no_region_names_us_east_2_on_every_call,
    status_of_a_record_naming_us_east_2_names_it_on_every_call_and_writes_no_member,
    status_of_a_record_naming_another_region_names_it_on_every_call
);
each_case!(
    run_up,
    up_of_a_record_with_no_region_names_us_east_2_on_every_call,
    up_of_a_record_naming_us_east_2_names_it_on_every_call_and_writes_no_member,
    up_of_a_record_naming_another_region_starts_the_host_in_it
);
each_case!(
    run_down,
    down_of_a_record_with_no_region_names_us_east_2_on_every_call,
    down_of_a_record_naming_us_east_2_names_it_on_every_call_and_writes_no_member,
    down_of_a_record_naming_another_region_stops_the_host_in_it
);
each_case!(
    run_grow,
    grow_of_a_record_with_no_region_names_us_east_2_on_every_call,
    grow_of_a_record_naming_us_east_2_names_it_on_every_call_and_writes_no_member,
    grow_of_a_record_naming_another_region_changes_the_volume_in_it
);
each_case!(
    run_deploy,
    deploy_of_a_record_with_no_region_names_us_east_2_on_every_call,
    deploy_of_a_record_naming_us_east_2_names_it_on_every_call,
    deploy_of_a_record_naming_another_region_resizes_and_updates_the_stack_in_it
);
each_case!(
    run_retire,
    retire_of_a_record_with_no_region_names_us_east_2_on_every_call,
    retire_of_a_record_naming_us_east_2_names_it_on_every_call,
    retire_of_a_record_naming_another_region_deletes_the_stack_in_it
);

// ---- A platform and a region on one record ----

#[test]
fn a_record_with_a_platform_and_another_region_names_that_region_on_every_call() {
    let rig = Rig::standard();
    rig.write_hosts(&[
        box_rec(Some(ID)),
        region_rec(
            "agentspace",
            "linux/amd64",
            Some(OTHER),
            "ready",
            Some(THIRD_ID),
        ),
    ]);
    let before = rig.hosts_bytes();
    let out = rig.run(&["status", "-Host", "agentspace", "-Platform", "linux/amd64"]);
    assert_eq!(
        rig.keys(),
        [
            "ec2-describe-instances",
            "ec2-describe-volumes",
            "ssm-describe-instance-information"
        ],
        "the calls, in order; the run said {:?}",
        out.err()
    );
    assert_every_call_names(&rig, OTHER, 3, "status -Platform linux/amd64");
    assert_eq!(
        rig.hosts_bytes(),
        before,
        "A command that changes nothing leaves the registry byte for byte"
    );
}

#[test]
fn two_hosts_of_one_project_on_two_platforms_each_name_their_own_region() {
    let rig = Rig::standard();
    rig.write_hosts(&[
        box_rec(Some(ID)),
        region_rec(
            "agentspace",
            "linux/arm64",
            Some(OTHER),
            "ready",
            Some(OTHER_ID),
        ),
        region_rec("agentspace", "linux/amd64", None, "ready", Some(THIRD_ID)),
    ]);
    let arm = rig.run(&["status", "-Host", "agentspace"]);
    assert_every_call_names(&rig, OTHER, 3, "status of the linux/arm64 host");
    let seen = aws_calls(&rig).len();
    let amd = rig.run(&["status", "-Host", "agentspace", "-Platform", "linux/amd64"]);
    let all = aws_calls(&rig);
    assert!(
        all.len() >= seen + 3,
        "The second command made no call; the runs said {:?} and {:?}",
        arm.err(),
        amd.err()
    );
    for c in &all[seen..] {
        assert_eq!(
            regions_in(c),
            [DEFAULT],
            "The linux/amd64 host has no region, so its call {} names {DEFAULT}",
            c.key
        );
    }
}

// ---- Every host at once ----

/// Three hosts, each in its own region, in the registry's order: swimcoach's in `eu-west-3`,
/// agentspace's with no region, and zeta's in `ap-south-2`.
fn three_regions() -> Rig {
    let rig = Rig::standard();
    rig.write_hosts(&[
        region_rec("swimcoach", "linux/arm64", Some(OTHER), "ready", Some(ID)),
        region_rec("agentspace", "linux/arm64", None, "ready", Some(OTHER_ID)),
        region_rec("zeta", "linux/arm64", Some(THIRD), "ready", Some(THIRD_ID)),
    ]);
    rig
}

#[test]
fn status_all_names_each_hosts_own_region_on_each_of_its_calls() {
    let rig = three_regions();
    let out = rig.run(&["status", "-All"]);
    let calls = aws_calls(&rig);
    assert_eq!(
        calls.len(),
        9,
        "Three calls a region, each of one host; the run said {:?}",
        out.err()
    );
    for (host, region) in [OTHER, DEFAULT, THIRD].into_iter().enumerate() {
        for c in &calls[host * 3..host * 3 + 3] {
            assert_eq!(
                regions_in(c),
                [region],
                "Host number {} (counted from 1): its call {} MUST name its own region",
                host + 1,
                c.key
            );
        }
    }
}

#[test]
fn down_all_stops_each_host_in_its_own_region() {
    let rig = three_regions();
    let out = rig.run(&["down", "-All"]);
    let calls = aws_calls(&rig);
    let stops: Vec<&Call> = calls
        .iter()
        .filter(|c| c.key == "ec2-stop-instances")
        .collect();
    assert_eq!(
        stops.len(),
        3,
        "One stop a host; the run said {:?}",
        out.err()
    );
    for (stop, (id, region)) in
        stops
            .iter()
            .zip([(ID, OTHER), (OTHER_ID, DEFAULT), (THIRD_ID, THIRD)])
    {
        assert!(
            stop.args.iter().any(|a| a == id),
            "The stops are in the registry's order"
        );
        assert_eq!(regions_in(stop), [region], "A stop names its host's region");
    }
    for c in &calls {
        assert_eq!(
            regions_in(c).len(),
            1,
            "The call {} names one region",
            c.key
        );
    }
}

// ---- What a message says ----

#[test]
fn deploys_message_names_the_region_it_acts_in() {
    for case in [Case::NoMember, Case::Other] {
        let rig = deploy_rig(case);
        rig.ok("cloudformation-deploy", "");
        let out = rig.run(&["deploy", "-Host", "swimcoach"]);
        let line = format!(
            "Deploying stack 'agentspace-host-swimcoach' in {}...",
            case.region()
        );
        assert!(
            out.err_lines().contains(&line),
            "{case:?}: no line says {line:?}; the run said {:?}",
            out.err()
        );
    }
}

#[test]
fn retires_message_names_the_region_it_acts_in() {
    for case in [Case::NoMember, Case::Other] {
        let rig = rig_for(case);
        fs::write(rig.state_dir().join("leases.json"), leases_doc(&[]))
            .expect("the lease state file");
        rig.ok("ec2-describe-volumes", "{\"Volumes\": []}");
        rig.ok_nth(
            "cloudformation-describe-stacks",
            1,
            &stack_json(ID).replacen(
                "\"StackName\":\"agentspace-host-swimcoach\",",
                "\"StackName\":\"agentspace-host-swimcoach\",\"StackStatus\":\"CREATE_COMPLETE\",",
                1,
            ),
        );
        rig.fail_nth(
            "cloudformation-describe-stacks",
            2,
            "An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id agentspace-host-swimcoach does not exist\n",
            254,
        );
        rig.ok("cloudformation-delete-stack", "");
        rig.ok("ec2-describe-snapshots", r#"{"Snapshots":[]}"#);
        let out = rig.run(&["retire", "-Host", "swimcoach", "-Confirm", "swimcoach"]);
        let line = format!(
            "Deleting stack 'agentspace-host-swimcoach' in {}, and with it the host's instance and its disk...",
            case.region()
        );
        assert!(
            out.err_lines().contains(&line),
            "{case:?}: no line says {line:?}; the run said {:?}",
            out.err()
        );
    }
}
