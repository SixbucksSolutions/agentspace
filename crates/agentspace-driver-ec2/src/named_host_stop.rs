#[test]
fn named_host_last_release_checks_both_the_lease_and_the_registry() {
    for (own, sibling, starts) in [
        (HostState::Ready, HostState::Creating, 1),
        (HostState::Creating, HostState::Ready, 0),
    ] {
        let w = world();
        let key = HostKey::named("swim", ARM, "build");
        let original = HostKey::new("swim", ARM);
        let registry = Hosts {
            hosts: vec![Host::new(&original, sibling), Host::new(&key, own)],
        };
        {
            let held = hosts::lock(&w.ctx.home).unwrap();
            hosts::write(&w.ctx.home, &registry, &held).unwrap();
        }
        let mut ended = record(ID, "swim", ARM, "released", false);
        ended.host = Some("build".into());
        w.leases(vec![ended, record(OTHER, "swim", ARM, "ready", false)]);
        let lease = LeaseRef {
            id: ID,
            project: "swim",
            platform: ARM,
            host: Some("build"),
        };
        let detach: SharedDetach = w.fake.clone();
        assert_eq!(live_lease_remains(&w.ctx, &key, now()), Some(false));
        assert_eq!(ask_after_release(&w.ctx, &lease, &detach), starts == 1);
        assert_eq!(w.starts().len(), starts);
        if starts == 1 {
            assert_eq!(
                w.starts()[0].args,
                [
                    "down",
                    "-Host",
                    "swim.build",
                    "-Platform",
                    ARM,
                    "-Unleased",
                    "-Quiet"
                ]
            );
        }
    }
}
