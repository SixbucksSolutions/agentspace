//! The rights of the role that agentspace makes its stacks in, `infra/stacks-role-policy.json`, against
//! the four templates and against D215 S3, the table of rights Terry approved.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! CloudFormation acts in its caller's name, so the role needs every right a resource type of a
//! template needs, and a missing one shows only when a stack is made or changed. **A resource type, or
//! a property of one, that is new in a template MUST get its row in [`ROWS`] first**, taken from AWS's
//! own schema of the type (its `handlers`), less what the templates cannot reach. **A right that S3 does
//! not have MUST go to Terry before it is added**, here and in the policy.
//!
//! What this cannot show is that AWS takes the policy as it is read here. The live check does.

use serde_json::{Value, json};

const ACCOUNT: &str = "000000000000";
const POLICY: &str = "stacks-role-policy.json";
const TRUST: &str = "stacks-role-trust.json";
const TEMPLATES: [&str; 4] = [
    "agentspace.yaml",
    "agentspace-network.yaml",
    "agentspace-requests.yaml",
    "agentspace-shared.yaml",
];

/// An inline role policy's most characters, white space not counted.
const MOST: usize = 10_240;
/// An IAM user name's most characters.
const LONGEST_USER: usize = 64;

/// What the AWS CLI asks for `cloudformation deploy` and `cloudformation delete-stack` themselves, the
/// waits among them, and for `cloudformation continue-update-rollback` (D252 A7). `GetTemplateSummary` is
/// `deploy`'s own read of a stack that is there already, and the two tag rights are for the stack's own tag.
const CLI: &[&str] = &[
    "cloudformation:ContinueUpdateRollback",
    "cloudformation:CreateChangeSet",
    "cloudformation:DeleteStack",
    "cloudformation:DescribeChangeSet",
    "cloudformation:DescribeStacks",
    "cloudformation:ExecuteChangeSet",
    "cloudformation:GetTemplateSummary",
    "cloudformation:TagResource",
    "cloudformation:UntagResource",
];

/// One resource type: the properties the templates give it, the actions its create, update, read and
/// delete need for those, and what AWS's schema lists beside them, each with why it is left out.
struct Row {
    kind: &'static str,
    properties: &'static [&'static str],
    needs: &'static [&'static str],
    left_out: &'static [(&'static str, &'static str)],
}

