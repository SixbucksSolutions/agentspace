//! agentspace-state (docs/decisions.md, D38).
//!
//! The lease state file: its model, schema checks and bytes, and its place on the disk: the
//! folders (docs/state.md, The home folder), the lease state lock and the atomic replace; and live
//! leases, a project's last lease end and its horizon (docs/state.md, Live leases and the lease
//! horizon; D56, D63). From v1.11 also the regions file, `regions.json`: the current region and
//! each region's network, its one reader and its one writer (docs/state.md, The regions file;
//! D183 R3, D184 L4). RFC 2119 keywords in this crate's comments, and the capitals are
//! load-bearing.
//!
//! A library crate: it never writes to stdout or stderr. The Windows half is behind `cfg(windows)`;
//! on any other system the same interface builds with std's nearest equivalents, which are not the
//! contract's (state.md, D8).

#![deny(unsafe_code)]

mod atomic;
mod echo;
mod ends;
mod github;
#[cfg(windows)]
mod github_windows;
mod live;
mod paths;
mod present;
mod regions;
mod schemas;
mod store;
mod sys;
mod tailscale;
mod time;
mod unwritten;

use serde::de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::fmt;

pub use atomic::{WriteFailure, write_atomically, write_atomically_within};
pub use echo::{EchoStays, StdinConsole, SystemConsole, Unseen, with_stdin_echo_off};
pub use ends::{DisplayEnd, Ends, display_end, end_needs_clock, ends, ends_before_run};
pub use github::{
    GithubToken, StateFailure, github_token, github_token_path, is_github_token,
    remove_github_token, store_github_token,
};
pub use live::{is_live, last_lease_end, lease_end, lease_horizon, live_count};
pub use paths::{Paths, resolve_paths};
pub use present::{is_there, open_state, read_state};
pub use regions::{
    DEFAULT_CURRENT, Network, Regions, RegionsFailure, Subnet, is_region, is_subnet_id, is_vpc_id,
    is_zone_of, read_regions, regions_path, write_regions,
};
pub use store::{LockGuard, StoreError, lock, read, write};
pub use tailscale::{
    TailscaleClient, TailscaleFailure, is_tailscale_client_secret, remove_tailscale_client,
    store_tailscale_client, tailscale_client, tailscale_client_path,
};
pub use time::{format_time, now, parse_time};
pub use unwritten::{Unwritten, system_code, with_system_code};

/// One lease's `ssh` object.
#[derive(Debug, Clone, PartialEq)]
pub struct Ssh {
    pub host_alias: String,
    pub user: String,
}

/// One reason an unsatisfiable lease cannot be met.
#[derive(Debug, Clone, PartialEq)]
pub struct Reason {
    pub code: String,
    pub message: String,
}

/// One record of the lease state file, with the state as stored.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub id: String,
    pub project: String,
    /// The requested hostname. An absent member identifies the platform's default host (D259 H5).
    pub host: Option<String>,
    pub state: String,
    pub platform: String,
    pub profile: String,
    pub size: String,
    pub ttl_seconds: i64,
    pub created_at: String,
    pub expires_at: Option<String>,
    pub released_at: Option<String>,
    pub ssh: Option<Ssh>,
    pub reasons: Option<Vec<Reason>>,
    pub driver: Option<String>,
    /// What a lease created with `--plan` was sized for (docs/state.md, What a plan lease adds;
    /// D75, D81). Stored after `size`, and printed there in the lease document.
    pub sized_for: Option<SizedFor>,
    /// The plan document a lease was created with, as parsed (docs/state.md, What a plan lease
    /// adds; D74, D81). Stored last, after `driver`, and never in any output (pin P25).
    pub plan: Option<serde_json::Value>,
    /// Where a board lease's plan came from: the board, the ticket and the card's revision read
    /// (docs/state.md; D86, D89). Stored after `plan` (pin P25), and never in any output.
    pub plan_source: Option<PlanSource>,
    /// Whether the lease was created with `create --resident` (docs/state.md, What a resident lease
    /// adds; D138 R2). Stored, and printed in the lease document, as `"resident":true` right after
    /// `size` and `sized_for`, and left out when false, never written `false`, so a record written
    /// before v1.2 reads as `false` and is written back byte for byte. Only `create` sets it.
    pub resident: bool,
    /// The GPU model the lease was asked with, from `create --gpu` (docs/state.md, What a GPU lease
    /// adds; D206 G1, G2): `l4` or `l40s`. Stored, and printed in the lease document, right after
    /// `size`, and left out when none was asked, so a record written before v1.15 reads as `None` and
    /// is written back byte for byte. Only `create` sets it, and it says what was asked, not that the
    /// lease could be met. A program older than v1.15 refuses a file that holds it.
    pub gpu: Option<String>,
    /// The class the lease was asked with, from `create --class` (docs/state.md, What a class lease
    /// adds; D206 G4c, G4f): `c`, `m` or `r`. Stored, and printed in the lease document, right after
    /// `size`, and left out when none was asked, `m` never filled in, so a record written before it was
    /// built reads as `None` and is written back byte for byte. Only `create` sets it, never beside `gpu`. A program
    /// that does not know it refuses a file that holds it.
    pub class: Option<String>,
    /// The memory the lease was asked with, in GiB, from `create --memory` or its plan, the larger of the two
    /// (docs/state.md, What a lease's memory and disks add; D217 M2, M4): 1 to 65536. Stored, and printed in the lease document, right after
    /// `size`, `sized_for`, `resident`, `gpu` and `class`, on a plan's lease and a resident one too, and
    /// left out when none was asked, so a record written before v1.16 reads as `None` and is written back
    /// byte for byte. Only `create` sets it, never beside `class`, and it says what was asked, not that
    /// the lease could be met. A program older than v1.16 refuses a file that holds it.
    pub memory_gib: Option<u32>,
    /// The disks the lease was asked with, from `create --disk`, in the order they were given
    /// (docs/state.md, What a lease's memory and disks add; D217 K1, D219 N1): 1 to 4, each name once.
    /// Stored, and printed in the lease document, right after `memory_gib`, and left out when there is
    /// none. All else is as for `memory_gib`.
    pub disks: Vec<Disk>,
    /// Whether the lease asked for the machine's own disk (D257 F2). Only a request for it
    /// adds `fast_scratch` to the record and document, after `disks` and before `for`.
    pub fast_scratch: bool,
    /// The project the lease's host is for, from `create --for` (docs/state.md, What `for` adds; D248): a
    /// project name, which need not be in the project list. The member is `for`. Stored, and printed in
    /// the lease document, right before `label`. All else is as for `label`.
    pub for_project: Option<String>,
    /// What the lease's host is for, from `create --label` (docs/state.md, What a label adds; D210 Y9,
    /// D248): a ticket, `#` and at least four digits, alone or with `-` and a word behind it, or a
    /// keyword. Stored, and printed in the lease document,
    /// right before `ttl_seconds`, on a lease of any kind, and left out when none was given, so a record
    /// written before it was built reads as `None` and is written back byte for byte. Only `create` sets
    /// it. A program that does not know it refuses a file that holds it.
    pub label: Option<String>,
    /// The lease's recorded proof of life (docs/state.md, What a recorded touch adds; D153 F11,
    /// D156 T10): a UTC time in the record's time form, stored right after `created_at`, in the
    /// lease state file alone and never in the lease document or any other output. A record without
    /// it reads as `None`, which a reader takes as its `created_at`, and is written back without it,
    /// byte for byte.
    pub touched_at: Option<String>,
    /// Whether the project had opted into ending its disks when this lease was made (D265 H4).
    pub disks_end: bool,
    /// Disk names kept by an explicit release, in the order recorded.
    pub retain: Vec<String>,
    /// Whether the keeper released the lease for lack of proof of life.
    pub silent: bool,
    /// The lease this one replaced in a resize (D266 P6).
    pub continues: Option<String>,
}

/// One disk a lease was asked with (docs/state.md, What a lease's memory and disks add; D219 N1). A record
/// made before v1.17 can hold the speed that was asked for then: it is kept, stored and printed as it is,
/// and **no program acts on it** (D230 X4). Every other record holds none, and a speed that is `None` is
/// stored and printed as no member at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    /// The disk's name, in lower case, or on a Windows platform its letter, in upper case.
    pub name: String,
    pub gib: i32,
    /// The snapshot explicitly requested for a new disk (D261 G9).
    pub from: Option<String>,
    /// Of a record made before v1.17 alone.
    pub iops: Option<i32>,
    /// MiB/s, of a record made before v1.17 alone.
    pub mbps: Option<i32>,
}

/// A board lease's `plan_source` (docs/state.md; D86, D89; architect, 2026-11-25, for v0.11-T01,
/// pin P7): the normalized board ID, the epic's ticket and the card's revision as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanSource {
    pub board: String,
    pub ticket: u64,
    pub revision: u64,
}

/// A lease record's `sized_for`: the plan's name when it has one, its busiest turn, and that
/// turn's agents at once, its dev lead counted (docs/lease-api.md, Fields; D75, D81).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SizedFor {
    pub plan: Option<String>,
    pub turn: String,
    pub agents: u32,
}

/// The lease state file. Its `version` is always 0.
#[derive(Debug, Clone, PartialEq)]
pub struct StateFile {
    pub leases: Vec<Record>,
}

/// Why a file is not valid or cannot be written: the `<why>` of lease-api.md's "Records
/// unreadable" or "Records unwritable" message.
#[derive(Debug, Clone, PartialEq)]
pub struct NotValid(pub String);

/// Which output document is being checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputKind {
    Lease,
    LeaseList,
    Error,
    /// `project create`'s document, from v1.13 (D191 P1 to P7).
    ProjectCreate,
    ProjectLimits,
    ProjectDisks,
    ProjectShow,

    CopyMake,
    CopyList,
    CopyDelete,
}

/// The `<why>` of a file that does not validate (lease-api.md, "Records unreadable").
const WHY_FILE: &str = "the state file is not valid";
/// The `<why>` of a change that would not validate (lease-api.md, "Records unwritable").
const WHY_CHANGE: &str = "the change is not valid";
/// The `<why>` of a change that would repeat an ID (lease-api.md, "Records unwritable").
const WHY_REPEAT: &str = "two records share an ID";

fn not_valid(why: &str) -> NotValid {
    NotValid(why.to_string())
}

fn text(o: &Map<String, Value>, key: &str) -> Option<String> {
    o.get(key)?.as_str().map(str::to_string)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "The cast stops at the ends of an i64, and only a whole number of at most 2^53 - 1 is given back"
)]
fn integer(v: &Value) -> Option<i64> {
    if let Some(n) = v.as_i64() {
        return Some(n);
    }
    // A schema's "integer" also accepts 3600.0, up to plan_source's largest, 9007199254740991.0,
    // which an f64 holds exactly.
    let f = v.as_f64()?;
    (f.fract() == 0.0 && f.abs() <= 9_007_199_254_740_991.0).then_some(f as i64)
}

/// A stored `sized_for` (state.md, What a plan lease adds). `plan` is absent when the plan had no
/// name; a `null` there, which the schema refuses, is read as nothing here rather than accepted.
fn sized_for_from(v: &Value) -> Option<SizedFor> {
    let o = v.as_object()?;
    let plan = match o.get("plan") {
        None => None,
        Some(p) => Some(p.as_str()?.to_string()),
    };
    Some(SizedFor {
        plan,
        turn: text(o, "turn")?,
        agents: u32::try_from(integer(o.get("agents")?)?).ok()?,
    })
}

/// A stored `plan_source` (state.md, What a plan lease adds): the board's ID, the ticket and the
/// revision, all three required. The schema checks their bounds before a record is read or
/// written; a member out of form, which it refuses, is read as nothing here rather than accepted.
fn plan_source_from(v: &Value) -> Option<PlanSource> {
    let o = v.as_object()?;
    Some(PlanSource {
        board: text(o, "board")?,
        ticket: u64::try_from(integer(o.get("ticket")?)?).ok()?,
        revision: u64::try_from(integer(o.get("revision")?)?).ok()?,
    })
}

/// `plan_source` as it is stored: `board`, `ticket` and `revision`, in state.md's order, the two
/// numbers as digits alone.
fn plan_source_value(s: &PlanSource) -> Value {
    let mut m = Map::new();
    m.insert("board".into(), s.board.clone().into());
    m.insert("ticket".into(), s.ticket.into());
    m.insert("revision".into(), s.revision.into());
    Value::Object(m)
}

/// A stored disk. The schema checks each figure before a record is read or written; a member out of form,
/// a `null` among them, is read as nothing here rather than accepted.
fn disk_from(v: &Value) -> Option<Disk> {
    let o = v.as_object()?;
    let figure = |v: &Value| i32::try_from(integer(v)?).ok();
    let optional = |key: &str| match o.get(key) {
        None => Some(None),
        Some(v) => figure(v).map(Some),
    };
    Some(Disk {
        name: text(o, "name")?,
        gib: figure(o.get("gib")?)?,
        from: match o.get("from") {
            Some(v) => Some(v.as_str()?.to_owned()),
            None => None,
        },
        iops: optional("iops")?,
        mbps: optional("mbps")?,
    })
}

