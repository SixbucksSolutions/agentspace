#[test]
fn named_host_registry_looks_up_the_whole_arm64_key() {
    let key = HostKey::named("swimcoach", "linux/arm64", "build");
    let mut hosts = swimcoach_hosts();
    assert!(find_keyed(&hosts, &key).is_err());
    assert_eq!(crate::linux_arm64_project(&key), None);
    assert_eq!(host_flags(&key), "swimcoach.build -Platform linux/arm64");
    hosts.hosts.push(Host::new(&key, HostState::Creating));
    assert_eq!(
        find_keyed(&hosts, &key).unwrap().stack,
        "agentspace-host-swimcoach--build"
    );
    hosts.hosts.reverse();
    let old = HostKey::linux_arm64("swimcoach");
    assert_eq!(
        find_keyed(&hosts, &old).unwrap().stack,
        "agentspace-host-swimcoach"
    );
}
