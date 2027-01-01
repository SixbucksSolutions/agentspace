//! Project boundaries and lease replacement (D261 G4 and G5, D262 P1, #0729).
//! All state and command stand-ins live under the test's temporary home.

use super::sign_in::{answering, boxed, seeded, tree};
use super::*;
use agentspace_state::{OutputKind, validate_output};
use serde_json::json;

fn home(records: Vec<Record>) -> Env {
    let mut env = seeded(records);
    let root = env.dir.path();
    env.vars.insert("HOME".into(), root.as_os_str().to_owned());
    env.vars.insert(
        "AWS_CONFIG_FILE".into(),
        root.join("aws-config").into_os_string(),
    );
    env
}

fn ready() -> Record {
    record(ID_A, "ready", Some("fake"))
}

fn pending() -> Record {
    record(ID_A, "pending", Some("fake"))
}

fn run(env: &Env, line: &[&str], fake: Fake) -> Outcome {
    wait::run_waiting_on(
        &Rc::new(Cell::new(NOW)),
        env,
        line,
        &boxed(fake),
        &[ID_B],
        &[("AGENTSPACE_WAIT_SECONDS", "1")],
    )
    .out
}

#[track_caller]
fn success(out: &Outcome) -> Value {
    assert_eq!(out.exit_code, 0);
    serde_json::from_slice(&out.stdout).unwrap()
}

#[track_caller]
fn failure(out: &Outcome, exit: u8, code: &str, field: Option<&str>) -> Value {
    assert_eq!(out.exit_code, exit);
    let e = err(out);
    assert!(validate_output(OutputKind::Error, &e));
    assert!(e["code"] == code);
    assert!(e.get("field").and_then(Value::as_str) == field);
    e
}

/// Observe checks that the usual driver would answer silently, including the AWS sign-in.
fn tracing(log: &Log) -> Fake {
    let mut fake = answering(log, &[SignIn::Works]);
    let observe_log = log.clone();
    fake.on_observe = Box::new(move || observe_log.borrow_mut().push("observe".into()));
    let project_log = log.clone();
    fake.on_project = Box::new(move |_, _, _| {
        project_log.borrow_mut().push("project".into());
        ProjectCheck::Known
    });
    let setup_log = log.clone();
    fake.on_setup = Box::new(move || {
        setup_log.borrow_mut().push("setup".into());
        SetupCheck::Unsure
    });
    fake
}

#[track_caller]
fn rejected(env: &Env, line: &[&str], exit: u8, code: &str, field: Option<&str>) -> Outcome {
    let before = tree(env.dir.path());
    let log = Log::default();
    let out = run(env, line, tracing(&log));
    failure(&out, exit, code, field);
    assert!(log.borrow().is_empty());
    assert!(env.talk.take().is_empty());
    assert!(tree(env.dir.path()) == before);
    out
}

// Separate tests so a single missing boundary shows every command that let it through.
macro_rules! foreign {
    ($name:ident, $($tail:expr),+ ) => {
        #[test]
        fn $name() {
            foreign_id_and_absent_id_are_identical_before_any_driver_call(&[$($tail),+]);
        }
    };
}

foreign!(foreign_get, &["get", ID_A], &["get", ID_A, "--wait"]);
foreign!(foreign_renew, &["renew", ID_A]);
foreign!(foreign_touch, &["touch", ID_A]);
foreign!(
    foreign_release,
    &["release", ID_A],
    &["release", ID_A, "--yes"]
);
foreign!(
    foreign_resize,
    &["resize", ID_A, "--size", "l"],
    &["resize", ID_A, "--size=l", "--yes", "--wait"]
);

fn foreign_id_and_absent_id_are_identical_before_any_driver_call(lines: &[&[&str]]) {
    let absent = home(vec![]);
    for tail in lines {
        let mut line = vec!["--asked-by", "other.linux-arm64.builder", "lease"];
        line.extend_from_slice(tail);
        let missing = rejected(&absent, &line, 3, "not_found", None);
        for lease in [
            pending(),
            ready(),
            expired(ID_A),
            record(ID_A, "released", Some("fake")),
            record(ID_A, "unsatisfiable", None),
        ] {
            let env = home(vec![lease]);
            let foreign = rejected(&env, &line, 3, "not_found", None);
            assert!(
                foreign.stderr == missing.stderr,
                "Different {} error",
                tail[0]
            );
        }
    }
}

