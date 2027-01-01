//! `create` (lease-api.md, `agentspace lease create`; driver.md, Ordering and concurrency and Place
//! a lease; docs/state.md, Creation, in order).

use std::collections::HashSet;

use agentspace_driver_api::{
    Context, DiskAsked, Driver, LeaseRef, ObserveRequest, PlaceRequest, Placed,
    Reason as DriverReason,
};
use agentspace_driver_ec2::{Asks, plan_size_on, read_as, smallest_size_on};
use agentspace_push::{DpapiUnprotect, StdFiles};
use agentspace_state::{
    Disk, LockGuard, NotValid, PlanSource, Reason, Record, SizedFor, Ssh, StateFile, format_time,
    lease_document, lock, read, serialize, write,
};
use agentspace_values::HostKey;
use serde_json::Value;

use super::board::{self, BoardRead, EpicReader, Localswim};
use super::plan::read_plan;
use super::release::release_id;
use super::show::{Wait, show, wait_bound};
use super::sign_in;
use super::support::{
    Purpose, alias_of, check_value, context, driver_failure, failed, flag, flags, keep_stable,
    lease_document_is_valid, name_host, paths, state_dir, store_error, unwritable_why, value_error,
};
use super::{host, known_project};
use crate::parse::{FORCE, QUIET, WAIT, YES};
use crate::quote::escape_controls;
use crate::{ErrorCode, LeaseError, ParsedCommand, Sub, World};

/// How many IDs `create` draws before it gives up (lease-api.md, Fields: at least 100).
pub const MAX_DRAWS: usize = 100;

/// The values of a `create`, normalized, with their defaults.
struct Request {
    project: String,
    host: String,
    platform: String,
    profile: String,
    /// The size given, the smallest the lease can have ([`smallest_size_on`]; D249 W3;
    /// [`RESIDENT_SIZE_ON_WINDOWS`]), or the size picked for the plan: `xl` for a plan no size holds (D81).
    size: String,
    /// The GPU model `--gpu` asked for, normalized, or `None` without it (lease-api.md, `create`;
    /// D206 G1, G2). The parser gives it with no plan and never on a resident lease.
    gpu: Option<String>,
    /// The class `--class` asked for, normalized, `m` included, or `None` without it (lease-api.md,
    /// `create`; D206 G4c). The parser gives it with no GPU and no plan and never on a resident lease.
    class: Option<String>,
    /// The memory the lease asks for, in GiB: what its plan needs when a size holds it ([`PlanGives`];
    /// D217 M4), or `--memory`'s when that is larger or there is no such plan, or `None` with neither
    /// (lease-api.md, `create`; D217 M2). `--memory` goes with every other flag but `--class`, which the
    /// parser refuses beside it and beside a plan.
    memory_gib: Option<u32>,
    /// The disks each `--disk` asked for, in line order, at most 4 and each name once, by a name and a
    /// size alone (lease-api.md, `create`; D219 N1, D230 X2). They go with every other flag.
    disks: Vec<Disk>,
    /// Whether the host MUST have its own fast scratch disk, beside any data disks (D257 F2).
    fast_scratch: bool,
    /// The project `--for` says the lease's host is for, normalized, or `None` without it (lease-api.md,
    /// `create`; D248). It goes with every other flag, is not looked up, and no driver is told it.
    for_project: Option<String>,
    /// What `--label` says the lease's host is for, normalized, or `None` without it (lease-api.md,
    /// `create`; D210 Y9). It goes with every other flag. No driver is told it.
    label: Option<String>,
    ttl_seconds: u32,
    /// What a plan lease, from `--plan` or `--epic`, was sized for and from; `None` without a
    /// plan.
    plan: Option<Planned>,
    /// Whether `--resident` was given (lease-api.md, `create`; D138 R1 to R3, D139 E2). The parser
    /// gives it with no plan, and with no `--size` or one of `xs` and `m`.
    resident: bool,
}

/// What a plan, from `--plan` or `--epic`, adds to a lease (lease-api.md, Plan, Turn and Fields;
/// docs/state.md, What a plan lease adds).
struct Planned {
    sized_for: SizedFor,
    /// The plan document as parsed, for the record alone (pin P25).
    document: Value,
    /// Whether a size holds the lease's turn; when none does, the lease is answered
    /// `plan_too_large` and no driver's place is called (D75, D81, D84).
    fits: bool,
    /// Whether `--turn` named the lease's turn, which picks `plan_too_large`'s message (D84).
    by_turn: bool,
    /// Where a board lease's plan came from; `None` for a `--plan` lease (lease-api.md, What is
    /// recorded; pin P7).
    source: Option<PlanSource>,
}

/// What a plan gives the lease besides [`Planned`]: the size picked, the memory in GiB its agents need,
/// or `None` when no size holds them (D217 M4), and the TTL its turn's budget gives, when the turn has one
/// (D85).
struct PlanGives {
    size: &'static str,
    memory_gib: Option<u32>,
    ttl_seconds: Option<u32>,
}