const ROWS: &[Row] = &[
    Row {
        kind: "AWS::IAM::Role",
        properties: &["AssumeRolePolicyDocument", "Policies", "Tags"],
        needs: &[
            // CloudFormation asks it when it makes a role (CloudTrail, 2026-12-27); no schema of AWS's names it.
            "iam:GetAccountSummary",
            "iam:CreateRole",
            "iam:DeleteRole",
            "iam:DeleteRolePolicy",
            "iam:GetRole",
            "iam:GetRolePolicy",
            "iam:ListAttachedRolePolicies",
            "iam:ListRolePolicies",
            "iam:ListRoleTags",
            "iam:PutRolePolicy",
            "iam:TagRole",
            "iam:UntagRole",
            "iam:UpdateAssumeRolePolicy",
            "iam:UpdateRole",
        ],
        left_out: &[
            ("iam:AttachRolePolicy", "No ManagedPolicyArns"),
            ("iam:DetachRolePolicy", "No ManagedPolicyArns"),
            ("iam:PutRolePermissionsBoundary", "No PermissionsBoundary"),
            (
                "iam:DeleteRolePermissionsBoundary",
                "No PermissionsBoundary",
            ),
            ("iam:UpdateRoleDescription", "No Description"),
        ],
    },
    Row {
        kind: "AWS::IAM::InstanceProfile",
        properties: &["Roles"],
        needs: &[
            "iam:AddRoleToInstanceProfile",
            "iam:CreateInstanceProfile",
            "iam:DeleteInstanceProfile",
            "iam:GetInstanceProfile",
            "iam:PassRole",
            "iam:RemoveRoleFromInstanceProfile",
        ],
        left_out: &[],
    },
    Row {
        kind: "AWS::EC2::SecurityGroup",
        properties: &["GroupDescription", "VpcId", "SecurityGroupEgress", "Tags"],
        needs: &[
            "ec2:AuthorizeSecurityGroupEgress",
            "ec2:CreateSecurityGroup",
            "ec2:CreateTags",
            "ec2:DeleteSecurityGroup",
            "ec2:DeleteTags",
            "ec2:DescribeInstances",
            "ec2:DescribeSecurityGroups",
            "ec2:RevokeSecurityGroupEgress",
        ],
        left_out: &[
            (
                "ec2:AuthorizeSecurityGroupIngress",
                "No ingress rule: a host takes nothing inbound",
            ),
            ("ec2:RevokeSecurityGroupIngress", "No ingress rule"),
            (
                "ec2:UpdateSecurityGroupRuleDescriptionsIngress",
                "No ingress rule",
            ),
            (
                "ec2:UpdateSecurityGroupRuleDescriptionsEgress",
                "The egress rule has no Description",
            ),
            (
                "ec2:ModifySecurityGroupAttribute",
                "No property the templates use",
            ),
            (
                "ec2:ResetSecurityGroupAttribute",
                "No property the templates use",
            ),
        ],
    },
    Row {
        kind: "AWS::EC2::Instance",
        properties: &[
            "ImageId",
            "InstanceType",
            "SubnetId",
            "SecurityGroupIds",
            "IamInstanceProfile",
            "InstanceInitiatedShutdownBehavior",
            "MetadataOptions",
            "BlockDeviceMappings",
            "Tags",
            "UserData",
        ],
        needs: &[
            // CloudFormation asks it at every read of an instance (CloudTrail, 2026-12-27).
            "ssm:ListAssociations",
            "ec2:CreateTags",
            "ec2:DeleteTags",
            "ec2:DescribeIamInstanceProfileAssociations",
            "ec2:DescribeInstanceAttribute",
            "ec2:DescribeInstanceCreditSpecifications",
            "ec2:DescribeInstanceStatus",
            "ec2:DescribeInstances",
            "ec2:DescribeKeyPairs",
            "ec2:DescribeLaunchTemplateVersions",
            "ec2:DescribeLaunchTemplates",
            "ec2:DescribeNetworkInterfaces",
            "ec2:DescribeSecurityGroups",
            "ec2:DescribeSubnets",
            "ec2:DescribeVolumes",
            "ec2:DescribeVpcs",
            "ec2:ModifyInstanceAttribute",
            "ec2:ModifyInstanceMetadataOptions",
            "ec2:RunInstances",
            "ec2:StartInstances",
            "ec2:StopInstances",
            "ec2:TerminateInstances",
            "iam:PassRole",
        ],
        left_out: &[
            (
                "ec2:AssociateIamInstanceProfile",
                "RunInstances gives the profile, and no update replaces it",
            ),
            (
                "ec2:DisassociateIamInstanceProfile",
                "No update replaces the profile",
            ),
            (
                "ec2:ReplaceIamInstanceProfileAssociation",
                "No update replaces the profile",
            ),
            ("ec2:AttachVolume", "No Volumes"),
            ("ec2:DetachVolume", "No Volumes"),
            (
                "ec2:ModifyPrivateDnsNameOptions",
                "No PrivateDnsNameOptions",
            ),
            (
                "ec2:ModifyInstanceCreditSpecification",
                "No CreditSpecification: no host is of class T",
            ),
            (
                "ec2:ModifyInstanceMaintenanceOptions",
                "No property the templates use",
            ),
            (
                "ec2:ModifyInstancePlacement",
                "No Tenancy, HostId or Affinity",
            ),
            ("ec2:MonitorInstances", "No Monitoring"),
            ("ec2:UnmonitorInstances", "No Monitoring"),
            (
                "ssm:CreateAssociation",
                "No SsmAssociations; not in D215 S3",
            ),
            (
                "ssm:DeleteAssociation",
                "No SsmAssociations; not in D215 S3",
            ),
            (
                "ssm:DescribeAssociation",
                "No SsmAssociations; not in D215 S3",
            ),
        ],
    },
    Row {
        kind: "AWS::CloudWatch::Alarm",
        properties: &[
            "AlarmName",
            "AlarmDescription",
            "Namespace",
            "MetricName",
            "Dimensions",
            "Statistic",
            "Period",
            "EvaluationPeriods",
            "Threshold",
            "ComparisonOperator",
            "TreatMissingData",
            "AlarmActions",
        ],
        needs: &[
            // AWS's PutMetricAlarm page asks it of the caller for an alarm with an EC2 action.
            "iam:CreateServiceLinkedRole",
            "cloudwatch:DeleteAlarms",
            "cloudwatch:DescribeAlarms",
            "cloudwatch:ListTagsForResource",
            "cloudwatch:PutMetricAlarm",
            "cloudwatch:TagResource",
            "cloudwatch:UntagResource",
        ],
        // Not in the schema, but in AWS's page of PutMetricAlarm.
        left_out: &[],
    },
    Row {
        kind: "AWS::EC2::VPC",
        properties: &[
            "CidrBlock",
            "EnableDnsSupport",
            "EnableDnsHostnames",
            "Tags",
        ],
        needs: &[
            "ec2:CreateTags",
            "ec2:CreateVpc",
            "ec2:DeleteTags",
            "ec2:DeleteVpc",
            "ec2:DescribeNetworkAcls",
            "ec2:DescribeSecurityGroups",
            "ec2:DescribeVpcAttribute",
            "ec2:DescribeVpcEncryptionControls",
            "ec2:DescribeVpcs",
            "ec2:ModifyVpcAttribute",
        ],
        left_out: &[
            ("ec2:CreateVpcEncryptionControl", "No encryption control"),
            ("ec2:ModifyVpcTenancy", "No InstanceTenancy"),
        ],
    },
    Row {
        kind: "AWS::EC2::InternetGateway",
        properties: &["Tags"],
        needs: &[
            "ec2:CreateInternetGateway",
            "ec2:CreateTags",
            "ec2:DeleteInternetGateway",
            "ec2:DeleteTags",
            "ec2:DescribeInternetGateways",
        ],
        left_out: &[],
    },
    Row {
        kind: "AWS::EC2::VPCGatewayAttachment",
        properties: &["VpcId", "InternetGatewayId"],
        needs: &[
            "ec2:AttachInternetGateway",
            "ec2:DescribeInternetGateways",
            "ec2:DescribeVpnGateways",
            "ec2:DetachInternetGateway",
        ],
        left_out: &[
            ("ec2:AttachVpnGateway", "No VpnGatewayId"),
            ("ec2:DetachVpnGateway", "No VpnGatewayId"),
        ],
    },
    Row {
        kind: "AWS::EC2::RouteTable",
        properties: &["VpcId", "Tags"],
        needs: &[
            "ec2:CreateRouteTable",
            "ec2:CreateTags",
            "ec2:DeleteRouteTable",
            "ec2:DeleteTags",
            "ec2:DescribeRouteTables",
        ],
        left_out: &[],
    },
    Row {
        kind: "AWS::EC2::Route",
        properties: &["RouteTableId", "DestinationCidrBlock", "GatewayId"],
        needs: &[
            "ec2:CreateRoute",
            "ec2:DeleteRoute",
            "ec2:DescribeNetworkInterfaces",
            "ec2:DescribeRouteTables",
        ],
        left_out: &[(
            "ec2:ReplaceRoute",
            "No update gives the route another gateway",
        )],
    },
    Row {
        kind: "AWS::EC2::Subnet",
        properties: &[
            "VpcId",
            "AvailabilityZone",
            "CidrBlock",
            "MapPublicIpOnLaunch",
            "Tags",
        ],
        needs: &[
            "ec2:CreateSubnet",
            "ec2:CreateTags",
            "ec2:DeleteSubnet",
            "ec2:DeleteTags",
            "ec2:DescribeNetworkAcls",
            "ec2:DescribeSubnets",
            "ec2:ModifySubnetAttribute",
        ],
        left_out: &[
            ("ec2:AssociateSubnetCidrBlock", "No IPv6 block"),
            ("ec2:DisassociateSubnetCidrBlock", "No IPv6 block"),
        ],
    },
    Row {
        kind: "AWS::EC2::SubnetRouteTableAssociation",
        properties: &["SubnetId", "RouteTableId"],
        needs: &[
            "ec2:AssociateRouteTable",
            "ec2:DescribeRouteTables",
            "ec2:DescribeSubnets",
            "ec2:DisassociateRouteTable",
        ],
        left_out: &[(
            "ec2:ReplaceRouteTableAssociation",
            "A subnet of ours is new and has no association of its own to replace",
        )],
    },
    Row {
        kind: "AWS::SNS::Topic",
        properties: &[
            "TopicName",
            "FifoTopic",
            "ContentBasedDeduplication",
            "Tags",
        ],
        needs: &[
            "sns:CreateTopic",
            "sns:DeleteTopic",
            "sns:GetDataProtectionPolicy",
            "sns:GetTopicAttributes",
            "sns:ListSubscriptionsByTopic",
            "sns:ListTagsForResource",
            "sns:SetTopicAttributes",
            "sns:TagResource",
            "sns:UntagResource",
        ],
        left_out: &[
            ("sns:PutDataProtectionPolicy", "No DataProtectionPolicy"),
            ("sns:Subscribe", "No Subscription inside the topic"),
            ("sns:Unsubscribe", "No Subscription inside the topic"),
            ("iam:GetRole", "No DeliveryStatusLogging"),
            ("iam:PassRole", "No DeliveryStatusLogging"),
        ],
    },
    Row {
        kind: "AWS::SNS::Subscription",
        properties: &["TopicArn", "Protocol", "Endpoint", "RawMessageDelivery"],
        needs: &[
            "sns:GetSubscriptionAttributes",
            "sns:SetSubscriptionAttributes",
            "sns:Subscribe",
            "sns:Unsubscribe",
        ],
        left_out: &[
            ("iam:GetRole", "No SubscriptionRoleArn"),
            ("iam:PassRole", "No SubscriptionRoleArn"),
        ],
    },
    Row {
        kind: "AWS::SQS::Queue",
        properties: &[
            "QueueName",
            "FifoQueue",
            "ContentBasedDeduplication",
            "MessageRetentionPeriod",
            "ReceiveMessageWaitTimeSeconds",
            "SqsManagedSseEnabled",
            "Tags",
        ],
        needs: &[
            "sqs:CreateQueue",
            "sqs:DeleteQueue",
            "sqs:GetQueueAttributes",
            "sqs:GetQueueUrl",
            "sqs:ListQueueTags",
            "sqs:SetQueueAttributes",
            "sqs:TagQueue",
            "sqs:UntagQueue",
        ],
        left_out: &[],
    },
    Row {
        kind: "AWS::SQS::QueuePolicy",
        properties: &["Queues", "PolicyDocument"],
        needs: &["sqs:SetQueueAttributes"],
        left_out: &[],
    },
];

// S3's limits.

