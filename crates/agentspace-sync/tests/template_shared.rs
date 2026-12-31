//! What a host's stack is given of `infra/agentspace-shared.yaml` (docs/operator.md, What a new host
//! shares, and The stack; D244 B1; E1.19-T01-S01, #0646), by reading both templates as CloudFormation
//! decides their conditions.
//!
//! RFC 2119 keywords, and the capitals are load-bearing. No CloudFormation, no AWS and no program is
//! run.
//!
//! - **A shared role MUST have the rights of a host's own role of its system, no more and no fewer**, and
//!   the shared group the way out of a host's own, with no way in.
//! - **With both parameters empty the template MUST give what it gave before**, at `a9905ce3`, whose
//!   template is `fixtures/template-a9905ce3.yaml`: an update replaces and restarts nothing.
//! - **With both given it MUST make the machine and its alarm alone**, and nothing else of the machine
//!   MAY depend on either, but that its metadata then shows its tags, which `agentspace-ask` reads its
//!   project from.
//! - **AWS refuses a tag key with other characters on such a machine**, so every key that agentspace sets
//!   on one MUST be of the narrower form.

mod template_support;
#[path = "template_support/yaml.rs"]
mod yaml;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde_json::{Value, json};
use template_support::*;
use yaml::{parse, resources};

const PROFILE: &str = "agentspace-shared-LinuxInstanceProfile-0Aa1Bb2Cc3Dd";
const GROUP: &str = "sg-0123456789abcdef0";

fn read(path: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    normalized(&fs::read_to_string(path).expect("The file is in the repository"))
}

fn shared() -> String {
    read("../../infra/agentspace-shared.yaml")
}

fn before() -> String {
    read("tests/fixtures/template-a9905ce3.yaml")
}

/// `HostOs`, and the CA's key or none: every way a host's own conditions can go.
fn hosts() -> Vec<Vec<(&'static str, &'static str)>> {
    let mut all = Vec::new();
    for system in ["linux", "windows"] {
        for ca in ["", "ssh-ed25519 AAAAcakey"] {
            all.push(vec![("HostOs", system), ("CaPublicKey", ca)]);
        }
    }
    all
}

/// The names of the members of `now` and `was` that are not the same, never their values.
fn apart(now: &Value, was: &Value) -> Vec<String> {
    let (now, was) = (now.as_object().unwrap(), was.as_object().unwrap());
    let mut names: Vec<String> = now.keys().chain(was.keys()).cloned().collect();
    names.sort_unstable();
    names.dedup();
    names.retain(|name| now.get(name) != was.get(name));
    names
}

/// What is not as it was with both parameters empty.
fn changed(now: &str, was: &str) -> Vec<String> {
    let mut found = Vec::new();
    for host in hosts() {
        let (now, was) = (resources(now, &host), resources(was, &host));
        if now.keys().ne(was.keys()) {
            found.push("Other resources".to_string());
        }
        for (name, resource) in &now {
            let Some(old) = was.get(name) else { continue };
            for member in apart(resource, old) {
                if member != "Properties" {
                    found.push(format!("{name}: {member}"));
                    continue;
                }
                for property in apart(&resource["Properties"], &old["Properties"]) {
                    found.push(format!("{name}: {property}"));
                }
            }
        }
    }
    found.sort_unstable();
    found.dedup();
    found
}

#[test]
fn with_both_empty_every_resource_is_as_it_was() {
    let was = resources(&before(), &hosts()[1]);
    assert_eq!(
        was.keys().collect::<Vec<_>>(),
        [
            "IdleAlarm",
            "Instance",
            "InstanceProfile",
            "Role",
            "SecurityGroup"
        ],
        "The reader finds the resources of before"
    );
    let boot = was["Instance"]["Properties"]["UserData"]["Fn::Base64"]["!Sub"]
        .as_str()
        .expect("The user data is decided to one text");
    assert!(boot.starts_with("#cloud-config\n") && boot.contains("50-agentspace-ca.conf"));
    assert_eq!(changed(&template(), &before()), Vec::<String>::new());
}