impl Planned {
    /// The lease on `platform` for `turn` of the plan, `--turn`'s when it is given and else the
    /// busiest (D84). A well-formed `--turn` that names no turn of the plan is `invalid_value` for
    /// `turn`. The size is what the plan's agents need, and at the least the platform's smallest, `l` on
    /// `windows/amd64` ([`plan_size_on`]; D249 W3). The memory is the same on every platform.
    fn of(
        plan: &agentspace_plan::Plan,
        platform: &str,
        turn: Option<&str>,
        source: Option<PlanSource>,
    ) -> Result<(Planned, PlanGives), LeaseError> {
        let by_turn = turn.is_some();
        let (turn, agents) = match turn {
            Some(name) => (
                name,
                plan.turn_agents(name)
                    .ok_or_else(|| board::not_a_turn(plan, name))?,
            ),
            None => plan.busiest(),
        };
        let size = agentspace_plan::size_for(agents);
        let gives = PlanGives {
            size: match size {
                Some(size) => plan_size_on(platform, size),
                None => PLAN_LARGEST_SIZE,
            },
            memory_gib: agentspace_plan::memory_gib_for(agents),
            ttl_seconds: plan
                .budget_minutes(turn)
                .map(agentspace_plan::ttl_seconds_for),
        };
        let planned = Planned {
            sized_for: SizedFor {
                plan: plan.name().map(str::to_owned),
                turn: turn.to_owned(),
                agents,
            },
            document: plan.document().clone(),
            fits: size.is_some(),
            by_turn,
            source,
        };
        Ok((planned, gives))
    }

    /// The one reason of a plan that no size holds, byte for byte (lease-api.md, Fields; pins P5
    /// and P20): one message without `--turn`, and another with it, even when it names the
    /// busiest turn.
    fn too_large(&self) -> DriverReason {
        let which = if self.by_turn { "turn" } else { "busiest turn" };
        DriverReason {
            code: "plan_too_large",
            message: format!(
                "Plan's {which} '{}' has {} agents at once; the largest size a plan takes, \
                 {PLAN_LARGEST_SIZE}, holds {}.",
                self.sized_for.turn,
                self.sized_for.agents,
                agentspace_plan::most_agents()
            ),
        }
    }
}

/// The largest size a plan takes, which a `plan_too_large` lease's `size` is (lease-api.md, Size;
/// D81). `2xl` and `4xl` are larger, and are asked by name alone (D193; D206 G4d).
const PLAN_LARGEST_SIZE: &str = "xl";

