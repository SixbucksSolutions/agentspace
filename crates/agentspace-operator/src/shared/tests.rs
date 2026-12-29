//! `shared` in process, in a throwaway home, against the stand-in AWS CLI of regions/tests.rs
//! (operator.md, shared; D244 B1; #0646).
//!
//! Every ID and name here is made up, in AWS's shapes, and no assertion prints a line that holds one.

use agentspace_operator_api::{AwsError, Output, SIGN_IN_MESSAGE};
use agentspace_state::Regions;
use serde_json::{Value, json};

use super::{STACK, TEMPLATE};
use crate::regions::tests::{Rig, VPC, listed, request};
use crate::{Command, Request};

const OTHER_VPC: &str = "vpc-0c0c0c0c0c0c0c0c0";
const MAKING: &str = "Making what new hosts share in us-east-1...";
const MADE: &str = "New hosts in us-east-1 now share one role and instance profile a system, and one security group.";

fn shared(region: &str) -> Request {
    Request {
        network_region: Some(region.to_string()),
        ..request(Command::Shared)
    }
}

/// A laptop whose us-east-1 has a network, [`VPC`]'s, and whose current region is another.
fn rig(name: &str, quiet: bool, answers: Vec<Result<Value, AwsError>>) -> Rig {
    let rig = Rig::new(name, quiet, answers);
    rig.write(&Regions {
        current: "us-east-2".to_string(),
        networks: vec![listed("us-east-1", 2)],
    });
    rig
}

fn no_stack() -> Result<Value, AwsError> {
    Err(AwsError::Failed(
        "Stack with id agentspace-shared does not exist".to_string(),
    ))
}

/// The existence check's answer for a stack in `status` whose `VpcId` is `vpc`.
fn stack_in(status: &str, vpc: &str) -> Result<Value, AwsError> {
    Ok(json!({"Stacks": [{"StackStatus": status, "Parameters": [
        {"ParameterKey": "Another", "ParameterValue": "x"},
        {"ParameterKey": "VpcId", "ParameterValue": vpc}
    ]}]}))
}

fn outputs(vpc: &str) -> Vec<Value> {
    [
        (
            "LinuxInstanceProfile",
            "agentspace-shared-LinuxInstanceProfile-0Aa1Bb2Cc3Dd",
        ),
        (
            "WindowsInstanceProfile",
            "agentspace-shared-WindowsInstanceProfile-0Ee1Ff2Gg3Hh",
        ),
        ("SecurityGroup", "sg-0123456789abcdef0"),
        ("VpcId", vpc),
    ]
    .map(|(key, value)| json!({"OutputKey": key, "OutputValue": value}))
    .to_vec()
}

fn made_with(outputs: Vec<Value>) -> Result<Value, AwsError> {
    Ok(json!({"Stacks": [{"StackStatus": "CREATE_COMPLETE", "Outputs": outputs}]}))
}

fn made() -> Result<Value, AwsError> {
    made_with(outputs(VPC))
}

/// The index of the first line that holds a value of the stack's, never the line.
fn first_line_with_an_id(lines: &[String]) -> Option<usize> {
    lines.iter().position(|l| {
        ["vpc-", "sg-", "arn:", "InstanceProfile", "subnet-"]
            .iter()
            .any(|id| l.contains(id))
    })
}

/// Refused with `message`, after `calls`, with nothing printed, written or deployed.
#[track_caller]
fn refused(rig: &Rig, region: &str, calls: &[&str], message: &str) {
    let regions = rig.file();
    let failure = rig.run(&shared(region)).unwrap_err();
    assert_eq!(failure.message, message);
    assert_eq!(first_line_with_an_id(&[failure.message]), None);
    assert_eq!(rig.aws.lines(), calls);
    assert!(rig.say.lines().is_empty());
    assert!(rig.file() == regions, "The regions file is as it was");
    assert!(!rig.home().join(".agentspace").join("operator").exists());
}

