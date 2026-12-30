//! `region` and `network` (docs/operator.md, region, network; D183 R3 to R5): the current region,
//! a laptop setting, and agentspace's own network in a region. The file and its rules are
//! agentspace-state's (docs/state.md, The regions file).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **No line either command prints MUST hold a VPC or subnet ID** (D183 R3): a region is named by
//!   its name and its zones' names alone, and a failure counts what is missing, never quoting it.
//! - **`region` makes no AWS call** and changes no host; `-Set` writes the file and nothing else.
//! - **Every call `network` makes names the region its `-Region` gives** (D183 R2's rule, S01's
//!   [`Call::region`]), never the default region: the region of each call is the command line's.
//! - **`network` is refused before any AWS call when the file lists a network for its region**,
//!   and before the deploy when the region has no available zone, when the existence check finds
//!   its stack in a status no create or update starts from, when a create finds more than
//!   [`MAX_ZONES`] zones, or when an update finds a new zone with no empty slot.
//! - **A zone keeps its slot for the stack's life** (the architect's ruling, 2026-12-18): a create
//!   fills the slots in the order of the zones' names, and an update keeps each zone the stack
//!   holds in its slot and puts a new zone in the lowest empty one ([`place`]), since a zone that
//!   moved to another slot would replace the subnet hosts use.
//! - **Each writer of the regions file reads it again right before its write and changes only its
//!   own member** (the architect's ruling A, 2026-12-18): `region -Set` its `current`, `network`
//!   its own region's network, so neither undoes the other.
//! - **Its template is carried inside the program** ([`TEMPLATE`]) and written into the command's
//!   own folder just before the deploy, under docs/operator.md's "The operator's folder, one per
//!   command" rules ([`CommandFolder`]).

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use agentspace_operator_api::{AwsError, Call, CallerFailure, Failure, Output};
use agentspace_state::{Network, RegionsFailure, Subnet};
use serde_json::Value;

use crate::{Parts, Request};

/// The network stack's template, the repository's `infra/agentspace-network.yaml` as it is at
/// build time (D183 R5).
pub(crate) const TEMPLATE: &[u8] = include_bytes!("../../../infra/agentspace-network.yaml");
/// The file name the template is written under in the command's folder.
const TEMPLATE_FILE: &str = "agentspace-network.yaml";
/// The network stack's name, in every region.
pub(crate) const STACK: &str = "agentspace-network";
/// The zone slots the template holds, `Zone1` to `Zone6`.
pub(crate) const MAX_ZONES: usize = 6;
/// The six zone slots, `Zone1` to `Zone6` in that order, each a zone's name or empty.
pub(crate) type Slots = [String; MAX_ZONES];
/// How old a command's folder is before the sweep removes it (operator.md, The operator's folder,
/// one per command).
const SWEEP_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// A stack of agentspace's own that is one a region, and what its command's messages call it: the
/// network's here, and `shared`'s (shared.rs).
pub(crate) struct RegionStack {
    pub(crate) name: &'static str,
    /// The command that makes it, which takes `-Region`.
    pub(crate) command: &'static str,
    /// How the last message of [`RegionStack::decide`] names it.
    pub(crate) called: &'static str,
}

const NETWORK: RegionStack = RegionStack {
    name: STACK,
    command: "network",
    called: "The network stack",
};

pub(crate) fn failure(message: String) -> Failure {
    Failure {
        message,
        caller: CallerFailure::Same,
    }
}

/// The home as a full path, so the template's path that the AWS CLI is given is full.
pub(crate) fn full_home(parts: &Parts) -> PathBuf {
    std::path::absolute(&parts.ctx.home).unwrap_or_else(|_| parts.ctx.home.clone())
}

/// A region's zones' names, joined for a line: `us-east-2a, us-east-2b, us-east-2c`.
fn zone_names(network: &Network) -> String {
    let mut zones: Vec<&str> = network.subnets.iter().map(|s| s.zone.as_str()).collect();
    zones.sort_unstable();
    zones.join(", ")
}

/// The refusal of a region given on a line that the command line's check let through, which
/// only a request built some other way can hold.
pub(crate) fn not_a_region(name: &str, region: &str) -> Failure {
    failure(format!(
        "agentspace: {name} MUST be an AWS region's name, not '{}'.",
        region.escape_default()
    ))
}

