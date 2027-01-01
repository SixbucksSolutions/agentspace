//! The commands: `up`, `down`, `status`, `grow`, and the dispatch of `ca`, `deploy`, `sync`,
//! `bootstrap` and `provision`, for one host and for every host, and from v1.11 of `region` and
//! `network`, which name no host (regions.rs), from v1.19 of `shared` (shared.rs), and from v1.15 of `disk` (disk.rs) (docs/operator.md, Commands; Which host a command
//! acts on; Starting a host and waiting for it; Calls by command).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! Every command works against the pinned [`Aws`], [`Remote`] and [`Say`], a [`Clock`] and the host
//! registry in the home folder, so that a test runs each one against stand-ins. What a command
//! reaches beyond those (the token push, `ca`, a host's key, certificate and alias, `sync`,
//! `deploy`, `bootstrap` and `provision`) is [`Reach`].

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

use agentspace_box::{BootVolume, Clock, InstanceIdCache};
use agentspace_ca::CaEnv;
use agentspace_hosts::{Host as Record, HostKey, HostState, Hosts, host_for_keyed};
use agentspace_operator_api::{
    Aws, AwsError, Call, CallerFailure, Context, Failure, HostPlatform, Output, Remote,
    SIGN_IN_MESSAGE, Say,
};
use agentspace_sync::boot_return;
use agentspace_sync::disk_gate::may_change_disks;
use serde_json::Value;

use self::region_status::Readings;
use crate::cache::{HostCache, read_registry};
use crate::retire::take_run_lock;
use crate::status::{self, LeaseView};
use crate::{Command, Request};

/// Where `status`'s report goes: stderr, whatever `-Quiet` says (operator.md, status). The pinned
/// [`Say`] suppresses with `-Quiet`, so the report has a channel of its own. The `Host` line that
/// `-All` prints before each host and the failure line of a host that failed go here too: neither
/// is suppressed by `-Quiet` (operator.md, Messages).
pub trait Report {
    /// Prints one line of the report, followed by a line feed.
    fn report(&self, line: &str);
    /// Prints a failure's one line, for a host of `-All` whose part failed and the command goes on.
    fn failure(&self, failure: &Failure);
}

