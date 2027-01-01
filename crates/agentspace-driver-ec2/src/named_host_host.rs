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

fn named_request<'a>(platform: &'a str, name: &'a str) -> PlaceRequest<'a> {
    PlaceRequest {
        id: ID2,
        platform,
        profile: the_profile(platform),
        size: the_size(platform),
        host: Some(name),
        ..request("other")
    }
}

fn retry_named(f: &Fx, req: &PlaceRequest) -> PendingCheck {
    let lease = LeaseRef {
        id: req.id,
        project: req.project,
        platform: req.platform,
        host: req.host,
    };
    check_pending(&f.ctx, &lease, &f.detach)
}

#[test]
fn explicit_original_names_keep_the_original_record_and_provision_command() {
    let f = fx();
    f.list_platforms(&[ARM, AMD, WIN]);
    for (index, (platform, name, stack)) in [
        (ARM, "architect", "agentspace-host-other"),
        (AMD, "architect-amd64", "agentspace-linux-amd64-host-other"),
        (WIN, "gpu-desktop", "agentspace-windows-amd64-host-other"),
    ]
    .into_iter()
    .enumerate()
    {
        let req = named_request(platform, name);
        let placed = place_checked(&f.ctx, &req, &f.detach, ca_passes).unwrap();
        assert_eq!(placed, Placed::Pending);
        let doc: serde_json::Value = serde_json::from_slice(&f.registry().unwrap()).unwrap();
        let record = &doc["hosts"][index];
        assert!(record.get("host").is_none());
        assert_eq!(record["stack"], stack);
        let start = &f.starts()[index];
        if platform == ARM {
            assert_eq!(start.args, ["provision", "-Host", "other"]);
            assert!(record.get("platform").is_none());
        } else {
            assert_eq!(start.args, five(platform));
            assert_eq!(record["platform"], platform);
        }
    }
    assert_eq!(f.starts().len(), 3);
    f.nothing_issued();
}

#[test]
fn named_host_platform_conflicts_stop_placement_and_retry_before_a_write() {
    let f = fx();
    f.list_platforms(&[ARM, AMD, WIN]);
    f.hosts_with(&[
        ARM_READY_XLARGE,
        r#"{"project":"other","host":"builder","platform":"linux/amd64","stack":"agentspace-linux-amd64-host-other--builder","state":"failed"}"#,
    ]);
    let before = f.registry();
    for (name, existing) in [("architect", ARM), ("builder", AMD)] {
        let req = named_request(WIN, name);
        let placed = place_checked(&f.ctx, &req, &f.detach, ca_passes).unwrap();
        assert_eq!(
            placed,
            Placed::InvalidHost {
                message: format!(
                    "Host '{name}' of project 'other' is on platform '{existing}', not 'windows/amd64'."
                )
            }
        );
        assert_eq!(retry_named(&f, &req), PendingCheck::NotStarted);
        assert!(f.registry() == before);
    }
    assert!(f.starts().is_empty());
    f.nothing_issued();
}

#[test]
fn named_windows_host_cannot_take_another_projects_tailscale_name() {
    for (existing, name, label) in [
        (
            r#"{"project":"other-team","host":"build","platform":"windows/amd64","stack":"agentspace-windows-amd64-host-other-team--build","state":"creating"}"#,
            "team-build",
            "other-team-build",
        ),
        (
            r#"{"project":"other-team","platform":"windows/amd64","stack":"agentspace-windows-amd64-host-other-team","state":"ready"}"#,
            "team-windows-amd64",
            "other-team-windows-amd64",
        ),
    ] {
        let f = fx();
        f.list_platforms(&[ARM, WIN]);
        f.seed_with(existing);
        let before = f.registry();
        let req = named_request(WIN, name);
        let Placed::InvalidHost { message } =
            place_checked(&f.ctx, &req, &f.detach, ca_passes).unwrap()
        else {
            panic!("The Tailscale name was taken");
        };
        assert!(message.contains(label) && message.contains("Tailscale"));
        assert_eq!(retry_named(&f, &req), PendingCheck::NotStarted);
        assert!(f.registry() == before);
        assert!(f.starts().is_empty());
        // A Linux host never joins Tailscale.
        let linux = named_request(ARM, name);
        assert_eq!(
            place_checked(&f.ctx, &linux, &f.detach, ca_passes).unwrap(),
            Placed::Pending
        );
        f.nothing_issued();
    }
}

