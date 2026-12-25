//! The requests stack's template, `infra/agentspace-requests.yaml` (D197, K1 to K3; D204, F1;
//! docs/operator.md, Requests to the keeper; E1.14-T01-S05, #0526; E1.14-T02-S05, #0538).
//!
//! RFC 2119 keywords, and the capitals are load-bearing. Every check is a text check of the template
//! as it is in the repository: no CloudFormation, no AWS and no program is run.
//!
//! - **Its resources MUST be exactly the four below**: the topic, the queue, the queue's policy and
//!   the subscription. Comments and blank lines are free.
//! - **The topic and the queue MUST be FIFO**, with content-based deduplication off and names that
//!   end in `.fifo`. The four resources hold it so.
//! - **It MUST hold no ID**: no run of 12 digits, no parameter and no output.
//! - **The names in it MUST be the ones the hosts use**: the role's topic in `infra/agentspace.yaml`.

mod template_support;

use std::fs;
use std::path::PathBuf;

use template_support::*;

fn requests() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("infra")
        .join("agentspace-requests.yaml");
    normalized(&fs::read_to_string(path).expect("The requests template is in the repository"))
}

/// Everything from `Resources:` to the end of the file, without comments and blank lines.
const RESOURCES: &str = "Resources:
  Topic:
    Type: AWS::SNS::Topic
    Properties:
      TopicName: agentspace-requests.fifo
      FifoTopic: true
      ContentBasedDeduplication: false
      Tags:
        - { Key: project, Value: agentspace }
  Queue:
    Type: AWS::SQS::Queue
    Properties:
      QueueName: agentspace-requests.fifo
      FifoQueue: true
      ContentBasedDeduplication: false
      MessageRetentionPeriod: 1209600
      ReceiveMessageWaitTimeSeconds: 20
      SqsManagedSseEnabled: true
      Tags:
        - { Key: project, Value: agentspace }
  QueuePolicy:
    Type: AWS::SQS::QueuePolicy
    Properties:
      Queues: [!Ref Queue]
      PolicyDocument:
        Version: \"2012-10-17\"
        Statement:
          - Effect: Allow
            Principal: { Service: sns.amazonaws.com }
            Action: sqs:SendMessage
            Resource: !GetAtt Queue.Arn
            Condition:
              ArnEquals:
                aws:SourceArn: !Ref Topic
  Subscription:
    Type: AWS::SNS::Subscription
    Properties:
      TopicArn: !Ref Topic
      Protocol: sqs
      Endpoint: !GetAtt Queue.Arn
      RawMessageDelivery: true";

/// The template's check. A failure for an ID never prints it.
fn check_requests(t: &str) -> Result<(), String> {
    let mut run = 0;
    for ch in t.chars() {
        run = if ch.is_ascii_digit() { run + 1 } else { 0 };
        if run == 12 {
            return Err("The template holds a run of 12 digits, an account ID's form".to_string());
        }
    }
    let lines: Vec<&str> = t
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .collect();
    let keys: Vec<&str> = lines
        .iter()
        .filter(|l| indent(l) == 0)
        .filter_map(|l| l.split(':').next())
        .collect();
    let want_keys = ["AWSTemplateFormatVersion", "Description", "Resources"];
    if keys != want_keys {
        return Err(format!(
            "The template's sections are {keys:?}, not {want_keys:?}"
        ));
    }
    let at = lines
        .iter()
        .position(|l| *l == "Resources:")
        .ok_or("The template has no Resources")?;
    let want: Vec<&str> = RESOURCES.lines().collect();
    if lines[at..] != want {
        let same = lines[at..]
            .iter()
            .zip(&want)
            .take_while(|(a, b)| a == b)
            .count();
        return Err(format!(
            "The resources differ from their line {} on: {:?} where {:?} MUST be",
            same + 1,
            lines[at..].get(same),
            want.get(same)
        ));
    }
    Ok(())
}

#[test]
fn the_requests_template_is_exactly_the_topic_the_queue_its_policy_and_the_subscription() {
    assert_eq!(check_requests(&requests()), Ok(()));
}

