#[test]
fn named_host_tags_its_own_instance_with_its_own_label() {
    use crate::commands::support::{name_host, paths};

    let env = known();
    let aws = AwsStandIn::works(&env.dir.path().join("aws"));
    let env = with_aws(env, &aws);
    let file = env.state_dir().join("hosts.json");
    let mut registry: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let other = format!("i-{:017x}", 72);
    assert!(other != INSTANCE);
    registry["hosts"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "project":"demo", "host":"build", "stack":"agentspace-host-demo--build",
            "state":"ready", "instance_id":other
        }));
    std::fs::write(file, registry.to_string()).unwrap();
    let mut build = record(ID_A, "ready", Some("ec2"));
    build.host = Some("build".into());
    build.label = Some("builder".into());
    let mut original = record(ID_B, "ready", Some("ec2"));
    original.label = Some("original".into());
    env.put(vec![build.clone(), original]);
    let world = World {
        var: &|name| env.vars.get(name).cloned(),
        cwd: Some(env.dir.path()),
        own_exe: &env.own_exe,
        now: &|| NOW,
        sleep: &|_| {},
        reach_bound: env.reach_bound,
        new_id: &|| panic!("No lease is created"),
        drivers: &[],
        token: &crate::commands::NoTokenStep,
        talk: &env.talk,
    };
    name_host(&world, &paths(&world).unwrap(), &env.state_dir(), &build);
    assert_eq!(aws.starts(), 1);
    let mut expected = call_for("build - builder");
    expected[7] = other;
    assert!(aws.args() == expected);
}
