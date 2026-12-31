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
    assert_eq!(part, Some(("orchard".into(), "build - builder".into())));
    assert_eq!(
        home.part(LINUX_ARM).as_deref(),
        Some("architect - original")
    );
}

/// Two non-default hosts on one platform, with an unreadable project list.
/// Each keeps its own hostname, even when the other has the only label and project override.
#[test]
fn a_named_host_without_a_label_or_project_override_borrows_neither() {
    let home = Home::new();
    home.put("projects.json", "{");
    let mut build = lease(1, LINUX_ARM, "ready", None, 90);
    build.host = Some("build".into());
    let mut review = lease(2, LINUX_ARM, "ready", Some("#0725"), 30);
    review.host = Some("review".into());
    review.for_project = Some("orchard".into());
    home.leases(&[build, review]);
    let for_host = |name: &str| {
        parts(&Named {
            home: Some(home.path()),
            state_dir: Some(&home.state()),
            now: NOW,
            key: &HostKey::named("swim", LINUX_ARM, name),
        })
    };
    assert_eq!(for_host("build"), Some(("swim".into(), "build".into())));
    assert_eq!(
        for_host("review"),
        Some(("orchard".into(), "review - #0725".into()))
    );
}
