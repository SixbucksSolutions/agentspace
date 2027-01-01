/// All of these ends are releases. An expiry in the past would need EC2's
/// clock. The warning also covers the *future* expiry of a silent release.
fn disk_lease(release: Option<i64>, expiry: i64) -> Value {
    let state = if release.is_some() {
        "released"
    } else {
        "ready"
    };
    let mut lease = lease_on("linux/arm64", state, Some(expiry));
    lease["created_at"] = json!(format_time(NOW - 14_400));
    lease["disks_end"] = json!(true);
    if let Some(at) = release {
        lease["released_at"] = json!(format_time(at));
    }
    lease
}

fn disk_calls(aws: &FakeAws, operation: &str) -> usize {
    aws.calls
        .borrow()
        .iter()
        .filter(|line| line.starts_with(operation))
        .count()
}

fn warning_disk(name: &str, host: Option<&str>) -> Value {
    let mut tags = vec![
        json!({"Key":"agentspace-project", "Value":"agentspace"}),
        json!({"Key":"agentspace-platform", "Value":"linux/arm64"}),
        json!({"Key":"agentspace-name", "Value":name}),
    ];
    if let Some(host) = host {
        tags.push(json!({"Key":"agentspace-host", "Value":host}));
    }
    json!({"State":"available", "Tags":tags})
}

#[test]
fn ending_once_per_host_and_end_in_one_read_per_region() {
    for distinct in [false, true] {
        let w = World::new();
        let mut build = record(
            "agentspace",
            None,
            "agentspace-host-agentspace--build",
            IDS[1],
        );
        build["host"] = json!("build");
        if distinct {
            build["region"] = json!("us-east-1");
        }
        let hosts = [
            record("agentspace", None, "agentspace-host-agentspace", IDS[0]),
            build,
        ];
        let mut leases = [
            disk_lease(None, NOW + 7201),
            disk_lease(Some(NOW - 60), NOW + 7201),
        ];
        leases[1]["silent"] = json!(true);
        leases[1]["host"] = json!("build");
        let stock = aws_of(&[
            (IDS[0], "stopped", NOW - 100_000),
            (IDS[1], "stopped", NOW - 100_000),
        ]);
        let aws = FakeAws {
            calls: RefCell::default(),
            answer: Box::new(move |line| {
                if line.starts_with("ec2 describe-volumes") {
                    let mut gone = warning_disk("old-data", None);
                    gone["State"] = json!("deleting");
                    Ok(json!({"Volumes":[
                        warning_disk("source-tree", None),
                        warning_disk("build-tree", Some("build")),
                        warning_disk("unknown-tree", Some("other")),
                        warning_disk("bad\nname", None), gone
                    ]}))
                } else {
                    (stock.answer)(line)
                }
            }),
        };
        let pass = |leases: &[Value]| {
            w.seed(&hosts, leases);
            assert_eq!(w.run(&FakeSay::default(), &aws).unwrap().failed, 0);
        };
        let path = w.state_dir().join("attention.log");
        let saved = "A keeper line\nTorn";
        std::fs::write(&path, saved).unwrap();
        pass(&leases);
        assert_eq!(disk_calls(&aws, "ec2 describe-volumes"), 0);
        for lease in &mut leases {
            lease["expires_at"] = json!(format_time(NOW + 7200));
        }
        pass(&leases);
        let mut temporary = leases.to_vec();
        let mut pending = lease_on("linux/arm64", "pending", None);
        pending["disks_end"] = json!(true);
        temporary.push(pending);
        pass(&temporary);
        pass(&leases);
        let log = std::fs::read_to_string(&path).unwrap();
        assert!(log.starts_with("A keeper line\nTorn\n"));
        assert_eq!(
            disk_calls(&aws, "ec2 describe-volumes"),
            if distinct { 2 } else { 1 }
        );
        assert_eq!(log.matches(" ending begun ").count(), 2);
        assert!(log.lines().any(|l| l.contains(" host=agentspace ")
            && l.contains("source-tree")
            && !l.contains("build-tree")));
        assert!(log.lines().any(|l| l.contains(".build ")
            && l.contains("build-tree")
            && !l.contains("source-tree")));
        assert!(!log.contains("unknown-tree") && !log.contains("bad") && !log.contains("old-data"));
        leases[0]["expires_at"] = json!(format_time(NOW + 3600));
        pass(&leases);
        leases[0]["expires_at"] = json!(format_time(NOW + 7201));
        pass(&leases);
        pass(&leases);
        let log = std::fs::read_to_string(&path).unwrap();
        assert_eq!(log.matches(" ending begun ").count(), 3);
        assert_eq!(log.matches(" ending over ").count(), 2);
        pass(&[]);
        let log = std::fs::read_to_string(path).unwrap();
        assert_eq!(log.matches(" ending over ").count(), 3);
        assert_eq!(disk_calls(&aws, "cloudformation describe-stacks"), 0);
    }
}

