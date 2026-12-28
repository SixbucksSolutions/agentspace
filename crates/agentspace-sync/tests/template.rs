//! The stack's template, `infra/agentspace.yaml`, as v0.12 changes it: its parameters, the choice
//! of the Windows branch, and the two Linux branches (docs/operator.md, The stack; The template's
//! Windows first boot; D44, D94; E0.12-T03-S03, #0256, pin P15). The Windows branch's own parts are
//! `template_windows.rs`'s.
//!
//! RFC 2119 keywords, and the capitals are load-bearing. Every check is a text check of the
//! template as it is in the repository: no CloudFormation, no AWS and no program is run.
//!
//! - **`HostOs` defaults to what a stack made before it has, and `RootVolumeGiB` to 12 with its
//!   minimum still 8** (D132, D209 X19), and every other parameter, resource and property stays, so such a
//!   stack's change set stays empty (D44): an update passes no `RootVolumeGiB`, so a stack keeps its
//!   own value. The live change set is the change-set checker's, not a test's.
//! - **One change to that rule, D120's and not D44's** (D121, Q6): the role's one inline statement
//!   for the CloudWatch agent (E1.0-T00-S03, #0287). The first `deploy` of each stack after that
//!   install changes the role's `Policies` alone, modified in place with no replacement and nothing
//!   else; every later `deploy` is empty again. The statement MUST be exactly the one D120 gives.
//! - **Two more changes, D134's** (E1.1-T01-S01, #0283), each applied in place with no replacement:
//!   - **The role has no managed policy.** `ManagedPolicyArns` is gone, and a second inline policy,
//!     `systems-manager-agent`, holds three statements and eleven named actions, every `Resource`
//!     `"*"`: `ssm:UpdateInstanceInformation`, four `ssmmessages:` channel calls and six
//!     `ec2messages:` calls, with no wildcard `Action` and no `ssm:Get*`. D120's policy stays byte
//!     for byte. `role_holds_the_four_inline_policies_and_no_managed_policy` holds it so.
//!   - **The instance requires IMDSv2.** Its `MetadataOptions` hold `HttpEndpoint: enabled`,
//!     `HttpTokens: required` and `HttpPutResponseHopLimit: 1`, and from v1.19 no other member but
//!     `InstanceMetadataTags`, which a host given the shared profile alone has, which
//!     `instance_metadata_options_require_imdsv2_with_a_hop_limit_of_1` holds so.
//! - **One more change, D197's K3** (E1.14-T01-S05, #0526), in place with no replacement: a third
//!   inline policy, `agentspace-requests`, one statement that allows `sns:Publish` on the one topic
//!   `agentspace-requests.fifo` in us-east-2, whatever region the host is in, and nothing on the
//!   queue. The topic is FIFO from E1.14-T02-S05 (D204, F1; #0538), so its name ends in `.fifo`.
//!   - **`InstanceProfile` MUST keep its logical ID and MUST NOT be given a name**, and the role MUST
//!     NOT have a `RoleName`: `agentspace-ask` reads the project and the host's name from the
//!     instance profile's generated name.
//!   - **The instance and the role's other properties are line for line what they were** at
//!     `e1ea4190`, the template before the story, whose copy is `fixtures/template-e1ea4190.yaml`, so
//!     the update replaces nothing. `template_requests.rs` holds the topic's and queue's own stack.
//! - **One more change, for a Windows host's role alone** (E1.15-T01-S06, #0549), in place with no
//!   replacement: a fourth inline policy, `dcv-license`, one statement that allows `s3:GetObject` on
//!   the objects of AWS's bucket of Amazon DCV's licenses in the host's own region. The condition
//!   `IsWindows` chooses it, and `AWS::NoValue` stands in its place on a Linux host, so a Linux
//!   stack's change set stays empty.
//! - **One more change, for a new host alone** (D244 B1; E1.19-T01-S01, #0646): `SharedInstanceProfile`
//!   and `SharedSecurityGroup`, each empty by default. The conditions `HasOwnProfile` and
//!   `HasOwnSecurityGroup` then make the role, the profile and the group as before, and the machine's
//!   `IamInstanceProfile` and `SecurityGroupIds` are chosen by them. `template_shared.rs` holds what each
//!   stack gets, so the checks here read the machine [`with_neither_shared`].
//! - **The Windows `UserData` branch is chosen by `HostOs`.**
//! - **The two Linux branches are byte for byte what they were** at `5d88698`, the commit that
//!   started v0.12-T03, whose template is `fixtures/template-5d88698.yaml`.
//!
//! The extractor is proven on the fixture first, since a search that finds nothing reads the same
//! as a clean template.

mod template_support;

use std::fs;
use std::path::PathBuf;

use template_support::*;

#[test]
fn the_extractor_finds_the_baselines_two_linux_branches_and_no_windows_one() {
    let base = baseline();
    let all = blocks(&base);
    assert_eq!(all.len(), 2, "The baseline's UserData has two branches");
    assert!(all.iter().all(|b| !is_windows(b)));
    assert!(all[0].content.starts_with("#cloud-config\n"));
    assert!(
        all[0].content.contains("/etc/ssh/agentspace_ca.pub")
            && all[0].content.contains("PermitRootLogin no"),
        "The first branch is the one that installs the CA"
    );
    assert!(
        !all[1].content.contains("agentspace_ca.pub")
            && all[1].content.ends_with("- ${SshPublicKey}"),
        "The second branch is the one with no CA"
    );
}

