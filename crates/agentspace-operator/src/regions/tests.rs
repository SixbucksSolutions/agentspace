//! `region` and `network` in process, in a throwaway home, against a stand-in AWS CLI that records
//! each call with its region (operator.md, region, network; D183 R3 to R5).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! Every ID here is made up, in AWS's shapes with a test marker (`0a0a...`, `0b0b...`), and no
//! assertion prints a line it checks for an ID: a line that holds one is reported by its index.

use std::cell::RefCell;
use std::collections::VecDeque;

use agentspace_ca::CaEnv;
use agentspace_operator_api::{Aws, AwsError, Call, Failure, Output};
use agentspace_state::{Network, Regions, Subnet};
use serde_json::{Value, json};

use super::{Existence, MAX_ZONES, NETWORK, STACK, TEMPLATE};
use crate::testing::{FakeClock, FakeReach, FakeRemote, FakeSay, TempHome};
use crate::{Command, DEFAULT_GIB, Outcome, Parts, Request, dispatch};

pub(crate) const VPC: &str = "vpc-0a0a0a0a0a0a0a0a0";

fn subnet_id(n: usize) -> String {
    format!("subnet-0b0b0b0b0b0b0b0b{n}")
}

/// One call as the stand-in saw it.
#[derive(Debug, Clone)]
pub(crate) struct Seen {
    pub(crate) region: String,
    pub(crate) line: String,
    pub(crate) args: Vec<String>,
    pub(crate) output: Output,
    /// For `cloudformation deploy`: what the `--template-file` it named held at the time of the call,
    /// nothing when it was not there.
    pub(crate) template: Option<Vec<u8>>,
}

/// An AWS CLI that answers from a script and records every call, its region included.
pub(crate) struct RegionAws {
    seen: RefCell<Vec<Seen>>,
    answers: RefCell<VecDeque<Result<Value, AwsError>>>,
    /// Run once, on the `cloudformation deploy` call, before it answers: what another command
    /// does meanwhile.
    on_deploy: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl RegionAws {
    fn new(answers: Vec<Result<Value, AwsError>>) -> Self {
        RegionAws {
            seen: RefCell::default(),
            answers: RefCell::new(answers.into()),
            on_deploy: RefCell::default(),
        }
    }

    pub(crate) fn seen(&self) -> Vec<Seen> {
        self.seen.borrow().clone()
    }

    pub(crate) fn lines(&self) -> Vec<String> {
        self.seen().into_iter().map(|s| s.line).collect()
    }
}

impl Aws for RegionAws {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        let args: Vec<String> = call.args.iter().map(|a| a.to_string()).collect();
        let template =
            (call.service == "cloudformation" && call.operation == "deploy").then(|| {
                args.iter()
                    .position(|a| a == "--template-file")
                    .and_then(|i| args.get(i + 1))
                    .and_then(|p| std::fs::read(p).ok())
                    .unwrap_or_default()
            });
        let is_deploy = template.is_some();
        self.seen.borrow_mut().push(Seen {
            region: call.region.to_string(),
            line: format!("{} {}", call.service, call.operation),
            args,
            output: call.output,
            template,
        });
        if is_deploy && let Some(hook) = self.on_deploy.borrow_mut().take() {
            hook();
        }
        self.answers
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| Err(AwsError::Failed("No answer was scripted.".to_string())))
    }
}

pub(crate) struct Rig {
    home: TempHome,
    pub(crate) say: FakeSay,
    pub(crate) aws: RegionAws,
    remote: FakeRemote,
    clock: FakeClock,
    reach: FakeReach,
    ca_env: CaEnv,
}

impl Rig {
    pub(crate) fn new(name: &str, quiet: bool, answers: Vec<Result<Value, AwsError>>) -> Rig {
        let home = TempHome::new(name);
        std::fs::create_dir_all(home.ctx().home).unwrap();
        Rig {
            home,
            say: FakeSay::new(quiet),
            aws: RegionAws::new(answers),
            remote: FakeRemote::new(0),
            clock: FakeClock::new(),
            reach: FakeReach::default(),
            ca_env: CaEnv::default(),
        }
    }

    pub(crate) fn home(&self) -> std::path::PathBuf {
        self.home.ctx().home
    }

    pub(crate) fn run(&self, request: &Request) -> Result<(), Failure> {
        let ctx = self.home.ctx();
        dispatch(
            request,
            &Parts {
                ctx: &ctx,
                ca_env: &self.ca_env,
                say: &self.say,
                report: &self.say,
                aws: &self.aws,
                remote: &self.remote,
                clock: &self.clock,
                reach: &self.reach,
            },
        )
        .map(|outcome| assert_eq!(outcome, Outcome::Done))
    }

    /// The bytes of regions.json, or `None` when there is none.
    pub(crate) fn file(&self) -> Option<Vec<u8>> {
        std::fs::read(agentspace_state::regions_path(&self.home())).ok()
    }

    pub(crate) fn write(&self, regions: &Regions) {
        agentspace_state::write_regions(&self.home(), regions).unwrap();
    }

    /// The command folders left under `operator`, by count.
    pub(crate) fn command_folders(&self) -> usize {
        std::fs::read_dir(self.home().join(".agentspace").join("operator"))
            .map(|d| d.count())
            .unwrap_or(0)
    }
}

pub(crate) fn request(command: Command) -> Request {
    Request {
        command,
        gib: DEFAULT_GIB,
        alias: None,
        host: None,
        all: false,
        instance_type: None,
        quiet: false,
        platform: agentspace_hosts::LINUX_ARM64.to_string(),
        confirm: None,
        unleased: false,
        project: None,
        remove: false,
        set: None,
        network_region: None,
        disk: None,
        join: false,
        check: false,
    }
}

fn region_set(region: &str) -> Request {
    Request {
        set: Some(region.to_string()),
        ..request(Command::Region)
    }
}

fn network(region: &str) -> Request {
    Request {
        network_region: Some(region.to_string()),
        ..request(Command::Network)
    }
}

/// A network of `region` with `zones` zones, `a` onwards, and made-up IDs.
pub(crate) fn listed(region: &str, zones: usize) -> Network {
    Network {
        region: region.to_string(),
        vpc: VPC.to_string(),
        subnets: (0..zones)
            .map(|i| Subnet {
                zone: format!("{region}{}", (b'a' + i as u8) as char),
                subnet: subnet_id(i + 1),
            })
            .collect(),
    }
}

/// The existence check's answer when there is no stack: the AWS CLI's failure, which names the
/// stack as not existing.
fn no_stack() -> Result<Value, AwsError> {
    Err(AwsError::Failed(
        "An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id agentspace-network does not exist".to_string(),
    ))
}

