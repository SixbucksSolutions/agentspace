#[test]
fn named_host_never_falls_back_to_a_project_only_command() {
    let home = home_with_cache("named-host-no-fallback");
    let rig = Rig::new(&home, false, false, vec![]);
    let reach = zoned(utc);
    let key = HostKey::named("swimcoach", "linux/arm64", "build");
    assert_eq!(linux_arm64_project(&key), None);
    assert!(
        no_host_message(&key).contains("provision -Host swimcoach.build -Platform linux/arm64")
    );
    assert!(reach.access_keyed(&rig.ctx, &rig.ca_env, &key).is_err());
    assert!(
        reach
            .provision_keyed(&rig.ctx, &rig.ca_env, &key, &rig.say, &rig.aws, &rig.remote)
            .is_err()
    );
    assert!(reach.inner.calls().is_empty());
}

#[test]
fn named_host_lease_does_not_block_an_unleased_siblings_stop() {
    let mut registry = swimcoach_hosts();
    registry.hosts[0].instance_id = Some(ID.into());
    let key = HostKey::named("swimcoach", "linux/arm64", "build");
    let mut sibling = Record::new(&key, HostState::Ready);
    sibling.instance_id = Some(OTHER_ID.into());
    registry.hosts.insert(0, sibling);
    let home = home_with_registry("named-host-unleased", &registry);
    let mut active = lease(1, "swimcoach", "ready", Some(now_unix() + 600), None);
    active["host"] = json!("build");
    write_leases(&home, vec![active]);
    let rig = Rig::new(&home, false, false, vec![ok(json!({}))]);
    rig.run(&unleased("swimcoach", "linux/arm64")).unwrap();
    assert!(rig.aws.calls() == [stop_line()]);
}
