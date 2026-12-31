// Both pending checks catch a driver's panic. Recording the calls also catches a skipped check.
struct NamedDriver(Log);

impl NamedDriver {
    fn check(&self, operation: &str, host: Option<&str>) {
        if host == Some("build") {
            self.0.borrow_mut().push(operation.into());
        }
    }
}

impl Driver for NamedDriver {
    fn name(&self) -> &'static str {
        "fake"
    }

    fn place(&self, _: &Context, _: &PlaceRequest) -> Result<Placed, Failure> {
        panic!("Unexpected lease creation")
    }

    fn check_pending(&self, _: &Context, lease: &LeaseRef) -> PendingCheck {
        self.check("pending", lease.host);
        PendingCheck::Nothing
    }

    fn check_setup(&self, _: Option<&Path>, _: &str, _: &str, host: Option<&str>) -> SetupCheck {
        self.check("setup", host);
        SetupCheck::Unsure
    }

    fn renew(
        &self,
        ctx: &Context,
        lease: &LeaseRef,
        ttl: u32,
    ) -> Result<Box<dyn Renewal>, Failure> {
        self.check("renew", lease.host);
        Fake::new("fake", &Log::default()).renew(ctx, lease, ttl)
    }

    fn check_release(&self, _: &Context, lease: &LeaseRef) -> Result<(), Failure> {
        self.check("check_release", lease.host);
        Ok(())
    }

    fn release(&self, _: &Context, lease: &LeaseRef) -> Result<(), Failure> {
        self.check("release", lease.host);
        Ok(())
    }
}

#[test]
fn named_host_follows_the_lease_through_checks_renewal_and_release() {
    let mut env = Env::new();
    let _ssh = env.quiet_ssh();
    let log = Log::default();
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(NamedDriver(log.clone()))];
    let original = record(ID_B, "ready", Some("fake"));
    for (state, commands) in [
        ("pending", &["get"][..]),
        ("ready", &["renew", "release"][..]),
    ] {
        let mut build = record(ID_A, state, Some("fake"));
        build.host = Some("build".into());
        env.put(vec![original.clone(), build]);
        for command in commands {
            let outcome = env.run(&["lease", command, ID_A], &drivers, &[]);
            assert_eq!(outcome.exit_code, 0, "{command}");
            let leases = env.records();
            assert!(leases[0] == original);
            assert_eq!(leases[1].host.as_deref(), Some("build"));
        }
    }
    let mut calls = log_of(&log);
    calls.sort();
    assert_eq!(
        calls,
        ["check_release", "pending", "release", "renew", "setup"]
    );
}

#[test]
fn named_host_release_removes_only_the_stable_alias_of_its_own_lease() {
    let home = tempfile::tempdir().unwrap();
    let ssh = home.path().join("ssh");
    let aliases = ssh.join("agentspace.d");
    std::fs::create_dir_all(&aliases).unwrap();
    let original = record(ID_A, "ready", Some("ec2"));
    let mut build = record(ID_B, "ready", Some("ec2"));
    build.host = Some("build".into());
    build.expires_at = Some(format_time(NOW + 60));
    let leases = [original, build];
    for lease in &leases {
        let name = &lease.ssh.as_ref().unwrap().host_alias;
        let bytes = format!(
            "# agentspace lease {}; test\nHost {name}\n  User ubuntu\n",
            lease.id
        );
        std::fs::write(aliases.join(name), bytes).unwrap();
        super::support::keep_stable(
            crate::Sub::Renew,
            false,
            Some(home.path()),
            Some(&ssh),
            &leases,
            lease,
            NOW,
        );
    }
    let old = aliases.join("agentspace-project.demo");
    let named = aliases.join("agentspace-project.demo.linux-arm64.build");
    let before = std::fs::read(&old).unwrap();
    assert!(named.is_file());
    let mut after = leases;
    after[1].state = "released".into();
    after[1].ssh = None;
    after[1].released_at = Some(format_time(NOW));
    super::support::keep_stable(
        crate::Sub::Release,
        false,
        Some(home.path()),
        Some(&ssh),
        &after,
        &after[1],
        NOW,
    );
    assert!(!named.exists());
    assert!(std::fs::read(old).unwrap() == before);
}

#[test]
fn create_reobserves_outside_the_lock_once_then_stops_on_a_second_change() {
    use agentspace_driver_api::{Observation, ObserveRequest};
    struct Changing(Log, bool);
    impl Driver for Changing {
        fn name(&self) -> &'static str {
            "fake"
        }
        fn observe(
            &self,
            req: &ObserveRequest<'_>,
            _: &dyn Fn(&str) -> Option<OsString>,
        ) -> Result<Observation, Failure> {
            let _lock = agentspace_state::lock(req.state_dir).unwrap();
            self.0.borrow_mut().push("observe".into());
            Ok(Observation::default())
        }
        fn place_observed(
            &self,
            _: &Context,
            _: &PlaceRequest,
            _: &Observation,
        ) -> Result<Option<Placed>, Failure> {
            let mut log = self.0.borrow_mut();
            log.push("place".into());
            Ok((self.1 && log.len() == 4).then_some(Placed::Pending))
        }
        fn place(&self, _: &Context, _: &PlaceRequest) -> Result<Placed, Failure> {
            panic!("Unobserved placement")
        }
        fn renew(&self, _: &Context, _: &LeaseRef, _: u32) -> Result<Box<dyn Renewal>, Failure> {
            panic!("Unexpected renewal")
        }
        fn check_release(&self, _: &Context, _: &LeaseRef) -> Result<(), Failure> {
            panic!("Unexpected release check")
        }
        fn release(&self, _: &Context, _: &LeaseRef) -> Result<(), Failure> {
            panic!("Unexpected release")
        }
    }
    for stable in [false, true] {
        let env = Env::new();
        let log = Log::default();
        let drivers: Vec<Box<dyn Driver>> = vec![Box::new(Changing(log.clone(), stable))];
        let out = env.run(
            &[
                "lease",
                "create",
                "--host",
                "build",
                "--project",
                "demo",
                "--platform",
                "linux/arm64",
                "--size",
                "m",
            ],
            &drivers,
            &[ID_A, ID_B],
        );
        assert_eq!(log_of(&log), ["observe", "place", "observe", "place"]);
        assert_eq!(env.records().len(), usize::from(stable));
        if stable {
            assert_eq!(doc(&out)["state"], "pending");
        } else {
            assert_eq!(out.exit_code, 1);
            assert!(String::from_utf8_lossy(&out.stderr).contains("internal"));
        }
    }
}