#[test]
fn each_scoped_wait_poll_checks_the_owner_before_consulting_the_driver() {
    let env = home(vec![pending()]);
    let path = env.state_dir().join("leases.json");
    let mut other = pending();
    other.project = "other".into();
    let changed = serialize(&StateFile {
        leases: vec![other],
    })
    .unwrap();
    let log = Log::default();
    let mut fake = tracing(&log);
    fake.on_check = Box::new(move || std::fs::write(&path, &changed).unwrap());
    let out = run(
        &env,
        &["--asked-by", "demo", "lease", "get", ID_A, "--wait"],
        fake,
    );
    failure(&out, 3, "not_found", None);
    assert_eq!(
        log.borrow()
            .iter()
            .filter(|s| s.starts_with("check_pending "))
            .count(),
        1
    );
}

#[test]
fn a_check_before_sign_in_does_not_authorize_a_different_record_under_the_lock() {
    for sub in ["renew", "touch"] {
        let env = home(vec![ready()]);
        let log = Log::default();
        let mut fake = tracing(&log);
        let path = env.state_dir().join("leases.json");
        let mut other = pending();
        other.project = "other".into();
        let changed = serialize(&StateFile {
            leases: vec![other],
        })
        .unwrap();
        fake.on_sign_in = Box::new(move || {
            std::fs::write(&path, &changed).unwrap();
            SignIn::Works
        });
        let out = run(&env, &["--asked-by", "demo", "lease", sub, ID_A], fake);
        failure(&out, 3, "not_found", None);
        assert!(log.borrow().is_empty());
        assert!(env.records()[0].project == "other");
    }
}

#[test]
fn the_prefix_is_once_and_first_even_with_mixed_case_equals_or_help() {
    let env = home(vec![ready()]);
    let lines: &[&[&str]] = &[
        &["--asked-by"],
        &["--asked-by", "../demo", "lease", "list"],
        &["--asked-by", "demo.unknown-arm64.work", "lease", "list"],
        &["lease", "--asked-by", "demo", "list"],
        &["lease", "list", "--ASKED-BY=demo"],
        &["--asked-by", "other", "--asked-by", "demo", "lease", "list"],
        &[
            "--asked-by",
            "other",
            "lease",
            "list",
            "--AsKeD-By=demo",
            "--help",
        ],
        &["--asked-by", "other", "ssh", "work", "--asked-by", "demo"],
    ];
    for line in lines {
        rejected(&env, line, 2, "usage", None);
    }
}

#[test]
fn a_host_cannot_manage_projects_read_the_board_or_name_a_laptop_file() {
    let env = home(vec![ready()]);
    let commands: &[&[&str]] = &[
        &["project", "create", "demo"],
        &["project", "limits", "demo"],
        &["lease", "create", "--host=work", "--board", "demo"],
        &["lease", "create", "--host=work", "--epic=729"],
        &[
            "lease",
            "create",
            "--host=work",
            "--BOARD=demo",
            "--epic",
            "729",
        ],
        &["lease", "create", "--host=work", "--plan", "plan.json"],
        &["lease", "create", "--host=work", "--PLAN=./-"],
    ];
    for tail in commands {
        let mut line = vec!["--asked-by", "demo"];
        line.extend_from_slice(tail);
        rejected(&env, &line, 3, "not_allowed", None);
    }
}

fn registry(env: &Env, host: Value) {
    std::fs::create_dir_all(env.state_dir()).unwrap();
    std::fs::write(
        env.state_dir().join("hosts.json"),
        serde_json::to_vec(&json!({"version":0,"hosts":[host]})).unwrap(),
    )
    .unwrap();
    assert!(agentspace_hosts::read(env.dir.path()).is_ok());
}

