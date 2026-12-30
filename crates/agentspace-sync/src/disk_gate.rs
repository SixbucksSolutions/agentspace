//! Whether a host's disks may be changed now (docs/operator.md, disk; D252 A8): not while its stack is
//! changing, and not while its machine starts, since what CloudFormation or EC2 is at then has not yet
//! settled what the host is.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **It MUST be asked with the host's `provision.lock` held, and before the first call that changes
//!   anything**, a tag, a mark and a step on the host among those. So no run or command of ours begins a
//!   change after it, and what it finds is one that somebody else made, or that a run cut off left.
//! - **A read that failed refuses.** Only AWS's own words for this very stack say that there is none.

use agentspace_operator_api::{Aws, AwsError, Call, CallerFailure, Failure, Output};
use serde_json::Value;

use crate::step_failed;

/// Refuses, by one `cloudformation describe-stacks`, a change of a disk of the host `host_name` while its
/// stack changes, and, by `instance_state`, while its instance is `pending`. No stack is no refusal, since a
/// host can be gone with a disk of its left.
///
/// `instance_state` is what the caller has read, or `None` where it read none: a disk that is attached to
/// nothing is deleted whatever its host does.
pub fn may_change_disks(
    aws: &dyn Aws,
    region: &str,
    stack: &str,
    host_name: &str,
    instance_state: Option<&str>,
) -> Result<(), Failure> {
    if let Some(status) = change_under_way(aws, region, stack)? {
        return Err(refused(format!(
            "agentspace: The stack of host '{host_name}' is changing ({status}), so no disk was changed; run the same command again once it has finished."
        )));
    }
    if instance_state == Some("pending") {
        return Err(refused(format!(
            "agentspace: Host '{host_name}' is starting, so no disk was changed; run the same command again once it runs."
        )));
    }
    Ok(())
}

/// The status of the stack while AWS is changing it, by one `cloudformation describe-stacks`, and `None` when it is
/// not. The stop at a run's end asks it too: a machine that AWS is changing MUST NOT be stopped under it.
pub fn change_under_way(
    aws: &dyn Aws,
    region: &str,
    stack: &str,
) -> Result<Option<String>, Failure> {
    // A creation that has made nothing yet stays in review for as long as nobody goes on with it.
    let is_a_change =
        |status: &String| status.ends_with("_IN_PROGRESS") && status != "REVIEW_IN_PROGRESS";
    Ok(status_of(aws, region, stack)?.filter(is_a_change))
}

/// The status of the stack, or `None` when AWS says that this one does not exist. `deploy`'s own read takes
/// any `does not exist` for that, which a fault of the AWS CLI's settings can say too.
fn status_of(aws: &dyn Aws, region: &str, stack: &str) -> Result<Option<String>, Failure> {
    let answer = match aws.call(&Call {
        region,
        service: "cloudformation",
        operation: "describe-stacks",
        args: &["--stack-name", stack],
        output: Output::Json,
    }) {
        Ok(answer) => answer,
        Err(AwsError::Failed(text))
            if text.contains(&format!("Stack with id {stack} does not exist")) =>
        {
            return Ok(None);
        }
        Err(e) => return Err(Failure::from(e)),
    };
    match answer
        .pointer("/Stacks/0/StackStatus")
        .and_then(Value::as_str)
    {
        Some(status) => Ok(Some(status.to_string())),
        None => Err(step_failed(
            "agentspace: Unexpected answer from cloudformation describe-stacks: no Stacks[0].StackStatus.",
        )),
    }
}

