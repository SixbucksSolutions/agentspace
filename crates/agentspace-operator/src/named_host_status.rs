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