#[test]
fn the_requests_check_refuses_each_planted_fault() {
    let t = requests();
    let statement =
        "          - Effect: Allow\n            Principal: { Service: sns.amazonaws.com }\n";
    let condition = "            Condition:\n              ArnEquals:\n                aws:SourceArn: !Ref Topic\n";
    let plants = [
        (
            "a message kept 4 days",
            "MessageRetentionPeriod: 1209600",
            t.replace(
                "MessageRetentionPeriod: 1209600",
                "MessageRetentionPeriod: 345600",
            ),
        ),
        (
            "no long poll",
            "ReceiveMessageWaitTimeSeconds: 20",
            t.replace("      ReceiveMessageWaitTimeSeconds: 20\n", ""),
        ),
        (
            "a queue with no encryption",
            "SqsManagedSseEnabled: true",
            t.replace("SqsManagedSseEnabled: true", "SqsManagedSseEnabled: false"),
        ),
        (
            "SNS's envelope around the message",
            "RawMessageDelivery: true",
            t.replace("RawMessageDelivery: true", "RawMessageDelivery: false"),
        ),
        (
            "raw delivery left out",
            "RawMessageDelivery: true",
            t.replace("      RawMessageDelivery: true\n", ""),
        ),
        (
            "any principal",
            "Principal: { Service: sns.amazonaws.com }",
            t.replace("Principal: { Service: sns.amazonaws.com }", "Principal: \"*\""),
        ),
        (
            "the hosts' service as a second principal",
            "Principal: { Service: sns.amazonaws.com }",
            t.replace(
                "Service: sns.amazonaws.com",
                "Service: [sns.amazonaws.com, ec2.amazonaws.com]",
            ),
        ),
        (
            "no condition",
            "Condition:",
            t.replace(condition, ""),
        ),
        (
            "a condition any topic meets",
            "aws:SourceArn: !Ref Topic",
            t.replace("aws:SourceArn: !Ref Topic", "aws:SourceArn: \"*\""),
        ),
        (
            "a second action",
            "Action: sqs:SendMessage",
            t.replace(
                "Action: sqs:SendMessage",
                "Action: [sqs:SendMessage, sqs:ReceiveMessage]",
            ),
        ),
        (
            "a second statement",
            "Principal: { Service: sns.amazonaws.com }",
            t.replace(
                statement,
                &format!(
                    "          - Effect: Allow\n            Principal: \"*\"\n            Action: sqs:ReceiveMessage\n            Resource: !GetAtt Queue.Arn\n{statement}"
                ),
            ),
        ),
        (
            "another topic name",
            "TopicName: agentspace-requests.fifo",
            t.replace(
                "TopicName: agentspace-requests.fifo",
                "TopicName: agentspace-requests-2.fifo",
            ),
        ),
        (
            "the topic's name without .fifo",
            "TopicName: agentspace-requests.fifo",
            t.replace(
                "TopicName: agentspace-requests.fifo",
                "TopicName: agentspace-requests",
            ),
        ),
        (
            "the queue's name without .fifo",
            "QueueName: agentspace-requests.fifo",
            t.replace(
                "QueueName: agentspace-requests.fifo",
                "QueueName: agentspace-requests",
            ),
        ),
        (
            "a standard topic",
            "FifoTopic: true",
            t.replace("FifoTopic: true", "FifoTopic: false"),
        ),
        (
            "a topic that does not say it is FIFO",
            "FifoTopic: true",
            t.replace("      FifoTopic: true\n", ""),
        ),
        (
            "a standard queue",
            "FifoQueue: true",
            t.replace("FifoQueue: true", "FifoQueue: false"),
        ),
        (
            "a queue that does not say it is FIFO",
            "FifoQueue: true",
            t.replace("      FifoQueue: true\n", ""),
        ),
        (
            "a topic that drops by content",
            "ContentBasedDeduplication: false",
            t.replace(
                "FifoTopic: true\n      ContentBasedDeduplication: false",
                "FifoTopic: true\n      ContentBasedDeduplication: true",
            ),
        ),
        (
            "a queue that drops by content",
            "ContentBasedDeduplication: false",
            t.replace(
                "FifoQueue: true\n      ContentBasedDeduplication: false",
                "FifoQueue: true\n      ContentBasedDeduplication: true",
            ),
        ),
        (
            "a tag dropped",
            "Tags:",
            t.replacen(
                "      Tags:\n        - { Key: project, Value: agentspace }\n",
                "",
                1,
            ),
        ),
        (
            "an output",
            "sections",
            format!("{t}\nOutputs:\n  QueueUrl:\n    Value: !Ref Queue\n"),
        ),
        (
            "a parameter",
            "sections",
            t.replace(
                "\nResources:\n",
                "\nParameters:\n  Account:\n    Type: String\n\nResources:\n",
            ),
        ),
        (
            "an account ID in a comment",
            "12 digits",
            // AWS's documented example account, never a real one.
            t.replacen("# - ", "# - 123456789012 ", 1),
        ),
    ];
    for (what, why, planted) in plants {
        assert!(planted != t, "The plant {what} MUST change the template");
        // A plant in the resources is refused at the line that MUST be there, `why`.
        let at = format!(" {why}\") MUST be");
        assert!(
            check_requests(&planted).is_err_and(|e| match why {
                "sections" => e.starts_with("The template's sections are"),
                "12 digits" => e.starts_with("The template holds a run of 12 digits"),
                _ => e.starts_with("The resources differ") && e.ends_with(&at),
            }),
            "The requests check MUST refuse {what}, for its own reason"
        );
    }
}

/// The role's topic check: the topic a host's role may publish to is the one this stack makes, the
/// same name, in us-east-2. `host` is the host template's text and `requests` this stack's.
fn check_role_topic(host: &str, requests: &str) -> Result<(), String> {
    let name = requests
        .lines()
        .find_map(|l| l.trim().strip_prefix("TopicName: "))
        .ok_or("The topic has no name")?;
    let want = format!("Resource: !Sub arn:aws:sns:us-east-2:${{AWS::AccountId}}:{name}");
    match host.lines().filter(|l| l.trim() == want).count() {
        1 => Ok(()),
        n => Err(format!(
            "The host template's role names the topic {name} {n} times, not once"
        )),
    }
}

#[test]
fn the_hosts_role_names_this_stacks_topic() {
    assert_eq!(check_role_topic(&template(), &requests()), Ok(()));
}

#[test]
fn the_role_topic_check_refuses_each_planted_name() {
    let (host, stack) = (template(), requests());
    let plants = [
        (
            "a role that names the old topic",
            host.replace(":agentspace-requests.fifo", ":agentspace-requests"),
            stack.clone(),
        ),
        (
            "a stack whose topic has another name",
            host.clone(),
            stack.replace(
                "TopicName: agentspace-requests.fifo",
                "TopicName: agentspace-requests-2.fifo",
            ),
        ),
    ];
    for (what, planted_host, planted_stack) in plants {
        assert!(
            planted_host != host || planted_stack != stack,
            "The plant {what} MUST change a template"
        );
        assert!(
            check_role_topic(&planted_host, &planted_stack)
                .is_err_and(|e| e.ends_with(" 0 times, not once")),
            "The role's topic check MUST refuse {what}"
        );
    }
}
