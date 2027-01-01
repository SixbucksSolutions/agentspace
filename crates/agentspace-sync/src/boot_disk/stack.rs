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
        Err(e @ (AwsError::SignIn | AwsError::CannotRun(_))) => return Err(e.into()),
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
    if !agentspace_driver_ec2::limits::boot::valid_id(id, "i-") {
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
    // A failed creation can leave the deleted machine in the stack's
    // history, even with its old physical ID. It cannot take a disk. The
    // deploy step still checks every resource and every boot snapshot.
    if resource["ResourceStatus"] == "DELETE_COMPLETE" {
        return Ok(None);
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::disks::ec2_stand_in::{INSTANCE, REGION};

    struct Stack {
        describe: Result<Value, AwsError>,
        resources: Value,
    }

    impl Aws for Stack {
        fn call(&self, call: &Call<'_>) -> Result<Value, AwsError> {
            assert!(
                call.service == "cloudformation"
                    && call.region == REGION
                    && call.args == ["--stack-name", "test"]
            );
            match call.operation {
                "describe-stacks" => self.describe.clone(),
                "list-stack-resources" => Ok(self.resources.clone()),
                _ => panic!("Unexpected stack call"),
            }
        }
    }

    #[test]
    fn a_rolled_back_creation_does_not_restore_to_a_deleted_machine() {
        let mut stack = Stack {
            describe: Ok(
                json!({"Stacks":[{"StackName":"test","StackStatus":"ROLLBACK_COMPLETE"}]}),
            ),
            resources: json!({"StackResourceSummaries":[{
                "LogicalResourceId":"Instance","ResourceType":"AWS::EC2::Instance",
                "ResourceStatus":"DELETE_COMPLETE","PhysicalResourceId":INSTANCE
            }]}),
        };
        assert!(instance_id(&stack, REGION, "test").unwrap().is_none());
        stack.resources["StackResourceSummaries"][0]["ResourceStatus"] = json!("DELETE_FAILED");
        assert!(instance_id(&stack, REGION, "test").unwrap().as_deref() == Some(INSTANCE));
    }

    #[test]
    fn an_incomplete_stack_can_still_name_the_instance_to_restore() {
        let entry = json!({"LogicalResourceId":"Instance","PhysicalResourceId":INSTANCE,"ResourceType":"AWS::EC2::Instance"});
        let mut fake = Stack {
            describe: Ok(
                json!({"Stacks":[{"StackName":"test","StackStatus":"UPDATE_ROLLBACK_FAILED"}]}),
            ),
            resources: json!({"StackResourceSummaries":[entry]}),
        };
        let lookup = |s: &Stack| instance_id(s, REGION, "test");
        assert!(lookup(&fake).unwrap().as_deref() == Some(INSTANCE));
        fake.resources["NextToken"] = json!("more");
        assert!(lookup(&fake).is_err());
        fake.resources = json!({"StackResourceSummaries":[entry,entry]});
        assert!(lookup(&fake).is_err());
        let output = json!({"OutputKey":"InstanceId","OutputValue":INSTANCE});
        fake.describe = Ok(json!({"Stacks":[{"StackName":"test","Outputs":[output]}]}));
        assert!(lookup(&fake).unwrap().as_deref() == Some(INSTANCE));
        fake.describe = Ok(json!({"Stacks":[{"StackName":"test","Outputs":[output,output]}]}));
        assert!(lookup(&fake).is_err());
        fake.describe = Err(AwsError::Failed("Stack with id test does not exist".into()));
        assert!(lookup(&fake).unwrap().is_none());
        fake.describe = Err(AwsError::SignIn);
        assert!(lookup(&fake).is_err());
    }
}
