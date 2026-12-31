//! Facts for a placement, read before the lease and registry locks (D261 G7, G9, G11).

use std::ffi::OsString;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use agentspace_driver_api::{MachineState, ObservedMachine, ResizeOffer};
use agentspace_hosts::{self as hosts, HostState};
use serde_json::Value;

use agentspace_driver_api::{Failure, Observation, ObserveRequest};

pub(crate) fn observe(
    req: &ObserveRequest<'_>,
    var: &dyn Fn(&str) -> Option<OsString>,
) -> Result<Observation, Failure> {
    observe_for(req, var, req.resize_type.is_some())
}

/// A resize needs the zone even for a pending host that has a machine already.
pub(crate) fn observe_for(
    req: &ObserveRequest<'_>,
    var: &dyn Fn(&str) -> Option<OsString>,
    resize: bool,
) -> Result<Observation, Failure> {
    let key = hosts::HostKey::from_parts(req.project, req.platform, req.host);
    let registry = hosts::read(req.home).ok();
    let host = registry
        .as_ref()
        .and_then(|r| hosts::host_for_keyed(r, &key));
    let Some((host, id)) = host.and_then(|h| Some((h, h.instance_id.as_deref()?))) else {
        let mut seen = disk_facts(req, var, registry.as_ref())?;
        if let Some(ty) = req.resize_type {
            let region = match host {
                Some(host) => Some(host.region().to_owned()),
                None => agentspace_state::read_regions(req.home)
                    .ok()
                    .map(|r| r.current),
            };
            seen.resize_offer = region.and_then(|region| offerings(var, &region, ty));
        }
        return Ok(seen);
    };
    let holder = agentspace_state::read(req.state_dir).ok().and_then(|file| {
        let now = agentspace_state::now();
        file.leases
            .into_iter()
            .find(|l| crate::host::holds_host(std::slice::from_ref(l), &key, now))
            .map(|l| l.id)
    });
    let held = host.state == HostState::Ready && holder.is_some();
    let mut machine = ObservedMachine {
        holder,
        previous_type: host.instance_type.clone(),
        instance_id: id.to_owned(),
        region: host.region().to_owned(),
        instance_type: None,
        state: MachineState::Unchecked,
        zone: None,
    };
    // A disk request and the machine lookup can both take a network round trip.
    std::thread::scope(|scope| {
        let lookup = (resize || held).then(|| {
            let program = agentspace_run::aws_found_with(var).ok()?;
            std::thread::Builder::new()
                .spawn_scoped(scope, move || {
                    describe(&program.path, host.region(), id, Duration::from_secs(10))
                })
                .ok()
        });
        let mut seen = disk_facts(req, var, registry.as_ref())?;
        // Resize asks for no disks. Read offerings while the machine
        // lookup is in flight, independently of what its zone turns out to be.
        seen.resize_offer = req
            .resize_type
            .and_then(|ty| offerings(var, host.region(), ty));
        if let Some(worker) = lookup {
            if let Some((ty, state, zone)) = worker.and_then(|w| w.join().ok().flatten()) {
                machine.instance_type = Some(ty);
                machine.state = state;
                machine.zone = zone;
            } else {
                machine.state = MachineState::Unreadable;
            }
        }
        seen.machine = Some(machine);
        Ok(seen)
    })
}

fn describe(
    program: &Path,
    region: &str,
    id: &str,
    bound: Duration,
) -> Option<(String, MachineState, Option<String>)> {
    let answer = aws_json(
        program,
        &[
            "ec2",
            "describe-instances",
            "--region",
            region,
            "--output",
            "json",
            "--instance-ids",
            id,
        ],
        bound,
    )?;
    machine_answer(&answer, id)
}

fn offerings(
    var: &dyn Fn(&str) -> Option<OsString>,
    region: &str,
    ty: &str,
) -> Option<ResizeOffer> {
    let program = agentspace_run::aws_found_with(var).ok()?;
    let filter = format!("Name=instance-type,Values={ty}");
    let answer = aws_json(
        &program.path,
        &[
            "ec2",
            "describe-instance-type-offerings",
            "--region",
            region,
            "--output",
            "json",
            "--location-type",
            "availability-zone",
            "--filters",
            &filter,
        ],
        Duration::from_secs(10),
    )?;
    offer_answer(&answer, region, ty)
}

