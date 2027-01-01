#[test]
fn named_host_resize_ignores_a_ready_lease_on_another_host() {
    let ready = lease(1, LINUX, "ready", &[]);
    let mut pending = lease(2, LINUX, "pending", &[]);
    pending.host = Some("build".into());
    let at = agentspace_state::parse_time(&ready.created_at).unwrap();
    let leases = [ready, pending];
    let build = HostKey::named(PROJECT, LINUX.0, "build");
    let target = crate::provision::decide_type_for(&leases, &build, at);
    assert_eq!(target, Some("c9g.xlarge"));
}

#[test]
fn named_host_disk_gate_uses_the_supplied_stack_before_any_change() {
    let case = Case::new(LINUX, vec![], vec![]);
    case.stack.set(Some(Ok("UPDATE_IN_PROGRESS")));
    let key = HostKey::named(PROJECT, LINUX.0, "build");
    let disks = HostDisks {
        after_end: None,
        aws: &case,
        region: REGION,
        say: &FakeSay::default(),
        warned: &Default::default(),
        clock: &NoHost,
        remote: &NoHost,
        seam: agentspace_platforms::for_platform(LINUX.0).unwrap(),
        key: &key,
        alias: &key.operator_alias(),
        sign: &no_sign,
    };
    // A distinct marker catches any attempt to reconstruct the supplied stack from the key.
    let stack = "agentspace-host-demo--recorded";
    assert!(look(&disks, INSTANCE, stack).is_err());
    assert_eq!(
        case.stack_reads(),
        [format!("{STACKS} --stack-name {stack}")]
    );
    assert!(case.changes().is_empty());
}

/// A run places its own lease while another host has the same name on a larger request.
#[test]
fn named_host_disk_placement_keeps_each_hosts_requests_and_volumes_separate() {
    use crate::disks::ec2_stand_in::OTHER;

    for on in EACH {
        for run in [Run::Quick, Run::Full] {
            let name = on.2[0];
            let mut mine = lease(1, on, "pending", &[(name, 128)]);
            mine.host = Some("build".into());
            let peer = lease(2, on, "pending", &[(name, 256)]);
            let other = vol(SECOND, name, 32).on(OTHER, "attached");
            let bad = vol("vol-0c", name, 96).tagged("agentspace-host", "bad--name");
            let mut case = Case::new(on, vec![other.clone(), bad.clone()], vec![mine, peer]);
            let mut host = case.host();
            let mut sibling = host.clone();
            sibling.instance_id = Some(OTHER.into());
            case.key = HostKey::named(PROJECT, on.0, "build");
            host.host = case.key.record_host().map(str::to_string);
            host.stack = case.key.stack_name();
            let home = case.home();
            let held = agentspace_hosts::lock(&home).unwrap();
            let hosts = agentspace_hosts::Hosts {
                hosts: vec![sibling, host],
            };
            agentspace_hosts::write(&home, &hosts, &held).unwrap();
            drop(held);
            case.stack.set(Some(Ok("CREATE_COMPLETE")));
            let lines = case.run(run);
            assert!(case.is_placed(1));
            assert!(!case.is_placed(2));
            assert_eq!(case.lease(2).state, "pending");
            let volumes = case.volumes();
            assert!(volumes[..2] == [other, bad]);
            assert_eq!(volumes.len(), 3);
            assert_eq!(volumes[2].figures.0, 128);
            assert!(volumes[2].more_tags == [("agentspace-host".into(), "build".into())]);
            assert!(case.ssh.borrow().contains(&case.set_up(VOLUME, name, 128)));
            assert!(
                case.stack_reads()
                    .contains(&format!("{STACKS} --stack-name {}", case.key.stack_name()))
            );
            assert_eq!(
                lines
                    .iter()
                    .filter(
                        |l| l.starts_with("disk warning reason=") && l.contains("agentspace-host")
                    )
                    .count(),
                1
            );
        }
    }
}
