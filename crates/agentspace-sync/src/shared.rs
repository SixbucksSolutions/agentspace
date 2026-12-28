//! What the new hosts of one region share (D244 B1; docs/operator.md, deploy and shared): the stack
//! [`STACK`], its template, its four outputs and their forms, and the one read of it that a stack
//! `deploy` creates makes.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **The reading of the outputs is here alone**: [`deploy`](mod@crate::deploy) and the operator's
//!   `shared` MUST both take it from [`Shared::read`], so that what the one makes the other can use.
//! - **Nothing about the shared stack MAY fail a deploy**, but a lost sign-in or an AWS CLI that
//!   cannot be started, which the deploy's next call would meet too. Every other finding is a
//!   [`Reason`], and the host's stack then makes its own role and security group.
//! - **No [`Reason`] MUST hold an ID, a profile's name, an ARN or AWS's own text.**

use std::fmt;

use agentspace_operator_api::{Aws, AwsError, Call, Context, Failure, Output};
use serde_json::Value;

/// The stack's name, one a region.
pub const STACK: &str = "agentspace-shared";
/// The repository's `infra/agentspace-shared.yaml`, the stack's template, as it is at build time.
pub const TEMPLATE: &[u8] = crate::embedded::SHARED_TEMPLATE;
/// The stack's one parameter, and one of its outputs.
pub const VPC: &str = "VpcId";
/// How many outputs [`Shared::read`] reads.
pub const OUTPUTS: usize = 4;
/// The parameters of a host's stack that take what is shared. They MUST be passed both or neither.
const PROFILE_PARAMETER: &str = "SharedInstanceProfile";
const GROUP_PARAMETER: &str = "SharedSecurityGroup";
/// Both of them, for the parameters file, which MUST NOT name either.
pub(crate) const PARAMETERS: [&str; 2] = [PROFILE_PARAMETER, GROUP_PARAMETER];

/// The outputs of a region's shared stack, each of its form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shared {
    linux_profile: String,
    windows_profile: String,
    group: String,
    vpc: String,
}

impl Shared {
    /// The four outputs in a `describe-stacks` answer, or how many of them are not there once, as a
    /// string of their form. With `vpc`, a `VpcId` that is another one's is counted too.
    pub fn read(answer: &Value, vpc: Option<&str>) -> Result<Shared, usize> {
        let outputs = answer
            .pointer("/Stacks/0/Outputs")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let one = |key: &str, good: &dyn Fn(&str) -> bool| {
            let mut named = outputs
                .iter()
                .filter(|o| o.get("OutputKey").and_then(Value::as_str) == Some(key));
            let (first, second) = (named.next()?, named.next());
            let value = first.get("OutputValue")?.as_str()?;
            (second.is_none() && good(value)).then(|| value.to_string())
        };
        let read = [
            one("LinuxInstanceProfile", &is_profile),
            one("WindowsInstanceProfile", &is_profile),
            one("SecurityGroup", &is_group),
            one(VPC, &|v| {
                agentspace_state::is_vpc_id(v) && vpc.is_none_or(|asked| asked == v)
            }),
        ];
        let wrong = read.iter().filter(|r| r.is_none()).count();
        let [
            Some(linux_profile),
            Some(windows_profile),
            Some(group),
            Some(vpc),
        ] = read
        else {
            return Err(wrong);
        };
        Ok(Shared {
            linux_profile,
            windows_profile,
            group,
            vpc,
        })
    }

    /// The two parameters that give a host on `platform` what is shared, in the order they are passed.
    pub(crate) fn overrides(&self, platform: &str) -> [String; 2] {
        let profile = if platform.starts_with("windows/") {
            &self.windows_profile
        } else {
            &self.linux_profile
        };
        [
            format!("{PROFILE_PARAMETER}={profile}"),
            format!("{GROUP_PARAMETER}={}", self.group),
        ]
    }
}

