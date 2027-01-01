//! Replace one live lease in one commit (D261 G5). RFC 2119 keywords apply.
//! Nothing that can start a run or remove a credential MAY precede the write.

use agentspace_driver_api::{LeaseRef, ObserveRequest, PlaceRequest, Placed};
use agentspace_hosts::{lease_key, lease_on_host};
use agentspace_state::{
    OutputKind, Record, format_time, is_live, lease_document, lock, read, write,
};
use serde_json::Value;

use super::create::draw_id;
use super::show::{Wait, show, wait_bound};
use super::sign_in;
use super::support::{
    Purpose, check_value, checked, confirm_stop, context, driver_failure, failed, find_lease, flag,
    keep_stable, lease_id, paths, state_dir, store_error, stored_driver,
};
use crate::{ErrorCode, LeaseError, ParsedCommand, Sub, World, parse::WAIT};

fn refused(id: &str, reason: &str) -> LeaseError {
    LeaseError {
        code: ErrorCode::CannotResize,
        message: format!("{reason} The lease is unchanged."),
        field: None,
        lease_id: Some(id.to_owned()),
        state: None,
    }
}

fn eligible(
    cmd: &ParsedCommand,
    leases: &[Record],
    id: &str,
    now: i64,
) -> Result<usize, LeaseError> {
    let index = find_lease(leases, id, cmd.asked_by.as_ref())?;
    let old = &leases[index];
    if !is_live(old, now) {
        return Err(refused(id, "Only a live lease can be resized."));
    }
    if old.state == "pending" && !old.disks.is_empty() {
        return Err(refused(
            id,
            "The lease's disks are still being set up. Wait until it is ready, or release it and ask again.",
        ));
    }
    let key = lease_key(old);
    if leases
        .iter()
        .any(|r| r.id != id && lease_on_host(r, &key) && is_live(r, now))
    {
        return Err(refused(id, "Another live lease holds this host."));
    }
    confirm_stop(cmd, &key)?;
    Ok(index)
}

struct Request {
    size: String,
    gpu: Option<String>,
    memory_gib: Option<u32>,
    fast_scratch: bool,
}

fn request(cmd: &ParsedCommand) -> Result<Request, LeaseError> {
    Ok(Request {
        size: check_value(
            flag(cmd, "size").unwrap_or_default(),
            "size",
            agentspace_values::size,
        )?,
        gpu: flag(cmd, "gpu")
            .map(|v| check_value(v, "gpu", agentspace_values::gpu))
            .transpose()?,
        memory_gib: flag(cmd, "memory")
            .map(|v| check_value(v, "memory", agentspace_values::memory))
            .transpose()?,
        fast_scratch: crate::parse::requests_nvme(cmd),
    })
}

fn replacement(ask: Request, old: &Record, driver: &str) -> Record {
    Record {
        id: String::new(),
        project: old.project.clone(),
        host: Some(lease_key(old).host),
        platform: old.platform.clone(),
        profile: old.profile.clone(),
        for_project: old.for_project.clone(),
        label: old.label.clone(),
        ttl_seconds: old.ttl_seconds,
        size: ask.size,
        gpu: ask.gpu,
        memory_gib: ask.memory_gib,
        fast_scratch: ask.fast_scratch,
        class: None,
        disks: Vec::new(),
        sized_for: None,
        plan: None,
        plan_source: None,
        resident: false,
        state: "pending".to_owned(),
        driver: Some(driver.to_owned()),
        created_at: String::new(),
        touched_at: None,
        // The same write releases the predecessor. The link keeps its hold
        // open until this lease ends, even during provisioning (D266 P6).
        disks_end: old.disks_end,
        retain: Vec::new(),
        silent: false,
        continues: Some(old.id.clone()),
        expires_at: None,
        released_at: None,
        ssh: None,
        reasons: None,
    }
}

fn accepted(placed: Placed, id: &str) -> Result<(), LeaseError> {
    match placed {
        Placed::Pending => Ok(()),
        Placed::Unsatisfiable { reasons } => {
            let Some(reason) = reasons.first() else {
                return Err(refused(id, "The requested size cannot be supplied."));
            };
            let mut error = refused(id, &reason.message);
            if reason.code == "over_limit" {
                error.code = ErrorCode::OverLimit;
                error.lease_id = None;
            }
            Err(error)
        }
        Placed::UnknownProject => Err(refused(id, "This project is no longer listed.")),
        Placed::InvalidHost { .. } => {
            Err(refused(id, "This name is taken. Choose another host name."))
        }
        Placed::Ready { .. } => Err(failed(
            Sub::Resize,
            "The lease driver issued a credential during a check.",
        )),
    }
}

