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
                w.log_texts(),
                ["stop asked project=swim platform=linux/arm64 host=swim.linux-arm64.build"]
            );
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

/// A live sibling cannot veto the stop, or receive it. Exercise both registry
/// and lease orders, including an old lease with no host field (D259 H5).
#[test]
fn named_host_last_release_both_orders() {
    for (ended_host, live_host, args) in [
        (
            None,
            Some("build"),
            vec!["down", "-Host", "swim", "-Unleased", "-Quiet"],
        ),
        (
            Some("build"),
            None,
            vec![
                "down",
                "-Host",
                "swim.build",
                "-Platform",
                ARM,
                "-Unleased",
                "-Quiet",
            ],
        ),
    ] {
        for reverse in [false, true] {
            let w = world();
            let mut registry = Hosts {
                hosts: vec![
                    Host::new(&HostKey::new("swim", ARM), HostState::Ready),
                    Host::new(&HostKey::named("swim", ARM, "build"), HostState::Ready),
                ],
            };
            let mut ended = record(ID, "swim", ARM, "released", false);
            ended.host = ended_host.map(str::to_owned);
            let mut live = record(OTHER, "swim", ARM, "ready", false);
            live.host = live_host.map(str::to_owned);
            let mut records = vec![ended, live];
            if reverse {
                registry.hosts.reverse();
                records.reverse();
            }
            {
                let held = hosts::lock(&w.ctx.home).unwrap();
                hosts::write(&w.ctx.home, &registry, &held).unwrap();
            }
            w.leases(records);
            let lease = LeaseRef {
                id: ID,
                project: "swim",
                platform: ARM,
                host: ended_host,
            };
            let detach: SharedDetach = w.fake.clone();
            assert!(ask_after_release(&w.ctx, &lease, &detach));
            let starts = w.starts();
            assert_eq!(starts.len(), 1);
            assert!(starts[0].args == args);
        }
    }
}