/// The existence check's answer for a stack in `status` whose slots hold `us-east-1a` and
/// `us-east-1b`, the zones [`run_with_status`] offers.
fn stack_in(status: &str) -> Result<Value, AwsError> {
    stack_with(status, &["us-east-1a", "us-east-1b"])
}

/// The existence check's answer for a stack in `status` whose `Parameters` hold `slots` as
/// `Zone1` onwards, every slot above them empty, and `VpcCidr`, as describe-stacks gives them.
fn stack_with(status: &str, slots: &[&str]) -> Result<Value, AwsError> {
    let mut parameters = vec![json!({"ParameterKey": "VpcCidr", "ParameterValue": "10.20.0.0/16"})];
    for n in 1..=MAX_ZONES {
        parameters.push(json!({
            "ParameterKey": format!("Zone{n}"),
            "ParameterValue": slots.get(n - 1).copied().unwrap_or(""),
        }));
    }
    Ok(json!({"Stacks": [{"StackName": STACK, "StackStatus": status, "Parameters": parameters}]}))
}

fn zones_answer(names: &[&str]) -> Result<Value, AwsError> {
    let zones: Vec<Value> = names
        .iter()
        .map(|n| json!({"ZoneName": n, "State": "available", "ZoneType": "availability-zone"}))
        .collect();
    Ok(json!({ "AvailabilityZones": zones }))
}

/// `describe-stacks`' answer for `zones`, each `ZoneN` and `SubnetN`, and `VpcId`, less any key in
/// `leave_out`.
fn outputs_answer(zones: &[&str], leave_out: &[&str]) -> Result<Value, AwsError> {
    let mut outputs = vec![json!({"OutputKey": "VpcId", "OutputValue": VPC})];
    for (i, zone) in zones.iter().enumerate() {
        let n = i + 1;
        outputs.push(json!({"OutputKey": format!("Zone{n}"), "OutputValue": zone}));
        outputs.push(json!({"OutputKey": format!("Subnet{n}"), "OutputValue": subnet_id(n)}));
    }
    outputs.retain(|o| !leave_out.contains(&o["OutputKey"].as_str().unwrap()));
    Ok(
        json!({"Stacks": [{"StackName": STACK, "StackStatus": "CREATE_COMPLETE", "Outputs": outputs}]}),
    )
}

/// Whether any line holds an ID's shape; the index of the first that does, never the line.
fn first_line_with_an_id(lines: &[String]) -> Option<usize> {
    lines
        .iter()
        .position(|l| l.contains("vpc-") || l.contains("subnet-"))
}

const US_EAST_1: [&str; 5] = [
    "us-east-1a",
    "us-east-1b",
    "us-east-1c",
    "us-east-1d",
    "us-east-1f",
];

// ---- region ----

#[test]
fn region_with_no_file_shows_the_default_and_writes_nothing() {
    let rig = Rig::new("region-none", false, vec![]);
    rig.run(&request(Command::Region)).unwrap();
    assert_eq!(
        rig.say.lines(),
        vec![
            "Current region: us-east-2".to_string(),
            "No region has a network listed.".to_string()
        ]
    );
    assert!(rig.file().is_none());
    assert!(rig.aws.seen().is_empty(), "region makes no AWS call");
}

#[test]
fn region_lists_each_network_by_its_zones_alone_and_prints_under_quiet() {
    let rig = Rig::new("region-list", true, vec![]);
    rig.write(&Regions {
        current: "us-east-1".to_string(),
        networks: vec![listed("us-east-2", 3), listed("us-east-1", 2)],
    });
    rig.run(&request(Command::Region)).unwrap();
    let lines = rig.say.lines();
    assert_eq!(
        lines,
        vec![
            "Current region: us-east-1".to_string(),
            "Network us-east-1: us-east-1a, us-east-1b".to_string(),
            "Network us-east-2: us-east-2a, us-east-2b, us-east-2c".to_string(),
        ]
    );
    assert_eq!(first_line_with_an_id(&lines), None);
    assert!(rig.aws.seen().is_empty());
}

#[test]
fn region_set_writes_the_current_region_and_names_network_when_none_is_listed() {
    let rig = Rig::new("region-set", false, vec![]);
    rig.run(&region_set("us-east-1")).unwrap();
    assert_eq!(
        rig.say.lines(),
        vec![
            "The current region is now us-east-1.".to_string(),
            "us-east-1 has no network listed; network -Region us-east-1 makes one.".to_string(),
        ]
    );
    let read = agentspace_state::read_regions(&rig.home()).unwrap();
    assert_eq!(read.current, "us-east-1");
    assert!(read.networks.is_empty());
    assert!(rig.aws.seen().is_empty(), "region -Set makes no AWS call");
}

#[test]
fn region_set_keeps_every_network_and_says_one_line_when_the_region_has_one() {
    let rig = Rig::new("region-set-kept", false, vec![]);
    let before = Regions {
        current: "us-east-1".to_string(),
        networks: vec![listed("us-east-1", 2), listed("us-east-2", 3)],
    };
    rig.write(&before);
    rig.run(&region_set("us-east-2")).unwrap();
    assert_eq!(
        rig.say.lines(),
        vec!["The current region is now us-east-2.".to_string()]
    );
    let read = agentspace_state::read_regions(&rig.home()).unwrap();
    assert_eq!(read.current, "us-east-2");
    assert_eq!(read.networks, before.networks);
}

#[test]
fn region_set_under_quiet_prints_nothing_and_still_writes() {
    let rig = Rig::new("region-set-quiet", true, vec![]);
    rig.run(&region_set("eu-west-3")).unwrap();
    assert!(rig.say.lines().is_empty());
    assert_eq!(
        agentspace_state::read_regions(&rig.home()).unwrap().current,
        "eu-west-3"
    );
}

#[test]
fn region_set_refuses_a_name_that_is_not_a_region_and_writes_nothing() {
    let rig = Rig::new("region-set-bad", false, vec![]);
    let failure = rig.run(&region_set("us-east-2a")).unwrap_err();
    assert!(failure.message.starts_with("agentspace: -Set MUST be"));
    assert!(rig.file().is_none());
}

#[test]
fn region_refuses_a_file_not_in_the_form_and_set_leaves_it_as_it_was() {
    let rig = Rig::new("region-bad-file", false, vec![]);
    let path = agentspace_state::regions_path(&rig.home());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"{\"version\":0}\n").unwrap();
    let failure = rig.run(&request(Command::Region)).unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: The regions file is not in agentspace's form."
    );
    let failure = rig.run(&region_set("us-east-1")).unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: The current region was not set to us-east-1: The regions file is not in agentspace's form."
    );
    assert_eq!(rig.file().unwrap(), b"{\"version\":0}\n");
}

// ---- network ----

