//! AWS's reason for a provisioning run's failed stack deploy (docs/decisions.md, D193 X6;
//! docs/operator.md, provision, step 4): a resize or a start past the account's vCPU limit, or for
//! which AWS has no host free, says so in the stack's events alone, never in what
//! `cloudformation deploy` prints. A refusal can be in either (D215 R1).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **Only a provisioning run reads it**, once after each of its step 4's `cloudformation deploy`
//!   calls that failed with AWS's own refusal; a person's `deploy` MUST NOT make the call.
//! - **The read is best effort.** A call that fails, or an answer that is not of its form, gives no
//!   reason and MUST NOT change the run's failure.
//! - **The run acts on two reasons alone, that AWS refused the stack** ([`mod@crate::stack_refusal`];
//!   D215 R1) **and that it has no host free** ([`mod@crate::capacity`]; D206 W7); every other is only
//!   logged.
//! - **The reason is the oldest `_FAILED` event's with one**, among those of the operation: the
//!   events newer than the stack's own `CREATE_IN_PROGRESS` or `UPDATE_IN_PROGRESS`, which began it.
//! - **With no such event, a refusal on the stack's own event that begins its rollback is the reason**, and
//!   any other text there MUST NOT be: it names what failed, and not why. A creation refused before its
//!   first resource has no `_FAILED` event at all: met on 2026-12-25 for a new host's stack, whose own
//!   `ROLLBACK_IN_PROGRESS` said `AccessDenied. User doesn't have permission to call ec2:DescribeSubnets.
//!   Rollback requested by user.` **That an update's `UPDATE_ROLLBACK_IN_PROGRESS` says it so was not met.**
//! - **With that beginning event not within what was read, there MUST be no reason**, since the
//!   events read could then be an older operation's too.
//! - **The beginning event MUST be no older than 60 seconds before the run started its deploy**, by
//!   the run's own wall clock: a deploy refused before its change set runs adds no event, so the
//!   newest beginning event is then an older operation's. The 60 seconds allow for the difference
//!   between the two clocks. A `Timestamp` that is older, missing or not of its form gives no
//!   reason. **They are for what is told alone**: a stack is removed only when its creation began no
//!   earlier than the deploy, with no allowance ([`FailedOperation::began_since`]; D206 W7a).

use std::time::{Duration, SystemTime};

use agentspace_box::{nanos_since_epoch, parse_aws_time};
use agentspace_operator_api::{Aws, Call, Output};
use serde_json::Value;

use crate::stack_refusal::is_stack_refusal;

/// How long before the run started its deploy the event that began the operation MAY be stamped,
/// for the difference between the run's clock and AWS's.
const CLOCK_DIFFERENCE: Duration = Duration::from_secs(60);

/// The call's arguments after the stack's name. **agentspace-run gives no AWS call a time limit**,
/// so this one passes the AWS CLI's own, and the newest 100 events are all it reads.
const LIMITS: [&str; 6] = [
    "--max-items",
    "100",
    "--cli-connect-timeout",
    "5",
    "--cli-read-timeout",
    "10",
];

/// What the events say of an operation that failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FailedOperation {
    /// Why it failed, in AWS's words.
    pub reason: String,
    /// The stack's ID, when the operation is the stack's creation. **It MUST NOT be logged or
    /// printed.**
    pub created: Option<String>,
    /// Whether it began no earlier than the run started its deploy, by the run's own wall clock and with
    /// no allowance for its difference from AWS's. One that did not can be somebody else's.
    pub began_since: bool,
    /// Whether the stack's own newest event is `UPDATE_ROLLBACK_FAILED`, which only a person can put
    /// right.
    pub rollback_failed: bool,
}

/// One `cloudformation describe-stack-events --stack-name <stack>` (JSON) in `region`, the region
/// the failed deploy acted in, read by [`failed_operation`] with `started`, the time the run started
/// that deploy. `None` when the call fails, its answer has no reason, or it is not of its form.
pub(crate) fn read(
    aws: &dyn Aws,
    region: &str,
    stack: &str,
    started: SystemTime,
) -> Option<FailedOperation> {
    let mut args = vec!["--stack-name", stack];
    args.extend(LIMITS);
    let answer = aws
        .call(&Call {
            region,
            service: "cloudformation",
            operation: "describe-stack-events",
            args: &args,
            output: Output::Json,
        })
        .ok()?;
    failed_operation(&answer, started)
}