/// The disks as the record stores them and the lease document prints them: `name`, `gib`, `iops` and
/// `mbps`, in lease-api.md's order (Fields), the last two of a record made before v1.17 alone (D230 X4).
fn disks_value(disks: &[Disk]) -> Value {
    let one = |d: &Disk| {
        let mut m = Map::new();
        m.insert("name".into(), d.name.clone().into());
        m.insert("gib".into(), d.gib.into());
        if let Some(id) = &d.from {
            m.insert("from".into(), id.clone().into());
        }
        if let Some(n) = d.iops {
            m.insert("iops".into(), n.into());
        }
        if let Some(n) = d.mbps {
            m.insert("mbps".into(), n.into());
        }
        Value::Object(m)
    };
    Value::Array(disks.iter().map(one).collect())
}

/// `sized_for` as the lease document prints it: `plan`, `turn` and `agents`, in lease-api.md's
/// order (Fields), with `plan` left out when the plan had no name, never written as `null`.
fn sized_for_value(s: &SizedFor) -> Value {
    let mut m = Map::new();
    if let Some(p) = &s.plan {
        m.insert("plan".into(), p.clone().into());
    }
    m.insert("turn".into(), s.turn.clone().into());
    m.insert("agents".into(), s.agents.into());
    Value::Object(m)
}

fn record_from(v: &Value) -> Option<Record> {
    let o = v.as_object()?;
    let ssh = match o.get("ssh") {
        None => None,
        Some(s) => {
            let s = s.as_object()?;
            Some(Ssh {
                host_alias: text(s, "host_alias")?,
                user: text(s, "user")?,
            })
        }
    };
    let reasons = match o.get("reasons") {
        None => None,
        Some(list) => {
            let mut out = Vec::new();
            for r in list.as_array()? {
                let r = r.as_object()?;
                out.push(Reason {
                    code: text(r, "code")?,
                    message: text(r, "message")?,
                });
            }
            Some(out)
        }
    };
    let optional = |key: &str| match o.get(key) {
        None => Some(None),
        Some(v) => v.as_str().map(|s| Some(s.to_string())),
    };
    let sized_for = match o.get("sized_for") {
        None => None,
        Some(s) => Some(sized_for_from(s)?),
    };
    // The schema refuses a `null` plan, so a present member is always the plan itself.
    let plan = o.get("plan").cloned();
    // The schema refuses a `null` plan_source too, so a present member is always the source itself.
    let plan_source = match o.get("plan_source") {
        None => None,
        Some(p) => Some(plan_source_from(p)?),
    };
    // The schema allows `resident` only as `true`; anything else, which it refuses, is read as
    // nothing here rather than accepted.
    let resident = match o.get("resident") {
        None => false,
        Some(v) => {
            if v.as_bool()? {
                true
            } else {
                return None;
            }
        }
    };
    let memory_gib = match o.get("memory_gib") {
        None => None,
        Some(n) => Some(u32::try_from(integer(n)?).ok()?),
    };
    // The schema refuses an empty list, which would be written back as no member at all.
    let disks = match o.get("disks") {
        None => Vec::new(),
        Some(list) => list
            .as_array()?
            .iter()
            .map(disk_from)
            .collect::<Option<Vec<_>>>()?,
    };
    let retain = match o.get("retain") {
        None => Vec::new(),
        Some(names) => names
            .as_array()?
            .iter()
            .map(|name| name.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()?,
    };
    // The schema admits each flag only as true, and omission always means false.
    Some(Record {
        disks_end: o.contains_key("disks_end"),
        retain,
        silent: o.contains_key("silent"),
        continues: optional("continues")?,
        sized_for,
        plan,
        plan_source,
        resident,
        gpu: optional("gpu")?,
        class: optional("class")?,
        memory_gib,
        disks,
        fast_scratch: match o.get("fast_scratch") {
            None => false,
            Some(Value::Bool(true)) => true,
            Some(_) => return None,
        },
        for_project: optional("for")?,
        label: optional("label")?,
        id: text(o, "id")?,
        project: text(o, "project")?,
        host: optional("host")?,
        state: text(o, "state")?,
        platform: text(o, "platform")?,
        profile: text(o, "profile")?,
        size: text(o, "size")?,
        ttl_seconds: integer(o.get("ttl_seconds")?)?,
        created_at: text(o, "created_at")?,
        touched_at: optional("touched_at")?,
        expires_at: optional("expires_at")?,
        released_at: optional("released_at")?,
        ssh,
        reasons,
        driver: optional("driver")?,
    })
}

/// The members of a record that a lease document shares, as stored, in lease-api.md's order
/// (Fields): `host` right after `project` when given (D259 H2), `sized_for` right after `size`,
/// then `resident` on a resident lease alone (D138 R2),
/// or `gpu` on a GPU lease alone (D206 G2), or `class` on a class lease alone (D206 G4c), and then
/// `memory_gib` and `disks` (D217), `fast_scratch` (D257), `for` (D248) and `label` (D210 Y9), each on any lease that has it.
/// `driver`, `plan` and `plan_source` are never among them (D1; pin P25).
fn base_members(r: &Record) -> Map<String, Value> {
    let mut o = Map::new();
    o.insert("id".into(), r.id.clone().into());
    o.insert("project".into(), r.project.clone().into());
    if let Some(host) = &r.host {
        o.insert("host".into(), host.clone().into());
    }
    o.insert("state".into(), r.state.clone().into());
    o.insert("platform".into(), r.platform.clone().into());
    o.insert("profile".into(), r.profile.clone().into());
    o.insert("size".into(), r.size.clone().into());
    if let Some(s) = &r.sized_for {
        o.insert("sized_for".into(), sized_for_value(s));
    }
    if r.resident {
        o.insert("resident".into(), true.into());
    }
    if let Some(g) = &r.gpu {
        o.insert("gpu".into(), g.clone().into());
    }
    if let Some(c) = &r.class {
        o.insert("class".into(), c.clone().into());
    }
    if let Some(n) = r.memory_gib {
        o.insert("memory_gib".into(), n.into());
    }
    if !r.disks.is_empty() {
        o.insert("disks".into(), disks_value(&r.disks));
    }
    if r.fast_scratch {
        o.insert("fast_scratch".into(), true.into());
    }
    if let Some(p) = &r.for_project {
        o.insert("for".into(), p.clone().into());
    }
    if let Some(l) = &r.label {
        o.insert("label".into(), l.clone().into());
    }
    o.insert("ttl_seconds".into(), r.ttl_seconds.into());
    o.insert("created_at".into(), r.created_at.clone().into());
    if let Some(t) = &r.expires_at {
        o.insert("expires_at".into(), t.clone().into());
    }
    if let Some(t) = &r.released_at {
        o.insert("released_at".into(), t.clone().into());
    }
    if let Some(s) = &r.ssh {
        let mut m = Map::new();
        m.insert("host_alias".into(), s.host_alias.clone().into());
        m.insert("user".into(), s.user.clone().into());
        o.insert("ssh".into(), Value::Object(m));
    }
    if let Some(list) = &r.reasons {
        let items = list
            .iter()
            .map(|x| {
                let mut m = Map::new();
                m.insert("code".into(), x.code.clone().into());
                m.insert("message".into(), x.message.clone().into());
                Value::Object(m)
            })
            .collect();
        o.insert("reasons".into(), Value::Array(items));
    }
    o
}

/// The storage terms occur only in the state file, in this order (D266 P2).
fn disk_terms(r: &Record, mut member: impl FnMut(&str, Value)) {
    if r.disks_end {
        member("disks_end", Value::Bool(true));
    }
    if !r.retain.is_empty() {
        member("retain", Value::from(r.retain.clone()));
    }
    if r.silent {
        member("silent", Value::Bool(true));
    }
    if let Some(id) = &r.continues {
        member("continues", Value::from(id.as_str()));
    }
}

/// All members for the state schema. Only [`base_members`] reach a lease document.
fn record_value(r: &Record) -> Value {
    let mut o = base_members(r);
    disk_terms(r, |key, value| {
        o.insert(key.into(), value);
    });
    if let Some(t) = &r.touched_at {
        o.insert("touched_at".into(), t.clone().into());
    }
    if let Some(d) = &r.driver {
        o.insert("driver".into(), d.clone().into());
    }
    if let Some(p) = &r.plan {
        o.insert("plan".into(), p.clone());
    }
    if let Some(p) = &r.plan_source {
        o.insert("plan_source".into(), plan_source_value(p));
    }
    Value::Object(o)
}

/// Every time of a record names a real instant (state.md, gap FA-10).
fn times_are_real(r: &Record) -> bool {
    parse_time(&r.created_at).is_some()
        && r.touched_at
            .as_deref()
            .is_none_or(|t| parse_time(t).is_some())
        && r.expires_at
            .as_deref()
            .is_none_or(|t| parse_time(t).is_some())
        && r.released_at
            .as_deref()
            .is_none_or(|t| parse_time(t).is_some())
}

fn ids_repeat(leases: &[Record]) -> bool {
    let mut seen = HashSet::new();
    !leases.iter().all(|r| seen.insert(r.id.as_str()))
}

/// Whether one record names one of its disks twice (state.md, What a lease's memory and disks add), which
/// the schema cannot say of a name.
fn a_disk_repeats(leases: &[Record]) -> bool {
    leases.iter().any(|r| {
        let mut seen = HashSet::new();
        !r.disks.iter().all(|d| seen.insert(d.name.as_str()))
    })
}

/// A pass over a JSON text that fails on an object naming one member twice, at any depth. A JSON
/// parser keeps one of the two values silently, so this check MUST run beside it (state.md, The
/// lease state file). Member names are compared after their escapes are decoded. Nesting deeper
/// than serde_json's recursion limit is an error, not a stack overflow.
struct NoRepeatedMember;

impl<'de> DeserializeSeed<'de> for NoRepeatedMember {
    type Value = ();

    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for NoRepeatedMember {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }

    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        Ok(())
    }

    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        Ok(())
    }

    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        Ok(())
    }

    fn visit_str<E>(self, _: &str) -> Result<(), E> {
        Ok(())
    }

    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while seq.next_element_seed(NoRepeatedMember)?.is_some() {}
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let mut seen: HashSet<String> = HashSet::new();
        while let Some(key) = map.next_key::<String>()? {
            if !seen.insert(key) {
                return Err(de::Error::custom("a member is named twice"));
            }
            map.next_value_seed(NoRepeatedMember)?;
        }
        Ok(())
    }
}

/// Whether the text is one JSON value in which no object names a member twice.
fn has_no_repeated_member(text: &str) -> bool {
    let mut de = serde_json::Deserializer::from_str(text);
    NoRepeatedMember.deserialize(&mut de).is_ok() && de.end().is_ok()
}

/// Reads the state file's bytes (state.md, The lease state file). A leading UTF-8 byte order mark
/// and any JSON whitespace are accepted. Bytes that are not UTF-8, a document that fails its
/// schema (a `version` other than 0 included), an object that names one member twice, two records
/// with one `id`, a record that names one disk twice, and a time that names no real instant each make
/// it not valid. Times stay the strings they were.
pub fn parse(bytes: &[u8]) -> Result<StateFile, NotValid> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text = std::str::from_utf8(bytes).map_err(|_| not_valid(WHY_FILE))?;
    if !has_no_repeated_member(text) {
        return Err(not_valid(WHY_FILE));
    }
    let doc: Value = serde_json::from_str(text).map_err(|_| not_valid(WHY_FILE))?;
    if schemas::validate("leases.state", &doc) != Some(true) {
        return Err(not_valid(WHY_FILE));
    }
    let items = doc
        .get("leases")
        .and_then(Value::as_array)
        .ok_or_else(|| not_valid(WHY_FILE))?;
    let mut leases = Vec::with_capacity(items.len());
    for item in items {
        leases.push(record_from(item).ok_or_else(|| not_valid(WHY_FILE))?);
    }
    if !leases.iter().all(times_are_real) || ids_repeat(&leases) || a_disk_repeats(&leases) {
        return Err(not_valid(WHY_FILE));
    }
    Ok(StateFile { leases })
}

fn push_string(out: &mut String, s: &str) {
    match serde_json::to_string(s) {
        Ok(quoted) => out.push_str(&quoted),
        // Serializing a string cannot fail; an empty string is the safe fallback.
        Err(_) => out.push_str("\"\""),
    }
}

/// A value written compactly, its objects' members in the order they hold (`preserve_order`):
/// `sized_for`, and the plan as `create` parsed it (state.md, What a plan lease adds).
fn push_value(out: &mut String, v: &Value) {
    match serde_json::to_string(v) {
        Ok(text) => out.push_str(&text),
        // A Value has only string keys, so serializing it cannot fail; null is the safe fallback,
        // and the schema check that runs before any bytes are produced never accepts it here.
        Err(_) => out.push_str("null"),
    }
}

