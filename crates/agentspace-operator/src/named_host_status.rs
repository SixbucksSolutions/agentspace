#[test]
fn named_host_status_counts_and_stop_time_are_its_own() {
    let build = HostKey::named("orchard", "linux/arm64", "build");
    let mut active = lease("orchard", "ready", Some(NOW + 900), None);
    active.host = Some("build".into());
    let ended = lease("orchard", "released", Some(NOW + 300), Some(NOW - 20));
    let view = LeaseView::new(vec![ended, active], NOW);
    let original = k("orchard");
    assert_eq!(view.live(&build), 1);
    assert_eq!(view.live(&original), 0);
    assert!(view.needs_launch_time(&original, "running"));
    assert!(!view.needs_launch_time(&build, "running"));
    assert_eq!(view.stop_time(&original, NOW - 300), NOW - 20 + 15 * 60);
}

#[test]
fn last_use_is_for_this_host_alone_and_includes_old_records_without_a_hostname() {
    let build = HostKey::named("orchard", "linux/arm64", "build");
    let mut active = lease("orchard", "ready", Some(NOW + 900), None);
    active.host = Some("build".into());
    let mut released = lease("orchard", "released", Some(NOW + 300), Some(NOW - 60));
    released.host = Some("architect".into());
    let earlier_expiry = lease("orchard", "released", Some(NOW - 600), Some(NOW - 5));
    let other = lease("garden", "ready", Some(NOW + 600), None);
    let view = LeaseView::new(vec![released, earlier_expiry, other, active], NOW);
    assert_eq!(
        view.last_used_line(&build, |_| unreachable!()),
        "Last used now"
    );
    assert_eq!(
        view.last_used_line(&k("orchard"), |end| {
            assert_eq!(end, NOW - 60);
            Some(5 * 3600)
        }),
        "Last used 1:33am, 2026-11-23"
    );
    let expired = lease("orchard", "ready", Some(NOW), None);
    let view = LeaseView::new(vec![expired], NOW);
    assert_eq!(
        view.last_used_line(&k("orchard"), |_| None),
        "Last used 8:34pm, 2026-11-22 UTC"
    );
}

#[test]
fn a_lease_that_never_reached_ready_does_not_use_the_host() {
    let view = LeaseView::new(
        vec![
            lease("orchard", "pending", None, None),
            lease("orchard", "released", None, Some(NOW - 20)),
            lease("orchard", "unsatisfiable", None, None),
        ],
        NOW,
    );
    assert_eq!(view.live(&k("orchard")), 1);
    assert_eq!(
        view.last_used_line(&k("orchard"), |_| unreachable!()),
        "Last used never"
    );
}