/// `region` and `region -Set <region>` (operator.md, region).
pub(crate) fn region(request: &Request, parts: &Parts) -> Result<(), Failure> {
    let home = full_home(parts);
    let Some(set) = request.set.as_deref() else {
        let regions = agentspace_state::read_regions(&home)
            .map_err(|f| failure(format!("agentspace: {f}")))?;
        // The listing is the command's report: it prints whatever `-Quiet` says.
        parts
            .report
            .report(&format!("Current region: {}", regions.current));
        let mut networks: Vec<&Network> = regions.networks.iter().collect();
        networks.sort_by(|a, b| a.region.cmp(&b.region));
        if networks.is_empty() {
            parts.report.report("No region has a network listed.");
        }
        for network in networks {
            parts.report.report(&format!(
                "Network {}: {}",
                network.region,
                zone_names(network)
            ));
        }
        return Ok(());
    };
    if !agentspace_state::is_region(set) {
        return Err(not_a_region("-Set", set));
    }
    let not_set = |f: RegionsFailure| {
        failure(format!(
            "agentspace: The current region was not set to {set}: {f}"
        ))
    };
    let mut regions = agentspace_state::read_regions(&home).map_err(not_set)?;
    regions.current = set.to_string();
    agentspace_state::write_regions(&home, &regions).map_err(not_set)?;
    parts
        .say
        .progress(&format!("The current region is now {set}."), None);
    if regions.network(set).is_none() {
        parts.say.progress(
            &format!("{set} has no network listed; network -Region {set} makes one."),
            None,
        );
    }
    Ok(())
}

/// `network -Region <region>` (operator.md, network): its six steps, in order, each failure
/// ending it.
pub(crate) fn network(request: &Request, parts: &Parts) -> Result<(), Failure> {
    let Some(region) = request.network_region.as_deref() else {
        return Err(failure(
            "agentspace: network needs -Region <region>.".to_string(),
        ));
    };
    if !agentspace_state::is_region(region) {
        return Err(not_a_region("-Region", region));
    }
    let home = full_home(parts);

    // Step 1: the refusal of a region that has a network, before any AWS call.
    let regions = agentspace_state::read_regions(&home)
        .map_err(|f| failure(format!("agentspace: No network was made in {region}: {f}")))?;
    if regions.network(region).is_some() {
        return Err(already_listed(region));
    }

    // Step 2: the region's available zones.
    let zones = available_zones(parts, region)?;
    if zones.is_empty() {
        return Err(failure(format!(
            "agentspace: {region} has no available zone, so no network was made."
        )));
    }

    // Step 3: the existence check, before anything is written or deployed, and the slots: a
    // create fills them in the order of the zones' names, and an update keeps each zone the stack
    // holds in its slot. A create and an update deploy with the same call.
    let slots = match existence(parts, region)? {
        None => {
            if zones.len() > MAX_ZONES {
                return Err(failure(format!(
                    "agentspace: {region} has {} available zones, more than the {MAX_ZONES} agentspace's network holds, so no network was made.",
                    zones.len()
                )));
            }
            place(Slots::default(), &zones, region)?
        }
        Some(held) => place(held, &zones, region)?,
    };
    let slotted = slotted_zones(&slots);
    parts.say.progress(
        &format!(
            "Making agentspace's network in {region}, in {} zones: {}.",
            slotted.len(),
            slotted.join(", ")
        ),
        None,
    );

    // Step 4: the template, in the command's own folder, and the deploy.
    let folder = CommandFolder::new(&home);
    let deployed = deploy(parts, region, &slots, &folder);
    folder.remove();
    deployed?;

    // Step 5: the stack's outputs.
    let network = read_outputs(parts, region, &slots)?;

    // Step 6: the record, read again, with the network added: every other member is kept as the
    // file holds it now, so a `region -Set` or another `network` made meanwhile is not undone.
    let not_recorded = |f: RegionsFailure| {
        failure(format!(
            "agentspace: The network of {region} was made but not recorded: {f}"
        ))
    };
    let mut regions = agentspace_state::read_regions(&home).map_err(not_recorded)?;
    if regions.network(region).is_some() {
        return Err(failure(format!(
            "agentspace: The network stack in {region} was deployed, but nothing was recorded: regions.json lists a network for {region} now."
        )));
    }
    regions.networks.push(network);
    agentspace_state::write_regions(&home, &regions).map_err(not_recorded)?;
    parts.say.progress(
        &format!(
            "Recorded the network of {region}: {} zones, {}.",
            slotted.len(),
            slotted.join(", ")
        ),
        None,
    );
    Ok(())
}

