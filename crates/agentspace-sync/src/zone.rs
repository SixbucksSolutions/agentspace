//! The zone a stack `deploy` creates goes in (docs/operator.md, deploy, "Where a new host goes"; D183 R7,
//! Z1 to Z5; #0315): the current region's least-used zone that offers the host's platform's whole size
//! ladder, a class's types included from v1.15 (D206 G4c, G4f) and those a lease can ask for by its memory
//! from v1.16 (D217 M2), and for a GPU type that GPU model's ladder too; and whether the zone of a host
//! that exists offers the GPU type it is to become (D206 G6).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **Only a creation chooses a zone.** A stack `deploy` updates is given no subnet, ever (Z4), so a
//!   host is never moved.
//! - **An update that passes a GPU or NVMe type MUST be refused, before anything is changed, when the host's
//!   zone does not offer that type** (D206 G6, D257 F4; [`host_zone_offers`]). One that passes a plain type, or
//!   none, makes no read here.
//! - **With no network listed for the region, the subnet and VPC are `stack-parameters.json`'s**,
//!   read and checked exactly as before v1.11, and neither read below is made (Z3).
//! - **With a network, the candidates are its zones alone** (a zone with one of its subnets): those
//!   that offer every type of the platform's ladder and the size asked (Z2); with none, those that offer
//!   every plain size's type and the size asked (D206 G4e, D217 M2); with none, those that offer the size
//!   asked; with none of those, no zone, and no stack is made. An NVMe twin is required only when
//!   asked for, at every step, and never changes a plain host's choices (D257 F4).
//! - **Among the candidates, the zone holding the fewest agentspace hosts wins** (Z1), counted from
//!   one `ec2 describe-instances` made only when there is a candidate; a tie goes to the first zone
//!   in the byte order of its name. A run puts zones the last run found full last. After a shortage it
//!   tries any of the remaining candidates AWS recommends first (D206 W7, D257 F11).
//! - **Each read is one call, and its answer is read strictly**: a member missing or not of its
//!   form fails with `agentspace: Unexpected answer from ec2 <operation>: no <member>.`, which holds
//!   no part of the answer. A failed call fails as every call does, #0034's sign-in message first.
//! - **No ID is put in a message**: a subnet and a VPC reach `cloudformation deploy`'s arguments
//!   alone.

use std::path::Path;

use agentspace_driver_ec2::{
    SIZES, gpu_ladder_on, gpu_of_type, instance_type_on, memory_ladder_on,
};
use agentspace_operator_api::{Aws, Call, Failure, Output};
use serde_json::Value;

use crate::deploy::FailedDeploy;
use crate::{params, step_failed};

/// The template's own `InstanceType` default (infra/agentspace.yaml, `Parameters.InstanceType`), the
/// type a `linux/arm64` stack is made at when `deploy` is given none, since that platform's seam
/// names no new stack type. A test reads it from the embedded template.
pub(crate) const TEMPLATE_INSTANCE_TYPE: &str = "m9g.xlarge";

/// Why a deploy stopped: a failure as every step has, the deploy call's own refusal, no zone to put
/// a new host in, no network to make it in, or a host whose zone does not offer the GPU type it was to become.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Creation {
    /// Any failure but those below, its message and exit unchanged.
    Failed(Failure),
    /// `cloudformation deploy` itself failed, for a stack it creates or updates: what a provisioning
    /// run reads AWS's reason with (D193 X6), and tries a creation in another zone with (D206 W7). A
    /// person's `deploy` gives its failure alone.
    Deploy(Box<FailedDeploy>),
    /// No zone of the region with a subnet in its network offers the size asked (Z2).
    NoZone(NoZone),
    /// The zone the host is in does not offer the GPU type an update was to give it (D206 G6).
    HostZone(HostZone),
    /// `region`, the current one, has no network, so a creation was refused with `failure`, its message and
    /// exit unchanged (D252 A4).
    NoNetwork { region: String, failure: Failure },
}

impl From<Failure> for Creation {
    fn from(f: Failure) -> Self {
        Creation::Failed(f)
    }
}

impl Creation {
    /// The failure a person's `deploy` gives: the failure itself, a refusal's own, [`NoZone::failure`] or
    /// [`HostZone::failure`].
    pub(crate) fn into_failure(self) -> Failure {
        match self {
            Creation::Failed(f) => f,
            Creation::Deploy(failed) => failed.failure,
            Creation::NoZone(no_zone) => no_zone.failure(),
            Creation::HostZone(host_zone) => host_zone.failure(),
            Creation::NoNetwork { failure, .. } => failure,
        }
    }
}

/// What a creation with no zone knows (Z2), for the person's message and the run's refusals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NoZone {
    /// The region the creation was to be made in.
    pub region: String,
    /// The size asked: the type the deploy would have passed, or the template's default.
    pub instance_type: String,
    /// Every type some zone of the region with a subnet in its network offers, in the order the
    /// offerings read asked for them, each once. A lease with no GPU whose own type, its class's or its
    /// memory's included, is not in it is refused.
    pub offered: Vec<String>,
}

impl NoZone {
    /// The step's failure: `agentspace: No zone of region '<region>' offers instance type '<type>';
    /// no stack was made.`
    pub(crate) fn failure(&self) -> Failure {
        step_failed(&format!(
            "agentspace: No zone of region '{}' offers instance type '{}'; no stack was made.",
            self.region, self.instance_type
        ))
    }
}

/// What an update refused for its host's zone knows (D206 G6), for the person's message and the run's
/// refusals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HostZone {
    /// The zone the host's instance is in.
    pub zone: String,
    /// The GPU type the update was to pass, which that zone does not offer.
    pub instance_type: String,
}

impl HostZone {
    /// The step's failure: `agentspace: Zone '<zone>', where the host is, does not offer instance type
    /// '<type>'; nothing was changed.`
    pub(crate) fn failure(&self) -> Failure {
        step_failed(&format!(
            "agentspace: Zone '{}', where the host is, does not offer instance type '{}'; nothing was changed.",
            self.zone, self.instance_type
        ))
    }
}

/// `platform`'s size ladder (Z2): [`instance_type_on`] over [`SIZES`], smallest first, a size with
/// no type on the platform left out (one under `l` on `windows/amd64`), then the types there with more
/// memory than a plain size's ([`memory_ladder_on`]; D206 G4c, G4f, D217 M2), each type once. A host keeps
/// its zone for life, so those types are in it whatever the lease the host is made for asks, and so a run's
/// offerings read always asks for them, which its refusal of a lease that asks for a class or for memory
/// needs ([`NoZone::offered`]).
pub(crate) fn ladder(platform: &str) -> Vec<&'static str> {
    let mut types: Vec<&'static str> = Vec::new();
    let plain = SIZES.iter().filter_map(|s| instance_type_on(platform, s));
    for t in plain.chain(memory_ladder_on(platform)) {
        if !types.contains(&t) {
            types.push(t);
        }
    }
    types
}

/// The ladder a creation at `size_asked` holds a zone to: [`ladder`], and for a GPU type its model's
/// types after it, smallest first (D206 G6), so that no later resize, to a plain type, to one with more
/// memory or to that model's, meets a type its zone lacks. Any other type's is [`ladder`] alone.
pub(crate) fn creation_ladder(platform: &str, size_asked: &str) -> Vec<&'static str> {
    let mut types = ladder(platform);
    if let Some(gpu) = gpu_of_type(platform, size_asked) {
        types.extend(gpu_ladder_on(platform, gpu));
    }
    types
}

/// The size asked: the type a creating deploy passes, `-InstanceType`'s or a run's resize type,
/// else the platform's new stack type, else the template's default.
pub(crate) fn size_asked<'a>(
    instance_type: Option<&'a str>,
    new_stack_type: Option<&'a str>,
) -> &'a str {
    instance_type
        .or(new_stack_type)
        .unwrap_or(TEMPLATE_INSTANCE_TYPE)
}

