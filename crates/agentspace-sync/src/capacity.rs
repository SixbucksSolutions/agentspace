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
//! - **A run MUST remove only a stack shown empty**, either from its own failed creation
//!   ([`remove_own_stack`]) or found at its existence check (D257 F11). **Every call after the
//!   first read MUST name its ID, never its name**, so that a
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
    /// A stack that still has resources, or that does not belong to this host.
    Unsafe(String),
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
    if attempt.creation.is_none() {
        return kept("The operation that failed is not a creation.");
    }
    let Some(id) = operation.created.as_deref() else {
        return kept("The operation that failed is not a creation.");
    };
    if !operation.began_since {
        return kept("The creation began before this try's deploy.");
    }
    if !is_stack_id(id, &attempt.region, stack) {
        return kept("The creation's event holds no ID of this stack.");
    }
    if attempt
        .stack_id
        .as_deref()
        .is_some_and(|review| review != id)
    {
        return kept("The creation's event is not of the stack this try reviewed.");
    }
    let own = Stack {
        aws,
        region: &attempt.region,
        name: stack,
        id,
    };
    own.confirm("ROLLBACK_COMPLETE", NotRemoved::Kept)?;
    own.empty()?;
    say.progress(
        &format!("Removing stack '{stack}', which this try left empty..."),
        None,
    );
    own.remove()
}

/// A partial answer is a failed read. Only a complete answer for a different stack is
/// evidence of a mismatch. The name in the ARN and the separate name MUST agree.
pub(crate) fn verified_id<'a>(
    answer: &'a Value,
    region: &str,
    stack: &str,
) -> Result<&'a str, NotRemoved> {
    let unread = || NotRemoved::Kept("The stack's identity could not be read.".into());
    let Some([one]) = answer
        .get("Stacks")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
    else {
        return Err(unread());
    };
    if answer.get("NextToken").is_some() {
        return Err(unread());
    }
    let member = |key: &str| {
        one.get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(unread)
    };
    let id = member("StackId")?;
    if member("StackName")? != stack || !is_stack_id(id, region, stack) {
        return Err(NotRemoved::Unsafe(
            "The stack's name or ID does not match this host.".into(),
        ));
    }
    Ok(id)
}

/// A stack ARN with the service, region, account, name and final UUID all in place. Masking a
/// message uses the broader [`is_id_of`] so that even malformed IDs are hidden.
fn is_stack_id(id: &str, region: &str, stack: &str) -> bool {
    let mut parts = id.splitn(6, ':');
    if parts.next() != Some("arn")
        || !matches!(parts.next(), Some("aws" | "aws-cn" | "aws-us-gov"))
        || parts.next() != Some("cloudformation")
        || parts.next() != Some(region)
        || !parts.next().is_some_and(|account| {
            account.len() == 12 && account.bytes().all(|b| b.is_ascii_digit())
        })
    {
        return false;
    }
    let Some(unique) = parts
        .next()
        .and_then(|s| s.strip_prefix("stack/"))
        .and_then(|s| s.strip_prefix(stack))
        .and_then(|s| s.strip_prefix('/'))
    else {
        return false;
    };
    unique.len() == 36
        && unique.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// Checks the stack the run found before a deploy (D257 F11). A retry of a throttled creation may
/// reuse its own empty review. Every earlier run's empty stack is removed, including a review.
pub(crate) fn check_leftover(
    aws: &dyn Aws,
    region: &str,
    stack: &str,
    id: &str,
    status: &str,
    reuse_review: bool,
) -> Result<(), NotRemoved> {
    let prior = Stack {
        aws,
        region,
        name: stack,
        id,
    };
    prior.empty()?;
    // A review may have begun to change while its resources were read.
    prior.confirm(status, NotRemoved::Unsafe)?;
    match (status, reuse_review) {
        ("REVIEW_IN_PROGRESS", true) => Ok(()),
        ("ROLLBACK_COMPLETE" | "REVIEW_IN_PROGRESS", false) => prior.remove(),
        _ => Err(NotRemoved::Kept("The stack is no longer in review.".into())),
    }
}

/// Only a stack whose ID is known to name this host in this region.
struct Stack<'a> {
    aws: &'a dyn Aws,
    region: &'a str,
    name: &'a str,
    id: &'a str,
}