const STACKS: &str = "arn:aws:cloudformation:*:<account-id>:stack/agentspace-*";
const ROLES: &str = "arn:aws:iam::<account-id>:role/agentspace-*";
const PROFILES: &str = "arn:aws:iam::<account-id>:instance-profile/agentspace-*";
const ALARMS: &str = "arn:aws:cloudwatch:*:<account-id>:alarm:agentspace-*";
const TOPIC: &str = "arn:aws:sns:*:<account-id>:agentspace-requests.fifo";
const SUBSCRIPTIONS: &str = "arn:aws:sns:*:<account-id>:agentspace-requests.fifo:*";
const QUEUE: &str = "arn:aws:sqs:*:<account-id>:agentspace-requests.fifo";
const IMAGES: &str = "arn:aws:ec2:*::image/*";
const EC2_OWN: &str = "arn:aws:ec2:*:<account-id>:";
/// The two roles that the role MUST NOT be able to change, itself among them.
const NEVER: [&str; 2] = [
    "arn:aws:iam::<account-id>:role/agentspace-run-command",
    "arn:aws:iam::<account-id>:role/agentspace-stacks",
];

const SERVICES: [&str; 6] = ["cloudformation", "cloudwatch", "ec2", "iam", "sns", "sqs"];

/// The three rights that Terry added to S3 on 2026-12-27, each with the one resource and the one condition
/// it MUST have, in a statement of its own. AWS offers the two reads no narrower resource.
const ADDED: &[(&str, &str, Option<&str>)] = &[
    ("ssm:ListAssociations", "*", None),
    ("iam:GetAccountSummary", "*", None),
    (
        "iam:CreateServiceLinkedRole",
        "arn:aws:iam::<account-id>:role/aws-service-role/events.amazonaws.com/AWSServiceRoleForCloudWatchEvents",
        Some("events.amazonaws.com"),
    ),
];

/// The one wildcard action.
const EC2_READS: &str = "ec2:Describe*";

/// The creates, which alone of EC2's changes may stand without a condition, with the resource types
/// each acts on.
const CREATES: &[(&str, &[&str])] = &[
    ("ec2:CreateInternetGateway", &["internet-gateway"]),
    ("ec2:CreateRouteTable", &["route-table"]),
    ("ec2:CreateSecurityGroup", &["security-group", "vpc"]),
    ("ec2:CreateSubnet", &["subnet"]),
    ("ec2:CreateVpc", &["vpc"]),
    (
        "ec2:RunInstances",
        &[
            "instance",
            "network-interface",
            "security-group",
            "subnet",
            "volume",
        ],
    ),
];

/// The creates that act in a VPC which MUST be agentspace's own.
const IN_OUR_VPC: [&str; 2] = ["ec2:CreateRouteTable", "ec2:CreateSubnet"];

/// Every other change and every delete, with the resource types each acts on, the ones it cannot do
/// without. Each MUST be held by the tag.
const HELD: &[(&str, &[&str])] = &[
    ("ec2:AssociateRouteTable", &["route-table", "subnet"]),
    ("ec2:AttachInternetGateway", &["internet-gateway", "vpc"]),
    ("ec2:AuthorizeSecurityGroupEgress", &["security-group"]),
    ("ec2:CreateRoute", &["route-table"]),
    ("ec2:DeleteInternetGateway", &["internet-gateway"]),
    ("ec2:DeleteRoute", &["route-table"]),
    ("ec2:DeleteRouteTable", &["route-table"]),
    ("ec2:DeleteSecurityGroup", &["security-group"]),
    ("ec2:DeleteSubnet", &["subnet"]),
    ("ec2:DeleteTags", OWN_THINGS),
    ("ec2:DeleteVpc", &["vpc"]),
    ("ec2:DetachInternetGateway", &["internet-gateway", "vpc"]),
    ("ec2:DisassociateRouteTable", &["route-table", "subnet"]),
    ("ec2:ModifyInstanceAttribute", &["instance"]),
    ("ec2:ModifyInstanceMetadataOptions", &["instance"]),
    ("ec2:ModifySubnetAttribute", &["subnet"]),
    ("ec2:ModifyVpcAttribute", &["vpc"]),
    ("ec2:RevokeSecurityGroupEgress", &["security-group"]),
    ("ec2:StartInstances", &["instance"]),
    ("ec2:StopInstances", &["instance"]),
    ("ec2:TerminateInstances", &["instance"]),
];

/// The things a template makes and tags.
const OWN_THINGS: &[&str] = &[
    "instance",
    "internet-gateway",
    "route-table",
    "security-group",
    "subnet",
    "vpc",
];

/// The things tagged while they are made, and the create that makes each.
const TAGGED_AT_CREATE: &[(&str, &str)] = &[
    ("instance", "RunInstances"),
    ("network-interface", "RunInstances"),
    ("volume", "RunInstances"),
    ("internet-gateway", "CreateInternetGateway"),
    ("route-table", "CreateRouteTable"),
    ("security-group", "CreateSecurityGroup"),
    ("subnet", "CreateSubnet"),
    ("vpc", "CreateVpc"),
];

/// The condition that holds an action to things whose `project` tag is agentspace's.
fn ours() -> Value {
    json!({"StringLike": {"aws:ResourceTag/project": "agentspace-*"}})
}

/// The condition that lets a thing be tagged while it is made, and at no other time.
fn while_made() -> Value {
    let names: Vec<&str> = CREATES
        .iter()
        .map(|(action, _)| action.strip_prefix("ec2:").unwrap())
        .collect();
    json!({"StringEquals": {"ec2:CreateAction": names}})
}

fn to_ec2() -> Value {
    json!({"StringEquals": {"iam:PassedToService": "ec2.amazonaws.com"}})
}

/// Every action the rows and the AWS CLI need.
fn needed() -> Vec<&'static str> {
    let mut all: Vec<&str> = CLI.to_vec();
    for row in ROWS {
        all.extend(row.needs);
    }
    all.sort_unstable();
    all.dedup();
    all
}

// Reading the files.

fn infra() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../infra")
}

fn text(name: &str) -> String {
    std::fs::read_to_string(infra().join(name)).unwrap()
}

fn policy() -> Value {
    serde_json::from_str(&text(POLICY)).unwrap()
}

fn templates() -> Vec<String> {
    TEMPLATES.iter().map(|name| text(name)).collect()
}

/// A member that is one text or a list of texts. `None` for any other form, an empty list included.
fn list(value: Option<&Value>) -> Option<Vec<&str>> {
    match value? {
        Value::String(one) => Some(vec![one]),
        Value::Array(many) if !many.is_empty() => many.iter().map(Value::as_str).collect(),
        _ => None,
    }
}

/// A resource of a template: its type and its properties' names.
struct Resource {
    kind: String,
    properties: Vec<String>,
}

/// The key of a line that is `<key>:` or `<key>: <value>` at exactly `indent` spaces.
fn key_at(line: &str, indent: usize) -> Option<&str> {
    let rest = line.strip_prefix(&" ".repeat(indent))?;
    let (key, after) = rest.split_once(':')?;
    let plain = !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric());
    (plain && (after.is_empty() || after.starts_with(' '))).then_some(key)
}