fn offer_answer(answer: &Value, region: &str, ty: &str) -> Option<ResizeOffer> {
    let mut zones = Vec::new();
    for row in answer["InstanceTypeOfferings"].as_array()? {
        let zone = row["Location"].as_str()?;
        if row["InstanceType"].as_str()? != ty || !agentspace_state::is_zone_of(zone, region) {
            return None;
        }
        zones.push(zone.to_owned());
    }
    Some(ResizeOffer {
        region: region.to_owned(),
        instance_type: ty.to_owned(),
        zones,
    })
}

/// Guard the read just like the sign-in check. No byte of either stream goes to a log.
/// A pipe held by a grandchild, a partial answer or an oversized answer fails closed.
fn aws_json(program: &Path, args: &[&str], bound: Duration) -> Option<Value> {
    const MAX: usize = 1024 * 1024;
    let deadline = Instant::now() + bound;
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped());
    agentspace_run::prepare_child_env(&mut cmd);
    let mut child = agentspace_run::start_guarded(&mut cmd).ok()?;
    let (tx, rx) = mpsc::channel();
    let pipe = child.stdout.take();
    let reader = std::thread::Builder::new().spawn(move || {
        let mut bytes = Vec::new();
        if let Some(pipe) = pipe
            && pipe.take((MAX + 1) as u64).read_to_end(&mut bytes).is_ok()
            && bytes.len() <= MAX
        {
            let _ = tx.send(bytes);
        }
    });
    let status = reader
        .ok()
        .and_then(|_| crate::sign_in::ended_by(&mut child, deadline));
    let Some(status) = status else {
        let _ = agentspace_push::end_process_tree(&mut child);
        let _ = crate::sign_in::ended_by(&mut child, Instant::now() + Duration::from_secs(1));
        return None;
    };
    if !status.success() {
        return None;
    }
    let bytes = rx
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn machine_answer(answer: &Value, id: &str) -> Option<(String, MachineState, Option<String>)> {
    let [reservation] = answer["Reservations"].as_array()?.as_slice() else {
        return None;
    };
    let [machine] = reservation["Instances"].as_array()?.as_slice() else {
        return None;
    };
    if machine["InstanceId"].as_str()? != id {
        return None;
    }
    let ty = machine["InstanceType"].as_str()?;
    let state = match machine["State"]["Name"].as_str()? {
        "running" => MachineState::Running,
        "pending" | "stopped" | "stopping" => MachineState::Waiting,
        _ => return None,
    };
    let zone = machine["Placement"]["AvailabilityZone"]
        .as_str()
        .filter(|z| hosts::is_zone_name(z));
    Some((ty.to_owned(), state, zone.map(str::to_owned)))
}