impl Stack<'_> {
    fn call(&self, operation: &str, args: &[&str], output: Output) -> Result<Value, String> {
        self.aws
            .call(&Call {
                region: self.region,
                service: "cloudformation",
                operation,
                args,
                output,
            })
            .map_err(|e| {
                // AWS's own text can hold the ID.
                log_reason(&Failure::from(e).message).replace(self.id, self.name)
            })
    }

    fn confirm(&self, expected: &str, changed: fn(String) -> NotRemoved) -> Result<(), NotRemoved> {
        let answer = self
            .call("describe-stacks", &["--stack-name", self.id], Output::Json)
            .map_err(NotRemoved::Kept)?;
        let actual = match verified_id(&answer, self.region, self.name) {
            Err(problem @ NotRemoved::Kept(_)) => return Err(problem),
            result => result.ok(),
        };
        if actual != Some(self.id) {
            return Err(changed(
                "The stack's ID did not answer with that same stack.".into(),
            ));
        }
        let status = answer
            .pointer("/Stacks/0/StackStatus")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| NotRemoved::Kept("The stack's status could not be read.".into()))?;
        if status != expected {
            return Err(changed(format!("The stack is not {expected}.")));
        }
        Ok(())
    }

    /// Only an explicit empty list or a complete list of deleted resources is evidence of emptiness.
    fn empty(&self) -> Result<(), NotRemoved> {
        let unread = || NotRemoved::Kept("The stack's resources could not be read.".into());
        let answer = self
            .call(
                "list-stack-resources",
                &["--stack-name", self.id],
                Output::Json,
            )
            .map_err(|_| unread())?;
        if answer.get("NextToken").is_some() {
            return Err(unread());
        }
        let resources = answer
            .get("StackResourceSummaries")
            .and_then(Value::as_array)
            .ok_or_else(unread)?;
        for resource in resources {
            let status = resource
                .get("ResourceStatus")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .ok_or_else(unread)?;
            if status != "DELETE_COMPLETE" {
                return Err(NotRemoved::Unsafe("The stack still has resources.".into()));
            }
        }
        Ok(())
    }

    fn remove(&self) -> Result<(), NotRemoved> {
        let id = self.id;
        self.call("delete-stack", &["--stack-name", id], Output::Checked)
            .and_then(|_| {
                let args = ["stack-delete-complete", "--stack-name", id];
                self.call("wait", &args, Output::Checked)
            })
            .map(|_| ())
            .map_err(NotRemoved::Unremoved)
    }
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
    fn an_id_to_act_on_requires_one_answer_for_this_name_and_region() {
        let stack = "agentspace-host-example";
        let region = "us-east-2";
        let id = format!(
            "arn:aws:cloudformation:{region}:{:012}:stack/{stack}/00000000-0000-0000-0000-000000000001",
            0
        );
        let good = serde_json::json!({"StackName":stack, "StackId":id});
        let answer = serde_json::json!({"Stacks":[good]});
        assert!(verified_id(&answer, region, stack).is_ok());
        assert!(matches!(
            verified_id(&answer, "us-east-1", stack),
            Err(NotRemoved::Unsafe(_))
        ));
        for broken in [
            serde_json::json!({"Stacks":[good, good]}),
            serde_json::json!({"Stacks":[good],"NextToken":"more"}),
            serde_json::json!({"Stacks":[{"StackName":"other","StackId":id}]}),
            serde_json::json!({"Stacks":[{"StackId":id}]}),
            serde_json::json!({"Stacks":[{"StackName":stack,"StackId":id.replace("cloudformation", "other")}]}),
            serde_json::json!({"Stacks":[{"StackName":stack,"StackId":format!("{id}/extra")}]}),
        ] {
            assert!(verified_id(&broken, region, stack).is_err());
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
