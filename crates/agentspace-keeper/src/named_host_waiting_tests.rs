#[test]
fn named_host_waits_name_the_host_of_each_pending_lease() {
    let w = world();
    let mut build = pending(2).created(-900).record();
    build["host"] = "build".into();
    let original = pending(1).created(-900).record();
    let file = serde_json::json!({"version":0, "leases":[original, build]}).to_string();
    agentspace_state::parse(file.as_bytes()).unwrap();
    std::fs::write(w.state.join("leases.json"), file).unwrap();
    w.look(&mut Look::new(), 0);
    assert!(w.got() == [id(1), id(2)]);
    let expected = [
        line(0, "waiting begun", 1, "demo", NO_REASON),
        line(0, "waiting begun", 2, "demo.linux-arm64.build", NO_REASON),
    ];
    assert!(w.lines() == expected);
}