/// The operation of the deploy started at `started`, which failed, from `describe-stack-events`'
/// answer, whose `StackEvents` are newest first. Its reason is the `ResourceStatusReason` of the oldest
/// event of the operation whose `ResourceStatus` ends `_FAILED` and that has a non-empty one, or with none the
/// refusal ([`is_stack_refusal`]) on the stack's own event that began its rollback. `None` when no
/// event qualifies, when the event that began the operation is not in the answer or is not of this
/// deploy ([`is_since`]), and when `StackEvents` is no list or an event up to that one has no
/// `ResourceStatus`. The reading stops at the first beginning event and never goes on to an older
/// one.
pub(crate) fn failed_operation(answer: &Value, started: SystemTime) -> Option<FailedOperation> {
    let mut oldest = None;
    let mut rolled_back = None;
    let mut newest_own = None;
    for event in answer.get("StackEvents")?.as_array()? {
        let status = member(event, "ResourceStatus")?;
        if is_the_stacks_own(event) {
            newest_own.get_or_insert(status);
            if matches!(status, "CREATE_IN_PROGRESS" | "UPDATE_IN_PROGRESS") {
                let reason = oldest
                    .or(rolled_back)
                    .filter(|_| is_since(event, started, CLOCK_DIFFERENCE))?;
                let created = member(event, "StackId").filter(|_| status == "CREATE_IN_PROGRESS");
                return Some(FailedOperation {
                    reason: String::from(reason),
                    created: created.map(str::to_string),
                    began_since: is_since(event, started, Duration::ZERO),
                    rollback_failed: newest_own == Some("UPDATE_ROLLBACK_FAILED"),
                });
            }
            if matches!(
                status,
                "ROLLBACK_IN_PROGRESS" | "UPDATE_ROLLBACK_IN_PROGRESS"
            ) {
                rolled_back = member(event, "ResourceStatusReason").filter(|r| is_stack_refusal(r));
            }
        }
        if status.ends_with("_FAILED")
            && let Some(reason) = member(event, "ResourceStatusReason")
            && !reason.is_empty()
        {
            oldest = Some(reason);
        }
    }
    None
}

/// Whether `event` is the stack's own: one of type `AWS::CloudFormation::Stack` whose
/// `PhysicalResourceId` is its `StackId`; a nested stack's is not. Its own `CREATE_IN_PROGRESS` or
/// `UPDATE_IN_PROGRESS` begins an operation, and a rollback's statuses begin none.
fn is_the_stacks_own(event: &Value) -> bool {
    member(event, "ResourceType") == Some("AWS::CloudFormation::Stack")
        && member(event, "StackId").is_some()
        && member(event, "PhysicalResourceId") == member(event, "StackId")
}

/// Whether `event`'s `Timestamp` is no earlier than `allowed` before `started`. One that is missing,
/// no string or not of the AWS CLI's form is not.
fn is_since(event: &Value, started: SystemTime, allowed: Duration) -> bool {
    let earliest = nanos_since_epoch(started) - allowed.as_nanos() as i128;
    member(event, "Timestamp")
        .and_then(parse_aws_time)
        .is_some_and(|at| at >= earliest)
}

