//! The two tags that name a project's host in the EC2 console (docs/operator.md, "The host's name in
//! the EC2 console"; D210; E1.15-T02-S14, #0585): `Name`, and `agentspace` with the value `true`.
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **This is not a driver operation:** the operator calls it after a `deploy` and in a provisioning
//!   run, and the lease CLI for a `create` that is `ready`. driver.md's boundary does not change.
//! - **The form is written in one place** ([`form`]), and what a host's own is made of is found in one
//!   place ([`parts`]).
//! - **The name MUST NOT be read back to find a host by**, and nothing here looks for another host of
//!   the same name: two hosts MAY have one name (D210 Y1).
//! - **It writes no file and takes no lock.** The host's record is read without `hosts.lock`, and the
//!   leases without `leases.lock`, after the record that made a lease `ready` is written.
//! - **A label is what a client said its lease's host is for** (`create --label`; lease-api.md, Label;
//!   D210 Y9, #0586): a ticket, as in `#0553` or `#0553-tests`, or a keyword, as in `security_test`. **A
//!   `for` is the project it said the host is for** (`create --for`; lease-api.md, For; D248, #0664), which
//!   the name shows in place of the host's own. The host is named by the newest live `ready` lease on it
//!   that has one, and each of the two is picked on its own. **With no live `ready` lease on it at all, the
//!   newest live `pending` one's names it** (D248), since a new host is named by its deploy, while its lease
//!   is `pending`, and for good when its set-up fails. **An expired, released or `unsatisfiable` lease's MUST
//!   NOT be used,** nor another host's, nor a `pending` one's beside a `ready` one.
//! - **A lease state file that cannot be read MUST leave the `Name` as it is,** since it may hold either:
//!   the host's own project and its number are written only when it is known that there is none.
//! - **A failure MUST fail nothing**, and MUST be told in this module's own words ([`NotNamed`]), which
//!   hold no text of AWS's, no instance ID, no account and no path.

use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

use agentspace_alias::StableNumber;
use agentspace_hosts::{HostKey, host_for_keyed};
use agentspace_state::{Record, is_live, parse_time};

use crate::sign_in::{self, Answer};
use crate::stable::{is_ec2_lease, number_in_list};

/// How long the lease CLI's call may take, in the program. The sign-in check has its own 20 seconds.
pub const BOUND: Duration = Duration::from_secs(10);

/// The host to name, and where what is said of it is found.
#[derive(Debug, Clone, Copy)]
pub struct Named<'a> {
    /// The home folder, whose registry and project list are read, or `None` for one that cannot be
    /// used.
    pub home: Option<&'a Path>,
    /// The state folder, whose leases say what a host is for (D210 Y9, #0586), or `None` for one that
    /// cannot be used, whose leases are then not known.
    pub state_dir: Option<&'a Path>,
    /// The reading's time, in Unix seconds, which a lease is live or expired at.
    pub now: i64,
    /// The project and the platform the host serves.
    pub key: &'a HostKey,
}

/// Why a host was not named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotNamed {
    /// The registry has no record of the host, or one with no instance ID, or cannot be read. No call
    /// was made.
    NotKnown,
    /// There is no AWS CLI, or it could not be started.
    NotStarted,
    /// The call was ended at [`BOUND`]. Only the lease CLI's call has a bound.
    NoAnswer,
    /// The AWS sign-in has expired or is missing.
    SignInExpired,
    /// AWS refused the call, or it failed in any way that is none of the others.
    Refused,
}

impl NotNamed {
    /// The reason as the operator says it, on stderr and in a run's log.
    pub fn text(self) -> &'static str {
        match self {
            NotNamed::NotKnown => "the instance is not known",
            NotNamed::NotStarted => "the AWS CLI could not be started",
            NotNamed::NoAnswer => "there was no answer within 10 seconds",
            NotNamed::SignInExpired => "the AWS sign-in has expired",
            NotNamed::Refused => "AWS refused the call",
        }
    }

    /// The reason as the lease CLI says it, which names no backend (D1).
    pub fn text_for_a_lease(self) -> &'static str {
        match self {
            NotNamed::NotKnown => "the host is not known",
            NotNamed::NotStarted => "the program that sets it could not be started",
            NotNamed::NoAnswer => "there was no answer within 10 seconds",
            NotNamed::SignInExpired => "the sign-in has expired",
            NotNamed::Refused => "the call that sets it was refused",
        }
    }
}

/// The one call that names a host: `ec2 create-tags`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tagging {
    /// The host's own region, its record's.
    pub region: String,
    /// The call's arguments after `ec2 create-tags`, in order, each whole: a value with spaces is one
    /// argument.
    pub args: Vec<String>,
}

/// The `Name` of a host for `project` on `platform` whose last part is `last` (D210 Y1, D248):
/// `agentspace - project: <project> - <OS>/<arch> - <last>`. `None` for a platform of neither system, which
/// no host has.
pub fn form(project: &str, platform: &str, last: &str) -> Option<String> {
    let system = match platform.split_once('/')? {
        ("windows", arch) => format!("Win/{arch}"),
        ("linux", arch) => format!("Linux/{arch}"),
        _ => return None,
    };
    Some(format!(
        "agentspace - project: {project} - {system} - {last}"
    ))
}

