#[test]
fn named_host_resize_counts_each_hosts_waiters_separately() {
    let mut large = record("pending", "orchard", Some("ec2"), "xl");
    large.host = Some("build".into());
    let leases = [large, record("pending", "orchard", Some("ec2"), "s")];
    let build = HostKey::named("orchard", "linux/arm64", "build");
    assert_eq!(resize_target_keyed(&leases, &build), Some("c9g.4xlarge"));
    assert_eq!(resize_target(&leases, "orchard"), Some("c9g.large"));
}