#[test]
fn overdue_only_after_fifteen_minutes_then_closed_and_done_skipped() {
    let w = World::new();
    let key = HostKey::linux_arm64("agentspace");
    let lock = agentspace_hosts::try_run_lock_keyed(&w.ctx.home, &key)
        .unwrap()
        .unwrap();
    let stock = aws_of(&[(ARM_ID, "stopped", NOW - 100_000)]);
    let home = w.ctx.home.clone();
    let aws = FakeAws {
        calls: RefCell::default(),
        answer: Box::new(move |line| {
            if line.starts_with("cloudformation describe-stacks") {
                assert!(run_is_running_keyed(&home, &key).unwrap());
                assert!(agentspace_state::lock(&home.join(".agentspace")).is_ok());
                Err(AwsError::Failed(
                    "Stack with id agentspace-host-agentspace does not exist".into(),
                ))
            } else if line.starts_with("ec2 describe-volumes") {
                Ok(json!({"Volumes":[]}))
            } else if line.starts_with("ec2 describe-snapshots") {
                Ok(json!({"Snapshots":[]}))
            } else {
                (stock.answer)(line)
            }
        }),
    };
    let pass = |age| {
        w.seed(
            &four_hosts()[1..2],
            &[disk_lease(Some(NOW - age), NOW + 3600)],
        );
        assert_eq!(w.run(&FakeSay::default(), &aws).unwrap().failed, 0);
    };
    let path = w.state_dir().join("attention.log");
    pass(899);
    assert!(!path.exists());
    pass(900);
    pass(900);
    assert_eq!(disk_calls(&aws, "cloudformation describe-stacks"), 0);
    let log = std::fs::read_to_string(&path).unwrap();
    assert_eq!(log.matches(" disks begun ").count(), 1);
    assert!(log.contains("provision.lock"));
    drop(lock);
    pass(900);
    let reads = aws.calls.borrow().len();
    assert_ne!(disk_calls(&aws, "cloudformation describe-stacks"), 0);
    pass(900);
    // Only the guard's ordinary instance query.
    assert_eq!(aws.calls.borrow().len(), reads + 1);
    let log = std::fs::read_to_string(path).unwrap();
    assert_eq!(log.matches(" disks over ").count(), 1);
    assert_eq!(log.lines().count(), 2);
}

#[test]
fn new_lease_during_instance_query_protects_the_disks() {
    let w = World::new();
    let old = disk_lease(Some(NOW - 900), NOW + 3600);
    w.seed(&four_hosts()[1..2], std::slice::from_ref(&old));
    let stock = aws_of(&[(ARM_ID, "stopped", NOW - 100_000)]);
    let path = w.state_dir().join("leases.json");
    let new = disk_lease(None, NOW + 8000);
    let aws = FakeAws {
        calls: RefCell::default(),
        answer: Box::new(move |line| {
            assert!(line.starts_with("ec2 describe-instances"));
            std::fs::write(&path, json!({"version":0,"leases":[old,new]}).to_string()).unwrap();
            (stock.answer)(line)
        }),
    };
    assert_eq!(w.run(&FakeSay::default(), &aws).unwrap().failed, 0);
    assert_eq!(aws.calls.borrow().len(), 1);
    assert!(!w.state_dir().join("attention.log").exists());
}

#[test]
fn missed_end_after_sign_in_failure_is_reported_once() {
    let w = World::new();
    w.seed(
        &four_hosts()[1..2],
        &[disk_lease(Some(NOW - 900), NOW + 3600)],
    );
    let aws = FakeAws {
        calls: RefCell::default(),
        answer: Box::new(|_| Err(AwsError::SignIn)),
    };
    for _ in 0..2 {
        assert!(w.run(&FakeSay::default(), &aws).is_err());
    }
    let log = std::fs::read_to_string(w.state_dir().join("attention.log")).unwrap();
    assert_eq!(log.matches(" disks begun ").count(), 1);
    assert!(log.contains("AWS sign-in"));
}