#[test]
fn named_host_limit_counts_only_this_project_across_platforms_and_states() {
    let f = fx();
    f.list("other");
    f.hosts_with(&[
        ARM_READY_XLARGE,
        &rec(AMD, "failed", ""),
        &rec(WIN, "creating", ""),
    ]);
    for name in [
        "build-one",
        "build-two",
        "build-three",
        "build-four",
        "build-five",
    ] {
        let req = named_request(ARM, name);
        assert_eq!(
            place_checked(&f.ctx, &req, &f.detach, ca_passes).unwrap(),
            Placed::Pending
        );
    }
    let before = f.registry();
    let extra = named_request(ARM, "build-six");
    let placement = place_checked(&f.ctx, &extra, &f.detach, ca_passes).unwrap();
    assert_project_limit(placement, "most_hosts", "9", "8");
    assert_eq!(retry_named(&f, &extra), PendingCheck::NotStarted);
    assert!(f.registry() == before);
    assert_eq!(f.starts().len(), 5);
    f.nothing_issued();
}

fn race_for_one_place(second: &str) -> (Fx, [Placed; 2]) {
    let f = fx();
    f.write(
        "projects.json",
        r#"{"version":0,"projects":[{"name":"other","approved":"2026-12-30","most_hosts":1}]}"#,
    );
    let barrier = std::sync::Barrier::new(2);
    let run = |name: &str, id: &str| {
        let mut req = named_request(ARM, name);
        req.id = id;
        barrier.wait();
        place_checked(&f.ctx, &req, &f.detach, ca_passes).unwrap()
    };
    let results = std::thread::scope(|scope| {
        let first = scope.spawn(|| run("builder", ID2));
        let other = run(second, ID6);
        [first.join().unwrap(), other]
    });
    let registry = hosts::read(&f.ctx.home).unwrap();
    assert_eq!(registry.hosts.len(), 1);
    let key = registry.hosts[0].key();
    assert_eq!(key.project, "other");
    assert_eq!(key.platform, ARM);
    assert_eq!(f.starts().len(), 1);
    assert_eq!(
        f.starts()[0].args,
        ["provision", "-Host", &key.operator_host(), "-Platform", ARM]
    );
    f.nothing_issued();
    (f, results)
}

#[test]
fn simultaneous_requests_for_the_same_host_make_one_record_and_one_run() {
    let (f, results) = race_for_one_place("builder");
    assert_eq!(results, [Placed::Pending, Placed::Pending]);
    assert_eq!(
        hosts::read(&f.ctx.home).unwrap().hosts[0].hostname(),
        "builder"
    );
}

#[test]
fn simultaneous_new_names_share_one_last_place() {
    let (f, results) = race_for_one_place("tester");
    let winner = &hosts::read(&f.ctx.home).unwrap().hosts[0];
    for (name, result) in ["builder", "tester"].into_iter().zip(results) {
        if name == winner.hostname() {
            assert_eq!(result, Placed::Pending);
        } else {
            assert_project_limit(result, "most_hosts", "2", "1");
        }
    }
}

#[test]
fn named_siblings_only_refuse_a_resize_on_the_one_in_use() {
    for (held, free) in [("builder", "tester"), ("tester", "builder")] {
        let f = fx();
        f.hosts_with(&[
            r#"{"project":"other","host":"builder","stack":"agentspace-host-other--builder","state":"ready","instance_type":"m9g.xlarge"}"#,
            r#"{"project":"other","host":"tester","stack":"agentspace-host-other--tester","state":"ready","instance_type":"m9g.xlarge"}"#,
        ]);
        let mut lease = holder(ID6, "other", ARM);
        lease.host = Some(held.into());
        f.leases(&[lease]);
        let mut req = named_request(ARM, held);
        req.size = "xl";
        let placement = place_checked(&f.ctx, &req, &f.detach, ca_passes).unwrap();
        assert_eq!(
            no_capacity_message(placement),
            format!(
                "No capacity can be found for project 'other' at size 'xl': host '{held}' is serving other leases at a smaller size. Release them, or ask for a size they fit."
            )
        );
        req.host = Some(free);
        assert_eq!(
            place_checked(&f.ctx, &req, &f.detach, ca_passes).unwrap(),
            Placed::Pending
        );
        assert_eq!(f.starts().len(), 1);
        assert_eq!(
            f.starts()[0].args,
            [
                "provision",
                "-Host",
                &format!("other.{free}"),
                "-Platform",
                ARM
            ]
        );
        let registry = hosts::read(&f.ctx.home).unwrap();
        for name in [held, free] {
            let host =
                hosts::host_for_keyed(&registry, &HostKey::named("other", ARM, name)).unwrap();
            assert_eq!(host.last_attempt_at.is_some(), name == free);
        }
        f.nothing_issued();
    }
}

// D261 G7. Every refusal has exactly one reason, even for the old host limit.
#[track_caller]
fn assert_project_limit(placed: Placed, limit: &str, ask: &str, allowed: &str) {
    let Placed::Unsatisfiable { reasons } = placed else {
        panic!("Expected a refusal at {limit}");
    };
    assert_eq!(reasons.len(), 1);
    assert_eq!(reasons[0].code, "over_limit");
    assert_eq!(
        reasons[0].message,
        format!(
            "Project 'other' exceeds {limit}. Asked for {ask}, limit {allowed}. The keeper will ask Terry."
        )
    );
}