/// The values in lease-api.md's order for `create` (Exit codes and errors, "When several errors
/// apply", step 2; pins P13 and P20): the forms of project, host, platform and profile; the `--plan` file
/// read and checked; the forms of board, epic and turn; size, then the GPU (D206 G1) or the class (D206
/// G4c), which are never both given, then the memory, each disk in line order and a disk named twice
/// (D217), then whom the host is for (D248) and the label (D210 Y9), then the TTL's form and range; the board
/// read; and `--turn` matched against the plan. A line with none of `--board`, `--epic` and `--turn` is so checked in v1's order. The plan is read, and the board too, here, before
/// `create` waits for any other command and before it reads the lease records (pin P28;
/// Concurrency and atomicity).
fn request(
    cmd: &ParsedCommand,
    world: &World<'_>,
    reader: &dyn EpicReader,
) -> Result<Request, LeaseError> {
    let project = match flag(cmd, "project") {
        Some(v) => check_value(v, "project", agentspace_values::project)?,
        // The parser refuses a line without `--project`, so this is never reached.
        None => {
            return Err(failed(
                Sub::Create,
                "No project was given. Nothing was recorded.",
            ));
        }
    };
    let host = check_value(
        flag(cmd, "host").unwrap_or_default(),
        "host",
        agentspace_values::host,
    )?;
    let platform = match flag(cmd, "platform") {
        Some(v) => check_value(v, "platform", agentspace_values::platform)?,
        None => "linux/arm64".to_owned(),
    };
    let profile = match flag(cmd, "profile") {
        Some(v) => check_value(v, "profile", agentspace_values::profile)?,
        None => default_profile(&platform).to_owned(),
    };
    let file_plan = match flag(cmd, "plan") {
        None => None,
        Some(_) if cmd.asked_by.is_some() => Some(super::plan::from_stdin()?),
        Some(path) => Some(read_plan(path, world)?),
    };
    let board = flag(cmd, "board")
        .map(|v| check_value(v, "board", board::board).map(|b| (v, b)))
        .transpose()?;
    let epic = flag(cmd, "epic")
        .map(|v| check_value(v, "epic", board::epic).map(|t| (v, t)))
        .transpose()?;
    let turn = flag(cmd, "turn")
        .map(|v| check_value(v, "turn", board::turn))
        .transpose()?;
    let size = flag(cmd, "size")
        .map(|v| check_value(v, "size", agentspace_values::size))
        .transpose()?;
    let gpu = flag(cmd, "gpu")
        .map(|v| check_value(v, "gpu", agentspace_values::gpu))
        .transpose()?;
    let class = flag(cmd, "class")
        .map(|v| check_value(v, "class", agentspace_values::class))
        .transpose()?;
    let memory_gib = flag(cmd, "memory")
        .map(|v| check_value(v, "memory", agentspace_values::memory))
        .transpose()?;
    let disks = disks(cmd, &platform)?;
    let for_project = flag(cmd, "for")
        .map(|v| check_value(v, "for", agentspace_values::for_project))
        .transpose()?;
    let label = flag(cmd, "label")
        .map(|v| check_value(v, "label", agentspace_values::label))
        .transpose()?;
    let ttl = flag(cmd, "ttl")
        .map(|v| check_value(v, "ttl", agentspace_values::ttl))
        .transpose()?;
    // The parser gives `--board` and `--epic` together or neither, and neither with `--plan` or
    // `--size`, nor `--plan` with `--size`, nor `--turn` without a plan's source.
    let plan = match (board, epic) {
        (Some((board_value, board)), Some((epic_value, ticket))) => {
            let read = BoardRead {
                board_value,
                board,
                epic_value,
                ticket,
            };
            let (plan, source) = board::plan_from_epic(reader, world, &read)?;
            Some((plan, Some(source)))
        }
        _ => file_plan.map(|plan| (plan, None)),
    };
    let (planned, gives) = match plan {
        Some((plan, source)) => {
            let (planned, gives) = Planned::of(&plan, &platform, turn.as_deref(), source)?;
            (Some(planned), Some(gives))
        }
        None => (None, None),
    };
    // `--resident` takes no plan, which the parser refuses beside it, so `gives` is `None` for it.
    let resident = flag(cmd, "resident").is_some();
    let size = match (size, &gives) {
        (Some(size), _) => size,
        (None, Some(gives)) => gives.size.to_owned(),
        (None, None) if resident && platform == WINDOWS => RESIDENT_SIZE_ON_WINDOWS.to_owned(),
        (None, None) => smallest_size_on(&platform, gpu.as_deref(), class.as_deref()).to_owned(),
    };
    // The larger of the plan's memory and `--memory`'s (D217 M4); `None` is under every figure.
    let memory_gib = memory_gib.max(gives.as_ref().and_then(|g| g.memory_gib));
    // `--ttl` wins over the plan's, and a turn with no budget, or no plan, gives the default:
    // 24 hours for a resident lease, and 8 otherwise (lease-api.md, TTL; D24, D85; D138 R1, pin
    // P5).
    let default_ttl = if resident {
        RESIDENT_TTL_SECONDS
    } else {
        DEFAULT_TTL_SECONDS
    };
    let ttl_seconds = ttl
        .or_else(|| gives.as_ref().and_then(|g| g.ttl_seconds))
        .unwrap_or(default_ttl);
    Ok(Request {
        project,
        host,
        platform,
        profile,
        size,
        gpu,
        class,
        memory_gib,
        disks,
        fast_scratch: crate::parse::requests_nvme(cmd),
        for_project,
        label,
        ttl_seconds,
        plan: planned,
        resident,
    })
}

/// The disks of the line's `--disk` flags, each checked in line order for the lease's normalized
/// platform, and then that no two have one name (lease-api.md, Disk; D219 N1, D230 X2). A new
/// lease's record holds no speed (X4).
fn disks(cmd: &ParsedCommand, platform: &str) -> Result<Vec<Disk>, LeaseError> {
    let asked = flags(cmd, "disk")
        .into_iter()
        .map(|v| check_value(v, "disk", |v| agentspace_values::disk(platform, v)))
        .collect::<Result<Vec<_>, _>>()?;
    agentspace_values::disks_named_once(&asked).map_err(value_error)?;
    Ok(asked
        .into_iter()
        .map(|d| Disk {
            name: d.name,
            from: d.from,
            gib: d.gib,
            iops: None,
            mbps: None,
        })
        .collect())
}

/// The profile a lease that names none gets: `agent-windows` on `windows/amd64`, and `agent-linux`
/// on every other platform, a platform agentspace does not support included, as v2 printed for
/// every platform before v0.12 (lease-api.md, Profile; D93; pins P2 and P25). It is chosen from the
/// normalized platform before any driver is asked, and a stored record is never re-derived.
fn default_profile(platform: &str) -> &'static str {
    match platform {
        WINDOWS => "agent-windows",
        _ => "agent-linux",
    }
}

/// The one platform with a default profile and a resident size of its own (D93, D206 G4b).
const WINDOWS: &str = "windows/amd64";

/// The size of a resident lease on `windows/amd64` that names none. It is not that platform's smallest, `l`:
/// the schemas of a lease's document and of its record allow a resident lease `xs`, `m` and, there, `xl`
/// alone (lease-api.md, Size).
const RESIDENT_SIZE_ON_WINDOWS: &str = "xl";

/// The default TTL, 8 hours (lease-api.md, TTL; D24).
const DEFAULT_TTL_SECONDS: u32 = 8 * 3600;

/// A resident lease's default TTL, 24 hours, the range's top (lease-api.md, TTL; D24; D138 R1, pin
/// P5).
const RESIDENT_TTL_SECONDS: u32 = 24 * 3600;

