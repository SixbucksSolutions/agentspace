//! A host's extra disks (docs/operator.md, disk; D206 E2 to E5, D209 X7 to X12, D217 K3, D219, D230 X2):
//! what makes one disk or raises it, for `disk -Add` and a lease's setup, and what `disk`'s other forms
//! share with it.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **A volume's tags are the one record of it** (D259 H9). AWS filters by project and platform.
//!   The hostname tag, absent for the original host of each platform, selects that host's disks
//!   before any name or letter is read.
//! - **A member an answer lacks, a disk's speed apart, and a volume ID that is not `vol-<hex>`, fail the
//!   command before either is used** in a call or in the script a host runs.
//! - **The caller MUST hold the host's `provision.lock`** from before the first read to the end of any
//!   change, so that nothing here runs beside a provisioning run, a deploy, a retire or a `disk`.
//! - **Every step finds its work done or does it**, so a call of [`HostDisks::make_or_raise`] that
//!   stopped is finished by the same call.
//! - **A disk MUST NOT be shrunk, slowed or formatted anew.** It is asked for by its size alone: one is
//!   made at AWS's lowest speed, and one that is there keeps the speed it has, so a change MUST name no
//!   speed. AWS takes four changes of a disk in 24 hours, each only once the one before is completed.
//! - **A rename marks the volume before the host does its part**, so that a rename that stopped is seen
//!   by whoever asks for the new name, and is finished before the disk is raised.
//! - **The host's own part is a [`HostPlatform`] row**, `disk_script`, sent over the host's own alias.
//! - **Nothing here prints a failure**: each is returned, with the cause a lease has a line for.

use std::time::Duration;

use agentspace_box::Clock;
use agentspace_hosts::HostKey;
use agentspace_operator_api::{
    Aws, AwsError, Call, CallerFailure, DiskStep, Failure, HostPlatform, Output, Remote, Say,
};
use agentspace_values::{
    DISK_NAME_ADVICE, check_disk_gib, default_host, disk_name, is_disk_name_form, is_host_name_form,
};
use serde_json::Value;

use crate::delivery::CONNECT_TIMEOUT;
use crate::steps::CLEAR_FORWARDS;

/// The pause between two reads of a wait.
pub const PAUSE: Duration = Duration::from_secs(5);
/// The longest a wait lasts, counted from its first read.
pub const DEADLINE: Duration = Duration::from_secs(5 * 60);

/// The platform whose disks have letters.
const WINDOWS_AMD64: &str = "windows/amd64";
/// The most disks a Linux host can have (D219 N3). A Windows host has four letters.
const MOST_DISKS: usize = 4;
/// The IOPS and the MiB/s a disk is made with, AWS's lowest for gp3 (D230 X2). Both are in the call that
/// makes it, so that a change of AWS's own defaults changes nothing here.
const NEW_IOPS: &str = "3000";
const NEW_MBPS: &str = "125";

/// The tags that are a disk's record (D206 E3, D219 N1): a letter's tag, or a name's.
const PROJECT_TAG: &str = "agentspace-project";
const PLATFORM_TAG: &str = "agentspace-platform";
const HOST_TAG: &str = "agentspace-host";
pub(crate) const INVALID_HOST_TAG: &str = "agentspace: Ignoring volumes with an invalid or repeated agentspace-host tag. They belong to no host.";
/// Only the lease that made a restored volume can resume creating it (D261 G9).
const RESTORE_TAG: &str = "agentspace-restore";
const LETTER_TAG: &str = "agentspace-letter";
const NAME_TAG: &str = "agentspace-name";
/// The mark of a rename that has started (D219 N5): the name the disk is to have. It never says what the
/// disk is called.
const NEW_NAME_TAG: &str = "agentspace-new-name";

const DESCRIBE_VOLUMES: &str = "ec2 describe-volumes";
const DESCRIBE_MODIFICATIONS: &str = "ec2 describe-volumes-modifications";
const DESCRIBE_INSTANCES: &str = "ec2 describe-instances";

/// How the deadline's sentence ends when the same command goes on from where it stopped.
pub const AGAIN: &str = "; running the same command again goes on from there";

/// What a refused raise says to do once AWS has finished its last change.
const ONCE_FINISHED: &str = "run the same command again once it has finished";

/// One of a host's disks, as `ec2 describe-volumes` gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    pub id: String,
    /// Its letter, `D` to `G`, or, on Linux, its name.
    pub name: String,
    /// On Linux, whether it has a letter's tag, which one with a name too was left by a rename that was
    /// cut off.
    pub has_letter_tag: bool,
    /// Both EC2 filter fields and the disk name were present and unambiguous.
    /// A kept volume needs positive proof even outside a snapshot restore.
    pub verified_tags: bool,
    /// On Linux, the name that a rename was giving it when it stopped, whether or not the host did it.
    pub new_name: Option<String>,
    pub gib: i64,
    /// Its speed, where AWS gave it, for a list alone: no change depends on it.
    pub iops: Option<i64>,
    pub mbps: Option<i64>,
    pub kind: String,
    pub state: String,
    /// Its one attachment, when it has one: a disk is never attached to two instances.
    pub attachment: Option<Attachment>,
    /// The zone, needed by an add alone, which fails without it.
    zone: Option<String>,
    /// AWS's immutable SnapshotId is present even after the original snapshot is gone.
    snapshot: Option<String>,
    /// The digest used for EC2's idempotency token. No lease ID goes into a tag.
    restore_token: Option<String>,
    /// Its place in the answer, for a message that names a member.
    index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub instance: String,
    pub state: String,
}

/// Where a disk is, as an add sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Available,
    AttachedHere,
    /// Attached, or being attached, to another instance.
    Elsewhere,
    /// The volume's own `error` state: it was never made.
    Failed,
    /// On its way to one of the others: creating, attaching here, or detaching.
    Moving,
}

impl Disk {
    pub fn place(&self, instance: &str) -> Place {
        match (self.state.as_str(), &self.attachment) {
            ("error", None) => Place::Failed,
            ("available", None) => Place::Available,
            (_, Some(a)) if a.leaving() => Place::Moving,
            (_, Some(a)) if a.instance != instance => Place::Elsewhere,
            (_, Some(a)) if a.state == "attached" => Place::AttachedHere,
            _ => Place::Moving,
        }
    }

