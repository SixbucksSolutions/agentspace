#[test]
fn named_host_pending_label_survives_a_ready_lease_on_another_host() {
    let home = Home::new();
    let mut build = lease(1, LINUX_ARM, "pending", Some("builder"), 90);
    build.host = Some("build".into());
    build.for_project = Some("orchard".into());
    let original = lease(2, LINUX_ARM, "ready", Some("original"), 30);
    home.leases(&[build, original]);
    let part = parts(&Named {
        home: Some(home.path()),
        state_dir: Some(&home.state()),
        now: NOW,
        key: &HostKey::named("swim", LINUX_ARM, "build"),
    });
    assert_eq!(part, Some(("orchard".into(), "builder".into())));
    assert_eq!(home.part(LINUX_ARM).as_deref(), Some("original"));
}