#[test]
fn another_project_is_refused_even_before_missing_host_lists_its_hosts() {
    let env = home(vec![ready()]);
    registry(
        &env,
        json!({
            "project":"demo","host":"build","stack":"agentspace-host-demo--build","state":"creating"
        }),
    );
    let local = run(
        &env,
        &["lease", "create", "--project", "demo", "--yes"],
        Fake::new("fake", &Log::default()),
    );
    let e = failure(&local, 2, "usage", Some("host"));
    assert!(e["message"].as_str().unwrap().contains("build"));
    for tail in [
        &["create", "--PROJECT=demo", "--yes"][..],
        &["list", "--project", "demo"],
        &["list", "--all", "--project", "demo"],
        &["create", "--host", "work", "--project", "demo", "--yes"],
    ] {
        let mut line = vec!["--asked-by", "other", "lease"];
        line.extend_from_slice(tail);
        let out = rejected(&env, &line, 3, "not_allowed", Some("project"));
        assert!(!String::from_utf8_lossy(&out.stderr).contains("build"));
    }
}

#[test]
fn collision_on_windows_does_not_name_the_other_owner() {
    let env = home(vec![]);
    registry(
        &env,
        json!({
            "project":"demo-tools","host":"build","platform":"windows/amd64",
            "stack":"agentspace-windows-amd64-host-demo-tools--build","state":"ready"
        }),
    );
    let line = [
        "--asked-by",
        "demo.windows-amd64",
        "lease",
        "create",
        "--host",
        "tools-build",
        "--platform",
        "windows/amd64",
        "--size",
        "xl",
    ];
    let out = run(&env, &line, tracing(&Log::default()));
    failure(&out, 2, "invalid_value", Some("host"));
    assert!(!String::from_utf8_lossy(&out.stderr).contains("demo-tools"));
    assert!(!env.talk.take().contains("demo-tools"));
    assert!(env.records().is_empty());

    // Another project may take the name between the first read and placement.
    let env = home(vec![]);
    let mut fake = tracing(&Log::default());
    fake.placed = Placed::InvalidHost {
        message: "The name 'demo-tools-build' on Tailscale is already taken by host 'build' of project 'demo-tools'.".into(),
    };
    let raced = run(&env, &line, fake);
    failure(&raced, 2, "invalid_value", Some("host"));
    assert!(!String::from_utf8_lossy(&raced.stderr).contains("demo-tools"));
    assert!(env.records().is_empty());
}

#[test]
fn list_is_scoped_to_the_project_across_hosts_and_platforms() {
    let mut other = record(ID_B, "pending", Some("fake"));
    other.project = "other".into();
    let env = home(vec![ready(), other]);
    let log = Log::default();
    let laptop = success(&run(&env, &["lease", "list"], tracing(&log)));
    assert_eq!(laptop["leases"].as_array().unwrap().len(), 2);
    for caller in ["demo", "demo.linux-arm64.builder", "demo.windows-amd64"] {
        for rest in [
            &[][..],
            &["--all"],
            &["--project", "demo"],
            &["--PROJECT=demo"],
        ] {
            let mut line = vec!["--asked-by", caller, "lease", "list"];
            line.extend_from_slice(rest);
            let list = success(&run(&env, &line, tracing(&log)));
            assert_eq!(list["leases"].as_array().unwrap().len(), 1);
            assert!(list["leases"][0]["id"] == ID_A);
        }
    }
    assert!(log.borrow().is_empty());
}

#[test]
fn list_all_on_a_host_includes_only_its_projects_history() {
    let own = record(ID_A, "released", Some("fake"));
    let mut other = record(ID_B, "released", Some("fake"));
    other.project = "other".into();
    let env = home(vec![own, other]);
    let log = Log::default();
    let mut line = vec!["--asked-by", "demo", "lease", "list"];
    let live = success(&run(&env, &line, tracing(&log)));
    assert!(live["leases"].as_array().unwrap().is_empty());
    line.push("--all");
    let all = success(&run(&env, &line, tracing(&log)));
    assert_eq!(all["leases"].as_array().unwrap().len(), 1);
    assert!(all["leases"][0]["id"] == ID_A);
    assert!(log.borrow().is_empty());
}

#[test]
fn create_may_omit_its_own_project_and_use_another_host_in_that_project() {
    for rest in [&[][..], &["--project=demo"]] {
        let env = home(vec![]);
        let mut line = vec![
            "--asked-by",
            "demo.windows-amd64",
            "lease",
            "create",
            "--host",
            "work",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
        ];
        line.extend_from_slice(rest);
        let log = Log::default();
        let doc = success(&run(&env, &line, tracing(&log)));
        assert!(doc["project"] == "demo" && doc["host"] == "work");
        assert!(env.records()[0].project == "demo");
        assert!(log.borrow().iter().any(|l| l == sign_in::CHECK));
        assert!(log.borrow().iter().any(|l| l.starts_with("place ")));
    }
}

