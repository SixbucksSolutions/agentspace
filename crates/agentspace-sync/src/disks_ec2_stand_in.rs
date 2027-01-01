//! A stand-in for EC2 that holds a host's volumes and moves them as AWS does, one read late, for the
//! tests of `disks` and, by its path, of the operator's `disk`. It holds `retire`'s CloudFormation too.
//! What it does not show is what a real volume does: it repeats what its writer read in AWS's pages.
//!
//! Every ID here is made up in AWS's shapes.

use std::cell::{Cell, RefCell};

use agentspace_operator_api::{Aws, AwsError, Call, Output};
use serde_json::{Value, json};

pub(crate) const PROJECT: &str = "demo";
pub(crate) const REGION: &str = "eu-west-3";
pub(crate) const ZONE: &str = "eu-west-3b";
pub(crate) const INSTANCE: &str = "i-0123456789abcdef0";
pub(crate) const OTHER: &str = "i-0fedcba9876543210";
/// The first volume that is made, and the second.
pub(crate) const VOLUME: &str = "vol-0a40b1c2d3e4f5a60";
pub(crate) const SECOND: &str = "vol-0b51c2d3e4f5a6071";

/// The GiB, the IOPS and the MiB/s.
pub(crate) type Figures = (i64, i64, i64);

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Vol {
    pub(crate) id: String,
    pub(crate) snapshot: Option<String>,
    /// Its letter or its name, which says the tag it has.
    pub(crate) name: String,
    pub(crate) figures: Figures,
    /// What a read still shows after a change, in place of `figures`.
    pub(crate) shown: Option<Figures>,
    pub(crate) state: String,
    pub(crate) zone: String,
    /// Its instance, and the attachment's state.
    pub(crate) attached: Option<(String, String)>,
    /// The device name it is attached as.
    pub(crate) device: String,
    /// Tags it has beside its own, read before it.
    pub(crate) more_tags: Vec<(String, String)>,
}

/// A volume that is attached to nothing, faster than a disk is made: what was made before v1.17 is.
pub(crate) fn vol(id: &str, name: &str, gib: i64) -> Vol {
    Vol {
        id: id.to_string(),
        snapshot: None,
        name: name.to_string(),
        figures: (gib, 16_000, 1_000),
        shown: None,
        state: "available".to_string(),
        zone: ZONE.to_string(),
        attached: None,
        device: String::new(),
        more_tags: Vec::new(),
    }
}

impl Vol {
    pub(crate) fn on(mut self, instance: &str, state: &str) -> Vol {
        self.state = "in-use".to_string();
        self.attached = Some((instance.to_string(), state.to_string()));
        self
    }
    pub(crate) fn at(mut self, device: &str) -> Vol {
        self.device = device.to_string();
        self
    }
    /// One more tag, in the place of one of its key.
    pub(crate) fn tagged(mut self, key: &str, value: &str) -> Vol {
        self.more_tags.retain(|(k, _)| k != key);
        self.more_tags.push((key.to_string(), value.to_string()));
        self
    }
    /// What a tag's change leaves: a name in place of a letter leaves the letter's tag.
    fn retagged(mut self, key: &str, value: &str) -> Vol {
        if key != "agentspace-name" {
            return self.tagged(key, value);
        }
        if self.name.len() == 1 {
            let letter = std::mem::take(&mut self.name);
            self = self.tagged("agentspace-letter", &letter);
        }
        self.name = value.to_string();
        self
    }
    pub(crate) fn state(mut self, state: &str) -> Vol {
        self.state = state.to_string();
        self
    }
    pub(crate) fn speed(mut self, iops: i64, mbps: i64) -> Vol {
        self.figures = (self.figures.0, iops, mbps);
        self
    }

    fn json(&self) -> Value {
        let attachments: Vec<Value> = self
            .attached
            .iter()
            .map(|(i, s)| {
                json!({"InstanceId": i, "State": s, "VolumeId": self.id, "Device": self.device})
            })
            .collect();
        let own = if self.name.len() == 1 {
            "agentspace-letter"
        } else {
            "agentspace-name"
        };
        let mut tags = vec![json!({"Key": "agentspace-project", "Value": PROJECT})];
        let more = self.more_tags.iter();
        tags.extend(
            more.map(|(key, value)| (key.as_str(), value.as_str()))
                .chain([(own, self.name.as_str())])
                .map(|(key, value)| json!({"Key": key, "Value": value})),
        );
        let (gib, iops, mbps) = self.shown.unwrap_or(self.figures);
        json!({
            "VolumeId": self.id, "Size": gib, "Iops": iops, "Throughput": mbps,
            "State": self.state, "VolumeType": "gp3", "AvailabilityZone": self.zone,
            "Attachments": attachments, "Tags": tags,
            "SnapshotId": self.snapshot.as_deref().unwrap_or_default(),
        })
    }
}