/// The resources of a template, read by its lines. **A line of a form this does not know, where a
/// resource, a member of one or a property is due, MUST be a problem**, never passed over.
fn resources(template: &str, problems: &mut Vec<String>) -> Vec<Resource> {
    const SECTIONS: [&str; 6] = [
        "AWSTemplateFormatVersion",
        "Description",
        "Parameters",
        "Conditions",
        "Resources",
        "Outputs",
    ];
    let mut found: Vec<Resource> = Vec::new();
    let (mut section, mut member) = (String::new(), String::new());
    for line in template.lines() {
        let line = line.trim_end();
        let body = line.trim_start_matches(' ');
        if body.is_empty() || body.starts_with('#') {
            continue;
        }
        let indent = line.len() - body.len();
        let mut unknown = || problems.push(format!("A template's line has no known form: {body}"));
        if indent == 0 {
            match key_at(line, 0) {
                Some(key) if SECTIONS.contains(&key) => section = key.to_string(),
                _ => unknown(),
            }
            continue;
        }
        if section != "Resources" {
            continue;
        }
        match indent {
            2 => {
                if key_at(line, 2).is_none() || !line.ends_with(':') {
                    unknown();
                }
                member.clear();
                found.push(Resource {
                    kind: String::new(),
                    properties: Vec::new(),
                });
            }
            4 => {
                let (Some(key), Some(last)) = (key_at(line, 4), found.last_mut()) else {
                    unknown();
                    continue;
                };
                member = key.to_string();
                match key {
                    "Type" => {
                        let kind = body["Type:".len()..].trim();
                        let plain = kind.starts_with("AWS::")
                            && kind.bytes().all(|b| b.is_ascii_alphanumeric() || b == b':');
                        if !plain || !last.kind.is_empty() {
                            unknown();
                        }
                        last.kind = kind.to_string();
                    }
                    "Properties" if line.ends_with(':') => {}
                    "DependsOn" | "Condition" => {}
                    _ => unknown(),
                }
            }
            6 if member == "Properties" => match (key_at(line, 6), found.last_mut()) {
                (Some(key), Some(last)) => last.properties.push(key.to_string()),
                _ => unknown(),
            },
            n if n > 6 && member == "Properties" => {}
            _ => unknown(),
        }
    }
    if found.is_empty() {
        problems.push("A template has no resource".to_string());
    }
    if found.iter().any(|r| r.kind.is_empty()) {
        problems.push("A template's resource has no Type".to_string());
    }
    found
}

// What the policy allows, read as AWS says IAM reads one: a Deny that fits wins, and with no Allow
// that fits the answer is no.

/// One call: the action, the thing it acts on, and the condition keys AWS gives with it.
struct Ask {
    action: String,
    resource: String,
    context: Vec<(&'static str, String)>,
}

impl Ask {
    fn new(action: &str, resource: &str) -> Ask {
        Ask {
            action: action.to_string(),
            resource: resource.replace("<account-id>", ACCOUNT),
            context: Vec::new(),
        }
    }

    fn with(mut self, key: &'static str, value: &str) -> Ask {
        self.context.push((key, value.to_string()));
        self
    }

    fn tagged(self, project: &str) -> Ask {
        self.with("aws:ResourceTag/project", project)
    }