/// What a command reaches beyond the AWS CLI, ssh and scp.
pub trait Reach {
    /// `up`'s token push, unforced, over `alias`, with the stamp of `host`, the host's folder name
    /// (D50, D91, D128). It never fails a command (operator.md, What the laptop checks).
    fn push(&self, ctx: &Context, say: &dyn Say, instance_id: &str, alias: &str, host: &str);
    /// `ca`.
    fn ca(&self, ctx: &Context, env: &CaEnv, say: &dyn Say) -> Result<(), Failure>;
    /// The operator's key, a fresh one-hour certificate and the alias for the host of `project`: the
    /// four steps of operator.md, How the operator reaches a host.
    fn access(&self, ctx: &Context, env: &CaEnv, project: &str) -> Result<(), Failure>;
    /// `sync`, which signs for a host itself, between its steps 1 and 2.
    fn sync(
        &self,
        ctx: &Context,
        env: &CaEnv,
        project: &str,
        say: &dyn Say,
        aws: &dyn Aws,
        remote: &dyn Remote,
    ) -> Result<(), Failure>;
    /// `sync -All`: every host's part, its `Host` lines, skips, failed hosts' messages and closing
    /// count are agentspace-sync's own, which writes `system\` and builds localswim once
    /// (operator.md, Every host at once; architect, 2026-11-21, for v0.07-T03).
    fn sync_all(
        &self,
        ctx: &Context,
        env: &CaEnv,
        say: &dyn Say,
        aws: &dyn Aws,
        remote: &dyn Remote,
    ) -> Result<(), Failure>;
    /// `deploy`, with `-InstanceType` when it was given.
    #[expect(
        clippy::too_many_arguments,
        reason = "What `deploy_with_instance_type` of agentspace-sync takes, in its order, since it is what stands behind it"
    )]
    fn deploy(
        &self,
        ctx: &Context,
        env: &CaEnv,
        project: &str,
        instance_type: Option<&str>,
        say: &dyn Say,
        aws: &dyn Aws,
        remote: &dyn Remote,
    ) -> Result<(), Failure>;
    /// `bootstrap`.
    fn bootstrap(
        &self,
        ctx: &Context,
        env: &CaEnv,
        project: &str,
        say: &dyn Say,
        aws: &dyn Aws,
        remote: &dyn Remote,
    ) -> Result<(), Failure>;
    /// `provision -Host <project>`.
    fn provision(
        &self,
        ctx: &Context,
        env: &CaEnv,
        project: &str,
        say: &dyn Say,
        aws: &dyn Aws,
        remote: &dyn Remote,
    ) -> Result<(), Failure>;

    /// The instance that the command which started this program has already started and waited for:
    /// `AGENTSPACE_READY_INSTANCE` as the program started, or `None` when it was unset or empty
    /// (D171 G7, D172 K13). **`up` MUST ask only when it is nested**, and the value MUST NOT be
    /// printed. The default is none, so a stand-in that does not answer waits as before.
    fn ready_instance(&self) -> Option<String> {
        None
    }

    /// The platform seam's rows for a normalized platform (operator.md, The platform seam), or
    /// `None` for one agentspace does not support. The default is
    /// [`agentspace_platforms::for_platform`], the one function that picks a host's rows (D101);
    /// a test overrides it with a stand-in.
    fn seam(&self, platform: &str) -> Option<&dyn HostPlatform> {
        agentspace_platforms::for_platform(platform)
    }

    /// The operator's key, certificate and alias for the host `key`. The default calls
    /// [`Reach::access`] for the original `linux/arm64` host, and fails as not built for any other, so a
    /// stand-in that implements only the project's methods keeps their meaning.
    fn access_keyed(&self, ctx: &Context, env: &CaEnv, key: &HostKey) -> Result<(), Failure> {
        if let Some(project) = linux_arm64_project(key) {
            self.access(ctx, env, project)
        } else {
            Err(not_built())
        }
    }

    /// `sync` of the host `key`. The default calls [`Reach::sync`] only for the original
    /// `linux/arm64` host. A project alone MUST NOT stand for any other host (D259 H5).
    fn sync_keyed(
        &self,
        ctx: &Context,
        env: &CaEnv,
        key: &HostKey,
        say: &dyn Say,
        aws: &dyn Aws,
        remote: &dyn Remote,
    ) -> Result<(), Failure> {
        match linux_arm64_project(key) {
            Some(project) => self.sync(ctx, env, project, say, aws, remote),
            None => Err(not_built()),
        }
    }

    /// `deploy` of the host `key`, with `-InstanceType` when it was given; the default as
    /// [`Reach::sync_keyed`]'s, over [`Reach::deploy`].
    #[expect(
        clippy::too_many_arguments,
        reason = "What `deploy` takes, in its order, with the key of a host where that has a project's name"
    )]
    fn deploy_keyed(
        &self,
        ctx: &Context,
        env: &CaEnv,
        key: &HostKey,
        instance_type: Option<&str>,
        say: &dyn Say,
        aws: &dyn Aws,
        remote: &dyn Remote,
    ) -> Result<(), Failure> {
        match linux_arm64_project(key) {
            Some(project) => self.deploy(ctx, env, project, instance_type, say, aws, remote),
            None => Err(not_built()),
        }
    }

    /// `bootstrap` of the host `key`; the default as [`Reach::sync_keyed`]'s, over
    /// [`Reach::bootstrap`].
    fn bootstrap_keyed(
        &self,
        ctx: &Context,
        env: &CaEnv,
        key: &HostKey,
        say: &dyn Say,
        aws: &dyn Aws,
        remote: &dyn Remote,
    ) -> Result<(), Failure> {
        match linux_arm64_project(key) {
            Some(project) => self.bootstrap(ctx, env, project, say, aws, remote),
            None => Err(not_built()),
        }
    }

    /// `provision -Host <project> [-Platform <platform>]` of the host `key`. The default calls
    /// [`Reach::provision`] only for the original `linux/arm64` host.
    fn provision_keyed(
        &self,
        ctx: &Context,
        env: &CaEnv,
        key: &HostKey,
        say: &dyn Say,
        aws: &dyn Aws,
        remote: &dyn Remote,
    ) -> Result<(), Failure> {
        if let Some(project) = linux_arm64_project(key) {
            self.provision(ctx, env, project, say, aws, remote)
        } else {
            Err(not_built())
        }
    }
    /// The state folder whose `leases.json` both forms of `status` read: `AGENTSPACE_STATE_DIR` when it is
    /// set and not empty, made full, else `<home>\.agentspace` (operator.md, Environment
    /// variables). The default is the home's, for a stand-in that moves nothing.
    fn lease_state_dir(&self, ctx: &Context) -> PathBuf {
        ctx.home.join(".agentspace")
    }
    /// The ssh folder, where a host's operator alias is: `AGENTSPACE_SSH_DIR` when it is set and
    /// not empty, made full, else `<home>\.ssh` (operator.md, Environment variables), which
    /// `retire` removes the alias from (retire, step 9.1). The default is the home's, for a
    /// stand-in that moves nothing.
    fn ssh_dir(&self, ctx: &Context) -> PathBuf {
        ctx.home.join(".ssh")
    }
    /// The text `status -All`'s `Guard` line gives the stop time at the instant `unix`:
    /// `<h:mm><am|pm>`, rounded up to the next whole minute, in the zone the system is set to when
    /// the line is printed, with that instant's daylight saving rule applied; `AGENTSPACE_TIMEZONE`
    /// does not change it (operator.md, status -All). The default is
    /// [`agentspace_zone::local_clock_time_or_utc`], the one formatter of the guard's stop time
    /// (D63) with the one fallback: for a system that gives no offset for the instant it is
    /// `<h:mm><am|pm> UTC`, so it is never read as the laptop's own time. A test that needs
    /// a fixed zone overrides this with a stand-in that yields the guard's text.
    fn clock_time(&self, unix: i64) -> String {
        agentspace_zone::local_clock_time_or_utc(unix)
    }
    /// The system's UTC offset at the end of a lease, for both the date and the time of last use.
    fn local_offset(&self, unix: i64) -> Option<i32> {
        agentspace_zone::local_utc_offset(unix)
    }
    /// A variable of the environment as the program started, which `desktop` finds its programs
    /// and its test's interval by (operator.md, desktop). The default is none, for a stand-in that
    /// sets nothing.
    fn variable(&self, _name: &str) -> Option<OsString> {
        None
    }
    /// `guard`'s run (operator.md, guard; D56, D63), which the dispatch calls with the state
    /// folder [`Reach::lease_state_dir`] gives and the clock's reading to the whole second. The
    /// default is the real run, [`agentspace_guard::run`]; a test overrides it with a stand-in.
    fn guard(
        &self,
        input: &agentspace_guard::Input,
        say: &dyn Say,
        aws: &dyn Aws,
    ) -> Result<agentspace_guard::Report, Failure> {
        agentspace_guard::run(input, say, aws)
    }
}

/// Everything a command works against.
pub struct Parts<'a> {
    pub ctx: &'a Context,
    /// `USERNAME`, `COMPUTERNAME` and the OneDrive folders, read as the program started.
    pub ca_env: &'a CaEnv,
    pub say: &'a dyn Say,
    pub report: &'a dyn Report,
    pub aws: &'a dyn Aws,
    pub remote: &'a dyn Remote,
    pub clock: &'a dyn Clock,
    pub reach: &'a dyn Reach,
}

/// The failure of a step whose platform's rows are not built yet: the seam skeleton's own
/// (`agentspace_platforms::NOT_BUILT`), so a host of a platform no step serves yet fails before it
/// is reached, rather than through another platform's step.
pub(crate) fn not_built() -> Failure {
    Failure {
        message: agentspace_platforms::NOT_BUILT.to_string(),
        caller: CallerFailure::NotAvailable,
    }
}

/// The project only when a project alone names this host (D259 H5).
pub(crate) fn linux_arm64_project(key: &HostKey) -> Option<&str> {
    (key.is_linux_arm64() && key.is_default()).then_some(key.project.as_str())
}

/// A host as a command sees it: its record, and what a command takes from it (operator.md, From
/// the command line, "What a command takes from its host").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostRef {
    pub project: String,
    /// The project, platform and hostname (D259). Every step that names the host's folder,
    /// alias, stack or record takes its name from it, never from the project alone.
    pub key: HostKey,
    /// The record's `stack`.
    pub stack: String,
    /// The alias the host's own ssh, scp and push use, `agentspace-host.<host name>` (D259 H7).
    pub alias: String,
    pub state: HostState,
    /// The record's `instance_id`, when it holds one.
    pub instance_id: Option<String>,
    /// The record's region (`agentspace_hosts::Host::region`), which every AWS call about the host
    /// names (D183 R1, R2).
    pub region: String,
}