/// A call that fails: before it took effect, or after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stop {
    Before(usize),
    After(usize),
}

/// EC2 as `disk` sees it: a change of a volume's place shows as under way in the next read and as done
/// in the one after.
pub(crate) struct Ec2 {
    /// The platform every volume's tag names.
    platform: String,
    pub(crate) volumes: RefCell<Vec<Vol>>,
    /// The last change of each volume: its ID, its state and its targets.
    pub(crate) changes: RefCell<Vec<(String, String, Figures)>>,
    /// Whether a read goes on showing the figures from before a change.
    pub(crate) late: Cell<bool>,
    /// The state of the host's own instance, and of any other.
    pub(crate) instance_state: RefCell<String>,
    pub(crate) other_state: RefCell<String>,
    /// The device names the instance has beside its volumes', or `None` for an answer without any.
    pub(crate) devices: RefCell<Option<Vec<String>>>,
    calls: RefCell<Vec<String>>,
    pub(crate) regions: RefCell<Vec<String>>,
    pub(crate) outputs: RefCell<Vec<Output>>,
    pub(crate) stop: Cell<Option<Stop>>,
    /// A detach that never ends.
    pub(crate) stuck: Cell<bool>,
    /// A stop of the host's own instance that never ends.
    pub(crate) never_stops: Cell<bool>,
    /// The answer of every `describe-volumes`, in place of the volumes'.
    pub(crate) answer: RefCell<Option<Value>>,
    /// The answer of every call whose line starts with the text, in place of its own.
    pub(crate) answers: RefCell<Vec<(String, Result<Value, AwsError>)>>,
    stack_deleted: Cell<bool>,
}

impl Ec2 {
    pub(crate) fn new(platform: &str, volumes: Vec<Vol>) -> Ec2 {
        Ec2 {
            platform: platform.to_string(),
            volumes: RefCell::new(volumes),
            changes: RefCell::default(),
            late: Cell::new(false),
            instance_state: RefCell::new("running".to_string()),
            other_state: RefCell::new("running".to_string()),
            devices: RefCell::new(Some(vec!["/dev/sda1".to_string()])),
            calls: RefCell::default(),
            regions: RefCell::default(),
            outputs: RefCell::default(),
            stop: Cell::new(None),
            stuck: Cell::new(false),
            never_stops: Cell::new(false),
            answer: RefCell::default(),
            answers: RefCell::default(),
            stack_deleted: Cell::new(false),
        }
    }

    /// The calls since the last time this was asked.
    pub(crate) fn calls(&self) -> Vec<String> {
        std::mem::take(&mut self.calls.borrow_mut())
    }

    fn describe_volumes(&self) -> Value {
        if let Some(answer) = &*self.answer.borrow() {
            return answer.clone();
        }
        let mut volumes = self.volumes.borrow_mut();
        let shown: Vec<Value> = volumes.iter().map(Vol::json).collect();
        for v in volumes.iter_mut() {
            match v.attached.as_ref().map(|(_, s)| s.as_str()) {
                Some("attaching") => v.attached.as_mut().unwrap().1 = "attached".to_string(),
                Some("detaching") if !self.stuck.get() => {
                    v.attached = None;
                    v.state = "available".to_string();
                }
                _ if v.state == "creating" => v.state = "available".to_string(),
                _ => {}
            }
        }
        volumes.retain(|v| v.state != "deleting");
        json!({ "Volumes": shown })
    }

    /// The device names of the instance, its volumes' among them.
    fn taken(&self) -> Option<Vec<String>> {
        let volumes = self.volumes.borrow();
        let its = volumes
            .iter()
            .filter(|v| v.attached.as_ref().is_some_and(|(i, _)| i == INSTANCE))
            .map(|v| v.device.clone())
            .filter(|device| !device.is_empty());
        let mut all = self.devices.borrow().clone()?;
        all.extend(its);
        Some(all)
    }