    fn told(&self) -> String {
        let with: String = self
            .context
            .iter()
            .map(|(key, value)| format!(" with {key} {value}"))
            .collect();
        format!("{} on {}{with}", self.action, self.resource)
    }
}

/// Whether `text` fits `pattern`, where `*` is any run of characters and `?` any one.
fn fits(pattern: &str, text: &str) -> bool {
    let (p, t) = (pattern.as_bytes(), text.as_bytes());
    let (mut i, mut j, mut star) = (0, 0, None);
    while j < t.len() {
        if i < p.len() && p[i] == b'*' {
            star = Some((i, j));
            i += 1;
        } else if i < p.len() && (p[i] == b'?' || p[i] == t[j]) {
            i += 1;
            j += 1;
        } else if let Some((at, from)) = star {
            i = at + 1;
            j = from + 1;
            star = Some((at, from + 1));
        } else {
            return false;
        }
    }
    p[i..].iter().all(|b| *b == b'*')
}

/// Whether every condition of a statement holds. A key the call does not have, and an operator this
/// does not know, hold nothing.
fn holds(condition: Option<&Value>, ask: &Ask) -> bool {
    let Some(condition) = condition else {
        return true;
    };
    condition.as_object().is_some_and(|operators| {
        operators.iter().all(|(operator, keys)| {
            keys.as_object().is_some_and(|keys| {
                keys.iter().all(|(key, wanted)| {
                    let given = ask.context.iter().find(|(name, _)| name == key);
                    let (Some((_, given)), Some(wanted)) = (given, list(Some(wanted))) else {
                        return false;
                    };
                    wanted.iter().any(|w| match operator.as_str() {
                        "StringEquals" => w == given,
                        "StringLike" => fits(w, given),
                        _ => false,
                    })
                })
            })
        })
    })
}

fn statements(policy: &Value) -> &[Value] {
    policy["Statement"].as_array().map_or(&[], Vec::as_slice)
}

fn allows(policy: &Value, ask: &Ask) -> bool {
    let fitting = |effect: &str| {
        statements(policy).iter().any(|s| {
            let any = |member: &str, text: &str| {
                list(s.get(member)).is_some_and(|patterns| {
                    patterns
                        .iter()
                        .any(|p| fits(&p.replace("<account-id>", ACCOUNT), text))
                })
            };
            s["Effect"] == effect
                && any("Action", &ask.action)
                && any("Resource", &ask.resource)
                && holds(s.get("Condition"), ask)
        })
    };
    !fitting("Deny") && fitting("Allow")
}

fn ec2_thing(kind: &str) -> String {
    match kind {
        "image" => "arn:aws:ec2:us-east-2::image/ami-0".to_string(),
        _ => format!("arn:aws:ec2:us-east-2:<account-id>:{kind}/x-0"),
    }
}

/// The calls that stand for an action a stack needs, each on agentspace's own things. An action with
/// no call here is a problem of its own.
fn asks(action: &str) -> Vec<Ask> {
    const HOST: &str = "agentspace-host-demo";
    const NETWORK: &str = "agentspace-network";
    // From v1.19 its roles, profiles and group are made too, and passed to a host (D244 B1).
    const SHARED: &str = "agentspace-shared";
    let on = |resource: &str| Ask::new(action, resource);
    let named = |table: &[(&str, &[&'static str])]| {
        table
            .iter()
            .find(|(name, _)| *name == action)
            .map(|(_, kinds)| kinds.to_vec())
    };
    if let Some((_, resource, service)) = ADDED.iter().find(|(name, ..)| *name == action) {
        let ask = on(resource);
        return vec![match service {
            Some(service) => ask.with("iam:AWSServiceName", service),
            None => ask,
        }];
    }
    if action == "ec2:CreateTags" {
        let made = TAGGED_AT_CREATE
            .iter()
            .map(|(kind, create)| on(&ec2_thing(kind)).with("ec2:CreateAction", create));
        let own = OWN_THINGS
            .iter()
            .flat_map(|kind| [HOST, SHARED].map(|name| on(&ec2_thing(kind)).tagged(name)));
        return made.chain(own).collect();
    }
    if let Some(kinds) = named(CREATES) {
        // What is made has no tag yet, and the VPC, the subnet and the image may be another's.
        let mut all: Vec<Ask> = kinds.iter().map(|kind| on(&ec2_thing(kind))).collect();
        if action == "ec2:RunInstances" {
            all.push(on(&ec2_thing("image")));
        }
        if IN_OUR_VPC.contains(&action) {
            all.push(on(&ec2_thing("vpc")).tagged(NETWORK));
        }
        return all;
    }
    if let Some(kinds) = named(HELD) {
        return kinds
            .iter()
            .flat_map(|kind| [HOST, NETWORK, SHARED].map(|name| on(&ec2_thing(kind)).tagged(name)))
            .collect();
    }
    let roles = [
        "agentspace-host-demo-Role-X",
        "agentspace-shared-LinuxRole-X",
        "agentspace-shared-WindowsRole-X",
    ]
    .map(|name| format!("arn:aws:iam::<account-id>:role/{name}"));
    match action.split_once(':') {
        Some(("ec2", name)) if name.starts_with("Describe") => vec![on("*")],
        Some(("cloudformation", _)) => [HOST, NETWORK, SHARED, "agentspace-requests"]
            .map(|s| {
                on(&format!(
                    "arn:aws:cloudformation:us-east-2:<account-id>:stack/{s}/0"
                ))
            })
            .into(),
        Some(("iam", "PassRole")) => roles
            .iter()
            .map(|role| on(role).with("iam:PassedToService", "ec2.amazonaws.com"))
            .collect(),
        Some(("iam", name)) if name.contains("InstanceProfile") => [
            "agentspace-host-demo-InstanceProfile-X",
            "agentspace-shared-LinuxInstanceProfile-X",
            "agentspace-shared-WindowsInstanceProfile-X",
        ]
        .map(|name| {
            on(&format!(
                "arn:aws:iam::<account-id>:instance-profile/{name}"
            ))
        })
        .into(),
        Some(("iam", _)) => roles.iter().map(|role| on(role)).collect(),
        Some(("cloudwatch", _)) => vec![on(
            "arn:aws:cloudwatch:us-east-2:<account-id>:alarm:agentspace-host-demo-idle-backstop",
        )],
        Some(("sns", name)) => {
            let topic = "arn:aws:sns:us-east-2:<account-id>:agentspace-requests.fifo";
            let mut all = vec![on(topic)];
            if name.ends_with("SubscriptionAttributes") || name == "Unsubscribe" {
                all.push(on(&format!("{topic}:0")));
            }
            all
        }
        Some(("sqs", _)) => vec![on(
            "arn:aws:sqs:us-east-2:<account-id>:agentspace-requests.fifo",
        )],
        _ => Vec::new(),
    }
}

/// Check 1: the policy allows what the templates need, and has no right that nothing needs.
fn needs(policy: &Value, templates: &[String]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut used: Vec<Resource> = Vec::new();
    for template in templates {
        used.extend(resources(template, &mut problems));
    }
    for resource in &used {
        let kind = &resource.kind;
        let Some(row) = ROWS.iter().find(|row| row.kind == *kind) else {
            problems.push(format!("{kind} is in a template and has no row"));
            continue;
        };
        for property in &resource.properties {
            if !row.properties.contains(&property.as_str()) {
                problems.push(format!("{kind}'s property {property} is not in its row"));
            }
        }
    }
    for row in ROWS {
        if !used.iter().any(|r| r.kind == row.kind) {
            problems.push(format!("{} has a row, and no template uses it", row.kind));
        }
        for property in row.properties {
            let is_used =
                |r: &Resource| r.kind == row.kind && r.properties.iter().any(|p| p == property);
            if !used.iter().any(is_used) {
                problems.push(format!("No template gives {} a {property}", row.kind));
            }
        }
        for (action, why) in row.left_out {
            if why.is_empty() || row.needs.contains(action) {
                problems.push(format!("{}: {action} is not left out", row.kind));
            }
        }
    }
    let needed = needed();
    for action in &needed {
        let asks = asks(action);
        if asks.is_empty() {
            problems.push(format!("No call stands for {action}"));
        }
        for ask in asks {
            if !allows(policy, &ask) {
                problems.push(format!("Not allowed: {}", ask.told()));
            }
        }
    }
    for statement in statements(policy).iter().filter(|s| s["Effect"] == "Allow") {
        for action in list(statement.get("Action")).unwrap_or_default() {
            if !needed.iter().any(|n| fits(action, n)) {
                problems.push(format!("Nothing needs {action}"));
            }
        }
    }
    problems
}

/// Whether S3 lets `action` act on `resource` under `condition`, the statement's own. The answer is
/// the problem.
fn within(action: &str, resource: &str, condition: Option<&Value>) -> Result<(), String> {
    if let Some((_, only, service)) = ADDED.iter().find(|(name, ..)| *name == action) {
        let wanted = service.map(|s| json!({"StringEquals": {"iam:AWSServiceName": s}}));
        return if resource == *only && condition == wanted.as_ref() {
            Ok(())
        } else {
            Err(format!("{action} is not as Terry added it to D215 S3"))
        };
    }
    let (service, name) = action.split_once(':').unwrap_or((action, ""));
    if !SERVICES.contains(&service) {
        return Err(format!("the service {service} is not in D215 S3"));
    }
    let wide = || {
        Err(format!(
            "{action} is given on {resource}, wider than D215 S3"
        ))
    };
    if action == EC2_READS {
        return match (resource, condition) {
            ("*", None) => Ok(()),
            _ => Err(format!(
                "{action} is a read of everything, or it reads nothing"
            )),
        };
    }
    if name.contains(['*', '?']) {
        return Err(format!("{action} is a wildcard"));
    }
    if !needed().contains(&action) {
        return Err(format!("{action} is not known to this check"));
    }
    if service == "ec2" {
        return ec2_within(action, resource, condition);
    }
    let (patterns, wanted): (&[&str], Option<Value>) = match service {
        "cloudformation" => (&[STACKS], None),
        "cloudwatch" => (&[ALARMS], None),
        "sns" => (&[TOPIC, SUBSCRIPTIONS], None),
        "sqs" => (&[QUEUE], None),
        _ if name == "PassRole" => (&[ROLES], Some(to_ec2())),
        _ if name.contains("InstanceProfile") => (&[PROFILES], None),
        _ => (&[ROLES], None),
    };
    if !patterns.contains(&resource) {
        return wide();
    }
    if condition != wanted.as_ref() {
        return Err(format!("{action} has another condition than it must"));
    }
    Ok(())
}

fn ec2_within(action: &str, resource: &str, condition: Option<&Value>) -> Result<(), String> {
    let kind = resource
        .strip_prefix(EC2_OWN)
        .and_then(|rest| rest.strip_suffix("/*"));
    let known = |kind: &str| TAGGED_AT_CREATE.iter().any(|(k, _)| *k == kind);
    if !(kind.is_some_and(known) || resource == IMAGES && action == "ec2:RunInstances") {
        return Err(format!(
            "{action} is given on {resource}, wider than D215 S3"
        ));
    }
    let by_tag = condition == Some(&ours());
    if action == "ec2:CreateTags" {
        return if by_tag || condition == Some(&while_made()) {
            Ok(())
        } else {
            Err(format!("{action} tags what is neither ours nor being made"))
        };
    }
    if CREATES.iter().any(|(create, _)| *create == action) {
        if IN_OUR_VPC.contains(&action) && kind == Some("vpc") && !by_tag {
            return Err(format!("{action} is not held to agentspace's own VPC"));
        }
        return if by_tag || condition.is_none() {
            Ok(())
        } else {
            Err(format!("{action} has another condition than it must"))
        };
    }
    if !HELD.iter().any(|(held, _)| *held == action) {
        return Err(format!("{action} is not known to this check"));
    }
    if by_tag {
        Ok(())
    } else {
        Err(format!(
            "{action} is not held to things tagged agentspace-*"
        ))
    }
}

/// Calls the role MUST be refused, whatever the statements look like.
fn refused() -> Vec<Ask> {
    let mut all = Vec::new();
    for role in NEVER {
        for action in needed() {
            if action.starts_with("iam:") && !action.contains("InstanceProfile") {
                all.push(Ask::new(action, role).with("iam:PassedToService", "ec2.amazonaws.com"));
            }
        }
        all.push(Ask::new("iam:AttachRolePolicy", role));
    }
    for (action, kinds) in HELD {
        for kind in *kinds {
            let thing = ec2_thing(kind);
            all.push(Ask::new(action, &thing));
            all.push(Ask::new(action, &thing).tagged("another"));
            all.push(Ask::new(action, &thing).tagged("not-agentspace-host-demo"));
        }
    }
    for action in IN_OUR_VPC {
        all.push(Ask::new(action, &ec2_thing("vpc")));
        all.push(Ask::new(action, &ec2_thing("vpc")).tagged("another"));
    }
    for kind in OWN_THINGS {
        let thing = ec2_thing(kind);
        all.push(Ask::new("ec2:CreateTags", &thing));
        all.push(Ask::new("ec2:CreateTags", &thing).tagged("another"));
        all.push(Ask::new("ec2:CreateTags", &thing).with("ec2:CreateAction", "CreateVolume"));
    }
    let role = "arn:aws:iam::<account-id>:role/agentspace-host-demo-Role-X";
    all.push(Ask::new("iam:PassRole", role));
    all.push(Ask::new("iam:PassRole", role).with("iam:PassedToService", "lambda.amazonaws.com"));
    let linked = "arn:aws:iam::<account-id>:role/aws-service-role";
    for (service, name) in [
        (
            "lambda.amazonaws.com",
            "events.amazonaws.com/AWSServiceRoleForCloudWatchEvents",
        ),
        ("events.amazonaws.com", "events.amazonaws.com/Another"),
        (
            "ssm.amazonaws.com",
            "ssm.amazonaws.com/AWSServiceRoleForAmazonSSM",
        ),
    ] {
        all.push(
            Ask::new("iam:CreateServiceLinkedRole", &format!("{linked}/{name}"))
                .with("iam:AWSServiceName", service),
        );
    }
    for (action, resource) in [
        (
            "iam:PutRolePolicy",
            "arn:aws:iam::<account-id>:role/another",
        ),
        ("iam:AttachRolePolicy", role),
        (
            "iam:PutUserPolicy",
            "arn:aws:iam::<account-id>:user/someone",
        ),
        (
            "cloudformation:DeleteStack",
            "arn:aws:cloudformation:us-east-2:<account-id>:stack/another/0",
        ),
        (
            "cloudwatch:DeleteAlarms",
            "arn:aws:cloudwatch:us-east-2:<account-id>:alarm:another",
        ),
        (
            "sns:DeleteTopic",
            "arn:aws:sns:us-east-2:<account-id>:agentspace-other",
        ),
        (
            "sqs:DeleteQueue",
            "arn:aws:sqs:us-east-2:<account-id>:agentspace-other",
        ),
        ("iam:CreateServiceLinkedRole", ADDED[2].1),
        ("ssm:SendCommand", "*"),
        ("ssm:DescribeAssociation", "*"),
        ("iam:ListRoles", "*"),
        ("sts:AssumeRole", role),
        ("s3:GetObject", "arn:aws:s3:::another/thing"),
    ] {
        all.push(Ask::new(action, resource));
    }
    all
}

/// Check 2: the policy gives nothing that S3 does not.
fn limits(policy: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let members = |value: &Value| -> Vec<String> {
        value
            .as_object()
            .map(|o| o.keys().cloned().collect())
            .unwrap_or_default()
    };
    if members(policy) != ["Version", "Statement"] || policy["Version"] != "2012-10-17" {
        problems.push("The policy has other members than Version and Statement".to_string());
    }
    let (mut sids, mut denies): (Vec<String>, usize) = (Vec::new(), 0);
    for (n, statement) in statements(policy).iter().enumerate() {
        let sid = statement["Sid"].as_str().unwrap_or_default().to_string();
        if sid.is_empty() || !sid.bytes().all(|b| b.is_ascii_alphanumeric()) || sids.contains(&sid)
        {
            problems.push(format!("Statement {n} has no Sid of its own"));
        }
        for member in members(statement) {
            if !["Sid", "Effect", "Action", "Resource", "Condition"].contains(&member.as_str()) {
                problems.push(format!("{sid}: {member} is not a member it may have"));
            }
        }
        let (Some(actions), Some(on)) = (
            list(statement.get("Action")),
            list(statement.get("Resource")),
        ) else {
            problems.push(format!("{sid}: no Action or no Resource"));
            sids.push(sid);
            continue;
        };
        let condition = statement.get("Condition");
        if actions.len() > 1 && ADDED.iter().any(|(name, ..)| actions.contains(name)) {
            problems.push(format!("{sid}: a right added to S3 stands beside another"));
        }
        if statement["Effect"] == "Deny" {
            denies += 1;
            let mut names = on.clone();
            names.sort_unstable();
            if actions != ["iam:*"] || names != NEVER || condition.is_some() {
                problems.push(format!(
                    "{sid}: the Deny is not of iam:* on agentspace's own two roles alone"
                ));
            }
        } else if statement["Effect"] == "Allow" {
            for action in &actions {
                for resource in &on {
                    if let Err(why) = within(action, resource, condition) {
                        problems.push(format!("{sid}: {why}"));
                    }
                }
            }
        } else {
            problems.push(format!("{sid}: the Effect is neither Allow nor Deny"));
        }
        sids.push(sid);
    }
    if denies != 1 {
        problems.push(format!("There are {denies} Deny statements, not one"));
    }
    for ask in refused() {
        if allows(policy, &ask) {
            problems.push(format!("Not refused: {}", ask.told()));
        }
    }
    let size = policy
        .to_string()
        .replace("<account-id>", ACCOUNT)
        .replace("<user-name>", &"u".repeat(LONGEST_USER))
        .chars()
        .filter(|c| !c.is_whitespace())
        .count();
    if size + LONGEST_USER > MOST {
        problems.push(format!(
            "The policy is {size} characters, too many for a role"
        ));
    }
    problems
}

#[test]
fn the_policy_allows_what_the_templates_need() {
    assert_eq!(needs(&policy(), &templates()), Vec::<String>::new());
}

#[test]
fn the_policy_gives_nothing_that_s3_does_not() {
    assert_eq!(limits(&policy()), Vec::<String>::new());
}

/// A template that is not read here would be made by a role that nothing checked against it.
#[test]
fn every_template_is_read() {
    let mut found: Vec<String> = std::fs::read_dir(infra())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".yaml") || name.ends_with(".yml"))
        .collect();
    found.sort();
    let mut known = TEMPLATES.to_vec();
    known.sort_unstable();
    assert_eq!(found, known);
}

/// The statement named `sid`.
fn at<'a>(policy: &'a mut Value, sid: &str) -> &'a mut Value {
    policy["Statement"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|s| s["Sid"] == sid)
        .unwrap()
}

