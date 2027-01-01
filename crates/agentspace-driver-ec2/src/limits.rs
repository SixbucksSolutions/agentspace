//! Project limits (D261 G7). RFC 2119 keywords apply.
//! The caller MUST hold the registry lock from the count through the change,
//! and the lease lock as well for placement. AWS observations precede both.

use std::collections::BTreeMap;
use std::path::Path;

use agentspace_driver_api::{Context, Failure, PlaceRequest, Placed, Reason};
use agentspace_hosts::{self as hosts, HostKey, Hosts, ProjectLimits, Projects};
use agentspace_state::{Record, is_live, now};

use crate::SIZES;
use crate::text::failure;

pub use agentspace_driver_api::DataDisk;
pub mod boot;
pub mod kept;

/// Capture before reading the fleet and compare at placement. A sibling's grow can
/// finish and its lease can end while AWS is answering. Comparing only the live
/// requests misses one that both began and ended in that interval.
pub(crate) fn disk_history(
    dir: &Path,
    project: &str,
    at: i64,
) -> Result<Vec<(DataDisk, bool)>, Failure> {
    let file =
        agentspace_state::read(dir).map_err(|_| crate::host::lookup(crate::host::LEASES_WHY))?;
    let mut history = Vec::new();
    for record in file
        .leases
        .iter()
        .filter(|r| r.project == project && !r.disks.is_empty())
    {
        let key = hosts::lease_key(record);
        let live = is_live(record, at);
        for disk in &record.disks {
            history.push((
                DataDisk {
                    platform: key.platform.clone(),
                    host: key.host.clone(),
                    name: disk.name.clone(),
                    gib: u64::try_from(disk.gib).map_err(|_| failed("disk sizes"))?,
                    new_name: None,
                },
                live,
            ));
        }
    }
    Ok(history)
}

/// Project-wide data disks, including those put away, in the regions where the project has hosts.
/// Tags are checked again locally. A partial or ambiguous answer cannot
/// authorize a grow. A host cannot be retired while it has a data disk.
pub fn data_disks(
    aws: &dyn agentspace_operator_api::Aws,
    registry: &Hosts,
    project: &str,
) -> Result<Vec<DataDisk>, Failure> {
    Ok(disk_inventory(aws, registry, project)?
        .into_iter()
        .map(|(disk, _)| disk)
        .collect())
}

/// What was observed for a logical disk. A completed snapshot can coexist
/// with its volume, in which case the volume is what the project sees.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Storage {
    There { created: Option<i64> },
    Snapshot { end: i64, complete: bool },
}

/// The inventory behind both the disk limit and project show (D265 H18, H22).
pub fn disk_inventory(
    aws: &dyn agentspace_operator_api::Aws,
    registry: &Hosts,
    project: &str,
) -> Result<Vec<(DataDisk, Storage)>, Failure> {
    use agentspace_operator_api::{Call, Output};
    use std::collections::BTreeSet;
    let regions: BTreeSet<_> = registry
        .hosts
        .iter()
        .filter(|h| h.project == project)
        .map(hosts::Host::region)
        .collect();
    let mut disks = Vec::new();
    let filter = format!("Name=tag:agentspace-project,Values={project}");
    let mut names = BTreeSet::new();
    for region in regions {
        let answer = aws
            .call(&Call {
                region,
                service: "ec2",
                operation: "describe-volumes",
                args: &["--filters", &filter],
                output: Output::Json,
            })
            .map_err(|_| inventory_error())?;
        if !answer["NextToken"].is_null() {
            return Err(inventory_error());
        }
        let saved = kept::inventory(aws, region, project).map_err(|_| inventory_error())?;
        for volume in answer["Volumes"].as_array().ok_or_else(inventory_error)? {
            if let Some(disk) = volume_info(volume, project)? {
                for name in std::iter::once(&disk.name).chain(disk.new_name.iter()) {
                    if !names.insert((disk.platform.clone(), disk.host.clone(), name.clone())) {
                        return Err(inventory_error());
                    }
                }
                let created = volume["CreateTime"].as_str().and_then(kept::aws_time);
                disks.push((disk, Storage::There { created }));
            }
        }
        // H22 charges for a disk once, even while both forms exist or
        // a replacement snapshot is pending. A grow can only increase it.
        for (key, saved) in saved {
            let gib = u64::try_from(saved.gib).map_err(|_| inventory_error())?;
            let complete = saved.state == "completed";
            let form = Storage::Snapshot {
                end: saved.end,
                complete,
            };
            if let Some((existing, storage)) = disks.iter_mut().find(|(d, _)| {
                d.platform == key.platform
                    && d.host == key.host
                    && (d.name == saved.name || d.new_name.as_ref() == Some(&saved.name))
            }) {
                existing.gib = existing.gib.max(gib);
                // As in bring_back, only the latest generation can return.
                // One completed copy of that generation suffices.
                if let Storage::Snapshot {
                    end,
                    complete: known,
                } = *storage
                    && (saved.end, complete) > (end, known)
                {
                    *storage = form;
                }
            } else {
                disks.push((
                    DataDisk {
                        platform: key.platform,
                        host: key.host,
                        name: saved.name,
                        new_name: None,
                        gib,
                    },
                    form,
                ));
            }
        }
    }
    Ok(disks)
}

