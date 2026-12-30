#[test]
fn named_host_lease_authorizes_no_start_on_its_sibling() {
    let home = Home::new();
    let now = Cell::new(0);
    let mut active = lease("ready");
    active.host = Some("build".into());
    write_leases(&home.0, &[active]);
    for state in ["stopping", "stopped"] {
        Case::new(state, &now).run(&home).assert_refused(
            NO_LIVE_LEASE,
            &[],
            &["describe-instances", "clock"],
            "Only the other host has a lease",
        );
    }
}