/// The string member `name` of `event`, or `None`.
fn member<'a>(event: &'a Value, name: &str) -> Option<&'a str> {
    event.get(name).and_then(Value::as_str)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A made-up stack ID in AWS's shape, and a nested stack's.
    const STACK_ID: &str = "arn:aws:cloudformation:us-east-2:000000000000:stack/agentspace-host-example/00000000-0000-0000-0000-000000000000";
    const NESTED_ID: &str = "arn:aws:cloudformation:us-east-2:000000000000:stack/agentspace-host-example-nested/00000000-0000-0000-0000-000000000001";

    /// The reason AWS gives for a resize past the account's vCPU limit (made-up request ID).
    const VCPU: &str = "You have requested more vCPU capacity than your current vCPU limit of 32 allows for the instance bucket that the specified instance type belongs to. (Service: Ec2, Status Code: 400, Request ID: 00000000-0000-0000-0000-000000000000)";

    /// The stack's own event.
    fn stack(status: &str, reason: Option<&str>) -> Value {
        event("AWS::CloudFormation::Stack", STACK_ID, status, reason)
    }

    /// The instance's event.
    fn instance(status: &str, reason: Option<&str>) -> Value {
        event("AWS::EC2::Instance", "i-0a0a0a0a0a0a0a0a0", status, reason)
    }

    /// When the run of these tests started its deploy, and the time of its operation's events.
    const STARTED: &str = "2026-12-24T17:12:34+00:00";
    const AFTER: &str = "2026-12-24T17:12:35.123000+00:00";

    fn started() -> SystemTime {
        let nanos = parse_aws_time(STARTED).unwrap();
        SystemTime::UNIX_EPOCH + Duration::from_nanos(u64::try_from(nanos).unwrap())
    }

    fn event(kind: &str, physical: &str, status: &str, reason: Option<&str>) -> Value {
        let mut event = json!({
            "Timestamp": AFTER,
            "StackId": STACK_ID,
            "ResourceType": kind,
            "PhysicalResourceId": physical,
            "ResourceStatus": status,
        });
        if let Some(reason) = reason {
            event["ResourceStatusReason"] = json!(reason);
        }
        event
    }

    /// The reason in an answer of `events`, newest first.
    fn of(events: &[Value]) -> Option<String> {
        failed_operation(&json!({ "StackEvents": events }), started()).map(|o| o.reason)
    }

    /// The events of a failed update whose beginning event's `Timestamp` is `timestamp`, `None` for
    /// an event with none, and an older operation's failure after it.
    fn begun_at(timestamp: Option<Value>) -> Vec<Value> {
        let mut begun = stack("UPDATE_IN_PROGRESS", None);
        match timestamp {
            Some(timestamp) => begun["Timestamp"] = timestamp,
            None => {
                begun.as_object_mut().unwrap().remove("Timestamp");
            }
        }
        vec![
            instance("UPDATE_FAILED", Some(VCPU)),
            begun,
            stack("UPDATE_ROLLBACK_COMPLETE", None),
            instance("UPDATE_FAILED", Some("An older operation's reason")),
            stack("UPDATE_IN_PROGRESS", None),
        ]
    }

    #[test]
    fn a_creations_first_failure_is_taken_over_the_cancellations_after_it() {
        let events = [
            stack("ROLLBACK_COMPLETE", None),
            stack(
                "ROLLBACK_IN_PROGRESS",
                Some("The following resource(s) failed to create: [Instance]."),
            ),
            event(
                "AWS::IAM::Role",
                "role",
                "CREATE_FAILED",
                Some("Resource creation cancelled"),
            ),
            instance("CREATE_FAILED", Some(VCPU)),
            instance("CREATE_IN_PROGRESS", None),
            stack("CREATE_IN_PROGRESS", Some("User Initiated")),
            stack("REVIEW_IN_PROGRESS", Some("User Initiated")),
        ];
        assert_eq!(of(&events).as_deref(), Some(VCPU));
    }

    /// D206 W7: a creation gives the stack's ID and an update none, whatever its events say of it; and
    /// a rollback that failed is told by the stack's own newest event alone.
    #[test]
    fn an_operation_says_whether_it_is_a_creation_and_whether_its_rollback_failed() {
        let of = |newest: &[Value], begun: &str| {
            let mut events = newest.to_vec();
            events.push(instance("CREATE_FAILED", Some(VCPU)));
            events.push(stack(begun, None));
            let found = failed_operation(&json!({ "StackEvents": events }), started()).unwrap();
            (found.created, found.rollback_failed)
        };
        let id = Some(STACK_ID.to_string());
        let done = [stack("ROLLBACK_COMPLETE", None)];
        assert_eq!(of(&done, "CREATE_IN_PROGRESS"), (id, false));
        let done = [stack("UPDATE_ROLLBACK_COMPLETE", None)];
        assert_eq!(of(&done, "UPDATE_IN_PROGRESS"), (None, false));
        let failed = stack("UPDATE_ROLLBACK_FAILED", None);
        assert_eq!(
            of(std::slice::from_ref(&failed), "UPDATE_IN_PROGRESS"),
            (None, true)
        );
        // Another resource's event may be newer, and a rollback that has gone on since is no failure.
        let newer = instance("UPDATE_FAILED", None);
        assert_eq!(
            of(&[newer, failed.clone()], "UPDATE_IN_PROGRESS"),
            (None, true)
        );
        let since = stack("UPDATE_ROLLBACK_COMPLETE", None);
        assert_eq!(of(&[since, failed], "UPDATE_IN_PROGRESS"), (None, false));
        let nested = event(
            "AWS::CloudFormation::Stack",
            NESTED_ID,
            "UPDATE_ROLLBACK_FAILED",
            None,
        );
        assert_eq!(of(&[nested], "UPDATE_IN_PROGRESS"), (None, false));
    }

    /// D206 W7a: a creation stamped within the 60 seconds before the deploy gives its reason and is not
    /// told as begun since; one at the deploy's very time is.
    #[test]
    fn a_creation_from_before_the_deploy_is_not_told_as_begun_since() {
        for (timestamp, since) in [
            (STARTED, true),
            (AFTER, true),
            ("2026-12-24T17:12:33.999000+00:00", false),
            ("2026-12-24T17:11:34+00:00", false),
        ] {
            let mut begun = stack("CREATE_IN_PROGRESS", None);
            begun["Timestamp"] = json!(timestamp);
            let events = [instance("CREATE_FAILED", Some(VCPU)), begun];
            let found = failed_operation(&json!({ "StackEvents": events }), started()).unwrap();
            assert_eq!(found.reason, VCPU, "{timestamp}");
            assert_eq!(found.began_since, since, "{timestamp}");
        }
    }

    /// The two texts met on 2026-12-25: a resource's, and the one on a stack's own rollback event.
    const TOKEN: &str = "The security token included in the request is invalid";
    const DENIED: &str = "AccessDenied. User doesn't have permission to call ec2:DescribeSubnets. Rollback requested by user.";

    /// The events of the `agentspace-requests` stack AWS refused on 2026-12-25, as they were: each
    /// resource's own reason is taken over the rollback's, which names them alone.
    #[test]
    fn a_creation_refused_at_its_resources_gives_the_resources_reason() {
        let failed = |kind: &str| event(kind, "", "CREATE_FAILED", Some(TOKEN));
        let events = [
            stack("ROLLBACK_COMPLETE", None),
            stack(
                "ROLLBACK_IN_PROGRESS",
                Some(
                    "The following resource(s) failed to create: [Queue, Topic]. Rollback requested by user.",
                ),
            ),
            failed("AWS::SQS::Queue"),
            failed("AWS::SNS::Topic"),
            stack("CREATE_IN_PROGRESS", Some("User Initiated")),
            stack("REVIEW_IN_PROGRESS", Some("User Initiated")),
        ];
        assert_eq!(of(&events).as_deref(), Some(TOKEN));
    }

    /// The events of a new host's stack AWS refused on 2026-12-25, as they were: none is a `_FAILED` one,
    /// and the refusal is on the stack's own rollback event. An update's is read the same way, which was
    /// not met.
    #[test]
    fn a_refusal_on_the_stacks_own_rollback_is_the_reason_when_nothing_failed() {
        let events = [
            stack("ROLLBACK_COMPLETE", None),
            stack("ROLLBACK_IN_PROGRESS", Some(DENIED)),
            stack("CREATE_IN_PROGRESS", Some("User Initiated")),
            stack("REVIEW_IN_PROGRESS", Some("User Initiated")),
        ];
        let found = failed_operation(&json!({ "StackEvents": events }), started()).unwrap();
        assert_eq!(
            (found.reason.as_str(), found.created.as_deref()),
            (DENIED, Some(STACK_ID))
        );
        let events = [
            stack("UPDATE_ROLLBACK_COMPLETE", None),
            stack("UPDATE_ROLLBACK_IN_PROGRESS", Some(DENIED)),
            stack("UPDATE_IN_PROGRESS", Some("User Initiated")),
        ];
        assert_eq!(of(&events).as_deref(), Some(DENIED));
    }

    /// Any other text on that event is no reason, nor is a refusal on a nested stack's, on another event of
    /// the stack's own or on an older operation's; and a failed event's reason is taken first.
    #[test]
    fn nothing_else_on_a_rollback_event_is_a_reason() {
        let begun = || stack("CREATE_IN_PROGRESS", Some("User Initiated"));
        let rollback = |reason| stack("ROLLBACK_IN_PROGRESS", Some(reason));
        for text in [
            "The following resource(s) failed to create: [Instance]. Rollback requested by user.",
            VCPU,
            "",
        ] {
            assert_eq!(of(&[rollback(text), begun()]), None, "{text}");
        }
        let nested = event(
            "AWS::CloudFormation::Stack",
            NESTED_ID,
            "ROLLBACK_IN_PROGRESS",
            Some(DENIED),
        );
        assert_eq!(of(&[nested, begun()]), None);
        let complete = stack("ROLLBACK_COMPLETE", Some(DENIED));
        assert_eq!(of(&[complete, begun()]), None);
        assert_eq!(of(&[begun(), rollback(DENIED), begun()]), None);
        let failed = instance("CREATE_FAILED", Some(VCPU));
        let events = [rollback(DENIED), failed, begun()];
        assert_eq!(of(&events).as_deref(), Some(VCPU));
        // With no beginning event read there is still none.
        assert_eq!(of(&[rollback(DENIED)]), None);
    }

    #[test]
    fn an_updates_failure_is_taken_past_the_rollbacks_events() {
        let events = [
            stack("UPDATE_ROLLBACK_COMPLETE", None),
            instance("UPDATE_COMPLETE", None),
            stack("UPDATE_ROLLBACK_IN_PROGRESS", Some("The update failed.")),
            stack(
                "UPDATE_FAILED",
                Some("The following resource(s) failed to update: [Instance]."),
            ),
            instance("UPDATE_FAILED", Some(VCPU)),
            instance("UPDATE_IN_PROGRESS", None),
            stack("UPDATE_IN_PROGRESS", Some("User Initiated")),
        ];
        assert_eq!(of(&events).as_deref(), Some(VCPU));
    }

    #[test]
    fn an_older_operations_failure_is_never_taken() {
        // This operation failed with no reason of its own; the one before it has one.
        let events = [
            instance("UPDATE_FAILED", None),
            stack("UPDATE_IN_PROGRESS", None),
            stack("UPDATE_ROLLBACK_COMPLETE", None),
            instance("UPDATE_FAILED", Some("An older operation's reason")),
            stack("UPDATE_IN_PROGRESS", None),
        ];
        assert_eq!(of(&events), None);
    }

    #[test]
    fn with_no_beginning_event_within_what_was_read_there_is_no_reason() {
        let events = [
            stack("UPDATE_ROLLBACK_IN_PROGRESS", None),
            instance("UPDATE_FAILED", Some(VCPU)),
            instance("UPDATE_IN_PROGRESS", None),
        ];
        assert_eq!(of(&events), None);
        // A rollback of the stack begins no operation, with its own status or with a creation's.
        for status in ["ROLLBACK_IN_PROGRESS", "UPDATE_ROLLBACK_IN_PROGRESS"] {
            let events = [instance("CREATE_FAILED", Some(VCPU)), stack(status, None)];
            assert_eq!(of(&events), None, "{status}");
        }
    }

    #[test]
    fn a_nested_or_another_resources_beginning_is_not_the_stacks() {
        for other in [
            // A nested stack's own event: the parent's `StackId`, its own physical ID.
            event(
                "AWS::CloudFormation::Stack",
                NESTED_ID,
                "CREATE_IN_PROGRESS",
                None,
            ),
            instance("UPDATE_IN_PROGRESS", None),
            // Another resource whose physical ID is the stack's: its type says it is not.
            event("AWS::EC2::Instance", STACK_ID, "UPDATE_IN_PROGRESS", None),
        ] {
            // Alone, it ends nothing.
            let events = [instance("CREATE_FAILED", Some(VCPU)), other.clone()];
            assert_eq!(of(&events), None, "{other}");
            // With the stack's own beginning further on, the failure before that one is read.
            let events = [
                instance("CREATE_FAILED", Some("Newer")),
                other,
                instance("CREATE_FAILED", Some(VCPU)),
                stack("CREATE_IN_PROGRESS", None),
            ];
            assert_eq!(of(&events).as_deref(), Some(VCPU));
        }
    }

    #[test]
    fn a_failed_event_with_no_reason_or_an_empty_one_is_passed_over() {
        let events = [
            instance("UPDATE_FAILED", Some(VCPU)),
            instance("UPDATE_FAILED", Some("")),
            instance("UPDATE_FAILED", None),
            stack("UPDATE_IN_PROGRESS", None),
        ];
        assert_eq!(of(&events).as_deref(), Some(VCPU));
        assert_eq!(of(&events[1..]), None);
        // A reason on an event that did not fail is none.
        let events = [
            instance("UPDATE_COMPLETE", Some("Not a failure")),
            stack("UPDATE_IN_PROGRESS", None),
        ];
        assert_eq!(of(&events), None);
    }

    #[test]
    fn an_empty_list_or_a_malformed_answer_gives_no_reason() {
        assert_eq!(of(&[]), None);
        for answer in [
            Value::Null,
            json!({}),
            json!([]),
            json!({"StackEvents": null}),
            json!({"StackEvents": {}}),
            json!({"StackEvents": "none"}),
            json!({"StackEvents": [null, stack("UPDATE_IN_PROGRESS", None)]}),
            json!({"StackEvents": [
                {"ResourceStatus": 7},
                instance("UPDATE_FAILED", Some(VCPU)),
                stack("UPDATE_IN_PROGRESS", None),
            ]}),
            // A reason that is no string is none.
            json!({"StackEvents": [
                {"ResourceStatus": "UPDATE_FAILED", "ResourceStatusReason": 7},
                stack("UPDATE_IN_PROGRESS", None),
            ]}),
            // An event with no `StackId` is not the stack's own.
            json!({"StackEvents": [
                instance("UPDATE_FAILED", Some(VCPU)),
                {"ResourceStatus": "UPDATE_IN_PROGRESS", "ResourceType": "AWS::CloudFormation::Stack",
                 "Timestamp": AFTER},
            ]}),
        ] {
            assert_eq!(failed_operation(&answer, started()), None, "{answer}");
        }
    }

    #[test]
    fn an_operation_begun_over_60_seconds_before_the_deploy_gives_no_reason() {
        // 61 seconds before the start, and the operation after it has a failure with a reason. The
        // reading stops there: the older operation's beginning, stamped as this one's, is not used.
        for at in [
            "2026-12-24T17:11:33+00:00",
            "2026-12-24T17:11:33.999999+00:00",
            "2026-12-24T11:12:34.123000+00:00",
        ] {
            assert_eq!(of(&begun_at(Some(json!(at)))), None, "{at}");
        }
        // Exactly 60 seconds before still counts, in each form the AWS CLI prints.
        for at in [
            "2026-12-24T17:11:34+00:00",
            "2026-12-24T17:11:34.000000+00:00",
            "2026-12-24T17:11:34.000Z",
            "2026-12-24T09:11:34-08:00",
            AFTER,
        ] {
            assert_eq!(
                of(&begun_at(Some(json!(at)))).as_deref(),
                Some(VCPU),
                "{at}"
            );
        }
    }

    #[test]
    fn a_beginning_event_with_no_timestamp_of_its_form_gives_no_reason() {
        for at in [
            None,
            Some(Value::Null),
            Some(json!(1_798_132_355)),
            Some(json!("")),
            Some(json!("2026-12-24T17:12:35")),
            Some(json!("yesterday")),
        ] {
            let what = format!("{at:?}");
            assert_eq!(of(&begun_at(at)), None, "{what}");
        }
    }

    #[test]
    fn a_reasons_control_characters_are_left_for_the_log_to_mask() {
        let events = [
            instance("UPDATE_FAILED", Some("A\r\nB\tC")),
            stack("UPDATE_IN_PROGRESS", None),
        ];
        assert_eq!(of(&events).as_deref(), Some("A\r\nB\tC"));
        assert_eq!(crate::provision::log_reason("A\r\nB\tC"), "A??B?C");
    }

    /// One call, in the region given, with the call's own time limit after its other arguments; a
    /// call that fails gives no reason.
    #[test]
    fn the_read_is_one_call_with_its_limits() {
        struct Answers(
            std::cell::RefCell<Vec<String>>,
            Result<Value, agentspace_operator_api::AwsError>,
        );
        impl Aws for Answers {
            fn call(&self, call: &Call) -> Result<Value, agentspace_operator_api::AwsError> {
                self.0.borrow_mut().push(format!(
                    "{} {} {} {:?} {}",
                    call.service,
                    call.operation,
                    call.region,
                    call.output,
                    call.args.join(" ")
                ));
                self.1.clone()
            }
        }
        let want = "cloudformation describe-stack-events us-east-1 Json --stack-name agentspace-host-example --max-items 100 --cli-connect-timeout 5 --cli-read-timeout 10";
        let answer = json!({"StackEvents": [
            instance("UPDATE_FAILED", Some(VCPU)),
            stack("UPDATE_IN_PROGRESS", None),
        ]});
        for (answer, reason) in [
            (Ok(answer), Some(VCPU)),
            (
                Err(agentspace_operator_api::AwsError::Failed(
                    "Read timeout".into(),
                )),
                None,
            ),
            (Err(agentspace_operator_api::AwsError::SignIn), None),
        ] {
            let aws = Answers(Default::default(), answer);
            let got = read(&aws, "us-east-1", "agentspace-host-example", started());
            assert_eq!(got.map(|o| o.reason).as_deref(), reason);
            assert_eq!(*aws.0.borrow(), [want]);
        }
    }
}