fn refused(message: String) -> Failure {
    Failure {
        message,
        caller: CallerFailure::Same,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::disks::ec2_stand_in::{Ec2, REGION};

    const STACK: &str = "agentspace-host-demo";

    /// What the gate says of a host whose stack is answered so, after one read of that stack in its region.
    fn asked(
        answer: Result<Value, AwsError>,
        state: Option<&str>,
    ) -> Result<(), (String, CallerFailure)> {
        let ec2 = Ec2::new("linux/arm64", vec![]);
        let read = format!("cloudformation describe-stacks --stack-name {STACK}");
        ec2.answers.borrow_mut().push((read.clone(), answer));
        let ended = may_change_disks(&ec2, REGION, STACK, "demo", state);
        assert_eq!(ec2.calls(), [read]);
        assert_eq!(*ec2.regions.borrow(), [REGION]);
        assert_eq!(*ec2.outputs.borrow(), [Output::Json]);
        ended.map_err(|f| (f.message, f.caller))
    }

    fn in_status(status: &str) -> Result<Value, AwsError> {
        Ok(json!({"Stacks": [{"StackStatus": status}]}))
    }

    /// Every status AWS documents for a stack that somebody deploys.
    #[test]
    fn a_stack_that_is_at_a_change_refuses_and_every_other_does_not() {
        for status in [
            "CREATE_IN_PROGRESS",
            "ROLLBACK_IN_PROGRESS",
            "DELETE_IN_PROGRESS",
            "UPDATE_IN_PROGRESS",
            "UPDATE_COMPLETE_CLEANUP_IN_PROGRESS",
            "UPDATE_ROLLBACK_IN_PROGRESS",
            "UPDATE_ROLLBACK_COMPLETE_CLEANUP_IN_PROGRESS",
        ] {
            let message = format!(
                "agentspace: The stack of host 'demo' is changing ({status}), so no disk was changed; run the same command again once it has finished."
            );
            // The stack's line is the one that is said of a machine that starts in a change of it.
            for state in [Some("running"), Some("stopped"), Some("pending"), None] {
                let refused = Err((message.clone(), CallerFailure::Same));
                assert_eq!(asked(in_status(status), state), refused);
            }
        }
        for status in [
            "CREATE_COMPLETE",
            "CREATE_FAILED",
            "ROLLBACK_COMPLETE",
            "ROLLBACK_FAILED",
            "DELETE_FAILED",
            "DELETE_COMPLETE",
            "UPDATE_COMPLETE",
            "UPDATE_FAILED",
            "UPDATE_ROLLBACK_COMPLETE",
            "UPDATE_ROLLBACK_FAILED",
            "REVIEW_IN_PROGRESS",
        ] {
            assert_eq!(
                asked(in_status(status), Some("running")),
                Ok(()),
                "{status}"
            );
        }
    }

    #[test]
    fn a_machine_that_starts_refuses_and_one_in_any_other_state_does_not() {
        let gone = || {
            Err(AwsError::Failed(format!(
                "An error occurred (ValidationError) when calling the DescribeStacks operation: Stack with id {STACK} does not exist"
            )))
        };
        for answer in [in_status("UPDATE_COMPLETE"), gone()] {
            let starting = "agentspace: Host 'demo' is starting, so no disk was changed; run the same command again once it runs.";
            assert_eq!(
                asked(answer.clone(), Some("pending")),
                Err((starting.to_string(), CallerFailure::Same))
            );
            for state in ["running", "stopping", "stopped", "shutting-down"] {
                assert_eq!(asked(answer.clone(), Some(state)), Ok(()), "{state}");
            }
            assert_eq!(asked(answer, None), Ok(()));
        }
    }

    #[test]
    fn a_stack_that_could_not_be_read_refuses() {
        for text in [
            "Rate exceeded",
            // A stack whose name starts with this one's, and a fault of the AWS CLI's own settings.
            "Stack with id agentspace-host-demo-2 does not exist",
            "The source_profile \"x\" referenced in the profile \"y\" does not exist.",
        ] {
            let (message, _) = asked(Err(AwsError::Failed(text.to_string())), None).unwrap_err();
            assert_eq!(message, format!("agentspace: {text}"));
        }
        let (message, _) = asked(Err(AwsError::SignIn), None).unwrap_err();
        assert_eq!(message, agentspace_operator_api::SIGN_IN_MESSAGE);
        for answer in [json!({}), json!({"Stacks": [{"StackStatus": 1}]})] {
            let (message, _) = asked(Ok(answer), None).unwrap_err();
            assert_eq!(
                message,
                "agentspace: Unexpected answer from cloudformation describe-stacks: no Stacks[0].StackStatus."
            );
        }
    }
}