impl HostRef {
    fn from_record(record: &Record) -> HostRef {
        let key = record.key();
        HostRef {
            project: record.project.clone(),
            stack: record.stack.clone(),
            alias: key.operator_alias(),
            key,
            state: record.state,
            instance_id: record.instance_id.clone(),
            region: record.region().to_string(),
        }
    }

    /// The full name for folders and reports, including the platform for named hosts (D259 H7).
    pub fn host_name(&self) -> String {
        self.key.host_name()
    }

    /// The token push names its stamp for the host's folder.
    fn stamp_host(&self) -> String {
        self.key.folder_name()
    }
}

/// Only a name unused by the project can take the no-record path of `retire` or `provision`.
/// A host's name belongs to one platform for life (D259 H1).
pub(crate) fn checked_record<'a>(
    hosts: &'a Hosts,
    key: &HostKey,
) -> Result<Option<&'a Record>, Failure> {
    if let Some(record) = host_for_keyed(hosts, key) {
        return Ok(Some(record));
    }
    if let Some(other) = hosts
        .hosts
        .iter()
        .find(|h| h.project == key.project && h.hostname() == key.host)
    {
        return Err(Failure {
            message: format!(
                "agentspace: Host '{}' of project '{}' is on {}, not {}.",
                key.host,
                key.project,
                other.platform(),
                key.platform
            ),
            caller: CallerFailure::Same,
        });
    }
    Ok(None)
}

/// The record of the host `key` names: its project, hostname and platform compared
/// exactly (D91, D128, D259). A host with no record fails before any program
/// starts or any AWS call is made (operator.md, From the command line), and a project's host on
/// one platform never stands in for its host on another.
pub(crate) fn resolve(hosts: &Hosts, key: &HostKey) -> Result<HostRef, Failure> {
    checked_record(hosts, key)?
        .map(HostRef::from_record)
        .ok_or_else(|| Failure {
            message: no_host_message(key),
            caller: CallerFailure::Same,
        })
}

/// The original Linux arm64 host keeps the short hint. Every other hint gives both the
/// operator's host argument and the platform (D259 H12).
fn no_host_message(key: &HostKey) -> String {
    let project = key.operator_host();
    if !key.is_default() {
        format!(
            "agentspace: Host '{}' has no record. Run provision -Host {project} -Platform {} to make one.",
            key.host_name(),
            key.platform
        )
    } else if key.is_linux_arm64() {
        format!("agentspace: Project '{project}' has no host; provision -Host {project} makes one.")
    } else {
        format!(
            "agentspace: Project '{}' has no host; provision -Host {project} -Platform {} makes one.",
            key.host_name(),
            key.platform
        )
    }
}

/// How a command that did not fail with a message ended: the program's exit code, 0 or 1, is
/// [`Outcome::exit_code`]. A failure with a message is the `Err` of [`dispatch`], which the caller
/// prints and exits 1 for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The command succeeded: exit 0.
    Done,
    /// The command failed and has already said why, through its own lines, so nothing more is
    /// printed: exit 1. `guard` ends so when a log line was dropped and no host failed (operator.md,
    /// guard, Its log).
    FailedAfterSaying,
}

impl Outcome {
    /// The program's exit code: 0 for [`Outcome::Done`], 1 for [`Outcome::FailedAfterSaying`].
    pub fn exit_code(self) -> i32 {
        match self {
            Outcome::Done => 0,
            Outcome::FailedAfterSaying => 1,
        }
    }
}

/// Runs a parsed command.
///
/// `guard` is its own: it acts on every host in one run, reads the registry itself, and may end in
/// [`Outcome::FailedAfterSaying`] (operator.md, guard). Every other command ends in
/// [`Outcome::Done`] or a [`Failure`].
pub fn dispatch(request: &Request, parts: &Parts) -> Result<Outcome, Failure> {
    if request.command == Command::Guard {
        return crate::guard::guard(parts);
    }
    // `down -Unleased` (D153 F3, D158 U4; D175 K14): the stop a release asks. It finds its own record,
    // since it logs how it ended even when it finds none.
    if request.command == Command::Down && request.unleased {
        return crate::unleased::run_unleased(request, parts).map(|()| Outcome::Done);
    }
    dispatch_command(request, parts).map(|()| Outcome::Done)
}

/// The host a request names. The command line gives every command that reaches here a `-Host`, or
/// `-All`, which never asks (D128); a request built some other way without one is refused with the
/// command line's own message, before anything is read.
pub(crate) fn named_key(request: &Request) -> Result<HostKey, Failure> {
    request.host_key().ok_or_else(|| Failure {
        message: crate::cli::needs_host(request.command).unwrap_or_else(|| {
            format!(
                "agentspace: {} needs -Host <project>.",
                request.command.name()
            )
        }),
        caller: CallerFailure::Same,
    })
}

