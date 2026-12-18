//! A stack `deploy` creates takes its subnet from the current region's network, and with none
//! listed from `stack-parameters.json` with no zone read; an update is given no subnet (D183 Z3,
//! Z4; docs/operator.md, deploy, "Where a new host goes").

use super::*;

/// Whether `call` is one of the zone choice's two reads.
fn is_zone_read(call: &str) -> bool {
    call.starts_with("ec2 describe-instance-type-offerings ")
        || call.starts_with("ec2 describe-instances ")
}

/// Z4: an update is given no `SubnetId` and no `VpcId`, with a type or without one, however the
/// parameters file reads, and makes neither zone read.
#[test]
fn an_update_passes_no_subnet_and_makes_no_zone_read() {
    let w = with_ca(World::new("zone-update").with_deploy_files());
    w.seed_registry(None, &[(PROJECT, HostState::Ready)]);
    for instance_type in [None, Some("m9g.2xlarge")] {
        let aws = ScriptedAws::new(vec![status("UPDATE_COMPLETE"), outputs()]);
        host_stack(&w, &aws, instance_type).unwrap();
        let calls = aws.calls();
        let deploy = calls
            .iter()
            .find(|c| c.starts_with("cloudformation deploy "))
            .expect("an update deploys");
        assert!(
            !deploy.contains("SubnetId") && !deploy.contains("VpcId"),
            "{instance_type:?}"
        );
        assert!(!calls.iter().any(|c| is_zone_read(c)), "{instance_type:?}");
    }
}

/// Z3: with no network listed for the region (none is, until v1.11's regions are wired), a
/// creation takes the file's pair, at the same point as before v1.11, and makes neither zone read.
#[test]
fn a_creation_with_no_network_takes_the_files_pair_and_makes_no_zone_read() {
    let w = with_ca(World::new("zone-create").with_deploy_files());
    w.seed_registry(None, &[(PROJECT, HostState::Creating)]);
    for instance_type in [None, Some("m9g.4xlarge")] {
        let aws = ScriptedAws::new(vec![missing(), outputs()]);
        host_stack(&w, &aws, instance_type).unwrap();
        let calls = aws.calls();
        assert!(!calls.iter().any(|c| is_zone_read(c)), "{calls:?}");
        assert!(
            calls[2].contains(" | SubnetId=SUBNET_Y | VpcId=VPC_X | "),
            "{instance_type:?}"
        );
        assert_eq!(calls.len(), 4, "{instance_type:?}");
    }
}
