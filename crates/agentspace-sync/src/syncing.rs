//! `sync` for one host, and `sync -All` (docs/operator.md, sync, and Every host at once: `-All`;
//! D46, D49, D50, D55, D91, D94; #0652).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **`sync` is [`crate::setup`] with the platform's sync steps**, over the connections a new host is set up
//!   over. This module holds what comes before it, whose order decides what reaches the host and MUST be: the CA's
//!   check before the host is touched, the operator's key, certificate and alias for the host, the platform's
//!   rows, then the start and wait.
//! - **Every connection goes through the host's alias**: `agentspace-host.<host name>`, with that
//!   host's push stamp, in the host's folder named by its host name (D91; pin P3 of v0.12-T03;
//!   D128).
//! - **The host is looked up as the command starts**, before any program starts, and again after a
//!   boot disk return that can correct its instance ID (D268 J10). A registry
//!   that cannot be read, or a host with no record, fails the command at once.
//! - **`sync -All` acts on every record in file order, every platform's**, prints
//!   `Host      <host name> (<stack>), <state>` to stderr before each one whatever `-Quiet` says,
//!   syncs only the `ready` ones, goes on past a host that failed, and ends with `agentspace: <n> of
//!   <m> hosts failed.` when any did. #0034's sign-in message ends it at once. It makes one archive and one
//!   compressed localswim CLI for each platform ([`Builds`]), and the skip message prints once.
//! - **The instance a part's own start and wait found ready is noted for the programs after it**
//!   (`agentspace_run::note_ready_instance`; D171 G7, D172 K13), so their nested `up` does not wait
//!   for it again. It is forgotten as each host's part of `sync -All` begins, before the start step.

use std::io::Write;

use agentspace_box::{Clock, start_and_wait_on};
use agentspace_hosts::{Host, HostKey, HostState, Hosts, RunLock};
use agentspace_operator_api::{
    Aws, CallerFailure, Context, Failure, HostPlatform, SIGN_IN_MESSAGE, Say,
};

use crate::Seams;
use crate::files::Places;
use crate::registry::{self, RegistryCache};
use crate::setup::{self, Builds, What};

/// Checks the CA, then makes the operator's key, a fresh certificate and the alias for the host:
/// `lease_disks::prepare` in a real command. A test off Windows, where no host's access can be made, gives
/// its own.
pub type Access<'a> = dyn Fn(&HostKey, &dyn HostPlatform) -> Result<(), Failure> + 'a;

/// What `sync` and `bootstrap` take from the host they act on.
pub(crate) struct Plan {
    pub(crate) host: Host,
    /// The host's key: its project and its record's platform.
    pub(crate) key: HostKey,
    /// The alias every ssh and scp goes through: the host's operator alias (D47, D91, D128).
    pub(crate) alias: String,
    pub(crate) cache: RegistryCache,
    /// The host's platform seam, or `None` for a record whose platform agentspace has no seam for.
    seam: Option<&'static dyn HostPlatform>,
}

impl Plan {
    pub(crate) fn for_record(places: &Places, host: &Host) -> Plan {
        let key = host.key();
        Plan {
            alias: key.operator_alias(),
            cache: RegistryCache::new(places.home(), host),
            host: host.clone(),
            key,
            seam: agentspace_platforms::for_platform(host.platform()),
        }
    }

    /// The host's platform seam, or the unsupported platform's message.
    pub(crate) fn platform(&self) -> Result<&'static dyn HostPlatform, Failure> {
        match self.seam {
            Some(seam) => Ok(seam),
            None => crate::seam_for(self.host.platform()),
        }
    }
}

/// The `linux/arm64` host of `project`, read once as the command starts.
pub(crate) fn plan(places: &Places, project: &str) -> Result<Plan, Failure> {
    let hosts = registry::read(places.home())?;
    let host = registry::find(&hosts, project)?;
    Ok(Plan::for_record(places, &host))
}