/// A create and an update make the same three calls, each in `-Region`'s region, and no other: the
/// check, the deploy with the whole argument list, and the read of the outputs.
#[test]
fn a_create_and_an_update_make_the_same_three_calls() {
    for (name, there) in [
        ("shared-create", no_stack()),
        ("shared-review", stack_in("REVIEW_IN_PROGRESS", OTHER_VPC)),
        ("shared-update", stack_in("CREATE_COMPLETE", VPC)),
        ("shared-again", stack_in("UPDATE_COMPLETE", VPC)),
        ("shared-back", stack_in("UPDATE_ROLLBACK_COMPLETE", VPC)),
        ("shared-import", stack_in("IMPORT_COMPLETE", VPC)),
        (
            "shared-import-back",
            stack_in("IMPORT_ROLLBACK_COMPLETE", VPC),
        ),
    ] {
        let rig = rig(name, false, vec![there, Ok(Value::Null), made()]);
        let regions = rig.file();
        rig.run(&shared("us-east-1")).unwrap();
        let seen = rig.aws.seen();
        assert_eq!(
            rig.aws.lines(),
            [
                "cloudformation describe-stacks",
                "cloudformation deploy",
                "cloudformation describe-stacks"
            ],
            "{name}"
        );
        assert!(seen.iter().all(|c| c.region == "us-east-1"), "{name}");
        for read in [&seen[0], &seen[2]] {
            assert_eq!(read.args, ["--stack-name", "agentspace-shared"]);
            assert_eq!(read.output, Output::Json);
        }
        let deploy = &seen[1];
        assert_eq!(deploy.output, Output::PassThrough);
        assert!(deploy.template.as_deref() == Some(TEMPLATE), "{name}");
        let template = std::path::Path::new(&deploy.args[3]);
        assert_eq!(template.file_name().unwrap(), "agentspace-shared.yaml");
        assert_eq!(
            template.parent().unwrap().parent().unwrap(),
            rig.home().join(".agentspace").join("operator")
        );
        let mut args: Vec<&str> = deploy.args.iter().map(String::as_str).collect();
        args.remove(3);
        assert!(
            args == [
                "--stack-name",
                "agentspace-shared",
                "--template-file",
                "--capabilities",
                "CAPABILITY_IAM",
                "--no-fail-on-empty-changeset",
                "--tags",
                "project=agentspace-shared",
                "--parameter-overrides",
                &format!("VpcId={VPC}"),
            ],
            "{name}: the deploy's arguments are not the ones it MUST have"
        );
        assert_eq!(rig.command_folders(), 0, "{name}");
        assert!(rig.file() == regions, "{name}");
        let lines = rig.say.lines();
        assert_eq!(lines, [MAKING, MADE], "{name}");
        assert_eq!(first_line_with_an_id(&lines), None);
    }
}

#[test]
fn quiet_prints_no_line_and_makes_the_same_calls() {
    let rig = rig(
        "shared-quiet",
        true,
        vec![no_stack(), Ok(Value::Null), made()],
    );
    rig.run(&shared("us-east-1")).unwrap();
    assert!(rig.say.lines().is_empty());
    assert_eq!(rig.aws.lines().len(), 3);
}

/// The one VPC no regions file has: us-east-2's, of before v1.11, which the parameters file names.
#[test]
fn us_east_2_with_no_network_listed_takes_the_parameters_files_vpc() {
    let answers = || vec![no_stack(), Ok(Value::Null), made_with(outputs(OTHER_VPC))];
    let write = |rig: &Rig, text: &str| {
        let folder = rig.home().join(".agentspace");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("stack-parameters.json"), text).unwrap();
    };
    let good = format!(
        r#"{{"version":0,"parameters":{{"VpcId":"{OTHER_VPC}","SubnetId":"subnet-0b0b0b0b0b0b0b0b1"}}}}"#
    );
    let vpc_of = |rig: &Rig| rig.aws.seen()[1].args.last().cloned().unwrap();

    // Another region's network is no help to it.
    let file_alone = rig("shared-file", false, answers());
    write(&file_alone, &good);
    file_alone.run(&shared("us-east-2")).unwrap();
    assert!(
        vpc_of(&file_alone) == format!("VpcId={OTHER_VPC}"),
        "The VPC is not the file's"
    );

    // Its own network comes first, and the file is not read.
    let listed_too = Rig::new(
        "shared-listed",
        false,
        vec![no_stack(), Ok(Value::Null), made()],
    );
    listed_too.write(&Regions {
        current: "us-east-2".to_string(),
        networks: vec![listed("us-east-2", 3)],
    });
    write(&listed_too, "{");
    listed_too.run(&shared("us-east-2")).unwrap();
    assert!(
        vpc_of(&listed_too) == format!("VpcId={VPC}"),
        "The VPC is not the listed network's"
    );

    // A file that is missing, not valid or short is refused as `deploy` refuses it.
    let path = |rig: &Rig| {
        let file = rig.home().join(".agentspace").join("stack-parameters.json");
        std::path::absolute(file).unwrap().display().to_string()
    };
    let missing = Rig::new("shared-no-file", false, vec![]);
    refused(
        &missing,
        "us-east-2",
        &[],
        &format!(
            "agentspace: Missing {}; copy infra\\stack-parameters.example.json and fill it in.",
            path(&missing)
        ),
    );
    for (text, reason) in [
        (
            r#"{"version":0,"parameters":{"VpcId":"x"}}"#,
            " MUST name SubnetId and VpcId for a new host's stack.",
        ),
        (
            r#"{"version":0,"parameters":{"SharedSecurityGroup":"x"}}"#,
            " is not a valid stack parameters file: it names the parameter SharedSecurityGroup, which deploy sets itself for a host.",
        ),
    ] {
        let rig = Rig::new("shared-bad-file", false, vec![]);
        write(&rig, text);
        refused(
            &rig,
            "us-east-2",
            &[],
            &format!("agentspace: {}{reason}", path(&rig)),
        );
    }
}