/// The disk limits and copies share one observation, even when the request asks for several disks.
fn disk_facts(
    req: &ObserveRequest<'_>,
    var: &dyn Fn(&str) -> Option<OsString>,
    registry: Option<&hosts::Hosts>,
) -> Result<Observation, Failure> {
    if req.disks.is_empty() {
        return Ok(Observation::default());
    }
    let disk_history =
        crate::limits::disk_history(req.state_dir, req.project, agentspace_state::now())?;
    let unavailable = || {
        crate::text::failure(
            "The disk inventory could not be checked. No lease was made.".to_owned(),
            Vec::new(),
        )
    };
    let hosts = registry.ok_or_else(unavailable)?;
    let ctx = agentspace_operator_api::Context {
        home: req.home.to_owned(),
        local_app_data: None,
        system_root: std::path::PathBuf::new(),
        nested: false,
    };
    let seam = var("AGENTSPACE_AWS_CMD");
    let path = var("PATH");
    let aws = agentspace_run::Runner::with_lookup(ctx, move |key| match key {
        "AGENTSPACE_AWS_CMD" => seam.clone(),
        "PATH" => path.clone(),
        _ => None,
    });
    let ids: Vec<_> = req.disks.iter().filter_map(|disk| disk.from).collect();
    let (disks, copies) = if ids.is_empty() {
        (
            crate::limits::data_disks(&aws, hosts, req.project)?,
            Vec::new(),
        )
    } else {
        let key = hosts::HostKey::from_parts(req.project, req.platform, req.host);
        let region = match hosts::host_for_keyed(hosts, &key) {
            Some(host) => host.region().to_owned(),
            None => {
                agentspace_state::read_regions(req.home)
                    .map_err(|_| unavailable())?
                    .current
            }
        };
        std::thread::scope(|scope| -> Result<_, Failure> {
            let inventory = std::thread::Builder::new()
                .spawn_scoped(scope, || {
                    crate::limits::data_disks(&aws, hosts, req.project)
                })
                .map_err(|_| unavailable())?;
            let copies =
                agentspace_copies::restore_sizes(&aws, &region, req.project, req.platform, &ids);
            let disks = inventory.join().map_err(|_| unavailable())??;
            Ok((disks, copies.map_err(|_| unavailable())?))
        })?
    };
    Ok(Observation {
        disks,
        copies,
        disk_history,
        ..Observation::default()
    })
}

/// True if the registry still identifies the machine that the lookup was made for.
pub(crate) fn matches_host(seen: &Observation, host: Option<&agentspace_hosts::Host>) -> bool {
    let actual = host.and_then(|h| {
        Some((
            h.instance_id.as_deref()?,
            h.region(),
            h.instance_type.as_deref(),
        ))
    });
    let expected = seen.machine.as_ref().map(|m| {
        (
            m.instance_id.as_str(),
            m.region.as_str(),
            m.previous_type.as_deref(),
        )
    });
    actual == expected
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_offerings_for_the_requested_type_and_region_count() {
        let answer = |rows| json!({"InstanceTypeOfferings": rows});
        let offers = |rows| offer_answer(&answer(rows), "us-east-2", "c9g.large");
        assert!(offers(json!([])).unwrap().zones.is_empty());
        let good = json!({"Location":"us-east-2b","InstanceType":"c9g.large"});
        assert_eq!(offers(json!([good])).unwrap().zones, ["us-east-2b"]);
        for bad in [
            json!({}),
            json!({"Location":"us-east-1b","InstanceType":"c9g.large"}),
            json!({"Location":"us-east-2b","InstanceType":"m9g.large"}),
        ] {
            assert!(offers(json!([good, bad])).is_none());
        }
        assert!(offer_answer(&json!({}), "us-east-2", "c9g.large").is_none());
    }

    #[test]
    fn only_the_one_running_machine_can_authorize_placement() {
        let id = format!("i-{:017x}", 7);
        let instance = json!({"InstanceId": id, "State": {"Name":"running"}, "InstanceType":"c9g.large", "Placement":{"AvailabilityZone":"us-east-2a"}});
        let answer = |v: Value| json!({"Reservations":[{"Instances":v}]});
        let good = answer(json!([instance]));
        let (ty, state, zone) = machine_answer(&good, &id).unwrap();
        assert_eq!(ty, "c9g.large");
        assert_eq!(zone.as_deref(), Some("us-east-2a"));
        assert!(state == MachineState::Running);
        assert!(machine_answer(&good, "another").is_none());
        assert!(machine_answer(&answer(json!([instance, instance])), &id).is_none());
        for field in ["InstanceId", "InstanceType", "State"] {
            let mut broken = instance.clone();
            broken.as_object_mut().unwrap().remove(field);
            assert!(machine_answer(&answer(json!([broken])), &id).is_none());
        }
        for name in ["stopped", "stopping", "pending"] {
            let mut waiting = instance.clone();
            waiting["State"]["Name"] = json!(name);
            assert!(
                machine_answer(&answer(json!([waiting])), &id).unwrap().1 == MachineState::Waiting
            );
        }
    }
}