/// `HostOs` defaults to `linux` and allows `linux` and `windows` (D94; pin P15).
#[test]
fn host_os_defaults_to_linux() {
    let t = template();
    let host_os = parameter(&t, "HostOs");
    assert_eq!(member(&host_os, "Type").as_deref(), Some("String"));
    assert_eq!(
        member(&host_os, "Default").as_deref(),
        Some("linux"),
        "HostOs MUST default to linux"
    );
    let allowed = host_os.join("\n");
    assert!(
        allowed.contains("AllowedValues")
            && allowed.contains("linux")
            && allowed.contains("windows"),
        "HostOs MUST allow linux and windows"
    );
}

/// A new Linux host's root is 12 GiB (D209 X19, in place of D132's 20): the default a stack takes
/// when its create passes no `RootVolumeGiB`, as every `linux/arm64` and `linux/amd64` create does.
/// (plant ds01-default-8)
#[test]
fn root_volume_defaults_to_12() {
    let root = parameter(&template(), "RootVolumeGiB");
    assert_eq!(
        member(&root, "Default").as_deref(),
        Some("12"),
        "RootVolumeGiB MUST default to 12 (D209 X19)"
    );
}

/// `RootVolumeGiB`'s minimum stays 8, the AMI's own (D132, pin P1): an update passes no value, so
/// every grown host's stack keeps the 8 it was made with, and a minimum above it would refuse
/// that stack's update. (plant ds02-min-12)
#[test]
fn root_volume_keeps_its_minimum_of_8() {
    let root = parameter(&template(), "RootVolumeGiB");
    assert_eq!(
        member(&root, "MinValue").as_deref(),
        Some("8"),
        "RootVolumeGiB's MinValue MUST stay 8 (D132)"
    );
}

#[test]
fn every_other_parameters_type_and_default_is_what_it_was() {
    let (t, b) = (template(), baseline());
    for name in [
        "InstanceType",
        "SubnetId",
        "VpcId",
        "SshPublicKey",
        "HostName",
        "CaPublicKey",
    ] {
        let now = parameter(&t, name);
        let before = parameter(&b, name);
        // HostName has had no default since D128 (R7): a deploy that creates a stack passes the
        // stack's own name, and a stack keeps its names, so an update changes nothing.
        let keys: &[&str] = if name == "HostName" {
            &["Type", "AllowedPattern"]
        } else {
            &["Type", "Default", "AllowedPattern"]
        };
        for key in keys {
            assert_eq!(
                member(&now, key),
                member(&before, key),
                "Parameter {name}'s {key} MUST be what it was: an older stack's change set stays empty"
            );
        }
    }
}

/// R7 (D128): `HostName` has no default, so a create that passes none fails, and the baseline's
/// default, the retired host's name, is gone from it. The block is the one the pins give, byte
/// for byte.
#[test]
fn host_name_has_no_default_and_its_block_is_the_one_the_pins_give() {
    let (t, b) = (template(), baseline());
    let old = member(&parameter(&b, "HostName"), "Default")
        .expect("The baseline's HostName had a default, so the check below can find one");
    assert!(
        !old.is_empty() && b.contains(&format!("Default: {old}")),
        "The baseline's default is found as a line of it"
    );
    assert_eq!(member(&parameter(&t, "HostName"), "Default"), None);
    assert!(
        !t.contains(&format!("Default: {old}")),
        "No default of the baseline's HostName is left in the template"
    );
    let block = "  HostName:\n    Type: String\n    Description: >-\n      The name this host's resources carry: the alarm's name and the Name and project tags.\n      It has no default; agentspace-operator deploy passes the stack's name when it creates\n      the stack, and an update keeps the value the stack has.\n";
    assert!(
        t.replace("\r\n", "\n").contains(block),
        "The HostName parameter is not the block of the pins"
    );
}

/// `ImageId` keeps its type and loses its default, an image of the old region (D111): `deploy`
/// passes the platform's image whenever it creates a stack, so no stack is made from another
/// region's image.
#[test]
fn image_id_keeps_its_type_and_has_no_default() {
    let (t, b) = (template(), baseline());
    let (now, before) = (parameter(&t, "ImageId"), parameter(&b, "ImageId"));
    assert_eq!(member(&now, "Type"), member(&before, "Type"));
    assert_eq!(member(&now, "Type").as_deref(), Some("AWS::EC2::Image::Id"));
    assert_eq!(
        member(&before, "Default").as_deref(),
        Some("ami-0f53b75f24b254b9d"),
        "The baseline's ImageId had a default, so the check below can find one"
    );
    assert_eq!(
        member(&now, "Default"),
        None,
        "ImageId MUST have no default"
    );
}

