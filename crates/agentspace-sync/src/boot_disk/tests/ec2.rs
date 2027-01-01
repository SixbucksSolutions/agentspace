//! The trial's behavior in memory. A normal attachment starts with
//! DeleteOnTermination false. Snapshot completion is under the test's control.
//! Each answer is built afresh from the volumes, their attachments and snapshots.

use super::*;

fn option<'a>(call: &'a Call, flag: &str) -> Option<&'a str> {
    call.args
        .windows(2)
        .find(|pair| pair[0] == flag)
        .map(|pair| pair[1])
}

fn arg<'a>(call: &'a Call, flag: &str) -> &'a str {
    option(call, flag).unwrap_or_else(|| panic!("Missing {flag}"))
}

fn array(call: &Call, flag: &str) -> Vec<Value> {
    serde_json::from_str(arg(call, flag)).expect("Expected a JSON array")
}

fn specification(call: &Call, kind: &str) -> Value {
    let entries = array(call, "--tag-specifications");
    assert!(entries.len() == 1 && entries[0]["ResourceType"] == kind);
    entries[0]["Tags"].clone()
}

fn selected(row: &Value, filter: &str) -> bool {
    let (name, values) = filter
        .strip_prefix("Name=")
        .unwrap()
        .split_once(",Values=")
        .unwrap();
    values.split(',').any(|value| match name {
        "volume-id" => row["VolumeId"] == value,
        "snapshot-id" => row["SnapshotId"] == value,
        "tag-key" => row["Tags"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["Key"] == value),
        key => has_tag(
            row,
            key.strip_prefix("tag:").expect("Unexpected EC2 filter"),
            value,
        ),
    })
}

fn inventory(rows: &[Value], call: &Call, kind: &str) -> Result<Value, AwsError> {
    let mut found: Vec<_> = rows.iter().collect();
    if let Some(id) = option(call, "--volume-ids") {
        found.retain(|v| v["VolumeId"] == id);
        if found.is_empty() {
            return Err(AwsError::Failed("An error occurred (InvalidVolume.NotFound) when calling the DescribeVolumes operation".into()));
        }
    }
    for filter in call.args.iter().filter(|s| s.starts_with("Name=")) {
        found.retain(|v| selected(v, filter));
    }
    Ok(json!({(kind):found}))
}

impl World {
    fn instance(&self, rows: &[Value]) -> Value {
        let mut mappings = Vec::new();
        for volume in rows {
            for a in volume["Attachments"].as_array().unwrap() {
                if a["InstanceId"] == INSTANCE {
                    let attached = agentspace_driver_ec2::limits::kept::aws_instant(
                        a["AttachTime"].as_str().unwrap(),
                    )
                    .unwrap()
                    .0;
                    let stamp = format_time(attached + self.lag.borrow().skew);
                    mappings.push(json!({
                        "DeviceName":a["Device"],
                        "Ebs":{"VolumeId":volume["VolumeId"], "Status":a["State"],
                            "AttachTime":stamp, "DeleteOnTermination":a["DeleteOnTermination"]}
                    }));
                }
            }
        }
        let mut instance = json!({
            "InstanceId":INSTANCE,"State":{"Name":self.machine},
            "Placement":{"AvailabilityZone":ZONE},"RootDeviceName":self.device,
            "LaunchTime":self.after_detach.get().unwrap_or(&self.launch),
            "BlockDeviceMappings":mappings, "RootDeviceType":"ebs"
        });
        if self.device.is_empty() {
            instance.as_object_mut().unwrap().remove("RootDeviceName");
        }
        json!({"Reservations":[{"Instances":[instance]}]})
    }

