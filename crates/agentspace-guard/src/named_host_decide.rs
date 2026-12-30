#[test]
fn named_host_guard_only_stops_the_unleased_sibling() {
    let build = HostKey::named("orchard", "linux/arm64", "build");
    let hosts = [
        on("orchard", "linux/arm64", A),
        HostOnPlatform {
            key: build,
            instance_id: B.into(),
        },
    ];
    let launch = NOW - 100_000;
    let ec2 = [running(A, launch), running(B, launch)];
    for (name, held, due) in [(Some("build"), 1, 0), (None, 0, 1)] {
        let mut live = lease_on("linux/arm64", "orchard", "ready", Some(1800), None);
        live.host = name.map(str::to_owned);
        let lock = KeyedLock::new(ProvisionLock::Free);
        let actions = lock.run(&hosts, &[live], &ec2, NOW);
        assert!(
            matches!(actions[held], Action::Explained { horizon, .. } if horizon == NOW + 1800)
        );
        assert!(matches!(actions[due], Action::Stop { horizon, .. } if horizon == launch));
        assert_eq!(
            lock.asked.borrow().as_slice(),
            std::slice::from_ref(&hosts[due].key)
        );
    }
}