/// Draws a new lease ID, again while a kept lease (in any state) has the same ID or the same
/// alias, up to `MAX_DRAWS` draws (lease-api.md, Fields). Only records count, never files.
pub(super) fn draw_id(
    world: &World<'_>,
    file: &StateFile,
    project: &str,
) -> Result<String, LeaseError> {
    let ids: HashSet<&str> = file.leases.iter().map(|r| r.id.as_str()).collect();
    let mut aliases: HashSet<String> = file
        .leases
        .iter()
        .map(|r| alias_of(&r.project, &r.id))
        .collect();
    aliases.extend(
        file.leases
            .iter()
            .filter_map(|r| r.ssh.as_ref().map(|s| s.host_alias.clone())),
    );
    for _ in 0..MAX_DRAWS {
        let drawn = (world.new_id)();
        // A draw that is not a normalized UUIDv4 is the random source's failure, not a collision.
        if agentspace_values::lease_id(&drawn).ok().as_deref() != Some(drawn.as_str()) {
            return Err(failed(
                Sub::Create,
                "A new lease ID could not be drawn. Nothing was recorded; try again.",
            ));
        }
        if !ids.contains(drawn.as_str()) && !aliases.contains(&alias_of(project, &drawn)) {
            return Ok(drawn);
        }
    }
    Err(failed(
        Sub::Create,
        "No lease ID whose host alias is free could be drawn. Nothing was recorded; try again.",
    ))
}

/// The record of a placed lease, with the driver's name (docs/state.md, The lease state file), or
/// the `unknown_project` failure when place did not know the project, of which no record is ever made
/// (driver.md, Place a lease; D191 U1; pin N2).
fn record_of(
    req: &Request,
    id: &str,
    now: i64,
    placed: Placed,
    driver: &str,
    disks_end: bool,
) -> Result<Record, LeaseError> {
    let mut record = Record {
        // Only `create` writes these two, once, in the record it appends (docs/state.md, What a
        // plan lease adds; pin P17).
        sized_for: req.plan.as_ref().map(|p| p.sized_for.clone()),
        plan: req.plan.as_ref().map(|p| p.document.clone()),
        // A board lease's alone (lease-api.md, What is recorded; pin P7).
        plan_source: req.plan.as_ref().and_then(|p| p.source.clone()),
        // Only `create` sets it, once; `renew` and `release` keep it as they read it
        // (docs/state.md, What a resident lease adds; D138 R2, pin P7).
        resident: req.resident,
        // The same for the GPU asked, whether or not the lease can be met (docs/state.md, What a GPU
        // lease adds; D206 G2).
        gpu: req.gpu.clone(),
        // The same for the class asked (docs/state.md, What a class lease adds; D206 G4c).
        class: req.class.clone(),
        // The same for the memory and the disks asked, a plan's lease, with the memory the plan asks for,
        // and a resident one included (docs/state.md, What a lease's memory and disks add; D217 M4).
        memory_gib: req.memory_gib,
        disks: req.disks.clone(),
        fast_scratch: req.fast_scratch,
        // The same for whom the host is for, and what it is for (docs/state.md, What `for` adds, D248,
        // and What a label adds, D210 Y9).
        for_project: req.for_project.clone(),
        label: req.label.clone(),
        id: id.to_owned(),
        project: req.project.clone(),
        state: String::new(),
        platform: req.platform.clone(),
        host: Some(req.host.clone()),
        profile: req.profile.clone(),
        size: req.size.clone(),
        ttl_seconds: i64::from(req.ttl_seconds),
        created_at: format_time(now),
        touched_at: Some(format_time(now)),
        disks_end,
        retain: Vec::new(),
        silent: false,
        continues: None,
        expires_at: None,
        released_at: None,
        ssh: None,
        reasons: None,
        driver: Some(driver.to_owned()),
    };
    match placed {
        Placed::Ready {
            host_alias,
            user,
            expires_at,
        } => {
            record.state = "ready".to_owned();
            record.expires_at = Some(format_time(expires_at));
            record.ssh = Some(Ssh { host_alias, user });
        }
        Placed::Pending => record.state = "pending".to_owned(),
        Placed::Unsatisfiable { reasons } => {
            record.state = "unsatisfiable".to_owned();
            record.reasons = Some(
                reasons
                    .into_iter()
                    .map(|r| Reason {
                        code: r.code.to_owned(),
                        message: r.message,
                    })
                    .collect(),
            );
        }
        Placed::UnknownProject => return Err(known_project::failure(&req.project)),
        Placed::InvalidHost { message } => return Err(host::invalid(message)),
    }
    Ok(record)
}

