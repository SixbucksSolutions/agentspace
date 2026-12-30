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