#[test]
fn a_region_with_no_network_and_a_regions_file_not_in_the_form_are_refused_before_any_call() {
    refused(
        &rig("shared-no-network", false, vec![]),
        "eu-west-3",
        &[],
        "agentspace: Region 'eu-west-3' has no network; run 'agentspace-operator network -Region eu-west-3' first.",
    );
    let bad = Rig::new("shared-bad-regions", false, vec![]);
    let path = agentspace_state::regions_path(&bad.home());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"{\"version\":0}\n").unwrap();
    refused(
        &bad,
        "us-east-1",
        &[],
        "agentspace: Nothing was made in us-east-1: The regions file is not in agentspace's form.",
    );
}

/// A request that no command line can hold is refused all the same.
#[test]
fn a_request_with_no_region_or_a_bad_one_is_refused() {
    let none = rig("shared-no-region", false, vec![]);
    assert_eq!(
        none.run(&request(Command::Shared)).unwrap_err().message,
        "agentspace: shared needs -Region <region>."
    );
    let bad = none.run(&shared("us-east-1a")).unwrap_err().message;
    assert!(bad.starts_with("agentspace: -Region MUST be"));
    assert!(none.aws.lines().is_empty());
}

/// Each refusal of the existence check comes after its one call, and nothing is called after it.
#[test]
fn each_refusal_of_the_existence_check_calls_nothing_more() {
    let unexpected = |what: &str| {
        format!("agentspace: Unexpected answer from cloudformation describe-stacks: {what}.")
    };
    let changes_nothing = |status: &str| {
        format!(
            "agentspace: The stack agentspace-shared in us-east-1 is {status}; shared changes nothing. Bring it to Terry."
        )
    };
    let busy = |status: &str| {
        format!(
            "agentspace: Stack 'agentspace-shared' is {status}; try again once that operation has finished."
        )
    };
    let parameters = |list: Value| {
        Ok(json!({"Stacks": [{"StackStatus": "UPDATE_COMPLETE", "Parameters": list}]}))
    };
    let no_vpc = unexpected("no VpcId parameter");
    let one = json!({"ParameterKey": "VpcId", "ParameterValue": VPC});
    let cases: Vec<(Result<Value, AwsError>, String)> = vec![
        (
            Err(AwsError::Failed("AccessDenied".into())),
            "agentspace: AccessDenied".to_string(),
        ),
        (Err(AwsError::SignIn), SIGN_IN_MESSAGE.to_string()),
        (
            Ok(json!({"Stacks": []})),
            unexpected("no Stacks[0].StackStatus"),
        ),
        (stack_in("CREATE_IN_PROGRESS", VPC), busy("CREATE_IN_PROGRESS")),
        (stack_in("DELETE_IN_PROGRESS", VPC), busy("DELETE_IN_PROGRESS")),
        (
            stack_in("ROLLBACK_COMPLETE", VPC),
            "agentspace: Stack 'agentspace-shared' is ROLLBACK_COMPLETE, which no update can start from. Look at its events, delete it with 'aws cloudformation delete-stack --region us-east-1 --stack-name agentspace-shared', then run 'agentspace-operator shared -Region us-east-1' again.".to_string(),
        ),
        (
            stack_in("UPDATE_ROLLBACK_FAILED", VPC),
            changes_nothing("UPDATE_ROLLBACK_FAILED"),
        ),
        (stack_in("DELETE_FAILED", VPC), changes_nothing("DELETE_FAILED")),
        (stack_in("BAD\nONE\u{1b}", VPC), changes_nothing("BAD?ONE?")),
        (
            stack_in("CREATE_COMPLETE", OTHER_VPC),
            "agentspace: The stack agentspace-shared in us-east-1 is for another VPC than new hosts are made in; shared changes nothing. Bring it to Terry.".to_string(),
        ),
        (
            Ok(json!({"Stacks": [{"StackStatus": "CREATE_COMPLETE"}]})),
            no_vpc.clone(),
        ),
        (parameters(json!([])), no_vpc.clone()),
        (parameters(json!([one, one])), no_vpc.clone()),
        (
            parameters(json!([{"ParameterKey": "VpcId", "ParameterValue": 7}])),
            no_vpc.clone(),
        ),
        (parameters(json!([{"ParameterKey": "VpcId"}])), no_vpc),
    ];
    for (answer, message) in cases {
        refused(
            &rig("shared-refused", false, vec![answer]),
            "us-east-1",
            &["cloudformation describe-stacks"],
            &message,
        );
    }
}

