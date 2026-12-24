//! AWS's reason for a provisioning run's failed stack deploy (docs/decisions.md, D193 X6;
//! docs/operator.md, provision, step 4): a resize or a start past the account's vCPU limit says so
//! in the stack's events alone, never in what `cloudformation deploy` prints.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **Only a provisioning run reads it**, once, after its step 4's `cloudformation deploy` failed
//!   with AWS's own refusal; a person's `deploy` MUST NOT make the call.
//! - **The read is best effort.** A call that fails, or an answer that is not of its form, gives no
//!   reason and MUST NOT change the run's failure.
//! - **The reason is the oldest `_FAILED` event's with one**, among those of the operation: the
//!   events newer than the stack's own `CREATE_IN_PROGRESS` or `UPDATE_IN_PROGRESS`, which began it.
//! - **With that beginning event not within what was read, there MUST be no reason**, since the
//!   events read could then be an older operation's too.

use agentspace_operator_api::{Aws, Call, Output};
use serde_json::Value;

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

/// One `cloudformation describe-stack-events --stack-name <stack>` (JSON) in `region`, the region
/// the failed deploy acted in, read by [`reason`]. `None` when the call fails, its answer has no
/// reason, or it is not of its form.
pub(crate) fn read_reason(aws: &dyn Aws, region: &str, stack: &str) -> Option<String> {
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
    reason(&answer).map(str::to_string)
}

/// Why the stack's newest operation failed, from `describe-stack-events`' answer, whose
/// `StackEvents` are newest first: the `ResourceStatusReason` of the oldest event of the operation
/// whose `ResourceStatus` ends `_FAILED` and that has a non-empty one. `None` when no event
/// qualifies, when the event that began the operation is not in the answer, and when `StackEvents`
/// is no list or an event up to that one has no `ResourceStatus`.
pub(crate) fn reason(answer: &Value) -> Option<&str> {
    let mut oldest = None;
    for event in answer.get("StackEvents")?.as_array()? {
        let status = member(event, "ResourceStatus")?;
        if begins_the_operation(event, status) {
            return oldest;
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

/// Whether `event` is the stack's own `CREATE_IN_PROGRESS` or `UPDATE_IN_PROGRESS`, which begins an
/// operation. The stack's own events are those of type `AWS::CloudFormation::Stack` whose
/// `PhysicalResourceId` is their `StackId`; a nested stack's is not. A rollback's statuses begin
/// none.
fn begins_the_operation(event: &Value, status: &str) -> bool {
    matches!(status, "CREATE_IN_PROGRESS" | "UPDATE_IN_PROGRESS")
        && member(event, "ResourceType") == Some("AWS::CloudFormation::Stack")
        && member(event, "StackId").is_some()
        && member(event, "PhysicalResourceId") == member(event, "StackId")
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

    fn event(kind: &str, physical: &str, status: &str, reason: Option<&str>) -> Value {
        let mut event = json!({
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
        reason(&json!({ "StackEvents": events })).map(str::to_string)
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
                {"ResourceStatus": "UPDATE_IN_PROGRESS", "ResourceType": "AWS::CloudFormation::Stack"},
            ]}),
        ] {
            assert_eq!(reason(&answer), None, "{answer}");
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
            let got = read_reason(&aws, "us-east-1", "agentspace-host-example");
            assert_eq!(got.as_deref(), reason);
            assert_eq!(*aws.0.borrow(), [want]);
        }
    }
}