/// How the request was read, as `create` says it (lease-api.md, Output; D249 W5): the vCPUs and the memory
/// of the smallest machine that meets it, or `unknown` for a size that is none of ours, then its platform's
/// two parts and its GPU. The figures are the driver's ([`read_as`]), never restated here.
fn reading(req: &Request, host: &str) -> String {
    let asks = Asks {
        size: &req.size,
        gpu: req.gpu.as_deref(),
        class: req.class.as_deref(),
        memory_gib: req.memory_gib,
        fast_scratch: req.fast_scratch,
    };
    let (vcpus, memory) = match read_as(&req.platform, asks) {
        Some((vcpus, gib)) => (vcpus.to_string(), format!("{gib} GiB")),
        None => ("unknown".to_owned(), "unknown".to_owned()),
    };
    let (os, arch) = req.platform.split_once('/').unwrap_or((&req.platform, ""));
    let gpu = req.gpu.as_deref().unwrap_or("none");
    let scratch = match (req.fast_scratch, os) {
        (false, _) if req.gpu.is_some() => {
            " This GPU machine has its own NVMe disk at no extra cost. Add --ephemeral-local-nvme to use it."
        }
        (false, _) => "",
        (true, "windows") => " Fast scratch at S: is empty at every start of the host.",
        (true, _) => " Fast scratch at /data/fast-scratch is empty at every start of the host.",
    };
    format!(
        "That request is parsed as CPU: {vcpus}, mem: {memory}, OS: {os}, arch: {arch}, GPU: {gpu}.{host}{scratch}"
    )
}

/// Says how the request was read, unless `--quiet` is given, and returns when the lease is to be made
/// (lease-api.md, Output; D249 W5 to W9). It is, when the line names its platform and its size, a plan being
/// a size, or has a yes, `--yes` or `--force`. Otherwise it asks where somebody can answer, and anywhere else,
/// `--quiet` included, it asks nothing, waits for nothing and fails with the line in its error.
fn confirm(
    cmd: &ParsedCommand,
    world: &World<'_>,
    req: &Request,
    host: &str,
) -> Result<(), LeaseError> {
    let has = |name: &str| flag(cmd, name).is_some();
    let no_platform = !has("platform");
    let no_size = !has("size") && req.plan.is_none();
    let quiet = has(QUIET);
    let line = reading(req, host);
    if has(YES) || has(FORCE) || !(no_platform || no_size) {
        if !quiet {
            // A line that cannot be written is lost, as a warning is: the lease is made all the same.
            let _ = world.talk.say(&format!("{line}\n"));
        }
        return Ok(());
    }
    let refused = |first: &str| {
        let (missing, field) = match (no_platform, no_size) {
            (true, true) => ("no --platform and no --size", "platform"),
            (true, false) => ("no --platform", "platform"),
            _ => ("no --size", "size"),
        };
        // Its size cannot be named there: `--resident` takes xs or m, and that platform neither.
        let advice = if req.resident && req.platform == WINDOWS {
            ", which a resident lease on windows/amd64 does not take: add --yes to take it as parsed."
        } else {
            ": name what it needs, or add --yes to take it as parsed."
        };
        LeaseError {
            code: ErrorCode::Usage,
            message: format!(
                "{first} {line} It names {missing}{advice} Run 'agentspace lease create --help'."
            ),
            field: Some(field.to_owned()),
            lease_id: None,
            state: None,
        }
    };
    if quiet || !world.talk.at_console() {
        return Err(refused("No lease was made."));
    }
    // A question that could not be written was not asked, so nothing is read for it.
    let asked = world.talk.say(&format!("{line} Continue? Y/n "));
    let answer = asked.ok().and_then(|()| world.talk.answer());
    if answer.as_deref().is_some_and(is_yes) {
        return Ok(());
    }
    if answer.is_none() {
        // Nobody ended the question's line, and the error document starts on one of its own.
        let _ = world.talk.say("\n");
    }
    Err(refused("No lease was made, as you answered."))
}

/// Whether an answer to `Continue? Y/n` is a yes: nothing, `y` or `yes`, trimmed, in any case.
fn is_yes(answer: &str) -> bool {
    ["", "y", "yes"]
        .iter()
        .any(|yes| answer.trim().eq_ignore_ascii_case(yes))
}

/// `create`: the values, then what it says of them ([`confirm`]), then the state folder (or no home), then
/// whether the project is known, then the sign-in, then the records under the lock, then a driver, then the
/// context (or no home), then an ID, the place, the record, its document, and the write.
///
/// A plan that no size holds goes the same way up to the place, which it never reaches: in its
/// stead the CLI checks that the lease's way to reach its host is installed, as the place would,
/// and answers `plan_too_large` itself (lease-api.md, `create`; D75, D81; pins P26 and P32).
pub fn create(cmd: &ParsedCommand, world: &World<'_>) -> Result<Value, LeaseError> {
    let localswim = Localswim {
        files: &StdFiles,
        unprotect: &DpapiUnprotect,
    };
    create_with(cmd, world, &localswim)
}

