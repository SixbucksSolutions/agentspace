#[test]
fn named_host_placement_creates_only_the_requested_host_beside_a_held_one() {
    let f = fx();
    f.list("other");
    f.seed_with(ARM_READY_XLARGE);
    let before = f.host("other").unwrap();
    f.leases(&[holder(ID6, "other", ARM)]);
    let mut req = request("other");
    req.id = ID2;
    req.size = "xl";
    req.host = Some("build");
    let placed = place_checked(&f.ctx, &req, &f.detach, ca_passes).unwrap();
    assert!(matches!(placed, Placed::Pending));
    assert_eq!(f.starts().len(), 1);
    assert_eq!(
        f.starts()[0].args,
        ["provision", "-Host", "other.build", "-Platform", ARM]
    );
    assert!(f.host("other").as_ref() == Some(&before));
    let registry = hosts::read(&f.ctx.home).unwrap();
    let key = HostKey::named("other", ARM, "build");
    let added = hosts::host_for_keyed(&registry, &key).unwrap();
    assert_eq!(added.state, HostState::Creating);
    assert!(added.last_attempt_at.is_some());
    f.nothing_issued();
}

#[test]
fn named_host_retry_marks_only_the_lease_refs_existing_host() {
    let f = fx();
    f.hosts_with(&[ARM_READY_XLARGE, r#"{"project":"other","host":"build","stack":"agentspace-host-other--build","state":"failed"}"#]);
    let before = f.host("other").unwrap();
    let lease = LeaseRef {
        id: ID2,
        project: "other",
        platform: ARM,
        host: Some("build"),
    };
    assert_eq!(
        check_pending(&f.ctx, &lease, &f.detach),
        PendingCheck::Started
    );
    assert!(f.host("other").as_ref() == Some(&before));
    let registry = hosts::read(&f.ctx.home).unwrap();
    let key = HostKey::named("other", ARM, "build");
    let retried = hosts::host_for_keyed(&registry, &key).unwrap();
    assert_eq!(retried.state, HostState::Creating);
    assert!(retried.last_attempt_at.is_some());
}

#[test]
fn named_host_holds_no_sibling_at_its_current_size() {
    let key = HostKey::named("other", ARM, "build");
    let mut held = holding("other");
    held.host = Some("build".into());
    let leases = [held];
    let original = HostKey::new("other", ARM);
    assert_eq!(
        on_ready("xl", Some("m9g.xlarge"), &leases, &key, NOW),
        OnReady::Refused
    );
    assert_eq!(
        on_ready("xl", Some("m9g.xlarge"), &leases, &original, NOW),
        OnReady::Pending
    );
}

#[test]
fn named_host_project_check_requires_that_record_or_a_listing() {
    use agentspace_driver_api::Driver;

    let f = fx();
    let driver = crate::Ec2Driver::with_detach(f.detach.clone());
    let home = Some(f.ctx.home.as_path());
    f.seed_with(r#"{"project":"other","host":"build","stack":"agentspace-host-other--build","state":"creating"}"#);
    assert_eq!(
        driver.check_project(home, "other", ARM, Some("build")),
        ProjectCheck::Known
    );
    assert_eq!(
        driver.check_project(home, "other", ARM, Some("test")),
        ProjectCheck::Unknown
    );
    assert_eq!(
        driver.check_project(home, "other", ARM, None),
        ProjectCheck::Unknown
    );
    f.list("other");
    assert_eq!(
        driver.check_project(home, "other", ARM, Some("test")),
        ProjectCheck::Known
    );
}

#[test]
fn named_host_setup_note_is_not_another_hosts_failure() {
    use agentspace_driver_api::Driver;

    let f = fx();
    let driver = crate::Ec2Driver::with_detach(f.detach.clone());
    let home = Some(f.ctx.home.as_path());
    let key = HostKey::named("other", ARM, "build");
    f.hosts_with(&[ARM_READY_XLARGE, r#"{"project":"other","host":"build","stack":"agentspace-host-other--build","state":"failed","last_attempt_at":"2026-12-24T09:00:00Z"}"#]);
    let note = hosts::host_run_refused_path_keyed(&f.ctx.home, &key);
    fs::create_dir_all(note.parent().unwrap()).unwrap();
    hosts::write_run_note(
        &f.ctx.home,
        &key,
        SetupCause::Refused,
        parse_time("2026-12-24T09:00:00Z").unwrap(),
    )
    .unwrap();
    assert_eq!(
        driver.check_setup(home, "other", ARM, Some("build")),
        SetupCheck::Failed(Cause::Refused)
    );
    assert_eq!(
        driver.check_setup(home, "other", ARM, None),
        SetupCheck::NotFailed
    );
}