/// Whom a host is for and the last part of its name, what it is for, read from the leases once. Each is
/// what the newest live lease that names the host and says it says ([`said_in`]).
///
/// - **With no `for` there, it is for its own project** (D248).
/// - **With no label there, the last part is `host-<nnn>`**, the number of its project's stable alias on
///   its platform, read as that alias reads it (D210 Y2).
///
/// `None` when the leases cannot be read, or when none has a label and the project list gives no number,
/// and the host then keeps the name it has.
pub fn parts(host: &Named<'_>) -> Option<(String, String)> {
    let leases = agentspace_state::read(host.state_dir?).ok()?.leases;
    let key = host.key;
    let whom =
        said_in(&leases, key, host.now, |l| l.for_project.as_deref()).unwrap_or(&key.project);
    let last = match said_in(&leases, key, host.now, |l| l.label.as_deref()) {
        Some(label) => label.to_owned(),
        None => match number_in_list(host.home, &key.project, &key.platform) {
            StableNumber::Listed(n) if n > 0 => format!("host-{n:03}"),
            StableNumber::Listed(_) | StableNumber::NotListed | StableNumber::Unreadable => {
                return None;
            }
        },
    };
    Some((whom.to_owned(), last))
}

/// What the leases say of the host `key` as of `now` in the member `of` reads: that of the lease with the
/// latest `created_at`, the later in the file of two of one second, among the live stored `ready` leases
/// of this driver on its project and its platform that have the member, or among the `pending` ones when
/// none of those leases is live and `ready`, with the member or without it.
fn said_in<'a>(
    leases: &'a [Record],
    key: &HostKey,
    now: i64,
    of: impl Fn(&'a Record) -> Option<&'a str>,
) -> Option<&'a str> {
    let live = || {
        leases
            .iter()
            .filter(|l| l.project == key.project && l.platform == key.platform && is_ec2_lease(l))
            .filter(|l| is_live(l, now))
    };
    let state = if live().any(|l| l.state == "ready") {
        "ready"
    } else {
        "pending"
    };
    live()
        .filter(|l| l.state == state)
        .filter_map(|l| Some((parse_time(&l.created_at), of(l)?)))
        .max_by_key(|(created_at, _)| *created_at)
        .map(|(_, said)| said)
}

/// The call's arguments after `ec2 create-tags`, for the instance `instance`: the tag `Name` only with a
/// `name`, and `agentspace` always.
pub fn tag_args(instance: &str, name: Option<&str>) -> Vec<String> {
    let mut args = vec![
        "--resources".to_owned(),
        instance.to_owned(),
        "--tags".to_owned(),
    ];
    args.extend(name.map(|name| format!("Key=Name,Value={name}")));
    args.push("Key=agentspace,Value=true".to_owned());
    args
}

/// The call that names `host`, its instance and its region taken from its record in the registry.
/// [`NotNamed::NotKnown`] when there is no record, or none with an instance ID, and no call is to be
/// made.
pub fn tagging(host: &Named<'_>) -> Result<Tagging, NotNamed> {
    let hosts = host
        .home
        .and_then(|home| agentspace_hosts::read(home).ok())
        .ok_or(NotNamed::NotKnown)?;
    let record = host_for_keyed(&hosts, host.key).ok_or(NotNamed::NotKnown)?;
    let instance = record.instance_id.as_deref().ok_or(NotNamed::NotKnown)?;
    let name = parts(host).and_then(|(whom, last)| form(&whom, &host.key.platform, &last));
    Ok(Tagging {
        region: record.region().to_owned(),
        args: tag_args(instance, name.as_deref()),
    })
}

/// Names `host` for a lease that has become `ready`, with one call that is ended after `bound`,
/// [`BOUND`] in the program. `var` finds the AWS CLI, as the sign-in check finds it. The operator makes
/// the call through its own runner instead, from [`tagging`].
pub fn name_within(
    host: &Named<'_>,
    var: &dyn Fn(&str) -> Option<OsString>,
    bound: Duration,
) -> Result<(), NotNamed> {
    let tagging = tagging(host)?;
    let mut args = vec![
        "ec2",
        "create-tags",
        "--region",
        &tagging.region,
        "--output",
        "json",
    ];
    args.extend(tagging.args.iter().map(String::as_str));
    match sign_in::call(&args, var, bound) {
        Answer::Works => Ok(()),
        Answer::Expired => Err(NotNamed::SignInExpired),
        Answer::Failed => Err(NotNamed::Refused),
        Answer::NotStarted => Err(NotNamed::NotStarted),
        Answer::Silent => Err(NotNamed::NoAnswer),
    }
}

/// The lease CLI's one warning line for a `create` whose lease is `ready` and whose host was not named,
/// exactly, without its line feed (lease-api.md, Messages). It says that the lease is ready, and names
/// no lease, no machine and no path.
pub fn create_warning(why: NotNamed) -> String {
    format!(
        "agentspace lease create: warning: The lease is ready, but its host's name in the console \
         could not be set: {}. The next lease made ready on that host sets it.",
        why.text_for_a_lease()
    )
}
