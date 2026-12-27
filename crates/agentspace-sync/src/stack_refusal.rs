//! AWS refusing a stack, or the role that makes stacks, at a provisioning run's deploy
//! (docs/decisions.md, D215 R1 to R3; docs/operator.md, provision, "A refused stack"): how a run knows
//! it, and what its failure says. [`mod@crate::provision`] decides what comes of it.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **The texts that count, and no others, are [`is_stack_refusal`]'s**, each matched as it is written:
//!   - Met on 2026-12-25 in the events of two stacks (D191): `The security token included in the request
//!     is invalid`, on an SNS topic and an SQS queue; and `AccessDenied. User doesn't have permission to
//!     call ec2:DescribeSubnets. Rollback requested by user.`, on a new host's stack itself. The second
//!     holds two of the phrases, and each counts alone.
//!   - Documented by AWS, and **not met in a stack**: `The security token included in the request has
//!     expired`, `NotAuthorized` and `UnrecognizedClientException`
//!     (<https://docs.aws.amazon.com/AWSCloudFormation/latest/APIReference/CommonErrors.html>);
//!     `UnauthorizedOperation`, `InvalidClientTokenId`, `AuthFailure` and `You are not authorized to
//!     perform this operation` (<https://docs.aws.amazon.com/AWSEC2/latest/APIReference/errors-overview.html>); and
//!     `User: <ARN> is not authorized to perform: <action>`
//!     (<https://docs.aws.amazon.com/IAM/latest/UserGuide/troubleshoot_access-denied.html>).
//!   - `The security token included in the request is expired`, which is neither: no page of AWS's that
//!     was read shows it, and it was not met in a stack.
//!   - [`ROLE_NOT_TAKEN`], which is agentspace's own (D216 P3). It is looked for anywhere in a text, since
//!     a logged one has lost its `agentspace: `.
//! - **No text shows that the sign-in is old, so no message here MAY say so** (D215 R1). The AWS CLI's own
//!   word for one that has expired is `AwsError::SignIn`, which is no refusal.
//! - **A message here holds `aws login --remote` and MUST NOT be `SIGN_IN_MESSAGE`**, which is how every
//!   program tells an expired sign-in from another failure, comparing the whole message.
//! - **No message here holds the refusal's own text**, which the log's `deploy aws` line has. The runner
//!   prints the role's, as the AWS CLI prints AWS's.

use agentspace_operator_api::{Failure, ROLE_NOT_TAKEN};

use crate::capacity::is_id_of;
use crate::step_failed;

/// Whether `text`, a failed call's or an event's, says that AWS refused what was asked for want of a
/// right or of a valid token, or that the role that makes stacks could not be taken.
pub(crate) fn is_stack_refusal(text: &str) -> bool {
    [
        "The security token included in the request is invalid",
        "The security token included in the request is expired",
        "The security token included in the request has expired",
        "have permission to call ",
        "AccessDenied",
        "UnauthorizedOperation",
        "InvalidClientTokenId",
        "AuthFailure",
        "NotAuthorized",
        "UnrecognizedClientException",
        "is not authorized to perform",
        "not authorized to perform this operation",
        ROLE_NOT_TAKEN,
    ]
    .iter()
    .any(|words| text.contains(words))
}

/// The failure of a step that ended on `text`, a refusal at the stack `stack`.
pub(crate) fn refused(stack: &str, text: &str) -> Failure {
    let what = if text.contains(ROLE_NOT_TAKEN) {
        format!("The role agentspace-stacks could not be taken for stack '{stack}'.")
    } else {
        format!("AWS refused stack '{stack}'.")
    };
    step_failed(&format!(
        "agentspace: {what} Run 'agentspace-operator aws-roles -Check' first, then 'aws login --remote'."
    ))
}

