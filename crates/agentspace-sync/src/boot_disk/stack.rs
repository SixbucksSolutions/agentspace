//! A return can precede recovery of an incomplete stack. A put-away cannot.

use agentspace_operator_api::{Aws, AwsError, Call, Failure, Output};
use serde_json::Value;

use super::Host;

fn uncertain() -> Failure {
    crate::step_failed("agentspace: The boot disk's stack could not be verified.")
}

fn stack_answer(aws: &dyn Aws, region: &str, stack: &str) -> Result<Option<Value>, Failure> {
    let response = match aws.call(&Call {
        region,
        service: "cloudformation",
        operation: "describe-stacks",
        args: &["--stack-name", stack],
        output: Output::Json,
    }) {
        Ok(answer) if answer["NextToken"].is_null() => answer,
        Err(AwsError::Failed(error))
            if error
                .trim_end()
                .ends_with(&format!("Stack with id {stack} does not exist")) =>
        {
            return Ok(None);
        }
        _ => return Err(uncertain()),
    };
    let [row] = response["Stacks"]
        .as_array()
        .ok_or_else(uncertain)?
        .as_slice()
    else {
        return Err(uncertain());
    };
    if row["StackName"] != stack {
        return Err(uncertain());
    }
    Ok(Some(row.clone()))
}

fn instance(value: &Value) -> Result<String, Failure> {
    let id = value.as_str().ok_or_else(uncertain)?;
    if !id.strip_prefix("i-").is_some_and(|s| {
        matches!(s.len(), 8 | 17)
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    }) {
        return Err(uncertain());
    }
    Ok(id.into())
}

fn output(stack: &Value) -> Result<Option<String>, Failure> {
    let Some(outputs) = stack.get("Outputs") else {
        return Ok(None);
    };
    let mut ids = outputs
        .as_array()
        .ok_or_else(uncertain)?
        .iter()
        .filter(|row| row["OutputKey"] == "InstanceId");
    let Some(row) = ids.next() else {
        return Ok(None);
    };
    if ids.next().is_some() {
        return Err(uncertain());
    }
    instance(&row["OutputValue"]).map(Some)
}

/// Reads the stack in any state. A missing stack has no machine.
/// A stack without outputs can still name its physical Instance resource.
pub fn instance_id(aws: &dyn Aws, region: &str, stack: &str) -> Result<Option<String>, Failure> {
    let Some(row) = stack_answer(aws, region, stack)? else {
        return Ok(None);
    };
    if let Some(id) = output(&row)? {
        return Ok(Some(id));
    }
    let answer = aws
        .call(&Call {
            region,
            service: "cloudformation",
            operation: "list-stack-resources",
            args: &["--stack-name", stack],
            output: Output::Json,
        })
        .map_err(|_| uncertain())?;
    if !answer["NextToken"].is_null() {
        return Err(uncertain());
    }
    let mut resources = answer["StackResourceSummaries"]
        .as_array()
        .ok_or_else(uncertain)?
        .iter()
        .filter(|r| r["LogicalResourceId"] == "Instance");
    let Some(resource) = resources.next() else {
        return Ok(None);
    };
    if resources.next().is_some() || resource["ResourceType"] != "AWS::EC2::Instance" {
        return Err(uncertain());
    }
    instance(&resource["PhysicalResourceId"]).map(Some)
}

pub(super) fn complete(host: &Host<'_>) -> Result<(), Failure> {
    let stack = stack_answer(host.aws, host.region, host.stack)?.ok_or_else(uncertain)?;
    if !matches!(
        stack["StackStatus"].as_str(),
        Some(
            "CREATE_COMPLETE"
                | "UPDATE_COMPLETE"
                | "UPDATE_ROLLBACK_COMPLETE"
                | "IMPORT_COMPLETE"
                | "IMPORT_ROLLBACK_COMPLETE"
        )
    ) || output(&stack)?.as_deref() != Some(host.instance)
    {
        return Err(uncertain());
    }
    Ok(())
}