    fn describe_instances(&self, own: bool) -> Value {
        let state = if own {
            &self.instance_state
        } else {
            &self.other_state
        };
        let shown = state.borrow().clone();
        if shown == "stopping" && !self.never_stops.get() {
            *state.borrow_mut() = "stopped".to_string();
        }
        let mut instance = json!({
            "State": {"Name": shown},
            "Placement": {"AvailabilityZone": ZONE},
        });
        if let Some(devices) = self.taken() {
            let mappings: Vec<Value> = devices.iter().map(|d| json!({"DeviceName": d})).collect();
            instance["BlockDeviceMappings"] = json!(mappings);
        }
        json!({"Reservations": [{"Instances": [instance]}]})
    }

    fn describe_changes(&self, of_volume: &str) -> Value {
        let changes = self.changes.borrow();
        let entries: Vec<Value> = changes
            .iter()
            .filter(|(id, ..)| of_volume == format!("Name=volume-id,Values={id}"))
            .map(|(id, state, (gib, iops, mbps))| {
                json!({
                    "VolumeId": id, "ModificationState": state, "TargetSize": gib,
                    "TargetIops": iops, "TargetThroughput": mbps,
                })
            })
            .collect();
        json!({ "VolumesModifications": entries })
    }

    fn act(&self, call: &Call) -> Result<Value, AwsError> {
        let of = |name: &str| {
            call.args
                .iter()
                .position(|a| *a == name)
                .map(|at| call.args[at + 1].to_string())
        };
        let number = |name: &str| of(name).map(|n| n.parse::<i64>().unwrap());
        match call.operation {
            "describe-snapshots"
                if call
                    .args
                    .iter()
                    .any(|a| a.starts_with("Name=tag:agentspace-boot,Values=")) =>
            {
                return Ok(json!({"Snapshots": []}));
            }
            "describe-volumes" => {
                let asked = format!("Name=tag:agentspace-platform,Values={}", self.platform);
                if !call.args.contains(&asked.as_str()) {
                    return Ok(json!({"Volumes": []}));
                }
                return Ok(self.describe_volumes());
            }
            "describe-volumes-modifications" => return Ok(self.describe_changes(call.args[1])),
            "describe-instances" => {
                return Ok(self.describe_instances(call.args.contains(&INSTANCE)));
            }
            "describe-stacks" if self.stack_deleted.get() => {
                return Err(AwsError::Failed(format!(
                    "Stack with id {} does not exist",
                    call.args[1]
                )));
            }
            "describe-stacks" => {
                return Ok(
                    json!({"Stacks": [{"StackName":call.args[1],"StackStatus": "CREATE_COMPLETE"}]}),
                );
            }
            // The next read says that it is stopping, and the one after that it has stopped.
            "stop-instances" => {
                assert!(call.args.contains(&INSTANCE));
                *self.instance_state.borrow_mut() = "stopping".to_string();
                return Ok(json!({}));
            }
            "delete-stack" => {
                self.stack_deleted.set(true);
                return Ok(json!({}));
            }
            _ => {}
        }
        let taken = self.taken().unwrap_or_default();
        let mut volumes = self.volumes.borrow_mut();
        if call.operation == "create-volume" {
            let tags = of("--tag-specifications").unwrap();
            let name = ["agentspace-letter,Value=", "agentspace-name,Value="]
                .iter()
                .find_map(|tag| tags.split_once(tag))
                .and_then(|(_, rest)| rest.split_once('}'))
                .unwrap()
                .0;
            let id = match volumes.len() {
                _ if !volumes.iter().any(|v| v.id == VOLUME) => VOLUME.to_string(),
                _ if !volumes.iter().any(|v| v.id == SECOND) => SECOND.to_string(),
                more => format!("vol-0c62d3e4f5a60718{more}"),
            };
            let mut made = vol(&id, name, number("--size").unwrap());
            if let Some(snapshot) = of("--snapshot-id") {
                let (_, rest) = tags.split_once("{Key=agentspace-restore,Value=").unwrap();
                let (token, _) = rest.split_once('}').unwrap();
                assert!(of("--client-token").as_deref() == Some(token));
                assert!(tags.contains(&format!(
                    "{{Key=agentspace-platform,Value={}}}",
                    self.platform
                )));
                made.snapshot = Some(snapshot);
                made = made
                    .tagged("agentspace-restore", token)
                    .tagged("agentspace-platform", &self.platform);
            }
            // Echo only the host tag the caller actually sent. Each poll returns the
            // project's other hosts' disks too, even while this disk is being attached.
            if let Some((_, rest)) = tags.split_once("{Key=agentspace-host,Value=") {
                let (host, _) = rest.split_once('}').unwrap();
                made = made.tagged("agentspace-host", host);
            }
            volumes.push(
                made.speed(number("--iops").unwrap(), number("--throughput").unwrap())
                    .state("creating"),
            );
            return Ok(json!({"VolumeId": id}));
        }
        let id = of("--volume-id").or_else(|| of("--resources")).unwrap();
        let v = volumes.iter_mut().find(|v| v.id == id).expect("a volume");
        // Everything after `--tags` is a tag, `Key=<key>` with `,Value=<value>` after it or not.
        let tags = call.args.iter().skip_while(|a| **a != "--tags").skip(1);
        let mut tags = tags.map(|tag| {
            let tag = tag.strip_prefix("Key=").unwrap();
            tag.split_once(",Value=").unwrap_or((tag, ""))
        });
        match call.operation {
            "create-tags" => {
                *v = tags.fold(v.clone(), |v, (key, value)| v.retagged(key, value));
            }
            "delete-tags" => {
                let gone: Vec<&str> = tags.by_ref().map(|(key, _)| key).collect();
                v.more_tags.retain(|(key, _)| !gone.contains(&key.as_str()));
            }
            "attach-volume" => {
                assert_eq!(v.state, "available", "attached only when available");
                let device = of("--device").unwrap();
                assert!(!taken.contains(&device), "{device} is taken: {taken:?}");
                *v = v
                    .clone()
                    .on(&of("--instance-id").unwrap(), "attaching")
                    .at(&device);
            }
            "detach-volume" => v.attached.as_mut().unwrap().1 = "detaching".to_string(),
            "modify-volume" => {
                let mut changes = self.changes.borrow_mut();
                let last = changes.iter().find(|(of, ..)| *of == id);
                if last.is_some_and(|(_, s, _)| s == "modifying" || s == "optimizing") {
                    return Err(AwsError::Failed(refusal("IncorrectModificationState")));
                }
                let to = (
                    number("--size").unwrap_or(v.figures.0),
                    number("--iops").unwrap_or(v.figures.1),
                    number("--throughput").unwrap_or(v.figures.2),
                );
                if self.late.get() {
                    v.shown = Some(v.figures);
                }
                v.figures = to;
                changes.retain(|(of, ..)| *of != id);
                changes.push((id, "modifying".to_string(), to));
            }
            "delete-volume" => {
                assert_eq!(v.attached, None, "deleted only when attached to nothing");
                v.state = "deleting".to_string();
            }
            other => panic!("not a call of disk's: {other}"),
        }
        Ok(json!({}))
    }
}