/// Takes `action` out of the statement named `sid`, which MUST hold it.
fn drop_action(policy: &mut Value, sid: &str, action: &str) {
    let actions = at(policy, sid)["Action"].as_array_mut().unwrap();
    let before = actions.len();
    actions.retain(|a| a != action);
    assert_eq!(actions.len(), before - 1, "{sid} holds {action} once");
}

fn add_action(policy: &mut Value, sid: &str, action: &str) {
    at(policy, sid)["Action"]
        .as_array_mut()
        .unwrap()
        .push(json!(action));
}

fn add_statement(policy: &mut Value, statement: Value) {
    policy["Statement"].as_array_mut().unwrap().push(statement);
}

fn drop_condition(policy: &mut Value, sid: &str) {
    let removed = at(policy, sid).as_object_mut().unwrap().remove("Condition");
    assert!(removed.is_some(), "{sid} has a condition");
}

/// Replaces `from`, which MUST be in the template, once.
fn edit(templates: &mut [String], which: usize, from: &str, to: &str) {
    assert!(templates[which].contains(from), "{from}");
    templates[which] = templates[which].replacen(from, to, 1);
}

type Alter = fn(&mut Value, &mut Vec<String>);

/// Copies of the policy and the templates, each with one thing wrong, and the problem each MUST give.
const ALTERED: &[(&str, Alter)] = &[
    // The templates.
    ("AWS::EC2::EIP is in a template and has no row", |_, t| {
        t[0].push_str("\nResources:\n  Address:\n    Type: AWS::EC2::EIP\n");
    }),
    (
        "AWS::IAM::Role's property ManagedPolicyArns is not in its row",
        |_, t| {
            edit(
                t,
                0,
                "      AssumeRolePolicyDocument:\n",
                "      ManagedPolicyArns: []\n      AssumeRolePolicyDocument:\n",
            );
        },
    ),
    (
        "AWS::SQS::QueuePolicy has a row, and no template uses it",
        |_, t| edit(t, 2, "Type: AWS::SQS::QueuePolicy", "Type: AWS::SQS::Queue"),
    ),
    (
        "A template's line has no known form: Type: \"AWS::EC2::VPC\"",
        |_, t| edit(t, 1, "Type: AWS::EC2::VPC\n", "Type: \"AWS::EC2::VPC\"\n"),
    ),
    (
        "A template's line has no known form: Extra: { Type: AWS::EC2::EIP }",
        |_, t| {
            edit(
                t,
                1,
                "Resources:\n",
                "Resources:\n  Extra: { Type: AWS::EC2::EIP }\n",
            )
        },
    ),
    // A right removed, for each service.
    (
        "Not allowed: cloudformation:ExecuteChangeSet on ",
        |p, _| {
            drop_action(p, "Stacks", "cloudformation:ExecuteChangeSet");
        },
    ),
    (
        "Not allowed: cloudformation:ContinueUpdateRollback on ",
        |p, _| {
            drop_action(p, "Stacks", "cloudformation:ContinueUpdateRollback");
        },
    ),
    ("Not allowed: ec2:StopInstances on ", |p, _| {
        drop_action(p, "ChangeAgentspacesOwn", "ec2:StopInstances");
    }),
    ("Not allowed: iam:PutRolePolicy on ", |p, _| {
        drop_action(p, "Roles", "iam:PutRolePolicy");
    }),
    ("Not allowed: cloudwatch:PutMetricAlarm on ", |p, _| {
        drop_action(p, "Alarms", "cloudwatch:PutMetricAlarm");
    }),
    ("Not allowed: sns:Subscribe on ", |p, _| {
        drop_action(p, "RequestsTopic", "sns:Subscribe");
    }),
    ("Not allowed: sqs:SetQueueAttributes on ", |p, _| {
        drop_action(p, "RequestsQueue", "sqs:SetQueueAttributes");
    }),
    ("Not allowed: ec2:DescribeVolumes on *", |p, _| {
        at(p, "ReadEc2")["Action"] = json!("ec2:DescribeInstances");
    }),
    (
        "Not allowed: ec2:CreateVpc on arn:aws:ec2:us-east-2:000000000000:vpc/x-0",
        |p, _| {
            at(p, "MakeAVpc")["Resource"] = json!("arn:aws:ec2:*:<account-id>:subnet/*");
        },
    ),
    // A wider action.
    ("Roles: iam:* is a wildcard", |p, _| {
        at(p, "Roles")["Action"] = json!("iam:*");
    }),
    ("MakeAVpc: ec2:Create* is a wildcard", |p, _| {
        at(p, "MakeAVpc")["Action"] = json!("ec2:Create*");
    }),
    ("Alarms: cloudwatch:Describe* is a wildcard", |p, _| {
        add_action(p, "Alarms", "cloudwatch:Describe*");
    }),
    (
        "Roles: iam:AttachRolePolicy is not known to this check",
        |p, _| add_action(p, "Roles", "iam:AttachRolePolicy"),
    ),
    ("Nothing needs cloudformation:SignalResource", |p, _| {
        add_action(p, "Stacks", "cloudformation:SignalResource");
    }),
    ("Nothing needs ec2:CreateVolume", |p, _| {
        add_action(p, "ChangeAgentspacesOwn", "ec2:CreateVolume");
    }),
    ("Extra: the service ssm is not in D215 S3", |p, _| {
        add_statement(
            p,
            json!({"Sid": "Extra", "Effect": "Allow", "Action": "ssm:SendCommand", "Resource": "*"}),
        );
    }),
    ("Extra: the service * is not in D215 S3", |p, _| {
        add_statement(
            p,
            json!({"Sid": "Extra", "Effect": "Allow", "Action": "*", "Resource": "*"}),
        );
    }),
    ("Roles: NotAction is not a member it may have", |p, _| {
        at(p, "Roles")["NotAction"] = json!("iam:CreateUser");
    }),
    // A wider resource, for each service.
    (
        "Stacks: cloudformation:DeleteStack is given on *, wider than D215 S3",
        |p, _| at(p, "Stacks")["Resource"] = json!("*"),
    ),
    (
        "Extra: cloudformation:ContinueUpdateRollback is given on *, wider than D215 S3",
        |p, _| {
            add_statement(
                p,
                json!({"Sid": "Extra", "Effect": "Allow", "Action": "cloudformation:ContinueUpdateRollback", "Resource": "*"}),
            );
        },
    ),
    (
        "ChangeAgentspacesOwn: ec2:TerminateInstances is given on *, wider than D215 S3",
        |p, _| at(p, "ChangeAgentspacesOwn")["Resource"] = json!("*"),
    ),
    (
        "MakeAnInstance: ec2:RunInstances is given on *, wider than D215 S3",
        |p, _| at(p, "MakeAnInstance")["Resource"] = json!("*"),
    ),
    (
        "Roles: iam:CreateRole is given on *, wider than D215 S3",
        |p, _| at(p, "Roles")["Resource"] = json!("*"),
    ),
    (
        "InstanceProfiles: iam:CreateInstanceProfile is given on *, wider than D215 S3",
        |p, _| at(p, "InstanceProfiles")["Resource"] = json!("*"),
    ),
    (
        "HandARoleToEc2Alone: iam:PassRole is given on *, wider than D215 S3",
        |p, _| at(p, "HandARoleToEc2Alone")["Resource"] = json!("*"),
    ),
    (
        "Alarms: cloudwatch:DeleteAlarms is given on *, wider than D215 S3",
        |p, _| at(p, "Alarms")["Resource"] = json!("*"),
    ),
    (
        "RequestsTopic: sns:DeleteTopic is given on *, wider than D215 S3",
        |p, _| at(p, "RequestsTopic")["Resource"] = json!("*"),
    ),
    (
        "RequestsQueue: sqs:DeleteQueue is given on *, wider than D215 S3",
        |p, _| at(p, "RequestsQueue")["Resource"] = json!("*"),
    ),
    (
        "Stacks: cloudformation:DeleteStack is given on arn:aws:cloudformation:*:111122223333:stack/agentspace-*, wider than D215 S3",
        |p, _| {
            at(p, "Stacks")["Resource"] =
                json!([STACKS, STACKS.replace("<account-id>", "111122223333")]);
        },
    ),
    // The conditions.
    (
        "ChangeAgentspacesOwn: ec2:TerminateInstances is not held to things tagged agentspace-*",
        |p, _| drop_condition(p, "ChangeAgentspacesOwn"),
    ),
    (
        "ChangeAgentspacesOwn: ec2:DeleteVpc is not held to things tagged agentspace-*",
        |p, _| {
            at(p, "ChangeAgentspacesOwn")["Condition"]["StringLike"]["aws:ResourceTag/project"] =
                json!("*");
        },
    ),
    (
        "InAgentspacesVpcAlone: ec2:CreateSubnet is not held to agentspace's own VPC",
        |p, _| drop_condition(p, "InAgentspacesVpcAlone"),
    ),
    (
        "TagWhatIsBeingMade: ec2:CreateTags tags what is neither ours nor being made",
        |p, _| drop_condition(p, "TagWhatIsBeingMade"),
    ),
    (
        "Not allowed: ec2:CreateTags on arn:aws:ec2:us-east-2:000000000000:security-group/x-0 with ec2:CreateAction CreateSecurityGroup",
        |p, _| {
            at(p, "TagWhatIsBeingMade")["Condition"]["StringEquals"]["ec2:CreateAction"] =
                json!("RunInstances");
        },
    ),
    (
        "HandARoleToEc2Alone: iam:PassRole has another condition than it must",
        |p, _| drop_condition(p, "HandARoleToEc2Alone"),
    ),
    (
        "Not refused: iam:PassRole on arn:aws:iam::000000000000:role/agentspace-host-demo-Role-X with iam:PassedToService lambda.amazonaws.com",
        |p, _| {
            at(p, "HandARoleToEc2Alone")["Condition"]["StringEquals"]["iam:PassedToService"] =
                json!(["ec2.amazonaws.com", "lambda.amazonaws.com"]);
        },
    ),
    // The three rights added to S3: gone, with another action, or wider.
    ("Not allowed: ssm:ListAssociations on *", |p, _| {
        at(p, "ReadAssociations")["Action"] = json!("ssm:DescribeAssociation");
    }),
    ("Not allowed: iam:GetAccountSummary on *", |p, _| {
        at(p, "ReadAccountSummary")["Action"] = json!("iam:ListRoles");
    }),
    (
        "Not allowed: iam:CreateServiceLinkedRole on arn:aws:iam::000000000000:role/aws-service-role/events.amazonaws.com/AWSServiceRoleForCloudWatchEvents with",
        |p, _| {
            at(p, "TheRoleAStoppingAlarmNeeds")["Action"] = json!("iam:DeleteServiceLinkedRole");
        },
    ),
    (
        "ReadAssociations: the service ssm is not in D215 S3",
        |p, _| {
            at(p, "ReadAssociations")["Action"] = json!("ssm:List*");
        },
    ),
    ("ReadAccountSummary: iam:Get* is a wildcard", |p, _| {
        at(p, "ReadAccountSummary")["Action"] = json!("iam:Get*");
    }),
    (
        "ReadAssociations: ssm:ListAssociations is not as Terry added it to D215 S3",
        |p, _| {
            at(p, "ReadAssociations")["Resource"] =
                json!("arn:aws:ssm:*:<account-id>:association/*");
        },
    ),
    (
        "ReadAssociations: a right added to S3 stands beside another",
        |p, _| {
            at(p, "ReadAssociations")["Action"] =
                json!(["ssm:ListAssociations", "ssm:SendCommand"]);
        },
    ),
    (
        "ReadAccountSummary: a right added to S3 stands beside another",
        |p, _| {
            at(p, "ReadAccountSummary")["Action"] = json!(["iam:GetAccountSummary", "iam:GetRole"]);
        },
    ),
    (
        "TheRoleAStoppingAlarmNeeds: iam:CreateServiceLinkedRole is not as Terry added it to D215 S3",
        |p, _| at(p, "TheRoleAStoppingAlarmNeeds")["Resource"] = json!("*"),
    ),
    (
        "Not refused: iam:CreateServiceLinkedRole on arn:aws:iam::000000000000:role/aws-service-role/events.amazonaws.com/AWSServiceRoleForCloudWatchEvents",
        |p, _| drop_condition(p, "TheRoleAStoppingAlarmNeeds"),
    ),
    (
        "Not refused: iam:CreateServiceLinkedRole on arn:aws:iam::000000000000:role/aws-service-role/events.amazonaws.com/AWSServiceRoleForCloudWatchEvents with iam:AWSServiceName lambda.amazonaws.com",
        |p, _| {
            at(p, "TheRoleAStoppingAlarmNeeds")["Condition"]["StringEquals"]["iam:AWSServiceName"] =
                json!(["events.amazonaws.com", "lambda.amazonaws.com"]);
        },
    ),
    // The Deny.
    ("There are 0 Deny statements, not one", |p, _| {
        let all = p["Statement"].as_array_mut().unwrap();
        all.retain(|s| s["Effect"] != "Deny");
    }),
    (
        "Not refused: iam:PutRolePolicy on arn:aws:iam::000000000000:role/agentspace-run-command with",
        |p, _| at(p, "NeverAgentspacesOwnTwoRoles")["Resource"] = json!(NEVER[1]),
    ),
    (
        "Not refused: iam:PutRolePolicy on arn:aws:iam::000000000000:role/agentspace-stacks with",
        |p, _| at(p, "NeverAgentspacesOwnTwoRoles")["Resource"] = json!(NEVER[0]),
    ),
    (
        "NeverAgentspacesOwnTwoRoles: the Deny is not of iam:* on agentspace's own two roles alone",
        |p, _| at(p, "NeverAgentspacesOwnTwoRoles")["Action"] = json!("iam:PutRolePolicy"),
    ),
    // The size.
    ("characters, too many for a role", |p, _| {
        at(p, "Stacks")["Sid"] = json!("S".repeat(MOST));
    }),
];