#[test]
fn each_change_of_a_resource_is_found() {
    let now = template();
    for (what, from, to, wanted) in [
        (
            "A user data line",
            "                  package_update: true\n",
            "                  package_update: false\n",
            &["Instance: UserData"][..],
        ),
        (
            "The Windows user data",
            "              $ErrorActionPreference = 'Stop'\n",
            "              $ErrorActionPreference  = 'Stop'\n",
            &["Instance: UserData"],
        ),
        (
            "A right of the role",
            "Action: sns:Publish",
            "Action: sns:*",
            &["Role: Policies"],
        ),
        (
            "The group's condition",
            "  HasOwnSecurityGroup: !Equals [!Ref SharedSecurityGroup, \"\"]",
            "  HasOwnSecurityGroup: !Not [!Equals [!Ref SharedSecurityGroup, \"\"]]",
            &["Instance: SecurityGroupIds", "Other resources"],
        ),
        (
            "The branches of the profile",
            "[HasOwnProfile, !Ref InstanceProfile, !Ref SharedInstanceProfile]",
            "[HasOwnProfile, !Ref SharedInstanceProfile, !Ref InstanceProfile]",
            &["Instance: IamInstanceProfile"],
        ),
        (
            "Tags in the metadata of a host with its own profile",
            "!If [HasOwnProfile, !Ref AWS::NoValue, enabled]",
            "enabled",
            &["Instance: MetadataOptions"],
        ),
        (
            "A dependency",
            "  IdleAlarm:\n    Type:",
            "  IdleAlarm:\n    DependsOn: Role\n    Type:",
            &["IdleAlarm: DependsOn"],
        ),
    ] {
        let planted = now.replace(from, to);
        assert!(planted != now, "{what}: the plant changes nothing");
        assert_eq!(changed(&planted, &before()), wanted, "{what}");
    }
}

/// What is not as it MUST be with both parameters given, each host against its own twin.
fn beside_what_is_shared(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for host in hosts() {
        let mut given = host.clone();
        given.extend([
            ("SharedInstanceProfile", PROFILE),
            ("SharedSecurityGroup", GROUP),
        ]);
        let own = resources(text, &host);
        let with = resources(text, &given);
        if with.keys().ne(["IdleAlarm", "Instance"].iter()) {
            found.push("Other resources".to_string());
        }
        let mut wanted: BTreeMap<String, Value> = own;
        wanted.retain(|name, _| ["IdleAlarm", "Instance"].contains(&name.as_str()));
        let machine = &mut wanted.get_mut("Instance").expect("The machine")["Properties"];
        machine["IamInstanceProfile"] = json!({"!Ref": "SharedInstanceProfile"});
        machine["SecurityGroupIds"] = json!([{"!Ref": "SharedSecurityGroup"}]);
        machine["MetadataOptions"]["InstanceMetadataTags"] = json!("enabled");
        for (name, resource) in &wanted {
            let now = with.get(name).unwrap_or(&Value::Null);
            if now["Properties"].is_object() {
                let differs = apart(&now["Properties"], &resource["Properties"]);
                found.extend(differs.iter().map(|property| format!("{name}: {property}")));
            }
        }
    }
    found.sort_unstable();
    found.dedup();
    found
}

#[test]
fn with_both_given_the_stack_makes_the_machine_and_its_alarm_alone() {
    let now = template();
    assert_eq!(beside_what_is_shared(&now), Vec::<String>::new());
    for (what, from, to, wanted) in [
        (
            "A role made all the same",
            "    Type: AWS::IAM::Role\n    Condition: HasOwnProfile\n",
            "    Type: AWS::IAM::Role\n",
            &["Other resources"][..],
        ),
        (
            "Another property that goes by the profile",
            "      InstanceInitiatedShutdownBehavior: stop\n",
            "      InstanceInitiatedShutdownBehavior: !If [HasOwnProfile, stop, terminate]\n",
            &["Instance: InstanceInitiatedShutdownBehavior"],
        ),
        (
            "No tags in the metadata of a host with the shared profile",
            "!If [HasOwnProfile, !Ref AWS::NoValue, enabled]",
            "!Ref AWS::NoValue",
            &["Instance: MetadataOptions"],
        ),
        (
            "A group of its own beside the shared one",
            "        - !If [HasOwnSecurityGroup, !Ref SecurityGroup, !Ref SharedSecurityGroup]\n",
            "        - !Ref SharedSecurityGroup\n        - !If [HasOwnSecurityGroup, !Ref SecurityGroup, !Ref SharedSecurityGroup]\n",
            &["Instance: SecurityGroupIds"],
        ),
    ] {
        let planted = now.replace(from, to);
        assert!(planted != now, "{what}: the plant changes nothing");
        assert_eq!(beside_what_is_shared(&planted), wanted, "{what}");
    }
}

/// Whether a tag of this key MAY be on a machine whose metadata shows its tags (AWS's EC2 user guide, "View
/// tags for your EC2 instances using instance metadata").
fn is_shown_in_metadata(key: &str) -> bool {
    !key.is_empty()
        && ![".", "..", "_index"].contains(&key)
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+-=.,_:@".contains(&b))
}

