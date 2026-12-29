//! AWS having no host of a type free, at a creation, a resize or a start (docs/decisions.md, D206 W7;
//! docs/operator.md, provision, "No capacity"): how a run knows it, how it names it, and the removal
//! of the empty stack a creation that failed leaves, which a refused one uses too (D215 R3;
//! [`mod@crate::stack_refusal`]). [`mod@crate::provision`] decides what comes of it.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **AWS's words for it, and no others, are [`is_no_capacity`]'s:**
//!   - The EC2 User Guide
//!     (<https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/troubleshooting-launch.html>): "You get the
//!     `InsufficientInstanceCapacity` error when you try to launch a new instance or restart a stopped
//!     instance."
//!   - The Auto Scaling guide
//!     (<https://docs.aws.amazon.com/autoscaling/ec2/userguide/ts-as-capacity.html>): "We currently do
//!     not have sufficient \<instance type> capacity in the Availability Zone you requested (\<requested
//!     Availability Zone>). Our system will be working on provisioning additional capacity. ..."
//!   - Met on 2026-12-26 (#0565): `InsufficientInstanceCapacity` "when calling the StartInstances
//!     operation (reached max retries: 2): Insufficient capacity".
//!   - No page of AWS's shows the text of a CloudFormation event for it.
//! - **The account's vCPU limit is not one of them**: another zone or a later try does not cure it.
//! - **A stack MUST be removed only when this run's own try made it and left it empty**
//!   ([`remove_own_stack`]), and **the calls that remove it MUST name its ID, never its name**, so that a
//!   stack somebody else makes under that name is never touched. The ID MUST NOT be logged or printed.

use agentspace_operator_api::{Aws, Call, Failure, Output, Say};
use serde_json::Value;

use crate::deploy::Attempt;
use crate::deploy_events::FailedOperation;
use crate::provision::log_reason;

/// Whether `text`, AWS's words for why a stack's operation or a start failed, says that AWS has no host
/// of the type free.
pub(crate) fn is_no_capacity(text: &str) -> bool {
    text.contains("InsufficientInstanceCapacity")
        || text.contains("Insufficient capacity")
        || text
            .split_once("We currently do not have sufficient ")
            .is_some_and(|(_, rest)| {
                rest.contains(" capacity in the Availability Zone you requested")
            })
}

/// `zones` as a sentence names them: `a`, `a and b`, or `a, b and c`, and `the host's zone` when none
/// is known.
pub(crate) fn in_zones(zones: &[String]) -> String {
    match zones {
        [] => "the host's zone".to_string(),
        [zone] => zone.clone(),
        [zones @ .., last] => format!("{} and {last}", zones.join(", ")),
    }
}

/// Why a creation's stack is not known to be gone, with no ID in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NotRemoved {
    /// Nothing was asked to remove it: a rule does not hold, or its read failed.
    Kept(String),
    /// The call that removes it, or the wait for its end, failed, so that AWS may be removing it, or
    /// may have left it.
    Unremoved(String),
}

/// Removes the stack that `attempt`, a creation AWS had no host free for or refused, left, and waits until
/// it is gone. `operation` is the one that failed, as the stack's events tell it. **Until every rule holds, no
/// call that changes anything is made.**
pub(crate) fn remove_own_stack(
    aws: &dyn Aws,
    say: &dyn Say,
    attempt: &Attempt,
    operation: &FailedOperation,
) -> Result<(), NotRemoved> {
    let stack = attempt.stack.as_str();
    let kept = |why: &str| Err(NotRemoved::Kept(why.to_string()));
    if !attempt.creation.as_ref().is_some_and(|c| c.none_there) {
        return kept("A stack was there before this try.");
    }
    let Some(id) = operation.created.as_deref() else {
        return kept("The operation that failed is not a creation.");
    };
    if !operation.began_since {
        return kept("The creation began before this try's deploy.");
    }
    if !is_id_of(id, stack) {
        return kept("The creation's event holds no ID of this stack.");
    }
    // AWS's own text can hold the ID.
    let left = |f: Failure| log_reason(&f.message).replace(id, stack);
    let call = |operation: &str, args: &[&str], output: Output| {
        aws.call(&Call {
            region: &attempt.region,
            service: "cloudformation",
            operation,
            args,
            output,
        })
        .map_err(|e| left(Failure::from(e)))
    };
    let answer =
        call("describe-stacks", &["--stack-name", id], Output::Json).map_err(NotRemoved::Kept)?;
    let member = |name: &str| {
        answer
            .pointer(&format!("/Stacks/0/{name}"))
            .and_then(Value::as_str)
    };
    if member("StackId") != Some(id) {
        return kept("The stack's ID did not answer with that same stack.");
    }
    if member("StackStatus") != Some("ROLLBACK_COMPLETE") {
        return kept("The stack is not ROLLBACK_COMPLETE.");
    }
    say.progress(
        &format!("Removing stack '{stack}', which this try left empty..."),
        None,
    );
    call("delete-stack", &["--stack-name", id], Output::Checked)
        .and_then(|_| {
            let args = ["stack-delete-complete", "--stack-name", id];
            call("wait", &args, Output::Checked)
        })
        .map(|_| ())
        .map_err(NotRemoved::Unremoved)
}