/// Each altered copy gives a problem that no other gives as its own, and the files as they are none.
#[test]
fn each_altered_copy_gives_its_own_problem() {
    for (n, (wanted, alter)) in ALTERED.iter().enumerate() {
        let (mut policy, mut templates) = (policy(), templates());
        alter(&mut policy, &mut templates);
        let mut problems = needs(&policy, &templates);
        problems.extend(limits(&policy));
        assert!(
            problems.iter().any(|p| p.contains(wanted)),
            "{wanted}\n{problems:#?}"
        );
        assert!(
            ALTERED[..n].iter().all(|(other, _)| other != wanted),
            "{wanted} stands twice"
        );
    }
    assert!(ALTERED.len() >= 15);
}

/// The matching that both checks stand on.
#[test]
fn a_pattern_fits_as_iam_reads_it() {
    for (pattern, text, wanted) in [
        ("agentspace-*", "agentspace-", true),
        ("agentspace-*", "agentspace-host-demo", true),
        ("agentspace-*", "agentspace", false),
        ("agentspace-*", "my-agentspace-host", false),
        ("a*c*e", "abcde", true),
        ("a*c*e", "abcdef", false),
        ("a?c", "abc", true),
        ("a?c", "ac", false),
        ("*", "", true),
        ("abc", "abcd", false),
    ] {
        assert_eq!(fits(pattern, text), wanted, "{pattern} {text}");
    }
}