    fn describe(&self, call: &Call) -> Result<Value, AwsError> {
        let lagged = self.lag.borrow_mut().read(call);
        let rows = lagged.as_deref();
        let mut answer = match call.operation {
            "describe-stacks" => {
                assert!(
                    call.service == "cloudformation" && arg(call, "--stack-name") == self.stack
                );
                json!({"Stacks":[{"StackStatus":self.stack_state,"StackName":self.stack,
                    "Outputs":[{"OutputKey":"InstanceId","OutputValue":self.stack_machine}]}]})
            }
            "describe-instances" => {
                assert!(arg(call, "--instance-ids") == INSTANCE);
                self.instance(rows.unwrap_or(&self.volumes.borrow()))
            }
            "describe-volumes" => {
                inventory(rows.unwrap_or(&self.volumes.borrow()), call, "Volumes")?
            }
            "describe-snapshots" => {
                assert!(arg(call, "--owner-ids") == "self");
                inventory(rows.unwrap_or(&self.snapshots.borrow()), call, "Snapshots")?
            }
            "describe-volume-status" => {
                let id = arg(call, "--volume-ids");
                assert!(self.root().is_some_and(|v| v["VolumeId"] == id));
                let (status, progress) = if self.initialized {
                    ("completed", 100)
                } else {
                    ("initializing", 38)
                };
                json!({"VolumeStatuses":[{"VolumeId":id,"VolumeStatus":{"Status":"ok",
                    "Details":[{"Name":"initialization-state","Status":status}]},
                    "InitializationStatusDetails":{"Progress":progress}}]})
            }
            _ => panic!("Unexpected EC2 read"),
        };
        if self.truncated == Some(call.operation) {
            answer["NextToken"] = json!("next");
        }
        Ok(answer)
    }

    fn save_volume(&self, call: &Call) -> Value {
        let disk = self.root().expect("Snapshot without a root");
        assert!(arg(call, "--volume-id") == disk["VolumeId"]);
        let snapshot = json!({
            "SnapshotId":self.fresh("snap"), "VolumeId":disk["VolumeId"],
            "VolumeSize":disk["Size"],"Encrypted":disk["Encrypted"],"State":"pending",
            "StartTime":format_time(self.now),"Tags":specification(call,"snapshot"),
            "Generation":disk["Generation"]
        });
        self.snapshots.borrow_mut().push(snapshot.clone());
        snapshot
    }

    fn restore(&self, call: &Call) -> Result<Value, AwsError> {
        let rate = option(call, "--volume-initialization-rate").map(|s| s.parse::<u64>().unwrap());
        let token = arg(call, "--client-token");
        assert!(!token.is_empty() && token.len() <= 64);
        self.requests.borrow_mut().push((rate, token.into()));
        if let Some(id) = &self.replay {
            return Ok(json!({"VolumeId":id}));
        }
        if self.refuse_rate && rate.is_some() {
            return Err(AwsError::Failed("An error occurred (VolumeInitializationRateExceeded) when calling the CreateVolume operation: Rate exceeded".into()));
        }
        let id = arg(call, "--snapshot-id");
        let snaps = self.snapshots.borrow();
        let snapshot = snaps
            .iter()
            .find(|s| s["SnapshotId"] == id)
            .expect("Unknown snapshot");
        assert!(snapshot["State"] == "completed");
        assert!(arg(call, "--availability-zone") == ZONE && arg(call, "--volume-type") == "gp3");
        assert!(arg(call, "--iops") == "3000" && arg(call, "--throughput") == "125");
        let gib = snapshot["VolumeSize"].as_i64().unwrap();
        if let Some(size) = option(call, "--size") {
            assert_eq!(size.parse::<i64>().unwrap(), gib);
        }
        let mut disk = root_volume(
            &self.fresh("vol"),
            gib,
            snapshot["Generation"].as_u64().unwrap(),
            self.now,
        );
        disk["Tags"] = specification(call, "volume");
        disk["SnapshotId"] = json!(id);
        disk["Encrypted"] = snapshot["Encrypted"].clone();
        self.volumes.borrow_mut().push(disk.clone());
        Ok(disk)
    }