#[test]
fn a_sibling_host_can_get_renew_touch_and_release() {
    for sub in ["get", "renew", "touch", "release"] {
        let mut env = home(vec![ready()]);
        let _ssh = env.quiet_ssh();
        let line = ["--asked-by", "demo.linux-arm64.builder", "lease", sub, ID_A];
        let log = Log::default();
        let doc = success(&run(&env, &line, tracing(&log)));
        assert!(doc["id"] == ID_A);
        let lease = &env.records()[0];
        match sub {
            "renew" => assert!(lease.expires_at == Some(format_time(NOW + 3600))),
            "touch" => assert!(lease.touched_at == Some(format_time(NOW))),
            "release" => assert!(lease.state == "released"),
            _ => assert!(log.borrow().is_empty()),
        }
    }
}

#[test]
fn ssh_on_the_laptop_explains_how_to_connect_and_help_works_for_both_callers() {
    let env = home(vec![]);
    let out = rejected(&env, &["ssh", "work", "echo"], 2, "usage", None);
    let msg = err(&out);
    let text = msg["message"].as_str().unwrap();
    assert!(text.contains("host") && text.contains("ssh") && text.contains("alias"));
    for prefix in [&[][..], &["--asked-by", "demo"]] {
        for help in ["-h", "--help"] {
            let mut line = prefix.to_vec();
            line.extend(["ssh", help]);
            let out = run(&env, &line, tracing(&Log::default()));
            assert_eq!(out.exit_code, 0);
            assert!(String::from_utf8_lossy(&out.stdout).contains("ssh"));
        }
    }
}

#[test]
fn the_last_self_release_and_a_self_resize_need_confirmation() {
    for host in [None, Some("architect"), Some("builder")] {
        let caller = if host == Some("builder") {
            "demo.linux-arm64.builder"
        } else {
            "demo"
        };
        let mut lease = ready();
        lease.host = host.map(str::to_owned);
        let env = home(vec![lease]);
        for tail in [&["release", ID_A][..], &["resize", ID_A, "--size", "l"]] {
            let before = env.records();
            let mut line = vec!["--asked-by", caller, "lease"];
            line.extend_from_slice(tail);
            let log = Log::default();
            let out = run(&env, &line, tracing(&log));
            let e = failure(&out, 2, "usage", Some("yes"));
            let text = e["message"].as_str().unwrap().to_lowercase();
            assert!(text.contains("stop") && text.contains("nothing"));
            assert!(env.records() == before);
            assert!(log.borrow().iter().all(|entry| entry == sign_in::CHECK));
        }
        let doc = success(&run(
            &env,
            &["--asked-by", caller, "lease", "release", ID_A, "--yes"],
            tracing(&Log::default()),
        ));
        assert!(doc["state"] == "released");
    }
}

#[test]
fn a_pending_disk_request_cannot_protect_the_caller_from_a_resize() {
    let mut disk = record(ID_B, "pending", Some("ec2"));
    disk.size = "s".into();
    disk.disks.push(agentspace_state::Disk {
        name: "build-cache".into(),
        gib: 32,
        from: None,
        iops: None,
        mbps: None,
    });
    let key = agentspace_hosts::lease_key(&disk);
    let target = agentspace_driver_ec2::resize_target_keyed(std::slice::from_ref(&disk), &key);
    assert!(target.is_some() && target != agentspace_driver_ec2::instance_type_for("m"));
    let env = home(vec![ready(), disk]);
    drop(agentspace_state::lock(&env.state_dir()).unwrap());
    rejected(
        &env,
        &["--asked-by", "demo", "lease", "release", ID_A],
        2,
        "usage",
        Some("yes"),
    );
}

// Exactly one cleanup, of the old lease. Keep the driver's arguments out of a failed assertion.
#[track_caller]
fn assert_cleanup(log: &Log, expected: &str) {
    let calls = log.borrow();
    let mut cleanup = calls.iter().filter(|entry| entry.starts_with("release"));
    assert!(
        cleanup.next() == Some(&format!("{expected} {ID_A}")),
        "Expected {expected}"
    );
    assert!(cleanup.next().is_none(), "The lease was cleaned up twice");
}

