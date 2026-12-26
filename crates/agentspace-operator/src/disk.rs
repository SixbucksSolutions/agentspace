//! `disk` (docs/operator.md, disk; D206 E2 to E6, D209 X7 to X14): the disks a project adds to its
//! host, and `retire`'s refusal of a host that still has one (D206 E5, D209 X14).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **A volume's tags are the one record of it**: its project, its platform and its letter. No state
//!   file says what disks a host has, so every read is one `ec2 describe-volumes` over the first two.
//! - **A member an answer lacks, and a volume ID that is not `vol-<hex>`, fail the command before
//!   either is used** in a call or in the script a host runs.
//! - **Everything but the list holds the host's `provision.lock`**, one try, to its end, so it never
//!   runs beside a provisioning run, a deploy, a retire or another `disk`.
//! - **Every step finds its work done or does it**, so an add or a remove that stopped is finished by
//!   the same command. A grow adds, so one whose host step failed is finished by an add of the size
//!   the disk then has, and its failure says so.
//! - **A delete MUST NOT follow a detach that was not read as finished**, nor a release the host
//!   refused.
//! - **A Linux host looks for work that is only on a disk before it lets go of it** (D209 X13), so a
//!   removal nobody can look for is refused, and `-DiscardWork` alone goes past that. Once the host has
//!   looked and let go, every failure says that `-DiscardWork` finishes the removal, since the host
//!   cannot look a second time at a disk that is detached.
//! - **A host is gone when AWS answers that its stack, or the instance its stack names, is not there.** A
//!   read that failed MUST NOT be taken for that, and refuses the removal.
//! - **The host's own part is a [`HostPlatform`](agentspace_operator_api::HostPlatform) row**,
//!   `disk_script`, sent over the host's own alias, as `grow`'s online step is.

use std::time::Duration;

use agentspace_box::instance_id_from_stack;
use agentspace_hosts::HostKey;
use agentspace_operator_api::{Call, CallerFailure, DiskStep, Failure, Output};
use serde_json::Value;

use crate::cli::{DiskAction, WINDOWS_AMD64, disk_max_gib};
use crate::commands::{HostRef, Parts, instance_id, not_built, sign};
use crate::retire::{fail, take_run_lock};

/// The pause between two reads of a wait.
pub(crate) const PAUSE: Duration = Duration::from_secs(5);
/// The longest a wait lasts, counted from its first read.
pub(crate) const DEADLINE: Duration = Duration::from_secs(5 * 60);

/// The tags that are a disk's record (D206 E3).
const PROJECT_TAG: &str = "agentspace-project";
const PLATFORM_TAG: &str = "agentspace-platform";
const LETTER_TAG: &str = "agentspace-letter";
/// The speed every disk is made with (D206 E3).
const IOPS: &str = "16000";
const THROUGHPUT: &str = "1000";

const DESCRIBE_VOLUMES: &str = "ec2 describe-volumes";
const DESCRIBE_INSTANCES: &str = "ec2 describe-instances";

/// One of a host's disks, as `ec2 describe-volumes` gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Disk {
    id: String,
    letter: char,
    gib: i64,
    kind: String,
    state: String,
    /// The zone, needed by an add alone, which fails without it.
    zone: Option<String>,
    /// Its one attachment, when it has one: a disk is never attached to two instances.
    attachment: Option<Attachment>,
    /// Its place in the answer, for a message that names a member.
    index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Attachment {
    instance: String,
    state: String,
}

/// Where a disk is, as an add sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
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
    fn place(&self, instance: &str) -> Place {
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
    fn detached(&self) -> bool {
        self.attachment.is_none() && matches!(self.state.as_str(), "available" | "error")
    }
}

impl Attachment {
    /// `busy` is a detach that waits for the instance to let go.
    fn leaving(&self) -> bool {
        matches!(self.state.as_str(), "detaching" | "detached" | "busy")
    }
}