/// The keys agentspace sets on a machine: the template's as it is made, and the operator's and the lease
/// CLI's later, which both take from [`tag_args`](agentspace_driver_ec2::console_name::tag_args).
#[test]
fn every_tag_key_of_a_machine_can_be_shown_in_its_metadata() {
    let made = resources(&template(), &hosts()[0]);
    let mut keys: Vec<String> = made["Instance"]["Properties"]["Tags"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tag| tag["Key"].as_str().unwrap().to_string())
        .collect();
    let later = agentspace_driver_ec2::console_name::tag_args(
        "i-0123456789abcdef0",
        Some("agentspace - project: demo - Linux/arm64 - architect - #0646"),
    );
    keys.extend(
        later
            .iter()
            .filter_map(|arg| arg.strip_prefix("Key="))
            .map(|tag| tag.split_once(",Value=").unwrap().0.to_string()),
    );
    assert_eq!(keys, ["Name", "project", "Name", "agentspace"]);
    for key in keys {
        assert!(is_shown_in_metadata(&key), "{key}");
    }
    for key in ["", ".", "..", "_index", "a b", "a/b", "é"] {
        assert!(!is_shown_in_metadata(key), "{key:?}");
    }
}

/// Each new parameter is empty by default, which every stack of before v1.19 then takes, and takes the
/// forms that the operator passes.
#[test]
fn both_parameters_are_empty_by_default() {
    let read = parse(&template());
    for (name, pattern) in [
        (
            "SharedInstanceProfile",
            "^$|^agentspace-shared-[A-Za-z0-9-]{1,110}$",
        ),
        ("SharedSecurityGroup", "^$|^sg-[0-9a-f]{8,17}$"),
    ] {
        let parameter = &read["Parameters"][name];
        assert_eq!(parameter["Type"], "String", "{name}");
        assert_eq!(parameter["Default"], "", "{name}");
        assert_eq!(parameter["AllowedPattern"], pattern, "{name}");
    }
}

/// What the shared stack does not share as a host's own stack has it, against each system's host.
fn unlike_a_hosts_own(host: &str, shared: &str) -> Vec<String> {
    let made = resources(shared, &[]);
    let mut found = Vec::new();
    let names = [
        "LinuxInstanceProfile",
        "LinuxRole",
        "SecurityGroup",
        "WindowsInstanceProfile",
        "WindowsRole",
    ];
    if made.keys().ne(names.iter()) {
        found.push("Other resources".to_string());
    }
    for (system, title) in [("linux", "Linux"), ("windows", "Windows")] {
        let own = resources(host, &[("HostOs", system)]);
        let role = format!("{title}Role");
        let profile = format!("{title}InstanceProfile");
        for (name, its_own) in [
            (role.as_str(), "Role"),
            (&profile, "InstanceProfile"),
            ("SecurityGroup", "SecurityGroup"),
        ] {
            let members = apart(&made[name], &own[its_own]);
            found.extend(
                members
                    .iter()
                    .filter(|m| *m != "Properties")
                    .map(|m| format!("{name}: {m}")),
            );
        }
        // Every property but the tag, so that one nobody thought of is compared too.
        for property in apart(&made[&role]["Properties"], &own["Role"]["Properties"]) {
            if property != "Tags" {
                found.push(format!("{role}: {property}"));
            }
        }
        if made[&profile]["Properties"] != json!({"Roles": [{"!Ref": role}]}) {
            found.push(format!("{profile}: Properties"));
        }
        let group = apart(
            &made["SecurityGroup"]["Properties"],
            &own["SecurityGroup"]["Properties"],
        );
        found.extend(
            group
                .iter()
                .filter(|p| !["GroupDescription", "Tags"].contains(&p.as_str()))
                .map(|p| format!("SecurityGroup: {p}")),
        );
    }
    found.sort_unstable();
    found.dedup();
    found
}

#[test]
fn the_shared_roles_and_group_are_a_hosts_own() {
    assert_eq!(
        unlike_a_hosts_own(&template(), &shared()),
        Vec::<String>::new()
    );
    let made = resources(&shared(), &[]);
    let policies = |role: &str| -> Vec<String> {
        let list = made[role]["Properties"]["Policies"].as_array().unwrap();
        list.iter()
            .map(|p| p["PolicyName"].as_str().unwrap().to_string())
            .collect()
    };
    let linux = [
        "cloudwatch-agent-metrics",
        "systems-manager-agent",
        "agentspace-requests",
    ];
    assert_eq!(policies("LinuxRole"), linux);
    assert_eq!(
        policies("WindowsRole"),
        [&linux[..], &["dcv-license"]].concat()
    );
    let group = made["SecurityGroup"]["Properties"].as_object().unwrap();
    assert!(!group.contains_key("SecurityGroupIngress"), "No way in");
    assert_eq!(
        group["SecurityGroupEgress"],
        json!([{"IpProtocol": "-1", "CidrIp": "0.0.0.0/0"}])
    );
}