/// Runs a parsed command that is neither `guard` nor `down -Unleased`.
///
/// `ca` takes no host, `provision` accepts a new host but never a change of platform, and
/// `sync -All` reads the registry itself. Every other
/// command finds its host's record, or every record for `-All`, before it starts any program or
/// makes any AWS call.
fn dispatch_command(request: &Request, parts: &Parts) -> Result<(), Failure> {
    match request.command {
        // It reads stdin, which `Parts` does not hold, so `run` runs it (D181 G4).
        Command::GithubToken => {
            return Err(Failure {
                message: "agentspace: github-token reads its token from stdin, so the program runs it, never dispatch.".to_string(),
                caller: CallerFailure::Same,
            });
        }
        Command::TailscaleClient => {
            return Err(Failure {
                message: "agentspace: tailscale-client reads its secret from stdin, so the program runs it, never dispatch.".to_string(),
                caller: CallerFailure::Same,
            });
        }
        Command::AwsRoles => {
            return Err(Failure {
                message: "agentspace: aws-roles reads its yes from stdin, so the program runs it, never dispatch.".to_string(),
                caller: CallerFailure::Same,
            });
        }
        Command::Ca => return parts.reach.ca(parts.ctx, parts.ca_env, parts.say),
        // From v1.11 (D183 R4, R5): neither takes a host, and neither reads the host registry.
        Command::Region => return crate::regions::region(request, parts),
        Command::Network => return crate::regions::network(request, parts),
        // From v1.19 (D244 B1): it takes no host either, and reads no host registry.
        Command::Shared => return crate::shared::shared(request, parts),
        Command::Provision => {
            // The command line gives `provision` a `-Host` always, and `-Platform` or none.
            let key = named_key(request)?;
            // A name on another platform is a command error, before even the run's log.
            // An unreadable registry is the run's own failure to record (D197 W1).
            if let Ok(hosts) = read_registry(&parts.ctx.home) {
                checked_record(&hosts, &key)?;
            }
            let ended = parts.reach.provision_keyed(
                parts.ctx,
                parts.ca_env,
                &key,
                parts.say,
                parts.aws,
                parts.remote,
            );
            // The run has let its `provision.lock` go, however it ended, so a host that no lease wants
            // is stopped here (D252 A9). The run's own end is the command's, whatever comes of that.
            crate::unleased::after_run(parts, &key, &ended);
            return ended;
        }
        // `retire` finds its own record, and takes its own path when there is none (operator.md,
        // retire, step 2; D104). The command line gives it a `-Host` always.
        Command::Retire => return crate::retire::retire(parts, &named_key(request)?),
        Command::BootDisk => return crate::boot_disk::run(parts, request),
        // From v1.15 (D206 V4, D208 S5): `desktop` reads its host's record itself, for its type.
        Command::Desktop => {
            return crate::desktop::desktop(parts, &named_key(request)?, request.join);
        }
        Command::Sync if request.all => {
            return parts.reach.sync_all(
                parts.ctx,
                parts.ca_env,
                parts.say,
                parts.aws,
                parts.remote,
            );
        }
        _ => {}
    }

    let registry = read_registry(&parts.ctx.home)?;
    if request.all {
        let hosts: Vec<HostRef> = registry.hosts.iter().map(HostRef::from_record).collect();
        return all(parts, request.command, &hosts);
    }
    let host = resolve(&registry, &named_key(request)?)?;
    match request.command {
        Command::Up => up(parts, &host, request.alias.as_deref()),
        Command::Down => down(parts, &host),
        Command::Status => status(parts, &host),
        Command::Grow => grow(parts, &host, request.gib),
        Command::Sync => parts.reach.sync_keyed(
            parts.ctx,
            parts.ca_env,
            &host.key,
            parts.say,
            parts.aws,
            parts.remote,
        ),
        Command::Deploy => parts.reach.deploy_keyed(
            parts.ctx,
            parts.ca_env,
            &host.key,
            request.instance_type.as_deref(),
            parts.say,
            parts.aws,
            parts.remote,
        ),
        // The command line gives `disk` an action always (D206 E2).
        Command::Disk => {
            let asked = request.disk.clone();
            crate::disk::disk(parts, &host, asked.unwrap_or(crate::cli::DiskAction::List))
        }
        Command::Bootstrap => parts.reach.bootstrap_keyed(
            parts.ctx,
            parts.ca_env,
            &host.key,
            parts.say,
            parts.aws,
            parts.remote,
        ),
        Command::Ca
        | Command::Provision
        | Command::Guard
        | Command::Retire
        | Command::BootDisk
        | Command::GithubToken
        | Command::Region
        | Command::Network
        | Command::Shared
        | Command::Desktop
        | Command::TailscaleClient
        | Command::AwsRoles => Ok(()),
    }
}

/// `status -All` and `down -All` (operator.md, Every host at once): every record, reported in the
/// file's order. `sync -All` is agentspace-sync's [`Reach::sync_all`], and never comes here.
/// Before each host the command prints `Host      <project> (<stack>), <state>`, whatever `-Quiet`
/// says. `status` and `down` MUST NOT sign a certificate or write an alias here.
///
/// **`down` works host by host: each host's part is its own stop. `status` prints host by host, but
/// asks AWS once a region**: when the report reaches a region's first host that needs AWS, after
/// that host's name and last use, it reads all of that region's hosts, in at most three
/// calls (region_status.rs; D191 I1), and each host's part prints what was read of it.
///
/// A failure ends that host's part, and the command goes on to the next. A region's failed call
/// fails each of its hosts that needed the call, each at its own place. At the end, when any host
/// failed, it fails with `agentspace: <n> of <m> hosts failed.`. #0034's sign-in message ends the
/// command at once, from any call, since every later call would fail the same way.
fn all(parts: &Parts, command: Command, hosts: &[HostRef]) -> Result<(), Failure> {
    let mut failed = 0usize;
    // `status -All` reads the lease state file once, before the first host's part, and takes the
    // report's time as it reads it (operator.md, status -All). A file it cannot read leaves out
    // every host's `Last used`, `Leases` and `Guard` lines and is said once, after the last host.
    let lease_dir = parts.reach.lease_state_dir(parts.ctx);
    let leases: Option<Result<LeaseView, String>> = matches!(command, Command::Status)
        .then(|| status::read_leases(&lease_dir, status::unix_seconds(parts.clock.utc_now())));
    let view = leases.as_ref().and_then(|read| read.as_ref().ok());
    let mut readings = Readings::default();
    for (at, host) in hosts.iter().enumerate() {
        // The Host line keeps H5's spelling for each platform's default (D259).
        parts.report.report(&format!(
            "Host      {} ({}), {}",
            host.host_name(),
            host.stack,
            host.state.as_str()
        ));
        let part = match command {
            Command::Status => {
                // A host off `linux/arm64` gets its platform first, before anything else of its
                // part, a failure line included (D91; pin P57 of v0.12-T01).
                report_platform(parts, host);
                report_usage(parts, host, view);
                if needs_aws(host) {
                    readings
                        .take(parts, hosts, at)
                        .and_then(|reading| report_status(parts, host, &reading, view))
                } else {
                    parts.report.report("Instance  none recorded");
                    if let Some(view) = view {
                        parts.report.report(&view.leases_line(&host.key));
                    }
                    Ok(())
                }
            }
            Command::Down => {
                if needs_aws(host) {
                    stop(parts, host)
                } else {
                    parts
                        .say
                        .progress("Skipping: no instance is recorded for this host.", None);
                    Ok(())
                }
            }
            // The command line gives `-All` to `status`, `down` and `sync` alone, and `sync -All`
            // is dispatched to agentspace-sync, so no other comes here, and one that did does nothing.
            _ => Ok(()),
        };
        if let Err(failure) = part {
            if failure.message == SIGN_IN_MESSAGE {
                return Err(failure);
            }
            // Architect's to confirm: a failed host's own message is printed as its failure line,
            // whatever `-Quiet` says, before the final `<n> of <m> hosts failed.` line.
            parts.report.failure(&failure);
            failed += 1;
        }
    }
    if let Some(Err(reason)) = &leases {
        // Part of `status`'s report: on the stream the host lines go to, whatever `-Quiet` says,
        // and never a host's failure, so neither counted nor a change of the exit code (P25, P27).
        parts
            .report
            .report(&status::unreadable_message(&lease_dir, reason));
    }
    if failed > 0 {
        return Err(Failure {
            message: format!("agentspace: {failed} of {} hosts failed.", hosts.len()),
            caller: CallerFailure::Same,
        });
    }
    Ok(())
}