#[test]
fn network_makes_its_calls_in_order_each_in_its_region_and_records_the_network() {
    let rig = Rig::new(
        "network-calls",
        false,
        vec![
            // Out of order, as AWS MAY answer: the command sorts them.
            zones_answer(&[
                "us-east-1c",
                "us-east-1a",
                "us-east-1f",
                "us-east-1b",
                "us-east-1d",
            ]),
            no_stack(),
            Ok(Value::Null),
            outputs_answer(&US_EAST_1, &[]),
        ],
    );
    rig.write(&Regions {
        current: "us-east-2".to_string(),
        networks: vec![listed("us-east-2", 3)],
    });
    rig.run(&network("us-east-1")).unwrap();

    let seen = rig.aws.seen();
    assert_eq!(
        rig.aws.lines(),
        vec![
            "ec2 describe-availability-zones",
            "cloudformation describe-stacks",
            "cloudformation deploy",
            "cloudformation describe-stacks"
        ]
    );
    for call in &seen {
        assert_eq!(call.region, "us-east-1", "{}", call.line);
    }
    assert_eq!(
        seen[0].args,
        vec![
            "--filters",
            "Name=state,Values=available",
            "Name=zone-type,Values=availability-zone"
        ]
    );
    assert_eq!(seen[0].output, Output::Json);
    // The existence check, before the template is written.
    assert_eq!(seen[1].args, vec!["--stack-name", "agentspace-network"]);
    assert_eq!(seen[1].output, Output::Json);
    // The deploy: the template in the command's own folder, written before the call.
    let deploy = &seen[2];
    assert_eq!(deploy.output, Output::PassThrough);
    assert!(
        deploy.template.as_deref() == Some(TEMPLATE),
        "Another template is deployed"
    );
    let template = deploy.args[3].clone();
    assert!(template.ends_with("agentspace-network.yaml"));
    let folder = std::path::Path::new(&template).parent().unwrap();
    assert_eq!(
        folder.parent().unwrap(),
        rig.home().join(".agentspace").join("operator")
    );
    let name = folder.file_name().unwrap().to_str().unwrap();
    assert!(super::is_command_folder_name(name));
    assert_eq!(
        deploy.args,
        vec![
            "--stack-name",
            "agentspace-network",
            "--template-file",
            template.as_str(),
            "--no-fail-on-empty-changeset",
            "--tags",
            "project=agentspace-network",
            "--parameter-overrides",
            "Zone1=us-east-1a",
            "Zone2=us-east-1b",
            "Zone3=us-east-1c",
            "Zone4=us-east-1d",
            "Zone5=us-east-1f",
            "Zone6=",
        ]
    );
    assert_eq!(seen[3].args, vec!["--stack-name", "agentspace-network"]);
    assert_eq!(seen[3].output, Output::Json);
    // The command's folder is gone as it ends.
    assert_eq!(rig.command_folders(), 0);

    let read = agentspace_state::read_regions(&rig.home()).unwrap();
    assert_eq!(
        read.current, "us-east-2",
        "network never changes the current region"
    );
    assert_eq!(read.network("us-east-2"), Some(&listed("us-east-2", 3)));
    let made = read.network("us-east-1").unwrap();
    assert_eq!(made.vpc, VPC);
    assert_eq!(made.subnets.len(), 5);
    for (i, zone) in US_EAST_1.iter().enumerate() {
        assert_eq!(made.subnets[i].zone, *zone);
        assert_eq!(made.subnets[i].subnet, subnet_id(i + 1));
    }

    let lines = rig.say.lines();
    assert_eq!(
        lines,
        vec![
            "Making agentspace's network in us-east-1, in 5 zones: us-east-1a, us-east-1b, us-east-1c, us-east-1d, us-east-1f.".to_string(),
            "Recorded the network of us-east-1: 5 zones, us-east-1a, us-east-1b, us-east-1c, us-east-1d, us-east-1f.".to_string(),
        ]
    );
    assert_eq!(first_line_with_an_id(&lines), None);
}

#[test]
fn network_with_no_file_makes_the_file_and_keeps_the_default_current_region() {
    let rig = Rig::new(
        "network-no-file",
        true,
        vec![
            zones_answer(&["eu-west-3a"]),
            no_stack(),
            Ok(Value::Null),
            outputs_answer(&["eu-west-3a"], &[]),
        ],
    );
    rig.run(&network("eu-west-3")).unwrap();
    assert!(rig.say.lines().is_empty(), "-Quiet withholds its lines");
    let read = agentspace_state::read_regions(&rig.home()).unwrap();
    assert_eq!(read.current, "us-east-2");
    assert_eq!(read.network("eu-west-3").unwrap().subnets.len(), 1);
}

#[test]
fn network_is_refused_before_any_aws_call_where_one_is_listed() {
    let rig = Rig::new("network-listed", false, vec![]);
    rig.write(&Regions {
        current: "us-east-2".to_string(),
        networks: vec![listed("us-east-1", 2)],
    });
    let before = rig.file().unwrap();
    let failure = rig.run(&network("us-east-1")).unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: us-east-1 already has a network in regions.json, so no network was made."
    );
    assert!(rig.aws.seen().is_empty());
    assert_eq!(rig.file().unwrap(), before);
    assert_eq!(rig.command_folders(), 0);
}

#[test]
fn network_refuses_more_than_six_zones_and_none_before_the_deploy() {
    let seven: Vec<String> = (0..7)
        .map(|i| format!("us-west-2{}", (b'a' + i as u8) as char))
        .collect();
    let seven: Vec<&str> = seven.iter().map(String::as_str).collect();
    assert_eq!(seven.len(), MAX_ZONES + 1);
    // More than six is a create's refusal, so it comes after the existence check; none comes
    // before it, on a create and an update alike.
    for (name, zones, message, lines) in [
        (
            "network-seven",
            seven.clone(),
            "agentspace: us-west-2 has 7 available zones, more than the 6 agentspace's network holds, so no network was made.",
            vec![
                "ec2 describe-availability-zones",
                "cloudformation describe-stacks",
            ],
        ),
        (
            "network-none",
            Vec::new(),
            "agentspace: us-west-2 has no available zone, so no network was made.",
            vec!["ec2 describe-availability-zones"],
        ),
    ] {
        let rig = Rig::new(name, false, vec![zones_answer(&zones), no_stack()]);
        let failure = rig.run(&network("us-west-2")).unwrap_err();
        assert_eq!(failure.message, message, "{name}");
        assert_eq!(rig.aws.lines(), lines, "{name}");
        assert!(rig.file().is_none(), "{name}");
        assert_eq!(rig.command_folders(), 0, "{name}");
    }
}