/// Whether `id` is an ID CloudFormation gives a stack named `stack`:
/// `arn:<partition>:cloudformation:<region>:<account>:stack/<stack>/<unique part>`.
pub(crate) fn is_id_of(id: &str, stack: &str) -> bool {
    id.starts_with("arn:")
        && id
            .splitn(6, ':')
            .nth(5)
            .and_then(|resource| resource.strip_prefix("stack/"))
            .and_then(|resource| resource.strip_prefix(stack))
            .and_then(|resource| resource.strip_prefix('/'))
            .is_some_and(|unique| !unique.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AWS's own words for no free host, each where the module's rules quote it, and nothing else: not
    /// the vCPU limit, a refusal, a sign-in or an answer about offerings.
    #[test]
    fn awss_words_for_no_free_host_match_and_no_others_do() {
        for text in [
            "You get the `InsufficientInstanceCapacity` error when you try to launch a new instance",
            "An error occurred (InsufficientInstanceCapacity) when calling the StartInstances operation (reached max retries: 2): Insufficient capacity",
            "Insufficient capacity.",
            "We currently do not have sufficient g6e.4xlarge capacity in the Availability Zone you requested (us-east-2a). Our system will be working on provisioning additional capacity.",
        ] {
            assert!(is_no_capacity(text), "{text}");
        }
        for text in [
            "You have requested more vCPU capacity than your current vCPU limit of 32 allows for the instance bucket that the specified instance type belongs to.",
            "An error occurred (VcpuLimitExceeded) when calling the StartInstances operation: You have requested more vCPU capacity than your current vCPU limit of 32 allows",
            "You are not authorized to perform this operation.",
            "Your session has expired. Please reauthenticate using 'aws login'.",
            "Your requested instance type (g6e.4xlarge) is not supported in your requested Availability Zone (us-east-2a).",
            " capacity in the Availability Zone you requested. We currently do not have sufficient data.",
            "Resource creation cancelled",
            "",
        ] {
            assert!(!is_no_capacity(text), "{text}");
        }
    }

    #[test]
    fn a_stacks_id_is_an_arn_of_that_very_name() {
        const ID: &str = "arn:aws:cloudformation:us-east-2:000000000000:stack/agentspace-host-example/00000000-0000-0000-0000-000000000000";
        assert!(is_id_of(ID, "agentspace-host-example"));
        assert!(!is_id_of(ID, "agentspace-host-exampl"));
        assert!(!is_id_of(ID, "agentspace-host-example-2"));
        for id in [
            "agentspace-host-example",
            "arn:aws:cloudformation:us-east-2:000000000000:stack/agentspace-host-example",
            "arn:aws:cloudformation:us-east-2:000000000000:stack/agentspace-host-example/",
            "arn:aws:cloudformation:us-east-2:000000000000:changeSet/agentspace-host-example/0",
            "",
        ] {
            assert!(!is_id_of(id, "agentspace-host-example"), "{id}");
        }
    }

    #[test]
    fn zones_are_named_as_a_sentence_names_them() {
        let named = |zones: &[&str]| {
            let zones: Vec<String> = zones.iter().map(|z| z.to_string()).collect();
            in_zones(&zones)
        };
        assert_eq!(named(&[]), "the host's zone");
        assert_eq!(named(&["a"]), "a");
        assert_eq!(named(&["a", "b"]), "a and b");
        assert_eq!(named(&["a", "b", "c"]), "a, b and c");
    }
}