/// Whether a host's part of `-All` needs AWS: its record holds an instance ID, or is `ready`, whose
/// stack then gives one. Any other host is one whose first `provision` has not made its instance.
fn needs_aws(host: &HostRef) -> bool {
    host.instance_id.is_some() || host.state == HostState::Ready
}

/// A failed step's message as the cause in a sentence: without its `agentspace: ` prefix and its
/// last period.
fn cause(message: &str) -> &str {
    let text = message.strip_prefix("agentspace: ").unwrap_or(message);
    text.strip_suffix('.').unwrap_or(text)
}

/// `up` (operator.md, up): reads the host's instance ID, starts the host and waits for it, ending
/// with `Ready: <id>`, then pushes the token over `alias`, which is `-Alias` or the host's own,
/// unless this is a nested `up` (`AGENTSPACE_NESTED` was set as the program started). The push
/// never fails the command.
///
/// **A person's `up` of a host, not nested, first makes the operator's key, certificate and alias
/// for it**, whether or not the push is due. A failure there is a push
/// failure: it names its cause, skips the push and fails nothing.
pub fn up(parts: &Parts, host: &HostRef, alias: Option<&str>) -> Result<(), Failure> {
    let cache = HostCache::keyed(&parts.ctx.home, &host.key);
    let id = start_and_wait(parts, host, &cache)?;
    if parts.ctx.nested {
        return Ok(());
    }
    if let Err(failure) = parts.reach.access_keyed(parts.ctx, parts.ca_env, &host.key) {
        parts.say.warning(&format!(
            "agentspace: Could not send the localswim token, because {}; the board will not work on the host this session.",
            cause(&failure.message)
        ));
        return Ok(());
    }
    parts.reach.push(
        parts.ctx,
        parts.say,
        &id,
        alias.unwrap_or(&host.alias),
        &host.stamp_host(),
    );
    Ok(())
}

/// `up`'s start and wait (operator.md, Starting a host and waiting for it), for the host's stack
/// and its record's instance ID, on every platform through the host's seam: its patch check's
/// question, its Session Manager document and its patch messages are the seam's rows (operator.md,
/// The platform seam), and both Linux platforms' rows are today's, byte for byte. A row that fails
/// ends the step with its own message before any AWS call (agentspace-box, `start_and_wait_on`).
/// A record whose platform has no seam fails as not built, before any AWS call: no command line
/// names one, since `-Platform` takes only a supported platform. The step is given the host's own
/// operator alias, `agentspace-host.<host name>`, which its deadline's message names whatever log
/// command the host's seam names after it (operator.md, Starting a host and waiting for it, "At
/// the deadline"; D91, D128, D144 C1); `-Alias`, the push's, never reaches it.
///
/// **What this command found ready is noted for the programs it starts from then on** (D172 K13):
/// any earlier note is forgotten first, so a step that fails leaves none, and the instance is noted
/// once the step has succeeded. **A nested `up` does not wait again** for the running instance its
/// own command found ready ([`Reach::ready_instance`]); one that is not nested never asks.
fn start_and_wait(parts: &Parts, host: &HostRef, cache: &HostCache) -> Result<String, Failure> {
    agentspace_run::forget_ready_instance();
    let seam = parts.reach.seam(&host.key.platform).ok_or_else(not_built)?;
    // D268 J10. A nested connection uses its parent's return. A held lock
    // still allows a running host through the normal gate (D138 O1).
    if !parts.ctx.nested {
        // As in the shared start step, a failed platform row precedes any AWS call.
        seam.patch_check_command()?;
        let home = &parts.ctx.home;
        if let Some(_lock) = agentspace_hosts::try_run_lock_keyed(home, &host.key)
            .map_err(|error| crate::provision_gate::cannot_take(home, &host.key, &error))?
        {
            let state = parts.reach.lease_state_dir(parts.ctx);
            boot_return::ensure(parts.aws, home, &state, &host.key)?;
        }
    }
    // Step 1a (operator.md, up; D138, O1; #0342): the host's `provision.lock` is tried, without
    // waiting, before a stopped host is started. The try is here, in `up`'s own start, and never in
    // the shared step below, which a provisioning run's own start also runs, under its lock.
    crate::provision_gate::refuse_while_a_run_holds_the_lock(
        parts.aws,
        &host.region,
        &parts.ctx.home,
        &host.key,
        cache,
        &host.stack,
    )?;
    let known_ready = if parts.ctx.nested {
        parts.reach.ready_instance()
    } else {
        None
    };
    agentspace_box::start_and_wait_known_ready_on(
        parts.aws,
        &host.region,
        parts.say,
        parts.clock,
        cache,
        &host.stack,
        &host.alias,
        seam,
        // A person's `up` starts its host whatever the leases say, and logs it (D171 G1 and G3).
        &agentspace_sync::LoggedStart::operator(parts.ctx, &host.key),
        known_ready.as_deref(),
    )
    .inspect(|id| agentspace_run::note_ready_instance(id))
}

/// The host's instance ID: from its record, or from its stack's output when the record has none,
/// writing it into the record then. The record is the host's own, by its key, and the stack's read
/// is made in the host's region (D183 R2).
pub(crate) fn instance_id(parts: &Parts, host: &HostRef) -> Result<String, Failure> {
    let cache = HostCache::keyed(&parts.ctx.home, &host.key);
    agentspace_box::instance_id(
        parts.aws,
        &host.region,
        &cache as &dyn InstanceIdCache,
        &host.stack,
    )
}

/// The host's key, certificate and alias, by its key.
pub(crate) fn sign(parts: &Parts, host: &HostRef) -> Result<(), Failure> {
    parts.reach.access_keyed(parts.ctx, parts.ca_env, &host.key)
}

/// `Platform  <platform>`, for a host off `linux/arm64`, the label padded to 10 characters: part of
/// `status`'s report, so it prints whatever `-Quiet` says, and needs no AWS call. A `linux/arm64`
/// host gets none, as before (D91, pin P57 of v0.12-T01).
fn report_platform(parts: &Parts, host: &HostRef) {
    if !host.key.is_linux_arm64() {
        parts
            .report
            .report(&format!("Platform  {}", host.key.platform));
    }
}