fn unexpected(call: &str, path: &str) -> Failure {
    Failure {
        message: format!("agentspace: Unexpected answer from {call}: no {path}."),
        caller: CallerFailure::CouldNotReach,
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

/// The host's disks, in the order of their letters: one `ec2 describe-volumes` by the two tags, in
/// the host's region. One that is being deleted is not there.
fn read(parts: &Parts, key: &HostKey, region: &str) -> Result<Vec<Disk>, Failure> {
    let of_project = format!("Name=tag:{PROJECT_TAG},Values={}", key.project);
    let of_platform = format!("Name=tag:{PLATFORM_TAG},Values={}", key.platform);
    let answer = parts.aws.call(&Call {
        region,
        service: "ec2",
        operation: "describe-volumes",
        args: &["--filters", &of_project, &of_platform],
        output: Output::Json,
    })?;
    let volumes = answer
        .get("Volumes")
        .and_then(Value::as_array)
        .ok_or_else(|| unexpected(DESCRIBE_VOLUMES, "Volumes"))?;
    let mut disks = Vec::new();
    for (index, volume) in volumes.iter().enumerate() {
        let missing =
            |member: &str| unexpected(DESCRIBE_VOLUMES, &format!("Volumes[{index}].{member}"));
        let text = |member: &str| volume.get(member).and_then(Value::as_str);
        let state = text("State").ok_or_else(|| missing("State"))?;
        if matches!(state, "deleting" | "deleted") {
            continue;
        }
        let id = text("VolumeId")
            .filter(|id| is_volume_id(id))
            .ok_or_else(|| missing("VolumeId"))?;
        let gib = volume
            .get("Size")
            .and_then(Value::as_i64)
            .ok_or_else(|| missing("Size"))?;
        let letter = volume
            .get("Tags")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|tag| tag.get("Key").and_then(Value::as_str) == Some(LETTER_TAG))
            .and_then(|tag| tag.get("Value").and_then(Value::as_str))
            .and_then(|value| match value.as_bytes() {
                [b @ b'D'..=b'G'] => Some(char::from(*b)),
                _ => None,
            })
            .ok_or_else(|| missing(&format!("Tags {LETTER_TAG}")))?;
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
        disks.push(Disk {
            id: id.to_string(),
            letter,
            gib,
            kind: text("VolumeType").unwrap_or("gp3").to_string(),
            state: state.to_string(),
            zone: text("AvailabilityZone").map(str::to_string),
            attachment,
            index,
        });
    }
    disks.sort_by_key(|disk| disk.letter);
    Ok(disks)
}

/// The host's one disk of `letter`, or `None`. Two are refused, naming both.
fn find(parts: &Parts, host: &HostRef, letter: char) -> Result<Option<Disk>, Failure> {
    let mut of_letter: Vec<Disk> = read(parts, &host.key, &host.region)?
        .into_iter()
        .filter(|disk| disk.letter == letter)
        .collect();
    if of_letter.len() > 1 {
        let ids: Vec<&str> = of_letter.iter().map(|disk| disk.id.as_str()).collect();
        return Err(fail(format!(
            "agentspace: Host '{}' has more than one disk {letter}: ({}), so no disk was changed; delete the one that is not wanted by hand first.",
            host.host_name(),
            ids.join(" and ")
        )));
    }
    Ok(of_letter.pop())
}

/// How the deadline's sentence ends when the same command goes on from where it stopped.
const AGAIN: &str = "; running the same command again goes on from there";

/// Reads the disk of `letter` every 5 seconds, the first time at once, until `done` says so, for at
/// most 5 minutes. A disk no read shows is one that does not show yet. `what` is in the deadline's
/// sentence, what the disk was waited for to be, and `then` ends it: [`AGAIN`], or nothing when the
/// caller says itself how to go on.
fn wait(
    parts: &Parts,
    host: &HostRef,
    letter: char,
    (what, then): (&str, &str),
    done: impl Fn(&Disk) -> Result<bool, Failure>,
) -> Result<Disk, Failure> {
    let start = parts.clock.now();
    loop {
        if let Some(disk) = find(parts, host, letter)?
            && done(&disk)?
        {
            return Ok(disk);
        }
        let waited = parts.clock.now().saturating_sub(start);
        if waited >= DEADLINE {
            return Err(Failure {
                message: format!(
                    "agentspace: Waited 5 minutes for disk {letter}: of '{}' to be {what}, and it is not{then}.",
                    host.host_name()
                ),
                caller: CallerFailure::CouldNotReach,
            });
        }
        parts.clock.sleep(PAUSE.min(DEADLINE - waited));
    }
}

/// One EC2 call about a disk, whose answer is read no further than its exit code.
fn change(parts: &Parts, host: &HostRef, operation: &str, args: &[&str]) -> Result<(), Failure> {
    parts.aws.call(&Call {
        region: &host.region,
        service: "ec2",
        operation,
        args,
        output: Output::Checked,
    })?;
    Ok(())
}

/// An instance's state and its zone, by one `ec2 describe-instances`.
fn describe(
    parts: &Parts,
    host: &HostRef,
    instance: &str,
) -> Result<(String, Option<String>), Failure> {
    let answer = parts.aws.call(&Call {
        region: &host.region,
        service: "ec2",
        operation: "describe-instances",
        args: &["--instance-ids", instance],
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
    Ok((state, text("/Placement/AvailabilityZone")))
}

/// The host's instance and its zone, once it is known to be running; otherwise the refusal of an add
/// or a grow, before anything is changed.
fn running(parts: &Parts, host: &HostRef) -> Result<(String, Option<String>), Failure> {
    let id = instance_id(parts, host)?;
    let (state, zone) = describe(parts, host, &id)?;
    if state != "running" {
        return Err(fail(format!(
            "agentspace: Host '{}' is not running, so no disk was changed; take a lease first, then run this again.",
            host.host_name()
        )));
    }
    Ok((id, zone))
}

/// The host's own part, over its alias as `grow`'s online step is: the script's exit code.
fn on_the_host(parts: &Parts, host: &HostRef, step: DiskStep<'_>) -> Result<i32, Failure> {
    let seam = parts.reach.seam(&host.key.platform).ok_or_else(not_built)?;
    let command = seam.remote_command(&seam.disk_script(step)?)?;
    parts.remote.ssh(
        &["-o", "ClearAllForwardings=yes", &host.alias],
        Some(&command),
    )
}

/// Signs for the host and sets the disk up on it: the exit code of the host's script.
fn set_up(parts: &Parts, host: &HostRef, disk: &Disk, gib: i64) -> Result<i32, Failure> {
    sign(parts, host)?;
    parts.say.progress(
        &format!("Setting disk {}: up on the host...", disk.letter),
        None,
    );
    on_the_host(
        parts,
        host,
        DiskStep::SetUp {
            volume: &disk.id,
            letter: disk.letter,
            gib,
        },
    )
}

/// The start of every `disk` line a message gives for this host.
fn command_line(key: &HostKey) -> String {
    format!(
        "agentspace-operator disk -Host {} -Platform {}",
        key.project, key.platform
    )
}

/// The whole command that removes a disk, in quotes. On Linux it can have nobody look for work first.
fn remove_line(key: &HostKey, letter: char, discard_work: bool) -> String {
    let discard = if discard_work && key.platform != WINDOWS_AMD64 {
        " -DiscardWork"
    } else {
        ""
    };
    format!(
        "'{} -Remove {letter} -Confirm {}:{letter}{discard}'",
        command_line(key),
        key.host_name()
    )
}

/// `disk`, for the host whose record was found.
pub(crate) fn disk(parts: &Parts, host: &HostRef, action: DiskAction) -> Result<(), Failure> {
    if action == DiskAction::List {
        return list(parts, host);
    }
    let _lock = take_run_lock(&parts.ctx.home, &host.key, "no disk was changed")?;
    match action {
        DiskAction::List => Ok(()),
        DiskAction::Add { letter, gib } => add(parts, host, letter, i64::from(gib)),
        DiskAction::Grow { letter, gib } => grow(parts, host, letter, i64::from(gib)),
        DiskAction::Remove {
            letter,
            discard_work,
        } => remove(parts, host, letter, discard_work),
    }
}

/// The host's disks on the report's channel, whatever `-Quiet` says.
fn list(parts: &Parts, host: &HostRef) -> Result<(), Failure> {
    let disks = read(parts, &host.key, &host.region)?;
    if disks.is_empty() {
        parts.report.report("Disks     none");
    }
    for disk in &disks {
        let state = match disk.state.as_str() {
            "in-use" => "attached",
            "available" => "not attached",
            other => other,
        };
        parts.report.report(&format!(
            "{:<10}{} GiB {} ({}), {state}",
            format!("{}:", disk.letter),
            disk.gib,
            disk.kind,
            disk.id
        ));
    }
    Ok(())
}

/// The device name each letter's volume is attached as, in the form AWS gives for the platform. The
/// host finds a disk by its serial alone.
fn device(platform: &str, letter: char) -> String {
    let start = if platform == WINDOWS_AMD64 {
        "xvd"
    } else {
        "/dev/sd"
    };
    let end = match letter {
        'D' => 'f',
        'E' => 'g',
        'F' => 'h',
        _ => 'i',
    };
    format!("{start}{end}")
}

fn add(parts: &Parts, host: &HostRef, letter: char, gib: i64) -> Result<(), Failure> {
    let name = host.host_name();
    let (instance, zone) = running(parts, host)?;
    let zone = zone.ok_or_else(|| {
        unexpected(
            DESCRIBE_INSTANCES,
            "Reservations[0].Instances[0].Placement.AvailabilityZone",
        )
    })?;

    let found = find(parts, host, letter)?;
    if let Some(disk) = &found {
        // A size AWS still reads as the old one just after a -Grow MUST NOT send anyone to a second
        // -Grow, which would add again: a volume never shrinks.
        if disk.gib < gib {
            return Err(fail(format!(
                "agentspace: Host '{name}' already has a {letter}: of {} GiB, not {gib}. If a -Grow to {gib} GiB was just run, run this again in a minute; if none was, disk -Grow {letter} adds to it.",
                disk.gib
            )));
        }
        if disk.gib > gib {
            return Err(fail(format!(
                "agentspace: Host '{name}' already has a {letter}: of {} GiB; disk -Grow {letter} adds to it.",
                disk.gib
            )));
        }
        let its_zone = disk.zone.as_deref().ok_or_else(|| {
            unexpected(
                DESCRIBE_VOLUMES,
                &format!("Volumes[{}].AvailabilityZone", disk.index),
            )
        })?;
        if its_zone != zone {
            return Err(fail(format!(
                "agentspace: Disk {letter}: of '{name}' is in {its_zone} and the host is in {zone}, so it cannot be attached to this host; nothing was changed."
            )));
        }
    } else {
        parts.say.progress(
            &format!("Making disk {letter}: of {gib} GiB for '{name}'..."),
            None,
        );
        let size = gib.to_string();
        let tags = format!(
            "ResourceType=volume,Tags=[{{Key=Name,Value={name}-{letter}}},{{Key={PROJECT_TAG},Value={}}},{{Key={PLATFORM_TAG},Value={}}},{{Key={LETTER_TAG},Value={letter}}}]",
            host.project, host.key.platform
        );
        change(
            parts,
            host,
            "create-volume",
            &[
                "--availability-zone",
                &zone,
                "--volume-type",
                "gp3",
                "--size",
                &size,
                "--iops",
                IOPS,
                "--throughput",
                THROUGHPUT,
                "--encrypted",
                "--tag-specifications",
                &tags,
            ],
        )?;
    }

    // What no wait can mend: a volume that was never made, and one another instance has.
    let refused = |disk: &Disk| match disk.place(&instance) {
        Place::Failed => Err(fail(format!(
            "agentspace: Disk {letter}: of '{name}' is in the state error, so it cannot be used; remove it with {}, then add it again.",
            remove_line(&host.key, letter, true)
        ))),
        Place::Elsewhere => Err(fail(format!(
            "agentspace: Disk {letter}: of '{name}' is attached to another instance, so it was not attached to this one."
        ))),
        place => Ok(place),
    };
    let settled = |place: Place| matches!(place, Place::Available | Place::AttachedHere);
    let mut disk = match found {
        Some(disk) if settled(refused(&disk)?) => disk,
        _ => wait(parts, host, letter, ("available", AGAIN), |disk| {
            refused(disk).map(settled)
        })?,
    };
    if disk.place(&instance) == Place::Available {
        parts
            .say
            .progress(&format!("Attaching disk {letter}:..."), None);
        change(
            parts,
            host,
            "attach-volume",
            &[
                "--volume-id",
                &disk.id,
                "--instance-id",
                &instance,
                "--device",
                &device(&host.key.platform, letter),
            ],
        )?;
        disk = wait(parts, host, letter, ("attached", AGAIN), |disk| {
            refused(disk).map(|place| place == Place::AttachedHere)
        })?;
    }

    if set_up(parts, host, &disk, gib)? != 0 {
        return Err(Failure {
            message: format!(
                "agentspace: The host did not set disk {letter}: up; the volume is made and attached, and running the same command again goes on from there. The line above says why."
            ),
            caller: CallerFailure::CouldNotReach,
        });
    }
    parts
        .say
        .progress(&format!("Disk {letter}: is ready on '{name}'."), None);
    Ok(())
}

fn grow(parts: &Parts, host: &HostRef, letter: char, more: i64) -> Result<(), Failure> {
    let name = host.host_name();
    let (instance, _) = running(parts, host)?;
    let Some(disk) = find(parts, host, letter)? else {
        return Err(fail(format!(
            "agentspace: Host '{name}' has no disk {letter}:; disk -Add {letter} makes one."
        )));
    };
    if disk.place(&instance) != Place::AttachedHere {
        return Err(fail(format!(
            "agentspace: Disk {letter}: of '{name}' is not attached to it, so it was not grown; run '{} -Add {letter} -GiB {}' first.",
            command_line(&host.key),
            disk.gib
        )));
    }
    let total = disk.gib + more;
    let max = disk_max_gib(&host.key.platform);
    if total > i64::from(max) {
        return Err(fail(format!(
            "agentspace: Disk {letter}: is {} GiB and would be {total} GiB, more than the {max} GiB a disk can be; nothing was changed.",
            disk.gib
        )));
    }
    parts.say.progress(
        &format!("Growing disk {letter}: from {} to {total} GiB...", disk.gib),
        None,
    );
    let size = total.to_string();
    change(
        parts,
        host,
        "modify-volume",
        &["--volume-id", &disk.id, "--size", &size],
    )?;
    // The volume has grown, so a second -Grow would add again: every failure from here on ends in the
    // line that says so, the cause's own line, when there is one, before it.
    let not_grown = Failure {
        message: format!(
            "agentspace: Disk {letter}: is already {total} GiB, but its file system was not grown; do not grow it again. Run '{} -Add {letter} -GiB {total}' to finish.",
            command_line(&host.key)
        ),
        caller: CallerFailure::CouldNotReach,
    };
    match set_up(parts, host, &disk, total) {
        Ok(0) => {}
        Ok(_) => return Err(not_grown),
        Err(cause) => {
            parts.report.failure(&cause);
            return Err(not_grown);
        }
    }
    parts
        .say
        .progress(&format!("Disk {letter}: is ready on '{name}'."), None);
    Ok(())
}

fn remove(parts: &Parts, host: &HostRef, letter: char, discard_work: bool) -> Result<(), Failure> {
    let name = host.host_name();
    let Some(disk) = find(parts, host, letter)? else {
        parts.say.progress(
            &format!("Host '{name}' has no disk {letter}:; there is nothing to remove."),
            None,
        );
        return Ok(());
    };
    if host.key.platform != WINDOWS_AMD64 {
        let_go_on_linux(parts, host, &disk, discard_work)?;
        if discard_work {
            return delete(parts, host, &disk, AGAIN);
        }
        // The host has looked, and has let go: what it looked at cannot be looked at again, so the same
        // command would be refused, and no line may say that it goes on.
        return delete(parts, host, &disk, "").map_err(|cause| {
            parts.report.failure(&cause);
            Failure {
                message: format!(
                    "agentspace: The host found no work in git that is only on disk {letter}: of '{name}', and let go of it, but it is not deleted. Finish with {}.",
                    remove_line(&host.key, letter, true)
                ),
                caller: CallerFailure::CouldNotReach,
            }
        });
    }
    let held = disk.attachment.as_ref().filter(|a| !a.leaving());
    if let Some(attachment) = held
        && describe(parts, host, &attachment.instance)?.0 == "running"
    {
        // This host's step cannot make another instance let go of it.
        if attachment.instance != instance_id(parts, host)? {
            return Err(held_elsewhere(&name, letter));
        }
        sign(parts, host)?;
        let step = DiskStep::Release {
            volume: &disk.id,
            letter,
            discard_work,
        };
        if on_the_host(parts, host, step)? != 0 {
            return Err(Failure {
                message: format!(
                    "agentspace: The host did not let go of disk {letter}:, so it was not removed. Stop the host with down, then run this again."
                ),
                caller: CallerFailure::CouldNotReach,
            });
        }
    }
    delete(parts, host, &disk, AGAIN)
}

fn held_elsewhere(name: &str, letter: char) -> Failure {
    fail(format!(
        "agentspace: Disk {letter}: of '{name}' is attached to another instance, which is running, so it was not removed; detach it from that one first."
    ))
}

/// What a read answers, or `None` when AWS answered it in `words`, which say that what was asked for is
/// not there. Every other failure stays one.
fn unless_gone<T>(read: Result<T, Failure>, words: &str) -> Result<Option<T>, Failure> {
    match read {
        Ok(answer) => Ok(Some(answer)),
        Err(cause) if cause.message.contains(words) => Ok(None),
        Err(cause) => Err(cause),
    }
}

/// The state of the host's own instance, or `None` when the host is gone: its stack does not exist, or
/// the instance the stack names is not there or is terminated. The ID in the host's record can be older
/// than the stack's instance, so that it is not there proves nothing until the stack is asked.
fn own_state(parts: &Parts, host: &HostRef) -> Result<Option<String>, Failure> {
    let no_stack = format!("Stack with id {} does not exist", host.stack);
    let state = |id: &str| -> Result<Option<String>, Failure> {
        let read = unless_gone(describe(parts, host, id), "(InvalidInstanceID.NotFound)")?;
        Ok(read.map(|(state, _)| state).filter(|s| s != "terminated"))
    };
    let Some(noted) = unless_gone(instance_id(parts, host), &no_stack)? else {
        return Ok(None);
    };
    if let Some(state) = state(&noted)? {
        return Ok(Some(state));
    }
    let named = instance_id_from_stack(parts.aws, &host.region, &host.stack);
    match unless_gone(named, &no_stack)? {
        Some(id) if id != noted => state(&id),
        _ => Ok(None),
    }
}

/// A Linux host's part of a removal (D209 X13): it looks for work that is only on the disk and lets go
/// of it. A disk that nobody can look at is refused before any change. With `discard_work` nobody looks,
/// and the step runs on a running host whether or not the disk is attached to it, so that the host's own
/// record of the disk goes; with the host not running, or gone, there is no step.
fn let_go_on_linux(
    parts: &Parts,
    host: &HostRef,
    disk: &Disk,
    discard_work: bool,
) -> Result<(), Failure> {
    let (name, letter) = (host.host_name(), disk.letter);
    let not_attached = || {
        fail(format!(
            "agentspace: Disk {letter}: of '{name}' is not attached to it, so nobody can look for work on it and it was not removed. Take a lease and run '{} -Add {letter} -GiB {}', then remove it again; or give -DiscardWork to delete it with no look.",
            command_line(&host.key),
            disk.gib
        ))
    };
    let held = disk.attachment.as_ref().filter(|a| !a.leaving());
    if held.is_none() && !discard_work {
        return Err(not_attached());
    }
    let state = if discard_work && disk.detached() {
        // Only a disk that nothing has can be one whose host is gone.
        let Some(state) = own_state(parts, host)? else {
            parts.say.progress(
                &format!("Host '{name}' has no instance any more, so nothing was asked of it."),
                None,
            );
            return Ok(());
        };
        state
    } else {
        let own = instance_id(parts, host)?;
        if let Some(other) = held.filter(|a| a.instance != own) {
            if describe(parts, host, &other.instance)?.0 == "running" {
                return Err(held_elsewhere(&name, letter));
            }
            if !discard_work {
                return Err(not_attached());
            }
        }
        describe(parts, host, &own)?.0
    };
    if state != "running" {
        if discard_work {
            return Ok(());
        }
        return Err(fail(format!(
            "agentspace: Host '{name}' is not running, so nobody can look for work on disk {letter}: and it was not removed. Take a lease, then run this again; or give -DiscardWork to delete it with no look."
        )));
    }
    sign(parts, host)?;
    let step = DiskStep::Release {
        volume: &disk.id,
        letter,
        discard_work,
    };
    if on_the_host(parts, host, step)? != 0 {
        return Err(Failure {
            message: format!(
                "agentspace: The host did not let go of disk {letter}:, so it was not removed. The lines above say why."
            ),
            caller: CallerFailure::CouldNotReach,
        });
    }
    Ok(())
}

/// Detaches the volume, waits until it is read as detached, and deletes it. `then` ends the wait's own
/// failure, as [`wait`] says.
fn delete(parts: &Parts, host: &HostRef, disk: &Disk, then: &str) -> Result<(), Failure> {
    let (name, letter) = (host.host_name(), disk.letter);
    parts.say.progress(
        &format!("Removing disk {letter}: and everything on it..."),
        None,
    );
    if disk.attachment.as_ref().is_some_and(|a| !a.leaving()) {
        change(parts, host, "detach-volume", &["--volume-id", &disk.id])?;
    }
    if !disk.detached() {
        // By its ID, so that what is deleted is what was read as detached.
        wait(parts, host, letter, ("detached", then), |now| {
            Ok(now.id == disk.id && now.detached())
        })?;
    }
    change(parts, host, "delete-volume", &["--volume-id", &disk.id])?;
    parts
        .say
        .progress(&format!("Disk {letter}: of '{name}' is gone."), None);
    Ok(())
}

/// `retire`'s own read of the host's disks (D206 E5): a host that has one is refused, naming each, and
/// so is one whose disks cannot be read, with the read's own failure.
pub(crate) fn refuse_a_host_with_disks(
    parts: &Parts,
    key: &HostKey,
    region: &str,
) -> Result<(), Failure> {
    let disks = read(parts, key, region)?;
    let named: Vec<String> = disks
        .iter()
        .map(|disk| format!("{}: ({} GiB)", disk.letter, disk.gib))
        .collect();
    let (Some(first), Some((last, rest))) = (disks.first(), named.split_last()) else {
        return Ok(());
    };
    let name = key.host_name();
    let still = if rest.is_empty() {
        format!("disk {last}")
    } else {
        format!("disks {} and {last}", rest.join(", "))
    };
    Err(fail(format!(
        "agentspace: Host '{name}' still has {still}, so it is not retired. Remove it first with {}.",
        remove_line(key, first.letter, false)
    )))
}

#[cfg(test)]
mod tests;