/// `from` in `text` once, at its `n`th place, as `to`.
fn nth(text: &str, from: &str, n: usize, to: &str) -> String {
    let (at, _) = text
        .match_indices(from)
        .nth(n)
        .unwrap_or_else(|| panic!("The plant's place {n} is not there"));
    format!("{}{to}{}", &text[..at], &text[at + from.len()..])
}

/// A right more or a right less in either file is found, in the one role that has it.
#[test]
fn a_shared_role_or_group_unlike_a_hosts_own_is_found() {
    const CONDITION: &str = "                Condition:\n                  StringEquals:\n                    cloudwatch:namespace: CWAgent\n";
    let (host, all) = (template(), shared());
    for (what, planted, wanted) in [
        (
            "A wider action",
            nth(&all, "Action: sns:Publish", 0, "Action: sns:*"),
            "LinuxRole: Policies",
        ),
        (
            "A wider resource",
            nth(&all, ".${AWS::Region}/*", 0, ".*/*"),
            "WindowsRole: Policies",
        ),
        (
            "A missing condition",
            nth(&all, CONDITION, 1, ""),
            "WindowsRole: Policies",
        ),
        (
            "A managed policy",
            nth(
                &all,
                "      Policies:\n",
                0,
                "      ManagedPolicyArns: [arn:aws:iam::aws:policy/AmazonSSMManagedInstanceCore]\n      Policies:\n",
            ),
            "LinuxRole: ManagedPolicyArns",
        ),
        (
            "A right less",
            nth(&all, "                  - ec2messages:SendReply\n", 1, ""),
            "WindowsRole: Policies",
        ),
        (
            "Another service that may take the role",
            nth(&all, "ec2.amazonaws.com", 0, "lambda.amazonaws.com"),
            "LinuxRole: AssumeRolePolicyDocument",
        ),
        (
            "A role that a delete of the stack leaves",
            nth(
                &all,
                "    Type: AWS::IAM::Role\n",
                0,
                "    Type: AWS::IAM::Role\n    DeletionPolicy: Retain\n",
            ),
            "LinuxRole: DeletionPolicy",
        ),
        (
            "The Linux role in the Windows profile",
            all.replace("[!Ref WindowsRole]", "[!Ref LinuxRole]"),
            "WindowsInstanceProfile: Properties",
        ),
        (
            "A way in",
            all.replace(
                "      SecurityGroupEgress:\n",
                "      SecurityGroupIngress:\n        - { IpProtocol: tcp, CidrIp: 0.0.0.0/0 }\n      SecurityGroupEgress:\n",
            ),
            "SecurityGroup: SecurityGroupIngress",
        ),
        (
            "A narrower way out",
            all.replace("CidrIp: 0.0.0.0/0", "CidrIp: 10.0.0.0/8"),
            "SecurityGroup: SecurityGroupEgress",
        ),
    ] {
        assert!(planted != all, "{what}: the plant changes nothing");
        assert_eq!(unlike_a_hosts_own(&host, &planted), [wanted], "{what}");
    }
    // The other way round: a right that a host's own role gets, and the shared ones do not.
    let more = nth(
        &host,
        "Action: sns:Publish",
        0,
        "Action: [sns:Publish, sqs:SendMessage]",
    );
    assert_eq!(
        unlike_a_hosts_own(&more, &all),
        ["LinuxRole: Policies", "WindowsRole: Policies"]
    );
}

/// The outputs are what `deploy` reads, each of its own resource.
#[test]
fn the_shared_stacks_outputs_are_its_own_resources() {
    let outputs = parse(&shared())["Outputs"].clone();
    let values: BTreeMap<&str, &Value> = outputs
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, output)| (name.as_str(), &output["Value"]))
        .collect();
    assert_eq!(
        json!(values),
        json!({
            "LinuxInstanceProfile": {"!Ref": "LinuxInstanceProfile"},
            "SecurityGroup": {"!GetAtt": "SecurityGroup.GroupId"},
            "VpcId": {"!Ref": "VpcId"},
            "WindowsInstanceProfile": {"!Ref": "WindowsInstanceProfile"},
        })
    );
}
