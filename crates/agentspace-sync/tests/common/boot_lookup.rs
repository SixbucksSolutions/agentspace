// Separate answers for the boot disk reads before the older command scripts.
// These scripts model an ordinary attached root and no boot snapshots. The
// recovery cases have their own changing EC2 inventory instead.
pub fn boot_lookup(
    service: &str,
    operation: &str,
    args: &[&str],
) -> Option<Result<String, String>> {
    let one = args.contains(&"--no-paginate");
    let value = |flag| args.windows(2).find(|p| p[0] == flag).map(|p| p[1]);
    match (service, operation) {
        ("ec2", "describe-instances") if one => {
            let id = value("--instance-ids")?;
            if !id.starts_with("i-") || !id[2..].bytes().all(|c| c.is_ascii_hexdigit()) {
                return None;
            }
            Some(Ok(r#"{"Reservations":[{"Instances":[{
                "InstanceId":"INSTANCE","State":{"Name":"stopped"},
                "Placement":{"AvailabilityZone":"us-east-2a"},
                "RootDeviceName":"/dev/sda1","RootDeviceType":"ebs",
                "LaunchTime":"2026-11-01T00:00:00Z",
                "BlockDeviceMappings":[{"DeviceName":"/dev/sda1","Ebs":{
                    "VolumeId":"VOLUME","Status":"attached",
                    "AttachTime":"2026-11-01T00:00:00Z","DeleteOnTermination":true
                }}]
            }]}]}"#
                .replace("INSTANCE", id)
                .replace("VOLUME", &format!("vol-{:017x}", 1))))
        }
        ("cloudformation", "describe-stacks") if one => {
            let stack = value("--stack-name")?;
            Some(Err(format!("Stack with id {stack} does not exist")))
        }
        ("ec2", "describe-snapshots")
            if one && value("--filters")?.starts_with("Name=tag:agentspace-boot,Values=") =>
        {
            Some(Ok(r#"{"Snapshots":[]}"#.into()))
        }
        _ => None,
    }
}