/// `text` with the name of the stack `stack` in the place of each ID of it, which MUST NOT be logged. A
/// refusal names what it was asked for.
pub(crate) fn without_ids(text: &str, stack: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("arn:") {
        let (before, from) = rest.split_at(at);
        let end = from
            .find(|c: char| !c.is_ascii_alphanumeric() && !":/-*".contains(c))
            .unwrap_or(from.len());
        let arn = from[..end].trim_end_matches(':');
        out.push_str(before);
        out.push_str(if is_id_of(arn, stack) { stack } else { arn });
        rest = &from[arn.len()..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use agentspace_operator_api::SIGN_IN_MESSAGE;

    use super::*;

    const STACK: &str = "agentspace-host-example";
    const ROLE: &str = "The role agentspace-stacks could not be taken: An error occurred (AccessDenied) when calling the AssumeRole operation: not allowed";

    /// Each text of the module's rules, whole as it was met or as AWS documents it, and one for each
    /// phrase that holds that phrase alone.
    #[test]
    fn each_text_of_a_refusal_matches() {
        for text in [
            "The security token included in the request is invalid",
            "AccessDenied. User doesn't have permission to call ec2:DescribeSubnets. Rollback requested by user.",
            "The security token included in the request is expired",
            "The security token included in the request has expired. Request a new security token and try again.",
            "User doesn't have permission to call ec2:DescribeSubnets",
            "An error occurred (AccessDenied) when calling the CreateChangeSet operation",
            "AccessDeniedException",
            "Client.UnauthorizedOperation",
            "An error occurred (InvalidClientTokenId) when calling the CreateChangeSet operation",
            "An error occurred (AuthFailure) when calling the RunInstances operation: AWS was not able to validate the provided access credentials",
            "An error occurred (NotAuthorized) when calling the CreateChangeSet operation",
            "UnrecognizedClientException",
            "User: arn:aws:iam::000000000000:user/example is not authorized to perform: ec2:RunInstances",
            "You are not authorized to perform this operation.",
            "The role agentspace-stacks could not be taken: the profile names no role",
            // As a failed removal's logged text can hold it.
            "agentspace: The role agentspace-stacks could not be taken: the profile names no role",
        ] {
            assert!(is_stack_refusal(text), "{text}");
        }
    }

    /// A limit, no capacity, a fault of the template and what only tells of a failure are no refusal.
    #[test]
    fn no_other_failures_text_matches() {
        for text in [
            "You have requested more vCPU capacity than your current vCPU limit of 32 allows for the instance bucket that the specified instance type belongs to. (Service: Ec2, Status Code: 400, Request ID: 00000000-0000-0000-0000-000000000000)",
            "We currently do not have sufficient m9g.large capacity in the Availability Zone you requested (us-east-2a). Our system will be working on provisioning additional capacity.",
            "An error occurred (InsufficientInstanceCapacity) when calling the StartInstances operation (reached max retries: 2): Insufficient capacity.",
            "An error occurred (ValidationError) when calling the CreateChangeSet operation: Template error: instance of Fn::GetAtt references undefined resource Instance",
            "Resource creation cancelled",
            "The following resource(s) failed to create: [Queue, Topic]. Rollback requested by user.",
            "Failed to create/update the stack. Run the following command to fetch the list of events leading up to the failure\naws cloudformation describe-stack-events --stack-name agentspace-host-example",
            "An error occurred (InsufficientCapabilitiesException) when calling the CreateChangeSet operation: Requires capabilities : [CAPABILITY_NAMED_IAM]",
            "The security token included in the request",
            "The role agentspace-run-command could not be taken: no",
            "boom",
            "",
        ] {
            assert!(!is_stack_refusal(text), "{text}");
        }
    }

    /// The two messages, and that neither is or holds an expired sign-in's, nor the refusal's own text.
    #[test]
    fn a_refusals_message_says_what_to_do_and_not_that_the_sign_in_expired() {
        const DO: &str =
            "Run 'agentspace-operator aws-roles -Check' first, then 'aws login --remote'.";
        let aws = format!("agentspace: AWS refused stack 'agentspace-host-example'. {DO}");
        let role = format!(
            "agentspace: The role agentspace-stacks could not be taken for stack 'agentspace-host-example'. {DO}"
        );
        for (text, message) in [
            ("User doesn't have permission to call ec2:X", &aws),
            ("AccessDenied", &aws),
            (ROLE, &role),
            // As a failed removal's logged text can hold it.
            (&format!("agentspace: {ROLE}"), &role),
        ] {
            assert_eq!(refused(STACK, text).message, *message, "{text}");
        }
        for message in [aws, role] {
            assert_ne!(message, SIGN_IN_MESSAGE);
            assert!(!message.contains("expired"), "{message}");
        }
    }

    #[test]
    fn a_stacks_id_in_a_text_is_written_as_its_name() {
        const ID: &str = "arn:aws:cloudformation:us-east-2:000000000000:stack/agentspace-host-example/00000000-0000-0000-0000-000000000000";
        const USER: &str = "arn:aws:iam::000000000000:user/example";
        for (text, want) in [
            (ID.to_string(), STACK.to_string()),
            (
                format!(
                    "User: {USER} is not authorized to perform: x on resource: {ID}, or ({ID})"
                ),
                format!(
                    "User: {USER} is not authorized to perform: x on resource: {STACK}, or ({STACK})"
                ),
            ),
            (format!("{ID}: no"), format!("{STACK}: no")),
            (
                "stack/agentspace-host-example/* and arn:".to_string(),
                "stack/agentspace-host-example/* and arn:".to_string(),
            ),
            (
                ID.replace(STACK, "agentspace-host-other"),
                ID.replace(STACK, "agentspace-host-other"),
            ),
            (String::new(), String::new()),
        ] {
            assert_eq!(without_ids(&text, STACK), want);
        }
    }
}