/// The host `key` names, read once as the command starts (D91). A platform agentspace has no seam
/// for is refused before the registry is read.
pub(crate) fn plan_keyed(places: &Places, key: &HostKey) -> Result<Plan, Failure> {
    crate::seam_for(&key.platform)?;
    let hosts = registry::read(places.home())?;
    let host = registry::find_keyed(&hosts, key)?;
    Ok(Plan::for_record(places, &host))
}

/// `sync` for the `linux/arm64` host of `project`.
pub fn sync_target(
    ctx: &Context,
    access: &Access<'_>,
    project: &str,
    say: &dyn Say,
    aws: &dyn Aws,
    seams: &Seams,
) -> Result<(), Failure> {
    let plan = plan(&Places::new(ctx), project)?;
    let builds = Invocation::Sync(&Builds::default());
    run(ctx, access, &plan, say, aws, seams, &builds)
}

/// `sync` for the host `key` (D91).
pub fn sync_key(
    ctx: &Context,
    access: &Access<'_>,
    key: &HostKey,
    say: &dyn Say,
    aws: &dyn Aws,
    seams: &Seams,
) -> Result<(), Failure> {
    let plan = plan_keyed(&Places::new(ctx), key)?;
    let builds = Invocation::Sync(&Builds::default());
    run(ctx, access, &plan, say, aws, seams, &builds)
}

/// `sync -All`.
pub fn sync_all(
    ctx: &Context,
    access: &Access<'_>,
    say: &dyn Say,
    aws: &dyn Aws,
    seams: &Seams,
) -> Result<(), Failure> {
    let places = Places::new(ctx);
    let hosts: Hosts = registry::read(places.home())?;
    let total = hosts.hosts.len();
    let builds = Invocation::Sync(&Builds::default());
    let mut failed = 0usize;
    for record in &hosts.hosts {
        // The programs of this host's part MUST NOT be given the last one's instance.
        agentspace_run::forget_ready_instance();
        // Whatever `-Quiet` says, so every line after it is that host's. The host is named by its
        // host name, which on `linux/arm64` is its project (pins P12 and P44 of v0.12-T01).
        let _ = writeln!(
            std::io::stderr(),
            "{:<10}{} ({}), {}",
            "Host",
            record.key().host_name(),
            record.stack,
            record.state.as_str()
        );
        if record.state != HostState::Ready {
            say.progress(
                &format!(
                    "Skipping: the host is {}; its next provisioning run syncs it.",
                    record.state.as_str()
                ),
                None,
            );
            continue;
        }
        let plan = Plan::for_record(&places, record);
        // A part whose patch run failed is not a failed part (P21).
        if let Err(failure) = run(ctx, access, &plan, say, aws, seams, &builds) {
            // #0034's message ends the command at once: every later host's AWS call would fail the
            // same way.
            if failure.message == SIGN_IN_MESSAGE {
                return Err(failure);
            }
            let _ = writeln!(std::io::stderr(), "{}", failure.message);
            failed += 1;
        }
    }
    if failed > 0 {
        return Err(Failure {
            message: format!("agentspace: {failed} of {total} hosts failed."),
            caller: CallerFailure::CouldNotReach,
        });
    }
    Ok(())
}