fn push_member(out: &mut String, first: &mut bool, key: &str, write: impl FnOnce(&mut String)) {
    if !*first {
        out.push(',');
    }
    *first = false;
    push_string(out, key);
    out.push(':');
    write(out);
}

fn push_record(out: &mut String, r: &Record) {
    out.push('{');
    let mut first = true;
    push_member(out, &mut first, "id", |o| push_string(o, &r.id));
    push_member(out, &mut first, "project", |o| push_string(o, &r.project));
    if let Some(host) = &r.host {
        push_member(out, &mut first, "host", |o| push_string(o, host));
    }
    let strings = [
        ("state", &r.state),
        ("platform", &r.platform),
        ("profile", &r.profile),
        ("size", &r.size),
    ];
    for (k, v) in strings {
        push_member(out, &mut first, k, |o| push_string(o, v));
    }
    if let Some(s) = &r.sized_for {
        push_member(out, &mut first, "sized_for", |o| {
            push_value(o, &sized_for_value(s))
        });
    }
    // A resident lease's alone, and never `false` (state.md, What a resident lease adds; D138 R2).
    if r.resident {
        push_member(out, &mut first, "resident", |o| o.push_str("true"));
    }
    // A GPU lease's alone (state.md, What a GPU lease adds; D206 G2). It is never beside `sized_for`
    // or `resident`, so it stands right after `size`.
    if let Some(g) = &r.gpu {
        push_member(out, &mut first, "gpu", |o| push_string(o, g));
    }
    // A class lease's alone, in the same place (state.md, What a class lease adds; D206 G4c). It is
    // never beside `gpu` either.
    if let Some(c) = &r.class {
        push_member(out, &mut first, "class", |o| push_string(o, c));
    }
    // On a lease of any kind that asked for them, the memory never beside `class` (state.md, What a
    // lease's memory and disks add; D217).
    if let Some(n) = r.memory_gib {
        push_member(out, &mut first, "memory_gib", |o| {
            o.push_str(&n.to_string())
        });
    }
    if !r.disks.is_empty() {
        push_member(out, &mut first, "disks", |o| {
            push_value(o, &disks_value(&r.disks))
        });
    }
    if r.fast_scratch {
        push_member(out, &mut first, "fast_scratch", |o| o.push_str("true"));
    }
    // On a lease of any kind that was given one (state.md, What `for` adds, D248, and What a label adds,
    // D210 Y9).
    if let Some(p) = &r.for_project {
        push_member(out, &mut first, "for", |o| push_string(o, p));
    }
    if let Some(l) = &r.label {
        push_member(out, &mut first, "label", |o| push_string(o, l));
    }
    push_member(out, &mut first, "ttl_seconds", |o| {
        o.push_str(&r.ttl_seconds.to_string())
    });
    push_member(out, &mut first, "created_at", |o| {
        push_string(o, &r.created_at)
    });
    // Right after `created_at`, and only when the record has one (state.md, What a recorded touch
    // adds; D156 T10).
    if let Some(t) = &r.touched_at {
        push_member(out, &mut first, "touched_at", |o| push_string(o, t));
    }
    if let Some(t) = &r.expires_at {
        push_member(out, &mut first, "expires_at", |o| push_string(o, t));
    }
    if let Some(t) = &r.released_at {
        push_member(out, &mut first, "released_at", |o| push_string(o, t));
    }
    if let Some(s) = &r.ssh {
        push_member(out, &mut first, "ssh", |o| {
            o.push_str("{\"host_alias\":");
            push_string(o, &s.host_alias);
            o.push_str(",\"user\":");
            push_string(o, &s.user);
            o.push('}');
        });
    }
    if let Some(list) = &r.reasons {
        push_member(out, &mut first, "reasons", |o| {
            o.push('[');
            for (i, x) in list.iter().enumerate() {
                if i > 0 {
                    o.push(',');
                }
                o.push_str("{\"code\":");
                push_string(o, &x.code);
                o.push_str(",\"message\":");
                push_string(o, &x.message);
                o.push('}');
            }
            o.push(']');
        });
    }
    if let Some(d) = &r.driver {
        push_member(out, &mut first, "driver", |o| push_string(o, d));
    }
    if let Some(p) = &r.plan {
        push_member(out, &mut first, "plan", |o| push_value(o, p));
    }
    // Written after `plan` (state.md, What a plan lease adds, pin P25).
    if let Some(p) = &r.plan_source {
        push_member(out, &mut first, "plan_source", |o| {
            o.push_str("{\"board\":");
            push_string(o, &p.board);
            o.push_str(",\"ticket\":");
            o.push_str(&p.ticket.to_string());
            o.push_str(",\"revision\":");
            o.push_str(&p.revision.to_string());
            o.push('}');
        });
    }
    disk_terms(r, |key, value| {
        push_member(out, &mut first, key, |o| push_value(o, &value));
    });
    out.push('}');
}

/// Writes the state file's bytes: UTF-8 without a byte order mark, compact JSON with the members
/// in state.md's order, then one line feed. A file that would not validate, that holds a time
/// naming no real instant, that names one disk of a record twice, or that repeats an `id` is refused,
/// and nothing is produced.
pub fn serialize(file: &StateFile) -> Result<Vec<u8>, NotValid> {
    if ids_repeat(&file.leases) {
        return Err(not_valid(WHY_REPEAT));
    }
    let mut doc = Map::new();
    doc.insert("version".into(), 0.into());
    doc.insert(
        "leases".into(),
        Value::Array(file.leases.iter().map(record_value).collect()),
    );
    if schemas::validate("leases.state", &Value::Object(doc)) != Some(true)
        || !file.leases.iter().all(times_are_real)
        || a_disk_repeats(&file.leases)
    {
        return Err(not_valid(WHY_CHANGE));
    }
    let mut out = String::from("{\"version\":0,\"leases\":[");
    for (i, r) in file.leases.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        push_record(&mut out, r);
    }
    out.push_str("]}\n");
    Ok(out.into_bytes())
}

/// Whether a stored `ready` record has expired as of `now`: at or after its `expires_at`, to the
/// second. A `ready` record whose `expires_at` names no instant is held to be expired, so that no
/// `ssh` is shown for it.
fn is_expired(r: &Record, now: i64) -> bool {
    r.state == "ready"
        && r.expires_at
            .as_deref()
            .is_some_and(|t| parse_time(t).is_none_or(|at| now >= at))
}

/// The state of a record as of `now`: `expired` is derived, never stored.
fn state_at(r: &Record, now: i64) -> &str {
    if is_expired(r, now) {
        "expired"
    } else {
        &r.state
    }
}

/// The lease document of a record as of `now`, in Unix seconds: `expired` derived from a stored
/// `ready` at or after its `expires_at`, `ssh` left out once expired, and `driver` never shown
/// (D1).
pub fn lease_document(r: &Record, now: i64) -> Value {
    let mut o = base_members(r);
    if is_expired(r, now) {
        o.insert("state".into(), "expired".into());
        // shift_remove keeps the other members in order; remove would swap the last one in.
        o.shift_remove("ssh");
    }
    Value::Object(o)
}