/// `create`, with the board read given: the real one from [`create`], a stand-in in a unit test.
///
/// With `--wait` (D153 F2), once the create is done as without it and the lease state lock is let
/// go, a `pending` answer is polled as `get --wait` polls it, its bound counted from the command's
/// start, which is read only when `--wait` is given; any other answer, or a failure, returns at
/// once. A wait whose sign-in expires gives the lease up ([`give_up`]).
pub(crate) fn create_with(
    cmd: &ParsedCommand,
    world: &World<'_>,
    reader: &dyn EpicReader,
) -> Result<Value, LeaseError> {
    let begun = flag(cmd, WAIT).map(|_| (world.now)());
    let (mut doc, checked, disks_end) = create_once(cmd, world, reader)?;
    if let (Some(begun), Some(checked)) = (begun, checked)
        && doc["state"] == "pending"
        && let Some(id) = doc["id"].as_str()
    {
        let wait = Wait {
            begun,
            bound: wait_bound(world),
            checked,
            expired: &|| give_up(id, world, cmd),
        };
        let paths = paths(world)?;
        let dir = state_dir(&paths, Sub::Create)?;
        let now = (world.now)();
        doc = show(world, &paths, dir, id, now, Some(&wait), cmd)?;
    }
    super::disk_notice::notice(disks_end, &doc);
    Ok(doc)
}

/// Ends a `create --wait` whose sign-in expired while it waited: its lease `id` is released as
/// `release` does it, one that has become `ready` by then included, since nobody could reach it, and
/// the failure says so, or that the release failed and what releases it. A lease that has become
/// `unsatisfiable` has nothing to release, and is the command's answer, as the wait's next read would
/// have made it (lease-api.md, The sign-in check; the architect's pin P6). Whatever the release
/// warned of is dropped with the failure, whose error document is the last line of stderr.
fn give_up(id: &str, world: &World<'_>, cmd: &ParsedCommand) -> Result<Value, LeaseError> {
    let outcome = match release_id(id, world, cmd) {
        Ok(doc) if doc.get("state").and_then(Value::as_str) == Some("unsatisfiable") => {
            return Ok(doc);
        }
        Ok(_) => format!("Lease {id} was released."),
        Err(e) if e.field.as_deref() == Some("yes") => format!(
            "Lease {id} was kept because releasing it would stop this host. To stop it, run 'agentspace lease release {id} --yes'."
        ),
        Err(_) => format!(
            "Lease {id} could not be released; release it with 'agentspace lease release {id}'."
        ),
    };
    Err(sign_in::failure(Sub::Create, &outcome))
}

/// The observed source size supplies an omitted GiB before a limit or a placement is judged.
/// No AWS call runs here. A pending restore reserves the name until the run has finished it,
/// including against a plain request that would otherwise create an empty disk first.
fn resolve_copies(
    disks: &mut [Disk],
    requested: &[Disk],
    seen: &agentspace_driver_api::Observation,
    file: &StateFile,
    key: &HostKey,
    now: i64,
) -> Result<(), LeaseError> {
    let refused = |message: &str| LeaseError {
        code: ErrorCode::InvalidValue,
        message: message.to_owned(),
        field: Some("disk".to_owned()),
        lease_id: None,
        state: None,
    };
    for (disk, ask) in disks.iter_mut().zip(requested) {
        let claimed = file.leases.iter().any(|lease| {
            agentspace_hosts::lease_on_host(lease, key)
                && agentspace_state::is_live(lease, now)
                && lease.disks.iter().any(|other| {
                    other.name == disk.name
                        && (ask.from.is_some()
                            || (lease.state == "pending" && other.from.is_some()))
                })
        });
        if claimed {
            return Err(refused(
                "A lease on this host already reserves that disk. Choose a new name or wait for the restore to finish.",
            ));
        }
        let Some(id) = &ask.from else {
            continue;
        };
        let Some((_, size)) = seen.copies.iter().find(|(source, _)| source == id) else {
            return Err(failed(
                Sub::Create,
                "The size of the requested copy could not be checked. No lease was made.",
            ));
        };
        let size = *size.as_ref().map_err(|why| refused(why))?;
        if seen.disks.iter().any(|existing| {
            existing.host == key.host
                && existing.platform == key.platform
                && (existing.name == disk.name || existing.new_name.as_ref() == Some(&disk.name))
        }) {
            return Err(refused(
                "This host already has a disk of that name. A copy requires a new disk.",
            ));
        }
        if ask.gib != 0 && ask.gib < size {
            return Err(refused(
                "The requested disk is smaller than its copy. Ask for at least the copied size.",
            ));
        }
        disk.gib = ask.gib.max(size);
        agentspace_values::check_disk_gib(&key.platform, disk.gib)
            .map_err(|_| refused("The copy is too large for a disk on this platform."))?;
    }
    Ok(())
}