fn already_listed(region: &str) -> Failure {
    failure(format!(
        "agentspace: {region} already has a network in regions.json, so no network was made."
    ))
}

/// Step 2's call: `ec2 describe-availability-zones` with the two filters, each one argument, read
/// for every `AvailabilityZones[].ZoneName`, sorted. A missing list or name, a name that is not a
/// zone of `region`, or a name twice fails as an unexpected answer.
fn available_zones(parts: &Parts, region: &str) -> Result<Vec<String>, Failure> {
    let answer = parts
        .aws
        .call(&Call {
            region,
            service: "ec2",
            operation: "describe-availability-zones",
            args: &[
                "--filters",
                "Name=state,Values=available",
                "Name=zone-type,Values=availability-zone",
            ],
            output: Output::Json,
        })
        .map_err(Failure::from)?;
    let unexpected = |what: &str| {
        failure(format!(
            "agentspace: Unexpected answer from ec2 describe-availability-zones: {what}."
        ))
    };
    let Some(list) = answer.get("AvailabilityZones").and_then(Value::as_array) else {
        return Err(unexpected("no AvailabilityZones"));
    };
    let mut zones = Vec::with_capacity(list.len());
    for zone in list {
        let Some(name) = zone.get("ZoneName").and_then(Value::as_str) else {
            return Err(unexpected("no AvailabilityZones[].ZoneName"));
        };
        if !agentspace_state::is_zone_of(name, region) {
            return Err(unexpected(&format!(
                "a ZoneName that is not a zone of {region}"
            )));
        }
        zones.push(name.to_string());
    }
    zones.sort_unstable();
    let count = zones.len();
    zones.dedup();
    if zones.len() != count {
        return Err(unexpected("a ZoneName given twice"));
    }
    Ok(zones)
}

/// Step 3's call, the existence check, read on an update for `Stacks[0].Parameters` too
/// ([`held_slots`]). `None` is a create; `Some` an update, with the slots the stack holds now.
fn existence(parts: &Parts, region: &str) -> Result<Option<Slots>, Failure> {
    NETWORK
        .existing(parts, region)?
        .map(|answer| held_slots(&answer, region))
        .transpose()
}

impl RegionStack {
    /// `cloudformation describe-stacks` of the stack in `region`.
    pub(crate) fn describe(&self, parts: &Parts, region: &str) -> Result<Value, AwsError> {
        parts.aws.call(&Call {
            region,
            service: "cloudformation",
            operation: "describe-stacks",
            args: &["--stack-name", self.name],
            output: Output::Json,
        })
    }

    /// The existence check (operator.md, network, as deploy's), read for `Stacks[0].StackStatus`. A
    /// failure whose error text holds `does not exist`, without regard to case, is no stack, which the
    /// deploy creates; [`RegionStack::decide`] gives every status's path. `None` is a create; `Some` an
    /// update, with the answer.
    pub(crate) fn existing(&self, parts: &Parts, region: &str) -> Result<Option<Value>, Failure> {
        let answer = match self.describe(parts, region) {
            Ok(answer) => answer,
            Err(AwsError::Failed(text)) if text.to_lowercase().contains("does not exist") => {
                return Ok(None);
            }
            Err(e) => return Err(Failure::from(e)),
        };
        let Some(status) = answer
            .pointer("/Stacks/0/StackStatus")
            .and_then(Value::as_str)
        else {
            return Err(failure(
                "agentspace: Unexpected answer from cloudformation describe-stacks: no Stacks[0].StackStatus."
                    .to_string(),
            ));
        };
        match self.decide(status, region)? {
            Existence::Create => Ok(None),
            Existence::Update => Ok(Some(answer)),
        }
    }

    /// The failure of the stack's `cloudformation deploy` in `region`.
    pub(crate) fn deploy_failure(&self, region: &str, e: AwsError) -> Failure {
        match e {
            AwsError::Failed(_) => failure(format!(
                "agentspace: The {} stack's deploy in {region} failed; see the stack events in the console.",
                self.name
            )),
            // #0034's message, or the whole message for a program that cannot be run.
            other => Failure::from(other),
        }
    }
}