#[test]
fn only_the_asking_hosts_own_release_and_resize_spare_its_clients() {
    // Give --yes in every case. It authorizes a stop, but does not identify the caller.
    for (caller, host, own) in [
        (Some("demo"), None, true),
        (Some("demo.linux-arm64.builder"), Some("builder"), true),
        (Some("demo.linux-arm64.tester"), Some("builder"), false),
        (Some("demo.windows-amd64"), None, false),
        (None, Some("builder"), false),
    ] {
        for action in ["release", "resize"] {
            let mut old = ready();
            old.host = host.map(str::to_owned);
            let env = home(vec![old]);
            let log = Log::default();
            let mut fake = tracing(&log);
            fake.placed = Placed::Pending;
            let mut args = Vec::new();
            if let Some(caller) = caller {
                args.extend(["--asked-by", caller]);
            }
            args.extend(["lease", action, ID_A, "--yes"]);
            if action == "resize" {
                args.extend(["--size", "l"]);
            }
            let doc = success(&run(&env, &args, fake));
            if action == "resize" {
                assert!(doc["state"] == "pending" && doc["id"] == ID_B);
                assert_cleanup(
                    &log,
                    if own {
                        "release_self false"
                    } else {
                        "release_without_stop"
                    },
                );
            } else {
                assert!(doc["state"] == "released" && doc["id"] == ID_A);
                assert_cleanup(&log, if own { "release_self true" } else { "release" });
            }
        }
    }
}

#[test]
fn releasing_one_of_two_ready_leases_cleans_up_without_asking_for_a_stop() {
    let mut sibling = record(ID_B, "ready", Some("fake"));
    sibling.host = Some("architect".into());
    let env = home(vec![ready(), sibling.clone()]);
    let log = Log::default();
    let out = run(
        &env,
        &["--asked-by", "demo", "lease", "release", ID_A],
        tracing(&log),
    );
    assert!(success(&out)["state"] == "released");
    assert!(env.records()[1] == sibling);
    assert_cleanup(&log, "release_self false");
    // A retry can stop the host too, if the sibling is no longer live.
    env.put(vec![env.records()[0].clone(), expired(ID_B)]);
    let out = run(
        &env,
        &["--asked-by", "demo", "lease", "release", ID_A],
        tracing(&Log::default()),
    );
    failure(&out, 2, "usage", Some("yes"));
}

#[test]
fn resize_replaces_the_lease_before_work_starts_and_keeps_its_host_and_term() {
    for caller in ["demo.linux-arm64.builder", "demo.windows-amd64"] {
        let mut old = ready();
        old.host = Some("builder".into());
        old.label = Some("#0729".into());
        old.for_project = Some("example".into());
        old.disks.push(agentspace_state::Disk {
            name: "build-cache".into(),
            gib: 32,
            from: None,
            iops: None,
            mbps: None,
        });
        let env = home(vec![old.clone()]);
        let log = Log::default();
        let mut fake = tracing(&log);
        fake.placed = Placed::Pending;
        // A refusal at this point can still leave the entire old file alone.
        let dir = env.state_dir();
        let before = std::fs::read(dir.join("leases.json")).unwrap();
        fake.on_place = Box::new(move || {
            assert!(std::fs::read(dir.join("leases.json")).unwrap() == before);
        });
        // The first provisioning call sees both updates and no lease lock.
        let dir = env.state_dir();
        // The CLI catches panics in this callback, so make the assertion after the command.
        let first_view = Rc::new(Cell::new(None));
        let seen = first_view.clone();
        fake.on_check = Box::new(move || {
            if seen.get().is_none() {
                let committed = agentspace_state::read(&dir).is_ok_and(|file| {
                    let leases = file.leases;
                    leases.len() == 2
                        && leases[0].state == "released"
                        && leases[1].state == "pending"
                });
                seen.set(Some(committed && wait::lock_is_free(&dir)));
            }
        });
        let mut line = vec![
            "--asked-by",
            caller,
            "lease",
            "resize",
            ID_A,
            "--size",
            "l",
            "--memory",
            "32",
            "--ephemeral-local-nvme",
        ];
        if caller == "demo.linux-arm64.builder" {
            line.push("--yes");
        }
        let doc = success(&run(&env, &line, fake));
        assert!(doc["id"] == ID_B && doc["state"] == "pending");
        assert!(log.borrow().contains(&format!("replace {ID_A}")));
        assert_eq!(first_view.get(), Some(true));
        assert!(!log.borrow().iter().any(|s| s.starts_with("release ")));
        let leases = env.records();
        assert_eq!(leases.len(), 2);
        assert!(leases[0].id == ID_A && leases[0].state == "released" && leases[0].ssh.is_none());
        assert!(leases[0].released_at == Some(format_time(NOW)));
        let new = &leases[1];
        assert!(new.id == ID_B && new.state == "pending" && new.ssh.is_none());
        assert!(new.project == old.project && new.host == old.host && new.platform == old.platform);
        assert!(
            new.label == old.label
                && new.for_project == old.for_project
                && new.profile == old.profile
        );
        assert!(new.created_at == format_time(NOW) && new.ttl_seconds == old.ttl_seconds);
        assert!(new.size == "l" && new.memory_gib == Some(32) && new.fast_scratch);
        assert!(new.disks.is_empty() && !new.resident && new.plan.is_none());
    }
}