/// The initial document, when the sign-in check ended (only with `--wait`),
/// and the disk terms recorded for this lease.
fn create_once(
    cmd: &ParsedCommand,
    world: &World<'_>,
    reader: &dyn EpicReader,
) -> Result<(Value, Option<i64>, bool), LeaseError> {
    let mut req = request(cmd, world, reader)?;
    let key = HostKey::named(&req.project, &req.platform, &req.host);
    // A read for the first line is advisory. A folder error still comes
    // after confirmation, and placement checks the registry under its lock.
    let paths = paths(world);
    let registry = paths.as_ref().ok().and_then(host::registry);
    confirm(
        cmd,
        world,
        &req,
        &host::description(registry.as_ref(), &key),
    )?;
    let paths = paths?;
    let dir = state_dir(&paths, Sub::Create)?;
    if let Some(message) = registry
        .as_ref()
        .and_then(|hosts| agentspace_driver_ec2::host_conflict(hosts, &key))
    {
        return Err(conflict(cmd, message));
    }
    known_project::check(world, &paths, &req.project, &req.platform, Some(&req.host))?;
    sign_in::check(world, &paths, Sub::Create, "No lease was made.")?;
    let checked = flag(cmd, WAIT).map(|_| (world.now)());
    let requested = req.disks.clone();
    let mut disks: Vec<DiskAsked<'_>> = requested
        .iter()
        .map(|d| DiskAsked {
            name: &d.name,
            from: d.from.as_deref(),
            gib: d.gib,
        })
        .collect();
    let restoring = requested.iter().any(|d| d.from.is_some());
    let mut retried = false;
    let (held, now, file, driver, ctx, id, placed) = loop {
        // The first read is advisory. The driver checks its identity under the registry lock.
        let seen = match (world.drivers.first(), paths.home()) {
            (Some(driver), Some(home)) if restoring || req.plan.as_ref().is_none_or(|p| p.fits) => {
                driver
                    .observe(
                        &ObserveRequest {
                            home,
                            state_dir: dir,
                            project: &req.project,
                            platform: &req.platform,
                            host: Some(&req.host),
                            disks: &disks,
                            resize_type: None,
                        },
                        world.var,
                    )
                    .map_err(|f| driver_failure(cmd, &f))?
            }
            _ => agentspace_driver_api::Observation::default(),
        };
        let held = lock(dir).map_err(store_error)?;
        // The clock is read once the lock is held, never before a wait on it.
        let now = (world.now)();
        let file = read(dir).map_err(store_error)?;
        host::check_live(&file.leases, now, &key)?;
        resolve_copies(&mut req.disks, &requested, &seen, &file, &key, now)?;
        for (ask, resolved) in disks.iter_mut().zip(&req.disks) {
            ask.gib = resolved.gib;
        }
        // driver.md, Failure: "A CLI with no driver MUST fail `create` with `internal`, in words that
        // name no driver" (lease-api.md, Messages, "No driver"). Which driver of several places a
        // lease is driver.md Q2's; the first is asked.
        let Some(driver) = world.drivers.first().map(|d| d.as_ref()) else {
            return Err(failed(
                Sub::Create,
                "No lease driver is available. Nothing was recorded.",
            ));
        };
        let ctx = context(world, &paths, Sub::Create, Purpose::Place)?;
        let id = draw_id(world, &file, &req.project)?;
        let placed = match req.plan.as_ref().filter(|p| !p.fits) {
            // No driver is asked to place it, so no driver sees a size the plan does not fit (D81).
            Some(planned) => {
                transport_is_installed(&ctx)?;
                Some(Placed::Unsatisfiable {
                    reasons: vec![planned.too_large()],
                })
            }
            None => driver
                .place_observed(
                    &ctx,
                    &PlaceRequest {
                        id: &id,
                        project: &req.project,
                        platform: &req.platform,
                        host: Some(&req.host),
                        profile: &req.profile,
                        size: &req.size,
                        ttl_seconds: req.ttl_seconds,
                        gpu: req.gpu.as_deref(),
                        class: req.class.as_deref(),
                        memory_gib: req.memory_gib,
                        disks: &disks,
                        fast_scratch: req.fast_scratch,
                    },
                    &seen,
                )
                .map_err(|f| driver_failure(cmd, &f))?,
        };
        if let Some(placed) = placed {
            break (held, now, file, driver, ctx, id, placed);
        }
        if retried {
            return Err(failed(
                Sub::Create,
                "The host changed during placement. No lease was made. Try again.",
            ));
        }
        retried = true;
    };
    // A plan that does not fit and an unsupported request can both skip
    // the driver's registry lock. A name taken during sign-in still wins.
    if matches!(placed, Placed::Unsatisfiable { .. })
        && let Some(message) = host::registry(&paths)
            .as_ref()
            .and_then(|hosts| agentspace_driver_ec2::host_conflict(hosts, &key))
    {
        return Err(conflict(cmd, message));
    }
    if let Placed::InvalidHost { message } = placed {
        return Err(conflict(cmd, message));
    }
    let ready = matches!(placed, Placed::Ready { .. });
    // Read under the lease lock. Only an explicit opt-in authorizes a future
    // deletion. Older hosts may have no entry at all (D265 H4, H19).
    let disks_end = agentspace_hosts::read_projects(&ctx.home).is_ok_and(|list| {
        list.projects
            .iter()
            .any(|p| p.name == req.project && p.disks_end)
    });
    let record = record_of(&req, &id, now, placed, driver.name(), disks_end)?;
    let doc = lease_document(&record, now);
    let undo = Undo {
        forwarded: cmd.asked_by.is_some(),
        driver,
        ctx: &ctx,
        id: &id,
        project: &req.project,
        host: &req.host,
        platform: &req.platform,
        ready,
    };
    let mut next = file;
    let reversed = super::release_disks::protect(&mut next.leases, &key, now);
    let mut record = record;
    let disks_end = disks_end && !reversed;
    record.disks_end = disks_end;
    next.leases.push(record);
    // The records' own check comes first, so a result they refuse is "the change is not valid"
    // (driver.md, Place a lease); then the document's, before anything is written.
    if let Err(NotValid(why)) = serialize(&next) {
        return Err(undo.run(&why));
    }
    if !lease_document_is_valid(&doc) {
        return Err(undo.run("the lease's document is not valid"));
    }
    record_it(dir, &next, &held, &undo)?;
    if reversed {
        super::release_disks::clock_notice(world);
    }
    // From v1.0-T00, still under the lock and once the record of a `ready` lease is written: the
    // project's stable alias for the lease's platform, whose failure fails no `create`
    // (docs/state.md, Creation, in order, and "A project's stable alias", Its writers, 1; D118).
    if ready && let Some(record) = next.leases.last() {
        keep_stable(
            Sub::Create,
            cmd.asked_by.is_some(),
            paths.home(),
            Some(&ctx.ssh_dir),
            &next.leases,
            record,
            now,
        );
    }
    drop(held);
    // With the lock let go, since the call can take seconds (D210 Y4). Its failure fails no `create`.
    if ready && let Some(record) = next.leases.last() {
        name_host(world, &paths, dir, record);
    }
    Ok((doc, checked, disks_end))
}