/// The slots `Zone1` to `Zone6` hold now, from the existence check's `Stacks[0].Parameters`: each
/// element `{ParameterKey, ParameterValue}`, both strings, an absent or empty value being an empty
/// slot, and a slot no element names being empty. The value of any other key (`VpcCidr`) is not
/// read past its shape. No `Parameters` array fails; so does any element not of that shape, a slot
/// named twice, a slot's value that is not a zone of `region` or a zone in two slots, by count,
/// quoting no value.
fn held_slots(answer: &Value, region: &str) -> Result<Slots, Failure> {
    let unexpected = |what: String| {
        failure(format!(
            "agentspace: Unexpected answer from cloudformation describe-stacks: {what}."
        ))
    };
    let Some(list) = answer
        .pointer("/Stacks/0/Parameters")
        .and_then(Value::as_array)
    else {
        return Err(unexpected("no Stacks[0].Parameters".to_string()));
    };
    let mut slots = Slots::default();
    let mut named = [false; MAX_ZONES];
    let mut wrong = 0usize;
    for element in list {
        let key = element.get("ParameterKey").and_then(Value::as_str);
        let value = match element.get("ParameterValue") {
            None => Some(""),
            Some(v) => v.as_str(),
        };
        let (Some(key), Some(value)) = (key, value) else {
            wrong += 1;
            continue;
        };
        let Some(k) = slot_index(key) else {
            continue;
        };
        let taken = !value.is_empty() && slots.iter().any(|s| s == value);
        if named[k] || taken || (!value.is_empty() && !agentspace_state::is_zone_of(value, region))
        {
            wrong += 1;
            continue;
        }
        named[k] = true;
        slots[k] = value.to_string();
    }
    if wrong > 0 {
        return Err(unexpected(format!(
            "{wrong} of the {} parameters of {STACK} are not of their form",
            list.len()
        )));
    }
    Ok(slots)
}

/// The slot a parameter's key names, `Zone1` to `Zone6` as 0 to 5; `None` for any other key.
fn slot_index(key: &str) -> Option<usize> {
    (0..MAX_ZONES).find(|&i| key == format!("Zone{}", i + 1))
}

/// The slots a deploy passes (the architect's ruling, 2026-12-18): each zone `held` keeps its
/// slot, offered now or not, since `network` never removes a subnet; each zone of `offered` that
/// no slot holds, in the order of their names, takes the lowest empty slot. A create starts from
/// six empty slots, so its zones fill them in order. A zone that finds no empty slot fails, naming
/// it, before anything is written or deployed.
fn place(held: Slots, offered: &[String], region: &str) -> Result<Slots, Failure> {
    let mut slots = held;
    for zone in offered {
        if slots.iter().any(|s| s == zone) {
            continue;
        }
        match slots.iter().position(String::is_empty) {
            Some(i) => slots[i] = zone.clone(),
            None => {
                return Err(failure(format!(
                    "agentspace: The network stack in {region} has no empty zone slot for {zone}, a zone {region} now offers; network changes nothing. Bring it to Terry."
                )));
            }
        }
    }
    Ok(slots)
}

/// The zones the slots hold, in the order of their names, for a progress line.
fn slotted_zones(slots: &Slots) -> Vec<String> {
    let mut zones: Vec<String> = slots.iter().filter(|s| !s.is_empty()).cloned().collect();
    zones.sort_unstable();
    zones
}

/// The two paths the existence check lets on to the deploy. Both deploy with the same call, since
/// `cloudformation deploy` itself creates a stack that is not there and updates one that is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Existence {
    /// No stack, or `REVIEW_IN_PROGRESS`: the deploy creates it.
    Create,
    /// A stack an update can start from: the deploy updates it.
    Update,
}