#[test]
fn six_zones_fill_every_slot() {
    let six = [
        "ap-south-9a",
        "ap-south-9b",
        "ap-south-9c",
        "ap-south-9d",
        "ap-south-9e",
        "ap-south-9f",
    ];
    let rig = Rig::new(
        "network-six",
        false,
        vec![
            zones_answer(&six),
            no_stack(),
            Ok(Value::Null),
            outputs_answer(&six, &[]),
        ],
    );
    rig.run(&network("ap-south-9")).unwrap();
    let deploy = &rig.aws.seen()[2];
    assert_eq!(deploy.args.last().unwrap(), "Zone6=ap-south-9f");
    assert_eq!(
        deploy.args.iter().filter(|a| a.starts_with("Zone")).count(),
        6
    );
    assert_eq!(
        agentspace_state::read_regions(&rig.home())
            .unwrap()
            .network("ap-south-9")
            .unwrap()
            .subnets
            .len(),
        6
    );
}

#[test]
fn a_describe_stacks_answer_missing_an_output_fails_by_count_and_records_nothing() {
    let zones = ["us-east-1a", "us-east-1b"];
    for (name, leave_out, wrong) in [
        ("network-no-vpc", vec!["VpcId"], 1),
        ("network-no-subnet", vec!["Subnet2"], 1),
        ("network-no-zone-or-subnet", vec!["Zone1", "Subnet1"], 2),
        (
            "network-no-outputs",
            vec!["VpcId", "Zone1", "Subnet1", "Zone2", "Subnet2"],
            5,
        ),
    ] {
        let rig = Rig::new(
            name,
            false,
            vec![
                zones_answer(&zones),
                no_stack(),
                Ok(Value::Null),
                outputs_answer(&zones, &leave_out),
            ],
        );
        let failure = rig.run(&network("us-east-1")).unwrap_err();
        assert_eq!(
            failure.message,
            format!(
                "agentspace: Unexpected answer from cloudformation describe-stacks: {wrong} of the 5 outputs of agentspace-network are missing or not of their form."
            ),
            "{name}"
        );
        assert!(!failure.message.contains("vpc-"), "{name}");
        assert!(!failure.message.contains("subnet-"), "{name}");
        assert!(rig.file().is_none(), "{name}");
    }
}

#[test]
fn an_output_not_of_its_form_or_of_another_zone_is_counted_and_never_quoted() {
    let zones = ["us-east-1a"];
    let mut answer = outputs_answer(&zones, &[]).unwrap();
    let outputs = answer["Stacks"][0]["Outputs"].as_array_mut().unwrap();
    for o in outputs.iter_mut() {
        match o["OutputKey"].as_str().unwrap() {
            "VpcId" => o["OutputValue"] = json!("vpc-0A0A0A0A"),
            "Zone1" => o["OutputValue"] = json!("us-east-1b"),
            _ => {}
        }
    }
    let rig = Rig::new(
        "network-bad-outputs",
        false,
        vec![
            zones_answer(&zones),
            no_stack(),
            Ok(Value::Null),
            Ok(answer),
        ],
    );
    let failure = rig.run(&network("us-east-1")).unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: Unexpected answer from cloudformation describe-stacks: 2 of the 3 outputs of agentspace-network are missing or not of their form."
    );
}

#[test]
fn a_zone_answer_not_of_the_region_is_unexpected_and_nothing_is_deployed() {
    let rig = Rig::new(
        "network-other-zone",
        false,
        vec![zones_answer(&["us-east-1a", "us-east-2b"])],
    );
    let failure = rig.run(&network("us-east-1")).unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: Unexpected answer from ec2 describe-availability-zones: a ZoneName that is not a zone of us-east-1."
    );
    assert_eq!(rig.aws.lines(), vec!["ec2 describe-availability-zones"]);
    let rig = Rig::new("network-no-list", false, vec![Ok(json!({}))]);
    let failure = rig.run(&network("us-east-1")).unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: Unexpected answer from ec2 describe-availability-zones: no AvailabilityZones."
    );
}

#[test]
fn a_failed_deploy_fails_with_its_own_message_removes_the_folder_and_records_nothing() {
    let rig = Rig::new(
        "network-deploy-fails",
        false,
        vec![
            zones_answer(&["us-east-1a"]),
            no_stack(),
            Err(AwsError::Failed(
                "Waiter StackCreateComplete failed".to_string(),
            )),
        ],
    );
    let failure = rig.run(&network("us-east-1")).unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: The agentspace-network stack's deploy in us-east-1 failed; see the stack events in the console."
    );
    assert_eq!(rig.aws.lines().len(), 3, "No describe-stacks after it");
    assert_eq!(rig.command_folders(), 0);
    assert!(rig.file().is_none());
}

#[test]
fn a_sign_in_failure_is_0034s_message() {
    let rig = Rig::new("network-sign-in", false, vec![Err(AwsError::SignIn)]);
    let failure = rig.run(&network("us-east-1")).unwrap_err();
    assert_eq!(failure.message, agentspace_operator_api::SIGN_IN_MESSAGE);
    // At the existence check, as at every other call: nothing deployed, nothing written.
    let rig = Rig::new(
        "network-sign-in-existence",
        false,
        vec![zones_answer(&["us-east-1a"]), Err(AwsError::SignIn)],
    );
    let failure = rig.run(&network("us-east-1")).unwrap_err();
    assert_eq!(failure.message, agentspace_operator_api::SIGN_IN_MESSAGE);
    assert_eq!(rig.aws.lines().len(), 2);
    assert!(rig.file().is_none());
    assert_eq!(rig.command_folders(), 0);
}

// ---- the existence check (the architect's ruling B, 2026-12-18) ----

#[test]
fn existence_check_a_missing_stack_is_created() {
    let zones = ["us-east-1a", "us-east-1b"];
    let rig = Rig::new(
        "network-existence-missing",
        false,
        vec![
            zones_answer(&zones),
            no_stack(),
            Ok(Value::Null),
            outputs_answer(&zones, &[]),
        ],
    );
    rig.run(&network("us-east-1")).unwrap();
    assert_eq!(
        rig.aws.lines(),
        vec![
            "ec2 describe-availability-zones",
            "cloudformation describe-stacks",
            "cloudformation deploy",
            "cloudformation describe-stacks"
        ]
    );
    for call in rig.aws.seen() {
        assert_eq!(call.region, "us-east-1", "{}", call.line);
    }
    assert!(
        agentspace_state::read_regions(&rig.home())
            .unwrap()
            .network("us-east-1")
            .is_some()
    );
}