/// The list document: the leases that match every filter, as of `now`, oldest first by
/// `created_at` and then `id`, compared character by character. `project` matches exactly, and
/// `states` (empty for any) are matched against each lease's state as of `now`, one instant for
/// the whole list.
pub fn list_document(f: &StateFile, project: Option<&str>, states: &[&str], now: i64) -> Value {
    let mut kept: Vec<&Record> = f
        .leases
        .iter()
        .filter(|r| project.is_none_or(|p| r.project == p))
        .filter(|r| states.is_empty() || states.contains(&state_at(r, now)))
        .collect();
    kept.sort_by(|a, b| {
        a.created_at
            .cmp(&b.created_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    let leases = kept.into_iter().map(|r| lease_document(r, now)).collect();
    let mut o = Map::new();
    o.insert("leases".into(), Value::Array(leases));
    Value::Object(o)
}

/// Checks a document the CLI is about to print against its output schema (lease-api.md, Output).
pub fn validate_output(kind: OutputKind, doc: &Value) -> bool {
    let name = match kind {
        OutputKind::Lease => "lease.output",
        OutputKind::LeaseList => "lease-list.output",
        OutputKind::Error => "error.output",
        OutputKind::CopyMake => "copy-make.output",
        OutputKind::CopyList => "copy-list.output",
        OutputKind::CopyDelete => "copy-delete.output",
        OutputKind::ProjectCreate => "project-create.output",
        OutputKind::ProjectLimits => "project-limits.output",
        OutputKind::ProjectDisks => "project-disks.output",
        OutputKind::ProjectShow => "project-show.output",
    };
    schemas::validate(name, doc) == Some(true)
}

/// Validates a document against one of the embedded schemas, named by its file name
/// without `.schema.json`, such as `lease-create.input`, `plan.input` or `leases.state`:
/// v3's contract schemas (lease-api.md, Schemas) and the state schemas,
/// `regions.state` from v1.11. `None` for a name that is not one of
/// them, v0's kept schemas under `schemas/v0/` included, which are not embedded.
pub fn validate_schema(name: &str, doc: &Value) -> Option<bool> {
    schemas::validate(name, doc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;

    const ID: &str = "3f1c2a7e-5b4d-4e8f-9a6b-0c1d2e3f4a5b";
    const CREATED: &str = "2026-11-24T18:00:00Z";
    const EXPIRES: &str = "2026-11-24T19:00:00Z";
    const RELEASED: &str = "2026-11-24T18:30:00Z";
    const TOO_LARGE: &str = "Plan's busiest turn 'T02' has 33 agents at once; the largest size a plan takes, xl, holds 32.";

    fn at(t: &str) -> i64 {
        parse_time(t).unwrap()
    }

    /// A plan whose busiest turn, T01, has one story of peak 1 (b starts after a): 2 agents with
    /// its dev lead. Its members are in an order no sorting would give, and it keeps `null`s.
    fn plan_doc() -> Value {
        json!({"turns":[{"stories":[{"subagents":[
            {"name":"a","model":"Opus 5.5","effort":"high","after":null},
            {"name":"b","model":"Sonnet","effort":"medium","after":["a"]}],
            "name":"S01"}],"name":"T01"}],"name":null})
    }

    fn sized(plan: Option<&str>) -> SizedFor {
        SizedFor {
            plan: plan.map(str::to_string),
            turn: "T01".to_string(),
            agents: 2,
        }
    }

    /// A `pending` lease made without a plan, as v0.09 wrote it.
    fn plain() -> Record {
        Record {
            id: ID.to_string(),
            project: "agentspace".to_string(),
            state: "pending".to_string(),
            platform: "linux/arm64".to_string(),
            host: None,
            profile: "agent-linux".to_string(),
            size: "s".to_string(),
            ttl_seconds: 3600,
            created_at: CREATED.to_string(),
            expires_at: None,
            released_at: None,
            ssh: None,
            reasons: None,
            driver: Some("ec2".to_string()),
            sized_for: None,
            plan: None,
            plan_source: None,
            resident: false,
            gpu: None,
            class: None,
            memory_gib: None,
            disks: Vec::new(),
            fast_scratch: false,
            for_project: None,
            label: None,
            touched_at: None,
            disks_end: false,
            retain: Vec::new(),
            silent: false,
            continues: None,
        }
    }

    /// The same lease made with a plan.
    fn planned() -> Record {
        Record {
            sized_for: Some(sized(Some("v0.10"))),
            plan: Some(plan_doc()),
            plan_source: None,
            resident: false,
            gpu: None,
            class: None,
            memory_gib: None,
            disks: Vec::new(),
            fast_scratch: false,
            for_project: None,
            label: None,
            ..plain()
        }
    }

    fn ready(mut r: Record) -> Record {
        r.state = "ready".to_string();
        r.expires_at = Some(EXPIRES.to_string());
        r.ssh = Some(Ssh {
            host_alias: "agentspace-agentspace-3f1c2a7e".to_string(),
            user: "ubuntu".to_string(),
        });
        r
    }

    /// Released: from `pending` it has no `expires_at`, and from `ready` it keeps it.
    fn released(mut r: Record) -> Record {
        r.state = "released".to_string();
        r.released_at = Some(RELEASED.to_string());
        r.ssh = None;
        r
    }

    fn unsatisfiable(mut r: Record, code: &str, message: &str) -> Record {
        r.state = "unsatisfiable".to_string();
        r.reasons = Some(vec![Reason {
            code: code.to_string(),
            message: message.to_string(),
        }]);
        r
    }

    /// A `plan_too_large` lease: `unsatisfiable`, its one reason, size `xl`, both members.
    fn too_large() -> Record {
        let mut r = unsatisfiable(planned(), "plan_too_large", TOO_LARGE);
        r.size = "xl".to_string();
        r.sized_for = Some(SizedFor {
            plan: Some("v0.10".to_string()),
            turn: "T02".to_string(),
            agents: 33,
        });
        r
    }

    fn one(r: Record) -> StateFile {
        StateFile { leases: vec![r] }
    }

    fn text_of(f: &StateFile) -> String {
        String::from_utf8(serialize(f).unwrap()).unwrap()
    }

    fn keys(v: &Value) -> Vec<&str> {
        v.as_object().unwrap().keys().map(String::as_str).collect()
    }

    /// The lease state file's samples, valid or invalid, by name.
    fn state_samples(valid: bool) -> Vec<(String, Vec<u8>)> {
        let mut dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../schemas/state/samples");
        if !valid {
            dir = dir.join("invalid");
        }
        let mut out: Vec<(String, Vec<u8>)> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.is_file())
            .filter_map(|p| {
                let name = p.file_name()?.to_string_lossy().into_owned();
                name.starts_with("leases.state.")
                    .then(|| (name, std::fs::read(&p).unwrap()))
            })
            .collect();
        out.sort();
        out
    }

    // Writing (state.md, The lease state file: how each command changes it, and its bytes).

    #[test]
    fn a_record_without_a_plan_is_written_as_v0_09_wrote_it_byte_for_byte() {
        assert_eq!(
            text_of(&one(plain())),
            format!(
                "{{\"version\":0,\"leases\":[{{\"id\":\"{ID}\",\"project\":\"agentspace\",\
                 \"state\":\"pending\",\"platform\":\"linux/arm64\",\"profile\":\"agent-linux\",\
                 \"size\":\"s\",\"ttl_seconds\":3600,\"created_at\":\"{CREATED}\",\
                 \"driver\":\"ec2\"}}]}}\n"
            )
        );
    }

    /// state.md, The lease state file: from v0.12 a `windows/amd64` lease's `ssh.user` is `agent`
    /// (D95; pin P19 of v0.12-T01), which the record's pattern allows, and is kept as written.
    #[test]
    fn a_windows_leases_user_agent_is_written_and_read_back() {
        let mut r = ready(plain());
        r.platform = "windows/amd64".to_string();
        r.profile = "agent-windows".to_string();
        r.ssh.as_mut().unwrap().user = "agent".to_string();
        let text = text_of(&one(r.clone()));
        assert!(text.contains("\"user\":\"agent\""), "{text}");
        assert_eq!(parse(text.as_bytes()).unwrap(), one(r.clone()));
        // The record's pattern still refuses what it refused.
        for bad in ["Agent", "agent\n", "1agent", ""] {
            let mut b = r.clone();
            b.ssh.as_mut().unwrap().user = bad.to_string();
            assert!(serialize(&one(b)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn sized_for_is_written_after_size_and_the_plan_last_after_driver() {
        let expected = format!(
            "{{\"version\":0,\"leases\":[{{\"id\":\"{ID}\",\"project\":\"agentspace\",\
             \"state\":\"ready\",\"platform\":\"linux/arm64\",\"profile\":\"agent-linux\",\
             \"size\":\"s\",\"sized_for\":{{\"plan\":\"v0.10\",\"turn\":\"T01\",\"agents\":2}},\
             \"ttl_seconds\":3600,\"created_at\":\"{CREATED}\",\"expires_at\":\"{EXPIRES}\",\
             \"ssh\":{{\"host_alias\":\"agentspace-agentspace-3f1c2a7e\",\"user\":\"ubuntu\"}},\
             \"driver\":\"ec2\",\"plan\":{}}}]}}\n",
            serde_json::to_string(&plan_doc()).unwrap()
        );
        assert_eq!(text_of(&one(ready(planned()))), expected);
    }

    /// The plan is stored compactly, in the parsed document's member order, with its `null`s
    /// kept as parsed (state.md, What a plan lease adds).
    #[test]
    fn the_plan_is_stored_compactly_in_its_own_member_order_with_its_nulls() {
        let text = text_of(&one(planned()));
        let plan = text.split(",\"plan\":").nth(1).unwrap();
        assert_eq!(
            plan,
            "{\"turns\":[{\"stories\":[{\"subagents\":[{\"name\":\"a\",\"model\":\"Opus 5.5\",\
             \"effort\":\"high\",\"after\":null},{\"name\":\"b\",\"model\":\"Sonnet\",\
             \"effort\":\"medium\",\"after\":[\"a\"]}],\"name\":\"S01\"}],\"name\":\"T01\"}],\
             \"name\":null}}]}\n"
        );
    }

    #[test]
    fn sized_for_without_a_plan_name_has_no_plan_member_never_null() {
        let mut r = planned();
        r.sized_for = Some(sized(None));
        let text = text_of(&one(r.clone()));
        assert!(
            text.contains(",\"sized_for\":{\"turn\":\"T01\",\"agents\":2},"),
            "{text}"
        );
        let doc = lease_document(&r, at(CREATED));
        assert_eq!(doc["sized_for"], json!({"turn": "T01", "agents": 2}));
        assert_eq!(keys(&doc["sized_for"]), ["turn", "agents"]);
        assert!(validate_output(OutputKind::Lease, &doc));
    }

    #[test]
    fn every_state_round_trips_with_both_members() {
        for r in [
            planned(),
            ready(planned()),
            released(planned()),
            released(ready(planned())),
            unsatisfiable(planned(), "no_capacity", "No capacity."),
            too_large(),
        ] {
            let f = one(r);
            let bytes = serialize(&f).unwrap();
            assert_eq!(parse(&bytes).unwrap(), f, "{}", text_of(&f));
            assert_eq!(serialize(&parse(&bytes).unwrap()).unwrap(), bytes);
        }
    }

    #[test]
    fn a_plan_too_large_record_is_written_and_read() {
        let f = one(too_large());
        let back = parse(&serialize(&f).unwrap()).unwrap();
        let r = &back.leases[0];
        assert_eq!(r.state, "unsatisfiable");
        assert_eq!(r.size, "xl");
        assert_eq!(r.reasons.as_ref().unwrap().len(), 1);
        assert_eq!(r.reasons.as_ref().unwrap()[0].code, "plan_too_large");
        assert_eq!(r.sized_for.as_ref().unwrap().agents, 33);
        assert_eq!(r.plan, Some(plan_doc()));
    }

    /// The schema's rules, applied before anything is written (state.md, What a plan lease adds).
    #[test]
    fn a_change_that_breaks_the_plan_rules_is_not_written() {
        let change = |r: Record| serialize(&one(r)).unwrap_err();
        let not_valid = NotValid(WHY_CHANGE.to_string());
        // The two come together, with driver.
        let no_plan = Record {
            plan: None,
            ..planned()
        };
        let no_sized_for = Record {
            sized_for: None,
            ..planned()
        };
        let no_driver = Record {
            driver: None,
            ..planned()
        };
        assert_eq!(change(no_plan), not_valid);
        assert_eq!(change(no_sized_for), not_valid);
        assert_eq!(change(no_driver), not_valid);
        // A plan_too_large lease is unsatisfiable, its reason alone, xl, with sized_for.
        let mut beside = too_large();
        beside.reasons.as_mut().unwrap().push(Reason {
            code: "no_capacity".to_string(),
            message: "No capacity.".to_string(),
        });
        assert_eq!(change(beside), not_valid);
        let mut twice = too_large();
        let reason = twice.reasons.as_ref().unwrap()[0].clone();
        twice.reasons.as_mut().unwrap().push(reason);
        assert_eq!(change(twice), not_valid);
        let size_m = Record {
            size: "m".to_string(),
            ..too_large()
        };
        assert_eq!(change(size_m), not_valid);
        let without = Record {
            sized_for: None,
            plan: None,
            plan_source: None,
            resident: false,
            gpu: None,
            class: None,
            memory_gib: None,
            disks: Vec::new(),
            fast_scratch: false,
            for_project: None,
            label: None,
            ..too_large()
        };
        assert_eq!(change(without), not_valid);
        let mut pending = too_large();
        pending.state = "pending".to_string();
        assert_eq!(change(pending), not_valid);
        // A sized_for or plan out of its form.
        let mut agents = planned();
        agents.sized_for.as_mut().unwrap().agents = 1;
        assert_eq!(change(agents), not_valid);
        let mut many = planned();
        many.sized_for.as_mut().unwrap().agents = 1026;
        assert_eq!(change(many), not_valid);
        let mut turn = planned();
        turn.sized_for.as_mut().unwrap().turn = "T01 ".to_string();
        assert_eq!(change(turn), not_valid);
        let no_turns = Record {
            plan: Some(json!({"turns": []})),
            ..planned()
        };
        assert_eq!(change(no_turns), not_valid);
        let null_plan = Record {
            plan: Some(Value::Null),
            ..planned()
        };
        assert_eq!(change(null_plan), not_valid);
    }

    // Reading.

    #[test]
    fn every_lease_state_sample_reads_and_writes_back_to_what_it_read() {
        let samples = state_samples(true);
        assert!(samples.len() >= 5, "{}", samples.len());
        let mut plan_records = 0;
        let mut one_line = 0;
        for (name, bytes) in samples {
            let f = parse(&bytes).unwrap_or_else(|e| panic!("{name}: {e:?}"));
            plan_records += f.leases.iter().filter(|r| r.plan.is_some()).count();
            let again = serialize(&f).unwrap();
            assert_eq!(parse(&again).unwrap(), f, "{name}");
            // A sample written on one line is in the writer's own form, byte for byte.
            if bytes.iter().filter(|b| **b == b'\n').count() == 1 {
                assert_eq!(
                    String::from_utf8_lossy(&again),
                    String::from_utf8_lossy(&bytes),
                    "{name}"
                );
                one_line += 1;
            }
        }
        assert!(plan_records >= 3, "{plan_records}");
        assert!(one_line >= 2, "{one_line}");
    }

    #[test]
    fn every_invalid_lease_state_sample_is_not_valid() {
        let samples = state_samples(false);
        assert!(samples.len() >= 20, "{}", samples.len());
        for (name, bytes) in samples {
            assert_eq!(parse(&bytes), Err(NotValid(WHY_FILE.to_string())), "{name}");
        }
    }

    #[test]
    fn a_stored_sized_for_and_plan_are_read_into_the_record() {
        let text = text_of(&one(planned()));
        let r = parse(text.as_bytes()).unwrap().leases.remove(0);
        assert_eq!(r.sized_for, Some(sized(Some("v0.10"))));
        assert_eq!(r.plan, Some(plan_doc()));
        // Member order inside the plan is kept as read.
        assert_eq!(keys(r.plan.as_ref().unwrap()), ["turns", "name"]);
        // And a record without them reads as without them.
        let text = text_of(&one(plain()));
        let r = parse(text.as_bytes()).unwrap().leases.remove(0);
        assert_eq!(r.sized_for, None);
        assert_eq!(r.plan, None);
    }

    #[test]
    fn agents_written_with_a_fraction_of_zero_is_read_and_written_back_whole() {
        let text = text_of(&one(planned())).replace("\"agents\":2", "\"agents\":2.0");
        let f = parse(text.as_bytes()).unwrap();
        assert_eq!(f.leases[0].sized_for.as_ref().unwrap().agents, 2);
        assert!(text_of(&f).contains("\"agents\":2}"));
    }

    /// Bad input is refused as not valid, never a panic.
    #[test]
    fn a_malformed_plan_lease_file_is_not_valid_and_never_panics() {
        let good = text_of(&one(planned()));
        for (from, to) in [
            ("\"agents\":2", "\"agents\":-1"),
            ("\"agents\":2", "\"agents\":99999999999999999999"),
            ("\"agents\":2", "\"agents\":1e400"),
            ("\"agents\":2", "\"agents\":\"2\""),
            ("\"agents\":2", "\"agents\":2.5"),
            ("{\"plan\":\"v0.10\",", "{\"plan\":null,"),
            ("{\"plan\":\"v0.10\",", "{\"plan\":7,"),
            ("\"sized_for\":{", "\"sized_for\":[{"),
            (",\"plan\":{\"turns\"", ",\"plan\":{\"turns\":1,\"turns\""),
            (",\"plan\":{", ",\"plan\":{\"extra\":true,"),
            (",\"plan\":{", ",\"plan\":[{"),
        ] {
            let bad = good.replacen(from, to, 1);
            assert_ne!(bad, good, "{from}");
            assert_eq!(
                parse(bad.as_bytes()),
                Err(NotValid(WHY_FILE.to_string())),
                "{to}"
            );
        }
    }

    // A board lease's plan_source (state.md, What a plan lease adds; D86, D89).

    const BOARD: &str = "0a1b2c3d-0a1b-4c2d-8e3f-0a1b2c3d4e5f";

    /// A board lease: a plan lease that also holds where its plan was read from.
    fn board_lease() -> Record {
        Record {
            plan_source: Some(PlanSource {
                board: BOARD.to_string(),
                ticket: 233,
                revision: 7,
            }),
            ..planned()
        }
    }

    #[test]
    fn a_stored_plan_source_is_read_into_the_record_and_one_without_it_reads_as_before() {
        let text = text_of(&one(board_lease()));
        let r = parse(text.as_bytes()).unwrap().leases.remove(0);
        assert_eq!(
            r.plan_source,
            Some(PlanSource {
                board: BOARD.to_string(),
                ticket: 233,
                revision: 7,
            })
        );
        assert_eq!(r.plan, Some(plan_doc()));
        // A plan lease made with a file has none, and neither has a lease without a plan.
        for before in [planned(), plain()] {
            let text = text_of(&one(before.clone()));
            assert!(!text.contains("plan_source"), "{text}");
            let r = parse(text.as_bytes()).unwrap().leases.remove(0);
            assert_eq!(r.plan_source, None);
            assert_eq!(r, before);
        }
    }

    /// Written last, after `plan`, with the two numbers as digits alone (state.md; pin P25).
    #[test]
    fn plan_source_is_written_last_after_the_plan_with_its_numbers_as_digits_alone() {
        let text = text_of(&one(board_lease()));
        let tail = format!(
            "\"plan_source\":{{\"board\":\"{BOARD}\",\"ticket\":233,\"revision\":7}}}}]}}\n"
        );
        assert!(text.ends_with(&tail), "{text}");
        assert!(text.find("\"plan\":").unwrap() < text.find("\"plan_source\":").unwrap());
        // The largest number the schema allows is written whole, never as a float.
        let mut big = board_lease();
        big.plan_source.as_mut().unwrap().ticket = 9_007_199_254_740_991;
        big.plan_source.as_mut().unwrap().revision = 1;
        let text = text_of(&one(big.clone()));
        assert!(
            text.contains("\"ticket\":9007199254740991,\"revision\":1}"),
            "{text}"
        );
        assert_eq!(parse(text.as_bytes()).unwrap().leases[0], big);
        // A record that never held one is written as v0.10 wrote it, with no new bytes.
        assert!(text_of(&one(planned())).ends_with("}}]}\n"));
        assert!(!text_of(&one(planned())).contains("plan_source"));
    }

    /// The schema's rules for it, applied before anything is written.
    #[test]
    fn a_change_that_breaks_the_plan_source_rules_is_not_written() {
        let change = |r: Record| serialize(&one(r)).unwrap_err();
        let not_valid = NotValid(WHY_CHANGE.to_string());
        let with = |f: &dyn Fn(&mut PlanSource)| {
            let mut r = board_lease();
            f(r.plan_source.as_mut().unwrap());
            r
        };
        // Only with a plan (and so with sized_for and driver).
        let no_plan = Record {
            plan: None,
            sized_for: None,
            ..board_lease()
        };
        assert_eq!(change(no_plan), not_valid);
        let plain_lease = Record {
            plan_source: board_lease().plan_source,
            ..plain()
        };
        assert_eq!(change(plain_lease), not_valid);
        // The board is a lowercase UUID of the pattern's form, with nothing after it.
        for board in [
            "0A1B2C3D-0A1B-4C2D-8E3F-0A1B2C3D4E5F",
            "0a1b2c3d0a1b4c2d8e3f0a1b2c3d4e5f",
            "0a1b2c3d-0a1b-4c2d-8e3f-0a1b2c3d4e5",
            "0a1b2c3d-0a1b-4c2d-8e3f-0a1b2c3d4e5f\n",
            "0a1b2c3d-0a1b-4c2d-8e3f-0a1b2c3d4e5g",
            "",
        ] {
            let b = board.to_string();
            assert_eq!(change(with(&|p| p.board = b.clone())), not_valid, "{board}");
        }
        // Ticket and revision are 1 to 9007199254740991.
        assert_eq!(change(with(&|p| p.ticket = 0)), not_valid);
        assert_eq!(change(with(&|p| p.revision = 0)), not_valid);
        assert_eq!(
            change(with(&|p| p.ticket = 9_007_199_254_740_992)),
            not_valid
        );
        assert_eq!(
            change(with(&|p| p.revision = 9_007_199_254_740_992)),
            not_valid
        );
        assert_eq!(change(with(&|p| p.revision = u64::MAX)), not_valid);
    }

    /// Bad input is refused as not valid, never a panic.
    #[test]
    fn a_malformed_plan_source_in_a_file_is_not_valid_and_never_panics() {
        let good = text_of(&one(board_lease()));
        let member = format!("\"board\":\"{BOARD}\",\"ticket\":233,\"revision\":7");
        assert!(good.contains(&member), "{good}");
        for to in [
            "\"ticket\":233,\"revision\":7".to_string(),
            format!("\"board\":\"{BOARD}\",\"revision\":7"),
            format!("\"board\":\"{BOARD}\",\"ticket\":233"),
            "\"board\":null,\"ticket\":233,\"revision\":7".to_string(),
            format!("\"board\":\"{BOARD}\",\"ticket\":null,\"revision\":7"),
            format!("\"board\":\"{BOARD}\",\"ticket\":233,\"revision\":null"),
            format!("\"board\":\"{BOARD}\",\"ticket\":\"233\",\"revision\":7"),
            format!("\"board\":\"{BOARD}\",\"ticket\":233.5,\"revision\":7"),
            format!("\"board\":\"{BOARD}\",\"ticket\":-1,\"revision\":7"),
            format!("\"board\":\"{BOARD}\",\"ticket\":233,\"revision\":1e400"),
            format!("\"board\":\"{BOARD}\",\"ticket\":0,\"revision\":7"),
            format!("\"board\":\"{BOARD}\",\"ticket\":233,\"revision\":0"),
            format!("\"board\":\"{BOARD}\",\"ticket\":233,\"revision\":7,\"token\":\"x\""),
        ] {
            let bad = good.replacen(&member, &to, 1);
            assert_ne!(bad, good, "{to}");
            assert_eq!(
                parse(bad.as_bytes()),
                Err(NotValid(WHY_FILE.to_string())),
                "{to}"
            );
        }
        let not_object = good.replacen("\"plan_source\":{", "\"plan_source\":[{", 1);
        assert_eq!(
            parse(not_object.as_bytes()),
            Err(NotValid(WHY_FILE.to_string()))
        );
        let null = good.replacen(&format!("{{{member}}}"), "null", 1);
        assert_eq!(parse(null.as_bytes()), Err(NotValid(WHY_FILE.to_string())));
    }

    /// It reaches no output (D87): neither a lease nor a list document, in any state.
    #[test]
    fn plan_source_reaches_no_lease_or_list_document() {
        let now = at(CREATED);
        for r in [
            board_lease(),
            ready(board_lease()),
            released(ready(board_lease())),
            unsatisfiable(board_lease(), "no_capacity", "No capacity."),
        ] {
            let doc = lease_document(&r, now);
            assert!(doc.get("plan_source").is_none(), "{doc}");
            assert!(validate_output(OutputKind::Lease, &doc), "{doc}");
            let text = doc.to_string();
            assert!(
                !text.contains(BOARD) && !text.contains("plan_source"),
                "{text}"
            );
        }
        let list = list_document(&one(board_lease()), None, &[], now);
        let text = list.to_string();
        assert!(
            !text.contains(BOARD) && !text.contains("plan_source"),
            "{text}"
        );
        assert!(validate_output(OutputKind::LeaseList, &list), "{text}");
    }

    // The lease document (lease-api.md, Fields).

    #[test]
    fn sized_for_follows_size_in_every_states_document_and_the_plan_never_shows() {
        let now = at(CREATED);
        let late = at(EXPIRES);
        let cases: [(Record, i64, &str, &[&str]); 7] = [
            (planned(), now, "pending", &[]),
            (ready(planned()), now, "ready", &["expires_at", "ssh"]),
            (ready(planned()), late, "expired", &["expires_at"]),
            (released(planned()), now, "released", &["released_at"]),
            (
                released(ready(planned())),
                now,
                "released",
                &["expires_at", "released_at"],
            ),
            (
                unsatisfiable(planned(), "no_capacity", "No capacity."),
                now,
                "unsatisfiable",
                &["reasons"],
            ),
            (too_large(), now, "unsatisfiable", &["reasons"]),
        ];
        for (r, when, state, tail) in cases {
            let doc = lease_document(&r, when);
            let mut expected = vec![
                "id",
                "project",
                "state",
                "platform",
                "profile",
                "size",
                "sized_for",
                "ttl_seconds",
                "created_at",
            ];
            expected.extend_from_slice(tail);
            assert_eq!(keys(&doc), expected, "{state}");
            assert_eq!(doc["state"], state);
            assert_eq!(
                keys(&doc["sized_for"]),
                ["plan", "turn", "agents"],
                "{state}"
            );
            assert!(validate_output(OutputKind::Lease, &doc), "{state}: {doc}");
            let text = doc.to_string();
            assert!(!text.contains("\"driver\""), "{text}");
            assert!(!text.contains("\"turns\""), "{text}");
            assert!(
                !text.contains("Opus") && !text.contains("\"effort\""),
                "{text}"
            );
        }
    }

    #[test]
    fn a_plan_too_large_document_passes_its_reason_through() {
        let doc = lease_document(&too_large(), at(CREATED));
        assert_eq!(
            doc["reasons"],
            json!([{"code": "plan_too_large", "message": TOO_LARGE}])
        );
        assert_eq!(doc["size"], "xl");
        assert_eq!(
            doc["sized_for"],
            json!({"plan": "v0.10", "turn": "T02", "agents": 33})
        );
        assert!(validate_output(OutputKind::Lease, &doc));
    }

    #[test]
    fn a_lease_made_without_a_plan_has_no_sized_for() {
        let doc = lease_document(&ready(plain()), at(CREATED));
        assert!(doc.get("sized_for").is_none());
        assert!(doc.get("plan").is_none());
        assert!(validate_output(OutputKind::Lease, &doc));
    }

    #[test]
    fn the_list_document_carries_sized_for_on_plan_leases_only() {
        let mut other = ready(plain());
        other.id = "c1d2e3f4-a5b6-47c8-99da-ebfc0d1e2f3a".to_string();
        other.ssh.as_mut().unwrap().host_alias = "agentspace-agentspace-c1d2e3f4".to_string();
        let f = StateFile {
            leases: vec![planned(), other],
        };
        let doc = list_document(&f, None, &[], at(CREATED));
        let leases = doc["leases"].as_array().unwrap();
        assert_eq!(
            leases[0]["sized_for"],
            json!({"plan": "v0.10", "turn": "T01", "agents": 2})
        );
        assert!(leases[1].get("sized_for").is_none());
        assert!(!doc.to_string().contains("\"turns\""));
        assert!(validate_output(OutputKind::LeaseList, &doc));
    }

    // A resident lease (state.md, What a resident lease adds; D138 R2, D139 E2; architect,
    // 2026-12-05, for v1.2-T04, pins P6 and P7).

    /// A `ready` lease made with `create --resident`, size `xs` for 24 hours.
    fn resident() -> Record {
        Record {
            resident: true,
            size: "xs".to_string(),
            ttl_seconds: 86400,
            ..ready(plain())
        }
    }

    /// A resident record is written with `"resident":true` right after `size`, and read back as
    /// resident (pin P6). No plant is named for it.
    #[test]
    fn a_resident_record_is_written_after_size_and_read_back() {
        let text = text_of(&one(resident()));
        assert!(
            text.contains("\"size\":\"xs\",\"resident\":true,\"ttl_seconds\":86400,"),
            "{text}"
        );
        let r = parse(text.as_bytes()).unwrap().leases.remove(0);
        assert!(r.resident);
        assert_eq!(r, resident());
    }

    /// A record without the member, as every record before v1.2 is, reads as not resident and is
    /// written back with no new bytes, never `false` (pin P6). (plant p6-member-always)
    #[test]
    fn a_record_without_resident_reads_as_not_resident_and_is_written_as_before() {
        for before in [plain(), ready(plain()), planned()] {
            let text = text_of(&one(before.clone()));
            assert!(!text.contains("resident"), "{text}");
            let r = parse(text.as_bytes()).unwrap().leases.remove(0);
            assert!(!r.resident);
            assert_eq!(r, before);
            let doc = lease_document(&r, at(CREATED));
            assert!(doc.get("resident").is_none(), "{doc}");
            assert!(validate_output(OutputKind::Lease, &doc));
        }
    }

    /// The lease and list documents carry `"resident": true` for a resident lease, in every state,
    /// expired included, and no member for another (pins P6 and P7). (plant p6-member-always)
    #[test]
    fn the_documents_carry_resident_true_and_never_false() {
        let doc = lease_document(&resident(), at(CREATED));
        assert_eq!(doc["resident"], json!(true));
        assert!(validate_output(OutputKind::Lease, &doc));
        let expired = lease_document(&resident(), at(EXPIRES));
        assert_eq!(expired["state"], "expired");
        assert_eq!(expired["resident"], json!(true));
        let file = StateFile {
            leases: vec![
                resident(),
                Record {
                    id: "9a8b7c6d-5e4f-4a3b-8c2d-1e0f9a8b7c6d".to_string(),
                    ..plain()
                },
            ],
        };
        let list = list_document(&file, None, &[], at(CREATED));
        let leases = list["leases"].as_array().unwrap();
        assert_eq!(leases.len(), 2);
        assert_eq!(
            leases
                .iter()
                .filter(|l| l.get("resident").is_some())
                .count(),
            1
        );
        for l in leases {
            assert!(l.get("resident").is_none_or(|v| v == &json!(true)), "{l}");
        }
        assert!(validate_output(OutputKind::LeaseList, &list));
    }

    /// No plant is named for it: a stored `resident` that is not `true` makes the
    /// file not valid, and a resident record with a plan, or of a size other than `xs` or `m`, or
    /// `xl` on `windows/amd64` alone, is never written (pin P6; D139 E2, D206 G4b).
    #[test]
    fn a_resident_member_out_of_its_rules_is_refused() {
        let text = text_of(&one(resident()));
        for to in ["\"resident\":false", "\"resident\":null", "\"resident\":1"] {
            let bad = text.replace("\"resident\":true", to);
            assert_eq!(
                parse(bad.as_bytes()),
                Err(NotValid(WHY_FILE.to_string())),
                "{to}"
            );
        }
        let not_valid = NotValid(WHY_CHANGE.to_string());
        let with_plan = Record {
            resident: true,
            ..planned()
        };
        assert_eq!(serialize(&one(with_plan)).unwrap_err(), not_valid);
        for size in ["s", "l", "xl", "2xl", "4xl"] {
            let r = Record {
                size: size.to_string(),
                ..resident()
            };
            assert_eq!(serialize(&one(r)).unwrap_err(), not_valid, "{size}");
        }
        let m = Record {
            size: "m".to_string(),
            ..resident()
        };
        assert!(serialize(&one(m)).is_ok());
        for (platform, size, valid) in [
            ("windows/amd64", "xl", true),
            ("windows/amd64", "2xl", false),
            ("windows/amd64", "4xl", false),
            ("windows/amd64", "l", false),
            ("linux/amd64", "xl", false),
        ] {
            let r = Record {
                platform: platform.to_string(),
                size: size.to_string(),
                ..resident()
            };
            assert_eq!(serialize(&one(r)).is_ok(), valid, "{platform} {size}");
        }
    }

    // A GPU lease (state.md, What a GPU lease adds; D206 G1, G2).

    /// A `ready` lease made with `create --gpu l4 --platform windows/amd64`.
    fn with_gpu() -> Record {
        Record {
            gpu: Some("l4".to_string()),
            platform: "windows/amd64".to_string(),
            profile: "agent-windows".to_string(),
            size: "m".to_string(),
            ..ready(plain())
        }
    }

    /// A GPU lease's record is written with `gpu` right after `size`, and read back with it, for
    /// each model.
    #[test]
    fn a_gpu_record_is_written_after_size_and_read_back() {
        for model in ["l4", "l40s"] {
            let before = Record {
                gpu: Some(model.to_string()),
                ..with_gpu()
            };
            let text = text_of(&one(before.clone()));
            assert!(
                text.contains(&format!(
                    "\"size\":\"m\",\"gpu\":\"{model}\",\"ttl_seconds\":"
                )),
                "{text}"
            );
            assert_eq!(parse(text.as_bytes()).unwrap().leases, [before]);
        }
    }

    /// A record without the member, as every record before v1.15 is, reads as asking for no GPU, and
    /// neither it nor its document gains a byte.
    #[test]
    fn a_record_without_gpu_reads_as_none_and_is_written_as_before() {
        for before in [plain(), ready(plain()), planned(), resident()] {
            let text = text_of(&one(before.clone()));
            assert!(!text.contains("gpu"), "{text}");
            let r = parse(text.as_bytes()).unwrap().leases.remove(0);
            assert_eq!(r.gpu, None);
            assert_eq!(r, before);
            let doc = lease_document(&r, at(CREATED));
            assert!(doc.get("gpu").is_none(), "{doc}");
            assert!(validate_output(OutputKind::Lease, &doc));
        }
    }

    /// The lease and list documents carry `gpu` right after `size` for a GPU lease, expired
    /// included, and no member for another.
    #[test]
    fn the_documents_carry_the_gpu_asked() {
        for (now, state) in [(CREATED, "ready"), (EXPIRES, "expired")] {
            let doc = lease_document(&with_gpu(), at(now));
            assert_eq!(doc["state"], state);
            assert_eq!(doc["gpu"], "l4");
            let keys: Vec<&String> = doc.as_object().unwrap().keys().collect();
            let size = keys.iter().position(|k| *k == "size").unwrap();
            assert_eq!(keys[size + 1], "gpu", "{doc}");
            assert!(validate_output(OutputKind::Lease, &doc));
        }
        let file = StateFile {
            leases: vec![
                with_gpu(),
                Record {
                    id: "9a8b7c6d-5e4f-4a3b-8c2d-1e0f9a8b7c6d".to_string(),
                    ..plain()
                },
            ],
        };
        let list = list_document(&file, None, &[], at(CREATED));
        let leases = list["leases"].as_array().unwrap();
        let gpus: Vec<Option<&str>> = leases
            .iter()
            .map(|l| l.get("gpu").and_then(|v| v.as_str()))
            .collect();
        assert_eq!(gpus.len(), 2);
        assert_eq!(gpus.iter().filter(|g| **g == Some("l4")).count(), 1);
        assert!(gpus.contains(&None));
        assert!(validate_output(OutputKind::LeaseList, &list));
    }

    /// A stored `gpu` that is not one of the two models makes the file not valid, and a GPU lease
    /// with a plan or that is resident is never written.
    #[test]
    fn a_gpu_member_out_of_its_rules_is_refused() {
        let text = text_of(&one(with_gpu()));
        for to in [
            "null",
            "\"\"",
            "\"L4\"",
            "\"a10g\"",
            "\"l4\\n\"",
            "true",
            "1",
        ] {
            let bad = text.replace("\"gpu\":\"l4\"", &format!("\"gpu\":{to}"));
            assert_ne!(bad, text);
            assert_eq!(
                parse(bad.as_bytes()),
                Err(NotValid(WHY_FILE.to_string())),
                "{to}"
            );
        }
        let not_valid = NotValid(WHY_CHANGE.to_string());
        for refused in [
            Record {
                gpu: Some("l4".to_string()),
                ..planned()
            },
            Record {
                gpu: Some("l4".to_string()),
                ..resident()
            },
            Record {
                gpu: Some("a10g".to_string()),
                ..with_gpu()
            },
        ] {
            assert_eq!(serialize(&one(refused)).unwrap_err(), not_valid);
        }
    }

    // A class lease (state.md, What a class lease adds; D206 G4c).

    /// A `ready` lease made with `create --class c --platform windows/amd64`.
    fn with_class() -> Record {
        Record {
            gpu: None,
            class: Some("c".to_string()),
            size: "2xl".to_string(),
            ..with_gpu()
        }
    }

    /// A class lease's record is written with `class` right after `size`, and read back with it, for each
    /// class, `m` included, whatever its state and platform.
    #[test]
    fn a_class_record_is_written_after_size_and_read_back() {
        for class in ["c", "m", "r"] {
            for before in [
                with_class(),
                Record {
                    size: "2xl".to_string(),
                    ..plain()
                },
            ] {
                let before = Record {
                    class: Some(class.to_string()),
                    ..before
                };
                let text = text_of(&one(before.clone()));
                assert!(
                    text.contains(&format!(
                        "\"size\":\"2xl\",\"class\":\"{class}\",\"ttl_seconds\":"
                    )),
                    "{text}"
                );
                assert_eq!(parse(text.as_bytes()).unwrap().leases, [before]);
            }
        }
    }

    /// A record at `4xl` (D206 G4d) is written, read back and printed as one at any size is, plain on each
    /// platform, with a GPU and with a class.
    #[test]
    fn a_4xl_record_is_written_read_back_and_printed() {
        let on = |platform: &str| Record {
            platform: platform.to_string(),
            size: "4xl".to_string(),
            ..ready(plain())
        };
        for before in [
            on("linux/arm64"),
            on("linux/amd64"),
            on("windows/amd64"),
            Record {
                size: "4xl".to_string(),
                ..with_gpu()
            },
            Record {
                size: "4xl".to_string(),
                ..with_class()
            },
        ] {
            let text = text_of(&one(before.clone()));
            assert!(text.contains("\"size\":\"4xl\","), "{text}");
            let after = parse(text.as_bytes()).unwrap().leases;
            assert_eq!(after, [before]);
            let doc = lease_document(&after[0], at(CREATED));
            assert_eq!(doc["size"], "4xl");
            assert!(validate_output(OutputKind::Lease, &doc), "{doc}");
        }
    }

    /// A record without the member reads as asking for no class, never as `m`, and neither it nor its
    /// document gains a byte.
    #[test]
    fn a_record_without_class_reads_as_none_and_is_written_as_before() {
        for before in [plain(), ready(plain()), planned(), resident(), with_gpu()] {
            let text = text_of(&one(before.clone()));
            assert!(!text.contains("class"), "{text}");
            let r = parse(text.as_bytes()).unwrap().leases.remove(0);
            assert_eq!(r.class, None);
            assert_eq!(r, before);
            let doc = lease_document(&r, at(CREATED));
            assert!(doc.get("class").is_none(), "{doc}");
            assert!(validate_output(OutputKind::Lease, &doc));
        }
    }

    /// The lease and list documents carry `class` right after `size` for a class lease, expired included,
    /// and no member for another.
    #[test]
    fn the_documents_carry_the_class_asked() {
        for (now, state) in [(CREATED, "ready"), (EXPIRES, "expired")] {
            let doc = lease_document(&with_class(), at(now));
            assert_eq!(doc["state"], state);
            assert_eq!(doc["class"], "c");
            let keys: Vec<&String> = doc.as_object().unwrap().keys().collect();
            let size = keys.iter().position(|k| *k == "size").unwrap();
            assert_eq!(keys[size + 1], "class", "{doc}");
            assert!(validate_output(OutputKind::Lease, &doc));
        }
        let file = StateFile {
            leases: vec![
                with_class(),
                Record {
                    id: "9a8b7c6d-5e4f-4a3b-8c2d-1e0f9a8b7c6d".to_string(),
                    ..plain()
                },
            ],
        };
        let list = list_document(&file, None, &[], at(CREATED));
        let classes: Vec<Option<&str>> = list["leases"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l.get("class").and_then(|v| v.as_str()))
            .collect();
        assert_eq!(classes.len(), 2);
        assert!(classes.contains(&Some("c")) && classes.contains(&None));
        assert!(validate_output(OutputKind::LeaseList, &list));
    }

    /// A stored `class` that is not one of the three makes the file not valid, and a class lease with a GPU,
    /// with a plan or that is resident is never written, nor read.
    #[test]
    fn a_class_member_out_of_its_rules_is_refused() {
        let text = text_of(&one(with_class()));
        let asked = "\"class\":\"c\"";
        for to in [
            "\"class\":null",
            "\"class\":\"\"",
            "\"class\":\"C\"",
            "\"class\":\"R\"",
            "\"class\":\"x\"",
            "\"class\":\"c\\n\"",
            "\"class\":true",
            "\"class\":1",
            "\"class\":[\"c\"]",
            "\"gpu\":\"l4\",\"class\":\"c\"",
            "\"resident\":true,\"class\":\"c\"",
        ] {
            let bad = text.replace(asked, to);
            assert_ne!(bad, text);
            assert_eq!(
                parse(bad.as_bytes()),
                Err(NotValid(WHY_FILE.to_string())),
                "{to}"
            );
        }
        let not_valid = NotValid(WHY_CHANGE.to_string());
        let class = Some("m".to_string());
        for refused in [
            Record {
                class: class.clone(),
                ..planned()
            },
            Record {
                class: class.clone(),
                ..resident()
            },
            Record {
                class,
                ..with_gpu()
            },
            Record {
                class: Some("x".to_string()),
                ..with_class()
            },
        ] {
            assert_eq!(serialize(&one(refused)).unwrap_err(), not_valid);
        }
    }

    // A lease that asked for memory or disks (state.md, What a lease's memory and disks add; D217, D219).

    fn disk(name: &str, gib: i32, iops: Option<i32>, mbps: Option<i32>) -> Disk {
        Disk {
            name: name.to_string(),
            gib,
            from: None,
            iops,
            mbps,
        }
    }

    /// `r`, asking for 64 GiB of memory and for three disks, of both figures, one and none.
    fn asking(r: Record) -> Record {
        Record {
            memory_gib: Some(64),
            disks: vec![
                disk("git-repo", 160, Some(80000), Some(2000)),
                disk("build-cache", 32, None, Some(125)),
                disk("9876-scratch", 512, None, None),
            ],
            ..r
        }
    }

    /// The two members as [`asking`]'s record and document hold them.
    const ASKED: &str = concat!(
        r#""memory_gib":64,"disks":[{"name":"git-repo","gib":160,"iops":80000,"mbps":2000},"#,
        r#"{"name":"build-cache","gib":32,"mbps":125},{"name":"9876-scratch","gib":512}],"#
    );

    /// The same plain lease on `windows/amd64`, asking for these disks.
    fn on_windows(disks: Vec<Disk>) -> Record {
        Record {
            platform: "windows/amd64".to_string(),
            profile: "agent-windows".to_string(),
            size: "xl".to_string(),
            disks,
            ..plain()
        }
    }

    /// Both are written right before the label on a lease of any kind, the memory first, and read back as
    /// they were; a class lease MAY have disks, and no memory.
    #[test]
    fn memory_and_disks_are_written_before_the_label_on_a_lease_of_any_kind_and_read_back() {
        for kind in [
            plain(),
            ready(plain()),
            planned(),
            board_lease(),
            resident(),
        ] {
            for label in [None, Some("#0606".to_string())] {
                let before = Record {
                    label,
                    ..asking(kind.clone())
                };
                let next = match &before.label {
                    None => "\"ttl_seconds\":",
                    Some(_) => "\"label\":\"#0606\",\"ttl_seconds\":",
                };
                let text = text_of(&one(before.clone()));
                assert!(text.contains(&format!(",{ASKED}{next}")), "{text}");
                let doc = lease_document(&before, at(CREATED));
                assert!(
                    doc.to_string().contains(&format!(",{ASKED}{next}")),
                    "{doc}"
                );
                assert!(validate_output(OutputKind::Lease, &doc), "{doc}");
                assert_eq!(parse(text.as_bytes()).unwrap().leases, [before]);
            }
        }
        let gpu = Record {
            memory_gib: Some(65536),
            ..with_gpu()
        };
        let text = text_of(&one(gpu.clone()));
        assert!(
            text.contains(",\"gpu\":\"l4\",\"memory_gib\":65536,\"ttl_seconds\":"),
            "{text}"
        );
        assert_eq!(parse(text.as_bytes()).unwrap().leases, [gpu]);
        let class = Record {
            disks: vec![disk("D", 16384, None, None)],
            ..with_class()
        };
        let text = text_of(&one(class.clone()));
        assert!(
            text.contains(
                ",\"class\":\"c\",\"disks\":[{\"name\":\"D\",\"gib\":16384}],\"ttl_seconds\":"
            ),
            "{text}"
        );
        assert_eq!(parse(text.as_bytes()).unwrap().leases, [class]);
    }

    /// The lease and list documents carry both in every state there is, and no member for a lease that
    /// asked for neither.
    #[test]
    fn the_documents_carry_the_memory_and_the_disks_asked() {
        for (r, now, state) in [
            (plain(), CREATED, "pending"),
            (ready(plain()), CREATED, "ready"),
            (ready(plain()), EXPIRES, "expired"),
            (released(ready(plain())), EXPIRES, "released"),
            (
                unsatisfiable(plain(), "unsupported_disk", "No disk yet."),
                CREATED,
                "unsatisfiable",
            ),
        ] {
            let doc = lease_document(&asking(r), at(now));
            assert_eq!(doc["state"], state);
            assert!(doc.to_string().contains(ASKED), "{doc}");
            assert!(validate_output(OutputKind::Lease, &doc), "{doc}");
        }
        let file = StateFile {
            leases: vec![
                asking(plain()),
                Record {
                    id: "9a8b7c6d-5e4f-4a3b-8c2d-1e0f9a8b7c6d".to_string(),
                    ..plain()
                },
            ],
        };
        let list = list_document(&file, None, &[], at(CREATED));
        assert_eq!(list.to_string().matches(ASKED).count(), 1, "{list}");
        assert_eq!(list.to_string().matches("disks").count(), 1, "{list}");
        assert!(validate_output(OutputKind::LeaseList, &list));
    }

    /// A record without either member reads as one that asked for neither, and neither it nor its document
    /// gains a byte.
    #[test]
    fn a_record_without_memory_or_disks_reads_as_neither_and_is_written_as_before() {
        for before in each_kind() {
            let text = text_of(&one(before.clone()));
            assert!(!text.contains("memory") && !text.contains("disk"), "{text}");
            let r = parse(text.as_bytes()).unwrap().leases.remove(0);
            assert_eq!((r.memory_gib, r.disks.len()), (None, 0));
            assert_eq!(r, before);
            let doc = lease_document(&r, at(CREATED)).to_string();
            assert!(!doc.contains("memory") && !doc.contains("disk"), "{doc}");
        }
    }

    #[test]
    fn fast_scratch_adds_only_true_to_each_record_and_document() {
        for mut r in each_kind() {
            let before = text_of(&one(r.clone()));
            let doc = lease_document(&r, at(CREATED)).to_string();
            assert!(!before.contains("fast_scratch") && !doc.contains("fast_scratch"));
            r.fast_scratch = true;
            let file = one(r.clone());
            let stored = text_of(&file);
            let member = r#""fast_scratch":true,"#;
            assert!(stored.contains(member));
            assert!(stored.replace(member, "") == before);
            assert!(parse(stored.as_bytes()).unwrap() == file);
            let lease = lease_document(&r, at(CREATED));
            assert!(validate_output(OutputKind::Lease, &lease));
            assert!(lease.to_string().replace(member, "") == doc);
            let list = list_document(&file, None, &[], at(CREATED));
            assert!(validate_output(OutputKind::LeaseList, &list));
            assert_eq!(list["leases"][0]["fast_scratch"], true);
            for bad in [json!(false), json!(null), json!(1), json!("true")] {
                let broken = stored.replace(member, &format!(r#""fast_scratch":{bad},"#));
                assert!(parse(broken.as_bytes()).is_err());
                let mut bad_doc = lease.clone();
                bad_doc["fast_scratch"] = bad;
                assert!(!validate_output(OutputKind::Lease, &bad_doc));
            }
        }
    }

    /// A stored name is held to its form alone, never to what its words say: a word that `create` takes
    /// to say nothing, one added later among them, MUST NOT make a file that holds it unreadable.
    #[test]
    fn a_stored_disk_name_that_says_nothing_is_read_and_written_back() {
        for name in ["data-disk", "disk-2", "a-b", "9876-5432", "fast-scratch"] {
            let before = one(Record {
                disks: vec![disk(name, 64, None, None)],
                ..ready(plain())
            });
            let text = text_of(&before);
            assert!(text.contains(&format!("\"name\":\"{name}\"")), "{text}");
            let after = parse(text.as_bytes()).unwrap();
            assert_eq!(after, before);
            assert_eq!(text_of(&after), text);
            let doc = lease_document(&after.leases[0], at(CREATED));
            assert!(validate_output(OutputKind::Lease, &doc), "{doc}");
        }
    }

    /// A whole number written as a JSON number with a fraction of zero is read as itself and written back
    /// whole, as `agents` is.
    #[test]
    fn a_figure_written_with_a_fraction_of_zero_is_read_and_written_back_whole() {
        let text = text_of(&one(asking(plain())));
        let other = text
            .replace("\"memory_gib\":64,", "\"memory_gib\":64.0,")
            .replace("\"gib\":160,\"iops\":80000,", "\"gib\":160.0,\"iops\":8e4,");
        assert_ne!(other, text);
        let file = parse(other.as_bytes()).unwrap();
        assert_eq!(file, one(asking(plain())));
        assert_eq!(text_of(&file), text);
    }

    /// A member out of its rules makes the file not valid, and none is written.
    #[test]
    fn a_memory_or_a_disk_out_of_its_rules_is_refused() {
        let text = text_of(&one(asking(plain())));
        let first = r#"{"name":"git-repo","gib":160,"iops":80000,"mbps":2000}"#;
        let list = &ASKED["\"memory_gib\":64,".len()..ASKED.len() - 1];
        for (from, to) in [
            ("\"memory_gib\":64", "\"memory_gib\":null"),
            ("\"memory_gib\":64", "\"memory_gib\":0"),
            ("\"memory_gib\":64", "\"memory_gib\":-1"),
            ("\"memory_gib\":64", "\"memory_gib\":65537"),
            ("\"memory_gib\":64", "\"memory_gib\":64.5"),
            ("\"memory_gib\":64", "\"memory_gib\":\"64\""),
            ("\"memory_gib\":64", "\"class\":\"m\",\"memory_gib\":64"),
            (list, "\"disks\":[]"),
            (list, "\"disks\":null"),
            (list, "\"disks\":{}"),
            (list, "\"disks\":[null]"),
            (first, r#"{"gib":160}"#),
            (first, r#"{"name":"git-repo"}"#),
            (first, r#"{"name":"git-repo","gib":31}"#),
            (first, r#"{"name":"git-repo","gib":513}"#),
            (first, r#"{"name":"git-repo","gib":64,"iops":null}"#),
            (first, r#"{"name":"git-repo","gib":64,"mbps":null}"#),
            (first, r#"{"name":"git-repo","gib":64,"iops":2999}"#),
            (first, r#"{"name":"git-repo","gib":64,"mbps":2001}"#),
            (first, r#"{"name":"git-repo","gib":64,"size":1}"#),
            (first, r#"{"name":"Git-repo","gib":64}"#),
            (first, r#"{"name":"scratch","gib":64}"#),
            (first, r#"{"name":"git-repo\n","gib":64}"#),
            // A letter is a Windows disk's.
            (first, r#"{"name":"D","gib":64}"#),
            // One name twice, which no schema says.
            (first, r#"{"name":"9876-scratch","gib":64}"#),
        ] {
            let bad = text.replacen(from, to, 1);
            assert_ne!(bad, text, "{from}");
            assert_eq!(
                parse(bad.as_bytes()),
                Err(NotValid(WHY_FILE.to_string())),
                "{to}"
            );
        }
        let five = ["a-one", "b-two", "c-three", "d-four", "e-five"];
        let of = |names: &[&str]| -> Vec<Disk> {
            names.iter().map(|n| disk(n, 64, None, None)).collect()
        };
        assert!(serialize(&one(on_windows(of(&["D", "E", "F", "G"])))).is_ok());
        for refused in [
            Record {
                memory_gib: Some(0),
                ..plain()
            },
            Record {
                memory_gib: Some(64),
                ..with_class()
            },
            Record {
                disks: of(&five),
                ..plain()
            },
            Record {
                disks: of(&["git-repo", "build-cache", "git-repo"]),
                ..plain()
            },
            on_windows(of(&["D", "D"])),
            on_windows(of(&["H"])),
            on_windows(of(&["d"])),
            on_windows(of(&["git-repo"])),
        ] {
            assert_eq!(
                serialize(&one(refused.clone())).unwrap_err(),
                NotValid(WHY_CHANGE.to_string()),
                "{refused:?}"
            );
        }
    }

    /// Two records MAY each name a disk alike: they are two hosts', or one host's at two times.
    #[test]
    fn two_records_with_a_disk_of_one_name_are_both_kept() {
        let file = StateFile {
            leases: vec![
                asking(plain()),
                Record {
                    id: "9a8b7c6d-5e4f-4a3b-8c2d-1e0f9a8b7c6d".to_string(),
                    ..asking(ready(plain()))
                },
            ],
        };
        assert_eq!(parse(&serialize(&file).unwrap()).unwrap(), file);
    }

    // A lease with a label (state.md, What a label adds; D210 Y9).

    /// One lease of each kind there is.
    fn each_kind() -> [Record; 6] {
        [
            plain(),
            ready(plain()),
            planned(),
            resident(),
            with_gpu(),
            with_class(),
        ]
    }

    /// A label is written right before `ttl_seconds` on a lease of any kind, and read back as it was.
    #[test]
    fn a_label_is_written_before_the_ttl_on_a_lease_of_any_kind_and_read_back() {
        for label in [
            "#0005",
            "#0553",
            "#12345",
            "#999999",
            "a",
            "Security_Test",
            "#0660-win-11",
            "#12345-A.b_c-",
        ] {
            for before in each_kind() {
                let before = Record {
                    label: Some(label.to_string()),
                    ..before
                };
                let text = text_of(&one(before.clone()));
                assert!(
                    text.contains(&format!(",\"label\":\"{label}\",\"ttl_seconds\":")),
                    "{text}"
                );
                let doc = lease_document(&before, at(CREATED));
                assert_eq!(doc["label"], label);
                let keys: Vec<&String> = doc.as_object().unwrap().keys().collect();
                let ttl = keys.iter().position(|k| *k == "ttl_seconds").unwrap();
                assert_eq!(keys[ttl - 1], "label", "{doc}");
                assert!(validate_output(OutputKind::Lease, &doc), "{doc}");
                let list = list_document(&one(before.clone()), None, &[], at(CREATED));
                assert_eq!(list["leases"][0], doc);
                assert!(validate_output(OutputKind::LeaseList, &list));
                assert_eq!(parse(text.as_bytes()).unwrap().leases, [before]);
            }
        }
    }

    /// A record without the member reads as one with no label, and neither it nor its document gains a
    /// byte.
    #[test]
    fn a_record_without_a_label_reads_as_none_and_is_written_as_before() {
        for before in each_kind() {
            let text = text_of(&one(before.clone()));
            assert!(!text.contains("label"), "{text}");
            let file = parse(text.as_bytes()).unwrap();
            assert_eq!(file.leases, [before]);
            assert_eq!(text_of(&file), text);
            assert!(
                lease_document(&file.leases[0], at(CREATED))
                    .get("label")
                    .is_none()
            );
        }
    }

    /// A stored label that is not in its one form makes the file not valid, and none is written.
    #[test]
    fn a_label_out_of_its_form_is_refused() {
        let labelled = |label: &str| {
            one(Record {
                label: Some(label.to_string()),
                ..plain()
            })
        };
        let text = text_of(&labelled("#0553"));
        for to in [
            "null",
            "true",
            "553",
            "[\"#0553\"]",
            "\"\"",
            "\"#553\"",
            "\"#00553\"",
            "\"#055300\"",
            "\"#1234567\"",
            "\"0553\"",
            "\"#abcd\"",
            "\"#\"",
            "\"5a\"",
            "\"a b\"",
            "\"a=b\"",
            "\"a,b\"",
            "\"-a\"",
            "\"a\\n\"",
            "\"#0553\\n\"",
            "\"0553-a\"",
            "\"#553-a\"",
            "\"#00553-a\"",
            "\"#0553-\"",
            "\"#0553-1\"",
            "\"#0553--a\"",
            "\"#0553-a b\"",
            "\"#0553-a\\n\"",
        ] {
            let bad = text.replace("\"#0553\"", to);
            assert_ne!(bad, text);
            assert_eq!(
                parse(bad.as_bytes()),
                Err(NotValid(WHY_FILE.to_string())),
                "{to}"
            );
        }
        let too_long = "a".repeat(41);
        let word = format!("#0553-{too_long}");
        for bad in [
            "", "#553", "#00553", "0553", "#abcd", "#0553-", "#0553-1", &too_long, &word,
        ] {
            assert_eq!(
                serialize(&labelled(bad)).unwrap_err(),
                NotValid(WHY_CHANGE.to_string()),
                "{bad}"
            );
        }
    }

    // A lease that says whom its host is for (state.md, What `for` adds; D248).

    /// `for` is written right before the label, or before `ttl_seconds` without one, on a lease of any
    /// kind, and read back as it was.
    #[test]
    fn for_is_written_before_the_label_on_a_lease_of_any_kind_and_read_back() {
        let longest = "a".repeat(32);
        for whom in ["agentspace", "0660", "a-1", longest.as_str()] {
            for (kind, label) in each_kind()
                .into_iter()
                .chain([asking(plain())])
                .flat_map(|r| [(r.clone(), None), (r, Some("#0660-win-11".to_string()))])
            {
                let next = match label {
                    None => ",\"ttl_seconds\":",
                    Some(_) => ",\"label\":\"#0660-win-11\",\"ttl_seconds\":",
                };
                let before = Record {
                    for_project: Some(whom.to_string()),
                    label,
                    ..kind
                };
                let want = format!(",\"for\":\"{whom}\"{next}");
                let text = text_of(&one(before.clone()));
                assert!(text.contains(&want), "{text}");
                let doc = lease_document(&before, at(CREATED));
                assert!(doc.to_string().contains(&want), "{doc}");
                assert!(validate_output(OutputKind::Lease, &doc), "{doc}");
                let list = list_document(&one(before.clone()), None, &[], at(CREATED));
                assert_eq!(list["leases"][0], doc);
                assert!(validate_output(OutputKind::LeaseList, &list));
                assert_eq!(parse(text.as_bytes()).unwrap().leases, [before]);
            }
        }
    }

    /// A record without the member reads as one that says nothing, and neither it nor its document gains
    /// a byte.
    #[test]
    fn a_record_without_for_reads_as_none_and_is_written_as_before() {
        for before in each_kind() {
            let text = text_of(&one(before.clone()));
            assert!(!text.contains("\"for\""), "{text}");
            let file = parse(text.as_bytes()).unwrap();
            assert_eq!(file.leases, [before]);
            assert_eq!(text_of(&file), text);
            let doc = lease_document(&file.leases[0], at(CREATED));
            assert!(doc.get("for").is_none(), "{doc}");
        }
    }

    /// A stored `for` that is not a project name in its normal form makes the file not valid, and none is
    /// written.
    #[test]
    fn a_for_out_of_its_form_is_refused() {
        let made_for = |whom: &str| {
            one(Record {
                for_project: Some(whom.to_string()),
                ..plain()
            })
        };
        let text = text_of(&made_for("swimcoach"));
        for to in [
            "null",
            "true",
            "660",
            "[\"swimcoach\"]",
            "\"\"",
            "\"Swimcoach\"",
            "\" swimcoach\"",
            "\"-a\"",
            "\"a-\"",
            "\"a_b\"",
            "\"swimcoach\\n\"",
        ] {
            let bad = text.replace("\"swimcoach\"", to);
            assert_ne!(bad, text);
            assert_eq!(
                parse(bad.as_bytes()),
                Err(NotValid(WHY_FILE.to_string())),
                "{to}"
            );
        }
        let too_long = "a".repeat(33);
        for bad in ["", "Swimcoach", "a_b", "a-", too_long.as_str()] {
            assert_eq!(
                serialize(&made_for(bad)).unwrap_err(),
                NotValid(WHY_CHANGE.to_string()),
                "{bad}"
            );
        }
    }

    #[test]
    fn storage_terms_are_private_and_do_not_change_the_guard_or_idle_clock() {
        for before in [
            plain(),
            ready(plain()),
            released(ready(planned())),
            unsatisfiable(plain(), "no_capacity", "No room."),
        ] {
            let bytes = serialize(&one(before.clone())).unwrap();
            let old = parse(&bytes).unwrap();
            assert!(!old.leases[0].disks_end);
            assert!(old.leases[0].retain.is_empty());
            assert!(!old.leases[0].silent && old.leases[0].continues.is_none());
            assert!(serialize(&old).unwrap() == bytes);
            for silent in [false, true] {
                let mut record = before.clone();
                record.disks_end = true;
                record.continues = Some(ID.replacen('3', "4", 1));
                if record.state == "released" {
                    record.silent = silent;
                    if !silent {
                        record.retain = vec!["maple-tree".into(), "apple-tree".into()];
                    }
                }
                let new = one(record.clone());
                let written = serialize(&new).unwrap();
                assert!(parse(&written).unwrap() == new);
                for now in [at(CREATED), at(RELEASED), at(EXPIRES)] {
                    assert!(lease_document(&record, now) == lease_document(&before, now));
                    assert!(
                        list_document(&new, None, &[], now) == list_document(&old, None, &[], now)
                    );
                    assert_eq!(lease_end(&record, now), lease_end(&before, now));
                    assert_eq!(is_live(&record, now), is_live(&before, now));
                    assert_eq!(
                        lease_horizon(&new.leases, &record.project, now, 0),
                        lease_horizon(&old.leases, &record.project, now, 0)
                    );
                }
            }
        }
    }

    #[test]
    fn storage_terms_reject_bad_flags_names_and_states() {
        let mut doc: Value =
            serde_json::from_slice(&serialize(&one(released(ready(plain())))).unwrap()).unwrap();
        for (key, bad) in [
            ("disks_end", json!(false)),
            ("silent", json!(false)),
            ("continues", json!("unknown")),
            ("retain", json!([])),
            ("retain", json!(["a-tree", "a-tree"])),
            ("retain", json!(["D"])),
            ("retain", json!(["not-a-name\n"])),
            ("retain", json!(null)),
        ] {
            doc["leases"][0][key] = bad;
            assert!(parse(&serde_json::to_vec(&doc).unwrap()).is_err(), "{key}");
            doc["leases"][0].as_object_mut().unwrap().remove(key);
        }
        let mut record = ready(plain());
        record.silent = true;
        assert!(serialize(&one(record.clone())).is_err());
        record.silent = false;
        record.retain = vec!["apple-tree".into()];
        assert!(serialize(&one(record.clone())).is_err());
        record = released(record);
        record.silent = true;
        assert!(serialize(&one(record.clone())).is_err());
        record.silent = false;
        record.platform = "windows/amd64".into();
        assert!(serialize(&one(record.clone())).is_err());
        record.retain = vec!["D".into(), "G".into()];
        let file = one(record);
        assert!(parse(&serialize(&file).unwrap()).unwrap() == file);
    }

    // A recorded touch (state.md, What a recorded touch adds; D153 F11, D156 T10).

    const TOUCHED: &str = "2026-11-24T18:40:00Z";

    /// A `ready` lease whose proof of life was recorded at [`TOUCHED`].
    fn touched() -> Record {
        Record {
            touched_at: Some(TOUCHED.to_string()),
            ..ready(plain())
        }
    }

    /// A touched record is written with `touched_at` right after `created_at`, and read back with
    /// it.
    #[test]
    fn a_touched_record_is_written_after_created_at_and_read_back() {
        let text = text_of(&one(touched()));
        assert!(
            text.contains(&format!(
                "\"created_at\":\"{CREATED}\",\"touched_at\":\"{TOUCHED}\",\"expires_at\":"
            )),
            "{text}"
        );
        let r = parse(text.as_bytes()).unwrap().leases.remove(0);
        assert_eq!(r.touched_at.as_deref(), Some(TOUCHED));
        assert_eq!(r, touched());
    }

    /// A record without the member, as every record before v1.05 is, reads as `None` and is
    /// written back with no new bytes.
    #[test]
    fn a_record_without_touched_at_reads_as_none_and_is_written_as_before() {
        for before in [plain(), ready(plain()), planned(), resident()] {
            let text = text_of(&one(before.clone()));
            assert!(!text.contains("touched_at"), "{text}");
            let r = parse(text.as_bytes()).unwrap().leases.remove(0);
            assert_eq!(r.touched_at, None);
            assert_eq!(r, before);
        }
    }

    /// The member never reaches a lease or list document, in any state, so no output field is
    /// added (lease-api.md, Versioning).
    #[test]
    fn no_document_carries_touched_at() {
        for when in [at(CREATED), at(EXPIRES)] {
            let doc = lease_document(&touched(), when);
            assert!(doc.get("touched_at").is_none(), "{doc}");
            assert!(validate_output(OutputKind::Lease, &doc), "{doc}");
        }
        let gone = lease_document(&released(touched()), at(CREATED));
        assert!(gone.get("touched_at").is_none(), "{gone}");
        let list = list_document(&one(touched()), None, &[], at(CREATED));
        assert!(!list.to_string().contains("touched_at"), "{list}");
        assert!(validate_output(OutputKind::LeaseList, &list));
    }

    /// A stored `touched_at` that is not a real time, or not of the form, makes the file not valid,
    /// and such a change is never written.
    #[test]
    fn a_touched_at_out_of_its_form_is_refused() {
        let text = text_of(&one(touched()));
        for to in [
            "\"touched_at\":\"2026-02-30T00:00:00Z\"",
            "\"touched_at\":\"2026-11-24T18:40:00+00:00\"",
            "\"touched_at\":null",
            "\"touched_at\":1",
        ] {
            let bad = text.replace(&format!("\"touched_at\":\"{TOUCHED}\""), to);
            assert_ne!(bad, text);
            assert_eq!(
                parse(bad.as_bytes()),
                Err(NotValid(WHY_FILE.to_string())),
                "{to}"
            );
        }
        for t in ["2026-02-30T00:00:00Z", "2026-11-24 18:40:00Z"] {
            let r = Record {
                touched_at: Some(t.to_string()),
                ..touched()
            };
            assert_eq!(
                serialize(&one(r)).unwrap_err(),
                NotValid(WHY_CHANGE.to_string()),
                "{t}"
            );
        }
    }
    #[test]
    fn named_host_in_a_lease_is_preserved_even_for_the_original_host() {
        let old = String::from_utf8(serialize(&one(plain())).unwrap()).unwrap();
        assert!(!old.contains("\"host\":"));
        for host in ["architect", "build", "0789-win-test-01"] {
            let text = old.replace(
                "\"project\":\"agentspace\"",
                &format!(r#""project":"agentspace","host":"{host}""#),
            );
            let file = parse(text.as_bytes()).unwrap();
            assert_eq!(file.leases[0].host.as_deref(), Some(host));
            assert!(serialize(&file).unwrap() == text.as_bytes());
        }
        for bad in ["null", r#""bad--name""#, r#""Abc""#, r#""ab""#] {
            let text = old.replace("\"project\":", &format!(r#""host":{bad},"project":"#));
            assert!(parse(text.as_bytes()).is_err());
        }
    }
}