pub fn resize(cmd: &ParsedCommand, world: &World<'_>) -> Result<Value, LeaseError> {
    let begun = (world.now)();
    let id = lease_id(cmd)?;
    let ask = request(cmd)?;
    let paths = paths(world)?;
    let dir = state_dir(&paths, Sub::Resize)?;
    // A foreign ID and an absent one return before either the sign-in
    // check or the more expensive placement reads. The laptop keeps its
    // usual sign-in order.
    super::support::check_scope(cmd, dir, &id)?;
    sign_in::check(world, &paths, Sub::Resize, "The lease is unchanged.")?;
    let last_check = (world.now)();
    let first = read(dir).map_err(store_error)?;
    let original = &first.leases[eligible(cmd, &first.leases, &id, last_check)?];
    let driver = stored_driver(world, original, Sub::Resize)?;
    let ctx = context(world, &paths, Sub::Resize, Purpose::Place)?;
    let mut new = replacement(ask, original, driver.name());
    let resize_type = agentspace_driver_ec2::lease_type_on(&new.platform, (&new).into());
    for _ in 0..2 {
        let seen = driver
            .observe(
                &ObserveRequest {
                    home: &ctx.home,
                    state_dir: dir,
                    project: &new.project,
                    platform: &new.platform,
                    host: new.host.as_deref(),
                    disks: &[],
                    resize_type,
                },
                world.var,
            )
            .map_err(|f| driver_failure(cmd, &f))?;
        let held = lock(dir).map_err(store_error)?;
        let now = (world.now)();
        let mut file = read(dir).map_err(store_error)?;
        let index = eligible(cmd, &file.leases, &id, now)?;
        let old = &file.leases[index];
        if old != original {
            return Err(refused(
                &id,
                "The lease changed during the request. Try again.",
            ));
        }
        new.id = draw_id(world, &file, &new.project)?;
        // Even after a clock step, the two sides share one instant, no
        // earlier than the start of the lease that is being replaced.
        new.created_at = format_time(now).max(original.created_at.clone());
        new.touched_at = Some(new.created_at.clone());
        let req = PlaceRequest {
            id: &new.id,
            project: &new.project,
            platform: &new.platform,
            host: new.host.as_deref(),
            profile: &new.profile,
            size: &new.size,
            ttl_seconds: u32::try_from(new.ttl_seconds)
                .map_err(|_| refused(&id, "The recorded TTL is invalid."))?,
            gpu: new.gpu.as_deref(),
            class: None,
            memory_gib: new.memory_gib,
            disks: &[],
            fast_scratch: new.fast_scratch,
        };
        let Some(placed) = driver
            .replace(&ctx, &req, &id, &seen)
            .map_err(|f| driver_failure(cmd, &f))?
        else {
            continue;
        };
        accepted(placed, &id)?;
        let lease = LeaseRef {
            id: &id,
            project: &original.project,
            platform: &original.platform,
            host: original.host.as_deref(),
        };
        driver
            .check_release(&ctx, &lease)
            .map_err(|f| driver_failure(cmd, &f))?;
        checked(lease_document(&new, now), OutputKind::Lease, Sub::Resize)?;
        let reversed = super::release_disks::protect(&mut file.leases, &lease_key(original), now);
        new.disks_end &= !reversed;
        let old = &mut file.leases[index];
        old.state = "released".to_owned();
        old.released_at = Some(new.created_at.clone());
        old.ssh = None;
        let new_id = new.id.clone();
        file.leases.push(new);
        write(dir, &file, &held).map_err(store_error)?;
        if reversed {
            super::release_disks::clock_notice(world);
        }
        if original.state == "ready" {
            keep_stable(
                Sub::Resize,
                cmd.asked_by.is_some(),
                paths.home(),
                Some(&ctx.ssh_dir),
                &file.leases,
                &file.leases[index],
                now,
            );
        }
        let on_caller = cmd.asked_by.as_ref() == Some(&lease_key(original));
        let cleanup = if on_caller {
            driver.release_self(&ctx, &lease, false)
        } else {
            driver.release_without_stop(&ctx, &lease)
        };
        if cleanup.is_err() {
            crate::run::warn(format!(
                "The lease was resized. Retry release of {id} to finish cleaning up its credentials."
            ));
        }
        drop(held);

        // The first poll also asks for the run when --wait was omitted.
        let expired = || {
            Err(sign_in::failure(
                Sub::Resize,
                &format!("The replacement lease {new_id} was kept."),
            ))
        };
        // A restart would take the caller's connection before a second poll.
        // The first poll still starts provisioning, just as without --wait.
        let requested = flag(cmd, WAIT).is_some();
        if requested && on_caller {
            crate::run::warn(
                "This host may restart to resize. Returning the new lease without waiting.".into(),
            );
        }
        let wait = (requested && !on_caller).then(|| Wait {
            begun,
            bound: wait_bound(world),
            checked: last_check,
            expired: &expired,
        });
        return show(world, &paths, dir, &new_id, now, wait.as_ref(), cmd);
    }
    Err(failed(
        Sub::Resize,
        "The host changed twice during the request. The lease is unchanged. Try again.",
    ))
}