/// Both forms of `status` give the hostname used by a lease. An unreadable lease file
/// gives no last use, since it cannot show that the host has never been used.
fn report_usage(parts: &Parts, host: &HostRef, leases: Option<&LeaseView>) {
    parts.report.report(&format!("Hostname  {}", host.key.host));
    if let Some(view) = leases {
        parts
            .report
            .report(&view.last_used_line(&host.key, |end| parts.reach.local_offset(end)));
    }
}

/// `down` (operator.md, down): stops the host, then writes its alias and signs a fresh one-hour
/// certificate for it. A failure there fails `down`, and the stop
/// already requested stands.
pub fn down(parts: &Parts, host: &HostRef) -> Result<(), Failure> {
    stop(parts, host)?;
    sign(parts, host)
}

/// The stop alone: asks EC2 to stop the instance, whatever state it is in, and prints
/// `Stopping <id>.` once the request is accepted. It does not wait. `down -All` runs it for each
/// host, and signs nothing. Before the request, it forgets any instance noted ready, whether or not
/// the request is accepted (D172 K13).
pub(crate) fn stop(parts: &Parts, host: &HostRef) -> Result<(), Failure> {
    stop_saying_first(parts, host, None)
}

/// [`stop`], with the progress line `first`, if any, just before `Stopping <id>.`: like that line, it is
/// said once EC2 has taken the request, and of no other stop.
pub(crate) fn stop_saying_first(
    parts: &Parts,
    host: &HostRef,
    first: Option<&str>,
) -> Result<(), Failure> {
    let id = instance_id(parts, host)?;
    agentspace_run::forget_ready_instance();
    parts.aws.call(&Call {
        region: &host.region,
        service: "ec2",
        operation: "stop-instances",
        args: &["--instance-ids", &id],
        output: Output::Checked,
    })?;
    if let Some(first) = first {
        parts.say.progress(first, None);
    }
    parts.say.progress(&format!("Stopping {id}."), None);
    Ok(())
}

pub(crate) const DESCRIBE_INSTANCES: &str = "ec2 describe-instances";
const DESCRIBE_VOLUMES: &str = "ec2 describe-volumes";
const DESCRIBE_INSTANCE_INFORMATION: &str = "ssm describe-instance-information";

pub(crate) const STATE_NAME: Member = Member {
    pointer: "/State/Name",
    path: "Reservations[0].Instances[0].State.Name",
};
const INSTANCE_TYPE: Member = Member {
    pointer: "/InstanceType",
    path: "Reservations[0].Instances[0].InstanceType",
};
const LAUNCH_TIME: Member = Member {
    pointer: "/LaunchTime",
    path: "Reservations[0].Instances[0].LaunchTime",
};
const ROOT_DEVICE_NAME: Member = Member {
    pointer: "/RootDeviceName",
    path: "Reservations[0].Instances[0].RootDeviceName",
};
/// No `BlockDeviceMappings` element with the `RootDeviceName`, or one with no `Ebs.VolumeId`
/// (operator.md, Calls by command, the text after FB-08's table; architect, 2026-11-19, for
/// E0.06-T03-S01).
const ROOT_VOLUME_ID: Member = Member {
    pointer: "",
    path: "Reservations[0].Instances[0].BlockDeviceMappings[].Ebs.VolumeId",
};
const VOLUME_SIZE: Member = Member {
    pointer: "/Size",
    path: "Volumes[0].Size",
};
const PING_STATUS: Member = Member {
    pointer: "/PingStatus",
    path: "InstanceInformationList[0].PingStatus",
};

/// A member of one element of an answer: its JSON pointer in that element, and its path as Calls by
/// command writes it. **The path is the same whichever element was read**: `status -All`'s answers
/// hold every host of a region, and its messages say `[0]` all the same (D191 I2).
#[derive(Clone, Copy)]
pub(crate) struct Member {
    pub(crate) pointer: &'static str,
    path: &'static str,
}

/// `agentspace: Unexpected answer from <call>: no <member>.` (operator.md, Calls by command,
/// FB-08), which a caller sees as "Could not reach the host".
pub(crate) fn unexpected(call: &str, member: Member) -> Failure {
    Failure {
        message: format!(
            "agentspace: Unexpected answer from {call}: no {}.",
            member.path
        ),
        caller: CallerFailure::CouldNotReach,
    }
}

fn string_member<'v>(element: &'v Value, call: &str, member: Member) -> Result<&'v str, Failure> {
    element
        .pointer(member.pointer)
        .and_then(Value::as_str)
        .ok_or_else(|| unexpected(call, member))
}

/// The instance's members `status` and `grow` read (operator.md, Calls by command, FB-08): each
/// reads only its own, and a member it does not read never fails it.
struct Described {
    state: String,
    instance_type: Option<String>,
    /// The root volume's ID, absent only on a stopped machine without
    /// a boot disk or an instance that is going away ([`going_away`]).
    volume_id: Option<String>,
    /// The exact launch identifies a boot snapshot and dates the guard's stop.
    launch_time: Option<String>,
}

/// Whether EC2's state name is one in which the instance is going away, and its root volume may
/// already be detached: `shutting-down` or `terminated` (operator.md, status; #0278).
fn going_away(state: &str) -> bool {
    matches!(state, "shutting-down" | "terminated")
}

impl Described {
    /// The first missing member fails the read. A stopped machine may have
    /// no mapping at its root device (D269 P1). Only an instance going away
    /// may also lack the list or a root entry's volume ID (#0278).
    fn of(element: &Value, with_type: bool) -> Result<Described, Failure> {
        let state = string_member(element, DESCRIBE_INSTANCES, STATE_NAME)?.to_string();
        let instance_type = if with_type {
            Some(string_member(element, DESCRIBE_INSTANCES, INSTANCE_TYPE)?.to_string())
        } else {
            None
        };
        let volume_id = match BootVolume::of(element) {
            BootVolume::Attached(id) => Some(id.to_string()),
            BootVolume::UnknownDevice => {
                return Err(unexpected(DESCRIBE_INSTANCES, ROOT_DEVICE_NAME));
            }
            BootVolume::Absent if state == "stopped" => None,
            _ if going_away(&state) => None,
            _ => return Err(unexpected(DESCRIBE_INSTANCES, ROOT_VOLUME_ID)),
        };
        let launch_time = element
            .pointer(LAUNCH_TIME.pointer)
            .and_then(Value::as_str)
            .map(str::to_string);
        Ok(Described {
            state,
            instance_type,
            volume_id,
            launch_time,
        })
    }