/// The baseline's lines that the new template MUST still hold, in order: every line that is not a
/// comment, a blank, a description or part of the UserData property.
fn kept_baseline_lines(b: &str) -> Vec<String> {
    let lines: Vec<&str> = b.lines().collect();
    let user_data_at = lines.iter().position(|l| l.trim() == "UserData:").unwrap();
    let user_data_indent = indent(lines[user_data_at]);
    let mut keep = Vec::new();
    let mut in_user_data = false;
    let mut in_description = None::<usize>;
    for (n, l) in lines.iter().enumerate() {
        if n == user_data_at {
            in_user_data = true;
            continue;
        }
        if in_user_data {
            if l.trim().is_empty() || indent(l) > user_data_indent {
                continue;
            }
            in_user_data = false;
        }
        if let Some(d) = in_description {
            if l.trim().is_empty() || indent(l) > d {
                continue;
            }
            in_description = None;
        }
        let trimmed = l.trim();
        if trimmed.starts_with("Description:") || trimmed.starts_with("ConstraintDescription:") {
            in_description = Some(indent(l));
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        keep.push(l.to_string());
    }
    keep
}

#[test]
fn the_filter_that_keeps_the_baseline_lines_keeps_most_of_the_baseline() {
    // Proof of the checker below: it must find lines to hold the template to.
    let kept = kept_baseline_lines(&baseline());
    assert!(kept.len() > 60, "Kept only {} lines", kept.len());
    assert!(
        kept.iter().any(|l| l == "      ImageId: !Ref ImageId")
            && kept.iter().any(|l| l == "  IdleAlarm:"),
        "The resources' own lines are among them"
    );
    assert!(
        !kept.iter().any(|l| l.contains("PermitRootLogin")),
        "No UserData line is"
    );
}

/// Every kept line of the baseline is still there, in order, `RootVolumeGiB`'s `MinValue: 8` among
/// them. (plant ds02-min-12)
#[test]
fn nothing_of_the_template_but_user_data_was_taken_away_or_changed() {
    // Every kept line of the baseline is still in the template, in the same order: the new
    // template only adds (the two parameters, the condition and the Windows branch), but for
    // `ImageId`'s default, which D111 removes and `image_id_keeps_its_type_and_has_no_default`
    // checks.
    let t = template();
    let mut now = t.lines();
    // And for `HostName`'s default, which D128 removes (`host_name_has_no_default_and_its_block_is_the_one_the_pins_give`),
    // and `RootVolumeGiB`'s default of 8, which D132 changed and D209 X19 makes 12 (`root_volume_defaults_to_12`).
    let old_host_name = member(&parameter(&baseline(), "HostName"), "Default")
        .expect("The baseline's HostName had a default");
    // And for the role's `ManagedPolicyArns` and its one entry, which D134 removes
    // (`role_holds_the_four_inline_policies_and_no_managed_policy`).
    let removed = [
        "    Default: ami-0f53b75f24b254b9d".to_string(),
        format!("    Default: {old_host_name}"),
        "    Default: 8".to_string(),
        "      ManagedPolicyArns:".to_string(),
        "        - arn:aws:iam::aws:policy/AmazonSSMManagedInstanceCore".to_string(),
        // And for the machine's group and profile, which v1.19 chooses by a condition
        // (`template_shared.rs`).
        format!("      SecurityGroupIds: {OWN_GROUP}"),
        format!("      IamInstanceProfile: {OWN_PROFILE}"),
    ];
    let kept = kept_baseline_lines(&baseline());
    for line in &removed {
        assert_eq!(kept.iter().filter(|l| *l == line).count(), 1, "{line}");
    }
    for line in kept.into_iter().filter(|l| !removed.contains(l)) {
        assert!(
            now.any(|l| l == line),
            "A line of the baseline template is gone or moved, so an older stack's change set may not be empty: {line:?}"
        );
    }
}

/// The name of the condition whose definition tests `HostOs` against `windows`.
fn windows_condition(t: &str) -> String {
    t.lines()
        .skip_while(|l| *l != "Conditions:")
        .skip(1)
        .take_while(|l| l.starts_with(' ') || l.trim().is_empty())
        .find(|l| l.contains("HostOs") && l.contains("windows"))
        .and_then(|l| l.split(':').next())
        .map(|n| n.trim().to_string())
        .expect("A condition MUST test HostOs against windows")
}

#[test]
fn the_windows_branch_is_chosen_by_host_os() {
    let t = template();
    let name = windows_condition(&t);
    let def = t
        .lines()
        .find(|l| l.trim_start().starts_with(&format!("{name}:")))
        .unwrap();
    assert!(
        def.contains("!Equals") && def.contains("!Ref HostOs"),
        "The condition MUST be an equality of HostOs: {def}"
    );
    let lines: Vec<&str> = t.lines().collect();
    let ud = lines.iter().position(|l| l.trim() == "UserData:").unwrap();
    let w = windows_block();
    let opener = lines
        .iter()
        .position(|l| l.trim() == w.opener)
        .expect("The Windows block's opener is in the file");
    assert!(
        ud < opener && lines[ud..opener].join("\n").contains(&name),
        "UserData MUST choose the Windows branch with the HostOs condition {name}, before the branch"
    );
}

#[test]
fn the_windows_branch_is_a_powershell_user_data_script() {
    let w = windows_block();
    assert_eq!(
        w.content.lines().next().map(str::trim_end),
        Some("<powershell>"),
        "The branch MUST open with <powershell>, which EC2Launch runs once under Windows PowerShell 5.1"
    );
    assert_eq!(
        w.content.lines().last().map(str::trim_end),
        Some("</powershell>"),
        "The branch MUST end with </powershell>"
    );
}

#[test]
fn the_linux_branches_are_byte_for_byte_unchanged() {
    let now = linux_blocks(&template());
    let before = linux_blocks(&baseline());
    assert_eq!(before.len(), 2, "The baseline has two Linux branches");
    assert_eq!(
        now.len(),
        2,
        "The template MUST keep both Linux branches, with and without CaPublicKey"
    );
    for (n, (a, b)) in now.iter().zip(&before).enumerate() {
        assert_eq!(
            a.content,
            b.content,
            "Linux branch {} MUST be byte for byte what it was at 5d88698",
            n + 1
        );
    }
}

#[test]
fn the_linux_branches_stay_the_two_arms_of_has_ca_public_key_in_their_order() {
    let t = template();
    assert!(
        t.contains("HasCaPublicKey: !Not [!Equals [!Ref CaPublicKey, \"\"]]"),
        "The HasCaPublicKey condition MUST stay as it was"
    );
    let all = blocks(&t);
    let first = all
        .iter()
        .position(|b| !is_windows(b) && b.content.contains("agentspace_ca.pub"));
    let second = all
        .iter()
        .position(|b| !is_windows(b) && !b.content.contains("agentspace_ca.pub"));
    assert!(
        first.zip(second).is_some_and(|(a, b)| a < b),
        "The Linux branch that installs the CA MUST come before the one that does not, as the If's two arms"
    );
}

/// The lines of the resource `name` under `Resources`: from its key to the next key of the same
/// indentation, trailing blank lines dropped.
fn resource(text: &str, name: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let key = format!("  {name}:");
    let start = lines
        .iter()
        .position(|l| *l == key)
        .unwrap_or_else(|| panic!("The template has no resource {name}"));
    let mut out: Vec<String> = lines[start + 1..]
        .iter()
        .take_while(|l| l.trim().is_empty() || indent(l) > 2)
        .map(|l| l.to_string())
        .collect();
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    out
}

/// The lines of the property `name` of a resource's `Properties`: from its key to the next key of
/// the same indentation.
fn property(resource: &[String], name: &str) -> Option<Vec<String>> {
    let key = format!("      {name}:");
    let start = resource.iter().position(|l| *l == key)?;
    Some(
        resource[start..]
            .iter()
            .enumerate()
            .take_while(|(i, l)| *i == 0 || l.trim().is_empty() || indent(l) > 6)
            .map(|(_, l)| l.clone())
            .collect(),
    )
}

/// The `Policies` property the role holds (C-ROLE, D121; D134; D197, K3): D120's
/// `cloudwatch-agent-metrics` byte for byte, then `systems-manager-agent`, three statements and
/// eleven named actions, every `Resource` `"*"`, then `agentspace-requests`, one action on one
/// topic, then `dcv-license`, one action on one bucket, on a Windows host alone, and nothing more.
const ROLE_POLICIES: &str = "      Policies:
        - PolicyName: cloudwatch-agent-metrics
          PolicyDocument:
            Version: \"2012-10-17\"
            Statement:
              - Effect: Allow
                Action: cloudwatch:PutMetricData
                Resource: \"*\"
                Condition:
                  StringEquals:
                    cloudwatch:namespace: CWAgent
        - PolicyName: systems-manager-agent
          PolicyDocument:
            Version: \"2012-10-17\"
            Statement:
              - Effect: Allow
                Action: ssm:UpdateInstanceInformation
                Resource: \"*\"
              - Effect: Allow
                Action:
                  - ssmmessages:CreateControlChannel
                  - ssmmessages:CreateDataChannel
                  - ssmmessages:OpenControlChannel
                  - ssmmessages:OpenDataChannel
                Resource: \"*\"
              - Effect: Allow
                Action:
                  - ec2messages:AcknowledgeMessage
                  - ec2messages:DeleteMessage
                  - ec2messages:FailMessage
                  - ec2messages:GetEndpoint
                  - ec2messages:GetMessages
                  - ec2messages:SendReply
                Resource: \"*\"
        - PolicyName: agentspace-requests
          PolicyDocument:
            Version: \"2012-10-17\"
            Statement:
              - Effect: Allow
                Action: sns:Publish
                Resource: !Sub arn:aws:sns:us-east-2:${AWS::AccountId}:agentspace-requests.fifo
        - !If
          - IsWindows
          - PolicyName: dcv-license
            PolicyDocument:
              Version: \"2012-10-17\"
              Statement:
                - Effect: Allow
                  Action: s3:GetObject
                  Resource: !Sub arn:${AWS::Partition}:s3:::dcv-license.${AWS::Region}/*
          - !Ref AWS::NoValue";

/// The one `Resource` of `agentspace-requests`, and the policy whole, for the plants.
const REQUESTS_TOPIC: &str =
    "Resource: !Sub arn:aws:sns:us-east-2:${AWS::AccountId}:agentspace-requests.fifo";
const REQUESTS_POLICY: &str = "        - PolicyName: agentspace-requests
          PolicyDocument:
            Version: \"2012-10-17\"
            Statement:
              - Effect: Allow
                Action: sns:Publish
                Resource: !Sub arn:aws:sns:us-east-2:${AWS::AccountId}:agentspace-requests.fifo
";

/// `dcv-license` whole, for the plants: a Windows host's alone, by the condition `IsWindows`, so a
/// Linux stack's role gains nothing from it (E1.15-T01-S06, #0549).
const DCV_POLICY: &str = "        - !If
          - IsWindows
          - PolicyName: dcv-license
            PolicyDocument:
              Version: \"2012-10-17\"
              Statement:
                - Effect: Allow
                  Action: s3:GetObject
                  Resource: !Sub arn:${AWS::Partition}:s3:::dcv-license.${AWS::Region}/*
          - !Ref AWS::NoValue
";

/// The role's check: its `Policies` exactly `ROLE_POLICIES`, once, no managed policy, and its
/// properties these three and no other.
fn check_role(t: &str) -> Result<(), String> {
    let role = resource(t, "Role");
    let keys: Vec<&str> = role
        .iter()
        .filter(|l| indent(l) == 6 && !l.trim().is_empty() && !l.trim_start().starts_with('-'))
        .map(|l| l.trim())
        .collect();
    let want_keys = ["AssumeRolePolicyDocument:", "Policies:", "Tags:"];
    if keys != want_keys {
        return Err(format!(
            "The role's properties are {keys:?}, not {want_keys:?}"
        ));
    }
    let policies = property(&role, "Policies").ok_or("The role has no Policies")?;
    let want: Vec<String> = ROLE_POLICIES.lines().map(str::to_string).collect();
    if policies != want {
        return Err(format!(
            "The role's Policies MUST be exactly the two of D134, D197's one and D206's one: {policies:#?}"
        ));
    }
    // No managed policy: the key's absence is the check, which `want_keys` made above.
    // Outside its trust policy, whose own statement lets EC2 assume it, the role holds the words
    // of a policy statement only as often as the four policies do.
    let assume = property(&role, "AssumeRolePolicyDocument").unwrap_or_default();
    let text = role
        .iter()
        .filter(|l| !assume.contains(l))
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    for word in [
        "PolicyName:",
        "Statement:",
        "Action:",
        "Effect:",
        "cloudwatch:",
    ] {
        let n = text.matches(word).count();
        let want_n = ROLE_POLICIES.matches(word).count();
        if n != want_n {
            return Err(format!(
                "The role holds {word} {n} times where the four policies hold it {want_n}"
            ));
        }
    }
    Ok(())
}

/// The role's plants are in `the_role_check_refuses_each_planted_fault_of_the_statement`,
/// `the_role_check_refuses_each_planted_fault_of_the_requests_policy` and
/// `the_role_check_refuses_each_planted_fault_of_the_dcv_license_policy`.
#[test]
fn role_holds_the_four_inline_policies_and_no_managed_policy() {
    assert_eq!(check_role(&template()), Ok(()));
}

#[test]
fn the_role_check_finds_the_baselines_role_without_the_statement() {
    // Proof of the checker on the template before the story: the extractor finds the role, its
    // managed policy and its properties, and the check fails for the missing Policies alone.
    let b = baseline();
    let role = resource(&b, "Role");
    assert!(role.iter().any(|l| l.trim() == "AssumeRolePolicyDocument:"));
    assert_eq!(
        property(&role, "ManagedPolicyArns").map(|p| p.len()),
        Some(2),
        "The extractor finds the baseline's managed policy"
    );
    assert_eq!(property(&role, "Policies"), None);
    let err = check_role(&b).unwrap_err();
    assert!(err.starts_with("The role's properties are"), "{err}");
}

#[test]
fn the_role_check_refuses_each_planted_fault_of_the_statement() {
    // Proof of the checker on planted values, each the template with one fault.
    let t = template();
    let plants = [
        (
            "the condition removed",
            t.replace(
                "                Condition:\n                  StringEquals:\n                    cloudwatch:namespace: CWAgent\n",
                "",
            ),
        ),
        (
            "the action widened",
            t.replace(
                "Action: cloudwatch:PutMetricData",
                "Action: \"cloudwatch:*\"",
            ),
        ),
        (
            "the namespace changed",
            t.replace(
                "cloudwatch:namespace: CWAgent",
                "cloudwatch:namespace: CWAgent2",
            ),
        ),
        (
            "the resource narrowed to a made-up ARN",
            // The first `Resource: "*"`, D120's, alone: one fault per plant.
            t.replacen("Resource: \"*\"", "Resource: arn:aws:cloudwatch:::x", 1),
        ),
        (
            "a second action",
            t.replace(
                "Action: cloudwatch:PutMetricData",
                "Action: [cloudwatch:PutMetricData, cloudwatch:GetMetricData]",
            ),
        ),
        (
            "a second statement",
            t.replace(
                "                    cloudwatch:namespace: CWAgent\n",
                "                    cloudwatch:namespace: CWAgent\n              - Effect: Allow\n                Action: logs:PutLogEvents\n                Resource: \"*\"\n",
            ),
        ),
        (
            "a managed policy put back",
            t.replace(
                "      Policies:\n",
                "      ManagedPolicyArns:\n        - arn:aws:iam::aws:policy/AmazonSSMManagedInstanceCore\n      Policies:\n",
            ),
        ),
        (
            "ssm:* as an action",
            t.replace(
                "Action: ssm:UpdateInstanceInformation",
                "Action: \"ssm:*\"",
            ),
        ),
        (
            "ssmmessages:* as an action",
            t.replace(
                "                  - ssmmessages:CreateControlChannel\n",
                "                  - \"ssmmessages:*\"\n",
            ),
        ),
        (
            "ssm:GetParameter added",
            t.replace(
                "Action: ssm:UpdateInstanceInformation",
                "Action: [ssm:UpdateInstanceInformation, ssm:GetParameter]",
            ),
        ),
        (
            "an action dropped",
            t.replace("                  - ec2messages:SendReply\n", ""),
        ),
        (
            "a systems-manager resource narrowed",
            t.replace(
                "                  - ec2messages:SendReply\n                Resource: \"*\"",
                "                  - ec2messages:SendReply\n                Resource: arn:aws:ec2:::x",
            ),
        ),
    ];
    for (what, planted) in plants {
        // Not `assert_ne!`, which would print the whole template, `MetadataOptions` included.
        assert!(planted != t, "The plant {what} MUST change the template");
        assert!(
            check_role(&planted).is_err(),
            "The role check MUST refuse {what}"
        );
    }
}

#[test]
fn the_role_check_refuses_each_planted_fault_of_the_requests_policy() {
    let t = template();
    let plants = [
        (
            "sns:* as an action",
            t.replace("Action: sns:Publish", "Action: \"sns:*\""),
        ),
        (
            "a publish to any topic",
            t.replace(REQUESTS_TOPIC, "Resource: \"*\""),
        ),
        (
            "a publish to another topic",
            t.replace(REQUESTS_TOPIC, &format!("{REQUESTS_TOPIC}-2")),
        ),
        (
            "the topic's name without .fifo",
            t.replace(REQUESTS_TOPIC, REQUESTS_TOPIC.trim_end_matches(".fifo")),
        ),
        (
            "the topic in the host's own region",
            t.replace(
                REQUESTS_TOPIC,
                &REQUESTS_TOPIC.replace("us-east-2", "${AWS::Region}"),
            ),
        ),
        (
            "an action on the queue",
            t.replace(
                "Action: sns:Publish",
                "Action: [sns:Publish, sqs:ReceiveMessage]",
            ),
        ),
        (
            "the requests policy dropped",
            t.replace(REQUESTS_POLICY, ""),
        ),
    ];
    for (what, planted) in plants {
        assert!(planted != t, "The plant {what} MUST change the template");
        assert!(
            check_role(&planted).is_err_and(
                |e| e.starts_with("The role's Policies MUST be exactly the two of D134")
            ),
            "The role check MUST refuse {what}, for its policies"
        );
    }
}

#[test]
fn the_role_check_refuses_each_planted_fault_of_the_dcv_license_policy() {
    let t = template();
    let bucket = "Resource: !Sub arn:${AWS::Partition}:s3:::dcv-license.${AWS::Region}/*";
    let plants = [
        (
            "s3:* as an action",
            t.replace("Action: s3:GetObject", "Action: \"s3:*\""),
        ),
        ("a read of any bucket", t.replace(bucket, "Resource: \"*\"")),
        (
            "one region's bucket for every host",
            t.replace(bucket, &bucket.replace("${AWS::Region}", "us-east-2")),
        ),
        (
            "the bucket itself and not its objects",
            t.replace(bucket, bucket.trim_end_matches("/*")),
        ),
        (
            "every host's, with no condition",
            t.replace(DCV_POLICY, &unconditional(DCV_POLICY)),
        ),
        (
            "a Linux host's and not a Windows one's",
            t.replace(
                DCV_POLICY,
                &DCV_POLICY.replace("- IsWindows", "- HasCaPublicKey"),
            ),
        ),
        ("the policy dropped", t.replace(DCV_POLICY, "")),
    ];
    for (what, planted) in plants {
        assert!(planted != t, "The plant {what} MUST change the template");
        assert!(
            check_role(&planted).is_err_and(
                |e| e.starts_with("The role's Policies MUST be exactly the two of D134")
            ),
            "The role check MUST refuse {what}, for its policies"
        );
    }
}

/// `dcv-license` as every other policy is written, with no `!If` around it.
fn unconditional(policy: &str) -> String {
    policy
        .lines()
        .filter(|l| !l.contains("!If") && !l.contains("- IsWindows") && !l.contains("NoValue"))
        .map(|l| format!("{}\n", &l[2..]))
        .collect()
}

/// The instance's check (D134, P2): its `MetadataOptions` hold exactly the three members, and the one
/// for a host given the shared profile ([`FOR_THE_SHARED_PROFILE`]; #0646), once, in
/// its `Properties`, after `InstanceInitiatedShutdownBehavior` and before `BlockDeviceMappings`.
/// A failure names what is wrong and never prints the block, since the live
/// masks turn a `HttpTokens` line into a secret.
fn check_instance(t: &str) -> Result<(), String> {
    let mut instance = resource(t, "Instance");
    // A comment changes nothing.
    instance.retain(|l| !l.trim_start().starts_with('#'));
    let at = instance
        .iter()
        .filter(|l| l.trim() == "MetadataOptions:")
        .count();
    if at != 1 {
        return Err(format!(
            "The instance holds MetadataOptions {at} times, not once"
        ));
    }
    let options =
        property(&instance, "MetadataOptions").ok_or("The instance has no MetadataOptions")?;
    let want = [
        "      MetadataOptions:",
        "        HttpEndpoint: enabled",
        "        HttpTokens: required",
        "        HttpPutResponseHopLimit: 1",
        FOR_THE_SHARED_PROFILE,
    ];
    if options.len() != want.len() {
        return Err(format!(
            "MetadataOptions has {} lines where it MUST have {}",
            options.len(),
            want.len()
        ));
    }
    for (got, want) in options.iter().zip(want) {
        if got != want {
            // The member's name alone: a live mask turns a `HttpTokens` value into a secret.
            let name = want.trim().split(':').next().unwrap_or_default();
            return Err(format!(
                "MetadataOptions' {name} line is not the one required"
            ));
        }
    }
    // Its place: right after `InstanceInitiatedShutdownBehavior`, right before
    // `BlockDeviceMappings` (operator.md, The stack).
    let at = instance
        .iter()
        .position(|l| l == "      MetadataOptions:")
        .ok_or("The instance has no MetadataOptions")?;
    let before = at.checked_sub(1).map(|i| instance[i].as_str());
    let after = instance.get(at + want.len()).map(String::as_str);
    if before != Some("      InstanceInitiatedShutdownBehavior: stop")
        || after != Some("      BlockDeviceMappings:")
    {
        return Err(
            "MetadataOptions MUST come right after InstanceInitiatedShutdownBehavior and right before BlockDeviceMappings"
                .to_string(),
        );
    }
    Ok(())
}

#[test]
fn instance_metadata_options_require_imdsv2_with_a_hop_limit_of_1() {
    assert_eq!(check_instance(&template()), Ok(()));
}

#[test]
fn the_instance_check_finds_the_baselines_instance_without_the_options() {
    // Proof of the checker on the template before the story: it finds the instance and fails for
    // the missing options alone.
    let b = baseline();
    assert!(
        !resource(&b, "Instance").is_empty(),
        "The extractor finds the baseline's instance"
    );
    let err = check_instance(&b).unwrap_err();
    assert!(
        err.starts_with("The instance holds MetadataOptions 0 times"),
        "{err}"
    );
}

#[test]
fn the_instance_check_refuses_each_planted_fault_of_the_options() {
    const STOPS: &str = "      InstanceInitiatedShutdownBehavior: stop\n";
    let t = template();
    let block = format!(
        "{ITS_COMMENT}\n      MetadataOptions:\n        HttpEndpoint: enabled\n        HttpTokens: required\n        HttpPutResponseHopLimit: 1\n{FOR_THE_SHARED_PROFILE}\n"
    );
    let plants = [
        (
            "HttpTokens optional",
            t.replace("HttpTokens: required", "HttpTokens: optional"),
        ),
        (
            "a hop limit of 2",
            t.replace("HttpPutResponseHopLimit: 1", "HttpPutResponseHopLimit: 2"),
        ),
        (
            "HttpEndpoint disabled",
            t.replace("HttpEndpoint: enabled", "HttpEndpoint: disabled"),
        ),
        ("the block removed", t.replace(&block, "")),
        (
            "another member",
            t.replace(
                "        HttpPutResponseHopLimit: 1\n",
                "        HttpPutResponseHopLimit: 1\n        HttpProtocolIpv6: enabled\n",
            ),
        ),
        (
            "the block moved",
            t.replace(&format!("{STOPS}{block}"), &format!("{block}{STOPS}")),
        ),
        (
            "tags shown on every host",
            t.replace(
                FOR_THE_SHARED_PROFILE,
                "        InstanceMetadataTags: enabled",
            ),
        ),
    ];
    for (what, planted) in plants {
        // Not `assert_ne!`, which would print the whole template, `MetadataOptions` included.
        assert!(planted != t, "The plant {what} MUST change the template");
        assert!(
            check_instance(&planted).is_err(),
            "The instance check MUST refuse {what}"
        );
    }
}

/// The template at `e1ea4190`, before E1.14-T01-S05 changed it: the fixture, copied with `git show`.
fn before_requests() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("template-e1ea4190.yaml");
    normalized(&fs::read_to_string(path).expect("The fixture of e1ea4190 is there"))
}

/// The member of `MetadataOptions` that lets a host on the shared profile read its tag `project`, since
/// that profile's name names no host (#0646). A host with a profile of its own has none.
const FOR_THE_SHARED_PROFILE: &str =
    "        InstanceMetadataTags: !If [HasOwnProfile, !Ref AWS::NoValue, enabled]";
const ITS_COMMENT: &str = "      # A shared profile's name names no host, so agentspace-ask reads the tag `project` there instead.";
const OWN_GROUP: &str = "[!Ref SecurityGroup]";
const OWN_PROFILE: &str = "!Ref InstanceProfile";

/// The template's text as it is for a host that is given nothing shared: each choice between a host's own
/// and the shared one as the own one was written before v1.19, no condition of theirs, and no line that
/// shows a machine's tags in its metadata.
fn with_neither_shared(t: &str) -> String {
    t.replace(
        "\n        - !If [HasOwnSecurityGroup, !Ref SecurityGroup, !Ref SharedSecurityGroup]\n",
        &format!(" {OWN_GROUP}\n"),
    )
    .replace(
        "!If [HasOwnProfile, !Ref InstanceProfile, !Ref SharedInstanceProfile]",
        OWN_PROFILE,
    )
    .replace(&format!("{ITS_COMMENT}\n"), "")
    .replace(&format!("{FOR_THE_SHARED_PROFILE}\n"), "")
    .replace("    Condition: HasOwnProfile\n", "")
    .replace("    Condition: HasOwnSecurityGroup\n", "")
}

/// The names' check (#0526): `InstanceProfile` keeps its logical ID, its type and its one property,
/// so CloudFormation generates its name as `<stack>-InstanceProfile-<suffix>`, which
/// `agentspace-ask` reads; and `Role` has no `RoleName`, so its name is generated too.
fn check_generated_names(t: &str) -> Result<(), String> {
    if t.lines().filter(|l| *l == "  InstanceProfile:").count() != 1 {
        return Err("The template MUST hold one resource InstanceProfile".to_string());
    }
    let profile = resource(t, "InstanceProfile");
    let want = [
        "    Type: AWS::IAM::InstanceProfile",
        "    Condition: HasOwnProfile",
        "    Properties:",
        "      Roles: [!Ref Role]",
    ];
    if profile != want {
        return Err(format!(
            "InstanceProfile MUST be exactly {want:?}, with no name of its own: {profile:?}"
        ));
    }
    if resource(t, "Role")
        .iter()
        .any(|l| l.trim_start().starts_with("RoleName"))
    {
        return Err("Role MUST NOT have a RoleName".to_string());
    }
    Ok(())
}

#[test]
fn the_instance_profile_and_the_role_have_generated_names() {
    assert_eq!(check_generated_names(&template()), Ok(()));
}

const ROLE_STARTS: &str =
    "    Type: AWS::IAM::Role\n    Condition: HasOwnProfile\n    Properties:\n";

#[test]
fn the_names_check_refuses_each_planted_name() {
    let t = template();
    let plants = [
        (
            "an InstanceProfileName",
            "InstanceProfile MUST be exactly",
            t.replace(
                "      Roles: [!Ref Role]\n",
                "      InstanceProfileName: !Ref HostName\n      Roles: [!Ref Role]\n",
            ),
        ),
        (
            "another logical ID",
            "The template MUST hold one resource InstanceProfile",
            t.replace("  InstanceProfile:\n", "  HostProfile:\n"),
        ),
        (
            "a RoleName",
            "Role MUST NOT have a RoleName",
            t.replace(
                ROLE_STARTS,
                &format!("{ROLE_STARTS}      RoleName: !Ref HostName\n"),
            ),
        ),
    ];
    for (what, why, planted) in plants {
        assert!(planted != t, "The plant {what} MUST change the template");
        assert!(
            check_generated_names(&planted).is_err_and(|e| e.starts_with(why)),
            "The names check MUST refuse {what}, for its own reason"
        );
    }
}

/// The check that an update replaces no instance (D197, K3): the `Instance` resource, every line of
/// it, and every property of `Role` but `Policies` are what they were at `e1ea4190`, for a host given
/// nothing shared, as every host of before v1.19 is. A failure names
/// the first line's number and never prints it, since a live mask turns a `HttpTokens` line into a
/// secret.
fn check_replaces_nothing(t: &str) -> Result<(), String> {
    let t = &with_neither_shared(t);
    let before = before_requests();
    let same = |what: &str, now: Vec<String>, was: Vec<String>| {
        if now == was {
            return Ok(());
        }
        let at = now.iter().zip(&was).take_while(|(a, b)| a == b).count();
        Err(format!(
            "{what} is not what it was at e1ea4190, from its line {} on",
            at + 1
        ))
    };
    same(
        "Instance",
        resource(t, "Instance"),
        resource(&before, "Instance"),
    )?;
    let but_policies = |text: &str| -> Vec<String> {
        let role = resource(text, "Role");
        let policies = property(&role, "Policies").unwrap_or_default();
        let at = role
            .iter()
            .position(|l| l == "      Policies:")
            .unwrap_or(role.len());
        [&role[..at], &role[at + policies.len()..]].concat()
    };
    same(
        "Role but its Policies",
        but_policies(t),
        but_policies(&before),
    )
}

#[test]
fn the_requests_policy_replaces_no_instance() {
    let before = before_requests();
    assert!(
        resource(&before, "Instance").len() > 100
            && property(&resource(&before, "Role"), "Policies").is_some()
            && !before.contains("sns:Publish"),
        "The fixture is the template before the story, and the extractor finds its parts"
    );
    assert_eq!(check_replaces_nothing(&template()), Ok(()));
}

#[test]
fn the_replacement_check_refuses_each_planted_change() {
    let t = template();
    let plants = [
        (
            "a comment in the instance",
            "Instance is not what it was",
            t.replace(
                "      # Runs at first boot only.",
                "      # Runs at the first boot only.",
            ),
        ),
        (
            "a changed user data line",
            "Instance is not what it was",
            t.replace(
                "                  package_update: true\n",
                "                  package_update: false\n",
            ),
        ),
        (
            "a second security group",
            "Instance is not what it was",
            t.replace(
                "        - !If [HasOwnSecurityGroup, ",
                "        - !Ref Other\n        - !If [HasOwnSecurityGroup, ",
            ),
        ),
        (
            "another principal of the role",
            "Role but its Policies is not what it was",
            t.replace(
                "Principal: { Service: ec2.amazonaws.com }",
                "Principal: { Service: [ec2.amazonaws.com, sns.amazonaws.com] }",
            ),
        ),
        (
            "a RoleName",
            "Role but its Policies is not what it was",
            t.replace(
                ROLE_STARTS,
                &format!("{ROLE_STARTS}      RoleName: !Ref HostName\n"),
            ),
        ),
    ];
    for (what, why, planted) in plants {
        assert!(planted != t, "The plant {what} MUST change the template");
        assert!(
            check_replaces_nothing(&planted).is_err_and(|e| e.starts_with(why)),
            "The replacement check MUST refuse {what}, for its own reason"
        );
    }
}