#[test]
fn resizing_with_the_old_nvme_switch_warns_once_and_requests_the_disk() {
    let env = home(vec![ready()]);
    let mut fake = tracing(&Log::default());
    fake.placed = Placed::Pending;
    let out = run(
        &env,
        &["lease", "resize", ID_A, "--size", "l", "--fast-scratch"],
        fake,
    );
    assert!(success(&out)["fast_scratch"] == true);
    assert!(env.records()[1].fast_scratch);
    assert!(out.stderr == b"--fast-scratch is now called --ephemeral-local-nvme. The old word works for this release alone.\n");
}

#[test]
fn another_live_lease_on_the_same_host_blocks_resize_before_placement() {
    for state in ["ready", "pending"] {
        let mut sibling = record(ID_B, state, Some("fake"));
        sibling.host = Some("architect".into());
        let env = home(vec![ready(), sibling]);
        let before = std::fs::read(env.state_dir().join("leases.json")).unwrap();
        let log = Log::default();
        let out = run(
            &env,
            &["lease", "resize", ID_A, "--size", "l", "--yes"],
            tracing(&log),
        );
        let e = failure(&out, 4, "cannot_resize", None);
        assert!(e["lease_id"] == ID_A);
        assert!(std::fs::read(env.state_dir().join("leases.json")).unwrap() == before);
        assert!(log.borrow().iter().all(|entry| entry == sign_in::CHECK));
    }
}

#[test]
fn refusal_or_limit_during_resize_leaves_the_live_lease_byte_for_byte() {
    for (reason, exit, code) in [
        ("unsupported_memory", 4, "cannot_resize"),
        ("over_limit", 3, "over_limit"),
    ] {
        let env = home(vec![ready()]);
        drop(agentspace_state::lock(&env.state_dir()).unwrap());
        let before = tree(env.dir.path());
        let log = Log::default();
        let mut fake = tracing(&log);
        fake.placed = Placed::Unsatisfiable {
            reasons: vec![Reason {
                code: reason,
                message: "The request is too large.".to_owned(),
            }],
        };
        let line = [
            "--asked-by",
            "demo.windows-amd64",
            "lease",
            "resize",
            ID_A,
            "--size",
            "l",
            "--memory",
            "64",
            "--wait",
        ];
        let out = run(&env, &line, fake);
        let e = failure(&out, exit, code, None);
        if code == "cannot_resize" {
            assert!(e["lease_id"] == ID_A);
        }
        assert!(log.borrow().iter().any(|s| s.starts_with("replace ")));
        assert!(
            !log.borrow()
                .iter()
                .any(|s| s.starts_with("release") || s.starts_with("check_pending"))
        );
        assert!(tree(env.dir.path()) == before);
    }
}