    fn needs_snapshot(&self) -> bool {
        self.volume_id.is_none() && self.state == "stopped"
    }

    fn is_running(&self) -> bool {
        self.state == "running"
    }
}

/// The `Size`, in GiB, of a volume's element of `Volumes[]`, or the failure for one with none, the
/// answer that holds no such element included.
fn size_of(element: Option<&Value>) -> Result<i64, Failure> {
    element
        .and_then(|element| element.pointer(VOLUME_SIZE.pointer))
        .and_then(Value::as_i64)
        .ok_or_else(|| unexpected(DESCRIBE_VOLUMES, VOLUME_SIZE))
}

/// Whether an instance's element of `InstanceInformationList[]` says its agent is `Online`.
fn is_online(element: &Value) -> Result<bool, Failure> {
    Ok(string_member(element, DESCRIBE_INSTANCE_INFORMATION, PING_STATUS)? == "Online")
}

/// One `ec2 describe-instances --instance-ids <id>` (JSON), and what [`Described::of`] reads of its
/// first element.
fn describe_instance(
    aws: &dyn Aws,
    region: &str,
    id: &str,
    with_type: bool,
) -> Result<Described, Failure> {
    let answer = aws.call(&Call {
        region,
        service: "ec2",
        operation: "describe-instances",
        args: &["--instance-ids", id],
        output: Output::Json,
    })?;
    let element = answer.pointer("/Reservations/0/Instances/0");
    let value = element.unwrap_or(&Value::Null);
    let instance = Described::of(value, with_type)?;
    if with_type && instance.needs_snapshot() && value["InstanceId"] != id {
        return Err(unexpected(DESCRIBE_INSTANCES, ROOT_VOLUME_ID));
    }
    Ok(instance)
}

/// One `ec2 describe-volumes --volume-ids <vol>` (JSON): `Volumes[0].Size`, in GiB.
fn volume_size(aws: &dyn Aws, region: &str, volume_id: &str) -> Result<i64, Failure> {
    let answer = aws.call(&Call {
        region,
        service: "ec2",
        operation: "describe-volumes",
        args: &["--volume-ids", volume_id],
        output: Output::Json,
    })?;
    size_of(answer.pointer("/Volumes/0"))
}

/// Whether Session Manager reports the instance's agent `Online`, from one
/// `ssm describe-instance-information` (JSON). An empty list is not online.
fn ssm_online(aws: &dyn Aws, region: &str, id: &str) -> Result<bool, Failure> {
    let filter = format!("Key=InstanceIds,Values={id}");
    let answer = aws.call(&Call {
        region,
        service: "ssm",
        operation: "describe-instance-information",
        args: &["--filters", &filter],
        output: Output::Json,
    })?;
    let list = answer
        .pointer("/InstanceInformationList")
        .and_then(Value::as_array)
        .ok_or_else(|| unexpected(DESCRIBE_INSTANCE_INFORMATION, PING_STATUS))?;
    list.first().map_or(Ok(false), is_online)
}

/// What AWS says of one host, for the report's five lines.
struct Reading {
    id: String,
    instance: Described,
    /// The root volume's size in GiB. `None` only for an instance with no `volume_id`.
    volume_size: Option<i64>,
    /// A verified boot snapshot for a stopped host with no root mapping.
    away: Option<String>,
    /// Whether Session Manager reports the agent `Online`. `None` for an instance that is not
    /// `running`, which it is not asked about.
    online: Option<bool>,
}

impl Reading {
    fn record_snapshot(
        &mut self,
        parts: &Parts,
        host: &HostRef,
        snapshots: &agentspace_driver_ec2::limits::boot::Regional,
    ) -> Result<(), Failure> {
        use agentspace_sync::boot_disk::{State, saved_state};

        let absent = || unexpected(DESCRIBE_INSTANCES, ROOT_VOLUME_ID);
        let launch = self.instance.launch_time.as_deref().ok_or_else(absent)?;
        let items = snapshots
            .get(&host.host_name())
            .ok_or_else(absent)?
            .as_ref()
            .map_err(Failure::clone)?;
        let State::Away { gib, of, since } = saved_state(items, &self.id, launch) else {
            return Err(absent());
        };
        self.away = Some(format!(
            "put away, {gib:.1} of {of} GiB, since {}",
            status::saved_since(since, parts.reach.local_offset(since))
        ));
        Ok(())
    }
}

/// `status -Host`'s reading of its one host, a call at a time.
fn read_host(parts: &Parts, host: &HostRef) -> Result<Reading, Failure> {
    let id = instance_id(parts, host)?;
    let instance = describe_instance(parts.aws, &host.region, &id, true)?;
    // No volume call for a stopped machine without a boot disk or a detached
    // root volume on an instance going away.
    let volume_size = match &instance.volume_id {
        Some(volume_id) => Some(volume_size(parts.aws, &host.region, volume_id)?),
        None => None,
    };
    let online = if instance.is_running() {
        Some(ssm_online(parts.aws, &host.region, &id)?)
    } else {
        None
    };
    let mut reading = Reading {
        id,
        instance,
        volume_size,
        away: None,
        online,
    };
    if reading.instance.needs_snapshot() {
        let snapshots = agentspace_sync::boot_disk::regional(parts.aws, &host.region)?;
        reading.record_snapshot(parts, host, &snapshots)?;
    }
    Ok(reading)
}

/// `status` (operator.md, status): the host's name, last use when known and five lines about the
/// instance, to stderr, whatever `-Quiet` says. Only the optional platform line precedes a failed
/// call. It never starts the host. **It then writes
/// the host's alias and signs a fresh one-hour certificate**, and a
/// failure there fails `status` after its report.
pub fn status(parts: &Parts, host: &HostRef) -> Result<(), Failure> {
    // A host off `linux/arm64` gets `Platform  <platform>` first, before its hostname, as `status -All`
    // prints it (pin P57 of v0.12-T01).
    report_platform(parts, host);
    let reading = read_host(parts, host)?;
    let lease_dir = parts.reach.lease_state_dir(parts.ctx);
    let view = status::read_leases(&lease_dir, status::unix_seconds(parts.clock.utc_now()));
    report_usage(parts, host, view.as_ref().ok());
    // The count and guard lines, and their need for `LaunchTime`, remain exclusive to `-All`.
    report_status(parts, host, &reading, None)?;
    sign(parts, host)
}

