#[test]
fn named_host_idle_releases_only_the_host_with_stale_proof() {
    let p = place();
    let w = World::new();
    let named = "demo.linux-arm64.build";
    w.reports(&[("demo", None, "running"), (named, None, "running")]);
    *w.script.ssh.borrow_mut() = read(None, None);
    let mut stale = lease(1).record();
    stale["host"] = "build".into();
    let fresh = lease(2).touched(MINUTE).record();
    let file = serde_json::json!({"version":0, "leases":[fresh, stale]}).to_string();
    agentspace_state::parse(file.as_bytes()).unwrap();
    std::fs::write(p.state.join("leases.json"), file).unwrap();
    check(&p, &w);
    assert!(w.script.released() == [id(1)]);
    assert_eq!(
        w.script.of("status-host")[0].own(),
        [
            "status",
            "-Host",
            "demo.build",
            "-Platform",
            "linux/arm64",
            "-Quiet"
        ]
    );
    let alias = format!("agentspace-host.{named}");
    assert!(w.script.of("ssh")[0].own().contains(&alias));
}