/// The check of the lease's way to reach its host that a place makes before it issues anything,
/// made for a `plan_too_large` lease, which no place is asked for, "so a `plan_too_large` answer
/// still means the install is sound" (lease-api.md, `create`, pin P32): with no
/// `AGENTSPACE_PROXY_COMMAND`, agentspace's ProxyCommand program MUST be found beside this program
/// (docs/state.md, The alias file), or `create` fails with lease-api.md's "Way to reach the host
/// not found" and records nothing.
fn transport_is_installed(ctx: &Context) -> Result<(), LeaseError> {
    if ctx.proxy_override.is_some() || agentspace_alias::find_proxy_program(&ctx.own_exe).is_some()
    {
        return Ok(());
    }
    Err(failed(
        Sub::Create,
        "The lease's way to reach its host cannot be found: agentspace's ProxyCommand program is \
         not installed beside this program. No lease was recorded.",
    ))
}

fn record_it(
    dir: &std::path::Path,
    next: &StateFile,
    held: &LockGuard,
    undo: &Undo<'_>,
) -> Result<(), LeaseError> {
    write(dir, next, held).map_err(|e| undo.run(unwritable_why(&e)))
}

/// What a `create` that placed a lease and then could not record it does: a `ready` lease is
/// released again through its driver, and the first failure is reported, naming what that release
/// left (lease-api.md, Concurrency and atomicity; driver.md, Ordering and concurrency, gap FA-02).
struct Undo<'a> {
    forwarded: bool,
    driver: &'a dyn Driver,
    ctx: &'a Context,
    id: &'a str,
    project: &'a str,
    host: &'a str,
    platform: &'a str,
    ready: bool,
}

impl Undo<'_> {
    /// Undoes the place and returns the failure to report. Its wording is lease-api.md's Messages
    /// table: "Records unwritable" for a lease that was not ready, and "Records unwritable after a
    /// ready place (`create`)", its undo leaving nothing or leaving files, for a ready one
    /// (architect, 2026-11-19).
    fn run(&self, why: &str) -> LeaseError {
        let first = format!("The lease records could not be written: {why}.");
        let plain = || LeaseError::internal(format!("{first} Nothing was changed."));
        if !self.ready {
            // Nothing was issued for a pending or unsatisfiable lease, so nothing is undone.
            return plain();
        }
        let lease = LeaseRef {
            id: self.id,
            project: self.project,
            platform: self.platform,
            host: Some(self.host),
        };
        let tail = match self.driver.release(self.ctx, &lease) {
            // lease-api.md's "Records unwritable after a ready place (`create`), its undo leaving
            // nothing" row: never "Nothing was changed", since the Include line, a backup and
            // agentspace.d MAY stay (architect, 2026-11-19, bfb9a1b).
            Ok(()) => "No lease was recorded.".to_owned(),
            Err(f) if self.forwarded || f.leftovers.is_empty() => {
                "No lease was recorded, but some of the lease's files could not be removed."
                    .to_owned()
            }
            Err(f) => format!(
                "No lease was recorded, and these could not be removed: {}.",
                escape_controls(&f.leftovers.join(", "))
            ),
        };
        failed(Sub::Create, &format!("{first} {tail}"))
    }
}

fn conflict(cmd: &ParsedCommand, message: String) -> LeaseError {
    host::invalid(if cmd.asked_by.is_some() {
        "This name is taken. Choose another host name.".to_owned()
    } else {
        message
    })
}