fn inventory_error() -> Failure {
    failed("data disks")
}

/// D259 H9: no host tag means the original host, never any named sibling.
/// During a Linux rename the name supersedes the older letter tag.
fn volume_info(volume: &serde_json::Value, project: &str) -> Result<Option<DataDisk>, Failure> {
    use agentspace_values::is_disk_name_form;
    // The project filter normally excludes boot volumes. EC2 can omit Tags
    // entirely for an untagged volume. A malformed answer still fails closed.
    let rows = match volume.get("Tags") {
        None => &[][..],
        Some(serde_json::Value::Array(tags)) => tags.as_slice(),
        _ => return Err(inventory_error()),
    };
    if rows.is_empty() && volume["Size"].as_u64().is_some() && volume["State"].is_string() {
        return Ok(None);
    }
    let mut tags = BTreeMap::new();
    for tag in rows {
        let k = tag["Key"].as_str().ok_or_else(inventory_error)?;
        let v = tag["Value"].as_str().ok_or_else(inventory_error)?;
        if tags.insert(k, v).is_some() {
            return Err(inventory_error());
        }
    }
    if *tags.get("agentspace-project").ok_or_else(inventory_error)? != project
        || matches!(
            volume["State"].as_str().ok_or_else(inventory_error)?,
            "deleted" | "deleting"
        )
    {
        return Ok(None);
    }
    let platform = *tags
        .get("agentspace-platform")
        .ok_or_else(inventory_error)?;
    let host = tags.get("agentspace-host").copied();
    let key = HostKey::from_parts(project, platform, host);
    if !key.is_valid() || key.record_host() != host {
        return Err(inventory_error());
    }
    let linux = platform != "windows/amd64";
    let name = match (
        tags.get("agentspace-name").filter(|_| linux),
        tags.get("agentspace-letter"),
    ) {
        (Some(name), _) if is_disk_name_form(name) => *name,
        (None, Some(&letter)) if matches!(letter, "D" | "E" | "F" | "G") => letter,
        _ => return Err(inventory_error()),
    };
    let new_name = tags
        .get("agentspace-new-name")
        .copied()
        .filter(|n| *n != name);
    if new_name.is_some_and(|n| !linux || !is_disk_name_form(n)) {
        return Err(inventory_error());
    }
    let gib = volume["Size"]
        .as_u64()
        .filter(|n| (1..=16384).contains(n))
        .ok_or_else(inventory_error)?;
    Ok(Some(DataDisk {
        host: key.host,
        platform: platform.to_owned(),
        name: name.to_owned(),
        gib,
        new_name: new_name.map(str::to_owned),
    }))
}

fn failed(what: &str) -> Failure {
    failure(
        format!("The project's {what} could not be checked. Nothing was made."),
        Vec::new(),
    )
}

/// A refusal is the same question however many times the caller tries it.
fn excess(
    state_dir: &Path,
    project: &str,
    limits: &ProjectLimits,
    member: &str,
    asked: &str,
    allowed: &str,
) -> Result<String, Failure> {
    hosts::note_limit(state_dir, project, limits, member, asked, allowed)
        .map_err(|_| failed("limit request"))?;
    Ok(format!(
        "Project '{project}' exceeds {member}. Asked for {asked}, limit {allowed}. The keeper will ask Terry."
    ))
}

/// Check the new total after one copy. The caller counts copies under the same
/// hold of hosts.lock that covers this call and snapshot creation.
pub fn check_copy(
    home: &Path,
    state_dir: &Path,
    project: &str,
    copies_after: usize,
) -> Result<Option<String>, Failure> {
    let limits = hosts::read_projects(home)
        .map_err(|_| failed("limits"))?
        .limits(project);
    if copies_after <= limits.most_copies {
        return Ok(None);
    }
    excess(
        state_dir,
        project,
        &limits,
        "most_copies",
        &copies_after.to_string(),
        &limits.most_copies.to_string(),
    )
    .map(Some)
}