#[test]
fn resize_observes_outside_the_lock_and_retries_a_changed_machine_once() {
    for stale in [1, 2] {
        let env = home(vec![ready()]);
        let log = Log::default();
        let mut fake = tracing(&log);
        fake.placed = Placed::Pending;
        fake.stale_observations.set(stale);
        let count = Rc::new(Cell::new(0));
        let seen = count.clone();
        let dir = env.state_dir();
        fake.on_observe = Box::new(move || {
            assert!(wait::lock_is_free(&dir));
            seen.set(seen.get() + 1);
        });
        let out = env.run(
            &["lease", "resize", ID_A, "--size", "m", "--yes"],
            &boxed(fake),
            &[ID_B, ID_B],
        );
        assert_eq!(count.get(), 2);
        if stale == 1 {
            assert!(success(&out)["id"] == ID_B);
        } else {
            failure(&out, 1, "internal", None);
            assert!(env.records() == [ready()]);
        }
    }
}

#[test]
fn self_resize_wait_returns_the_replacement_after_one_poll() {
    for caller in ["demo", "demo.linux-arm64.sibling"] {
        let env = home(vec![ready()]);
        let log = Log::default();
        let mut fake = tracing(&log);
        fake.placed = Placed::Pending;
        let out = run(
            &env,
            &[
                "--asked-by",
                caller,
                "lease",
                "resize",
                ID_A,
                "--size",
                "m",
                "--yes",
                "--wait",
            ],
            fake,
        );
        let doc = success(&out);
        assert!(doc["id"] == ID_B && doc["state"] == "pending");
        let polls = log
            .borrow()
            .iter()
            .filter(|e| e.starts_with("check_pending "))
            .count();
        let warning = "This host may restart to resize. Returning the new lease without waiting.";
        let messages = std::str::from_utf8(&out.stderr).unwrap();
        if caller == "demo" {
            assert_eq!(polls, 1);
            assert_eq!(messages.lines().filter(|line| *line == warning).count(), 1);
        } else {
            assert!(polls >= 2);
            assert!(!messages.contains(warning));
        }
    }
}

#[test]
fn resize_wait_polls_the_replacement_and_expired_sign_in_cannot_start_one() {
    for sign_in in [SignIn::Expired, SignIn::Works] {
        let env = home(vec![pending()]);
        let log = Log::default();
        let mut fake = answering(&log, &[sign_in]);
        fake.placed = Placed::Pending;
        let out = run(
            &env,
            &["lease", "resize", ID_A, "--size", "m", "--wait"],
            fake,
        );
        if sign_in == SignIn::Expired {
            failure(&out, 1, "sign_in_expired", None);
            assert!(env.records() == [pending()]);
            assert!(log.borrow().iter().all(|e| e == sign_in::CHECK));
        } else {
            assert!(success(&out)["id"] == ID_B);
            assert!(
                log.borrow()
                    .iter()
                    .filter(|e| e.starts_with("check_pending "))
                    .count()
                    >= 2
            );
        }
    }
}

mod interrupted;

#[test]
fn foreign_create_with_a_host_cannot_reach_placement() {
    let env = home(vec![ready()]);
    rejected(
        &env,
        &[
            "--asked-by",
            "other",
            "lease",
            "create",
            "--host",
            "work",
            "--project",
            "demo",
            "--size",
            "s",
            "--platform",
            "linux/arm64",
        ],
        3,
        "not_allowed",
        Some("project"),
    );
}

#[test]
fn foreign_project_show_and_copy_commands_cannot_reach_the_laptop() {
    use crate::parse::{Parsed, parse};
    let env = home(vec![ready()]);
    for words in [
        &["project", "show"][..],
        &["copy", "make", "work-tree", "--host", "build"],
        &["copy", "list"],
        &["copy", "delete", "example", "--yes"],
    ] {
        let mut line = vec!["--asked-by", "other", words[0], words[1]];
        line.extend_from_slice(&words[2..]);
        let args: Vec<_> = line.iter().map(OsString::from).collect();
        let Parsed::Command(cmd) = parse(&args, |_| panic!("Unexpected lookup")) else {
            panic!("Expected a scoped command")
        };
        assert!(cmd.asked_by.is_some_and(|key| key.project == "other"));
        if words[0] == "project" {
            assert!(cmd.id.unwrap() == "other");
        } else {
            assert!(
                cmd.flags
                    .iter()
                    .any(|(name, v)| name == "project" && v == "other")
            );
            line.push("--project");
        }
        line.push("demo");
        rejected(&env, &line, 3, "not_allowed", Some("project"));
    }
}