    fn write(&self, call: &Call) -> Result<Value, AwsError> {
        match call.operation {
            "start-instances" if self.root().is_none() => {
                return Err(AwsError::Failed(format!(
                    "InvalidParameterValue: Instance does not have a volume attached at root ({})",
                    self.device
                )));
            }
            "create-snapshot" => return Ok(self.save_volume(call)),
            "create-volume" => return self.restore(call),
            "delete-snapshot" => {
                let id = arg(call, "--snapshot-id");
                let mut snaps = self.snapshots.borrow_mut();
                let index = snaps
                    .iter()
                    .position(|s| s["SnapshotId"] == id)
                    .expect("Unknown snapshot");
                if !self.keep_old {
                    snaps.remove(index);
                }
            }
            "create-tags" => {
                let id = arg(call, "--resources");
                let mut volumes = self.volumes.borrow_mut();
                let disk = volumes
                    .iter_mut()
                    .find(|v| v["VolumeId"] == id)
                    .expect("Unknown volume");
                let tags = disk["Tags"].as_array_mut().unwrap();
                for tag in array(call, "--tags") {
                    tags.retain(|old| old["Key"] != tag["Key"]);
                    tags.push(tag);
                }
            }
            "attach-volume" | "detach-volume" | "delete-volume" => {
                let id = arg(call, "--volume-id");
                let mut volumes = self.volumes.borrow_mut();
                let index = volumes
                    .iter()
                    .position(|v| v["VolumeId"] == id)
                    .expect("Unknown volume");
                let disk = &mut volumes[index];
                if call.operation == "detach-volume" {
                    assert!(at_root(disk, self.device) && !call.args.contains(&"--force"));
                    assert!(arg(call, "--instance-id") == INSTANCE);
                    disk["State"] = json!("available");
                    disk["Attachments"] = json!([]);
                    self.after_detach.set(self.change_on_detach);
                } else {
                    assert!(disk["State"] == "available" && disk["Attachments"] == json!([]));
                    if call.operation == "attach-volume" {
                        assert!(
                            arg(call, "--instance-id") == INSTANCE
                                && arg(call, "--device") == self.device
                        );
                        attach(disk, self.device, self.now, false);
                    } else {
                        volumes.remove(index);
                    }
                }
            }
            "modify-instance-attribute" => {
                assert!(arg(call, "--instance-id") == INSTANCE);
                let change = array(call, "--block-device-mappings");
                assert!(change.len() == 1 && change[0]["DeviceName"] == self.device);
                let mut volumes = self.volumes.borrow_mut();
                let disk = volumes
                    .iter_mut()
                    .find(|v| at_root(v, self.device))
                    .expect("No root");
                if !self.ignore_modify {
                    disk["Attachments"][0]["DeleteOnTermination"] =
                        change[0]["Ebs"]["DeleteOnTermination"].clone();
                }
            }
            _ => panic!("Unexpected EC2 action"),
        }
        Ok(Value::Null)
    }
}

impl Aws for World {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        assert!(
            call.region == REGION && (call.service == "ec2" || call.operation == "describe-stacks")
        );
        let lost = || AwsError::Failed("No reply".into());
        if self
            .interrupt
            .get()
            .is_some_and(|(at, _)| self.changes.get() >= at)
        {
            return Err(lost());
        }
        self.calls.borrow_mut().push(call.operation.into());
        if self.fail == Some(call.operation) {
            return Err(AwsError::Failed("Raw backend detail".into()));
        }
        let result = if call.operation.starts_with("describe-") {
            self.describe(call)?
        } else {
            let n = self.changes.get() + 1;
            self.changes.set(n);
            if self.interrupt.get() == Some((n, false)) {
                return Err(lost());
            }
            let old = self.lag.borrow().before(self, call.operation);
            let answer = self.write(call)?;
            self.lag.borrow_mut().publish(self, call.operation, &old);
            if self.interrupt.get() == Some((n, true)) {
                return Err(lost());
            }
            answer
        };
        Ok(if call.output == Output::Json {
            result
        } else {
            Value::Null
        })
    }
}