    /// Whether it is attached to nothing and can be deleted. One in the `error` state never was
    /// attached, and never becomes `available`.
    pub fn detached(&self) -> bool {
        self.attachment.is_none() && matches!(self.state.as_str(), "available" | "error")
    }

    pub fn label(&self) -> String {
        label(&self.name)
    }
}

impl Attachment {
    /// `busy` is a detach that waits for the instance to let go.
    pub fn leaving(&self) -> bool {
        matches!(self.state.as_str(), "detaching" | "detached" | "busy")
    }
}

/// An instance, as one `ec2 describe-instances` gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instance {
    pub id: String,
    pub state: String,
    zone: Option<String>,
    /// The device names it has, or `None` when the answer had no `BlockDeviceMappings`.
    devices: Option<Vec<String>>,
}

/// A disk as it is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asked<'a> {
    /// Its letter, `D` to `G`, or, on Linux, its name.
    pub name: &'a str,
    pub gib: i32,
}

/// A validated request to make one new disk from a snapshot, or finish the
/// very same creation. If the volume already existed at the first read, losing
/// sight of it is a failure, never grounds to start over.
pub(crate) struct Restore {
    snapshot: String,
    kept: bool,
    token: String,
    existing: Option<String>,
}

impl Restore {
    /// The snapshot identifies the return across retries, even after a lost
    /// create response or a second lease. No lease identifier is needed.
    pub(crate) fn kept(snapshot: &str, existing: Option<&Disk>) -> Self {
        Self {
            token: crate::fingerprint::sha256_hex(format!("kept:{snapshot}").as_bytes()),
            snapshot: snapshot.into(),
            kept: true,
            existing: existing.map(|disk| disk.id.clone()),
        }
    }

    pub(crate) fn check(&self, disk: &Disk) -> Result<(), Failure> {
        if disk.snapshot.as_ref() != Some(&self.snapshot)
            || disk.restore_token.as_ref() != Some(&self.token)
            || self.existing.as_ref().is_some_and(|id| id != &disk.id)
            || disk.new_name.is_some()
        {
            return Err(refused(
                "agentspace: The host already has a different disk at the requested name."
                    .to_string(),
            ));
        }
        Ok(())
    }
}

/// Why a disk was not made or raised, or a change of one not made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskFailure {
    pub failure: Failure,
    pub cause: DiskCause,
}

/// Why the tags of a disk that the host has renamed were not finished: the cause's own line, and the one
/// after it, which says how to finish. As a [`DiskFailure`] it is one line, the second and then the cause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnfinishedRename {
    pub cause: Failure,
    pub finish: Failure,
}

impl From<UnfinishedRename> for DiskFailure {
    fn from(e: UnfinishedRename) -> DiskFailure {
        let cause = e.cause.message.trim_end();
        let cause = cause.strip_prefix("agentspace: ").unwrap_or(cause);
        Failure {
            message: format!("{} The cause: {cause}", e.finish.message),
            caller: e.finish.caller,
        }
        .into()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskCause {
    /// AWS has not finished its last change of the disk.
    StillChanging,
    /// The disk has had the changes that AWS allows in 24 hours.
    NoMoreChanges,
    Other,
}

impl From<Failure> for DiskFailure {
    fn from(failure: Failure) -> DiskFailure {
        DiskFailure {
            failure,
            cause: DiskCause::Other,
        }
    }
}

fn refused(message: String) -> Failure {
    Failure {
        message,
        caller: CallerFailure::Same,
    }
}

fn not_reached(message: String) -> Failure {
    Failure {
        message,
        caller: CallerFailure::CouldNotReach,
    }
}

fn unexpected(call: &str, path: &str) -> Failure {
    not_reached(format!(
        "agentspace: Unexpected answer from {call}: no {path}."
    ))
}

/// Whether a disk's `name` is a letter, as it is held: one of `D` to `G`, in upper case.
fn is_letter(name: &str) -> bool {
    matches!(name, "D" | "E" | "F" | "G")
}

/// The state of the last change of the volume `id` and the GiB it gives, by one
/// `ec2 describe-volumes-modifications`, or `None` when it never had one. GiB that the answer lacks are 0,
/// which are enough for nothing.
fn last_change_of(aws: &dyn Aws, region: &str, id: &str) -> Result<Option<(String, i64)>, Failure> {
    const LIST: &str = "VolumesModifications";
    let of_volume = format!("Name=volume-id,Values={id}");
    let answer = aws.call(&Call {
        region,
        service: "ec2",
        operation: "describe-volumes-modifications",
        args: &["--filters", &of_volume],
        output: Output::Json,
    })?;
    let changes = answer
        .get(LIST)
        .and_then(Value::as_array)
        .ok_or_else(|| unexpected(DESCRIBE_MODIFICATIONS, LIST))?;
    let Some(last) = changes.first() else {
        return Ok(None);
    };
    let state = last
        .get("ModificationState")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            let path = format!("{LIST}[0].ModificationState");
            unexpected(DESCRIBE_MODIFICATIONS, &path)
        })?;
    let gib = last.get("TargetSize").and_then(Value::as_i64).unwrap_or(0);
    Ok(Some((state.to_string(), gib)))
}

/// How a message shows a disk: `D:` for a letter, and a name as it is.
pub fn label(name: &str) -> String {
    if is_letter(name) {
        format!("{name}:")
    } else {
        name.to_string()
    }
}

