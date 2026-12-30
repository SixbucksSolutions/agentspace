#[test]
fn named_host_board_holders_use_distinct_leases_on_one_platform() {
    let (w, p) = (World::new(), Place::new());
    write_registry(
        &p,
        r#"{"version":0,"hosts":[
        {"project":"alpha","stack":"agentspace-host-alpha","state":"ready"},
        {"project":"alpha","host":"build","stack":"agentspace-host-alpha--build","state":"ready"}
    ]}"#,
    );
    let mut build: serde_json::Value =
        serde_json::from_str(&platform_lease(ID_B, "alpha", "linux/arm64", ALIAS_B)).unwrap();
    build["host"] = "build".into();
    write_leases(
        &p.state,
        &[
            build.to_string(),
            platform_lease(ID_A, "alpha", "linux/arm64", ALIAS_A),
        ],
    );
    assert_eq!(pass(&w, &p).exit_code, 0);
    assert!(starts(&w) == [format!("start {ID_A}"), format!("start {ID_B}")]);
    for name in ["alpha", "alpha.linux-arm64.build"] {
        assert!(p.state.join(format!("board-holder.{name}.json")).is_file());
    }
}