/// AWS's refusal of a change of a volume, as the AWS CLI writes one.
pub(crate) fn refusal(code: &str) -> String {
    format!(
        "An error occurred ({code}) when calling the ModifyVolume operation: Made-up words of AWS's."
    )
}

/// Whether a call changes something.
pub(crate) fn is_change(call: &str) -> bool {
    !call.contains(" describe-")
}

impl Aws for Ec2 {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        // The volume-only scripts keep their call numbers. The operator's
        // kept-disk tests script and count this additional inventory separately.
        if call.service == "ec2"
            && call.operation == "describe-snapshots"
            && call.args.contains(&"Name=tag-key,Values=agentspace-kept")
        {
            return Ok(serde_json::json!({"Snapshots": []}));
        }
        let mut line = format!("{} {}", call.service, call.operation);
        for arg in call.args {
            line.push(' ');
            line.push_str(arg);
        }
        let at = self.calls.borrow().len();
        let scripted =
            self.answers.borrow().iter().find_map(|(start, answer)| {
                line.starts_with(start.as_str()).then(|| answer.clone())
            });
        self.calls.borrow_mut().push(line);
        self.regions.borrow_mut().push(call.region.to_string());
        self.outputs.borrow_mut().push(call.output);
        let cut = || Err(AwsError::Failed("The call was cut off.".to_string()));
        if self.stop.get() == Some(Stop::Before(at)) {
            return cut();
        }
        let answer = scripted.unwrap_or_else(|| self.act(call));
        if self.stop.get() == Some(Stop::After(at)) {
            return cut();
        }
        answer
    }
}
