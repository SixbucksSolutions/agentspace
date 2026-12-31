//! The project inventory (D261 G8). One lease-file read and one clock reading fix what is live.
//! Unavailable observations are explicit. No raw AWS object or failure text enters the answer.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use agentspace_driver_ec2::{SIZES, gpu_of_type, limits::data_disks, size_of_type};
use agentspace_hosts::{Host, Hosts, ProjectLimits, lease_key, lease_on_host};
use agentspace_operator_api::{Aws, AwsError, Call, Context, Output, SIGN_IN_MESSAGE};
use agentspace_state::{
    OutputKind, Record, format_time, is_live, lease_end, read_regions, validate_output,
};
use serde_json::{Value, json};

use super::project_limits::{current, name, registry};
use super::support::{failed, home_dir, paths, state_dir};
use crate::{LeaseError, ParsedCommand, Sub, World};

const SHOW: Sub = Sub::ProjectShow;
const UNKNOWN: &str = "unknown";

pub(super) fn show(cmd: &ParsedCommand, world: &World<'_>) -> Result<Value, LeaseError> {
    let project = name(cmd)?;
    let paths = paths(world)?;
    let home = home_dir(&paths, SHOW)?;
    let hosts = registry(home, SHOW)?;
    let limits = current(home, &project, SHOW, Some(&hosts))?;
    let leases = agentspace_state::read(state_dir(&paths, SHOW)?)
        .map_err(|_| failed(SHOW, "The lease records could not be read."))?;
    let ctx = Context {
        home: home.to_owned(),
        local_app_data: None,
        system_root: PathBuf::new(),
        nested: false,
    };
    let seam = (world.var)("AGENTSPACE_AWS_CMD");
    let path = (world.var)("PATH");
    let aws = agentspace_run::Runner::with_lookup(ctx, move |key| match key {
        "AGENTSPACE_AWS_CMD" => seam.clone(),
        "PATH" => path.clone(),
        _ => None,
    });
    let view = View {
        project: &project,
        hosts: &hosts,
        leases: &leases.leases,
        now: (world.now)(),
    };
    let inventory = Inventory {
        aws: &aws,
        expired: AtomicBool::new(false),
    };
    let doc = view.document(home, &limits, &inventory)?;
    if inventory.expired.load(Ordering::Relaxed) {
        crate::run::warn(SIGN_IN_MESSAGE.to_owned());
    }
    Ok(doc)
}

/// The three concurrent readers can each find the same lost sign-in. Keep the
/// fact alone and issue a single warning on the thread that writes the answer.
struct Inventory<'a> {
    aws: &'a (dyn Aws + Sync),
    expired: AtomicBool,
}

impl Aws for Inventory<'_> {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        let answer = self.aws.call(call);
        if matches!(answer, Err(AwsError::SignIn)) {
            self.expired.store(true, Ordering::Relaxed);
        }
        answer
    }
}

/// A copy can outlive its host. Include the old default and every region in the settings
/// and registry even when the project has no host left (Y12).
fn regions(home: &Path, hosts: &Hosts) -> Option<BTreeSet<String>> {
    let settings = read_regions(home).ok()?;
    let mut regions = BTreeSet::from([
        agentspace_state::DEFAULT_CURRENT.to_owned(),
        settings.current,
    ]);
    regions.extend(settings.networks.into_iter().map(|n| n.region));
    regions.extend(hosts.hosts.iter().map(|h| h.region().to_owned()));
    Some(regions)
}

struct View<'a> {
    project: &'a str,
    hosts: &'a Hosts,
    leases: &'a [Record],
    now: i64,
}

