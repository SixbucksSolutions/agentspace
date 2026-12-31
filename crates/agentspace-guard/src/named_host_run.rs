/// H5's original host and a second Linux arm64 host in the same project.
/// Keep the describe result in one order even when the registry is reversed.
fn run_siblings(reverse: bool, mut leases: Vec<Value>) -> (Report, FakeAws) {
    let w = World::new();
    let mut build = record(
        "agentspace",
        None,
        "agentspace-host-agentspace--build",
        IDS[1],
    );
    build["host"] = json!("build");
    let mut hosts = [
        record("agentspace", None, "agentspace-host-agentspace", IDS[0]),
        build,
    ];
    if reverse {
        hosts.reverse();
        leases.reverse();
    }
    w.seed(&hosts, &leases);
    let aws = aws_of(&[
        (IDS[0], "running", NOW - 100_000),
        (IDS[1], "running", NOW - 100_000),
    ]);
    let Ok(report) = w.run(&FakeSay::default(), &aws) else {
        panic!("Guard run failed")
    };
    assert_eq!((report.hosts, report.running, report.failed), (2, 2, 0));
    (report, aws)
}

fn sibling_lease(index: usize, expires: i64) -> Value {
    let mut lease = lease_on("linux/arm64", "ready", Some(expires));
    if index == 1 {
        lease["host"] = json!("build");
    }
    lease
}

fn assert_sibling_horizon(aws: &FakeAws, index: usize, horizon: i64) {
    assert!(calls_for(aws, IDS[index]) == ["ssm send-command"]);
    let expected = horizon.to_string();
    assert!(aws.calls.borrow().iter().any(|line| {
        line.starts_with("ssm send-command ")
            && line.split_whitespace().any(|word| word == IDS[index])
            && line.split_whitespace().any(|word| word == expected)
    }));
}

/// Both instances are past the launch grace. One has never had a lease.
#[test]
fn named_host_guard_both_orders() {
    for held in [0, 1] {
        for reverse in [false, true] {
            let (report, aws) = run_siblings(reverse, vec![sibling_lease(held, NOW + 600)]);
            assert_eq!(report.stopped, 1);
            assert!(calls_for(&aws, IDS[1 - held]) == ["ec2 stop-instances"]);
            assert_sibling_horizon(&aws, held, NOW + 600);
        }
    }
}

/// The sibling has a newer expiry and a live lease. Neither extends this
/// host's grace, which lasts up to but excludes the second of the stop.
#[test]
fn named_host_expiry_both_orders() {
    for expired in [0, 1] {
        let held = 1 - expired;
        for reverse in [false, true] {
            for remaining in [1, 0] {
                let end = NOW - GRACE_SECONDS + remaining;
                let (report, aws) = run_siblings(
                    reverse,
                    vec![
                        sibling_lease(expired, end),
                        sibling_lease(held, NOW - 60),
                        sibling_lease(held, NOW + 600),
                    ],
                );
                assert_sibling_horizon(&aws, held, NOW + 600);
                if remaining == 0 {
                    assert_eq!(report.stopped, 1);
                    assert!(calls_for(&aws, IDS[expired]) == ["ec2 stop-instances"]);
                } else {
                    assert_eq!((report.stopped, report.unexplained), (0, 1));
                    assert_sibling_horizon(&aws, expired, end);
                }
            }
        }
    }
}

/// Each sent horizon is the latest expiry on that host, even when the
/// project's longest lease belongs to its sibling.
#[test]
fn named_host_horizon_both_orders() {
    for longer in [0, 1] {
        for reverse in [false, true] {
            let (report, aws) = run_siblings(
                reverse,
                vec![
                    sibling_lease(longer, NOW + 300),
                    sibling_lease(1 - longer, NOW + 600),
                    sibling_lease(longer, NOW + 1800),
                ],
            );
            assert_eq!((report.stopped, report.unexplained), (0, 0));
            assert_sibling_horizon(&aws, longer, NOW + 1800);
            assert_sibling_horizon(&aws, 1 - longer, NOW + 600);
        }
    }
}