/// Terry's own IAM user alone may take the role, as it alone may take the Run Command role.
#[test]
fn the_trust_is_the_run_command_roles() {
    let trust: Value = serde_json::from_str(&text(TRUST)).unwrap();
    assert_eq!(
        trust,
        json!({
            "Version": "2012-10-17",
            "Statement": [{
                "Effect": "Allow",
                "Principal": {"AWS": "arn:aws:iam::<account-id>:user/<user-name>"},
                "Action": "sts:AssumeRole"
            }]
        })
    );
    let other: Value = serde_json::from_str(&text("run-command-role-trust.json")).unwrap();
    assert_eq!(trust, other);
}

/// The repository is public: the files hold placeholders, and no account's ID.
#[test]
fn the_files_hold_placeholders_and_no_account_id() {
    for (name, placeholders) in [
        (POLICY, &["<account-id>"][..]),
        (TRUST, &["<account-id>", "<user-name>"][..]),
    ] {
        let text = text(name);
        for placeholder in placeholders {
            assert!(text.contains(placeholder), "{name} holds {placeholder}");
        }
        let mut left = text.clone();
        for placeholder in placeholders {
            left = left.replace(placeholder, "");
        }
        assert!(!left.contains(['<', '>']), "{name} has another placeholder");
        let mut digits = 0;
        for c in text.chars() {
            digits = if c.is_ascii_digit() { digits + 1 } else { 0 };
            assert!(digits < 12, "{name} holds an account's ID");
        }
    }
}