/// `vol-<hex>`, the one form of a volume ID that goes into a call or a script.
fn is_volume_id(text: &str) -> bool {
    text.strip_prefix("vol-").is_some_and(|hex| {
        !hex.is_empty()
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// The start of every `disk` line a message gives for this host.
pub fn command_line(key: &HostKey) -> String {
    format!(
        "agentspace-operator disk -Host {} -Platform {}",
        key.operator_host(),
        key.platform
    )
}

/// The whole command that removes a disk, in quotes. On Linux it can have nobody look for work first.
pub fn remove_line(key: &HostKey, name: &str, discard_work: bool) -> String {
    let discard = if discard_work && key.platform != WINDOWS_AMD64 {
        " -DiscardWork"
    } else {
        ""
    };
    format!(
        "'{} -Remove {name} -Confirm {}:{name}{discard}'",
        command_line(key),
        key.host_name()
    )
}

/// A tag with no text has an empty value, distinct from a missing tag.
fn tag_values<'a>(volume: &'a Value, key: &'a str) -> impl Iterator<Item = &'a str> {
    volume
        .get("Tags")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(move |tag| tag.get("Key").and_then(Value::as_str) == Some(key))
        .map(|tag| tag.get("Value").and_then(Value::as_str).unwrap_or_default())
}

fn tag<'a>(volume: &'a Value, key: &'a str) -> Option<&'a str> {
    tag_values(volume, key).next()
}

/// Only an absent tag identifies the original host (D259 H5, H9). A malformed or ambiguous
/// tag identifies nobody. A wait can see the same bad tag on every poll.
fn belongs_to(
    volume: &Value,
    key: &HostKey,
    say: &dyn Say,
    warned: &std::cell::Cell<bool>,
) -> bool {
    let mut tags = tag_values(volume, HOST_TAG);
    let host = tags.next();
    if tags.next().is_some()
        || host.is_some_and(|name| !is_host_name_form(name) || name == default_host(&key.platform))
    {
        if !warned.replace(true) {
            say.warning(INVALID_HOST_TAG);
        }
        return false;
    }
    host == key.record_host()
}

/// A volume's name or letter, by its tags, or the tag that is missing or not in its form. On Linux a
/// name wins over a letter, since a rename makes the one tag before it removes the other.
fn name_of(platform: &str, volume: &Value) -> Result<String, &'static str> {
    let name = tag(volume, NAME_TAG).filter(|_| platform != WINDOWS_AMD64);
    match (name, tag(volume, LETTER_TAG)) {
        (Some(name), _) if is_disk_name_form(name) => Ok(name.to_string()),
        (None, Some(letter)) if is_letter(letter) => Ok(letter.to_string()),
        (None, Some(_)) => Err(LETTER_TAG),
        (None, None) if platform == WINDOWS_AMD64 => Err(LETTER_TAG),
        _ => Err(NAME_TAG),
    }
}

/// The host's disks, the letters first and then the names, each in order: one `ec2 describe-volumes`
/// by project and platform in the host's region. One that is being deleted is not there.
pub fn read(
    aws: &dyn Aws,
    region: &str,
    key: &HostKey,
    say: &dyn Say,
) -> Result<Vec<Disk>, Failure> {
    read_disks(aws, region, key, say, &std::cell::Cell::new(false))
}

fn read_disks(
    aws: &dyn Aws,
    region: &str,
    key: &HostKey,
    say: &dyn Say,
    warned: &std::cell::Cell<bool>,
) -> Result<Vec<Disk>, Failure> {
    let of_project = format!("Name=tag:{PROJECT_TAG},Values={}", key.project);
    let of_platform = format!("Name=tag:{PLATFORM_TAG},Values={}", key.platform);
    let answer = aws.call(&Call {
        region,
        service: "ec2",
        operation: "describe-volumes",
        args: &["--filters", &of_project, &of_platform],
        output: Output::Json,
    })?;
    if !answer["NextToken"].is_null() {
        return Err(unexpected(DESCRIBE_VOLUMES, "NextToken"));
    }
    let volumes = answer
        .get("Volumes")
        .and_then(Value::as_array)
        .ok_or_else(|| unexpected(DESCRIBE_VOLUMES, "Volumes"))?;
    let mut disks = Vec::new();
    for (index, volume) in volumes.iter().enumerate() {
        if !belongs_to(volume, key, say, warned) {
            continue;
        }
        let missing =
            |member: &str| unexpected(DESCRIBE_VOLUMES, &format!("Volumes[{index}].{member}"));
        let text = |member: &str| volume.get(member).and_then(Value::as_str);
        let number = |member: &str| volume.get(member).and_then(Value::as_i64);
        let state = text("State").ok_or_else(|| missing("State"))?;
        if matches!(state, "deleting" | "deleted") {
            continue;
        }
        // A detached boot disk can look available. Its tags rule out
        // treating it as data, even with all the data tags (D268 J14).
        if tag(volume, "agentspace-boot").is_some()
            || tag(volume, "agentspace-boot-machine").is_some()
            || tag(volume, "agentspace-boot-launch").is_some()
        {
            return Err(missing("unambiguous data disk tags"));
        }
        let id = text("VolumeId")
            .filter(|id| is_volume_id(id))
            .ok_or_else(|| missing("VolumeId"))?;
        let gib = number("Size").ok_or_else(|| missing("Size"))?;
        let name = name_of(&key.platform, volume).map_err(|tag| missing(&format!("Tags {tag}")))?;
        let attachment = match volume.pointer("/Attachments/0") {
            None => None,
            Some(element) => {
                let member = |name: &str| {
                    element
                        .get(name)
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .ok_or_else(|| missing(&format!("Attachments[0].{name}")))
                };
                Some(Attachment {
                    instance: member("InstanceId")?,
                    state: member("State")?,
                })
            }
        };
        let linux = key.platform != WINDOWS_AMD64;
        let snapshot = match volume.get("SnapshotId") {
            None => None,
            Some(Value::String(s)) if s.is_empty() => None,
            Some(Value::String(s)) if agentspace_values::is_copy_id(s) => Some(s.clone()),
            _ => return Err(missing("SnapshotId")),
        };
        let restore_token = tag(volume, RESTORE_TAG).map(str::to_owned);
        if restore_token.is_some() && snapshot.is_none() {
            return Err(missing("SnapshotId"));
        }
        // Recheck the filter fields too before treating anything as a copy.
        if snapshot.is_some()
            && (!tag_values(volume, PROJECT_TAG).eq([key.project.as_str()])
                || !tag_values(volume, PLATFORM_TAG).eq([key.platform.as_str()])
                || tag_values(volume, RESTORE_TAG).count() > 1
                || tag_values(volume, if linux { NAME_TAG } else { LETTER_TAG }).count() != 1
                || volume.pointer("/Attachments/1").is_some())
        {
            return Err(missing("unambiguous data disk tags and attachment"));
        }
        let verified_tags = tag_values(volume, PROJECT_TAG).eq([key.project.as_str()])
            && tag_values(volume, PLATFORM_TAG).eq([key.platform.as_str()])
            && tag_values(volume, if linux { NAME_TAG } else { LETTER_TAG }).eq([name.as_str()])
            && tag(volume, if linux { LETTER_TAG } else { NAME_TAG }).is_none()
            && tag(volume, NEW_NAME_TAG).is_none()
            && tag_values(volume, RESTORE_TAG).count() <= 1
            && volume.pointer("/Attachments/1").is_none();
        disks.push(Disk {
            verified_tags,
            id: id.to_string(),
            name,
            has_letter_tag: linux && tag(volume, LETTER_TAG).is_some(),
            new_name: tag(volume, NEW_NAME_TAG)
                .filter(|name| linux && is_disk_name_form(name))
                .map(str::to_string),
            gib,
            iops: number("Iops"),
            mbps: number("Throughput"),
            kind: text("VolumeType").unwrap_or("gp3").to_string(),
            state: state.to_string(),
            attachment,
            zone: text("AvailabilityZone").map(str::to_string),
            snapshot,
            restore_token,
            index,
        });
    }
    disks.sort_by(|a, b| (!is_letter(&a.name), &a.name).cmp(&(!is_letter(&b.name), &b.name)));
    Ok(disks)
}

/// The device name a disk is attached as. The host finds a disk by its serial alone, so it means
/// nothing more: a letter's own on Windows, and on Linux the first of `/dev/sdf` to `/dev/sdp` whose
/// last letter no device name of the instance's has (D219 N3).
fn device(host: &HostKey, name: &str, instance: &Instance) -> Result<String, Failure> {
    if host.platform == WINDOWS_AMD64 {
        let end = match name {
            "D" => 'f',
            "E" => 'g',
            "F" => 'h',
            _ => 'i',
        };
        return Ok(format!("xvd{end}"));
    }
    let taken = instance.devices.as_ref().ok_or_else(|| {
        unexpected(
            DESCRIBE_INSTANCES,
            "Reservations[0].Instances[0].BlockDeviceMappings",
        )
    })?;
    // `/dev/sdf`, `sdf` and `xvdf` are one device, and `/dev/sda1` is of `a`.
    let last = |device: &String| {
        device
            .trim_end_matches(|c: char| c.is_ascii_digit())
            .chars()
            .next_back()
    };
    ('f'..='p')
        .find(|letter| !taken.iter().any(|device| last(device) == Some(*letter)))
        .map(|letter| format!("/dev/sd{letter}"))
        .ok_or_else(|| {
            refused(format!(
                "agentspace: Host '{}' has no device name left for disk {}, so nothing was changed.",
                host.host_name(),
                label(name)
            ))
        })
}

/// A host's disks and what they are reached through. **Whoever makes a change through it MUST hold the
/// host's `provision.lock`.**
pub struct HostDisks<'a> {
    /// The end settled by this run. A retry can recognize the next hold's
    /// volumes even when EC2 time is behind the lease clock (D266 P5).
    pub after_end: Option<i64>,
    pub aws: &'a dyn Aws,
    /// The host's region.
    pub region: &'a str,
    pub say: &'a dyn Say,
    /// One warning about invalid host tags across all reads of this command or run.
    pub warned: &'a std::cell::Cell<bool>,
    pub clock: &'a dyn Clock,
    pub remote: &'a dyn Remote,
    /// The host's platform's rows.
    pub seam: &'a dyn HostPlatform,
    pub key: &'a HostKey,
    /// The host's operator alias, which [`HostDisks::sign`] makes good.
    pub alias: &'a str,
    /// Writes the alias, and the key and a fresh certificate for it.
    pub sign: &'a dyn Fn() -> Result<(), Failure>,
}

impl HostDisks<'_> {
    fn host(&self) -> String {
        self.key.host_name()
    }

    /// The host's disks ([`read`]).
    pub fn read(&self) -> Result<Vec<Disk>, Failure> {
        read_disks(self.aws, self.region, self.key, self.say, self.warned)
    }

    /// The host's one disk of `name`, or `None`. Two are refused, naming both.
    pub fn find(&self, name: &str) -> Result<Option<Disk>, Failure> {
        self.one_of(self.read()?, name)
    }

    /// The one disk of `name` in a read, as [`HostDisks::find`] gives it.
    pub fn one_of(&self, disks: Vec<Disk>, name: &str) -> Result<Option<Disk>, Failure> {
        let mut of_name: Vec<Disk> = disks.into_iter().filter(|d| d.name == name).collect();
        if of_name.len() > 1 {
            let ids: Vec<&str> = of_name.iter().map(|disk| disk.id.as_str()).collect();
            return Err(refused(format!(
                "agentspace: Host '{}' has more than one disk {} ({}), so no disk was changed; delete the one that is not wanted by hand first.",
                self.host(),
                label(name),
                ids.join(" and ")
            )));
        }
        Ok(of_name.pop())
    }

    /// The one disk in a read that is marked for `name`, which a rename that stopped was giving it, or
    /// `None`. Two are refused, naming both.
    fn marked_for(&self, disks: &[Disk], name: &str) -> Result<Option<Disk>, Failure> {
        let mut marked = disks
            .iter()
            .filter(|disk| disk.new_name.as_deref() == Some(name));
        match (marked.next(), marked.next()) {
            (Some(one), Some(other)) => Err(refused(format!(
                "agentspace: Disks {} and {} of '{}' are both being renamed to {name}, so no disk was changed; take the tag {NEW_NAME_TAG} off the one that is not to have the name by hand first.",
                one.label(),
                other.label(),
                self.host()
            ))),
            (one, _) => Ok(one.cloned()),
        }
    }

    /// The command that gives a disk its new name, or finishes doing so.
    pub fn rename_line(&self, name: &str, to: &str) -> String {
        format!("{} -Rename {name} -Name {to}", command_line(self.key))
    }

    /// Marks the disk for the name it is to have, which MUST come before the host renames it: a disk that
    /// is asked for by that name is then found, wherever the rename stopped (D219 N5). One that has the
    /// mark is not marked again.
    pub fn mark(&self, disk: &Disk, to: &str) -> Result<(), Failure> {
        if disk.new_name.as_deref() == Some(to) {
            return Ok(());
        }
        let mark = format!("Key={NEW_NAME_TAG},Value={to}");
        Ok(self.change("create-tags", &["--resources", &disk.id, "--tags", &mark])?)
    }

    /// Has AWS call the disk what the host does, and takes the letter's tag and the mark away. **It MUST
    /// NOT be called before the host has renamed the disk**: a volume's `agentspace-name` says that it has.
    pub fn name_as_the_host_does(&self, disk: &Disk, to: &str) -> Result<(), UnfinishedRename> {
        let name = format!("Key=Name,Value={}-{to}", self.host());
        let own = format!("Key={NAME_TAG},Value={to}");
        self.change(
            "create-tags",
            &["--resources", &disk.id, "--tags", &name, &own],
        )
        .map_err(|cause| UnfinishedRename {
            cause: cause.into(),
            finish: not_reached(format!(
                "agentspace: The host has disk {} at /data/{to} now, but AWS still calls it {}. Run '{}' to finish.",
                disk.label(),
                disk.label(),
                self.rename_line(&disk.name, to)
            )),
        })?;
        self.drop_old_tags(disk, &disk.name, to)
    }

    /// The last step of a rename from `old`: takes the letter's tag, where there is one, and the mark away.
    pub fn drop_old_tags(&self, disk: &Disk, old: &str, to: &str) -> Result<(), UnfinishedRename> {
        let (letter, mark) = (format!("Key={LETTER_TAG}"), format!("Key={NEW_NAME_TAG}"));
        let mut args = vec!["--resources", &disk.id, "--tags"];
        if disk.has_letter_tag {
            args.push(&letter);
        }
        args.push(&mark);
        self.change("delete-tags", &args)
            .map_err(|cause| UnfinishedRename {
                cause: cause.into(),
                finish: not_reached(format!(
                    "agentspace: Disk {} of '{}' is {to} now, but the rename's old tags are still on it in AWS. Run '{}' to finish.",
                    label(old),
                    self.host(),
                    self.rename_line(old, to)
                )),
            })
    }

    /// Reads the disk of `name` every 5 seconds, the first time at once, until `done` says so, for at
    /// most 5 minutes. A disk no read shows is one that does not show yet. `what` is in the deadline's
    /// sentence, what the disk was waited for to be, and `then` ends it: [`AGAIN`], or nothing when the
    /// caller says itself how to go on.
    pub fn wait(
        &self,
        name: &str,
        (what, then): (&str, &str),
        done: impl Fn(&Disk) -> Result<bool, Failure>,
    ) -> Result<Disk, Failure> {
        let start = self.clock.now();
        loop {
            if let Some(disk) = self.find(name)?
                && done(&disk)?
            {
                return Ok(disk);
            }
            let waited = self.clock.now().saturating_sub(start);
            if waited >= DEADLINE {
                return Err(not_reached(format!(
                    "agentspace: Waited 5 minutes for disk {} of '{}' to be {what}, and it is not{then}.",
                    label(name),
                    self.host()
                )));
            }
            self.clock.sleep(PAUSE.min(DEADLINE - waited));
        }
    }

    /// One EC2 call that changes something, whose answer is read no further than its exit code.
    pub fn change(&self, operation: &str, args: &[&str]) -> Result<(), AwsError> {
        self.aws
            .call(&Call {
                region: self.region,
                service: "ec2",
                operation,
                args,
                output: Output::Checked,
            })
            .map(|_| ())
    }

    /// Changes the volume, with a cause and words of its own for each of AWS's two refusals. `then` says
    /// what to do once AWS has finished its last change.
    pub fn modify(&self, disk: &Disk, to: &[&str], then: &str) -> Result<(), DiskFailure> {
        let args = [&["--volume-id", disk.id.as_str()], to].concat();
        self.change("modify-volume", &args).map_err(|e| match &e {
            AwsError::Failed(text) if text.contains("(IncorrectModificationState)") => {
                self.still_changing(disk, then)
            }
            // AWS's own text says when the next change may be made.
            AwsError::Failed(text) if text.contains("(VolumeModificationRateExceeded)") => {
                DiskFailure {
                    failure: refused(format!(
                        "agentspace: AWS allows four changes of a disk in 24 hours, and disk {} of '{}' has had them, so nothing was changed; run the same command again later. AWS said: {}",
                        disk.label(),
                        self.host(),
                        text.trim()
                    )),
                    cause: DiskCause::NoMoreChanges,
                }
            }
            _ => Failure::from(e).into(),
        })
    }

    fn still_changing(&self, disk: &Disk, then: &str) -> DiskFailure {
        DiskFailure {
            failure: refused(format!(
                "agentspace: AWS is still making its last change of disk {} of '{}', which can take hours, so nothing was changed; {then}.",
                disk.label(),
                self.host()
            )),
            cause: DiskCause::StillChanging,
        }
    }

    /// An instance, by one `ec2 describe-instances`.
    pub fn instance(&self, id: &str) -> Result<Instance, Failure> {
        let answer = self.aws.call(&Call {
            region: self.region,
            service: "ec2",
            operation: "describe-instances",
            args: &["--instance-ids", id],
            output: Output::Json,
        })?;
        let element = answer.pointer("/Reservations/0/Instances/0");
        let text = |pointer: &str| {
            element
                .and_then(|e| e.pointer(pointer))
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        let state = text("/State/Name").ok_or_else(|| {
            unexpected(
                DESCRIBE_INSTANCES,
                "Reservations[0].Instances[0].State.Name",
            )
        })?;
        let devices = element
            .and_then(|e| e.get("BlockDeviceMappings"))
            .and_then(Value::as_array)
            .map(|mappings| {
                mappings
                    .iter()
                    .filter_map(|m| m.get("DeviceName").and_then(Value::as_str))
                    .map(str::to_string)
                    .collect()
            });
        Ok(Instance {
            id: id.to_string(),
            state,
            zone: text("/Placement/AvailabilityZone"),
            devices,
        })
    }

    /// Signs for the host and runs its own part over its alias: the script's exit code. `progress` is
    /// said between the two.
    pub fn on_the_host(&self, step: DiskStep<'_>, progress: Option<&str>) -> Result<i32, Failure> {
        (self.sign)()?;
        if let Some(line) = progress {
            self.say.progress(line, None);
        }
        // Such a release goes on when the host does not answer, so its ssh MUST end by itself on one whose sshd
        // takes the connection and then says nothing.
        let bounded = matches!(
            step,
            DiskStep::Release {
                discard_work: true,
                ..
            }
        );
        let command = self.seam.remote_command(&self.seam.disk_script(step)?)?;
        let mut options = vec!["-o", CLEAR_FORWARDS];
        if bounded {
            options.extend(["-o", CONNECT_TIMEOUT]);
        }
        options.push(self.alias);
        self.remote.ssh(&options, Some(&command))
    }

    /// Sets the disk up on the host, with the size its volume has: the exit code of the host's script.
    pub fn set_up(&self, disk: &Disk, gib: i64) -> Result<i32, Failure> {
        // The volume's origin, not the current lease's request, controls whether
        // formatting is possible. This includes a later plain add, grow or rename.
        let volume = &disk.id;
        let name = &disk.name;
        let step = if disk.snapshot.is_some() {
            DiskStep::Restore { volume, name, gib }
        } else {
            DiskStep::SetUp { volume, name, gib }
        };
        self.on_the_host(
            step,
            Some(&format!("Setting disk {} up on the host...", disk.label())),
        )
    }

    /// Validate the entire request before any disk of the lease is made. An interrupted
    /// creation already has a volume whose origin and request token prove which one it is.
    pub(crate) fn restore(
        &self,
        there: &[Disk],
        lease: &str,
        disk: &agentspace_state::Disk,
        snapshot: &str,
    ) -> Result<Restore, Failure> {
        let name = &disk.name;
        let mut request = Restore {
            token: crate::fingerprint::sha256_hex(format!("{lease}:{name}:{snapshot}").as_bytes()),
            snapshot: snapshot.to_owned(),
            kept: false,
            existing: None,
        };
        if self.marked_for(there, name)?.is_some() {
            return Err(refused(
                "agentspace: A disk is being renamed to the requested name.".to_string(),
            ));
        }
        if let Some(found) = self.one_of(there.to_vec(), name)? {
            request.check(&found)?;
            request.existing = Some(found.id);
        } else {
            let gib = agentspace_copies::restore_size(
                self.aws,
                self.region,
                &self.key.project,
                &self.key.platform,
                snapshot,
            )?;
            if disk.gib < gib {
                return Err(refused(
                    "agentspace: A new disk cannot be smaller than its copy.".to_string(),
                ));
            }
        }
        Ok(request)
    }

    /// Makes the disk on `instance`, which the caller has seen running, or raises the one that is there
    /// to at least what is asked, and has the host set it up (operator.md, disk, `-Add`). A call that
    /// stopped anywhere is finished by the same call.
    ///
    /// **The caller MUST hold the host's `provision.lock`**, from before it read the instance. It prints
    /// no failure: the caller does, and decides what a [`DiskCause`] means to it. One read of the
    /// instance does for several disks, one after the other, since the device each takes is noted in it.
    ///
    /// Each of its two waits on AWS ends after 5 minutes. **The host's step has no limit here**: the
    /// program there waits up to 4 minutes, and gives each of the three programs that work on a whole
    /// file system an hour. A raise that AWS refuses ends it before the disk is attached and set up.
    ///
    /// **A Linux disk that is marked for the name asked, when no disk has it, is the one that was asked
    /// for** (D219 N5), so a rename that stopped never costs a second volume. Its rename is finished first.
    pub fn make_or_raise(
        &self,
        instance: &mut Instance,
        asked: &Asked<'_>,
    ) -> Result<(), DiskFailure> {
        self.make_lease_disk(instance, asked, None)
    }

    /// An add of a kept disk can use only the volume it already saw.
    pub fn make_or_raise_existing(
        &self,
        instance: &mut Instance,
        asked: &Asked<'_>,
        original: &str,
    ) -> Result<(), DiskFailure> {
        self.make_disk(instance, asked, None, Some(original))
    }

    pub(crate) fn make_lease_disk(
        &self,
        instance: &mut Instance,
        asked: &Asked<'_>,
        restore: Option<&Restore>,
    ) -> Result<(), DiskFailure> {
        self.make_disk(instance, asked, restore, None)
    }

    /// A save in progress still has its original volume. A later read
    /// losing sight of that volume MUST NOT turn into a blank creation.
    pub(crate) fn make_disk(
        &self,
        instance: &mut Instance,
        asked: &Asked<'_>,
        restore: Option<&Restore>,
        original: Option<&str>,
    ) -> Result<(), DiskFailure> {
        let (host, name, label) = (self.host(), asked.name, label(asked.name));
        check_disk_gib(&self.key.platform, asked.gib)
            .map_err(|limit| refused(format!("agentspace: {limit}.")))?;
        let asked = i64::from(asked.gib);
        let zone = &instance.zone.clone().ok_or_else(|| {
            unexpected(
                DESCRIBE_INSTANCES,
                "Reservations[0].Instances[0].Placement.AvailabilityZone",
            )
        })?;
        let disks = self.read()?;
        let count = disks.len();
        let marked = self.marked_for(&disks, name);
        if (restore.is_some() || original.is_some()) && !matches!(&marked, Ok(None)) {
            return Err(refused(
                "agentspace: Another disk is being renamed to the requested name.".to_string(),
            )
            .into());
        }
        let found = self.one_of(disks, name)?;
        if let Some(id) = original
            && !found
                .as_ref()
                .is_some_and(|d| d.id == id && d.verified_tags && d.new_name.is_none())
        {
            return Err(
                not_reached("agentspace: The original disk is no longer visible.".into()).into(),
            );
        }
        if let Some(request) = restore {
            if let Some(disk) = &found {
                request.check(disk)?;
            } else if request.existing.is_some() {
                return Err(not_reached(
                    "agentspace: The restored disk is no longer visible.".to_string(),
                )
                .into());
            }
        }
        let marked = if found.is_none() { marked? } else { None };

        if !is_letter(name) && self.on_the_host(DiskStep::Check { name }, None)? != 0 {
            return Err(not_reached(format!(
                "agentspace: The host cannot take disk {label} yet, so nothing was changed. The line above says why."
            ))
            .into());
        }

        let found = match marked {
            Some(disk) => Some(self.finish_rename(disk, name, zone, instance)?),
            None => found,
        };
        let (disk, gib) = if let Some(disk) = found {
            let disk = self.settle(disk, zone, instance)?;
            let gib = self.raise(&disk, asked)?;
            (disk, gib)
        } else {
            self.may_be_made(name, count)?;
            device(self.key, name, instance)?;
            let created = self.create(name, zone, asked, restore)?;
            let disk = self.wait_to_settle(name, &instance.id)?;
            if let Some(request) = restore {
                request.check(&disk)?;
                if created.as_ref() != Some(&disk.id)
                    || disk.gib < asked
                    || disk.zone.as_ref() != Some(zone)
                {
                    return Err(not_reached(
                        "agentspace: AWS did not confirm the restored disk.".to_string(),
                    )
                    .into());
                }
            }
            (disk, asked)
        };
        let disk = self.attach(disk, instance)?;

        if let Some(request) = restore {
            request.check(&disk)?;
        }
        let status = if let Some(id) = original {
            if disk.id != id || !disk.verified_tags || disk.new_name.is_some() {
                return Err(not_reached(
                    "agentspace: The original disk changed during its return.".into(),
                )
                .into());
            }
            // Even an original with no SnapshotId has data to protect.
            self.on_the_host(
                DiskStep::Restore {
                    volume: id,
                    name,
                    gib,
                },
                None,
            )?
        } else {
            self.set_up(&disk, gib)?
        };
        if status != 0 {
            return Err(not_reached(format!(
                "agentspace: The host did not set disk {label} up; the volume is made and attached, and running the same command again goes on from there. The line above says why."
            ))
            .into());
        }
        self.say
            .progress(&format!("Disk {label} is ready on '{host}'."), None);
        Ok(())
    }

    /// Finishes the rename that stopped of a disk that is marked for the name `to`, and gives the disk as
    /// it is then. **The host decides**: it sets the disk up by its new name when it has renamed it, and
    /// refuses when it has not, so nothing but an attach comes before that. Until AWS calls the disk by
    /// its new name, its waits and lines are by the old one.
    fn finish_rename(
        &self,
        disk: Disk,
        to: &str,
        zone: &str,
        instance: &mut Instance,
    ) -> Result<Disk, DiskFailure> {
        let (host, label) = (self.host(), disk.label());
        self.say.progress(
            &format!(
                "Disk {label} of '{host}' is being renamed to {to}, so it is the one that was asked for."
            ),
            None,
        );
        let disk = self.settle(disk, zone, instance)?;
        let disk = self.attach(disk, instance)?;
        let renamed = Disk {
            name: to.to_string(),
            has_letter_tag: false,
            new_name: None,
            ..disk.clone()
        };
        if self.set_up(&renamed, renamed.gib)? != 0 {
            return Err(not_reached(format!(
                "agentspace: The host did not take disk {label} of '{host}' as {to}, so its rename is not finished and its size was not changed. The line above says why. Run '{}' first.",
                self.rename_line(&disk.name, to)
            ))
            .into());
        }
        self.name_as_the_host_does(&disk, to)?;
        Ok(renamed)
    }

    /// Where the disk is. Refuses what no wait can mend: a volume that was never made, and one another
    /// instance has.
    fn place(&self, disk: &Disk, instance: &str) -> Result<Place, Failure> {
        let (host, label) = (self.host(), disk.label());
        match disk.place(instance) {
            Place::Failed => Err(refused(format!(
                "agentspace: Disk {label} of '{host}' is in the state error, so it cannot be used; remove it with {}, then add it again.",
                remove_line(self.key, &disk.name, true)
            ))),
            Place::Elsewhere => Err(refused(format!(
                "agentspace: Disk {label} of '{host}' is attached to another instance, so it was not attached to this one."
            ))),
            place => Ok(place),
        }
    }

    /// The disk once it is attached to the instance or to nothing. Before any wait it refuses one that the
    /// instance cannot have.
    fn settle(&self, disk: Disk, zone: &str, instance: &Instance) -> Result<Disk, Failure> {
        let its_zone = disk.zone.as_deref().ok_or_else(|| {
            let path = format!("Volumes[{}].AvailabilityZone", disk.index);
            unexpected(DESCRIBE_VOLUMES, &path)
        })?;
        if its_zone != zone {
            return Err(refused(format!(
                "agentspace: Disk {} of '{}' is in {its_zone} and the host is in {zone}, so it cannot be attached to this host; nothing was changed.",
                disk.label(),
                self.host()
            )));
        }
        let now = self.place(&disk, &instance.id)?;
        if now != Place::AttachedHere {
            device(self.key, &disk.name, instance)?;
        }
        if now == Place::Moving {
            let settled = self.wait_to_settle(&disk.name, &instance.id)?;
            return Self::same_volume(&disk, settled);
        }
        Ok(disk)
    }

    /// A wait looks up a name again. A different volume, or a lost snapshot field,
    /// can never stand in for the one that was checked before the wait.
    fn same_volume(before: &Disk, after: Disk) -> Result<Disk, Failure> {
        if before.id != after.id
            || before.snapshot != after.snapshot
            || before.restore_token != after.restore_token
            || (before.verified_tags && !after.verified_tags)
        {
            return Err(not_reached(
                "agentspace: The disk changed while waiting for AWS.".to_string(),
            ));
        }
        Ok(after)
    }

    fn wait_to_settle(&self, name: &str, instance: &str) -> Result<Disk, Failure> {
        self.wait(name, ("available", AGAIN), |disk| {
            Ok(self.place(disk, instance)? != Place::Moving)
        })
    }

    /// Attaches a disk that is attached to nothing, notes its device in `instance`, and gives the disk
    /// once it is attached.
    fn attach(&self, disk: Disk, instance: &mut Instance) -> Result<Disk, Failure> {
        if disk.place(&instance.id) != Place::Available {
            return Ok(disk);
        }
        let device = device(self.key, &disk.name, instance)?;
        instance
            .devices
            .get_or_insert_default()
            .push(device.clone());
        self.say
            .progress(&format!("Attaching disk {}...", disk.label()), None);
        self.change(
            "attach-volume",
            &[
                "--volume-id",
                &disk.id,
                "--instance-id",
                &instance.id,
                "--device",
                &device,
            ],
        )?;
        let attached = self.wait(&disk.name, ("attached", AGAIN), |disk| {
            Ok(self.place(disk, &instance.id)? == Place::AttachedHere)
        })?;
        Self::same_volume(&disk, attached)
    }

    /// Refuses a disk that a Linux host may not be given: one with a letter (D219 N4), with a name that
    /// says nothing (N2), or past the four it can have (N3).
    fn may_be_made(&self, name: &str, count: usize) -> Result<(), Failure> {
        if self.key.platform == WINDOWS_AMD64 {
            return Ok(());
        }
        let host = self.host();
        if is_letter(name) {
            return Err(refused(format!(
                "agentspace: Host '{host}' has no disk {name}:, and a new disk of a Linux host MUST have a name, not a letter. {DISK_NAME_ADVICE}"
            )));
        }
        if let Err(why) = disk_name(name) {
            return Err(refused(format!(
                "agentspace: A new disk MUST NOT be called '{name}': it {why}. {DISK_NAME_ADVICE}"
            )));
        }
        if count >= MOST_DISKS {
            return Err(refused(format!(
                "agentspace: Host '{host}' already has four disks, the most a host can have, so no disk was made."
            )));
        }
        Ok(())
    }

    fn create(
        &self,
        name: &str,
        zone: &str,
        gib: i64,
        restore: Option<&Restore>,
    ) -> Result<Option<String>, Failure> {
        let host = self.host();
        self.say.progress(
            &format!("Making disk {} of {gib} GiB for '{host}'...", label(name)),
            None,
        );
        let its_tag = if is_letter(name) {
            LETTER_TAG
        } else {
            NAME_TAG
        };
        let host_tag = self
            .key
            .record_host()
            .map(|name| format!("{{Key={HOST_TAG},Value={name}}},"))
            .unwrap_or_default();
        let after_tag = self
            .after_end
            .map(|at| {
                format!(
                    ",{{Key=agentspace-made-after,Value={}}}",
                    agentspace_state::format_time(at)
                )
            })
            .unwrap_or_default();
        let restore_tag = restore
            .map(|r| format!(",{{Key={RESTORE_TAG},Value={}}}", r.token))
            .unwrap_or_default();
        let tags = format!(
            "ResourceType=volume,Tags=[{{Key=Name,Value={host}-{name}}},{{Key={PROJECT_TAG},Value={}}},{{Key={PLATFORM_TAG},Value={}}},{host_tag}{{Key={its_tag},Value={name}}}{restore_tag}{after_tag}]",
            self.key.project, self.key.platform
        );
        let size = gib.to_string();
        let mut args = vec![
            "--availability-zone",
            zone,
            "--volume-type",
            "gp3",
            "--size",
            &size,
            "--iops",
            NEW_IOPS,
            "--throughput",
            NEW_MBPS,
            "--encrypted",
            "--tag-specifications",
            &tags,
        ];
        let Some(request) = restore else {
            self.change("create-volume", &args)?;
            return Ok(None);
        };
        // D265 H12.3 measured the first full read only for kept disks.
        if request.kept {
            args.extend(["--volume-initialization-rate", "300"]);
        }
        args.extend([
            "--snapshot-id",
            &request.snapshot,
            "--client-token",
            &request.token,
        ]);
        let volume = self.aws.call(&Call {
            region: self.region,
            service: "ec2",
            operation: "create-volume",
            args: &args,
            output: Output::Json,
        })?;
        let id = volume["VolumeId"]
            .as_str()
            .filter(|id| is_volume_id(id))
            .ok_or_else(|| unexpected("ec2 create-volume", "VolumeId"))?;
        Ok(Some(id.to_owned()))
    }

    /// Raises a disk that has fewer GiB than `asked`, by one change that names its size alone, and gives the
    /// GiB it has then. What its last change gave it counts as what it has, since AWS can show less.
    fn raise(&self, disk: &Disk, asked: i64) -> Result<i64, DiskFailure> {
        let (host, label, has) = (self.host(), disk.label(), disk.gib);
        if has >= asked {
            self.say.progress(
                &format!(
                    "Disk {label} of '{host}' already has {has} GiB, at least what was asked, so it was left as it is."
                ),
                None,
            );
            return Ok(has);
        }
        if let Some(given) = self.last_change(disk, asked)? {
            return Ok(given);
        }
        self.say.progress(
            &format!("Raising disk {label} of '{host}' from {has} to {asked} GiB..."),
            None,
        );
        self.modify(disk, &["--size", &asked.to_string()], ONCE_FINISHED)?;
        Ok(asked)
    }

    /// The GiB that the volume's last change gives it, when they are at least `asked`: AWS can show the old
    /// size for a while after it took a change, and a second would be one of the four it allows. `None`
    /// when there was no change, when it failed, or when it is done and gave fewer. One that AWS has not
    /// finished, and that gives fewer, is refused.
    fn last_change(&self, disk: &Disk, asked: i64) -> Result<Option<i64>, DiskFailure> {
        let Some((state, gib)) = last_change_of(self.aws, self.region, &disk.id)? else {
            return Ok(None);
        };
        match state.as_str() {
            "failed" => Ok(None),
            _ if gib >= asked => Ok(Some(gib)),
            "completed" => Ok(None),
            _ => Err(self.still_changing(disk, ONCE_FINISHED)),
        }
    }
}

#[cfg(test)]
#[path = "disks_ec2_stand_in.rs"]
pub(crate) mod ec2_stand_in;
#[cfg(test)]
#[path = "disks_tests.rs"]
mod tests;
