//! The operator's naming of a host in the EC2 console (docs/operator.md, "The host's name in the EC2
//! console"; D210; E1.15-T02-S14, #0585): after a deploy that succeeded, and in a run that made a lease
//! `ready`. What the tags hold is the EC2 driver's ([`agentspace_driver_ec2::console_name`]).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **A host that could not be named fails nothing:** it is one warning, and the caller goes on.
//! - **A host that was named is not reported.**

use agentspace_driver_ec2::console_name::{Named, NotNamed, tagging};
use agentspace_hosts::HostKey;
use agentspace_operator_api::{Aws, AwsError, Call, Context, Output, Say};

use crate::provision::{Env, shown_host, state_dir_for};

/// Names the host `key` by one `ec2 create-tags`, in the host's own region, and warns when it could
/// not, with the reason returned for a run's log. `env` says where the host's leases are.
pub(crate) fn name_host(
    ctx: &Context,
    env: Env<'_>,
    key: &HostKey,
    say: &dyn Say,
    aws: &dyn Aws,
) -> Result<(), NotNamed> {
    let state_dir = state_dir_for(ctx, env).ok();
    let host = Named {
        home: Some(&crate::deploy::full_home(ctx)),
        state_dir: state_dir.as_deref(),
        now: agentspace_state::now(),
        key,
    };
    let named = tagging(&host).and_then(|tagging| {
        let args: Vec<&str> = tagging.args.iter().map(String::as_str).collect();
        aws.call(&Call {
            region: &tagging.region,
            service: "ec2",
            operation: "create-tags",
            args: &args,
            output: Output::Checked,
        })
        .map(|_| ())
        .map_err(|e| match e {
            AwsError::SignIn => NotNamed::SignInExpired,
            AwsError::CannotRun(_) => NotNamed::NotStarted,
            AwsError::Failed(_) => NotNamed::Refused,
        })
    });
    named.inspect_err(|why| {
        say.warning(&format!(
            "agentspace: The name of the host of '{}' in the EC2 console could not be set: {}; its next deploy or ready lease sets it.",
            shown_host(key),
            why.text()
        ));
    })
}