/// The same absence of side effects is required for a new host and one already in use.
#[track_caller]
fn refused_at_limit(f: &Fx, req: &PlaceRequest, limit: &str, ask: &str, allowed: &str) {
    let before = f.registry();
    let placed = place_checked(&f.ctx, req, &f.detach, ca_passes).unwrap();
    assert_project_limit(placed, limit, ask, allowed);
    assert!(f.registry() == before);
    assert!(f.starts().is_empty());
    f.nothing_issued();
}

#[test]
fn largest_size_includes_the_last_size_and_refuses_the_next() {
    let f = fx();
    f.list("other");
    let mut req = named_request(ARM, "builder");
    req.size = "4xl";
    refused_at_limit(&f, &req, "largest_size", "4xl", "2xl");
    req.size = "2xl";
    assert_eq!(
        place_checked(&f.ctx, &req, &f.detach, ca_passes).unwrap(),
        Placed::Pending
    );
    assert_eq!(f.starts().len(), 1);
}

#[test]
fn a_held_host_does_not_bypass_the_project_size_limit() {
    let f = fx();
    f.seed_with(ARM_READY_XLARGE);
    f.leases(&[holder(ID6, "other", ARM)]);
    f.write(
        "projects.json",
        r#"{"version":0,"projects":[{"name":"other","approved":"2026-12-30","largest_size":"s"}]}"#,
    );
    let req = named_request(ARM, "architect");
    refused_at_limit(&f, &req, "largest_size", "m", "s");
}

#[test]
fn a_damaged_project_list_never_opens_access_to_a_known_host() {
    let f = fx();
    f.seed_with(ARM_READY_XLARGE);
    f.write("projects.json", "not json");
    let before = f.registry();
    let req = named_request(ARM, "architect");
    assert!(place_checked(&f.ctx, &req, &f.detach, ca_passes).is_err());
    assert!(f.registry() == before);
    assert!(f.starts().is_empty());
    f.nothing_issued();
}

#[test]
fn gpus_matches_whole_models_and_never_a_prefix() {
    let f = fx();
    f.list_platforms(&[WIN]);
    let mut req = named_request(WIN, "renderer");
    req.gpu = Some("l40s");
    refused_at_limit(&f, &req, "gpus", "l40s", "l4");
    req.gpu = Some("l4");
    assert_eq!(
        place_checked(&f.ctx, &req, &f.detach, ca_passes).unwrap(),
        Placed::Pending
    );
    assert_eq!(f.starts().len(), 1);
}

#[test]
fn most_disk_gib_counts_every_disk_in_a_first_request() {
    use agentspace_driver_api::DiskAsked;

    let f = fx();
    f.write(
        "projects.json",
        r#"{"version":0,"projects":[{"name":"other","approved":"2026-12-30","most_disk_gib":64}]}"#,
    );
    let mut req = named_request(ARM, "builder");
    let disks = |gib| {
        [
            DiskAsked {
                from: None,
                name: "git-repo",
                gib: 32,
            },
            DiskAsked {
                from: None,
                name: "build-cache",
                gib,
            },
        ]
    };
    let over = disks(33);
    let fits = disks(32);
    req.disks = &over;
    refused_at_limit(&f, &req, "most_disk_gib", "65", "64");
    req.disks = &fits;
    assert_eq!(
        place_checked(&f.ctx, &req, &f.detach, ca_passes).unwrap(),
        Placed::Pending
    );
    assert_eq!(f.starts().len(), 1);
}

// Use a supplied inventory and the same lock order as placement. No AWS call is made.
fn admission(
    f: &Fx,
    req: &PlaceRequest,
    disks: &[crate::limits::DataDisk],
    replacing: Option<&str>,
) -> Option<Placed> {
    let _leases = agentspace_state::lock(&f.ctx.state_dir).unwrap();
    let _registry = hosts::lock(&f.ctx.home).unwrap();
    let registry = hosts::read(&f.ctx.home).unwrap();
    let projects = hosts::read_projects(&f.ctx.home).unwrap();
    crate::limits::check_lease(&f.ctx, req, &registry, &projects, disks, replacing).unwrap()
}