/// A failed deploy ends the command, with its own line for AWS's refusal, and its folder is removed.
#[test]
fn a_failed_deploy_ends_it_and_reads_nothing() {
    for (error, message) in [
        (
            AwsError::Failed("sg-0123456789abcdef0 is in use".into()),
            "agentspace: The agentspace-shared stack's deploy in us-east-1 failed; see the stack events in the console.",
        ),
        (AwsError::SignIn, SIGN_IN_MESSAGE),
        (
            AwsError::CannotRun("agentspace: No AWS CLI.".into()),
            "agentspace: No AWS CLI.",
        ),
    ] {
        let rig = rig("shared-deploy", false, vec![no_stack(), Err(error)]);
        assert_eq!(rig.run(&shared("us-east-1")).unwrap_err().message, message);
        assert_eq!(rig.aws.lines().len(), 2);
        assert_eq!(rig.say.lines(), [MAKING]);
        assert_eq!(rig.command_folders(), 0);
    }
}

/// What the deploy left is read as a new host's deploy reads it, and against the VPC asked for.
#[test]
fn outputs_that_no_host_could_use_fail_it_by_their_number() {
    let short = |k: usize| {
        format!(
            "agentspace: Unexpected answer from cloudformation describe-stacks: {k} of the 4 outputs of agentspace-shared are missing or not of their form."
        )
    };
    let without = |keys: &[&str]| {
        let mut left = outputs(VPC);
        left.retain(|o| !keys.contains(&o["OutputKey"].as_str().unwrap()));
        made_with(left)
    };
    let mut twice = outputs(VPC);
    twice.push(twice[0].clone());
    let mut bad_group = outputs(VPC);
    bad_group[2]["OutputValue"] = json!("sg-0123456789abcdef0\n");
    for (answer, message) in [
        (Ok(json!({"Stacks": []})), short(4)),
        (without(&["VpcId"]), short(1)),
        (
            without(&["LinuxInstanceProfile", "SecurityGroup"]),
            short(2),
        ),
        (made_with(twice), short(1)),
        (made_with(bad_group), short(1)),
        (made_with(outputs(OTHER_VPC)), short(1)),
        (Err(AwsError::SignIn), SIGN_IN_MESSAGE.to_string()),
    ] {
        let rig = rig(
            "shared-outputs",
            false,
            vec![no_stack(), Ok(Value::Null), answer],
        );
        let failure = rig.run(&shared("us-east-1")).unwrap_err();
        assert_eq!(failure.message, message);
        assert_eq!(rig.aws.lines().len(), 3);
        assert_eq!(rig.say.lines(), [MAKING]);
    }
}

/// The name is in the form of every stack of agentspace's, which the role `agentspace-stacks` may make.
#[test]
fn the_template_is_the_repositorys() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../infra/agentspace-shared.yaml");
    assert!(
        std::fs::read(path).unwrap() == TEMPLATE,
        "The program holds another template"
    );
    assert_eq!(STACK, "agentspace-shared");
}