#[test]
fn existence_check_rollback_complete_fails_before_the_deploy_and_writes_nothing() {
    let rig = Rig::new(
        "network-existence-rollback",
        false,
        vec![zones_answer(&["us-east-1a"]), stack_in("ROLLBACK_COMPLETE")],
    );
    rig.write(&Regions {
        current: "us-east-2".to_string(),
        networks: vec![listed("us-east-2", 3)],
    });
    let before = rig.file().unwrap();
    let failure = rig.run(&network("us-east-1")).unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: Stack 'agentspace-network' is ROLLBACK_COMPLETE, which no update can start from. Look at its events, delete it with 'aws cloudformation delete-stack --region us-east-1 --stack-name agentspace-network', then run 'agentspace-operator network -Region us-east-1' again."
    );
    assert_eq!(
        rig.aws.lines(),
        vec![
            "ec2 describe-availability-zones",
            "cloudformation describe-stacks"
        ],
        "No deploy"
    );
    assert_eq!(rig.file().unwrap(), before);
    assert_eq!(rig.command_folders(), 0);
    assert!(rig.say.lines().is_empty(), "No progress line before it");
}

#[test]
fn existence_check_an_operation_in_progress_fails_before_the_deploy() {
    let rig = Rig::new(
        "network-existence-busy",
        false,
        vec![
            zones_answer(&["us-east-1a"]),
            stack_in("CREATE_IN_PROGRESS"),
        ],
    );
    let failure = rig.run(&network("us-east-1")).unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: Stack 'agentspace-network' is CREATE_IN_PROGRESS; try again once that operation has finished."
    );
    assert_eq!(rig.aws.lines().len(), 2, "No deploy");
    assert!(rig.file().is_none());
    assert_eq!(rig.command_folders(), 0);
}

#[test]
fn existence_check_update_complete_deploys_an_update() {
    let zones = ["us-east-1a"];
    let rig = Rig::new(
        "network-existence-update",
        false,
        vec![
            zones_answer(&zones),
            stack_with("UPDATE_COMPLETE", &zones),
            Ok(Value::Null),
            outputs_answer(&zones, &[]),
        ],
    );
    rig.run(&network("us-east-1")).unwrap();
    assert_eq!(
        rig.aws.lines(),
        vec![
            "ec2 describe-availability-zones",
            "cloudformation describe-stacks",
            "cloudformation deploy",
            "cloudformation describe-stacks"
        ]
    );
    assert!(
        rig.aws.seen()[2].template.as_deref() == Some(TEMPLATE),
        "Another template is deployed"
    );
    assert!(
        agentspace_state::read_regions(&rig.home())
            .unwrap()
            .network("us-east-1")
            .is_some()
    );
}

/// A successful run's calls, with the deploy's `--template-file` value, whose folder is new each
/// run, written `<file>`.
fn calls_of_a_run(rig: &Rig) -> Vec<(String, String, Vec<String>)> {
    rig.aws
        .seen()
        .into_iter()
        .map(|s| {
            let mut args = s.args.clone();
            if let Some(i) = args.iter().position(|a| a == "--template-file") {
                args[i + 1] = "<file>".to_string();
            }
            (s.region, s.line, args)
        })
        .collect()
}

/// A run whose existence check answers `status` and whose deploy and read succeed.
fn run_with_status(name: &str, status: Result<Value, AwsError>) -> Rig {
    let zones = ["us-east-1a", "us-east-1b"];
    let rig = Rig::new(
        name,
        false,
        vec![
            zones_answer(&zones),
            status,
            Ok(Value::Null),
            outputs_answer(&zones, &[]),
        ],
    );
    rig.run(&network("us-east-1")).unwrap();
    rig
}

#[test]
fn existence_check_review_in_progress_is_created_with_the_create_call() {
    let missing = run_with_status("network-existence-missing-ref", no_stack());
    let review = run_with_status("network-existence-review", stack_in("REVIEW_IN_PROGRESS"));
    assert_eq!(calls_of_a_run(&review), calls_of_a_run(&missing));
    assert_eq!(review.aws.seen()[2].line, "cloudformation deploy");
    assert!(
        review.aws.seen()[2].template.as_deref() == Some(TEMPLATE),
        "Another template is deployed"
    );
    assert!(
        agentspace_state::read_regions(&review.home())
            .unwrap()
            .network("us-east-1")
            .is_some()
    );
    assert_eq!(
        NETWORK.decide("REVIEW_IN_PROGRESS", "us-east-1"),
        Ok(Existence::Create)
    );
}

#[test]
fn existence_check_each_status_an_update_starts_from_deploys_an_update() {
    let missing = run_with_status("network-existence-missing-ref2", no_stack());
    for status in [
        "CREATE_COMPLETE",
        "UPDATE_COMPLETE",
        "UPDATE_ROLLBACK_COMPLETE",
        "IMPORT_COMPLETE",
        "IMPORT_ROLLBACK_COMPLETE",
    ] {
        assert_eq!(
            NETWORK.decide(status, "us-east-1"),
            Ok(Existence::Update),
            "{status}"
        );
        let rig = run_with_status(
            &format!("network-existence-{}", status.to_lowercase()),
            stack_in(status),
        );
        assert_eq!(calls_of_a_run(&rig), calls_of_a_run(&missing), "{status}");
        assert!(
            agentspace_state::read_regions(&rig.home())
                .unwrap()
                .network("us-east-1")
                .is_some(),
            "{status}"
        );
    }
}

#[test]
fn existence_check_every_other_in_progress_status_tries_later() {
    for status in [
        "CREATE_IN_PROGRESS",
        "UPDATE_IN_PROGRESS",
        "UPDATE_ROLLBACK_IN_PROGRESS",
        "DELETE_IN_PROGRESS",
        "IMPORT_IN_PROGRESS",
    ] {
        assert_eq!(
            NETWORK.decide(status, "us-east-1").unwrap_err().message,
            format!(
                "agentspace: Stack 'agentspace-network' is {status}; try again once that operation has finished."
            )
        );
    }
}

