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
        p.lines(),
        [
            "alive acted project=demo platform=linux/arm64 host=demo.linux-arm64.build \
          last=2026-12-01T09:00:00Z released=1 of=1"
        ]
    );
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

/// Both records are old. Only the proof read on the host can tell which one
/// is still busy. Read through each host's alias, then check every release.
#[test]
fn named_host_hour_both_orders() {
    let names = ["demo", "demo.linux-arm64.build"];
    for stale in [0, 1] {
        for order in [[0, 1], [1, 0]] {
            let (p, w) = (place(), World::new());
            let mut records = [lease(1).record(), lease(2).record()];
            records[1]["host"] = "build".into();
            let file = serde_json::json!({"version":0, "leases":order.map(|i| &records[i])});
            std::fs::write(p.state.join("leases.json"), file.to_string()).unwrap();
            w.reports(&[(names[0], None, "running"), (names[1], None, "running")]);
            *w.script.sshs.borrow_mut() = order
                .map(|i| read(None, Some(if i == stale { HOUR } else { MINUTE })))
                .into();
            check(&p, &w);
            let reads = w.script.of("ssh");
            assert_eq!(reads.len(), 2);
            for (call, i) in reads.iter().zip(order) {
                assert!(
                    call.own()
                        .contains(&format!("agentspace-host.{}", names[i]))
                );
            }
            assert!(w.script.released() == [id(if stale == 0 { 1 } else { 2 })]);
        }
    }
}
