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

#[test]
fn an_operator_alias_and_push_use_the_full_name_even_beside_a_sibling() {
    let dir = Dir::new("named-operator");
    let (printer, _) = say(true);
    let clock = FakeClock::before_expiry();
    for platform in ["linux/arm64", "linux/amd64", "windows/amd64"] {
        let original = HostKey::new("orchard", platform);
        let build = HostKey::named("orchard", platform, "build");
        let preview = HostKey::named("orchard", platform, "preview");
        let hosts = registry(&[
            Host::new(&original, HostState::Ready),
            Host::new(&build, HostState::Ready),
            Host::new(&preview, HostState::Ready),
        ]);
        let name = format!("orchard.{}.preview", platform.replace('/', "-"));
        let alias = format!("{HOST_ALIAS_PREFIX}{name}");
        let selected = pick(Some(&alias), &hosts, &dir.0, &printer, &clock).unwrap();
        assert_eq!(selected.key(), preview);
        assert_eq!(crate::push_host_name(selected), name);
        let absent = format!(
            "{HOST_ALIAS_PREFIX}orchard.{}.absent",
            platform.replace('/', "-")
        );
        assert!(pick(Some(&absent), &hosts, &dir.0, &printer, &clock).is_err());
    }
}
