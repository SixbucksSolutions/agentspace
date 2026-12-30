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