#[test]
fn existence_check_another_status_fails_naming_it_and_never_delete_stack() {
    for status in ["UPDATE_ROLLBACK_FAILED", "DELETE_FAILED"] {
        let name = format!("network-existence-{}", status.to_lowercase());
        let rig = Rig::new(
            &name,
            false,
            vec![zones_answer(&["us-east-1a"]), stack_in(status)],
        );
        rig.write(&Regions {
            current: "us-east-2".to_string(),
            networks: vec![listed("us-east-2", 3)],
        });
        let before = rig.file().unwrap();
        let failure = rig.run(&network("us-east-1")).unwrap_err();
        assert_eq!(
            failure.message,
            format!(
                "agentspace: The network stack in us-east-1 is {status}; network changes nothing. Bring it to Terry."
            )
        );
        assert!(!failure.message.contains("delete-stack"), "{status}");
        assert_eq!(
            rig.aws.lines(),
            vec![
                "ec2 describe-availability-zones",
                "cloudformation describe-stacks"
            ],
            "No deploy: {status}"
        );
        assert_eq!(rig.file().unwrap(), before, "{status}");
        assert!(
            !rig.home().join(".agentspace").join("operator").exists(),
            "No folder made: {status}"
        );
        assert!(rig.say.lines().is_empty(), "No progress line: {status}");
    }
    // With no file, nothing is written either.
    let rig = Rig::new(
        "network-existence-delete-failed-no-file",
        false,
        vec![zones_answer(&["us-east-1a"]), stack_in("DELETE_FAILED")],
    );
    rig.run(&network("us-east-1")).unwrap_err();
    assert!(rig.file().is_none());
    assert!(!rig.home().join(".agentspace").join("operator").exists());
    // Every status not named above takes the same path, its control characters written `?`.
    for (status, shown) in [
        ("DELETE_COMPLETE", "DELETE_COMPLETE"),
        ("ROLLBACK_FAILED", "ROLLBACK_FAILED"),
        ("SOMETHING_NEW", "SOMETHING_NEW"),
        ("BAD\nSTATUS\u{1b}", "BAD?STATUS?"),
    ] {
        let message = NETWORK.decide(status, "us-east-1").unwrap_err().message;
        assert_eq!(
            message,
            format!(
                "agentspace: The network stack in us-east-1 is {shown}; network changes nothing. Bring it to Terry."
            )
        );
        assert!(!message.contains("delete-stack"));
    }
}

#[test]
fn existence_check_an_answer_with_no_status_is_unexpected() {
    let rig = Rig::new(
        "network-existence-no-status",
        false,
        vec![zones_answer(&["us-east-1a"]), Ok(json!({"Stacks": []}))],
    );
    let failure = rig.run(&network("us-east-1")).unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: Unexpected answer from cloudformation describe-stacks: no Stacks[0].StackStatus."
    );
    assert_eq!(rig.aws.lines().len(), 2, "No deploy");
}

// ---- writers keep each other's members (the architect's ruling A, 2026-12-18) ----

#[test]
fn network_keeps_a_current_region_and_a_network_written_during_its_deploy() {
    let zones = ["us-east-1a", "us-east-1b"];
    let rig = Rig::new(
        "network-meanwhile",
        false,
        vec![
            zones_answer(&zones),
            no_stack(),
            Ok(Value::Null),
            outputs_answer(&zones, &[]),
        ],
    );
    rig.write(&Regions {
        current: "us-east-2".to_string(),
        networks: vec![listed("us-east-2", 3)],
    });
    // While the deploy runs, another command rewrites the file: another current region, and
    // another region's network in place of us-east-2's.
    let meanwhile = Regions {
        current: "eu-west-3".to_string(),
        networks: vec![listed("eu-west-3", 2)],
    };
    let home = rig.home();
    let written = meanwhile.clone();
    *rig.aws.on_deploy.borrow_mut() = Some(Box::new(move || {
        agentspace_state::write_regions(&home, &written).unwrap();
    }));
    rig.run(&network("us-east-1")).unwrap();

    let read = agentspace_state::read_regions(&rig.home()).unwrap();
    assert_eq!(
        read.current, "eu-west-3",
        "The current region written meanwhile"
    );
    assert_eq!(read.network("eu-west-3"), Some(&listed("eu-west-3", 2)));
    assert_eq!(
        read.network("us-east-2"),
        None,
        "The file as it was meanwhile"
    );
    let made = read.network("us-east-1").unwrap();
    assert_eq!(made.vpc, VPC);
    assert_eq!(made.subnets.len(), 2);
    assert_eq!(read.networks.len(), 2);
}

#[test]
fn every_slot_above_the_zones_found_is_passed_empty() {
    // An update keeps each parameter not overridden at its previous value, so a slot the zones
    // found do not fill is passed empty, one argument each, on a create and an update alike.
    let zones = ["us-east-1a", "us-east-1b"];
    let rig = run_with_status("network-empty-slots", stack_in("UPDATE_COMPLETE"));
    let deploy = &rig.aws.seen()[2];
    let at = deploy
        .args
        .iter()
        .position(|a| a == "--parameter-overrides")
        .unwrap();
    assert_eq!(
        deploy.args[at + 1..].to_vec(),
        vec![
            format!("Zone1={}", zones[0]),
            format!("Zone2={}", zones[1]),
            "Zone3=".to_string(),
            "Zone4=".to_string(),
            "Zone5=".to_string(),
            "Zone6=".to_string(),
        ]
    );
}

#[test]
fn a_network_listed_by_the_time_of_the_record_is_deployed_and_not_recorded() {
    let zones = ["us-east-1a", "us-east-1b"];
    let rig = Rig::new(
        "network-listed-meanwhile",
        false,
        vec![
            zones_answer(&zones),
            no_stack(),
            Ok(Value::Null),
            outputs_answer(&zones, &[]),
        ],
    );
    // While the deploy runs, another command records a network for the same region.
    let meanwhile = Regions {
        current: "us-east-2".to_string(),
        networks: vec![listed("us-east-1", 2)],
    };
    let home = rig.home();
    let written = meanwhile.clone();
    *rig.aws.on_deploy.borrow_mut() = Some(Box::new(move || {
        agentspace_state::write_regions(&home, &written).unwrap();
    }));
    let failure = rig.run(&network("us-east-1")).unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: The network stack in us-east-1 was deployed, but nothing was recorded: regions.json lists a network for us-east-1 now."
    );
    assert_eq!(rig.aws.lines().len(), 4);
    assert_eq!(
        agentspace_state::read_regions(&rig.home()).unwrap(),
        meanwhile,
        "The file as the other command left it"
    );
    assert_eq!(first_line_with_an_id(&[failure.message]), None);
}

// ---- slots are stable for the stack's life (the architect's ruling, 2026-12-18) ----

/// The deploy's `--parameter-overrides` values of a run.
fn overrides_of(rig: &Rig) -> Vec<String> {
    let deploy = rig
        .aws
        .seen()
        .into_iter()
        .find(|s| s.line == "cloudformation deploy")
        .unwrap();
    let at = deploy
        .args
        .iter()
        .position(|a| a == "--parameter-overrides")
        .unwrap();
    deploy.args[at + 1..].to_vec()
}

/// An update's run: the stack's slots hold `held`, the region offers `offered`, and the outputs
/// name `slots`, the zones in slot order the deploy is expected to pass.
fn update_run(name: &str, held: &[&str], offered: &[&str], slots: &[&str]) -> Rig {
    let rig = Rig::new(
        name,
        false,
        vec![
            zones_answer(offered),
            stack_with("UPDATE_COMPLETE", held),
            Ok(Value::Null),
            outputs_answer(slots, &[]),
        ],
    );
    rig.run(&network("us-east-1")).unwrap();
    rig
}