/// The types the offerings read asks for: the ladder's, in its own order, then the size asked
/// when it is not one of them.
pub(crate) fn asked_types<'a>(ladder: &[&'a str], size_asked: &'a str) -> Vec<&'a str> {
    let mut types = ladder.to_vec();
    if !types.contains(&size_asked) {
        types.push(size_asked);
    }
    types
}

/// The zones that have a subnet in the network, each once, its first subnet kept, in the network's
/// order.
fn zones_with_subnet<'s>(subnets: &[(&'s str, &'s str)]) -> Vec<(&'s str, &'s str)> {
    let mut out: Vec<(&'s str, &'s str)> = Vec::new();
    for &(zone, subnet) in subnets {
        if !out.iter().any(|(z, _)| *z == zone) {
            out.push((zone, subnet));
        }
    }
    out
}

/// Whether `offerings`, (type, zone) pairs, say `zone` offers `instance_type`.
fn offers(offerings: &[(String, String)], zone: &str, instance_type: &str) -> bool {
    offerings
        .iter()
        .any(|(t, z)| t == instance_type && z == zone)
}

/// Z2's candidates, as (zone, subnet), in the byte order of the zone's name: of the zones with a
/// subnet, those that offer every ladder type and the size asked; with none, those that offer every
/// ladder type but `memory_types` ([`memory_ladder_on`]) and the size asked, so that where no zone has
/// every type with more memory a new host goes where one with a plain size's alone would (D206 G4c, G4f;
/// D217 M2); with none, those that offer the size asked; with none of those, none.
pub(crate) fn candidates<'s>(
    ladder: &[&str],
    memory_types: &[&str],
    size_asked: &str,
    subnets: &[(&'s str, &'s str)],
    offerings: &[(String, String)],
) -> Vec<(&'s str, &'s str)> {
    let mut zones = zones_with_subnet(subnets);
    zones.sort_by(|a, b| a.0.cmp(b.0));
    let plain: Vec<&str> = ladder
        .iter()
        .copied()
        .filter(|t| !memory_types.contains(t))
        .collect();
    for wanted in [ladder, &plain, &[]] {
        let offering: Vec<(&str, &str)> = zones
            .iter()
            .copied()
            .filter(|(zone, _)| {
                offers(offerings, zone, size_asked)
                    && wanted.iter().all(|t| offers(offerings, zone, t))
            })
            .collect();
        if !offering.is_empty() {
            return offering;
        }
    }
    Vec::new()
}

/// Z1: `candidates` in the order they are tried, those that hold the fewest of the `counted`
/// instances' zones first, and in the byte order of their names where they hold as many.
pub(crate) fn in_order<'s>(
    candidates: &[(&'s str, &'s str)],
    counted: &[String],
) -> Vec<(&'s str, &'s str)> {
    let mut ordered = candidates.to_vec();
    ordered.sort_by_key(|(zone, _)| (counted.iter().filter(|z| z == zone).count(), *zone));
    ordered
}

/// The whole decision, pure (Z1, Z2): the (zone, subnet) a creation goes in, or `None` for no zone.
/// `ladder` is the types a zone is held to, all of them alike, `size_asked` the type the deploy
/// would pass, `subnets` the network's (zone, subnet) pairs, `offerings` the (type, zone) pairs offered,
/// and `counted` the zone of each agentspace instance counted. The run makes [`candidates`] and
/// [`in_order`] apart, so that it counts only when there is a candidate.
#[cfg(test)]
pub(crate) fn choose<'s>(
    ladder: &[&str],
    size_asked: &str,
    subnets: &[(&'s str, &'s str)],
    offerings: &[(String, String)],
    counted: &[String],
) -> Option<(&'s str, &'s str)> {
    in_order(
        &candidates(ladder, &[], size_asked, subnets, offerings),
        counted,
    )
    .first()
    .copied()
}

/// Every type of `asked` that some zone with a subnet offers, in `asked`'s order, each once: what a
/// run's refusal of its leases is judged against.
pub(crate) fn offered_types(
    asked: &[&str],
    subnets: &[(&str, &str)],
    offerings: &[(String, String)],
) -> Vec<String> {
    asked
        .iter()
        .filter(|t| subnets.iter().any(|(zone, _)| offers(offerings, zone, t)))
        .map(|t| t.to_string())
        .collect()
}

/// The `--filters` value of the offerings read: `Name=instance-type,Values=<types joined by
/// commas>`.
pub(crate) fn offerings_filter(types: &[&str]) -> String {
    format!("Name=instance-type,Values={}", types.join(","))
}

/// The tag filter of the count: both stack names' forms (agentspace-hosts' `HostKey::stack_name`),
/// which the template gives every instance as its `project` tag.
pub(crate) const COUNT_TAG_FILTER: &str =
    "Name=tag:project,Values=agentspace-host-*,agentspace-*-host-*";

/// The state filter of the count: every state but `terminated`.
pub(crate) const COUNT_STATE_FILTER: &str =
    "Name=instance-state-name,Values=pending,running,shutting-down,stopping,stopped";

/// The step's failure for a malformed answer of `ec2 <operation>`, naming the `member` missing.
fn unexpected(operation: &str, member: &str) -> Failure {
    step_failed(&format!(
        "agentspace: Unexpected answer from ec2 {operation}: no {member}."
    ))
}

/// Z2's read: one `ec2 describe-instance-type-offerings --location-type availability-zone --filters
/// Name=instance-type,Values=<types>` (JSON) in `region`, the current region, read as (type, zone) pairs from
/// `InstanceTypeOfferings[].InstanceType` and `.Location`. A type a zone lacks is absent from the
/// answer, which is no failure. An answer with no `InstanceTypeOfferings` array, or an element with
/// no string `InstanceType` or `Location`, fails with its member named.
pub(crate) fn read_offerings(
    aws: &dyn Aws,
    region: &str,
    types: &[&str],
) -> Result<Vec<(String, String)>, Failure> {
    let filter = offerings_filter(types);
    let answer = aws
        .call(&Call {
            region,
            service: "ec2",
            operation: "describe-instance-type-offerings",
            args: &["--location-type", "availability-zone", "--filters", &filter],
            output: Output::Json,
        })
        .map_err(Failure::from)?;
    const OPERATION: &str = "describe-instance-type-offerings";
    let offerings = answer
        .get("InstanceTypeOfferings")
        .and_then(Value::as_array)
        .ok_or_else(|| unexpected(OPERATION, "InstanceTypeOfferings"))?;
    offerings
        .iter()
        .map(|o| {
            let member = |name: &str| {
                o.get(name)
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .ok_or_else(|| {
                        unexpected(OPERATION, &format!("InstanceTypeOfferings[].{name}"))
                    })
            };
            Ok((member("InstanceType")?, member("Location")?))
        })
        .collect()
}

/// Z1's read: [`read_zones`] in `region`, the current region, of every agentspace instance.
pub(crate) fn read_counted(aws: &dyn Aws, region: &str) -> Result<Vec<String>, Failure> {
    read_zones(aws, region, COUNT_TAG_FILTER)
}

/// One `ec2 describe-instances --filters <tag filter> <state filter>` (JSON) in `region`: the zone of
/// each instance `tag_filter` takes that is not terminated, from `Reservations[].Instances[].Placement
/// .AvailabilityZone`. An answer with no `Reservations` array, a reservation with no `Instances`
/// array, or an instance with no string zone fails with its member named.
fn read_zones(aws: &dyn Aws, region: &str, tag_filter: &str) -> Result<Vec<String>, Failure> {
    let instances = read_instances(aws, region, tag_filter)?;
    Ok(instances.into_iter().map(|(zone, _)| zone).collect())
}

/// The zone of `stack`'s instance, and its type when the answer names one, by [`read_zones`]' call in
/// `region`, the host's. `None` for a stack with no instance.
pub(crate) fn host_place(
    aws: &dyn Aws,
    region: &str,
    stack: &str,
) -> Result<Option<(String, Option<String>)>, Failure> {
    let instances = read_instances(aws, region, &host_tag_filter(stack))?;
    Ok(instances.into_iter().next())
}