#[test]
fn not_found_needs_a_lease_id_for_a_lease_but_not_a_copy_disk_or_ssh_target() {
    for message in [
        "No host named 'build' of demo has a ready lease.",
        "No such copy belongs to this project.",
        "No such data disk belongs to this project's host.",
        "No lease has ID 'missing'.",
    ] {
        let e = json!({"code":"not_found","message":message});
        assert_eq!(
            validate_output(OutputKind::Error, &e),
            !message.starts_with("No lease ")
        );
    }
}

#[test]
fn a_pending_disks_request_survives_a_refused_resize() {
    let mut old = pending();
    old.disks.push(agentspace_state::Disk {
        name: "build-cache".to_owned(),
        gib: 32,
        from: None,
        iops: None,
        mbps: None,
    });
    let env = home(vec![old]);
    let path = env.state_dir().join("leases.json");
    let before = std::fs::read(&path).unwrap();
    for line in [
        &[
            "--asked-by",
            "demo",
            "lease",
            "resize",
            ID_A,
            "--size",
            "l",
            "--yes",
        ][..],
        &["lease", "resize", ID_A, "--size", "l"],
    ] {
        let log = Log::default();
        let out = run(&env, line, tracing(&log));
        let e = failure(&out, 4, "cannot_resize", None);
        assert!(
            e["message"]
                .as_str()
                .unwrap()
                .contains("disks are still being set up")
        );
        assert!(std::fs::read(&path).unwrap() == before);
        assert!(log.borrow().iter().all(|x| x == sign_in::CHECK));
    }
}

#[test]
fn a_forwarded_failure_keeps_the_action_and_hides_cleanup_names() {
    let env = home(vec![]);
    let mut fake = tracing(&Log::default());
    fake.placed = Placed::Ready {
        host_alias: super::super::support::alias_of("demo", ID_B),
        user: "Ubuntu".to_owned(), // The state schema refuses this spelling.
        expires_at: NOW + 3600,
    };
    fake.release_failures.set(1);
    fake.leftovers = vec!["~/private-path".to_owned(), "private-alias".to_owned()];
    let out = run(
        &env,
        &[
            "--asked-by",
            "demo",
            "lease",
            "create",
            "--host",
            "build",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
        ],
        fake,
    );
    let e = failure(&out, 1, "internal", None);
    let message = e["message"].as_str().unwrap();
    assert!(message.contains("No lease was recorded") && message.contains("could not be removed"));
    assert!(!message.contains("private-"));
    assert!(env.records().is_empty());
}

#[test]
fn a_forwarded_driver_failure_with_no_leftovers_keeps_the_reason() {
    let env = home(vec![ready()]);
    let fake = tracing(&Log::default());
    fake.release_failures.set(1);
    let out = run(
        &env,
        &["--asked-by", "demo", "lease", "release", ID_A, "--yes"],
        fake,
    );
    let e = failure(&out, 1, "internal", None);
    assert!(
        e["message"]
            .as_str()
            .unwrap()
            .contains("a file is held open. Run release again")
    );
}

#[test]
fn a_forwarded_warning_keeps_the_reason_without_naming_the_stable_alias() {
    let env = home(vec![record(ID_A, "ready", Some("ec2"))]);
    let name = agentspace_alias::stable_alias_name("demo", "linux/arm64");
    std::fs::write(
        env.dir.path().join(".ssh/agentspace.d").join(&name),
        b"Someone else's file",
    )
    .unwrap();
    let out = run(
        &env,
        &["--asked-by", "demo", "lease", "release", ID_A, "--yes"],
        Fake::new("ec2", &Log::default()),
    );
    success(&out);
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(text.contains("could not be updated") && text.contains("a person has to move it"));
    assert!(!text.contains(&name));
}

#[test]
fn a_forwarded_driver_failure_does_not_embed_the_leftover_in_its_message() {
    let cmd = crate::ParsedCommand {
        sub: crate::Sub::Release,
        asked_by: agentspace_values::HostKey::parse_supported("demo"),
        flags: vec![],
        id: None,
    };
    let f = Failure {
        message: "Could not delete ~/private-path. Run release again.".to_owned(),
        leftovers: vec!["~/private-path".to_owned()],
    };
    let err = super::super::support::driver_failure(&cmd, &f);
    assert!(!err.message.contains("private-path"));
    assert!(err.message.contains("Run release again"));
}