/// Each disk counts once at its largest size, even when multiple leases
/// wait for the same grow. Return the new total only for an increase.
fn increased_total(
    key: &HostKey,
    req: &PlaceRequest,
    disks: &[DataDisk],
    live: &[&Record],
) -> Result<Option<u64>, Failure> {
    let mut sizes = BTreeMap::new();
    let canonical = |platform: &str, host: &str, name: &str| {
        let disk = disks.iter().find(|d| {
            d.platform == platform && d.host == host && d.new_name.as_deref() == Some(name)
        });
        (
            platform.to_owned(),
            host.to_owned(),
            disk.map_or(name, |d| &d.name).to_owned(),
        )
    };
    for disk in disks {
        sizes.insert(
            (disk.platform.clone(), disk.host.clone(), disk.name.clone()),
            disk.gib,
        );
    }
    let gib = |n| u64::try_from(n).map_err(|_| failed("disk sizes"));
    for lease in live {
        let on = hosts::lease_key(lease);
        for disk in &lease.disks {
            let size = sizes
                .entry(canonical(&on.platform, &on.host, &disk.name))
                .or_default();
            *size = (*size).max(gib(disk.gib)?);
        }
    }
    let before = sizes.values().sum::<u64>();
    for disk in req.disks {
        let size = sizes
            .entry(canonical(&key.platform, &key.host, disk.name))
            .or_default();
        *size = (*size).max(gib(disk.gib)?);
    }
    let after = sizes.values().sum::<u64>();
    Ok((after > before).then_some(after))
}

/// New hosts count across every platform and state, both at creation and on retry.
pub(crate) fn excess_hosts(
    registry: &Hosts,
    project: &str,
    limits: &ProjectLimits,
) -> Option<usize> {
    let count = registry
        .hosts
        .iter()
        .filter(|h| h.project == project)
        .count();
    if count >= limits.most_hosts {
        Some(count + 1)
    } else {
        None
    }
}

/// Check a supported, authorized create or resize before issuing anything.
/// A replacement consumes its own slot. The driver's support check already
/// judged the memory at the chosen size, including a plan's minimum (D217).
pub fn check_lease(
    ctx: &Context,
    req: &PlaceRequest,
    registry: &Hosts,
    projects: &Projects,
    disks: &[DataDisk],
    replacing: Option<&str>,
) -> Result<Option<Placed>, Failure> {
    check_lease_at(ctx, req, registry, projects, disks, replacing, now())
}

pub(crate) fn check_lease_at(
    ctx: &Context,
    req: &PlaceRequest,
    registry: &Hosts,
    projects: &Projects,
    disks: &[DataDisk],
    replacing: Option<&str>,
    at: i64,
) -> Result<Option<Placed>, Failure> {
    let project = req.project;
    let limits = projects.limits(project);
    let key = HostKey::from_parts(project, req.platform, req.host);
    let refuse = |member: &str, asked: &str, allowed: &str| {
        let message = excess(&ctx.state_dir, project, &limits, member, asked, allowed)?;
        Ok(Some(Placed::Unsatisfiable {
            reasons: vec![Reason {
                code: "over_limit",
                message,
            }],
        }))
    };
    if hosts::host_for_keyed(registry, &key).is_none()
        && let Some(asked) = excess_hosts(registry, project, &limits)
    {
        return refuse(
            "most_hosts",
            &asked.to_string(),
            &limits.most_hosts.to_string(),
        );
    }
    let rank = |size: &str| {
        SIZES
            .iter()
            .position(|s| *s == size)
            .ok_or_else(|| failed("size"))
    };
    if rank(req.size)? > rank(&limits.largest_size)? {
        return refuse("largest_size", req.size, &limits.largest_size);
    }
    if let Some(gpu) = req.gpu
        && !limits.gpus.iter().any(|g| g == gpu)
    {
        let allowed = if limits.gpus.is_empty() {
            "none".to_owned()
        } else {
            limits.gpus.join(",")
        };
        return refuse("gpus", gpu, &allowed);
    }
    let file = agentspace_state::read(&ctx.state_dir)
        .map_err(|_| crate::host::lookup(crate::host::LEASES_WHY))?;
    let live: Vec<_> = file
        .leases
        .iter()
        .filter(|l| l.project == project && is_live(l, at))
        .collect();
    if !req.disks.is_empty()
        && let Some(total) = increased_total(&key, req, disks, &live)?
        && total > limits.most_disk_gib
    {
        return refuse(
            "most_disk_gib",
            &total.to_string(),
            &limits.most_disk_gib.to_string(),
        );
    }
    if live
        .iter()
        .filter(|l| Some(l.id.as_str()) != replacing)
        .count()
        >= 64
    {
        return Ok(Some(Placed::Unsatisfiable {
            reasons: vec![Reason {
                code: "no_capacity",
                message: format!(
                    "Project '{project}' already has 64 live leases. Release one before asking for another."
                ),
            }],
        }));
    }
    Ok(None)
}