impl View<'_> {
    fn document(
        &self,
        home: &Path,
        limits: &ProjectLimits,
        aws: &(dyn Aws + Sync),
    ) -> Result<Value, LeaseError> {
        let (machines, disks, copies) = std::thread::scope(|scope| {
            let disks = scope.spawn(|| data_disks(aws, self.hosts, self.project).ok());
            let copies = scope.spawn(|| self.copies(home, aws));
            (
                self.machines(aws),
                disks.join().ok().flatten(),
                copies.join().ok().flatten(),
            )
        });

        let mut gpus = BTreeSet::new();
        let mut largest = None;
        let mut all_known = true;
        let mut hosts = Vec::new();
        for host in self
            .hosts
            .hosts
            .iter()
            .filter(|h| h.project == self.project)
        {
            let observed = host
                .instance_id
                .as_deref()
                .and_then(|id| machines.get(host.region())?.get(id));
            let state = observed
                .and_then(|i| i.pointer("/State/Name")?.as_str())
                .filter(|s| {
                    matches!(
                        *s,
                        "pending"
                            | "running"
                            | "shutting-down"
                            | "terminated"
                            | "stopping"
                            | "stopped"
                    )
                })
                .unwrap_or(UNKNOWN);
            let kind = observed.and_then(|i| i.get("InstanceType")?.as_str());
            let size = kind.and_then(|t| size_of_type(host.platform(), t));
            let gpu = kind.and_then(|t| gpu_of_type(host.platform(), t));
            if let Some(size) = size {
                largest = largest.max(SIZES.iter().position(|s| *s == size));
                gpus.extend(gpu);
            } else {
                all_known = false;
            }
            hosts.push(json!({
                "host": host.hostname(), "platform": host.platform(), "size": size.unwrap_or(UNKNOWN),
                "gpu": if size.is_some() { json!(gpu) } else { json!(UNKNOWN) },
                "state": state, "last_used": self.last_used(host),
            }));
        }
        let leases: Vec<_> = self
            .leases
            .iter()
            .filter(|r| r.project == self.project && is_live(r, self.now))
            .map(|r| {
                json!({
                    "id": r.id, "host": lease_key(r).host, "platform": r.platform,
                    "size": r.size, "state": r.state, "expires_at": r.expires_at,
                })
            })
            .collect();
        let disk_gib = disks
            .as_ref()
            .and_then(|rows| rows.iter().try_fold(0u64, |sum, d| sum.checked_add(d.gib)));
        let disks = disks.map(|rows| {
            rows.into_iter()
                .map(|d| {
                    json!({
                        "host": d.host, "platform": d.platform, "name": d.name, "gib": d.gib
                    })
                })
                .collect::<Vec<_>>()
        });
        let doc = json!({
            "project": self.project,
            "limits": limits.json(),
            "used": {
                "hosts": hosts.len(),
                "largest_size": if all_known { json!(largest.map(|i| SIZES[i])) } else { json!(UNKNOWN) },
                "gpus": if all_known { json!(gpus) } else { json!(UNKNOWN) },
                "disk_gib": disk_gib.map_or_else(|| json!(UNKNOWN), Value::from),
                "copies": copies.as_ref().map_or_else(|| json!(UNKNOWN), |rows| json!(rows.len())),
            },
            "hosts": hosts, "leases": leases,
            "disks": disks.map_or_else(|| json!(UNKNOWN), Value::Array),
            "copies": copies.map_or_else(|| json!(UNKNOWN), Value::Array),
        });
        if !validate_output(OutputKind::ProjectShow, &doc) {
            return Err(failed(SHOW, "The project inventory document is not valid."));
        }
        Ok(doc)
    }

    /// Match the operator's Last used (D259 H13). A pending lease has never used the machine.
    fn last_used(&self, host: &Host) -> String {
        let key = host.key();
        let mut end = None;
        for r in self.leases.iter().filter(|r| lease_on_host(r, &key)) {
            if r.state == "ready" && is_live(r, self.now) {
                return "now".into();
            }
            if r.expires_at.is_some() {
                end = end.max(lease_end(r, self.now));
            }
        }
        end.map_or_else(|| "never".to_owned(), format_time)
    }

    fn machines(&self, aws: &dyn Aws) -> BTreeMap<&str, agentspace_box::ById> {
        let mut regions = BTreeMap::<_, Vec<_>>::new();
        for h in self
            .hosts
            .hosts
            .iter()
            .filter(|h| h.project == self.project)
        {
            if let Some(id) = h.instance_id.as_deref() {
                regions.entry(h.region()).or_default().push(id);
            }
        }
        let mut machines = BTreeMap::new();
        for (region, ids) in regions {
            if let Ok(answer) = agentspace_box::instances_by_id(aws, region, &ids) {
                machines.insert(region, answer);
            }
        }
        machines
    }

    fn copies(&self, home: &Path, aws: &dyn Aws) -> Option<Vec<Value>> {
        let mut copies = Vec::new();
        let filter = format!("Name=tag:agentspace-project,Values={}", self.project);
        for region in regions(home, self.hosts)? {
            let answer = aws
                .call(&Call {
                    region: &region,
                    service: "ec2",
                    operation: "describe-snapshots",
                    args: &[
                        "--owner-ids",
                        "self",
                        "--filters",
                        &filter,
                        "Name=tag-key,Values=agentspace-copy",
                    ],
                    output: Output::Json,
                })
                .ok()?;
            for snapshot in answer.get("Snapshots")?.as_array()? {
                if let Some(row) = copy_row(self.project, &region, snapshot)? {
                    copies.push(row);
                }
            }
        }
        Some(copies)
    }
}

/// A filter alone is insufficient. A missing or ambiguous ownership tag cannot identify a
/// project's copy. Discard foreign rows before reading even their IDs.
fn copy_row(project: &str, region: &str, snapshot: &Value) -> Option<Option<Value>> {
    let tags = snapshot.get("Tags")?.as_array()?;
    let tag = |key: &str| {
        let mut values = tags.iter().filter(|t| t["Key"] == key);
        match values.next() {
            None => Some(None),
            Some(t) if values.next().is_none() => Some(Some(t["Value"].as_str()?)),
            _ => None,
        }
    };
    if tag("agentspace-project")? != Some(project) {
        return Some(None);
    }
    let disk = tag("agentspace-copy")??;
    let platform = tag("agentspace-platform")??;
    let host = tag("agentspace-host")?;
    let key = agentspace_hosts::HostKey::from_parts(project, platform, host);
    if !key.is_valid() || (host.is_some() && key.is_default()) {
        return Some(None);
    }
    let id = snapshot["SnapshotId"].as_str()?;
    let hex = id.strip_prefix("snap-")?;
    let gib = snapshot["VolumeSize"].as_u64()?;
    let time = snapshot["StartTime"].as_str()?;
    let utc = time
        .strip_suffix('Z')
        .or_else(|| time.strip_suffix("+00:00"))?;
    let seconds = match utc.split_once('.') {
        Some((seconds, fraction))
            if !fraction.is_empty() && fraction.bytes().all(|b| b.is_ascii_digit()) =>
        {
            seconds
        }
        Some(_) => return None,
        None => utc,
    };
    agentspace_state::parse_time(&format!("{seconds}Z"))?;
    let state = snapshot["State"].as_str()?;
    let disk_ok = if platform == "windows/amd64" {
        agentspace_values::disk_letter(disk).is_some_and(|c| c.to_string() == disk)
    } else {
        agentspace_values::is_disk_name_form(disk)
    };
    if !disk_ok
        || gib == 0
        || !matches!(hex.len(), 8 | 17)
        || !hex
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return None;
    }
    Some(Some(json!({
        "id": id, "disk": disk, "host": key.host, "platform": platform,
        "region": region, "gib": gib, "time": time, "complete": state == "completed",
    })))
}

#[cfg(test)]
mod tests;