/// Whether `text` is a shared instance profile's name: `^agentspace-shared-[A-Za-z0-9-]{1,110}\z`.
fn is_profile(text: &str) -> bool {
    text.strip_prefix("agentspace-shared-").is_some_and(|rest| {
        (1..=110).contains(&rest.len())
            && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

/// Whether `text` is a security group's ID: `^sg-[0-9a-f]{8,17}\z`.
fn is_group(text: &str) -> bool {
    text.strip_prefix("sg-").is_some_and(|hex| {
        (8..=17).contains(&hex.len())
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// Why a new host's stack makes its own role and security group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reason {
    NoStack,
    NotRead,
    /// The stack's status, which no new host is made on.
    Status(String),
    /// How many of the outputs are missing or not of their form.
    Outputs(usize),
    OtherVpc,
}

impl Reason {
    /// The deploy's one progress line about it.
    pub(crate) fn line(&self, region: &str) -> String {
        format!(
            "This host's stack makes its own role and security group, about 2 minutes longer: {}.",
            InRegion(self, region)
        )
    }
}

struct InRegion<'a>(&'a Reason, &'a str);

impl fmt::Display for InRegion<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let region = self.1;
        match self.0 {
            Reason::NoStack => write!(
                f,
                "{region} has no stack {STACK}; 'agentspace-operator shared -Region {region}' makes one"
            ),
            Reason::NotRead => write!(f, "{STACK} in {region} could not be read"),
            Reason::Status(status) => {
                write!(
                    f,
                    "{STACK} in {region} is {}",
                    crate::deploy::printable(status)
                )
            }
            Reason::Outputs(wrong) => write!(
                f,
                "{wrong} of the {OUTPUTS} outputs of {STACK} in {region} are missing or not of their form"
            ),
            Reason::OtherVpc => write!(f, "{STACK} in {region} is for another VPC"),
        }
    }
}

/// What a host made in `region` and `vpc` can share, from one `describe-stacks` of [`STACK`] there, or
/// why it cannot. It fails only for a lost sign-in or an AWS CLI that cannot be started.
pub(crate) fn for_a_new_host(
    aws: &dyn Aws,
    region: &str,
    vpc: &str,
) -> Result<Result<Shared, Reason>, Failure> {
    let answer = match aws.call(&Call {
        region,
        service: "cloudformation",
        operation: "describe-stacks",
        args: &["--stack-name", STACK],
        output: Output::Json,
    }) {
        Ok(answer) => answer,
        Err(AwsError::Failed(text)) if text.to_lowercase().contains("does not exist") => {
            return Ok(Err(Reason::NoStack));
        }
        Err(AwsError::Failed(_)) => return Ok(Err(Reason::NotRead)),
        Err(lost @ (AwsError::SignIn | AwsError::CannotRun(_))) => return Err(lost.into()),
    };
    Ok(usable(&answer, vpc))
}

fn usable(answer: &Value, vpc: &str) -> Result<Shared, Reason> {
    match answer
        .pointer("/Stacks/0/StackStatus")
        .and_then(Value::as_str)
    {
        None => return Err(Reason::NotRead),
        Some("CREATE_COMPLETE" | "UPDATE_COMPLETE" | "UPDATE_ROLLBACK_COMPLETE") => {}
        Some(other) => return Err(Reason::Status(other.to_string())),
    }
    let shared = Shared::read(answer, None).map_err(Reason::Outputs)?;
    if shared.vpc != vpc {
        return Err(Reason::OtherVpc);
    }
    Ok(shared)
}

/// The VPC new hosts are made in when `regions.json` lists no network for the region: the parameters
/// file's `VpcId`, read and refused as `deploy`'s step 2 does (operator.md, deploy, step 2; D183 Z3).
pub fn vpc_of_the_parameters_file(ctx: &Context) -> Result<String, Failure> {
    let places = crate::files::Places::new(ctx);
    crate::zone::file_pair(&places.stack_parameters()).map(|(_, vpc)| vpc)
}