impl RegionStack {
    /// What a `StackStatus` makes the command do (the architect's ruling, 2026-12-18), deploy's paths
    /// but for the last: `REVIEW_IN_PROGRESS` creates; the five complete statuses an update starts
    /// from update; any other `_IN_PROGRESS` status, and `ROLLBACK_COMPLETE`, fail with deploy's
    /// messages; **every other status fails naming the status and MUST NOT name `delete-stack`**,
    /// since by then hosts in the region can use what the stack holds.
    fn decide(&self, status: &str, region: &str) -> Result<Existence, Failure> {
        let RegionStack {
            name,
            command,
            called,
        } = self;
        match status {
            "REVIEW_IN_PROGRESS" => Ok(Existence::Create),
            "CREATE_COMPLETE"
            | "UPDATE_COMPLETE"
            | "UPDATE_ROLLBACK_COMPLETE"
            | "IMPORT_COMPLETE"
            | "IMPORT_ROLLBACK_COMPLETE" => Ok(Existence::Update),
            s if s.ends_with("_IN_PROGRESS") => Err(failure(format!(
                "agentspace: Stack '{name}' is {}; try again once that operation has finished.",
                printable(s)
            ))),
            "ROLLBACK_COMPLETE" => Err(failure(format!(
                "agentspace: Stack '{name}' is ROLLBACK_COMPLETE, which no update can start from. Look at its events, delete it with 'aws cloudformation delete-stack --region {region} --stack-name {name}', then run 'agentspace-operator {command} -Region {region}' again."
            ))),
            s => Err(failure(format!(
                "agentspace: {called} in {region} is {}; {command} changes nothing. Bring it to Terry.",
                printable(s)
            ))),
        }
    }
}