/// A deploy already returned the disk and still holds the lock. A standalone
/// sync takes that lock only for the return. Its builds can span several hosts.
pub(crate) enum Invocation<'a> {
    Sync(&'a Builds),
    Deploy(&'a RunLock),
}

/// D268 J10. The lock covers recovery and the fresh lookup, never the start.
/// A stale cached ID may have been replaced from the stack during recovery.
pub(crate) fn returned_plan(ctx: &Context, aws: &dyn Aws, key: &HostKey) -> Result<Plan, Failure> {
    let places = Places::new(ctx);
    let home = places.home();
    let lock = agentspace_hosts::try_run_lock_keyed(home, key).map_err(|_| {
        crate::step_failed("agentspace: The host's provisioning lock could not be taken.")
    })?;
    if lock.is_some() {
        let state = crate::provision::state_dir_for(ctx, &crate::PROCESS_ENV)?;
        crate::boot_return::ensure(aws, home, &state, key)?;
    }
    let plan = plan_keyed(&places, key)?;
    if lock.is_none() {
        // As for up, an existing connection needs no return. A mapped
        // root may still be awaiting verification by the lock holder.
        let region = plan.host.region();
        let id = agentspace_box::instance_id(aws, region, &plan.cache, &plan.host.stack)?;
        if agentspace_box::would_start(aws, region, &id)? {
            return Err(crate::step_failed(&format!(
                "agentspace: A provisioning run or resize for '{}' is under way; the host was not started.",
                key.operator_host()
            )));
        }
    }
    Ok(plan)
}

/// One host's part of `sync`, with `plan`'s alias in every call.
pub(crate) fn run(
    ctx: &Context,
    access: &Access<'_>,
    plan: &Plan,
    say: &dyn Say,
    aws: &dyn Aws,
    seams: &Seams,
    invocation: &Invocation<'_>,
) -> Result<(), Failure> {
    let platform = plan.platform()?;
    // The CA is checked before the host is touched. A missing, half-made, mismatched or loosened CA
    // never becomes a host's trusted CA (D17).
    access(&plan.key, platform)?;
    // The platform's rows are read before the host is started: a row that fails ends the part
    // before any AWS call, ssh or scp.
    platform.sync_plan()?;
    setup::row(platform)?;
    let returned;
    let (plan, builds) = match invocation {
        Invocation::Sync(builds) => {
            returned = returned_plan(ctx, aws, &plan.key)?;
            (&returned, *builds)
        }
        Invocation::Deploy(_held) => (plan, &Builds::default()),
    };
    let id = start_step(ctx, plan, platform, aws, say, seams.clock)?;
    do_to(
        What::Sync,
        ctx,
        access,
        plan,
        platform,
        &id,
        say,
        aws,
        seams,
        builds,
    )
}

/// Does `what` to `plan`'s host, whose access is made and whose instance `id` was found ready
/// ([`crate::setup::set_up`]). There is no run log.
#[expect(
    clippy::too_many_arguments,
    reason = "Three of them change from host to host, and the others are the whole command's"
)]
pub(crate) fn do_to(
    what: What,
    ctx: &Context,
    access: &Access<'_>,
    plan: &Plan,
    platform: &dyn HostPlatform,
    id: &str,
    say: &dyn Say,
    aws: &dyn Aws,
    seams: &Seams,
    builds: &Builds,
) -> Result<(), Failure> {
    let on = setup::On {
        what,
        builds,
        ctx,
        aws,
        say,
        seams,
        platform,
        key: &plan.key,
        id,
        region: plan.host.region(),
        sign: &|| access(&plan.key, platform),
        note: &|_, _, _| {},
    };
    setup::set_up(&on).map_err(|stopped| stopped.failure)
}

/// Starts the host of `sync` or `bootstrap` and waits for it, ending with `Ready: <id>`, and returns
/// its instance ID. The step is given the host's operator alias, `plan.alias`, which its
/// deadline's hint names (operator.md, From the command line; D144 C1). The instance is
/// noted for the programs after it once the step succeeds, and a failed step leaves none noted.
pub(crate) fn start_step(
    ctx: &Context,
    plan: &Plan,
    platform: &dyn HostPlatform,
    aws: &dyn Aws,
    say: &dyn Say,
    clock: &dyn Clock,
) -> Result<String, Failure> {
    // In the host's own region, its record's (D183 R2).
    start_and_wait_on(
        aws,
        plan.host.region(),
        say,
        clock,
        &plan.cache,
        &plan.host.stack,
        &plan.alias,
        platform,
        &crate::LoggedStart::operator(ctx, &plan.key),
    )
    .inspect(|id| agentspace_run::note_ready_instance(id))
}
