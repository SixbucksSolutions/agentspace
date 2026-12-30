#[test]
fn named_host_lease_and_operator_aliases_reach_the_same_record() {
    let dir = Dir::new("named-host");
    let mut build = lease_on("agentspace", "linux/arm64", "0a1a2a3a");
    build.host = Some("build".into());
    write_leases(
        &dir.0,
        vec![lease_on("agentspace", "linux/arm64", "0e1e2e3e"), build],
    );
    let (printer, _) = say(true);
    let clock = FakeClock::before_expiry();
    let key = HostKey::named("agentspace", "linux/arm64", "build");
    let hosts = registry(&[
        host("agentspace", HostState::Ready),
        Host::new(&key, HostState::Ready),
    ]);
    let operator = format!("{HOST_ALIAS_PREFIX}agentspace.linux-arm64.build");
    for alias in [operator.as_str(), LINUX_LEASE] {
        let selected = pick(Some(alias), &hosts, &dir.0, &printer, &clock).unwrap();
        assert_eq!(selected.host.as_deref(), Some("build"));
    }
    let only_original = registry(&[host("agentspace", HostState::Ready)]);
    assert!(pick(Some(LINUX_LEASE), &only_original, &dir.0, &printer, &clock).is_err());
}