/// A status as it is shown in a message: each control character written `?`, so the message
/// stays one line.
fn printable(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// Step 4's call: `cloudformation deploy` of the carried template, written into the command's
/// folder just before it, with every slot named, `ZoneK=<zone>` for a slot that holds one and
/// `ZoneK=` (empty) for one that does not, one argument each, `Zone1` to `Zone6` ([`place`]). A
/// slot left out would keep its earlier value on an update, since `cloudformation deploy` passes
/// each parameter not overridden as `UsePreviousValue`. Its output is passed through, and its
/// error text scanned for the sign-in test.
fn deploy(
    parts: &Parts,
    region: &str,
    slots: &Slots,
    folder: &CommandFolder,
) -> Result<(), Failure> {
    let template = folder.write(TEMPLATE_FILE, TEMPLATE)?;
    let template = template.to_string_lossy().into_owned();
    let tag = format!("project={STACK}");
    let overrides: Vec<String> = slots
        .iter()
        .enumerate()
        .map(|(i, zone)| format!("Zone{}={zone}", i + 1))
        .collect();
    let mut args: Vec<&str> = vec![
        "--stack-name",
        STACK,
        "--template-file",
        &template,
        "--no-fail-on-empty-changeset",
        "--tags",
        &tag,
        "--parameter-overrides",
    ];
    args.extend(overrides.iter().map(String::as_str));
    parts
        .aws
        .call(&Call {
            region,
            service: "cloudformation",
            operation: "deploy",
            args: &args,
            output: Output::PassThrough,
        })
        .map(|_| ())
        .map_err(|e| NETWORK.deploy_failure(region, e))
}

/// Step 5's call: `cloudformation describe-stacks` of the network stack, read for `VpcId` and, for
/// each slot `N` that holds a zone, the outputs `ZoneN` (that zone) and `SubnetN`. Any of them
/// missing or not of its form fails, counting them, and quoting none.
fn read_outputs(parts: &Parts, region: &str, slots: &Slots) -> Result<Network, Failure> {
    let answer = NETWORK.describe(parts, region).map_err(Failure::from)?;
    let outputs: Vec<(&str, &str)> = answer
        .get("Stacks")
        .and_then(|s| s.get(0))
        .and_then(|s| s.get("Outputs"))
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|o| {
                    Some((
                        o.get("OutputKey")?.as_str()?,
                        o.get("OutputValue")?.as_str()?,
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    let output = |key: &str| {
        outputs
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, value)| *value)
    };

    let held = slots.iter().filter(|s| !s.is_empty()).count();
    let expected = 1 + 2 * held;
    let mut wrong = 0usize;
    let vpc = output("VpcId").filter(|v| agentspace_state::is_vpc_id(v));
    if vpc.is_none() {
        wrong += 1;
    }
    let mut subnets = Vec::with_capacity(held);
    for (i, zone) in slots.iter().enumerate() {
        if zone.is_empty() {
            continue;
        }
        let n = i + 1;
        if output(&format!("Zone{n}")) != Some(zone.as_str()) {
            wrong += 1;
        }
        match output(&format!("Subnet{n}")).filter(|s| agentspace_state::is_subnet_id(s)) {
            Some(subnet) => subnets.push(Subnet {
                zone: zone.clone(),
                subnet: subnet.to_string(),
            }),
            None => wrong += 1,
        }
    }
    match vpc {
        Some(vpc) if wrong == 0 => Ok(Network {
            region: region.to_string(),
            vpc: vpc.to_string(),
            subnets,
        }),
        _ => Err(failure(format!(
            "agentspace: Unexpected answer from cloudformation describe-stacks: {wrong} of the {expected} outputs of {STACK} are missing or not of their form."
        ))),
    }
}

/// The command's own folder, `%USERPROFILE%\.agentspace\operator\<hex>\` (operator.md, The
/// operator's folder, one per command), the operator's own equivalent of agentspace-sync's, whose
/// type that crate keeps to itself. It is made, after the sweep, on the first [`CommandFolder::write`],
/// and removed with everything in it by [`CommandFolder::remove`].
pub(crate) struct CommandFolder {
    operator: PathBuf,
    made: std::cell::RefCell<Option<PathBuf>>,
}

impl CommandFolder {
    /// The folder of a command run with `home` as `USERPROFILE`; nothing is made yet.
    pub(crate) fn new(home: &Path) -> CommandFolder {
        CommandFolder {
            operator: home.join(".agentspace").join("operator"),
            made: std::cell::RefCell::new(None),
        }
    }

    /// Writes `bytes` to `<folder>\<name>`, making the folder first when it is not made yet, and
    /// returns the file's path. A folder or a file that cannot be made fails with
    /// `agentspace: Cannot write <path>: <code>.`, the first one whose creation or write failed.
    pub(crate) fn write(&self, name: &str, bytes: &[u8]) -> Result<PathBuf, Failure> {
        let folder = self.path()?;
        let path = folder.join(name);
        std::fs::write(&path, bytes).map_err(|e| cannot_write_for(&path, &e))?;
        Ok(path)
    }

    fn path(&self) -> Result<PathBuf, Failure> {
        if let Some(path) = self.made.borrow().as_ref() {
            return Ok(path.clone());
        }
        std::fs::create_dir_all(&self.operator)
            .map_err(|e| cannot_write_for(&self.operator, &e))?;
        sweep(&self.operator, SystemTime::now());
        let path = make_new(&self.operator)?;
        *self.made.borrow_mut() = Some(path.clone());
        Ok(path)
    }

    /// Removes the folder with all in it. A folder that cannot be removed is left, and changes
    /// neither the command's messages nor its exit code; a later sweep removes it.
    pub(crate) fn remove(&self) {
        if let Some(path) = self.made.borrow_mut().take() {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

/// `agentspace: Cannot write <path>: Windows error 5.` (operator.md, What the prototype took from its
/// checkout), and the path alone where the system gave no number.
fn cannot_write_for(path: &Path, e: &io::Error) -> Failure {
    let step = format!("agentspace: Cannot write {}", path.display());
    let code = agentspace_state::system_code(e);
    failure(format!(
        "{}.",
        agentspace_state::with_system_code(&step, code)
    ))
}

/// Whether `name` is 32 lowercase hexadecimal digits.
fn is_command_folder_name(name: &str) -> bool {
    name.len() == 32
        && name
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// 32 random lowercase hexadecimal digits, from the standard library's randomly keyed hasher with
/// the time and the process mixed in.
fn random_name() -> String {
    use std::hash::{BuildHasher, Hasher};
    let state = std::collections::hash_map::RandomState::new();
    let mut out = String::with_capacity(32);
    for round in 0..2u64 {
        let mut hasher = state.build_hasher();
        hasher.write_u64(round);
        hasher.write_u32(std::process::id());
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        hasher.write_u128(nanos);
        out.push_str(&format!("{:016x}", hasher.finish()));
    }
    out
}

/// Creates a new folder under `operator`, drawing another name when the one drawn exists.
fn make_new(operator: &Path) -> Result<PathBuf, Failure> {
    let mut again = 15;
    loop {
        let path = operator.join(random_name());
        match std::fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && again > 0 => again -= 1,
            Err(e) => return Err(cannot_write_for(&path, &e)),
        }
    }
}

/// Removes every command folder under `operator` created more than 24 hours before `now`. A folder
/// it cannot remove, and anything of another name, is left.
fn sweep(operator: &Path, now: SystemTime) {
    let Ok(entries) = std::fs::read_dir(operator) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if !is_command_folder_name(&name) {
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(entry.path()) else {
            continue;
        };
        if !meta.is_dir() {
            continue;
        }
        let Ok(created) = meta.created() else {
            continue;
        };
        if now.duration_since(created).is_ok_and(|age| age > SWEEP_AGE) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