#[test]
fn most_disk_gib_counts_a_pending_grow_once_and_a_siblings_disk_separately() {
    use agentspace_driver_api::DiskAsked;

    let f = fx();
    f.write(
        "projects.json",
        r#"{"version":0,"projects":[{"name":"other","approved":"2026-12-30","most_disk_gib":132}]}"#,
    );
    f.seed_with(ARM_READY_XLARGE);
    let mut unrelated = with_a_disk(live(waiting("swimcoach", "m")));
    unrelated.id = ID6.into();
    f.leases(&[with_a_disk(live(waiting("other", "m"))), unrelated]);
    // The old host has 64 GiB on disk and 100 requested. A rename changes no size.
    let mut disk = crate::limits::DataDisk {
        host: "architect".into(),
        platform: ARM.into(),
        name: "git-repo".into(),
        gib: 64,
        new_name: None,
    };
    let ask = |disk, gib| {
        let disks = [DiskAsked {
            from: None,
            name: "git-repo",
            gib,
        }];
        let mut req = named_request(ARM, "builder");
        req.disks = &disks;
        admission(&f, &req, &[disk], None)
    };
    assert!(ask(disk.clone(), 32).is_none());
    assert_project_limit(
        ask(disk.clone(), 33).unwrap(),
        "most_disk_gib",
        "133",
        "132",
    );
    disk.name = "old-repo".into();
    disk.new_name = Some("git-repo".into());
    assert!(ask(disk.clone(), 32).is_none());
    assert_project_limit(ask(disk, 33).unwrap(), "most_disk_gib", "133", "132");
}

#[test]
fn the_live_lease_cap_is_per_project_and_a_replacement_reuses_its_slot() {
    let f = fx();
    f.list("other");
    let req = named_request(ARM, "builder");
    let mut leases = (0..64)
        .map(|n| {
            let mut lease = live(waiting("other", "m"));
            lease.id.replace_range(..8, &format!("{n:08x}"));
            lease
        })
        .collect::<Vec<_>>();
    leases[0].project = "swimcoach".into();
    f.leases(&leases);
    assert!(admission(&f, &req, &[], None).is_none());
    leases[0].project = "other".into();
    f.leases(&leases);
    let denial = admission(&f, &req, &[], None).unwrap();
    assert!(no_capacity_message(denial).contains("64 live leases"));
    assert!(admission(&f, &req, &[], Some(&leases[0].id)).is_none());
}

#[test]
fn a_siblings_grow_and_release_between_observation_and_placement_requires_a_retry() {
    use agentspace_driver_api::DiskAsked;
    use agentspace_operator_api::{Aws, AwsError, Call};

    struct Stub(u64);
    impl Aws for Stub {
        fn call(&self, call: &Call<'_>) -> Result<serde_json::Value, AwsError> {
            if call.operation == "describe-snapshots" {
                assert_eq!(
                    call.args,
                    [
                        "--owner-ids",
                        "self",
                        "--filters",
                        "Name=tag:agentspace-project,Values=other",
                        "Name=tag-key,Values=agentspace-kept"
                    ]
                );
                return Ok(serde_json::json!({"Snapshots":[]}));
            }
            assert_eq!(call.operation, "describe-volumes");
            assert_eq!(
                call.args,
                ["--filters", "Name=tag:agentspace-project,Values=other"]
            );
            Ok(
                serde_json::json!({"Volumes":[{"Size":self.0, "State":"in-use", "Tags":[
                    {"Key":"agentspace-project","Value":"other"},
                    {"Key":"agentspace-platform","Value":ARM},
                    {"Key":"agentspace-name","Value":"git-repo"}
                ]}]}),
            )
        }
    }

    let f = fx();
    f.seed_with(ARM_READY_XLARGE);
    f.write("projects.json",r#"{"version":0,"projects":[{"name":"other","approved":"2026-12-30","most_disk_gib":132}]}"#);
    let registry = hosts::read(&f.ctx.home).unwrap();
    let observe = |size| Observation {
        disk_history: crate::limits::disk_history(&f.ctx.state_dir, "other", now()).unwrap(),
        disks: crate::limits::data_disks(&Stub(size), &registry, "other").unwrap(),
        ..Observation::default()
    };
    let before = observe(64);
    let mut grow = with_a_disk(live(waiting("other", "m")));
    f.leases(std::slice::from_ref(&grow));
    let during = observe(64);
    let disks = [DiskAsked {
        from: None,
        name: "build-cache",
        gib: 64,
    }];
    let mut req = named_request(ARM, "builder");
    req.disks = &disks;
    grow.state = "released".into();
    grow.released_at = Some(format_time(now()));
    grow.expires_at = Some(format_time(now() + 3000));
    f.leases(&[grow]);
    let after = observe(100);
    let _held = agentspace_state::lock(&f.ctx.state_dir).unwrap();
    let place = |seen| place_with(&f.ctx, &req, &f.detach, ca_passes, Some(seen)).unwrap();
    assert!(place(&before).is_none());
    assert!(place(&during).is_none());
    assert_project_limit(place(&after).unwrap(), "most_disk_gib", "164", "132");
    assert!(f.starts().is_empty());
}