/// The five lines of a host that was read, and, for `status -All` when its lease state file was read
/// (`leases`), the `Leases` line and the `Guard` line after them (`status::LeaseView::lines`).
///
/// **It makes no AWS call**: every call the lines need has succeeded by then, in [`read_host`] for
/// `status -Host` and in region_status.rs for `status -All`. It signs nothing.
///
/// A running host that no live lease explains needs its `LaunchTime`, from the same answer: one
/// that is missing, or not of its form, fails the host's part before its five lines.
fn report_status(
    parts: &Parts,
    host: &HostRef,
    reading: &Reading,
    leases: Option<&LeaseView>,
) -> Result<(), Failure> {
    let Reading { id, instance, .. } = reading;
    // An instance going away whose root volume is already detached gets `Disk      -` (operator.md,
    // status; pin T02-S03-P1 of v1.0-T02).
    let disk = match (&instance.volume_id, reading.volume_size) {
        // `gp3` is a constant (operator.md, status; Q16).
        (Some(volume_id), Some(size)) => format!("{size} GiB gp3 ({volume_id})"),
        (None, _) if instance.needs_snapshot() => reading
            .away
            .clone()
            .ok_or_else(|| unexpected(DESCRIBE_INSTANCES, ROOT_VOLUME_ID))?,
        _ => "-".to_string(),
    };
    let ssm = match reading.online {
        Some(true) => "online",
        Some(false) => "not yet",
        None => "-",
    };
    // The `LaunchTime` is read only for a host that gets a `Guard` line, and fails its part before
    // any line prints (operator.md, status -All).
    let launch_time = match leases {
        Some(view) if view.needs_launch_time(&host.key, &instance.state) => Some(
            instance
                .launch_time
                .as_deref()
                .and_then(status::parse_launch_time)
                .ok_or_else(|| unexpected(DESCRIBE_INSTANCES, LAUNCH_TIME))?,
        ),
        _ => None,
    };
    let instance_type = instance.instance_type.as_deref().unwrap_or_default();
    for line in [
        format!("Instance  {id}"),
        format!("State     {}", instance.state),
        format!("Type      {instance_type}"),
        format!("Disk      {disk}"),
        format!("SSM       {ssm}"),
    ] {
        parts.report.report(&line);
    }
    if let Some(view) = leases {
        for line in view.lines(&host.key, &instance.state, launch_time, &|unix| {
            parts.reach.clock_time(unix)
        }) {
            parts.report.report(&line);
        }
    }
    Ok(())
}

/// How long `grow` waits before the online grow's ssh (operator.md, grow, step 3).
const GROW_WAIT: Duration = Duration::from_secs(10);

/// `grow`'s remote step for the host, on every platform: the seam's online grow, in the seam's
/// remote command form (operator.md, The platform seam, the online grow and remote command form
/// rows; grow, step 3). Both Linux platforms' text is today's, byte for byte, from
/// agentspace-platforms. A row's failure fails `grow` with the row's message, after the volume's
/// change, which stands; a record whose platform has no seam fails as not built.
fn grow_remote_command(parts: &Parts, host: &HostRef) -> Result<String, Failure> {
    let seam = parts.reach.seam(&host.key.platform).ok_or_else(not_built)?;
    seam.remote_command(&seam.grow_script()?)
}

/// `grow` (operator.md, grow): grows the host's root volume by `gib` GiB, and the root filesystem
/// with it, online when the instance is running.
///
/// The host's key, certificate and alias are made after step 2, whether or
/// not the host is running, and before step 3's ssh, which goes through the host's alias. A failure
/// there fails `grow`, and the volume's change stands.
///
/// **A change that AWS refuses because it is still making its last one has a line of its own**, since that one
/// can take hours (D234 P5).
///
/// **It holds the host's `provision.lock` to its end, and changes nothing while the host's stack changes or
/// its machine starts** (D252 A8), as `disk` does. A host that is stopped is grown all the same.
pub fn grow(parts: &Parts, host: &HostRef, gib: i32) -> Result<(), Failure> {
    let _lock = take_run_lock(&parts.ctx.home, &host.key, "no disk was changed")?;
    // Keep the lock through the ordinary disk gate and grow. No start is needed.
    let state_dir = parts.reach.lease_state_dir(parts.ctx);
    boot_return::ensure(parts.aws, &parts.ctx.home, &state_dir, &host.key)?;
    let id = instance_id(parts, host)?;
    let instance = describe_instance(parts.aws, &host.region, &id, false)?;
    // `grow` needs the root volume in every state: one that is missing fails it, as before #0278.
    let volume = instance
        .volume_id
        .as_deref()
        .ok_or_else(|| unexpected(DESCRIBE_INSTANCES, ROOT_VOLUME_ID))?;
    let (name, state) = (host.host_name(), Some(instance.state.as_str()));
    may_change_disks(parts.aws, &host.region, &host.stack, &name, state)?;
    let size = volume_size(parts.aws, &host.region, volume)?;
    let new = size + i64::from(gib);
    parts.say.progress(
        &format!(
            "Growing {volume} from {size} to {new} GiB (AWS allows four changes of a volume in 24 hours, each once the one before has completed)..."
        ),
        None,
    );
    let new_text = new.to_string();
    let grown = parts.aws.call(&Call {
        region: &host.region,
        service: "ec2",
        operation: "modify-volume",
        args: &["--volume-id", volume, "--size", &new_text],
        output: Output::Checked,
    });
    grown.map_err(|e| match e {
        AwsError::Failed(text) if text.contains("(IncorrectModificationState)") => Failure {
            message: format!(
                "agentspace: AWS is still making its last change of {volume}, which can take hours, so nothing was grown; run the same command again once it is done."
            ),
            caller: CallerFailure::Same,
        },
        other => Failure::from(other),
    })?;
    sign(parts, host)?;
    if instance.state == "running" {
        parts.say.progress("Growing the filesystem online...", None);
        parts.clock.sleep(GROW_WAIT);
        let command = grow_remote_command(parts, host)?;
        let exit = parts.remote.ssh(
            &["-o", "ClearAllForwardings=yes", &host.alias],
            Some(&command),
        )?;
        if exit != 0 {
            return Err(Failure {
                message: format!(
                    "agentspace: Growing the filesystem online failed; the volume is already {new} GiB, and the filesystem grows on its own at next boot."
                ),
                caller: CallerFailure::CouldNotReach,
            });
        }
    } else {
        parts
            .say
            .progress("The filesystem grows on its own at next boot.", None);
    }
    Ok(())
}

mod region_status;

#[cfg(test)]
mod tests;