/// The tag filter of one host's stack.
fn host_tag_filter(stack: &str) -> String {
    format!("Name=tag:project,Values={stack}")
}

/// [`read_zones`]' call and its strict reading, with each instance's `InstanceType` after its zone,
/// `None` when it is missing or no string.
fn read_instances(
    aws: &dyn Aws,
    region: &str,
    tag_filter: &str,
) -> Result<Vec<(String, Option<String>)>, Failure> {
    const OPERATION: &str = "describe-instances";
    let answer = aws
        .call(&Call {
            region,
            service: "ec2",
            operation: OPERATION,
            args: &["--filters", tag_filter, COUNT_STATE_FILTER],
            output: Output::Json,
        })
        .map_err(Failure::from)?;
    let reservations = answer
        .get("Reservations")
        .and_then(Value::as_array)
        .ok_or_else(|| unexpected(OPERATION, "Reservations"))?;
    let mut read = Vec::new();
    for reservation in reservations {
        let instances = reservation
            .get("Instances")
            .and_then(Value::as_array)
            .ok_or_else(|| unexpected(OPERATION, "Reservations[].Instances"))?;
        for instance in instances {
            let zone = instance
                .pointer("/Placement/AvailabilityZone")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    unexpected(
                        OPERATION,
                        "Reservations[].Instances[].Placement.AvailabilityZone",
                    )
                })?;
            let instance_type = instance.get("InstanceType").and_then(Value::as_str);
            read.push((zone.to_string(), instance_type.map(str::to_string)));
        }
    }
    Ok(read)
}

/// One place a creation can go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place {
    /// The zone's name, or `None` for `stack-parameters.json`'s subnet, whose zone it does not name.
    pub zone: Option<String>,
    pub subnet: String,
}

/// A hint can promote only a remaining candidate. The requested zone itself, mentioned earlier
/// in AWS's message, is no recommendation. Keep the usual order within each group (D257 F11).
pub(crate) fn prefer_available(others: &mut [Place], reason: &str) {
    let Some((_, suggested)) = reason.split_once("choosing ") else {
        return;
    };
    others.sort_by_key(|place| {
        !place.zone.as_deref().is_some_and(|zone| {
            suggested
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
                .any(|word| word == zone)
        })
    });
}

/// The places a stack `deploy` creates can go and its VPC (operator.md, deploy, step 2; D183 Z1 to
/// Z3), at least one place. **The first is where it goes**; the others are for a provisioning run whose
/// first has no host free (D206 W7).
///
/// - **`network` `None`**, no network listed for `region`: `stack_parameters`' `SubnetId` and
///   `VpcId`, read and checked as before v1.11, and no call is made (Z3). With no such file nothing names a
///   network for `region`, and its failure is [`Creation::NoNetwork`] (D252 A4).
/// - **`network` `Some((vpc, subnets))`**, the region's VPC and its (zone, subnet) pairs: one
///   offerings read for [`creation_ladder`] and `size_asked`, then, only when there is a candidate,
///   one count; the candidates' subnets, [`in_order`], and the network's VPC. **A zone that offers the
///   size asked and not the whole ladder MUST NOT be among them when another offers it all**, however
///   full that one is, nor one that lacks more than the types with more memory than a plain size's when
///   another lacks those alone (D206 G4c, G4f; D217 M2). With no candidate, [`Creation::NoZone`], and no count is made.
///
/// `region` is the current region (R7), which both reads name, and `network` its network in
/// `regions.json`, as the creating deploy reads them ([`mod@crate::deploy`]).
pub(crate) fn creation_placement(
    aws: &dyn Aws,
    region: &str,
    network: Option<(&str, &[(&str, &str)])>,
    platform: &str,
    size_asked: &str,
    stack_parameters: &Path,
) -> Result<(Vec<Place>, String), Creation> {
    let Some((vpc, subnets)) = network else {
        let (subnet, vpc) = file_pair(stack_parameters).map_err(|failure| {
            // One that is there and cannot be used is a fault of the file, and stays the step's.
            match std::fs::symlink_metadata(stack_parameters) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Creation::NoNetwork {
                    region: region.to_string(),
                    failure,
                },
                _ => Creation::Failed(failure),
            }
        })?;
        return Ok((vec![Place { zone: None, subnet }], vpc));
    };
    let ladder = creation_ladder(platform, size_asked);
    let asked = asked_types(&ladder, size_asked);
    let offerings = read_offerings(aws, region, &asked)?;
    let memory_types = memory_ladder_on(platform);
    let candidates = candidates(&ladder, &memory_types, size_asked, subnets, &offerings);
    if candidates.is_empty() {
        return Err(Creation::NoZone(NoZone {
            region: region.to_string(),
            instance_type: size_asked.to_string(),
            offered: offered_types(&asked, subnets, &offerings),
        }));
    }
    let counted = read_counted(aws, region)?;
    let places = in_order(&candidates, &counted)
        .into_iter()
        .map(|(zone, subnet)| Place {
            zone: Some(zone.to_string()),
            subnet: subnet.to_string(),
        })
        .collect();
    Ok((places, vpc.to_string()))
}

/// D206 G6 and D257 F4 for an existing host. Its zone MUST offer `instance_type`, the GPU or NVMe type an
/// update is to give it. Two reads in `region`, the host's: [`read_zones`] of `stack`'s own instances,
/// then the offerings of `instance_type` alone, judged for that zone alone.
///
/// A stack with no instance has no zone to judge by, so no second read is made and the update goes
/// on. A stack has one subnet, which no update changes, so its instances are all in one zone and the
/// first names it. A zone that does not offer the type is [`Creation::HostZone`].
pub(crate) fn host_zone_offers(
    aws: &dyn Aws,
    region: &str,
    stack: &str,
    instance_type: &str,
) -> Result<(), Creation> {
    let zones = read_zones(aws, region, &host_tag_filter(stack))?;
    let Some(zone) = zones.into_iter().next() else {
        return Ok(());
    };
    let offerings = read_offerings(aws, region, &[instance_type])?;
    if offers(&offerings, &zone, instance_type) {
        return Ok(());
    }
    Err(Creation::HostZone(HostZone {
        zone,
        instance_type: instance_type.to_string(),
    }))
}