fn overrides(slots: &[&str]) -> Vec<String> {
    (0..MAX_ZONES)
        .map(|i| format!("Zone{}={}", i + 1, slots.get(i).copied().unwrap_or("")))
        .collect()
}

#[test]
fn a_stable_update_passes_each_zone_in_the_slot_it_had() {
    let zones = ["us-east-1a", "us-east-1b", "us-east-1c"];
    let rig = update_run("network-slots-stable", &zones, &zones, &zones);
    assert_eq!(overrides_of(&rig), overrides(&zones));
    assert_eq!(
        rig.say.lines(),
        vec![
            "Making agentspace's network in us-east-1, in 3 zones: us-east-1a, us-east-1b, us-east-1c."
                .to_string(),
            "Recorded the network of us-east-1: 3 zones, us-east-1a, us-east-1b, us-east-1c."
                .to_string(),
        ]
    );
}

#[test]
fn a_new_zone_takes_the_lowest_empty_slot_and_the_others_keep_theirs() {
    // us-east-1c sorts before us-east-1d, and still goes in slot 4: us-east-1d keeps slot 3.
    let held = ["us-east-1a", "us-east-1b", "us-east-1d"];
    let offered = ["us-east-1a", "us-east-1b", "us-east-1c", "us-east-1d"];
    let slots = ["us-east-1a", "us-east-1b", "us-east-1d", "us-east-1c"];
    let rig = update_run("network-slots-new", &held, &offered, &slots);
    assert_eq!(overrides_of(&rig), overrides(&slots));
    let read = agentspace_state::read_regions(&rig.home()).unwrap();
    let made = read.network("us-east-1").unwrap();
    let c = made
        .subnets
        .iter()
        .find(|s| s.zone == "us-east-1c")
        .unwrap();
    assert_eq!(c.subnet, subnet_id(4), "us-east-1c's subnet is Subnet4");
    let d = made
        .subnets
        .iter()
        .find(|s| s.zone == "us-east-1d")
        .unwrap();
    assert_eq!(d.subnet, subnet_id(3), "us-east-1d's subnet is Subnet3");
    // A new zone also fills a gap below a held one.
    let held = ["us-east-1a", "", "us-east-1c"];
    let offered = ["us-east-1a", "us-east-1b", "us-east-1c"];
    let slots = ["us-east-1a", "us-east-1b", "us-east-1c"];
    let rig = update_run("network-slots-gap", &held, &offered, &slots);
    assert_eq!(overrides_of(&rig), overrides(&slots));
}

#[test]
fn a_zone_no_longer_offered_keeps_its_slot_and_is_passed_and_recorded() {
    let held = ["us-east-1a", "us-east-1b", "us-east-1c"];
    let offered = ["us-east-1a", "us-east-1c"];
    let rig = update_run("network-slots-gone", &held, &offered, &held);
    assert_eq!(overrides_of(&rig), overrides(&held));
    let read = agentspace_state::read_regions(&rig.home()).unwrap();
    let zones: Vec<&str> = read
        .network("us-east-1")
        .unwrap()
        .subnets
        .iter()
        .map(|s| s.zone.as_str())
        .collect();
    assert_eq!(zones, held);
}

#[test]
fn a_new_zone_with_every_slot_taken_fails_naming_it_before_the_deploy() {
    let six = [
        "us-east-1a",
        "us-east-1b",
        "us-east-1c",
        "us-east-1d",
        "us-east-1e",
        "us-east-1f",
    ];
    let mut offered = six.to_vec();
    offered.push("us-east-1g");
    let rig = Rig::new(
        "network-slots-full",
        false,
        vec![zones_answer(&offered), stack_with("UPDATE_COMPLETE", &six)],
    );
    let failure = rig.run(&network("us-east-1")).unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: The network stack in us-east-1 has no empty zone slot for us-east-1g, a zone us-east-1 now offers; network changes nothing. Bring it to Terry."
    );
    assert_eq!(
        rig.aws.lines(),
        vec![
            "ec2 describe-availability-zones",
            "cloudformation describe-stacks"
        ],
        "No deploy"
    );
    assert!(rig.file().is_none());
    assert!(!rig.home().join(".agentspace").join("operator").exists());
    assert!(rig.say.lines().is_empty());
    // Seven offered with a slot empty: the first new zone takes it, and the next fails.
    let rig = Rig::new(
        "network-slots-full-later",
        false,
        vec![
            zones_answer(&offered),
            stack_with("UPDATE_COMPLETE", &six[..5]),
        ],
    );
    let failure = rig.run(&network("us-east-1")).unwrap_err();
    assert_eq!(
        failure.message,
        "agentspace: The network stack in us-east-1 has no empty zone slot for us-east-1g, a zone us-east-1 now offers; network changes nothing. Bring it to Terry."
    );
    assert_eq!(rig.aws.lines().len(), 2, "No deploy");
}

#[test]
fn a_parameters_answer_not_of_its_shape_is_unexpected_by_count_and_nothing_is_deployed() {
    let good = stack_with("UPDATE_COMPLETE", &["us-east-1a"]).unwrap();
    let with = |change: &dyn Fn(&mut Vec<Value>)| {
        let mut answer = good.clone();
        change(answer["Stacks"][0]["Parameters"].as_array_mut().unwrap());
        answer
    };
    let mut no_parameters = good.clone();
    no_parameters["Stacks"][0]
        .as_object_mut()
        .unwrap()
        .remove("Parameters");
    let mut not_a_list = good.clone();
    not_a_list["Stacks"][0]["Parameters"] = json!({"Zone1": "us-east-1a"});
    let no_list = "agentspace: Unexpected answer from cloudformation describe-stacks: no Stacks[0].Parameters.";
    let counted = |k: usize, n: usize| {
        format!(
            "agentspace: Unexpected answer from cloudformation describe-stacks: {k} of the {n} parameters of agentspace-network are not of their form."
        )
    };
    let cases: Vec<(&str, Value, String)> = vec![
        ("network-params-none", no_parameters, no_list.to_string()),
        ("network-params-object", not_a_list, no_list.to_string()),
        (
            "network-params-not-an-object",
            with(&|p| p.push(json!("Zone1=us-east-1a"))),
            counted(1, 8),
        ),
        (
            "network-params-no-key",
            with(&|p| p[2] = json!({"ParameterValue": "us-east-1b"})),
            counted(1, 7),
        ),
        (
            "network-params-number",
            with(&|p| p[2]["ParameterValue"] = json!(2)),
            counted(1, 7),
        ),
        (
            "network-params-other-region",
            with(&|p| p[2]["ParameterValue"] = json!("us-west-2b")),
            counted(1, 7),
        ),
        (
            "network-params-slot-twice",
            with(&|p| p.push(json!({"ParameterKey": "Zone1", "ParameterValue": ""}))),
            counted(1, 8),
        ),
        (
            "network-params-zone-twice",
            with(&|p| {
                p[2]["ParameterValue"] = json!("us-east-1a");
                p[3]["ParameterValue"] = json!("us-east-1a");
            }),
            counted(2, 7),
        ),
    ];
    for (name, answer, message) in cases {
        let rig = Rig::new(name, false, vec![zones_answer(&["us-east-1a"]), Ok(answer)]);
        let failure = rig.run(&network("us-east-1")).unwrap_err();
        assert_eq!(failure.message, message, "{name}");
        assert!(!failure.message.contains("us-west-2b"), "{name}");
        assert_eq!(rig.aws.lines().len(), 2, "No deploy: {name}");
        assert!(rig.file().is_none(), "{name}");
        assert!(
            !rig.home().join(".agentspace").join("operator").exists(),
            "No folder made: {name}"
        );
    }
    // An absent value is an empty slot, and the value of a key other than the six is not read
    // past its shape.
    let mut absent = good.clone();
    let parameters = absent["Stacks"][0]["Parameters"].as_array_mut().unwrap();
    parameters[1]
        .as_object_mut()
        .unwrap()
        .remove("ParameterValue");
    parameters.push(json!({"ParameterKey": "Zone7", "ParameterValue": "us-east-1g"}));
    let rig = Rig::new(
        "network-params-absent",
        false,
        vec![
            zones_answer(&["us-east-1a"]),
            Ok(absent),
            Ok(Value::Null),
            outputs_answer(&["us-east-1a"], &[]),
        ],
    );
    rig.run(&network("us-east-1")).unwrap();
    assert_eq!(overrides_of(&rig), overrides(&["us-east-1a"]));
}

