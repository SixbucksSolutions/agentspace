//! `shared` (docs/operator.md, shared; D244 B1): what the new hosts of a region share, the stack
//! [`STACK`], made or brought up to date.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **No line it prints MUST hold a VPC, a security group, a profile's name or an ARN.**
//! - **It writes no state file and touches no host.** A host that has its own role keeps it.
//! - **The stack's VPC MUST NOT change**: another one would replace the group that hosts are using. An
//!   update whose stack holds another VPC than new hosts are made in is refused before the deploy.
//! - The outputs are read as `deploy` reads them, by [`Shared::read`], so a stack that this command
//!   says is made is one that a new host can use.

use agentspace_operator_api::{Call, DEFAULT_REGION, Failure, Output};
use agentspace_sync::shared::{OUTPUTS, STACK, Shared, TEMPLATE, VPC};
use serde_json::Value;

use crate::regions::{CommandFolder, RegionStack, failure, full_home, not_a_region};
use crate::{Parts, Request};

/// The file name the template is written under in the command's folder.
const TEMPLATE_FILE: &str = "agentspace-shared.yaml";

const SHARED: RegionStack = RegionStack {
    name: STACK,
    command: "shared",
    called: "The stack agentspace-shared",
};

/// `shared -Region <region>` (operator.md, shared): its four steps, in order, each failure ending it.
pub(crate) fn shared(request: &Request, parts: &Parts) -> Result<(), Failure> {
    let Some(region) = request.network_region.as_deref() else {
        return Err(failure(
            "agentspace: shared needs -Region <region>.".to_string(),
        ));
    };
    if !agentspace_state::is_region(region) {
        return Err(not_a_region("-Region", region));
    }

    // Step 1: the VPC new hosts of the region are made in, with no AWS call.
    let vpc = vpc_of(parts, region)?;

    // Step 2: the existence check, before anything is written or deployed.
    if let Some(answer) = SHARED.existing(parts, region)? {
        match held_vpc(&answer) {
            Some(held) if held == vpc => {}
            Some(_) => {
                return Err(failure(format!(
                    "agentspace: The stack {STACK} in {region} is for another VPC than new hosts are made in; shared changes nothing. Bring it to Terry."
                )));
            }
            None => {
                return Err(failure(
                    "agentspace: Unexpected answer from cloudformation describe-stacks: no VpcId parameter."
                        .to_string(),
                ));
            }
        }
    }
    parts
        .say
        .progress(&format!("Making what new hosts share in {region}..."), None);

    // Step 3: the template, in the command's own folder, and the deploy.
    let folder = CommandFolder::new(&full_home(parts));
    let deployed = deploy(parts, region, &vpc, &folder);
    folder.remove();
    deployed?;

    // Step 4: the outputs, as a new host's deploy will read them.
    let answer = SHARED.describe(parts, region).map_err(Failure::from)?;
    Shared::read(&answer, Some(&vpc)).map_err(|wrong| {
        failure(format!(
            "agentspace: Unexpected answer from cloudformation describe-stacks: {wrong} of the {OUTPUTS} outputs of {STACK} are missing or not of their form."
        ))
    })?;
    parts.say.progress(
        &format!(
            "New hosts in {region} now share one role and instance profile a system, and one security group."
        ),
        None,
    );
    Ok(())
}

/// The VPC a new host of `region` is made in: its network's in `regions.json`, or, for
/// [`DEFAULT_REGION`] with none listed, `stack-parameters.json`'s, as `deploy` takes it (D183 Z3).
fn vpc_of(parts: &Parts, region: &str) -> Result<String, Failure> {
    let regions = agentspace_state::read_regions(&full_home(parts))
        .map_err(|f| failure(format!("agentspace: Nothing was made in {region}: {f}")))?;
    if let Some(network) = regions.network(region) {
        return Ok(network.vpc.clone());
    }
    if region == DEFAULT_REGION {
        return agentspace_sync::shared::vpc_of_the_parameters_file(parts.ctx);
    }
    Err(failure(format!(
        "agentspace: Region '{region}' has no network; run 'agentspace-operator network -Region {region}' first."
    )))
}

/// The stack's own `VpcId` parameter, when there is exactly one and it is a string.
fn held_vpc(answer: &Value) -> Option<&str> {
    let mut named = answer
        .pointer("/Stacks/0/Parameters")?
        .as_array()?
        .iter()
        .filter(|p| p.get("ParameterKey").and_then(Value::as_str) == Some(VPC));
    let (first, second) = (named.next()?, named.next());
    if second.is_some() {
        return None;
    }
    first.get("ParameterValue")?.as_str()
}

/// Step 3's call: `cloudformation deploy` of the carried template, its output passed through.
fn deploy(parts: &Parts, region: &str, vpc: &str, folder: &CommandFolder) -> Result<(), Failure> {
    let template = folder.write(TEMPLATE_FILE, TEMPLATE)?;
    let template = template.to_string_lossy().into_owned();
    let tag = format!("project={STACK}");
    let vpc = format!("{VPC}={vpc}");
    parts
        .aws
        .call(&Call {
            region,
            service: "cloudformation",
            operation: "deploy",
            args: &[
                "--stack-name",
                STACK,
                "--template-file",
                &template,
                "--capabilities",
                "CAPABILITY_IAM",
                "--no-fail-on-empty-changeset",
                "--tags",
                &tag,
                "--parameter-overrides",
                &vpc,
            ],
            output: Output::PassThrough,
        })
        .map(|_| ())
        .map_err(|e| SHARED.deploy_failure(region, e))
}

#[cfg(test)]
mod tests;