/// `stack-parameters.json`'s `SubnetId` and `VpcId`, as a creation took them before v1.11: the
/// file read and checked, then each value found by its name, and a file that names either not
/// failing with `agentspace: <path> MUST name SubnetId and VpcId for a new host's stack.`
pub(crate) fn file_pair(path: &Path) -> Result<(String, String), Failure> {
    let parameters = params::read(path)?;
    let find = |name: &str| {
        parameters
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    };
    let (Some(subnet), Some(vpc)) = (find("SubnetId"), find("VpcId")) else {
        return Err(step_failed(&format!(
            "agentspace: {} MUST name SubnetId and VpcId for a new host's stack.",
            path.display()
        )));
    };
    Ok((subnet, vpc))
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentspace_operator_api::AwsError;
    use serde_json::json;
    use std::cell::RefCell;

    // Made-up IDs in AWS's shapes, each marked as a test's (`0b0b...`, `0a0a...`).
    const SUBNET_A: &str = "subnet-0b0b0b0b0b0b0b0a1";
    const SUBNET_B: &str = "subnet-0b0b0b0b0b0b0b0b2";
    const SUBNET_C: &str = "subnet-0b0b0b0b0b0b0b0c3";
    const VPC: &str = "vpc-0a0a0a0a0a0a0a0a0";

    const ARM: &str = "linux/arm64";

    fn three() -> Vec<(&'static str, &'static str)> {
        vec![
            ("us-east-2a", SUBNET_A),
            ("us-east-2b", SUBNET_B),
            ("us-east-2c", SUBNET_C),
        ]
    }

    /// Every type of `types` offered in every zone of `zones`.
    fn offered(types: &[&str], zones: &[&str]) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for z in zones {
            for t in types {
                out.push((t.to_string(), z.to_string()));
            }
        }
        out
    }

    fn counted(zones: &[(&str, usize)]) -> Vec<String> {
        zones
            .iter()
            .flat_map(|(z, n)| std::iter::repeat_n(z.to_string(), *n))
            .collect()
    }

    // ---- The decision (Z1, Z2) ------------------------------------------------------------------

    #[test]
    fn the_ladders_are_the_size_maps_columns_and_then_the_types_with_more_memory() {
        // On Linux the C types, one for each size, xs and s sharing the first, then the M types and the R
        // types a lease can ask for by its memory (D217 M1, M2): 18.
        assert_eq!(
            ladder(ARM),
            [
                "c9g.large",
                "c9g.xlarge",
                "c9g.2xlarge",
                "c9g.4xlarge",
                "c9g.8xlarge",
                "c9g.16xlarge",
                "m9g.large",
                "m9g.xlarge",
                "m9g.2xlarge",
                "m9g.4xlarge",
                "m9g.8xlarge",
                "m9g.16xlarge",
                "r9g.large",
                "r9g.xlarge",
                "r9g.2xlarge",
                "r9g.4xlarge",
                "r9g.8xlarge",
                "r9g.16xlarge"
            ]
        );
        assert_eq!(
            ladder("linux/amd64"),
            [
                "c8a.large",
                "c8a.xlarge",
                "c8a.2xlarge",
                "c8a.4xlarge",
                "c8a.8xlarge",
                "c8a.16xlarge",
                "m8a.large",
                "m8a.xlarge",
                "m8a.2xlarge",
                "m8a.4xlarge",
                "m8a.8xlarge",
                "m8a.16xlarge",
                "r8a.large",
                "r8a.xlarge",
                "r8a.2xlarge",
                "r8a.4xlarge",
                "r8a.8xlarge",
                "r8a.16xlarge"
            ]
        );
        // windows/amd64 has no type under l (D131, D249 W1), and after its own the types that
        // only a class has (D206 G4f).
        assert_eq!(
            ladder("windows/amd64"),
            [
                "m8a.2xlarge",
                "m8a.4xlarge",
                "c8a.8xlarge",
                "c8a.16xlarge",
                "m8a.8xlarge",
                "m8a.16xlarge",
                "r8a.2xlarge",
                "r8a.4xlarge",
                "r8a.8xlarge",
                "r8a.16xlarge"
            ]
        );
        // A GPU type adds its model's three there, after them (D206 G6).
        assert_eq!(
            creation_ladder("windows/amd64", "g6e.8xlarge"),
            [
                "m8a.2xlarge",
                "m8a.4xlarge",
                "c8a.8xlarge",
                "c8a.16xlarge",
                "m8a.8xlarge",
                "m8a.16xlarge",
                "r8a.2xlarge",
                "r8a.4xlarge",
                "r8a.8xlarge",
                "r8a.16xlarge",
                "g6e.4xlarge",
                "g6e.8xlarge",
                "g6e.16xlarge"
            ]
        );
        assert_eq!(
            creation_ladder("windows/amd64", "g6.16xlarge")[10..],
            ["g6.4xlarge", "g6.8xlarge", "g6.16xlarge"]
        );
        // Every type with more memory is in the ladder already, so a creation at one adds none, and so is every
        // platform's largest type.
        for (platform, asked) in [
            ("windows/amd64", "c8a.8xlarge"),
            ("windows/amd64", "c8a.16xlarge"),
            ("windows/amd64", "m8a.16xlarge"),
            ("windows/amd64", "r8a.4xlarge"),
            ("windows/amd64", "r8a.16xlarge"),
            ("linux/amd64", "m8a.16xlarge"),
            ("linux/amd64", "r8a.large"),
            (ARM, "c9g.16xlarge"),
            (ARM, "m9g.xlarge"),
            (ARM, "r9g.16xlarge"),
        ] {
            assert_eq!(creation_ladder(platform, asked), ladder(platform));
        }
        assert!(ladder("windows/arm64").is_empty());
    }

    #[test]
    fn a_twin_is_required_at_every_fallback_only_when_asked_for() {
        for (platform, plain, twin) in [
            (ARM, "c9g.xlarge", "c9gd.xlarge"),
            ("linux/amd64", "r8a.2xlarge", "r8id.2xlarge"),
            ("windows/amd64", "m8a.4xlarge", "m8id.4xlarge"),
        ] {
            let all = ladder(platform);
            assert!(!asked_types(&all, plain).contains(&twin));
            assert!(asked_types(&all, twin).contains(&twin));
            let mut offers = offered(&all, &["us-east-2a"]);
            let zones = |ty: &str, offerings: &[(String, String)]| {
                candidates(
                    &creation_ladder(platform, ty),
                    &memory_ladder_on(platform),
                    ty,
                    &three(),
                    offerings,
                )
                .into_iter()
                .map(|(zone, _)| zone)
                .collect::<Vec<_>>()
            };
            assert!(zones(twin, &offers).is_empty());
            offers.extend(offered(&[twin], &["us-east-2b"]));
            assert_eq!(zones(twin, &offers), ["us-east-2b"]);
            assert_eq!(zones(plain, &offers), ["us-east-2a"]);
            offers.extend(offered(&all, &["us-east-2c"]));
            offers.extend(offered(&[twin], &["us-east-2c"]));
            assert_eq!(zones(twin, &offers), ["us-east-2c"]);
        }
    }

    #[test]
    fn six_hosts_in_2a_and_none_elsewhere_places_a_new_host_in_2b() {
        let l = ladder(ARM);
        let offerings = offered(&l, &["us-east-2a", "us-east-2b", "us-east-2c"]);
        assert_eq!(
            choose(
                &l,
                "m9g.xlarge",
                &three(),
                &offerings,
                &counted(&[("us-east-2a", 6)])
            ),
            Some(("us-east-2b", SUBNET_B))
        );
    }

    #[test]
    fn a_tie_goes_to_the_first_zone_in_name_order_whatever_the_networks_order() {
        let l = ladder(ARM);
        let offerings = offered(&l, &["us-east-2a", "us-east-2b", "us-east-2c"]);
        let mut reversed = three();
        reversed.reverse();
        for subnets in [three(), reversed] {
            // No host anywhere: 2a.
            assert_eq!(
                choose(&l, "m9g.xlarge", &subnets, &offerings, &[]),
                Some(("us-east-2a", SUBNET_A))
            );
            // 2a and 2c hold one each, 2b two: 2a.
            assert_eq!(
                choose(
                    &l,
                    "m9g.xlarge",
                    &subnets,
                    &offerings,
                    &counted(&[("us-east-2c", 1), ("us-east-2b", 2), ("us-east-2a", 1)])
                ),
                Some(("us-east-2a", SUBNET_A))
            );
            // 2c alone holds fewest.
            assert_eq!(
                choose(
                    &l,
                    "m9g.xlarge",
                    &subnets,
                    &offerings,
                    &counted(&[("us-east-2a", 1), ("us-east-2b", 1)])
                ),
                Some(("us-east-2c", SUBNET_C))
            );
        }
        // Byte order, not length: "us-east-2a" before "us-east-2aa" before "us-east-2b".
        let odd = [
            ("us-east-2b", SUBNET_B),
            ("us-east-2aa", SUBNET_C),
            ("us-east-2a", SUBNET_A),
        ];
        let offerings = offered(&l, &["us-east-2a", "us-east-2aa", "us-east-2b"]);
        assert_eq!(
            choose(
                &l,
                "m9g.xlarge",
                &odd,
                &offerings,
                &counted(&[("us-east-2a", 1)])
            ),
            Some(("us-east-2aa", SUBNET_C))
        );
    }

    #[test]
    fn a_zone_lacking_one_ladder_type_is_passed_over_however_empty() {
        let l = ladder(ARM);
        let mut offerings = offered(&l, &["us-east-2a", "us-east-2b"]);
        // 2c offers every type but the largest, the 16xlarge R one (D183 Z2, D217 M2).
        assert_eq!(l.last(), Some(&"r9g.16xlarge"));
        offerings.extend(offered(&l[..l.len() - 1], &["us-east-2c"]));
        assert_eq!(
            choose(
                &l,
                "m9g.large",
                &three(),
                &offerings,
                &counted(&[("us-east-2a", 3), ("us-east-2b", 2)])
            ),
            Some(("us-east-2b", SUBNET_B))
        );
    }

    #[test]
    fn with_no_full_ladder_zone_the_zones_offering_the_size_asked_are_the_candidates() {
        let l = ladder(ARM);
        // No zone offers m9g.4xlarge or a larger type; 2a and 2c offer m9g.xlarge, 2b does not.
        let mut offerings = offered(
            &["c9g.large", "m9g.large", "m9g.xlarge"],
            &["us-east-2a", "us-east-2c"],
        );
        offerings.extend(offered(
            &["c9g.large", "m9g.large", "m9g.2xlarge"],
            &["us-east-2b"],
        ));
        assert_eq!(
            candidates(&l, &[], "m9g.xlarge", &three(), &offerings),
            [("us-east-2a", SUBNET_A), ("us-east-2c", SUBNET_C)]
        );
        assert_eq!(
            choose(
                &l,
                "m9g.xlarge",
                &three(),
                &offerings,
                &counted(&[("us-east-2a", 2), ("us-east-2b", 0)])
            ),
            Some(("us-east-2c", SUBNET_C))
        );
    }

    #[test]
    fn a_full_ladder_zone_lacking_a_size_asked_outside_the_ladder_is_not_a_full_candidate() {
        // A -InstanceType outside the ladder (r9g.12xlarge) is asked for: the whole-ladder zones must
        // offer it too, so 2a, which lacks it, is passed over for 2b.
        let l = ladder(ARM);
        let mut offerings = offered(&l, &["us-east-2a", "us-east-2b"]);
        offerings.push(("r9g.12xlarge".to_string(), "us-east-2b".to_string()));
        assert_eq!(
            choose(
                &l,
                "r9g.12xlarge",
                &three(),
                &offerings,
                &counted(&[("us-east-2b", 4)])
            ),
            Some(("us-east-2b", SUBNET_B))
        );
    }

    #[test]
    fn no_zone_offering_the_size_asked_answers_none() {
        let l = ladder(ARM);
        let offerings = offered(
            &["c9g.large", "m9g.large"],
            &["us-east-2a", "us-east-2b", "us-east-2c"],
        );
        assert_eq!(choose(&l, "m9g.xlarge", &three(), &offerings, &[]), None);
        assert_eq!(choose(&l, "m9g.xlarge", &three(), &[], &[]), None);
        assert_eq!(
            choose(&l, "m9g.xlarge", &[], &offered(&l, &["us-east-2a"]), &[]),
            None
        );
    }

    #[test]
    fn a_zone_with_no_subnet_is_never_chosen() {
        let l = ladder(ARM);
        // 2d offers everything and holds nothing, but the network has no subnet there.
        let offerings = offered(
            &l,
            &["us-east-2a", "us-east-2b", "us-east-2c", "us-east-2d"],
        );
        assert_eq!(
            choose(
                &l,
                "m9g.xlarge",
                &three(),
                &offerings,
                &counted(&[("us-east-2a", 1), ("us-east-2b", 1), ("us-east-2c", 1)])
            ),
            Some(("us-east-2a", SUBNET_A))
        );
        // Only 2d offers the size asked: no zone.
        let offerings = offered(&l, &["us-east-2d"]);
        assert_eq!(choose(&l, "m9g.xlarge", &three(), &offerings, &[]), None);
        // A zone listed twice keeps its first subnet.
        let twice = [("us-east-2a", SUBNET_A), ("us-east-2a", SUBNET_B)];
        assert_eq!(
            choose(&l, "m9g.xlarge", &twice, &offered(&l, &["us-east-2a"]), &[]),
            Some(("us-east-2a", SUBNET_A))
        );
    }

    #[test]
    fn windows_ladder_is_judged_without_the_sizes_under_l() {
        // No type under m8a.2xlarge is offered anywhere: windows/amd64 needs none of them.
        let l = ladder("windows/amd64");
        let offerings = offered(&l, &["us-east-1a"]);
        let subnets = [("us-east-1a", SUBNET_A), ("us-east-1f", SUBNET_B)];
        assert_eq!(
            candidates(&l, &[], "m8a.4xlarge", &subnets, &offerings),
            [("us-east-1a", SUBNET_A)]
        );
        // linux/amd64's ladder holds smaller types, so 1a is no whole-ladder zone there; it is still
        // a candidate by the size asked.
        let amd = ladder("linux/amd64");
        assert_eq!(
            candidates(&amd, &[], "m8a.4xlarge", &subnets, &offerings),
            [("us-east-1a", SUBNET_A)]
        );
        let mut both = offerings.clone();
        both.extend(offered(&amd, &["us-east-1f"]));
        assert_eq!(
            candidates(&amd, &[], "m8a.4xlarge", &subnets, &both),
            [("us-east-1f", SUBNET_B)]
        );
    }

    #[test]
    fn a_zone_lacking_a_class_type_alone_comes_after_the_whole_ladder_and_before_the_size_asked() {
        const WIN: &str = "windows/amd64";
        let class = memory_ladder_on(WIN);
        assert_eq!(
            class,
            [
                "m8a.8xlarge",
                "m8a.16xlarge",
                "r8a.2xlarge",
                "r8a.4xlarge",
                "r8a.8xlarge",
                "r8a.16xlarge"
            ]
        );
        // A plain creation and a GPU one: the ladder of each, without the class's types.
        for size in ["m8a.4xlarge", "c8a.16xlarge", "g6.4xlarge", "g6.16xlarge"] {
            let whole = creation_ladder(WIN, size);
            let without: Vec<&str> = whole
                .iter()
                .copied()
                .filter(|t| !class.contains(t))
                .collect();
            assert_eq!(without.len() + class.len(), whole.len());
            let of = |a: &[&str], b: &[&str], c: &[&str]| {
                let mut offerings = offered(a, &["us-east-2a"]);
                offerings.extend(offered(b, &["us-east-2b"]));
                offerings.extend(offered(c, &["us-east-2c"]));
                candidates(&whole, &class, size, &three(), &offerings)
            };
            // One zone has the whole ladder: that one alone.
            assert_eq!(of(&[size], &without, &whole), [("us-east-2c", SUBNET_C)]);
            // No zone has the classes' types: those with the rest, never the one with the size alone.
            assert_eq!(
                of(&[size], &without, &without),
                [("us-east-2b", SUBNET_B), ("us-east-2c", SUBNET_C)]
            );
            // All but one of them beside the rest, whichever is lacking, is not the whole ladder, so they
            // count for nothing: a zone that lacks an r8a or m8a.8xlarge type alone is taken here.
            for lacking in &class {
                let most: Vec<&str> = whole.iter().copied().filter(|t| t != lacking).collect();
                assert_eq!(
                    of(&[size], &most, &without),
                    [("us-east-2b", SUBNET_B), ("us-east-2c", SUBNET_C)],
                    "{lacking}"
                );
            }
            // A zone without c8a.8xlarge has not the plain ladder, whatever else it has: the last step
            // takes it, and only when no zone has the plain ladder.
            let no_c8a: Vec<&str> = whole
                .iter()
                .copied()
                .filter(|t| *t != "c8a.8xlarge")
                .collect();
            assert_eq!(of(&no_c8a, &without, &[]), [("us-east-2b", SUBNET_B)]);
            assert_eq!(
                of(&no_c8a, &[size], &[]),
                [("us-east-2a", SUBNET_A), ("us-east-2b", SUBNET_B)]
            );
            // A class's type in a zone that lacks another type counts for nothing.
            assert_eq!(
                of(&[size, class[0]], &without, &[]),
                [("us-east-2b", SUBNET_B)]
            );
            // No zone has the rest of the ladder: those with the size asked.
            assert_eq!(
                of(&[size], &[size, class[0]], &class),
                [("us-east-2a", SUBNET_A), ("us-east-2b", SUBNET_B)]
            );
            assert!(of(&class, &[], &[]).is_empty());
        }
        // A creation at a class's type always needs a zone that offers it, the others or not.
        for (asked, other) in [
            (class[0], class[1]),
            (class[1], class[0]),
            (class[2], class[3]),
        ] {
            let whole = creation_ladder(WIN, asked);
            let rest: Vec<&str> = whole.iter().copied().filter(|t| *t != asked).collect();
            assert!(rest.contains(&other));
            let mut offerings = offered(&rest, &["us-east-2a"]);
            assert!(candidates(&whole, &class, asked, &three(), &offerings).is_empty());
            offerings.extend(offered(&[asked], &["us-east-2b"]));
            assert_eq!(
                candidates(&whole, &class, asked, &three(), &offerings),
                [("us-east-2b", SUBNET_B)]
            );
        }
    }

    /// The same three steps on Linux (D206 G4e's rule, on every platform from D217 M2): the zones with all 18
    /// types, then those with the plain sizes' six, then those with the type asked alone.
    #[test]
    fn a_new_linux_host_goes_by_the_whole_ladder_then_the_plain_sizes_types_then_the_type_asked() {
        for (platform, plain, own, more, most) in [
            (ARM, "c9g", "c9g.xlarge", "m9g.xlarge", "r9g.2xlarge"),
            (
                "linux/amd64",
                "c8a",
                "c8a.xlarge",
                "m8a.xlarge",
                "r8a.2xlarge",
            ),
        ] {
            let memory = memory_ladder_on(platform);
            assert_eq!(memory.len(), 12);
            // A plain size's type, one an M type's memory needs and one an R type's does.
            for asked in [own, more, most] {
                let whole = creation_ladder(platform, asked);
                assert_eq!(whole.len(), 18);
                let of_plain: Vec<&str> = whole
                    .iter()
                    .copied()
                    .filter(|t| t.starts_with(plain))
                    .collect();
                assert_eq!(of_plain, whole[..6]);
                let with_asked = asked_types(&of_plain, asked);
                let of = |a: &[&str], b: &[&str], c: &[&str]| {
                    let mut offerings = offered(a, &["us-east-2a"]);
                    offerings.extend(offered(b, &["us-east-2b"]));
                    offerings.extend(offered(c, &["us-east-2c"]));
                    candidates(&whole, &memory, asked, &three(), &offerings)
                };
                let (a, b, c) = (
                    ("us-east-2a", SUBNET_A),
                    ("us-east-2b", SUBNET_B),
                    ("us-east-2c", SUBNET_C),
                );
                // 1: a zone with all 18 is the one place, whatever the others have.
                assert_eq!(of(&[asked], &with_asked, &whole), [c], "{asked}");
                // 2: with none, those with the plain sizes' types and the type asked, whichever other type
                // they lack, and never the one with the type asked alone.
                for lacking in memory.iter().filter(|t| **t != asked) {
                    let most: Vec<&str> = whole.iter().copied().filter(|t| t != lacking).collect();
                    assert_eq!(
                        of(&[asked], &most, &with_asked),
                        [b, c],
                        "{asked}: {lacking}"
                    );
                }
                // 3: with none, those with the type asked, one that has every type but a plain size's among
                // them.
                let lacking = if asked == own { of_plain[2] } else { own };
                let no_plain: Vec<&str> = whole.iter().copied().filter(|t| *t != lacking).collect();
                assert_eq!(of(&[asked], &no_plain, &[]), [a, b], "{asked}");
                assert_eq!(of(&no_plain, &with_asked, &[asked]), [b], "{asked}");
                // A zone without the type asked is no place, whatever else it has.
                let without: Vec<&str> = whole.iter().copied().filter(|t| *t != asked).collect();
                assert!(of(&without, &without, &[]).is_empty(), "{asked}");
            }
        }
    }

    /// A creation on Linux asks for all 18 types, so what it says is offered holds a memory's type whatever
    /// type it decided ([`NoZone::offered`]), which the refusal of a lease that asks for memory needs.
    #[test]
    fn a_linux_creation_with_no_zone_says_which_memory_types_are_offered() {
        let aws = Recording::default();
        aws.offerings.borrow_mut().push(offerings_answer(&offered(
            &["r9g.xlarge", "c9g.large", "m9g.4xlarge"],
            &["us-east-2b"],
        )));
        let placed = creation_placement(
            &aws,
            "us-east-2",
            Some((VPC, &three())),
            ARM,
            "c9g.xlarge",
            Path::new("not-read"),
        );
        let Err(Creation::NoZone(no_zone)) = placed else {
            panic!("A zone was found: {placed:?}");
        };
        assert_eq!(no_zone.instance_type, "c9g.xlarge");
        assert_eq!(no_zone.offered, ["c9g.large", "m9g.4xlarge", "r9g.xlarge"]);
        assert_eq!(*aws.calls.borrow(), [OFFERINGS_CALL]);
    }

    #[test]
    fn a_creation_reads_the_class_types_and_goes_on_without_them() {
        // No zone offers an r8a type, and the least used, 2a, lacks c8a.16xlarge too.
        let mut offerings = offered(
            &["m8a.2xlarge", "m8a.4xlarge", "c8a.8xlarge"],
            &["us-east-2a"],
        );
        offerings.extend(offered(
            &["m8a.2xlarge", "m8a.4xlarge", "c8a.8xlarge", "c8a.16xlarge"],
            &["us-east-2b", "us-east-2c"],
        ));
        let aws = Recording::default();
        aws.offerings
            .borrow_mut()
            .push(offerings_answer(&offerings));
        aws.instances.borrow_mut().push(Ok(json!({"Reservations": [
            {"Instances": [{"Placement": {"AvailabilityZone": "us-east-2b"}}]}
        ]})));
        let placed = creation_placement(
            &aws,
            "us-east-2",
            Some((VPC, &three())),
            "windows/amd64",
            "m8a.4xlarge",
            Path::new("not-read"),
        );
        // The two zones that lack the classes' types alone, the least used first, and never 2a.
        let (b, c) = (("us-east-2b", SUBNET_B), ("us-east-2c", SUBNET_C));
        assert_eq!(placed.unwrap(), (places(&[c, b]), VPC.to_string()));
        assert!(
            aws.calls.borrow()[0]
                .ends_with("Values=m8a.2xlarge,m8a.4xlarge,c8a.8xlarge,c8a.16xlarge,m8a.8xlarge,m8a.16xlarge,r8a.2xlarge,r8a.4xlarge,r8a.8xlarge,r8a.16xlarge")
        );
    }

    #[test]
    fn the_size_asked_is_the_type_given_then_the_platforms_then_the_templates() {
        assert_eq!(
            size_asked(Some("m9g.2xlarge"), Some("m8a.xlarge")),
            "m9g.2xlarge"
        );
        assert_eq!(size_asked(None, Some("m8a.xlarge")), "m8a.xlarge");
        assert_eq!(size_asked(None, None), "m9g.xlarge");
    }

    #[test]
    fn the_templates_default_is_the_one_infra_agentspace_yaml_gives() {
        let template = std::str::from_utf8(crate::embedded::TEMPLATE).unwrap();
        let block = template
            .split_once("\n  InstanceType:\n")
            .expect("the template has an InstanceType parameter")
            .1;
        let default = block
            .lines()
            .take_while(|l| l.starts_with("    "))
            .find_map(|l| l.trim().strip_prefix("Default: "))
            .expect("the InstanceType parameter has a default");
        assert_eq!(default, TEMPLATE_INSTANCE_TYPE);
    }

    #[test]
    fn the_offered_types_are_those_a_zone_with_a_subnet_offers() {
        let asked = ["c9g.large", "m9g.large", "m9g.xlarge"];
        let mut offerings = offered(&["c9g.large"], &["us-east-2a"]);
        offerings.extend(offered(&["m9g.xlarge"], &["us-east-2z"]));
        offerings.extend(offered(&["m9g.large", "c9g.large"], &["us-east-2b"]));
        assert_eq!(
            offered_types(&asked, &three(), &offerings),
            ["c9g.large", "m9g.large"]
        );
    }

    // ---- The reads --------------------------------------------------------------------------

    /// Records each call as `<service> <operation> [<output>] <args joined by " | ">`, and answers
    /// each operation from its own queue.
    #[derive(Default)]
    struct Recording {
        calls: RefCell<Vec<String>>,
        /// The region each call named, in the calls' order.
        regions: RefCell<Vec<String>>,
        offerings: RefCell<Vec<Result<Value, AwsError>>>,
        instances: RefCell<Vec<Result<Value, AwsError>>>,
    }

    impl Aws for Recording {
        fn call(&self, call: &Call) -> Result<Value, AwsError> {
            let output = match call.output {
                Output::Json => "json",
                Output::PassThrough => "pass",
                Output::Ignore => "ignore",
                Output::Checked => "checked",
            };
            self.calls.borrow_mut().push(format!(
                "{} {} [{output}] {}",
                call.service,
                call.operation,
                call.args.join(" | ")
            ));
            self.regions.borrow_mut().push(call.region.to_string());
            let queue = match (call.service, call.operation) {
                ("ec2", "describe-instance-type-offerings") => &self.offerings,
                ("ec2", "describe-instances") => &self.instances,
                other => panic!("unexpected call {other:?}"),
            };
            queue.borrow_mut().remove(0)
        }
    }

    fn offerings_answer(pairs: &[(String, String)]) -> Result<Value, AwsError> {
        Ok(json!({"InstanceTypeOfferings": pairs
            .iter()
            .map(|(t, z)| json!({"InstanceType": t, "LocationType": "availability-zone", "Location": z}))
            .collect::<Vec<_>>()}))
    }

    fn instances_answer(zones: &[&str]) -> Result<Value, AwsError> {
        Ok(json!({"Reservations": [
            {"Instances": zones.iter().map(|z| json!({"Placement": {"AvailabilityZone": z}})).collect::<Vec<_>>()},
            {"Instances": []}
        ]}))
    }

    const OFFERINGS_CALL: &str = "ec2 describe-instance-type-offerings [json] --location-type | availability-zone | --filters | Name=instance-type,Values=c9g.large,c9g.xlarge,c9g.2xlarge,c9g.4xlarge,c9g.8xlarge,c9g.16xlarge,m9g.large,m9g.xlarge,m9g.2xlarge,m9g.4xlarge,m9g.8xlarge,m9g.16xlarge,r9g.large,r9g.xlarge,r9g.2xlarge,r9g.4xlarge,r9g.8xlarge,r9g.16xlarge";
    const COUNT_CALL: &str = "ec2 describe-instances [json] --filters | Name=tag:project,Values=agentspace-host-*,agentspace-*-host-* | Name=instance-state-name,Values=pending,running,shutting-down,stopping,stopped";

    #[test]
    fn each_read_passes_its_exact_arguments() {
        let aws = Recording::default();
        aws.offerings
            .borrow_mut()
            .push(offerings_answer(&offered(&ladder(ARM), &["us-east-2a"])));
        aws.instances
            .borrow_mut()
            .push(instances_answer(&["us-east-2a"]));
        let pairs =
            read_offerings(&aws, "us-east-1", &asked_types(&ladder(ARM), "m9g.xlarge")).unwrap();
        assert_eq!(pairs.len(), 18);
        assert_eq!(read_counted(&aws, "us-east-1").unwrap(), ["us-east-2a"]);
        assert_eq!(*aws.calls.borrow(), [OFFERINGS_CALL, COUNT_CALL]);
        // Each names the region it is given, the current region (R7).
        assert_eq!(*aws.regions.borrow(), ["us-east-1", "us-east-1"]);
        // A size asked outside the ladder comes last; windows/amd64's ladder has ten types.
        let aws = Recording::default();
        aws.offerings.borrow_mut().push(offerings_answer(&[]));
        aws.offerings.borrow_mut().push(offerings_answer(&[]));
        read_offerings(
            &aws,
            "us-east-2",
            &asked_types(&ladder(ARM), "r9g.12xlarge"),
        )
        .unwrap();
        read_offerings(
            &aws,
            "us-east-2",
            &asked_types(&ladder("windows/amd64"), "m8a.4xlarge"),
        )
        .unwrap();
        assert_eq!(
            *aws.calls.borrow(),
            [
                format!("{OFFERINGS_CALL},r9g.12xlarge"),
                "ec2 describe-instance-type-offerings [json] --location-type | availability-zone | --filters | Name=instance-type,Values=m8a.2xlarge,m8a.4xlarge,c8a.8xlarge,c8a.16xlarge,m8a.8xlarge,m8a.16xlarge,r8a.2xlarge,r8a.4xlarge,r8a.8xlarge,r8a.16xlarge".to_string(),
            ]
        );
    }

    #[test]
    fn a_malformed_offerings_answer_names_its_member_and_nothing_of_the_answer() {
        for (answer, member) in [
            (json!({}), "InstanceTypeOfferings"),
            (
                json!({"InstanceTypeOfferings": {}}),
                "InstanceTypeOfferings",
            ),
            (
                json!({"InstanceTypeOfferings": [{"Location": "us-east-2a"}]}),
                "InstanceTypeOfferings[].InstanceType",
            ),
            (
                json!({"InstanceTypeOfferings": [{"InstanceType": "m9g.large", "Location": 7}]}),
                "InstanceTypeOfferings[].Location",
            ),
        ] {
            let aws = Recording::default();
            aws.offerings.borrow_mut().push(Ok(answer));
            let f = read_offerings(&aws, "us-east-2", &["m9g.large"]).unwrap_err();
            assert_eq!(
                f.message,
                format!(
                    "agentspace: Unexpected answer from ec2 describe-instance-type-offerings: no {member}."
                )
            );
        }
        // An empty list is an answer: no zone offers any type asked.
        let aws = Recording::default();
        aws.offerings.borrow_mut().push(offerings_answer(&[]));
        assert_eq!(
            read_offerings(&aws, "us-east-2", &["m9g.large"]).unwrap(),
            []
        );
    }

    #[test]
    fn a_malformed_count_answer_names_its_member_and_nothing_of_the_answer() {
        for (answer, member) in [
            (json!({}), "Reservations"),
            (json!({"Reservations": [{}]}), "Reservations[].Instances"),
            (
                json!({"Reservations": [{"Instances": [{"Placement": {}, "InstanceId": "i-0a0a0a0a0a0a0a0a0"}]}]}),
                "Reservations[].Instances[].Placement.AvailabilityZone",
            ),
            (
                json!({"Reservations": [{"Instances": [{"Placement": {"AvailabilityZone": 2}}]}]}),
                "Reservations[].Instances[].Placement.AvailabilityZone",
            ),
        ] {
            let aws = Recording::default();
            aws.instances.borrow_mut().push(Ok(answer));
            let f = read_counted(&aws, "us-east-2").unwrap_err();
            assert_eq!(
                f.message,
                format!("agentspace: Unexpected answer from ec2 describe-instances: no {member}.")
            );
            assert!(!f.message.contains("i-0a0a"));
        }
        let aws = Recording::default();
        aws.instances
            .borrow_mut()
            .push(Ok(json!({"Reservations": []})));
        assert!(read_counted(&aws, "us-east-2").unwrap().is_empty());
    }

    #[test]
    fn a_failed_read_fails_as_every_call_does_sign_in_first() {
        let aws = Recording::default();
        aws.offerings.borrow_mut().push(Err(AwsError::SignIn));
        assert_eq!(
            read_offerings(&aws, "us-east-2", &["m9g.large"]).unwrap_err(),
            Failure::from(AwsError::SignIn)
        );
        aws.instances
            .borrow_mut()
            .push(Err(AwsError::Failed("UnauthorizedOperation".into())));
        assert_eq!(
            read_counted(&aws, "us-east-2").unwrap_err().message,
            "agentspace: UnauthorizedOperation"
        );
    }

    // ---- The placement ----------------------------------------------------------------------

    fn parameters_file(dir: &Path, body: &str) -> std::path::PathBuf {
        let path = dir.join("stack-parameters.json");
        std::fs::write(&path, body).unwrap();
        path
    }

    #[test]
    fn with_no_network_the_files_pair_is_used_and_neither_read_is_made() {
        let dir = tempfile::tempdir().unwrap();
        let path = parameters_file(
            dir.path(),
            &format!(r#"{{"version":0,"parameters":{{"VpcId":"{VPC}","SubnetId":"{SUBNET_A}"}}}}"#),
        );
        let aws = Recording::default();
        assert_eq!(
            creation_placement(&aws, "us-east-2", None, ARM, "m9g.xlarge", &path),
            Ok((
                vec![Place {
                    zone: None,
                    subnet: SUBNET_A.to_string()
                }],
                VPC.to_string()
            ))
        );
        assert!(aws.calls.borrow().is_empty());
        // A file that names neither fails as before v1.11, and still makes no call.
        let path = parameters_file(dir.path(), r#"{"version":0,"parameters":{"VpcId":"x"}}"#);
        let f = creation_placement(&aws, "us-east-2", None, ARM, "m9g.xlarge", &path).unwrap_err();
        assert_eq!(
            f,
            Creation::Failed(step_failed(&format!(
                "agentspace: {} MUST name SubnetId and VpcId for a new host's stack.",
                path.display()
            )))
        );
        // With no such file nothing names a network, which is told apart with the same message (D252 A4).
        std::fs::remove_file(&path).unwrap();
        let f = creation_placement(&aws, "us-east-2", None, ARM, "m9g.xlarge", &path).unwrap_err();
        let failure = Failure {
            message: format!(
                "agentspace: Missing {}; copy infra\\stack-parameters.example.json and fill it in.",
                path.display()
            ),
            caller: agentspace_operator_api::CallerFailure::CouldNotReach,
        };
        assert_eq!(
            f,
            Creation::NoNetwork {
                region: "us-east-2".to_string(),
                failure: failure.clone(),
            }
        );
        assert_eq!(f.into_failure(), failure);
        assert!(aws.calls.borrow().is_empty());
    }

    fn places(zones: &[(&str, &str)]) -> Vec<Place> {
        zones
            .iter()
            .map(|(zone, subnet)| Place {
                zone: Some(zone.to_string()),
                subnet: subnet.to_string(),
            })
            .collect()
    }

    /// D206 W7: the places after the first are the other candidates of the rule that gave it, so a zone
    /// that offers the size asked alone is none of them while another offers the whole ladder.
    #[test]
    fn a_zone_with_the_size_alone_is_no_place_beside_one_with_the_whole_ladder() {
        let l = ladder(ARM);
        let subnets = three();
        let path = Path::new("not-read");
        let ask = |offerings: &[(String, String)], held: &[&str]| {
            let aws = Recording::default();
            aws.offerings.borrow_mut().push(offerings_answer(offerings));
            aws.instances.borrow_mut().push(instances_answer(held));
            creation_placement(
                &aws,
                "us-east-2",
                Some((VPC, &subnets)),
                ARM,
                "m9g.xlarge",
                path,
            )
            .unwrap()
            .0
        };
        let mut offerings = offered(&l, &["us-east-2a", "us-east-2c"]);
        offerings.extend(offered(&["m9g.xlarge"], &["us-east-2b"]));
        let (a, b, c) = (
            ("us-east-2a", SUBNET_A),
            ("us-east-2b", SUBNET_B),
            ("us-east-2c", SUBNET_C),
        );
        assert_eq!(ask(&offerings, &["us-east-2a"; 2]), places(&[c, a]));
        // With no zone that offers it all, every zone with the size is one.
        let size_alone = offered(&["m9g.xlarge"], &["us-east-2a", "us-east-2b"]);
        assert_eq!(ask(&size_alone, &[]), places(&[a, b]));
    }

    #[test]
    fn with_a_network_the_chosen_zones_subnet_and_the_networks_vpc_are_used() {
        let dir = tempfile::tempdir().unwrap();
        // No file at all: a network's creation never reads it.
        let path = dir.path().join("stack-parameters.json");
        let aws = Recording::default();
        let l = ladder(ARM);
        aws.offerings.borrow_mut().push(offerings_answer(&offered(
            &l,
            &["us-east-2a", "us-east-2b", "us-east-2c"],
        )));
        aws.instances
            .borrow_mut()
            .push(instances_answer(&["us-east-2a"; 6]));
        let subnets = three();
        assert_eq!(
            creation_placement(
                &aws,
                "us-east-2",
                Some((VPC, &subnets)),
                ARM,
                "m9g.xlarge",
                &path
            ),
            Ok((
                places(&[
                    ("us-east-2b", SUBNET_B),
                    ("us-east-2c", SUBNET_C),
                    ("us-east-2a", SUBNET_A)
                ]),
                VPC.to_string()
            ))
        );
        assert_eq!(*aws.calls.borrow(), [OFFERINGS_CALL, COUNT_CALL]);
        assert_eq!(*aws.regions.borrow(), ["us-east-2", "us-east-2"]);
    }

    #[test]
    fn with_no_candidate_no_count_is_made_and_the_answer_is_no_zone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stack-parameters.json");
        let aws = Recording::default();
        aws.offerings.borrow_mut().push(offerings_answer(&offered(
            &["c9g.large", "m9g.large"],
            &["us-east-1a", "us-east-1f"],
        )));
        let subnets = [("us-east-1a", SUBNET_A)];
        let no = creation_placement(
            &aws,
            "us-east-1",
            Some((VPC, &subnets)),
            ARM,
            "m9g.2xlarge",
            &path,
        )
        .unwrap_err();
        assert_eq!(
            no,
            Creation::NoZone(NoZone {
                region: "us-east-1".to_string(),
                instance_type: "m9g.2xlarge".to_string(),
                offered: vec!["c9g.large".to_string(), "m9g.large".to_string()],
            })
        );
        assert_eq!(aws.calls.borrow().len(), 1);
        assert_eq!(*aws.regions.borrow(), ["us-east-1"]);
        let f = no.into_failure();
        assert_eq!(
            f.message,
            "agentspace: No zone of region 'us-east-1' offers instance type 'm9g.2xlarge'; no stack was made."
        );
        assert!(!f.message.contains("subnet-") && !f.message.contains("vpc-"));
        // A network with no subnet at all has no candidate either.
        let aws = Recording::default();
        aws.offerings
            .borrow_mut()
            .push(offerings_answer(&offered(&ladder(ARM), &["us-east-1a"])));
        assert!(matches!(
            creation_placement(
                &aws,
                "us-east-1",
                Some((VPC, &[])),
                ARM,
                "m9g.xlarge",
                &path
            ),
            Err(Creation::NoZone(_))
        ));
    }

    #[test]
    fn a_failed_read_in_a_placement_is_a_plain_failure() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stack-parameters.json");
        let aws = Recording::default();
        aws.offerings
            .borrow_mut()
            .push(offerings_answer(&offered(&ladder(ARM), &["us-east-2a"])));
        aws.instances.borrow_mut().push(Err(AwsError::SignIn));
        let subnets = three();
        assert_eq!(
            creation_placement(
                &aws,
                "us-east-2",
                Some((VPC, &subnets)),
                ARM,
                "m9g.xlarge",
                &path
            ),
            Err(Creation::Failed(Failure::from(AwsError::SignIn)))
        );
    }
}