#[test]
fn the_carried_template_is_the_repositorys_and_names_six_slots() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../infra/agentspace-network.yaml");
    assert_eq!(std::fs::read(path).unwrap(), TEMPLATE);
    let text = std::str::from_utf8(TEMPLATE).unwrap();
    for n in 1..=MAX_ZONES {
        for name in [
            format!("  Zone{n}:\n"),
            format!("  HasZone{n}: "),
            format!("  Subnet{n}:\n"),
            format!("  SubnetRouteTableAssociation{n}:\n"),
            format!("AvailabilityZone: !Ref Zone{n}\n"),
            format!(
                "CidrBlock: !Select [{}, !Cidr [!GetAtt VPC.CidrBlock, 6, 12]]",
                n - 1
            ),
        ] {
            assert!(text.contains(&name), "{name:?}");
        }
    }
    assert!(!text.contains("Zone7"));
    for needed in [
        "AWSTemplateFormatVersion",
        "Type: AWS::EC2::VPC\n",
        "Type: AWS::EC2::InternetGateway\n",
        "Type: AWS::EC2::VPCGatewayAttachment\n",
        "DestinationCidrBlock: 0.0.0.0/0\n",
        "DependsOn: GatewayAttachment\n",
        "MapPublicIpOnLaunch: true\n",
        "  VpcId:\n",
    ] {
        assert!(text.contains(needed), "{needed:?}");
    }
    // No ID of any account, VPC or subnet is in it.
    for shape in ["vpc-", "subnet-", "ami-", "igw-"] {
        assert!(!text.contains(shape), "{shape}");
    }
}

#[test]
fn the_sweep_removes_only_old_command_folders() {
    let home = TempHome::new("network-sweep");
    let operator = home.path().join("operator");
    std::fs::create_dir_all(&operator).unwrap();
    let old = operator.join("0123456789abcdef0123456789abcdef");
    let other = operator.join("not-a-command-folder");
    std::fs::create_dir(&old).unwrap();
    std::fs::create_dir(&other).unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(25 * 60 * 60);
    super::sweep(&operator, later);
    // A system that gives no creation time leaves every folder, as the rule says.
    if std::fs::metadata(&other).unwrap().created().is_ok() {
        assert!(!old.exists());
    }
    assert!(other.exists());
    super::sweep(&operator, std::time::SystemTime::now());
    assert!(other.exists());
}

/// Through the program: `region` makes no AWS call, so a seam that names a program that cannot be
/// run changes nothing; `network`'s first call fails with the seam's message, and `-Region` names
/// a region in the form alone.
#[test]
fn through_the_program_region_makes_no_call_and_network_reaches_the_seam() {
    use std::collections::HashMap;
    use std::ffi::OsString;
    use std::io::Write;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct Capture(Arc<Mutex<Vec<u8>>>);
    impl Write for Capture {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let home = TempHome::new("network-program");
    let userprofile = home.path().join("home");
    std::fs::create_dir_all(&userprofile).unwrap();
    let missing = home.path().join("no-such-program");
    let root = home.path().join("root");
    let pairs: HashMap<&str, OsString> = [
        ("USERPROFILE", userprofile.clone().into_os_string()),
        ("SystemRoot", root.into_os_string()),
        ("AGENTSPACE_AWS_CMD", missing.clone().into_os_string()),
        ("AGENTSPACE_SSH_CMD", missing.clone().into_os_string()),
        ("AGENTSPACE_SCP_CMD", missing.clone().into_os_string()),
    ]
    .into_iter()
    .collect();
    let lookup = move |name: &str| pairs.get(name).cloned();
    let go = |line: &[&str]| {
        let args: Vec<String> = line.iter().map(|s| s.to_string()).collect();
        let mut out = Vec::new();
        let err = Capture::default();
        let code = crate::run(&args, &lookup, &mut out, Box::new(err.clone()));
        let err = String::from_utf8(err.0.lock().unwrap().clone()).unwrap();
        (code, String::from_utf8(out).unwrap(), err)
    };

    let (code, out, err) = go(&["region", "-Set", "us-east-1"]);
    assert_eq!((code, out.as_str()), (0, ""));
    assert_eq!(
        err,
        "The current region is now us-east-1.\nus-east-1 has no network listed; network -Region us-east-1 makes one.\n"
    );
    let (code, out, err) = go(&["REGION", "-quiet"]);
    assert_eq!((code, out.as_str()), (0, ""));
    assert_eq!(
        err,
        "Current region: us-east-1\nNo region has a network listed.\n"
    );

    let (code, out, err) = go(&["network", "-Region", "us-east-1"]);
    assert_eq!((code, out.as_str()), (1, ""));
    assert_eq!(
        err,
        format!(
            "agentspace: AGENTSPACE_AWS_CMD names {}, which cannot be run.\n",
            missing.display()
        )
    );
    assert!(
        !userprofile.join(".agentspace").join("operator").exists() || {
            std::fs::read_dir(userprofile.join(".agentspace").join("operator"))
                .unwrap()
                .count()
                == 0
        }
    );
}
